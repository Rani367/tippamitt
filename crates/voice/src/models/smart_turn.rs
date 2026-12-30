//! Smart Turn listens to how somebody sounds and judges whether they have finished.

use super::runtime::{failed, load};
use crate::endpoint::FINISHED;
use crate::{RATE, TextTurn, TurnModel, VoiceError, samples};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use transcribe_cpp::{TurnOptions, TurnSession, TurnSessionOptions};

/// The model looks no further back than this.
const WINDOW: usize = 8 * RATE as usize;
/// The verdict can change as the silence grows, so it is asked for again at this distance.
const AGAIN: Duration = Duration::from_millis(200);
/// Two threads take about 35 ms, and leave the other cores alone.
const THREADS: i32 = 2;

/// The voice alone is wrong too often to say that more is certainly coming.
const DOUBT: f32 = 0.1;

/// A turn counts as finished only if both the voice and the words sound finished.
pub struct SmartTurn {
    /// The end of the current turn.
    audio: Vec<f32>,
    /// Samples since the model was last asked, during a pause.
    since: Option<usize>,
    /// Goes up when speech comes back, so that an older verdict no longer counts.
    pause: u64,
    ask: Sender<Question>,
    verdict: Arc<Mutex<Verdict>>,
    words: TextTurn,
}

struct Question {
    pause: u64,
    audio: Vec<f32>,
}

enum Verdict {
    /// Probability that the turn was finished, in this pause.
    Heard { pause: u64, finished: f32 },
    /// The model does not work, so only the words count.
    Broken,
}

impl SmartTurn {
    pub fn load(file: &Path) -> Result<Self, VoiceError> {
        let model = load(file)?;
        let options = TurnSessionOptions { n_threads: THREADS };
        let mut session = model.turn_session_with(&options).map_err(failed)?;
        judge(&mut session, &[0.0; RATE as usize])?;
        let verdict = Arc::new(Mutex::new(Verdict::Heard {
            pause: 0,
            finished: 0.0,
        }));
        let (ask, questions) = channel();
        let answer = verdict.clone();
        std::thread::Builder::new()
            .name("smart-turn".into())
            .spawn(move || serve(&mut session, &questions, &answer))
            .map_err(|e| VoiceError::Recognition(e.to_string()))?;
        Ok(Self {
            audio: Vec::with_capacity(2 * WINDOW),
            since: None,
            pause: 0,
            ask,
            verdict,
            words: TextTurn,
        })
    }

    fn ask(&mut self) {
        self.since = Some(0);
        let question = Question {
            pause: self.pause,
            audio: self.audio[self.audio.len().saturating_sub(WINDOW)..].to_vec(),
        };
        if self.ask.send(question).is_err() {
            *self.verdict.lock().unwrap_or_else(PoisonError::into_inner) = Verdict::Broken;
        }
    }
}

impl TurnModel for SmartTurn {
    fn begin(&mut self) {
        self.audio.clear();
        self.pause(false);
    }

    fn hear(&mut self, frame: &[f32]) {
        if self.audio.len() + frame.len() > 2 * WINDOW {
            self.audio.drain(..self.audio.len() - WINDOW);
        }
        self.audio.extend_from_slice(frame);
        if let Some(since) = &mut self.since {
            *since += frame.len();
            if *since >= samples(AGAIN) {
                self.ask();
            }
        }
    }

    fn pause(&mut self, paused: bool) {
        if paused {
            self.ask();
        } else {
            self.since = None;
            self.pause += 1;
        }
    }

    fn finished(&mut self, text: &str) -> f32 {
        let words = self.words.finished(text);
        match *self.verdict.lock().unwrap_or_else(PoisonError::into_inner) {
            // Words that call for more settle it. Otherwise the voice knows best.
            Verdict::Heard { pause, .. } if pause == self.pause && words < FINISHED => words,
            Verdict::Heard { pause, finished } if pause == self.pause => finished.max(DOUBT),
            // No answer yet. It takes a moment.
            Verdict::Heard { .. } => 0.0,
            Verdict::Broken => words,
        }
    }
}

fn judge(session: &mut TurnSession, audio: &[f32]) -> Result<f32, VoiceError> {
    Ok(session
        .run(audio, &TurnOptions::default())
        .map_err(failed)?
        .p)
}

/// Ends when the [`SmartTurn`] is dropped.
fn serve(session: &mut TurnSession, questions: &Receiver<Question>, answer: &Mutex<Verdict>) {
    while let Ok(question) = questions.recv() {
        // Only the newest question matters.
        let question = questions.try_iter().last().unwrap_or(question);
        let verdict = match judge(session, &question.audio) {
            Ok(finished) => Verdict::Heard {
                pause: question.pause,
                finished,
            },
            Err(e) => {
                tracing::warn!(error = %e, "the end of a turn is judged by the words for now");
                Verdict::Broken
            }
        };
        *answer.lock().unwrap_or_else(PoisonError::into_inner) = verdict;
    }
}
