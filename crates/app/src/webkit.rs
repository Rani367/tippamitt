//! Settings that must be on the WebKit configuration before a web view exists.

use objc2::{ClassType, msg_send, rc::Retained, runtime::NSObjectProtocol, sel};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSString};
use objc2_web_kit::{WKPreferences, WKWebViewConfiguration, WKWebsiteDataStore};
use std::panic::AssertUnwindSafe;

/// WebKit holds pages at 60 frames a second unless this private feature is off. Measured: 120 with it off.
const SLOW_FEATURE: &str = "PreferPageRenderingUpdatesNear60FPSEnabled";

/// Every web view needs its own configuration, or Tauri's page and message handlers are not connected.
/// Nothing the pages do is stored on disk.
pub fn configuration(main: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: called on the main thread with valid objects.
    let configuration = unsafe { WKWebViewConfiguration::new(main) };
    unsafe { configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main)) };
    let preferences = unsafe { configuration.preferences() };
    if !allow_full_frame_rate(&preferences) {
        tracing::warn!(
            "this version of WebKit does not offer the faster frame rate, so pages run at 60"
        );
    }
    configuration
}

/// Private API, so every step is checked first and any exception is caught. False means "stay at 60".
fn allow_full_frame_rate(preferences: &WKPreferences) -> bool {
    objc2::exception::catch(AssertUnwindSafe(|| {
        let class = WKPreferences::class();
        // SAFETY: both selectors are checked before use, and have had these signatures since macOS 10.12.
        unsafe {
            let listed: bool = msg_send![class, respondsToSelector: sel!(_features)];
            if !listed || !preferences.respondsToSelector(sel!(_setEnabled:forFeature:)) {
                return false;
            }
            let features: Option<Retained<NSArray<NSObject>>> = msg_send![class, _features];
            for feature in features.iter().flat_map(|all| all.iter()) {
                if !feature.respondsToSelector(sel!(key)) {
                    return false;
                }
                let key: Option<Retained<NSString>> = msg_send![&*feature, key];
                if key.is_some_and(|k| k.to_string() == SLOW_FEATURE) {
                    let _: () = msg_send![preferences, _setEnabled: false, forFeature: &*feature];
                    return true;
                }
            }
            false
        }
    }))
    .unwrap_or(false)
}

/// Runs before the page's own script. The standard menu of a web view offers "Reload", which makes no sense here.
pub const QUIET_CONTEXT_MENU: &str = "addEventListener('contextmenu', (e) => { if (!e.target.closest?.('input, textarea, [contenteditable]')) e.preventDefault(); });";
