//! Reading other apps through Accessibility.

pub(crate) mod behind;
pub(crate) mod chromium;
pub(crate) mod editor;
pub(crate) mod element;
pub(crate) mod moment;
pub(crate) mod role;
pub(crate) mod session;
pub(crate) mod tree;
pub(crate) mod walk;
pub(crate) mod worker;

use contract::{AppInfo, ControlError, PermissionKind};

/// Why an accessibility call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// macOS does not let us talk to this app (-25211).
    Denied,
    /// The element no longer exists.
    Gone,
    /// No answer. An action that ends this way may still have happened.
    NoAnswer,
    /// The element has no such attribute or action.
    Unsupported,
    Other(i32),
}

impl Fault {
    pub fn into_error(self, app: &AppInfo) -> ControlError {
        let name = &app.name;
        match self {
            Fault::Denied => not_allowed(app),
            Fault::NoAnswer => ControlError::AppHung { app: name.clone() },
            Fault::Gone => ControlError::WindowChanged,
            Fault::Unsupported => ControlError::Failed {
                message: format!("{name} does not support this"),
            },
            Fault::Other(code) => ControlError::Failed {
                message: format!("{name} refused the request (accessibility error {code})"),
            },
        }
    }
}

/// macOS keeps us out of this app. The bundle id lets the interface ask for exactly this one.
pub(crate) fn not_allowed(app: &AppInfo) -> ControlError {
    ControlError::PermissionDenied {
        kind: PermissionKind::Control,
        bundle_id: Some(app.bundle_id.clone()).filter(|id| !id.is_empty()),
        name: app.name.clone(),
    }
}
