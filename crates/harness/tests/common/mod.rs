//! A scripted Mac and a scripted model. No real screen, input or engine is involved.
#![allow(dead_code)] // Each test file uses a different part.

use contract::{
    ui::{Approval, Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
    *,
};
use harness::{Config, Handle, Pace, World, spawn};
use policy::{Execute, Permit};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::{sync::mpsc::UnboundedReceiver, time::timeout};

/// As much of a PNG as anybody here looks at.
pub const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub fn info(name: &str) -> AppInfo {
    let bundle_id = match name {
        "Mail" => "com.apple.mail",
        "Safari" => "com.apple.Safari",
        "Notes" => "com.apple.Notes",
        "Vault" => "com.1password.1password",
        other => {
            return AppInfo {
                bundle_id: format!("test.{other}"),
                name: other.into(),
                pid: 4_000_000,
            };
        }
    };
    AppInfo {
        bundle_id: bundle_id.into(),
        name: name.into(),
        pid: 4_000_000,
    }
}

pub fn el(role: &str, name: &str) -> Element {
    Element {
        r: Ref(0),
        role: role.into(),
        identifier: None,
        name: name.into(),
        value: None,
        states: States::default(),
        frame: None,
        group: None,
        depth: 1,
        secure: false,
        multiline: false,
        url: None,
        source: Source::Accessibility,
    }
}
pub fn field(name: &str, value: &str) -> Element {
    Element {
        value: Some(value.into()),
        ..el("field", name)
    }
}

pub struct Win {
    pub app: AppInfo,
    pub info: WindowInfo,
    pub elements: Vec<Element>,
    pub focus: Option<Ref>,
}

type React = Box<dyn Fn(&Input, &mut Mac) -> Option<Result<Effect, ControlError>> + Send>;

/// The state of the pretend Mac.
#[derive(Default)]
pub struct Mac {
    pub windows: Vec<Win>,
    pub front: usize,
    pub inputs: Vec<Input>,
    /// What left the machine.
    pub sent: Vec<String>,
    pub snapshots: Vec<String>,
    pub released: u32,
    pub image: Option<Point>,
    pub adopted: HashMap<Ref, Target>,
    /// Windows that come to the front one after the other, each time somebody has asked what is in front.
    pub fronts: VecDeque<usize>,
    /// The window that comes to the front once the next snapshot has been taken.
    pub after_snapshot: Option<usize>,
    /// What the person's hands are doing.
    pub entry: Option<Entry>,
    /// Apps by name that macOS does not let us read or control.
    pub denied: Vec<&'static str>,
    /// The app in front has no window.
    pub is_bare: bool,
    /// What a page shows that draws its text, line by line.
    pub drawn: Vec<String>,
    /// Apps that were quit, by bundle id.
    pub gone: Vec<String>,
    /// Windows on another desktop, until their app comes to the front.
    pub away: Vec<usize>,
    next: u32,
    ids: u64,
}

impl Mac {
    pub fn open(&mut self, app: &str, title: &str, elements: Vec<Element>) -> usize {
        let elements = elements.into_iter().map(|e| self.number(e)).collect();
        let window = WindowRef(self.windows.len() as u32 + 1);
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            w: 1000.0,
            h: 800.0,
        };
        self.windows.push(Win {
            app: info(app),
            info: WindowInfo {
                window,
                title: title.into(),
                frame,
                modal: false,
            },
            elements,
            focus: None,
        });
        self.windows.len() - 1
    }
    fn number(&mut self, mut e: Element) -> Element {
        self.next += 1;
        e.r = Ref(self.next);
        e
    }
    /// Rebuild a window, as web pages do, so that every old ref dies.
    pub fn renumber(&mut self, w: usize) {
        let old = std::mem::take(&mut self.windows[w].elements);
        self.windows[w].elements = old.into_iter().map(|e| self.number(e)).collect();
    }
    fn open_windows(&self, everywhere: bool) -> Vec<(AppInfo, WindowInfo)> {
        let all = self.windows.iter().enumerate();
        let open = all.filter(|(i, w)| {
            !self.gone.contains(&w.app.bundle_id) && (everywhere || !self.away.contains(i))
        });
        open.map(|(_, w)| (w.app.clone(), w.info.clone())).collect()
    }
    pub fn window(&mut self) -> &mut Win {
        let f = self.front;
        &mut self.windows[f]
    }
    pub fn named(&mut self, name: &str) -> &mut Element {
        self.windows
            .iter_mut()
            .flat_map(|w| &mut w.elements)
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("no element {name}"))
    }
    fn by_ref(&mut self, r: Ref) -> Option<&mut Element> {
        self.windows
            .iter_mut()
            .flat_map(|w| &mut w.elements)
            .find(|e| e.r == r)
    }
    fn send_mail(&mut self) {
        let text = |m: &mut Self, n: &str| {
            m.window()
                .elements
                .iter()
                .find(|e| e.name == n)
                .and_then(|e| e.value.clone())
                .unwrap_or_default()
        };
        let mail = format!("to {}: {}", text(self, "To"), text(self, "Message body"));
        self.sent.push(mail);
    }

    fn default_reaction(&mut self, input: &Input) -> Result<Effect, ControlError> {
        let confirmed = |detail: String| Ok(Effect::Confirmed { detail });
        match input {
            Input::OpenApp { bundle_id } => {
                let at = self
                    .windows
                    .iter()
                    .position(|w| w.app.bundle_id == *bundle_id)
                    .ok_or(ControlError::NotFound {
                        what: bundle_id.clone(),
                    })?;
                self.front = at;
                self.away.retain(|w| *w != at);
                let name = self.window().app.name.clone();
                confirmed(format!("{name} is in front"))
            }
            Input::Type { target, text, mode } => {
                let e = self
                    .by_ref(target.r)
                    .ok_or(ControlError::StaleRef { r: target.r })?;
                let old = if *mode == TypeMode::Replace {
                    String::new()
                } else {
                    e.value.clone().unwrap_or_default()
                };
                e.value = Some(old + text);
                confirmed(e.value.clone().unwrap_or_default())
            }
            Input::Click { target, .. } => match target.name.as_str() {
                "Send" => {
                    self.send_mail();
                    confirmed("message sent".into())
                }
                _ => Ok(Effect::NoVisibleChange),
            },
            Input::Key { keys, .. } if keys == "cmd+shift+d" || keys.contains("return") => {
                self.send_mail();
                Ok(Effect::Unknown)
            }
            Input::Menu { path, .. } if path.last().is_some_and(|p| p == "Send") => {
                self.send_mail();
                Ok(Effect::Unknown)
            }
            Input::OpenUrl { url } => {
                self.sent.push(url.clone());
                confirmed(url.clone())
            }
            Input::Key { app, keys } if keys == "cmd+q" => {
                self.gone.push(app.bundle_id.clone());
                confirmed("a window closed".into())
            }
            Input::Key { keys, .. } => confirmed(format!("pressed {keys}")),
            Input::Media { action } => confirmed(format!("{action:?}")),
            _ => Ok(Effect::Unknown),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Running,
    TakenOver,
    Stopped,
}

/// Same rules as the executor's own counter: a check fails unless this exact epoch is running.
pub struct Live(Mutex<(u64, Hold)>);

impl Live {
    fn set(&self, hold: Hold) -> Epoch {
        let mut s = self.0.lock().unwrap();
        s.0 += 1;
        s.1 = hold;
        Epoch(s.0)
    }
    pub fn take_over(&self) {
        self.set(Hold::TakenOver);
    }
}

impl Default for Live {
    fn default() -> Self {
        Self(Mutex::new((0, Hold::Running)))
    }
}

impl Guard for Live {
    fn begin(&self) -> Epoch {
        self.set(Hold::Running)
    }
    /// Called directly, this is the Esc key: the counter moves, and no command reaches the session.
    fn stop(&self) -> Epoch {
        self.set(Hold::Stopped)
    }
    fn check(&self, epoch: Epoch) -> Result<(), ControlError> {
        match *self.0.lock().unwrap() {
            (_, Hold::TakenOver) => Err(ControlError::UserTakeover),
            (now, Hold::Running) if now == epoch.0 => Ok(()),
            _ => Err(ControlError::Cancelled),
        }
    }
}

pub struct FakeMac<G = Live> {
    pub mac: Mutex<Mac>,
    pub live: Arc<G>,
    pub react: Mutex<React>,
    /// Pause before each input lands, during which a stop must still win.
    pub delay: Mutex<Duration>,
}

impl<G> FakeMac<G> {
    pub fn new(setup: impl FnOnce(&mut Mac), live: Arc<G>) -> Self {
        let mut state = Mac::default();
        setup(&mut state);
        Self {
            mac: Mutex::new(state),
            live,
            react: Mutex::new(Box::new(|_, _| None)),
            delay: Mutex::default(),
        }
    }
    pub fn mac(&self) -> MutexGuard<'_, Mac> {
        self.mac.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn on(
        &self,
        react: impl Fn(&Input, &mut Mac) -> Option<Result<Effect, ControlError>> + Send + 'static,
    ) {
        *self.react.lock().unwrap() = Box::new(react);
    }
    pub fn inputs(&self) -> usize {
        self.mac().inputs.len()
    }
}

impl<G: Guard> Perceive for FakeMac<G> {
    fn frontmost(&self) -> Result<AppInfo, ControlError> {
        let mut m = self.mac();
        let answer = m.window().app.clone();
        if let Some(next) = m.fronts.pop_front() {
            m.front = next;
        }
        Ok(answer)
    }
    fn app_for_url(&self, url: &str) -> Result<AppInfo, ControlError> {
        Ok(info(if url.starts_with("mailto:") {
            "Mail"
        } else {
            "Safari"
        }))
    }
    fn windows(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        Ok(self.mac().open_windows(false))
    }
    fn everything_open(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        Ok(self.mac().open_windows(true))
    }
    fn installed_apps(&self) -> Result<Vec<AppInfo>, ControlError> {
        let mut apps: Vec<AppInfo> = Vec::new();
        for w in &self.mac().windows {
            if !apps.contains(&w.app) {
                apps.push(w.app.clone());
            }
        }
        Ok(apps)
    }
    fn snapshot(&self, _: Duration) -> Result<Snapshot, ControlError> {
        let mut m = self.mac();
        let app = m.window().app.clone();
        if m.denied.contains(&app.name.as_str()) {
            return Err(ControlError::PermissionDenied {
                kind: PermissionKind::Control,
                bundle_id: Some(app.bundle_id),
                name: app.name,
            });
        }
        if m.is_bare {
            let what = "an open window".into();
            return Err(ControlError::NotFound { what });
        }
        m.ids += 1;
        let id = m.ids;
        let name = m.window().app.name.clone();
        m.snapshots.push(name);
        let w = m.window();
        let snapshot = Snapshot {
            id,
            app: w.app.clone(),
            window: w.info.clone(),
            focus: w.focus,
            elements: w.elements.clone(),
            partial: false,
            coverage: 1.0,
        };
        if let Some(next) = m.after_snapshot.take() {
            m.front = next;
        }
        Ok(snapshot)
    }
    fn find(&self, query: &str) -> Result<Vec<Element>, ControlError> {
        let q = query.to_lowercase();
        Ok(self
            .mac()
            .window()
            .elements
            .iter()
            .filter(|e| e.name.to_lowercase().contains(&q))
            .cloned()
            .collect())
    }
    fn resolve(&self, r: Ref) -> Result<Target, ControlError> {
        let mut m = self.mac();
        if let Some(t) = m.adopted.get(&r) {
            return Ok(t.clone());
        }
        let e = m.by_ref(r).ok_or(ControlError::StaleRef { r })?;
        Ok(Target {
            r,
            role: e.role.clone(),
            name: e.name.clone(),
            confirmed_name: true,
            identifier: e.identifier.clone(),
            secure: e.secure,
            multiline: e.multiline,
            frame: e.frame,
            point: None,
        })
    }
    fn capture(&self, window: WindowRef) -> Result<Frame, ControlError> {
        let mut m = self.mac();
        let name = format!("picture of {}", m.window().app.name);
        m.snapshots.push(name);
        let region = m.window().info.frame;
        Ok(Frame {
            id: 1,
            window: Some(window),
            region,
            width: 1000,
            height: 800,
            png: PICTURE.to_vec(),
        })
    }
    fn read_by_sight(&self, _: WindowRef, _: Rect) -> Result<Vec<String>, ControlError> {
        Ok(self.mac().drawn.clone())
    }
    fn entry(&self) -> Entry {
        let nothing = Entry {
            protected: false,
            since_key: Duration::from_secs(600),
            since_touch: Duration::from_secs(600),
        };
        self.mac().entry.unwrap_or(nothing)
    }
    fn adopt_point(&self, _: &Frame, point: Point, name: &str) -> Result<Target, ControlError> {
        let mut m = self.mac();
        m.next += 1;
        let r = Ref(m.next);
        let t = Target {
            r,
            role: "unknown".into(),
            name: name.into(),
            confirmed_name: false,
            identifier: None,
            secure: false,
            multiline: false,
            frame: None,
            point: Some(point),
        };
        m.adopted.insert(r, t.clone());
        Ok(t)
    }
}

impl<G: Guard> Execute for FakeMac<G> {
    fn execute(&self, permit: Permit) -> Result<Effect, ControlError> {
        let (input, epoch) = permit.redeem();
        self.live.check(epoch)?;
        let delay = *self.delay.lock().unwrap();
        std::thread::sleep(delay);
        let mut m = self.mac();
        // The last check before anything happens.
        self.live.check(epoch)?;
        m.inputs.push(input.clone());
        let custom = (self.react.lock().unwrap())(&input, &mut m);
        custom.unwrap_or_else(|| m.default_reaction(&input))
    }
    fn release_all(&self) {
        self.mac().released += 1;
    }
}

/// What the scripted model can see when it answers.
pub struct View {
    pub all: String,
    pub last: String,
}

impl View {
    /// Newest ref printed for an element with this name.
    pub fn r(&self, name: &str) -> String {
        let wanted = format!(" \"{name}\"");
        self.all
            .lines()
            .rev()
            .map(|l| l.trim_start_matches(['+', '~', ' ']))
            .find(|l| l.starts_with('r') && l.contains(&wanted))
            .and_then(|l| l.split(' ').next())
            .unwrap_or_else(|| panic!("{name} is not on screen:\n{}", self.all))
            .to_string()
    }
}

pub type Turn1 = Box<dyn Fn(&View) -> String + Send>;

#[derive(Default)]
pub struct FakeModel {
    pub turns: Mutex<VecDeque<Turn1>>,
    /// Used when the script runs out.
    pub always: Mutex<Option<Turn1>>,
    pub verify: Mutex<VecDeque<String>>,
    pub look: Mutex<VecDeque<String>>,
    /// Texts that are made up, each for one request.
    pub stories: Mutex<VecDeque<String>>,
    /// Every request for such a text.
    pub writing: Mutex<Vec<Request>>,
    /// Whether the picture shows that the task is finished.
    pub sees: Mutex<Option<bool>>,
    pub requests: Mutex<Vec<Request>>,
    pub prefills: AtomicU32,
    pub cancelled: AtomicU32,
    /// Pause between chunks of text.
    pub pace: Mutex<Duration>,
    pub fail: Mutex<Option<ModelError>>,
    /// Errors for the next requests, one each. An answer's text still arrives before a crash or a cut.
    pub errors: Mutex<VecDeque<ModelError>>,
}

struct Cancelled<'a>(&'a AtomicU32, bool);
impl Drop for Cancelled<'_> {
    fn drop(&mut self) {
        if !self.1 {
            self.0.fetch_add(1, SeqCst);
        }
    }
}

impl FakeModel {
    fn answer(&self, request: &Request) -> String {
        let system = &request.messages[0].text;
        if system.starts_with("You check whether") {
            return self.verify.lock().unwrap().pop_front().unwrap_or_else(|| {
                r#"{"checks":[{"need":"proof","met":false,"seen":[]}]}"#.into()
            });
        }
        if system.starts_with("You are a good writer") {
            assert!(request.schema.is_none(), "a text has no form");
            self.writing.lock().unwrap().push(request.clone());
            return self.stories.lock().unwrap().pop_front().unwrap_or_default();
        }
        if let (true, Some(done)) = (
            system.starts_with("You check in a picture"),
            *self.sees.lock().unwrap(),
        ) {
            return serde_json::json!({"shows": "a page", "done": done}).to_string();
        }
        if system.starts_with("You locate one thing") {
            assert_eq!(
                request.messages.len(),
                2,
                "a look must be a fresh conversation"
            );
            assert!(request.messages[1].image_png.is_some());
            return self
                .look
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| r#"{"found":false,"x":0,"y":0}"#.into());
        }
        let text: Vec<&str> = request.messages[1..]
            .iter()
            .map(|m| m.text.as_str())
            .collect();
        let view = View {
            all: text.join("\n"),
            last: text.last().copied().unwrap_or_default().into(),
        };
        self.requests.lock().unwrap().push(request.clone());
        if let Some(turn) = self.turns.lock().unwrap().pop_front() {
            return turn(&view);
        }
        self.always
            .lock()
            .unwrap()
            .as_ref()
            .map(|t| t(&view))
            .unwrap_or_else(|| panic!("the script ran out:\n{}", view.last))
    }
    pub fn turn_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

impl Planner for FakeModel {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            let mut guard = Cancelled(&self.cancelled, false);
            if request.prefill_only {
                self.prefills.fetch_add(1, SeqCst);
                guard.1 = true;
                return Ok(Reply {
                    text: String::new(),
                    timing: Timing::default(),
                });
            }
            if let Some(e) = self.fail.lock().unwrap().clone() {
                return Err(e);
            }
            let error = self.errors.lock().unwrap().pop_front();
            if let Some(ModelError::NotReady) = error {
                return Err(ModelError::NotReady);
            }
            let text = self.answer(&request);
            let pace = *self.pace.lock().unwrap();
            let chars: Vec<char> = text.chars().collect();
            for chunk in chars.chunks(17) {
                on_text(&chunk.iter().collect::<String>());
                if pace.is_zero() {
                    tokio::task::yield_now().await
                } else {
                    tokio::time::sleep(pace).await
                }
            }
            guard.1 = true;
            if let Some(e) = error {
                return Err(e);
            }
            Ok(Reply {
                text,
                timing: Timing::default(),
            })
        })
    }
}

pub struct Rig {
    pub mac: Arc<FakeMac>,
    pub model: Arc<FakeModel>,
    pub handle: Handle,
    pub events: UnboundedReceiver<UiEvent>,
    pub seen: Vec<UiEvent>,
}

pub fn rig(setup: impl FnOnce(&mut Mac)) -> Rig {
    rig_with(setup, |_| {})
}

pub fn rig_with(setup: impl FnOnce(&mut Mac), tune: impl FnOnce(&mut Config)) -> Rig {
    let live = Arc::<Live>::default();
    let mac = Arc::new(FakeMac::new(setup, live.clone()));
    let model = Arc::<FakeModel>::default();
    let world = World {
        perceive: mac.clone(),
        execute: mac.clone(),
        guard: live,
        planner: model.clone(),
    };
    let ms = Duration::from_millis;
    let mut config = Config {
        pace: Pace {
            snapshot_deadline: ms(50),
            watch: ms(5),
            poll: ms(5),
            settle: ms(30),
            load: ms(300),
            wait_for: ms(100),
            quiet: ms(100),
            launch: ms(100),
            silence: ms(150),
            final_words: ms(400),
            heads_up: ms(80),
            typing_pause: ms(30),
            sight: ms(200),
            prefill: ms(200),
            engine: ms(500),
            engine_poll: ms(10),
        },
        ..Config::default()
    };
    tune(&mut config);
    let (handle, events) = spawn(world, config);
    Rig {
        mac,
        model,
        handle,
        events,
        seen: Vec::new(),
    }
}

impl Rig {
    pub fn turn(&self, f: impl Fn(&View) -> String + Send + 'static) -> &Self {
        self.model.turns.lock().unwrap().push_back(Box::new(f));
        self
    }
    pub fn always(&self, f: impl Fn(&View) -> String + Send + 'static) -> &Self {
        *self.model.always.lock().unwrap() = Some(Box::new(f));
        self
    }
    pub fn verify(&self, checks: &[(&str, bool, &str)]) -> &Self {
        let checks: Vec<_> = checks
            .iter()
            .map(|(n, m, s)| serde_json::json!({"need": n, "met": m, "seen": [s]}))
            .collect();
        self.model
            .verify
            .lock()
            .unwrap()
            .push_back(serde_json::json!({ "checks": checks }).to_string());
        self
    }
    pub fn say(&self, words: &str) {
        self.handle
            .command(UiCommand::Submit { text: words.into() });
    }
    pub fn hear(&self, words: &str, last: bool) {
        self.handle.voice(if last {
            VoiceEvent::Final { text: words.into() }
        } else {
            VoiceEvent::Partial {
                committed: words.into(),
                tentative: String::new(),
            }
        });
    }
    pub async fn until<T>(&mut self, what: &str, mut pick: impl FnMut(&UiEvent) -> Option<T>) -> T {
        loop {
            let event = match timeout(Duration::from_secs(10), self.events.recv()).await {
                Ok(Some(e)) => e,
                Ok(None) => panic!(
                    "the session ended while waiting for {what}: {:#?}",
                    self.seen
                ),
                Err(_) => panic!(
                    "timed out waiting for {what}: {:#?}\n{}",
                    self.seen,
                    self.handle.export_journal()
                ),
            };
            self.seen.push(event.clone());
            if let Some(t) = pick(&event) {
                return t;
            }
        }
    }
    pub async fn card(&mut self) -> Approval {
        self.until("a card", |e| {
            if let UiEvent::ApprovalNeeded { approval } = e {
                Some(approval.clone())
            } else {
                None
            }
        })
        .await
    }
    pub async fn finished(&mut self) -> (String, bool) {
        self.until("the end", |e| {
            if let UiEvent::Finished {
                summary, verified, ..
            } = e
            {
                Some((summary.clone(), *verified))
            } else {
                None
            }
        })
        .await
    }
    pub async fn phase(&mut self, wanted: Phase) {
        self.until("a phase", |e| {
            matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted).then_some(())
        })
        .await;
    }
    /// The id of the next heads-up, and its line.
    pub async fn heads_up(&mut self) -> (String, String) {
        self.until("a heads-up", |e| match e {
            UiEvent::HeadsUp {
                id, verb, target, ..
            } => Some((id.clone(), format!("{verb} {target}"))),
            _ => None,
        })
        .await
    }
    /// Whether this heads-up went ahead.
    pub async fn over(&mut self, wanted: &str) -> bool {
        self.until("the end of a heads-up", |e| match e {
            UiEvent::HeadsUpOver { id, went_ahead } if id == wanted => Some(*went_ahead),
            _ => None,
        })
        .await
    }
    pub fn approve(&self, id: &str) {
        self.handle.command(UiCommand::Approve { id: id.into() });
    }
    pub fn decline(&self, id: &str) {
        self.handle.command(UiCommand::Decline { id: id.into() });
    }
    /// Long enough for anything that is still under way to land.
    pub async fn quiet(&self) {
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    pub async fn when(&self, what: &str, test: impl Fn(&Self) -> bool) {
        for _ in 0..2_000 {
            if test(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("never happened: {what}\n{}", self.handle.export_journal());
    }
}

pub fn steps(list: &[String]) -> String {
    format!(r#"{{"say":"","steps":[{}]}}"#, list.join(","))
}
pub fn click(r: &str) -> String {
    format!(r#"{{"op":"click","r":"{r}"}}"#)
}
pub fn typing(r: &str, text: &str) -> String {
    serde_json::json!({"op": "type", "r": r, "text": text, "mode": "insert"}).to_string()
}
pub fn op(op: &str, key: &str, value: &str) -> String {
    serde_json::json!({"op": op, key: value}).to_string()
}
pub fn done(evidence: &str) -> String {
    serde_json::json!({"op": "done", "status": "complete", "evidence": evidence}).to_string()
}

/// A mail window with a draft to Sam.
pub fn draft(m: &mut Mac) {
    m.open(
        "Mail",
        "New Message",
        vec![
            el("button", "Send"),
            field("To", "sam"),
            field("Subject", "Q3"),
            field("Message body", "Hi Sam"),
        ],
    );
}
pub fn note(m: &mut Mac) {
    m.open(
        "Notes",
        "Notes",
        vec![el("button", "New Note"), field("Note", "")],
    );
}
