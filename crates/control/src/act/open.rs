//! Opening apps and links through the workspace, which needs no permission.

use super::failed;
use crate::{apps, ax::session::Session, hand::Hand, protected};
use block2::RcBlock;
use contract::{AppInfo, ControlError, Effect};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSBundle, NSError, NSString, NSURL};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

type Opened = Result<i32, ControlError>;

/// An app that has started is in front sooner than this.
const COMES_FORWARD: Duration = Duration::from_secs(1);

/// Runs `start` with a callback, then waits for the app that opened. Gives up on a stop, though
/// macOS will still finish opening it.
fn wait_for_app(
    hand: &Hand,
    start: impl FnOnce(
        &NSWorkspace,
        &NSWorkspaceOpenConfiguration,
        &block2::DynBlock<dyn Fn(*mut NSRunningApplication, *mut NSError)>,
    ),
) -> Result<Option<i32>, ControlError> {
    let (send, receive) = mpsc::sync_channel::<Opened>(1);
    let done = RcBlock::new(move |app: *mut NSRunningApplication, error: *mut NSError| {
        // SAFETY: the callback passes live objects or null.
        let (app, error) = unsafe { (app.as_ref(), error.as_ref()) };
        let code = error.map_or(0, |e| e.code());
        let _ = send.try_send(
            app.map(|a| a.processIdentifier())
                .ok_or_else(|| failed(format!("macOS could not open it (error {code})"))),
        );
    });
    hand.effect(|_| {
        autoreleasepool(|_| {
            start(
                &NSWorkspace::sharedWorkspace(),
                &NSWorkspaceOpenConfiguration::configuration(),
                &done,
            )
        })
    })?;
    loop {
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result.map(Some),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
            Err(mpsc::RecvTimeoutError::Timeout) if hand.admit().is_err() => return Ok(None),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

pub(crate) fn app(hand: &Hand, bundle_id: &str, own_pid: i32) -> Result<Effect, ControlError> {
    if protected::is_protected_bundle(bundle_id) {
        return Err(ControlError::SecureInput);
    }
    let url = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id));
    let url = url.ok_or_else(|| ControlError::NotFound {
        what: format!("an app with the id {bundle_id}"),
    })?;
    let ask = || {
        wait_for_app(hand, |workspace, configuration, done| {
            workspace.openApplicationAtURL_configuration_completionHandler(
                &url,
                configuration,
                Some(done),
            )
        })
    };
    let Some(mut pid) = ask()? else {
        return Ok(Effect::Unknown);
    };
    let began = Instant::now();
    let mut has_asked_again = false;
    while began.elapsed() < Duration::from_secs(3) && hand.admit().is_ok() {
        // Now and then macOS starts an app and leaves it behind the others. Asked once more, it brings it forward at once.
        if !has_asked_again && began.elapsed() >= COMES_FORWARD {
            has_asked_again = true;
            match ask()? {
                Some(again) => pid = again,
                None => return Ok(Effect::Unknown),
            }
        }
        if let Ok(front) = apps::frontmost(own_pid)
            && front.pid == pid
        {
            return Ok(Effect::Confirmed {
                detail: format!("{} is in front", front.name),
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(Effect::Unknown)
}

/// With our own window in front, everything is judged for the app right behind it. That app has to come forward before it
/// gets a key or a click, because an app that is not active may drop them.
pub(crate) fn let_pass(hand: &Hand, behind: &AppInfo, own_pid: i32) -> Result<(), ControlError> {
    if behind.pid == own_pid || !apps::is_active(own_pid) {
        return Ok(());
    }
    if let Err(error) = app(hand, &behind.bundle_id, own_pid) {
        // It may take them all the same.
        tracing::warn!(%error, "the app behind ours did not come forward");
    }
    let until = Instant::now() + Duration::from_secs(1);
    while apps::is_active(own_pid) && Instant::now() < until {
        hand.admit()?;
        std::thread::sleep(Duration::from_millis(20));
    }
    hand.admit()
}

/// The app macOS would open this link in.
pub(crate) fn app_for_url(link: &str) -> Result<AppInfo, ControlError> {
    let missing = || ControlError::NotFound {
        what: "an app that opens this link".into(),
    };
    let url = complete(link)?;
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace()
            .URLForApplicationToOpenURL(&url)
            .ok_or_else(missing)?;
        let path = app.path().ok_or_else(missing)?;
        let id = NSBundle::bundleWithURL(&app).and_then(|b| b.bundleIdentifier());
        let id = id.ok_or_else(missing)?.to_string();
        Ok(apps::with_id(&id, &path))
    })
}

/// Returns the app that took the link. Whether the page loaded is a separate question.
pub(crate) fn url(hand: &Hand, link: &str) -> Result<Option<AppInfo>, ControlError> {
    let url = complete(link)?;
    if protected::is_protected_bundle(&app_for_url(link)?.bundle_id) {
        return Err(ControlError::SecureInput);
    }
    let pid = wait_for_app(hand, |workspace, configuration, done| {
        workspace.openURL_configuration_completionHandler(&url, configuration, Some(done))
    })?;
    Ok(pid.and_then(apps::info))
}

fn complete(link: &str) -> Result<objc2::rc::Retained<NSURL>, ControlError> {
    parse(link).ok_or_else(|| failed("this is not a complete web address"))
}

fn parse(link: &str) -> Option<objc2::rc::Retained<NSURL>> {
    let url = NSURL::URLWithString(&NSString::from_str(link.trim()))?;
    let scheme = url.scheme()?.to_string().to_lowercase();
    let is_web = matches!(scheme.as_str(), "http" | "https");
    (!is_web || url.host().is_some_and(|h| h.length() > 0)).then_some(url)
}

/// Whether the browser's front window now shows a page from the same host as `link`.
pub(crate) fn shows_page(s: &mut Session, hand: &Hand, link: &str) -> Result<Effect, ControlError> {
    let Some(wanted) = host(link) else {
        return Ok(Effect::Unknown);
    };
    for _ in 0..30 {
        if hand.admit().is_err() {
            break;
        }
        let document = s.front_window().ok().and_then(|w| w.text("AXDocument"));
        if document
            .as_deref()
            .and_then(host)
            .is_some_and(|h| h == wanted)
        {
            return Ok(Effect::Confirmed {
                detail: format!("{} shows {wanted}", s.app.name),
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(Effect::Unknown)
}

fn host(link: &str) -> Option<String> {
    let host = parse(link)?.host()?.to_string().to_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_need_a_scheme_and_web_links_a_host() {
        assert!(parse("https://example.com/a?b=c").is_some());
        assert!(parse("mailto:someone@example.com").is_some());
        for bad in ["example.com", "", "https://", "not a link"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_app_for_a_link_is_known_without_opening_it() {
        let folder = app_for_url("file:///System/Library/").unwrap();
        assert_eq!(folder.bundle_id, "com.apple.finder");
        assert!(!folder.name.is_empty() && !folder.name.ends_with(".app"));
        assert!(matches!(
            app_for_url("no-such-scheme-4711://x"),
            Err(ControlError::NotFound { .. })
        ));
        assert!(matches!(
            app_for_url("example.com"),
            Err(ControlError::Failed { .. })
        ));
    }

    #[test]
    fn hosts_compare_without_www_or_case_and_not_by_suffix() {
        assert_eq!(
            host("https://www.Example.com/x"),
            host("http://example.com")
        );
        assert_ne!(
            host("https://example.com.evil.test"),
            host("https://example.com")
        );
        assert_eq!(host("mailto:a@b.c"), None);
    }
}
