//! What this side makes of news that the harness, the clock and the board bring. The Mac, the voice and the engine are
//! pretended. The harness is real and has nothing to do.

use super::*;
use crate::sounds::Ear;
use crate::types::HistoryItem;
use contract::{
    AppInfo, ControlError, Element, Entry, Frame, Mark, Ref, Sight, Snapshot, Target, WindowInfo,
    WindowRef,
    keep::{self, End, Note, Piece},
    marks::{Anchor, Shape},
};
use engine::hardware::{GIB, HardwareError};
use policy::Permit;
use std::sync::{atomic::AtomicU32, mpsc::Receiver};

fn nothing<T>() -> Result<T, ControlError> {
    Err(ControlError::Failed {
        message: "not in this test".into(),
    })
}

/// A Mac that nobody has touched for a long time, unless a test says otherwise.
struct Desktop {
    hands: Mutex<Entry>,
    film: AtomicBool,
}

fn still() -> Entry {
    Entry {
        since_key: Duration::from_secs(600),
        since_touch: Duration::from_secs(600),
        ..Entry::default()
    }
}

impl Perceive for Desktop {
    fn frontmost(&self) -> Result<AppInfo, ControlError> {
        nothing()
    }
    fn windows(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        Ok(vec![])
    }
    fn installed_apps(&self) -> Result<Vec<AppInfo>, ControlError> {
        Ok(vec![])
    }
    fn snapshot(&self, _: Duration) -> Result<Snapshot, ControlError> {
        nothing()
    }
    fn find(&self, _: &str) -> Result<Vec<Element>, ControlError> {
        nothing()
    }
    fn resolve(&self, _: Ref) -> Result<Target, ControlError> {
        nothing()
    }
    fn capture(&self, _: WindowRef) -> Result<Frame, ControlError> {
        nothing()
    }
    fn adopt_point(&self, _: &Frame, _: contract::Point, _: &str) -> Result<Target, ControlError> {
        nothing()
    }
    fn app_for_url(&self, _: &str) -> Result<AppInfo, ControlError> {
        nothing()
    }
    fn entry(&self) -> Entry {
        *lock(&self.hands)
    }
}

impl Execute for Desktop {
    fn execute(&self, _: Permit) -> Result<contract::Effect, ControlError> {
        nothing()
    }
    fn release_all(&self) {}
}

impl Mac for Desktop {
    fn permissions(&self) -> Permissions {
        Permissions {
            microphone: PermissionState::Granted,
            screen: PermissionState::Granted,
            control: PermissionState::Granted,
            control_name: String::new(),
            per_app_control: true,
        }
    }
    fn request(&self, _: PermissionKind) -> Result<(), Fault> {
        Ok(())
    }
    fn allow_app(&self, _: &str) {}
    fn can_control(&self, _: &str) -> bool {
        true
    }
    fn open_settings(&self, _: PermissionKind) -> bool {
        true
    }
    fn icon(&self, _: &str) -> Option<String> {
        None
    }
    fn hardware(&self, _: &Path) -> Result<engine::Hardware, HardwareError> {
        Ok(engine::Hardware {
            chip: "Apple M5".into(),
            generation: Some(5),
            memory_bytes: 32 * GIB,
            gpu_budget_bytes: 24 * GIB,
            macos: (27, 3),
            free_disk_bytes: 500 * GIB,
        })
    }
    fn keeps_display_awake(&self) -> bool {
        self.film.load(Ordering::SeqCst)
    }
    fn plays_aloud(&self) -> bool {
        false
    }
    fn stay_awake(&self) -> Option<Watch> {
        None
    }
    fn stay_up(&self) -> Option<Watch> {
        None
    }
}

struct NoEngine;

impl Engines for NoEngine {
    fn start(
        &self,
        _: Order,
    ) -> contract::BoxFuture<'static, Result<Arc<dyn Running>, engine::EngineError>> {
        Box::pin(async { Err(engine::EngineError::NoneInstalled) })
    }
}

struct Quiet;

impl Sounds for Quiet {
    fn cue(&self, _: Cue) -> Duration {
        Duration::ZERO
    }
    fn fade(&self, _: Cue, _: Duration) {}
    fn attend(&self, _: bool) {}
    fn warm(&self) {}
    fn ear(&self, _: Ear) {}
    fn tip(&self, _: bool) {}
    fn choose(&self, _: bool, _: bool) {}
    fn tour(&self, _: crate::sounds::Tour) {}
    fn own(&self) -> Option<Box<dyn voice::OwnSounds>> {
        None
    }
}

/// Tells of each change while it holds its lock, which is the worst that a board can do.
struct Sheet {
    marks: Mutex<Vec<Mark>>,
    drawn: Drawn,
    calls: AtomicU32,
}

impl Draw for Sheet {
    fn draw(&self, marks: Vec<Mark>) {
        let mut now = lock(&self.marks);
        *now = marks;
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.drawn)(!now.is_empty());
    }
    fn tick(&self, _: u32) {}
    fn sights(&self) -> Vec<(u32, Sight)> {
        vec![]
    }
}

struct Stage {
    agent: Agent,
    live: Arc<Liveness>,
    mac: Arc<Desktop>,
    sheet: Arc<Sheet>,
    events: Receiver<UiEvent>,
    kept: Receiver<HistoryItem>,
    dir: tempfile::TempDir,
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.agent.shutdown(Duration::from_secs(1));
    }
}

impl Stage {
    fn new() -> Self {
        Self::with(&[], still())
    }

    fn with(routines: &[keep::Routine], hands: Entry) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let list = serde_json::json!({ "routines": routines });
        std::fs::write(dir.path().join("routines.json"), list.to_string()).unwrap();
        let mac = Arc::new(Desktop {
            hands: Mutex::new(hands),
            film: AtomicBool::new(false),
        });
        let place = Arc::new(OnceLock::<Arc<Sheet>>::new());
        let sheet = place.clone();
        let live = Arc::new(Liveness::new());
        let agent = Agent::with(Parts {
            live: live.clone(),
            perceive: mac.clone(),
            execute: mac.clone(),
            draw: Box::new(move |drawn| {
                let sheet = Sheet {
                    marks: Mutex::default(),
                    drawn,
                    calls: AtomicU32::new(0),
                };
                place.get_or_init(|| Arc::new(sheet)).clone()
            }),
            carry: Box::new(|_| {}),
            shown: Duration::ZERO,
            mac: mac.clone(),
            voice: Box::new(|_, _| Err(VoiceError::NoMicrophone)),
            hears_only_english: || false,
            network: tokio::sync::watch::channel(Default::default()).1,
            engines: Arc::new(NoEngine),
            catalogue: Catalogue::built_in().unwrap(),
            downloader: Box::new(|models| Downloader::new(models)),
            sounds: Arc::new(Quiet),
            patience: rest::PATIENCE,
            harness: harness::Config::default(),
        });
        let hub = Arc::new(Hub::default());
        let (tell, events) = mpsc::channel();
        hub.on_event("test", 1, Box::new(move |e| tell.send(e.clone()).is_ok()));
        let (keep, kept) = mpsc::channel();
        hub.set_keeper(move |item| {
            let _ = keep.send(item);
        });
        agent.start(hub, Settings::default(), dir.path()).unwrap();
        // The first is what a new page is told, and the second comes from the harness once it is ready.
        for _ in 0..2 {
            let first = events.recv_timeout(Duration::from_secs(5));
            assert!(matches!(
                first,
                Ok(UiEvent::Phase {
                    phase: Phase::Resting,
                    ..
                })
            ));
        }
        let sheet = sheet.get().unwrap().clone();
        Self {
            agent,
            live,
            mac,
            sheet,
            events,
            kept,
            dir,
        }
    }

    fn core(&self) -> &Arc<Core> {
        self.agent.core().unwrap()
    }

    /// As if the harness had said this.
    fn says(&self, events: impl IntoIterator<Item = UiEvent>) {
        let core = self.core();
        let mut desk = lock(&core.desk);
        for event in events {
            for ready in desk.director.take(event, || None) {
                core.publish(&mut desk, ready);
            }
        }
    }

    fn phase(&self) -> Phase {
        lock(&self.core().desk).director.phase()
    }

    /// How long until this is so.
    fn until(&self, what: &str, test: impl Fn(&Self) -> bool) -> Duration {
        let started = Instant::now();
        while !test(self) {
            assert!(started.elapsed() < Duration::from_secs(60), "never: {what}");
            thread::sleep(Duration::from_millis(10));
        }
        started.elapsed()
    }

    fn seen(&self) -> Vec<UiEvent> {
        self.events.try_iter().collect()
    }
}

fn phase(phase: Phase) -> UiEvent {
    UiEvent::Phase { phase, epoch: 1 }
}

/// Longer to read than a wait is shown.
const READ: &str = "Clicked “Join” in Zoom, and the meeting with Priya and Sam has begun";

fn finished() -> UiEvent {
    UiEvent::Finished {
        summary: READ.into(),
        verified: true,
        seconds: 1.0,
        steps: 1,
    }
}

fn waits(ids: &[&str]) -> UiEvent {
    UiEvent::Waits {
        items: ids
            .iter()
            .map(|id| Wait {
                id: id.to_string(),
                words: "I’ll click “Join” when it appears".into(),
            })
            .collect(),
    }
}

fn mark() -> Mark {
    Mark {
        id: 1,
        at: Anchor::Window,
        shape: Shape::Circle,
        note: String::new(),
        number: None,
        is_step: false,
    }
}

/// The engine compiles its programs anew after an update, and quitting in between would throw that away.
#[test]
fn a_request_waits_for_as_long_as_the_engines_may_take_to_start() {
    let both = engine::splash::READY_WITHIN + engine::llama::READY_WITHIN;
    assert!(harness::Pace::default().engine >= both);
}

const LONG: Duration = Duration::from_secs(3);

// What Tip waits for.

#[test]
fn the_hollow_closes_soon_after_tip_begins_to_wait() {
    let stage = Stage::new();
    stage.says([phase(Phase::Thinking), waits(&["w1"]), phase(Phase::Done)]);
    let took = stage.until("rest", |s| s.phase() == Phase::Resting);
    assert!((LONG..time_to_read(READ, true)).contains(&took), "{took:?}");
    // The list alone is not news that puts anything on screen.
    stage.says([waits(&[])]);
    assert_eq!(stage.phase(), Phase::Resting);
}

#[test]
fn a_result_beside_a_new_wait_stays_as_long_as_any_other() {
    let stage = Stage::new();
    stage.says([
        phase(Phase::Thinking),
        waits(&["w1"]),
        finished(),
        phase(Phase::Done),
    ]);
    let took = stage.until("rest", |s| s.phase() == Phase::Resting);
    assert!(
        took >= time_to_read(READ, true) - Duration::from_millis(100),
        "{took:?}"
    );
}

#[test]
fn what_came_stays_on_screen_until_the_person_is_back() {
    let stage = Stage::new();
    let happened = UiEvent::Happened {
        request: "click Join when it appears".into(),
    };
    stage.says([happened, finished(), phase(Phase::Done)]);
    thread::sleep(time_to_read(READ, true) + Duration::from_secs(3));
    assert_eq!(stage.phase(), Phase::Done, "they are still away");
    lock(&stage.mac.hands).since_touch = Duration::ZERO;
    let took = stage.until("rest", |s| s.phase() == Phase::Resting);
    assert!(
        took >= time_to_read(READ, true) - Duration::from_millis(100),
        "{took:?}"
    );
}

#[test]
fn a_result_goes_once_it_can_have_been_read() {
    let secs = |text: &str, verified| time_to_read(text, verified).as_secs_f32();
    assert_eq!(secs("Opened Photos", true), 4.0);
    assert_eq!(secs("Moved “Design review” to Friday, 3 pm", true), 5.5);
    assert_eq!(secs("Sent, but I could not confirm it", false), 14.0);
    assert_eq!(secs(&"word ".repeat(100), true), 52.0);
    assert_eq!(secs(&"word ".repeat(9_000), true), 122.0);
}

#[test]
fn an_offer_gives_time_and_comes_only_with_a_result() {
    let stage = Stage::new();
    let offer = || UiEvent::Offer {
        id: "o1".into(),
        text: "Sam means Sam Okafor".into(),
    };
    stage.says([
        phase(Phase::Thinking),
        finished(),
        phase(Phase::Done),
        offer(),
    ]);
    assert!(stage.seen().contains(&offer()));
    let took = stage.until("rest", |s| s.phase() == Phase::Resting);
    assert!(took >= OFFER_SHOWN - Duration::from_millis(100), "{took:?}");
    stage.seen();
    stage.says([offer()]);
    assert_eq!(stage.seen(), [], "too late");
}

// Lessons and drawings.

#[test]
fn a_drawing_is_told_once_and_goes_with_a_stop_or_with_esc_alone() {
    let stage = Stage::new();
    let told = |on: bool| {
        let wanted = UiEvent::Drawing { on };
        move |s: &Stage| s.seen().contains(&wanted)
    };
    let draw = &stage.core().draw;
    draw.draw(vec![mark()]);
    stage.until("a drawing", told(true));
    draw.draw(vec![mark(), mark()]);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(stage.seen(), [], "there was one already");

    let before = stage.live.current();
    stage.agent.clear_drawing();
    stage.until("a clean screen", told(false));
    assert_eq!(stage.live.current(), before, "nothing was stopped");

    draw.draw(vec![mark()]);
    stage.until("a drawing", told(true));
    stage.agent.send(UiCommand::Stop, Origin::Shortcut).unwrap();
    assert!(lock(&stage.sheet.marks).is_empty(), "within the call");
    stage.until("a clean screen", told(false));
}

// What holds the memory.

#[test]
fn he_is_needed_while_he_works_listens_teaches_or_has_asked() {
    let stage = Stage::new();
    let need = || lock(&stage.core().desk).need();
    assert_eq!(need(), Need::Nothing);
    for busy in [
        Phase::Listening,
        Phase::Thinking,
        Phase::Driving,
        Phase::Asking,
        Phase::Yielded,
    ] {
        stage.says([phase(busy)]);
        assert_eq!(need(), Need::Busy, "{busy:?}");
    }
    stage.says([phase(Phase::Stuck)]);
    assert_eq!(need(), Need::Shown);
    stage.says([phase(Phase::Resting), waits(&["w1"])]);
    assert_eq!(need(), Need::Nothing, "a wait can take all day");
    stage.core().draw.draw(vec![mark()]);
    assert_eq!(need(), Need::Nothing);

    // In the tour, where no phase tells of it.
    let practice = UiCommand::Practice { on: true };
    stage.agent.send(practice, Origin::Page).unwrap();
    let listen = UiCommand::StartListening;
    stage.agent.send(listen, Origin::Page).unwrap();
    assert_eq!(need(), Need::Busy, "a word is being heard");
    stage.agent.send(UiCommand::Stop, Origin::Page).unwrap();
    assert_eq!(need(), Need::Nothing);
}

// Routines.

fn routine(at: chrono::DateTime<chrono::Local>, handled: i64) -> keep::Routine {
    keep::Routine {
        id: "k1".into(),
        name: "Weekly report".into(),
        say: vec![Piece::Text("send the report to ".into()), Piece::Gap(0)],
        gaps: vec!["Sam".into()],
        acts: vec![],
        proofs: vec![],
        done: vec![],
        by_hand: false,
        made: String::new(),
        stumbled: None,
        schedule: Some(keep::Schedule {
            days: (0..7).collect(),
            at: at.format("%H:%M").to_string(),
            values: vec!["Dana".into()],
            handled: handled.try_into().unwrap(),
        }),
        last: None,
    }
}

fn asked(stage: &Stage) -> Option<String> {
    lock(&stage.core().desk).asked.clone()
}

/// Due since this minute began. Waits a moment if the day is about to end.
fn due_now() -> keep::Routine {
    let mut now = chrono::Local::now();
    while now.format("%H:%M").to_string() == "23:59" {
        thread::sleep(Duration::from_secs(1));
        now = chrono::Local::now();
    }
    routine(now, now.timestamp() - 3_600)
}

#[test]
fn a_routine_runs_by_itself_once_and_only_when_nobody_is_there() {
    let busy = Entry {
        since_key: Duration::from_secs(2),
        ..still()
    };
    let stage = Stage::with(&[due_now()], busy);
    let handled = |s: &Stage| {
        let routines = s.core().shelf.routines();
        routines[0].schedule.as_ref().unwrap().handled
    };
    let before = handled(&stage);
    thread::sleep(Duration::from_secs(1));
    assert_eq!((asked(&stage), handled(&stage)), (None, before));

    *lock(&stage.mac.hands) = still();
    // The words are waiting for the task to begin, or are on their way to the pages already.
    const WORDS: &str = "send the report to Dana";
    let is_said =
        |e: &UiEvent| matches!(e, UiEvent::Transcript { committed, .. } if committed == WORDS);
    stage.until("the run", |s| {
        asked(s).as_deref() == Some(WORDS) || s.seen().iter().any(is_said)
    });
    let after = handled(&stage);
    assert!(after > before);
    assert!(stage.kept.try_iter().next().is_none());
    // Written down before it began, so a crash does not make it run again.
    let disk = std::fs::read_to_string(stage.dir.path().join("routines.json")).unwrap();
    assert!(disk.contains(&after.to_string()));
    lock(&stage.core().desk).asked = None;
    thread::sleep(Duration::from_secs(6));
    assert_eq!(asked(&stage), None, "not a second time");
}

#[test]
fn a_film_a_result_and_a_drawing_come_first() {
    let stage = Stage::new();
    assert!(stage.core().is_left_alone());
    stage.mac.film.store(true, Ordering::SeqCst);
    assert!(!stage.core().is_left_alone());
    stage.mac.film.store(false, Ordering::SeqCst);
    lock(&stage.mac.hands).protected = true;
    assert!(!stage.core().is_left_alone(), "locked");
    lock(&stage.mac.hands).protected = false;
    stage.says([phase(Phase::Thinking), finished(), phase(Phase::Done)]);
    assert!(!stage.core().is_left_alone());
    stage.says([phase(Phase::Resting)]);
    assert!(stage.core().is_left_alone());
    stage.core().draw.draw(vec![mark()]);
    stage.until("a drawing", |s| !s.core().is_left_alone());
}

#[test]
fn a_time_that_came_while_the_app_was_closed_is_noted_once() {
    let now = chrono::Local::now();
    let long_ago = now.timestamp() - 5 * 86_400;
    // Not due today yet, or it would also run.
    let later = now + chrono::TimeDelta::minutes(2);
    if later.date_naive() != now.date_naive() {
        return;
    }
    let stage = Stage::with(&[routine(later, long_ago)], still());
    stage.until("the note", |s| {
        let routines = s.core().shelf.routines();
        routines[0].last.is_some_and(|l| l.end == End::Missed)
    });
    thread::sleep(Duration::from_millis(300));
    let kept: Vec<_> = stage.kept.try_iter().collect();
    let [item] = &kept[..] else {
        panic!("{kept:?}");
    };
    assert_eq!(item.request, "send the report to Dana");
    assert!(item.summary.starts_with("“Weekly report” did not run on "));
    assert_eq!(asked(&stage), None);
}

#[test]
fn a_run_from_the_page_has_its_sentence_and_is_refused_during_work() {
    let now = chrono::Local::now();
    let mut weekly = routine(now, now.timestamp());
    weekly.schedule = None;
    let stage = Stage::with(&[weekly], still());
    let run = |id: &str, values: &[&str]| {
        let command = UiCommand::Run {
            routine: id.into(),
            values: values.iter().map(|v| v.to_string()).collect(),
        };
        stage.agent.send(command, Origin::Page)
    };
    assert!(run("gone", &["Dana"]).is_err());
    assert!(run("k1", &[]).is_err());
    assert!(run("k1", &[" "]).is_err());
    assert_eq!(asked(&stage), None);
    stage.says([phase(Phase::Thinking)]);
    assert!(run("k1", &["Dana"]).is_err());
    assert_eq!(asked(&stage), None);
    stage.says([phase(Phase::Resting)]);
    run("k1", &["Eli"]).unwrap();
    assert_eq!(asked(&stage).as_deref(), Some("send the report to Eli"));
    stage.seen();
    stage.says([phase(Phase::Thinking)]);
    assert!(stage.seen().contains(&UiEvent::Transcript {
        committed: "send the report to Eli".into(),
        tentative: String::new(),
        done: true,
    }));
}

#[test]
fn memory_goes_with_the_app() {
    let stage = Stage::new();
    let memory = Memory {
        instructions: String::new(),
        notes: vec![Note {
            id: "m1".into(),
            text: "Sam means Sam Okafor".into(),
            at: 1,
        }],
    };
    assert_eq!(stage.agent.save_memory(memory.clone()), Ok(memory.clone()));
    assert_eq!(stage.agent.memory(), Ok(memory.clone()));
    stage.agent.erase().unwrap();
    // The harness writes down how the last routine ended, a moment too late.
    assert!(stage.core().shelf.set_memory(Memory::default()).is_err());
    for name in ["memory.json", "routines.json"] {
        assert!(!stage.dir.path().join(name).exists(), "{name}");
    }
}

#[test]
fn tippamitt_can_be_removed_even_if_tip_did_not_start() {
    let mut stage = Stage::new();
    let core = stage.agent.core.take().unwrap();
    let erased = stage.agent.erase();
    let _ = stage.agent.core.set(core);
    assert_eq!(erased, Ok(()));
}
