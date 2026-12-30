//! Parakeet Unified, an English recogniser that runs on the GPU.
//!
//! While somebody speaks, everything heard so far is read again a few times a second. For requests of
//! up to ten seconds this costs about as much as the model's own streaming mode, and the text appears
//! sooner. Above all, streaming ignores the vocabulary, and here the text on the way has it too.

use super::runtime::{Guest, failed, load};
use crate::recognizer::{Recognizer, Transcript, Update, Utterance};
use crate::{RATE, VoiceError, samples};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use transcribe_cpp::{RunOptions, Session};

/// New audio needed for another live reading.
const LIVE_STEP: Duration = Duration::from_millis(400);
/// Live readings rest this many times longer than they take, so that a long request, or a GPU that
/// is busy with the language model, gets fewer of them.
const LIVE_REST: u32 = 4;
/// Anything shorter cannot hold a word.
const SHORTEST: Duration = Duration::from_millis(100);
/// Samples of silence put before and after what was heard. Without them the model turned a third of
/// 1,536 noises, up to 12 s long, into "Yeah", "Okay" or "Uh". With them it was none, and speech was
/// read as well as before. A quarter of a second was too little.
const MARGIN: usize = RATE as usize / 2;
/// More terms than this cost time and rarely help. The first ones matter most.
const MOST_TERMS: usize = 500;

pub struct ParakeetRecognizer {
    file: PathBuf,
    /// Reads along while somebody speaks, and not only at pauses.
    along: bool,
    worker: Option<Worker>,
}

impl ParakeetRecognizer {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Self {
            file: file.into(),
            along: true,
            worker: None,
        }
    }

    /// Reads only at pauses and at the end, because another recogniser writes along.
    pub fn at_pauses(self) -> Self {
        Self {
            along: false,
            ..self
        }
    }
}

impl Recognizer for ParakeetRecognizer {
    /// Takes a tenth of a second, but several the first time, while macOS prepares the GPU code.
    fn prepare(&mut self) -> Result<(), VoiceError> {
        if self.worker.is_none() {
            self.worker = Some(Worker::start(self.file.clone())?);
        }
        Ok(())
    }

    /// Nearly a gigabyte.
    fn rest(&mut self) {
        self.worker = None;
    }

    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        self.prepare()?;
        let Some(worker) = &mut self.worker else {
            return Err(stopped());
        };
        worker.turns += 1;
        let id = worker.turns;
        let (sender, updates) = channel();
        let turn = Turn {
            id,
            audio: vec![0.0; MARGIN],
            options: options(vocabulary),
            along: self.along,
            updates: sender,
            read: MARGIN,
            text: String::new(),
            paused: false,
            asked: false,
            finished: false,
            rested: Instant::now(),
        };
        if worker.inbox.send(Work::Begin(Box::new(turn))).is_err() {
            // It crashed. The next turn gets a new one.
            self.worker = None;
            return Err(stopped());
        }
        Ok(Box::new(ParakeetUtterance {
            id,
            inbox: worker.inbox.clone(),
            updates,
            ended: false,
        }))
    }
}

fn stopped() -> VoiceError {
    VoiceError::Recognition("the recogniser stopped".into())
}

fn options(vocabulary: &[String]) -> RunOptions {
    let mut terms: Vec<String> = Vec::new();
    for term in vocabulary {
        let term = term.replace(|c: char| c.is_control(), " ");
        let term = term.trim();
        if !term.is_empty() && !terms.iter().any(|t| t == term) {
            terms.push(term.to_owned());
        }
        if terms.len() == MOST_TERMS {
            break;
        }
    }
    RunOptions {
        vocabulary: terms,
        ..RunOptions::default()
    }
}

struct ParakeetUtterance {
    id: u64,
    inbox: Sender<Work>,
    updates: Receiver<Update>,
    ended: bool,
}

impl ParakeetUtterance {
    /// If the worker is gone, `poll` says so.
    fn tell(&self, news: News) {
        let _ = self.inbox.send(Work::News(self.id, news));
    }
}

impl Utterance for ParakeetUtterance {
    fn feed(&mut self, samples: &[f32]) {
        self.tell(News::Audio(samples.to_vec()));
    }

    fn paused(&mut self) {
        self.tell(News::Paused);
    }

    fn resumed(&mut self) {
        self.tell(News::Resumed);
    }

    fn answers_pauses(&self) -> bool {
        true
    }

    fn finish(&mut self) {
        self.tell(News::Finished);
    }

    fn poll(&mut self) -> Option<Update> {
        use std::sync::mpsc::TryRecvError;
        let mut newest = None;
        while !self.ended {
            match self.updates.try_recv() {
                Ok(update @ Update::Heard(_)) => newest = Some(update),
                Ok(end) => {
                    self.ended = true;
                    return Some(end);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.ended = true;
                    return Some(Update::Failed(stopped()));
                }
            }
        }
        newest
    }
}

impl Drop for ParakeetUtterance {
    fn drop(&mut self) {
        self.tell(News::Dropped);
    }
}

enum Work {
    Begin(Box<Turn>),
    News(u64, News),
    Quit,
}

enum News {
    Audio(Vec<f32>),
    Paused,
    Resumed,
    Finished,
    Dropped,
}

struct Turn {
    id: u64,
    /// Starts with [`MARGIN`].
    audio: Vec<f32>,
    options: RunOptions,
    along: bool,
    updates: Sender<Update>,
    /// Length of `audio` at the last reading.
    read: usize,
    text: String,
    /// During a pause there is nothing new to read, apart from once when it begins.
    paused: bool,
    asked: bool,
    finished: bool,
    /// No live reading before this.
    rested: Instant,
}

impl Turn {
    /// When a live reading is wanted. `None` until something else happens.
    fn due(&self) -> Option<Instant> {
        if self.asked {
            return Some(Instant::now());
        }
        let news = self.audio.len() - self.read;
        (self.along && !self.paused && news >= samples(LIVE_STEP)).then_some(self.rested)
    }

    /// The text of everything heard so far.
    fn hear(&mut self, session: &mut Session) -> Result<String, VoiceError> {
        self.read = self.audio.len();
        if self.read < MARGIN + samples(SHORTEST) {
            return Ok(String::new());
        }
        self.audio.resize(self.read + MARGIN, 0.0);
        let text = session.run(&self.audio, &self.options);
        self.audio.truncate(self.read);
        let text = text.map_err(failed)?;
        Ok(text.text.trim().to_owned())
    }

    /// Returns whether the turn goes on.
    fn live(&mut self, session: &mut Session) -> bool {
        let started = Instant::now();
        self.asked = false;
        let text = match self.hear(session) {
            Ok(text) => text,
            Err(e) => {
                let _ = self.updates.send(Update::Failed(e));
                return false;
            }
        };
        self.rested = Instant::now() + started.elapsed() * LIVE_REST;
        let heard = agreed(&self.text, &text);
        self.text = text;
        self.updates.send(Update::Heard(heard)).is_ok()
    }

    fn end(mut self, session: &mut Session) {
        let update = match self.hear(session) {
            Ok(text) => Update::Done(text),
            Err(e) => Update::Failed(e),
        };
        // It may have been dropped, and then nobody wants the text.
        let _ = self.updates.send(update);
    }
}

/// Splits `now` after the last word that the reading before had as well.
fn agreed(before: &str, now: &str) -> Transcript {
    let mut end = 0;
    for (old, new) in before.split_whitespace().zip(now.split_whitespace()) {
        if old != new {
            break;
        }
        // Both borrow from their text, so the distance is the position.
        end = new.as_ptr() as usize - now.as_ptr() as usize + new.len();
    }
    Transcript {
        committed: now[..end].to_owned(),
        tentative: now[end..].to_owned(),
    }
}

/// The one thread that computes. The model can only do one thing at a time.
struct Worker {
    inbox: Sender<Work>,
    turns: u64,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(file: PathBuf) -> Result<Self, VoiceError> {
        let (inbox, work) = channel();
        let (ready, answer) = channel();
        let quit = inbox.clone();
        let thread = std::thread::Builder::new()
            .name("parakeet".into())
            .spawn(move || {
                let leave = move || drop(quit.send(Work::Quit));
                let Some(_guest) = Guest::enter(leave) else {
                    return;
                };
                match open(&file) {
                    Ok(mut session) => {
                        let _ = ready.send(Ok(()));
                        serve(&mut session, &work);
                    }
                    Err(e) => drop(ready.send(Err(e))),
                }
            })
            .map_err(|e| VoiceError::Recognition(e.to_string()))?;
        let worker = Self {
            inbox,
            turns: 0,
            thread: Some(thread),
        };
        answer.recv().map_err(|_| stopped())??;
        Ok(worker)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.inbox.send(Work::Quit);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the speech recogniser had crashed");
        }
    }
}

/// Loads the model and reads some silence, which prepares the GPU for the first real words.
fn open(file: &std::path::Path) -> Result<Session, VoiceError> {
    let mut session = load(file)?.session().map_err(failed)?;
    for seconds in [1, 5] {
        let silence = vec![0.0; seconds * RATE as usize];
        session
            .run(&silence, &RunOptions::default())
            .map_err(failed)?;
    }
    Ok(session)
}

fn serve(session: &mut Session, work: &Receiver<Work>) {
    let mut turns: Vec<Turn> = Vec::new();
    loop {
        let due = turns.iter().filter_map(Turn::due).min();
        let first = match due {
            _ if turns.iter().any(|t| t.finished) => work.try_recv().ok(),
            Some(at) => match work.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(work) => Some(work),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match work.recv() {
                Ok(work) => Some(work),
                Err(_) => return,
            },
        };
        // Catch up on everything first, so that a reading covers all there is.
        for work in first.into_iter().chain(work.try_iter()) {
            match work {
                Work::Begin(turn) => turns.push(*turn),
                Work::News(id, news) => take(&mut turns, id, news),
                Work::Quit => return,
            }
        }
        // Whoever has finished is waiting for an answer.
        if let Some(i) = turns.iter().position(|t| t.finished) {
            turns.remove(i).end(session);
        } else if let Some(i) = turns
            .iter()
            .position(|t| t.due().is_some_and(|at| at <= Instant::now()))
            && !turns[i].live(session)
        {
            turns.remove(i);
        }
    }
}

fn take(turns: &mut Vec<Turn>, id: u64, news: News) {
    let Some(i) = turns.iter().position(|t| t.id == id) else {
        return;
    };
    let turn = &mut turns[i];
    match news {
        News::Audio(samples) => turn.audio.extend(samples),
        News::Paused => (turn.paused, turn.asked) = (true, true),
        News::Resumed => (turn.paused, turn.asked) = (false, false),
        News::Finished => turn.finished = true,
        News::Dropped => drop(turns.remove(i)),
    }
}
