//! Tip's mitt on the desktop and what he draws there, above every other window and in nobody's way.

use contract::{Point, Rect, ui::Phase};
use control::{Mitt, Placed, PointerOverlay, Words, carry_time};
use dispatch2::DispatchQueue;
use objc2_foundation::MainThreadMarker;
use serde::Deserialize;
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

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

/// The typeface of the pages.
const FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ui/node_modules/@fontsource-variable/atkinson-hyperlegible-next/files/atkinson-hyperlegible-next-latin-wght-normal.woff2"
));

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
    static TEXT_SIZE: Cell<f64> = const { Cell::new(1.0) };
}

fn make(main: MainThreadMarker) -> PointerOverlay {
    let mut overlay = PointerOverlay::new(main, mitt());
    overlay.set_words(Words::new(FONT, TEXT_SIZE.get()));
    overlay
}

/// Only on the main thread.
pub fn show(what: Show) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    OVERLAY.with_borrow_mut(|overlay| match what {
        Show::Aim { at, frame, label } => {
            overlay
                .get_or_insert_with(|| make(main))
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

/// The queue keeps the order, so nothing that was cleared can come back.
fn on_main(change: impl FnOnce(&mut Option<PointerOverlay>, MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(main) = MainThreadMarker::new() {
            OVERLAY.with_borrow_mut(|overlay| change(overlay, main));
        }
    });
}

/// Everything that is drawn over other apps now. Called from any thread.
pub fn show_marks(marks: Vec<Placed>) {
    on_main(move |overlay, main| {
        if !marks.is_empty() {
            overlay.get_or_insert_with(|| make(main)).show_marks(&marks);
        } else if let Some(overlay) = overlay {
            overlay.show_marks(&[]);
        }
    });
}

/// From the moment in which a drag begins until it moves: the press, the grip and the first pull.
const GRIP: Duration = Duration::from_millis(170);

/// The mitt takes along what a drag that begins now takes to `to`. Called from any thread.
pub fn carry(to: Point) {
    on_main(move |overlay, _| {
        let Some(overlay) = overlay else { return };
        if let Some(from) = overlay.position() {
            let way = (to.x - from.x).hypot(to.y - from.y);
            overlay.carry(to, GRIP, carry_time(way));
        }
    });
}

/// How large the words beside a drawing and beside the mitt are, 1 for normal. Called from any thread, also when the setting changes.
pub fn set_text_size(size: f64) {
    on_main(move |overlay, _| {
        TEXT_SIZE.set(size);
        if let Some(overlay) = overlay {
            overlay.set_words(Words::new(FONT, size));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_of_the_pages_is_there() {
        assert_eq!(&FONT[..4], b"wOF2");
    }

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
