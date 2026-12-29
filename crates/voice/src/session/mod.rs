//! Listening sessions: the only public way to use the microphone.

mod engine;
mod front;
#[cfg(test)]
mod tests;
#[cfg(feature = "parakeet")]
mod upgrade;

pub use engine::{FINAL_LIMIT, Mode, Parts, SessionConfig};

use crate::{
    AppleRecognizer, AppleSynthesizer, EnergyVad, LevelMeter, Microphone, PlayerSpeaker, Speakers,
    TextTurn, VoiceError,
};
#[cfg(feature = "parakeet")]
use crate::{SpeechModels, Stage};
use contract::voice::VoiceEvent;
use engine::Engine;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
#[cfg(feature = "parakeet")]
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Receives events on the voice worker thread, so it must return quickly. A channel sender is ideal.
pub type EventSink = Box<dyn Fn(VoiceEvent) + Send>;

const TICK: Duration = Duration::from_millis(10);

enum Command {
    WarmUp,
    Start(Mode),
    Finish,
    Stop,
    Say(String),
    Hush,
    Vocabulary(Vec<String>),
    #[cfg(feature = "parakeet")]
    Models(Option<SpeechModels>),
    #[cfg(feature = "parakeet")]
    Loaded(Box<upgrade::Loaded>),
    Shutdown,
}

/// Owns the microphone, the recogniser and the loudspeaker on one worker thread.
///
/// Calls return at once and results arrive as events. The event order for one push-to-talk turn is
/// `Mic { open: true }`, any number of `Partial`, `Paused` and `Resumed`, `Mic { open: false }`, then
/// one `Final` or `Failed` within [`FINAL_LIMIT`], and `Ended` last. After [`stop`](Self::stop) only
/// `Mic { open: false }` and `Ended` follow. Starting again before the end replaces it: `Ended`
/// always means that nothing is recorded and nothing is owed.
///
/// Dropping the session closes the microphone before it returns. It waits for the worker, which can
/// take up to half a minute if the system's speech service hangs, so drop it off the main thread.
pub struct VoiceSession {
    commands: Sender<Command>,
    meter: Arc<LevelMeter>,
    #[cfg(feature = "parakeet")]
    downloaded: Arc<Mutex<Vec<Stage>>>,
    worker: Option<JoinHandle<()>>,
}

impl VoiceSession {
    /// Uses the Mac's microphone, on-device Apple recognition and the system voice.
    /// Opens nothing yet. `locale` is an identifier such as `en-US`.
    pub fn system(
        locale: &str,
        config: SessionConfig,
        events: EventSink,
    ) -> Result<Self, VoiceError> {
        let voice = AppleSynthesizer::new(locale, 1.0);
        let parts = Parts {
            input: Box::new(Microphone::default()),
            recognizer: Box::new(AppleRecognizer::new(locale)),
            speaker: Box::new(PlayerSpeaker::new(
                Box::new(voice),
                Box::new(Speakers::default()),
            )),
            activity: Box::new(EnergyVad::new()),
            turn: Box::new(TextTurn),
        };
        let session = Self::with_locale(parts, Some(locale), config, events)?;
        session.send(Command::WarmUp)?;
        Ok(session)
    }

    /// Uses the given stages and no others.
    pub fn spawn(
        parts: Parts,
        config: SessionConfig,
        events: EventSink,
    ) -> Result<Self, VoiceError> {
        Self::with_locale(parts, None, config, events)
    }

    /// With a `locale`, downloaded models may replace stages later on.
    fn with_locale(
        parts: Parts,
        locale: Option<&str>,
        config: SessionConfig,
        events: EventSink,
    ) -> Result<Self, VoiceError> {
        let meter = Arc::new(LevelMeter::default());
        let (commands, inbox) = channel();
        #[cfg(feature = "parakeet")]
        let downloaded = Arc::default();
        let worker = Worker {
            engine: Engine::new(parts, config, events, meter.clone()),
            #[cfg(feature = "parakeet")]
            upgrade: locale.map(|l| {
                upgrade::Upgrade::new(l.into(), commands.clone(), Arc::clone(&downloaded))
            }),
        };
        #[cfg(not(feature = "parakeet"))]
        let _ = locale;
        let worker = std::thread::Builder::new()
            .name("voice".into())
            .spawn(move || worker.run(&inbox))
            .map_err(|e| VoiceError::OpenFailed(e.to_string()))?;
        Ok(Self {
            commands,
            meter,
            #[cfg(feature = "parakeet")]
            downloaded,
            worker: Some(worker),
        })
    }

    /// Tells where downloaded speech models are, or will be.
    ///
    /// The session looks there now and at every [`start`](Self::start). Each file that is complete
    /// is loaded in the background and takes over its stage between two turns. Until then, and
    /// whenever a file is missing or does not work, the session goes on with what macOS brings
    /// along. `None` goes back to that at once. Only for sessions made by [`system`](Self::system).
    #[cfg(feature = "parakeet")]
    pub fn use_models(&self, models: Option<SpeechModels>) -> Result<(), VoiceError> {
        self.send(Command::Models(models))
    }

    /// The stages that run on downloaded models by now.
    #[cfg(feature = "parakeet")]
    pub fn downloaded_stages(&self) -> Vec<Stage> {
        self.downloaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Opens the microphone, and silences the app if it is talking.
    pub fn start(&self, mode: Mode) -> Result<(), VoiceError> {
        self.send(Command::Start(mode))
    }

    /// The person let go of the key: close the microphone and transcribe what was said.
    /// In hands-free mode this ends the current turn, if there is one, and stops listening.
    pub fn finish(&self) -> Result<(), VoiceError> {
        self.send(Command::Finish)
    }

    /// Closes the microphone and throws away anything not yet reported.
    pub fn stop(&self) -> Result<(), VoiceError> {
        self.send(Command::Stop)
    }

    /// Speaks after anything already queued. Ignored while the person is in the middle of a turn.
    pub fn say(&self, text: impl Into<String>) -> Result<(), VoiceError> {
        self.send(Command::Say(text.into()))
    }

    /// Stops talking, with a short fade.
    pub fn hush(&self) -> Result<(), VoiceError> {
        self.send(Command::Hush)
    }

    /// Names the person is likely to say. Used from the next turn on.
    pub fn set_vocabulary(&self, words: Vec<String>) -> Result<(), VoiceError> {
        self.send(Command::Vocabulary(words))
    }

    /// Shared with the interface, which reads it on its own schedule.
    pub fn meter(&self) -> Arc<LevelMeter> {
        self.meter.clone()
    }

    fn send(&self, command: Command) -> Result<(), VoiceError> {
        self.commands.send(command).map_err(|_| VoiceError::Stopped)
    }
}

impl Drop for VoiceSession {
    fn drop(&mut self) {
        let _ = self.send(Command::Shutdown);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::error!("the voice worker had crashed");
        }
    }
}

struct Worker {
    engine: Engine,
    #[cfg(feature = "parakeet")]
    upgrade: Option<upgrade::Upgrade>,
}

impl Worker {
    /// However this returns or unwinds, dropping the engine closes the microphone.
    fn run(mut self, inbox: &Receiver<Command>) {
        loop {
            let command = if self.engine.busy() {
                match inbox.recv_timeout(TICK) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match inbox.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                }
            };
            match command {
                Some(Command::Shutdown) => return,
                Some(command) => self.obey(command, Instant::now()),
                None => {}
            }
            self.engine.tick(Instant::now());
        }
    }

    fn obey(&mut self, command: Command, now: Instant) {
        let engine = &mut self.engine;
        match command {
            Command::WarmUp => engine.warm_up(),
            Command::Start(mode) => {
                #[cfg(feature = "parakeet")]
                if let Some(upgrade) = &mut self.upgrade {
                    upgrade.check(engine);
                }
                engine.start(mode, now);
            }
            Command::Finish => engine.finish(now),
            Command::Stop => engine.stop(),
            Command::Say(text) => engine.say(&text),
            Command::Hush => engine.hush(),
            Command::Vocabulary(words) => engine.set_vocabulary(words),
            #[cfg(feature = "parakeet")]
            Command::Models(models) => {
                if let Some(upgrade) = &mut self.upgrade {
                    upgrade.choose(models, engine);
                }
            }
            #[cfg(feature = "parakeet")]
            Command::Loaded(loaded) => {
                if let Some(upgrade) = &mut self.upgrade {
                    upgrade.loaded(*loaded, engine);
                }
            }
            Command::Shutdown => {}
        }
    }
}
