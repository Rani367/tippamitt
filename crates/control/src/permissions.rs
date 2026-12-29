//! macOS privacy permissions.
//!
//! Functions called `request_*` can show a system prompt. Nothing else here does, so status can
//! be polled at any time. Ask for one permission at a time: macOS may drop a second prompt that
//! follows the first at once.

use crate::sys;
use block2::RcBlock;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSProcessInfo, NSString, NSURL};
use std::{ffi::c_void, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    Granted,
    Denied,
    /// macOS will show its prompt when asked.
    NotAsked,
    /// Cannot be told, for example because the target app is not running.
    Unknown,
}

/// How much of the Mac we may operate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlScope {
    None,
    /// Only apps the person chose. System-wide input is dropped by macOS without an error.
    ChosenApps,
    WholeMac,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Control,
    ScreenRecording,
    Microphone,
    Automation,
}

/// Major, minor.
pub fn os_version() -> (isize, isize) {
    static VERSION: OnceLock<(isize, isize)> = OnceLock::new();
    *VERSION.get_or_init(|| {
        let v = NSProcessInfo::processInfo().operatingSystemVersion();
        (v.majorVersion, v.minorVersion)
    })
}

/// What System Settings calls the permission to operate other apps, so that instructions match
/// what the person sees.
pub fn control_pane_name() -> &'static str {
    control_pane_name_on(os_version())
}

fn control_pane_name_on(version: (isize, isize)) -> &'static str {
    match version {
        (..=26, _) => "Accessibility",
        (27, ..=2) => "Device Control and Data Access",
        _ => "System & App Protection Override",
    }
}

/// The option key and the "all applications" value for asking about one target. New in 27.3.
fn target_constants() -> Option<(&'static CFString, &'static CFString)> {
    sys::string_constant(c"kAXTrustedCheckOptionTargetBundleIdentifier").zip(sys::string_constant(
        c"kAXTrustedCheckTargetAllApplications",
    ))
}

fn trusted_for(target: &CFString, key: &CFString, prompt: bool) -> bool {
    // SAFETY: a `CFStringRef` constant available since 10.9.
    let prompt_key = unsafe { kAXTrustedCheckOptionPrompt };
    let options = CFDictionary::<CFString, CFType>::from_slices(
        &[key, prompt_key],
        &[target, CFBoolean::new(prompt)],
    );
    // SAFETY: the keys and value types are the ones the header documents.
    unsafe { AXIsProcessTrustedWithOptions(Some((*options).as_ref())) }
}

/// Never cache the answer. The person can change it at any time.
pub fn control_scope() -> ControlScope {
    // SAFETY: no arguments and no side effects.
    let any = unsafe { AXIsProcessTrusted() };
    match target_constants() {
        _ if !any => ControlScope::None,
        Some((key, all)) if !trusted_for(all, key, false) => ControlScope::ChosenApps,
        _ => ControlScope::WholeMac,
    }
}

/// Whether this app may be read and operated right now. Advisory: the app itself can still refuse,
/// which surfaces as `ControlError::PermissionDenied`.
pub fn can_control(bundle_id: &str) -> bool {
    match target_constants() {
        Some((key, all)) if bundle_id.is_empty() => trusted_for(all, key, false),
        Some((key, _)) => trusted_for(&CFString::from_str(bundle_id), key, false),
        // SAFETY: no arguments and no side effects.
        None => unsafe { AXIsProcessTrusted() },
    }
}

/// Shows the macOS prompt for one app, or for the whole Mac with `None`. The answer arrives
/// later: poll [`can_control`]. Before 27.3 there is only one answer for every app.
pub fn request_control(bundle_id: Option<&str>) {
    match target_constants() {
        Some((key, all)) => {
            let target = bundle_id.map(CFString::from_str);
            trusted_for(target.as_deref().unwrap_or(all), key, true);
        }
        None => {
            // SAFETY: a `CFStringRef` constant available since 10.9.
            let key = unsafe { kAXTrustedCheckOptionPrompt };
            let options =
                CFDictionary::<CFString, CFType>::from_slices(&[key], &[CFBoolean::new(true)]);
            // SAFETY: the key and value types are the ones the header documents.
            unsafe { AXIsProcessTrustedWithOptions(Some((*options).as_ref())) };
        }
    }
}

pub fn can_record_screen() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Shows the macOS prompt once. Later calls only report the current answer.
pub fn request_screen_recording() -> bool {
    CGRequestScreenCaptureAccess()
}

pub fn microphone() -> Grant {
    // SAFETY: an immutable constant exported by AVFoundation.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return Grant::Unknown;
    };
    // SAFETY: audio is one of the two media types this method accepts.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::Authorized => Grant::Granted,
        AVAuthorizationStatus::NotDetermined => Grant::NotAsked,
        AVAuthorizationStatus::Denied | AVAuthorizationStatus::Restricted => Grant::Denied,
        _ => Grant::Unknown,
    }
}

/// `answer` runs on a system queue. Without `NSMicrophoneUsageDescription` in the bundle, macOS
/// ends the process.
pub fn request_microphone(answer: impl Fn(bool) + Send + 'static) {
    // SAFETY: an immutable constant exported by AVFoundation.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return answer(false);
    };
    let block = RcBlock::new(move |granted: objc2::runtime::Bool| answer(granted.as_bool()));
    // SAFETY: audio is a valid media type, and the block is `Send` as the background queue requires.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &block) };
}

/// Whether we may send Apple events to an app. Silent.
pub fn automation(bundle_id: &str) -> Grant {
    apple_event::permission(bundle_id, false)
}

/// Shows the prompt for one app, which must be running. Blocks until the person answers, so call
/// it from a background thread.
pub fn request_automation(bundle_id: &str) -> Grant {
    apple_event::permission(bundle_id, true)
}

mod apple_event {
    use super::{Grant, c_void};

    /// `AEDesc`, which the header packs to two bytes.
    #[repr(C, packed(2))]
    struct Descriptor {
        kind: u32,
        handle: *mut c_void,
    }

    const BUNDLE_ID: u32 = u32::from_be_bytes(*b"bund");
    const ANY: u32 = u32::from_be_bytes(*b"****");

    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn AECreateDesc(kind: u32, data: *const c_void, size: isize, out: *mut Descriptor) -> i16;
        fn AEDisposeDesc(d: *mut Descriptor) -> i16;
        fn AEDeterminePermissionToAutomateTarget(
            target: *const Descriptor,
            class: u32,
            id: u32,
            ask: u8,
        ) -> i32;
    }

    pub(super) fn permission(bundle_id: &str, ask: bool) -> Grant {
        let mut target = Descriptor {
            kind: 0,
            handle: std::ptr::null_mut(),
        };
        // SAFETY: the pointer and length describe `bundle_id`, which is copied into `target`.
        if unsafe {
            AECreateDesc(
                BUNDLE_ID,
                bundle_id.as_ptr().cast(),
                bundle_id.len() as isize,
                &mut target,
            )
        } != 0
        {
            return Grant::Unknown;
        }
        // SAFETY: `target` was initialised above and is disposed exactly once.
        let status = unsafe {
            let status = AEDeterminePermissionToAutomateTarget(&target, ANY, ANY, ask.into());
            AEDisposeDesc(&mut target);
            status
        };
        meaning(status)
    }

    pub(super) fn meaning(status: i32) -> Grant {
        match status {
            0 => Grant::Granted,
            -1743 => Grant::Denied,
            -1744 => Grant::NotAsked,
            _ => Grant::Unknown,
        }
    }
}

/// Deep link to a pane of System Settings.
pub fn settings_url(pane: Pane) -> String {
    let anchor = match pane {
        // Also opens System & App Protection Override on 27.3.
        Pane::Control => "Privacy_Accessibility",
        Pane::ScreenRecording => "Privacy_ScreenCapture",
        Pane::Microphone => "Privacy_Microphone",
        Pane::Automation => "Privacy_Automation",
    };
    format!("x-apple.systempreferences:com.apple.preference.security?{anchor}")
}

/// Call this only when the person asked for it, since it brings System Settings forward.
pub fn open_settings(pane: Pane) -> bool {
    NSURL::URLWithString(&NSString::from_str(&settings_url(pane)))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_names_follow_the_system_version() {
        assert_eq!(control_pane_name_on((15, 7)), "Accessibility");
        assert_eq!(control_pane_name_on((26, 9)), "Accessibility");
        assert_eq!(
            control_pane_name_on((27, 2)),
            "Device Control and Data Access"
        );
        assert_eq!(
            control_pane_name_on((27, 3)),
            "System & App Protection Override"
        );
        assert_eq!(
            control_pane_name_on((28, 0)),
            "System & App Protection Override"
        );
    }

    #[test]
    fn silent_checks_agree_with_each_other() {
        match control_scope() {
            ControlScope::None => assert!(!can_control("com.example.nothing")),
            ControlScope::WholeMac => assert!(can_control("com.apple.finder")),
            ControlScope::ChosenApps => assert!(!can_control("")),
        }
        if os_version() >= (27, 3) {
            assert!(target_constants().is_some());
        }
        let _ = (can_record_screen(), microphone());
    }

    #[test]
    fn automation_answers_are_told_apart() {
        assert_eq!(
            [0, -1743, -1744, -600].map(apple_event::meaning),
            [
                Grant::Granted,
                Grant::Denied,
                Grant::NotAsked,
                Grant::Unknown
            ]
        );
        assert_eq!(automation("com.example.not.running"), Grant::Unknown);
    }

    #[test]
    fn settings_links_name_the_right_pane() {
        assert!(settings_url(Pane::Control).ends_with("?Privacy_Accessibility"));
        assert!(settings_url(Pane::ScreenRecording).ends_with("?Privacy_ScreenCapture"));
    }
}
