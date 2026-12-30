//! Apple's on-device recognisers, through the Swift bridge.
//!
//! macOS 26 and later use SpeechAnalyzer. Older systems use SFSpeechRecognizer, and only if it can
//! work without a server.

use super::choice::Choice;
use super::{Recognizer, Transcript, Update, Utterance};
use crate::VoiceError;
use std::collections::VecDeque;
use std::ffi::{CString, c_char, c_void};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

type Emit = unsafe extern "C" fn(*mut c_void, i32, i32, f32, *const u8, isize);
type Release = unsafe extern "C" fn(*mut c_void);

unsafe extern "C" {
    fn sky_asr_prepare(languages: *const c_char) -> i32;
    safe fn sky_asr_let_go();
    fn sky_asr_open(
        languages: *const c_char,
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
    /// This language listens.
    Present,
}

struct News {
    kind: Kind,
    /// Place in the list of languages.
    language: usize,
    sure: f32,
    text: String,
}

/// Listens in several languages at once, and the surest one wins. Languages that macOS does not have yet are left out until
/// it has them.
pub struct AppleRecognizer {
    languages: Vec<String>,
    /// Place of the language of the last request.
    last: Arc<AtomicUsize>,
}

/// Loading the model takes a few seconds at worst. Beyond this the system service hangs.
const PREPARE_LIMIT: Duration = Duration::from_secs(30);
/// Nobody waits for the memory to be free, so this only keeps a service that hangs from holding up the rest.
const LET_GO_LIMIT: Duration = Duration::from_secs(5);

/// Runs `work` on a thread of its own and gives up on it after `limit`. A system call that never
/// returns cannot be ended, so its thread is left behind.
pub(crate) fn within<T: Send + 'static>(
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
    /// Identifiers such as `en-US`, the most likely one first. Every one costs time, so not more than two.
    pub fn new(languages: Vec<String>) -> Self {
        Self {
            languages,
            last: Arc::default(),
        }
    }

    fn first(&self) -> String {
        self.languages.first().cloned().unwrap_or_default()
    }
}

impl Recognizer for AppleRecognizer {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        let languages = c_string(&self.languages.join("\n"));
        // SAFETY: the closure owns the string, which outlives this blocking call.
        let answer = within(PREPARE_LIMIT, move || unsafe {
            sky_asr_prepare(languages.as_ptr())
        })?;
        match answer {
            0 => Ok(()),
            1 => Err(VoiceError::MissingLanguage(self.first())),
            2 => Err(VoiceError::UnsupportedLanguage(self.first())),
            3 => Err(VoiceError::SpeechAccess),
            _ => Err(VoiceError::Recognition(
                "the system speech service did not start".into(),
            )),
        }
    }

    fn let_go(&mut self) {
        if let Err(e) = within(LET_GO_LIMIT, || sky_asr_let_go()) {
            tracing::warn!(error = %e, "the models of macOS stay in memory");
        }
    }

    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        let words: Vec<String> = vocabulary.iter().map(|w| w.replace('\n', " ")).collect();
        let languages = c_string(&self.languages.join("\n"));
        let words = c_string(&words.join("\n"));
        let (sender, texts) = channel();
        let context = Box::into_raw(Box::new(sender)).cast::<c_void>();
        // SAFETY: both strings outlive the call, and Swift passes `context` to `release` exactly
        // once, after the last `emit`, even if it returns null.
        let handle =
            unsafe { sky_asr_open(languages.as_ptr(), words.as_ptr(), context, emit, release) };
        match NonNull::new(handle) {
            Some(handle) => Ok(Box::new(AppleUtterance {
                handle,
                texts,
                languages: self.languages.clone(),
                choice: Choice::new(self.languages.len(), self.last.load(Ordering::Relaxed)),
                last: self.last.clone(),
                told: None,
                next: VecDeque::new(),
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
    texts: Receiver<News>,
    languages: Vec<String>,
    choice: Choice,
    last: Arc<AtomicUsize>,
    /// The language that was reported last.
    told: Option<usize>,
    /// To be reported before anything else.
    next: VecDeque<Update>,
    ended: bool,
}

impl AppleUtterance {
    /// Reports the language if it is news, always before the words in it.
    fn tell_language(&mut self, language: usize) {
        if self.told != Some(language)
            && let Some(code) = self.languages.get(language)
        {
            self.told = Some(language);
            self.next.push_back(Update::Language(code.clone()));
        }
    }

    fn end(&mut self) {
        self.ended = true;
        let text = match self.choice.end() {
            Some((language, text)) => {
                self.last.store(language, Ordering::Relaxed);
                self.tell_language(language);
                text
            }
            None => String::new(),
        };
        self.next.push_back(Update::Done(text));
    }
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
            let Ok(news) = self.texts.try_recv() else {
                break;
            };
            match news.kind {
                Kind::Present => self.choice.present(news.language),
                Kind::Committed | Kind::Tentative => {
                    let is_final = news.kind == Kind::Committed;
                    changed |= self
                        .choice
                        .hear(news.language, &news.text, is_final, news.sure);
                }
                Kind::Done => self.end(),
                Kind::Failed => {
                    self.ended = true;
                    let why = VoiceError::Recognition(news.text);
                    self.next.push_back(Update::Failed(why));
                }
            }
        }
        // The end says it all.
        if changed
            && !self.ended
            && let Some((language, heard)) = self.choice.shown()
        {
            let heard: Transcript = heard.clone();
            self.tell_language(language);
            self.next.push_back(Update::Heard(heard));
        }
        self.next.pop_front()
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
unsafe extern "C" fn emit(
    context: *mut c_void,
    kind: i32,
    language: i32,
    sure: f32,
    text: *const u8,
    length: isize,
) {
    let kind = match kind {
        0 => Kind::Committed,
        1 => Kind::Tentative,
        2 => Kind::Done,
        4 => Kind::Present,
        _ => Kind::Failed,
    };
    // SAFETY: `context` stays valid until `release`, and `Sender` may be shared between threads.
    let sender = unsafe { &*context.cast::<Sender<News>>() };
    // SAFETY: Swift passes a pointer that is never null, with its exact length.
    let bytes = unsafe { std::slice::from_raw_parts(text, length.max(0) as usize) };
    // The utterance may have been dropped, and then nobody wants the text.
    let _ = sender.send(News {
        kind,
        language: usize::try_from(language).unwrap_or_default(),
        sure,
        text: String::from_utf8_lossy(bytes).into_owned(),
    });
}

/// SAFETY: called by Swift exactly once per `context`, after the last `emit`.
unsafe extern "C" fn release(context: *mut c_void) {
    drop(unsafe { Box::from_raw(context.cast::<Sender<News>>()) });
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
