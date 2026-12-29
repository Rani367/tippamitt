//! The thread that watches windows. It sleeps until an app reports something, a stream ends, or it is time for a look.

use super::{Subject, Teller, observe::Ear, stream::Stream};
use crate::{ax::element::Element, permissions, windows};
use contract::{ControlError, Notice};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{
    CFRetained, CFRunLoop, CFRunLoopSource, CFRunLoopSourceContext, kCFRunLoopDefaultMode,
};
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

enum Order {
    Follow(u64, Subject, Arc<Teller>),
    Forget(u64),
}

/// Dropping it ends the thread.
pub(super) struct Eyes {
    orders: Option<mpsc::Sender<Order>>,
    knock: Knock,
}

impl Eyes {
    pub fn open(is_locked: fn() -> bool) -> Result<Self, ControlError> {
        let failed = |why: String| ControlError::Failed {
            message: format!("could not begin to watch: {why}"),
        };
        let (orders, inbox) = mpsc::channel();
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("eyes".into())
            .spawn(move || {
                let Some(knock) = Knock::on_this_thread() else {
                    return;
                };
                if send.send(knock.clone()).is_ok() {
                    watch(&inbox, &knock, is_locked);
                }
            })
            .map_err(|e| failed(e.to_string()))?;
        let knock = receive
            .recv()
            .map_err(|_| failed("macOS gave it no run loop".into()))?;
        Ok(Self {
            orders: Some(orders),
            knock,
        })
    }

    pub fn follow(&self, id: u64, subject: Subject, teller: Arc<Teller>) {
        self.order(Order::Follow(id, subject, teller));
    }

    pub fn forget(&self, id: u64) {
        self.order(Order::Forget(id));
    }

    fn order(&self, order: Order) {
        // Fails only if the thread has crashed, and then there is nothing left to end or to follow.
        if self.orders.as_ref().is_some_and(|o| o.send(order).is_err()) {
            tracing::error!("the watch over windows has ended unexpectedly");
        }
        self.knock.knock();
    }
}

impl Drop for Eyes {
    fn drop(&mut self) {
        self.orders = None;
        self.knock.knock();
    }
}

/// Wakes the thread from anywhere.
#[derive(Clone)]
pub(super) struct Knock {
    source: CFRetained<CFRunLoopSource>,
    run_loop: CFRetained<CFRunLoop>,
}

// SAFETY: signalling a source and waking a run loop are documented to work from every thread, and nothing else is done
// with either of them away from the thread that made them. Their reference counts are atomic.
unsafe impl Send for Knock {}
// SAFETY: as above.
unsafe impl Sync for Knock {}

impl Knock {
    fn on_this_thread() -> Option<Self> {
        unsafe extern "C-unwind" fn nothing(_: *mut c_void) {}
        let mut context = CFRunLoopSourceContext {
            version: 0,
            info: std::ptr::null_mut(),
            retain: None,
            release: None,
            copyDescription: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(nothing),
        };
        // SAFETY: the context is valid, is copied by the call, and holds no data.
        let source = unsafe { CFRunLoopSource::new(None, 0, &mut context) }?;
        let run_loop = CFRunLoop::current()?;
        // SAFETY: an immutable constant exported by CoreFoundation.
        run_loop.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        Some(Self { source, run_loop })
    }

    /// The run loop remembers it, also when it is not asleep yet.
    pub fn knock(&self) {
        self.source.signal();
        self.run_loop.wake_up();
    }
}

struct Watch {
    id: u64,
    subject: Subject,
    teller: Arc<Teller>,
    /// As its app knows it, to notice when it is closed. Many apps keep a closed window for later.
    element: Option<Element>,
    is_heard: bool,
    stream: Option<Stream>,
    rhythm: Rhythm,
}

fn watch(inbox: &mpsc::Receiver<Order>, knock: &Knock, is_locked: fn() -> bool) {
    let mut watches: Vec<Watch> = vec![];
    // One for each app, however many of its windows are watched.
    let mut ears: HashMap<i32, Ear> = HashMap::new();
    loop {
        loop {
            match inbox.try_recv() {
                Ok(Order::Follow(id, subject, teller)) => watches.push(Watch {
                    id,
                    subject,
                    teller,
                    element: subject.window.and_then(|id| element_of(subject, id)),
                    is_heard: false,
                    stream: None,
                    rhythm: Rhythm::new(Instant::now()),
                }),
                Ok(Order::Forget(id)) => watches.retain(|w| w.id != id),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        let next = autoreleasepool(|_| {
            let closed: Vec<Element> = ears.values().flat_map(Ear::closed).collect();
            watches.retain_mut(|w| w.look(Instant::now(), &closed, knock, is_locked));
            listen(&mut ears, &mut watches);
            watches.iter().map(|w| w.rhythm.next()).min()
        });
        let sleep = next.map_or(FAR, |t| t.saturating_duration_since(Instant::now()));
        // SAFETY: an immutable constant exported by CoreFoundation.
        let mode = unsafe { kCFRunLoopDefaultMode };
        autoreleasepool(|_| CFRunLoop::run_in_mode(mode, sleep.as_secs_f64(), true));
    }
}

fn element_of(subject: Subject, id: u32) -> Option<Element> {
    const MOST: usize = 200;
    let windows = Element::app(subject.process.pid).list("AXWindows", MOST);
    let mut windows = windows.ok()?.into_iter();
    windows.find(|w| w.window_id() == Some(id))
}

/// Hear every app that has a watched window, and no other.
fn listen(ears: &mut HashMap<i32, Ear>, watches: &mut [Watch]) {
    let mut tellers: HashMap<i32, Vec<Arc<Teller>>> = HashMap::new();
    for w in watches.iter() {
        let of_app = tellers.entry(w.subject.process.pid).or_default();
        of_app.push(w.teller.clone());
    }
    ears.retain(|pid, ear| {
        let of_app = tellers.get(pid).cloned().unwrap_or_default();
        let is_wanted = !of_app.is_empty();
        ear.set(of_app);
        is_wanted
    });
    for w in watches {
        let pid = w.subject.process.pid;
        if !ears.contains_key(&pid)
            && let Some(ear) = Ear::open(pid)
        {
            ears.insert(pid, ear);
        }
        if !w.is_heard
            && let Some(ear) = ears.get(&pid)
        {
            ear.set(tellers.get(&pid).cloned().unwrap_or_default());
            if let Some(element) = &w.element {
                ear.mind(element);
            }
            w.is_heard = true;
        }
    }
}

impl Watch {
    /// False once there is nothing left to watch.
    fn look(
        &mut self,
        now: Instant,
        closed: &[Element],
        knock: &Knock,
        is_locked: fn() -> bool,
    ) -> bool {
        let has_ended = self.stream.as_ref().is_some_and(Stream::has_ended);
        let is_due = self.rhythm.is_due(now);
        let is_closed = self.element.as_ref().is_some_and(|e| closed.contains(e));
        if is_closed || (is_due || has_ended) && self.is_gone() {
            self.teller.say(Notice::Gone);
            return false;
        }
        if has_ended {
            self.stream = None;
            self.rhythm.lost(now);
        }
        // Behind the lock screen apps report no windows, and nothing is drawn.
        if !is_due || is_locked() {
            if is_due {
                self.rhythm.looked(now, false);
            }
            return true;
        }
        if self.stream.is_none() && self.rhythm.may_try(now) {
            self.stream = self
                .subject
                .window
                .filter(|_| permissions::can_record_screen())
                .and_then(|id| Stream::start(id, self.teller.clone(), knock.clone()));
            if self.stream.is_none() {
                self.rhythm.lost(now);
            }
        }
        let is_seeing = self.stream.as_ref().is_some_and(Stream::is_seeing);
        self.rhythm.looked(now, is_seeing);
        self.teller.say(Notice::Changed);
        true
    }

    fn is_gone(&self) -> bool {
        let Subject { process, window } = self.subject;
        !process.is_alive() || window.is_some_and(|id| !windows::exists(id))
    }
}

const FAR: Duration = Duration::from_secs(3600);

/// When to look without being told to.
#[derive(Clone, Copy, Debug)]
struct Rhythm {
    next: Instant,
    /// When to try a stream again, and how long to wait after the next failure.
    retry: Instant,
    pause: Duration,
}

impl Rhythm {
    /// With nothing that tells of changes.
    const BLIND: Duration = Duration::from_secs(2);
    /// With a stream, in case something was missed.
    const SEEING: Duration = Duration::from_secs(30);

    fn new(now: Instant) -> Self {
        Self {
            next: now,
            retry: now,
            pause: Self::BLIND,
        }
    }

    fn next(&self) -> Instant {
        self.next
    }

    fn is_due(&self, now: Instant) -> bool {
        now >= self.next
    }

    fn looked(&mut self, now: Instant, is_seeing: bool) {
        self.next = now + if is_seeing { Self::SEEING } else { Self::BLIND };
        if is_seeing {
            self.pause = Self::BLIND;
        }
    }

    fn may_try(&self, now: Instant) -> bool {
        now >= self.retry
    }

    /// The stream ended or did not start. Look soon, and give it more time after each failure.
    fn lost(&mut self, now: Instant) {
        self.retry = now + self.pause;
        self.pause = (self.pause * 2).min(Self::SEEING);
        self.next = self.next.min(now + Self::BLIND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_stream_a_look_comes_every_two_seconds_and_with_one_rarely() {
        let start = Instant::now();
        let mut r = Rhythm::new(start);
        assert!(r.is_due(start) && r.may_try(start), "at once at first");
        r.looked(start, false);
        assert!(!r.is_due(start + Duration::from_millis(1900)));
        assert!(r.is_due(start + Duration::from_secs(2)));
        r.looked(start, true);
        assert!(!r.is_due(start + Duration::from_secs(29)));
        assert!(r.is_due(start + Duration::from_secs(30)));
    }

    #[test]
    fn a_stream_that_ends_is_looked_after_soon_and_tried_again_less_and_less() {
        let start = Instant::now();
        let mut r = Rhythm::new(start);
        r.looked(start, true);
        let mut now = start + Duration::from_secs(5);
        r.lost(now);
        assert!(r.is_due(now + Duration::from_secs(2)));
        let mut waits = vec![];
        for _ in 0..6 {
            waits.push((r.retry - now).as_secs());
            now = r.retry;
            assert!(r.may_try(now));
            r.lost(now);
        }
        assert_eq!(waits, [2, 4, 8, 16, 30, 30]);
        r.looked(now, true);
        r.lost(now);
        assert_eq!((r.retry - now).as_secs(), 2, "it had worked in between");
    }

    #[test]
    fn a_knock_before_the_sleep_is_not_lost() {
        let knock = Knock::on_this_thread().unwrap();
        knock.knock();
        let started = Instant::now();
        // SAFETY: an immutable constant exported by CoreFoundation.
        let mode = unsafe { kCFRunLoopDefaultMode };
        CFRunLoop::run_in_mode(mode, 2.0, true);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
