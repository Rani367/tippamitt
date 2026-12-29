//! The last line of defence at quit: no child process outlives the app.
//! WebKit's helpers are started by macOS and are not our children, so they are never touched.

use std::time::{Duration, Instant};

fn list() -> Vec<i32> {
    let mut pids = [0i32; 256];
    let bytes = i32::try_from(size_of_val(&pids)).expect("small");
    // SAFETY: the buffer is valid for `bytes` bytes.
    let count =
        unsafe { libc::proc_listchildpids(libc::getpid(), pids.as_mut_ptr().cast(), bytes) };
    pids[..usize::try_from(count).unwrap_or(0).min(pids.len())]
        .iter()
        .copied()
        .filter(|p| *p > 0)
        .collect()
}

/// Collects a child that has ended. True if it is still running.
fn runs(pid: i32) -> bool {
    // SAFETY: `pid` is a direct child, or already collected by someone else, which returns -1.
    unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) == 0 }
}

/// Asks each child to end, and after `grace` makes it. Returns how many had to be ended by force.
pub fn end_all(grace: Duration) -> usize {
    let mut left = list();
    for pid in &left {
        // SAFETY: signals to our own direct children.
        unsafe { libc::kill(*pid, libc::SIGTERM) };
    }
    let deadline = Instant::now() + grace;
    loop {
        left.retain(|pid| runs(*pid));
        if left.is_empty() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for pid in &left {
        // SAFETY: as above. Collecting it keeps the process number from being reused before we return.
        unsafe {
            libc::kill(*pid, libc::SIGKILL);
            libc::waitpid(*pid, std::ptr::null_mut(), 0);
        }
    }
    left.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn polite_and_stubborn_children_both_end() {
        let polite = Command::new("/bin/sleep").arg("60").spawn().unwrap().id() as i32;
        let stubborn = Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; while :; do /bin/sleep 0.05; done"])
            .spawn()
            .unwrap()
            .id() as i32;
        std::thread::sleep(Duration::from_millis(200));
        assert!(list().contains(&polite) && list().contains(&stubborn));
        assert_eq!(end_all(Duration::from_millis(400)), 1);
        for pid in [polite, stubborn] {
            // SAFETY: signal 0 only asks whether the process exists.
            assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        }
        assert_eq!(end_all(Duration::ZERO), 0);
    }
}
