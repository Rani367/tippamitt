//! The agent's own pointer, and what it draws: a click-through layer that shows where input is about to land, and what
//! the person should look at.
//!
//! Core Animation does all the moving, so our process does no work between calls, and nothing at
//! all once the pointer is hidden.

use crate::{
    coords,
    marks::{
        Placed, Words,
        paint::{self, DUSK, FOG, TANGERINE, color},
        scene::{Around, Pen, Sheet},
    },
    windows,
};
use contract::{Point, Rect, Sight};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSBackingStoreType, NSBitmapImageRep, NSColor, NSFont, NSFontAttributeName,
    NSFontWeightSemibold, NSPanel, NSScreen, NSStringDrawing, NSView, NSWindowCollectionBehavior,
    NSWindowSharingType, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGImage, CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString, NSValue, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CAFrameRateRange, CAKeyframeAnimation, CALayer, CAMediaTiming,
    CAMediaTimingFunction, CAShapeLayer, CATextLayer, CATransaction, kCAAnimationDiscrete,
    kCALineJoinRound,
};
use std::time::Duration;

/// Just above pop-up menus. Hit-testing recognises our click-through panels by this level.
pub(crate) const LEVEL: isize = 102;

const FADE: f64 = 0.12;
/// Long enough to be seen as a pat, and over before the next step.
const PAT: f64 = 0.16;
/// The label, before the setting for larger text.
const LABEL_HEIGHT: f64 = 24.0;
const LABEL_PADDING: f64 = 10.0;
const FONT_SIZE: f64 = 12.0;
const RING_RADIUS: f64 = 15.0;

/// Pictures that take the place of the drawn arrow.
pub struct Mitt {
    /// At one pixel per point, two, and so on.
    rest: Vec<CFRetained<CGImage>>,
    /// For the moment of the click, in the same order.
    pat: Vec<CFRetained<CGImage>>,
    /// In points.
    size: CGSize,
    /// The spot that touches the target, as a share of the width and height from the top left.
    touch: CGPoint,
}

impl Mitt {
    /// Each list holds one picture as PNG at one pixel per point, two, and so on. `size` and `touch`, the spot that
    /// touches the target, are in points from the top left. `None` if something is not a picture of that size.
    pub fn from_png(rest: &[&[u8]], pat: &[&[u8]], size: Point, touch: Point) -> Option<Self> {
        let read = |list: &[&[u8]]| {
            let pictures = list.iter().zip(1usize..).map(|(png, scale)| {
                let image =
                    NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(png))?.CGImage()?;
                let fits = |pixels: usize, points: f64| pixels as f64 == points * scale as f64;
                (fits(CGImage::width(Some(&image)), size.x)
                    && fits(CGImage::height(Some(&image)), size.y))
                .then(|| image.into())
            });
            pictures
                .collect::<Option<Vec<_>>>()
                .filter(|l| !l.is_empty())
        };
        Some(Self {
            rest: read(rest)?,
            pat: read(pat)?,
            size: CGSize::new(size.x, size.y),
            touch: CGPoint::new(touch.x / size.x, touch.y / size.y),
        })
    }

    /// The smallest picture that is sharp on a display of this scale, or the largest there is.
    fn sharp(pictures: &[CFRetained<CGImage>], scale: f64) -> &CFRetained<CGImage> {
        let wanted = (scale.ceil() as usize).clamp(1, pictures.len());
        &pictures[wanted - 1]
    }

    fn layer(&self, scale: f64) -> Retained<CALayer> {
        let layer = CALayer::new();
        layer.setBounds(CGRect::new(CGPoint::ZERO, self.size));
        layer.setAnchorPoint(self.touch);
        // SAFETY: a CGImage is one of the types that `contents` takes.
        unsafe { layer.setContents(Some(Self::sharp(&self.rest, scale).as_ref())) };
        layer
    }
}

/// Seconds to travel. Short hops stay readable and long ones do not drag.
fn glide_seconds(distance: f64) -> f64 {
    (0.16 + distance / 4000.0).clamp(0.16, 0.42)
}

/// Below and to the right of the pointer, moved as needed to stay on the display.
fn label_origin(at: Point, width: f64, height: f64, screen: Rect) -> Point {
    const GAP: f64 = 18.0;
    /// The mitt reaches 22 points to the left of its spot and 18 to the right.
    const BESIDE: f64 = 26.0;
    let fits_right = at.x + BESIDE + width <= screen.w;
    let fits_below = at.y + GAP + height <= screen.h;
    let x = if fits_right {
        at.x + BESIDE
    } else {
        at.x - BESIDE - width
    };
    let y = if fits_below {
        at.y + GAP
    } else {
        at.y - GAP - height
    };
    Point {
        x: x.clamp(0.0, (screen.w - width).max(0.0)),
        y: y.clamp(0.0, (screen.h - height).max(0.0)),
    }
}

fn rounded(frame: Rect, radius: f64) -> CFRetained<CGPath> {
    // CoreGraphics aborts when the radius is more than half of a side.
    let radius = radius.min(frame.w / 2.0).min(frame.h / 2.0).max(0.0);
    // SAFETY: a null transform means identity, and the radius fits the rectangle.
    unsafe { CGPath::with_rounded_rect(coords::to_cg(frame), radius, radius, std::ptr::null()) }
}

fn arrow() -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    let points = [(0.0, 0.0), (17.5, 7.0), (9.8, 9.8), (7.0, 17.5)];
    // SAFETY: a null transform means identity, and the path is alive.
    unsafe {
        CGMutablePath::move_to_point(Some(&path), std::ptr::null(), points[0].0, points[0].1);
        for (x, y) in &points[1..] {
            CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), *x, *y);
        }
    }
    CGMutablePath::close_subpath(Some(&path));
    path
}

/// The drawn stand-in for the mitt.
fn arrow_layer() -> Retained<CALayer> {
    let arrow_shape = CAShapeLayer::new();
    arrow_shape.setAnchorPoint(CGPoint::ZERO);
    arrow_shape.setPath(Some(&arrow()));
    arrow_shape.setFillColor(Some(&color(TANGERINE, 1.0)));
    arrow_shape.setStrokeColor(Some(&color([1.0; 3], 1.0)));
    arrow_shape.setLineWidth(1.8);
    // SAFETY: an immutable constant exported by QuartzCore.
    arrow_shape.setLineJoin(unsafe { kCALineJoinRound });
    arrow_shape.setShadowOpacity(0.35);
    arrow_shape.setShadowRadius(3.0);
    arrow_shape.setShadowOffset(CGSize::new(0.0, 1.5));
    arrow_shape.into_super()
}

/// The layers on one display. Their origin is its top-left corner.
pub(crate) struct Scene {
    /// For the view. AppKit takes back a flip that is set on it, so it holds one layer that counts from the top, and
    /// everything is drawn in that one.
    pub root: Retained<CALayer>,
    size: Rect,
    arrow: Retained<CALayer>,
    /// Takes the place of the arrow's picture for the moment of the click.
    pat: Option<CFRetained<CGImage>>,
    outline: Retained<CAShapeLayer>,
    ring: Retained<CAShapeLayer>,
    label: Retained<CALayer>,
    text: Retained<CATextLayer>,
    /// Lies below everything that belongs to the pointer.
    marks: Sheet,
    scale: f64,
}

impl Scene {
    pub fn new(width: f64, height: f64, scale: f64, mitt: Option<&Mitt>) -> Self {
        let size = Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
        };
        let (root, top) = (CALayer::new(), CALayer::new());
        root.setFrame(coords::to_cg(size));
        top.setGeometryFlipped(true);
        top.setFrame(coords::to_cg(size));
        root.addSublayer(&top);
        let below = CALayer::new();
        top.addSublayer(&below);

        let outline = CAShapeLayer::new();
        outline.setStrokeColor(Some(&color(TANGERINE, 1.0)));
        outline.setFillColor(Some(&color(TANGERINE, 0.10)));
        outline.setLineWidth(2.5);

        let ring = CAShapeLayer::new();
        ring.setBounds(CGRect::new(
            CGPoint::ZERO,
            CGSize::new(2.0 * RING_RADIUS, 2.0 * RING_RADIUS),
        ));
        // SAFETY: a null transform means identity.
        let circle = unsafe { CGPath::with_ellipse_in_rect(ring.bounds(), std::ptr::null()) };
        ring.setPath(Some(&circle));
        ring.setStrokeColor(Some(&color(TANGERINE, 1.0)));
        ring.setFillColor(None);
        ring.setLineWidth(2.0);

        // The mitt has its shadow in the picture.
        let pointer = mitt.map_or_else(arrow_layer, |m| m.layer(scale));

        let label = CALayer::new();
        label.setAnchorPoint(CGPoint::ZERO);
        label.setBackgroundColor(Some(&color(DUSK, 0.94)));
        let text = CATextLayer::new();
        text.setForegroundColor(Some(&color(FOG, 1.0)));
        text.setContentsScale(scale);
        label.addSublayer(&text);

        for layer in [&*outline, &*ring, &*label, &*pointer] {
            layer.setContentsScale(scale);
            layer.setOpacity(0.0);
            top.addSublayer(layer);
        }
        Self {
            root,
            size,
            arrow: pointer,
            pat: mitt.map(|m| Mitt::sharp(&m.pat, scale).clone()),
            outline,
            ring,
            label,
            text,
            marks: Sheet::new(below),
            scale,
        }
    }

    /// A view that shows these layers and nothing else.
    pub fn view(&self, main: MainThreadMarker) -> Retained<NSView> {
        let view = NSView::initWithFrame(NSView::alloc(main), coords::to_cg(self.size));
        // Set before `wantsLayer`, so that the view hosts our layer and never draws itself.
        view.setLayer(Some(&self.root));
        view.setWantsLayer(true);
        view
    }

    fn set_label(&self, words: &str, at: Point, text_size: f64) {
        const LONGEST: usize = 48;
        let [height, padding, font_size] =
            [LABEL_HEIGHT, LABEL_PADDING, FONT_SIZE].map(|n| n * text_size);
        let words = NSString::from_str(&crate::text::line(words, LONGEST));
        // SAFETY: an immutable constant exported by AppKit.
        let font = NSFont::systemFontOfSize_weight(font_size, unsafe { NSFontWeightSemibold });
        // SAFETY: the attribute name and its value type match, as `NSFontAttributeName` requires.
        let size = unsafe {
            let font_object: &AnyObject = &font;
            words.sizeWithAttributes(Some(&NSDictionary::from_slices(
                &[NSFontAttributeName],
                &[font_object],
            )))
        };
        let width = size.width.ceil() + 2.0 * padding;
        let origin = label_origin(at, width, height, self.size);
        self.label.setCornerRadius(height / 2.0);
        self.label.setFrame(coords::to_cg(Rect {
            x: origin.x,
            y: origin.y,
            w: width,
            h: height,
        }));
        self.text.setFrame(coords::to_cg(Rect {
            x: padding,
            y: (height - size.height) / 2.0,
            w: size.width.ceil() + 1.0,
            h: size.height,
        }));
        self.text.setFontSize(font_size);
        // SAFETY: `NSFont` is the documented type for this property on macOS, and it is toll-free
        // bridged to CTFont. The string is an `NSString`.
        unsafe {
            let font: *const NSFont = &*font;
            self.text
                .setFont(font.cast::<objc2_core_foundation::CFType>().as_ref());
            self.text.setString(Some(&words));
        }
        self.label
            .setOpacity(if words.length() > 0 { 1.0 } else { 0.0 });
    }

    /// Show the final state at once, then animate towards it. Returns the time that takes.
    pub fn aim(
        &self,
        from: Option<Point>,
        at: Point,
        frame: Option<Rect>,
        words: &str,
        text_size: f64,
        reduce_motion: bool,
    ) -> Duration {
        let position = CGPoint::new(at.x, at.y);
        let was_visible = self.arrow.opacity() > 0.0;
        self.arrow.removeAllAnimations();
        self.arrow.setPosition(position);
        self.arrow.setOpacity(1.0);
        self.ring.setPosition(position);
        self.outline.setPath(
            frame
                .map(|f| {
                    rounded(
                        Rect {
                            x: f.x - 3.0,
                            y: f.y - 3.0,
                            w: f.w + 6.0,
                            h: f.h + 6.0,
                        },
                        7.0,
                    )
                })
                .as_deref(),
        );
        self.outline.setOpacity(1.0);
        self.set_label(words, at, text_size);

        if reduce_motion {
            for layer in [&*self.arrow, &*self.outline, &*self.label] {
                fade(layer, 0.0, 1.0, FADE);
            }
            return Duration::from_secs_f64(FADE);
        }
        let mut glide = FADE;
        match from {
            Some(from) => {
                glide = glide_seconds((from.x - at.x).hypot(from.y - at.y));
                fly(&self.arrow, from, at, glide);
            }
            None if !was_visible => fade(&self.arrow, 0.0, 1.0, FADE),
            None => {}
        }
        fade(&self.outline, 0.0, 1.0, FADE);
        fade(&self.label, 0.0, 1.0, FADE);
        // The ring closes on the exact point just as the pointer gets there.
        animate(
            &self.ring,
            ns_string!("transform.scale"),
            &NSNumber::new_f64(3.0),
            &NSNumber::new_f64(0.4),
            glide,
        );
        fade(&self.ring, 1.0, 0.2, glide);
        Duration::from_secs_f64(glide)
    }

    /// The input was delivered, or was not. A short squash means it landed.
    pub fn land(&self, ok: bool, reduce_motion: bool) {
        if let Some(pat) = self.pat.as_ref().filter(|_| ok) {
            swap(&self.arrow, pat);
        }
        if ok && !reduce_motion {
            animate(
                &self.arrow,
                ns_string!("transform.scale"),
                &NSNumber::new_f64(0.78),
                &NSNumber::new_f64(1.0),
                0.09,
            );
        }
        for layer in [&*self.outline, &*self.label] {
            let from = layer.opacity();
            layer.setOpacity(0.0);
            fade(layer, from, 0.0, FADE);
        }
    }

    /// Takes along what it holds, as the drag below it does. `after` is the time until that begins to move.
    pub fn carry(
        &self,
        from: Point,
        to: Point,
        after: Duration,
        time: Duration,
        reduce_motion: bool,
    ) {
        let (after, time) = (after.as_secs_f64(), time.as_secs_f64());
        self.arrow.setPosition(CGPoint::new(to.x, to.y));
        self.arrow.setOpacity(1.0);
        let outline = self.outline.opacity();
        self.outline.setOpacity(0.0);
        fade(&self.outline, outline, 0.0, FADE);
        if let Some(pat) = &self.pat {
            hold(&self.arrow, pat, after + time);
        }
        // The one animation that a new target has to replace.
        let key = ns_string!("position");
        if reduce_motion {
            // It goes at the one place and comes at the other, and nothing travels.
            let whole = after + time;
            let (gone, back) = (after / whole, 1.0 - FADE / whole);
            let middle = f64::midpoint(gone, back);
            let there = CAKeyframeAnimation::animationWithKeyPath(Some(key));
            // SAFETY: an immutable constant exported by QuartzCore.
            there.setCalculationMode(unsafe { kCAAnimationDiscrete });
            let places = [from, to].map(point_value);
            keyframes(&there, &places, &[0.0, middle, 1.0], whole);
            self.arrow.addAnimation_forKey(&there, Some(key));
            let seen = CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("opacity")));
            let times = [0.0, gone, middle, back, 1.0];
            let shown = [1.0, 1.0, 0.0, 0.0, 1.0].map(NSNumber::new_f64);
            keyframes(&seen, &shown.map(Into::into), &times, whole);
            self.arrow
                .addAnimation_forKey(&seen, Some(ns_string!("opacity")));
            return;
        }
        paint::carry(&self.arrow, from, to, time, after, key);
    }

    /// Draw, move or take away marks. The mitt draws what is new, rests beside a step, and leaves after everything else.
    pub fn show_marks(&mut self, marks: &[Placed], around: &Around<'_>, may_draw: bool) {
        let from = self.arrow_position();
        let lead = |start: Point| {
            from.map_or(0.0, |p| glide_seconds((p.x - start.x).hypot(p.y - start.y)))
        };
        let nothing = |_: Point| 0.0;
        let is_led = may_draw && !around.reduce_motion;
        let pens = self
            .marks
            .show(marks, around, if is_led { &lead } else { &nothing });
        let step = marks.iter().rev().find(|p| p.mark.is_step);
        if !may_draw {
            return;
        }
        if let Some((first, last)) = pens.first().zip(pens.last()) {
            self.follow_pens(
                &pens,
                first,
                last,
                from,
                step.is_some(),
                around.reduce_motion,
            );
        } else if let Some(rest) = step.and_then(|p| self.marks.rest_at(p.mark.id)) {
            let at = self.arrow.position();
            if self.arrow.opacity() > 0.0 && (at.x, at.y) != (rest.x, rest.y) {
                self.arrow.removeAllAnimations();
                self.arrow.setPosition(CGPoint::new(rest.x, rest.y));
            }
        }
    }

    fn follow_pens(
        &self,
        pens: &[Pen],
        first: &Pen,
        last: &Pen,
        from: Option<Point>,
        stays: bool,
        reduce_motion: bool,
    ) {
        /// After the last line, when nobody waits for the next step.
        const LINGER: f64 = 0.2;
        let (Some(start), Some(end)) = (first.line.first(), last.line.last()) else {
            return;
        };
        if reduce_motion && !stays {
            return;
        }
        self.arrow.removeAllAnimations();
        self.arrow.setPosition(CGPoint::new(end.x, end.y));
        self.arrow.setOpacity(1.0);
        if from.is_none() || reduce_motion {
            fade(&self.arrow, 0.0, 1.0, FADE);
        }
        if reduce_motion {
            return;
        }
        if let Some(from) = from {
            fly(&self.arrow, from, *start, first.delay);
        }
        for (n, pen) in pens.iter().enumerate() {
            let key = NSString::from_str(&format!("pen{n}"));
            paint::trace(&self.arrow, &pen.line, pen.seconds, pen.delay, &key);
        }
        if !stays {
            paint::fade_out(&self.arrow, FADE, last.delay + last.seconds + LINGER);
        }
    }

    fn has_pointer(&self) -> bool {
        self.arrow.opacity() > 0.0
    }

    fn clear(&self) {
        for layer in [&*self.arrow, &*self.outline, &*self.ring, &*self.label] {
            layer.removeAllAnimations();
            layer.setOpacity(0.0);
        }
    }

    /// Where the arrow is drawn right now, even halfway through a glide.
    fn arrow_position(&self) -> Option<Point> {
        if self.arrow.opacity() <= 0.0 {
            return None;
        }
        // SAFETY: the presentation layer is only read, and dropped before this function returns.
        let p = unsafe { self.arrow.presentationLayer() }
            .map_or(self.arrow.position(), |l| l.position());
        Some(Point { x: p.x, y: p.y })
    }
}

fn point_value(p: Point) -> Retained<AnyObject> {
    // SAFETY: plain geometry, which the value copies.
    let value = unsafe { NSValue::valueWithPoint(CGPoint::new(p.x, p.y)) };
    value.into()
}

fn keyframes(
    animation: &CAKeyframeAnimation,
    values: &[Retained<AnyObject>],
    times: &[f64],
    seconds: f64,
) {
    // SAFETY: callers pass values of the type of their property, and times from 0 to 1.
    unsafe { animation.setValues(Some(&NSArray::from_retained_slice(values))) };
    let times: Vec<_> = times.iter().map(|t| NSNumber::new_f64(*t)).collect();
    animation.setKeyTimes(Some(&NSArray::from_retained_slice(&times)));
    animation.setDuration(seconds);
}

/// Bends upwards on the way, as something that glides does, and always arrives from above.
fn bend(from: Point, to: Point) -> Point {
    let distance = (to.x - from.x).hypot(to.y - from.y);
    Point {
        x: (from.x + to.x) / 2.0,
        y: (from.y + to.y) / 2.0 - (distance * 0.18).min(90.0),
    }
}

fn fly(layer: &CALayer, from: Point, to: Point, seconds: f64) {
    let (path, over) = (CGMutablePath::new(), bend(from, to));
    // SAFETY: a null transform means identity, and the path is alive.
    unsafe {
        CGMutablePath::move_to_point(Some(&path), std::ptr::null(), from.x, from.y);
        CGMutablePath::add_quad_curve_to_point(
            Some(&path),
            std::ptr::null(),
            over.x,
            over.y,
            to.x,
            to.y,
        );
    }
    let key = ns_string!("position");
    let animation = CAKeyframeAnimation::animationWithKeyPath(Some(key));
    animation.setPath(Some(&path));
    animation.setDuration(seconds);
    animation.setTimingFunction(Some(&settling()));
    animation.setPreferredFrameRateRange(CAFrameRateRange::new(80.0, 120.0, 120.0));
    layer.addAnimation_forKey(&animation, Some(key));
}

/// Quick to leave and gentle to arrive.
fn settling() -> Retained<CAMediaTimingFunction> {
    CAMediaTimingFunction::functionWithControlPoints(0.2, 0.8, 0.2, 1.0)
}

fn animate(layer: &CALayer, key: &NSString, from: &AnyObject, to: &AnyObject, seconds: f64) {
    let animation = CABasicAnimation::animationWithKeyPath(Some(key));
    // SAFETY: callers pass numbers for scale and opacity.
    unsafe {
        animation.setFromValue(Some(from));
        animation.setToValue(Some(to));
    }
    animation.setDuration(seconds);
    animation.setTimingFunction(Some(&settling()));
    animation.setPreferredFrameRateRange(CAFrameRateRange::new(80.0, 120.0, 120.0));
    layer.addAnimation_forKey(&animation, Some(key));
}

/// Shows another picture for a moment.
fn swap(layer: &CALayer, picture: &CGImage) {
    hold(layer, picture, PAT);
}

fn hold(layer: &CALayer, picture: &CGImage, seconds: f64) {
    let key = ns_string!("contents");
    let animation = CABasicAnimation::animationWithKeyPath(Some(key));
    // SAFETY: a CGImage is one of the types that `contents` takes.
    unsafe {
        animation.setFromValue(Some(picture.as_ref()));
        animation.setToValue(Some(picture.as_ref()));
    }
    animation.setDuration(seconds);
    layer.addAnimation_forKey(&animation, Some(key));
}

fn fade(layer: &CALayer, from: f32, to: f32, seconds: f64) {
    animate(
        layer,
        ns_string!("opacity"),
        &NSNumber::new_f32(from),
        &NSNumber::new_f32(to),
        seconds,
    );
}

/// Layer properties set inside `change` take effect at once instead of easing by themselves.
fn at_once<T>(change: impl FnOnce() -> T) -> T {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    let result = change();
    CATransaction::commit();
    result
}

struct Stage {
    /// The display in global points.
    bounds: Rect,
    /// The menu bar, in points of the display. Empty if there is none now.
    menu_bar: Rect,
    panel: Retained<NSPanel>,
    scene: Scene,
}

impl Stage {
    fn new(
        main: MainThreadMarker,
        screen: &NSScreen,
        main_height: f64,
        mitt: Option<&Mitt>,
    ) -> Self {
        let frame = screen.frame();
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(main),
            frame,
            style,
            NSBackingStoreType::Buffered,
            true,
        );
        // SAFETY: we keep the panel alive ourselves, so AppKit must not release it on close.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(LEVEL);
        // For other programs that record the screen. Our own capture only ever names one window.
        panel.setSharingType(NSWindowSharingType::None);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let scene = Scene::new(
            frame.size.width,
            frame.size.height,
            screen.backingScaleFactor(),
            mitt,
        );
        let view = scene.view(main);
        // The pointer is decoration. VoiceOver should not find an empty window.
        objc2_app_kit::NSAccessibility::setAccessibilityElement(&*panel, false);
        panel.setContentView(Some(&view));
        let visible = screen.visibleFrame();
        let menu_bar = Rect {
            x: 0.0,
            y: 0.0,
            w: frame.size.width,
            h: frame.origin.y + frame.size.height - visible.origin.y - visible.size.height,
        };
        Self {
            bounds: coords::from_appkit(frame, main_height),
            menu_bar,
            panel,
            scene,
        }
    }

    fn local(&self, p: Point) -> Point {
        Point {
            x: p.x - self.bounds.x,
            y: p.y - self.bounds.y,
        }
    }

    fn local_rect(&self, r: Rect) -> Rect {
        Rect {
            x: r.x - self.bounds.x,
            y: r.y - self.bounds.y,
            ..r
        }
    }

    fn local_mark(&self, p: &Placed) -> Placed {
        Placed {
            sight: match p.sight {
                Sight::At(frame) => Sight::At(self.local_rect(frame)),
                other => other,
            },
            to: p.to.map(|r| self.local_rect(r)),
            view: self.local_rect(p.view),
            ..p.clone()
        }
    }

    /// Off the screen as soon as there is nothing on it.
    fn settle(&self) {
        if !self.scene.has_pointer() && self.scene.marks.is_empty() {
            self.panel.orderOut(None);
        }
    }
}

/// Main thread only. Creates its panels on first use and rebuilds them when displays change.
pub struct PointerOverlay {
    main: MainThreadMarker,
    mitt: Option<Mitt>,
    words: Words,
    stages: Vec<Stage>,
    /// The display the pointer is on.
    current: Option<usize>,
    /// The mitt is here because of the marks, and leaves with them.
    is_drawing: bool,
}

impl PointerOverlay {
    /// Without a mitt it draws an arrow.
    pub fn new(main: MainThreadMarker, mitt: Option<Mitt>) -> Self {
        Self {
            main,
            mitt,
            words: Words::new(&[], 1.0),
            stages: vec![],
            current: None,
            is_drawing: false,
        }
    }

    /// The typeface and size for what is written beside marks from now on. The label beside the mitt takes its size too.
    pub fn set_words(&mut self, words: Words) {
        self.words = words;
    }

    /// Point at `at`, outline `frame` and name the action, all in global points. Wait for the
    /// returned time before sending the input, so that the person sees it coming.
    pub fn aim(&mut self, at: Point, frame: Option<Rect>, label: &str) -> Duration {
        self.follow_displays();
        let Some(next) = self.stages.iter().position(|s| s.bounds.contains(at)) else {
            return Duration::ZERO;
        };
        let reduce_motion = reduces_motion();
        at_once(|| {
            if let Some(old) = self
                .current
                .filter(|old| *old != next)
                .and_then(|i| self.stages.get(i))
            {
                old.scene.clear();
                old.settle();
            }
            self.current = Some(next);
            self.is_drawing = false;
            let stage = &self.stages[next];
            let from = stage.scene.arrow_position();
            stage.panel.orderFrontRegardless();
            let frame = frame.map(|f| stage.local_rect(f));
            let (at, text_size) = (stage.local(at), self.words.scale());
            stage
                .scene
                .aim(from, at, frame, label, text_size, reduce_motion)
        })
    }

    /// Call after the input. The pointer stays where it is until the next target.
    pub fn land(&mut self, ok: bool) {
        if let Some(stage) = self.current.and_then(|i| self.stages.get(i)) {
            at_once(|| stage.scene.land(ok, reduces_motion()));
        }
    }

    /// Where the mitt or arrow is right now, in global points.
    pub fn position(&self) -> Option<Point> {
        let stage = self.stages.get(self.current?)?;
        let at = stage.scene.arrow_position()?;
        Some(Point {
            x: at.x + stage.bounds.x,
            y: at.y + stage.bounds.y,
        })
    }

    /// Move to `to` after a pause, as the drag below it does. `time` is what `carry_time` says for the way.
    pub fn carry(&mut self, to: Point, after: Duration, time: Duration) {
        let Some(start) = self.current else {
            return;
        };
        let Some(end) = self.stages.iter().position(|s| s.bounds.contains(to)) else {
            return;
        };
        let Some(from) = self.position() else {
            return;
        };
        let reduce_motion = reduces_motion();
        at_once(|| {
            // From one display to another it leaves the one at its edge while it comes in on the other.
            for (n, stage) in self.stages.iter().enumerate() {
                if n == start || n == end {
                    stage.panel.orderFrontRegardless();
                    let (from, to) = (stage.local(from), stage.local(to));
                    stage.scene.carry(from, to, after, time, reduce_motion);
                }
            }
        });
        self.current = Some(end);
    }

    /// Everything that is drawn now. An empty list clears it in the same screen update.
    pub fn show_marks(&mut self, marks: &[Placed]) {
        if marks.is_empty() {
            at_once(|| {
                for stage in &mut self.stages {
                    stage.scene.marks.clear();
                    if self.is_drawing {
                        stage.scene.clear();
                    }
                    stage.settle();
                }
            });
            if std::mem::take(&mut self.is_drawing) {
                self.current = None;
            }
            return;
        }
        self.follow_displays();
        let reduce_motion = reduces_motion();
        let others = obstacles();
        let homes: Vec<Option<usize>> = marks.iter().map(|p| self.home_of(p)).collect();
        // The mitt goes to the display of the newest mark that can be seen, unless it is busy with an action.
        let is_free = self.current.is_none() || self.is_drawing;
        let wanted = homes.iter().rev().flatten().next().copied();
        let pen = wanted.filter(|_| is_free);
        at_once(|| {
            for (n, stage) in self.stages.iter_mut().enumerate() {
                let here: Vec<Placed> = marks
                    .iter()
                    .zip(&homes)
                    .filter(|(_, home)| **home == Some(n))
                    .map(|(p, _)| stage.local_mark(p))
                    .collect();
                let mut avoid: Vec<Rect> = others.iter().map(|r| stage.local_rect(*r)).collect();
                avoid.push(stage.menu_bar);
                let around = Around {
                    words: &self.words,
                    scale: stage.scene.scale,
                    screen: stage.scene.size,
                    avoid: &avoid,
                    reduce_motion,
                };
                if !here.is_empty() {
                    stage.panel.orderFrontRegardless();
                } else if self.is_drawing && pen.is_some() && pen != Some(n) {
                    stage.scene.clear();
                }
                stage.scene.show_marks(&here, &around, pen == Some(n));
                stage.settle();
            }
        });
        if let Some(pen) = pen {
            self.current = Some(pen);
            self.is_drawing = true;
        }
    }

    /// The display that shows a mark. One that cannot be seen now stays where it was, so that it can fade.
    fn home_of(&self, placed: &Placed) -> Option<usize> {
        let on = |p: Point| self.stages.iter().position(|s| s.bounds.contains(p));
        match placed.middle() {
            Some(middle) => on(middle),
            None => {
                let id = placed.mark.id;
                self.stages.iter().position(|s| s.scene.marks.has(id))
            }
        }
    }

    /// Take the pointer from the screen, for example when the run ends or the person takes over. Marks stay.
    pub fn hide(&mut self) {
        self.current = None;
        self.is_drawing = false;
        at_once(|| {
            for stage in &self.stages {
                stage.scene.clear();
                stage.settle();
            }
        });
    }

    fn follow_displays(&mut self) {
        let screens = NSScreen::screens(self.main);
        // The first screen has the menu bar and defines the origin of both coordinate systems.
        let main_height = screens.firstObject().map_or(0.0, |s| s.frame().size.height);
        let wanted: Vec<Rect> = screens
            .iter()
            .map(|s| coords::from_appkit(s.frame(), main_height))
            .collect();
        if self
            .stages
            .iter()
            .map(|s| s.bounds)
            .eq(wanted.iter().copied())
        {
            return;
        }
        self.put_away();
        self.stages = screens
            .iter()
            .map(|s| Stage::new(self.main, &s, main_height, self.mitt.as_ref()))
            .collect();
    }

    fn put_away(&mut self) {
        self.show_marks(&[]);
        self.hide();
    }
}

impl Drop for PointerOverlay {
    fn drop(&mut self) {
        self.put_away();
    }
}

/// What a slip should not lie over: our own windows and open menus, in global points.
fn obstacles() -> Vec<Rect> {
    const MENU_LAYER: i32 = 101;
    let own_pid = std::process::id() as i32;
    let windows = windows::on_screen().into_iter();
    windows
        .filter(|w| w.layer == MENU_LAYER || w.pid == own_pid && w.layer as isize != LEVEL)
        .map(|w| w.frame)
        .collect()
}

fn reduces_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{Anchor, Mark, Ref, Shape};

    #[test]
    fn glides_take_longer_for_longer_ways_within_limits() {
        assert_eq!(glide_seconds(0.0), 0.16);
        assert!(glide_seconds(400.0) > glide_seconds(100.0));
        assert_eq!(glide_seconds(1e6), 0.42);
    }

    #[test]
    fn the_way_bends_upwards_whichever_way_it_goes() {
        let (a, b) = (Point { x: 0.0, y: 0.0 }, Point { x: 400.0, y: 0.0 });
        assert!(bend(a, b).y < -30.0 && bend(b, a).y < -30.0);
        assert!(bend(a, Point { x: 4_000.0, y: 0.0 }).y >= -90.0);
        assert_eq!(bend(a, a), a);
    }

    #[test]
    fn a_mitt_keeps_its_shape_and_nonsense_is_no_picture() {
        let picture = |scale: u32| {
            let mut png = Vec::new();
            let mut encoder = png::Encoder::new(&mut png, 20 * scale, 40 * scale);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            let pixels = vec![255; (20 * 40 * 4 * scale * scale) as usize];
            writer.write_image_data(&pixels).unwrap();
            writer.finish().unwrap();
            png
        };
        let (one, two) = (picture(1), picture(2));
        let (size, touch) = (Point { x: 20.0, y: 40.0 }, Point { x: 5.0, y: 10.0 });
        let read = |list: &[&[u8]]| Mitt::from_png(list, list, size, touch);
        let mitt = read(&[&one, &two]).unwrap();
        assert_eq!(mitt.layer(2.0).anchorPoint(), CGPoint::new(0.25, 0.25));
        for (scale, pixels) in [(1.0, 20), (1.5, 40), (2.0, 40), (3.0, 40)] {
            let shown = Mitt::sharp(&mitt.rest, scale);
            assert_eq!(CGImage::width(Some(shown)), pixels, "at {scale}");
        }
        assert!(read(&[]).is_none());
        for wrong in [&b""[..], b"not a picture", &two] {
            assert!(read(&[wrong]).is_none());
        }
    }

    fn step(id: u32, x: f64, is_step: bool) -> Placed {
        let frame = Rect {
            x,
            y: 300.0,
            w: 90.0,
            h: 28.0,
        };
        Placed {
            mark: Mark {
                id,
                at: Anchor::Element(Ref(id)),
                shape: Shape::Circle,
                note: "Click “Save”".into(),
                number: None,
                is_step,
            },
            sight: Sight::At(frame),
            to: None,
            view: frame,
            is_ticked: false,
            is_still: true,
        }
    }

    fn show(scene: &mut Scene, marks: &[Placed], reduce_motion: bool) {
        let words = Words::new(&[], 1.0);
        let around = Around {
            words: &words,
            scale: 1.0,
            screen: scene.size,
            avoid: &[],
            reduce_motion,
        };
        at_once(|| scene.show_marks(marks, &around, true));
    }

    #[test]
    fn the_mitt_rests_beside_a_step_and_goes_along_with_it() {
        for reduce_motion in [false, true] {
            let mut scene = Scene::new(1200.0, 800.0, 1.0, None);
            show(&mut scene, &[step(1, 400.0, true)], reduce_motion);
            assert!(scene.has_pointer());
            let at = |s: &Scene| s.arrow.position();
            let first = at(&scene);
            assert!(
                first.x > 445.0 && first.y > 300.0,
                "at the lower right: {first:?}"
            );
            show(&mut scene, &[step(1, 450.0, true)], reduce_motion);
            assert_eq!(at(&scene), CGPoint::new(first.x + 50.0, first.y));
            // The next step, while the last one is still being ticked off.
            show(
                &mut scene,
                &[step(1, 450.0, true), step(2, 800.0, true)],
                reduce_motion,
            );
            assert!(at(&scene).x > 845.0);
        }
    }

    #[test]
    fn the_mitt_leaves_after_pointing_something_out() {
        let mut scene = Scene::new(1200.0, 800.0, 1.0, None);
        show(&mut scene, &[step(1, 400.0, false)], false);
        assert!(!scene.has_pointer(), "once the animation is over");
        let keys = scene.arrow.animationKeys().map(|k| k.to_vec());
        let keys: Vec<String> = keys.iter().flatten().map(|k| k.to_string()).collect();
        assert!(
            keys.contains(&"pen0".into()) && keys.contains(&"opacity".into()),
            "until then it draws: {keys:?}"
        );
        let mut calm = Scene::new(1200.0, 800.0, 1.0, None);
        show(&mut calm, &[step(1, 400.0, false)], true);
        assert!(calm.arrow.animationKeys().is_none_or(|k| k.is_empty()));
    }

    #[test]
    fn a_new_target_replaces_every_movement_of_the_mitt() {
        let mut scene = Scene::new(1200.0, 800.0, 1.0, None);
        show(&mut scene, &[step(1, 400.0, true)], false);
        let at = Point { x: 50.0, y: 60.0 };
        scene.aim(None, at, None, "Click Save", 1.0, false);
        let keys = scene.arrow.animationKeys().map(|k| k.to_vec());
        let is_pen = |k: &objc2::rc::Retained<NSString>| k.to_string().starts_with("pen");
        assert!(!keys.iter().flatten().any(is_pen));
        assert_eq!(scene.arrow.position(), CGPoint::new(50.0, 60.0));
    }

    #[test]
    fn the_label_grows_with_the_setting_for_larger_text() {
        let scene = Scene::new(1200.0, 800.0, 1.0, None);
        let at = Point { x: 50.0, y: 60.0 };
        let shown = |text_size| {
            scene.aim(None, at, None, "Click Save", text_size, false);
            (scene.label.frame().size, scene.text.fontSize())
        };
        let (small, large) = (shown(1.0), shown(2.0));
        assert_eq!((small.0.height, small.1), (24.0, 12.0));
        assert_eq!((large.0.height, large.1), (48.0, 24.0));
        assert!(large.0.width > 1.8 * small.0.width);
    }

    #[test]
    fn labels_stay_on_the_display() {
        let screen = Rect {
            x: 0.0,
            y: 0.0,
            w: 1000.0,
            h: 600.0,
        };
        assert_eq!(
            label_origin(Point { x: 100.0, y: 100.0 }, 80.0, LABEL_HEIGHT, screen),
            Point { x: 126.0, y: 118.0 }
        );
        for height in [LABEL_HEIGHT, 2.0 * LABEL_HEIGHT] {
            let corner = label_origin(Point { x: 995.0, y: 595.0 }, 80.0, height, screen);
            assert!(
                corner.x + 80.0 < 995.0 && corner.y + height < 595.0,
                "flips to the other side"
            );
        }
        assert_eq!(
            label_origin(Point { x: 10.0, y: 10.0 }, 2000.0, LABEL_HEIGHT, screen).x,
            0.0
        );
    }
}
