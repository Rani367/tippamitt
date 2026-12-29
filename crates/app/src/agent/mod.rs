//! The real backend: joins the harness, the Mac, the voice and the model.
//!
//! # Who knows what
//!
//! There is one epoch counter, [`control::Liveness`]. The harness, the executor, the takeover watch and every stop share
//! it, so a stop takes effect in the call that asks for it, however busy the rest is.
//!
//! [`Core`] keeps one small set of facts, the [`Desk`], behind one lock, and publishes to the hub only while holding it.
//! That is what keeps events from the harness, the voice and the timers in one order.

mod brain;
#[cfg(feature = "dev")]
mod dev;
mod director;
#[cfg(feature = "parakeet")]
mod ears;
mod library;
mod mac;
mod memory;
mod notes;
mod pace;
mod programs;
mod speech;
mod words;

pub use brain::{Engines, Order, Running};
pub use mac::{Mac, Watch};

use crate::{
    backend::{Backend, Origin},
    hub::Hub,
    settings::Settings,
    sounds::{Chime, Speaker, Tap},
    types::{
        AppEntry, AppRule, EngineStatus, Fault, Hardware, Model, PermissionKind, PermissionState,
        Permissions,
    },
    uninstall::BUNDLE_ID,
};
use brain::Brain;
use contract::{
    Perceive,
    ui::{Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
};
use control::{Control, Liveness};
use director::Director;
use engine::{Catalogue, Downloader, download::DownloadError};
use harness::World;
use library::Library;
use memory::MemoryWatch;
use notes::{Kept, Notes, Places, Rules};
use objc2_foundation::MainThreadMarker;
use pace::Paced;
use policy::{Execute, Gate};
use speech::{Retry, Talk};
use std::{
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use tokio::{
    runtime::{self, Runtime},
    sync::mpsc::UnboundedReceiver,
};
use voice::{EventSink, SessionConfig, VoiceError, VoiceSession};

/// How long a result stays on screen. One that was not checked stays longer, because the person should look.
const CHECKED_SHOWN: Duration = Duration::from_secs(8);
const UNCHECKED_SHOWN: Duration = Duration::from_secs(14);
/// How often macOS is asked what it allows: while something is missing, and when all is well.
const POLL_MISSING: Duration = Duration::from_secs(1);
const POLL_COMPLETE: Duration = Duration::from_secs(5);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type MakeVoice = Box<dyn Fn(EventSink) -> Result<VoiceSession, VoiceError> + Send + Sync>;
type MakeDownloader = Box<dyn Fn(&Path) -> Result<Downloader, DownloadError> + Send + Sync>;
type Remember = Box<dyn Fn(Arc<Kept<Notes>>) + Send + Sync>;

/// Everything at the edges, so that tests can put something else there.
pub struct Parts {
    /// The same counter that `execute` checks.
    pub live: Arc<Liveness>,
    pub perceive: Arc<dyn Perceive>,
    pub execute: Arc<dyn Execute>,
    pub mac: Arc<dyn Mac>,
    pub voice: MakeVoice,
    pub engines: Arc<dyn Engines>,
    pub catalogue: Catalogue,
    pub downloader: MakeDownloader,
    pub chime: Arc<dyn Chime>,
    /// Rules, history limit and our own bundle id are filled in at the start.
    pub harness: harness::Config,
}

pub struct Agent {
    parts: Mutex<Option<Parts>>,
    /// Tells the system part where to remember what it asked for.
    remember: Remember,
    core: OnceLock<Arc<Core>>,
    runtime: Mutex<Option<Runtime>>,
}

/// What the desk of the person at the reception would hold: who is speaking, and what is on.
struct Desk {
    director: Director,
    talk: Talk,
    /// The tour is open: words are shown and lead to nothing.
    practice: bool,
    retry: Retry,
    /// Typed or repeated words, which the harness does not send back. They belong to the task that is about to begin.
    asked: Option<String>,
    /// The request in hand was spoken, so an answer may be, too.
    by_voice: bool,
    /// Counts published phases, so that a timer can tell that it is out of date.
    turn: u64,
    /// Until then a tap can be heard.
    loud_until: Instant,
    /// To be played as soon as the microphone is closed.
    owed: Option<(Tap, Instant)>,
    /// Names for the recogniser, from the last look.
    words: Vec<String>,
    /// The engine has to start again for this, which waits for the end of a task.
    mode: Option<engine::Mode>,
}

struct Core {
    hub: Arc<Hub>,
    runtime: runtime::Handle,
    live: Arc<Liveness>,
    perceive: Arc<dyn Perceive>,
    mac: Arc<dyn Mac>,
    chime: Arc<dyn Chime>,
    harness: harness::Handle,
    paced: Arc<Paced>,
    brain: Arc<Brain>,
    library: Arc<Library>,
    places: Places,
    rules: Kept<Rules>,
    settings: Mutex<Settings>,
    desk: Mutex<Desk>,
    voice: Mutex<Option<VoiceSession>>,
    /// The microphone is really open.
    mic: AtomicBool,
    watch: Mutex<Option<Watch>>,
    memory: Mutex<Option<MemoryWatch>>,
    app_names: OnceLock<Vec<String>>,
    closed: AtomicBool,
    /// A request from the command line is being carried out.
    #[cfg(feature = "dev")]
    tried: AtomicBool,
}

impl Agent {
    /// The real thing. Shows no prompt and opens nothing yet.
    pub fn system(main: MainThreadMarker) -> Result<Self, Fault> {
        let live = Arc::new(Liveness::new());
        let control = Arc::new(Control::new(main, live.clone()));
        let mac = Arc::new(mac::System::new(control.clone()));
        let locale = mac::locale();
        let catalogue = Catalogue::built_in()
            .map_err(|e| Fault::new(format!("Tippamitt is damaged: {e}. Install it again.")))?;
        let parts = Parts {
            live,
            perceive: control.clone(),
            execute: control,
            mac: mac.clone(),
            voice: {
                let locale = locale.clone();
                Box::new(move |events| {
                    VoiceSession::system(&locale, SessionConfig::default(), events)
                })
            },
            engines: Arc::new(brain::System(programs::find())),
            catalogue,
            downloader: Box::new(|models| Downloader::new(models)),
            chime: Arc::new(Speaker::default()),
            harness: harness::Config {
                locale,
                ..harness::Config::default()
            },
        };
        let agent = Self::with(parts);
        Ok(Self {
            remember: Box::new(move |notes| mac.remember_in(notes)),
            ..agent
        })
    }

    pub fn with(parts: Parts) -> Self {
        Self {
            parts: Mutex::new(Some(parts)),
            remember: Box::new(|_| {}),
            core: OnceLock::new(),
            runtime: Mutex::default(),
        }
    }

    fn core(&self) -> Result<&Arc<Core>, Fault> {
        self.core
            .get()
            .ok_or_else(|| Fault::new("Tip did not start. Quit Tippamitt and open it again."))
    }

    /// For the journal of the harness, which tests print when something goes wrong.
    pub fn journal(&self) -> String {
        self.core
            .get()
            .map(|c| c.harness.export_journal())
            .unwrap_or_default()
    }
}

impl Core {
    fn gate(&self) -> Gate {
        let mut gate = Gate::default();
        gate.protect(BUNDLE_ID);
        for (id, rule) in self.rules.get() {
            gate.set_rule(&id, policy_rule(rule));
        }
        gate
    }

    // What the harness reports.

    async fn follow(self: Arc<Self>, mut events: UnboundedReceiver<UiEvent>) {
        while let Some(event) = events.recv().await {
            let mut desk = lock(&self.desk);
            let ready = desk.director.take(event, || self.brain.no_answer());
            for event in ready {
                self.publish(&mut desk, event);
            }
        }
    }

    /// The only way to the pages. Sounds, speech and the takeover watch follow what is published.
    fn publish(self: &Arc<Self>, desk: &mut Desk, event: UiEvent) {
        match &event {
            UiEvent::Phase { phase, .. } => {
                desk.turn += 1;
                self.paced.begins(None);
                if *phase == Phase::Thinking {
                    self.mac.prepare();
                }
            }
            // Always before the aim of the same step.
            UiEvent::Step {
                index, ok: None, ..
            } => self.paced.begins(Some(*index)),
            UiEvent::Aim { .. } => self.paced.aimed(true),
            _ => {}
        }
        self.hub.event(event.clone());
        #[cfg(feature = "dev")]
        dev::tell(self, &event);
        match &event {
            UiEvent::Phase { phase, .. } => {
                self.watch_person(desk);
                self.switch_mode(desk);
                if *phase == Phase::Thinking
                    && let Some(committed) = desk.asked.take()
                {
                    self.publish(
                        desk,
                        UiEvent::Transcript {
                            committed,
                            tentative: String::new(),
                            done: true,
                        },
                    );
                }
            }
            UiEvent::ApprovalNeeded { approval } => {
                self.tap(desk, Tap::NeedsYou);
                self.say(&format!(
                    "I need your answer. {} {} in {}?",
                    approval.verb, approval.target, approval.app
                ));
            }
            // Said and not asked, so there is no tap that calls for the person.
            UiEvent::HeadsUp { verb, target, .. } => self.say(&format!("{verb} {target}.")),
            UiEvent::Question { text, .. } => {
                self.tap(desk, Tap::NeedsYou);
                self.say(text);
                self.listen_for_answer(desk);
            }
            UiEvent::HandOff { reason, .. } => {
                self.tap(desk, Tap::NeedsYou);
                self.say(reason);
            }
            UiEvent::Problem { title, fix, .. } => {
                self.tap(desk, Tap::NeedsYou);
                self.say(&format!("{title}. {fix}"));
            }
            UiEvent::AppNotAllowed { name, .. } => {
                self.tap(desk, Tap::NeedsYou);
                self.say(&format!("macOS has not allowed {name} yet."));
            }
            UiEvent::Say { text } => self.say(text),
            UiEvent::Finished {
                summary, verified, ..
            } if desk.director.phase() == Phase::Done => {
                self.tap(desk, Tap::Done);
                let unsure = if *verified {
                    ""
                } else {
                    " I could not confirm it."
                };
                self.say(&format!("{summary}.{unsure}"));
                self.put_away_later(
                    desk.turn,
                    if *verified {
                        CHECKED_SHOWN
                    } else {
                        UNCHECKED_SHOWN
                    },
                );
            }
            _ => {}
        }
    }

    fn switch_mode(&self, desk: &mut Desk) {
        if !desk.director.in_task()
            && let Some(mode) = desk.mode.take()
        {
            let library = self.library.clone();
            // It looks at the files of the model.
            self.runtime.spawn_blocking(move || library.use_mode(mode));
        }
    }

    fn put_away_later(self: &Arc<Self>, turn: u64, after: Duration) {
        let core = self.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(after).await;
            let mut desk = lock(&core.desk);
            if desk.turn == turn {
                core.put_away(&mut desk);
            }
        });
    }

    fn put_away(self: &Arc<Self>, desk: &mut Desk) {
        if let Some(rest) = desk.director.put_away() {
            self.publish(desk, rest);
        }
    }

    /// The person's own hand on the mouse or the keyboard holds the work, but only while there is work. Not while they
    /// answer a card, which takes the mouse, and not while they hold the talk key, which repeats like any other key.
    fn watch_person(&self, desk: &Desk) {
        let wanted = matches!(desk.director.phase(), Phase::Thinking | Phase::Driving)
            && !desk.talk.holds_key();
        let mut watch = lock(&self.watch);
        if !wanted {
            *watch = None;
        } else if watch.is_none() {
            match self.mac.watch(self.live.clone()) {
                Ok(new) => *watch = Some(new),
                Err(e) => tracing::error!("cannot tell when the person takes over: {e}"),
            }
        }
    }

    // Sound and speech.

    /// Never while the microphone records, or is about to.
    fn tap(&self, desk: &mut Desk, tap: Tap) {
        if lock(&self.settings).sounds && !self.mic.load(Ordering::SeqCst) && desk.talk.is_closed()
        {
            desk.loud_until = Instant::now() + self.chime.play(tap);
        }
    }

    fn say(&self, text: &str) {
        if lock(&self.settings).spoken_replies && !text.trim().is_empty() {
            self.with_voice(|v| v.say(text));
        }
    }

    /// False if there is no voice session, or it has ended.
    fn with_voice(&self, act: impl FnOnce(&VoiceSession) -> Result<(), VoiceError>) -> bool {
        lock(&self.voice).as_ref().is_some_and(|voice| {
            act(voice)
                .inspect_err(|e| tracing::error!("the voice session is gone: {e}"))
                .is_ok()
        })
    }

    // What the person does.

    fn obey(self: &Arc<Self>, command: UiCommand, from: Origin) {
        let mut desk = lock(&self.desk);
        let desk = &mut *desk;
        match command {
            UiCommand::StartListening => {
                if !desk.practice {
                    // Loading takes a few seconds, about as long as a sentence.
                    self.brain.wake();
                    self.harness.command(UiCommand::StartListening);
                }
                self.listen(desk, from);
            }
            UiCommand::StopListening => {
                self.finish_listening(desk);
                if !desk.practice {
                    self.harness.command(UiCommand::StopListening);
                }
            }
            // The tour answers typed words by itself.
            UiCommand::Submit { .. } if desk.practice => {}
            UiCommand::Submit { text } => {
                self.typed_instead(desk);
                desk.by_voice = false;
                if !desk.director.in_task() {
                    desk.retry = Retry::Ask(text.clone());
                }
                self.ask(desk, text);
            }
            UiCommand::Answer { .. } => {
                self.typed_instead(desk);
                self.harness.command(command);
            }
            UiCommand::Resume if desk.director.in_task() => self.harness.command(command),
            UiCommand::Resume => self.try_again(desk),
            UiCommand::Stop => self.stop(desk),
            UiCommand::Dismiss => self.put_away(desk),
            UiCommand::Practice { on } => self.practise(desk, on),
            UiCommand::Approve { .. } | UiCommand::Decline { .. } => self.harness.command(command),
        }
    }

    fn try_again(self: &Arc<Self>, desk: &mut Desk) {
        match desk.retry.clone() {
            Retry::Nothing => self.put_away(desk),
            Retry::Listen => {
                self.harness.command(UiCommand::StartListening);
                self.listen(desk, Origin::Page);
            }
            Retry::Ask(text) => self.ask(desk, text),
        }
    }

    fn ask(&self, desk: &mut Desk, text: String) {
        desk.asked = Some(text.clone());
        // If the engine gave up before, this is the moment to try that again as well.
        self.brain.wake();
        self.harness.command(UiCommand::Submit { text });
    }

    fn stop(self: &Arc<Self>, desk: &mut Desk) {
        // First, because this raises the epoch here and now.
        self.harness.command(UiCommand::Stop);
        let was_busy = desk.director.in_task()
            || desk.director.phase() == Phase::Listening
            || !desk.talk.is_closed();
        self.close_microphone(desk);
        self.with_voice(VoiceSession::hush);
        if desk.practice {
            self.end_practice(desk);
        } else if was_busy {
            if self.mic.load(Ordering::SeqCst) {
                // It closes within a moment.
                desk.owed = Some((Tap::Stopped, Instant::now()));
            } else {
                self.tap(desk, Tap::Stopped);
            }
        }
    }

    /// Every app there is, with what the person and macOS say about it.
    fn apps(&self) -> Vec<AppEntry> {
        let gate = self.gate();
        let apps = self.perceive.installed_apps().unwrap_or_default();
        apps.into_iter()
            .filter(|a| a.bundle_id != BUNDLE_ID && !a.bundle_id.is_empty())
            .map(|app| {
                AppEntry {
                    icon_png_base64: self.mac.icon(&app.bundle_id),
                    allowed_by_macos: self.mac.can_control(&app.bundle_id),
                    // System prompts are off limits whatever is chosen.
                    rule: if gate.may_read(&app) {
                        shown_rule(gate.rule_for(&app.bundle_id))
                    } else {
                        AppRule::Never
                    },
                    bundle_id: app.bundle_id,
                    name: app.name,
                }
            })
            .collect()
    }

    async fn poll_permissions(self: Arc<Self>) {
        loop {
            let mac = self.mac.clone();
            let Ok(now) = tokio::task::spawn_blocking(move || mac.permissions()).await else {
                return;
            };
            let allowed = |s: PermissionState| {
                matches!(s, PermissionState::Granted | PermissionState::SomeApps)
            };
            let complete = allowed(now.microphone) && allowed(now.screen) && allowed(now.control);
            self.hub.permissions(now);
            tokio::time::sleep(if complete {
                POLL_COMPLETE
            } else {
                POLL_MISSING
            })
            .await;
        }
    }

    /// The weights of an idle model are the first thing to go. During a task they are needed.
    fn memory_is_short(self: &Arc<Self>, urgent: bool) {
        let core = self.clone();
        self.runtime.spawn(async move {
            if !lock(&core.desk).director.in_task() {
                core.brain.release(urgent).await;
            }
        });
    }

    /// Closes the microphone and drops the session, which can take a while if the speech service hangs.
    fn end_voice(&self, patience: Duration) {
        let Some(voice) = lock(&self.voice).take() else {
            return;
        };
        let (done, wait) = mpsc::channel();
        thread::spawn(move || {
            drop(voice);
            let _ = done.send(());
        });
        if wait.recv_timeout(patience).is_err() {
            tracing::warn!("the voice session did not end in time");
        }
    }
}

fn policy_rule(rule: AppRule) -> policy::AppRule {
    match rule {
        AppRule::Ask => policy::AppRule::Ask,
        AppRule::Allow => policy::AppRule::Allow,
        AppRule::Never => policy::AppRule::Never,
    }
}

fn shown_rule(rule: policy::AppRule) -> AppRule {
    match rule {
        policy::AppRule::Ask => AppRule::Ask,
        policy::AppRule::Allow => AppRule::Allow,
        policy::AppRule::Never => AppRule::Never,
    }
}

impl Backend for Agent {
    fn start(&self, hub: Arc<Hub>, settings: Settings, data_dir: &Path) -> Result<(), Fault> {
        let parts = lock(&self.parts)
            .take()
            .ok_or_else(|| Fault::new("Tip was started twice."))?;
        let inside = |e: &dyn std::fmt::Display| {
            Fault::new(format!("{e}. Quit Tippamitt and open it again."))
        };
        let runtime = runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .thread_name("agent")
            .enable_all()
            .build()
            .map_err(|e| inside(&e))?;
        let handle = runtime.handle().clone();
        *lock(&self.runtime) = Some(runtime);
        let _inside = handle.enter();

        let places = Places::new(data_dir);
        let notes = Arc::new(Kept::<Notes>::open(places.notes.clone()));
        (self.remember)(notes.clone());
        let rules = Kept::<Rules>::open(places.rules.clone());
        let hardware = parts.mac.hardware(&places.models).map_err(|e| inside(&e))?;
        let brain = Brain::new(parts.engines, handle.clone(), hub.clone());
        let paced = Arc::new(Paced::new(parts.execute, parts.live.clone(), settings.pace));

        let mut config = parts.harness;
        config.own_apps.push(BUNDLE_ID.into());
        config.ask_me = settings.ask_me;
        config.rules.extend(
            rules
                .get()
                .into_iter()
                .map(|(id, rule)| (id, policy_rule(rule))),
        );
        if let Some(profile) = parts.catalogue.profile(hardware.tier()) {
            config.fold_at = profile.history_tokens();
        }
        #[cfg(feature = "dev")]
        let trial = dev::order()?.map(|order| (order, config.clone()));
        let (harness, events) = harness::spawn(
            World {
                perceive: parts.perceive.clone(),
                execute: paced.clone(),
                guard: parts.live.clone(),
                planner: brain.clone(),
            },
            config,
        );

        let voice_changed = Arc::new(OnceLock::<std::sync::Weak<Core>>::new());
        let library = Library::new(library::Setup {
            downloader: (parts.downloader)(&places.models).map_err(|e| inside(&e))?,
            catalogue: parts.catalogue,
            hardware,
            places: places.clone(),
            notes,
            brain: brain.clone(),
            hub: hub.clone(),
            runtime: handle.clone(),
            mode: settings.engine_mode,
            voice_changed: {
                let core = voice_changed.clone();
                Box::new(move || {
                    if let Some(core) = core.get().and_then(std::sync::Weak::upgrade) {
                        core.use_voice_files();
                    }
                })
            },
        });
        let core = Arc::new(Core {
            hub,
            runtime: handle.clone(),
            live: parts.live,
            perceive: parts.perceive,
            mac: parts.mac,
            chime: parts.chime,
            harness,
            paced,
            brain,
            library,
            places,
            rules,
            settings: Mutex::new(settings),
            desk: Mutex::new(Desk {
                director: Director::default(),
                talk: Talk::default(),
                practice: false,
                retry: Retry::Nothing,
                asked: None,
                by_voice: false,
                turn: 0,
                loud_until: Instant::now(),
                owed: None,
                words: Vec::new(),
                mode: None,
            }),
            voice: Mutex::default(),
            mic: AtomicBool::new(false),
            watch: Mutex::default(),
            memory: Mutex::default(),
            app_names: OnceLock::new(),
            closed: AtomicBool::new(false),
            #[cfg(feature = "dev")]
            tried: AtomicBool::new(false),
        });
        let _ = voice_changed.set(Arc::downgrade(&core));

        let listener = Arc::downgrade(&core);
        let voice = (parts.voice)(Box::new(move |event: VoiceEvent| {
            if let Some(core) = listener.upgrade() {
                core.heard(event);
            }
        }));
        match voice {
            Ok(voice) => *lock(&core.voice) = Some(voice),
            // Typing works without it.
            Err(e) => tracing::error!("no voice: {e}"),
        }
        core.use_voice_files();
        handle.spawn(core.clone().follow(events));
        handle.spawn(core.clone().poll_permissions());
        core.library.open();
        core.look_for_words_later();
        let short = Arc::downgrade(&core);
        *lock(&core.memory) = Some(MemoryWatch::start(move |urgent| {
            if let Some(core) = short.upgrade() {
                core.memory_is_short(urgent);
            }
        }));
        #[cfg(feature = "dev")]
        if let Some((order, config)) = trial {
            dev::carry_out(&core, order, config);
        }
        self.core
            .set(core)
            .map_err(|_| Fault::new("Tip was started twice."))
    }

    fn send(&self, command: UiCommand, from: Origin) -> Result<(), Fault> {
        self.core()?.obey(command, from);
        Ok(())
    }

    fn settings_changed(&self, settings: Settings) {
        let Ok(core) = self.core() else { return };
        let before = std::mem::replace(&mut *lock(&core.settings), settings.clone());
        core.paced.set(settings.pace);
        core.harness.set_ask_me(settings.ask_me);
        if before.spoken_replies && !settings.spoken_replies {
            core.with_voice(VoiceSession::hush);
        }
        if before.engine_mode != settings.engine_mode {
            let mut desk = lock(&core.desk);
            desk.mode = Some(settings.engine_mode);
            core.switch_mode(&mut desk);
        }
        if before.hands_free && !settings.hands_free {
            core.finish_listening(&mut lock(&core.desk));
        }
    }

    fn permissions(&self) -> Permissions {
        match self.core() {
            Ok(core) => core.mac.permissions(),
            Err(_) => Permissions {
                microphone: PermissionState::Unknown,
                screen: PermissionState::Unknown,
                control: PermissionState::Unknown,
                control_name: control::permissions::control_pane_name().into(),
                per_app_control: false,
            },
        }
    }

    fn request_permission(&self, kind: PermissionKind) -> Result<(), Fault> {
        self.core()?.mac.request(kind)
    }

    fn open_permission_settings(&self, kind: PermissionKind) -> Result<(), Fault> {
        if self.core()?.mac.open_settings(kind) {
            Ok(())
        } else {
            Err(Fault::new(
                "System Settings did not open. Open it yourself, then go to Privacy & Security.",
            ))
        }
    }

    fn allow_app(&self, bundle_id: &str) -> Result<(), Fault> {
        self.core()?.mac.allow_app(bundle_id);
        Ok(())
    }

    fn hardware(&self) -> Hardware {
        match self.core() {
            Ok(core) => core.library.hardware(),
            Err(fault) => Hardware {
                chip: "Mac".into(),
                memory_gb: 0,
                free_disk_gb: 0,
                macos: String::new(),
                supported: false,
                engine_modes: false,
                expectation: fault.0,
            },
        }
    }

    fn models(&self) -> Vec<Model> {
        self.core().map(|c| c.library.models()).unwrap_or_default()
    }

    fn download_model(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.download(id)
    }

    fn pause_download(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.pause(id)
    }

    fn cancel_download(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.cancel(id)
    }

    fn activate_model(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.activate(id)
    }

    fn remove_model(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.remove(id)
    }

    fn add_local_model(&self, path: &Path) -> Result<Model, Fault> {
        self.core()?.library.add(path)
    }

    fn engine(&self) -> EngineStatus {
        self.core().map_or_else(
            |fault| EngineStatus {
                state: crate::types::EngineState::Failed,
                name: String::new(),
                detail: fault.0,
            },
            |c| c.brain.status(),
        )
    }

    fn apps(&self) -> Vec<AppEntry> {
        self.core().map(|c| c.apps()).unwrap_or_default()
    }

    fn set_app_rule(&self, bundle_id: &str, rule: AppRule) -> Result<(), Fault> {
        let core = self.core()?;
        let app = contract::AppInfo {
            bundle_id: bundle_id.to_owned(),
            name: String::new(),
            pid: 0,
        };
        let mut gate = Gate::default();
        gate.protect(BUNDLE_ID);
        gate.set_rule(bundle_id, policy_rule(rule));
        if rule != AppRule::Never && !gate.may_read(&app) {
            return Err(Fault::new(
                "Tip never uses its own window or the security prompts of macOS.",
            ));
        }
        core.rules.change(|rules| {
            rules.insert(bundle_id.to_owned(), rule);
        })?;
        core.harness.set_rule(bundle_id, policy_rule(rule));
        Ok(())
    }

    fn erase(&self) -> Result<(), Fault> {
        let core = self.core()?;
        core.stop(&mut lock(&core.desk));
        core.library.close();
        core.end_voice(Duration::from_secs(3));
        core.runtime.block_on(core.brain.let_go());
        core.places
            .erase()
            .map_err(|e| Fault::new(format!("Some files could not be deleted: {e}. Try again.")))
    }

    fn shutdown(&self, grace: Duration) {
        if let Some(core) = self.core.get()
            && !core.closed.swap(true, Ordering::SeqCst)
        {
            core.harness.command(UiCommand::Stop);
            *lock(&core.watch) = None;
            *lock(&core.memory) = None;
            core.library.close();
            // Both at once, so that a slow one does not use up the time of the other.
            thread::scope(|s| {
                s.spawn(|| core.end_voice(grace));
                s.spawn(|| {
                    // The timer needs to know its runtime.
                    let _inside = core.runtime.enter();
                    let closing = tokio::time::timeout(grace, core.brain.close());
                    if core.runtime.block_on(closing).is_err() {
                        tracing::warn!("the engine did not stop in time");
                    }
                });
            });
        }
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_background();
        }
    }
}

/// The two voice files that come with the app, or where they are in development.
#[cfg(feature = "parakeet")]
fn shipped_voice() -> Option<std::path::PathBuf> {
    programs::resource("voice")
}
