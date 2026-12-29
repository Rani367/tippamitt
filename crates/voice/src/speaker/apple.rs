//! AVSpeechSynthesizer, rendering to memory through the Swift bridge.
//!
//! macOS delivers the audio on the main thread, so the process needs a running main run loop, as
//! every app with a window has.

use super::{Pcm, Synthesizer};
use crate::VoiceError;
use crate::recognizer::c_string;
use std::ffi::{c_char, c_void};
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};

type Emit = unsafe extern "C" fn(*mut c_void, i32, *const f32, isize, f64);
type Release = unsafe extern "C" fn(*mut c_void);

unsafe extern "C" {
    safe fn sky_tts_create() -> *mut c_void;
    fn sky_tts_render(
        handle: *mut c_void,
        text: *const c_char,
        voice: *const c_char,
        rate: f32,
        context: *mut c_void,
        emit: Emit,
        release: Release,
    );
    fn sky_tts_stop(handle: *mut c_void);
    fn sky_tts_destroy(handle: *mut c_void);
}

pub struct AppleSynthesizer {
    handle: Option<NonNull<c_void>>,
    voice: String,
    rate: f32,
}

// SAFETY: the Swift object does all its work on its own serial queue.
unsafe impl Send for AppleSynthesizer {}

impl AppleSynthesizer {
    /// `voice` is a voice identifier, a language such as `en-GB`, or empty for the system voice.
    /// `rate` is a multiple of normal speed.
    pub fn new(voice: impl Into<String>, rate: f32) -> Self {
        Self {
            handle: NonNull::new(sky_tts_create()),
            voice: voice.into(),
            rate: rate.clamp(0.5, 2.0),
        }
    }
}

impl Synthesizer for AppleSynthesizer {
    fn warm_up(&mut self) {
        // Nobody listens to the result. Rendering anything loads the voice.
        if let Err(e) = self.render("Ready") {
            tracing::warn!(error = %e, "the system voice did not warm up");
        }
    }

    fn render(&mut self, text: &str) -> Result<Receiver<Pcm>, VoiceError> {
        let Some(handle) = self.handle else {
            return Err(VoiceError::Playback("no system voice".into()));
        };
        let (text, voice) = (c_string(text), c_string(&self.voice));
        let (sender, audio) = channel::<Pcm>();
        let context = Box::into_raw(Box::new(sender)).cast();
        // SAFETY: Swift copies both strings before returning, and passes `context` to `release`
        // exactly once, after the last `emit`.
        unsafe {
            sky_tts_render(
                handle.as_ptr(),
                text.as_ptr(),
                voice.as_ptr(),
                self.rate,
                context,
                emit,
                release,
            )
        };
        Ok(audio)
    }

    fn stop(&mut self) {
        if let Some(handle) = self.handle {
            // SAFETY: the handle is live until drop.
            unsafe { sky_tts_stop(handle.as_ptr()) }
        }
    }
}

impl Drop for AppleSynthesizer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            // SAFETY: this is the only release of the handle.
            unsafe { sky_tts_destroy(handle.as_ptr()) }
        }
    }
}

/// SAFETY: called by Swift with the sender from `render`, and `count` readable samples.
/// `kind` matches `AudioKind` in swift/Synthesizer.swift.
unsafe extern "C" fn emit(
    context: *mut c_void,
    kind: i32,
    samples: *const f32,
    count: isize,
    rate: f64,
) {
    // SAFETY: `context` stays valid until `release`, and `Sender` may be shared between threads.
    let sender = unsafe { &*context.cast::<Sender<Pcm>>() };
    let pcm = if kind == 0 && !samples.is_null() {
        // SAFETY: Swift passes the buffer with its exact length.
        let mono = unsafe { std::slice::from_raw_parts(samples, count.max(0) as usize) }.to_vec();
        Pcm::Samples {
            mono,
            rate: rate as u32,
        }
    } else {
        Pcm::End
    };
    // The text may have been abandoned, and then nobody wants the audio.
    let _ = sender.send(pcm);
}

/// SAFETY: called by Swift exactly once per `context`, after the last `emit`.
unsafe extern "C" fn release(context: *mut c_void) {
    drop(unsafe { Box::from_raw(context.cast::<Sender<Pcm>>()) });
}
