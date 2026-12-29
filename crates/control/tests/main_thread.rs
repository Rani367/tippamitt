//! Checks that only work on the main thread, which the normal test harness does not use.
//! Nothing is shown on screen, no prompt appears and no input is sent.
//!
//! Set `POINTER_PICTURES` to a folder to look at the drawn pointers.

// Private modules under test are compiled in again here.
#[allow(dead_code, unused_imports)]
#[path = "../src/coords.rs"]
mod coords;
#[allow(dead_code, unused_imports)]
#[path = "../src/hand/layout.rs"]
mod layout;
#[allow(dead_code, unused_imports)]
#[path = "../src/pointer.rs"]
mod pointer;
#[allow(dead_code, unused_imports)]
#[path = "../src/text.rs"]
mod text;

use contract::{
    AppInfo, ControlError, Guard, Input, Perceive, Point, Rect, Ref, Snapshot, WindowInfo,
    WindowRef,
};
use control::{Control, Liveness, MainThreadMarker, PointerOverlay, StopKey, TakeoverWatch};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use policy::{AppRule, Context, Execute, Gate, Verdict};
use std::sync::Arc;

fn main() {
    let main = MainThreadMarker::new().expect("this test runs on the main thread");
    control_starts_without_prompts(main);
    stop_key_installs_without_taking_esc(main);
    the_active_keyboard_layout_is_readable(main);
    pointer_draws_at_the_target();
    a_permit_from_an_older_epoch_does_nothing(main);
    println!("main_thread: 5 checks passed");
}

fn control_starts_without_prompts(main: MainThreadMarker) {
    let live = Arc::new(Liveness::new());
    let control = Control::new(main, live.clone());
    control.refresh_keyboard_layout(main);
    let epoch = live.begin();
    assert_eq!(control.check(epoch), Ok(()));
    assert_eq!(
        control.resolve(Ref(1)),
        Err(ControlError::StaleRef { r: Ref(1) })
    );
    assert!(matches!(
        control.capture(WindowRef(1)),
        Err(ControlError::NotFound { .. })
    ));
    let own = std::process::id() as i32;
    let windows = control
        .windows()
        .expect("listing windows needs no permission");
    assert!(
        windows
            .iter()
            .all(|(app, w)| app.pid != own && w.frame.w > 0.0)
    );
    let again = control
        .windows()
        .expect("listing windows needs no permission");
    for (_, w) in &windows {
        if let Some((_, same)) = again.iter().find(|(_, o)| o.window == w.window) {
            assert_eq!(same.window, w.window);
        }
    }
    control.release_all();
    drop(TakeoverWatch::start(&control, live, |_| {}).expect("the watch needs no permission"));
}

fn the_active_keyboard_layout_is_readable(main: MainThreadMarker) {
    let map = layout::KeyMap::read(main);
    // True on every layout, because layouts without Latin letters fall back to one that has them.
    let codes: std::collections::HashSet<u16> = ('a'..='z')
        .map(|c| map.find(c, true).expect("a key for every letter").0)
        .collect();
    assert_eq!(codes.len(), 26);
    assert!(('0'..='9').all(|c| map.find(c, false).is_some()));
}

fn stop_key_installs_without_taking_esc(main: MainThreadMarker) {
    let key = StopKey::new(main, Arc::new(Liveness::new()), |_| {})
        .expect("installing the handler needs no permission");
    assert!(!key.is_armed());
    key.disarm();
    let mut overlay = PointerOverlay::new(main, None);
    overlay.land(true);
    overlay.hide();
}

/// Uses an app that does not exist, so that even a broken check could not open anything.
fn a_permit_from_an_older_epoch_does_nothing(main: MainThreadMarker) {
    let app = AppInfo {
        bundle_id: "com.example.missing".into(),
        name: "Missing".into(),
        pid: 0,
    };
    let window = WindowInfo {
        window: WindowRef(1),
        title: String::new(),
        frame: Rect::default(),
        modal: false,
    };
    let snapshot = Snapshot {
        id: 1,
        app: app.clone(),
        window,
        focus: None,
        elements: vec![],
        partial: false,
        coverage: 0.0,
    };
    let live = Arc::new(Liveness::new());
    let control = Control::new(main, live.clone());
    let mut gate = Gate::default();
    gate.know_apps(std::slice::from_ref(&app));
    let mut permit = |epoch| {
        gate.begin_task("open Missing", epoch);
        let input = Input::OpenApp {
            bundle_id: app.bundle_id.clone(),
        };
        match gate.judge(
            input,
            &Context {
                app: &app,
                rule: AppRule::Allow,
                snapshot: &snapshot,
                receiver: None,
            },
            epoch,
        ) {
            Verdict::Allow(permit) => permit,
            Verdict::Ask(card) => gate.approve(&card.id, epoch).expect("a fresh approval"),
            other => panic!("policy said {other:?}"),
        }
    };
    let old = permit(live.begin());
    live.begin();
    assert_eq!(control.execute(old), Err(ControlError::Cancelled));
    let held = permit(live.begin());
    live.take_over();
    assert_eq!(control.execute(held), Err(ControlError::UserTakeover));
    let current = permit(live.begin());
    // The second answer is for a locked screen, where nothing may be done at all.
    assert!(matches!(
        control.execute(current),
        Err(ControlError::NotFound { .. } | ControlError::ScreenLocked)
    ));
}

fn pointer_draws_at_the_target() {
    let picture = |name: &str| {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/tip/export/pointer"
        );
        std::fs::read(std::path::Path::new(folder).join(name)).expect("the exported mitt")
    };
    let (rest, pat) = (picture("mitt.png"), picture("mitt-pat.png"));
    let mitt = pointer::Mitt::from_png(
        &[&rest],
        &[&pat],
        Point { x: 64.0, y: 64.0 },
        Point { x: 25.6, y: 13.8 },
    )
    .expect("a picture");
    draws(None, "arrow.png");
    draws(Some(&mitt), "mitt.png");
}

/// With the arrow or with the mitt.
fn draws(mitt: Option<&pointer::Mitt>, picture: &str) {
    const W: usize = 360;
    const H: usize = 200;
    let scene = pointer::Scene::new(W as f64, H as f64, 1.0, mitt);
    let button = Rect {
        x: 60.0,
        y: 50.0,
        w: 120.0,
        h: 36.0,
    };
    let at = Point { x: 120.0, y: 68.0 };
    let wait = scene.aim(None, at, Some(button), "Click Send", true);
    assert!(wait.as_millis() > 0 && wait.as_millis() < 500);

    let pixels = render(&scene, W, H);
    let rgb = |x: f64, y: f64| {
        let i = (y as usize * W + x as usize) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    // Measured from the top left: the pointer's body, the outline, the dark label, and nothing
    // in the mirrored position that a wrong vertical flip would give.
    let is_accent = |[r, g, b]: [u8; 3]| r > 180 && g < 160 && b < 130 && r > g + 60;
    assert!(
        is_accent(rgb(at.x + 6.0, at.y + 6.0)),
        "pointer {:?}",
        rgb(at.x + 6.0, at.y + 6.0)
    );
    assert!(
        is_accent(rgb(button.x - 3.0, button.y + 18.0)),
        "outline {:?}",
        rgb(button.x - 3.0, button.y + 18.0)
    );
    assert!(
        rgb(at.x + 31.0, at.y + 30.0)[0] < 60,
        "label {:?}",
        rgb(at.x + 31.0, at.y + 30.0)
    );
    assert_eq!(rgb(at.x + 6.0, H as f64 - at.y - 6.0), [255; 3]);

    if let Some(folder) = std::env::var_os("POINTER_PICTURES") {
        let path = std::path::Path::new(&folder).join(picture);
        let mut encoder = png::Encoder::new(
            std::fs::File::create(path).expect("writable path"),
            W as u32,
            H as u32,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&pixels))
            .expect("valid image");
    }
}

fn render(scene: &pointer::Scene, width: usize, height: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    // SAFETY: an immutable constant exported by CoreGraphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).expect("sRGB exists");
    // SAFETY: the buffer has `height` rows of `width * 4` bytes and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .expect("valid bitmap");
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    CGContext::fill_rect(
        Some(&context),
        CGRect::new(CGPoint::ZERO, CGSize::new(width as f64, height as f64)),
    );
    // `renderInContext` ignores the flip of the layer it starts from, so apply it here.
    CGContext::translate_ctm(Some(&context), 0.0, height as f64);
    CGContext::scale_ctm(Some(&context), 1.0, -1.0);
    scene.root.renderInContext(&context);
    drop(context);
    rgba
}
