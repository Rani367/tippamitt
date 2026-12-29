//! Apps the agent must never read, capture or operate, whatever the policy says.

use crate::{apps, process};
use contract::ControlError;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use std::path::Path;

/// Consent prompts, login and password managers.
const BUNDLES: &[&str] = &[
    "com.apple.SecurityAgent",
    "com.apple.LocalAuthentication.UIAgent",
    "com.apple.UserNotificationCenter",
    "com.apple.UniversalAccessControl",
    "com.apple.accessibility.universalAccessAuthWarn",
    "com.apple.tcc.AuthorizationPromptService",
    "com.apple.EscrowSecurityAlert",
    "com.apple.NetAuthAgent",
    "com.apple.loginwindow",
    "com.apple.Passwords",
    "com.apple.keychainaccess",
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "com.bitwarden.desktop",
    "com.lastpass.LastPass",
    "com.dashlane.Dashlane",
    "com.keepersecurity.passwordmanager",
    "com.markmcguill.strongbox.mac",
    "in.sinew.Enpass-Desktop",
    "me.proton.pass.electron",
    "org.keepassxc.keepassxc",
];

/// Processes without a usual bundle id. The last one draws the Privacy & Security pane inside
/// System Settings, which is how that pane is recognised in every language.
const EXECUTABLES: &[&str] = &[
    "SecurityAgent",
    "coreautha",
    "universalAccessAuthWarn",
    "UserNotificationCenter",
    "AuthorizationPromptService",
    "UniversalAccessControl",
    "loginwindow",
    "SecurityPrivacyExtension",
];

pub(crate) fn is_protected_bundle(bundle_id: &str) -> bool {
    BUNDLES.iter().any(|b| b.eq_ignore_ascii_case(bundle_id))
}

fn is_protected_executable(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| EXECUTABLES.iter().any(|e| name == *e))
}

pub(crate) fn is_protected(pid: i32) -> bool {
    process::executable_path(pid).is_some_and(|p| is_protected_executable(&p))
        || apps::bundle_id(pid).is_some_and(|b| is_protected_bundle(&b))
}

pub(crate) fn refuse_protected(pid: i32) -> Result<(), ControlError> {
    if is_protected(pid) {
        Err(ControlError::SecureInput)
    } else {
        Ok(())
    }
}

/// Accessibility and events sent to one app keep working behind the lock screen, where nobody can
/// see or stop them.
pub(crate) fn screen_is_locked() -> bool {
    // `None` means there is no window server session, so nobody is watching either.
    let Some(session) = CGSessionCopyCurrentDictionary() else {
        return true;
    };
    // SAFETY: the header documents this dictionary as having string keys and object values.
    let session = unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(session) };
    session
        .get(&CFString::from_static_str("CGSSessionScreenIsLocked"))
        .and_then(|v| v.downcast::<CFBoolean>().ok())
        .is_some_and(|v| v.as_bool())
}

pub(crate) fn refuse_locked_screen() -> Result<(), ControlError> {
    if screen_is_locked() {
        Err(ControlError::ScreenLocked)
    } else {
        Ok(())
    }
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Some app, not necessarily the one in front, is accepting a password.
pub(crate) fn secure_input_active() -> bool {
    // SAFETY: takes no arguments and only reads window server state.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_and_password_managers_are_protected_and_ordinary_apps_are_not() {
        assert!(is_protected_bundle("com.apple.securityagent"));
        assert!(is_protected_bundle("com.1password.1password"));
        assert!(!is_protected_bundle("com.apple.TextEdit"));
        assert!(!is_protected_bundle(""));
        let pane = "/System/Library/ExtensionKit/Extensions/SecurityPrivacyExtension.appex/Contents/MacOS/SecurityPrivacyExtension";
        assert!(is_protected_executable(Path::new(pane)));
        assert!(!is_protected_executable(Path::new(
            "/Applications/SecurityAgent.app/Contents/MacOS/Notes"
        )));
        assert!(!is_protected(std::process::id() as i32));
    }
}
