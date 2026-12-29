//! Which engine is running and for whom, so that a later launch can clean up after a crash.

use nix::{
    errno::Errno,
    sys::signal::{Signal, kill, killpg},
    unistd::Pid,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    mem::MaybeUninit,
    path::Path,
    time::{Duration, Instant},
};

/// A process, told apart from a later one that reuses its pid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub pid: i32,
    pub started_us: u64,
}

impl Identity {
    /// `None` when there is no such process, or it is another user's.
    pub fn of(pid: i32) -> Option<Self> {
        let mut info = MaybeUninit::<libc::proc_bsdinfo>::zeroed();
        let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: the buffer is writable for `size` bytes, and all-zero bytes are a valid `proc_bsdinfo`.
        let info = unsafe {
            if libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                info.as_mut_ptr().cast(),
                size,
            ) != size
            {
                return None;
            }
            info.assume_init()
        };
        Some(Self {
            pid,
            started_us: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
        })
    }

    pub fn current() -> Option<Self> {
        Self::of(i32::try_from(std::process::id()).ok()?)
    }

    pub fn alive(&self) -> bool {
        Self::of(self.pid).as_ref() == Some(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Leads its own process group.
    pub engine: Identity,
    pub owner: Identity,
}

impl Record {
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let draft = path.with_extension("new");
        fs::write(&draft, serde_json::to_vec(self)?)?;
        fs::rename(draft, path)
    }

    /// An unreadable record is treated as absent: guessing at a pid could kill the wrong process.
    pub fn read(path: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reaped {
    Nothing,
    Stopped,
    /// Another running copy of the app owns the engine.
    InUse,
    /// It did not die even when killed. Only a restart of the Mac frees its memory.
    Stuck,
}

/// Stop an engine left behind by an app or guard that died.
pub async fn reap(path: &Path, grace: Duration) -> Reaped {
    let Some(record) = Record::read(path) else {
        return Reaped::Nothing;
    };
    if Identity::current() != Some(record.owner) && record.owner.alive() {
        return Reaped::InUse;
    }
    let mut result = Reaped::Nothing;
    // Only a verified engine is signalled. After a reboot, its old pid can lead someone else's group.
    if record.engine.alive() {
        signal(record.engine.pid, Signal::SIGTERM);
        let stopped = gone(&record.engine, grace).await;
        // Also ends helpers that outlived their leader, whose group id stays reserved while one of them runs.
        signal_group(record.engine.pid, Signal::SIGKILL);
        if !stopped && !gone(&record.engine, Duration::from_secs(5)).await {
            return Reaped::Stuck;
        }
        result = Reaped::Stopped;
    }
    let _ = fs::remove_file(path);
    result
}

async fn gone(process: &Identity, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while process.alive() {
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

pub(super) fn signal(pid: i32, signal: Signal) {
    // Pids 0 and 1 and negative ones address far more than one engine.
    if pid > 1 {
        log_failure(kill(Pid::from_raw(pid), signal));
    }
}

pub(super) fn signal_group(pgid: i32, signal: Signal) {
    if pgid > 1 {
        log_failure(killpg(Pid::from_raw(pgid), signal));
    }
}

fn log_failure(result: Result<(), Errno>) {
    if let Err(e) = result
        && e != Errno::ESRCH
    {
        tracing::warn!("cannot signal an engine process: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_pid_is_not_the_same_process() {
        let me = Identity::current().unwrap();
        assert!(me.alive());
        assert!(
            !Identity {
                started_us: me.started_us - 1,
                ..me
            }
            .alive()
        );
        assert_eq!(Identity::of(i32::MAX), None);
    }
}
