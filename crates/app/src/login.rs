//! "Open at login", through the system's own list of login items.

use crate::{types::Fault, uninstall};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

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
