//! Uses downloaded models as soon as they are there, and what macOS brings along until then.
//!
//! Loading happens on a thread of its own while the session goes on working. The engine changes over
//! between two turns, so no turn ever sees two recognisers.

use super::Command;
use super::engine::Engine;
use crate::models::{Part, built_in, load};
use crate::{SpeechModels, Stage, VoiceError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

/// A file as it was when it was loaded. A new download makes a different one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Version {
    path: PathBuf,
    modified: Option<SystemTime>,
}

impl Version {
    fn of(path: &Path) -> Self {
        Self {
            path: path.into(),
            modified: std::fs::metadata(path).and_then(|m| m.modified()).ok(),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    BuiltIn,
    Loading(Version),
    InUse(Version),
    /// It would only fail again.
    Refused(Version),
}

pub(super) struct Loaded {
    stage: Stage,
    version: Version,
    part: Result<Part, VoiceError>,
}

pub(super) struct Upgrade {
    locale: String,
    models: Option<SpeechModels>,
    states: [State; Stage::ALL.len()],
    /// The worker's own inbox.
    done: Sender<Command>,
    /// Which stages run on downloaded models, for whoever asks.
    shown: Arc<Mutex<Vec<Stage>>>,
}

impl Upgrade {
    pub fn new(locale: String, done: Sender<Command>, shown: Arc<Mutex<Vec<Stage>>>) -> Self {
        Self {
            locale,
            models: None,
            states: Default::default(),
            done,
            shown,
        }
    }

    pub fn choose(&mut self, models: Option<SpeechModels>, engine: &mut Engine) {
        self.models = models;
        self.check(engine);
    }

    /// Looks for files that arrived or went away. Cheap enough for every start.
    pub fn check(&mut self, engine: &mut Engine) {
        for (i, stage) in Stage::ALL.into_iter().enumerate() {
            let found = self
                .models
                .as_ref()
                .and_then(|m| m.file(stage, &self.locale))
                .map(Version::of);
            let Some(found) = found else {
                if matches!(self.states[i], State::InUse(_)) {
                    tracing::info!(?stage, "the downloaded speech model is gone");
                    engine.adopt(built_in(stage, &self.locale));
                }
                self.states[i] = State::BuiltIn;
                continue;
            };
            match &self.states[i] {
                State::Loading(v) | State::InUse(v) | State::Refused(v) if *v == found => {}
                _ => self.states[i] = self.load(stage, found),
            }
        }
        self.show();
    }

    fn load(&self, stage: Stage, version: Version) -> State {
        let (done, locale, wanted) = (self.done.clone(), self.locale.clone(), version.clone());
        let thread = std::thread::Builder::new()
            .name("speech-models".into())
            .spawn(move || {
                let part = load(stage, &wanted.path, &locale);
                // The session may have ended meanwhile, and then the model is dropped here.
                let _ = done.send(Command::Loaded(Box::new(Loaded {
                    stage,
                    version: wanted,
                    part,
                })));
            });
        match thread {
            Ok(_) => State::Loading(version),
            Err(e) => {
                tracing::warn!(error = %e, ?stage, "cannot load a speech model");
                State::Refused(version)
            }
        }
    }

    pub fn loaded(&mut self, loaded: Loaded, engine: &mut Engine) {
        let Loaded {
            stage,
            version,
            part,
        } = loaded;
        let state = &mut self.states[stage as usize];
        // Something else may be wanted by now.
        if *state != State::Loading(version.clone()) {
            return;
        }
        *state = match part {
            Ok(part) => {
                tracing::info!(?stage, "using the downloaded speech model");
                engine.adopt(part);
                State::InUse(version)
            }
            Err(e) => {
                tracing::warn!(error = %e, ?stage, "the downloaded speech model does not work");
                State::Refused(version)
            }
        };
        self.show();
    }

    fn show(&self) {
        let used = |stage: &Stage| matches!(self.states[*stage as usize], State::InUse(_));
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) =
            Stage::ALL.into_iter().filter(used).collect();
    }
}
