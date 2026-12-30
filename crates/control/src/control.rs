use crate::{
    act::{self, Env},
    apps,
    ax::{
        self,
        element::Element as AxElement,
        session::{Look, Session},
        worker::{Outcome, Workers},
    },
    capture, coords,
    hand::{Authority, Chord, Hand, Held, KeyMap, OwnPosts, Quartz, pointer},
    liveness::Liveness,
    lock, ocr, permissions,
    pixels::{Patch, Pixels},
    process::ProcessId,
    protected,
    refs::{Owner, Proof, Refs, Spot},
    takeover, text,
    watch::Watcher,
    windows,
    windows::{WindowId, WindowTable},
};
use contract::{
    AppInfo, ControlError, Effect, Element, Entry, Epoch, Frame, Guard, Input, Perceive, Point,
    Rect, Ref, Snapshot, Source, States, Target, Tell, Watched, WindowInfo, WindowRef,
};
use objc2::MainThreadMarker;
use policy::{Execute, Permit};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

/// Time to read one element again, including the row around it.
const RESOLVE_TIME: Duration = Duration::from_millis(1500);
const FIND_TIME: Duration = Duration::from_millis(2500);
const CAPTURE_TIME: Duration = Duration::from_secs(4);
/// Time for one action, before the extra that long text gets.
const ACTION_TIME: Duration = Duration::from_secs(12);
/// Longer than any single accessibility request, so that a worker can finish and report.
const GRACE: Duration = Duration::from_millis(2500);

/// The real Mac. One per process.
pub struct Control {
    pub(crate) own_pid: i32,
    live: Arc<Liveness>,
    held: Arc<Held>,
    pub(crate) own_posts: Arc<OwnPosts>,
    workers: Workers,
    refs: Arc<Refs>,
    pub(crate) windows: Arc<WindowTable>,
    keys: Mutex<Arc<KeyMap>>,
    last_id: AtomicU64,
    /// Process in the last snapshot. Shortcuts and menus were judged against that one.
    judged: Mutex<Option<i32>>,
    watcher: Watcher,
}

impl Control {
    /// Shows no prompt and touches no other app.
    pub fn new(main: MainThreadMarker, live: Arc<Liveness>) -> Self {
        AxElement::set_global_timeout();
        Self::with_keys(KeyMap::read(main), live)
    }

    fn with_keys(keys: KeyMap, live: Arc<Liveness>) -> Self {
        let own_posts = Arc::new(OwnPosts::default());
        Self {
            own_pid: std::process::id() as i32,
            live,
            held: Arc::new(Held::new(Arc::new(Quartz::new(own_posts.clone())))),
            own_posts,
            workers: Workers::new(),
            refs: Arc::default(),
            windows: Arc::default(),
            keys: Mutex::new(Arc::new(keys)),
            last_id: AtomicU64::new(0),
            judged: Mutex::new(None),
            watcher: Watcher::default(),
        }
    }

    /// Call this when a run starts and when the input source changes, or shortcuts keep using the
    /// old keyboard layout.
    pub fn refresh_keyboard_layout(&self, main: MainThreadMarker) {
        *lock(&self.keys) = Arc::new(KeyMap::read(main));
    }

    /// Prepare the app in front before the first command, for example while the person is still
    /// talking. Chromium apps need a few seconds to build their tree.
    pub fn warm(&self) -> Result<(), ControlError> {
        let app = self.reachable(apps::frontmost(self.own_pid)?)?;
        self.on_app(&app, RESOLVE_TIME, |_, _| Ok(()))
    }

    /// The app in front, provided it is the one that a shortcut or menu choice was judged for, and still the one the
    /// last snapshot showed.
    fn judged_app(&self, wanted: &AppInfo) -> Result<AppInfo, ControlError> {
        let front = self.frontmost()?;
        if front.pid != wanted.pid || *lock(&self.judged) != Some(front.pid) {
            return Err(ControlError::WindowChanged);
        }
        self.reachable(front)
    }

    /// Refuses a locked screen and system prompts, then apps that macOS does not let us control.
    pub(crate) fn reachable(&self, app: AppInfo) -> Result<AppInfo, ControlError> {
        protected::refuse_locked_screen()?;
        protected::refuse_protected(app.pid)?;
        if permissions::can_control(&app.bundle_id) {
            Ok(app)
        } else {
            Err(ax::not_allowed(&app))
        }
    }

    pub(crate) fn call<T: Send + 'static>(
        &self,
        app: &AppInfo,
        patience: Duration,
        job: impl FnOnce(&mut Session) -> T + Send + 'static,
    ) -> Result<Outcome<T>, ControlError> {
        let (refs, windows, info) = (self.refs.clone(), self.windows.clone(), app.clone());
        self.workers.call(
            app,
            patience,
            move |process| Session::open(info, process, refs, windows),
            job,
        )
    }

    /// The same without waiting. Whoever wants to know the result has to send it from the job.
    pub(crate) fn post(
        &self,
        app: &AppInfo,
        job: impl FnOnce(&mut Session) + Send + 'static,
    ) -> Result<(), ControlError> {
        let (refs, windows, info) = (self.refs.clone(), self.windows.clone(), app.clone());
        let open = move |process| Session::open(info, process, refs, windows);
        self.workers.post(app, open, job)
    }

    /// Read something on the app's own thread.
    pub(crate) fn on_app<T: Send + 'static>(
        &self,
        app: &AppInfo,
        time: Duration,
        job: impl FnOnce(&mut Session, Instant) -> Result<T, ControlError> + Send + 'static,
    ) -> Result<T, ControlError> {
        let deadline = Instant::now() + time;
        self.call(app, time + Duration::from_millis(500), move |s| {
            job(s, deadline)
        })?
        .or_hung(&app.name)
    }

    fn next_id(&self) -> u64 {
        self.last_id.fetch_add(1, SeqCst) + 1
    }

    pub(crate) fn owner(&self, r: Ref) -> Result<Owner, ControlError> {
        match self.refs.owner(r) {
            Some(Owner::App(_, process)) if !process.is_alive() => {
                Err(ControlError::StaleRef { r })
            }
            Some(owner) => Ok(owner),
            None => Err(ControlError::StaleRef { r }),
        }
    }

    fn shoot(
        &self,
        window: WindowRef,
        patience: Duration,
    ) -> Result<(WindowId, capture::Shot), ControlError> {
        let id = self.windows.lookup(window)?;
        protected::refuse_locked_screen()?;
        protected::refuse_protected(id.process.pid)?;
        let listed = id.id.ok_or_else(|| ControlError::NotFound {
            what: format!("window {window} on screen"),
        })?;
        Ok((id, capture::window(listed, self.own_pid, patience)?))
    }

    /// Add text read by sight when Accessibility has little to say, as with canvases and games.
    pub(crate) fn add_text_by_sight(&self, app: &AppInfo, look: &mut Look, deadline: Instant) {
        const WORTHWHILE: Duration = Duration::from_millis(150);
        let left = deadline.saturating_duration_since(Instant::now());
        if !is_sparse(&look.elements, look.coverage)
            || left < WORTHWHILE
            || !permissions::can_record_screen()
        {
            return;
        }
        let window = look.window.window;
        let lines = self
            .shoot(window, left)
            .and_then(|(_, shot)| Ok((shot.region, ocr::read(shot.image, shot.region, deadline)?)));
        match lines {
            Ok((region, lines)) => {
                let new: Vec<_> = lines
                    .into_iter()
                    .filter(|l| !is_known(&look.elements, l))
                    .collect();
                for line in new {
                    let spot = Spot {
                        app: app.clone(),
                        window,
                        window_frame: region,
                        at: line.frame.center(),
                        frame: Some(line.frame),
                        role: "text",
                        name: line.text.clone(),
                        proof: Proof::Text(line.text.clone()),
                    };
                    let r = self.refs.add(Owner::Spot(Arc::new(spot)));
                    look.elements.push(Element {
                        r,
                        role: "text".into(),
                        identifier: None,
                        name: line.text,
                        value: None,
                        states: States::default(),
                        frame: Some(line.frame),
                        group: None,
                        depth: 0,
                        secure: false,
                        multiline: false,
                        url: None,
                        source: Source::Ocr,
                    });
                }
            }
            Err(error) => {
                tracing::debug!(%error, "no text by sight");
                look.partial = true;
            }
        }
    }

    pub(crate) fn numbered(&self, app: AppInfo, look: Look) -> Snapshot {
        let Look {
            window,
            focus,
            elements,
            partial,
            coverage,
        } = look;
        Snapshot {
            id: self.next_id(),
            app,
            window,
            focus,
            elements,
            partial,
            coverage,
        }
    }

    /// Look again and insist that the same thing is still at the same place.
    pub(crate) fn check_spot(&self, r: Ref, spot: &Spot) -> Result<(), ControlError> {
        let stale = || ControlError::StaleRef { r };
        let (_, shot) = self.shoot(spot.window, CAPTURE_TIME)?;
        if !coords::same_place(shot.region, spot.window_frame) {
            return Err(stale());
        }
        let same = match &spot.proof {
            Proof::Text(wanted) => {
                let lines = ocr::read(shot.image, shot.region, Instant::now() + CAPTURE_TIME)?;
                lines
                    .iter()
                    .any(|l| l.frame.contains(spot.at) && ocr::same_text(&l.text, wanted))
            }
            Proof::Looks(wanted) => {
                Patch::around(&Pixels::from_image(&shot.image.0)?, shot.region, spot.at)
                    .is_some_and(|now| now.looks_like(wanted))
            }
        };
        if same { Ok(()) } else { Err(stale()) }
    }

    /// Run an action on the app's thread. If it outlives our patience, say what is known: nothing
    /// happened yet, or it cannot be told.
    pub(crate) fn act(
        &self,
        app: &AppInfo,
        hand: Hand,
        job: impl FnOnce(&mut Session, &Hand) -> Result<Effect, ControlError> + Send + 'static,
    ) -> Result<Effect, ControlError> {
        // A click that was waited for is made behind other windows, and brings nothing to the front.
        let is_next = *lock(&self.judged) == Some(app.pid);
        if is_next {
            act::let_pass(&hand, app, self.own_pid)?;
        }
        let acted = hand.acted();
        let patience = hand.deadline().saturating_duration_since(Instant::now()) + GRACE;
        match self.call(app, patience, move |s| job(s, &hand))? {
            Outcome::Done(result) => result,
            Outcome::StillRunning if acted.load(SeqCst) => Ok(Effect::Unknown),
            Outcome::StillRunning | Outcome::NeverRan => Err(ControlError::AppHung {
                app: app.name.clone(),
            }),
        }
    }

    /// Act on a referenced target, through its app or by sight.
    pub(crate) fn act_on(
        &self,
        target: Target,
        hand: Hand,
        by_app: impl FnOnce(&mut Session, &Hand, &Env, &Target) -> Result<Effect, ControlError>
        + Send
        + 'static,
        by_sight: impl FnOnce(&mut Session, &Hand, &Env, &Spot) -> Result<Effect, ControlError>
        + Send
        + 'static,
    ) -> Result<Effect, ControlError> {
        match self.owner(target.r)? {
            Owner::App(app, _) => {
                let app = self.reachable(app)?;
                let env = self.env();
                self.act(&app, hand, move |s, hand| by_app(s, hand, &env, &target))
            }
            Owner::Spot(spot) => {
                let app = self.reachable(spot.app.clone())?;
                if !act::same_target(&target, &spot_target(target.r, &spot)) {
                    return Err(ControlError::StaleRef { r: target.r });
                }
                self.check_spot(target.r, &spot)?;
                let env = self.env();
                self.act(&app, hand, move |s, hand| by_sight(s, hand, &env, &spot))
            }
        }
    }

    pub(crate) fn env(&self) -> Env {
        Env {
            keys: lock(&self.keys).clone(),
        }
    }
}

pub(crate) fn spot_target(r: Ref, spot: &Spot) -> Target {
    Target {
        r,
        role: spot.role.into(),
        name: spot.name.clone(),
        // Words are read again from the picture each time. Anything else has only the name it was given.
        confirmed_name: matches!(spot.proof, Proof::Text(_)),
        identifier: None,
        secure: false,
        multiline: false,
        frame: spot.frame,
        point: Some(spot.at),
    }
}

/// One kind of line break, and nothing a keyboard could not type into a text.
fn with_plain_text(input: Input) -> Result<Input, ControlError> {
    let Input::Type { target, text, mode } = input else {
        return Ok(input);
    };
    let text = text
        .replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    if text.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err(ControlError::Failed {
            message: "the text contains control characters".into(),
        });
    }
    Ok(Input::Type { target, text, mode })
}

/// Too little to work with: hardly any named elements, covering hardly any of the window.
fn is_sparse(elements: &[Element], coverage: f32) -> bool {
    elements.iter().filter(|e| !e.name.is_empty()).count() < 12 && coverage < 0.15
}

/// Text that Accessibility already reported, or that sits in a secret field.
fn is_known(elements: &[Element], line: &ocr::Line) -> bool {
    elements.iter().any(|e| {
        let covers = e.frame.is_some_and(|f| f.contains(line.frame.center()));
        covers
            && (e.secure
                || ocr::same_text(&e.name, &line.text)
                || e.value
                    .as_deref()
                    .is_some_and(|v| text::fold(v).contains(&text::fold(&line.text))))
    })
}

impl Guard for Control {
    fn begin(&self) -> Epoch {
        self.live.begin()
    }

    fn stop(&self) -> Epoch {
        self.live.stop()
    }

    fn check(&self, epoch: Epoch) -> Result<(), ControlError> {
        self.live.check(epoch)
    }
}

impl Control {
    /// The ordinary windows among these, with their apps. Not ours.
    fn of_apps(&self, listed: Vec<windows::Listed>) -> Vec<(AppInfo, WindowInfo)> {
        const SMALLEST: f64 = 40.0;
        let mut apps: HashMap<i32, Option<(AppInfo, ProcessId)>> = HashMap::new();
        let mut out = vec![];
        for w in listed {
            if w.pid == self.own_pid
                || w.layer != 0
                || w.alpha <= 0.0
                || w.frame.w < SMALLEST
                || w.frame.h < SMALLEST
            {
                continue;
            }
            let app = apps
                .entry(w.pid)
                .or_insert_with(|| apps::info(w.pid).zip(ProcessId::of(w.pid)));
            if let Some((app, process)) = app {
                let window = self.windows.reference(WindowId {
                    process: *process,
                    id: Some(w.id),
                });
                out.push((
                    app.clone(),
                    WindowInfo {
                        window,
                        title: w.title,
                        frame: w.frame,
                        modal: false,
                    },
                ));
            }
        }
        out
    }
}

impl Perceive for Control {
    fn frontmost(&self) -> Result<AppInfo, ControlError> {
        apps::frontmost(self.own_pid)
    }

    fn windows(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        Ok(self.of_apps(windows::on_screen()))
    }

    fn everything_open(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        Ok(self.of_apps(windows::everywhere()))
    }

    fn installed_apps(&self) -> Result<Vec<AppInfo>, ControlError> {
        Ok(apps::installed())
    }

    fn snapshot(&self, time: Duration) -> Result<Snapshot, ControlError> {
        let deadline = Instant::now() + time;
        let app = self.reachable(self.frontmost()?)?;
        // Holds for an app without a window as well, whose shortcuts and menus work.
        *lock(&self.judged) = Some(app.pid);
        // The walk leaves a little time for the reads around it.
        let walk_until = deadline - time.mul_f32(0.15);
        let mut look = match self.call(&app, time, move |s| s.look(walk_until))? {
            Outcome::Done(look) => look?,
            Outcome::NeverRan | Outcome::StillRunning => {
                return Err(ControlError::AppHung { app: app.name });
            }
        };
        self.add_text_by_sight(&app, &mut look, deadline);
        Ok(self.numbered(app, look))
    }

    fn find(&self, query: &str) -> Result<Vec<Element>, ControlError> {
        let app = self.reachable(self.frontmost()?)?;
        let query = query.to_owned();
        self.on_app(&app, FIND_TIME, move |s, deadline| s.find(&query, deadline))
    }

    fn resolve(&self, r: Ref) -> Result<Target, ControlError> {
        match self.owner(r)? {
            Owner::App(app, _) => {
                let app = self.reachable(app)?;
                self.on_app(&app, RESOLVE_TIME, move |s, deadline| {
                    Ok(s.resolve(r, deadline)?.target(r))
                })
            }
            Owner::Spot(spot) => {
                self.check_spot(r, &spot)?;
                Ok(spot_target(r, &spot))
            }
        }
    }

    fn capture(&self, window: WindowRef) -> Result<Frame, ControlError> {
        let (_, shot) = self.shoot(window, CAPTURE_TIME)?;
        let pixels = Pixels::from_image(&shot.image.0)?;
        Ok(Frame {
            id: self.next_id(),
            window: Some(window),
            region: shot.region,
            width: pixels.width as u32,
            height: pixels.height as u32,
            png: pixels.to_png()?,
        })
    }

    fn glimpse(&self, window: WindowRef, longest: u32) -> Result<Frame, ControlError> {
        let (_, shot) = self.shoot(window, CAPTURE_TIME)?;
        let pixels = Pixels::within(&shot.image.0, longest as usize)?;
        Ok(Frame {
            id: self.next_id(),
            window: Some(window),
            region: shot.region,
            width: pixels.width as u32,
            height: pixels.height as u32,
            png: pixels.to_png()?,
        })
    }

    fn read_by_sight(&self, window: WindowRef, area: Rect) -> Result<Vec<String>, ControlError> {
        const READING_TIME: Duration = Duration::from_millis(1500);
        let (_, shot) = self.shoot(window, CAPTURE_TIME)?;
        let lines = ocr::read(shot.image, shot.region, Instant::now() + READING_TIME)?;
        let mut inside: Vec<ocr::Line> = lines
            .into_iter()
            .filter(|l| area.contains(l.frame.center()))
            .collect();
        inside.sort_by(|a, b| a.frame.y.total_cmp(&b.frame.y));
        Ok(inside.into_iter().map(|l| l.text).collect())
    }

    fn adopt_point(&self, frame: &Frame, point: Point, name: &str) -> Result<Target, ControlError> {
        let window = frame.window.ok_or(ControlError::WindowChanged)?;
        let id = self.windows.lookup(window)?;
        let app = apps::info(id.process.pid).ok_or(ControlError::WindowChanged)?;
        let app = self.reachable(app)?;
        let screen = windows::on_screen();
        check_adoption(&screen, id.id, frame.region, point, self.own_pid)?;
        windows::owners_at(&screen, point)
            .filter(|pid| *pid != app.pid)
            .try_for_each(protected::refuse_protected)?;

        let known = self.on_app(&app, RESOLVE_TIME, move |s, deadline| {
            Ok(s.control_at(point, window, deadline)?
                .map(|(r, live)| live.target(r)))
        })?;
        if let Some(target) = known {
            // An unnamed control stays unnamed. The caller's words describe it but do not identify it.
            return Ok(Target {
                point: Some(point),
                ..target
            });
        }
        let picture = Pixels::from_png(&frame.png)?;
        let looks =
            Patch::around(&picture, frame.region, point).ok_or(ControlError::WindowChanged)?;
        let spot = Spot {
            app,
            window,
            window_frame: frame.region,
            at: point,
            frame: None,
            role: "spot",
            name: text::line(name, text::MAX_NAME),
            proof: Proof::Looks(Box::new(looks)),
        };
        let target = |r| spot_target(r, &spot);
        let r = self.refs.add(Owner::Spot(Arc::new(spot.clone())));
        Ok(target(r))
    }

    fn app_for_url(&self, url: &str) -> Result<AppInfo, ControlError> {
        act::app_for_url(url)
    }

    fn entry(&self) -> Entry {
        let (since_key, since_touch) = takeover::stillness();
        Entry {
            protected: protected::secure_input_active() || protected::screen_is_locked(),
            since_key,
            since_touch,
            left: takeover::let_go(false),
            right: takeover::let_go(true),
            pointer: pointer().unwrap_or_default(),
        }
    }

    fn other_names(&self) -> Vec<AppInfo> {
        apps::other_names()
    }

    fn snapshot_of(&self, window: WindowRef, time: Duration) -> Result<Snapshot, ControlError> {
        ax::behind::snapshot_of(self, window, time)
    }

    fn home_of(&self, r: Ref) -> Result<(AppInfo, WindowRef), ControlError> {
        ax::behind::home_of(self, r)
    }

    fn watch(&self, what: Watched, tell: Tell) -> Result<Box<dyn Send>, ControlError> {
        self.watcher.watch(self, what, tell)
    }
}

/// The window must still be where the picture showed it, with nothing in front at that point.
fn check_adoption(
    screen: &[windows::Listed],
    id: Option<u32>,
    region: Rect,
    point: Point,
    own_pid: i32,
) -> Result<(), ControlError> {
    let window = screen
        .iter()
        .find(|w| Some(w.id) == id)
        .filter(|w| coords::same_place(w.frame, region))
        .ok_or(ControlError::WindowChanged)?;
    let on_top = windows::top_at(screen, point, own_pid)
        .is_some_and(|top| top.id == window.id || (top.pid == window.pid && top.layer > 0));
    if region.contains(point) && on_top {
        Ok(())
    } else {
        Err(ControlError::WindowChanged)
    }
}

impl Execute for Control {
    fn execute(&self, permit: Permit) -> Result<Effect, ControlError> {
        let (input, authority) = Authority::redeem(permit);
        let input = with_plain_text(input)?;
        let extra = match &input {
            Input::Type { text, .. } => {
                Duration::from_millis(8) * text.chars().count().min(2000) as u32
            }
            _ => Duration::ZERO,
        };
        let hand = Hand::new(
            authority,
            self.live.clone(),
            self.held.clone(),
            Instant::now() + ACTION_TIME + extra,
        );
        hand.admit()?;
        protected::refuse_locked_screen()?;
        match input {
            Input::Click {
                target,
                button,
                count,
            } => self.act_on(
                target,
                hand,
                move |s, hand, _, target| act::click(s, hand, target, button, count),
                move |s, hand, _, spot| act::click_spot(s, hand, spot, button, count),
            ),
            Input::Type { target, text, mode } => {
                if target.secure {
                    return Err(ControlError::SecureInput);
                }
                let again = text.clone();
                self.act_on(
                    target,
                    hand,
                    move |s, hand, env, target| act::type_text(s, hand, env, target, &text, mode),
                    move |s, hand, env, spot| act::type_at_spot(s, hand, env, spot, &again, mode),
                )
            }
            Input::Scroll { target, dir } => self.act_on(
                target,
                hand,
                move |s, hand, _, target| act::scroll(s, hand, target, dir),
                move |s, hand, _, spot| act::scroll_spot(s, hand, spot, dir),
            ),
            Input::Drag { from, to, into } => act::drag(self, hand, from, to, into),
            Input::Select { target, text } => act::select(self, hand, target, &text),
            Input::Slide { target, to } => act::slide(self, hand, target, to),
            Input::Hover { target } => act::hover(self, hand, target),
            Input::Key { app, keys } => {
                let chord = Chord::parse(&keys)?;
                let app = self.judged_app(&app)?;
                let env = self.env();
                self.act(&app, hand, move |s, hand| act::key(s, hand, &env, chord))
            }
            Input::Media { action } => act::media(&hand, action),
            Input::Menu { app, path } => {
                let app = self.judged_app(&app)?;
                self.act(&app, hand, move |s, hand| act::menu(s, hand, &path))
            }
            Input::OpenApp { bundle_id } => act::open_app(&hand, &bundle_id, self.own_pid),
            Input::OpenUrl { url } => match act::open_url(&hand, &url)? {
                // The link is already open. Not being allowed to look is no reason to report failure.
                Some(app) if permissions::can_control(&app.bundle_id) => Ok(self
                    .act(&app, hand, move |s, hand| act::shows_page(s, hand, &url))
                    .unwrap_or(Effect::Unknown)),
                _ => Ok(Effect::Unknown),
            },
            Input::FocusWindow { window } => {
                let id = self.windows.lookup(window)?;
                let app =
                    self.reachable(apps::info(id.process.pid).ok_or(ControlError::WindowChanged)?)?;
                self.act(&app, hand, move |s, hand| act::focus_window(s, hand, id.id))
            }
        }
    }

    fn release_all(&self) {
        self.held.release_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Listed;

    fn listed(id: u32, pid: i32, layer: i32, frame: Rect) -> Listed {
        Listed {
            id,
            pid,
            layer,
            title: String::new(),
            frame,
            alpha: 1.0,
        }
    }

    const REGION: Rect = Rect {
        x: -500.0,
        y: 0.0,
        w: 400.0,
        h: 300.0,
    };
    const INSIDE: Point = Point { x: -400.0, y: 50.0 };

    #[test]
    fn a_point_is_adopted_only_where_the_picture_still_holds() {
        let target = listed(1, 10, 0, REGION);
        let check = |screen: &[Listed], p| check_adoption(screen, Some(1), REGION, p, 99);
        assert_eq!(check(std::slice::from_ref(&target), INSIDE), Ok(()));
        assert_eq!(
            check(&[listed(7, 99, 102, REGION), target.clone()], INSIDE),
            Ok(()),
            "our own pointer is click-through"
        );
        assert_eq!(
            check(&[listed(3, 10, 101, REGION), target.clone()], INSIDE),
            Ok(()),
            "the app's own menu"
        );
        assert_eq!(
            check(&[listed(2, 20, 0, REGION), target.clone()], INSIDE),
            Err(ControlError::WindowChanged),
            "covered"
        );
        assert_eq!(
            check(&[target], Point { x: 5.0, y: 5.0 }),
            Err(ControlError::WindowChanged),
            "outside"
        );
        let moved = listed(
            1,
            10,
            0,
            Rect {
                x: -490.0,
                ..REGION
            },
        );
        assert_eq!(check(&[moved], INSIDE), Err(ControlError::WindowChanged));
        assert_eq!(check(&[], INSIDE), Err(ControlError::WindowChanged));
    }

    fn element(name: &str, secure: bool) -> Element {
        Element {
            r: Ref(1),
            role: "field".into(),
            identifier: None,
            name: name.into(),
            value: None,
            states: States::default(),
            frame: Some(REGION),
            group: None,
            depth: 0,
            secure,
            multiline: false,
            url: None,
            source: Source::Accessibility,
        }
    }

    #[test]
    fn text_by_sight_skips_what_is_known_and_what_is_secret() {
        let line = |t: &str| ocr::Line {
            text: t.into(),
            frame: Rect {
                x: -450.0,
                y: 10.0,
                w: 50.0,
                h: 10.0,
            },
            confidence: 1.0,
        };
        assert!(is_known(&[element("Save", false)], &line("save")));
        assert!(!is_known(&[element("Save", false)], &line("Score 12")));
        assert!(is_known(&[element("Password", true)], &line("hunter2")));
        let filled = Element {
            value: Some("Dear Dana, thanks".into()),
            ..element("Body", false)
        };
        assert!(is_known(&[filled], &line("Dear Dana")));
    }

    #[test]
    fn typed_text_cannot_smuggle_control_keys() {
        let target = Target {
            r: Ref(1),
            role: "field".into(),
            name: String::new(),
            confirmed_name: true,
            identifier: None,
            secure: false,
            multiline: false,
            frame: None,
            point: None,
        };
        let typed = |text: &str| {
            with_plain_text(Input::Type {
                target: target.clone(),
                text: text.into(),
                mode: contract::TypeMode::Insert,
            })
        };
        assert!(
            matches!(typed("a\r\nb\rc\u{2028}d"), Ok(Input::Type { text, .. }) if text == "a\nb\nc\nd")
        );
        for bad in ["\u{1b}", "a\u{3}", "\u{8}"] {
            assert!(typed(bad).is_err());
        }
    }

    #[test]
    fn a_shortcut_needs_a_snapshot_of_the_app_it_goes_to() {
        let control = Control::with_keys(KeyMap::default(), Arc::default());
        let app = |pid| AppInfo {
            bundle_id: String::new(),
            name: String::new(),
            pid,
        };
        // Without a window server session there is no app in front, and every answer below is an error anyway.
        let front = control.frontmost().map_or(-2, |a| a.pid);
        assert!(
            control.judged_app(&app(front)).is_err(),
            "nothing was looked at yet"
        );
        *lock(&control.judged) = Some(-1);
        assert!(
            control.judged_app(&app(-1)).is_err(),
            "another app came to the front"
        );
        *lock(&control.judged) = Some(front);
        assert_eq!(
            control.judged_app(&app(-1)),
            Err(ControlError::WindowChanged),
            "it was judged for another app"
        );
    }

    #[test]
    fn a_name_is_confirmed_only_when_it_was_read() {
        let spot = |proof| Spot {
            app: AppInfo {
                bundle_id: String::new(),
                name: String::new(),
                pid: 1,
            },
            window: WindowRef(1),
            window_frame: REGION,
            at: INSIDE,
            frame: None,
            role: "spot",
            name: "Send".into(),
            proof,
        };
        let read = spot(Proof::Text("Send".into()));
        assert!(spot_target(Ref(1), &read).confirmed_name);
        let picture = Pixels {
            width: 64,
            height: 64,
            rgb: vec![0; 64 * 64 * 3],
        };
        let looks = Patch::around(&picture, REGION, INSIDE).unwrap();
        let described = spot(Proof::Looks(Box::new(looks)));
        assert!(!spot_target(Ref(1), &described).confirmed_name);
    }

    #[test]
    fn sight_is_used_only_when_there_is_little_to_read() {
        let many: Vec<_> = (0..12).map(|i| element(&format!("b{i}"), false)).collect();
        assert!(is_sparse(&[], 0.0));
        assert!(is_sparse(&[element("", false)], 0.1));
        assert!(!is_sparse(&many, 0.05));
        assert!(
            !is_sparse(&[element("Body", false)], 0.8),
            "one large text area is enough"
        );
    }
}

/// These touch the real Mac, so they run only by hand: `cargo test -p control -- --ignored`.
#[cfg(test)]
mod live {
    use super::*;
    use contract::TypeMode;
    use policy::{AppRule, Context, Gate, Verdict};

    fn control() -> (Control, Arc<Liveness>) {
        AxElement::set_global_timeout();
        let live = Arc::new(Liveness::new());
        (Control::with_keys(KeyMap::default(), live.clone()), live)
    }

    const TIME: Duration = Duration::from_secs(2);

    #[test]
    #[ignore = "needs permission to control the app in front"]
    fn front_window_reads_and_every_reference_resolves() {
        let (control, _) = control();
        let started = Instant::now();
        let snapshot = control.snapshot(TIME).unwrap();
        println!(
            "{} elements in {:?}, coverage {:.2}, partial {}",
            snapshot.elements.len(),
            started.elapsed(),
            snapshot.coverage,
            snapshot.partial
        );
        assert!(!snapshot.elements.is_empty());
        assert!(
            snapshot
                .elements
                .iter()
                .all(|e| !e.secure || e.value.is_none())
        );
        let resolved = snapshot
            .elements
            .iter()
            .filter(|e| control.resolve(e.r).is_ok_and(|t| t.name == e.name))
            .count();
        assert!(
            resolved * 10 >= snapshot.elements.len() * 9,
            "{resolved} of {}",
            snapshot.elements.len()
        );
        let again = control.snapshot(TIME).unwrap();
        let kept = again
            .elements
            .iter()
            .filter(|e| snapshot.elements.iter().any(|o| o.r == e.r))
            .count();
        assert!(
            kept * 10 >= again.elements.len() * 9,
            "references are stable while nothing changes"
        );
    }

    #[test]
    #[ignore = "needs Screen Recording"]
    fn front_window_is_captured_with_an_exact_transform() {
        let (control, _) = control();
        let (_, window) = control.windows().unwrap().into_iter().next().unwrap();
        let frame = control.capture(window.window).unwrap();
        assert!(f64::from(frame.width * frame.height) <= coords::MAX_PIXELS);
        assert!(coords::same_place(frame.region, window.frame));
        let picture = Pixels::from_png(&frame.png).unwrap();
        assert_eq!(
            (picture.width, picture.height),
            (frame.width as usize, frame.height as usize)
        );
    }

    #[test]
    #[ignore = "needs permission to control TextEdit, with an empty document in front"]
    fn typing_into_textedit_is_confirmed_and_a_stale_epoch_is_refused() {
        let (control, live) = control();
        let mut gate = Gate::default();
        let snapshot = control.snapshot(TIME).unwrap();
        assert_eq!(snapshot.app.bundle_id, "com.apple.TextEdit");
        let field = snapshot
            .elements
            .iter()
            .find(|e| e.role == "field")
            .unwrap();
        let epoch = live.begin();
        gate.begin_task("type hello in TextEdit", epoch);
        let mut permit = || {
            let input = Input::Type {
                target: control.resolve(field.r).unwrap(),
                text: "hello".into(),
                mode: TypeMode::Insert,
            };
            match gate.judge(
                input,
                &Context {
                    app: &snapshot.app,
                    rule: AppRule::Allow,
                    snapshot: &snapshot,
                    receiver: None,
                },
                epoch,
            ) {
                Verdict::Allow(permit) => permit,
                other => panic!("{other:?}"),
            }
        };
        assert!(matches!(
            control.execute(permit()),
            Ok(Effect::Confirmed { .. })
        ));
        let stale = permit();
        live.stop();
        assert_eq!(control.execute(stale), Err(ControlError::Cancelled));
    }
}
