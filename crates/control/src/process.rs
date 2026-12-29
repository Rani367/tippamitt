//! Which process a pid means. A pid alone is not an identity, because macOS reuses them.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ProcessId {
    pub pid: i32,
    /// Start time in microseconds since 1970.
    started: u64,
}

impl ProcessId {
    pub fn of(pid: i32) -> Option<Self> {
        let size = size_of::<libc::proc_bsdinfo>();
        let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
        // SAFETY: the buffer is exactly one `proc_bsdinfo` and the kernel writes at most `size`.
        let written = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                info.as_mut_ptr().cast(),
                size as i32,
            )
        };
        if written != size as i32 {
            return None;
        }
        // SAFETY: the kernel filled the whole struct, and every field is a plain integer.
        let info = unsafe { info.assume_init() };
        Some(Self {
            pid,
            started: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
        })
    }

    pub fn is_alive(self) -> bool {
        Self::of(self.pid) == Some(self)
    }
}

pub(crate) fn executable_path(pid: i32) -> Option<PathBuf> {
    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the kernel writes at most `buffer.len()` bytes into `buffer`.
    let length =
        unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    let length = usize::try_from(length).ok().filter(|l| *l > 0)?;
    buffer.truncate(length);
    String::from_utf8(buffer).ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_pid_is_a_different_process() {
        let me = ProcessId::of(std::process::id() as i32).unwrap();
        assert!(me.is_alive());
        assert!(
            !ProcessId {
                started: me.started - 1,
                ..me
            }
            .is_alive()
        );
        assert_eq!(ProcessId::of(-1), None);
        assert_eq!(executable_path(me.pid), std::env::current_exe().ok());
    }
}
