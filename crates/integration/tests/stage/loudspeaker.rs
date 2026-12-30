//! The real player with a loudspeaker that nobody hears, and with sounds that say by their loudness which ones they are.

use crate::rig::Shared;
use sound::{
    Clip, Cue, Entry, Facts, Library, Mixer, Output, Player, RATE, SoundError, Surroundings,
};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
use tippamitt_shell::sounds::Speaker;

const BLOCK: usize = 256;

/// One sound that began.
#[derive(Clone, Copy, Debug)]
pub struct Heard {
    pub cue: Cue,
    pub at: Instant,
    /// The microphone was open.
    pub into_microphone: bool,
    /// Somebody was speaking.
    pub over_person: bool,
}

#[derive(Clone)]
pub struct Loudspeaker {
    pub heard: Arc<Mutex<Vec<Heard>>>,
    person: Shared,
    stop: Arc<Mutex<Option<Sender<()>>>>,
}

/// As loud as its number, in five-hundredths.
fn sample(number: usize) -> i16 {
    ((number + 1) as f32 / 500.0 * 32_768.0).round() as i16
}

impl Loudspeaker {
    pub fn new(person: Shared) -> Self {
        Self {
            heard: Arc::default(),
            person,
            stop: Arc::default(),
        }
    }

    /// What the app takes for the loudspeaker of the Mac.
    pub fn speaker(&self) -> Speaker {
        let sounds = Cue::ALL.iter().enumerate().flat_map(|(number, cue)| {
            // As long as in the real set, as far as it matters.
            let ms = match cue {
                Cue::HeadsUp => 1_960,
                Cue::Thinking | Cue::Sleeping => 2_700,
                Cue::NeedsYou | Cue::Sent => 1_060,
                _ => 250,
            };
            let length = ms * RATE as usize / 1_000;
            cue.takes().iter().map(move |name| {
                let entry = Entry {
                    length,
                    heard: length,
                    ..Entry::default()
                };
                let clip = Clip::new(vec![[sample(number); 2]; length]);
                (name.to_string(), entry, clip)
            })
        });
        let player = Player::new(Library::of(sounds), Box::new(self.clone()), Arc::new(Alone));
        Speaker::with(player.unwrap())
    }

    /// The cue whose own loudness this is. Takes of one cue differ by up to 1.5 dB, so rows of steps are not told apart
    /// from their neighbours here.
    fn cue_of(level: f32) -> Option<Cue> {
        let number = (level * 500.0).round();
        let is_exact = (level * 500.0 - number).abs() < 0.02;
        (is_exact && number >= 1.0)
            .then(|| Cue::ALL.get(number as usize - 1).copied())
            .flatten()
    }
}

/// No call, no Focus, nobody who watches.
struct Alone;

impl Surroundings for Alone {
    fn look(&self) -> Facts {
        Facts::default()
    }
}

impl Output for Loudspeaker {
    fn open(&mut self, mut mixer: Mixer) -> Result<(), SoundError> {
        let (stop, stopped) = channel();
        *self.stop.lock().unwrap() = Some(stop);
        let (heard, person) = (self.heard.clone(), self.person.clone());
        thread::spawn(move || {
            let (began, mut last) = (Instant::now(), None);
            for block in 0_u32.. {
                let at = began + Duration::from_secs_f64(BLOCK as f64 / f64::from(RATE)) * block;
                let pause = at.saturating_duration_since(Instant::now());
                if stopped.recv_timeout(pause) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
                let mut out = [0.0; 2 * BLOCK];
                mixer.render(&mut out, 2);
                let end = out[2 * BLOCK - 1];
                let cue = Self::cue_of(end);
                // Fading, or on its way to its own loudness.
                if cue.is_none() && end != 0.0 {
                    continue;
                }
                if let Some(cue) = cue.filter(|_| cue != last) {
                    let person = person.lock().unwrap();
                    heard.lock().unwrap().push(Heard {
                        cue,
                        at: Instant::now(),
                        into_microphone: person.recording,
                        over_person: person.speaking,
                    });
                }
                last = cue;
            }
        });
        Ok(())
    }

    fn close(&mut self) {
        *self.stop.lock().unwrap() = None;
    }
}
