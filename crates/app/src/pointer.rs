//! Tip's mitt on the desktop, above every other window and in nobody's way. Only used on the main thread.

use contract::{Point, Rect, ui::Phase};
use control::{Mitt, PointerOverlay};
use objc2_foundation::MainThreadMarker;
use serde::Deserialize;
use std::cell::RefCell;

/// Rendered from the same model as Tip.
macro_rules! export {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/tip/export/pointer/",
            $name
        ))
    };
}
const REST: [&[u8]; 3] = [
    export!("mitt.png"),
    export!("mitt@2x.png"),
    export!("mitt@3x.png"),
];
const PAT: [&[u8]; 3] = [
    export!("mitt-pat.png"),
    export!("mitt-pat@2x.png"),
    export!("mitt-pat@3x.png"),
];

/// Written beside the pictures.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Measures {
    size: [f64; 2],
    hot_spot: [f64; 2],
}

/// `None` leaves the overlay with its plain arrow.
fn mitt() -> Option<Mitt> {
    let measures: Measures = serde_json::from_slice(export!("pointer.json"))
        .inspect_err(|e| tracing::warn!("the mitt cannot be used: {e}"))
        .ok()?;
    let point = |[x, y]: [f64; 2]| Point { x, y };
    Mitt::from_png(&REST, &PAT, point(measures.size), point(measures.hot_spot))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Show {
    Aim {
        at: Point,
        frame: Option<Rect>,
        label: String,
    },
    Land {
        ok: bool,
    },
    Nothing,
}

/// The mitt waits where it is while Tip thinks about the next step. In every other phase the desktop is the person's.
pub fn stays(phase: Phase) -> bool {
    matches!(phase, Phase::Thinking | Phase::Driving)
}

thread_local! {
    /// Made at the first step, so that a session without one has no extra windows.
    static OVERLAY: RefCell<Option<PointerOverlay>> = const { RefCell::new(None) };
}

pub fn show(what: Show) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    OVERLAY.with_borrow_mut(|overlay| match what {
        Show::Aim { at, frame, label } => {
            overlay
                .get_or_insert_with(|| PointerOverlay::new(main, mitt()))
                .aim(at, frame, &label);
        }
        Show::Land { ok } => {
            if let Some(overlay) = overlay {
                overlay.land(ok);
            }
        }
        Show::Nothing => {
            if let Some(overlay) = overlay {
                overlay.hide();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exported_mitt_can_be_used() {
        assert!(mitt().is_some());
    }

    #[test]
    fn the_mitt_leaves_whenever_the_person_is_in_charge() {
        for phase in [
            Phase::Resting,
            Phase::Listening,
            Phase::Asking,
            Phase::Yielded,
            Phase::Done,
            Phase::Stuck,
        ] {
            assert!(!stays(phase), "{phase:?}");
        }
        assert!(stays(Phase::Driving) && stays(Phase::Thinking));
    }
}
