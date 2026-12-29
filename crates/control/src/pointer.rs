//! The agent's own pointer: a click-through layer that shows where input is about to land.
//!
//! Core Animation does all the moving, so our process does no work between calls, and nothing at
//! all once the pointer is hidden.

use crate::coords;
use contract::{Point, Rect};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSBackingStoreType, NSBitmapImageRep, NSColor, NSFont, NSFontAttributeName,
    NSFontWeightSemibold, NSPanel, NSScreen, NSStringDrawing, NSView, NSWindowCollectionBehavior,
    NSWindowSharingType, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGImage, CGMutablePath, CGPath};
use objc2_foundation::{NSData, NSDictionary, NSNumber, NSString, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CAFrameRateRange, CAKeyframeAnimation, CALayer, CAMediaTiming,
    CAMediaTimingFunction, CAShapeLayer, CATextLayer, CATransaction, kCALineJoinRound,
};
use std::time::Duration;

/// Just above pop-up menus. Hit-testing recognises our click-through panels by this level.
pub(crate) const LEVEL: isize = 102;

/// Tangerine, dusk and fog from docs/DESIGN.md.
const ACCENT: [f64; 3] = [1.0, 0.541, 0.361];
const INK: [f64; 3] = [0.153, 0.196, 0.306];
const WORDS: [f64; 3] = [0.863, 0.898, 0.937];
const FADE: f64 = 0.12;
/// Long enough to be seen as a pat, and over before the next step.
const PAT: f64 = 0.16;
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
fn label_origin(at: Point, width: f64, screen: Rect) -> Point {
    const GAP: f64 = 18.0;
    /// The mitt reaches 22 points to the left of its spot and 18 to the right.
    const BESIDE: f64 = 26.0;
    let fits_right = at.x + BESIDE + width <= screen.w;
    let fits_below = at.y + GAP + LABEL_HEIGHT <= screen.h;
    let x = if fits_right {
        at.x + BESIDE
    } else {
        at.x - BESIDE - width
    };
    let y = if fits_below {
        at.y + GAP
    } else {
        at.y - GAP - LABEL_HEIGHT
    };
    Point {
        x: x.clamp(0.0, (screen.w - width).max(0.0)),
        y: y.clamp(0.0, (screen.h - LABEL_HEIGHT).max(0.0)),
    }
}

fn color([r, g, b]: [f64; 3], alpha: f64) -> CFRetained<CGColor> {
    CGColor::new_srgb(r, g, b, alpha)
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
    arrow_shape.setFillColor(Some(&color(ACCENT, 1.0)));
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
    pub root: Retained<CALayer>,
    size: Rect,
    arrow: Retained<CALayer>,
    /// Takes the place of the arrow's picture for the moment of the click.
    pat: Option<CFRetained<CGImage>>,
    outline: Retained<CAShapeLayer>,
    ring: Retained<CAShapeLayer>,
    label: Retained<CALayer>,
    text: Retained<CATextLayer>,
}

impl Scene {
    pub fn new(width: f64, height: f64, scale: f64, mitt: Option<&Mitt>) -> Self {
        let size = Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
        };
        let root = CALayer::new();
        root.setGeometryFlipped(true);
        root.setFrame(coords::to_cg(size));

        let outline = CAShapeLayer::new();
        outline.setStrokeColor(Some(&color(ACCENT, 1.0)));
        outline.setFillColor(Some(&color(ACCENT, 0.10)));
        outline.setLineWidth(2.5);

        let ring = CAShapeLayer::new();
        ring.setBounds(CGRect::new(
            CGPoint::ZERO,
            CGSize::new(2.0 * RING_RADIUS, 2.0 * RING_RADIUS),
        ));
        // SAFETY: a null transform means identity.
        let circle = unsafe { CGPath::with_ellipse_in_rect(ring.bounds(), std::ptr::null()) };
        ring.setPath(Some(&circle));
        ring.setStrokeColor(Some(&color(ACCENT, 1.0)));
        ring.setFillColor(None);
        ring.setLineWidth(2.0);

        // The mitt has its shadow in the picture.
        let pointer = mitt.map_or_else(arrow_layer, |m| m.layer(scale));

        let label = CALayer::new();
        label.setAnchorPoint(CGPoint::ZERO);
        label.setCornerRadius(LABEL_HEIGHT / 2.0);
        label.setBackgroundColor(Some(&color(INK, 0.94)));
        let text = CATextLayer::new();
        text.setFontSize(FONT_SIZE);
        text.setForegroundColor(Some(&color(WORDS, 1.0)));
        text.setContentsScale(scale);
        label.addSublayer(&text);

        for layer in [&*outline, &*ring, &*label, &*pointer] {
            layer.setContentsScale(scale);
            layer.setOpacity(0.0);
            root.addSublayer(layer);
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
        }
    }

    fn set_label(&self, words: &str, at: Point) {
        const LONGEST: usize = 48;
        let words = NSString::from_str(&crate::text::line(words, LONGEST));
        // SAFETY: an immutable constant exported by AppKit.
        let font = NSFont::systemFontOfSize_weight(FONT_SIZE, unsafe { NSFontWeightSemibold });
        // SAFETY: the attribute name and its value type match, as `NSFontAttributeName` requires.
        let size = unsafe {
            let font_object: &AnyObject = &font;
            words.sizeWithAttributes(Some(&NSDictionary::from_slices(
                &[NSFontAttributeName],
                &[font_object],
            )))
        };
        let width = size.width.ceil() + 2.0 * LABEL_PADDING;
        let origin = label_origin(at, width, self.size);
        self.label.setFrame(coords::to_cg(Rect {
            x: origin.x,
            y: origin.y,
            w: width,
            h: LABEL_HEIGHT,
        }));
        self.text.setFrame(coords::to_cg(Rect {
            x: LABEL_PADDING,
            y: (LABEL_HEIGHT - size.height) / 2.0,
            w: size.width.ceil() + 1.0,
            h: size.height,
        }));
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
        reduce_motion: bool,
    ) -> Duration {
        let position = CGPoint::new(at.x, at.y);
        let was_visible = self.arrow.opacity() > 0.0;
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
        self.set_label(words, at);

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
    let key = ns_string!("contents");
    let animation = CABasicAnimation::animationWithKeyPath(Some(key));
    // SAFETY: a CGImage is one of the types that `contents` takes.
    unsafe {
        animation.setFromValue(Some(picture.as_ref()));
        animation.setToValue(Some(picture.as_ref()));
    }
    animation.setDuration(PAT);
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
        let view =
            NSView::initWithFrame(NSView::alloc(main), CGRect::new(CGPoint::ZERO, frame.size));
        // Set before `wantsLayer`, so that the view hosts our layer and never draws itself.
        view.setLayer(Some(&scene.root));
        view.setWantsLayer(true);
        // The pointer is decoration. VoiceOver should not find an empty window.
        objc2_app_kit::NSAccessibility::setAccessibilityElement(&*panel, false);
        panel.setContentView(Some(&view));
        Self {
            bounds: coords::from_appkit(frame, main_height),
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
}

/// Main thread only. Creates its panels on first use and rebuilds them when displays change.
pub struct PointerOverlay {
    main: MainThreadMarker,
    mitt: Option<Mitt>,
    stages: Vec<Stage>,
    /// The display the pointer is on.
    current: Option<usize>,
}

impl PointerOverlay {
    /// Without a mitt it draws an arrow.
    pub fn new(main: MainThreadMarker, mitt: Option<Mitt>) -> Self {
        Self {
            main,
            mitt,
            stages: vec![],
            current: None,
        }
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
                old.panel.orderOut(None);
            }
            self.current = Some(next);
            let stage = &self.stages[next];
            let from = stage.scene.arrow_position();
            stage.panel.orderFrontRegardless();
            let frame = frame.map(|f| Rect {
                x: f.x - stage.bounds.x,
                y: f.y - stage.bounds.y,
                ..f
            });
            stage
                .scene
                .aim(from, stage.local(at), frame, label, reduce_motion)
        })
    }

    /// Call after the input. The pointer stays where it is until the next target.
    pub fn land(&mut self, ok: bool) {
        if let Some(stage) = self.current.and_then(|i| self.stages.get(i)) {
            at_once(|| stage.scene.land(ok, reduces_motion()));
        }
    }

    /// Remove everything from the screen, for example when the run ends or the person takes over.
    pub fn hide(&mut self) {
        self.current = None;
        at_once(|| {
            for stage in &self.stages {
                stage.scene.clear();
                stage.panel.orderOut(None);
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
        self.hide();
        self.stages = screens
            .iter()
            .map(|s| Stage::new(self.main, &s, main_height, self.mitt.as_ref()))
            .collect();
    }
}

impl Drop for PointerOverlay {
    fn drop(&mut self) {
        self.hide();
    }
}

fn reduces_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn labels_stay_on_the_display() {
        let screen = Rect {
            x: 0.0,
            y: 0.0,
            w: 1000.0,
            h: 600.0,
        };
        assert_eq!(
            label_origin(Point { x: 100.0, y: 100.0 }, 80.0, screen),
            Point { x: 126.0, y: 118.0 }
        );
        let corner = label_origin(Point { x: 995.0, y: 595.0 }, 80.0, screen);
        assert!(
            corner.x + 80.0 < 995.0 && corner.y + LABEL_HEIGHT < 595.0,
            "flips to the other side"
        );
        assert_eq!(
            label_origin(Point { x: 10.0, y: 10.0 }, 2000.0, screen).x,
            0.0
        );
    }
}
