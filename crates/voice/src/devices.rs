//! What this Mac says about its microphones, who uses them, and whether anybody is there. Needs no permission and opens
//! nothing.

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectPropertyScope, AudioObjectPropertySelector,
    kAudioDevicePropertyDataSource, kAudioDevicePropertyDeviceUID, kAudioDevicePropertyMute,
    kAudioDevicePropertyStreams, kAudioDevicePropertyTransportType,
    kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE,
    kAudioDeviceTransportTypeBuiltIn, kAudioDeviceTransportTypeUSB,
    kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioHardwarePropertyDevices, kAudioHardwarePropertyProcessObjectList,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeInput, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
    kAudioProcessPropertyBundleID, kAudioProcessPropertyIsRunningInput,
    kAudioProcessPropertyIsRunningOutput, kAudioStreamPropertyTerminalType,
    kAudioStreamTerminalTypeHeadphones,
};
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::ptr::{NonNull, null};

unsafe extern "C" {
    safe fn sky_is_locked() -> bool;
    safe fn sky_saves_power() -> bool;
}

const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;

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

/// Bytes that the property takes, or `None` if the object does not have it.
fn size(object: AudioObjectID, mut at: AudioObjectPropertyAddress) -> Option<u32> {
    let mut bytes = 0_u32;
    // SAFETY: both pointers are to live locals, and there is no qualifier.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            NonNull::from(&mut at),
            0,
            null(),
            NonNull::from(&mut bytes),
        )
    };
    (status == 0).then_some(bytes)
}

/// SAFETY: `out` must have room for `bytes`, and any content must be valid for what it points to.
unsafe fn read(
    object: AudioObjectID,
    mut at: AudioObjectPropertyAddress,
    out: NonNull<c_void>,
    mut bytes: u32,
) -> Option<u32> {
    // SAFETY: the address and the size are live locals, and the caller vouches for `out`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut at),
            0,
            null(),
            NonNull::from(&mut bytes),
            out,
        )
    };
    (status == 0).then_some(bytes)
}

fn number(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Option<u32> {
    number_of(object, address(selector, kAudioObjectPropertyScopeGlobal))
}

fn number_of(object: AudioObjectID, at: AudioObjectPropertyAddress) -> Option<u32> {
    let mut value = 0_u32;
    // SAFETY: room for one number, which is what these properties hold.
    let read = unsafe {
        read(
            object,
            at,
            NonNull::from(&mut value).cast(),
            size_of::<u32>() as u32,
        )
    };
    read.map(|_| value)
}

fn objects(selector: AudioObjectPropertySelector) -> Vec<AudioObjectID> {
    objects_of(SYSTEM, address(selector, kAudioObjectPropertyScopeGlobal))
}

fn objects_of(object: AudioObjectID, at: AudioObjectPropertyAddress) -> Vec<AudioObjectID> {
    let one = size_of::<AudioObjectID>();
    let Some(bytes) = size(object, at) else {
        return Vec::new();
    };
    let mut all: Vec<AudioObjectID> = vec![0; bytes as usize / one];
    let room = (all.len() * one) as u32;
    // SAFETY: the list has that much room, and any bytes are valid numbers.
    let read = unsafe { read(object, at, NonNull::from(all.as_mut_slice()).cast(), room) };
    // It may have become shorter in between.
    all.truncate(read.unwrap_or(0) as usize / one);
    all
}

fn text(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Option<String> {
    let mut value: *mut CFString = std::ptr::null_mut();
    // SAFETY: room for one pointer, which is what these properties hold.
    unsafe {
        read(
            object,
            address(selector, kAudioObjectPropertyScopeGlobal),
            NonNull::from(&mut value).cast(),
            size_of::<*mut CFString>() as u32,
        )
    }?;
    // SAFETY: Core Audio hands over a string that is ours to release.
    let value = unsafe { CFRetained::from_raw(NonNull::new(value)?) };
    Some(value.to_string())
}

/// How a microphone is attached, as far as it matters here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    BuiltIn,
    Usb,
    /// Opening it would drop its music to telephone quality.
    Bluetooth,
    Other,
}

fn link(device: AudioObjectID) -> Link {
    #[allow(non_upper_case_globals, reason = "the names of Core Audio")]
    match number(device, kAudioDevicePropertyTransportType) {
        Some(kAudioDeviceTransportTypeBuiltIn) => Link::BuiltIn,
        Some(kAudioDeviceTransportTypeUSB) => Link::Usb,
        Some(kAudioDeviceTransportTypeBluetooth | kAudioDeviceTransportTypeBluetoothLE) => {
            Link::Bluetooth
        }
        _ => Link::Other,
    }
}

/// The microphone that costs nobody anything, by its unique id: the default one unless it is a Bluetooth one, then the
/// built-in one, then one on USB.
pub(crate) fn quiet_microphone() -> Option<String> {
    let default = number(SYSTEM, kAudioHardwarePropertyDefaultInputDevice).filter(|id| *id != 0);
    let has_input = |device: &AudioObjectID| {
        let streams = address(kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput);
        size(*device, streams).is_some_and(|bytes| bytes > 0)
    };
    let all: Vec<(AudioObjectID, Link)> = objects(kAudioHardwarePropertyDevices)
        .into_iter()
        .filter(has_input)
        .map(|device| (device, link(device)))
        .collect();
    text(pick(default, &all)?, kAudioDevicePropertyDeviceUID)
}

fn pick(default: Option<AudioObjectID>, all: &[(AudioObjectID, Link)]) -> Option<AudioObjectID> {
    let is_default = all
        .iter()
        .find(|(id, link)| Some(*id) == default && *link != Link::Bluetooth);
    let first = |wanted: Link| all.iter().find(|(_, link)| *link == wanted);
    is_default
        .or_else(|| first(Link::BuiltIn))
        .or_else(|| first(Link::Usb))
        .map(|(id, _)| *id)
}

/// Whether there is a microphone that Tip may keep open to wait for its name.
pub fn has_quiet_microphone() -> bool {
    quiet_microphone().is_some()
}

/// The bundle ids of all apps that use a microphone now, our own included. A process without one does not count: a service
/// of macOS itself holds an input all the time.
pub fn microphone_users() -> Vec<String> {
    objects(kAudioHardwarePropertyProcessObjectList)
        .into_iter()
        .filter(|p| number(*p, kAudioProcessPropertyIsRunningInput).is_some_and(|n| n != 0))
        .filter_map(|p| text(p, kAudioProcessPropertyBundleID))
        .filter(|id| !id.is_empty())
        .collect()
}

/// Whether another app than `own` plays something that the microphone can hear: a film, music, or somebody in a call. Not
/// with headphones, and not while the sound is off. An app that only keeps a loudspeaker open counts as well, because
/// nobody but the app knows.
pub fn others_play_aloud(own: &str) -> bool {
    let speaker = number(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice).filter(|id| *id != 0);
    speaker.is_some_and(is_in_the_room)
        && objects(kAudioHardwarePropertyProcessObjectList)
            .into_iter()
            .filter(|p| number(*p, kAudioProcessPropertyIsRunningOutput).is_some_and(|n| n != 0))
            .filter_map(|p| text(p, kAudioProcessPropertyBundleID))
            .any(|id| !id.is_empty() && id != own)
}

fn is_in_the_room(device: AudioObjectID) -> bool {
    let of = |selector| address(selector, kAudioObjectPropertyScopeOutput);
    let is_muted = number_of(device, of(kAudioDevicePropertyMute)).is_some_and(|n| n != 0);
    let source = number_of(device, of(kAudioDevicePropertyDataSource));
    let streams = objects_of(device, of(kAudioDevicePropertyStreams));
    let ends = streams
        .iter()
        .filter_map(|s| number(*s, kAudioStreamPropertyTerminalType));
    !is_muted && !are_on_the_ears(source, ends)
}

/// In doubt it is a loudspeaker. Some Bluetooth headphones do not say what they are.
fn are_on_the_ears(source: Option<u32>, mut ends: impl Iterator<Item = u32>) -> bool {
    const PLUGGED_IN: u32 = u32::from_be_bytes(*b"hdpn");
    /// As USB numbers them: headphones, one with a display, and headsets.
    const USB: [u32; 4] = [0x0302, 0x0303, 0x0402, 0x0404];
    source == Some(PLUGGED_IN)
        || ends.any(|end| end == kAudioStreamTerminalTypeHeadphones || USB.contains(&end))
}

/// The screen is locked or asleep.
pub fn is_locked() -> bool {
    sky_is_locked()
}

/// Low Power Mode is on.
pub fn saves_power() -> bool {
    sky_saves_power()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bluetooth_microphone_is_never_the_quiet_one() {
        let all = [
            (1, Link::Other),
            (2, Link::Bluetooth),
            (3, Link::Usb),
            (4, Link::BuiltIn),
        ];
        assert_eq!(pick(Some(3), &all), Some(3), "the person's choice");
        assert_eq!(pick(Some(1), &all), Some(1));
        assert_eq!(pick(Some(2), &all), Some(4), "AirPods keep their music");
        assert_eq!(pick(None, &all), Some(4));
        assert_eq!(pick(Some(2), &all[..3]), Some(3));
        assert_eq!(pick(Some(2), &all[1..2]), None);
        assert_eq!(pick(Some(2), &all[..2]), None, "it may be anything");
        assert_eq!(pick(Some(9), &[]), None);
    }

    #[test]
    fn a_film_on_headphones_does_not_reach_the_microphone() {
        let four = |c: &[u8; 4]| u32::from_be_bytes(*c);
        let ears = |source, ends: &[u32]| are_on_the_ears(source, ends.iter().copied());
        assert!(!ears(Some(four(b"ispk")), &[0x0301]), "the Mac’s own");
        assert!(!ears(None, &[four(b"spkr")]) && !ears(None, &[]));
        assert!(ears(Some(four(b"hdpn")), &[0x0301]), "in the socket");
        assert!(ears(None, &[four(b"hdph")]) && ears(None, &[0x0402]));
    }

    #[test]
    fn asking_core_audio_opens_nothing() {
        let before = microphone_users();
        let _ = (has_quiet_microphone(), is_locked(), saves_power());
        let _ = others_play_aloud("");
        assert!(before.iter().all(|id| !id.is_empty()));
        assert_eq!(number(0xFFFF_FFFF, kAudioDevicePropertyTransportType), None);
        assert_eq!(text(0xFFFF_FFFF, kAudioDevicePropertyDeviceUID), None);
    }
}
