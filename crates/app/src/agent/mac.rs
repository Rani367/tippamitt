//! What this Mac allows and has, apart from what the harness itself needs.

use super::{
    lock,
    notes::{Kept, Notes},
};
use crate::types::{Fault, PermissionKind, PermissionState, Permissions};
use crate::uninstall::BUNDLE_ID;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use control::{
    Control,
    permissions::{self, ControlScope, Grant, Pane},
};
use dispatch2::DispatchQueue;
use engine::{Hardware, hardware::HardwareError};
use objc2::{
    AnyThread,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace,
    NSGraphicsContext, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSLocale, NSNumber, NSPoint, NSRect, NSSize, NSString,
    ns_string,
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

/// Kept until the watch is to end.
pub type Watch = Box<dyn Send>;

/// Tests have a Mac of their own.
pub trait Mac: Send + Sync {
    /// Silent, so that it can be polled.
    fn permissions(&self) -> Permissions;
    /// May show the macOS prompt. Does not wait for the answer.
    fn request(&self, kind: PermissionKind) -> Result<(), Fault>;
    fn allow_app(&self, bundle_id: &str);
    fn can_control(&self, bundle_id: &str) -> bool;
    fn open_settings(&self, kind: PermissionKind) -> bool;
    fn icon(&self, bundle_id: &str) -> Option<String>;
    fn hardware(&self, models: &Path) -> Result<Hardware, HardwareError>;
    /// A task is about to begin.
    fn prepare(&self) {}
    /// Some app keeps the display on, as for a film or a talk.
    fn keeps_display_awake(&self) -> bool;
    /// Another app plays something that the microphone can hear.
    fn plays_aloud(&self) -> bool;
    /// Keeps the display on and the Mac unlocked for as long as the answer is held. Tip can do nothing on a dark one.
    fn stay_awake(&self) -> Option<Watch>;
    /// Keeps the Mac from going to sleep by itself for as long as the answer is held. The display may go dark.
    fn stay_up(&self) -> Option<Watch>;
}

pub struct System {
    control: Arc<Control>,
    notes: Mutex<Option<Arc<Kept<Notes>>>>,
    icons: Mutex<HashMap<String, Option<String>>>,
}

impl System {
    pub fn new(control: Arc<Control>) -> Self {
        Self {
            control,
            notes: Mutex::default(),
            icons: Mutex::default(),
        }
    }

    /// Known once the app's folder is.
    pub fn remember_in(&self, notes: Arc<Kept<Notes>>) {
        *lock(&self.notes) = Some(notes);
    }

    fn notes(&self) -> Notes {
        lock(&self.notes)
            .as_ref()
            .map(|n| n.get())
            .unwrap_or_default()
    }

    fn note(&self, change: impl FnOnce(&mut Notes)) {
        if let Some(notes) = lock(&self.notes).as_ref()
            && let Err(fault) = notes.change(change)
        {
            tracing::warn!("{fault}");
        }
    }
}

/// macOS does not tell "no" from "never asked" for these two, so we remember whether we asked.
fn unless_granted(asked: bool) -> PermissionState {
    if asked {
        PermissionState::Denied
    } else {
        PermissionState::Unknown
    }
}

fn microphone_state(grant: Grant) -> PermissionState {
    match grant {
        Grant::Granted => PermissionState::Granted,
        Grant::Denied => PermissionState::Denied,
        Grant::NotAsked | Grant::Unknown => PermissionState::Unknown,
    }
}

fn control_state(scope: ControlScope, asked: bool) -> PermissionState {
    match scope {
        ControlScope::WholeMac => PermissionState::Granted,
        ControlScope::ChosenApps => PermissionState::SomeApps,
        ControlScope::None => unless_granted(asked),
    }
}

/// Since macOS 27.3, single apps can be chosen instead of the whole Mac.
fn per_app(version: (isize, isize)) -> bool {
    version >= (27, 3)
}

impl Mac for System {
    fn permissions(&self) -> Permissions {
        let notes = self.notes();
        Permissions {
            microphone: microphone_state(permissions::microphone()),
            screen: if permissions::can_record_screen() {
                PermissionState::Granted
            } else {
                unless_granted(notes.asked_for_screen)
            },
            control: control_state(permissions::control_scope(), notes.asked_for_control),
            control_name: permissions::control_pane_name().into(),
            per_app_control: per_app(permissions::os_version()),
        }
    }

    fn request(&self, kind: PermissionKind) -> Result<(), Fault> {
        match kind {
            PermissionKind::Microphone => permissions::request_microphone(|granted| {
                // The recogniser of older systems needs a yes of its own. Asked here, it does not come up in the
                // middle of the first request.
                const NEEDS_NONE_SINCE: isize = 26;
                if granted && permissions::os_version().0 < NEEDS_NONE_SINCE {
                    voice::request_speech();
                }
                tracing::info!(
                    "the microphone was {}",
                    if granted { "allowed" } else { "refused" }
                );
            }),
            PermissionKind::Screen => {
                self.note(|n| n.asked_for_screen = true);
                permissions::request_screen_recording();
            }
            PermissionKind::Control => {
                self.note(|n| n.asked_for_control = true);
                // For the whole Mac. Whoever prefers single apps chooses them in System Settings.
                permissions::request_control(None);
            }
        }
        Ok(())
    }

    fn allow_app(&self, bundle_id: &str) {
        self.note(|n| n.asked_for_control = true);
        permissions::request_control(Some(bundle_id));
    }

    fn can_control(&self, bundle_id: &str) -> bool {
        permissions::can_control(bundle_id)
    }

    fn open_settings(&self, kind: PermissionKind) -> bool {
        permissions::open_settings(match kind {
            PermissionKind::Microphone => Pane::Microphone,
            PermissionKind::Screen => Pane::ScreenRecording,
            PermissionKind::Control => Pane::Control,
        })
    }

    fn icon(&self, bundle_id: &str) -> Option<String> {
        if let Some(icon) = lock(&self.icons).get(bundle_id) {
            return icon.clone();
        }
        let icon = autoreleasepool(|_| draw_icon(bundle_id));
        lock(&self.icons).insert(bundle_id.to_owned(), icon.clone());
        icon
    }

    fn hardware(&self, models: &Path) -> Result<Hardware, HardwareError> {
        Hardware::probe(models)
    }

    fn prepare(&self) {
        control::warm_up_text_recognition();
        let control = self.control.clone();
        DispatchQueue::main().exec_async(move || {
            if let Some(main) = MainThreadMarker::new() {
                control.refresh_keyboard_layout(main);
            }
        });
    }

    fn keeps_display_awake(&self) -> bool {
        display_assertions() > 0
    }

    fn plays_aloud(&self) -> bool {
        voice::others_play_aloud(BUNDLE_ID)
    }

    fn stay_awake(&self) -> Option<Watch> {
        let kind = ns_string!("PreventUserIdleDisplaySleep");
        Some(Box::new(Awake::new(kind, ns_string!("Tip is working"))?))
    }

    fn stay_up(&self) -> Option<Watch> {
        let kind = ns_string!("PreventUserIdleSystemSleep");
        Some(Box::new(Awake::new(
            kind,
            ns_string!("Tip is settling in"),
        )?))
    }
}

/// A wish of ours that the display or the Mac stays on, which ends with this value and with the app.
struct Awake(u32);

impl Awake {
    fn new(kind: &NSString, why: &NSString) -> Option<Self> {
        const ON: u32 = 255;
        let mut id = 0;
        // SAFETY: both strings live through the call, and `id` is a place for one number.
        let result = unsafe { IOPMAssertionCreateWithName(kind, ON, why, &raw mut id) };
        if result != 0 {
            tracing::warn!("macOS does not promise {kind}: {result}");
        }
        (result == 0).then_some(Self(id))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the number of an assertion that is ours, released once.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    /// Shows no prompt and needs no permission.
    fn IOPMCopyAssertionsStatus(status: *mut *mut NSDictionary<NSString, NSNumber>) -> i32;
    fn IOPMAssertionCreateWithName(
        kind: &NSString,
        level: u32,
        name: &NSString,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// How many apps keep the display on.
fn display_assertions() -> isize {
    autoreleasepool(|_| {
        let mut status = std::ptr::null_mut();
        // SAFETY: the function writes one retained dictionary of strings and numbers, or leaves the null in place.
        let status = unsafe {
            let result = IOPMCopyAssertionsStatus(&raw mut status);
            Retained::from_raw(status).filter(|_| result == 0)
        };
        let level = status.and_then(|s| s.objectForKey(ns_string!("PreventUserIdleDisplaySleep")));
        level.map_or(0, |n| n.integerValue())
    })
}

/// The app's icon as a small PNG.
fn draw_icon(bundle_id: &str) -> Option<String> {
    const SIDE: isize = 72;
    let workspace = NSWorkspace::sharedWorkspace();
    let place = workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
    let icon = workspace.iconForFile(&*place.path()?);
    // SAFETY: null planes ask for memory of its own, and the numbers describe plain 8-bit RGBA.
    let picture = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), SIDE, SIDE, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&picture)?;
    // The current context belongs to this thread alone.
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let side = SIDE as f64;
    icon.drawInRect_fromRect_operation_fraction(
        NSRect::new(NSPoint::ZERO, NSSize::new(side, side)),
        NSRect::ZERO,
        NSCompositingOperation::Copy,
        1.0,
    );
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: no properties, so there are none of the wrong type.
    let png = unsafe {
        picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(STANDARD.encode(png.to_vec()))
}

/// The language the person speaks to their Mac, for example `en-GB`.
pub fn locale() -> String {
    languages()
        .into_iter()
        .next()
        .unwrap_or_else(|| "en-US".into())
}

/// All of the person's languages, the first one first.
pub fn languages() -> Vec<String> {
    let languages = NSLocale::preferredLanguages();
    languages.iter().map(|l| l.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_answer_is_not_a_no_until_we_have_asked() {
        assert_eq!(
            control_state(ControlScope::None, false),
            PermissionState::Unknown
        );
        assert_eq!(
            control_state(ControlScope::None, true),
            PermissionState::Denied
        );
        assert_eq!(
            control_state(ControlScope::ChosenApps, true),
            PermissionState::SomeApps
        );
        assert_eq!(
            control_state(ControlScope::WholeMac, false),
            PermissionState::Granted
        );
        assert_eq!(microphone_state(Grant::NotAsked), PermissionState::Unknown);
        assert_eq!(microphone_state(Grant::Denied), PermissionState::Denied);
    }

    #[test]
    fn single_apps_can_be_chosen_from_27_3_on() {
        assert!(per_app((27, 3)) && per_app((28, 0)));
        assert!(!per_app((27, 2)) && !per_app((26, 4)) && !per_app((15, 7)));
    }

    #[test]
    fn finder_has_an_icon_and_a_missing_app_has_none() {
        let icon = draw_icon("com.apple.finder").unwrap();
        let png = STANDARD.decode(icon).unwrap();
        assert!(png.starts_with(b"\x89PNG") && png.len() > 500);
        assert_eq!(draw_icon("com.example.missing"), None);
    }

    #[test]
    fn the_display_and_the_mac_stay_on_while_somebody_wants_it() {
        let test = ns_string!("A test of Tippamitt");
        assert!(Awake::new(ns_string!("PreventUserIdleSystemSleep"), test).is_some());
        let awake = Awake::new(ns_string!("PreventUserIdleDisplaySleep"), test).unwrap();
        assert!(display_assertions() > 0);
        drop(awake);
        assert!(display_assertions() >= 0);
    }

    #[test]
    fn the_language_is_an_identifier() {
        assert!(locale().len() >= 2);
    }
}
