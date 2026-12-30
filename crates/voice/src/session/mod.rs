//! Listening sessions: the only public way to use the microphone.

mod engine;
mod front;
mod own;
#[cfg(test)]
mod tests;
#[cfg(feature = "parakeet")]
mod upgrade;
mod waiting;

pub use engine::{FINAL_LIMIT, Mode, Parts, SessionConfig};
pub use own::OwnSounds;

use crate::name::{AppleNameCheck, NameCheck};
use crate::recognizer::Pair;
#[cfg(feature = "phonon")]
use crate::speaker::Phonon;
use crate::speaker::Polyglot;
use crate::{
    AppleSynthesizer, EnergyVad, Hearing, LevelMeter, Microphone, PlayerSpeaker, Recognizer,
    Speakers, TextTurn, VoiceError,
};
#[cfg(feature = "parakeet")]
use crate::{SpeechModels, Stage, TurnModel, VoiceActivity};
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

/// One stage, ready to take the place of the one in use.
pub(crate) enum Part {
    Recognizer(Box<dyn Recognizer>),
    #[cfg(feature = "parakeet")]
    Activity(Box<dyn VoiceActivity>),
    #[cfg(feature = "parakeet")]
    Turn(Box<dyn TurnModel>),
}

enum Command {
    WarmUp,
    Hearing,
    Start(Mode),
    Join(Mode),
    Share(Box<dyn OwnSounds>),
    Hold,
    Finish,
    Stop,
    Say(String, Option<String>),
    Hush,
    Rest,
    Vocabulary(Vec<String>),
    Languages(Vec<String>),
    WaitForName(Option<Box<dyn NameCheck>>),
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
    #[cfg(feature = "phonon")]
    phonon: Option<Phonon>,
    worker: Option<JoinHandle<()>>,
}

/// What a session that uses the Mac's own stages knows beside them.
struct System<'a> {
    locale: &'a str,
    #[cfg(feature = "phonon")]
    phonon: Option<Phonon>,
}

impl VoiceSession {
    /// Uses the Mac's microphone, on-device Apple recognition and the system voice.
    /// Opens nothing yet. `locale` is an identifier such as `en-US`. While `hearing` is off, no microphone is opened and
    /// nothing that understands speech is loaded.
    pub fn system(
        locale: &str,
        hearing: Hearing,
        config: SessionConfig,
        events: EventSink,
    ) -> Result<Self, VoiceError> {
        let voice = Polyglot::new(Box::new(AppleSynthesizer::new(1.0)));
        let system = System {
            locale,
            #[cfg(feature = "phonon")]
            phonon: voice.better(),
        };
        let speaker = PlayerSpeaker::new(Box::new(voice), Box::new(Speakers::default()));
        let parts = Parts {
            input: Box::new(Microphone::default()),
            recognizer: Box::new(Pair::apple(vec![locale.into()])),
            speaker: Box::new(speaker.speaking(locale)),
            activity: Box::new(EnergyVad::new()),
            turn: Box::new(TextTurn),
        };
        let session = Self::assemble(parts, Some(system), hearing, config, events)?;
        session.send(Command::WarmUp)?;
        Ok(session)
    }

    /// Uses the given stages and no others.
    pub fn spawn(
        parts: Parts,
        hearing: Hearing,
        config: SessionConfig,
        events: EventSink,
    ) -> Result<Self, VoiceError> {
        Self::assemble(parts, None, hearing, config, events)
    }

    /// With a `system`, downloaded models may replace stages later on.
    fn assemble(
        parts: Parts,
        system: Option<System<'_>>,
        hearing: Hearing,
        config: SessionConfig,
        events: EventSink,
    ) -> Result<Self, VoiceError> {
        let meter = Arc::new(LevelMeter::default());
        let (commands, inbox) = channel();
        #[cfg(feature = "parakeet")]
        let downloaded = Arc::default();
        let worker = Worker {
            engine: Engine::new(parts, hearing, config, events, meter.clone()),
            #[cfg(feature = "parakeet")]
            upgrade: system.as_ref().map(|s| {
                upgrade::Upgrade::new(
                    vec![s.locale.into()],
                    commands.clone(),
                    Arc::clone(&downloaded),
                )
            }),
        };
        #[cfg(not(feature = "parakeet"))]
        let _ = system.as_ref().map(|s| s.locale);
        let worker = std::thread::Builder::new()
            .name("voice".into())
            .spawn(move || worker.run(&inbox))
            .map_err(|e| VoiceError::OpenFailed(e.to_string()))?;
        Ok(Self {
            commands,
            meter,
            #[cfg(feature = "parakeet")]
            downloaded,
            #[cfg(feature = "phonon")]
            phonon: system.and_then(|s| s.phonon),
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

    /// The [`Hearing`] was switched. If it is off now, an open microphone closes, what was half said is dropped, which ends
    /// with `Ended { reason: Stopped }`, and what understands speech leaves the memory. If it is on, that is loaded again.
    pub fn follow_hearing(&self) -> Result<(), VoiceError> {
        self.send(Command::Hearing)
    }

    /// Opens the microphone, and silences the app if it is talking. If the person only types, `Ended { reason: Stopped }`
    /// is all that follows.
    pub fn start(&self, mode: Mode) -> Result<(), VoiceError> {
        self.send(Command::Start(mode))
    }

    /// Opens the microphone while the app may go on talking, for example to hear the answer to a question that is
    /// being asked out loud. The app's own voice is taken out of the sound.
    pub fn join(&self, mode: Mode) -> Result<(), VoiceError> {
        self.send(Command::Join(mode))
    }

    /// Takes the sounds that the app plays by itself out of what the microphone hears, and tells them when the person
    /// speaks.
    pub fn share(&self, sounds: Box<dyn OwnSounds>) -> Result<(), VoiceError> {
        self.send(Command::Share(sounds))
    }

    /// The key that began this stays down. From now on only [`finish`](Self::finish) ends the turn, and no pause does.
    /// Everything that was said since the microphone opened belongs to it.
    pub fn hold(&self) -> Result<(), VoiceError> {
        self.send(Command::Hold)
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

    /// Speaks after anything already queued, in the person's first language. Ignored while they are in the middle of a turn.
    pub fn say(&self, text: impl Into<String>) -> Result<(), VoiceError> {
        self.send(Command::Say(text.into(), None))
    }

    /// The same for a text in another language, such as `he-IL`.
    pub fn say_in(&self, text: impl Into<String>, language: &str) -> Result<(), VoiceError> {
        self.send(Command::Say(text.into(), Some(language.into())))
    }

    /// Listens for the name whenever nothing else is going on, until told otherwise. Uses a microphone that costs nobody
    /// anything, and keeps two seconds of sound in memory. [`stop`](Self::stop) does not end it.
    ///
    /// `NameWatch { on: true }` comes before the `Mic { open: true }` of such a microphone. When the name was heard,
    /// `NameWatch { on: false }` and `Called` follow while the microphone stays open, and the rest is as in hands-free
    /// mode. If nobody goes on within five seconds, `Ended { reason: Idle }` follows without a failure.
    pub fn wait_for_name(&self, on: bool) -> Result<(), VoiceError> {
        let check = on.then(|| Box::new(AppleNameCheck) as Box<dyn NameCheck>);
        self.send(Command::WaitForName(check))
    }

    /// Chooses the languages that are listened for. May be used from another thread, for as long as it takes to find out.
    pub fn languages(&self) -> Languages {
        Languages(self.commands.clone())
    }

    /// The folder with the files of the better English voice, once they are all there. `None` goes back to the voice of the
    /// Mac. Nothing is loaded before the first text. Does nothing for a session made by [`spawn`](Self::spawn).
    #[cfg(feature = "phonon")]
    pub fn use_phonon(&self, folder: Option<std::path::PathBuf>) {
        if let Some(phonon) = &self.phonon {
            phonon.use_folder(folder);
        }
    }

    /// Lets go of the better voice and of the downloaded recogniser until they are needed again, which costs that turn a
    /// moment. A turn that is under way keeps its recogniser.
    pub fn free_memory(&self) -> Result<(), VoiceError> {
        #[cfg(feature = "phonon")]
        if let Some(phonon) = &self.phonon {
            phonon.rest();
        }
        self.send(Command::Rest)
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

/// See [`VoiceSession::languages`].
#[derive(Clone)]
pub struct Languages(Sender<Command>);

impl Languages {
    /// From the next turn on. Identifiers such as `en-US`, the likeliest first, and not more than two, because every one
    /// costs time. Fails once the session is gone.
    pub fn listen_for(&self, languages: Vec<String>) -> Result<(), VoiceError> {
        let sent = self.0.send(Command::Languages(languages));
        sent.map_err(|_| VoiceError::Stopped)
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
            let command = if let Some(pace) = self.engine.pace(Instant::now()) {
                match inbox.recv_timeout(pace) {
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
        let hush = !matches!(command, Command::Join(_));
        match command {
            Command::WarmUp => engine.warm_up(),
            Command::Hearing => {
                // Off: gives back the models of our own, too.
                #[cfg(feature = "parakeet")]
                if let Some(upgrade) = &mut self.upgrade {
                    upgrade.check(engine);
                }
                if engine.hearing.is_on() {
                    engine.prepare_to_hear();
                } else {
                    engine.stop_hearing(now);
                }
            }
            Command::Start(mode) | Command::Join(mode) => {
                #[cfg(feature = "parakeet")]
                if let Some(upgrade) = &mut self.upgrade {
                    upgrade.check(engine);
                }
                if hush {
                    engine.start(mode, now);
                } else {
                    engine.join(mode, now);
                }
            }
            Command::Share(sounds) => engine.share(sounds),
            Command::Hold => engine.hold(now),
            Command::Finish => engine.finish(now),
            Command::Stop => engine.stop(now),
            Command::Say(text, language) => engine.say(&text, language.as_deref()),
            Command::Hush => engine.hush(),
            Command::Rest => engine.rest(),
            Command::Vocabulary(words) => engine.set_vocabulary(words),
            Command::WaitForName(check) => engine.wait_for_name(check),
            Command::Languages(languages) => {
                #[cfg(feature = "parakeet")]
                if let Some(upgrade) = &mut self.upgrade {
                    return upgrade.set_languages(languages, engine);
                }
                engine.adopt(Part::Recognizer(Box::new(Pair::apple(languages))));
            }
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
