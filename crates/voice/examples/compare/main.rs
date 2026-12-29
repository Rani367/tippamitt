//! Compares Apple's speech stack with the downloaded one on this Mac.
//!
//! ```text
//! cargo run --release -p voice --features parakeet --example compare -- <models> \
//!     [accuracy] [live] [key] [apple] [mixed] [downloaded] [recordings=<folder>]
//! ```
//!
//! `<models>` holds each file under its repository name. The words choose what to measure and with
//! which stack; without any, everything is measured, which takes an hour because `live` and `key`
//! run at the speed of speech.
//!
//! Without recordings, the `say` command speaks phrases.tsv into files. To test with real people,
//! record them as 16-bit mono WAV at 16 kHz and name the files by line: 00.wav, 01.wav and so on.
//!
//! Nothing is played, and the microphone stays closed.

mod audio;
mod score;

use audio::{Clip, Tape, crowd, fan, read_wav, spoken};
use contract::voice::VoiceEvent;
use score::{errors, has_name, words};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use voice::{
    AppleRecognizer, EnergyVad, Mode, ParakeetRecognizer, Parts, RATE, Recognizer, SessionConfig,
    SileroVad, SmartTurn, Speaker, SpeechModels, TextTurn, Update, VoiceError, VoiceSession,
};

struct Phrase {
    kind: &'static str,
    voice: &'static str,
    spoken: &'static str,
    said: Vec<String>,
    names: Vec<&'static str>,
}

fn phrases() -> Vec<Phrase> {
    include_str!("phrases.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap_or_default();
            Phrase {
                kind: next(),
                voice: next(),
                spoken: next(),
                said: words(next()),
                names: next().split(';').filter(|n| !n.is_empty()).collect(),
            }
        })
        .collect()
}

/// What the app would pass: names of apps, people, windows and buttons, most of them never said.
fn vocabulary(phrases: &[Phrase]) -> Vec<String> {
    let others = "Finder;Mail;Messages;Calendar;Preview;Terminal;Slack;Zoom;Linear;Photos;Music;Podcasts;Maps;\
        Pages;Numbers;Google Chrome;Firefox;Arc;Visual Studio Code;IntelliJ IDEA;Postgres;Docker;1Password;Discord;\
        Telegram;Signal;Blender;Logic Pro;Final Cut Pro;Things;Fantastical;Bear;Craft;Sketch;Cancel;Save As;Share;\
        New Folder;Untitled 3;Q4 planning;Inbox (12);Bookmarks;Downloads;Format;Insert;Arrange;Precious;Shivani;\
        Markus Weber;Matthew Rice;Aniela;Katarina;Olivia;Ritik;Seamus;Win Ng;Joachim;Emma;Liam;Noah;Fatima;Chen Wei";
    let names = phrases.iter().flat_map(|p| p.names.iter().copied());
    let mut all: Vec<String> = others.split(';').map(|w| w.trim().to_owned()).collect();
    for name in names {
        if !all.iter().any(|w| w == name) {
            // In between, as in real life.
            all.insert(all.len() * 2 / 3, name.to_owned());
        }
    }
    all
}

/// Feeds a whole clip at once and waits for the text.
fn read(recognizer: &mut dyn Recognizer, vocabulary: &[String], clip: &Clip) -> (String, Duration) {
    let mut utterance = recognizer
        .begin(vocabulary)
        .expect("the recogniser does not start");
    let started = Instant::now();
    // A session closes the turn 0.8 s after the last word.
    let end = (clip.speech_end + RATE as usize * 8 / 10).min(clip.samples.len());
    for block in clip.samples[..end].chunks(1_600) {
        utterance.feed(block);
    }
    utterance.finish();
    loop {
        match utterance.poll() {
            Some(Update::Done(text)) => return (text, started.elapsed()),
            Some(Update::Failed(e)) => panic!("{e}"),
            _ => std::thread::sleep(Duration::from_millis(1)),
        }
        assert!(started.elapsed() < Duration::from_secs(30), "no text");
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stack {
    Apple,
    Mixed,
    Downloaded,
}

impl Stack {
    fn word(self) -> &'static str {
        match self {
            Stack::Apple => "apple",
            Stack::Mixed => "mixed",
            Stack::Downloaded => "downloaded",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Stack::Apple => "Apple, loudness, words",
            Stack::Mixed => "Apple, Silero, Smart Turn",
            Stack::Downloaded => "Parakeet, Silero, Smart Turn",
        }
    }

    fn parts(self, models: &SpeechModels, samples: Vec<f32>) -> Parts {
        let mut recognizer: Box<dyn Recognizer> = match self {
            Stack::Downloaded => Box::new(ParakeetRecognizer::new(&models.recognizer)),
            _ => Box::new(AppleRecognizer::new(vec!["en-US".into()])),
        };
        recognizer.prepare().expect("the recogniser is not ready");
        let input = Box::new(Tape {
            samples,
            started: None,
            sent: 0,
        });
        let speaker = Box::new(Mute);
        if self == Stack::Apple {
            let (activity, turn) = (Box::new(EnergyVad::new()), Box::new(TextTurn));
            Parts {
                input,
                recognizer,
                speaker,
                activity,
                turn,
            }
        } else {
            let activity = Box::new(SileroVad::load(&models.activity).expect("Silero"));
            let turn = Box::new(SmartTurn::load(&models.turn).expect("Smart Turn"));
            Parts {
                input,
                recognizer,
                speaker,
                activity,
                turn,
            }
        }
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

/// Events with the time since the end of the last word, in seconds.
type Log = Vec<(f64, VoiceEvent)>;

fn follow(
    events: &Receiver<VoiceEvent>,
    clip: &Clip,
    until: impl Fn(&Log, f64) -> bool,
    mut at: impl FnMut(f64),
) -> Log {
    let mut log: Log = Vec::new();
    let mut opened = None;
    loop {
        let event = events.recv_timeout(Duration::from_millis(5)).ok();
        if let Some(VoiceEvent::Mic { open: true }) = event {
            opened = Some(Instant::now());
        }
        let Some(opened) = opened else { continue };
        let now = opened.elapsed().as_secs_f64() - clip.speech_end as f64 / f64::from(RATE);
        at(now);
        log.extend(event.map(|e| (now, e)));
        if until(&log, now) {
            return log;
        }
    }
}

struct Live {
    /// End of speech to the final text of the last part, unless the turn never ended in time.
    waits: Vec<f64>,
    /// End of speech to the first report of the text that turned out to be final.
    hints: Vec<f64>,
    /// Phrases cut off before their end, and phrases that never ended, by line.
    cut: Vec<usize>,
    missed: Vec<usize>,
}

fn hands_free(stack: Stack, models: &SpeechModels, clips: &[Clip], vocabulary: &[String]) -> Live {
    let mut live = Live {
        waits: vec![],
        hints: vec![],
        cut: vec![],
        missed: vec![],
    };
    let limit = 2.6;
    for (i, clip) in clips.iter().enumerate() {
        let (session, events) = session(stack, models, clip, vocabulary);
        session.start(Mode::HandsFree).unwrap();
        let log = follow(&events, clip, |_, now| now > limit, |_| {});
        drop(session);
        let finals: Vec<(f64, Vec<String>)> = log
            .iter()
            .filter_map(|(at, e)| match e {
                VoiceEvent::Final { text } => Some((*at, words(text))),
                _ => None,
            })
            .collect();
        if finals.iter().any(|(at, _)| *at < 0.0) {
            live.cut.push(i);
        }
        let Some((at, text)) = finals.last().filter(|(at, _)| *at >= 0.0) else {
            live.missed.push(i);
            continue;
        };
        live.waits.push(*at);
        let same =
            |e: &VoiceEvent| matches!(e, VoiceEvent::Paused { text: t } if words(t) == *text);
        live.hints.extend(
            log.iter()
                .find(|(t, e)| *t < *at && same(e))
                .map(|(t, _)| *t),
        );
    }
    live
}

/// Lets go of the key 0.1 s after the last word. Returns the time from there to the text.
fn push_to_talk(
    stack: Stack,
    models: &SpeechModels,
    clips: &[Clip],
    vocabulary: &[String],
) -> Vec<f64> {
    let (key_up, mut waits) = (0.1, Vec::new());
    for clip in clips {
        let (session, events) = session(stack, models, clip, vocabulary);
        session.start(Mode::PushToTalk).unwrap();
        let mut down = true;
        let ended = |log: &Log, _| matches!(log.last(), Some((_, VoiceEvent::Ended { .. })));
        let log = follow(&events, clip, ended, |now| {
            if down && now >= key_up {
                down = false;
                session.finish().unwrap();
            }
        });
        waits.extend(
            log.iter()
                .find_map(|(at, e)| matches!(e, VoiceEvent::Final { .. }).then_some(at - key_up)),
        );
    }
    waits
}

fn session(
    stack: Stack,
    models: &SpeechModels,
    clip: &Clip,
    vocabulary: &[String],
) -> (VoiceSession, Receiver<VoiceEvent>) {
    let (sender, events) = channel();
    let parts = stack.parts(models, clip.samples.clone());
    let sink = Box::new(move |e| drop(sender.send(e)));
    let session = VoiceSession::spawn(parts, SessionConfig::default(), sink).unwrap();
    session.set_vocabulary(vocabulary.to_vec()).unwrap();
    (session, events)
}

fn percentile(values: &[f64], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted
        .get(((sorted.len().max(1) - 1) as f64 * share).round() as usize)
        .copied()
        .unwrap_or(f64::NAN)
}

/// Seconds of GPU time this process has used, as the graphics driver counts them.
fn gpu_seconds() -> f64 {
    let out = Command::new("ioreg")
        .args(["-c", "AGXDeviceUserClient", "-r", "-l", "-w0"])
        .output();
    let text = out
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mine = format!("\"pid {},", std::process::id());
    text.split("+-o ")
        .filter(|client| client.contains(&mine))
        .flat_map(|client| client.split("\"accumulatedGPUTime\"=").skip(1))
        .filter_map(|n| {
            n.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<f64>()
                .ok()
        })
        .sum::<f64>()
        / 1e9
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(
        args.next()
            .expect("the first argument is the folder of the models"),
    );
    let args: Vec<String> = args.collect();
    let recordings = args
        .iter()
        .find_map(|a| a.strip_prefix("recordings="))
        .map(PathBuf::from);
    let wanted = |word: &str, group: &[&str]| {
        args.iter().any(|a| a == word) || !args.iter().any(|a| group.contains(&a.as_str()))
    };
    let measure = |word| wanted(word, &["accuracy", "live", "key"]);
    let stacks: Vec<Stack> = [Stack::Apple, Stack::Mixed, Stack::Downloaded]
        .into_iter()
        .filter(|s| wanted(s.word(), &["apple", "mixed", "downloaded"]))
        .collect();
    let models = SpeechModels::at(|file| root.join(file.repo).join(file.path));
    let phrases = phrases();
    let vocabulary = vocabulary(&phrases);
    let clean: Vec<Clip> = phrases
        .iter()
        .enumerate()
        .map(|(i, p)| match &recordings {
            Some(folder) => Clip::new(&read_wav(&folder.join(format!("{i:02}.wav")))),
            None => Clip::new(&spoken(p.voice, p.spoken)),
        })
        .collect();
    let (fan, crowd) = (fan(), crowd());
    let under = |noise: &[f32], decibels| {
        clean
            .iter()
            .map(|c| c.with(noise, decibels))
            .collect::<Vec<_>>()
    };
    let rooms = [
        ("quiet", under(&fan, 40.0)),
        ("fan 10 dB", under(&fan, 10.0)),
        ("fan 3 dB", under(&fan, 3.0)),
        ("crowd 10 dB", under(&crowd, 10.0)),
    ];

    if measure("accuracy") {
        accuracy(&models, &phrases, &vocabulary, &rooms);
    }
    if measure("live") {
        println!(
            "live\tstack\troom\tcut short\tnot ended\tfinal after speech (median, p90)\t\
            same text known after speech (median, share)\tGPU share"
        );
        for stack in &stacks {
            for (room, clips) in rooms.iter().filter(|(room, _)| *room != "fan 3 dB") {
                live(*stack, &models, room, clips, &vocabulary);
            }
        }
    }
    if measure("key") {
        println!("key\tstack\tkey up to final text (median, p90, max)\tturns with text");
        for stack in stacks.iter().filter(|s| **s != Stack::Mixed) {
            let waits = push_to_talk(*stack, &models, &rooms[1].1, &vocabulary);
            let [middle, most, all] = [0.5, 0.9, 1.0].map(|share| percentile(&waits, share));
            let turns = format!("{} of {}", waits.len(), clean.len());
            println!(
                "key\t{}\t{middle:.2} {most:.2} {all:.2}\t{turns}",
                stack.name()
            );
        }
    }
}

fn live(stack: Stack, models: &SpeechModels, room: &str, clips: &[Clip], vocabulary: &[String]) {
    let (started, gpu) = (Instant::now(), gpu_seconds());
    let live = hands_free(stack, models, clips, vocabulary);
    let gpu = (gpu_seconds() - gpu) / started.elapsed().as_secs_f64();
    println!(
        "live\t{}\t{room}\t{:?}\t{:?}\t{:.2} {:.2}\t{:.2} {:.0}%\t{:.1}%",
        stack.name(),
        live.cut,
        live.missed,
        percentile(&live.waits, 0.5),
        percentile(&live.waits, 0.9),
        percentile(&live.hints, 0.5),
        100.0 * live.hints.len() as f64 / clips.len() as f64,
        100.0 * gpu,
    );
}

fn accuracy(
    models: &SpeechModels,
    phrases: &[Phrase],
    vocabulary: &Vec<String>,
    rooms: &[(&str, Vec<Clip>)],
) {
    println!(
        "accuracy\trecogniser\troom\tword errors\tnames right\twhole phrases right\tcompute (median, max)"
    );
    let none = Vec::new();
    for (name, downloaded, vocabulary) in [
        ("Apple", false, &none),
        ("Apple + names", false, vocabulary),
        ("Parakeet", true, &none),
        ("Parakeet + names", true, vocabulary),
    ] {
        let mut recognizer: Box<dyn Recognizer> = if downloaded {
            Box::new(ParakeetRecognizer::new(&models.recognizer))
        } else {
            Box::new(AppleRecognizer::new(vec!["en-US".into()]))
        };
        recognizer.prepare().expect("the recogniser is not ready");
        for (room, clips) in rooms {
            let (mut wrong, mut total, mut right, mut names, mut whole) = (0, 0, 0, 0, 0);
            let mut times = Vec::new();
            for (i, (phrase, clip)) in phrases.iter().zip(clips).enumerate() {
                let (text, time) = read(recognizer.as_mut(), vocabulary, clip);
                let bad = errors(&phrase.said, &words(&text));
                let found = phrase.names.iter().filter(|n| has_name(&text, n)).count();
                (wrong, total) = (wrong + bad, total + phrase.said.len());
                (right, names) = (right + found, names + phrase.names.len());
                whole += usize::from(bad == 0);
                times.push(time.as_secs_f64());
                if bad > 0 {
                    println!("miss\t{name}\t{room}\t{i} {}\t{}", phrase.kind, text.trim());
                }
            }
            println!(
                "accuracy\t{name}\t{room}\t{wrong}/{total} = {:.1}%\t{right}/{names}\t{whole}/{}\t{:.0} {:.0} ms",
                100.0 * wrong as f64 / total as f64,
                phrases.len(),
                1e3 * percentile(&times, 0.5),
                1e3 * percentile(&times, 1.0),
            );
        }
    }
}
