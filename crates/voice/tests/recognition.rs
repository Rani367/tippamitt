//! Real on-device recognition of a phrase spoken into a file by the `say` command.
//! Uses no microphone and no loudspeaker.

mod common;

use common::spoken;
use contract::voice::{EndedReason, VoiceEvent};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use voice::{
    AppleRecognizer, AudioInput, EnergyVad, Hearing, InputFormat, Leave, Mode, Parts, RATE,
    Recognizer, SessionConfig, Speaker, TextTurn, Transcript, Update, Utterance, VoiceError,
    VoiceSession,
};

const BLOCK: usize = 160;

struct Heard {
    partials: Vec<Transcript>,
    text: String,
    final_after: Duration,
}

fn transcribe(utterance: &mut dyn Utterance, audio: &[f32], pace: Duration) -> Heard {
    let mut partials = Vec::new();
    for block in audio.chunks(BLOCK) {
        utterance.feed(block);
        if let Some(Update::Heard(text)) = utterance.poll() {
            partials.push(text);
        }
        std::thread::sleep(pace);
    }
    utterance.finish();
    let finished = Instant::now();
    loop {
        match utterance.poll() {
            Some(Update::Heard(text)) => partials.push(text),
            Some(Update::Done(text)) => {
                return Heard {
                    partials,
                    text,
                    final_after: finished.elapsed(),
                };
            }
            Some(Update::Failed(e)) => panic!("{e}"),
            Some(Update::Language(code)) => assert!(code.starts_with("en"), "{code}"),
            None => std::thread::sleep(Duration::from_millis(2)),
        }
        assert!(
            finished.elapsed() < Duration::from_secs(15),
            "no final text"
        );
    }
}

/// `None` where the language is not installed, since a test must not download it.
fn recognizer() -> Option<AppleRecognizer> {
    let mut recognizer = AppleRecognizer::new(vec!["en-US".into()]);
    match recognizer.prepare() {
        Ok(()) => Some(recognizer),
        Err(
            e @ (VoiceError::MissingLanguage(_)
            | VoiceError::UnsupportedLanguage(_)
            | VoiceError::SpeechAccess),
        ) => {
            eprintln!("skipped: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn transcribes_speech_as_it_arrives() {
    let Some(mut recognizer) = recognizer() else {
        return;
    };
    let audio = spoken(
        "Open the calendar and show me the meetings for tomorrow.",
        "live",
        RATE,
    );
    let mut utterance = recognizer.begin(&["calendar".into()]).unwrap();
    let heard = transcribe(utterance.as_mut(), &audio, Duration::from_millis(10));
    eprintln!(
        "{} partials, final {:?} after the audio: {:?}",
        heard.partials.len(),
        heard.final_after,
        heard.text
    );
    for partial in &heard.partials {
        eprintln!("  {partial:?}");
    }

    let text = heard.text.to_lowercase();
    for word in ["open", "calendar", "meetings", "tomorrow"] {
        assert!(text.contains(word), "{text}");
    }
    assert!(
        heard.partials.iter().any(|p| !p.is_empty()),
        "no text before the end"
    );
    for pair in heard.partials.windows(2) {
        assert!(
            pair[1].committed.starts_with(&pair[0].committed),
            "committed text changed: {pair:?}"
        );
    }
}

#[test]
fn silence_ends_with_empty_text_and_dropping_cancels() {
    let Some(mut recognizer) = recognizer() else {
        return;
    };
    let mut silent = recognizer.begin(&[]).unwrap();
    assert_eq!(
        transcribe(silent.as_mut(), &vec![0.0; 16_000], Duration::ZERO).text,
        ""
    );

    let mut unfed = recognizer.begin(&[]).unwrap();
    assert_eq!(transcribe(unfed.as_mut(), &[], Duration::ZERO).text, "");

    for _ in 0..5 {
        let mut dropped = recognizer.begin(&["Safari\nNotes\0".into()]).unwrap();
        dropped.feed(&[0.1; 1_600]);
    }
    // Two at once, as when a new turn starts before the last one is worked out.
    let audio = spoken("Close the window.", "pair", RATE);
    let (mut first, mut second) = (
        recognizer.begin(&[]).unwrap(),
        recognizer.begin(&[]).unwrap(),
    );
    second.feed(&audio);
    assert!(
        transcribe(first.as_mut(), &audio, Duration::ZERO)
            .text
            .to_lowercase()
            .contains("window")
    );
    assert!(
        transcribe(second.as_mut(), &[], Duration::ZERO)
            .text
            .to_lowercase()
            .contains("window")
    );
}

#[test]
fn the_vocabulary_makes_a_difference() {
    let Some(mut recognizer) = recognizer() else {
        return;
    };
    let audio = spoken("Switch to Ghostty and clear the screen.", "names", RATE);
    let mut hear = |words: &[String]| {
        let mut utterance = recognizer.begin(words).unwrap();
        transcribe(utterance.as_mut(), &audio, Duration::ZERO).text
    };
    let (without, with) = (hear(&[]), hear(&["Mail".into(), "Ghostty".into()]));
    eprintln!("{without:?}, then {with:?}");
    assert!(!without.contains("Ghostty") && with.contains("Ghostty"));
}

#[test]
fn a_long_request_with_pauses_stays_in_one_piece() {
    let Some(mut recognizer) = recognizer() else {
        return;
    };
    let text = "Open the calendar. [[slnc 1500]] Find the meeting with Marcus. [[slnc 1500]] Move it to Thursday \
        afternoon. [[slnc 1500]] Then write to everybody that the room has changed.";
    let audio = spoken(text, "long", RATE);
    let mut utterance = recognizer.begin(&[]).unwrap();
    let heard = transcribe(utterance.as_mut(), &audio, Duration::from_millis(1));
    eprintln!("{:?}", heard.text);
    let text = heard.text.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for word in [
        "calendar",
        "find",
        "marcus",
        "move",
        "afternoon",
        "then",
        "changed",
    ] {
        assert_eq!(
            words.iter().filter(|w| **w == word).count(),
            1,
            "{word}: {text}"
        );
    }
}

/// Two kinds of English, because no other language can be expected on every Mac.
#[test]
fn two_recognisers_hear_the_same_and_the_surer_one_is_told() {
    let mut both = AppleRecognizer::new(vec!["en-US".into(), "en-GB".into()]);
    let mut without = AppleRecognizer::new(vec!["en-US".into(), "tlh".into()]);
    if recognizer().is_none() || both.prepare().is_err() {
        return;
    }
    without.prepare().unwrap();
    let audio = spoken(
        "Open the calendar and find the meeting with Marcus.",
        "two",
        RATE,
    );
    for recognizer in [&mut both, &mut without] {
        let mut utterance = recognizer.begin(&[]).unwrap();
        utterance.feed(&audio);
        utterance.finish();
        let started = Instant::now();
        let mut language = None;
        let text = loop {
            match utterance.poll() {
                Some(Update::Language(code)) => language = Some(code),
                Some(Update::Heard(_)) => assert!(language.is_some(), "it comes first"),
                Some(Update::Done(text)) => break text,
                Some(Update::Failed(e)) => panic!("{e}"),
                None => std::thread::sleep(Duration::from_millis(2)),
            }
            assert!(started.elapsed() < Duration::from_secs(15), "no final text");
        };
        eprintln!("{language:?} after {:?}: {text}", started.elapsed());
        assert!(language.is_some_and(|l| l.starts_with("en-")));
        let text = text.to_lowercase();
        assert!(
            text.contains("calendar") && text.contains("marcus"),
            "{text}"
        );
    }
}

/// Plays a recording into the session at the speed of a real microphone, 48 kHz stereo.
struct Recording {
    mono: Vec<f32>,
    opened: Option<Instant>,
    sent: usize,
}

impl AudioInput for Recording {
    fn open(&mut self, _: Leave) -> Result<InputFormat, VoiceError> {
        (self.opened, self.sent) = (Some(Instant::now()), 0);
        Ok(InputFormat {
            rate: 48_000,
            channels: 2,
        })
    }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let due = self
            .opened
            .map_or(0, |at| (at.elapsed().as_secs_f64() * 48_000.0) as usize);
        for i in self.sent..due {
            let sample = self.mono.get(i).copied().unwrap_or(0.0);
            out.extend([sample, sample]);
        }
        self.sent = due;
        Ok(())
    }
    fn moved(&mut self) -> bool {
        false
    }
    fn close(&mut self) -> Result<(), VoiceError> {
        self.opened = None;
        Ok(())
    }
    fn is_open(&self) -> bool {
        self.opened.is_some()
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

/// The whole pipeline with real speech and the real recogniser. Only the device is simulated.
#[test]
fn a_hands_free_session_hears_one_request_despite_a_pause() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let mono = spoken(
        "[[slnc 600]] Open the calendar [[slnc 500]] and show me the meetings for tomorrow.",
        "session",
        48_000,
    );
    let speech = Duration::from_secs_f64(mono.len() as f64 / 48_000.0);
    let parts = Parts {
        input: Box::new(Recording {
            mono,
            opened: None,
            sent: 0,
        }),
        recognizer: Box::new(recognizer),
        speaker: Box::new(Mute),
        activity: Box::new(EnergyVad::new()),
        turn: Box::new(TextTurn),
    };
    let (sender, events) = channel();
    let session = VoiceSession::spawn(
        parts,
        Hearing::new(true),
        SessionConfig::default(),
        Box::new(move |e| drop(sender.send(e))),
    )
    .unwrap();
    session.start(Mode::HandsFree).unwrap();
    let started = Instant::now();
    let (mut partials, mut pauses) = (0, Vec::new());
    let text = loop {
        match events
            .recv_timeout(Duration::from_secs(15))
            .expect("no final text")
        {
            VoiceEvent::Partial { .. } => partials += 1,
            VoiceEvent::Final { text } => break text,
            VoiceEvent::Mic { open } => assert!(open),
            VoiceEvent::Paused { text } => pauses.push(text),
            VoiceEvent::Resumed => {}
            VoiceEvent::Language { code } => {
                assert!(
                    code == "en-US" && partials == 0,
                    "it comes before the words"
                );
            }
            other => panic!("{other:?}"),
        }
    };
    eprintln!(
        "{partials} partials, pauses {pauses:?}, final {:?} after the recording ended: {text:?}",
        started.elapsed().saturating_sub(speech)
    );
    let text = text.to_lowercase();
    assert!(
        partials > 0
            && text.contains("open the calendar")
            && text.contains("meetings for tomorrow"),
        "{text}"
    );
    session.stop().unwrap();
    assert_eq!(
        events.recv_timeout(Duration::from_secs(5)),
        Ok(VoiceEvent::Mic { open: false })
    );
    assert_eq!(
        events.recv_timeout(Duration::from_secs(5)),
        Ok(VoiceEvent::Ended {
            reason: EndedReason::Stopped
        })
    );
}
