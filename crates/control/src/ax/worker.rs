//! One thread per app. A hung app blocks its own thread and nothing else.

use super::session::Session;
use crate::{lock, process::ProcessId};
use contract::{AppInfo, ControlError};
use objc2::rc::autoreleasepool;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering::SeqCst},
        mpsc,
    },
    time::{Duration, Instant},
};

type Job<S> = Box<dyn FnOnce(&mut S) + Send>;

const MAX_WORKERS: usize = 16;
const QUEUED: u8 = 0;
const RUNNING: u8 = 1;
const ABANDONED: u8 = 2;

/// How a job ended from the caller's point of view.
#[derive(Debug, PartialEq)]
pub(crate) enum Outcome<T> {
    Done(T),
    /// Gave up while the job was still queued. It will never run.
    NeverRan,
    /// Gave up while it was running. It may still finish.
    StillRunning,
}

impl<T> Outcome<Result<T, ControlError>> {
    /// For reads, where a late finish does no harm.
    pub fn or_hung(self, app: &str) -> Result<T, ControlError> {
        match self {
            Outcome::Done(result) => result,
            Outcome::NeverRan | Outcome::StillRunning => {
                Err(ControlError::AppHung { app: app.into() })
            }
        }
    }
}

struct Worker<S> {
    process: ProcessId,
    jobs: mpsc::Sender<Job<S>>,
    used: Instant,
}

/// `S` stays on its thread and never has to be `Send`.
pub(crate) struct Workers<S = Session> {
    by_pid: Mutex<HashMap<i32, Worker<S>>>,
}

impl<S: 'static> Workers<S> {
    pub fn new() -> Self {
        Self {
            by_pid: Mutex::default(),
        }
    }

    /// Run `job` on the app's thread and wait at most `patience`. `open` makes the state the first
    /// time this process is seen.
    pub fn call<T: Send + 'static>(
        &self,
        app: &AppInfo,
        patience: Duration,
        open: impl FnOnce(ProcessId) -> S + Send + 'static,
        job: impl FnOnce(&mut S) -> T + Send + 'static,
    ) -> Result<Outcome<T>, ControlError> {
        let gone = || ControlError::NotFound {
            what: app.name.clone(),
        };
        let process = ProcessId::of(app.pid).ok_or_else(gone)?;
        let (reply, answer) = mpsc::sync_channel(1);
        let state = Arc::new(AtomicU8::new(QUEUED));
        let shared = state.clone();
        let job: Job<S> = Box::new(move |s| {
            if shared
                .compare_exchange(QUEUED, RUNNING, SeqCst, SeqCst)
                .is_ok()
            {
                // Fails only when the caller has stopped waiting.
                let _ = reply.send(job(s));
            }
        });
        if self.sender(process, open)?.send(job).is_err() {
            // The thread died. The next call starts a new one.
            lock(&self.by_pid).remove(&process.pid);
            return Err(gone());
        }
        Ok(match answer.recv_timeout(patience) {
            Ok(value) => Outcome::Done(value),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                lock(&self.by_pid).remove(&process.pid);
                return Err(gone());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                match state.compare_exchange(QUEUED, ABANDONED, SeqCst, SeqCst) {
                    Ok(_) => Outcome::NeverRan,
                    Err(_) => answer
                        .try_recv()
                        .map_or(Outcome::StillRunning, Outcome::Done),
                }
            }
        })
    }

    /// Run `job` on the app's thread, whenever that is free.
    pub fn post(
        &self,
        app: &AppInfo,
        open: impl FnOnce(ProcessId) -> S + Send + 'static,
        job: impl FnOnce(&mut S) + Send + 'static,
    ) -> Result<(), ControlError> {
        let gone = || ControlError::NotFound {
            what: app.name.clone(),
        };
        let process = ProcessId::of(app.pid).ok_or_else(gone)?;
        self.sender(process, open)?
            .send(Box::new(job))
            .map_err(|_| {
                lock(&self.by_pid).remove(&process.pid);
                gone()
            })
    }

    fn sender(
        &self,
        process: ProcessId,
        open: impl FnOnce(ProcessId) -> S + Send + 'static,
    ) -> Result<mpsc::Sender<Job<S>>, ControlError> {
        let mut workers = lock(&self.by_pid);
        if let Some(worker) = workers
            .get_mut(&process.pid)
            .filter(|w| w.process == process)
        {
            worker.used = Instant::now();
            return Ok(worker.jobs.clone());
        }
        workers.retain(|_, w| w.process.is_alive());
        if workers.len() >= MAX_WORKERS
            && let Some(oldest) = workers
                .iter()
                .min_by_key(|(_, w)| w.used)
                .map(|(pid, _)| *pid)
        {
            workers.remove(&oldest);
        }
        let (jobs, queue) = mpsc::channel::<Job<S>>();
        std::thread::Builder::new()
            .name(format!("ax-{}", process.pid))
            .spawn(move || {
                let mut state = autoreleasepool(|_| open(process));
                // Ends when the worker is dropped from the table.
                for job in queue {
                    autoreleasepool(|_| job(&mut state));
                }
            })
            .map_err(|e| ControlError::Failed {
                message: format!("could not start a worker thread: {e}"),
            })?;
        workers.insert(
            process.pid,
            Worker {
                process,
                jobs: jobs.clone(),
                used: Instant::now(),
            },
        );
        Ok(jobs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    fn me() -> AppInfo {
        AppInfo {
            bundle_id: "test".into(),
            name: "Test".into(),
            pid: std::process::id() as i32,
        }
    }

    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn state_lives_on_between_calls_to_one_process() {
        let workers = Workers::<usize>::new();
        let opened = Arc::new(AtomicUsize::new(0));
        for expected in 1..=3 {
            let opened = opened.clone();
            let open = move |_| {
                opened.fetch_add(1, SeqCst);
                0
            };
            let got = workers
                .call(&me(), LONG, open, |n| {
                    *n += 1;
                    *n
                })
                .unwrap();
            assert_eq!(got, Outcome::Done(expected));
        }
        assert_eq!(opened.load(SeqCst), 1);
    }

    #[test]
    fn a_job_given_up_on_while_queued_never_runs() {
        let workers = Workers::<()>::new();
        let ran = Arc::new(AtomicBool::new(false));
        let short = Duration::from_millis(30);
        let slow = workers
            .call(
                &me(),
                short,
                |_| (),
                |()| std::thread::sleep(Duration::from_millis(200)),
            )
            .unwrap();
        assert_eq!(slow, Outcome::StillRunning);
        let flag = ran.clone();
        let queued = workers
            .call(&me(), short, |_| (), move |()| flag.store(true, SeqCst))
            .unwrap();
        assert_eq!(queued, Outcome::NeverRan);
        assert_eq!(
            workers.call(&me(), LONG, |_| (), |()| 7).unwrap(),
            Outcome::Done(7)
        );
        assert!(!ran.load(SeqCst));
    }

    #[test]
    fn a_job_that_nobody_waits_for_runs_after_the_others() {
        let workers = Workers::<()>::new();
        let (send, receive) = mpsc::channel();
        let first = send.clone();
        let slow = move |(): &mut ()| {
            std::thread::sleep(Duration::from_millis(50));
            let _ = first.send(1);
        };
        workers.post(&me(), |_| (), slow).unwrap();
        workers
            .post(
                &me(),
                |_| (),
                move |()| {
                    let _ = send.send(2);
                },
            )
            .unwrap();
        assert!(receive.try_recv().is_err(), "it does not wait");
        assert_eq!(receive.recv_timeout(LONG), Ok(1));
        assert_eq!(receive.recv_timeout(LONG), Ok(2));
    }

    #[test]
    fn a_dead_process_is_not_found() {
        let gone = AppInfo {
            pid: i32::MAX,
            ..me()
        };
        assert!(matches!(
            Workers::<()>::new().call(&gone, LONG, |_| (), |()| ()),
            Err(ControlError::NotFound { .. })
        ));
    }

    #[test]
    fn a_crashed_job_is_an_error_and_the_next_call_recovers() {
        let workers = Workers::<()>::new();
        assert!(
            workers
                .call(
                    &me(),
                    LONG,
                    |_| (),
                    |()| -> () { std::panic::resume_unwind(Box::new(())) }
                )
                .is_err()
        );
        assert_eq!(
            workers.call(&me(), LONG, |_| (), |()| 1).unwrap(),
            Outcome::Done(1)
        );
    }
}
