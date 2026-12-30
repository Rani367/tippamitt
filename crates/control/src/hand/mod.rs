//! The only code that changes anything outside this process.
//!
//! [`Authority`] can only be made by consuming a [`Permit`], and every function that acts needs
//! one, so the compiler enforces "permit or nothing".

mod keys;
mod layout;
mod quartz;

pub(crate) use keys::{Chord, Mods, codes};
pub(crate) use layout::KeyMap;
pub(crate) use quartz::{Kind, OwnPosts, Quartz, pointer};

use crate::{
    ax::{Fault, element::Element, moment::Moment},
    coords,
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
    /// Movement with the left button down. `by` is the distance from the place before.
    Drag {
        at: Point,
        by: (f64, f64),
    },
    Button {
        button: Button,
        at: Point,
        count: u8,
        mods: Mods,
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

/// Keys and buttons that are down right now, with everything it takes to let each one go.
pub(crate) struct Held {
    sink: Arc<dyn Sink>,
    next: AtomicU64,
    down: Mutex<Vec<Down>>,
    parked: Mutex<Option<Parked>>,
}

struct Down {
    id: u64,
    release: Vec<Stroke>,
    route: Route,
}

/// The person's pointer, left standing on something of ours.
#[derive(Clone, Copy, Debug)]
struct Parked {
    /// Where the person had it.
    theirs: Point,
    at: Point,
}

impl Held {
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        Self {
            sink,
            next: AtomicU64::new(0),
            down: Mutex::default(),
            parked: Mutex::default(),
        }
    }

    /// Post `down` and note how to let go of it, as one step. If `release_all` could run between
    /// the two, it would post the release first and the key would stay down for good.
    fn press(
        &self,
        admit: impl FnOnce() -> Result<(), ControlError>,
        down: &Stroke,
        release: Vec<Stroke>,
        route: Route,
    ) -> Result<(u64, Result<(), ControlError>), ControlError> {
        let mut held = lock(&self.down);
        // Checked with the lock held, because a stop may have been letting go of keys until now.
        admit()?;
        let id = self.next.fetch_add(1, SeqCst);
        held.push(Down { id, release, route });
        Ok((id, self.sink.post(down, route)))
    }

    fn take(&self, id: u64) -> Option<Down> {
        let mut down = lock(&self.down);
        let at = down.iter().position(|d| d.id == id)?;
        Some(down.remove(at))
    }

    fn let_go(&self, down: Down) -> Result<(), ControlError> {
        // The button goes up even if the way back could not be posted.
        let posts = down.release.iter().map(|s| self.sink.post(s, down.route));
        posts.fold(Ok(()), Result::and)
    }

    /// Posts the release unless `release_all` already did.
    fn release(&self, id: u64) -> Result<(), ControlError> {
        self.take(id).map_or(Ok(()), |down| self.let_go(down))
    }

    /// Ends a drag where it was meant to end. Fails if somebody let go in the meantime.
    fn drop_at(&self, id: u64, up: &Stroke) -> Result<(), ControlError> {
        let down = self.take(id).ok_or(ControlError::Cancelled)?;
        self.sink.post(up, down.route)
    }

    pub fn release_all(&self) {
        for down in std::mem::take(&mut *lock(&self.down)) {
            if let Err(error) = self.let_go(down) {
                tracing::warn!(%error, "could not release a held key or button");
            }
        }
        if let Err(error) = self.unpark() {
            tracing::warn!(%error, "could not give the pointer back");
        }
    }

    /// Where the pointer belongs once a system-wide action is over. `None` for events to one app, which leave it alone.
    fn persons_pointer(&self, route: Route) -> Option<Point> {
        if route != Route::System {
            return None;
        }
        let parked = lock(&self.parked).take();
        let now = self.sink.pointer()?;
        // If they have moved it since, it belongs where it is.
        Some(parked.filter(|p| p.is_there(now)).map_or(now, |p| p.theirs))
    }

    fn unpark(&self) -> Result<(), ControlError> {
        let Some(parked) = lock(&self.parked).take() else {
            return Ok(());
        };
        if self.sink.pointer().is_some_and(|now| parked.is_there(now)) {
            let back = Stroke::Restore { at: parked.theirs };
            return self.sink.post(&back, Route::System);
        }
        Ok(())
    }
}

impl Parked {
    fn is_there(&self, now: Point) -> bool {
        (now.x - self.at.x).hypot(now.y - self.at.y) <= NUDGE
    }
}

/// From where to where, and how long to rest at both ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Way {
    pub from: Point,
    pub to: Point,
    /// Where it is let go if anything goes wrong: where it came from, or the menu bar, which takes nothing, once another
    /// window may lie over that.
    pub home: Point,
    /// Lists and selected text need a moment before they let go of what is dragged.
    pub grip: Duration,
    /// The receiver has to notice what is above it before it is dropped.
    pub dwell: Duration,
}

/// How far a drag has come when it asks its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leg {
    /// Off the ground. The time to bring the other window to the front.
    Lifted,
    /// Above the target, about to be let go.
    Arrived,
}

/// One move for each frame of a 120 Hz display.
const FRAME: Duration = Duration::from_millis(8);
/// Points a press has to travel before apps take it for a drag. AppKit asks for about three.
const PULL: f64 = 8.0;
/// The person's own movement adds to ours. Less than this is rounding.
const NUDGE: f64 = 12.0;

/// How long a drag travels. The mitt takes the same time, so that both arrive together.
pub fn carry_time(distance: f64) -> Duration {
    Duration::from_secs_f64((0.22 + distance / 3000.0).clamp(0.22, 0.6))
}

/// How far `p` is from the line between two points.
fn off_line(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let share = if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - dx * share).hypot(p.y - a.y - dy * share)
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

    pub fn set_moment(
        &self,
        e: &Element,
        attribute: &str,
        value: Moment,
    ) -> Result<Result<(), Fault>, ControlError> {
        self.effect(|a| e.set_moment(a, attribute, value))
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

    pub fn set_number(
        &self,
        e: &Element,
        attribute: &str,
        value: f64,
    ) -> Result<Result<(), Fault>, ControlError> {
        self.effect(|a| e.set_number(a, attribute, value))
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
        let (id, pressed) = self.held.press(admit, &down, vec![up], route)?;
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
        self.click_with(at, button, count, Mods::default(), route, still_there)
    }

    pub fn click_with(
        &self,
        at: Point,
        button: Button,
        count: u8,
        mods: Mods,
        route: Route,
        still_there: &dyn Fn() -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let pointer = self.held.persons_pointer(route);
        let result = self.click_pairs(at, button, count, mods, route, still_there);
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
        mods: Mods,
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
                mods,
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

    /// Point at something and stay there. The next click, the end of the task or a stop gives the pointer back.
    pub fn hover(
        &self,
        at: Point,
        route: Route,
        still_there: &dyn Fn() -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        if let Some(theirs) = self.held.persons_pointer(route) {
            *lock(&self.held.parked) = Some(Parked { theirs, at });
        }
        // Things react when something moves above them, and not when it is simply there.
        let moves = [(6.0, 4.0), (2.0, 1.0), (0.0, 0.0)];
        let result = moves.into_iter().try_for_each(|(x, y)| {
            let at = Point {
                x: at.x - x,
                y: at.y - y,
            };
            self.post(&Stroke::Move { at }, route)?;
            self.rest(FRAME)
        });
        let result = result.and_then(|()| still_there());
        if result.is_err() {
            self.held.unpark()?;
        }
        result
    }

    /// Pick something up and put it down elsewhere. Whatever goes wrong on the way, it is taken home and let go there, so
    /// that nothing is ever dropped at a place that nobody chose. `on_way` runs once it is off the ground, for example to
    /// bring the other window to the front, and once more right before it is let go.
    pub fn drag(
        &self,
        way: Way,
        route: Route,
        still_there: &dyn Fn() -> Result<(), ControlError>,
        on_way: &dyn Fn(Leg) -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let Way { from, to, home, .. } = way;
        let pointer = self.held.persons_pointer(route);
        let button = |at, down| Stroke::Button {
            button: Button::Left,
            at,
            count: 1,
            mods: Mods::default(),
            down,
        };
        let carried = self
            .post(&Stroke::Move { at: from }, route)
            .and_then(|()| self.rest(BUTTON_HOLD))
            .and_then(|()| still_there())
            .and_then(|()| {
                let by = (0.0, 0.0);
                let back = vec![Stroke::Drag { at: home, by }, button(home, false)];
                let admit = || self.begin_effect().map(drop);
                let (id, pressed) = self.held.press(admit, &button(from, true), back, route)?;
                match pressed.and_then(|()| self.carry(way, route, on_way)) {
                    Ok(()) => self.held.drop_at(id, &button(to, false)),
                    Err(error) => {
                        self.held.release(id)?;
                        Err(error)
                    }
                }
            });
        if let Some(at) = pointer {
            self.held.sink.post(&Stroke::Restore { at }, route)?;
        }
        carried
    }

    fn carry(
        &self,
        way: Way,
        route: Route,
        on_way: &dyn Fn(Leg) -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let Way {
            from,
            to,
            grip,
            dwell,
            ..
        } = way;
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let distance = dx.hypot(dy);
        let displays = coords::displays();
        // Between two displays of different heights the pointer cannot follow the line.
        let can_be = |p: Point| displays.is_empty() || displays.iter().any(|d| d.contains(p));
        let (mut before, mut at) = (from, from);
        let mut go = |next: Point| {
            self.rest(FRAME)?;
            if route == Route::System
                && can_be(at)
                && let Some(p) = self.held.sink.pointer()
                // It may still be on its way to the last place.
                && off_line(p, before, at) > NUDGE
            {
                // Their hand is on the mouse. The watch cannot tell it from our own moves, but this can.
                self.live.take_over();
                return Err(ControlError::UserTakeover);
            }
            let by = (next.x - at.x, next.y - at.y);
            (before, at) = (at, next);
            self.post(&Stroke::Drag { at, by }, route)
        };
        self.rest(grip)?;
        let on_line = |share: f64| Point {
            x: from.x + dx * share,
            y: from.y + dy * share,
        };
        let pull = (PULL / distance.max(1.0)).min(0.5);
        for n in 1..=4 {
            go(on_line(pull * f64::from(n) / 4.0))?;
        }
        on_way(Leg::Lifted)?;
        let frames = (carry_time(distance).as_secs_f64() / FRAME.as_secs_f64()).ceil() as u32;
        for n in 1..=frames {
            let t = f64::from(n) / f64::from(frames);
            let eased = t * t * (3.0 - 2.0 * t);
            go(on_line(pull + (1.0 - pull) * eased))?;
        }
        // Small moves, because a receiver only looks when something moves above it.
        let looks = (dwell.as_millis() / 30).max(1) as u32;
        for n in 1..=looks {
            self.rest(dwell / looks)?;
            let aside = if n == looks { 0.0 } else { f64::from(n % 2) };
            go(Point {
                x: to.x + aside,
                y: to.y,
            })?;
        }
        on_way(Leg::Arrived)
    }

    /// A pause that a stop ends at once.
    pub fn rest(&self, time: Duration) -> Result<(), ControlError> {
        let end = Instant::now() + time;
        loop {
            self.admit()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(FRAME));
        }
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
        let (id, _) = held.press(ok, &down, vec![up.clone()], APP).unwrap();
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

    const A: Point = Point { x: 10.0, y: 10.0 };
    const B: Point = Point { x: 310.0, y: 210.0 };

    fn way() -> Way {
        Way {
            from: A,
            to: B,
            home: A,
            grip: Duration::from_millis(20),
            dwell: Duration::from_millis(60),
        }
    }

    fn on(_: Leg) -> Result<(), ControlError> {
        Ok(())
    }

    fn ups(all: &[Stroke]) -> Vec<Point> {
        let up = |s: &Stroke| match s {
            Stroke::Button {
                at, down: false, ..
            } => Some(*at),
            _ => None,
        };
        all.iter().filter_map(up).collect()
    }

    #[test]
    fn a_drag_goes_all_the_way_in_small_steps_and_lets_go_once() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        hand.drag(way(), APP, &ok, &on).unwrap();
        let all = strokes(&sink);
        assert_eq!(ups(&all), [B]);
        let (mut x, mut y, mut longest) = (A.x, A.y, 0f64);
        for s in &all {
            if let Stroke::Drag { at, by } = s {
                (x, y) = (x + by.0, y + by.1);
                assert!(
                    (x - at.x).abs() < 1e-6 && (y - at.y).abs() < 1e-6,
                    "the steps add up"
                );
                longest = longest.max(by.0.hypot(by.1));
            }
        }
        assert!(
            (x - B.x).abs() < 1e-6 && (y - B.y).abs() < 1e-6 && longest < 20.0,
            "{longest}"
        );
    }

    #[test]
    fn a_stop_anywhere_on_the_way_takes_it_home() {
        for after in 3..40 {
            let sink = Arc::new(Recorder::default());
            let (hand, live) = hand(&sink);
            *lock(&sink.interrupt) = Some((after, live));
            assert_eq!(
                hand.drag(way(), APP, &ok, &on),
                Err(ControlError::Cancelled)
            );
            let all = strokes(&sink);
            assert_eq!(ups(&all), [A], "after {after}");
            assert!(
                all.len() <= after + 2,
                "nothing more is posted than the way home"
            );
        }
    }

    #[test]
    fn home_is_the_menu_bar_when_another_window_may_be_in_the_way() {
        let sink = Arc::new(Recorder::default());
        let (hand, live) = hand(&sink);
        let bar = Point { x: 500.0, y: 4.0 };
        *lock(&sink.interrupt) = Some((20, live));
        let way = Way { home: bar, ..way() };
        assert_eq!(hand.drag(way, APP, &ok, &on), Err(ControlError::Cancelled));
        let all = strokes(&sink);
        assert_eq!(ups(&all), [bar]);
        assert_eq!(
            all[all.len() - 2],
            Stroke::Drag {
                at: bar,
                by: (0.0, 0.0)
            }
        );
    }

    #[test]
    fn letting_go_from_outside_ends_it_at_home_and_nothing_is_dropped_later() {
        let sink = Arc::new(Recorder::default());
        let (hand, live) = hand(&sink);
        let held = hand.held.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            live.stop();
            held.release_all();
        });
        assert_eq!(
            hand.drag(way(), APP, &ok, &on),
            Err(ControlError::Cancelled)
        );
        stopper.join().unwrap();
        assert_eq!(ups(&strokes(&sink)), [A]);
    }

    #[test]
    fn a_window_that_does_not_come_forward_sends_it_home() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        let gone = |_| Err(ControlError::WindowChanged);
        assert_eq!(
            hand.drag(way(), APP, &ok, &gone),
            Err(ControlError::WindowChanged)
        );
        assert_eq!(ups(&strokes(&sink)), [A]);
    }

    /// A pointer that follows what is posted, plus what the person does.
    #[derive(Default)]
    struct Desk {
        strokes: Mutex<Vec<Stroke>>,
        at: Mutex<Point>,
        shoved_after: usize,
    }

    impl Sink for Desk {
        fn post(&self, stroke: &Stroke, _: Route) -> Result<(), ControlError> {
            let mut all = lock(&self.strokes);
            all.push(stroke.clone());
            if let Stroke::Move { at } | Stroke::Drag { at, .. } | Stroke::Restore { at } = stroke {
                let shove = if self.shoved_after > 0 && all.len() >= self.shoved_after {
                    40.0
                } else {
                    0.0
                };
                *lock(&self.at) = Point {
                    x: at.x + shove,
                    y: at.y,
                };
            }
            Ok(())
        }
        fn pointer(&self) -> Option<Point> {
            Some(*lock(&self.at))
        }
    }

    #[test]
    fn the_persons_hand_on_the_mouse_ends_a_drag() {
        for (shoved_after, expected) in [(0, Ok(())), (12, Err(ControlError::UserTakeover))] {
            let sink = Arc::new(Desk {
                shoved_after,
                ..Desk::default()
            });
            let live = Arc::new(Liveness::new());
            let authority = Authority {
                epoch: live.begin(),
            };
            let held = Arc::new(Held::new(sink.clone()));
            let hand = Hand::new(
                authority,
                live.clone(),
                held,
                Instant::now() + Duration::from_secs(5),
            );
            assert_eq!(hand.drag(way(), Route::System, &ok, &on), expected);
            let all = lock(&sink.strokes).clone();
            assert_eq!(ups(&all), [if expected.is_ok() { B } else { A }]);
            assert!(matches!(all.last(), Some(Stroke::Restore { .. })));
        }
    }

    #[test]
    fn the_caller_is_asked_in_the_air_and_above_the_target() {
        let sink = Arc::new(Recorder::default());
        let (hand, _live) = hand(&sink);
        let legs = std::cell::RefCell::new(vec![]);
        let on_way = |leg| {
            legs.borrow_mut().push((leg, strokes(&sink).len()));
            // Refused at the last moment, so it goes home after all.
            match leg {
                Leg::Lifted => Ok(()),
                Leg::Arrived => Err(ControlError::WindowChanged),
            }
        };
        assert_eq!(
            hand.drag(way(), APP, &ok, &on_way),
            Err(ControlError::WindowChanged)
        );
        let legs = legs.into_inner();
        // The move, the press and four small pulls.
        assert_eq!(legs[0], (Leg::Lifted, 6));
        assert_eq!((legs[1].0, legs.len()), (Leg::Arrived, 2));
        assert_eq!(ups(&strokes(&sink)), [A]);
    }

    #[test]
    fn a_pointer_that_lags_behind_is_not_the_person() {
        let (a, b) = (Point { x: 0.0, y: 0.0 }, Point { x: 60.0, y: 0.0 });
        assert_eq!(off_line(a, a, b), 0.0);
        assert_eq!(off_line(Point { x: 30.0, y: 5.0 }, a, b), 5.0);
        assert_eq!(off_line(Point { x: 90.0, y: 0.0 }, a, b), 30.0);
        assert_eq!(off_line(Point { x: 3.0, y: 4.0 }, a, a), 5.0);
    }

    fn at_the_desk(sink: &Arc<Desk>) -> (Hand, Arc<Held>, Arc<Liveness>) {
        let live = Arc::new(Liveness::new());
        let authority = Authority {
            epoch: live.begin(),
        };
        let held = Arc::new(Held::new(sink.clone()));
        let deadline = Instant::now() + Duration::from_secs(5);
        let hand = Hand::new(authority, live.clone(), held.clone(), deadline);
        (hand, held, live)
    }

    #[test]
    fn after_hovering_the_pointer_goes_back_to_where_the_person_had_it() {
        let theirs = Point { x: 900.0, y: 500.0 };
        let sink = Arc::new(Desk {
            at: Mutex::new(theirs),
            ..Desk::default()
        });
        let (hand, held, _live) = at_the_desk(&sink);
        hand.hover(B, Route::System, &ok).unwrap();
        assert_eq!(sink.pointer(), Some(B), "it stays");
        // A click elsewhere returns to the person's place, and not to where it hovered.
        hand.click(A, Button::Left, 1, Route::System, &ok).unwrap();
        assert_eq!(sink.pointer(), Some(theirs));

        hand.hover(B, Route::System, &ok).unwrap();
        held.release_all();
        assert_eq!(sink.pointer(), Some(theirs));
        let count = lock(&sink.strokes).len();
        held.release_all();
        assert_eq!(lock(&sink.strokes).len(), count, "only once");

        hand.hover(B, Route::System, &ok).unwrap();
        let moved = Point { x: 200.0, y: 20.0 };
        *lock(&sink.at) = moved;
        held.release_all();
        assert_eq!(sink.pointer(), Some(moved), "they have it already");
    }

    #[test]
    fn a_hover_that_is_cut_short_leaves_nothing_behind() {
        let sink = Arc::new(Desk::default());
        let (hand, held, live) = at_the_desk(&sink);
        let covered = || Err(ControlError::WindowChanged);
        assert!(hand.hover(B, Route::System, &covered).is_err());
        assert_eq!(sink.pointer(), Some(Point::default()));
        live.stop();
        assert_eq!(
            hand.hover(B, Route::System, &ok),
            Err(ControlError::Cancelled)
        );
        held.release_all();
        assert_eq!(sink.pointer(), Some(Point::default()));
    }

    #[test]
    fn a_hover_in_one_app_leaves_the_pointer_alone() {
        let sink = Arc::new(Desk::default());
        let (hand, held, _live) = at_the_desk(&sink);
        hand.hover(B, APP, &ok).unwrap();
        held.release_all();
        assert!(
            lock(&sink.strokes)
                .iter()
                .all(|s| matches!(s, Stroke::Move { .. }))
        );
    }
}
