//! Notices that something on the screen changes, without looking all the time.
//!
//! AppKit says when a value changes or a window opens, but not when a button appears. So there are three sources: what
//! apps report themselves, a small stream of the window that tells when anything is drawn, and a look now and then.
//! Nobody here reads a window. That is up to whoever is told.

mod downloads;
mod eyes;
mod observe;
mod stream;
mod teller;

use crate::{apps, control::Control, lock, process::ProcessId, protected};
use contract::{ControlError, Tell, Watched};
use eyes::Eyes;
use std::sync::{Arc, Mutex};
use teller::Teller;

/// Everything that is watched. Costs nothing while that is nothing.
pub(crate) struct Watcher {
    inner: Arc<Mutex<Inner>>,
    is_locked: fn() -> bool,
}

impl Default for Watcher {
    fn default() -> Self {
        Self {
            inner: Arc::default(),
            is_locked: protected::screen_is_locked,
        }
    }
}

#[derive(Default)]
struct Inner {
    last: u64,
    windows: usize,
    /// One thread for all windows. It is there only while there is something to see.
    eyes: Option<Eyes>,
}

/// A window, or only its app when the window server does not know it.
#[derive(Clone, Copy, Debug)]
struct Subject {
    process: ProcessId,
    window: Option<u32>,
}

impl Watcher {
    /// Calls `tell` whenever something may have changed, until the result is dropped.
    pub fn watch(
        &self,
        control: &Control,
        what: Watched,
        tell: Tell,
    ) -> Result<Box<dyn Send>, ControlError> {
        match what {
            Watched::Downloads => Ok(Box::new(downloads::watch(tell)?)),
            Watched::Window(window) => {
                let id = control.windows.lookup(window)?;
                let app = apps::info(id.process.pid).ok_or_else(|| ControlError::NotFound {
                    what: format!("window {window}"),
                })?;
                control.reachable(app)?;
                let subject = Subject {
                    process: id.process,
                    window: id.id,
                };
                Ok(Box::new(self.look_at(subject, tell)?))
            }
        }
    }

    fn look_at(&self, subject: Subject, tell: Tell) -> Result<Looking, ControlError> {
        let teller = Teller::new(tell);
        let mut inner = lock(&self.inner);
        inner.last += 1;
        let id = inner.last;
        let eyes = match inner.eyes.take() {
            Some(eyes) => eyes,
            None => Eyes::open(self.is_locked)?,
        };
        eyes.follow(id, subject, teller.clone());
        inner.eyes = Some(eyes);
        inner.windows += 1;
        Ok(Looking {
            id,
            teller,
            inner: self.inner.clone(),
        })
    }
}

/// Ends the watch of one window when it is dropped.
struct Looking {
    id: u64,
    teller: Arc<Teller>,
    inner: Arc<Mutex<Inner>>,
}

impl Drop for Looking {
    fn drop(&mut self) {
        self.teller.hush();
        let mut inner = lock(&self.inner);
        inner.windows -= 1;
        if inner.windows == 0 {
            // The thread ends by itself. Waiting for it here could mean waiting for a slow app.
            inner.eyes = None;
        } else if let Some(eyes) = &inner.eyes {
            eyes.forget(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Notice;
    use std::{
        process::{Child, Command},
        sync::mpsc,
        time::Duration,
    };

    /// A process without a window or an interface, so nobody else's app is asked anything.
    fn sleeper() -> (Child, Subject) {
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let process = ProcessId::of(child.id() as i32).unwrap();
        let subject = Subject {
            process,
            window: None,
        };
        (child, subject)
    }

    fn end(mut child: Child) {
        child.kill().unwrap();
        child.wait().unwrap();
    }

    /// Whether this Mac is locked while the tests run must not matter.
    fn watcher() -> Watcher {
        Watcher {
            is_locked: || false,
            ..Watcher::default()
        }
    }

    fn told() -> (Tell, mpsc::Receiver<Notice>) {
        let (send, receive) = mpsc::channel();
        let tell = Box::new(move |n| {
            let _ = send.send(n);
        });
        (tell, receive)
    }

    #[test]
    fn a_look_comes_now_and_then_even_if_nothing_is_reported() {
        let watcher = watcher();
        let (child, subject) = sleeper();
        let (tell, notices) = told();
        let looking = watcher.look_at(subject, tell).unwrap();
        assert_eq!(
            notices.recv_timeout(Duration::from_secs(4)),
            Ok(Notice::Changed)
        );
        drop(looking);
        assert!(lock(&watcher.inner).eyes.is_none(), "nothing runs any more");
        while notices.try_recv().is_ok() {}
        assert!(
            notices.recv_timeout(Duration::from_millis(2300)).is_err(),
            "nobody is told after the end"
        );
        end(child);
    }

    #[test]
    fn behind_the_lock_screen_nobody_is_told_to_look() {
        let watcher = Watcher {
            is_locked: || true,
            ..Watcher::default()
        };
        let (child, subject) = sleeper();
        let (tell, notices) = told();
        let looking = watcher.look_at(subject, tell).unwrap();
        assert!(notices.recv_timeout(Duration::from_millis(500)).is_err());
        drop(looking);
        end(child);
    }

    #[test]
    fn an_app_that_quits_is_reported_once() {
        let watcher = watcher();
        let (child, subject) = sleeper();
        let (tell, notices) = told();
        let looking = watcher.look_at(subject, tell).unwrap();
        end(child);
        let all: Vec<Notice> =
            std::iter::from_fn(|| notices.recv_timeout(Duration::from_millis(2600)).ok()).collect();
        assert_eq!(all.last(), Some(&Notice::Gone));
        assert_eq!(all.iter().filter(|n| **n == Notice::Gone).count(), 1);
        drop(looking);
    }

    #[test]
    fn one_thread_serves_all_and_stays_while_one_is_left() {
        let watcher = watcher();
        let (child, subject) = sleeper();
        let (tell, notices) = told();
        let first = watcher.look_at(subject, tell).unwrap();
        let (tell, _others) = told();
        let second = watcher.look_at(subject, tell).unwrap();
        drop(second);
        assert!(lock(&watcher.inner).eyes.is_some());
        assert_eq!(
            notices.recv_timeout(Duration::from_secs(4)),
            Ok(Notice::Changed)
        );
        drop(first);
        assert!(lock(&watcher.inner).eyes.is_none());
        end(child);
    }
}
