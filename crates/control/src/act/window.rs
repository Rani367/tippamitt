use super::failed;
use crate::{ax::session::Session, hand::Hand, text};
use contract::{ControlError, Effect};
use std::time::Duration;

/// Bring one window to the front. `id` is `None` when only the app is known.
pub(crate) fn focus(s: &mut Session, hand: &Hand, id: Option<u32>) -> Result<Effect, ControlError> {
    let window = match id {
        // Windows on another Space are missing from the app's list. We never switch Spaces.
        Some(id) => s.window_element(id).ok_or_else(|| ControlError::NotFound {
            what: "the window on this desktop".into(),
        })?,
        None => s.front_window()?,
    };
    if window.flag("AXMinimized") == Some(true) {
        hand.set_flag(&window, "AXMinimized", false)?
            .map_err(|f| f.into_error(&s.app))?;
    }
    // Apps differ in which of these they honour, and the check below decides.
    let _ = hand.perform(&window, "AXRaise")?;
    let _ = hand.set_flag(&window, "AXMain", true)?;
    let activated = hand.set_flag(&s.root, "AXFrontmost", true)?;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(50));
        if s.root.flag("AXFrontmost") == Some(true) && s.front_window().is_ok_and(|w| w == window) {
            let title = text::line(&window.text("AXTitle").unwrap_or_default(), 80);
            return Ok(Effect::Confirmed {
                detail: if title.is_empty() {
                    format!("{} is in front", s.app.name)
                } else {
                    format!("\"{title}\" is in front")
                },
            });
        }
    }
    match activated {
        Ok(()) => Ok(Effect::Unknown),
        Err(_) => Err(failed(format!("{} did not come to the front", s.app.name))),
    }
}
