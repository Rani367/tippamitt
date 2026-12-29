//! Keeps every mark at its place while windows move and lists scroll.
//!
//! A window that moves takes its marks along without a question to its app. The app is asked only when something may have
//! moved inside the window, one question at a time, on the app's own thread.

use super::{place::Desk, scene::Placed};
use crate::{
    control::Control,
    coords,
    windows::{self, Listed},
};
use contract::{Anchor, AppInfo, Direction, Draw, Mark, Point, Rect, Ref, Sight};
use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

const MS: fn(u64) -> Duration = Duration::from_millis;
/// One frame of a 120 Hz display.
const FRAME: Duration = Duration::from_millis(8);

/// What the marks are about. Asked for by the thread that follows them.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum What {
    Element(Ref),
    Menu(AppInfo, Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Question {
    /// The mark, and which of its ends.
    pub of: (u32, usize),
    pub what: What,
    /// Also whether it is still the same thing, what it scrolls in, and what covers it.
    pub is_full: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Found {
    At {
        frame: Rect,
        full: Option<Full>,
    },
    /// In a menu bar or an open menu, which belong to no window.
    InMenu(Rect),
    /// Something that was found by sight. Nobody can be asked about it again.
    BySight(Rect, Home),
    /// Not to be seen now, as an item of a closed menu.
    Hidden,
    /// It is no longer in the app.
    Gone,
    /// No answer.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Full {
    pub home: Home,
    /// What it scrolls in.
    pub view: Option<Rect>,
    /// Something else of the same app lies over it.
    pub is_covered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Home {
    pub pid: i32,
    /// Window server id.
    pub window: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Answer {
    pub of: (u32, usize),
    pub found: Found,
    pub took: Duration,
}

/// What the person's hands do. None of it says what they type.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hands {
    pub pointer: Point,
    /// How often the left button was let go since the Mac started.
    pub left: u32,
    pub is_pressed: bool,
    pub since_wheel: Duration,
    pub since_button: Duration,
    pub since_key: Duration,
    pub since_move: Duration,
}

/// The Mac, or what a test makes of it.
pub(super) trait Look: Send + Sync {
    fn windows(&self) -> Vec<Listed>;
    fn hands(&self) -> Hands;
    /// False while the screen is locked.
    fn is_watched(&self) -> bool;
    fn displays(&self) -> Vec<Rect>;
    /// Must not wait. The answer may never come.
    fn ask(&self, question: Question, reply: Reply);
}

pub(super) type Reply = Box<dyn FnOnce(Answer) + Send>;

/// One end of a mark, as far as it is known.
#[derive(Clone, Debug)]
struct End {
    what: What,
    known: Option<Known>,
    /// Since when it is no longer there.
    gone: Option<Instant>,
    asked: Option<Rect>,
    answered: Option<Instant>,
    checked: Option<Instant>,
    /// How long the last answers took.
    took: [Duration; 3],
    moved: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
enum Known {
    InWindow {
        frame: Rect,
        view: Rect,
        home: Home,
        /// Where its window was then.
        window: Rect,
        is_covered: bool,
        is_by_sight: bool,
    },
    InMenu(Rect),
    Hidden,
}

/// Where one end is now.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    sight: Sight,
    view: Rect,
}

const NOWHERE: Seen = Seen {
    sight: Sight::Hidden,
    view: Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    },
};

struct Followed {
    mark: Mark,
    ends: Vec<End>,
    seen: Vec<Seen>,
    ticked: Option<Instant>,
    /// The person pressed the thing, so it has done its work.
    pressed: Option<Instant>,
    moved: Instant,
}

/// Decides what is shown, from what is seen. Without threads and clocks of its own.
struct Follower {
    marks: Vec<Followed>,
    /// The question that is out, and since when.
    pending: Option<((u32, usize), Instant)>,
    /// When the last one went out.
    asked: Option<Instant>,
    left: Option<u32>,
    displays: Vec<Rect>,
    checked_screen: Option<Instant>,
    shown: Vec<Placed>,
    active: Option<Instant>,
}

/// Everything that one round needs to see.
struct View<'a> {
    now: Instant,
    windows: &'a [Listed],
    hands: Hands,
    own_pid: i32,
}

/// An answer that takes longer has been lost.
const LOST: Duration = Duration::from_secs(1);
/// The app is asked again after this time, even if nothing happened.
const REST: Duration = Duration::from_millis(500);
/// Whatever the person did last may still have its effect.
const HANDS: Duration = Duration::from_millis(400);
/// Slower apps cannot keep up with the wheel.
const SLOW: Duration = Duration::from_millis(12);
const STILL: Duration = Duration::from_millis(300);
/// From the press to the end of its mark, first out of sight and then away.
const PRESSED: Duration = Duration::from_millis(200);
const PRESSED_GONE: Duration = Duration::from_millis(300);
/// The tick, and the time in which it fades.
const TICKED: Duration = Duration::from_millis(500);

impl End {
    fn new(what: What) -> Self {
        Self {
            what,
            known: None,
            gone: None,
            asked: None,
            answered: None,
            checked: None,
            took: [Duration::ZERO; 3],
            moved: None,
        }
    }

    fn is_slow(&self) -> bool {
        self.took.iter().all(|t| *t > SLOW)
    }

    fn window(&self) -> Option<u32> {
        match self.known {
            Some(Known::InWindow { home, .. }) => Some(home.window),
            _ => None,
        }
    }

    fn see(&mut self, view: &View<'_>) -> Seen {
        let (mut frame, mut area, home, was, is_covered, is_by_sight) = match self.known {
            _ if self.gone.is_some() => {
                return Seen {
                    sight: Sight::Gone,
                    ..NOWHERE
                };
            }
            None | Some(Known::Hidden) => return NOWHERE,
            Some(Known::InMenu(frame)) => {
                return Seen {
                    sight: Sight::At(frame),
                    view: frame,
                };
            }
            Some(Known::InWindow {
                frame,
                view,
                home,
                window,
                is_covered,
                is_by_sight,
            }) => (frame, view, home, window, is_covered, is_by_sight),
        };
        let Some(window) = view.windows.iter().find(|w| w.id == home.window) else {
            return NOWHERE;
        };
        let now = window.frame;
        let has_other_size = (now.w - was.w).abs() > 0.5 || (now.h - was.h).abs() > 0.5;
        let is_turning = view.hands.since_wheel < MS(150);
        if is_by_sight && (has_other_size || is_turning && now.contains(view.hands.pointer)) {
            self.gone = Some(view.now);
            return Seen {
                sight: Sight::Gone,
                ..NOWHERE
            };
        }
        if has_other_size {
            // Everything inside may have a new place. Until the app says so, the old one is the best there is.
            self.answered = None;
        }
        let (dx, dy) = (now.x - was.x, now.y - was.y);
        for r in [&mut frame, &mut area] {
            (r.x, r.y) = (r.x + dx, r.y + dy);
        }
        let area = coords::intersect(area, now).unwrap_or(now);
        let seen = |sight| Seen { sight, view: area };
        if self.is_slow() && is_turning {
            return seen(Sight::Hidden);
        }
        let middle = frame.center();
        if let Some(way) = outside(middle, area) {
            return seen(Sight::Beyond(way));
        }
        let is_free = match windows::top_at(view.windows, middle, view.own_pid) {
            Some(top) => {
                // Windows on layers of their own are not on that list, and then nothing can be said.
                top.id == window.id || top.pid == home.pid && !is_covered || window.layer != 0
            }
            None => window.layer != 0,
        };
        seen(if is_free {
            Sight::At(frame)
        } else {
            Sight::Hidden
        })
    }

    fn hear(&mut self, answer: Answer, view: &View<'_>) {
        self.took.rotate_left(1);
        self.took[2] = answer.took;
        self.answered = Some(view.now);
        let asked = self.asked.take();
        let window_of = |id: u32| {
            let window = view.windows.iter().find(|w| w.id == id);
            window.map(|w| w.frame)
        };
        let moved = |was: Option<Rect>, now: Rect| was.is_some_and(|was| was != now);
        match answer.found {
            Found::At { frame, full } => {
                if full.is_some() {
                    self.checked = Some(view.now);
                }
                self.gone = None;
                let before = self.known;
                let (home, area, is_covered) = match (full, before) {
                    (Some(f), _) => (f.home, f.view, f.is_covered),
                    (
                        None,
                        Some(Known::InWindow {
                            home,
                            view,
                            window,
                            is_covered,
                            ..
                        }),
                    ) => {
                        // The area moves with its window, which may be somewhere else by now.
                        let now = window_of(home.window).unwrap_or(window);
                        let area = Rect {
                            x: view.x + now.x - window.x,
                            y: view.y + now.y - window.y,
                            ..view
                        };
                        (home, Some(area), is_covered)
                    }
                    (None, _) => return,
                };
                let Some(window) = window_of(home.window) else {
                    return;
                };
                if before.is_some() && moved(asked, window) {
                    // Read while the window was moving, so nobody knows for which place. The next answer will do.
                    return;
                }
                if let Some(Known::InWindow {
                    frame: old,
                    window: was,
                    ..
                }) = before
                {
                    let inside = |r: Rect, w: Rect| (r.x - w.x, r.y - w.y, r.w, r.h);
                    if inside(old, was) != inside(frame, window) {
                        self.moved = Some(view.now);
                    }
                }
                self.known = Some(Known::InWindow {
                    frame,
                    view: area.unwrap_or(window),
                    home,
                    window,
                    is_covered,
                    is_by_sight: false,
                });
            }
            Found::BySight(frame, home) => {
                self.checked = Some(view.now);
                self.known = window_of(home.window).map(|window| Known::InWindow {
                    frame,
                    view: window,
                    home,
                    window,
                    is_covered: false,
                    is_by_sight: true,
                });
            }
            Found::InMenu(frame) => {
                self.checked = Some(view.now);
                self.known = Some(Known::InMenu(frame));
            }
            Found::Hidden => {
                self.checked = Some(view.now);
                self.known = Some(Known::Hidden);
            }
            Found::Gone => {
                self.checked = Some(view.now);
                self.gone = self.gone.or(Some(view.now));
            }
            Found::Unknown => {}
        }
    }

    /// Whether there is a reason to ask its app, and whether to ask for everything.
    fn wants(&self, view: &View<'_>) -> Option<bool> {
        if let Some(Known::InWindow {
            is_by_sight: true, ..
        }) = self.known
        {
            return None;
        }
        let h = view.hands;
        let active = h.is_pressed || h.since_wheel.min(h.since_button).min(h.since_key) < HANDS;
        let ago =
            |t: Option<Instant>| t.map_or(Duration::MAX, |t| view.now.saturating_duration_since(t));
        let is_full = ago(self.checked) >= REST || self.known.is_none();
        (active || ago(self.answered) >= REST).then_some(is_full)
    }
}

/// Which way something lies that is not in view.
fn outside(p: Point, area: Rect) -> Option<Direction> {
    [
        (area.y - p.y, Direction::Up),
        (p.y - (area.y + area.h), Direction::Down),
        (area.x - p.x, Direction::Left),
        (p.x - (area.x + area.w), Direction::Right),
    ]
    .into_iter()
    .filter(|(by, _)| *by >= 0.0)
    .max_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, way)| way)
}

impl Followed {
    fn new(mark: Mark, now: Instant) -> Self {
        let ends: Vec<End> = match &mark.at {
            Anchor::Element(r) => vec![What::Element(*r)],
            Anchor::Way(from, to) => vec![What::Element(*from), What::Element(*to)],
            Anchor::Menu { app, path } => vec![What::Menu(app.clone(), path.clone())],
            Anchor::Window => vec![],
        }
        .into_iter()
        .map(End::new)
        .collect();
        Self {
            seen: vec![NOWHERE; ends.len().max(1)],
            mark,
            ends,
            ticked: None,
            pressed: None,
            moved: now,
        }
    }

    fn see(&mut self, view: &View<'_>) {
        // What is done keeps its place, because the thing may have gone with the press.
        if self.ticked.is_some() || self.pressed.is_some() {
            return;
        }
        let seen: Vec<Seen> = if self.mark.at == Anchor::Window {
            vec![front_window(view)]
        } else {
            self.ends.iter_mut().map(|e| e.see(view)).collect()
        };
        if seen != self.seen {
            self.moved = view.now;
            self.seen = seen;
        }
    }

    fn sight(&self) -> Sight {
        self.seen[0].sight
    }

    fn is_known(&self) -> bool {
        let is_known = |e: &End| e.known.is_some() || e.gone.is_some();
        self.ends.iter().all(is_known)
    }

    fn placed(&self, now: Instant) -> Placed {
        let is_out = self
            .pressed
            .is_some_and(|t| now.saturating_duration_since(t) >= PRESSED);
        Placed {
            mark: self.mark.clone(),
            sight: if is_out { Sight::Hidden } else { self.sight() },
            to: self.seen.get(1).and_then(|s| match s.sight {
                Sight::At(frame) => Some(frame),
                _ => None,
            }),
            view: self.seen[0].view,
            is_ticked: self.ticked.is_some(),
            is_still: now.saturating_duration_since(self.moved) >= STILL,
        }
    }

    /// Whether its time is over.
    fn is_over(&self, now: Instant) -> bool {
        let since = |t: Option<Instant>, time: Duration| {
            t.is_some_and(|t| now.saturating_duration_since(t) >= time)
        };
        let gone = self.ends.iter().filter_map(|e| e.gone).min();
        since(self.ticked, TICKED)
            || since(self.pressed, PRESSED_GONE)
            // A step stays, and the lesson decides what it means that the thing is gone.
            || !self.mark.is_step && self.ticked.is_none() && since(gone, LOST)
    }
}

fn front_window(view: &View<'_>) -> Seen {
    const SMALLEST: f64 = 40.0;
    let front = view.windows.iter().find(|w| {
        w.layer == 0
            && w.pid != view.own_pid
            && w.alpha > 0.0
            && w.frame.w >= SMALLEST
            && w.frame.h >= SMALLEST
    });
    front.map_or(NOWHERE, |w| Seen {
        sight: Sight::At(w.frame),
        view: w.frame,
    })
}

impl Follower {
    fn new() -> Self {
        Self {
            marks: vec![],
            pending: None,
            asked: None,
            left: None,
            displays: vec![],
            checked_screen: None,
            shown: vec![],
            active: None,
        }
    }

    /// Marks with a known id stay as they are.
    fn draw(&mut self, marks: Vec<Mark>, now: Instant) {
        let mut old = std::mem::take(&mut self.marks);
        self.marks = marks
            .into_iter()
            .map(|mark| match old.iter().position(|f| f.mark.id == mark.id) {
                Some(at) => old.swap_remove(at),
                None => Followed::new(mark, now),
            })
            .collect();
        if self.marks.is_empty() {
            self.pending = None;
            self.left = None;
            self.checked_screen = None;
        }
    }

    fn tick(&mut self, id: u32, now: Instant) {
        if let Some(f) = self.marks.iter_mut().find(|f| f.mark.id == id) {
            f.ticked.get_or_insert(now);
        }
    }

    /// Without marks that nobody has seen yet, because their app has not answered.
    fn sights(&self) -> Vec<(u32, Sight)> {
        let seen = self.marks.iter().filter(|f| f.is_known());
        seen.map(|f| (f.mark.id, f.sight())).collect()
    }

    /// Once a second is enough for what hardly ever changes.
    fn wants_screen(&self, now: Instant) -> bool {
        self.checked_screen
            .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(1))
    }

    /// A locked screen or another set of displays ends everything.
    fn check_screen(&mut self, is_watched: bool, displays: Vec<Rect>, now: Instant) {
        let is_same = self.checked_screen.is_none() || displays == self.displays;
        self.checked_screen = Some(now);
        self.displays = displays;
        if !is_watched || !is_same {
            self.draw(vec![], now);
        }
    }

    fn hear(&mut self, answer: Answer, view: &View<'_>) {
        if self.pending.is_some_and(|(of, _)| of == answer.of) {
            self.pending = None;
        }
        let (id, end) = answer.of;
        let mark = self.marks.iter_mut().find(|f| f.mark.id == id);
        if let Some(end) = mark.and_then(|f| f.ends.get_mut(end)) {
            end.hear(answer, view);
        }
    }

    /// What to show, if that has changed, and what to ask.
    fn round(&mut self, view: &View<'_>) -> (Option<Vec<Placed>>, Option<Question>) {
        let now = view.now;
        let was_let_go = self.left.replace(view.hands.left);
        let was_let_go = was_let_go.is_some_and(|before| before != view.hands.left);
        for f in &mut self.marks {
            f.see(view);
            let on_it =
                |s: &Seen| matches!(s.sight, Sight::At(r) if r.contains(view.hands.pointer));
            // A slip for keys lies over a whole window, and a press there means something else.
            if was_let_go
                && !f.mark.is_step
                && f.mark.at != Anchor::Window
                && f.seen.iter().any(on_it)
            {
                f.pressed.get_or_insert(now);
            }
        }
        self.marks.retain(|f| !f.is_over(now));
        let placed: Vec<Placed> = self.marks.iter().map(|f| f.placed(now)).collect();
        let has_moved = placed
            .iter()
            .zip(&self.shown)
            .any(|(a, b)| a.sight != b.sight);
        if has_moved || view.hands.is_pressed || view.hands.since_wheel < STILL {
            self.active = Some(now);
        }
        let change = (placed != self.shown).then(|| {
            self.shown.clone_from(&placed);
            placed
        });
        (change, self.question(view))
    }

    fn question(&mut self, view: &View<'_>) -> Option<Question> {
        let now = view.now;
        if let Some((_, since)) = self.pending {
            if now.saturating_duration_since(since) < LOST {
                return None;
            }
            self.pending = None;
        }
        // Fast apps would otherwise be asked again with every answer.
        if self
            .asked
            .is_some_and(|t| now.saturating_duration_since(t) < FRAME)
        {
            return None;
        }
        // Whoever waits longest is first.
        let ends = self.marks.iter_mut().filter(|f| f.ticked.is_none());
        let ends = ends.flat_map(|f| {
            let id = f.mark.id;
            f.ends
                .iter_mut()
                .enumerate()
                .map(move |(n, e)| ((id, n), e))
        });
        let (of, end, is_full) = ends
            .filter_map(|(of, e)| e.wants(view).map(|is_full| (of, e, is_full)))
            .min_by_key(|(_, e, _)| e.answered)?;
        self.pending = Some((of, now));
        self.asked = Some(now);
        let window = end.window();
        end.asked = view
            .windows
            .iter()
            .find(|w| Some(w.id) == window)
            .map(|w| w.frame);
        Some(Question {
            of,
            what: end.what.clone(),
            is_full,
        })
    }

    /// Time until the next round.
    fn pause(&self, view: &View<'_>) -> Duration {
        let h = view.hands;
        let is_active = self
            .active
            .is_some_and(|t| view.now.saturating_duration_since(t) < STILL);
        let still = h
            .since_key
            .min(h.since_button)
            .min(h.since_wheel)
            .min(h.since_move);
        let is_ending = |f: &Followed| f.ticked.or(f.pressed).is_some();
        if is_active {
            FRAME
        } else if still < Duration::from_secs(30) || self.marks.iter().any(is_ending) {
            MS(50)
        } else {
            MS(250)
        }
    }
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

struct State {
    follower: Follower,
    answers: Vec<Answer>,
    is_closed: bool,
    /// Something changed that nobody has shown yet.
    is_due: bool,
}

impl Shared {
    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = crate::lock(&self.state);
        change(&mut state);
        state.is_due = true;
        self.wake.notify_one();
    }
}

/// Keeps every mark at its place while windows move and lists scroll. Its thread sleeps while nothing is drawn.
pub struct Board {
    shared: Arc<Shared>,
}

impl Board {
    /// `show` is called from the board's own thread, and only when something changed.
    pub fn new(control: Arc<Control>, show: impl Fn(Vec<Placed>) + Send + 'static) -> Self {
        let own_pid = control.own_pid;
        Self::over(Arc::new(Desk(control)), own_pid, show)
    }

    fn over(
        desk: Arc<dyn Look>,
        own_pid: i32,
        show: impl Fn(Vec<Placed>) + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                follower: Follower::new(),
                answers: vec![],
                is_closed: false,
                is_due: false,
            }),
            wake: Condvar::new(),
        });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("marks".into())
            .spawn(move || follow(&theirs, &*desk, own_pid, &show));
        if let Err(error) = thread {
            // Everything else works without a drawing.
            tracing::error!(%error, "nothing can be drawn");
        }
        Self { shared }
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        self.shared.change(|s| s.is_closed = true);
    }
}

impl Draw for Board {
    fn draw(&self, marks: Vec<Mark>) {
        self.shared
            .change(|s| s.follower.draw(marks, Instant::now()));
    }

    fn tick(&self, id: u32) {
        self.shared.change(|s| s.follower.tick(id, Instant::now()));
    }

    fn sights(&self) -> Vec<(u32, Sight)> {
        crate::lock(&self.shared.state).follower.sights()
    }
}

fn follow(shared: &Arc<Shared>, desk: &dyn Look, own_pid: i32, show: &dyn Fn(Vec<Placed>)) {
    let mut state = crate::lock(&shared.state);
    loop {
        while !state.is_closed && !state.is_due && state.follower.marks.is_empty() {
            state = shared
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if state.is_closed {
            break;
        }
        state.is_due = false;
        let now = Instant::now();
        let is_empty = state.follower.marks.is_empty();
        let wants_screen = !is_empty && state.follower.wants_screen(now);
        drop(state);
        // Looking around takes a moment, and nobody who draws should wait for it.
        let screen = wants_screen.then(|| (desk.is_watched(), desk.displays()));
        let windows = if is_empty { vec![] } else { desk.windows() };
        let view = View {
            now: Instant::now(),
            windows: &windows,
            hands: desk.hands(),
            own_pid,
        };
        state = crate::lock(&shared.state);
        if let Some((is_watched, displays)) = screen {
            state.follower.check_screen(is_watched, displays, view.now);
        }
        for answer in std::mem::take(&mut state.answers) {
            state.follower.hear(answer, &view);
        }
        let (change, question) = state.follower.round(&view);
        let pause = state.follower.pause(&view);
        drop(state);
        if let Some(placed) = change {
            show(placed);
        }
        if let Some(question) = question {
            let shared = shared.clone();
            let reply = move |answer| shared.change(|s| s.answers.push(answer));
            desk.ask(question, Box::new(reply));
        }
        state = crate::lock(&shared.state);
        if !state.is_due && !state.is_closed && !state.follower.marks.is_empty() {
            let waited = shared.wake.wait_timeout(state, pause);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
    let was_drawn = !state.follower.shown.is_empty();
    drop(state);
    if was_drawn {
        show(vec![]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Shape;
    use std::sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc,
    };

    const OURS: i32 = 99;
    const APP: i32 = 10;
    const HOME: Home = Home {
        pid: APP,
        window: 1,
    };

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn window(id: u32, pid: i32, frame: Rect) -> Listed {
        Listed {
            id,
            pid,
            layer: 0,
            title: String::new(),
            frame,
            alpha: 1.0,
        }
    }

    fn mark(id: u32) -> Mark {
        Mark {
            id,
            at: Anchor::Element(Ref(id)),
            shape: Shape::Circle,
            note: String::new(),
            number: None,
            is_step: false,
        }
    }

    fn idle() -> Hands {
        let long = Duration::from_secs(10);
        Hands {
            pointer: Point { x: -1.0, y: -1.0 },
            left: 0,
            is_pressed: false,
            since_wheel: long,
            since_button: long,
            since_key: long,
            since_move: long,
        }
    }

    /// A pretend Mac with one clock.
    struct Mac {
        follower: Follower,
        now: Instant,
        windows: Vec<Listed>,
        hands: Hands,
        /// Where the app says that each thing is, inside its window.
        things: Vec<(u32, Found)>,
        questions: Vec<Question>,
        last: Vec<Placed>,
        changes: usize,
    }

    const WINDOW: Rect = Rect {
        x: 100.0,
        y: 100.0,
        w: 600.0,
        h: 400.0,
    };

    fn at(frame: Rect) -> Found {
        Found::At {
            frame,
            full: Some(Full {
                home: HOME,
                view: None,
                is_covered: false,
            }),
        }
    }

    const BUTTON: Rect = Rect {
        x: 200.0,
        y: 200.0,
        w: 80.0,
        h: 20.0,
    };

    impl Mac {
        fn new() -> Self {
            let now = Instant::now();
            let mut mac = Self {
                follower: Follower::new(),
                now,
                windows: vec![window(1, APP, WINDOW)],
                hands: idle(),
                things: vec![(1, at(BUTTON))],
                questions: vec![],
                last: vec![],
                changes: 0,
            };
            mac.follower.draw(vec![mark(1)], now);
            mac
        }

        /// One round. Questions are answered at once, and heard in the next round.
        fn round(&mut self, ms: u64) {
            self.now += MS(ms);
            let windows = self.windows.clone();
            let view = View {
                now: self.now,
                windows: &windows,
                hands: self.hands,
                own_pid: OURS,
            };
            let (change, question) = self.follower.round(&view);
            if let Some(placed) = change {
                self.last = placed;
                self.changes += 1;
            }
            let Some(q) = question else { return };
            self.questions.push(q.clone());
            let What::Element(r) = q.what else {
                panic!("no menus here");
            };
            let found = self.things.iter().find(|(id, _)| *id == r.0);
            let Some((_, found)) = found.cloned() else {
                return;
            };
            let found = match found {
                Found::At { frame, .. } if !q.is_full => Found::At { frame, full: None },
                found => found,
            };
            let answer = Answer {
                of: q.of,
                found,
                took: MS(2),
            };
            self.follower.hear(answer, &view);
        }

        fn run(&mut self, ms: u64) {
            for _ in 0..ms / 10 {
                self.round(10);
            }
        }

        fn sight(&self) -> Sight {
            self.last[0].sight
        }
    }

    #[test]
    fn a_window_that_moves_takes_its_marks_along_without_a_question() {
        let mut mac = Mac::new();
        mac.run(50);
        assert_eq!(mac.sight(), Sight::At(BUTTON));
        let asked = mac.questions.len();
        mac.windows[0].frame.x += 37.0;
        mac.windows[0].frame.y -= 12.0;
        mac.round(8);
        assert_eq!(mac.sight(), Sight::At(rect(237.0, 188.0, 80.0, 20.0)));
        assert_eq!(mac.questions.len(), asked);
        assert_eq!(mac.last[0].view, rect(137.0, 88.0, 600.0, 400.0));
    }

    #[test]
    fn at_rest_the_app_is_asked_twice_a_second_and_nothing_is_shown_again() {
        let mut mac = Mac::new();
        mac.run(1_000);
        let (asked, changes) = (mac.questions.len(), mac.changes);
        mac.run(5_000);
        assert!((9..=11).contains(&(mac.questions.len() - asked)));
        assert_eq!(mac.changes, changes);
    }

    #[test]
    fn a_list_that_scrolls_is_asked_about_all_the_time() {
        let mut mac = Mac::new();
        mac.run(1_000);
        mac.hands.since_wheel = MS(5);
        for step in 1..10 {
            let y = 200.0 - 8.0 * f64::from(step);
            mac.things = vec![(1, at(rect(200.0, y, 80.0, 20.0)))];
            mac.round(10);
            mac.round(10);
            assert_eq!(mac.sight(), Sight::At(rect(200.0, y, 80.0, 20.0)));
        }
        assert_eq!(
            mac.follower.pause(&View {
                now: mac.now,
                windows: &[],
                hands: mac.hands,
                own_pid: OURS,
            }),
            FRAME
        );
    }

    #[test]
    fn an_app_that_cannot_keep_up_has_no_lines_while_the_wheel_turns() {
        let mut mac = Mac::new();
        mac.run(1_000);
        mac.follower.marks[0].ends[0].took = [MS(30); 3];
        mac.hands.since_wheel = MS(5);
        mac.round(1);
        assert_eq!(mac.sight(), Sight::Hidden);
        mac.hands.since_wheel = MS(160);
        mac.round(1);
        assert_eq!(mac.sight(), Sight::At(BUTTON));
    }

    #[test]
    fn what_is_scrolled_away_lies_in_one_of_four_directions() {
        for (frame, way) in [
            (rect(300.0, 20.0, 80.0, 20.0), Direction::Up),
            (rect(300.0, 900.0, 80.0, 20.0), Direction::Down),
            (rect(-50.0, 300.0, 80.0, 20.0), Direction::Left),
            (rect(900.0, 300.0, 80.0, 20.0), Direction::Right),
        ] {
            let mut mac = Mac::new();
            mac.things = vec![(1, at(frame))];
            mac.run(50);
            assert_eq!(mac.sight(), Sight::Beyond(way));
        }
        // A list in the middle of a window has edges of its own.
        let mut mac = Mac::new();
        let list = rect(100.0, 100.0, 200.0, 150.0);
        let full = Full {
            home: HOME,
            view: Some(list),
            is_covered: true,
        };
        mac.things = vec![(
            1,
            Found::At {
                frame: rect(120.0, 260.0, 80.0, 20.0),
                full: Some(full),
            },
        )];
        mac.run(50);
        assert_eq!(mac.sight(), Sight::Beyond(Direction::Down));
        assert_eq!(mac.last[0].view, list);
    }

    #[test]
    fn a_covered_or_minimized_thing_is_hidden_and_comes_back() {
        let mut mac = Mac::new();
        mac.run(50);
        mac.windows
            .insert(0, window(2, 20, rect(0.0, 0.0, 500.0, 500.0)));
        mac.round(10);
        assert_eq!(mac.sight(), Sight::Hidden);
        // Our own windows let the eye through as they do clicks.
        mac.windows[0].pid = OURS;
        mac.round(10);
        assert_eq!(mac.sight(), Sight::At(BUTTON));
        let app = mac.windows.pop().unwrap();
        mac.round(10);
        assert_eq!(
            mac.sight(),
            Sight::Hidden,
            "minimized, or on another desktop"
        );
        mac.windows.push(app);
        mac.round(10);
        assert_eq!(mac.sight(), Sight::At(BUTTON));
    }

    #[test]
    fn a_sheet_of_the_same_app_covers_only_what_lies_below_it() {
        let covered = |is_covered| {
            let mut mac = Mac::new();
            mac.windows
                .insert(0, window(2, APP, rect(150.0, 150.0, 300.0, 200.0)));
            let full = Full {
                home: HOME,
                view: None,
                is_covered,
            };
            mac.things = vec![(
                1,
                Found::At {
                    frame: BUTTON,
                    full: Some(full),
                },
            )];
            mac.run(50);
            mac.sight()
        };
        assert_eq!(
            covered(false),
            Sight::At(BUTTON),
            "it is a button of the sheet"
        );
        assert_eq!(covered(true), Sight::Hidden);
    }

    #[test]
    fn what_is_gone_leaves_after_a_second_but_a_step_stays() {
        for is_step in [false, true] {
            let mut mac = Mac::new();
            let mut step = mark(1);
            step.is_step = is_step;
            mac.follower = Follower::new();
            mac.follower.draw(vec![step], mac.now);
            mac.run(100);
            mac.things = vec![(1, Found::Gone)];
            mac.run(700);
            assert_eq!(mac.sight(), Sight::Gone);
            mac.run(1_200);
            assert_eq!(mac.last.len(), usize::from(is_step));
        }
    }

    #[test]
    fn a_press_on_the_thing_takes_its_mark_away_unless_it_is_a_step() {
        for is_step in [false, true] {
            let mut mac = Mac::new();
            mac.things.push((2, at(rect(200.0, 300.0, 80.0, 20.0))));
            let mut pressed = mark(1);
            pressed.is_step = is_step;
            mac.follower.draw(vec![], mac.now);
            mac.follower.draw(vec![pressed, mark(2)], mac.now);
            mac.run(100);
            mac.hands.pointer = Point { x: 210.0, y: 210.0 };
            mac.hands.left += 1;
            mac.round(10);
            assert_eq!(mac.last.len(), 2, "it is seen for a moment");
            mac.run(400);
            let left: Vec<u32> = mac.last.iter().map(|p| p.mark.id).collect();
            assert_eq!(left, if is_step { vec![1, 2] } else { vec![2] });
        }
    }

    #[test]
    fn a_step_that_is_done_keeps_its_place_until_its_tick_has_been_seen() {
        let mut mac = Mac::new();
        mac.run(50);
        mac.follower.tick(1, mac.now);
        mac.things = vec![(1, Found::Gone)];
        mac.windows.clear();
        mac.run(300);
        assert_eq!(
            (mac.sight(), mac.last[0].is_ticked),
            (Sight::At(BUTTON), true)
        );
        mac.run(300);
        assert!(mac.last.is_empty());
    }

    #[test]
    fn a_place_found_by_sight_follows_its_window_and_nothing_else() {
        let mac = || {
            let mut mac = Mac::new();
            mac.things = vec![(1, Found::BySight(BUTTON, HOME))];
            mac.run(50);
            assert_eq!(mac.sight(), Sight::At(BUTTON));
            mac
        };
        let mut moved = mac();
        let asked = moved.questions.len();
        moved.windows[0].frame.x += 10.0;
        moved.run(2_000);
        assert_eq!(moved.sight(), Sight::At(rect(210.0, 200.0, 80.0, 20.0)));
        assert_eq!(moved.questions.len(), asked, "nobody can be asked");
        let mut resized = mac();
        resized.windows[0].frame.w += 10.0;
        resized.round(10);
        assert_eq!(resized.sight(), Sight::Gone);
        let mut scrolled = mac();
        scrolled.hands.since_wheel = MS(5);
        scrolled.round(10);
        assert_eq!(scrolled.sight(), Sight::At(BUTTON), "somewhere else");
        scrolled.hands.pointer = Point { x: 300.0, y: 300.0 };
        scrolled.round(10);
        assert_eq!(scrolled.sight(), Sight::Gone);
    }

    #[test]
    fn an_answer_from_the_middle_of_a_movement_does_not_count() {
        let mut mac = Mac::new();
        mac.run(50);
        mac.now += REST;
        let windows = mac.windows.clone();
        let mut view = View {
            now: mac.now,
            windows: &windows,
            hands: idle(),
            own_pid: OURS,
        };
        let question = mac.follower.round(&view).1.expect("half a second is over");
        // The app answers from before the movement, and the window is somewhere else when that arrives.
        let moved = [window(1, APP, rect(300.0, 100.0, 600.0, 400.0))];
        view.windows = &moved;
        let answer = Answer {
            of: question.of,
            found: at(BUTTON),
            took: MS(2),
        };
        mac.follower.hear(answer, &view);
        mac.follower.round(&view);
        let right = rect(400.0, 200.0, 80.0, 20.0);
        assert_eq!(mac.follower.sights(), [(1, Sight::At(right))]);
    }

    #[test]
    fn a_lost_question_is_asked_again() {
        let mut mac = Mac::new();
        mac.things.clear();
        mac.run(900);
        assert!(mac.follower.sights().is_empty(), "nobody has seen it");
        assert_eq!(mac.questions.len(), 1, "never two at once");
        mac.run(400);
        assert_eq!(mac.questions.len(), 2);
    }

    #[test]
    fn a_locked_screen_or_another_display_ends_the_drawing() {
        let one = vec![rect(0.0, 0.0, 1500.0, 900.0)];
        let mut mac = Mac::new();
        assert!(mac.follower.wants_screen(mac.now));
        mac.follower.check_screen(true, one.clone(), mac.now);
        mac.follower.check_screen(true, one.clone(), mac.now);
        assert_eq!(mac.follower.marks.len(), 1);
        assert!(!mac.follower.wants_screen(mac.now));
        mac.follower.check_screen(true, vec![], mac.now);
        assert!(mac.follower.marks.is_empty());
        let mut mac = Mac::new();
        mac.follower.check_screen(false, one, mac.now);
        assert!(mac.follower.marks.is_empty());
    }

    #[test]
    fn a_slip_for_keys_follows_the_window_in_front() {
        let mut mac = Mac::new();
        let mut keys = mark(1);
        keys.at = Anchor::Window;
        mac.follower = Follower::new();
        mac.follower.draw(vec![keys], mac.now);
        mac.round(10);
        assert_eq!(mac.sight(), Sight::At(WINDOW));
        let other = rect(0.0, 0.0, 300.0, 300.0);
        mac.windows.insert(0, window(3, 30, other));
        mac.round(10);
        assert_eq!(mac.sight(), Sight::At(other));
        assert!(mac.questions.is_empty());
        mac.hands.pointer = Point { x: 10.0, y: 10.0 };
        mac.hands.left += 1;
        mac.run(500);
        assert_eq!(
            mac.last.len(),
            1,
            "a press in the window is not about the slip"
        );
    }

    /// Counts how often somebody looks.
    struct Counted {
        looks: AtomicUsize,
    }

    impl Look for Counted {
        fn windows(&self) -> Vec<Listed> {
            self.looks.fetch_add(1, SeqCst);
            vec![window(1, APP, WINDOW)]
        }
        fn hands(&self) -> Hands {
            idle()
        }
        fn is_watched(&self) -> bool {
            true
        }
        fn displays(&self) -> Vec<Rect> {
            vec![]
        }
        fn ask(&self, question: Question, reply: Reply) {
            reply(Answer {
                of: question.of,
                found: at(BUTTON),
                took: MS(1),
            });
        }
    }

    #[test]
    fn the_board_draws_at_once_and_rests_when_nothing_is_drawn() {
        let desk = Arc::new(Counted {
            looks: AtomicUsize::new(0),
        });
        let (send, shown) = mpsc::channel();
        let board = Board::over(desk.clone(), OURS, move |placed| {
            let _ = send.send((Instant::now(), placed));
        });
        std::thread::sleep(MS(80));
        assert_eq!(desk.looks.load(SeqCst), 0, "no work before the first mark");
        assert!(board.sights().is_empty());

        board.draw(vec![mark(1)]);
        let limit = Duration::from_secs(5);
        let visible = |(_, placed): &(Instant, Vec<Placed>)| {
            placed.first().is_some_and(|p| p.sight == Sight::At(BUTTON))
        };
        while !visible(&shown.recv_timeout(limit).unwrap()) {}
        assert_eq!(board.sights(), [(1, Sight::At(BUTTON))]);

        board.draw(vec![]);
        while !shown.recv_timeout(limit).unwrap().1.is_empty() {}
        std::thread::sleep(MS(80));
        let looks = desk.looks.load(SeqCst);
        std::thread::sleep(MS(300));
        assert_eq!(desk.looks.load(SeqCst), looks, "nothing runs");
        assert!(board.sights().is_empty());

        board.draw(vec![mark(2)]);
        while !visible(&shown.recv_timeout(limit).unwrap()) {}
        drop(board);
        while !shown.recv_timeout(limit).unwrap().1.is_empty() {}
        assert!(shown.recv_timeout(limit).is_err(), "the thread has ended");
    }
}
