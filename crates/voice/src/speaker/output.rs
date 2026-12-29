//! The loudspeaker side: an audio callback that mixes, fades and records what it played.

use crate::VoiceError;
use cpal::ErrorKind;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Runs inside the audio callback, so it never allocates, locks or waits.
pub struct Mixer {
    pub(super) queue: Consumer<f32>,
    /// Receives every sample played, after fading, including silence.
    pub(super) played: Producer<f32>,
    pub(super) fade: Arc<Fade>,
    pub(super) gain: f32,
}

/// Asks the callback for a fade and hears back when it is over.
#[derive(Default)]
pub(super) struct Fade {
    /// Length in samples. Zero means play normally.
    pub samples: AtomicU32,
    pub finished: AtomicBool,
}

impl Mixer {
    /// Fills one interleaved buffer.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let fade = self.fade.samples.load(Ordering::Acquire);
        let step = if fade == 0 { 0.0 } else { 1.0 / fade as f32 };
        for frame in out.chunks_mut(channels.max(1)) {
            self.gain = (self.gain - step).max(0.0);
            let sample = if self.gain > 0.0 {
                self.queue.pop().unwrap_or(0.0) * self.gain
            } else {
                0.0
            };
            frame.fill(sample);
            // A full ring means nobody is cancelling echo, so the reference is not needed.
            let _ = self.played.push(sample);
        }
        if self.gain == 0.0 {
            if let Ok(rest) = self.queue.read_chunk(self.queue.slots()) {
                rest.commit_all();
            }
            self.fade.finished.store(true, Ordering::Release);
        }
    }
}

/// Makes the mixer once the sample rate is known.
pub type MakeMixer<'a> = &'a mut dyn FnMut(u32) -> Mixer;

pub trait AudioOutput: Send {
    /// Starts playing whatever the mixer returns.
    fn open(&mut self, make: MakeMixer<'_>) -> Result<(), VoiceError>;
    /// Stops at once. Does nothing if already closed.
    fn close(&mut self);
    /// False once the device is gone.
    fn healthy(&self) -> bool;
}

/// The Mac's default output. It follows the person when they switch to another one.
#[derive(Default)]
pub struct Speakers {
    stream: Option<cpal::Stream>,
    lost: Arc<AtomicBool>,
}

impl AudioOutput for Speakers {
    fn open(&mut self, make: MakeMixer<'_>) -> Result<(), VoiceError> {
        self.close();
        let failed = |e: cpal::Error| VoiceError::Playback(e.to_string());
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| VoiceError::Playback("no loudspeaker was found".into()))?;
        let config = device.default_output_config().map_err(failed)?.config();
        let (rate, channels) = (config.sample_rate, usize::from(config.channels));
        let mut mixer = make(rate);
        self.lost = Arc::default();
        let lost = self.lost.clone();
        let stream = device
            .build_output_stream::<f32, _, _>(
                config,
                move |out, _| mixer.render(out, channels),
                move |e: cpal::Error| {
                    if !matches!(
                        e.kind(),
                        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
                    ) {
                        lost.store(true, Ordering::Release);
                    }
                },
                None,
            )
            .map_err(failed)?;
        stream.play().map_err(failed)?;
        self.stream = Some(stream);
        Ok(())
    }

    fn close(&mut self) {
        self.stream = None;
    }

    fn healthy(&self) -> bool {
        !self.lost.load(Ordering::Acquire)
    }
}
