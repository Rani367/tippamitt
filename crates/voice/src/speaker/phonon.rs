//! Phonon 31M, an English voice that runs on the processor and leaves the graphics chip to the language model.
//!
//! It holds 250 MB while it is loaded. So it is loaded for the first text and let go after a while without one.

use super::Pcm;
use crate::{SpeechFile, VoiceError};
use ptts::checkpoint::{Checkpoint, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, Session, SpeechOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const fn file(path: &'static str, bytes: u64, sha256: &'static str) -> SpeechFile {
    SpeechFile {
        repo: "gradium/phonon-31m-en",
        revision: "a924866d9e6e2ad91fc3c797d3ef28587f021026",
        path,
        bytes,
        sha256,
        licence: "Apache-2.0",
    }
}

/// Everything that the voice needs, in one folder.
pub const PHONON: [SpeechFile; 4] = [
    file(
        "model.q8.gguf",
        64_512_352,
        "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae",
    ),
    file(
        "default-voice.safetensors",
        256_136,
        "dc537478eaadc1a5257fcda2e3501ab81e14c111a5d95a5838f350db2afd0f1a",
    ),
    file(
        "tokenizer.json",
        277_967,
        "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936",
    ),
    file(
        "config.json",
        4_634,
        "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85",
    ),
];

/// Without a text for this long, the memory is worth more than the quarter of a second that loading takes.
const IDLE: Duration = Duration::from_secs(5 * 60);

/// Says the same text in another way, if this voice fails before the first sound.
pub(super) type Otherwise = Box<dyn FnOnce() -> Result<Receiver<Pcm>, VoiceError> + Send>;

enum Work {
    Say {
        text: String,
        out: Sender<Pcm>,
        turn: u64,
        otherwise: Otherwise,
    },
    /// Lets go of the memory.
    Rest,
}

/// Shared by the voice and those who look after its files and its memory.
#[derive(Clone)]
pub(crate) struct Phonon {
    inbox: Sender<Work>,
    /// `None` while the files are not all there, and after they did not work.
    folder: Arc<Mutex<Option<PathBuf>>>,
}

impl Phonon {
    /// Files of another size have not arrived completely, or are not the ones that this was tested with. Their content was
    /// checked when they were downloaded.
    pub fn use_folder(&self, folder: Option<PathBuf>) {
        let is_whole = |folder: &PathBuf| {
            PHONON.iter().all(|file| {
                std::fs::metadata(folder.join(file.path))
                    .is_ok_and(|m| m.is_file() && m.len() == file.bytes)
            })
        };
        let folder = folder.filter(is_whole);
        let is_gone = folder.is_none();
        self.set(folder);
        if is_gone {
            self.rest();
        }
    }

    pub fn rest(&self) {
        // Without its thread there is nothing in memory.
        let _ = self.inbox.send(Work::Rest);
    }

    fn set(&self, folder: Option<PathBuf>) {
        *self.folder.lock().unwrap_or_else(PoisonError::into_inner) = folder;
    }

    fn folder(&self) -> Option<PathBuf> {
        self.folder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

pub(crate) struct PhononSynthesizer {
    phonon: Phonon,
    turn: u64,
    /// Texts before this one are not wanted any more.
    wanted_from: Arc<AtomicU64>,
}

impl PhononSynthesizer {
    /// Loads nothing yet.
    pub fn start() -> Result<Self, VoiceError> {
        let (inbox, work) = channel();
        let phonon = Phonon {
            inbox,
            folder: Arc::default(),
        };
        let wanted_from = Arc::<AtomicU64>::default();
        let worker = Worker {
            folder: phonon.folder.clone(),
            wanted_from: wanted_from.clone(),
            loaded: None,
        };
        std::thread::Builder::new()
            .name("phonon".into())
            .spawn(move || worker.run(&work))
            .map_err(|e| VoiceError::Playback(e.to_string()))?;
        Ok(Self {
            phonon,
            turn: 0,
            wanted_from,
        })
    }

    pub fn handle(&self) -> Phonon {
        self.phonon.clone()
    }

    pub fn is_ready(&self) -> bool {
        self.phonon.folder().is_some()
    }

    /// `None` if it cannot, and then `otherwise` was not used.
    pub fn render(&mut self, text: &str, otherwise: Otherwise) -> Option<Receiver<Pcm>> {
        let (out, audio) = channel();
        self.turn += 1;
        let work = Work::Say {
            text: spelled(text),
            out,
            turn: self.turn,
            otherwise,
        };
        self.phonon.inbox.send(work).ok().map(|()| audio)
    }

    /// Takes effect after the piece in hand, which is 80 ms of sound.
    pub fn stop(&mut self) {
        self.wanted_from.store(self.turn + 1, Ordering::Release);
    }
}

/// Left alone, it stresses the wrong syllable: "tip-EMM-ett".
fn spelled(text: &str) -> String {
    text.replace("Tippamitt", "Tippa mitt")
}

struct Worker {
    folder: Arc<Mutex<Option<PathBuf>>>,
    wanted_from: Arc<AtomicU64>,
    loaded: Option<Loaded>,
}

struct Loaded {
    folder: PathBuf,
    session: Session,
    rate: u32,
}

impl Loaded {
    fn from(folder: &Path) -> Result<Self, ptts::Error> {
        let options = ResolveOptions {
            quant: Quant::Q80,
            weights: None,
        };
        let files = Checkpoint::resolve(folder, options)?;
        let mut synth = files.builder(Lang::En).device(DeviceKind::Cpu).build()?;
        files.register_voices(&mut synth);
        Ok(Self {
            folder: folder.into(),
            session: synth.session_default(&SpeechOptions::default())?,
            rate: synth.sample_rate(),
        })
    }
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Work>) {
        loop {
            let work = if self.loaded.is_some() {
                match inbox.recv_timeout(IDLE) {
                    Err(RecvTimeoutError::Timeout) => Work::Rest,
                    Err(RecvTimeoutError::Disconnected) => return,
                    Ok(work) => work,
                }
            } else {
                match inbox.recv() {
                    Ok(work) => work,
                    Err(_) => return,
                }
            };
            match work {
                Work::Rest => self.loaded = None,
                Work::Say {
                    text,
                    out,
                    turn,
                    otherwise,
                } => {
                    if self.is_wanted(turn) {
                        self.say(&text, &out, turn, otherwise);
                    }
                    let _ = out.send(Pcm::End);
                }
            }
        }
    }

    fn is_wanted(&self, turn: u64) -> bool {
        turn >= self.wanted_from.load(Ordering::Acquire)
    }

    fn say(&mut self, text: &str, out: &Sender<Pcm>, turn: u64, otherwise: Otherwise) {
        let mut has_begun = false;
        let Err(why) = self.speak(text, out, turn, &mut has_begun) else {
            return;
        };
        tracing::warn!(error = %why, "the better voice does not work, so the Mac speaks");
        self.loaded = None;
        *self.folder.lock().unwrap_or_else(PoisonError::into_inner) = None;
        // Half a sentence from each would only confuse.
        if has_begun {
            return;
        }
        match otherwise() {
            Ok(audio) => {
                while self.is_wanted(turn)
                    && let Ok(pcm @ Pcm::Samples { .. }) =
                        audio.recv_timeout(Duration::from_secs(5))
                    && out.send(pcm).is_ok()
                {}
            }
            Err(e) => tracing::warn!(error = %e, "the Mac does not speak either"),
        }
    }

    fn speak(
        &mut self,
        text: &str,
        out: &Sender<Pcm>,
        turn: u64,
        has_begun: &mut bool,
    ) -> Result<(), VoiceError> {
        let failed = |e: ptts::Error| VoiceError::Playback(e.to_string());
        let folder = self
            .folder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| VoiceError::Playback("its files are gone".into()))?;
        let loaded = match self.loaded.take() {
            Some(loaded) if loaded.folder == folder => loaded,
            _ => Loaded::from(&folder).map_err(failed)?,
        };
        let loaded = self.loaded.insert(loaded);
        for piece in loaded.session.stream(text).map_err(failed)? {
            let mono = piece.map_err(failed)?;
            let is_wanted = turn >= self.wanted_from.load(Ordering::Acquire);
            let rate = loaded.rate;
            // Dropping the stream ends the work.
            if !is_wanted || out.send(Pcm::Samples { mono, rate }).is_err() {
                break;
            }
            *has_begun = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::RecvError;

    fn otherwise(value: f32) -> Otherwise {
        Box::new(move || {
            let (sender, audio) = channel();
            let mono = vec![value; 10];
            let _ = sender.send(Pcm::Samples { mono, rate: 8_000 });
            let _ = sender.send(Pcm::End);
            Ok(audio)
        })
    }

    #[test]
    fn files_that_are_not_whole_are_not_used() {
        let dir = std::env::temp_dir().join(format!("phonon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let voice = PhononSynthesizer::start().unwrap();
        for file in PHONON {
            voice.handle().use_folder(Some(dir.clone()));
            assert!(!voice.is_ready(), "before {}", file.path);
            // Takes no space on the disk.
            let whole = std::fs::File::create(dir.join(file.path)).unwrap();
            whole.set_len(file.bytes).unwrap();
        }
        voice.handle().use_folder(Some(dir.clone()));
        assert!(voice.is_ready());

        // Right in size and full of zeros: the Mac says the same sentence, and nobody tries this again.
        let mut voice = voice;
        let audio = voice.render("Done.", otherwise(0.5)).unwrap();
        let wait = Duration::from_secs(20);
        let first = audio.recv_timeout(wait).unwrap();
        assert!(
            matches!(first, Pcm::Samples { rate: 8_000, .. }),
            "{first:?}"
        );
        assert_eq!(audio.recv_timeout(wait), Ok(Pcm::End));
        assert_eq!(audio.recv(), Err(RecvError));
        assert!(!voice.is_ready());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_text_that_was_stopped_is_never_begun() {
        let mut voice = PhononSynthesizer::start().unwrap();
        // Holds the worker until both texts are in line.
        let (go, wait) = channel::<()>();
        let (begins, begun) = channel::<()>();
        let slow: Otherwise = Box::new(move || {
            let _ = begins.send(());
            let _ = wait.recv();
            Err(VoiceError::Stopped)
        });
        let _first = voice.render("One.", slow).unwrap();
        // Otherwise the stop may come before the first one, and nobody would wait.
        begun.recv().unwrap();
        let second = voice.render("Two.", otherwise(0.5)).unwrap();
        voice.stop();
        go.send(()).unwrap();
        assert_eq!(second.recv(), Ok(Pcm::End));
        let third = voice.render("Three.", otherwise(0.5)).unwrap();
        assert!(matches!(third.recv(), Ok(Pcm::Samples { .. })));
    }

    /// Real files, from the folder used for measurements. Nothing is played.
    #[test]
    fn it_speaks_and_can_be_interrupted() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.bench/models")
            .join(PHONON[0].repo);
        let mut voice = PhononSynthesizer::start().unwrap();
        voice.handle().use_folder(Some(folder));
        if !voice.is_ready() {
            eprintln!("skipped: the voice is not on this Mac");
            return;
        }
        let never = || -> Otherwise { Box::new(|| panic!("the better voice has to do it")) };
        let wait = Duration::from_secs(60);
        let hear = |audio: Receiver<Pcm>| {
            let mut all = Vec::new();
            while let Pcm::Samples { mono, rate } = audio.recv_timeout(wait).unwrap() {
                assert_eq!(rate, 24_000);
                all.extend(mono);
            }
            all
        };
        for _ in 0..2 {
            let sound = hear(voice.render("I sent it to Sam.", never()).unwrap());
            let seconds = sound.len() as f32 / 24_000.0;
            assert!((0.7..4.0).contains(&seconds), "{seconds} s");
            let peak = sound.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
            assert!((0.05..=1.0).contains(&peak), "{peak}");
            // Loaded again for the second one.
            voice.handle().rest();
        }
        let long = "This sentence is long. ".repeat(40);
        let audio = voice.render(&long, never()).unwrap();
        assert!(matches!(audio.recv_timeout(wait), Ok(Pcm::Samples { .. })));
        voice.stop();
        let rest = hear(audio).len() as f32 / 24_000.0;
        assert!(rest < 20.0, "{rest} s after the stop");
        assert!(voice.is_ready());
    }

    #[test]
    fn its_own_name_is_written_as_it_sounds() {
        assert_eq!(spelled("Tippamitt’s files"), "Tippa mitt’s files");
        assert_eq!(spelled("Tip is ready"), "Tip is ready");
    }
}
