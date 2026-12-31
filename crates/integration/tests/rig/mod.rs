//! Everything real except the edges: a scripted Mac, an engine that is a small HTTP server, and a microphone and a
//! recogniser that do as they are told.
#![allow(dead_code)] // Each test file uses a different part.

#[path = "../../../engine/tests/common/mod.rs"]
pub mod server;
// The harness's own scripted Mac.
#[path = "../../../harness/tests/common/mod.rs"]
pub mod mac;

use contract::{
    NoDraw,
    keep::Drawer,
    ui::{Phase, UiCommand, UiEvent},
};
use control::Liveness;
use engine::{Client, EngineKind, client::Timeouts};
use harness::{Config, Handle, Pace, World};
use mac::{FakeMac, Mac};
use server::{Act, Fake, Seen, USAGE, chunk, delta, finish, stream_head};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc::UnboundedReceiver;
use voice::{
    AudioInput, EnergyVad, EventSink, Hearing, InputFormat, Leave, Mode, Parts, Recognizer,
    SessionConfig, Speaker, TextTurn, Transcript, Update, Utterance, VoiceError, VoiceSession,
};

/// What the person says and how the recogniser behaves.
#[derive(Default)]
pub struct Person {
    pub speaking: bool,
    /// Recognised as soon as there is some speech in the current turn.
    pub words: &'static str,
    /// Time the recogniser takes for the final text. `None` means that it never comes.
    pub thinking: Option<Duration>,
    /// Why no microphone opens.
    pub fault: Option<VoiceError>,
    /// The microphone is open.
    pub recording: bool,
    /// How often it was opened, by anything.
    pub opened: usize,
    /// What understands speech is in memory.
    pub is_loaded: bool,
    /// The names the recogniser was last told to expect.
    pub names: Vec<String>,
    /// What the app said out loud.
    pub told: Vec<String>,
    /// What the app says goes on until it is silenced. Otherwise it is over at once.
    pub listens_on: bool,
    /// It is saying something.
    pub is_told: bool,
    /// They have just put on headphones, or taken them off.
    pub changes_microphone: bool,
}

pub type Shared = Arc<Mutex<Person>>;

const RATE: u32 = voice::RATE;

struct Microphone {
    person: Shared,
    opened: Option<Instant>,
    sent: usize,
}

impl AudioInput for Microphone {
    fn open(&mut self, _: Leave) -> Result<InputFormat, VoiceError> {
        let mut person = self.person.lock().unwrap();
        if let Some(fault) = person.fault.clone() {
            return Err(fault);
        }
        person.recording = true;
        person.opened += 1;
        (self.opened, self.sent) = (Some(Instant::now()), 0);
        Ok(InputFormat {
            rate: RATE,
            channels: 1,
        })
    }
    /// As much audio as time has passed.
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let Some(opened) = self.opened else {
            return Ok(());
        };
        let due = (opened.elapsed().as_secs_f64() * f64::from(RATE)) as usize;
        let speaking = self.person.lock().unwrap().speaking;
        out.extend((self.sent..due).map(|i| {
            let t = i as f32 / RATE as f32 * std::f32::consts::TAU;
            if speaking {
                0.1 * (t * 180.0).sin() + 0.06 * (t * 540.0).sin() + 0.03 * (t * 1_900.0).sin()
            } else {
                0.0002
            }
        }));
        self.sent = due;
        Ok(())
    }
    fn moved(&mut self) -> bool {
        std::mem::take(&mut self.person.lock().unwrap().changes_microphone)
    }
    fn close(&mut self) -> Result<(), VoiceError> {
        self.person.lock().unwrap().recording = false;
        self.opened = None;
        Ok(())
    }
    fn is_open(&self) -> bool {
        self.opened.is_some()
    }
}

struct Ear(Shared);

impl Recognizer for Ear {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        self.0.lock().unwrap().is_loaded = true;
        Ok(())
    }
    fn let_go(&mut self) {
        self.0.lock().unwrap().is_loaded = false;
    }
    fn begin(&mut self, names: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        let mut person = self.0.lock().unwrap();
        // It loads itself when it is needed.
        (person.names, person.is_loaded) = (names.to_vec(), true);
        Ok(Box::new(Heard {
            person: self.0.clone(),
            voiced: 0,
            shown: "",
            finished: None,
        }))
    }
}

struct Heard {
    person: Shared,
    voiced: usize,
    shown: &'static str,
    finished: Option<Instant>,
}

impl Utterance for Heard {
    fn feed(&mut self, samples: &[f32]) {
        self.voiced += samples.iter().filter(|s| s.abs() > 0.01).count();
    }
    fn finish(&mut self) {
        self.finished = Some(Instant::now());
    }
    fn poll(&mut self) -> Option<Update> {
        let person = self.person.lock().unwrap();
        let heard = if self.voiced > RATE as usize / 10 {
            person.words
        } else {
            ""
        };
        if let (Some(at), Some(thinking)) = (self.finished, person.thinking)
            && at.elapsed() >= thinking
        {
            // The final pass adds capitals and a full stop, as the real one does.
            let mut text = heard.to_owned();
            if let Some(first) = text.get_mut(..1) {
                first.make_ascii_uppercase();
                text.push('.');
            }
            return Some(Update::Done(text));
        }
        (heard != self.shown).then(|| {
            self.shown = heard;
            Update::Heard(Transcript {
                committed: String::new(),
                tentative: heard.into(),
            })
        })
    }
}

/// Makes no sound, and keeps what it was asked to say.
struct Mute(Shared);

impl Speaker for Mute {
    fn warm_up(&mut self) {}
    fn say(&mut self, text: &str) -> Result<(), VoiceError> {
        let mut person = self.0.lock().unwrap();
        person.told.push(text.into());
        person.is_told = person.listens_on;
        Ok(())
    }
    fn fade_out(&mut self, _: Duration) {
        self.0.lock().unwrap().is_told = false;
    }
    fn talking(&self) -> bool {
        self.0.lock().unwrap().is_told
    }
    fn pump(&mut self, _: Instant) -> Result<(), VoiceError> {
        Ok(())
    }
    fn played(&mut self, _: &mut Vec<f32>) {}
}

type Answer = Box<dyn Fn(&str) -> String + Send>;

/// What the model answers. Each entry gets the text of the whole conversation.
#[derive(Clone, Default)]
pub struct Script {
    pub turns: Arc<Mutex<VecDeque<Answer>>>,
    pub always: Arc<Mutex<Option<Answer>>>,
    /// Requests that wanted an answer, as opposed to those that only warm the cache.
    pub asked: Arc<Mutex<Vec<String>>>,
    /// Those that only warm the cache.
    pub read_ahead: Arc<AtomicUsize>,
}

impl Script {
    pub fn turn(&self, f: impl Fn(&str) -> String + Send + 'static) {
        self.turns.lock().unwrap().push_back(Box::new(f));
    }

    fn respond(&self, seen: &Seen) -> Vec<Act> {
        let body: serde_json::Value = serde_json::from_slice(&seen.body).unwrap();
        let messages = body["messages"].as_array().unwrap();
        // As Splash does it.
        if !messages.iter().any(|m| m["role"] == "user") {
            let why = r#"{"error":{"message":"messages must include a user message"}}"#;
            let head = "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json";
            let answer = format!("{head}\r\ncontent-length: {}\r\n\r\n{why}", why.len());
            return vec![Act::Send(answer.into_bytes())];
        }
        // With a picture beside it, the text is one of several parts.
        let parts = |m: &serde_json::Value| -> Vec<String> {
            let all = m["content"].as_array().into_iter().flatten();
            let all = all.filter_map(|p| p["text"].as_str());
            m["content"]
                .as_str()
                .into_iter()
                .chain(all)
                .map(str::to_string)
                .collect()
        };
        let text: Vec<String> = messages[1..].iter().flat_map(parts).collect();
        let answer = if body["max_tokens"] == 1 {
            self.read_ahead.fetch_add(1, SeqCst);
            String::new()
        } else {
            let all = text.join("\n");
            self.asked.lock().unwrap().push(all.clone());
            let next = self.turns.lock().unwrap().pop_front();
            let always = self.always.lock().unwrap();
            match next.as_ref().or(always.as_ref()) {
                Some(answer) => answer(&all),
                None => return vec![Act::Hang],
            }
        };
        let events = format!("{}{}{USAGE}", delta(&answer), finish("stop"));
        vec![Act::Send(
            [
                stream_head(),
                chunk(events.as_bytes()),
                b"0\r\n\r\n".to_vec(),
            ]
            .concat(),
        )]
    }
}

pub struct Rig {
    pub mac: Arc<FakeMac<Liveness>>,
    pub live: Arc<Liveness>,
    pub handle: Handle,
    pub events: UnboundedReceiver<UiEvent>,
    pub person: Shared,
    pub script: Script,
    pub engine: Option<Fake>,
    voice: VoiceSession,
    dir: tempfile::TempDir,
}

pub fn start_engine(dir: &Path, script: &Script) -> Fake {
    let script = script.clone();
    Fake::start(dir, move |_, seen| script.respond(seen))
}

/// The real session on this person's microphone and ears.
pub fn voice_of(
    person: &Shared,
    hearing: Hearing,
    events: EventSink,
) -> Result<VoiceSession, VoiceError> {
    let parts = Parts {
        input: Box::new(Microphone {
            person: person.clone(),
            opened: None,
            sent: 0,
        }),
        recognizer: Box::new(Ear(person.clone())),
        speaker: Box::new(Mute(person.clone())),
        activity: Box::new(EnergyVad::new()),
        turn: Box::new(TextTurn),
    };
    VoiceSession::spawn(parts, hearing, SessionConfig::default(), events)
}

/// Says this for half a second.
pub async fn speak(person: &Shared, words: &'static str) {
    {
        let mut person = person.lock().unwrap();
        (person.words, person.speaking) = (words, true);
    }
    wait(500).await;
    person.lock().unwrap().speaking = false;
}

/// Waiting times are the shipping ones, except where a test would only wait for the fake Mac.
pub fn rig(setup: impl FnOnce(&mut Mac)) -> Rig {
    let live = Arc::new(Liveness::new());
    let mac = Arc::new(FakeMac::new(setup, live.clone()));
    let dir = tempfile::tempdir().unwrap();
    let script = Script::default();
    let engine = start_engine(dir.path(), &script);
    let planner = Client::new(
        EngineKind::Splash,
        engine.socket.clone(),
        "key".into(),
        "model".into(),
        Timeouts::default(),
    );
    let mut config = Config {
        pace: Pace {
            settle: Duration::from_millis(30),
            poll: Duration::from_millis(5),
            engine_poll: Duration::from_millis(50),
            ..Pace::default()
        },
        ..Config::default()
    };
    config.limits.turns = 10_000;
    let world = World {
        perceive: mac.clone(),
        execute: mac.clone(),
        guard: live.clone(),
        planner: Arc::new(planner),
        draw: Arc::new(NoDraw),
        shelf: Arc::<Drawer>::default(),
    };
    let (handle, events) = harness::spawn(world, config);
    let person = Shared::new(Mutex::new(Person {
        thinking: Some(Duration::from_millis(50)),
        ..Person::default()
    }));
    let listener = handle.clone();
    let hearing = Hearing::new(true);
    let voice = voice_of(
        &person,
        hearing,
        Box::new(move |event| listener.voice(event)),
    )
    .unwrap();
    Rig {
        mac,
        live,
        handle,
        events,
        person,
        script,
        engine: Some(engine),
        voice,
        dir,
    }
}

impl Rig {
    /// What the app does when the talk key goes down.
    pub fn press(&self) {
        self.handle.command(UiCommand::StartListening);
        self.voice.start(Mode::PushToTalk).unwrap();
    }
    pub fn let_go(&self) {
        self.handle.command(UiCommand::StopListening);
        self.voice.finish().unwrap();
    }
    pub fn hands_free(&self) {
        self.handle.command(UiCommand::StartListening);
        self.voice.start(Mode::HandsFree).unwrap();
    }

    pub async fn speak(&self, words: &'static str) {
        speak(&self.person, words).await;
    }

    pub fn restart_engine(&mut self) {
        self.engine = Some(start_engine(self.dir.path(), &self.script));
    }
    pub fn kill_engine(&mut self) {
        let socket = self.engine.take().unwrap().socket.clone();
        std::fs::remove_file(socket).unwrap();
    }

    pub fn asked(&self) -> usize {
        self.script.asked.lock().unwrap().len()
    }

    pub async fn until<T>(&mut self, what: &str, mut pick: impl FnMut(&UiEvent) -> Option<T>) -> T {
        let mut seen = Vec::new();
        loop {
            match tokio::time::timeout(Duration::from_secs(15), self.events.recv()).await {
                Ok(Some(event)) => {
                    if let Some(t) = pick(&event) {
                        return t;
                    }
                    seen.push(event);
                }
                _ => panic!(
                    "never happened: {what}\n{seen:#?}\n{}",
                    self.handle.export_journal()
                ),
            }
        }
    }
    pub async fn phase(&mut self, wanted: Phase) {
        self.until("a phase", |e| {
            matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted).then_some(())
        })
        .await;
    }
    pub async fn when(&self, what: &str, test: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !test(self) {
            assert!(
                Instant::now() < deadline,
                "never happened: {what}\n{}",
                self.handle.export_journal()
            );
            wait(5).await;
        }
    }
    /// How many inputs land in this time. Leaves a moment for what was already under way.
    pub async fn landed(&self, ms: u64) -> usize {
        wait(60).await;
        let before = self.mac.inputs();
        wait(ms).await;
        self.mac.inputs() - before
    }
}

pub async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}
