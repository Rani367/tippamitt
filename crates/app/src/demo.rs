//! A backend that plays scripted sessions, for `TIPPAMITT_DEMO=1`. It never touches the microphone, the screen,
//! other apps, the network or macOS permissions. Everything it reports is made up.

use crate::{
    agent::{Files, Places, request},
    backend::{Backend, Origin},
    hub::Hub,
    settings::Settings,
    types::{
        AppEntry, AppRule, DownloadProgress, EngineState, EngineStatus, Fault, Hardware, Memory,
        Model, ModelKind, ModelState, PermissionKind, PermissionState, Permissions, Routine,
        Schedule, Signal,
    },
};
use contract::{
    Point, Rect, TypeMode,
    keep::{self, Act, End, Last, Note, Origin as From, Piece, Shelf, Spot},
    ui::{Approval, Phase, Risk, UiCommand, UiEvent, Wait},
};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const BANDS: usize = 16;

pub struct Demo {
    /// Multiplies every wait. Tests use 0.
    pace: f32,
    shared: Arc<Mutex<Shared>>,
    commands: Mutex<Option<Sender<UiCommand>>>,
    performer: Mutex<Option<JoinHandle<()>>>,
    /// Something would be drawn over other apps now.
    drawing: Arc<AtomicBool>,
    microphone_off: Arc<AtomicBool>,
}

struct Shared {
    hub: Option<Arc<Hub>>,
    permissions: Permissions,
    models: Vec<Model>,
    apps: Vec<AppEntry>,
    engine: EngineStatus,
    shelf: Option<Arc<Files>>,
    closed: bool,
}

/// Something to look at under Memory and Routines.
fn fill_shelf(shelf: &Files) {
    let note = |id: &str, text: &str, at| Note {
        id: id.into(),
        text: text.into(),
        at,
    };
    let memory = Memory {
        instructions: "Keep mails short. Sign them with “Best, Robin”.".into(),
        notes: vec![
            note("demo-1", "I use the month view in Calendar", 1_796_900_000),
            note("demo-2", "Mum means Ruth Okafor", 1_797_600_000),
            note("demo-3", "Sam means Sam Okafor", 1_798_549_200),
        ],
    };
    let text = |text: &str| Piece::Text(text.into());
    let spot = |role: &str, name: &str| Spot {
        role: role.into(),
        name: vec![text(name)],
        identifier: None,
        beside: vec![],
        group: None,
    };
    let write = |into: &str, what, origin| Act::Type {
        at: spot("field", into),
        text: vec![what],
        mode: TypeMode::Insert,
        origin,
    };
    let click = |role: &str, name: &str| Act::Click {
        at: spot(role, name),
        to: None,
    };
    let open = |app: &str, name: &str| Act::Open {
        app: app.into(),
        name: name.into(),
    };
    let report = keep::Routine {
        id: "demo-report".into(),
        name: "Weekly report".into(),
        say: vec![text("send the weekly report to "), Piece::Gap(0)],
        gaps: vec!["Sam".into()],
        acts: vec![
            open("com.apple.mail", "Mail"),
            Act::Key {
                keys: "cmd+n".into(),
            },
            write("To:", Piece::Gap(0), From::Fixed),
            write("Subject:", text("Week 52"), From::Anew),
            click("button", "Send"),
        ],
        proofs: vec![],
        done: vec![text("The report went to "), Piece::Gap(0)],
        by_hand: false,
        made: String::new(),
        stumbled: None,
        schedule: Some(keep::Schedule {
            days: vec![4],
            at: "16:00".into(),
            values: vec!["Sam".into()],
            handled: 0,
        }),
        last: Some(Last {
            at: 1_798_210_800,
            end: End::Checked,
        }),
    };
    let tidy = keep::Routine {
        id: "demo-tidy".into(),
        name: "Tidy up".into(),
        say: vec![text("tidy up my desktop")],
        gaps: vec![],
        acts: vec![
            open("com.apple.finder", "Finder"),
            click("menuitem", "Clean Up"),
        ],
        schedule: None,
        last: None,
        ..report.clone()
    };
    let filled = shelf
        .set_memory(memory)
        .and_then(|()| shelf.set_routines(vec![report, tidy]));
    if let Err(why) = filled {
        tracing::warn!("the demo begins without memory and routines: {why}");
    }
}

/// Nothing is drawn any more.
fn wipe(hub: &Hub, drawing: &AtomicBool) {
    if drawing.swap(false, SeqCst) {
        hub.event(UiEvent::Drawing { on: false });
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Demo {
    pub fn new() -> Self {
        Self::with_pace(1.0)
    }

    fn with_pace(pace: f32) -> Self {
        let model =
            |id: &str, name: &str, source: &str, download_bytes, memory_gb, note: &str| Model {
                id: id.into(),
                kind: ModelKind::Agent,
                name: name.into(),
                source: source.into(),
                license: "Apache-2.0".into(),
                download_bytes,
                missing_bytes: 0,
                memory_gb,
                recommended: false,
                fits: true,
                note: note.into(),
                state: ModelState::Available,
                active: false,
            };
        let app = |bundle_id: &str, name: &str, rule, allowed_by_macos| AppEntry {
            bundle_id: bundle_id.into(),
            name: name.into(),
            icon_png_base64: None,
            rule,
            allowed_by_macos,
        };
        let shared = Shared {
            hub: None,
            permissions: Permissions {
                microphone: PermissionState::Unknown,
                screen: PermissionState::Unknown,
                control: PermissionState::Unknown,
                control_name: "System & App Protection Override".into(),
                per_app_control: true,
            },
            models: vec![
                Model {
                    recommended: true,
                    ..model(
                        "holo4-35b-iq3-m",
                        "Holo4 35B",
                        "bartowski/Hcompany_Holo4-35B-A3B-GGUF on Hugging Face",
                        20_910_000_000,
                        20.9,
                        "Quick and careful. The best fit for this Mac.",
                    )
                },
                model(
                    "ui-mate-9b-q4-k-m",
                    "UI-Mate 9B",
                    "bartowski/tencent_UI-Mate-9B-GGUF on Hugging Face",
                    6_828_949_120,
                    6.8,
                    "Leaves more memory for your other apps, and makes more mistakes.",
                ),
                model(
                    "mage-vl-cowork-4b-q4-k-m",
                    "Mage-VL-Cowork 4B",
                    "ggml-org/Mage-VL-Cowork-GGUF on Hugging Face",
                    3_379_060_800,
                    3.4,
                    "The smallest option. Good for simple, single steps.",
                ),
                Model {
                    fits: false,
                    ..model(
                        "agent-venus-35b-q8",
                        "Agent-Venus 35B, full detail",
                        "bartowski/Agent-Venus-35BA3B-GGUF on Hugging Face",
                        37_800_000_000,
                        41.0,
                        "Needs a Mac with 64 GB of memory.",
                    )
                },
            ],
            apps: vec![
                app("com.apple.iCal", "Calendar", AppRule::Allow, true),
                app("com.apple.finder", "Finder", AppRule::Allow, true),
                app("com.apple.mail", "Mail", AppRule::Allow, true),
                app("com.apple.Notes", "Notes", AppRule::Allow, true),
                app("com.apple.iWork.Numbers", "Numbers", AppRule::Allow, true),
                app("com.apple.Safari", "Safari", AppRule::Allow, true),
                app(
                    "com.apple.keychainaccess",
                    "Keychain Access",
                    AppRule::Never,
                    true,
                ),
            ],
            engine: EngineStatus {
                state: EngineState::NoModel,
                name: String::new(),
                detail: "No model is in use yet.".into(),
            },
            shelf: None,
            closed: false,
        };
        Self {
            pace,
            shared: Arc::new(Mutex::new(shared)),
            commands: Mutex::new(None),
            performer: Mutex::new(None),
            drawing: Arc::default(),
            microphone_off: Arc::default(),
        }
    }

    fn shelf(&self) -> Result<Arc<Files>, Fault> {
        lock(&self.shared)
            .shelf
            .clone()
            .ok_or_else(|| Fault::new("The demo has not started."))
    }

    fn scaled(&self, ms: u64) -> Duration {
        Duration::from_millis(ms).mul_f32(self.pace)
    }

    /// Runs `change` a little later, unless the demo has ended by then.
    fn later(&self, ms: u64, change: impl FnOnce(&mut Shared, &Hub) + Send + 'static) {
        let (wait, shared) = (self.scaled(ms), self.shared.clone());
        thread::spawn(move || {
            thread::sleep(wait);
            let mut shared = lock(&shared);
            if let (false, Some(hub)) = (shared.closed, shared.hub.clone()) {
                change(&mut shared, &hub);
            }
        });
    }

    fn change_model<T>(&self, id: &str, change: impl FnOnce(&mut Model) -> T) -> Result<T, Fault> {
        lock(&self.shared)
            .models
            .iter_mut()
            .find(|m| m.id == id)
            .map(change)
            .ok_or_else(|| {
                Fault::new("That model is not in the list any more. Open the list again.")
            })
    }

    fn set_download(&self, id: &str, state: ModelState) -> Result<(), Fault> {
        let total_bytes = self.change_model(id, |m| {
            m.state = state;
            m.download_bytes
        })?;
        if let Some(hub) = lock(&self.shared).hub.clone() {
            hub.download(DownloadProgress {
                id: id.into(),
                state,
                done_bytes: 0,
                total_bytes,
                bytes_per_second: 0,
                trouble: None,
            });
        }
        Ok(())
    }
}

impl Default for Demo {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for Demo {
    fn start(&self, hub: Arc<Hub>, settings: Settings, data_dir: &Path) -> Result<(), Fault> {
        let (sender, receiver) = mpsc::channel();
        self.microphone_off.store(settings.microphone_off, SeqCst);
        let shelf = Arc::new(Files::open(&Places::new(data_dir)));
        if *shelf.memory() == Memory::default() && shelf.routines().is_empty() {
            fill_shelf(&shelf);
        }
        {
            let mut shared = lock(&self.shared);
            shared.hub = Some(hub.clone());
            shared.shelf = Some(shelf.clone());
            if settings.onboarded {
                shared.permissions = Permissions {
                    microphone: PermissionState::Granted,
                    screen: PermissionState::Granted,
                    control: PermissionState::Granted,
                    ..shared.permissions.clone()
                };
                (shared.models[0].state, shared.models[0].active) = (ModelState::Ready, true);
                shared.engine = EngineStatus {
                    state: EngineState::Ready,
                    name: shared.models[0].name.clone(),
                    detail: "Ready, on this Mac.".into(),
                };
            }
        }
        *self.commands.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
        let player = Player {
            hub,
            commands: receiver,
            pace: self.pace,
            epoch: 0,
            next: 0,
            started: Instant::now(),
            steps: 0,
            practice: Cell::new(false),
            shelf,
            drawing: self.drawing.clone(),
            microphone_off: self.microphone_off.clone(),
            waits: RefCell::default(),
            offer: RefCell::default(),
        };
        *self
            .performer
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(thread::spawn(move || player.run()));
        Ok(())
    }

    fn send(&self, command: UiCommand, _: Origin) -> Result<(), Fault> {
        let sender = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        sender
            .as_ref()
            .and_then(|s| s.send(command).ok())
            .ok_or_else(|| Fault::new("Tip is not running. Quit Tippamitt and open it again."))
    }

    fn settings_changed(&self, settings: Settings) {
        self.microphone_off.store(settings.microphone_off, SeqCst);
    }

    fn clear_drawing(&self) {
        let hub = lock(&self.shared).hub.clone();
        if let Some(hub) = hub {
            wipe(&hub, &self.drawing);
        }
    }

    fn memory(&self) -> Result<Memory, Fault> {
        Ok((*self.shelf()?.memory()).clone())
    }

    fn save_memory(&self, memory: Memory) -> Result<Memory, Fault> {
        self.shelf()?.save_memory(memory)
    }

    fn routines(&self) -> Result<Vec<Routine>, Fault> {
        Ok(self.shelf()?.shown())
    }

    fn save_routine(
        &self,
        id: &str,
        name: &str,
        schedule: Option<Schedule>,
    ) -> Result<Routine, Fault> {
        self.shelf()?.save_routine(id, name, schedule)
    }

    fn remove_routine(&self, id: &str) -> Result<(), Fault> {
        self.shelf()?.remove_routine(id)
    }

    fn restore_routine(&self, id: &str) -> Result<Routine, Fault> {
        self.shelf()?.restore_routine(id)
    }

    fn permissions(&self) -> Permissions {
        lock(&self.shared).permissions.clone()
    }

    fn has_microphone(&self) -> bool {
        lock(&self.shared).permissions.microphone == PermissionState::Granted
    }

    fn request_permission(&self, kind: PermissionKind) -> Result<(), Fault> {
        if kind == PermissionKind::Microphone && self.microphone_off.load(SeqCst) {
            return Ok(());
        }
        self.later(1_600, move |shared, hub| {
            match kind {
                PermissionKind::Microphone => {
                    shared.permissions.microphone = PermissionState::Granted
                }
                PermissionKind::Screen => shared.permissions.screen = PermissionState::Granted,
                PermissionKind::Control => shared.permissions.control = PermissionState::Granted,
            }
            hub.permissions(shared.permissions.clone());
        });
        Ok(())
    }

    /// Pretends that the person opened the pane and turned the switch on.
    fn open_permission_settings(&self, kind: PermissionKind) -> Result<(), Fault> {
        self.request_permission(kind)
    }

    fn allow_app(&self, bundle_id: &str) -> Result<(), Fault> {
        let bundle_id = bundle_id.to_owned();
        self.later(1_600, move |shared, _| {
            for app in shared.apps.iter_mut().filter(|a| a.bundle_id == bundle_id) {
                app.allowed_by_macos = true;
            }
        });
        Ok(())
    }

    fn hardware(&self) -> Hardware {
        Hardware {
            chip: "Apple M5".into(),
            memory_gb: 32,
            free_disk_gb: 274,
            macos: "27.3".into(),
            supported: true,
        }
    }

    fn models(&self) -> Vec<Model> {
        lock(&self.shared).models.clone()
    }

    fn download_model(&self, id: &str, _: bool) -> Result<(), Fault> {
        let (total, state) = self.change_model(id, |m| (m.download_bytes, m.state))?;
        if matches!(
            state,
            ModelState::Downloading | ModelState::Checking | ModelState::Ready
        ) {
            return Ok(());
        }
        self.change_model(id, |m| m.state = ModelState::Downloading)?;
        let resumed = state == ModelState::Paused;
        let (id, shared, tick) = (id.to_owned(), self.shared.clone(), self.scaled(250));
        thread::spawn(move || {
            let mut done = if resumed { total / 3 } else { 0 };
            let mut turn = 0u32;
            loop {
                {
                    let shared = lock(&shared);
                    let wanted = shared
                        .models
                        .iter()
                        .any(|m| m.id == id && m.state == ModelState::Downloading);
                    let (false, true, Some(hub)) = (shared.closed, wanted, &shared.hub) else {
                        return;
                    };
                    // Around 180 MB a second, never quite steady.
                    let rate = 180_000_000 + ((f64::from(turn) * 0.7).sin() * 22_000_000.0) as i64;
                    hub.download(DownloadProgress {
                        id: id.clone(),
                        state: ModelState::Downloading,
                        done_bytes: done,
                        total_bytes: total,
                        bytes_per_second: rate as u64,
                        trouble: None,
                    });
                    done = (done + rate as u64 / 4).min(total);
                }
                turn += 1;
                thread::sleep(tick);
                if done == total {
                    break;
                }
            }
            for (state, ticks) in [(ModelState::Checking, 10), (ModelState::Ready, 0)] {
                {
                    let mut shared = lock(&shared);
                    let Some(model) = shared
                        .models
                        .iter_mut()
                        .find(|m| m.id == id && m.state != ModelState::Available)
                    else {
                        return;
                    };
                    model.state = state;
                    let (false, Some(hub)) = (shared.closed, shared.hub.clone()) else {
                        return;
                    };
                    hub.download(DownloadProgress {
                        id: id.clone(),
                        state,
                        done_bytes: total,
                        total_bytes: total,
                        bytes_per_second: 0,
                        trouble: None,
                    });
                }
                thread::sleep(tick * ticks);
            }
        });
        Ok(())
    }

    fn pause_download(&self, id: &str) -> Result<(), Fault> {
        self.set_download(id, ModelState::Paused)
    }

    fn cancel_download(&self, id: &str) -> Result<(), Fault> {
        self.set_download(id, ModelState::Available)
    }

    fn activate_model(&self, id: &str) -> Result<(), Fault> {
        let name = self
            .change_model(id, |m| {
                (m.state == ModelState::Ready).then(|| m.name.clone())
            })?
            .ok_or_else(|| Fault::new("Download this model first."))?;
        {
            let mut shared = lock(&self.shared);
            shared.models.iter_mut().for_each(|m| m.active = m.id == id);
            shared.engine = EngineStatus {
                state: EngineState::Starting,
                name: name.clone(),
                detail: "Loading into memory.".into(),
            };
            if let Some(hub) = &shared.hub {
                hub.engine(shared.engine.clone());
            }
        }
        self.later(2_400, move |shared, hub| {
            if shared.engine.name == name {
                shared.engine = EngineStatus {
                    state: EngineState::Ready,
                    name,
                    detail: "Ready, on this Mac.".into(),
                };
                hub.engine(shared.engine.clone());
            }
        });
        Ok(())
    }

    fn remove_model(&self, id: &str) -> Result<(), Fault> {
        let was_active = self.change_model(id, |m| {
            m.state = ModelState::Available;
            std::mem::take(&mut m.active)
        })?;
        if was_active {
            let mut shared = lock(&self.shared);
            shared.engine = EngineStatus {
                state: EngineState::NoModel,
                name: String::new(),
                detail: "No model is in use yet.".into(),
            };
            if let Some(hub) = &shared.hub {
                hub.engine(shared.engine.clone());
            }
        }
        Ok(())
    }

    fn add_local_model(&self, path: &Path) -> Result<Model, Fault> {
        let name = path
            .file_stem()
            .ok_or_else(|| Fault::new("Choose a model file."))?
            .to_string_lossy()
            .into_owned();
        let bytes = std::fs::metadata(path)
            .map_err(|e| Fault::new(format!("That file cannot be read: {e}.")))?
            .len();
        let model = Model {
            id: format!("local:{name}"),
            kind: ModelKind::Agent,
            source: "Added from this Mac".into(),
            license: "Unknown".into(),
            download_bytes: bytes,
            missing_bytes: 0,
            memory_gb: bytes as f32 / 1e9,
            recommended: false,
            fits: true,
            note: "Not checked by Tippamitt.".into(),
            state: ModelState::Ready,
            active: false,
            name,
        };
        let mut shared = lock(&self.shared);
        shared.models.retain(|m| m.id != model.id);
        shared.models.push(model.clone());
        Ok(model)
    }

    fn engine(&self) -> EngineStatus {
        lock(&self.shared).engine.clone()
    }

    fn apps(&self) -> Vec<AppEntry> {
        lock(&self.shared).apps.clone()
    }

    fn set_app_rule(&self, bundle_id: &str, rule: AppRule) -> Result<(), Fault> {
        lock(&self.shared)
            .apps
            .iter_mut()
            .find(|a| a.bundle_id == bundle_id)
            .map(|a| a.rule = rule)
            .ok_or_else(|| Fault::new("That app is no longer on this Mac."))
    }

    fn erase(&self) -> Result<(), Fault> {
        Ok(())
    }

    fn shutdown(&self, _: Duration) {
        lock(&self.shared).closed = true;
        *self.commands.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let performer = self
            .performer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(performer) = performer {
            let _ = performer.join();
        }
    }

    fn is_demo(&self) -> bool {
        true
    }
}

/// Why a script ended early.
#[derive(Debug, PartialEq)]
enum Break {
    Stop,
    /// The person has read the result.
    Dismiss,
    Listen,
    /// They type, or have turned the microphone off, while he listened.
    Write,
    Submit(String),
    Quit,
}

type Played<T = ()> = Result<T, Break>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Script {
    Calendar,
    Mail,
    Folder,
    Venue,
    Desktop,
    Budget,
    Invoice,
    Join,
    DarkMode,
    Archive,
}

impl Script {
    const ALL: [Script; 10] = [
        Script::Calendar,
        Script::Mail,
        Script::Folder,
        Script::Venue,
        Script::Desktop,
        Script::Budget,
        Script::Invoice,
        Script::Join,
        Script::DarkMode,
        Script::Archive,
    ];

    fn request(self) -> &'static str {
        match self {
            Script::Calendar => "Move the design review to Friday at three",
            Script::Mail => "Tell Sam that Friday works",
            Script::Folder => "Put tomorrow's notes in the project folder",
            Script::Venue => "Answer the email from the venue",
            Script::Desktop => "Tidy up my desktop",
            Script::Budget => "Add these receipts to the budget sheet",
            Script::Invoice => "Put the Q3 report into Invoices",
            Script::Join => "Click Join when it appears",
            Script::DarkMode => "Show me how to turn on dark mode",
            Script::Archive => "Where do I find the archive?",
        }
    }

    fn for_text(text: &str) -> Option<Script> {
        let text = text.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
        Some(match () {
            () if has(&["dark mode", "show me how"]) => Script::DarkMode,
            () if has(&["join", "when it"]) => Script::Join,
            () if has(&["archive", "where"]) => Script::Archive,
            () if has(&["invoices", "q3"]) => Script::Invoice,
            () if has(&["venue"]) => Script::Venue,
            () if has(&["sam", "reply", "tell "]) => Script::Mail,
            () if has(&["review", "calendar", "friday", "meeting"]) => Script::Calendar,
            () if has(&["folder", "notes"]) => Script::Folder,
            () if has(&["desktop", "tidy"]) => Script::Desktop,
            () if has(&["budget", "numbers", "receipt"]) => Script::Budget,
            () => return None,
        })
    }
}

struct Player {
    hub: Arc<Hub>,
    commands: Receiver<UiCommand>,
    pace: f32,
    epoch: u64,
    next: usize,
    started: Instant,
    steps: u32,
    /// The tour is open, so listening is only for show.
    practice: Cell<bool>,
    shelf: Arc<Files>,
    drawing: Arc<AtomicBool>,
    microphone_off: Arc<AtomicBool>,
    waits: RefCell<Vec<Awaited>>,
    /// Id and words of what can be remembered now.
    offer: RefCell<Option<(String, String)>>,
}

/// Something that the demo pretends to wait for.
struct Awaited {
    id: String,
    words: String,
    request: String,
    comes: Instant,
}

/// What the person does with a step of a lesson.
enum Step {
    Done,
    DoItForMe,
}

impl Player {
    /// `None` when something that was waited for has come.
    fn next_command(&self) -> Result<Option<UiCommand>, Break> {
        let comes = self.waits.borrow().iter().map(|w| w.comes).min();
        match comes {
            None => self.commands.recv().map(Some).map_err(|_| Break::Quit),
            Some(at) => match self
                .commands
                .recv_timeout(at.saturating_duration_since(Instant::now()))
            {
                Ok(command) => Ok(Some(command)),
                Err(RecvTimeoutError::Timeout) => Ok(None),
                Err(RecvTimeoutError::Disconnected) => Err(Break::Quit),
            },
        }
    }

    fn run(mut self) {
        while let Ok(command) = self.next_command() {
            let Some(command) = command else {
                match self.has_come() {
                    Err(Break::Quit) => return,
                    Err(why) => {
                        if self.perform(why).is_err() {
                            return;
                        }
                    }
                    Ok(()) => {}
                }
                continue;
            };
            let why = match command {
                UiCommand::Microphone { on: true } if self.practice.get() => {
                    match self.rehearse() {
                        Err(Break::Quit) => return,
                        _ => continue,
                    }
                }
                UiCommand::Practice { on } => {
                    self.practice.set(on);
                    continue;
                }
                UiCommand::StartListening if self.practice.get() => match self.rehearse() {
                    Err(Break::Quit) => return,
                    _ => continue,
                },
                UiCommand::StartListening => Break::Listen,
                UiCommand::Submit { text } => Break::Submit(text),
                UiCommand::Stop => Break::Stop,
                // Nothing is on screen that could be put away.
                UiCommand::Dismiss => continue,
                other => match self.interrupts(other) {
                    Some(why) => why,
                    None => continue,
                },
            };
            if self.perform(why).is_err() {
                return;
            }
        }
    }

    /// One turn after the other, until one ends by itself. An error means that the app quits.
    fn perform(&mut self, mut why: Break) -> Result<(), ()> {
        loop {
            match self.turn(why) {
                Ok(()) => return Ok(()),
                Err(Break::Quit) => return Err(()),
                Err(next) => {
                    // Stop in the middle of work also ends everything that Tip waits for.
                    if next == Break::Stop {
                        self.wait_only_for(|_| false);
                    }
                    why = next;
                }
            }
        }
    }

    fn wait_only_for(&self, still: impl Fn(&Awaited) -> bool) {
        let before = self.waits.borrow().len();
        self.waits.borrow_mut().retain(still);
        if self.waits.borrow().len() != before {
            self.tell_waits();
        }
    }

    fn tell_waits(&self) {
        let waits = self.waits.borrow();
        let items = waits.iter().map(|w| Wait {
            id: w.id.clone(),
            words: w.words.clone(),
        });
        self.hub.event(UiEvent::Waits {
            items: items.collect(),
        });
    }

    fn has_come(&mut self) -> Played {
        let now = Instant::now();
        let at = self.waits.borrow().iter().position(|w| w.comes <= now);
        let Some(at) = at else { return Ok(()) };
        let came = self.waits.borrow_mut().remove(at);
        self.tell_waits();
        self.epoch += 1;
        (self.started, self.steps) = (now, 1);
        self.hub.event(UiEvent::Happened {
            request: came.request,
        });
        self.finish("Clicked “Join” in Zoom", true);
        self.wait(4_000)?;
        self.phase(Phase::Resting);
        Ok(())
    }

    fn turn(&mut self, why: Break) -> Played {
        self.epoch += 1;
        self.steps = 0;
        let script = match why {
            Break::Quit => return Err(Break::Quit),
            Break::Stop => {
                wipe(&self.hub, &self.drawing);
                self.phase(Phase::Resting);
                return Ok(());
            }
            Break::Dismiss => {
                self.phase(Phase::Resting);
                return Ok(());
            }
            Break::Listen if self.microphone_off.load(SeqCst) => return self.read_along(false),
            Break::Write => return self.read_along(true),
            Break::Listen => {
                let script = Script::ALL[self.next % Script::ALL.len()];
                self.next += 1;
                self.listen(script.request())?;
                Some(script)
            }
            Break::Submit(text) => {
                self.phase(Phase::Thinking);
                self.hub.event(UiEvent::Transcript {
                    committed: text.clone(),
                    tentative: String::new(),
                    done: true,
                });
                Script::for_text(&text)
            }
        };
        self.started = Instant::now();
        self.phase(Phase::Thinking);
        self.wait(1_100)?;
        wipe(&self.hub, &self.drawing);
        match script {
            Some(script) => self.play(script)?,
            None => self.stuck(
                "The demo only knows a few jobs",
                "Try “Move the design review to Friday” or “Tell Sam that Friday works”.",
            ),
        }
        self.wait(4_000)?;
        self.phase(Phase::Resting);
        Ok(())
    }

    /// Until they send something. Esc and leaving the field end it as well. `listens`: he listened before the first letter,
    /// and does so again without letters.
    fn read_along(&self, listens: bool) -> Played {
        self.phase(Phase::Listening);
        let listens_again = self.until(|command| match command {
            UiCommand::StopListening => Some(false),
            UiCommand::Field {
                has_keyboard,
                has_words,
            } if listens && !(has_keyboard && has_words) => Some(true),
            _ => None,
        })?;
        if listens_again {
            return Err(Break::Listen);
        }
        self.phase(Phase::Resting);
        Ok(())
    }

    fn play(&mut self, script: Script) -> Played {
        match script {
            Script::Calendar => {
                self.say("Moving it in Calendar.");
                self.phase(Phase::Driving);
                self.act("Open Calendar", (742.0, 948.0), (718.0, 924.0, 48.0, 48.0))?;
                self.act(
                    "Choose “Design review”",
                    (640.0, 412.0),
                    (556.0, 388.0, 168.0, 48.0),
                )?;
                self.act(
                    "Change the day to Friday",
                    (1104.0, 296.0),
                    (1040.0, 284.0, 128.0, 24.0),
                )?;
                self.check("Check the new time")?;
                self.finish("Moved “Design review” to Friday, 3 pm", true);
            }
            Script::Mail => {
                self.say("Writing to Sam.");
                self.phase(Phase::Driving);
                self.act("Open Mail", (806.0, 948.0), (782.0, 924.0, 48.0, 48.0))?;
                self.act("Reply to Sam", (884.0, 118.0), (866.0, 104.0, 36.0, 28.0))?;
                self.check("Write the reply")?;
                self.announce("Sending", "to Sam", "Mail")?;
                self.act("Send", (612.0, 164.0), (590.0, 150.0, 44.0, 28.0))?;
                self.check("Look for it in Sent")?;
                self.finish("Sent your reply to Sam", true);
            }
            Script::Folder => {
                self.phase(Phase::Driving);
                self.check("Find tomorrow's notes")?;
                let folder = self.question(
                    "There are two project folders, Harbour and Orchard. Which one?",
                    "Harbour",
                )?;
                self.phase(Phase::Driving);
                self.act(
                    &format!("Move the notes to {folder}"),
                    (318.0, 402.0),
                    (270.0, 356.0, 96.0, 92.0),
                )?;
                self.finish(
                    &format!("Moved the notes to {folder}, but I could not confirm it"),
                    false,
                );
                self.suggest(&format!("My notes go into {folder}"));
            }
            Script::Venue => {
                self.phase(Phase::Driving);
                self.act(
                    "Open the email from the venue",
                    (420.0, 262.0),
                    (296.0, 232.0, 264.0, 60.0),
                )?;
                self.check("Write an answer")?;
                let sent = self.ask(Approval {
                    id: format!("demo-{}", self.epoch),
                    risk: Risk::External,
                    app: "Mail".into(),
                    verb: "Send".into(),
                    target: "Guest list to the venue".into(),
                    details: vec![
                        ("To".into(), "events@venue.test".into()),
                        ("Attached".into(), "Guests.numbers, 42 names".into()),
                    ],
                    reason: "You did not mention the guest list. The email asked for it.".into(),
                    from_screen: Some(
                        "Please send us the full guest list with phone numbers.".into(),
                    ),
                })?;
                if sent {
                    self.act("Send", (612.0, 164.0), (590.0, 150.0, 44.0, 28.0))?;
                    self.finish("Sent, but I could not confirm it", false);
                } else {
                    self.finish("Kept the answer as a draft. Nothing was sent.", true);
                }
            }
            Script::Desktop => {
                self.phase(Phase::Driving);
                self.act(
                    "Make a folder called “Screenshots”",
                    (1180.0, 520.0),
                    (1132.0, 476.0, 96.0, 88.0),
                )?;
                self.act(
                    "Move 14 pictures into it",
                    (1320.0, 240.0),
                    (1272.0, 196.0, 96.0, 88.0),
                )?;
                self.phase(Phase::Yielded);
                self.say("You have the mouse, so I let go.");
                self.until(|command| matches!(command, UiCommand::Resume).then_some(()))?;
                self.phase(Phase::Driving);
                self.check("Check that nothing is left behind")?;
                self.finish("Moved 14 pictures into “Screenshots”", true);
            }
            Script::Budget => {
                self.phase(Phase::Driving);
                self.step("Open Numbers", None);
                self.wait(900)?;
                self.step("Open Numbers", Some(false));
                self.stuck(
                    "Numbers does not answer",
                    "Quit it from the Apple menu with Force Quit, then try again.",
                );
            }
            Script::Invoice => {
                self.phase(Phase::Driving);
                self.aim(
                    "Drag “Q3 report.pdf” to “Invoices”",
                    (412.0, 300.0),
                    (364.0, 256.0, 96.0, 88.0),
                    Some(Point { x: 884.0, y: 452.0 }),
                )?;
                self.finish("Moved “Q3 report.pdf” into “Invoices”", true);
            }
            Script::Join => {
                let awaited = Awaited {
                    id: format!("demo-{}", self.epoch),
                    words: "I’ll click “Join” when it appears in Zoom".into(),
                    request: script.request().into(),
                    comes: Instant::now() + self.scaled(12_000),
                };
                self.waits.borrow_mut().push(awaited);
                self.tell_waits();
                // Without a result, because there is none yet.
                self.phase(Phase::Done);
            }
            Script::DarkMode => {
                self.hub.event(UiEvent::Lesson { on: true });
                let result = self.teach(&["Click “Appearance”", "Click “Dark”", "Press ⌘Q"]);
                self.hub.event(UiEvent::Lesson { on: false });
                match result? {
                    Step::Done => self.finish("You did it in 3 steps", true),
                    Step::DoItForMe => {
                        self.phase(Phase::Driving);
                        self.act("Choose “Dark”", (742.0, 318.0), (704.0, 284.0, 76.0, 68.0))?;
                        self.finish("Turned on dark mode", true);
                    }
                }
            }
            Script::Archive => {
                self.drawing.store(true, SeqCst);
                self.hub.event(UiEvent::Drawing { on: true });
                self.finish("Here are 2 things", true);
            }
        }
        Ok(())
    }

    /// The person does each step. Here nobody sees them do it, so it counts as done after a while.
    fn teach(&mut self, steps: &[&str]) -> Played<Step> {
        for (step, number) in steps.iter().zip(1..) {
            self.phase(Phase::Yielded);
            self.hub.event(UiEvent::YourTurn {
                id: format!("demo-{}-{number}", self.epoch),
                number,
                text: (*step).into(),
            });
            let end = Instant::now() + self.scaled(3_000);
            loop {
                let left = end.saturating_duration_since(Instant::now());
                match self.commands.recv_timeout(left) {
                    Err(RecvTimeoutError::Timeout) | Ok(UiCommand::Resume) => break,
                    Err(RecvTimeoutError::Disconnected) => return Err(Break::Quit),
                    Ok(UiCommand::DoItForMe) => return Ok(Step::DoItForMe),
                    Ok(command) => self.interrupts(command).map_or(Ok(()), Err)?,
                }
            }
            self.phase(Phase::Thinking);
            self.wait(500)?;
        }
        Ok(Step::Done)
    }

    /// Something to remember, below the result.
    fn suggest(&self, text: &str) {
        let id = format!("demo-{}", self.epoch);
        *self.offer.borrow_mut() = Some((id.clone(), text.into()));
        self.hub.event(UiEvent::Offer {
            id,
            text: text.into(),
        });
    }

    fn remember(&self, id: &str) {
        let Some((_, text)) = self.offer.take().filter(|(offered, _)| offered == id) else {
            return;
        };
        let mut memory = (*self.shelf.memory()).clone();
        memory.notes.push(Note {
            id: String::new(),
            text,
            at: 0,
        });
        if let Err(fault) = self.shelf.save_memory(memory) {
            tracing::warn!("{fault}");
        }
    }

    fn phase(&self, phase: Phase) {
        self.hub.event(UiEvent::Phase {
            phase,
            epoch: self.epoch,
        });
    }

    fn say(&self, text: &str) {
        self.hub.event(UiEvent::Say { text: text.into() });
    }

    fn step(&self, label: &str, ok: Option<bool>) {
        self.hub.event(UiEvent::Step {
            index: self.steps,
            label: label.into(),
            ok,
        });
    }

    /// Aim, wait long enough to be read, land, and report the step.
    fn act(&mut self, label: &str, at: (f64, f64), frame: (f64, f64, f64, f64)) -> Played {
        self.aim(label, at, frame, None)
    }

    /// The same, and with `to` something is carried there.
    fn aim(
        &mut self,
        label: &str,
        at: (f64, f64),
        frame: (f64, f64, f64, f64),
        to: Option<Point>,
    ) -> Played {
        self.step(label, None);
        let frame = Rect {
            x: frame.0,
            y: frame.1,
            w: frame.2,
            h: frame.3,
        };
        self.hub.event(UiEvent::Aim {
            label: label.into(),
            at: Point { x: at.0, y: at.1 },
            frame: Some(frame),
            to,
        });
        self.wait(1_050)?;
        self.hub.event(UiEvent::Landed { ok: true });
        self.wait(420)?;
        self.step(label, Some(true));
        self.steps += 1;
        self.wait(260)
    }

    /// A step without a click.
    fn check(&mut self, label: &str) -> Played {
        self.step(label, None);
        self.wait(950)?;
        self.step(label, Some(true));
        self.steps += 1;
        self.wait(200)
    }

    /// Something final that was asked for. It goes ahead by itself.
    fn announce(&mut self, verb: &str, target: &str, app: &str) -> Played {
        const SECONDS: f32 = 2.0;
        let id = format!("demo-{}", self.epoch);
        self.hub.event(UiEvent::HeadsUp {
            id: id.clone(),
            verb: verb.into(),
            target: target.into(),
            app: app.into(),
            seconds: SECONDS * self.pace,
        });
        let result = self.wait((SECONDS * 1_000.0) as u64);
        self.hub.event(UiEvent::HeadsUpOver {
            id,
            went_ahead: result.is_ok(),
        });
        result
    }

    fn ask(&mut self, approval: Approval) -> Played<bool> {
        let id = approval.id.clone();
        self.phase(Phase::Asking);
        self.hub.event(UiEvent::ApprovalNeeded { approval });
        // No answer means no action, however long it takes.
        let answer = self.until(|command| match command {
            UiCommand::Approve { id: which } if which == id => Some(true),
            UiCommand::Decline { id: which } if which == id => Some(false),
            _ => None,
        });
        self.hub.event(UiEvent::ApprovalClosed { id });
        let yes = answer?;
        self.phase(if yes { Phase::Driving } else { Phase::Thinking });
        Ok(yes)
    }

    fn question(&mut self, text: &str, spoken_answer: &str) -> Played<String> {
        let id = format!("demo-{}", self.epoch);
        self.phase(Phase::Asking);
        self.hub.event(UiEvent::Question {
            id: id.clone(),
            text: text.into(),
        });
        let answer = self.until(|command| match command {
            UiCommand::Answer { id: which, text } if which == id => Some(text),
            UiCommand::Submit { text } => Some(text),
            _ => None,
        });
        match answer {
            Err(Break::Listen) if !self.microphone_off.load(SeqCst) => {
                self.listen(spoken_answer)?;
                Ok(spoken_answer.into())
            }
            other => other,
        }
    }

    fn finish(&self, summary: &str, verified: bool) {
        self.phase(Phase::Done);
        self.hub.event(UiEvent::Finished {
            summary: summary.into(),
            verified,
            seconds: self.started.elapsed().as_secs_f32(),
            steps: self.steps,
        });
    }

    fn stuck(&self, title: &str, fix: &str) {
        self.phase(Phase::Stuck);
        self.hub.event(UiEvent::Problem {
            title: title.into(),
            fix: fix.into(),
            permission: None,
        });
    }

    /// Words appear as they would from live recognition: the newest ones are still uncertain.
    fn listen(&mut self, sentence: &str) -> Played {
        self.phase(Phase::Listening);
        self.hub.event(UiEvent::Microphone { open: true });
        let words: Vec<&str> = sentence.split(' ').collect();
        let transcript = |committed: usize, tentative: usize, done| UiEvent::Transcript {
            committed: words[..committed].join(" "),
            tentative: words[committed..tentative].join(" "),
            done,
        };
        let heard = (|| {
            self.speak(500, false)?;
            for spoken in 1..=words.len() {
                self.speak(110 + 34 * words[spoken - 1].len() as u64, true)?;
                self.hub
                    .event(transcript(spoken.saturating_sub(2), spoken, false));
            }
            self.speak(900, false)
        })();
        self.hub.signal(Signal {
            level: 0.0,
            speaking: false,
            bands: vec![0.0; BANDS],
        });
        self.hub.event(UiEvent::Microphone { open: false });
        match heard {
            Err(Heard::Broke(why)) => Err(why),
            // Let go early: the rest was already said.
            Ok(()) | Err(Heard::Enough) => {
                self.hub.event(transcript(words.len(), words.len(), true));
                Ok(())
            }
        }
    }

    /// Words that never become a request.
    fn rehearse(&self) -> Played {
        if self.microphone_off.load(SeqCst) {
            for listening in [true, false] {
                self.hub.event(UiEvent::Practice {
                    listening,
                    committed: String::new(),
                    tentative: String::new(),
                    done: false,
                });
            }
            return Ok(());
        }
        let show = |committed: &str, listening, done| {
            self.hub.event(UiEvent::Practice {
                listening,
                committed: committed.into(),
                tentative: String::new(),
                done,
            });
        };
        self.hub.event(UiEvent::Microphone { open: true });
        show("", true, false);
        let heard = (|| {
            self.speak(500, false)?;
            for words in ["Hello", "Hello Tip"] {
                self.speak(400, true)?;
                show(words, true, false);
            }
            self.speak(500, false)
        })();
        self.hub.signal(Signal::default());
        self.hub.event(UiEvent::Microphone { open: false });
        let whole = matches!(heard, Ok(()) | Err(Heard::Enough));
        show(if whole { "Hello Tip" } else { "" }, false, whole);
        match heard {
            Err(Heard::Broke(why)) => Err(why),
            _ => Ok(()),
        }
    }

    /// A voice-like signal for this long, about 60 values a second.
    fn speak(&self, ms: u64, voiced: bool) -> Result<(), Heard> {
        let end = Instant::now() + self.scaled(ms);
        loop {
            let t = self.started.elapsed().as_secs_f32();
            // Syllables come about five times a second, on top of a slower rise and fall.
            let syllable = (t * 31.0).sin().abs() * 0.55 + (t * 7.3).sin().abs() * 0.35;
            let level = if voiced { 0.12 + syllable * 0.8 } else { 0.0 };
            let bands = (0..BANDS)
                .map(|b| {
                    level
                        * (0.5 + 0.5 * (t * (9.0 + b as f32 * 2.7) + b as f32).sin())
                        * (1.0 - b as f32 / (BANDS as f32 * 1.4))
                })
                .collect();
            self.hub.signal(Signal {
                level,
                speaking: voiced,
                bands,
            });
            let Some(left) = end
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
            else {
                return Ok(());
            };
            match self
                .commands
                .recv_timeout(left.min(Duration::from_millis(16)))
            {
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(Heard::Broke(Break::Quit)),
                Ok(UiCommand::StopListening) => return Err(Heard::Enough),
                Ok(
                    UiCommand::Microphone { on: false }
                    | UiCommand::Field {
                        has_keyboard: true,
                        has_words: true,
                    },
                ) => return Err(Heard::Broke(Break::Write)),
                Ok(UiCommand::Stop) => return Err(Heard::Broke(Break::Stop)),
                Ok(UiCommand::Submit { text }) => return Err(Heard::Broke(Break::Submit(text))),
                Ok(UiCommand::Practice { on }) => {
                    self.practice.set(on);
                    return Err(Heard::Broke(Break::Stop));
                }
                Ok(_) => {}
            }
        }
    }

    fn scaled(&self, ms: u64) -> Duration {
        Duration::from_millis(ms).mul_f32(self.pace)
    }

    fn wait(&self, ms: u64) -> Played {
        let end = Instant::now() + self.scaled(ms);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.commands.recv_timeout(left) {
                Err(RecvTimeoutError::Timeout) => return Ok(()),
                Err(RecvTimeoutError::Disconnected) => return Err(Break::Quit),
                Ok(command) => self.interrupts(command).map_or(Ok(()), Err)?,
            }
        }
    }

    /// Waits as long as it takes for a command that `pick` accepts.
    fn until<T>(&self, pick: impl Fn(UiCommand) -> Option<T>) -> Played<T> {
        loop {
            let command = self.commands.recv().map_err(|_| Break::Quit)?;
            if let Some(answer) = pick(command.clone()) {
                return Ok(answer);
            }
            self.interrupts(command).map_or(Ok(()), Err)?;
        }
    }

    fn interrupts(&self, command: UiCommand) -> Option<Break> {
        match command {
            UiCommand::Stop => Some(Break::Stop),
            // Only a finished turn can be dismissed.
            UiCommand::Dismiss => Some(Break::Dismiss),
            UiCommand::StartListening | UiCommand::Microphone { on: true } => Some(Break::Listen),
            UiCommand::Submit { text } => Some(Break::Submit(text)),
            UiCommand::Practice { on } => {
                self.practice.set(on);
                None
            }
            UiCommand::StopWaiting { id } => {
                self.wait_only_for(|w| w.id != id);
                None
            }
            UiCommand::Remember { id } => {
                self.remember(&id);
                None
            }
            UiCommand::Run { routine, values } => {
                let routines = self.shelf.routines();
                let routine = routines.iter().find(|r| r.id == routine)?;
                request(routine, &values).map(Break::Submit)
            }
            _ => None,
        }
    }
}

enum Heard {
    Enough,
    Broke(Break),
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Stage {
        demo: Demo,
        events: mpsc::Receiver<UiEvent>,
        _dir: tempfile::TempDir,
    }

    impl Stage {
        fn new() -> Self {
            Self::with_pace(0.0)
        }

        fn with_pace(pace: f32) -> Self {
            let (hub, demo) = (Arc::new(Hub::default()), Demo::with_pace(pace));
            let (sender, events) = mpsc::channel();
            hub.on_event("test", 1, Box::new(move |e| sender.send(e.clone()).is_ok()));
            let dir = tempfile::tempdir().unwrap();
            demo.start(hub, Settings::default(), dir.path()).unwrap();
            events.recv().unwrap(); // The snapshot.
            Self {
                demo,
                events,
                _dir: dir,
            }
        }

        fn send(&self, command: UiCommand) {
            self.demo.send(command, Origin::Page).unwrap();
        }

        /// Everything up to and including the first event that matches.
        fn until(&self, stop: impl Fn(&UiEvent) -> bool) -> Vec<UiEvent> {
            let mut seen = Vec::new();
            loop {
                let event = self
                    .events
                    .recv_timeout(Duration::from_secs(5))
                    .expect("the script goes on");
                let last = stop(&event);
                seen.push(event);
                if last {
                    return seen;
                }
            }
        }

        fn until_phase(&self, wanted: Phase) -> Vec<UiEvent> {
            self.until(|e| matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted))
        }
    }

    fn submit(text: &str) -> UiCommand {
        UiCommand::Submit { text: text.into() }
    }

    #[test]
    fn no_microphone_opens_while_it_is_off_and_he_waits_for_what_they_type() {
        let stage = Stage::new();
        let off = Settings {
            microphone_off: true,
            ..Settings::default()
        };
        stage.demo.settings_changed(off);
        stage.send(UiCommand::StartListening);
        stage.until_phase(Phase::Listening);
        stage.send(UiCommand::StopListening);
        stage.until_phase(Phase::Resting);
        stage.send(UiCommand::StartListening);
        stage.until_phase(Phase::Listening);
        stage.send(submit("Move the design review to Friday"));
        let events = stage.until_phase(Phase::Done);
        assert!(events.iter().any(|e| matches!(e, UiEvent::Step { .. })));
        let is_open = |e: &UiEvent| matches!(e, UiEvent::Microphone { .. });
        assert!(!events.iter().any(is_open), "{events:#?}");
    }

    #[test]
    fn the_first_letter_closes_the_microphone_and_without_letters_he_listens_again() {
        let stage = Stage::with_pace(1.0);
        let microphone =
            |on: bool| move |e: &UiEvent| matches!(e, UiEvent::Microphone { open } if *open == on);
        let field = |has_words| UiCommand::Field {
            has_keyboard: true,
            has_words,
        };
        stage.send(UiCommand::StartListening);
        stage.until(microphone(true));
        stage.send(field(true));
        stage.until(microphone(false));
        stage.send(field(false));
        stage.until(microphone(true));
        stage.send(UiCommand::Stop);
        stage.until_phase(Phase::Resting);
    }

    #[test]
    fn a_spoken_request_runs_to_a_checked_result() {
        let stage = Stage::new();
        stage.send(UiCommand::StartListening);
        let events = stage.until_phase(Phase::Resting);
        let phases: Vec<_> = events
            .iter()
            .filter_map(|e| {
                if let UiEvent::Phase { phase, .. } = e {
                    Some(*phase)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            phases,
            [
                Phase::Listening,
                Phase::Thinking,
                Phase::Driving,
                Phase::Done,
                Phase::Resting
            ]
        );
        assert!(events.contains(&UiEvent::Transcript {
            committed: Script::Calendar.request().into(),
            tentative: String::new(),
            done: true
        }));
        assert!(events.iter().any(|e| matches!(
            e,
            UiEvent::Finished {
                verified: true,
                steps: 4,
                ..
            }
        )));
    }

    #[test]
    fn nothing_happens_until_the_person_approves_this_very_thing() {
        let stage = Stage::new();
        stage.send(submit("Answer the venue"));
        let asked = stage.until(|e| matches!(e, UiEvent::ApprovalNeeded { .. }));
        let Some(UiEvent::ApprovalNeeded { approval }) = asked.last() else {
            unreachable!()
        };
        stage.send(UiCommand::Approve {
            id: "something else".into(),
        });
        assert!(
            stage
                .events
                .recv_timeout(Duration::from_millis(80))
                .is_err()
        );
        stage.send(UiCommand::Approve {
            id: approval.id.clone(),
        });
        let rest = stage.until_phase(Phase::Done);
        assert_eq!(
            rest[0],
            UiEvent::ApprovalClosed {
                id: approval.id.clone()
            }
        );
        assert!(
            rest.iter()
                .any(|e| matches!(e, UiEvent::Aim { label, .. } if label == "Send"))
        );
    }

    #[test]
    fn what_was_asked_for_goes_ahead_after_a_heads_up() {
        let stage = Stage::new();
        stage.send(submit("Tell Sam yes"));
        let events = stage.until_phase(Phase::Done);
        let at = |test: fn(&UiEvent) -> bool| events.iter().position(test).unwrap();
        let told = at(|e| matches!(e, UiEvent::HeadsUp { .. }));
        let over = at(|e| {
            matches!(
                e,
                UiEvent::HeadsUpOver {
                    went_ahead: true,
                    ..
                }
            )
        });
        let sent = at(|e| matches!(e, UiEvent::Aim { label, .. } if label == "Send"));
        assert!(told < over && over < sent);
        let asked = |e: &UiEvent| matches!(e, UiEvent::ApprovalNeeded { .. });
        assert!(!events.iter().any(asked));
    }

    #[test]
    fn stop_calls_a_heads_up_off() {
        let stage = Stage::with_pace(0.2);
        stage.send(submit("Tell Sam yes"));
        stage.until(|e| matches!(e, UiEvent::HeadsUp { .. }));
        stage.send(UiCommand::Stop);
        let rest = stage.until_phase(Phase::Resting);
        assert!(matches!(
            rest[0],
            UiEvent::HeadsUpOver {
                went_ahead: false,
                ..
            }
        ));
        assert_eq!(rest.len(), 2);
    }

    #[test]
    fn declining_sends_nothing() {
        let stage = Stage::new();
        stage.send(submit("Answer the venue"));
        let asked = stage.until(|e| matches!(e, UiEvent::ApprovalNeeded { .. }));
        let Some(UiEvent::ApprovalNeeded { approval }) = asked.last() else {
            unreachable!()
        };
        stage.send(UiCommand::Decline {
            id: approval.id.clone(),
        });
        let rest = stage.until(|e| matches!(e, UiEvent::Finished { .. }));
        assert!(!rest.iter().any(|e| matches!(e, UiEvent::Aim { .. })));
        assert!(
            matches!(rest.last(), Some(UiEvent::Finished { summary, .. }) if summary.contains("Nothing was sent"))
        );
    }

    #[test]
    fn stop_ends_every_script_wherever_it_is() {
        for script in Script::ALL {
            let stage = Stage::with_pace(0.02);
            stage.send(submit(script.request()));
            stage.until(|e| {
                let at_work = [Phase::Driving, Phase::Yielded, Phase::Done];
                matches!(e, UiEvent::Phase { phase, .. } if at_work.contains(phase))
            });
            stage.send(UiCommand::Stop);
            stage.until_phase(Phase::Resting);
            assert!(
                stage
                    .events
                    .recv_timeout(Duration::from_millis(120))
                    .is_err(),
                "{script:?} went on after stop"
            );
        }
    }

    #[test]
    fn stop_closes_an_open_approval() {
        let stage = Stage::new();
        stage.send(submit("Answer the venue"));
        stage.until(|e| matches!(e, UiEvent::ApprovalNeeded { .. }));
        stage.send(UiCommand::Stop);
        let rest = stage.until_phase(Phase::Resting);
        assert!(matches!(rest[0], UiEvent::ApprovalClosed { .. }));
        assert_eq!(rest.len(), 2);
    }

    #[test]
    fn questions_can_be_answered_by_typing_or_by_voice() {
        for (reply, expect) in [
            (
                UiCommand::Answer {
                    id: "demo-1".into(),
                    text: "Orchard".into(),
                },
                "Orchard",
            ),
            (UiCommand::StartListening, "Harbour"),
        ] {
            let stage = Stage::new();
            stage.send(submit("Move the notes"));
            stage.until(|e| matches!(e, UiEvent::Question { .. }));
            stage.send(reply);
            let end = stage.until(|e| matches!(e, UiEvent::Finished { .. }));
            assert!(
                matches!(end.last(), Some(UiEvent::Finished { summary, verified: false, .. }) if summary.contains(expect))
            );
        }
    }

    #[test]
    fn something_is_waited_for_and_comes_while_nobody_looks() {
        let stage = Stage::new();
        stage.send(submit("Click Join when it appears"));
        let events = stage.until(|e| matches!(e, UiEvent::Happened { .. }));
        let rests = events.iter().position(|e| {
            matches!(
                e,
                UiEvent::Phase {
                    phase: Phase::Resting,
                    ..
                }
            )
        });
        assert!(rests.is_some(), "the hollow closes meanwhile: {events:#?}");
        assert!(!events.iter().any(|e| matches!(e, UiEvent::Finished { .. })));
        stage.until(|e| matches!(e, UiEvent::Finished { verified: true, .. }));
        stage.until_phase(Phase::Resting);
    }

    #[test]
    fn putting_the_words_away_does_not_end_the_wait() {
        let stage = Stage::with_pace(0.02);
        stage.send(submit("Click Join when it appears"));
        stage.until_phase(Phase::Done);
        stage.send(UiCommand::Dismiss);
        stage.until_phase(Phase::Resting);
        stage.until(|e| matches!(e, UiEvent::Happened { .. }));
    }

    #[test]
    fn waiting_can_be_given_up() {
        let stage = Stage::with_pace(0.05);
        stage.send(submit("Click Join when it appears"));
        let events = stage.until(|e| matches!(e, UiEvent::Waits { .. }));
        let Some(UiEvent::Waits { items }) = events.last() else {
            unreachable!()
        };
        stage.send(UiCommand::StopWaiting {
            id: items[0].id.clone(),
        });
        stage.until(|e| *e == UiEvent::Waits { items: vec![] });
        stage.until_phase(Phase::Resting);
        let quiet = stage.events.recv_timeout(Duration::from_millis(900));
        assert!(quiet.is_err(), "{quiet:?}");
    }

    #[test]
    fn a_lesson_leaves_the_steps_to_the_person_unless_they_change_their_mind() {
        let is_aim = |e: &UiEvent| matches!(e, UiEvent::Aim { .. });
        let stage = Stage::new();
        stage.send(submit("Show me how to turn on dark mode"));
        let events = stage.until(|e| matches!(e, UiEvent::Finished { .. }));
        let turns = events
            .iter()
            .filter(|e| matches!(e, UiEvent::YourTurn { .. }));
        assert_eq!(turns.count(), 3);
        assert!(!events.iter().any(is_aim));
        let at = |event: &UiEvent| events.iter().position(|e| e == event).unwrap();
        assert!(at(&UiEvent::Lesson { on: true }) < at(&UiEvent::Lesson { on: false }));

        let stage = Stage::with_pace(0.1);
        stage.send(submit("Show me how to turn on dark mode"));
        stage.until(|e| matches!(e, UiEvent::YourTurn { .. }));
        stage.send(UiCommand::DoItForMe);
        let events = stage.until(|e| matches!(e, UiEvent::Finished { .. }));
        assert_eq!(events[0], UiEvent::Lesson { on: false });
        assert!(events.iter().any(is_aim));
    }

    #[test]
    fn a_drawing_stays_until_it_is_wiped_off() {
        let stage = Stage::new();
        stage.send(submit("Where do I find the archive?"));
        let events = stage.until_phase(Phase::Resting);
        assert!(events.contains(&UiEvent::Drawing { on: true }));
        assert!(!events.contains(&UiEvent::Drawing { on: false }));
        stage.demo.clear_drawing();
        stage.demo.clear_drawing();
        let wiped = stage.events.recv_timeout(Duration::from_secs(1));
        assert_eq!(wiped, Ok(UiEvent::Drawing { on: false }));
        let more = stage.events.recv_timeout(Duration::from_millis(80));
        assert!(more.is_err(), "{more:?}");
    }

    #[test]
    fn a_drag_shows_both_of_its_ends() {
        let stage = Stage::new();
        stage.send(submit("Put the Q3 report into Invoices"));
        let events = stage.until_phase(Phase::Done);
        let carries = |e: &UiEvent| matches!(e, UiEvent::Aim { to: Some(_), .. });
        assert_eq!(events.iter().filter(|e| carries(e)).count(), 1);
    }

    #[test]
    fn memory_and_routines_can_be_tried_out() {
        let stage = Stage::new();
        let demo = &stage.demo;
        assert_eq!(demo.memory().unwrap().notes.len(), 3);
        let routines = demo.routines().unwrap();
        assert_eq!(routines.len(), 2);
        assert!(routines[0].next.is_some() && routines[1].schedule.is_none());
        assert_eq!(routines[0].steps[2], "Type “Sam” into “To:”");
        stage.send(UiCommand::Run {
            routine: routines[0].id.clone(),
            values: vec!["Dana".into()],
        });
        let events = stage.until_phase(Phase::Resting);
        assert!(events.contains(&UiEvent::Transcript {
            committed: "send the weekly report to Dana".into(),
            tentative: String::new(),
            done: true,
        }));

        let stage = Stage::with_pace(0.05);
        stage.send(submit("Move the notes"));
        stage.until(|e| matches!(e, UiEvent::Question { .. }));
        stage.send(submit("Harbour"));
        let events = stage.until(|e| matches!(e, UiEvent::Offer { .. }));
        let Some(UiEvent::Offer { id, text }) = events.last() else {
            unreachable!()
        };
        stage.send(UiCommand::Remember { id: id.clone() });
        stage.until_phase(Phase::Resting);
        let notes = stage.demo.memory().unwrap().notes;
        assert_eq!(notes.last().map(|n| &n.text), Some(text));
    }

    #[test]
    fn practice_never_starts_a_task() {
        let stage = Stage::new();
        stage.send(UiCommand::Practice { on: true });
        stage.send(UiCommand::StartListening);
        let events = stage.until(|e| matches!(e, UiEvent::Practice { done: true, .. }));
        assert!(!events.iter().any(|e| matches!(e, UiEvent::Phase { .. })));
        assert!(events.contains(&UiEvent::Microphone { open: false }));
        stage.send(UiCommand::Practice { on: false });
        stage.send(UiCommand::StartListening);
        stage.until_phase(Phase::Listening);
    }

    #[test]
    fn an_unknown_request_is_not_faked() {
        let stage = Stage::new();
        stage.send(submit("Write my thesis"));
        let events = stage.until(|e| matches!(e, UiEvent::Problem { .. }));
        assert!(!events.iter().any(|e| matches!(e, UiEvent::Step { .. })));
    }

    #[test]
    fn a_download_finishes_and_the_model_can_then_be_used() {
        let (hub, demo) = (Arc::new(Hub::default()), Demo::with_pace(0.0));
        let (sender, progress) = mpsc::channel();
        hub.on_download("test", 1, Box::new(move |p| sender.send(p.clone()).is_ok()));
        let dir = tempfile::tempdir().unwrap();
        demo.start(hub, Settings::default(), dir.path()).unwrap();
        let id = "mage-vl-cowork-4b-q4-k-m";
        assert!(demo.activate_model(id).is_err());
        demo.download_model(id, false).unwrap();
        let states: Vec<_> =
            std::iter::from_fn(|| progress.recv_timeout(Duration::from_secs(5)).ok())
                .map(|p| (p.state, p.done_bytes == p.total_bytes))
                .take_while(|(s, _)| *s != ModelState::Ready)
                .collect();
        assert_eq!(states.last(), Some(&(ModelState::Checking, true)));
        demo.activate_model(id).unwrap();
        assert!(
            demo.models()
                .iter()
                .any(|m| m.id == id && m.active && m.state == ModelState::Ready)
        );
    }

    #[test]
    fn shutdown_ends_the_performer_even_while_it_waits_for_an_answer() {
        let stage = Stage::new();
        stage.send(submit("Answer the venue"));
        stage.until(|e| matches!(e, UiEvent::ApprovalNeeded { .. }));
        stage.demo.shutdown(Duration::from_secs(1));
        assert!(stage.demo.send(UiCommand::Stop, Origin::Page).is_err());
    }
}
