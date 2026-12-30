//! Measures how the hollow moves, for developers: `TIPPAMITT_MOTION=20 TIPPAMITT_DEMO=1` opens it that many times in
//! the real panel, plays every state and every kind of interruption, and prints what a person would have seen as JSON.
//! Two things are recorded: where the window server has the panel, and what the page has laid out and drawn in each
//! frame. No screen is captured. It ends with 1 if anything but dropped frames was wrong.
//!
//! `TIPPAMITT_MOTION_PIXELS=1` also reads Tip's own canvas back. That costs time, so the dropped frames of such a run do
//! not count. `TIPPAMITT_MOTION_WARM` is the time before the first opening in milliseconds, and `TIPPAMITT_MOTION_RAW`
//! names a part of the run whose frames are printed one by one. Not part of release builds.

use super::{LABEL, give_keyboard_back, notch, panel, take_keyboard};
use crate::shell::Shell;
use contract::ui::{Approval, Phase, Risk, UiEvent};
use objc2::rc::Retained;
use objc2_app_kit::NSWindow;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDictionary, NSNumber, NSObject, NSPoint, NSString,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

const WATCH: &str = include_str!("motion.js");
/// One frame at 120 Hz, in milliseconds.
const FRAME: f64 = 1000.0 / 120.0;

/// One frame of the page. Lengths are points, from the middle of the page and from its top.
#[derive(Clone, Debug, Default, Deserialize)]
struct Frame {
    t: f64,
    view: String,
    page: [f64; 2],
    hollow: [f64; 2],
    /// The middle of what is drawn of Tip, or without pixels the middle and the lower edge of his box.
    tip: [f64; 2],
    /// How much of the box is neither cut off nor above the screen.
    share: f64,
    opacity: f64,
    live: bool,
    picture: bool,
    /// How much of the canvas has ink on it.
    drawn: Option<f64>,
    words: f64,
    wide: [f64; 2],
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Event {
    t: f64,
    what: String,
}

#[derive(Default, Deserialize)]
struct Page {
    frames: Vec<Frame>,
    events: Vec<Event>,
}

/// Where the window server has the panel since a moment. `None` while it is not on screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Seen {
    t: f64,
    at: Option<[f64; 4]>,
}

/// What went wrong, counted, with the worst case for each.
#[derive(Debug, Default, PartialEq, Serialize)]
struct Faults {
    /// The page is laid out for another size than the panel has, or is not in the middle of it.
    misplaced: u32,
    /// Something moved in one frame, much further than in the frames before and after it.
    jumps: Vec<String>,
    /// Tip or the words came or went within one frame.
    pops: Vec<String>,
    /// A still picture gave way to the live Tip while he could be seen, or the other way round.
    swaps: u32,
    /// Tip should be there and nothing is drawn.
    blanks: u32,
    /// Words outside the black.
    spills: u32,
    /// The panel left the screen, or changed its frame, while the hollow was open.
    panel_moved: u32,
    /// Frames of 120 Hz that never came, and the longest gap in milliseconds.
    dropped: u32,
    longest_gap: f64,
    frames: u32,
}

impl Faults {
    /// Nothing that a person could see. Dropped frames are only counted: they also depend on what else the Mac does.
    /// Without frames nothing is known, for example while the screen is locked.
    fn is_clean(&self) -> bool {
        let counted = [
            self.misplaced,
            self.swaps,
            self.blanks,
            self.spills,
            self.panel_moved,
        ];
        self.frames > 0
            && counted.iter().all(|n| *n == 0)
            && self.jumps.is_empty()
            && self.pops.is_empty()
    }

    fn add(&mut self, other: Faults) {
        self.misplaced += other.misplaced;
        self.jumps.extend(other.jumps);
        self.pops.extend(other.pops);
        self.swaps += other.swaps;
        self.blanks += other.blanks;
        self.spills += other.spills;
        self.panel_moved += other.panel_moved;
        self.dropped += other.dropped;
        self.longest_gap = self.longest_gap.max(other.longest_gap);
        self.frames += other.frames;
    }
}

/// Milliseconds after the event that opens the hollow.
#[derive(Debug, Default, Serialize)]
struct Opening {
    on_screen: f64,
    first_frame: f64,
    moves: f64,
    /// A tenth of Tip can be seen.
    tip: f64,
    /// Everything is within half a point of where it stays.
    settled: f64,
}

/// How many refreshes lie between two frames. Their times are rounded to a millisecond and taken when the page gets to
/// them, so a single one can seem to last 13 ms.
fn turns(gap: f64) -> f64 {
    if gap < 1.65 * FRAME {
        1.0
    } else {
        (gap / FRAME).round()
    }
}

/// A step that is not part of the movement around it. `before` and `after` are the steps of the neighbours.
fn is_jump(before: f64, step: f64, after: f64) -> bool {
    step.abs() - before.abs().max(after.abs()) > 6.0
}

/// Whether anything of the hollow can be told from the notch.
fn is_open(frame: &Frame, closed: [f64; 2]) -> bool {
    frame.hollow[0] > closed[0] + 2.0 || frame.hollow[1] > closed[1] + 2.0
}

fn judge(frames: &[Frame], panel: &[Seen], closed: [f64; 2]) -> Faults {
    let mut found = Faults {
        frames: frames.len() as u32,
        ..Faults::default()
    };
    let at = |t: f64| panel.iter().rev().find(|s| s.t <= t).and_then(|s| s.at);
    let seen = |f: &Frame| {
        if f.view == "hidden" && !is_open(f, closed) {
            0.0
        } else {
            f.share * f.opacity
        }
    };
    let (mut middle, mut home) = (None, None);
    for f in frames.iter().filter(|f| is_open(f, closed)) {
        // The frame is on screen one or two refreshes later. A panel that agrees with neither moment was wrong.
        let near = [at(f.t), at(f.t + FRAME), at(f.t + 2.0 * FRAME)];
        let fits = near.iter().flatten().any(|p| {
            let centre = p[0] + p[2] / 2.0;
            (p[2] - f.page[0]).abs() < 1.5
                && (p[3] - f.page[1]).abs() < 1.5
                && (centre - *middle.get_or_insert(centre)).abs() < 1.5
        });
        found.misplaced += u32::from(!fits);
        found.spills += u32::from(
            f.words > 0.15 && (f.wide[0] > f.hollow[0] + 24.0 || f.wide[1] > f.hollow[1] + 1.0),
        );
        if seen(f) > 0.05 {
            found.blanks += u32::from(!f.picture || f.drawn.is_some_and(|ink| ink < 0.02));
        }
        let now = at(f.t);
        if home.is_some() && home != Some(now) {
            found.panel_moved += 1;
        }
        home = Some(now);
    }
    for pair in frames.windows(2) {
        let [a, b] = pair else { continue };
        let gap = b.t - a.t;
        if !(is_open(a, closed) || is_open(b, closed)) || gap > 400.0 {
            continue;
        }
        found.longest_gap = found.longest_gap.max(gap);
        found.dropped += turns(gap) as u32 - 1;
        found.swaps += u32::from(a.live != b.live && seen(a).max(seen(b)) > 0.05);
        // Per frame of 120 Hz, so that a dropped frame is not also a jump.
        let turns = turns(gap);
        for (what, from, to) in [("Tip", seen(a), seen(b)), ("words", a.words, b.words)] {
            let step = (to - from) / turns;
            if step.abs() > 0.4 && a.view == b.view {
                found
                    .pops
                    .push(format!("{what} {from:.2} to {to:.2} in {}", b.view));
            }
        }
    }
    for four in frames.windows(4) {
        let [a, b, c, d] = four else { continue };
        if d.t - a.t > 8.0 * FRAME || !(is_open(b, closed) && is_open(c, closed)) {
            continue;
        }
        let mut look = |what: &str, value: &dyn Fn(&Frame) -> f64| {
            let step = |x: &Frame, y: &Frame| (value(y) - value(x)) / turns(y.t - x.t);
            if is_jump(step(a, b), step(b, c), step(c, d)) {
                let by = value(c) - value(b);
                found.jumps.push(format!("{what} {by:+.0} in {}", c.view));
            }
        };
        look("hollow width", &|f| f.hollow[0]);
        look("hollow height", &|f| f.hollow[1]);
        if seen(b) > 0.05 && seen(c) > 0.05 {
            look("Tip across", &|f| f.tip[0]);
            look("Tip down", &|f| f.tip[1]);
        }
    }
    found
}

fn time(frames: &[Frame], panel: &[Seen], closed: [f64; 2], asked: f64) -> Opening {
    let after = |found: Option<f64>| found.map_or(-1.0, |t| (t - asked).round());
    let last = frames.last();
    let away = |f: &&Frame| {
        last.is_some_and(|l| {
            let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.75;
            far(f.hollow, l.hollow)
                || far(f.tip, l.tip)
                || (f.share * f.opacity - l.share * l.opacity).abs() > 0.02
        })
    };
    Opening {
        on_screen: after(
            panel
                .iter()
                .find(|s| s.at.is_some() && s.t >= asked - 2.0)
                .map(|s| s.t),
        ),
        first_frame: after(frames.first().map(|f| f.t)),
        moves: after(frames.iter().find(|f| is_open(f, closed)).map(|f| f.t)),
        tip: after(
            frames
                .iter()
                .find(|f| is_open(f, closed) && f.share * f.opacity > 0.1)
                .map(|f| f.t),
        ),
        settled: after(frames.iter().rev().find(away).map(|f| f.t + FRAME)),
    }
}

// The run itself.

fn now() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(
        options: u32,
        window: u32,
    ) -> *mut NSArray<NSDictionary<NSString, NSObject>>;
}

/// Asks the window server about our own panel. This needs no permission: only names and pictures of windows do.
fn ask_window_server(window: u32) -> Option<[f64; 4]> {
    const THIS_ONE: u32 = 1 << 3;
    // SAFETY: the function returns an array of dictionaries that we own, or null.
    let list = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(THIS_ONE, window)) }?;
    let info = list.firstObject()?;
    info.objectForKey(&NSString::from_str("kCGWindowIsOnscreen"))?;
    let bounds = info
        .objectForKey(&NSString::from_str("kCGWindowBounds"))?
        .downcast::<NSDictionary>()
        .ok()?;
    let part = |name: &str| {
        let key = NSString::from_str(name);
        let value = bounds.objectForKey(&key)?.downcast::<NSNumber>().ok()?;
        Some(value.as_f64())
    };
    Some([part("X")?, part("Y")?, part("Width")?, part("Height")?])
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&AppHandle) -> T + Send + 'static,
) -> T {
    let (sender, answer) = mpsc::channel();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = sender.send(work(&handle));
    });
    answer.recv().expect("the app runs")
}

/// Whether macOS would give a click to the panel, with the mouse in the hollow, right below it, and in it again. Nothing
/// is clicked, and the real mouse stays where it is.
fn mouse(app: &AppHandle) -> Vec<Option<bool>> {
    let spot = |app: &AppHandle, below: bool| {
        let (panel, hollow) = (panel(app)?, super::state(app).hollow?);
        let frame = panel.as_panel().frame();
        let down = if below {
            hollow.1 + 60.0
        } else {
            hollow.1 - 20.0
        };
        Some(NSPoint::new(
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height - down,
        ))
    };
    let look = |below: bool| {
        on_main(app, move |app| {
            if let Some(at) = spot(app, below) {
                super::let_mouse_in(app, at);
            }
        });
        // The window server hears of it a moment later, and soon after that the panel looks at the real mouse again.
        thread::sleep(Duration::from_millis(12));
        on_main(app, move |app| {
            let (at, panel) = (spot(app, below)?, panel(app)?);
            let main = MainThreadMarker::new()?;
            let hit = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, main);
            (panel.as_panel().ignoresMouseEvents() == below)
                .then(|| hit == panel.as_panel().windowNumber())
        })
    };
    let patient = |below| (0..10).find_map(|_| look(below));
    [false, true, false].map(patient).to_vec()
}

struct Run {
    app: AppHandle,
    shell: Arc<Shell>,
    panel: Arc<Mutex<Vec<Seen>>>,
    epoch: u64,
}

impl Run {
    fn page<T: DeserializeOwned>(&self, script: &str) -> Option<T> {
        let (sender, answer) = mpsc::channel();
        let page = self.app.get_webview_window(LABEL)?;
        page.eval_with_callback(script, move |text| drop(sender.send(text)))
            .ok()?;
        let text = answer.recv_timeout(Duration::from_secs(5)).ok()?;
        serde_json::from_str(&text)
            .inspect_err(|e| eprintln!("the page said {text:.200}: {e}"))
            .ok()
    }

    fn enter(&mut self, phase: Phase) {
        self.epoch += u64::from(phase == Phase::Listening);
        self.say(UiEvent::Phase {
            phase,
            epoch: self.epoch,
        });
    }

    fn say(&self, event: UiEvent) {
        self.shell.hub.event(event);
    }

    fn take(&self) -> (Page, Vec<Seen>) {
        let page = self
            .page("({ frames: window.motion.frames.splice(0), events: window.motion.events.splice(0) })")
            .unwrap_or_default();
        let mut panel = self.panel.lock().expect("no panics here");
        let seen = panel.clone();
        // Where the panel is now also starts the next part.
        panel.drain(..seen.len().saturating_sub(1));
        (page, seen)
    }

    /// Everything Tip can be asked to do, one after the other.
    fn play(&mut self, phase: Phase) {
        self.enter(phase);
        match phase {
            Phase::Listening => self.say(UiEvent::Transcript {
                committed: "Move the design review".into(),
                tentative: " to Friday".into(),
                done: false,
            }),
            Phase::Driving => self.say(UiEvent::Step {
                index: 0,
                label: "Opening Calendar".into(),
                ok: None,
            }),
            Phase::Asking => self.say(UiEvent::ApprovalNeeded {
                approval: Approval {
                    id: format!("motion-{}", self.epoch),
                    risk: Risk::External,
                    app: "Mail".into(),
                    verb: "Send".into(),
                    target: "Reply to Sam".into(),
                    details: vec![
                        ("To".into(), "sam@acme.test".into()),
                        (
                            "Text".into(),
                            "Friday works for me. See you at three.".into(),
                        ),
                    ],
                    reason: "This leaves your Mac.".into(),
                    from_screen: None,
                },
            }),
            Phase::Done => self.say(UiEvent::Finished {
                summary: "The design review is on Friday".into(),
                verified: true,
                seconds: 9.0,
                steps: 4,
            }),
            Phase::Stuck => self.say(UiEvent::Problem {
                title: "I could not find the design review".into(),
                fix: "Tell me the day, and I’ll look again.".into(),
                permission: None,
            }),
            _ => {}
        }
    }
}

/// What the check plays after the plain openings: the state, and how long it lasts in milliseconds.
const TOUR: &[(Phase, u64)] = &[
    (Phase::Listening, 700),
    (Phase::Thinking, 600),
    (Phase::Driving, 600),
    (Phase::Asking, 900),
    (Phase::Driving, 600),
    (Phase::Yielded, 600),
    (Phase::Driving, 600),
    (Phase::Done, 900),
    (Phase::Resting, 900),
];
const INTERRUPTED: &[(Phase, u64)] = &[
    (Phase::Listening, 60),
    (Phase::Resting, 60),
    (Phase::Listening, 120),
    (Phase::Thinking, 40),
    (Phase::Driving, 90),
    (Phase::Thinking, 70),
    (Phase::Driving, 180),
    (Phase::Asking, 120),
    (Phase::Driving, 60),
    (Phase::Stuck, 90),
    (Phase::Resting, 200),
    (Phase::Listening, 90),
    (Phase::Resting, 900),
];

const ASKED: &str = "TIPPAMITT_MOTION";

pub fn is_measured() -> bool {
    std::env::var_os(ASKED).is_some()
}

pub fn start_if_asked(app: &AppHandle) {
    let Some(openings) = std::env::var(ASKED)
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
    else {
        return;
    };
    let app = app.clone();
    thread::spawn(move || {
        // Until the shell is there.
        thread::sleep(Duration::from_millis(100));
        if !app.state::<Arc<Shell>>().backend.is_demo() {
            return;
        }
        let report = run(&app, openings);
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("plain data")
        );
        app.exit(i32::from(report["clean"] != true));
    });
}

fn setting(name: &str, otherwise: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(otherwise)
}

fn run(app: &AppHandle, openings: u32) -> serde_json::Value {
    let pause = |ms| thread::sleep(Duration::from_millis(ms));
    let (window, notch) = on_main(app, |app| {
        let number = panel(app).map_or(0, |p| p.as_panel().windowNumber());
        (number as u32, notch(app))
    });
    let closed = notch.map_or([150.0, 0.0], |n| [n.width, n.height]);

    let (watching, panel) = (Arc::new(AtomicBool::new(true)), Arc::default());
    let watcher = thread::spawn({
        let (watching, panel): (_, Arc<Mutex<Vec<Seen>>>) = (watching.clone(), Arc::clone(&panel));
        move || {
            while watching.load(Ordering::Relaxed) {
                let seen = Seen {
                    t: now(),
                    at: ask_window_server(window),
                };
                let mut all = panel.lock().expect("no panics here");
                if all.last().is_none_or(|l| l.at != seen.at) {
                    all.push(seen);
                }
                drop(all);
                thread::sleep(Duration::from_micros(700));
            }
        }
    });

    let mut run = Run {
        app: app.clone(),
        shell: app.state::<Arc<Shell>>().inner().clone(),
        panel,
        epoch: 100,
    };
    // The page has to exist before it can be watched.
    while run.page::<bool>("!!document.querySelector('.seat')") != Some(true) {
        pause(10);
    }
    let pixels = std::env::var_os("TIPPAMITT_MOTION_PIXELS").is_some();
    run.page::<f64>(&WATCH.replace("__PIXELS__", if pixels { "true" } else { "false" }));
    pause(setting("TIPPAMITT_MOTION_WARM", 1_500));

    let mut times = Vec::new();
    let mut faults = BTreeMap::<&str, Faults>::new();
    let mut events = Vec::new();
    let mut raw = Vec::new();
    let mut close = |run: &Run, part: &'static str, asked: Option<f64>| {
        let (page, seen) = run.take();
        if let Some(asked) = asked {
            let open: Vec<_> = page
                .frames
                .iter()
                .filter(|f| f.view != "hidden" || f.t < asked + 60.0)
                .cloned()
                .collect();
            times.push(time(&open, &seen, closed, asked));
        }
        faults
            .entry(part)
            .or_default()
            .add(judge(&page.frames, &seen, closed));
        events.push((part, page.events, seen));
        if std::env::var("TIPPAMITT_MOTION_RAW").as_deref() == Ok(part) && raw.is_empty() {
            raw = page
                .frames
                .iter()
                .map(|f| {
                    format!(
                        "{:.0} {} hollow {:.1}x{:.1} tip {:.1},{:.1} share {:.2} opacity {:.2} live {} words {:.2} wide {:.0}x{:.0} page {:.0}x{:.0}",
                        f.t - page.frames[0].t, f.view, f.hollow[0], f.hollow[1], f.tip[0], f.tip[1], f.share, f.opacity, f.live, f.words, f.wide[0], f.wide[1], f.page[0], f.page[1]
                    )
                })
                .collect();
        }
    };
    for n in 0..openings {
        let asked = now();
        run.play(Phase::Listening);
        pause(750);
        run.play(Phase::Resting);
        // Every other time the panel has left the screen before it opens again.
        pause(if n % 2 == 0 { 1_450 } else { 600 });
        close(&run, if n == 0 { "first" } else { "openings" }, Some(asked));
    }
    for (part, script, times) in [("tour", TOUR, 2), ("interrupted", INTERRUPTED, 3)] {
        for _ in 0..times {
            for &(phase, ms) in script {
                run.play(phase);
                pause(ms);
            }
        }
        close(&run, part, None);
    }
    // Tip starts to work while the panel has the keyboard. It is taken for a tenth of a second and no more.
    run.play(Phase::Listening);
    pause(600);
    let mut keyboard = Vec::new();
    for _ in 0..3 {
        on_main(app, take_keyboard);
        pause(20);
        let had = on_main(app, super::has_keyboard);
        on_main(app, give_keyboard_back);
        pause(150);
        keyboard.push([had, on_main(app, super::has_keyboard)]);
    }
    let mouse = mouse(app);
    let level = |app: &AppHandle| super::panel(app).map(|p| p.as_panel().level());
    let listening = on_main(app, level);
    run.play(Phase::Driving);
    pause(500);
    let levels = [listening, on_main(app, level)];
    run.play(Phase::Resting);
    pause(900);
    close(&run, "keyboard", None);
    watching.store(false, Ordering::Relaxed);
    let _ = watcher.join();

    let events: Vec<_> = events
        .into_iter()
        .enumerate()
        .filter(|(n, (part, ..))| *n < 3 || *part == "keyboard")
        .map(|(_, (part, page, panel))| {
            let start = panel.first().map_or(0.0, |s| s.t);
            let lines: Vec<_> = page
                .iter()
                .map(|e| format!("{:.0} {}", e.t - start, e.what))
                .chain(
                    panel
                        .iter()
                        .map(|s| format!("{:.0} panel {:?}", s.t - start, s.at)),
                )
                .collect();
            serde_json::json!({ "part": part, "happened": lines })
        })
        .collect();
    let clean = faults.values().all(Faults::is_clean)
        && keyboard.iter().all(|k| *k == [true, false])
        && mouse == [Some(true), Some(false), Some(true)];
    serde_json::json!({
        "clean": clean, "closed": closed, "openings": times, "faults": faults, "events": events,
        "keyboard_taken_and_left": keyboard, "takes_clicks_in_below_in": mouse, "level_listening_and_driving": levels, "raw": raw,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSED: [f64; 2] = [185.0, 32.0];

    /// A hollow that opens smoothly in a panel that stays where it is.
    fn smooth() -> Vec<Frame> {
        (0..60)
            .map(|n| {
                let along = 1.0 - (-0.15 * n as f64).exp() * (1.0 + 0.15 * n as f64);
                Frame {
                    t: 1_000.0 + n as f64 * FRAME,
                    view: "listening".into(),
                    page: [900.0, 900.0],
                    hollow: [185.0 + 335.0 * along, 32.0 + 122.0 * along],
                    tip: [-90.0 - 100.0 * along, 32.0 + 122.0 * along],
                    share: along,
                    opacity: 1.0,
                    live: true,
                    picture: true,
                    drawn: Some(0.3),
                    words: (n as f64 / 10.0 - 4.0).clamp(0.0, 1.0),
                    wide: [520.0, 100.0],
                }
            })
            .collect()
    }

    fn still_panel() -> Vec<Seen> {
        vec![Seen {
            t: 0.0,
            at: Some([306.0, 0.0, 900.0, 900.0]),
        }]
    }

    #[test]
    fn a_smooth_opening_has_no_faults() {
        let found = judge(&smooth(), &still_panel(), CLOSED);
        let clean = Faults {
            frames: 60,
            longest_gap: found.longest_gap,
            ..Faults::default()
        };
        assert_eq!(found, clean);
        assert!(found.is_clean() && !judge(&[], &still_panel(), CLOSED).is_clean());
        let times = time(&smooth(), &still_panel(), CLOSED, 990.0);
        assert!(times.moves > 0.0 && times.moves < times.tip && times.tip < times.settled);
    }

    #[test]
    fn every_kind_of_glitch_is_found() {
        let look = |change: &dyn Fn(&mut Vec<Frame>, &mut Vec<Seen>)| {
            let (mut frames, mut panel) = (smooth(), still_panel());
            change(&mut frames, &mut panel);
            judge(&frames, &panel, CLOSED)
        };
        let jump = look(&|f, _| f[30..].iter_mut().for_each(|f| f.tip[1] += 40.0));
        assert_eq!(jump.jumps, ["Tip down +41 in listening"]);
        let pop = look(&|f, _| f[..30].iter_mut().for_each(|f| f.opacity = 0.0));
        assert_eq!(pop.pops.len(), 1);
        assert_eq!(
            look(&|f, _| f[30..].iter_mut().for_each(|f| f.live = false)).swaps,
            1
        );
        assert_eq!(look(&|f, _| f[40].drawn = Some(0.0)).blanks, 1);
        assert_eq!(look(&|f, _| f[40].picture = false).blanks, 1);
        assert_eq!(look(&|f, _| drop(f.drain(30..33))).dropped, 3);
        assert_eq!(look(&|f, _| f[45].wide = [520.0, 300.0]).spills, 1);
        // Half as wide for 40 ms: the page is drawn for a size that the panel does not have.
        let resized = look(&|f, p| {
            p.push(Seen {
                t: f[30].t,
                at: Some([600.0, 0.0, 312.0, 900.0]),
            });
            p.push(Seen {
                t: f[35].t,
                at: Some([306.0, 0.0, 900.0, 900.0]),
            });
        });
        assert!(
            resized.misplaced >= 2 && resized.panel_moved == 2,
            "{resized:?}"
        );
        let gone = look(&|f, p| {
            p.push(Seen {
                t: f[30].t,
                at: None,
            });
            p.push(Seen {
                t: f[31].t,
                at: Some([306.0, 0.0, 900.0, 900.0]),
            });
        });
        assert_eq!(gone.panel_moved, 2);
    }
}
