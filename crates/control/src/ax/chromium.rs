//! Chromium and Electron build their accessibility tree only when asked.

use super::element::Element;
use contract::Rect;
use std::{
    path::Path,
    time::{Duration, Instant},
};

const BROWSERS: &[&str] = &[
    "com.google.Chrome",
    "org.chromium.Chromium",
    "com.microsoft.edgemac",
    "com.brave.Browser",
    "com.vivaldi.Vivaldi",
    "com.operasoftware.Opera",
    "company.thebrowser.Browser",
];

const FRAMEWORKS: &[&str] = &[
    "Electron Framework.framework",
    "Chromium Embedded Framework.framework",
];

/// `bundle` is the path of the `.app`.
pub(crate) fn is_chromium(bundle_id: &str, bundle: Option<&Path>) -> bool {
    BROWSERS.iter().any(|b| bundle_id.starts_with(b))
        || bundle.is_some_and(|b| {
            FRAMEWORKS
                .iter()
                .any(|f| b.join("Contents/Frameworks").join(f).exists())
        })
}

/// The `.app` that contains an executable.
pub(crate) fn bundle_of(executable: &Path) -> Option<&Path> {
    executable
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
}

/// Tracks the opt-in for one app process.
#[derive(Debug, Default)]
pub(crate) struct WebAccess {
    is_chromium: bool,
    asked: Option<Instant>,
    page: Option<Rect>,
    /// It has shown a page before, so a window without one is a dialog and nothing to wait for.
    has_shown: bool,
}

/// How long a fresh page tree may take to appear.
const BUILD_TIME: Duration = Duration::from_secs(4);
const ASK_AGAIN: Duration = Duration::from_secs(10);

impl WebAccess {
    pub fn new(is_chromium: bool) -> Self {
        Self {
            is_chromium,
            ..Self::default()
        }
    }

    /// Ask for the tree when it is missing.
    pub fn enable(&mut self, app: &Element) {
        let due = self.page.is_none() && self.asked.is_none_or(|t| t.elapsed() > ASK_AGAIN);
        if self.is_chromium && due {
            self.asked = Some(Instant::now());
            if let Err(fault) = app.enable_web_accessibility() {
                tracing::debug!(
                    ?fault,
                    "the app did not accept the web accessibility request"
                );
            }
        }
    }

    /// A covered window can report an old tree. A hit-test makes it catch up first.
    pub fn flush(&self, app: &Element) {
        if let Some(page) = self.page.filter(|_| self.is_chromium) {
            // Only the side effect matters, and a failure shows up in the read that follows.
            let _ = app.hit_test(page.center());
        }
    }

    pub fn saw_page(&mut self, page: Option<Rect>) {
        self.page = page;
        self.has_shown |= page.is_some();
    }

    /// The page may still be on its way.
    pub fn is_building(&self) -> bool {
        self.is_chromium
            && self.page.is_none()
            && !self.has_shown
            && self.asked.is_some_and(|t| t.elapsed() < BUILD_TIME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_bundle_id_or_embedded_framework() {
        assert!(is_chromium("com.google.Chrome.beta", None));
        assert!(!is_chromium("com.apple.Safari", None));
        let app = std::env::temp_dir()
            .join(format!("control-test-{}", std::process::id()))
            .join("Chat.app");
        std::fs::create_dir_all(app.join("Contents/Frameworks/Electron Framework.framework"))
            .unwrap();
        assert!(is_chromium(
            "com.example.chat",
            bundle_of(&app.join("Contents/MacOS/Chat"))
        ));
        assert!(!is_chromium(
            "com.example.chat",
            bundle_of(Path::new("/usr/bin/true"))
        ));
        std::fs::remove_dir_all(app.parent().unwrap()).unwrap();
    }

    #[test]
    fn waits_only_for_a_requested_page_that_has_not_shown_up() {
        let mut web = WebAccess::new(true);
        assert!(!web.is_building());
        web.asked = Some(Instant::now());
        assert!(web.is_building());
        web.saw_page(Some(Rect::default()));
        assert!(!web.is_building());
        // A dialog without a page comes to the front, and the app is asked for its tree again.
        web.saw_page(None);
        web.asked = Some(Instant::now());
        assert!(!web.is_building());
        assert!(
            !WebAccess {
                asked: Some(Instant::now()),
                ..WebAccess::new(false)
            }
            .is_building()
        );
    }
}
