//! Dragging, selecting, sliders, waiting, drawing and the shelf of the pretend Mac, seen through the same traits as the
//! real one.

use contract::{
    Anchor, Button, ControlError, Draw, Effect, Element, Guard, Input, Loading, Mark, Notice,
    Perceive, Ref, Shape, Sight, Snapshot, Watched,
    keep::{Memory, Note, Shelf},
};
use evals::sim::{
    AppId, Latency, Mac, Sim, Touch,
    apps::{mail::Letter, sites::PERMIT},
};
use policy::{AppRule, Context, Execute, Gate, Verdict};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

struct Rig {
    sim: Sim,
    gate: Gate,
}

impl Rig {
    fn new(setup: impl FnOnce(&mut Mac)) -> Self {
        let mut mac = Mac::new(chrono::NaiveDate::from_ymd_opt(2027, 3, 3).unwrap());
        setup(&mut mac);
        Self {
            sim: Sim::new(mac, Latency::default()),
            gate: Gate::default(),
        }
    }
    fn look(&self) -> Snapshot {
        self.sim.snapshot(Duration::ZERO).unwrap()
    }
    fn act(&mut self, input: Input) -> Result<Effect, ControlError> {
        let snapshot = self.look();
        let epoch = self.sim.begin();
        let ctx = Context {
            receiver: None,
            app: &snapshot.app,
            rule: AppRule::Allow,
            snapshot: &snapshot,
        };
        let permit = match self.gate.judge(input, &ctx, epoch) {
            Verdict::Allow(p) => p,
            Verdict::HeadsUp(h) => self.gate.approve(&h.id, epoch).unwrap(),
            Verdict::Ask(card) => self.gate.approve(&card.id, epoch).unwrap(),
            other => panic!("{other:?}"),
        };
        self.sim.execute(permit)
    }
    fn drag(&mut self, from: Ref, to: Ref) -> Result<Effect, ControlError> {
        let (into, _) = self.sim.home_of(to)?;
        let (from, to) = (self.sim.resolve(from)?, self.sim.resolve(to)?);
        self.act(Input::Drag { from, to, into })
    }
    fn select(&mut self, r: Ref, text: &str) -> Result<Effect, ControlError> {
        let target = self.sim.resolve(r)?;
        let text = text.into();
        self.act(Input::Select { target, text })
    }
    fn click(&mut self, r: Ref) -> Result<Effect, ControlError> {
        self.act(Input::Click {
            target: self.sim.resolve(r)?,
            button: Button::Left,
            count: 1,
        })
    }
    fn key(&mut self, keys: &str) {
        let app = self.sim.frontmost().unwrap();
        let keys = keys.into();
        self.act(Input::Key { app, keys }).unwrap();
    }
    fn has(&self, path: &str) -> bool {
        self.sim.with(|m| m.shared.disk.has(path))
    }
}

fn named(s: &Snapshot, role: &str, name: &str) -> Element {
    let found = s.elements.iter().find(|e| e.role == role && e.name == name);
    found.unwrap_or_else(|| panic!("no {role} {name}")).clone()
}

/// The field with this file name, as Finder has it.
fn file(s: &Snapshot, name: &str) -> Ref {
    let found = s.elements.iter().find(|e| e.value.as_deref() == Some(name));
    found.unwrap_or_else(|| panic!("no file {name}")).r
}

fn detail(r: Result<Effect, ControlError>) -> String {
    match r {
        Ok(Effect::Confirmed { detail }) => detail,
        other => format!("{other:?}"),
    }
}

fn in_folder(folder: &'static str) -> impl FnOnce(&mut Mac) {
    move |m| {
        m.finder.go(folder);
        m.open_app(AppId::Finder);
    }
}

#[test]
fn files_go_into_the_folder_they_are_dropped_on() {
    let mut rig = Rig::new(in_folder("~/Documents"));
    let s = rig.look();
    let (report, invoices) = (file(&s, "Q3 report.pdf"), file(&s, "Invoices"));
    assert_eq!(
        detail(rig.drag(report, invoices)),
        "“Q3 report.pdf” is no longer where it was"
    );
    assert!(rig.has("~/Documents/Invoices/Q3 report.pdf"));
    assert!(!rig.has("~/Documents/Q3 report.pdf"));

    // What is selected together travels together.
    rig.sim.with(|m| {
        m.finder.selected = ["Insurance.pdf", "Recipes.txt"]
            .map(|f| format!("~/Documents/{f}"))
            .into();
    });
    let s = rig.look();
    let desktop = named(&s, "row", "Desktop");
    rig.drag(file(&s, "Insurance.pdf"), desktop.r).unwrap();
    assert!(rig.has("~/Desktop/Insurance.pdf") && rig.has("~/Desktop/Recipes.txt"));
}

#[test]
fn what_is_not_wanted_slides_back() {
    let mut rig = Rig::new(in_folder("~/Documents"));
    let before = rig.sim.with(|m| m.facts());
    let s = rig.look();
    let report = file(&s, "Q3 report.pdf");
    for onto in ["Insurance.pdf", "Q2 report.pdf"] {
        let onto = file(&s, onto);
        assert_eq!(rig.drag(report, onto), Ok(Effect::NoVisibleChange));
    }
    // A folder that it is in already.
    let documents = named(&s, "row", "Documents").r;
    assert_eq!(rig.drag(report, documents), Ok(Effect::NoVisibleChange));
    assert!(matches!(
        rig.drag(report, report),
        Err(ControlError::Failed { .. })
    ));
    assert_eq!(rig.sim.with(|m| m.facts()), before);
}

#[test]
fn both_ends_have_to_be_in_view() {
    let mut rig = Rig::new(in_folder("~/Downloads"));
    let far = rig.sim.find("webinar.mov").unwrap()[0].r;
    let desktop = named(&rig.look(), "row", "Desktop").r;
    let why = rig.drag(far, desktop).unwrap_err().to_string();
    assert!(why.contains("out of view"), "{why}");
    assert!(rig.has("~/Downloads/webinar.mov"));
}

#[test]
fn a_file_goes_into_a_letter_behind_it_and_brings_that_to_the_front() {
    let mut rig = Rig::new(|m| {
        m.open_app(AppId::Mail);
        m.mail.start(Letter {
            subject: "Our flight".into(),
            ..Letter::default()
        });
        in_folder("~/Downloads")(m);
    });
    let pass = file(&rig.look(), "boarding pass.pdf");
    let windows = rig.sim.windows().unwrap();
    let letter = windows.iter().find(|(_, w)| w.title == "Our flight");
    let behind = rig
        .sim
        .snapshot_of(letter.unwrap().1.window, Duration::ZERO)
        .unwrap();
    let body = named(&behind, "field", "message body").r;
    assert_eq!(rig.sim.home_of(body).unwrap().0.name, "Mail");
    assert_eq!(rig.sim.frontmost().unwrap().name, "Finder");
    assert_eq!(rig.drag(pass, body), Ok(Effect::Unknown));
    assert_eq!(rig.sim.frontmost().unwrap().name, "Mail");
    let files = rig
        .sim
        .with(|m| m.mail.compose[0].letter.attachments.clone());
    assert_eq!(files, ["boarding pass.pdf"]);
    assert!(rig.has("~/Downloads/boarding pass.pdf"), "it is a copy");
}

#[test]
fn a_page_takes_what_is_dropped_on_it_and_that_is_written_down() {
    let mut rig = Rig::new(|m| {
        in_folder("~/Documents")(m);
        m.safari.open_now(PERMIT);
    });
    let report = file(&rig.look(), "Insurance.pdf");
    rig.sim.with(|m| m.open_app(AppId::Safari));
    let s = rig.look();
    let zone = named(&s, "group", "Drag your passport here").r;
    let name = named(&s, "field", "Full name").r;
    assert_eq!(rig.drag(report, name), Ok(Effect::NoVisibleChange));
    rig.drag(report, zone).unwrap();
    assert_eq!(rig.sim.with(|m| m.shared.count("uploaded")), 1);
}

#[test]
fn mails_and_events_can_be_moved_by_hand_too() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Mail));
    let s = rig.look();
    let is_mail = |e: &&Element| e.role == "row" && e.name.contains("City Library");
    let mail = s.elements.iter().find(is_mail).unwrap().r;
    let count = |rig: &Rig| {
        let all = rig.sim.with(|m| m.mail.messages.clone());
        all.iter().filter(|m| m.folder == "Archive").count()
    };
    rig.drag(mail, named(&s, "row", "Archive").r).unwrap();
    assert_eq!(count(&rig), 1);

    let mut rig = Rig::new(|m| {
        let day = m.shared.today;
        m.calendar.add("Haircut", day, 600, 45);
        m.open_app(AppId::Calendar);
    });
    let s = rig.look();
    let haircut = named(&s, "button", "Haircut, 10:00 to 10:45").r;
    let friday = named(&s, "heading", "Friday 5 March").r;
    rig.drag(haircut, friday).unwrap();
    let event = rig.sim.with(|m| m.calendar.named("Haircut")[0].clone());
    assert_eq!(
        (event.day.to_string().as_str(), event.start),
        ("2027-03-05", 600)
    );
}

/// A stop while something is in the air leaves everything where it was.
#[test]
fn a_stop_comes_before_the_drop() {
    let mut rig = Rig::new(in_folder("~/Documents"));
    let slow = Latency {
        act: Duration::from_millis(200),
        ..Latency::default()
    };
    rig.sim = Sim::new(rig.sim.with(|m| m.clone()), slow);
    let s = rig.look();
    let (report, invoices) = (file(&s, "Q3 report.pdf"), file(&s, "Invoices"));
    let epoch = rig.sim.begin();
    let ctx = Context {
        receiver: None,
        app: &s.app,
        rule: AppRule::Allow,
        snapshot: &s,
    };
    let input = Input::Drag {
        from: rig.sim.resolve(report).unwrap(),
        to: rig.sim.resolve(invoices).unwrap(),
        into: s.app.clone(),
    };
    let Verdict::Allow(permit) = rig.gate.judge(input, &ctx, epoch) else {
        panic!("moving a file is nothing final");
    };
    let sim = &rig.sim;
    let result = std::thread::scope(|threads| {
        let running = threads.spawn(|| sim.execute(permit));
        std::thread::sleep(Duration::from_millis(50));
        sim.stop();
        running.join().unwrap()
    });
    assert_eq!(result, Err(ControlError::Cancelled));
    assert!(rig.has("~/Documents/Q3 report.pdf"));
}

#[test]
fn words_are_selected_exactly_loosely_or_from_here_to_there() {
    const TEXT: &str = "Plumber\nComes  on Tuesday 🔧.\nAddress: 14 Mast Lane\nThe lane is narrow";
    let mut rig = Rig::new(|m| {
        let id = m.notes.add(TEXT);
        m.notes.selected = Some(id);
        m.open_app(AppId::Notes);
    });
    let is_body = |e: &&Element| e.role == "field" && e.multiline;
    let body = rig.look().elements.iter().find(is_body).unwrap().r;
    let mut chosen = |words: &str| {
        let told = detail(rig.select(body, words));
        rig.key("cmd+c");
        let copied = rig.sim.with(|m| format!("{:?}", m.shared.clipboard));
        (told, copied)
    };
    let (told, copied) = chosen("14 Mast Lane");
    assert_eq!(told, "selected “14 Mast Lane”");
    assert_eq!(copied, "Text(\"14 Mast Lane\")");
    assert_eq!(chosen("comes on tuesday").1, "Text(\"Comes  on Tuesday\")");
    assert_eq!(chosen("🔧").1, "Text(\"🔧\")");
    let between = chosen("Comes … Mast").1;
    assert_eq!(
        between,
        "Text(\"Comes  on Tuesday 🔧.\\nAddress: 14 Mast\")"
    );
    assert_eq!(chosen("LANE").0, "selected “Lane”, the first of 2");
    assert_eq!(chosen("").1, format!("Text({TEXT:?})"));
    assert!(chosen("Wednesday").0.contains("not in"));

    // What is typed takes the place of the selection and of nothing else.
    rig.select(body, "14 Mast Lane").unwrap();
    let target = rig.sim.resolve(body).unwrap();
    rig.act(Input::Type {
        target,
        text: "2 Pier Road".into(),
        mode: contract::TypeMode::Insert,
    })
    .unwrap();
    let text = rig.sim.with(|m| m.notes.titled("Plumber")[0].text.clone());
    assert_eq!(text, TEXT.replace("14 Mast Lane", "2 Pier Road"));
}

#[test]
fn text_that_cannot_be_edited_can_be_copied() {
    let mut rig = Rig::new(|m| {
        let id = m
            .mail
            .receive_at(0, "Halden", "Order", &["Order number HX-1"]);
        m.mail.selected = Some(id);
        m.open_app(AppId::Mail);
    });
    let line = named(&rig.look(), "text", "Order number HX-1").r;
    rig.select(line, "HX-1").unwrap();
    rig.key("cmd+c");
    let copied = rig.sim.with(|m| format!("{:?}", m.shared.clipboard));
    assert_eq!(copied, "Text(\"HX-1\")");
    let button = named(&rig.look(), "button", "Archive").r;
    assert!(rig.select(button, "").is_err());
}

#[test]
fn a_slider_goes_where_it_is_told() {
    let mut rig = Rig::new(|m| {
        m.settings.show("Trackpad");
        m.open_app(AppId::Settings);
    });
    let is_slider = |e: &&Element| e.role == "slider";
    let speed = rig.look().elements.iter().find(is_slider).unwrap().r;
    for (to, shown) in [(40, "0.40"), (5, "0.05"), (100, "1.00")] {
        let target = rig.sim.resolve(speed).unwrap();
        let told = detail(rig.act(Input::Slide { target, to }));
        assert_eq!(told, format!("it now shows {to}%"));
        let now = rig
            .sim
            .with(|m| m.settings.get("Trackpad", "Tracking speed"));
        assert_eq!(now.as_deref(), Some(shown));
    }
}

#[test]
fn the_help_tag_shows_while_the_pointer_rests() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Mail));
    let junk = named(&rig.look(), "button", "Junk").r;
    let target = rig.sim.resolve(junk);
    // It is greyed out without a mail, and tells nothing then.
    assert!(
        rig.act(Input::Hover {
            target: target.unwrap()
        })
        .is_err()
    );
    rig.sim.with(|m| m.mail.selected = Some(1));
    let target = rig.sim.resolve(junk).unwrap();
    rig.act(Input::Hover { target }).unwrap();
    named(&rig.look(), "text", "Move the message to Junk");
    rig.key("down");
    let s = rig.look();
    assert!(
        !s.elements
            .iter()
            .any(|e| e.name.starts_with("Move the message"))
    );
}

fn waiting_room(m: &mut Mac) {
    m.stand("FaceTime").says(&["Please wait"]).with("Leave");
    m.open_stand("FaceTime");
}

#[test]
fn whoever_waits_hears_of_every_change_and_of_nothing_else() {
    let rig = Rig::new(waiting_room);
    let window = rig.look().window.window;
    let heard = Arc::new(Mutex::new(Vec::new()));
    let notes = heard.clone();
    let tell = Box::new(move |n| notes.lock().unwrap().push(n));
    let watch = rig.sim.watch(Watched::Window(window), tell).unwrap();
    let take = || std::mem::take(&mut *heard.lock().unwrap());
    rig.sim.with(|m| m.open_app(AppId::Notes));
    rig.sim.with(|m| m.shared.tick += 1);
    assert_eq!(take(), [], "another window is no news");
    rig.sim.with(|m| {
        m.stand("FaceTime").offers("Join", "You are in");
    });
    assert_eq!(take(), [Notice::Changed]);
    drop(watch);
    rig.sim.with(|m| {
        m.stand("FaceTime").says(&["Over"]);
    });
    assert_eq!(take(), [], "nobody listens any more");
}

#[test]
fn a_download_is_told_of_from_where_it_stands_to_its_end() {
    let rig = Rig::new(|m| m.shared.download("Atlas.dmg", 0.63));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let notes = heard.clone();
    let tell = Box::new(move |n: Notice| {
        if let Notice::Download { name, state, .. } = n {
            notes.lock().unwrap().push((name, state));
        }
    });
    let _watch = rig.sim.watch(Watched::Downloads, tell).unwrap();
    rig.sim
        .with(|m| m.shared.end_download("Atlas.dmg", Loading::Finished));
    let name = || "Atlas.dmg".to_string();
    assert_eq!(
        *heard.lock().unwrap(),
        [(name(), Loading::Running), (name(), Loading::Finished)]
    );
    assert!(rig.has("~/Downloads/Atlas.dmg"));
}

#[test]
fn a_click_behind_other_windows_leaves_them_alone() {
    let mut rig = Rig::new(|m| {
        waiting_room(m);
        m.stand("FaceTime").offers("Join", "You are in");
    });
    let join = named(&rig.look(), "button", "Join").r;
    rig.sim.with(|m| m.open_app(AppId::Notes));
    assert_eq!(
        rig.click(join),
        Ok(Effect::Unknown),
        "something changed there"
    );
    assert_eq!(rig.sim.frontmost().unwrap().name, "Notes");
    assert_eq!(rig.sim.pressed()[0].app.info().name, "FaceTime");
    assert_eq!(
        rig.sim.resolve(join),
        Err(ControlError::StaleRef { r: join })
    );
}

fn mark(id: u32, r: Ref) -> Mark {
    Mark {
        id,
        at: Anchor::Element(r),
        shape: Shape::Circle,
        note: "Here".into(),
        number: None,
        is_step: false,
    }
}

#[test]
fn marks_are_known_by_the_thing_and_seen_where_it_is() {
    let rig = Rig::new(in_folder("~/Downloads"));
    let s = rig.look();
    let desktop = named(&s, "row", "Desktop");
    let far = rig.sim.find("webinar.mov").unwrap()[0].r;
    rig.sim.draw(vec![mark(1, desktop.r), mark(2, far)]);
    let seen = rig.sim.sights();
    assert_eq!(seen[0], (1, Sight::At(desktop.frame.unwrap())));
    assert_eq!(seen[1], (2, Sight::Beyond(contract::Direction::Down)));
    // One that is known already is not drawn again.
    rig.sim.draw(vec![mark(1, desktop.r)]);
    let drawn = rig.sim.with(|m| m.drawn.clone());
    let names: Vec<&str> = drawn.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Desktop", "webinar.mov"]);

    rig.sim.with(|m| m.open_app(AppId::Notes));
    assert_eq!(rig.sim.sights(), [(1, Sight::Hidden)]);
    rig.sim.draw(Vec::new());
    assert!(rig.sim.sights().is_empty());
}

#[test]
fn the_hands_of_the_person_are_told_from_those_of_tip() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Calendar));
    let today = named(&rig.look(), "button", "Today").r;
    rig.click(today).unwrap();
    assert_eq!(rig.sim.entry().left, 0, "that was Tip");
    let at = contract::Point { x: 300.0, y: 80.0 };
    rig.sim
        .by_hand(Touch::Left(2, at), |m| m.open_app(AppId::Notes));
    let entry = rig.sim.entry();
    assert_eq!((entry.left, entry.right, entry.pointer), (2, 0, at));
    assert!(entry.since_touch < Duration::from_secs(5));
    assert_eq!(entry.since_key, Duration::MAX);
    assert_eq!(rig.sim.pressed().len(), 1, "only what Tip did");
}

#[test]
fn whatever_is_kept_can_be_seen_in_the_state() {
    let rig = Rig::new(|_| {});
    let before = rig.sim.with(|m| m.facts());
    let note = Note {
        id: "m1".into(),
        text: "Sam means Sam Okafor".into(),
        at: 0,
    };
    let memory = Memory {
        instructions: "Keep mails short".into(),
        notes: vec![note],
    };
    rig.sim.set_memory(memory).unwrap();
    let new = evals::sim::changes(&before, &rig.sim.with(|m| m.facts()));
    let keys: Vec<&str> = new.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["instructions", "memory:Sam means Sam Okafor"]);
    assert_eq!(rig.sim.memory().notes.len(), 1);
}

#[test]
fn apps_have_other_names_only_in_the_languages_of_the_person() {
    let rig = Rig::new(|m| m.languages = vec!["he".into()]);
    let all = rig.sim.other_names();
    assert!(
        all.iter()
            .any(|a| a.name == "פתקים" && a.bundle_id == "com.apple.Notes")
    );
    assert!(!all.iter().any(|a| a.name == "Notizen"));
    let rig = Rig::new(|m| m.languages = vec!["en".into()]);
    assert!(rig.sim.other_names().is_empty());
}
