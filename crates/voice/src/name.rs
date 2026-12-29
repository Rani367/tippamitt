//! Was it really the name? The recogniser never spells it right, but what it writes sounds like it: "Hey, tipper mate",
//! "Hey, to permit". So the first word has to be a greeting, and of the words after it only the consonants are
//! compared. Those made at the same place in the mouth count as one.
//!
//! This is generous, because the detector has already heard something like the name in the sound. Alone it would take most
//! sentences that begin with "Hey".

use crate::VoiceError;
use crate::recognizer::within;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

/// Takes a closer look at sound that might hold the name.
pub trait NameCheck: Send {
    /// `heard` is the sound so far. More follows through [`NameTrial::feed`].
    fn begin(&mut self, heard: &[f32]) -> Result<Box<dyn NameTrial>, VoiceError>;
}

/// One look. Dropping it ends the work. Calls must not block.
pub trait NameTrial: Send {
    fn feed(&mut self, samples: &[f32]);
    fn poll(&mut self) -> Verdict;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Not known yet.
    Open,
    /// It was the name, which ended this many seconds after the first sample.
    Name { end: f32 },
    /// It was something else, or nobody can tell.
    Other,
}

type Emit = unsafe extern "C" fn(*mut c_void, i32, i32, f32, *const u8, isize);
type Release = unsafe extern "C" fn(*mut c_void);

unsafe extern "C" {
    safe fn sky_name_prepare() -> i32;
    fn sky_name_open(context: *mut c_void, emit: Emit, release: Release) -> *mut c_void;
    fn sky_name_feed(handle: *mut c_void, samples: *const f32, count: isize);
    fn sky_name_settle(handle: *mut c_void);
    fn sky_name_close(handle: *mut c_void);
}

/// Apple's English recogniser, whatever the person speaks. Needs macOS 26.
#[derive(Debug, Default)]
pub struct AppleNameCheck;

impl AppleNameCheck {
    /// Makes sure that the English model is there, and lets macOS fetch it from Apple if it is not. Blocks, possibly for
    /// minutes. Shows nothing and asks nothing.
    pub fn prepare() -> Result<(), VoiceError> {
        const LIMIT: Duration = Duration::from_secs(60 * 60);
        match within(LIMIT, || sky_name_prepare())? {
            0 => Ok(()),
            2 => Err(VoiceError::UnsupportedLanguage("en-US".into())),
            _ => Err(VoiceError::MissingLanguage("en-US".into())),
        }
    }
}

impl NameCheck for AppleNameCheck {
    fn begin(&mut self, heard: &[f32]) -> Result<Box<dyn NameTrial>, VoiceError> {
        let (sender, news) = channel();
        let context = Box::into_raw(Box::new(sender)).cast::<c_void>();
        // SAFETY: Swift passes `context` to `release` exactly once, after the last `emit`, even if it returns null.
        let handle = unsafe { sky_name_open(context, emit, release) };
        let handle = NonNull::new(handle)
            .ok_or_else(|| VoiceError::Recognition("the name cannot be checked".into()))?;
        let mut trial = AppleTrial {
            handle,
            news,
            words: Vec::new(),
            has_asked: false,
        };
        trial.feed(heard);
        Ok(Box::new(trial))
    }
}

enum News {
    /// Everything since the last final result, without times.
    Live(String),
    /// Lines of an end in seconds, a tab and a word.
    Final(String),
    Over,
}

struct AppleTrial {
    handle: NonNull<c_void>,
    news: Receiver<News>,
    words: Vec<Word>,
    /// Live text sounded like the name, so the times were asked for.
    has_asked: bool,
}

// SAFETY: the Swift object may be used from any thread, one call at a time, and `&mut self` or ownership guards every call.
unsafe impl Send for AppleTrial {}

impl NameTrial for AppleTrial {
    fn feed(&mut self, samples: &[f32]) {
        // SAFETY: the handle is live until drop, and Swift copies the samples before returning.
        unsafe {
            sky_name_feed(
                self.handle.as_ptr(),
                samples.as_ptr(),
                samples.len() as isize,
            )
        }
    }

    fn poll(&mut self) -> Verdict {
        loop {
            match self.news.try_recv() {
                Ok(News::Live(text)) => {
                    let so_far = self.words.iter().map(|w| w.text.as_str());
                    let words: Vec<Word> = so_far
                        .chain(text.split_whitespace())
                        .map(|w| Word {
                            text: w.into(),
                            end: 0.0,
                        })
                        .collect();
                    if !self.has_asked && end_of_name(&words).is_some() {
                        self.has_asked = true;
                        // SAFETY: the handle is live until drop.
                        unsafe { sky_name_settle(self.handle.as_ptr()) }
                    }
                }
                Ok(News::Final(lines)) => {
                    self.words.extend(lines.lines().filter_map(Word::parse));
                    if let Some(end) = end_of_name(&self.words) {
                        return Verdict::Name { end };
                    }
                    // The next live text may complete it.
                    self.has_asked = false;
                }
                Ok(News::Over) | Err(TryRecvError::Disconnected) => return Verdict::Other,
                Err(TryRecvError::Empty) => return Verdict::Open,
            }
        }
    }
}

impl Drop for AppleTrial {
    fn drop(&mut self) {
        // SAFETY: this is the only release of the handle. Callbacks that still run keep `context` alive.
        unsafe { sky_name_close(self.handle.as_ptr()) }
    }
}

/// SAFETY: called by Swift with the sender from `begin` and `length` readable bytes. `kind` matches `TextKind` in
/// swift/Bridge.swift.
unsafe extern "C" fn emit(
    context: *mut c_void,
    kind: i32,
    _: i32,
    _: f32,
    text: *const u8,
    length: isize,
) {
    // SAFETY: `context` stays valid until `release`, and `Sender` may be shared between threads.
    let sender = unsafe { &*context.cast::<Sender<News>>() };
    // SAFETY: Swift passes a pointer that is never null, with its exact length.
    let bytes = unsafe { std::slice::from_raw_parts(text, length.max(0) as usize) };
    let text = String::from_utf8_lossy(bytes).into_owned();
    let news = match kind {
        0 => News::Final(text),
        1 => News::Live(text),
        _ => News::Over,
    };
    // The trial may be over, and then nobody wants the text.
    let _ = sender.send(news);
}

/// SAFETY: called by Swift exactly once per `context`, after the last `emit`.
unsafe extern "C" fn release(context: *mut c_void) {
    drop(unsafe { Box::from_raw(context.cast::<Sender<News>>()) });
}

/// One word of the transcript, and where it ends in the audio, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Word {
    pub text: String,
    pub end: f32,
}

impl Word {
    fn parse(line: &str) -> Option<Self> {
        let (end, text) = line.split_once('\t')?;
        Some(Self {
            text: text.into(),
            end: end.parse().ok()?,
        })
    }
}

/// How "hey" is written when somebody says it to Tip.
const GREETINGS: &[&str] = &[
    "hey", "hay", "hi", "heya", "ey", "hate", "ok", "okay", "hae", "haye", "k",
];
/// Somebody may have been speaking just before.
const EARLIEST: usize = 5;
/// "Hey Tippamitt" in the classes of [`class`].
const NAME: &[u8] = b"htpmt";
/// Beyond this it is something else.
const FARTHEST: f32 = 2.7;
/// The name takes no more words than this, however it is written.
const MOST_WORDS: usize = 6;
/// A letter too many counts less than a wrong or a missing one.
const EXTRA: f32 = 0.7;

fn class(c: char) -> Option<u8> {
    Some(match c {
        't' | 'd' => b't',
        'p' | 'b' | 'f' | 'v' => b'p',
        'm' | 'n' => b'm',
        'k' | 'g' | 'c' | 'q' => b'k',
        's' | 'z' | 'x' | 'j' => b's',
        'l' | 'r' => b'l',
        'h' => b'h',
        'w' => b'w',
        _ => return None,
    })
}

/// The consonants of some words, without doubled ones.
fn bones<'a>(words: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for word in words {
        // "Th", "ph", "ck", "sh", "ch" and "wh" are one sound.
        let mut word = word.to_lowercase();
        for (two, one) in [
            ("th", "t"),
            ("ph", "f"),
            ("ck", "k"),
            ("sh", "s"),
            ("ch", "s"),
            ("wh", "w"),
        ] {
            word = word.replace(two, one);
        }
        for k in word.chars().filter_map(class) {
            if k == b'h' || out.last() != Some(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// Cost of turning each beginning of `said` into the name.
fn costs(said: &[u8]) -> Vec<f32> {
    let mut row: Vec<f32> = (0..=NAME.len()).map(|i| i as f32).collect();
    let mut out = vec![row[NAME.len()]];
    for (i, x) in said.iter().enumerate() {
        let mut above = row[0];
        row[0] = (i + 1) as f32 * EXTRA;
        for (j, y) in NAME.iter().enumerate() {
            let changed = above + f32::from(u8::from(x != y));
            above = row[j + 1];
            row[j + 1] = changed.min(above + EXTRA).min(row[j] + 1.0);
        }
        out.push(row[NAME.len()]);
    }
    out
}

/// Where the name ends, if it is there. What follows is the request.
pub(crate) fn end_of_name(words: &[Word]) -> Option<f32> {
    let is_greeting = |w: &Word| {
        let bare: String = w.text.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        let bare = bare.to_lowercase();
        // It also runs into the name: "Heyate to permit".
        GREETINGS.contains(&bare.as_str()) || bare.starts_with("hey")
    };
    let starts = (0..words.len().min(EARLIEST)).filter(|i| is_greeting(&words[*i]));
    starts.map(|i| &words[i..]).find_map(|words| {
        let mut said = bones(words.iter().take(MOST_WORDS + 1).map(|w| w.text.as_str()));
        said.truncate(9);
        let nearest = costs(&said).into_iter().fold(f32::MAX, f32::min);
        if nearest > FARTHEST {
            return None;
        }
        // As many words as sound most like it, and a comma is a sign that it ends there.
        let cost = |n: usize| {
            let whole = costs(&bones(words[..n].iter().map(|w| w.text.as_str())));
            let stops = words[n - 1].text.ends_with([',', '.', '!', '?']);
            whole.last().copied().unwrap_or(f32::MAX) - if stops { 0.6 } else { 0.0 }
                + 0.05 * n as f32
        };
        let n = (1..=words.len().min(MOST_WORDS)).min_by(|a, b| cost(*a).total_cmp(&cost(*b)))?;
        Some(words[n - 1].end)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every word takes a tenth of a second.
    fn words(text: &str) -> Vec<Word> {
        let words = text.split_whitespace().enumerate();
        words
            .map(|(i, w)| Word {
                text: w.into(),
                end: (i + 1) as f32 / 10.0,
            })
            .collect()
    }

    #[test]
    fn what_the_recogniser_makes_of_the_name_is_found() {
        for (text, name) in [
            ("Hey Tippamitt, open Safari.", 2),
            ("Hey, tipper mate, turn it down a bit.", 3),
            ("Hey tip permit, empty the trash.", 3),
            ("Hey, to permit, rename this file.", 3),
            ("Hey, tip of it, what's the weather like?", 4),
            ("Hey, tigamit, rename this file.", 2),
            ("Hey, tape on it, set a timer.", 4),
            ("later. Hey, tipper mate, set a timer.", 4),
            ("Hey Tippamitt", 2),
            ("Heyate to permit, find my invoice.", 3),
        ] {
            assert_eq!(
                end_of_name(&words(text)),
                Some(name as f32 / 10.0),
                "{text}"
            );
        }
    }

    #[test]
    fn a_line_from_the_recogniser_is_a_word_and_its_end() {
        let word = Word::parse("2.58\tmate,").unwrap();
        assert_eq!((word.text.as_str(), word.end), ("mate,", 2.58));
        assert_eq!(Word::parse("mate"), None);
        assert_eq!(Word::parse("soon\tmate"), None);
    }

    #[test]
    fn other_speech_is_not_the_name() {
        for text in [
            "What's the weather like today?",
            "Strange, they evolve more quickly than the standard library.",
            "Hey guys, welcome back.",
            "Okay so where were we",
            "The permit came through.",
            "",
        ] {
            assert_eq!(end_of_name(&words(text)), None, "{text}");
        }
    }
}
