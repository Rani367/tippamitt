//! Microphone input. The audio callback only copies samples into a lock-free ring.

use crate::devices::quiet_microphone;
use crate::permission::{Access, microphone_access};
use crate::{Leave, VoiceError};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, DeviceId, ErrorKind, SupportedBufferSize};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// How long the reader may stall before audio is lost.
const RING: Duration = Duration::from_secs(10);
/// How long closing may take before the microphone counts as still open.
const CLOSE_LIMIT: Duration = Duration::from_millis(500);
/// How often to look for a new default input.
const DEFAULT_CHECK: Duration = Duration::from_secs(1);
/// Buffer for waiting: 85 ms at 48 kHz, so that the processor wakes a dozen times a second and not a hundred.
const QUIET_FRAMES: u32 = 4_096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputFormat {
    pub rate: u32,
    pub channels: u16,
}

/// A source of live audio.
pub trait AudioInput: Send {
    /// Starts capturing from the current default input. Nobody can call this without a [`Leave`], see
    /// [`Hearing`](crate::Hearing).
    fn open(&mut self, leave: Leave) -> Result<InputFormat, VoiceError>;
    /// Starts capturing from a microphone that costs nobody anything: built in or wired, never Bluetooth. Fails with
    /// [`VoiceError::NoMicrophone`] if there is none. Uses large buffers, because nobody waits for the sound.
    fn open_quietly(&mut self, leave: Leave) -> Result<InputFormat, VoiceError> {
        self.open(leave)
    }
    /// Appends the interleaved samples captured since the last call.
    /// Fails with [`VoiceError::DeviceLost`] once the device is gone or audio went missing.
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError>;
    /// True once the person has chosen another default input than the one in use, or once there is a better quiet one.
    fn moved(&mut self) -> bool;
    /// Stops capturing. Returns `Ok` only when the system can no longer deliver audio.
    /// Does nothing if already closed, so it can be retried.
    fn close(&mut self) -> Result<(), VoiceError>;
    /// Whether the system could still deliver audio.
    fn is_open(&self) -> bool;
}

/// The Mac's default microphone.
#[derive(Default)]
pub struct Microphone {
    capture: Option<Capture>,
    /// Alive for exactly as long as the system holds our audio callback.
    callback: Weak<()>,
}

struct Capture {
    stream: cpal::Stream,
    samples: Consumer<f32>,
    lost: Arc<AtomicBool>,
    device: Option<DeviceId>,
    /// Opened with `open_quietly`.
    quiet: bool,
    checked: Instant,
}

/// The input to use now.
fn choose(quiet: bool) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if !quiet {
        return host.default_input_device();
    }
    let wanted = quiet_microphone()?;
    host.input_devices()
        .ok()?
        .find(|d| d.id().is_ok_and(|id| id.id() == wanted))
}

impl Microphone {
    fn start(&mut self, quiet: bool, _: Leave) -> Result<InputFormat, VoiceError> {
        self.close()?;
        // Without access macOS delivers silence instead of an error, so ask first.
        match microphone_access() {
            Access::Granted => {}
            Access::Undecided => return Err(VoiceError::MicrophoneUndecided),
            Access::Denied => return Err(VoiceError::MicrophoneDenied),
        }
        let failed = |e: cpal::Error| match e.kind() {
            ErrorKind::PermissionDenied => VoiceError::MicrophoneDenied,
            ErrorKind::DeviceNotAvailable => VoiceError::DeviceLost,
            _ => VoiceError::OpenFailed(e.to_string()),
        };
        let device = choose(quiet).ok_or(VoiceError::NoMicrophone)?;
        let supported = device.default_input_config().map_err(failed)?;
        let mut config = supported.config();
        if quiet && let SupportedBufferSize::Range { min, max } = supported.buffer_size() {
            config.buffer_size = BufferSize::Fixed(QUIET_FRAMES.clamp(*min, *max));
        }
        let format = InputFormat {
            rate: config.sample_rate,
            channels: config.channels,
        };
        let channels = usize::from(format.channels).max(1);
        let frames = (f64::from(format.rate) * RING.as_secs_f64()) as usize;
        let (mut ring, samples) = RingBuffer::new(frames * channels);

        let lost = Arc::new(AtomicBool::new(false));
        let token = Arc::new(());
        let callback = Arc::downgrade(&token);
        let stream = device
            .build_input_stream::<f32, _, _>(
                config,
                {
                    let lost = lost.clone();
                    move |data, _| {
                        let _held = &token;
                        if !store(&mut ring, data, channels) {
                            lost.store(true, Ordering::Release);
                        }
                    }
                },
                {
                    let lost = lost.clone();
                    move |e: cpal::Error| {
                        if !matches!(
                            e.kind(),
                            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
                        ) {
                            lost.store(true, Ordering::Release);
                        }
                    }
                },
                None,
            )
            .map_err(failed)?;
        self.callback = callback;
        let device = device.id().ok();
        let capture = Capture {
            stream,
            samples,
            lost,
            device,
            quiet,
            checked: Instant::now(),
        };
        // Stored before starting, so that a failed start is still closed and checked.
        let started = self.capture.insert(capture).stream.play();
        if let Err(e) = started {
            self.close()?;
            return Err(failed(e));
        }
        Ok(format)
    }
}

impl AudioInput for Microphone {
    fn open(&mut self, leave: Leave) -> Result<InputFormat, VoiceError> {
        self.start(false, leave)
    }

    fn open_quietly(&mut self, leave: Leave) -> Result<InputFormat, VoiceError> {
        self.start(true, leave)
    }

    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let Some(capture) = &mut self.capture else {
            return Err(VoiceError::DeviceLost);
        };
        drain(&mut capture.samples, out);
        if capture.lost.load(Ordering::Acquire) {
            Err(VoiceError::DeviceLost)
        } else {
            Ok(())
        }
    }

    fn moved(&mut self) -> bool {
        let Some(capture) = &mut self.capture else {
            return false;
        };
        if capture.checked.elapsed() < DEFAULT_CHECK {
            return false;
        }
        capture.checked = Instant::now();
        let current = choose(capture.quiet).and_then(|d| d.id().ok());
        current.is_some() && current != capture.device
    }

    fn close(&mut self) -> Result<(), VoiceError> {
        if let Some(capture) = self.capture.take() {
            if let Err(e) = capture.stream.pause() {
                tracing::warn!(error = %e, "the microphone did not stop cleanly");
            }
            drop(capture);
        }
        if released(&self.callback, CLOSE_LIMIT) {
            Ok(())
        } else {
            Err(VoiceError::StillOpen)
        }
    }

    fn is_open(&self) -> bool {
        self.callback.strong_count() > 0
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        if let Err(e) = self.close() {
            tracing::error!(error = %e, "microphone left open");
        }
    }
}

/// Copies whole frames, so channels never swap places after an overflow. False if some did not fit.
fn store(ring: &mut Producer<f32>, data: &[f32], channels: usize) -> bool {
    let room = ring.slots() / channels * channels;
    let (_, unwritten) = ring.push_partial_slice(&data[..room.min(data.len())]);
    unwritten.is_empty() && data.len() <= room
}

pub(crate) fn drain(ring: &mut Consumer<f32>, out: &mut Vec<f32>) {
    if let Ok(chunk) = ring.read_chunk(ring.slots()) {
        let (first, second) = chunk.as_slices();
        out.extend_from_slice(first);
        out.extend_from_slice(second);
        chunk.commit_all();
    }
}

/// Waits until nothing holds the audio callback any more. The backend frees it only after the
/// audio unit has been stopped and uninitialised, so this proves that capture ended.
fn released(callback: &Weak<()>, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while callback.strong_count() > 0 {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_keeps_whole_frames_and_is_noticed() {
        let (mut ring, mut reader) = RingBuffer::new(5);
        assert!(!store(&mut ring, &[1.0, -1.0, 2.0, -2.0, 3.0, -3.0], 2));
        let mut out = Vec::new();
        drain(&mut reader, &mut out);
        assert_eq!(out, [1.0, -1.0, 2.0, -2.0]);
        assert!(store(&mut ring, &[5.0, -5.0], 2));
        drain(&mut reader, &mut out);
        assert_eq!(out[4..], [5.0, -5.0]);
    }

    #[test]
    fn closing_is_only_reported_once_the_callback_is_gone() {
        let token = Arc::new(());
        let callback = Arc::downgrade(&token);
        assert!(!released(&callback, Duration::from_millis(10)));
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            drop(token);
        });
        assert!(released(&callback, Duration::from_secs(5)));
        holder.join().unwrap();
    }

    #[test]
    fn a_microphone_that_was_never_opened_is_closed() {
        let mut microphone = Microphone::default();
        assert!(!microphone.is_open());
        assert_eq!(microphone.close(), Ok(()));
        assert_eq!(
            microphone.read(&mut Vec::new()),
            Err(VoiceError::DeviceLost)
        );
    }

    #[test]
    #[ignore = "needs microphone access"]
    fn live_microphone_opens_delivers_and_closes() {
        let mut microphone = Microphone::default();
        let format = microphone
            .open(crate::Hearing::new(true).leave().unwrap())
            .unwrap();
        assert!(microphone.is_open());
        std::thread::sleep(Duration::from_millis(500));
        let mut samples = Vec::new();
        microphone.read(&mut samples).unwrap();
        assert!(samples.len() > format.rate as usize / 5);
        microphone.close().unwrap();
        assert!(!microphone.is_open());
    }
}
