//! Keeps one engine process running and never lets it outlive the app.

pub mod guard;
pub mod log;
pub mod record;

use crate::{
    EngineKind,
    client::{Client, Timeouts},
    launch::{Folders, Launch, MODEL_NAME},
    selftest::SelfTest,
};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use guard::Order;
use hyper::Method;
use log::EngineLog;
use record::{Identity, Reaped, Record, reap};
use serde::Serialize;
use std::{
    fs::{self, DirBuilder, File, Permissions, TryLockError},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::{
    process::{Child, ChildStdin, Command},
    sync::watch,
    task::JoinSet,
    time::{Instant, MissedTickBehavior, interval, sleep, timeout},
};

/// macOS allows 104 bytes including the final NUL.
const MAX_SOCKET_PATH: usize = 103;
const RECORD_FILE: &str = "engine.json";
const LOCK_FILE: &str = "engine.lock";
/// Passed on to the engine. Everything else, such as tokens, proxies and `LLAMA_ARG_*`, stays out.
const KEPT_ENV: [&str; 6] = ["HOME", "USER", "LOGNAME", "TMPDIR", "LANG", "LC_ALL"];

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the folder {path} is not safe to use: {problem}", path = .path.display())]
    UnsafeFolder {
        path: PathBuf,
        problem: &'static str,
    },
    #[error("the path {0} is too long for a socket")]
    PathTooLong(PathBuf),
    #[error("cannot prepare the engine: {0}")]
    Io(#[from] io::Error),
    #[error("the engine is already running, here or in another copy of the app")]
    InUse,
    /// The process cannot be killed and still holds its memory. Starting another would exhaust the Mac.
    #[error("the engine is stuck inside macOS, and only a restart of the Mac can clear it")]
    Stuck,
    #[error("the engine stopped while starting (exit code {code:?}): {log}")]
    Exited { code: Option<i32>, log: String },
    #[error("the engine was not ready after {0:?}")]
    TooSlow(Duration),
    #[error("the engine failed its self-test: {0}")]
    SelfTest(String),
    #[error("stopped")]
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    Ready,
    /// It exited and will be started again.
    Restarting {
        attempt: u32,
    },
    /// It will not be started again by itself.
    Failed {
        reason: String,
    },
    /// Only a restart of the Mac helps. Do not start another engine.
    Stuck,
    Stopped,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Time an engine gets to stop by itself before it is killed.
    pub grace: Duration,
    /// Pause before each restart. Running out of entries means giving up.
    pub backoff: Vec<Duration>,
    /// Running this long clears earlier failures.
    pub healthy_after: Duration,
    pub poll_ready: Duration,
    pub check_health: Duration,
    /// This many health checks in a row without any answer mean that the engine hangs. It is then killed and started
    /// again.
    pub missed_checks: u32,
    pub timeouts: Timeouts,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            grace: Duration::from_secs(10),
            backoff: [500, 1000, 2000, 4000, 8000]
                .map(Duration::from_millis)
                .to_vec(),
            healthy_after: Duration::from_secs(60),
            poll_ready: Duration::from_millis(150),
            check_health: Duration::from_secs(10),
            missed_checks: 3,
            timeouts: Timeouts::default(),
        }
    }
}

/// Follows a running engine. The engine ends when `true` is sent on the channel it was started with, or when that
/// channel closes. The status channel closes once the engine's memory is free.
pub struct Supervisor {
    status: watch::Receiver<Status>,
    client: watch::Receiver<Option<Client>>,
}

impl Supervisor {
    /// Start the engine and run the self-test once. Fails after one attempt, so that the caller can try another
    /// engine at once. Later crashes are handled with restarts.
    pub async fn start(
        guard: PathBuf,
        launch: Launch,
        folders: Folders,
        options: Options,
        self_test: SelfTest,
        stopping: watch::Receiver<bool>,
    ) -> Result<Self, StartError> {
        prepare_run_folder(&folders.run, &launch.socket)?;
        let plan = Plan {
            _claim: claim(&folders.run, options.grace * 2).await?,
            guard,
            launch,
            folders,
            options,
            stopping,
        };
        let running = plan.start().await?;
        let result = tokio::select! {
            result = self_test(running.client.clone()) => result.map_err(StartError::SelfTest),
            () = plan.asked_to_stop() => Err(StartError::Stopped),
        };
        if let Err(problem) = result {
            running.stop(&plan).await?;
            return Err(problem);
        }
        let (status_tx, status) = watch::channel(Status::Ready);
        let (client_tx, client) = watch::channel(Some(running.client.clone()));
        tokio::spawn(async move {
            let last = plan.supervise(running, &status_tx, &client_tx).await;
            client_tx.send_replace(None);
            // Lets go of the run folder before `stop` returns, so that the next engine can start at once.
            drop(plan);
            status_tx.send_replace(last);
        });
        Ok(Self { status, client })
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }

    /// `None` while the engine is not ready.
    pub fn client(&self) -> watch::Receiver<Option<Client>> {
        self.client.clone()
    }
}

struct Plan {
    /// Keeps every other supervisor out of the run folder, in this app and in other copies of it.
    _claim: File,
    guard: PathBuf,
    launch: Launch,
    folders: Folders,
    options: Options,
    stopping: watch::Receiver<bool>,
}

struct Running {
    guard: Child,
    /// Closing it asks the guard to stop the engine.
    lifeline: ChildStdin,
    client: Client,
    log: Arc<EngineLog>,
    readers: JoinSet<()>,
}

enum End {
    Exited(Option<i32>),
    /// It runs but answers nothing.
    Hung,
    Stuck,
    Asked,
}

impl Plan {
    /// Resolves when a stop is asked for, or when the supervisor is dropped.
    async fn asked_to_stop(&self) {
        let _ = self.stopping.clone().wait_for(|stop| *stop).await;
    }

    async fn supervise(
        &self,
        mut running: Running,
        status: &watch::Sender<Status>,
        client: &watch::Sender<Option<Client>>,
    ) -> Status {
        let mut failures = 0;
        loop {
            let since = Instant::now();
            client.send_replace(Some(running.client.clone()));
            status.send_replace(Status::Ready);
            let end = running.until_end(self).await;
            client.send_replace(None);
            let (code, mut reason) = match end {
                End::Asked => {
                    return if running.stop(self).await.is_ok() {
                        Status::Stopped
                    } else {
                        Status::Stuck
                    };
                }
                End::Stuck => {
                    status.send_replace(Status::Stuck);
                    self.asked_to_stop().await;
                    let _ = running.stop(self).await;
                    return Status::Stuck;
                }
                End::Hung => (None, "it stopped answering".to_owned()),
                End::Exited(code) => {
                    let shown = code.map_or("unknown".into(), |c| c.to_string());
                    (code, format!("it stopped unexpectedly (exit code {shown})"))
                }
            };
            tracing::warn!(engine = %self.launch.engine, "the engine failed: {reason}");
            // It may still run: because it hangs, or because only its guard died. Nothing else would ever end it.
            if running.stop(self).await.is_err() {
                return Status::Stuck;
            }
            if since.elapsed() >= self.options.healthy_after {
                failures = 0;
            }
            if code.is_some() && code == self.launch.gives_up_with {
                return Status::Failed { reason };
            }
            running = loop {
                let Some(pause) = self.options.backoff.get(failures) else {
                    return Status::Failed { reason };
                };
                failures += 1;
                status.send_replace(Status::Restarting {
                    attempt: failures as u32,
                });
                tokio::select! { () = sleep(*pause) => {}, () = self.asked_to_stop() => return Status::Stopped }
                match self.start().await {
                    Ok(running) => break running,
                    Err(StartError::Stopped) => return Status::Stopped,
                    Err(StartError::Stuck) => return Status::Stuck,
                    Err(e) => reason = e.to_string(),
                }
            };
        }
    }

    /// Start once and wait until the engine answers.
    async fn start(&self) -> Result<Running, StartError> {
        let launch = &self.launch;
        prepare_run_folder(&self.folders.run, &launch.socket)?;
        let record = self.folders.run.join(RECORD_FILE);
        match reap(&record, self.options.grace).await {
            Reaped::InUse => return Err(StartError::InUse),
            Reaped::Stuck => return Err(StartError::Stuck),
            Reaped::Stopped => tracing::info!("stopped an engine left over from an earlier run"),
            Reaped::Nothing => {}
        }
        remove_socket(&launch.socket)?;
        fs::create_dir_all(&self.folders.data)?;

        let key = random_key()?;
        let log = Arc::new(EngineLog::open(&self.folders.log, &key)?);
        let owner = Identity::current()
            .ok_or_else(|| io::Error::other("this process cannot be identified"))?;
        let order = Order {
            owner,
            record,
            grace: self.options.grace,
            program: launch.program.clone().into(),
            args: launch.args.clone(),
        };
        let mut guard = Command::new(&self.guard)
            .args(order.to_args())
            .env_clear()
            .envs(
                KEPT_ENV
                    .iter()
                    .filter_map(|name| Some((name, std::env::var_os(name)?))),
            )
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .envs(launch.env.iter().map(|(k, v)| (k, v)))
            .env(launch.key_env, &key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Ctrl+C in a developer's terminal must reach only the app.
            .process_group(0)
            .spawn()?;
        let (Some(lifeline), Some(stdout), Some(stderr)) =
            (guard.stdin.take(), guard.stdout.take(), guard.stderr.take())
        else {
            return Err(io::Error::other("the engine's pipes are missing").into());
        };
        let mut readers = JoinSet::new();
        let (out, err) = (log.clone(), log.clone());
        readers.spawn(async move { out.follow(stdout).await });
        readers.spawn(async move { err.follow(stderr).await });
        let client = Client::new(
            launch.engine,
            launch.socket.clone(),
            key,
            MODEL_NAME.into(),
            self.options.timeouts,
        );
        let mut running = Running {
            guard,
            lifeline,
            client,
            log,
            readers,
        };

        let problem = tokio::select! {
            ready = timeout(launch.ready_within, running.until_ready(self)) => match ready {
                Ok(Ok(())) => return Ok(running),
                Ok(Err(e)) => e,
                Err(_) => StartError::TooSlow(launch.ready_within),
            },
            () = self.asked_to_stop() => StartError::Stopped,
        };
        running.stop(self).await?;
        Err(problem)
    }
}

impl Running {
    async fn until_ready(&mut self, plan: &Plan) -> Result<(), StartError> {
        loop {
            if let Some(status) = self.guard.try_wait()? {
                // Let the readers take the last words from the pipes. A helper could hold a pipe open, so not forever.
                let _ = timeout(Duration::from_millis(500), async {
                    while self.readers.join_next().await.is_some() {}
                })
                .await;
                return Err(StartError::Exited {
                    code: status.code(),
                    log: self.log.tail(),
                });
            }
            if matches!(
                self.client.quick(Method::GET, plan.launch.ready_path).await,
                Ok((200, _))
            ) {
                return Ok(());
            }
            sleep(plan.options.poll_ready).await;
        }
    }

    async fn until_end(&mut self, plan: &Plan) -> End {
        tokio::select! {
            status = self.guard.wait() => End::Exited(status.ok().and_then(|s| s.code())),
            () = plan.asked_to_stop() => End::Asked,
            end = sick(&self.client, &plan.options) => end,
        }
    }

    /// Stop the engine and make sure it is gone.
    async fn stop(mut self, plan: &Plan) -> Result<(), StartError> {
        drop(self.lifeline);
        let patience = plan.options.grace + Duration::from_secs(5);
        let ended = timeout(patience, self.guard.wait()).await.is_ok();
        // Normally the guard has removed the record. If the guard itself was killed, the engine is still there.
        let reaped = reap(&plan.folders.run.join(RECORD_FILE), Duration::from_secs(1)).await;
        if !ended {
            let _ = self.guard.start_kill();
        }
        if reaped == Reaped::Stuck {
            Err(StartError::Stuck)
        } else {
            Ok(())
        }
    }
}

/// Resolves when the engine's health checks show that it will not recover by itself. Any answer counts as a sign of life,
/// because both engines report 503 while they load the weights again.
async fn sick(client: &Client, options: &Options) -> End {
    let mut ticks = interval(options.check_health);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut missed = 0;
    loop {
        ticks.tick().await;
        match client.quick(Method::GET, "/health").await {
            // Splash says so when its engine process ignores even SIGKILL.
            Ok((503, body))
                if client.engine() == EngineKind::Splash
                    && body.windows(19).any(|w| w == b"engine_exit_overdue") =>
            {
                return End::Stuck;
            }
            Ok(_) => missed = 0,
            Err(e) => {
                missed += 1;
                tracing::warn!(missed, "a health check got no answer: {e}");
                if missed >= options.missed_checks {
                    return End::Hung;
                }
            }
        }
    }
}

/// Two supervisors on one folder would each take the other's engine for a leftover and kill it, for ever.
/// The lock goes away with the process that holds it. Waits a little, because the engine before may be stopping.
async fn claim(folder: &Path, patience: Duration) -> Result<File, StartError> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(folder.join(LOCK_FILE))?;
    let deadline = Instant::now() + patience;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(e)) => return Err(e.into()),
            Err(TryLockError::WouldBlock) => {}
        }
        let another_app = Record::read(&folder.join(RECORD_FILE))
            .is_some_and(|r| Identity::current() != Some(r.owner) && r.owner.alive());
        if another_app || Instant::now() >= deadline {
            return Err(StartError::InUse);
        }
        sleep(Duration::from_millis(20)).await;
    }
}

/// 32 random bytes, new for every launch.
fn random_key() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("no random numbers are available"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The folder's mode is what keeps other users away from the socket, so it is checked on every start.
fn prepare_run_folder(folder: &Path, socket: &Path) -> Result<(), StartError> {
    if socket.as_os_str().as_bytes().len() > MAX_SOCKET_PATH {
        return Err(StartError::PathTooLong(socket.into()));
    }
    let unsafe_folder = |problem| {
        Err(StartError::UnsafeFolder {
            path: folder.into(),
            problem,
        })
    };
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let meta = fs::symlink_metadata(folder)?;
    if !meta.is_dir() {
        return unsafe_folder("it is a link, not a folder");
    }
    if meta.uid() != nix::unistd::geteuid().as_raw() {
        return unsafe_folder("it belongs to another user");
    }
    if meta.mode() & 0o077 != 0 {
        fs::set_permissions(folder, Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn remove_socket(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() || meta.file_type().is_symlink() => {
            fs::remove_file(path)
        }
        Ok(_) => Err(io::Error::other(
            "a file is in the place of the engine's socket",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_folder_is_private_or_refused() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("run");
        fs::create_dir(&run).unwrap();
        fs::set_permissions(&run, Permissions::from_mode(0o755)).unwrap();
        prepare_run_folder(&run, &run.join("e.sock")).unwrap();
        assert_eq!(fs::metadata(&run).unwrap().mode() & 0o777, 0o700);

        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&run, &link).unwrap();
        assert!(matches!(
            prepare_run_folder(&link, &link.join("e.sock")),
            Err(StartError::UnsafeFolder { .. })
        ));
        assert!(matches!(
            prepare_run_folder(&run, &run.join("x".repeat(120))),
            Err(StartError::PathTooLong(_))
        ));
    }

    #[test]
    fn keys_are_long_and_never_repeat() {
        let (a, b) = (random_key().unwrap(), random_key().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }

    #[test]
    fn only_sockets_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("e.sock");
        fs::write(&file, "keep me").unwrap();
        assert!(remove_socket(&file).is_err());
        assert!(file.exists());
        assert!(remove_socket(&dir.path().join("none")).is_ok());
    }
}
