//! "Hey Tippamitt, empty the trash", from a file, through the detector, Apple's recogniser for the name, and Apple's
//! recogniser for the request. Uses no microphone and no loudspeaker. The voice in the file is Phonon's.

use contract::voice::VoiceEvent;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use voice::{
    AppleRecognizer, AudioInput, EnergyVad, Hearing, InputFormat, Leave, Parts, RATE, Recognizer,
    SessionConfig, Speaker, TextTurn, VoiceError, VoiceSession,
};

/// Delivers a recording at the speed of a real microphone, and silence after it.
struct Recording {
    sound: Vec<f32>,
    opened: Option<Instant>,
    sent: usize,
}

impl AudioInput for Recording {
    fn open(&mut self, _: Leave) -> Result<InputFormat, VoiceError> {
        self.opened = Some(Instant::now());
        Ok(InputFormat {
            rate: RATE,
            channels: 1,
        })
    }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let due = self.opened.map_or(0, |at| {
            (at.elapsed().as_secs_f64() * f64::from(RATE)) as usize
        });
        out.extend((self.sent..due).map(|i| self.sound.get(i).copied().unwrap_or(0.0)));
        self.sent = self.sent.max(due);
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

#[test]
fn the_name_and_a_request_in_one_breath() {
    let mut recognizer = AppleRecognizer::new(vec!["en-US".into()]);
    if let Err(e) = recognizer.prepare() {
        eprintln!("skipped: {e}");
        return;
    }
    let bytes = include_bytes!("data/hey-tippamitt.wav");
    let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
    let (samples, _) = bytes[data..].as_chunks::<2>();
    let sound: Vec<f32> = samples
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
        .collect();
    let length = Duration::from_secs_f64(sound.len() as f64 / f64::from(RATE));
    let parts = Parts {
        input: Box::new(Recording {
            sound,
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
    session.wait_for_name(true).unwrap();
    let started = Instant::now();
    let mut seen = Vec::new();
    let text = loop {
        let event = events
            .recv_timeout(length + Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("no request after {seen:?}"));
        eprintln!("{:.2} s: {event:?}", started.elapsed().as_secs_f32());
        if let VoiceEvent::Final { text } = event {
            break text;
        }
        seen.push(event);
    };
    assert_eq!(
        seen[..4],
        [
            VoiceEvent::NameWatch { on: true },
            VoiceEvent::Mic { open: true },
            VoiceEvent::NameWatch { on: false },
            VoiceEvent::Called
        ]
    );
    let text = text.to_lowercase();
    assert!(text.contains("empty the trash"), "{text}");
    assert!(!text.contains("hey") && !text.contains("tip"), "{text}");
}
