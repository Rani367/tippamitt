//! A pretended room: a film, the news, two people or a singer, and somebody half a metre from the microphone who talks to
//! Tip. Spoken into files by the `say` command, and mixed here. Nothing plays a sound or opens a microphone.

use std::{
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use voice::{
    AppleRecognizer, AudioInput, EnergyVad, EventSink, Hearing, InputFormat, Leave, Mode, Pair,
    ParakeetRecognizer, Parts, RATE, Recognizer, SessionConfig, SileroVad, Speaker, SpeechModels,
    TextTurn, TurnModel, Utterance, VoiceActivity, VoiceError, VoiceSession,
};

/// Lines of a voice, a stroke and what it says.
const FILM: &str = include_str!("film.txt");
const NEWS: &str = include_str!("news.txt");
const CHAT: &str = include_str!("chat.txt");
const SONG: &str = include_str!("song.txt");

/// The person, half a metre away: a usual loudness of speech at the microphone of a Mac.
const PERSON: f32 = 0.05;
/// A quiet living room.
const ROOM_NOISE: f32 = 0.0004;

/// Deterministic noise in -1..=1.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

pub fn seconds(samples: usize) -> f32 {
    samples as f32 / RATE as f32
}

fn at(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

/// Speaks `text` with this voice, or with the one of the Mac if it does not have it.
pub fn spoken(voice: &str, text: &str) -> Vec<f32> {
    static SPOKEN: AtomicUsize = AtomicUsize::new(0);
    let id = SPOKEN.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("room-{}-{id}.wav", std::process::id()));
    let mut chosen = [vec!["-v", voice], vec![]].into_iter().cycle().take(4);
    let is_said = chosen.any(|voice| {
        let mut say = Command::new("say");
        say.args(voice)
            .args(["--file-format=WAVE", "-o"])
            .arg(&path)
            .args([&format!("--data-format=LEI16@{RATE}"), text]);
        patiently(&mut say)
    });
    assert!(is_said, "the say command fails");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
    let (samples, _) = bytes[data..].as_chunks();
    let samples = samples.iter().map(|b| i16::from_le_bytes(*b));
    samples.map(|s| f32::from(s) / 32_768.0).collect()
}

/// Now and then the command hangs for ever, so it gets a while and another chance.
fn patiently(command: &mut Command) -> bool {
    let mut child = command.stderr(std::process::Stdio::null()).spawn().unwrap();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        if let Some(status) = child.try_wait().unwrap() {
            return status.success();
        }
        thread::sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// All of these at the same time, on a few threads.
fn all_spoken(lines: &[(&str, &str)]) -> Vec<Vec<f32>> {
    const THREADS: usize = 6;
    let each = lines.len().div_ceil(THREADS).max(1);
    thread::scope(|s| {
        let parts: Vec<_> = lines
            .chunks(each)
            .map(|part| s.spawn(|| part.iter().map(|(v, t)| spoken(v, t)).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    })
}

/// How loud it is while somebody speaks, without the pauses.
fn loudness(sound: &[f32]) -> f32 {
    let mut powers: Vec<f32> = sound
        .chunks(320)
        .map(|b| b.iter().map(|s| s * s).sum::<f32>() / b.len() as f32)
        .collect();
    powers.sort_by(f32::total_cmp);
    let loud = &powers[powers.len() / 2..];
    (loud.iter().sum::<f32>() / loud.len() as f32).sqrt()
}

fn set_to(sound: &mut [f32], loud: f32) {
    let gain = loud / loudness(sound).max(1e-6);
    sound.iter_mut().for_each(|s| *s *= gain);
}

/// What comes back from the walls, for 0.35 s. `share` of it compared with the direct sound.
fn in_a_room(dry: &[f32], share: f32, seed: u32) -> Vec<f32> {
    let mut noise = Noise(seed);
    let walls: Vec<(usize, f32)> = (0..60)
        .map(|_| {
            let after = 0.006 + 0.34 * noise.next().abs().powf(1.5);
            (at(after), noise.next() * (-after * 12.0).exp())
        })
        .collect();
    let power: f32 = walls.iter().map(|(_, g)| g * g).sum();
    let gain = share / power.sqrt();
    let mut wet = dry.to_vec();
    for (after, g) in walls {
        for (out, dry) in wet[after.min(dry.len())..].iter_mut().zip(dry) {
            *out += gain * g * dry;
        }
    }
    wet
}

/// The small loudspeakers of a Mac or a television leave out the bass.
fn through_a_loudspeaker(sound: &mut [f32]) {
    const POLE: f32 = 0.92;
    let (mut last, mut out) = (0.0, 0.0);
    for s in sound {
        out = POLE * (out + *s - last);
        last = std::mem::replace(s, out);
    }
}

/// Chords that change every two seconds, with a beat.
fn music(length: usize, loud: f32) -> Vec<f32> {
    const CHORDS: [[f32; 4]; 4] = [
        [220.0, 261.6, 329.6, 440.0],
        [174.6, 220.0, 261.6, 349.2],
        [196.0, 246.9, 293.7, 392.0],
        [164.8, 207.7, 246.9, 329.6],
    ];
    let mut noise = Noise(11);
    let mut sound: Vec<f32> = (0..length)
        .map(|i| {
            let t = seconds(i);
            let chord = CHORDS[(t / 2.0) as usize % 4];
            let tones = chord
                .iter()
                .flat_map(|f| [(*f, 1.0), (f * 2.0, 0.4), (f * 3.0, 0.2)]);
            let tones: f32 = tones
                .map(|(f, g)| g * (std::f32::consts::TAU * f * t).sin())
                .sum();
            let beat = (-(t % 0.5) * 30.0).exp();
            tones * 0.1 * (1.0 - 0.3 * (t % 2.0) / 2.0) + beat * noise.next() * 0.3
        })
        .collect();
    set_to(&mut sound, loud);
    sound
}

/// What somebody else than the person is making of the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Around {
    Quiet,
    /// Dialogue over music.
    Film,
    News,
    Song,
    /// Two people at the table.
    Chat,
    /// Six voices at once.
    Crowd,
}

/// Everything they say, line by line. Takes a while, and can be used at several levels.
pub fn lines_of(what: Around, most: usize) -> Vec<Vec<f32>> {
    let lines = match what {
        Around::Quiet => "",
        Around::Film | Around::Crowd => FILM,
        Around::News => NEWS,
        Around::Song => SONG,
        Around::Chat => CHAT,
    };
    let lines = lines.lines().filter_map(|l| l.split_once('|'));
    all_spoken(&lines.take(most).collect::<Vec<_>>())
}

/// `level` in decibels against the person.
pub fn around(what: Around, lines: &[Vec<f32>], level: f32) -> Vec<f32> {
    if lines.is_empty() {
        return Vec::new();
    }
    let loud = PERSON * 10_f32.powf(level / 20.0);
    let mut noise = Noise(77);
    let mut sound = Vec::new();
    for line in lines {
        let mut line = line.clone();
        let spread = if what == Around::Film { 4.0 } else { 1.5 };
        set_to(&mut line, loud * 10_f32.powf(spread * noise.next() / 20.0));
        sound.extend(line);
        // People in films wait a little, and some of them cut each other short.
        let pause = match what {
            Around::News | Around::Song => 0.4,
            _ => 0.2 + 1.6 * noise.next().abs().powi(2),
        };
        sound.resize(sound.len() + at(pause), 0.0);
    }
    if what == Around::Crowd {
        let length = sound.len() / 6;
        sound = (0..length)
            .map(|i| (0..6).map(|voice| sound[i + voice * length]).sum::<f32>() / 6_f32.sqrt())
            .collect();
    }
    let bed = match what {
        Around::Film => loud * 0.2,
        Around::Song => loud * 0.6,
        _ => 0.0,
    };
    if bed > 0.0 {
        let bed = music(sound.len(), bed);
        sound.iter_mut().zip(bed).for_each(|(s, b)| *s += b);
    }
    if !matches!(what, Around::Chat | Around::Crowd) {
        through_a_loudspeaker(&mut sound);
    }
    in_a_room(&sound, if what == Around::Film { 0.4 } else { 0.9 }, 5)
}

/// Puts what the person says into the room, from this second on. `louder` in decibels than usual. Returns when it is over.
pub fn person_says(room: &mut Vec<f32>, from: f32, said: &[f32], louder: f32) -> f32 {
    let mut said = said.to_vec();
    set_to(&mut said, PERSON * 10_f32.powf(louder / 20.0));
    // `say` ends with a silence.
    let end = said
        .iter()
        .rposition(|s| s.abs() > PERSON * 0.1)
        .unwrap_or(0);
    let begin = said
        .iter()
        .position(|s| s.abs() > PERSON * 0.1)
        .unwrap_or(0);
    let said = in_a_room(&said[begin..end], 0.3, 9);
    let from = at(from);
    room.resize(room.len().max(from + said.len()), 0.0);
    room[from..]
        .iter_mut()
        .zip(&said)
        .for_each(|(r, s)| *r += s);
    seconds(from + said.len())
}

/// The microphone hears this at the speed of a real one, and then only the room.
struct Recording {
    sound: Vec<f32>,
    /// When the sound began, whenever the microphone is opened.
    began: Instant,
    sent: Option<usize>,
    noise: Noise,
}

impl Recording {
    fn new(sound: Vec<f32>, began: Instant) -> Self {
        Self {
            sound,
            began,
            sent: None,
            noise: Noise(3),
        }
    }

    fn now(&self) -> usize {
        (self.began.elapsed().as_secs_f64() * f64::from(RATE)) as usize
    }
}

impl AudioInput for Recording {
    fn open(&mut self, _: Leave) -> Result<InputFormat, VoiceError> {
        self.sent = Some(self.now());
        Ok(InputFormat {
            rate: RATE,
            channels: 1,
        })
    }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let due = self.now();
        for i in self.sent.unwrap_or(due)..due {
            let sound = self.sound.get(i).copied().unwrap_or(0.0);
            out.push(sound + ROOM_NOISE * self.noise.next());
        }
        self.sent = self.sent.map(|_| due);
        Ok(())
    }
    fn moved(&mut self) -> bool {
        false
    }
    fn close(&mut self) -> Result<(), VoiceError> {
        self.sent = None;
        Ok(())
    }
    fn is_open(&self) -> bool {
        self.sent.is_some()
    }
}

struct Mute;

impl Speaker for Mute {
    fn warm_up(&mut self) {}
    fn say(&mut self, _: &str) -> Result<(), VoiceError> {
        Ok(())
    }
    fn fade_out(&mut self, _: Duration) {}
    fn talking(&self) -> bool {
        false
    }
    fn pump(&mut self, _: Instant) -> Result<(), VoiceError> {
        Ok(())
    }
    fn played(&mut self, _: &mut Vec<f32>) {}
}

/// One model for several sessions at once.
#[derive(Clone)]
struct Shared(Arc<Mutex<ParakeetRecognizer>>);

impl Recognizer for Shared {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        self.0.lock().unwrap().prepare()
    }
    fn begin(&mut self, words: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        self.0.lock().unwrap().begin(words)
    }
}

/// What the app hears with, as far as this Mac has it.
#[derive(Clone)]
pub struct Ears {
    careful: Option<Shared>,
    models: Option<SpeechModels>,
}

impl Ears {
    /// `None` without the English of macOS, because a test must not download anything.
    pub fn of_this_mac() -> Option<Self> {
        if AppleRecognizer::new(vec!["en-US".into()])
            .prepare()
            .is_err()
        {
            eprintln!("skipped: no English speech recognition on this Mac");
            return None;
        }
        let root = std::env::var_os("VOICE_MODELS").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.bench/models"),
            Into::into,
        );
        let models = SpeechModels::at(|file| root.join(file.repo).join(file.path));
        let is_there = models.recognizer.is_file() && models.activity.is_file();
        let models = is_there.then_some(models);
        let careful = models.as_ref().map(|m| {
            Shared(Arc::new(Mutex::new(
                ParakeetRecognizer::new(&m.recognizer).at_pauses(),
            )))
        });
        Some(Self { careful, models })
    }

    /// Listens hands-free to this sound, which begins now, as after a press of the shortcut.
    pub fn listen(&self, sound: Vec<f32>, events: EventSink) -> (VoiceSession, Instant) {
        let apple = Box::new(AppleRecognizer::new(vec!["en-US".into()]));
        let careful = self
            .careful
            .clone()
            .map(|c| Box::new(c) as Box<dyn Recognizer>);
        let mut recognizer = Pair::new(careful, apple, true);
        recognizer.prepare().unwrap();
        let activity: Box<dyn VoiceActivity> = match &self.models {
            Some(m) => Box::new(SileroVad::load(&m.activity).unwrap()),
            None => Box::new(EnergyVad::new()),
        };
        let turn: Box<dyn TurnModel> = Box::new(TextTurn);
        let began = Instant::now();
        let parts = Parts {
            input: Box::new(Recording::new(sound, began)),
            recognizer: Box::new(recognizer),
            speaker: Box::new(Mute),
            activity,
            turn,
        };
        let session =
            VoiceSession::spawn(parts, Hearing::new(true), SessionConfig::default(), events)
                .unwrap();
        // As in the app, which expects the names that are on the screen.
        session
            .set_vocabulary(vec!["Tip".into(), "Notes".into(), "Safari".into()])
            .unwrap();
        session.start(Mode::HandsFree).unwrap();
        (session, began)
    }
}
