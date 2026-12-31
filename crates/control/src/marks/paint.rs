//! The drawn lines and slips of paper as Core Animation layers. The window server does all the moving.

use super::ink::{self, Stroke, Wobble};
use crate::coords;
use contract::{Point, Rect};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSFont, NSFontAttributeName, NSFontWeightBold, NSFontWeightMedium, NSStringDrawingOptions,
    NSStringNSExtendedStringDrawing,
};
use objc2_core_foundation::{CFData, CFNumber, CFRetained, CFType, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath};
use objc2_core_text::{CTFont, CTFontDescriptor, CTFontManagerCreateFontDescriptorsFromData};
use objc2_foundation::{NSDictionary, NSNumber, NSString, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CAFrameRateRange, CAKeyframeAnimation, CALayer,
    CAMediaTiming, CAMediaTimingFunction, CAShapeLayer, CATextLayer, kCAAnimationPaced,
    kCAFillModeBackwards, kCAFillModeForwards, kCALineCapRound, kCALineJoinRound,
};
use std::{f64::consts::TAU, ptr::null};

/// From docs/DESIGN.md.
pub(crate) const TANGERINE: [f64; 3] = [1.0, 0.541, 0.361];
pub(crate) const DUSK: [f64; 3] = [0.153, 0.196, 0.306];
pub(crate) const FOG: [f64; 3] = [0.863, 0.898, 0.937];
const FERN: [f64; 3] = [0.184, 0.561, 0.478];
const WHITE: [f64; 3] = [1.0; 3];
const SHADOW: [f64; 3] = [0.05, 0.06, 0.11];

pub(crate) fn color([r, g, b]: [f64; 3], alpha: f64) -> CFRetained<CGColor> {
    CGColor::new_srgb(r, g, b, alpha)
}

fn path(points: &[Point], closed: bool) -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    if let Some((first, rest)) = points.split_first() {
        // SAFETY: a null transform means identity, and the path is alive.
        unsafe {
            CGMutablePath::move_to_point(Some(&path), null(), first.x, first.y);
            for p in rest {
                CGMutablePath::add_line_to_point(Some(&path), null(), p.x, p.y);
            }
        }
        if closed {
            CGMutablePath::close_subpath(Some(&path));
        }
    }
    path
}

fn shape(points: &CGMutablePath, fill: [f64; 3], scale: f64) -> Retained<CAShapeLayer> {
    let layer = CAShapeLayer::new();
    layer.setPath(Some(points));
    layer.setFillColor(Some(&color(fill, 1.0)));
    layer.setContentsScale(scale);
    layer
}

/// A drawing, and the part of it that changes its colour once the person has done it.
pub(super) struct Ink {
    pub layer: Retained<CALayer>,
    colour: Retained<CAShapeLayer>,
}

impl Ink {
    /// Several strokes as one drawing, from the bottom: a fine dark rim with a short shadow, a white edge as on the mitt,
    /// and the ink. The rim is what shows on white and the edge what shows on black. No edge runs across another line.
    pub fn new(strokes: &[Stroke], scale: f64) -> Self {
        const EDGE: f64 = 1.5;
        const RIM: f64 = 0.6;
        let outline = |more: f64| {
            let whole = CGMutablePath::new();
            for s in strokes {
                // SAFETY: a null transform means identity, and both paths are alive.
                unsafe {
                    let one = path(&s.outline(more), true);
                    CGMutablePath::add_path(Some(&whole), null(), Some(&one));
                }
            }
            whole
        };
        let layer = CALayer::new();
        let around = outline(EDGE + RIM);
        let rim = shape(&around, DUSK, scale);
        rim.setFillColor(Some(&color(DUSK, 0.55)));
        rim.setShadowPath(Some(&around));
        rim.setShadowColor(Some(&color(SHADOW, 1.0)));
        rim.setShadowOpacity(0.30);
        rim.setShadowRadius(2.6);
        rim.setShadowOffset(CGSize::new(0.0, 1.6));
        let colour = shape(&outline(0.0), TANGERINE, scale);
        for part in [&rim, &shape(&outline(EDGE), WHITE, scale), &colour] {
            layer.addSublayer(part);
        }
        Self { layer, colour }
    }

    /// Fern, because it is done.
    pub fn settle(&self) {
        let key = ns_string!("fillColor");
        let change = CABasicAnimation::animationWithKeyPath(Some(key));
        // SAFETY: a CGColor is the type of this property.
        unsafe { change.setFromValue(Some(color(TANGERINE, 1.0).as_ref())) };
        change.setDuration(QUICK);
        self.colour.setFillColor(Some(&color(FERN, 1.0)));
        self.colour.addAnimation_forKey(&change, Some(key));
    }
}

/// For everything that comes, goes or changes its colour.
pub(super) const QUICK: f64 = 0.12;

/// How a hand moves along a line: quick, and gentle at the end.
const PEN: [f32; 4] = [0.45, 0.05, 0.25, 1.0];

fn pen() -> Retained<CAMediaTimingFunction> {
    CAMediaTimingFunction::functionWithControlPoints(PEN[0], PEN[1], PEN[2], PEN[3])
}

fn change(
    key: &NSString,
    from: f64,
    to: f64,
    seconds: f64,
    delay: f64,
) -> Retained<CABasicAnimation> {
    let a = CABasicAnimation::animationWithKeyPath(Some(key));
    // SAFETY: callers name properties that are numbers.
    unsafe {
        a.setFromValue(Some(&NSNumber::new_f64(from)));
        a.setToValue(Some(&NSNumber::new_f64(to)));
    }
    a.setDuration(seconds);
    if delay > 0.0 {
        a.setBeginTime(CACurrentMediaTime() + delay);
    }
    // SAFETY: an immutable constant exported by QuartzCore.
    a.setFillMode(unsafe { kCAFillModeBackwards });
    a.setTimingFunction(Some(&pen()));
    a.setPreferredFrameRateRange(CAFrameRateRange::new(80.0, 120.0, 120.0));
    a
}

/// Comes into view after a while.
pub(super) fn fade_in(layer: &CALayer, seconds: f64, delay: f64) {
    let key = ns_string!("opacity");
    layer.setOpacity(1.0);
    layer.addAnimation_forKey(&change(key, 0.0, 1.0, seconds, delay), Some(key));
}

/// Goes out of view after a while.
pub(crate) fn fade_out(layer: &CALayer, seconds: f64, delay: f64) {
    let key = ns_string!("opacity");
    let from = f64::from(layer.opacity());
    layer.setOpacity(0.0);
    layer.addAnimation_forKey(&change(key, from, 0.0, seconds, delay), Some(key));
}

/// Uncovers a drawing along its line. Ink of changing width is a filled shape, which cannot be drawn on by itself, so a
/// plain stroke along the same line uncovers it.
pub(super) fn draw_on(layer: &CALayer, strokes: &[Stroke], seconds: f64, delay: f64) {
    let mask = CALayer::new();
    let total: f64 = strokes.iter().map(Stroke::length).sum::<f64>().max(1.0);
    let mut before = delay;
    for s in strokes {
        let part = CAShapeLayer::new();
        part.setPath(Some(&path(&s.line, false)));
        part.setFillColor(None);
        part.setStrokeColor(Some(&color([0.0; 3], 1.0)));
        // Narrow while the pen moves, so that nothing shows before the pen gets there. Wide once it is done, so that the
        // shadow is whole. The change needs no work from us: the animation simply ends.
        part.setLineWidth(26.0);
        // SAFETY: immutable constants exported by QuartzCore.
        unsafe {
            part.setLineCap(kCALineCapRound);
            part.setLineJoin(kCALineJoinRound);
        }
        let time = seconds * s.length() / total;
        let along = change(ns_string!("strokeEnd"), 0.0, 1.0, time, before);
        part.addAnimation_forKey(&along, None);
        let narrow = change(ns_string!("lineWidth"), 11.0, 11.0, delay + seconds, 0.0);
        part.addAnimation_forKey(&narrow, None);
        mask.addSublayer(&part);
        before += time;
    }
    // SAFETY: the mask is a new layer without a parent.
    unsafe { layer.setMask(Some(&mask)) };
}

/// The mitt with something in it. The curve is the one of the drag itself, so that both are at the same place.
pub(crate) fn carry(
    layer: &CALayer,
    from: Point,
    to: Point,
    seconds: f64,
    delay: f64,
    key: &NSString,
) {
    let a = CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("position")));
    a.setPath(Some(&path(&[from, to], false)));
    a.setDuration(seconds);
    a.setBeginTime(CACurrentMediaTime() + delay);
    // SAFETY: an immutable constant exported by QuartzCore.
    a.setFillMode(unsafe { kCAFillModeBackwards });
    let third = 1.0 / 3.0;
    let curve = CAMediaTimingFunction::functionWithControlPoints(third, 0.0, 1.0 - third, 1.0);
    a.setTimingFunction(Some(&curve));
    a.setPreferredFrameRateRange(CAFrameRateRange::new(80.0, 120.0, 120.0));
    layer.addAnimation_forKey(&a, Some(key));
}

/// The pen in the mitt. From its beginning on it wins over the line before it, and it stays at its end until the mitt is
/// sent elsewhere.
pub(crate) fn trace(layer: &CALayer, line: &[Point], seconds: f64, delay: f64, key: &NSString) {
    let a = CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("position")));
    a.setPath(Some(&path(line, false)));
    // SAFETY: immutable constants exported by QuartzCore.
    unsafe {
        a.setCalculationMode(kCAAnimationPaced);
        a.setFillMode(kCAFillModeForwards);
    }
    a.setRemovedOnCompletion(false);
    a.setDuration(seconds);
    a.setBeginTime(CACurrentMediaTime() + delay);
    a.setTimingFunction(Some(&pen()));
    a.setPreferredFrameRateRange(CAFrameRateRange::new(80.0, 120.0, 120.0));
    layer.addAnimation_forKey(&a, Some(key));
}

// Slips of paper.

/// The interface's own typeface in the weights that slips use.
pub struct Words {
    text: Retained<NSFont>,
    digits: Retained<NSFont>,
}

impl Words {
    /// `font` is the web font of the pages, and `text_size` the setting for larger text, 1 for normal.
    pub fn new(font: &[u8], text_size: f64) -> Self {
        let size = SIZE * text_size.clamp(1.0, 2.0);
        // Nothing depends on the exact look, so any font will do.
        // SAFETY: immutable constants exported by AppKit.
        let (medium, bold) = unsafe { (NSFontWeightMedium, NSFontWeightBold) };
        let system = || Self {
            text: NSFont::systemFontOfSize_weight(size, medium),
            digits: NSFont::systemFontOfSize_weight(size, bold),
        };
        Self::from_data(font, size).unwrap_or_else(system)
    }

    fn from_data(font: &[u8], size: f64) -> Option<Self> {
        if font.is_empty() {
            return None;
        }
        // SAFETY: any bytes are allowed. What is no font gives an empty list.
        let list = unsafe { CTFontManagerCreateFontDescriptorsFromData(&CFData::from_bytes(font)) };
        // SAFETY: the header documents an array of font descriptors.
        let list = unsafe {
            CFRetained::cast_unchecked::<objc2_core_foundation::CFArray<CTFontDescriptor>>(list)
        };
        let descriptor = list.iter().next()?;
        let of = |weight: f64| {
            // The axis `wght`.
            let axis = CFNumber::new_i32(i32::from_be_bytes(*b"wght"));
            // SAFETY: live objects, and a null transform means identity.
            let font = unsafe {
                let heavy = descriptor.copy_with_variation(&axis, weight);
                CTFont::with_font_descriptor(&heavy, size, null())
            };
            // SAFETY: `CTFont` is toll-free bridged to `NSFont`.
            unsafe { Retained::retain(CFRetained::as_ptr(&font).as_ptr().cast::<NSFont>()) }
        };
        Some(Self {
            text: of(500.0)?,
            digits: of(750.0)?,
        })
    }

    #[cfg(test)]
    fn name(&self) -> String {
        self.text.fontName().to_string()
    }

    /// The setting for larger text, 1 for normal.
    pub(crate) fn scale(&self) -> f64 {
        self.text.pointSize() / SIZE
    }
}

/// Points, before the setting for larger text.
const SIZE: f64 = 15.0;
/// Wider text breaks into lines.
const WIDEST: f64 = 260.0;
const MOST_LINES: f64 = 3.0;
const PAD: (f64, f64) = (13.0, 9.0);
/// The blob with the number, its distance from the left side, and from the words.
const BADGE: f64 = 24.0;
const BADGE_LEFT: f64 = 8.0;
const BADGE_GAP: f64 = 9.0;

fn text_layer(
    words: &str,
    font: &NSFont,
    ink: [f64; 3],
    at: Rect,
    scale: f64,
) -> Retained<CATextLayer> {
    let layer = CATextLayer::new();
    // SAFETY: `NSFont` is the documented type for this property on macOS, and it is toll-free bridged to CTFont. The
    // string is an `NSString`.
    unsafe {
        let font: *const NSFont = font;
        layer.setFont(font.cast::<CFType>().as_ref());
        layer.setString(Some(&NSString::from_str(words)));
    }
    layer.setFontSize(font.pointSize());
    layer.setForegroundColor(Some(&color(ink, 1.0)));
    layer.setContentsScale(scale);
    layer.setWrapped(true);
    layer.setFrame(coords::to_cg(at));
    layer
}

fn measure(words: &str, font: &NSFont, widest: f64) -> CGSize {
    let font: &AnyObject = font;
    // SAFETY: the attribute name and its value type match, as `NSFontAttributeName` requires.
    unsafe {
        let attributes = NSDictionary::from_slices(&[NSFontAttributeName], &[font]);
        NSString::from_str(words).boundingRectWithSize_options_attributes_context(
            CGSize::new(widest, 4000.0),
            NSStringDrawingOptions::UsesLineFragmentOrigin,
            Some(&attributes),
            None,
        )
    }
    .size
}

/// A few words beside a mark.
pub(super) struct Slip {
    pub size: (f64, f64),
    text: CGSize,
    words: String,
    number: Option<u32>,
    scale: f64,
}

impl Slip {
    /// `None` when there is nothing to say.
    pub fn new(words: &str, number: Option<u32>, fonts: &Words) -> Option<Self> {
        if words.is_empty() && number.is_none() {
            return None;
        }
        let k = fonts.scale();
        let (text, words) = Self::fit(words, &fonts.text, WIDEST * k);
        let (mut width, mut height) = (text.width.ceil(), text.height.ceil());
        if number.is_some() {
            height = height.max((BADGE - 2.0) * k);
            width += BADGE * k;
            width += if words.is_empty() {
                // The blob alone sits in the middle.
                2.0 * BADGE_LEFT * k
            } else {
                (BADGE_LEFT + BADGE_GAP + PAD.0) * k
            };
        } else {
            width += 2.0 * PAD.0 * k;
        }
        Some(Self {
            size: ((width + 1.0).ceil(), (height + 2.0 * PAD.1 * k).ceil()),
            text,
            words,
            number,
            scale: k,
        })
    }

    /// At most three lines. What does not fit ends in dots.
    fn fit(words: &str, font: &NSFont, widest: f64) -> (CGSize, String) {
        let tallest = measure("X", font, widest).height * MOST_LINES + 1.0;
        let mut words = words.to_owned();
        let mut size = measure(&words, font, widest);
        while size.height > tallest
            && let Some((shorter, _)) = words.trim_end_matches('…').trim_end().rsplit_once(' ')
        {
            words = format!("{shorter}…");
            size = measure(&words, font, widest);
        }
        size.width = size.width.min(widest);
        size.height = size.height.min(tallest);
        (size, words)
    }

    /// A piece of paper cut by hand: no side is quite straight.
    fn paper(&self, hand: &mut Wobble) -> CFRetained<CGMutablePath> {
        let (w, h) = self.size;
        let path = CGMutablePath::new();
        let mut off = || hand.swing() * 1.1;
        let r = 12.0f64.min(h / 2.0);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| Point {
            x: x + off(),
            y: y + off(),
        });
        let dents = [0.8, 0.5, 0.8, 0.5].map(|d| (d + off() * 0.5) * 2.0);
        let along = |a: Point, b: Point| {
            let length = (b.x - a.x).hypot(b.y - a.y).max(1e-6);
            ((b.x - a.x) / length, (b.y - a.y) / length)
        };
        for (i, dent) in dents.into_iter().enumerate() {
            let (a, b, c) = (corners[i], corners[(i + 1) % 4], corners[(i + 2) % 4]);
            let ((ux, uy), (vx, vy)) = (along(a, b), along(b, c));
            // Inwards, for a way that goes clockwise with y down.
            let middle = ((a.x + b.x) / 2.0 - uy * dent, (a.y + b.y) / 2.0 + ux * dent);
            let end = (b.x - ux * r, b.y - uy * r);
            let turn = (b.x + vx * r, b.y + vy * r);
            let path = Some(&*path);
            // SAFETY: a null transform means identity, and the path is alive.
            unsafe {
                if i == 0 {
                    CGMutablePath::move_to_point(path, null(), a.x + ux * r, a.y + uy * r);
                }
                CGMutablePath::add_quad_curve_to_point(
                    path,
                    null(),
                    middle.0,
                    middle.1,
                    end.0,
                    end.1,
                );
                CGMutablePath::add_quad_curve_to_point(path, null(), b.x, b.y, turn.0, turn.1);
            }
        }
        CGMutablePath::close_subpath(Some(&path));
        path
    }

    pub fn layer(
        &self,
        at: Point,
        fonts: &Words,
        hand: &mut Wobble,
        scale: f64,
    ) -> Retained<CALayer> {
        let all = CALayer::new();
        let (w, h) = self.size;
        all.setFrame(coords::to_cg(Rect {
            x: at.x,
            y: at.y,
            w,
            h,
        }));
        let edge = self.paper(hand);
        let paper = shape(&edge, DUSK, scale);
        // A light thread, so that the slip has an edge over a dark app.
        paper.setStrokeColor(Some(&color(FOG, 0.55)));
        paper.setLineWidth(1.0);
        paper.setShadowPath(Some(&edge));
        paper.setShadowOpacity(0.28);
        paper.setShadowRadius(5.0);
        paper.setShadowOffset(CGSize::new(0.0, 2.5));
        paper.setShadowColor(Some(&color(SHADOW, 1.0)));
        all.addSublayer(&paper);
        let mut x = PAD.0 * self.scale;
        if let Some(n) = self.number {
            all.addSublayer(&number(n, self.badge(), fonts, hand, scale));
            x = (BADGE_LEFT + BADGE + BADGE_GAP) * self.scale;
        }
        if !self.words.is_empty() {
            let at = Rect {
                x,
                y: (h - self.text.height) / 2.0 - 0.5,
                w: self.text.width.ceil() + 1.0,
                h: self.text.height.ceil() + 1.0,
            };
            all.addSublayer(&text_layer(&self.words, &fonts.text, FOG, at, scale));
        }
        all
    }

    /// Where the number is, and the tick that takes its place.
    pub fn badge(&self) -> Rect {
        let side = BADGE * self.scale;
        Rect {
            x: BADGE_LEFT * self.scale,
            y: (self.size.1 - side) / 2.0,
            w: side,
            h: side,
        }
    }

    pub fn has_number(&self) -> bool {
        self.number.is_some()
    }
}

fn blob(at: Rect, ink: [f64; 3], hand: &mut Wobble, scale: f64) -> Retained<CALayer> {
    let all = CALayer::new();
    all.setFrame(coords::to_cg(at));
    let (p, q) = (hand.swing() * 3.0, hand.swing() * 3.0);
    let edge: Vec<Point> = (0..72)
        .map(|i| {
            let a = f64::from(i) / 72.0 * TAU;
            let uneven = 0.022 * (2.0 * a + p).sin() + 0.016 * (3.0 * a + q).sin();
            let r = at.w / 2.0 * (1.0 + uneven);
            Point {
                x: at.w / 2.0 + a.cos() * r,
                y: at.h / 2.0 + a.sin() * r,
            }
        })
        .collect();
    all.addSublayer(&shape(&path(&edge, true), ink, scale));
    all
}

/// A number on a blob of ink.
fn number(n: u32, at: Rect, fonts: &Words, hand: &mut Wobble, scale: f64) -> Retained<CALayer> {
    let all = blob(at, TANGERINE, hand, scale);
    let words = n.to_string();
    let size = measure(&words, &fonts.digits, 200.0);
    let place = Rect {
        x: (at.w - size.width) / 2.0,
        y: (at.h - size.height) / 2.0 - 0.5,
        w: size.width.ceil() + 1.0,
        h: size.height.ceil() + 1.0,
    };
    all.addSublayer(&text_layer(&words, &fonts.digits, DUSK, place, scale));
    all
}

/// A white tick on fern: the person has done it.
pub(super) fn done(at: Rect, hand: &mut Wobble, scale: f64) -> Retained<CALayer> {
    let all = blob(at, FERN, hand, scale);
    let middle = Point {
        x: at.w / 2.0,
        y: at.h / 2.0,
    };
    let tick = ink::tick(middle, at.w * 0.62).outline(-0.7);
    all.addSublayer(&shape(&path(&tick, true), WHITE, scale));
    all
}

/// Where the mitt is while it rests at the end of a line.
pub(super) fn resting(end: Point) -> Rect {
    Rect {
        x: end.x - 22.0,
        y: end.y - 4.0,
        w: 42.0,
        h: 52.0,
    }
}

fn overlap(a: Rect, b: Rect) -> f64 {
    coords::intersect(a, b).map_or(0.0, coords::area)
}

/// Where a slip goes: beside the mark, on the display, and over nothing that matters.
pub(super) fn place_note((w, h): (f64, f64), mark: Rect, avoid: &[Rect], screen: Rect) -> Rect {
    const GAP: f64 = 12.0;
    const MARGIN: f64 = 8.0;
    let c = mark.center();
    let (right, left) = (mark.x + mark.w + GAP, mark.x - GAP - w);
    let (below, above) = (mark.y + mark.h + GAP, mark.y - GAP - h);
    let spots = [
        (right, c.y - h / 2.0),
        (left, c.y - h / 2.0),
        (c.x - w / 2.0, below),
        (c.x - w / 2.0, above),
        (right, below - GAP),
        (left, below - GAP),
        (right, above + GAP),
        (left, above + GAP),
    ];
    let within = |at: f64, start: f64, room: f64, size: f64| {
        let first = start + MARGIN;
        at.clamp(first, (start + room - size - MARGIN).max(first))
    };
    let mut best = (f64::MAX, Rect::default());
    for ((x, y), order) in spots.into_iter().zip(0u8..) {
        let inside = Rect {
            x: within(x, screen.x, screen.w, w),
            y: within(y, screen.y, screen.h, h),
            w,
            h,
        };
        let moved = (inside.x - x).abs() + (inside.y - y).abs();
        let covered =
            avoid.iter().map(|a| overlap(inside, *a)).sum::<f64>() + 6.0 * overlap(inside, mark);
        let cost = covered / (w * h).max(1.0) * 100.0 + moved * 0.5 + f64::from(order);
        if cost < best.0 {
            best = (cost, inside);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1000.0,
        h: 600.0,
    };
    const NOTE: (f64, f64) = (180.0, 40.0);

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn is_inside(r: Rect) -> bool {
        r.x >= 8.0 && r.y >= 8.0 && r.x + r.w <= 992.0 && r.y + r.h <= 592.0
    }

    #[test]
    fn a_slip_is_on_the_display_and_not_over_its_mark() {
        for x in (0..980).step_by(35) {
            for y in (0..580).step_by(35) {
                let mark = rect(f64::from(x), f64::from(y), 80.0, 28.0);
                let note = place_note(NOTE, mark, &[], SCREEN);
                assert!(is_inside(note), "{mark:?} {note:?}");
                assert_eq!(overlap(note, mark), 0.0, "{mark:?} {note:?}");
            }
        }
    }

    #[test]
    fn a_slip_leaves_room_for_the_mitt_and_for_other_things() {
        let mark = rect(400.0, 300.0, 80.0, 28.0);
        assert_eq!(place_note(NOTE, mark, &[], SCREEN).x, 492.0, "to the right");
        let mitt = resting(Point { x: 482.0, y: 322.0 });
        let note = place_note(NOTE, mark, &[mitt], SCREEN);
        assert_eq!(overlap(note, mitt), 0.0, "{note:?}");
        let taken = [
            rect(480.0, 0.0, 520.0, 600.0),
            rect(0.0, 340.0, 1000.0, 260.0),
        ];
        let note = place_note(NOTE, mark, &taken, SCREEN);
        assert!(taken.iter().all(|t| overlap(note, *t) == 0.0), "{note:?}");
    }

    #[test]
    fn something_larger_than_the_display_still_gets_its_slip() {
        let note = place_note(NOTE, rect(-50.0, -50.0, 2000.0, 1000.0), &[], SCREEN);
        assert!(is_inside(note));
        let huge = place_note((3000.0, 40.0), rect(0.0, 0.0, 10.0, 10.0), &[], SCREEN);
        assert_eq!(huge.x, 8.0);
    }

    #[test]
    fn a_slip_has_at_most_three_lines_and_grows_with_the_text() {
        let fonts = Words::new(b"not a font", 1.0);
        assert!(Slip::new("", None, &fonts).is_none());
        let short = Slip::new("Click “Save”", None, &fonts).unwrap();
        let numbered = Slip::new("Click “Save”", Some(3), &fonts).unwrap();
        assert!(numbered.size.0 > short.size.0 && numbered.has_number());
        let long = "All the words that nobody would ever read on a small slip of paper. ".repeat(6);
        let long = Slip::new(&long, None, &fonts).unwrap();
        assert!(long.words.ends_with('…'));
        assert!(long.size.0 <= WIDEST + 2.0 * PAD.0 + 2.0);
        assert!(long.size.1 < 4.0 * short.size.1);
        let large = Words::new(b"", 1.5);
        assert!(Slip::new("Click “Save”", None, &large).unwrap().size.0 > short.size.0 * 1.3);
        let word = Slip::new(&"x".repeat(400), None, &fonts).unwrap();
        assert!(
            word.size.0 <= WIDEST + 2.0 * PAD.0 + 2.0,
            "one endless word"
        );
    }

    #[test]
    fn the_font_of_the_pages_can_be_read() {
        let font = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../ui/node_modules/@fontsource-variable/atkinson-hyperlegible-next/files/atkinson-hyperlegible-next-latin-wght-normal.woff2"
        );
        let Ok(bytes) = std::fs::read(font) else {
            // Without the packages of the pages there is nothing to read, and the system font takes over.
            return;
        };
        let name = Words::new(&bytes, 1.0).name();
        assert!(name.contains("Atkinson"), "{name}");
    }
}
