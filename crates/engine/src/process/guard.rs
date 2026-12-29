//! Runs inside the small `engine-guard` process, between the app and an engine.
//!
//! macOS cannot tell a child that its parent died, so an app crash would leave 20 GB of model in memory. The
//! guard watches the app with kqueue and stops the engine when the app exits, for any reason. It also ends when
//! its standard input closes, which is how the app asks for a normal stop.

use super::record::{Identity, Record, signal, signal_group};
use nix::{
    errno::Errno,
    sys::{
        event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue},
        signal::{SaFlags, SigAction, SigHandler, SigSet, Signal, sigaction},
    },
};
use std::{
    ffi::OsString,
    io,
    os::unix::process::{CommandExt, ExitStatusExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// Exit code when the guard itself failed. Its error is on standard error.
pub const GUARD_FAILED: i32 = 125;
/// Time left for the engine once the guard itself is signalled. When the app quits, it gives its children one
/// second before it kills them, and an engine without its guard would run on for ever.
const HURRY: Duration = Duration::from_millis(500);
const STOP_SIGNALS: [Signal; 3] = [Signal::SIGTERM, Signal::SIGINT, Signal::SIGHUP];

#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error(
        "usage: engine-guard <owner pid> <owner start> <record file> <grace ms> <program> [arguments]"
    )]
    Usage,
    #[error("the app is already gone")]
    OwnerGone,
    #[error("cannot start the engine: {0}")]
    Spawn(io::Error),
    #[error("cannot record the engine: {0}")]
    Record(io::Error),
    #[error("cannot watch the app: {0}")]
    Watch(#[from] Errno),
}

/// What the app passes on the command line.
#[derive(Debug, PartialEq, Eq)]
pub struct Order {
    pub owner: Identity,
    pub record: PathBuf,
    pub grace: Duration,
    pub program: OsString,
    pub args: Vec<OsString>,
}

impl Order {
    pub fn to_args(&self) -> Vec<OsString> {
        let mut args = vec![
            self.owner.pid.to_string().into(),
            self.owner.started_us.to_string().into(),
            self.record.clone().into(),
            self.grace.as_millis().to_string().into(),
            self.program.clone(),
        ];
        args.extend(self.args.iter().cloned());
        args
    }

    pub fn from_args(args: impl IntoIterator<Item = OsString>) -> Result<Self, GuardError> {
        fn number<T: std::str::FromStr>(arg: Option<OsString>) -> Result<T, GuardError> {
            arg.and_then(|a| a.to_str()?.parse().ok())
                .ok_or(GuardError::Usage)
        }
        let mut args = args.into_iter();
        Ok(Self {
            owner: Identity {
                pid: number(args.next())?,
                started_us: number(args.next())?,
            },
            record: args.next().ok_or(GuardError::Usage)?.into(),
            grace: Duration::from_millis(number(args.next())?),
            program: args.next().ok_or(GuardError::Usage)?,
            args: args.collect(),
        })
    }
}

/// Start the engine, wait for it or for a reason to stop it, and return its exit code.
pub fn run(order: &Order) -> Result<i32, GuardError> {
    let queue = Kqueue::new()?;
    extern "C" fn ignore(_: libc::c_int) {}
    // A handler, not SIG_IGN, because the engine would inherit SIG_IGN and never hear SIGTERM.
    let quiet = SigAction::new(
        SigHandler::Handler(ignore),
        SaFlags::SA_RESTART,
        SigSet::empty(),
    );
    for signal in STOP_SIGNALS {
        // SAFETY: the handler does nothing, so it is safe to run at any point.
        unsafe { sigaction(signal, &quiet) }?;
        watch(
            &queue,
            signal as usize,
            EventFilter::EVFILT_SIGNAL,
            FilterFlag::empty(),
        )?;
    }
    watch(&queue, 0, EventFilter::EVFILT_READ, FilterFlag::empty())?;
    match watch(
        &queue,
        order.owner.pid as usize,
        EventFilter::EVFILT_PROC,
        FilterFlag::NOTE_EXIT,
    ) {
        Err(Errno::ESRCH) => return Err(GuardError::OwnerGone),
        other => other?,
    }
    // Checked after the watch is set, so that an exit in between is not missed.
    if !order.owner.alive() {
        return Err(GuardError::OwnerGone);
    }

    let mut engine = Command::new(&order.program)
        .args(&order.args)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(GuardError::Spawn)?;
    let result = supervise(&queue, order, &mut engine);
    if result.is_err() {
        signal_group(engine.id() as i32, Signal::SIGKILL);
        let _ = engine.wait();
    }
    // By now the app may have started another engine, whose record must stay.
    if Record::read(&order.record).is_some_and(|r| r.engine.pid == engine.id() as i32) {
        let _ = std::fs::remove_file(&order.record);
    }
    result
}

fn supervise(queue: &Kqueue, order: &Order, engine: &mut Child) -> Result<i32, GuardError> {
    let pid = engine.id() as i32;
    // An engine that has already exited has no identity and needs no record.
    if let Some(identity) = Identity::of(pid) {
        Record {
            engine: identity,
            owner: order.owner,
        }
        .write(&order.record)
        .map_err(GuardError::Record)?;
    }
    let mut exited = match watch(
        queue,
        pid as usize,
        EventFilter::EVFILT_PROC,
        FilterFlag::NOTE_EXIT,
    ) {
        Err(Errno::ESRCH) => true,
        other => other.map(|()| false)?,
    };
    let mut kill_at: Option<Instant> = None;
    while !exited {
        let timeout = kill_at.map(|at| {
            let left = at.saturating_duration_since(Instant::now());
            libc::timespec {
                tv_sec: left.as_secs() as libc::time_t,
                tv_nsec: libc::c_long::from(left.subsec_nanos()),
            }
        });
        let mut events = [KEvent::new(
            0,
            EventFilter::EVFILT_USER,
            EvFlags::empty(),
            FilterFlag::empty(),
            0,
            0,
        ); 4];
        let count = match queue.kevent(&[], &mut events, timeout) {
            Err(Errno::EINTR) => continue,
            other => other?,
        };
        exited = events[..count]
            .iter()
            .any(|e| e.filter() == Ok(EventFilter::EVFILT_PROC) && e.ident() == pid as usize);
        if exited {
            break;
        }
        let hurry = events[..count]
            .iter()
            .any(|e| e.filter() == Ok(EventFilter::EVFILT_SIGNAL));
        let patience = if hurry {
            HURRY.min(order.grace)
        } else {
            order.grace
        };
        if count > 0 && kill_at.is_none() {
            // Once only: a second SIGTERM makes Splash skip its clean-up.
            signal(pid, Signal::SIGTERM);
            kill_at = Some(Instant::now() + patience);
        } else if hurry {
            kill_at = kill_at.map(|at| at.min(Instant::now() + patience));
        } else if kill_at.is_some_and(|at| Instant::now() >= at) {
            signal_group(pid, Signal::SIGKILL);
            // Nothing stronger exists, so from here just wait for the exit.
            kill_at = Some(Instant::now() + Duration::from_secs(3600));
        }
    }
    // The engine is not reaped yet, so its group id cannot have been reused. End helpers it left behind.
    signal_group(pid, Signal::SIGKILL);
    let status = engine.wait().map_err(GuardError::Spawn)?;
    Ok(status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)))
}

fn watch(queue: &Kqueue, ident: usize, filter: EventFilter, what: FilterFlag) -> Result<(), Errno> {
    let change = KEvent::new(
        ident,
        filter,
        EvFlags::EV_ADD | EvFlags::EV_ONESHOT,
        what,
        0,
        0,
    );
    queue.kevent(&[change], &mut [], None).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_survive_the_command_line() {
        let order = Order {
            owner: Identity {
                pid: 12,
                started_us: 34,
            },
            record: "/a b/engine.json".into(),
            grace: Duration::from_millis(1500),
            program: "/bin/engine".into(),
            args: vec!["--model".into(), "x y".into()],
        };
        assert_eq!(Order::from_args(order.to_args()).unwrap(), order);
        assert!(matches!(
            Order::from_args(["12".into(), "x".into()]),
            Err(GuardError::Usage)
        ));
    }
}
