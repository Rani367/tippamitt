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
#[path = "../src/marks"]
mod marks {
    pub mod ink;
    pub mod paint;
    pub mod scene;
    pub use paint::Words;
    pub use scene::Placed;
}
#[allow(dead_code, unused_imports)]
#[path = "../src/pointer.rs"]
mod pointer;
#[allow(dead_code, unused_imports)]
#[path = "../src/process.rs"]
mod process;
#[allow(dead_code, unused_imports)]
#[path = "../src/text.rs"]
mod text;
/// Every guarded value here is valid between statements, as in the crate.
fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
#[allow(dead_code, unused_imports)]
#[path = "../src/windows.rs"]
mod windows;
#[allow(dead_code, unused_imports)]
#[path = "../src/watch"]
mod watch {
    pub mod downloads;
    mod teller;
    use teller::Teller;
}

use contract::{Anchor, Direction, Mark, Shape, Sight};
use contract::{
    AppInfo, ControlError, Guard, Input, Loading, Notice, Perceive, Point, Rect, Ref, Snapshot,
    WindowInfo, WindowRef,
};
use control::{Control, Liveness, MainThreadMarker, PointerOverlay, StopKey, TakeoverWatch};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{
    NSDate, NSProgress, NSProgressFileOperationKind, NSProgressFileOperationKindCopying,
    NSProgressFileOperationKindDownloading, NSProgressKindFile, NSRunLoop, NSString, NSURL,
};
use policy::{AppRule, Context, Execute, Gate, Verdict};
use std::{
    path::Path,
    process::Command,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

/// Set for a second process that announces a download, as a browser does.
const PUBLISH: &str = "TIP_TEST_PUBLISH";

fn main() {
    if let Ok(what) = std::env::var(PUBLISH) {
        return publish(&what);
    }
    let main = MainThreadMarker::new().expect("this test runs on the main thread");
    control_starts_without_prompts(main);
    stop_key_installs_without_taking_esc(main);
    the_active_keyboard_layout_is_readable(main);
    pointer_draws_at_the_target();
    a_view_shows_the_target_where_it_is(main);
    marks_are_drawn_around_things(main);
    the_mitt_arrives_with_what_it_carries(main);
    a_permit_from_an_older_epoch_does_nothing(main);
    downloads_of_other_apps_are_heard();
    println!("main_thread: 9 checks passed");
}

fn spin(seconds: f64) {
    let until = NSDate::dateWithTimeIntervalSinceNow(seconds);
    NSRunLoop::currentRunLoop().runUntilDate(&until);
}

/// `kind|up to which percent|path`
fn publish(what: &str) {
    let mut parts = what.splitn(3, '|');
    let mut next = || parts.next().expect("three parts");
    let (kind, upto, path) = (next(), next(), next());
    // SAFETY: immutable constants exported by Foundation.
    let (file, kind): (_, &NSProgressFileOperationKind) = unsafe {
        let download = NSProgressFileOperationKindDownloading;
        let copy = NSProgressFileOperationKindCopying;
        (
            NSProgressKindFile,
            if kind == "copy" { copy } else { download },
        )
    };
    let progress = NSProgress::progressWithTotalUnitCount(100);
    progress.setKind(Some(file));
    progress.setFileOperationKind(Some(kind));
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    progress.setFileURL(Some(&url));
    progress.publish();
    let upto: i64 = upto.parse().expect("a number");
    for percent in (0..=upto).step_by(20) {
        progress.setCompletedUnitCount(percent);
        spin(0.1);
    }
    progress.unpublish();
    spin(0.2);
}

/// In a folder of its own. Nothing is downloaded, and the person's folder is not looked at.
fn downloads_of_other_apps_are_heard() {
    let folder = std::env::temp_dir().join(format!("tip-downloads-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temporary folder");
    let folder = folder.canonicalize().expect("the folder exists");
    let (send, notices) = mpsc::channel();
    let send = std::sync::Mutex::new(send);
    let listening = watch::downloads::watch_in(
        folder.clone(),
        Box::new(move |notice| {
            let _ = send.lock().expect("nobody panicked").send(notice);
        }),
    );
    spin(0.2);
    let run = |kind: &str, upto: u32, file: &Path| {
        let me = std::env::current_exe().expect("this test");
        let what = format!("{kind}|{upto}|{}", file.display());
        let mut child = Command::new(me).env(PUBLISH, what).spawn().expect("a copy");
        let limit = Instant::now() + Duration::from_secs(20);
        while child.try_wait().expect("a child").is_none() && Instant::now() < limit {
            spin(0.02);
        }
        let _ = child.kill();
        let _ = child.wait();
        spin(0.3);
        notices.try_iter().collect::<Vec<Notice>>()
    };

    let all = run("download", 100, &folder.join("Xcode.dmg.crdownload"));
    let shares: Vec<f32> = all
        .iter()
        .filter_map(|n| match n {
            Notice::Download {
                share: Some(s),
                state: Loading::Running,
                name,
                ..
            } => {
                assert_eq!(name, "Xcode.dmg");
                Some(*s)
            }
            _ => None,
        })
        .collect();
    assert!(
        shares.len() >= 3 && shares.is_sorted(),
        "it says how far it is: {all:?}"
    );
    assert!(
        matches!(
            all.last(),
            Some(Notice::Download {
                state: Loading::Finished,
                ..
            })
        ),
        "{all:?}"
    );
    let ends = |all: &[Notice]| {
        let running = |n: &&Notice| {
            !matches!(
                n,
                Notice::Download {
                    state: Loading::Running,
                    ..
                }
            )
        };
        all.iter().filter(running).count()
    };
    assert_eq!(ends(&all), 1, "the end comes once");

    let cancelled = run("download", 40, &folder.join("film.mkv.part"));
    assert!(
        matches!(cancelled.last(), Some(Notice::Download { state: Loading::Ended, share: Some(s), name, .. })
            if (0.39..0.41).contains(s) && name == "film.mkv"),
        "{cancelled:?}"
    );
    assert_eq!(run("copy", 100, &folder.join("photo.jpg")), []);

    drop(listening);
    spin(0.2);
    assert_eq!(run("download", 100, &folder.join("later.zip")), []);
    let _ = std::fs::remove_dir_all(&folder);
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
/// AppKit takes back a flip that is set on the layer of a view. For a while everything was drawn upside down on real
/// displays: a click 200 points below the top was shown 200 points above the bottom, and every picture here was right.
fn a_view_shows_the_target_where_it_is(main: MainThreadMarker) {
    const H: f64 = 982.0;
    let scene = pointer::Scene::new(1512.0, H, 2.0, None);
    let view = scene.view(main);
    let shown = view.layer().expect("the view has our layer");
    assert!(!shown.isGeometryFlipped() && !view.isFlipped());
    // SAFETY: nobody else changes the layers.
    let drawn = unsafe { shown.sublayers() }.expect("everything is drawn in one layer");
    let top = drawn.objectAtIndex(0);
    for (x, y) in [(300.0, 200.0), (0.0, 0.0), (1512.0, H)] {
        let at = top.convertPoint_toLayer(CGPoint::new(x, y), Some(&shown));
        assert_eq!((at.x, at.y), (x, H - y), "views count from the bottom");
    }
}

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

    save(picture, &pixels, W, H);
}

/// To be looked at by a person, if somebody asked for it.
fn save(picture: &str, pixels: &[u8], width: usize, height: usize) {
    let Some(folder) = std::env::var_os("POINTER_PICTURES") else {
        return;
    };
    let path = Path::new(&folder).join(picture);
    let file = std::fs::File::create(path).expect("writable path");
    let mut encoder = png::Encoder::new(file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(pixels))
        .expect("valid image");
}

/// The typeface of the pages, or nothing where their packages are not installed.
fn words() -> marks::Words {
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ui/node_modules/@fontsource-variable/atkinson-hyperlegible-next/files/atkinson-hyperlegible-next-latin-wght-normal.woff2"
    );
    marks::Words::new(&std::fs::read(font).unwrap_or_default(), 1.0)
}

fn placed(id: u32, shape: Shape, at: Rect, note: &str, number: Option<u32>) -> marks::Placed {
    marks::Placed {
        mark: Mark {
            id,
            at: Anchor::Element(Ref(id)),
            shape,
            note: note.into(),
            number,
            is_step: false,
        },
        sight: Sight::At(at),
        to: None,
        view: at,
        is_ticked: false,
        is_still: true,
    }
}

/// The picture is made without the graphics chip, so it shows the end of every movement and not the way there.
fn marks_are_drawn_around_things(_: MainThreadMarker) {
    const W: usize = 900;
    const H: usize = 560;
    let at = |x, y, w, h| Rect { x, y, w, h };
    let (save_button, row, total) = (
        at(120.0, 120.0, 84.0, 28.0),
        at(500.0, 100.0, 220.0, 26.0),
        at(130.0, 260.0, 90.0, 18.0),
    );
    let (icon, file, folder) = (
        at(560.0, 230.0, 22.0, 22.0),
        at(120.0, 420.0, 70.0, 60.0),
        at(420.0, 430.0, 80.0, 64.0),
    );
    let mut way = placed(6, Shape::Circle, file, "Drag it into the folder", Some(5));
    way.mark.at = Anchor::Way(Ref(6), Ref(7));
    way.to = Some(folder);
    let mut done = placed(
        7,
        Shape::Circle,
        at(700.0, 330.0, 90.0, 28.0),
        "Done already",
        Some(4),
    );
    done.is_ticked = true;
    let mut further = placed(8, Shape::Circle, row, "", None);
    further.sight = Sight::Beyond(Direction::Down);
    further.view = at(600.0, 380.0, 280.0, 170.0);
    let all = [
        placed(1, Shape::Circle, save_button, "Keeps it for later", Some(1)),
        placed(2, Shape::Number, row, "Old mail is here", Some(2)),
        placed(3, Shape::Underline, total, "The amount to check", None),
        placed(4, Shape::Arrow, icon, "This one makes a copy", Some(3)),
        way,
        further,
    ];

    let mut scene = pointer::Scene::new(W as f64, H as f64, 1.0, None);
    let words = words();
    let around = marks::scene::Around {
        words: &words,
        scale: 1.0,
        screen: at(0.0, 0.0, W as f64, H as f64),
        avoid: &[],
        reduce_motion: false,
    };
    scene.show_marks(&all, &around, false);
    let pixels = render(&scene, W, H);
    save("marks.png", &pixels, W, H);

    let is_ink = |x: f64, y: f64| {
        let i = (y as usize * W + x as usize) * 4;
        let [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
        r > 200 && g < 170 && b < 140 && r > g + 60
    };
    let ink_in = |r: Rect| {
        (r.x as usize..(r.x + r.w) as usize)
            .flat_map(|x| (r.y as usize..(r.y + r.h) as usize).map(move |y| (x as f64, y as f64)))
            .filter(|(x, y)| is_ink(*x, *y))
            .count()
    };
    for thing in [save_button, row] {
        // The things themselves stay readable, and there is ink on all four sides.
        let inner = marks::ink::grown(thing, -5.0);
        assert_eq!(ink_in(inner), 0, "{thing:?}");
        let c = thing.center();
        for side in [
            at(c.x - 10.0, thing.y - 14.0, 20.0, 14.0),
            at(c.x - 10.0, thing.y + thing.h, 20.0, 14.0),
            at(thing.x - 20.0, c.y - 5.0, 20.0, 10.0),
            at(thing.x + thing.w, c.y - 5.0, 20.0, 10.0),
        ] {
            assert!(ink_in(side) > 10, "{thing:?} {side:?}");
        }
    }
    assert_eq!(ink_in(total), 0, "the words above the line stay free");
    assert!(ink_in(at(total.x, total.y + total.h, total.w, 9.0)) > 100);
    assert!(ink_in(marks::ink::grown(icon, 12.0)) > 20 && ink_in(icon) < 40);
    assert!(
        ink_in(at(230.0, 430.0, 150.0, 60.0)) > 100,
        "from the file to the folder"
    );
    assert!(
        ink_in(at(700.0, 500.0, 80.0, 50.0)) > 50,
        "an arrow to what lies below"
    );

    let mut scene = pointer::Scene::new(W as f64, H as f64, 1.0, None);
    let mut before = done.clone();
    before.is_ticked = false;
    scene.show_marks(&[before], &around, false);
    scene.show_marks(&[done], &around, false);
    assert!(
        render(&scene, W, H).iter().all(|p| *p == 255),
        "a step that is done is gone in the end"
    );

    scene.show_marks(&[], &around, false);
    assert!(render(&scene, W, H).iter().all(|p| *p == 255));
}

/// The mitt gets one order for a drag, and has to end where that ends.
fn the_mitt_arrives_with_what_it_carries(_: MainThreadMarker) {
    const W: usize = 700;
    const H: usize = 300;
    let scene = pointer::Scene::new(W as f64, H as f64, 1.0, None);
    let (from, to) = (Point { x: 60.0, y: 60.0 }, Point { x: 560.0, y: 200.0 });
    let time = control::carry_time((to.x - from.x).hypot(to.y - from.y));
    assert!(time > Duration::from_millis(220) && time <= Duration::from_millis(600));
    for reduce_motion in [false, true] {
        scene.aim(
            None,
            from,
            None,
            "Drag “Q3 report.pdf” to “Invoices”",
            reduce_motion,
        );
        scene.carry(from, to, Duration::from_millis(170), time, reduce_motion);
        let pixels = render(&scene, W, H);
        let is_accent = |p: Point| {
            let i = ((p.y + 6.0) as usize * W + (p.x + 6.0) as usize) * 4;
            pixels[i] > 180 && pixels[i + 1] < 160 && pixels[i + 2] < 130
        };
        assert!(is_accent(to) && !is_accent(from));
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
    scene.root.renderInContext(&context);
    drop(context);
    rgba
}
