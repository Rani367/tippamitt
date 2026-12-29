//! One coordinate space everywhere: CoreGraphics global points, origin at the top-left of the
//! main display, y down. Displays to the left of or above the main one have negative origins.

use contract::{Point, Rect};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGDisplayBounds, CGGetActiveDisplayList};

/// Upper bound for images sent to the vision model.
pub(crate) const MAX_PIXELS: f64 = 1_200_000.0;

pub(crate) fn from_cg(r: CGRect) -> Rect {
    let r = r.standardize();
    Rect {
        x: r.origin.x,
        y: r.origin.y,
        w: r.size.width,
        h: r.size.height,
    }
}

pub(crate) fn to_cg(r: Rect) -> CGRect {
    CGRect::new(CGPoint::new(r.x, r.y), CGSize::new(r.w, r.h))
}

pub(crate) fn area(r: Rect) -> f64 {
    r.w.max(0.0) * r.h.max(0.0)
}

pub(crate) fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = (
        (a.x + a.w).min(b.x + b.w) - x,
        (a.y + a.h).min(b.y + b.h) - y,
    );
    (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
}

/// Same place, allowing for the sub-point rounding that apps and the window server disagree on.
pub(crate) fn same_place(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
        .iter()
        .all(|d| d.abs() < 1.5)
}

/// Bounds of every active display.
pub(crate) fn displays() -> Vec<Rect> {
    let mut ids = [0u32; 16];
    let mut count = 0u32;
    // SAFETY: `ids` holds 16 entries, which is the maximum passed, and `count` is a valid out pointer.
    unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    ids.iter()
        .take(count as usize)
        .map(|id| from_cg(CGDisplayBounds(*id)))
        .collect()
}

/// Where to click: the middle of the largest part of `frame` that is inside `window` and on a
/// display. `None` when no part of it can be seen.
pub(crate) fn click_point(frame: Rect, window: Rect, displays: &[Rect]) -> Option<Point> {
    let visible = intersect(frame, window)?;
    let best = displays
        .iter()
        .filter_map(|d| intersect(visible, *d))
        .max_by(|a, b| area(*a).total_cmp(&area(*b)))?;
    Some(best.center())
}

/// Pixel size for an image of a `w` x `h` point region: native resolution, scaled down evenly to
/// fit the budget and never enlarged.
pub(crate) fn image_size(w: f64, h: f64, scale: f64) -> (usize, usize) {
    let (pw, ph) = ((w * scale).max(1.0), (h * scale).max(1.0));
    let shrink = (MAX_PIXELS / (pw * ph)).sqrt().min(1.0);
    (
        ((pw * shrink).floor() as usize).max(1),
        ((ph * shrink).floor() as usize).max(1),
    )
}

/// A rectangle in Vision's normalised, bottom-left space, mapped into `region`.
pub(crate) fn from_vision(r: CGRect, region: Rect) -> Rect {
    Rect {
        x: region.x + r.origin.x * region.w,
        y: region.y + (1.0 - r.origin.y - r.size.height) * region.h,
        w: r.size.width * region.w,
        h: r.size.height * region.h,
    }
}

/// AppKit's bottom-left frame to global points. `main_height` is the height of the display that
/// has the menu bar, whichever display the frame is on.
pub(crate) fn from_appkit(frame: CGRect, main_height: f64) -> Rect {
    Rect {
        x: frame.origin.x,
        y: main_height - (frame.origin.y + frame.size.height),
        w: frame.size.width,
        h: frame.size.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn click_point_stays_on_the_visible_part_across_displays() {
        let displays = [
            rect(0.0, 0.0, 1512.0, 982.0),
            rect(-1920.0, -200.0, 1920.0, 1080.0),
        ];
        let window = rect(-600.0, 0.0, 1200.0, 500.0);
        // Straddles both displays with the larger part on the left one.
        assert_eq!(
            click_point(rect(-300.0, 10.0, 400.0, 20.0), window, &displays),
            Some(Point { x: -150.0, y: 20.0 })
        );
        // Scrolled half out of the window.
        assert_eq!(
            click_point(rect(0.0, 480.0, 100.0, 40.0), window, &displays),
            Some(Point { x: 50.0, y: 490.0 })
        );
        assert_eq!(
            click_point(rect(0.0, 700.0, 100.0, 40.0), window, &displays),
            None
        );
        // Off every display.
        assert_eq!(
            click_point(
                rect(0.0, 0.0, 10.0, 10.0),
                rect(0.0, 0.0, 10.0, 10.0),
                &[rect(100.0, 0.0, 10.0, 10.0)]
            ),
            None
        );
    }

    #[test]
    fn images_fit_the_budget_without_enlarging() {
        assert_eq!(image_size(400.0, 300.0, 2.0), (800, 600));
        let (w, h) = image_size(1512.0, 982.0, 2.0);
        assert!((w * h) as f64 <= MAX_PIXELS);
        assert!(((w as f64 / h as f64) - 1512.0 / 982.0).abs() < 0.003);
        assert_eq!(image_size(0.0, 0.0, 2.0), (1, 1));
    }

    #[test]
    fn vision_boxes_flip_and_land_on_a_display_with_a_negative_origin() {
        let region = rect(-1000.0, -200.0, 800.0, 400.0);
        let top_left = CGRect::new(CGPoint::new(0.0, 0.9), CGSize::new(0.5, 0.1));
        let got = from_vision(top_left, region);
        assert!(
            same_place(got, rect(-1000.0, -200.0, 400.0, 40.0)),
            "{got:?}"
        );
    }

    #[test]
    fn appkit_frames_convert_with_the_main_display_height() {
        // A 1080-point display whose bottom edge is level with the bottom of a 982-point main display.
        let frame = CGRect::new(CGPoint::new(-1920.0, 0.0), CGSize::new(1920.0, 1080.0));
        assert_eq!(
            from_appkit(frame, 982.0),
            rect(-1920.0, -98.0, 1920.0, 1080.0)
        );
    }

    #[test]
    fn this_mac_reports_its_displays() {
        assert!(displays().iter().all(|d| d.w > 0.0 && d.h > 0.0));
    }
}
