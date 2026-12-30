//! Sounds in memory, and the errands that take longer than a sound may wait.

use crate::{Clip, Cue, Facts, Library, SoundError, Surroundings};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
    thread,
};

#[derive(Default)]
pub(crate) struct Shelf {
    pub clips: HashMap<String, Arc<Clip>>,
    /// On their way.
    pub asked: HashSet<String>,
    last_id: u64,
}

impl Shelf {
    pub fn get(&self, name: &str) -> Option<Arc<Clip>> {
        self.clips.get(name).cloned()
    }

    pub fn put(&mut self, name: String, clip: Clip) -> Arc<Clip> {
        let clip = Arc::new(clip);
        self.clips.insert(name, clip.clone());
        clip
    }

    /// For the next voice.
    pub fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

pub(crate) enum Errand {
    Load(Arc<Library>, String),
    Look,
}

pub(crate) enum Answer {
    Loaded(String, Result<Clip, SoundError>),
    Looked(Facts),
}

/// Its thread begins with the first errand.
pub(crate) struct Helper {
    errands: Option<Sender<Errand>>,
    pub surroundings: Arc<dyn Surroundings>,
    answer: Arc<dyn Fn(Answer) + Send + Sync>,
}

impl Helper {
    pub fn new(
        surroundings: Arc<dyn Surroundings>,
        answer: impl Fn(Answer) + Send + Sync + 'static,
    ) -> Self {
        Self {
            errands: None,
            surroundings,
            answer: Arc::new(answer),
        }
    }

    pub fn send(&mut self, errand: Errand) {
        if self.errands.is_none() {
            let (errands, list) = channel();
            let (surroundings, answer) = (self.surroundings.clone(), self.answer.clone());
            let work = move || {
                for errand in list {
                    answer(match errand {
                        Errand::Load(library, name) => {
                            let clip = library.load(&name);
                            Answer::Loaded(name, clip)
                        }
                        Errand::Look => Answer::Looked(surroundings.look()),
                    });
                }
            };
            match thread::Builder::new()
                .name("sound-files".into())
                .spawn(work)
            {
                Ok(_) => self.errands = Some(errands),
                Err(e) => return tracing::warn!("no music: {e}"),
            }
        }
        if let Some(errands) = &self.errands {
            let _ = errands.send(errand);
        }
    }
}

/// Picks takes. Never the last one again.
pub(crate) struct Dice {
    state: u64,
    last: HashMap<Cue, usize>,
}

impl Dice {
    pub fn new() -> Self {
        // Nothing but variety depends on this.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |t| t.as_nanos() as u64);
        Self {
            state: seed | 1,
            last: HashMap::new(),
        }
    }

    /// From 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 40) as f32 / (1_u64 << 24) as f32
    }

    /// One of its files.
    pub fn pick(&mut self, cue: Cue) -> &'static str {
        let takes = cue.takes();
        if takes.len() == 1 {
            return takes[0];
        }
        let last = self.last.get(&cue).copied();
        let choices = takes.len() - usize::from(last.is_some());
        let mut pick = ((self.roll() * choices as f32) as usize).min(choices - 1);
        if last.is_some_and(|last| pick >= last) {
            pick += 1;
        }
        self.last.insert(cue, pick);
        takes[pick]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_take_comes_and_none_twice_in_a_row() {
        let mut dice = Dice::new();
        for cue in [Cue::Step, Cue::Bark, Cue::Paw, Cue::Leaf] {
            let picks: Vec<&str> = (0..200).map(|_| dice.pick(cue)).collect();
            assert!(picks.windows(2).all(|w| w[0] != w[1]), "{cue:?}");
            assert_eq!(
                picks.iter().collect::<HashSet<_>>().len(),
                cue.takes().len()
            );
        }
        assert!((0..1_000).all(|_| (0.0..=1.0).contains(&dice.roll())));
    }
}
