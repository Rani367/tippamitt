//! Plays the taps. Nothing is opened before the first one, and the sound thread sleeps in between.

use crate::taps::RATE;
pub use crate::taps::Tap;
use objc2::{AnyThread, rc::Retained};
use objc2_avf_audio::AVAudioPlayer;
use objc2_foundation::NSData;
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

const VOLUME: f32 = 0.5;

/// Where taps go. Tests listen in with a fake.
pub trait Chime: Send + Sync {
    /// Returns at once, with the time until it is silent again.
    fn play(&self, tap: Tap) -> Duration;
}

fn wav(tap: Tap) -> &'static [u8] {
    match tap {
        Tap::Listening => include_bytes!(concat!(env!("OUT_DIR"), "/listening.wav")),
        Tap::NeedsYou => include_bytes!(concat!(env!("OUT_DIR"), "/needs-you.wav")),
        Tap::Done => include_bytes!(concat!(env!("OUT_DIR"), "/done.wav")),
        Tap::Stopped => include_bytes!(concat!(env!("OUT_DIR"), "/stopped.wav")),
    }
}

fn length(tap: Tap) -> Duration {
    // 44 bytes of header, then two bytes a sample.
    let samples = (wav(tap).len() - 44) / 2;
    Duration::from_secs_f64(samples as f64 / f64::from(RATE))
}

/// The Mac's loudspeaker.
#[derive(Default)]
pub struct Speaker(Mutex<Option<Sender<Tap>>>);

impl Chime for Speaker {
    fn play(&self, tap: Tap) -> Duration {
        let mut sender = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if sender.is_none() {
            let (taps, list) = channel();
            let thread = thread::Builder::new().name("taps".into());
            match thread.spawn(move || strike(&list)) {
                Ok(_) => *sender = Some(taps),
                Err(e) => tracing::warn!("no sounds: {e}"),
            }
        }
        match sender.as_ref().map(|s| s.send(tap)) {
            Some(Ok(())) => length(tap),
            _ => Duration::ZERO,
        }
    }
}

/// The players are kept, because making one takes longer than a tap.
fn strike(taps: &Receiver<Tap>) {
    let mut players: HashMap<Tap, Retained<AVAudioPlayer>> = HashMap::new();
    for tap in taps {
        let player = match players.entry(tap) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(empty) => match open(tap) {
                Some(player) => empty.insert(player),
                None => continue,
            },
        };
        // SAFETY: a live object that only this thread uses. Starting over cuts off an earlier tap.
        unsafe {
            player.setCurrentTime(0.0);
            player.play();
        }
    }
}

fn open(tap: Tap) -> Option<Retained<AVAudioPlayer>> {
    let data = NSData::with_bytes(wav(tap));
    // SAFETY: a complete WAV file, copied by the player.
    let player = unsafe { AVAudioPlayer::initWithData_error(AVAudioPlayer::alloc(), &data) }
        .inspect_err(|e| tracing::warn!("a sound cannot be played: {}", e.localizedDescription()))
        .ok()?;
    // SAFETY: plain setter on a live object that only this thread uses.
    unsafe { player.setVolume(VOLUME) };
    Some(player)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_sounds_are_the_ones_in_the_code() {
        for tap in Tap::ALL {
            assert_eq!(wav(tap), tap.wav());
            assert!(length(tap) < Duration::from_millis(180), "{tap:?}");
        }
    }
}
