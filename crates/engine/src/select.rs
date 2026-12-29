//! Picks an engine for this Mac, starts it, and falls back to the other one if it does not work here.

use crate::{
    EngineKind, Hardware, ModelPaths,
    catalogue::{Mode, Profile},
    client::Client,
    launch::{Folders, Launch},
    llama,
    process::{Options, StartError, Status, Supervisor},
    selftest::{self, SelfTest},
    splash,
};
use contract::{BoxFuture, ModelError, Planner, Reply, Request};
use hyper::Method;
use std::{collections::VecDeque, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::watch;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("no engine that can run this model is installed")]
    NoneInstalled,
    #[error("no engine could start the model. {0}")]
    AllFailed(String),
    /// Trying the other engine would not help, or would make things worse.
    #[error(transparent)]
    Start(StartError),
}

/// Engines worth trying for a model, best first. Splash in its fast mode took 0.56 s per text step against 2.49 s for
/// llama-server with the same weights on an M5, so it comes first wherever it runs.
pub fn order(hw: &Hardware, supported: &[EngineKind]) -> Vec<EngineKind> {
    [EngineKind::Splash, EngineKind::Llama]
        .into_iter()
        .filter(|e| supported.contains(e) && (*e != EngineKind::Splash || hw.runs_splash()))
        .collect()
}

/// Where the programs are. The app sets these to its bundled copies.
#[derive(Clone, Debug)]
pub struct Programs {
    pub guard: PathBuf,
    pub splash: Option<PathBuf>,
    pub llama: Option<PathBuf>,
}

impl Programs {
    /// Use what Homebrew installed. For development.
    pub fn homebrew(guard: PathBuf) -> Self {
        let find =
            |name| Some(PathBuf::from("/opt/homebrew/bin").join(name)).filter(|p| p.is_file());
        Self {
            guard,
            splash: find("splash"),
            llama: find("llama-server"),
        }
    }

    fn get(&self, engine: EngineKind) -> Option<&PathBuf> {
        match engine {
            EngineKind::Splash => self.splash.as_ref(),
            EngineKind::Llama => self.llama.as_ref(),
        }
    }
}

pub struct Setup {
    pub programs: Programs,
    pub folders: Folders,
    pub model: ModelPaths,
    pub hardware: Hardware,
    /// Memory limit, context and flags for a Mac of this size.
    pub profile: Profile,
    pub mode: Mode,
    pub options: Options,
    /// How long the engine keeps the weights in memory without a request.
    pub idle_release: Duration,
    /// Replaces the standard self-test when set.
    pub self_test: Option<SelfTest>,
}

impl Setup {
    pub fn new(
        programs: Programs,
        folders: Folders,
        model: ModelPaths,
        hardware: Hardware,
        profile: Profile,
    ) -> Self {
        Self {
            programs,
            folders,
            model,
            hardware,
            profile,
            mode: Mode::default(),
            options: Options::default(),
            idle_release: Duration::from_secs(600),
            self_test: None,
        }
    }

    fn launch(&self, engine: EngineKind) -> Option<Launch> {
        let program = self.programs.get(engine)?;
        let (model, profile, folders) = (&self.model, &self.profile, &self.folders);
        Some(match engine {
            EngineKind::Splash => splash::launch(
                program,
                model,
                profile,
                self.mode,
                folders,
                self.idle_release,
            ),
            EngineKind::Llama => llama::launch(program, model, profile, folders, self.idle_release),
        })
    }
}

/// A running engine. This is the [`Planner`] the rest of the app uses.
///
/// If the engine gives up while running, the other one takes over by itself. Requests fail with `NotReady` until then.
/// Dropping this stops the engine too, but only [`Engine::stop`] waits for that.
pub struct Engine {
    current: watch::Receiver<Current>,
    status: watch::Receiver<Status>,
    stop: Arc<watch::Sender<bool>>,
}

/// The engine in use.
#[derive(Clone)]
struct Current {
    kind: EngineKind,
    client: watch::Receiver<Option<Client>>,
    /// Why better engines were passed over.
    fallback: Option<String>,
}

/// Starts engines one after the other. Each one gets a single chance.
struct Starter {
    guard: PathBuf,
    folders: Folders,
    options: Options,
    self_test: SelfTest,
    stop: Arc<watch::Sender<bool>>,
    /// Not tried yet, best first.
    launches: VecDeque<Launch>,
    problems: Vec<String>,
}

impl Starter {
    async fn next(&mut self) -> Result<(Supervisor, Current), EngineError> {
        while let Some(launch) = self.launches.pop_front() {
            let kind = launch.engine;
            let started = Supervisor::start(
                self.guard.clone(),
                launch,
                self.folders.clone(),
                self.options.clone(),
                self.self_test.clone(),
                self.stop.subscribe(),
            );
            match started.await {
                Ok(supervisor) => {
                    let current = Current {
                        kind,
                        client: supervisor.client(),
                        fallback: (!self.problems.is_empty()).then(|| self.problems.join(" ")),
                    };
                    return Ok((supervisor, current));
                }
                Err(
                    e @ (StartError::Stuck
                    | StartError::InUse
                    | StartError::Stopped
                    | StartError::UnsafeFolder { .. }
                    | StartError::PathTooLong(_)),
                ) => return Err(EngineError::Start(e)),
                Err(e) => self.give_up_on(kind, &e.to_string()),
            }
        }
        Err(EngineError::AllFailed(self.problems.join(" ")))
    }

    fn give_up_on(&mut self, kind: EngineKind, why: &str) {
        tracing::warn!(engine = %kind, "cannot use this engine: {why}");
        self.problems.push(format!("{kind}: {why}."));
    }

    /// Passes on what happens to the running engine, and moves on to the next one when it gives up.
    async fn keep(
        mut self,
        mut supervisor: Supervisor,
        current: &watch::Sender<Current>,
        status: &watch::Sender<Status>,
    ) -> Status {
        loop {
            let mut updates = supervisor.status();
            let last = loop {
                let now = updates.borrow_and_update().clone();
                if matches!(now, Status::Failed { .. } | Status::Stopped) {
                    break now;
                }
                status.send_replace(now.clone());
                if updates.changed().await.is_err() {
                    break now;
                }
            };
            let Status::Failed { reason } = &last else {
                return last;
            };
            if self.launches.is_empty() || *self.stop.borrow() {
                return last;
            }
            let kind = current.borrow().kind;
            self.give_up_on(kind, reason);
            status.send_replace(Status::Restarting { attempt: 1 });
            match self.next().await {
                Ok((next, about)) => {
                    supervisor = next;
                    current.send_replace(about);
                }
                Err(EngineError::Start(StartError::Stopped)) => return Status::Stopped,
                Err(EngineError::Start(StartError::Stuck)) => return Status::Stuck,
                Err(e) => {
                    return Status::Failed {
                        reason: e.to_string(),
                    };
                }
            }
        }
    }
}

impl Engine {
    /// Start the best engine that passes the self-test. Only one engine runs at a time.
    pub async fn start(setup: Setup) -> Result<Self, EngineError> {
        let launches: VecDeque<_> = order(&setup.hardware, &setup.model.engines)
            .into_iter()
            .filter_map(|e| setup.launch(e))
            .collect();
        if launches.is_empty() {
            return Err(EngineError::NoneInstalled);
        }
        let stop = Arc::new(watch::channel(false).0);
        let mut starter = Starter {
            self_test: setup
                .self_test
                .unwrap_or_else(|| selftest::standard(&setup.model)),
            guard: setup.programs.guard,
            folders: setup.folders,
            options: setup.options,
            stop: stop.clone(),
            launches,
            problems: Vec::new(),
        };
        let (supervisor, about) = starter.next().await?;
        let (current_tx, current) = watch::channel(about);
        let (status_tx, status) = watch::channel(Status::Ready);
        tokio::spawn(async move {
            let last = starter.keep(supervisor, &current_tx, &status_tx).await;
            status_tx.send_replace(last);
        });
        Ok(Self {
            current,
            status,
            stop,
        })
    }

    /// The engine in use now. It changes if the first one gives up.
    pub fn kind(&self) -> EngineKind {
        self.current.borrow().kind
    }

    /// Why a preferred engine was passed over, if one was.
    pub fn fallback_reason(&self) -> Option<String> {
        self.current.borrow().fallback.clone()
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    fn client(&self) -> Result<Client, ModelError> {
        let client = self.current.borrow().client.borrow().clone();
        client.ok_or(ModelError::NotReady)
    }

    /// Free the weights now, for example under memory pressure. The next request loads them again.
    /// Returns `false` for llama-server, which can only do this by itself after its idle time.
    pub async fn release_memory(&self) -> Result<bool, ModelError> {
        if self.kind() != EngineKind::Splash {
            return Ok(false);
        }
        match self
            .client()?
            .quick(Method::POST, "/v1/memory/release")
            .await?
        {
            (200..=299, _) => Ok(true),
            (status, body) => Err(crate::wire::http_error(status, &body)),
        }
    }

    /// Stop the engine and wait until its memory is free. Others may still hold this engine as their planner;
    /// their requests then fail with `NotReady`.
    pub async fn stop(&self) -> Status {
        self.stop.send_replace(true);
        let mut status = self.status.clone();
        // The task holds the only sender, so an error means that it has ended.
        while status.changed().await.is_ok() {}
        match status.borrow().clone() {
            Status::Ready | Status::Restarting { .. } => Status::Failed {
                reason: "the supervisor task failed".into(),
            },
            last => last,
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}

impl Planner for Engine {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move { self.client()?.run(request, on_text).await })
    }
}
