//! One picture of one window through ScreenCaptureKit.
//!
//! The filter names a single window, so our own panel and pointer are never in the picture even
//! when they are on top of it.

use crate::{coords, permissions, windows};
use block2::RcBlock;
use contract::{ControlError, PermissionKind, Rect};
use objc2::{AnyThread, rc::Retained};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGImage;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};
use std::{
    ptr::NonNull,
    sync::mpsc,
    time::{Duration, Instant},
};

pub(crate) struct Shot {
    pub image: Image,
    /// The part of the desktop the image shows, in global points.
    pub region: Rect,
}

/// An immutable picture.
#[derive(Clone)]
pub(crate) struct Image(pub CFRetained<CGImage>);

// SAFETY: a CGImage never changes after creation, and its reference count is atomic.
unsafe impl Send for Image {}
// SAFETY: as above.
unsafe impl Sync for Image {}

/// Carries an object from a ScreenCaptureKit callback to the thread that waits for it.
struct Handoff<T: ?Sized + objc2::Message>(Retained<T>);

// SAFETY: used only for `SCShareableContent`, an immutable snapshot with an atomic reference
// count. The callback gives up its reference when it sends, so one thread uses it at a time.
unsafe impl Send for Handoff<SCShareableContent> {}

/// Capture a window, covered or not. Blocks for at most `patience`.
pub(crate) fn window(id: u32, own_pid: i32, patience: Duration) -> Result<Shot, ControlError> {
    if !permissions::can_record_screen() {
        // Asking ScreenCaptureKit without permission would show a prompt in the middle of a task.
        return Err(not_allowed());
    }
    let missing = || ControlError::NotFound {
        what: "the window on screen".into(),
    };
    if windows::by_id(id).ok_or_else(missing)?.pid == own_pid {
        return Err(missing());
    }
    let deadline = Instant::now() + patience;
    let content = shareable_content(deadline)?;
    // SAFETY: plain property reads on live objects.
    let target =
        unsafe { content.windows().iter().find(|w| w.windowID() == id) }.ok_or_else(missing)?;
    // SAFETY: `target` is alive, and the filter keeps what it needs.
    let filter = unsafe {
        SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &target)
    };
    // SAFETY: plain property reads on a live object.
    let (region, scale) = unsafe {
        (
            coords::from_cg(filter.contentRect()),
            f64::from(filter.pointPixelScale()),
        )
    };
    if region.w < 1.0 || region.h < 1.0 {
        return Err(missing());
    }
    let (width, height) = coords::image_size(region.w, region.h, scale.max(1.0));
    // SAFETY: a new configuration object, set up before anything else sees it.
    let configuration = unsafe {
        let c = SCStreamConfiguration::new();
        c.setWidth(width);
        c.setHeight(height);
        c.setScalesToFit(true);
        // Fill the image exactly, so that one linear mapping leads back to the screen.
        c.setPreservesAspectRatio(false);
        c.setIgnoreShadowsSingleWindow(true);
        c.setShowsCursor(false);
        c
    };
    let (send, receive) = mpsc::sync_channel(1);
    let done = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        // SAFETY: the callback passes a live image or null, and retaining keeps it past the callback.
        let image = NonNull::new(image).map(|i| Image(unsafe { CFRetained::retain(i) }));
        let _ = send.try_send(image.ok_or_else(|| describe(error)));
    });
    // SAFETY: the block is copied by the callee and captures only `Send` values.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &configuration,
            Some(&done),
        )
    };
    let image = wait(&receive, deadline)??;
    // A window that moved meanwhile would send clicks to the wrong place.
    match windows::by_id(id) {
        Some(now) if coords::same_place(now.frame, region) => Ok(Shot { image, region }),
        _ => Err(ControlError::WindowChanged),
    }
}

pub(crate) fn shareable_content(
    deadline: Instant,
) -> Result<Retained<SCShareableContent>, ControlError> {
    let (send, receive) = mpsc::sync_channel(1);
    let done = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: the callback passes a live object or null.
            let content = unsafe { Retained::retain(content) }.map(Handoff);
            let _ = send.try_send(content.ok_or_else(|| describe(error)));
        },
    );
    // SAFETY: the block is copied by the callee and captures only `Send` values.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, true, &done)
    };
    wait(&receive, deadline)?.map(|c| c.0)
}

fn wait<T>(receive: &mpsc::Receiver<T>, deadline: Instant) -> Result<T, ControlError> {
    let timeout = || ControlError::Failed {
        message: "the screen capture did not finish in time".into(),
    };
    receive
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| timeout())
}

fn not_allowed() -> ControlError {
    ControlError::PermissionDenied {
        kind: PermissionKind::ScreenRecording,
        bundle_id: None,
        name: "Screen Recording".into(),
    }
}

fn describe(error: *mut NSError) -> ControlError {
    const USER_DECLINED: isize = -3801;
    // SAFETY: the callback passes a live error or null.
    match unsafe { error.as_ref() } {
        Some(e) if e.code() == USER_DECLINED => not_allowed(),
        Some(e) => ControlError::Failed {
            message: format!("screen capture failed (error {})", e.code()),
        },
        None => ControlError::Failed {
            message: "screen capture failed".into(),
        },
    }
}
