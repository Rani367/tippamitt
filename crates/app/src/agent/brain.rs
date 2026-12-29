//! The model in use: started when it is needed, one at a time, and stopped before the next one or the end of the app.

use super::{director::NoAnswer, lock};
use crate::{
    hub::Hub,
    types::{EngineState, EngineStatus},
};
use contract::{BoxFuture, ModelError, Planner, Reply, Request};
use engine::{
    Engine, EngineError, Hardware, Mode, ModelPaths, Profile, Setup, Status,
    launch::Folders,
    process::{Options, StartError},
    select::Programs,
};
use std::{
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::{runtime::Handle, sync::watch};

/// The app gives everything three seconds at the end, and the engine is only one part of that.
const GRACE: Duration = Duration::from_secs(2);

/// Everything one start needs.
#[derive(Clone, Debug)]
pub struct Order {
    pub model: ModelPaths,
    pub hardware: Hardware,
    pub profile: Profile,
    pub mode: Mode,
    pub folders: Folders,
}

/// Starts engines. Tests have one of their own.
pub trait Engines: Send + Sync {
    fn start(&self, order: Order) -> BoxFuture<'static, Result<Arc<dyn Running>, EngineError>>;
}

/// An engine that has passed its self-test.
pub trait Running: Planner {
    /// For example `Splash`.
    fn name(&self) -> String;
    fn status(&self) -> watch::Receiver<Status>;
    /// False if this engine cannot give its memory back while it runs.
    fn release_memory(&self) -> BoxFuture<'_, Result<bool, ModelError>>;
    /// Resolves when its memory is free.
    fn stop(&self) -> BoxFuture<'_, ()>;
}

/// Splash and llama-server as child processes.
pub struct System(pub Programs);

impl Engines for System {
    fn start(&self, order: Order) -> BoxFuture<'static, Result<Arc<dyn Running>, EngineError>> {
        let programs = self.0.clone();
        Box::pin(async move {
            let mut setup = Setup::new(
                programs,
                order.folders,
                order.model,
                order.hardware,
                order.profile,
            );
            setup.mode = order.mode;
            setup.options = Options {
                grace: GRACE,
                ..Options::default()
            };
            let engine = Engine::start(setup).await?;
            if let Some(why) = engine.fallback_reason() {
                tracing::warn!("using {} instead: {why}", engine.kind());
            }
            Ok(Arc::new(engine) as Arc<dyn Running>)
        })
    }
}

impl Running for Engine {
    fn name(&self) -> String {
        self.kind().to_string()
    }
    fn status(&self) -> watch::Receiver<Status> {
        Engine::status(self)
    }
    fn release_memory(&self) -> BoxFuture<'_, Result<bool, ModelError>> {
        Box::pin(Engine::release_memory(self))
    }
    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            Engine::stop(self).await;
        })
    }
}

/// What the person chose.
#[derive(Clone, Debug)]
pub struct Choice {
    pub name: String,
    pub order: Order,
}

struct State {
    choice: Option<Choice>,
    running: Option<Arc<dyn Running>>,
    /// The choice that the running engine was started for.
    runs_for: u64,
    status: EngineStatus,
    /// A start is under way.
    starting: bool,
    closed: bool,
}

pub struct Brain {
    me: Weak<Self>,
    engines: Arc<dyn Engines>,
    runtime: Handle,
    hub: Arc<Hub>,
    state: Mutex<State>,
    /// Held while an engine is started or stopped, so that two never share the memory.
    one_at_a_time: tokio::sync::Mutex<()>,
    /// Counts choices. A start for an older one is dropped, which ends its processes.
    choices: watch::Sender<u64>,
}

/// The name of the chosen model is the detail.
fn stopped(choice: Option<&str>) -> EngineStatus {
    EngineStatus {
        state: if choice.is_some() {
            EngineState::Stopped
        } else {
            EngineState::NoModel
        },
        name: String::new(),
        detail: choice.unwrap_or_default().into(),
    }
}

impl Brain {
    pub fn new(engines: Arc<dyn Engines>, runtime: Handle, hub: Arc<Hub>) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            engines,
            runtime,
            hub,
            state: Mutex::new(State {
                choice: None,
                running: None,
                runs_for: 0,
                status: stopped(None),
                starting: false,
                closed: false,
            }),
            one_at_a_time: tokio::sync::Mutex::default(),
            choices: watch::Sender::new(0),
        })
    }

    pub fn status(&self) -> EngineStatus {
        lock(&self.state).status.clone()
    }

    /// Why a request cannot be answered now and will not be soon. `None` while an engine runs or starts.
    pub fn no_answer(&self) -> Option<NoAnswer> {
        let state = lock(&self.state);
        match (&state.choice, state.status.state) {
            (None, _) => Some(NoAnswer::NoModel),
            (_, EngineState::Failed) => Some(NoAnswer::Engine(state.status.detail.clone())),
            _ => None,
        }
    }

    /// Use another model. Whatever ran before is stopped first. With `now` it starts at once, and otherwise with the
    /// first request.
    pub fn choose(&self, choice: Option<Choice>, now: bool) {
        self.set_choice(choice);
        let number = *self.choices.borrow();
        if let Some(me) = self.me.upgrade() {
            self.runtime.spawn(async move {
                // A request can be quicker than this, and has started the new one already.
                me.put_down(Some(number)).await;
                if now {
                    me.wake();
                }
            });
        }
    }

    /// Use no model any more. Resolves once a running engine has closed its files. One that is only starting is ended by
    /// its guard.
    pub async fn let_go(&self) {
        self.set_choice(None);
        self.put_down(None).await;
    }

    fn set_choice(&self, choice: Option<Choice>) {
        {
            let mut state = lock(&self.state);
            state.status = stopped(choice.as_ref().map(|c| c.name.as_str()));
            state.choice = choice;
            state.starting = false;
        }
        self.choices.send_modify(|n| *n += 1);
        self.tell();
    }

    /// Starts the chosen model unless it runs or starts already. A start that failed is tried again.
    pub fn wake(&self) {
        let number = *self.choices.borrow();
        let choice = {
            let mut state = lock(&self.state);
            if state.closed || state.starting || state.running.is_some() {
                return;
            }
            let Some(choice) = state.choice.clone() else {
                return;
            };
            state.starting = true;
            state.status = EngineStatus {
                state: EngineState::Starting,
                name: String::new(),
                detail: choice.name.clone(),
            };
            choice
        };
        self.tell();
        if let Some(me) = self.me.upgrade() {
            self.runtime
                .spawn(async move { me.bring_up(choice, number).await });
        }
    }

    async fn bring_up(self: Arc<Self>, choice: Choice, number: u64) {
        let _turn = self.one_at_a_time.lock().await;
        let mut choices = self.choices.subscribe();
        if *choices.borrow_and_update() != number {
            return;
        }
        let started = tokio::select! {
            // Dropping the start closes the engine's lifeline, and its guard ends it.
            _ = choices.changed() => return,
            started = self.engines.start(choice.order) => started,
        };
        let unwanted = {
            let mut state = lock(&self.state);
            if state.closed || *self.choices.borrow() != number {
                started.ok()
            } else {
                state.starting = false;
                match started {
                    Ok(engine) => {
                        state.status = EngineStatus {
                            state: EngineState::Ready,
                            name: engine.name(),
                            detail: choice.name.clone(),
                        };
                        self.runtime
                            .spawn(self.clone().follow(engine.clone(), choice.name));
                        state.running = Some(engine);
                        state.runs_for = number;
                    }
                    Err(e) => {
                        tracing::error!("the model did not start: {e}");
                        state.status = failed(&explain(&e));
                    }
                }
                None
            }
        };
        if let Some(engine) = unwanted {
            engine.stop().await;
        }
        self.tell();
    }

    /// Passes on what happens to a running engine until it is replaced or gives up.
    async fn follow(self: Arc<Self>, engine: Arc<dyn Running>, model: String) {
        let mut updates = engine.status();
        loop {
            let status = updates.borrow_and_update().clone();
            let has_ended = {
                let mut state = lock(&self.state);
                if !state
                    .running
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &engine))
                {
                    return;
                }
                let show = |state| EngineStatus {
                    state,
                    name: engine.name(),
                    detail: model.clone(),
                };
                state.status = match status {
                    Status::Ready => show(EngineState::Ready),
                    Status::Restarting { .. } => show(EngineState::Starting),
                    Status::Failed { reason } => {
                        tracing::error!("the engine gave up: {reason}");
                        failed("It stopped several times in a row.")
                    }
                    Status::Stuck => failed(STUCK),
                    Status::Stopped => stopped(Some(&model)),
                };
                let has_ended = matches!(
                    state.status.state,
                    EngineState::Failed | EngineState::Stopped
                );
                if has_ended {
                    state.running = None;
                }
                has_ended
            };
            self.tell();
            // Holding on to one that is over would keep whatever it still owns.
            if has_ended || updates.changed().await.is_err() {
                return;
            }
        }
    }

    /// macOS is short of memory. The weights come back by themselves with the next request.
    pub async fn release(&self, urgent: bool) {
        let Some(engine) = lock(&self.state).running.clone() else {
            return;
        };
        match engine.release_memory().await {
            Ok(true) => tracing::info!("gave the model's memory back"),
            Ok(false) if urgent => self.put_down(None).await,
            Ok(false) => {}
            Err(e) => tracing::warn!("the memory was not released: {e}"),
        }
    }

    /// Stops the engine and waits until its memory is free. The choice stays, and so does an engine for
    /// the choice `newest` or a later one.
    async fn put_down(&self, newest: Option<u64>) {
        let _turn = self.one_at_a_time.lock().await;
        let running = {
            let mut state = lock(&self.state);
            if newest.is_some_and(|n| state.runs_for >= n) && state.running.is_some() {
                return;
            }
            let running = state.running.take();
            if let (Some(_), Some(choice), false) = (&running, &state.choice, state.starting) {
                state.status = stopped(Some(&choice.name));
            }
            running
        };
        if let Some(engine) = running {
            engine.stop().await;
            self.tell();
        }
    }

    /// For the end of the app.
    pub async fn close(&self) {
        lock(&self.state).closed = true;
        self.choices.send_modify(|n| *n += 1);
        self.put_down(None).await;
    }

    fn tell(&self) {
        self.hub.engine(self.status());
    }
}

impl Planner for Brain {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            let running = lock(&self.state).running.clone();
            if let Some(engine) = running {
                return engine.run(request, on_text).await;
            }
            if self.no_answer().is_some() {
                return Err(ModelError::Rejected("no model is running".into()));
            }
            self.wake();
            Err(ModelError::NotReady)
        })
    }
}

const STUCK: &str =
    "Its old process hangs inside macOS and still holds the memory. Restart your Mac.";

fn failed(detail: &str) -> EngineStatus {
    EngineStatus {
        state: EngineState::Failed,
        name: String::new(),
        detail: detail.into(),
    }
}

/// For the person. The engine's own words are in the log.
fn explain(error: &EngineError) -> String {
    match error {
        EngineError::NoneInstalled => {
            "This copy of Tippamitt has no engine that can run it on this Mac.".into()
        }
        EngineError::Start(StartError::InUse) => {
            "Another copy of Tippamitt is using a model. Quit that one first.".into()
        }
        EngineError::Start(StartError::Stuck) => STUCK.into(),
        EngineError::Start(StartError::Stopped) => "It was stopped while it started.".into(),
        EngineError::AllFailed(_) => {
            "It ended while it was starting. Close other large apps and try again.".into()
        }
        EngineError::Start(e) => format!("{e}."),
    }
}
