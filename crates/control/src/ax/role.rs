//! What accessibility roles mean for us.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Something a person can operate.
    Control,
    /// Words to read.
    Text,
    /// A picture. Kept only when it has a name.
    Picture,
    /// Structure. Never listed itself, but may name the group its contents are in.
    Container,
    /// Decoration such as scroll bars, not worth reading at all.
    Skip,
}

/// Normalised role name and kind.
pub(crate) fn classify(role: &str, subrole: &str) -> (&'static str, Kind) {
    use Kind::*;
    match (role, subrole) {
        (_, "AXSecureTextField") => ("field", Control),
        (_, "AXSwitch") => ("switch", Control),
        ("AXRadioButton", "AXTabButton") | (_, "AXTabButton") => ("tab", Control),
        ("AXButton" | "AXColorWell", _) => ("button", Control),
        ("AXMenuButton" | "AXPopUpButton", _) => ("popup", Control),
        (
            "AXTextField" | "AXTextArea" | "AXSearchField" | "AXDateField" | "AXTimeField"
            | "AXDateTimeArea",
            _,
        ) => ("field", Control),
        ("AXComboBox", _) => ("combobox", Control),
        ("AXCheckBox", _) => ("checkbox", Control),
        ("AXRadioButton", _) => ("radio", Control),
        ("AXLink", _) => ("link", Control),
        ("AXRow", _) => ("row", Control),
        ("AXMenuItem" | "AXMenuBarItem", _) => ("menuitem", Control),
        ("AXSlider", _) => ("slider", Control),
        ("AXIncrementor", _) => ("stepper", Control),
        ("AXDisclosureTriangle", _) => ("disclosure", Control),
        ("AXStaticText", _) => ("text", Text),
        ("AXHeading", _) => ("heading", Text),
        ("AXProgressIndicator" | "AXBusyIndicator" | "AXLevelIndicator", _) => ("progress", Text),
        ("AXImage", _) => ("image", Picture),
        (_, "AXLandmarkForm") => ("form", Container),
        ("AXCell", _) => ("cell", Container),
        ("AXToolbar", _) => ("toolbar", Container),
        ("AXTabGroup", _) => ("tabs", Container),
        ("AXList", _) => ("list", Container),
        ("AXTable", _) => ("table", Container),
        ("AXOutline", _) => ("outline", Container),
        ("AXSheet", _) => ("sheet", Container),
        ("AXMenu", _) => ("menu", Container),
        ("AXWebArea", _) => ("page", Container),
        ("AXWindow", "AXDialog" | "AXSystemDialog") => ("dialog", Container),
        (
            "AXScrollBar" | "AXValueIndicator" | "AXSplitter" | "AXGrowArea" | "AXHandle"
            | "AXRuler" | "AXColumn" | "AXMenuBar",
            _,
        ) => ("", Skip),
        _ => ("group", Container),
    }
}

/// Roles whose `AXValue` is worth a request. Secure fields are filtered out before this.
pub(crate) fn has_value(name: &str) -> bool {
    matches!(
        name,
        "text"
            | "heading"
            | "field"
            | "combobox"
            | "checkbox"
            | "switch"
            | "radio"
            | "tab"
            | "slider"
            | "stepper"
            | "progress"
            | "disclosure"
            | "popup"
            | "cell"
    )
}

/// The value is what the person entered. It must not become part of the element's identity.
pub(crate) fn is_editable(name: &str) -> bool {
    matches!(name, "field" | "combobox")
}

/// Containers that say where something is even without a name of their own.
pub(crate) fn is_landmark(name: &str) -> bool {
    matches!(
        name,
        "toolbar" | "tabs" | "sheet" | "dialog" | "menu" | "form"
    )
}

/// Words that mark a field as secret even when the app forgot to say so. These match inside longer
/// words too. `policy::names_secret` knows more languages but only whole words.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passcode",
    "passphrase",
    "passwort",
    "contraseña",
    "mot de passe",
    "סיסמה",
    "cvv",
    "cvc",
    "one-time code",
    "security code",
];

/// The buttons in the corner of a window say nothing about themselves, and one of them closes it.
pub(crate) fn window_button(subrole: &str) -> Option<&'static str> {
    Some(match subrole {
        "AXCloseButton" => "Close window",
        "AXMinimizeButton" => "Minimize window",
        "AXZoomButton" | "AXFullScreenButton" => "Zoom window",
        _ => return None,
    })
}

/// The subrole decides. The label is a second chance for web pages that build their own fields.
pub(crate) fn is_secure(role: &str, subrole: &str, labels: [&str; 4]) -> bool {
    if subrole == "AXSecureTextField" {
        return true;
    }
    let (name, _) = classify(role, subrole);
    is_editable(name)
        && subrole != "AXSearchField"
        && labels.iter().any(|l| {
            let l = l.to_lowercase();
            SECRET_WORDS.iter().any(|w| l.contains(w)) || policy::names_secret(&l)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_fields_are_recognised_by_subrole_or_label() {
        assert!(is_secure(
            "AXTextField",
            "AXSecureTextField",
            ["", "", "", ""]
        ));
        assert!(is_secure(
            "AXTextField",
            "",
            ["", "", "Enter your Password", ""]
        ));
        assert!(is_secure("AXTextField", "", ["", "", "", "login-passcode"]));
        for name in [
            "Senha",
            "パスワード",
            "Verification code",
            "Código de verificación",
            "PIN",
        ] {
            assert!(is_secure("AXTextField", "", [name, "", "", ""]), "{name}");
        }
        assert!(!is_secure(
            "AXTextField",
            "AXSearchField",
            ["Search passwords", "", "", ""]
        ));
        assert!(!is_secure("AXButton", "", ["Forgot password?", "", "", ""]));
        assert!(!is_secure(
            "AXTextField",
            "",
            ["Name", "", "", "first-name"]
        ));
    }
}
