//! Volume and playback. The volume belongs to the sound output, so it can be set and read back without any permission.
//! Playback belongs to whichever app plays, and only the media keys reach that one.

use super::failed;
use crate::{
    hand::{Hand, MediaKey},
    permissions::{self, ControlScope},
};
use contract::{ControlError, Effect, MediaAction, PermissionKind};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectID, AudioObjectIsPropertySettable,
    AudioObjectPropertyAddress, AudioObjectPropertyScope, AudioObjectPropertySelector,
    AudioObjectSetPropertyData, kAudioDevicePropertyMute,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use std::ptr::{NonNull, null};

pub(crate) fn media(hand: &Hand, action: MediaAction) -> Result<Effect, ControlError> {
    let key = match action {
        MediaAction::VolumeUp => return volume(hand, &DefaultOutput::find()?, true),
        MediaAction::VolumeDown => return volume(hand, &DefaultOutput::find()?, false),
        MediaAction::Mute => return mute(hand, &DefaultOutput::find()?),
        MediaAction::PlayPause => MediaKey::PlayPause,
        MediaAction::Next => MediaKey::Next,
        MediaAction::Previous => MediaKey::Previous,
    };
    // macOS drops system-wide events without an error when only chosen apps are allowed.
    if permissions::control_scope() != ControlScope::WholeMac {
        return Err(ControlError::PermissionDenied {
            kind: PermissionKind::Control,
            bundle_id: None,
            name: "the play, next and previous keys".into(),
        });
    }
    hand.media_key(key)?;
    Ok(Effect::Unknown)
}

/// The sound output, or a fake one in tests.
trait Output {
    /// 0..=1. `None` if this output has no volume of its own, as with many screens.
    fn volume(&self) -> Option<f32>;
    fn set_volume(&self, level: f32) -> Result<(), ControlError>;
    fn muted(&self) -> Option<bool>;
    fn set_muted(&self, on: bool) -> Result<(), ControlError>;
}

/// As many steps as the volume keys have.
const STEPS: f32 = 16.0;

fn step(level: f32, up: bool) -> f32 {
    let now = (level * STEPS).round();
    ((if up { now + 1.0 } else { now - 1.0 }) / STEPS).clamp(0.0, 1.0)
}

fn volume(hand: &Hand, output: &dyn Output, up: bool) -> Result<Effect, ControlError> {
    let level = || {
        output
            .volume()
            .ok_or_else(|| failed("this sound output has no volume that can be set from here"))
    };
    let (before, silent) = (level()?, output.muted() == Some(true));
    // The volume keys do the same: louder than silent means sound.
    if up && silent {
        hand.effect(|_| output.set_muted(false))??;
    }
    hand.effect(|_| output.set_volume(step(before, up)))??;
    let (after, still_silent) = (level()?, output.muted() == Some(true));
    let changed = (after - before).abs() > 1e-3 || silent != still_silent;
    Ok(if changed {
        Effect::Confirmed {
            detail: format!("the volume is now {:.0}%", after * 100.0),
        }
    } else {
        Effect::NoVisibleChange
    })
}

fn mute(hand: &Hand, output: &dyn Output) -> Result<Effect, ControlError> {
    let silent = output
        .muted()
        .ok_or_else(|| failed("this sound output cannot be muted from here"))?;
    hand.effect(|_| output.set_muted(!silent))??;
    Ok(match output.muted() {
        Some(now) if now != silent => Effect::Confirmed {
            detail: if now {
                "the sound is off"
            } else {
                "the sound is on"
            }
            .into(),
        },
        _ => Effect::NoVisibleChange,
    })
}

struct DefaultOutput(AudioObjectID);

/// `kAudioHardwareServiceDeviceProperty_VirtualMainVolume`: one level for the whole device, as in the menu bar.
const MAIN_VOLUME: AudioObjectPropertySelector = u32::from_be_bytes(*b"vmvc");

impl DefaultOutput {
    fn find() -> Result<Self, ControlError> {
        let system = Self(kAudioObjectSystemObject as AudioObjectID);
        let device: Option<AudioObjectID> = system.read(
            kAudioHardwarePropertyDefaultOutputDevice,
            kAudioObjectPropertyScopeGlobal,
        );
        device
            .filter(|id| *id != 0)
            .map(Self)
            .ok_or_else(|| ControlError::NotFound {
                what: "a sound output".into(),
            })
    }

    fn address(
        selector: AudioObjectPropertySelector,
        scope: AudioObjectPropertyScope,
    ) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress {
            mSelector: selector,
            mScope: scope,
            mElement: kAudioObjectPropertyElementMain,
        }
    }

    /// Callers name a property whose value is one 32-bit number of type `T`.
    fn read<T: Copy + Default>(
        &self,
        selector: AudioObjectPropertySelector,
        scope: AudioObjectPropertyScope,
    ) -> Option<T> {
        let mut address = Self::address(selector, scope);
        let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
        // SAFETY: every pointer is valid for the call, and `size` limits what is written to `value`.
        let status = unsafe {
            AudioObjectGetPropertyData(
                self.0,
                NonNull::from(&mut address),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut value).cast(),
            )
        };
        (status == 0 && size as usize == size_of::<T>()).then_some(value)
    }

    fn can_write(&self, selector: AudioObjectPropertySelector) -> bool {
        let mut address = Self::address(selector, kAudioObjectPropertyScopeOutput);
        let mut settable = 0;
        // SAFETY: both pointers are valid for the call.
        let status = unsafe {
            AudioObjectIsPropertySettable(
                self.0,
                NonNull::from(&mut address),
                NonNull::from(&mut settable),
            )
        };
        status == 0 && settable != 0
    }

    fn write<T>(
        &self,
        selector: AudioObjectPropertySelector,
        mut value: T,
    ) -> Result<(), ControlError> {
        let mut address = Self::address(selector, kAudioObjectPropertyScopeOutput);
        // SAFETY: every pointer is valid for the call, and the size is that of `value`.
        let status = unsafe {
            AudioObjectSetPropertyData(
                self.0,
                NonNull::from(&mut address),
                0,
                null(),
                size_of::<T>() as u32,
                NonNull::from(&mut value).cast(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(failed(format!(
                "the sound output refused the change (error {status})"
            )))
        }
    }
}

impl Output for DefaultOutput {
    fn volume(&self) -> Option<f32> {
        self.read(MAIN_VOLUME, kAudioObjectPropertyScopeOutput)
            .filter(|_| self.can_write(MAIN_VOLUME))
    }
    fn set_volume(&self, level: f32) -> Result<(), ControlError> {
        self.write(MAIN_VOLUME, level)
    }
    fn muted(&self) -> Option<bool> {
        self.read::<u32>(kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput)
            .filter(|_| self.can_write(kAudioDevicePropertyMute))
            .map(|v| v != 0)
    }
    fn set_muted(&self, on: bool) -> Result<(), ControlError> {
        self.write(kAudioDevicePropertyMute, u32::from(on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hand::tests::{Recorder, hand};
    use std::{cell::Cell, sync::Arc};

    #[derive(Default)]
    struct Fake {
        level: Cell<Option<f32>>,
        muted: Cell<Option<bool>>,
        stuck: bool,
    }

    impl Output for Fake {
        fn volume(&self) -> Option<f32> {
            self.level.get()
        }
        fn set_volume(&self, level: f32) -> Result<(), ControlError> {
            if !self.stuck {
                self.level.set(Some(level));
            }
            Ok(())
        }
        fn muted(&self) -> Option<bool> {
            self.muted.get()
        }
        fn set_muted(&self, on: bool) -> Result<(), ControlError> {
            if !self.stuck {
                self.muted.set(Some(on));
            }
            Ok(())
        }
    }

    fn fake(level: f32, muted: bool) -> Fake {
        Fake {
            level: Cell::new(Some(level)),
            muted: Cell::new(Some(muted)),
            stuck: false,
        }
    }

    fn confirmed(effect: Result<Effect, ControlError>) -> String {
        match effect {
            Ok(Effect::Confirmed { detail }) => detail,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_volume_moves_like_the_keys_and_is_read_back() {
        let (hand, _live) = hand(&Arc::new(Recorder::default()));
        let out = fake(0.5, false);
        assert_eq!(
            confirmed(volume(&hand, &out, true)),
            "the volume is now 56%"
        );
        assert_eq!(out.level.get(), Some(9.0 / 16.0));
        confirmed(volume(&hand, &out, false));
        assert_eq!(out.level.get(), Some(0.5));

        let full = fake(1.0, false);
        assert_eq!(volume(&hand, &full, true), Ok(Effect::NoVisibleChange));
        let empty = fake(0.0, false);
        assert_eq!(volume(&hand, &empty, false), Ok(Effect::NoVisibleChange));
        let silent = fake(1.0, true);
        confirmed(volume(&hand, &silent, true));
        assert_eq!(silent.muted.get(), Some(false), "louder ends the silence");
        let screen = Fake::default();
        assert!(matches!(
            volume(&hand, &screen, true),
            Err(ControlError::Failed { .. })
        ));
    }

    #[test]
    fn muting_is_claimed_only_when_it_happened() {
        let (hand, _live) = hand(&Arc::new(Recorder::default()));
        let out = fake(0.5, false);
        assert_eq!(confirmed(mute(&hand, &out)), "the sound is off");
        assert_eq!(confirmed(mute(&hand, &out)), "the sound is on");
        let stuck = Fake {
            stuck: true,
            ..fake(0.5, false)
        };
        assert_eq!(mute(&hand, &stuck), Ok(Effect::NoVisibleChange));
        assert_eq!(volume(&hand, &stuck, true), Ok(Effect::NoVisibleChange));
    }

    #[test]
    fn nothing_changes_after_a_stop() {
        let (hand, live) = hand(&Arc::new(Recorder::default()));
        live.stop();
        let out = fake(0.5, false);
        assert_eq!(volume(&hand, &out, true), Err(ControlError::Cancelled));
        assert_eq!(mute(&hand, &out), Err(ControlError::Cancelled));
        assert_eq!((out.level.get(), out.muted.get()), (Some(0.5), Some(false)));
    }

    /// Reads only. A Mac without speakers has no output, and then there is nothing to check.
    #[test]
    fn the_real_output_can_be_read() {
        if let Ok(output) = DefaultOutput::find() {
            assert!(output.volume().is_none_or(|v| (0.0..=1.0).contains(&v)));
            assert_eq!(output.volume(), output.volume());
            assert_eq!(output.muted(), output.muted());
        }
    }
}
