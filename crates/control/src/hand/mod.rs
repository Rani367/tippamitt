//! The only code that changes anything outside this process.
//!
//! [`Authority`] can only be made by consuming a [`Permit`], and every function that acts needs
//! one, so the compiler enforces "permit or nothing".

mod keys;
mod layout;
mod quartz;

pub(crate) use keys::{Chord, Mods, codes};
pub(crate) use layout::KeyMap;
pub(crate) use quartz::{OwnPosts, Quartz, pointer};

use crate::{
    ax::{Fault, element::Element},
    liveness::Liveness,
    lock,
};
use contract::{Button, ControlError, Epoch, Guard, Input, Point, Rect};
use policy::Permit;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

/// Proof that a permit was spent on the action being carried out.
#[derive(Debug)]
pub(crate) struct Authority {
    epoch: Epoch,
}

impl Authority {
    pub fn redeem(permit: Permit) -> (Input, Self) {
        let (input, epoch) = permit.redeem();
        (input, Self { epoch })
    }
}

/// One synthetic event.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stroke {
    /// `text` overrides what the key would type.
    Key {
        code: u16,
        mods: Mods,
        text: Option<char>,
        down: bool,
    },
    Move {
        at: Point,
    },
    Button {
        button: Button,
        at: Point,
        count: u8,
        down: bool,
    },
    /// Lines. Positive is up and left, as macOS counts.
    Wheel {
        at: Point,
        dx: i32,
        dy: i32,
    },
    Media {
        key: MediaKey,
        down: bool,
    },
    /// Put the person's pointer back after a system-wide click.
    Restore {
        at: Point,
    },
}

/// Keys that reach whichever app plays something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediaKey {
    PlayPause,
    Next,
    Previous,
}

/// Which key ends a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineBreak {
    /// Return alone sends the message in most chat apps, and Shift-Return is a line break there.
    ShiftReturn,
    /// In a document it begins a paragraph, and in a table the next row. Shift-Return would keep all of a story in one
    /// paragraph, so that a heading in it would take in everything.
    Return,
}

/// Who receives an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Route {
    /// Straight to one app. The person's pointer and keyboard are untouched.
    App {
        pid: i32,
        window: Option<(u32, Rect)>,
        in_front: bool,
    },
    /// Through the window server to whatever is there. Needs whole-Mac access.
    System,
}

/// Delivers events. Tests record them instead.
pub(crate) trait Sink: Send + Sync {
    fn post(&self, stroke: &Stroke, route: Route) -> Result<(), ControlError>;
    fn pointer(&self) -> Option<Point>;
}

/// Keys and buttons that are down right now, with the event that lets each one go.
pub(crate) struct Held {
    sink: Arc<dyn Sink>,
    next: AtomicU64,
    down: Mutex<Vec<(u64, Stroke, Route)>>,
}

impl Held {
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        Self {
            sink,
            next: AtomicU64::new(0),
            down: Mutex::default(),
        }
    }

    /// Post `down` and note how to let go of it, as one step. If `release_all` could run between
    /// the two, it would post the release first and the key would stay down for good.
    fn press(
        &self,
        admit: impl FnOnce() -> Result<(), ControlError>,
        down: &Stroke,
        release: Stroke,
        route: Route,
    ) -> Result<(u64, Result<(), ControlError>), ControlError> {
        let mut held = lock(&self.down);
        // Checked with the lock held, because a stop may have been letting go of keys until now.
        admit()?;
        let id = self.next.fetch_add(1, SeqCst);
        held.push((id, release, route));
        Ok((id, self.sink.post(down, route)))
    }

    /// Posts the release unless `release_all` already did.
    fn release(&self, id: u64) -> Result<(), ControlError> {
        let found = {
            let mut down = lock(&self.down);
            down.iter()
                .position(|(i, ..)| *i == id)
                .map(|at| down.remove(at))
        };
        found.map_or(Ok(()), |(_, stroke, route)| self.sink.post(&stroke, route))
    }

    pub fn release_all(&self) {
        for (_, stroke, route) in std::mem::take(&mut *lock(&self.down)) {
            if let Err(error) = self.sink.post(&stroke, route) {
                tracing::warn!(%error, "could not release a held key or button");
            }
        }
    }
}

/// Carries out one permitted action. Every effect checks the epoch immediately before it.
pub(crate) struct Hand {
    authority: Authority,
    live: Arc<Liveness>,
    held: Arc<Held>,
    deadline: Instant,
    acted: Arc<AtomicBool>,
}

const KEY_HOLD: Duration = Duration::from_millis(2);
/// Buttons enter a tracking loop on mouse down. A shorter press can end before the loop starts.
const BUTTON_HOLD: Duration = Duration::from_millis(20);
const BETWEEN_CLICKS: Duration = Duration::from_millis(60);
const BETWEEN_TICKS: Duration = Duration::from_millis(15);
/// Focus is confirmed again after this many characters.
const FOCUS_CHECK_EVERY: usize = 16;

impl Hand {
    pub fn new(
        authority: Authority,
        live: Arc<Liveness>,
        held: Arc<Held>,
        deadline: Instant,
    ) -> Self {
        Self {
            authority,
            live,
            held,
            deadline,
            acted: Arc::default(),
        }
    }

    /// Becomes true at the first effect. Until then a failure means nothing happened.
    pub fn acted(&self) -> Arc<AtomicBool> {
        self.acted.clone()
    }

    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Fails if the action may no longer continue. Changes nothing.
    pub fn admit(&self) -> Result<(), ControlError> {
        self.live.check(self.authority.epoch)?;
        if Instant::now() >= self.deadline {
            return Err(ControlError::Failed {
                message: "the action took too long".into(),
            });
        }
        Ok(())
    }

    fn begin_effect(&self) -> Result<&Authority, ControlError> {
        self.admit()?;
        self.acted.store(true, SeqCst);
        Ok(&self.authority)
    }

    /// Run any other effect, such as opening an app, under the same check.
    pub fn effect<T>(&self, act: impl FnOnce(&Authority) -> T) -> Result<T, ControlError> {
        self.begin_effect().map(act)
    }

    pub fn perform(&self, e: &Element, action: &str) -> Result<Result<(), Fault>, ControlError> {
        self.effect(|a| e.perform(a, action))
    }

    pub fn set_flag(
        &self,
        e: &Element,
        attribute: &str,
        value: bool,
    ) -> Result<Result<(), Fault>, ControlError> {
        self.effect(|a| e.set_flag(a, attribute, value))
    }

    pub fn set_text(
        &self,
        e: &Element,
        attribute: &str,
        value: &str,
    ) -> Result<Result<(), Fault>, ControlError> {
        self.effect(|a| e.set_text(a, attribute, value))
    }

    pub fn set_range(
        &self,
        e: &Element,
        attribute: &str,
        location: usize,
        length: usize,
    ) -> Result<Result<(), Fault>, ControlError> {
        self.effect(|a| e.set_range(a, attribute, location, length))
    }

    fn post(&self, stroke: &Stroke, route: Route) -> Result<(), ControlError> {
        self.begin_effect()?;
        self.held.sink.post(stroke, route)
    }

    /// Down, wait, up. The release is posted even when the epoch changes in between.
    fn press(
        &self,
        down: Stroke,
        up: Stroke,
        route: Route,
        hold: Duration,
    ) -> Result<(), ControlError> {
        let admit = || self.begin_effect().map(drop);
        let (id, pressed) = self.held.press(admit, &down, up, route)?;
        std::thread::sleep(hold);
        let released = self.held.release(id);
        pressed.and(released)
    }

    pub fn key(&self, code: u16, mods: Mods, route: Route) -> Result<(), ControlError> {
        let down = Stroke::Key {
            code,
            mods,
            text: None,
            down: true,
        };
        // Background Catalyst apps keep a key held when its release still carries Command.
        let up = Stroke::Key {
            code,
            mods: Mods { cmd: false, ..mods },
            text: None,
            down: false,
        };
        self.press(down, up, route, KEY_HOLD)
    }

    pub fn media_key(&self, key: MediaKey) -> Result<(), ControlError> {
        let stroke = |down| Stroke::Media { key, down };
        self.press(stroke(true), stroke(false), Route::System, KEY_HOLD)
    }

    /// `still_focused` guards against typing the rest into another field.
    pub fn type_text(
        &self,
        text: &str,
        route: Route,
        line_break: LineBreak,
        still_focused: &dyn Fn() -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        for (i, c) in text.chars().enumerate() {
            if i % FOCUS_CHECK_EVERY == 0 {
                still_focused()?;
            }
            if c == '\n' {
                let mods = Mods {
                    shift: line_break == LineBreak::ShiftReturn,
                    ..Mods::default()
                };
                self.key(codes::RETURN, mods, route)?;
                continue;
            }
            if c == '\t' && line_break == LineBreak::Return {
                // A tab as a letter would stand in the cell. The key leads to the next one.
                self.key(codes::TAB, Mods::default(), route)?;
                continue;
            }
            let stroke = |down| Stroke::Key {
                code: 0,
                mods: Mods::default(),
                text: Some(c),
                down,
            };
            self.press(stroke(true), stroke(false), route, KEY_HOLD)?;
        }
        Ok(())
    }

    /// `still_there` runs after the pointer event and right before the first press, because
    /// hovering can put something else under the point.
    pub fn click(
        &self,
        at: Point,
        button: Button,
        count: u8,
        route: Route,
        still_there: &dyn Fn() -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let pointer = self.held.sink.pointer().filter(|_| route == Route::System);
        let result = self.click_pairs(at, button, count, route, still_there);
        if let Some(at) = pointer {
            // Runs even after a stop, since it only undoes what we did to the person's pointer.
            self.held.sink.post(&Stroke::Restore { at }, route)?;
        }
        result
    }

    fn click_pairs(
        &self,
        at: Point,
        button: Button,
        count: u8,
        route: Route,
        still_there: &dyn Fn() -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        self.post(&Stroke::Move { at }, route)?;
        std::thread::sleep(BUTTON_HOLD);
        still_there()?;
        for n in 1..=count.clamp(1, 3) {
            if n > 1 {
                std::thread::sleep(BETWEEN_CLICKS);
            }
            let stroke = |down| Stroke::Button {
                button,
                at,
                count: n,
                down,
            };
            self.press(stroke(true), stroke(false), route, BUTTON_HOLD)?;
        }
        Ok(())
    }

    pub fn scroll(
        &self,
        at: Point,
        dx: i32,
        dy: i32,
        ticks: u32,
        route: Route,
    ) -> Result<(), ControlError> {
        self.post(&Stroke::Move { at }, route)?;
        for _ in 0..ticks {
            std::thread::sleep(BETWEEN_TICKS);
            self.post(&Stroke::Wheel { at, dx, dy }, route)?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Records strokes and can interrupt work after a given number of them.
    #[derive(Default)]
    pub(crate) struct Recorder {
        pub strokes: Mutex<Vec<(Stroke, Route)>>,
        pub interrupt: Mutex<Option<(usize, Arc<Liveness>)>>,
    }

    impl Sink for Recorder {
        fn post(&self, stroke: &Stroke, route: Route) -> Result<(), ControlError> {
            let mut strokes = lock(&self.strokes);
            strokes.push((stroke.clone(), route));
            if let Some((after, live)) = &*lock(&self.interrupt)
                && strokes.len() == *after
            {
                live.stop();
            }
            Ok(())
        }
        fn pointer(&self) -> Option<Point> {
            Some(Point { x: 1.0, y: 2.0 })
        }
    }

    const APP: Route = Route::App {
        pid: 1,
        window: None,
        in_front: true,
    };

    pub(crate) fn hand(sink: &Arc<Recorder>) -> (Hand, Arc<Liveness>) {
        let live = Arc::new(Liveness::new());
        let authority = Authority {
            epoch: live.begin(),
        };
        let held = Arc::new(Held::new(sink.clone()));
        (
            Hand::new(
                authority,
                live.clone(),
                held,
                Instant::now() + Duration::from_secs(5),
            ),
            live,
        )
    }

    fn strokes(sink: &Recorder) -> Vec<Stroke> {
        lock(&sink.strokes).iter().map(|(s, _)| s.clone()).collect()
    }

    fn ok() -> Result<(), ControlError> {
        Ok(())
    }

    #[test]
    fn a_stop_during_typing_lets_go_of_the_key_and_sends_nothing_more() {
        let sink = Arc::new(Recorder::default());
        let (hand, live) = hand(&sink);
        *lock(&sink.interrupt) = Some((3, live));
        assert_eq!(
            hand.type_text("hello", APP, LineBreak::ShiftReturn, &ok),
            Err(ControlError::Cancelled)
        );
        let typed = strokes(&sink);
        assert_eq!(typed.len(), 4, "h down, h up, e down, e up");
        assert!(matches!(
            typed[3],
            Stroke::Key {
                text: Some('e'),
                down: false,
                ..
            }
        ));
        assert!(hand.acted().load(SeqCst));
    }

    #[test]
    fn stale_work_never_posts_anything() {
        let sink = Arc::new(Recorder::default());
        let (hand, live) = hand(&sink);
        live.take_over();
        assert_eq!(
            hand.click(Point::default(), Button::Left, 1, APP, &ok),
            Err(ControlError::UserTakeover)
        );
        assert_eq!(
            hand.key(1, Mods::default(), APP),
            Err(ControlError::UserTakeover)
        );
        assert_eq!(hand.effect(|_| ()), Err(ControlError::UserTakeover));
        assert!(strokes(&sink).is_empty());
        assert!(!hand.acted().load(SeqCst));
    }

    #[test]
    fn an_expired_deadline_stops_work_that_nobody_waits_for() {
        let sink = Arc::new(Recorder::default());
        let (mut hand, _live) = hand(&sink);
        hand.deadline = Instant::now();
        assert!(matches!(
            hand.scroll(Point::default(), 0, 1, 3, APP),
            Err(ControlError::Failed { .. })
        ));
        assert!(strokes(&sink).is_empty());
    }

    #[test]
    fn a_document_gets_paragraphs_and_a_table_gets_cells() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        hand.type_text("a\nb\tc", APP, LineBreak::Return, &ok)
            .unwrap();
        let keys: Vec<(u16, bool)> = strokes(&sink)
            .into_iter()
            .filter_map(|s| match s {
                Stroke::Key {
                    code,
                    mods,
                    text: None,
                    down: true,
                } => Some((code, mods.shift)),
                _ => None,
            })
            .collect();
        assert_eq!(keys, [(codes::RETURN, false), (codes::TAB, false)]);
    }

    #[test]
    fn line_breaks_are_never_a_bare_return() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        hand.type_text("a\nb", APP, LineBreak::ShiftReturn, &ok)
            .unwrap();
        let returns: Vec<_> = strokes(&sink)
            .into_iter()
            .filter(|s| {
                matches!(
                    s,
                    Stroke::Key {
                        code: codes::RETURN,
                        ..
                    }
                )
            })
            .collect();
        assert_eq!(returns.len(), 2);
        assert!(returns.iter().all(|s| matches!(
            s,
            Stroke::Key {
                mods: Mods { shift: true, .. },
                ..
            }
        )));
    }

    #[test]
    fn a_media_key_goes_down_and_up_system_wide() {
        let sink = Arc::new(Recorder::default());
        let (hand, live) = hand(&sink);
        hand.media_key(MediaKey::Next).unwrap();
        let stroke = |down| Stroke::Media {
            key: MediaKey::Next,
            down,
        };
        let expected = [
            (stroke(true), Route::System),
            (stroke(false), Route::System),
        ];
        assert_eq!(*lock(&sink.strokes), expected);
        live.stop();
        assert_eq!(hand.media_key(MediaKey::Next), Err(ControlError::Cancelled));
        assert_eq!(lock(&sink.strokes).len(), 2);
    }

    #[test]
    fn typing_stops_when_focus_moves() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        let checks = std::cell::Cell::new(0);
        let lost = || {
            checks.set(checks.get() + 1);
            if checks.get() > 1 {
                Err(ControlError::WindowChanged)
            } else {
                Ok(())
            }
        };
        assert_eq!(
            hand.type_text(&"x".repeat(40), APP, LineBreak::ShiftReturn, &lost),
            Err(ControlError::WindowChanged)
        );
        assert_eq!(strokes(&sink).len(), 2 * FOCUS_CHECK_EVERY);
    }

    #[test]
    fn double_click_counts_up_and_a_moved_target_is_not_pressed() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        hand.click(Point::default(), Button::Left, 2, APP, &ok)
            .unwrap();
        let counts: Vec<_> = strokes(&sink)
            .iter()
            .filter_map(|s| match s {
                Stroke::Button { count, down, .. } => Some((*count, *down)),
                _ => None,
            })
            .collect();
        assert_eq!(counts, [(1, true), (1, false), (2, true), (2, false)]);

        lock(&sink.strokes).clear();
        assert!(
            hand.click(Point::default(), Button::Left, 1, APP, &|| Err(
                ControlError::WindowChanged
            ))
            .is_err()
        );
        assert_eq!(
            strokes(&sink),
            [Stroke::Move {
                at: Point::default()
            }]
        );
    }

    #[test]
    fn a_system_click_gives_the_pointer_back_even_after_a_stop() {
        let sink = Arc::new(Recorder::default());
        let (hand, live) = hand(&sink);
        *lock(&sink.interrupt) = Some((1, live));
        assert_eq!(
            hand.click(
                Point { x: 9.0, y: 9.0 },
                Button::Left,
                1,
                Route::System,
                &ok
            ),
            Err(ControlError::Cancelled)
        );
        assert_eq!(
            strokes(&sink),
            [
                Stroke::Move {
                    at: Point { x: 9.0, y: 9.0 }
                },
                Stroke::Restore {
                    at: Point { x: 1.0, y: 2.0 }
                }
            ]
        );
    }

    #[test]
    fn release_all_lets_go_once_and_is_safe_when_nothing_is_held() {
        let sink = Arc::new(Recorder::default());
        let held = Held::new(sink.clone());
        held.release_all();
        let up = Stroke::Key {
            code: 1,
            mods: Mods::default(),
            text: None,
            down: false,
        };
        let down = Stroke::Move {
            at: Point::default(),
        };
        let (id, _) = held.press(ok, &down, up.clone(), APP).unwrap();
        held.release_all();
        held.release(id).unwrap();
        held.release_all();
        assert_eq!(strokes(&sink), [down, up]);
    }

    /// Lets go of everything from another thread, as a stop does, just as a key goes down.
    #[derive(Default)]
    struct StopsMeanwhile {
        strokes: Mutex<Vec<Stroke>>,
        held: Mutex<Option<Arc<Held>>>,
    }

    impl Sink for StopsMeanwhile {
        fn post(&self, stroke: &Stroke, _: Route) -> Result<(), ControlError> {
            if matches!(stroke, Stroke::Key { down: true, .. })
                && let Some(held) = lock(&self.held).take()
            {
                let (done, wait) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    held.release_all();
                    let _ = done.send(());
                });
                let _ = wait.recv_timeout(Duration::from_millis(100));
            }
            lock(&self.strokes).push(stroke.clone());
            Ok(())
        }
        fn pointer(&self) -> Option<Point> {
            None
        }
    }

    #[test]
    fn a_key_is_never_left_down_when_everything_is_released_as_it_goes_down() {
        let sink = Arc::new(StopsMeanwhile::default());
        let held = Arc::new(Held::new(sink.clone()));
        *lock(&sink.held) = Some(held.clone());
        let live = Arc::new(Liveness::new());
        let authority = Authority {
            epoch: live.begin(),
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        let hand = Hand::new(authority, live, held, deadline);
        hand.key(1, Mods::default(), APP).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let order: Vec<bool> = lock(&sink.strokes)
            .iter()
            .filter_map(|s| match s {
                Stroke::Key { down, .. } => Some(*down),
                _ => None,
            })
            .collect();
        assert_eq!(
            order,
            [true, false],
            "down first, then up, and nothing after"
        );
    }

    #[test]
    fn command_is_not_part_of_the_key_release() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        hand.key(
            1,
            Mods {
                cmd: true,
                shift: true,
                ..Mods::default()
            },
            APP,
        )
        .unwrap();
        assert_eq!(
            strokes(&sink)[1],
            Stroke::Key {
                code: 1,
                mods: Mods {
                    shift: true,
                    ..Mods::default()
                },
                text: None,
                down: false
            }
        );
    }
}
