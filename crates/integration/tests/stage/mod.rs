//! The app's backend on a pretended Mac, with a person who speaks and presses, and pages that listen.

mod loudspeaker;

use crate::rig::{
    Person, Script, Shared,
    mac::{FakeMac, Mac},
    server::{Act, Fake, Seen, response},
    voice_of, wait,
};
use contract::{
    BoxFuture, Draw, Mark, ModelError, Planner, Reply, Request, Sight, ui::*, voice::VoiceEvent,
};
use control::Liveness;
use engine::{
    Catalogue, Client, Downloader, EngineError, EngineKind, Hardware, Status,
    client::Timeouts,
    download::Options,
    exchange::Exchange,
    hardware::{GIB, HardwareError},
    net::{Transport, range_request},
};
use harness::Pace;
use hyper::Uri;
use hyper_util::rt::TokioIo;
use loudspeaker::Loudspeaker;
use sound::Cue;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tippamitt_shell::{
    agent::{self, Agent, Drawn, Engines, Order, Parts, Running, Watch},
    backend::{Backend, Origin},
    hub::Hub,
    network::Network,
    settings::{Settings, SettingsFile},
    talk::turns_microphone_off,
    types::{
        DownloadProgress, Fault, ModelState, PermissionKind, PermissionState, Permissions, Trouble,
    },
};
use tokio::{
    net::UnixStream,
    sync::{mpsc, watch},
};

/// Longer than anything here may take, apart from a result that waits to be put away.
const PATIENCE: Duration = Duration::from_secs(15);

/// The newest ref printed for an element with this name.
pub fn r(all: &str, name: &str) -> String {
    let wanted = format!(" \"{name}\"");
    let line = all
        .lines()
        .rev()
        .map(|l| l.trim_start_matches(['+', '~', ' ']))
        .find(|l| l.starts_with('r') && l.contains(&wanted));
    let line = line.unwrap_or_else(|| panic!("{name} is not on screen:\n{all}"));
    line.split(' ').next().unwrap().to_string()
}

/// Permissions, and what macOS is asked to do.
pub struct System {
    pub permissions: Mutex<Permissions>,
    pub allowed: Arc<Mutex<Vec<String>>>,
    /// What macOS was asked for.
    pub requested: Mutex<Vec<PermissionKind>>,
    /// The pages of System Settings that were opened.
    pub settings: Mutex<Vec<PermissionKind>>,
    /// Somebody watches a film.
    pub film: AtomicBool,
    /// Another app plays it aloud.
    pub sound: AtomicBool,
    /// How many wishes there are that the display stays on.
    awake: Arc<AtomicUsize>,
    /// The same for the Mac itself.
    up: Arc<AtomicUsize>,
}

struct Wish(Arc<AtomicUsize>);

impl Drop for Wish {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

impl System {
    fn new(microphone: PermissionState) -> Self {
        Self {
            permissions: Mutex::new(Permissions {
                microphone,
                screen: PermissionState::Granted,
                control: PermissionState::Granted,
                control_name: "System & App Protection Override".into(),
                per_app_control: true,
            }),
            allowed: Arc::default(),
            requested: Mutex::default(),
            settings: Mutex::default(),
            film: AtomicBool::new(false),
            sound: AtomicBool::new(false),
            awake: Arc::default(),
            up: Arc::default(),
        }
    }

    pub fn is_kept_awake(&self) -> bool {
        self.awake.load(SeqCst) > 0
    }
    pub fn is_kept_up(&self) -> bool {
        self.up.load(SeqCst) > 0
    }
}

impl agent::Mac for System {
    fn permissions(&self) -> Permissions {
        self.permissions.lock().unwrap().clone()
    }
    fn request(&self, kind: PermissionKind) -> Result<(), Fault> {
        self.requested.lock().unwrap().push(kind);
        Ok(())
    }
    fn allow_app(&self, bundle_id: &str) {
        self.allowed.lock().unwrap().push(bundle_id.into());
    }
    fn can_control(&self, bundle_id: &str) -> bool {
        self.allowed.lock().unwrap().iter().any(|a| a == bundle_id)
    }
    fn open_settings(&self, kind: PermissionKind) -> bool {
        self.settings.lock().unwrap().push(kind);
        true
    }
    fn icon(&self, _: &str) -> Option<String> {
        None
    }
    fn hardware(&self, _: &Path) -> Result<Hardware, HardwareError> {
        Ok(Hardware {
            chip: "Apple M5".into(),
            generation: Some(5),
            memory_bytes: 32 * GIB,
            gpu_budget_bytes: 24 * GIB,
            macos: (27, 3),
            free_disk_bytes: 500 * GIB,
        })
    }
    fn keeps_display_awake(&self) -> bool {
        self.film.load(SeqCst)
    }
    fn plays_aloud(&self) -> bool {
        self.sound.load(SeqCst)
    }
    fn stay_awake(&self) -> Option<Watch> {
        self.awake.fetch_add(1, SeqCst);
        Some(Box::new(Wish(self.awake.clone())))
    }
    fn stay_up(&self) -> Option<Watch> {
        self.up.fetch_add(1, SeqCst);
        Some(Box::new(Wish(self.up.clone())))
    }
}

/// Draws on the pretended Mac, and tells it like the real board: from a thread of its own.
pub struct Sheet {
    mac: Arc<FakeMac<Liveness>>,
    tell: std::sync::mpsc::Sender<bool>,
}

impl Sheet {
    fn new(mac: Arc<FakeMac<Liveness>>, drawn: Drawn) -> Self {
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || told.iter().for_each(drawn));
        Self { mac, tell }
    }
    pub fn marks(&self) -> usize {
        self.mac.mac().marks.len()
    }
}

impl Draw for Sheet {
    fn draw(&self, marks: Vec<Mark>) {
        let on = !marks.is_empty();
        self.mac.draw(marks);
        self.tell.send(on).unwrap();
    }
    fn tick(&self, id: u32) {
        self.mac.tick(id);
    }
    fn sights(&self) -> Vec<(u32, Sight)> {
        self.mac.sights()
    }
}

/// Counts engines, all of which answer from the same script.
#[derive(Default)]
pub struct Garage {
    refuse: AtomicBool,
    /// Every engine that was ever started.
    started: AtomicUsize,
    running: Arc<AtomicUsize>,
    most: Arc<AtomicUsize>,
    /// How long loading takes, beyond a moment.
    loading: Mutex<Duration>,
    server: Mutex<Option<PathBuf>>,
    /// Of the engine that runs now.
    status: Mutex<Option<watch::Sender<Status>>>,
}

impl Garage {
    /// What the supervisor of a real engine reports.
    pub fn report(&self, status: Status) {
        let engine = self.status.lock().unwrap();
        engine.as_ref().unwrap().send_replace(status);
    }
    pub fn refuse(&self, refuse: bool) {
        self.refuse.store(refuse, SeqCst);
    }
    pub fn load_for(&self, loading: Duration) {
        *self.loading.lock().unwrap() = loading;
    }
    pub fn started(&self) -> usize {
        self.started.load(SeqCst)
    }
    pub fn running(&self) -> usize {
        self.running.load(SeqCst)
    }
    pub fn most(&self) -> usize {
        self.most.load(SeqCst)
    }
}

impl Engines for Garage {
    fn start(&self, _: Order) -> BoxFuture<'static, Result<Arc<dyn Running>, EngineError>> {
        let refuse = self.refuse.load(SeqCst);
        let place = (!refuse).then(|| {
            self.started.fetch_add(1, SeqCst);
            Place::take(&self.running, &self.most)
        });
        let socket = self.server.lock().unwrap().clone().unwrap();
        let loading = *self.loading.lock().unwrap();
        let status = watch::channel(Status::Ready).0;
        *self.status.lock().unwrap() = Some(status.clone());
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(30) + loading).await;
            if place.is_none() {
                return Err(EngineError::AllFailed("it said no".into()));
            }
            let client = Client::new(
                EngineKind::Splash,
                socket,
                "key".into(),
                "model".into(),
                Timeouts::default(),
            );
            Ok(Arc::new(Car {
                client,
                status,
                place: Mutex::new(place),
            }) as Arc<dyn Running>)
        })
    }
}

/// The memory of one engine. A start that is given up leaves it, too, as the guard of a real engine sees to.
struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(running: &Arc<AtomicUsize>, most: &AtomicUsize) -> Self {
        most.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
        Self(running.clone())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

struct Car {
    client: Client,
    status: watch::Sender<Status>,
    place: Mutex<Option<Place>>,
}

impl Planner for Car {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        self.client.run(request, on_text)
    }
}

impl Running for Car {
    fn name(&self) -> String {
        "Splash".into()
    }
    fn status(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }
    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            // Real ones take a moment, too.
            wait(50).await;
            self.place.lock().unwrap().take();
        })
    }
}

/// Every address leads to the same small server.
struct ToFake(PathBuf);

impl Transport for ToFake {
    fn get(&self, uri: Uri, offset: u64) -> BoxFuture<'_, Result<Exchange, String>> {
        Box::pin(async move {
            let stream = UnixStream::connect(&self.0)
                .await
                .map_err(|e| e.to_string())?;
            let request = range_request(&uri, offset).map_err(|e| e.to_string())?;
            Exchange::start(TokioIo::new(stream), request)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

/// The published file: a real GGUF header and some noise.
fn tiny() -> Vec<u8> {
    let noise = (0..3_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8);
    b"GGUF".iter().copied().chain(noise).collect()
}

/// What makes Tip hear better, where he hears only English.
pub const EARS: &str = "parakeet-unified-en-0.6b";

fn catalogue(data: &[u8], with_ears: bool) -> Catalogue {
    let sha: String = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, data)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let profile = serde_json::json!({
        "name": "32 GB", "tier": 32, "conversation_tokens": 24_000,
        "splash": {"max_memory": "21G", "context_tokens": 32_768, "flags": {"steady": [], "fast": []}},
        "llama": {"context_tokens": 32_768, "cache_type": "q8_0", "micro_batch": 512, "prompt_cache_mib": 0}});
    let model = serde_json::json!({
        "id": "tiny", "name": "Tiny", "tier": 32, "recommended": true, "licence": "MIT", "coordinate_max": 1000,
        "engines": ["llama"], "resident_bytes": 1_000_000_000, "note": "", "files": [{
            "role": "weights", "repo": "a/b", "revision": "0123456789012345678901234567890123456789",
            "path": "tiny.gguf", "bytes": data.len(), "sha256": sha}]});
    let voice = serde_json::json!({
        "id": EARS, "name": "Ears", "licence": "MIT", "bundled": false, "resident_bytes": 1_000_000, "note": "",
        "file": {"role": "voice", "repo": "a/c", "revision": "0123456789012345678901234567890123456789",
            "path": "ears.gguf", "bytes": data.len(), "sha256": sha}});
    let voices = if with_ears { vec![voice] } else { vec![] };
    let list = serde_json::json!({"checked": "today", "profiles": [profile], "models": [model], "voice": voices});
    Catalogue::parse(&list.to_string()).unwrap()
}

/// Sends a file from the wanted offset, in small pieces when it should take a while.
fn serve(data: &[u8], seen: &Seen, slow: bool) -> Vec<Act> {
    let from = seen.offset();
    let mut headers = vec![("content-length", (data.len() - from).to_string())];
    let status = if from == 0 {
        "200 OK"
    } else {
        let range = format!("bytes {from}-{}/{}", data.len() - 1, data.len());
        headers.push(("content-range", range));
        "206 Partial Content"
    };
    let mut acts = vec![Act::Send(response(status, &headers, b""))];
    for piece in data[from..].chunks(if slow { 1 << 20 } else { data.len() }) {
        acts.push(Act::Send(piece.to_vec()));
        if slow {
            acts.push(Act::Sleep(Duration::from_millis(900)));
        }
    }
    acts
}

/// What most tests have no need to know about.
#[derive(Clone, Copy)]
struct Start {
    /// Each step is shown for so long before it happens.
    shown: Duration,
    /// Nobody has needed Tip for so long when he gives his memory back.
    patience: Duration,
    /// What macOS says about the microphone.
    microphone: PermissionState,
}

const USUAL: Start = Start {
    shown: Duration::ZERO,
    patience: Duration::from_secs(600),
    microphone: PermissionState::Granted,
};

/// Where the voice session reports to, so that a test can send a word that was already on its way.
type Heard = Arc<Mutex<Option<voice::EventSink>>>;

pub struct Stage {
    pub mac: Arc<FakeMac<Liveness>>,
    pub live: Arc<Liveness>,
    pub person: Shared,
    pub system: Arc<System>,
    pub engines: Arc<Garage>,
    pub loudspeaker: Loudspeaker,
    pub sheet: Arc<Sheet>,
    script: Script,
    agent: Arc<Agent>,
    events: mpsc::UnboundedReceiver<UiEvent>,
    downloads: mpsc::UnboundedReceiver<DownloadProgress>,
    permissions: mpsc::UnboundedReceiver<Permissions>,
    phase: Arc<Mutex<Phase>>,
    slow: Arc<AtomicBool>,
    voice: Heard,
    /// What macOS says about the internet.
    pub network: watch::Sender<Network>,
    /// How long the voice session takes to say that it has ended.
    pub late_end: Arc<Mutex<Duration>>,
    /// As the shell keeps them.
    settings: Mutex<SettingsFile>,
    hub_server: Fake,
    _model_server: Fake,
    dir: Arc<TempDir>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        let agent = self.agent.clone();
        // Its own thread, because this one belongs to the test's runtime.
        let _ = std::thread::spawn(move || agent.shutdown(Duration::from_secs(2))).join();
    }
}

impl Stage {
    /// With a model of the person's own, which is chosen already.
    pub fn new(setup: impl FnOnce(&mut Mac), settings: Settings) -> Self {
        Self::with_routines(&serde_json::json!([]), setup, settings)
    }

    /// Each step is shown for so long before it happens. Everywhere else in these tests it happens at once.
    pub fn slowly(shown: Duration, setup: impl FnOnce(&mut Mac), settings: Settings) -> Self {
        let start = Start { shown, ..USUAL };
        Self::prepared(&serde_json::json!([]), setup, settings, start)
    }

    /// macOS says this about the microphone.
    pub fn with_access(
        microphone: PermissionState,
        setup: impl FnOnce(&mut Mac),
        settings: Settings,
    ) -> Self {
        let start = Start {
            microphone,
            ..USUAL
        };
        Self::prepared(&serde_json::json!([]), setup, settings, start)
    }

    /// Tip gives his memory back after so long.
    pub fn resting_after(
        patience: Duration,
        routines: &serde_json::Value,
        setup: impl FnOnce(&mut Mac),
        settings: Settings,
    ) -> Self {
        let start = Start { patience, ..USUAL };
        Self::prepared(routines, setup, settings, start)
    }

    /// These were taught before.
    pub fn with_routines(
        routines: &serde_json::Value,
        setup: impl FnOnce(&mut Mac),
        settings: Settings,
    ) -> Self {
        Self::prepared(routines, setup, settings, USUAL)
    }

    fn prepared(
        routines: &serde_json::Value,
        setup: impl FnOnce(&mut Mac),
        settings: Settings,
        start: Start,
    ) -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let file = own_model(dir.path(), "mine");
        let paths = engine::ModelPaths::local(&file, None, None, 1000).unwrap();
        let notes = serde_json::json!({"active": paths.id, "local": [{"name": "mine", "bytes": 1, "paths": paths}]});
        fs::create_dir_all(data(dir.path())).unwrap();
        fs::write(data(dir.path()).join("agent.json"), notes.to_string()).unwrap();
        let routines = serde_json::json!({ "routines": routines }).to_string();
        fs::write(data(dir.path()).join("routines.json"), routines).unwrap();
        Self::open(dir, setup, settings, start, false)
    }

    pub fn without_model(setup: impl FnOnce(&mut Mac), settings: Settings) -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        Self::open(dir, setup, settings, USUAL, false)
    }

    /// The same with something to fetch that makes Tip hear better.
    pub fn with_better_ears(setup: impl FnOnce(&mut Mac), settings: Settings) -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        Self::open(dir, setup, settings, USUAL, true)
    }

    fn open(
        dir: Arc<TempDir>,
        setup: impl FnOnce(&mut Mac),
        settings: Settings,
        start: Start,
        with_ears: bool,
    ) -> Self {
        let live = Arc::new(Liveness::new());
        let mac = Arc::new(FakeMac::new(setup, live.clone()));
        let person = Shared::new(Mutex::new(Person {
            thinking: Some(Duration::from_millis(50)),
            ..Person::default()
        }));
        let (script, file, slow) = (Script::default(), tiny(), Arc::new(AtomicBool::new(false)));
        let folder = |name: &str| {
            let folder = dir.path().join(name);
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            folder
        };
        let model_server = crate::rig::start_engine(&folder("m"), &script);
        let catalogue = catalogue(&file, with_ears);
        let is_slow = slow.clone();
        let hub_server = Fake::start(&folder("h"), move |_, seen| {
            serve(&file, seen, is_slow.load(SeqCst))
        });
        let engines = Arc::new(Garage::default());
        *engines.server.lock().unwrap() = Some(model_server.socket.clone());
        let system = Arc::new(System::new(start.microphone));
        let loudspeaker = Loudspeaker::new(person.clone());
        let mut harness = harness::Config {
            pace: Pace {
                settle: Duration::from_millis(30),
                poll: Duration::from_millis(5),
                engine_poll: Duration::from_millis(30),
                ..Pace::default()
            },
            ..harness::Config::default()
        };
        harness.limits.turns = 10_000;
        let (speaker, socket) = (person.clone(), hub_server.socket.clone());
        let heard = Heard::default();
        let ears = heard.clone();
        let sheet = Arc::new(std::sync::OnceLock::<Arc<Sheet>>::new());
        let (desk, screen) = (sheet.clone(), mac.clone());
        let late_end = Arc::<Mutex<Duration>>::default();
        let late = late_end.clone();
        let (network, connection) = watch::channel(Network::default());
        let agent = Arc::new(Agent::with(Parts {
            live: live.clone(),
            perceive: mac.clone(),
            execute: mac.clone(),
            draw: Box::new(move |drawn| {
                desk.get_or_init(|| Arc::new(Sheet::new(screen, drawn)))
                    .clone()
            }),
            carry: Box::new(|_| {}),
            shown: start.shown,
            patience: start.patience,
            mac: system.clone(),
            voice: Box::new(move |events, hearing| {
                *ears.lock().unwrap() = Some(events);
                let (ears, late) = (ears.clone(), late.clone());
                let pass_on = move |e| {
                    if matches!(e, VoiceEvent::Ended { .. }) {
                        std::thread::sleep(*late.lock().unwrap());
                    }
                    ears.lock().unwrap().as_ref().unwrap()(e)
                };
                voice_of(&speaker, hearing, Box::new(pass_on))
            }),
            hears_only_english: || true,
            network: connection,
            engines: engines.clone(),
            catalogue,
            downloader: Box::new(move |root| {
                Ok(Downloader::with(
                    root,
                    Box::new(ToFake(socket.clone())),
                    Box::new(|_| Ok(u64::MAX)),
                    Box::new(|_| Ok(u64::MAX)),
                    Options::default(),
                ))
            }),
            sounds: Arc::new(loudspeaker.speaker()),
            harness,
        }));
        let hub = Arc::new(Hub::default());
        let phase = Arc::new(Mutex::new(Phase::Resting));
        let (tell, events) = mpsc::unbounded_channel();
        let now = phase.clone();
        hub.on_event(
            "test",
            1,
            Box::new(move |e: &UiEvent| {
                if let UiEvent::Phase { phase, .. } = e {
                    *now.lock().unwrap() = *phase;
                }
                tell.send(e.clone()).is_ok()
            }),
        );
        let (tell, downloads) = mpsc::unbounded_channel();
        hub.on_download("test", 2, Box::new(move |d| tell.send(d.clone()).is_ok()));
        let (tell, permissions) = mpsc::unbounded_channel();
        hub.on_permissions("test", 3, Box::new(move |p| tell.send(p.clone()).is_ok()));
        let mut file = SettingsFile::open(&kept(dir.path()));
        file.replace(settings.clone()).unwrap();
        agent.start(hub, settings, &data(dir.path())).unwrap();
        Self {
            mac,
            live,
            person,
            system,
            engines,
            loudspeaker,
            sheet: sheet.get().unwrap().clone(),
            script,
            agent,
            events,
            downloads,
            permissions,
            phase,
            slow,
            voice: heard,
            network,
            late_end,
            settings: Mutex::new(file),
            hub_server,
            _model_server: model_server,
            dir,
        }
    }

    /// The app quits and is opened again, with the same files and windows.
    pub async fn restart(&self) -> Self {
        self.with(|b| b.shutdown(Duration::from_secs(2))).await;
        Self::open(
            self.dir.clone(),
            |m| {
                crate::rig::mac::note(m);
            },
            SettingsFile::open(&kept(self.dir.path())).get().clone(),
            USUAL,
            false,
        )
    }

    // What the person does.

    /// Like the shell, which first turns the microphone on or off if that is what it means.
    pub fn send(&self, command: UiCommand) {
        if let Some(off) = turns_microphone_off(&command) {
            self.turn_microphone(off);
        }
        self.agent.send(command, Origin::Page).unwrap();
    }
    fn turn_microphone(&self, off: bool) {
        let mut settings = self.settings.lock().unwrap();
        settings.turn_microphone(off).unwrap();
        self.agent.settings_changed(settings.get().clone());
    }
    /// Many of these people type their first request to save time, and speak later as if they had not.
    pub fn speaks_from_now_on(&self) {
        self.turn_microphone(false);
    }
    /// The talk key.
    pub fn press(&self) {
        self.agent
            .send(UiCommand::StartListening, Origin::Shortcut)
            .unwrap();
    }
    /// It has been down for a while.
    pub fn hold(&self) {
        self.agent.hold();
    }
    pub fn let_go(&self) {
        self.agent
            .send(UiCommand::StopListening, Origin::Shortcut)
            .unwrap();
    }

    /// What the voice session had already begun to report.
    pub fn hear(&self, event: contract::voice::VoiceEvent) {
        self.voice.lock().unwrap().as_ref().unwrap()(event);
    }

    /// Calls that may block, on a thread where they may.
    pub async fn with<T: Send + 'static>(
        &self,
        act: impl FnOnce(&Agent) -> T + Send + 'static,
    ) -> T {
        let agent = self.agent.clone();
        tokio::task::spawn_blocking(move || act(&agent))
            .await
            .unwrap()
    }
    /// What happens in the field.
    pub fn field(&self, has_keyboard: bool, has_words: bool) {
        self.send(UiCommand::Field {
            has_keyboard,
            has_words,
        });
    }
    pub async fn settings(&self, settings: Settings) {
        let kept = self.settings.lock().unwrap().replace(settings.clone());
        kept.unwrap();
        self.with(move |b| b.settings_changed(settings)).await;
    }

    // What the model answers.

    pub fn turn(&self, f: impl Fn(&str) -> String + Send + 'static) {
        self.script.turn(f);
    }
    pub fn always(&self, f: impl Fn(&str) -> String + Send + 'static) {
        *self.script.always.lock().unwrap() = Some(Box::new(f));
    }
    pub fn journal(&self) -> String {
        self.agent.journal()
    }
    pub fn asked(&self) -> usize {
        self.script.asked.lock().unwrap().len()
    }

    /// How often Tip has read what every request begins with before anybody asked.
    pub fn read_ahead(&self) -> usize {
        self.script.read_ahead.load(SeqCst)
    }

    // What can be seen.

    pub fn phase(&self) -> Phase {
        *self.phase.lock().unwrap()
    }
    /// What came out of the loudspeaker so far.
    pub fn heard(&self) -> Vec<Cue> {
        let heard = self.loudspeaker.heard.lock().unwrap();
        heard.iter().map(|h| h.cue).collect()
    }

    /// Everything up to and including the first event that matches.
    pub async fn until(&mut self, what: &str, stop: impl Fn(&UiEvent) -> bool) -> Vec<UiEvent> {
        let mut seen = Vec::new();
        let deadline = tokio::time::Instant::now() + PATIENCE;
        loop {
            match tokio::time::timeout_at(deadline, self.events.recv()).await {
                Ok(Some(event)) => {
                    let last = stop(&event);
                    seen.push(event);
                    if last {
                        return seen;
                    }
                }
                _ => panic!(
                    "never happened: {what}\n{seen:#?}\n{}",
                    self.agent.journal()
                ),
            }
        }
    }
    pub async fn download(&mut self, id: &str, state: ModelState) {
        loop {
            match tokio::time::timeout(PATIENCE, self.downloads.recv()).await {
                Ok(Some(d)) if d.id == id && d.state == state => return,
                Ok(Some(d)) => assert_ne!(d.state, ModelState::Failed, "{d:?}"),
                _ => panic!("the download was never {state:?}"),
            }
        }
    }
    /// How often the pages hear of a download in this time.
    pub async fn news_of_downloads(&mut self, ms: u64) -> usize {
        while self.downloads.try_recv().is_ok() {}
        wait(ms).await;
        std::iter::from_fn(|| self.downloads.try_recv().ok()).count()
    }
    /// It rests, and says that the connection is why.
    pub async fn waits_for_better(&mut self, id: &str) {
        loop {
            match tokio::time::timeout(PATIENCE, self.downloads.recv()).await {
                Ok(Some(d)) if d.id == id && d.trouble == Some(Trouble::Costly) => {
                    return assert_eq!(d.state, ModelState::Paused);
                }
                Ok(Some(_)) => {}
                _ => panic!("it was fetched all the same"),
            }
        }
    }
    pub async fn failed_download(&mut self, id: &str) {
        loop {
            match tokio::time::timeout(PATIENCE, self.downloads.recv()).await {
                Ok(Some(d)) if d.id == id && d.state == ModelState::Failed => return,
                Ok(Some(d)) => assert_ne!(d.state, ModelState::Ready, "{d:?}"),
                _ => panic!("the failure was never reported"),
            }
        }
    }
    pub async fn permission(&mut self, test: impl Fn(&Permissions) -> bool) {
        loop {
            let next = tokio::time::timeout(PATIENCE, self.permissions.recv()).await;
            if test(&next.expect("a change of permissions").unwrap()) {
                return;
            }
        }
    }
    pub async fn when(&self, what: &str, test: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !test(self) {
            assert!(
                Instant::now() < deadline,
                "never happened: {what}\n{}",
                self.agent.journal()
            );
            wait(5).await;
        }
    }
    pub async fn recording(&self, wanted: bool) {
        self.when(
            if wanted {
                "an open microphone"
            } else {
                "a closed microphone"
            },
            |s| s.person.lock().unwrap().recording == wanted,
        )
        .await;
    }
    /// How many inputs land in this time. Leaves a moment for what was already under way.
    pub async fn landed(&self, ms: u64) -> usize {
        wait(60).await;
        let before = self.mac.inputs();
        wait(ms).await;
        self.mac.inputs() - before
    }

    // Files.

    pub fn hub_is_slow(&self, slow: bool) {
        self.slow.store(slow, SeqCst);
    }
    /// Requests that reached the server for model files.
    pub fn downloads(&self) -> usize {
        self.hub_server.requests().len()
    }
    pub fn own_model(&self, name: &str) -> PathBuf {
        own_model(self.dir.path(), name)
    }
    /// The published model, as another program left it.
    pub fn copy_of_tiny(&self) -> PathBuf {
        let folder = self.dir.path().join("another program");
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("tiny.gguf");
        fs::write(&file, tiny()).unwrap();
        file
    }
    /// Writes the downloaded model again, as a backup that is played back does, and wrongly if wanted.
    pub fn rewrite_tiny(&self, damage: bool) {
        let files = files_below(&data(self.dir.path()).join("models"));
        let file = files.iter().find(|f| f.ends_with("tiny.gguf")).unwrap();
        let mut bytes = fs::read(file).unwrap();
        bytes[1_000] ^= u8::from(damage);
        fs::write(file, bytes).unwrap();
    }
    /// As an app that cleans up the disk does.
    pub fn delete_models(&self) {
        fs::remove_dir_all(data(self.dir.path()).join("models")).unwrap();
    }
    pub fn files_of_models(&self) -> usize {
        files_below(&data(self.dir.path()).join("models")).len()
    }
    pub fn files_left(&self) -> Vec<String> {
        files_below(&data(self.dir.path()))
    }
}

/// Where the shell of this pretended app keeps its settings.
fn kept(dir: &Path) -> PathBuf {
    dir.join("kept")
}

fn data(dir: &Path) -> PathBuf {
    dir.join("data")
}

fn own_model(dir: &Path, name: &str) -> PathBuf {
    let folder = dir.join("own").join(name);
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.gguf"));
    fs::write(&file, b"GGUF\x03\0\0\0").unwrap();
    file
}

fn files_below(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            found.extend(files_below(&entry.path()));
        } else {
            found.push(entry.path().display().to_string());
        }
    }
    found
}
