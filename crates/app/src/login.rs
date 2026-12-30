//! "Open at login", through the system's own list of login items, and whether that is how the app was opened.

use crate::{types::Fault, uninstall};
use objc2::{msg_send, rc::Retained};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSProcessInfo};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::time::Duration;

/// `keyAEPropData` and `keyAELaunchedAsLogInItem`.
const REASON: u32 = u32::from_be_bytes(*b"prdt");
const LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");
/// Until then macOS may still be opening what was open before the Mac was restarted.
const STARTING_UP: Duration = Duration::from_secs(3 * 60);

/// Whether a person has just opened the app, and not macOS after a login. macOS tells only while the app starts, so ask
/// during the setup.
pub fn is_opened_by_hand() -> bool {
    let event = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent();
    let reason = event.and_then(|event| {
        // SAFETY: the method takes a four-character code and may return nil.
        let reason: Option<Retained<NSAppleEventDescriptor>> =
            unsafe { msg_send![&event, paramDescriptorForKeyword: REASON] };
        reason.map(|r| r.enumCodeValue())
    });
    let awake = Duration::from_secs_f64(NSProcessInfo::processInfo().systemUptime().max(0.0));
    by_hand(reason, awake)
}

/// `awake`: how long ago the Mac was started.
fn by_hand(reason: Option<u32>, awake: Duration) -> bool {
    reason != Some(LOGIN_ITEM) && awake >= STARTING_UP
}

/// `None` when the app does not run from a bundle, so macOS has nothing to open.
pub fn is_on() -> Option<bool> {
    uninstall::bundle()?;
    // SAFETY: plain calls without preconditions.
    let status = unsafe { SMAppService::mainAppService().status() };
    Some(matches!(
        status,
        SMAppServiceStatus::Enabled | SMAppServiceStatus::RequiresApproval
    ))
}

pub fn set(on: bool) -> Result<(), Fault> {
    match is_on() {
        Some(now) if now == on => return Ok(()),
        None if !on => return Ok(()),
        None => {
            return Err(Fault::new(
                "Move Tippamitt to your Applications folder first, then turn this on again.",
            ));
        }
        Some(_) => {}
    }
    // SAFETY: plain calls without preconditions.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        if on {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    result.map_err(|e| Fault::new(format!("macOS did not accept the change: {} You can change it under Login Items in System Settings.", e.localizedDescription())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_item_and_a_mac_that_has_just_started_are_nobodys_wish() {
        let hour = Duration::from_secs(3_600);
        assert!(by_hand(None, hour), "Finder, Spotlight and the Dock");
        assert!(by_hand(Some(0), hour));
        assert!(!by_hand(Some(LOGIN_ITEM), hour));
        assert!(!by_hand(None, Duration::from_secs(40)));
    }

    #[test]
    fn asking_outside_of_a_start_is_harmless() {
        is_opened_by_hand();
    }
}
