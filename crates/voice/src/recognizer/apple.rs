//! Apple's on-device recognisers, through the Swift bridge.
//!
//! macOS 26 and later use SpeechAnalyzer. Older systems use SFSpeechRecognizer, and only if it can
//! work without a server.

use super::{Recognizer, Transcript, Update, Utterance};
use crate::VoiceError;
use std::ffi::{CString, c_char, c_void};
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

type Emit = unsafe extern "C" fn(*mut c_void, i32, *const u8, isize);
type Release = unsafe extern "C" fn(*mut c_void);

unsafe extern "C" {
    fn sky_asr_prepare(locale: *const c_char) -> i32;
    fn sky_asr_open(
        locale: *const c_char,
        words: *const c_char,
        context: *mut c_void,
        emit: Emit,
        release: Release,
    ) -> *mut c_void;
    fn sky_asr_feed(handle: *mut c_void, samples: *const f32, count: isize);
    fn sky_asr_finish(handle: *mut c_void);
    fn sky_asr_close(handle: *mut c_void);
}

/// Matches `TextKind` in swift/Bridge.swift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The next piece of final text.
    Committed,
    /// Replaces the previous tentative text.
    Tentative,
    Done,
    Failed,
}

pub struct AppleRecognizer {
    locale: String,
}

/// Loading the model takes a few seconds at worst. Beyond this the system service hangs.
const PREPARE_LIMIT: Duration = Duration::from_secs(30);

/// Runs `work` on a thread of its own and gives up on it after `limit`. A system call that never
/// returns cannot be ended, so its thread is left behind.
fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, VoiceError> {
    let failed = |why: &str| VoiceError::Recognition(why.into());
    let (done, wait) = channel();
    std::thread::Builder::new()
        .name("speech-prepare".into())
        .spawn(move || {
            // Nobody listens any more after the limit.
            let _ = done.send(work());
        })
        .map_err(|e| failed(&e.to_string()))?;
    wait.recv_timeout(limit).map_err(|e| match e {
        RecvTimeoutError::Timeout => failed("the system speech service does not answer"),
        RecvTimeoutError::Disconnected => failed("the system speech service did not start"),
    })
}

impl AppleRecognizer {
    /// `locale` is an identifier such as `en-US`.
    pub fn new(locale: impl Into<String>) -> Self {
        Self {
            locale: locale.into(),
        }
    }
}

impl Recognizer for AppleRecognizer {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        let locale = c_string(&self.locale);
        // SAFETY: the closure owns the string, which outlives this blocking call.
        let answer = within(PREPARE_LIMIT, move || unsafe {
            sky_asr_prepare(locale.as_ptr())
        })?;
        match answer {
            0 => Ok(()),
            1 => Err(VoiceError::MissingLanguage(self.locale.clone())),
            2 => Err(VoiceError::UnsupportedLanguage(self.locale.clone())),
            3 => Err(VoiceError::SpeechAccess),
            _ => Err(VoiceError::Recognition(
                "the system speech service did not start".into(),
            )),
        }
    }

    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        let words: Vec<String> = vocabulary.iter().map(|w| w.replace('\n', " ")).collect();
        let (locale, words) = (c_string(&self.locale), c_string(&words.join("\n")));
        let (sender, texts) = channel();
        let context = Box::into_raw(Box::new(sender)).cast::<c_void>();
        // SAFETY: both strings outlive the call, and Swift passes `context` to `release` exactly
        // once, after the last `emit`, even if it returns null.
        let handle =
            unsafe { sky_asr_open(locale.as_ptr(), words.as_ptr(), context, emit, release) };
        match NonNull::new(handle) {
            Some(handle) => Ok(Box::new(AppleUtterance {
                handle,
                texts,
                heard: Transcript::default(),
                ended: false,
            })),
            // Only the older recogniser refuses here. Asking again tells why.
            None => Err(self
                .prepare()
                .err()
                .unwrap_or_else(|| VoiceError::Recognition("it could not start".into()))),
        }
    }
}

struct AppleUtterance {
    handle: NonNull<c_void>,
    texts: Receiver<(Kind, String)>,
    heard: Transcript,
    ended: bool,
}

// SAFETY: the Swift object may be used from any thread, one call at a time, and `&mut self` or
// ownership guards every call.
unsafe impl Send for AppleUtterance {}

impl Utterance for AppleUtterance {
    fn feed(&mut self, samples: &[f32]) {
        // SAFETY: the handle is live until drop, and Swift copies the samples before returning.
        unsafe {
            sky_asr_feed(
                self.handle.as_ptr(),
                samples.as_ptr(),
                samples.len() as isize,
            )
        }
    }

    fn finish(&mut self) {
        // SAFETY: the handle is live until drop.
        unsafe { sky_asr_finish(self.handle.as_ptr()) }
    }

    fn poll(&mut self) -> Option<Update> {
        let mut changed = false;
        while !self.ended {
            let Ok((kind, text)) = self.texts.try_recv() else {
                break;
            };
            match kind {
                Kind::Committed => {
                    self.heard.committed.push_str(&text);
                    self.heard.tentative.clear();
                }
                Kind::Tentative => self.heard.tentative = text,
                Kind::Done => {
                    self.ended = true;
                    return Some(Update::Done(self.heard.full().trim().to_owned()));
                }
                Kind::Failed => {
                    self.ended = true;
                    return Some(Update::Failed(VoiceError::Recognition(text)));
                }
            }
            changed = true;
        }
        changed.then(|| Update::Heard(self.heard.clone()))
    }
}

impl Drop for AppleUtterance {
    fn drop(&mut self) {
        // SAFETY: this is the only release of the handle. Callbacks that are still running keep
        // their own reference to `context`.
        unsafe { sky_asr_close(self.handle.as_ptr()) }
    }
}

/// SAFETY: called by Swift with the sender from `begin` and `length` readable bytes.
unsafe extern "C" fn emit(context: *mut c_void, kind: i32, text: *const u8, length: isize) {
    let kind = match kind {
        0 => Kind::Committed,
        1 => Kind::Tentative,
        2 => Kind::Done,
        _ => Kind::Failed,
    };
    // SAFETY: `context` stays valid until `release`, and `Sender` may be shared between threads.
    let sender = unsafe { &*context.cast::<Sender<(Kind, String)>>() };
    // SAFETY: Swift passes a pointer that is never null, with its exact length.
    let bytes = unsafe { std::slice::from_raw_parts(text, length.max(0) as usize) };
    // The utterance may have been dropped, and then nobody wants the text.
    let _ = sender.send((kind, String::from_utf8_lossy(bytes).into_owned()));
}

/// SAFETY: called by Swift exactly once per `context`, after the last `emit`.
unsafe extern "C" fn release(context: *mut c_void) {
    drop(unsafe { Box::from_raw(context.cast::<Sender<(Kind, String)>>()) });
}

/// Drops NUL characters, which C strings cannot hold.
pub(crate) fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_service_that_never_answers_is_given_up() {
        let (_keep, never) = channel::<()>();
        let started = Instant::now();
        let hung = within(Duration::from_millis(50), move || never.recv().is_ok());
        assert!(matches!(hung, Err(VoiceError::Recognition(_))), "{hung:?}");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(within(Duration::from_secs(5), || 3), Ok(3));
        let crashed = within(Duration::from_secs(5), || -> i32 { panic!("on purpose") });
        assert!(matches!(crashed, Err(VoiceError::Recognition(_))));
    }
}
