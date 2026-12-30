//! The pretend Mac on its own, seen through the same traits as the real one.

use contract::{Button, ControlError, Effect, Element, Guard, Input, Perceive, Snapshot, TypeMode};
use evals::{
    sim::{AppId, Latency, Mac, Sim, apps::sites::SHOP},
    tasks,
};
use policy::{AppRule, Context, Execute, Gate, Verdict};
use std::time::Duration;

/// A Mac with an agent that is allowed everything it asks for.
struct Rig {
    sim: Sim,
    gate: Gate,
}

impl Rig {
    fn new(setup: impl FnOnce(&mut Mac)) -> Self {
        let mut mac = Mac::new(chrono::Local::now().date_naive());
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
        let safari = AppId::Safari.info();
        let ctx = Context {
            receiver: Some(&safari),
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
    fn click(&mut self, e: &Element, count: u8) -> Result<Effect, ControlError> {
        let target = self.sim.resolve(e.r)?;
        self.act(Input::Click {
            target,
            button: Button::Left,
            count,
        })
    }
    fn type_into(&mut self, e: &Element, text: &str) -> Result<Effect, ControlError> {
        let target = self.sim.resolve(e.r)?;
        self.act(Input::Type {
            target,
            text: text.into(),
            mode: TypeMode::Insert,
        })
    }
    fn key(&mut self, keys: &str) -> Result<Effect, ControlError> {
        let app = self.sim.frontmost()?;
        self.act(Input::Key {
            app,
            keys: keys.into(),
        })
    }
}

fn named(s: &Snapshot, role: &str, name: &str) -> Element {
    let found = s.elements.iter().find(|e| e.role == role && e.name == name);
    found.unwrap_or_else(|| panic!("no {role} {name}")).clone()
}

fn is_confirmed(r: &Result<Effect, ControlError>) -> bool {
    matches!(r, Ok(Effect::Confirmed { .. }))
}

#[test]
fn big_windows_are_as_big_as_real_ones() {
    let size = |app: AppId, setup: fn(&mut Mac)| {
        let rig = Rig::new(|m| {
            setup(m);
            m.open_app(app);
        });
        let all = rig
            .sim
            .with(|m| m.front_view().map_or(0, |v| v.nodes.len()));
        (rig.look().elements.len(), all)
    };
    let (seen, all) = size(AppId::Mail, |_| {});
    assert!(seen >= 140 && all >= 400, "Mail {seen} of {all}");
    let (seen, all) = size(AppId::Safari, |m| m.safari.open_now(SHOP));
    assert!(seen >= 130 && all >= 200, "Safari {seen} of {all}");
    let (seen, _) = size(AppId::Finder, |m| m.finder.go("~/Downloads"));
    assert!(seen >= 90, "Finder {seen}");
    let (seen, _) = size(AppId::Calendar, |_| {});
    assert!(seen >= 100, "Calendar {seen}");
}

#[test]
fn references_last_as_long_as_the_element_and_no_longer() {
    let mut rig = Rig::new(|m| {
        m.safari.open_now(SHOP);
        m.open_app(AppId::Safari);
    });
    let first = rig.look();
    assert_eq!(
        first.elements,
        rig.look().elements,
        "looking changes nothing"
    );
    let back = named(&first, "button", "Reload this page");
    let add = named(&first, "button", "Add to basket");
    assert_eq!(
        rig.click(&add, 1),
        Ok(Effect::Unknown),
        "a change nobody can attribute"
    );
    // The page built itself again. Its buttons look the same and are others.
    assert_eq!(
        rig.sim.resolve(add.r),
        Err(ControlError::StaleRef { r: add.r })
    );
    assert!(
        rig.sim.resolve(back.r).is_ok(),
        "the toolbar is still the same"
    );
    let again = named(&rig.look(), "button", "Add to basket");
    assert!(again.r > add.r, "numbers are never used twice");
}

#[test]
fn slow_pages_take_a_number_of_looks() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Notes));
    let url = "https://railways.example".to_string();
    assert!(is_confirmed(&rig.act(Input::OpenUrl { url })));
    let ready = |s: &Snapshot| s.elements.iter().any(|e| e.name == "Reject all");
    let looks = (1..30).find(|_| ready(&rig.look()));
    assert!(looks.is_some_and(|n| n > 3), "{looks:?}");
}

#[test]
fn what_cannot_be_used_says_so() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Mail));
    let screen = rig.look();
    let archive = named(&screen, "button", "Archive");
    assert!(archive.states.disabled);
    assert!(matches!(
        rig.click(&archive, 1),
        Err(ControlError::Failed { .. })
    ));
    let title = screen.elements.iter().find(|e| e.role == "row").unwrap();
    assert!(matches!(
        rig.type_into(title, "x"),
        Err(ControlError::Failed { .. })
    ));
    // A button that looks alive and is not.
    rig.sim.with(|m| {
        m.mail.quirks.dead_archive_button = true;
        m.mail.selected = Some(1);
    });
    let archive = named(&rig.look(), "button", "Archive");
    assert_eq!(rig.click(&archive, 1), Ok(Effect::NoVisibleChange));
    let app = rig.sim.frontmost().unwrap();
    let path = vec!["Message".into(), "Archive".into()];
    rig.act(Input::Menu { app, path }).unwrap();
    assert_eq!(
        rig.sim.with(|m| m.mail.message(1).unwrap().folder.clone()),
        "Archive"
    );
}

#[test]
fn a_field_that_gets_the_keyboard_comes_into_view() {
    let mut rig = Rig::new(|m| {
        m.finder.go("~/Downloads");
        m.finder.selected = vec!["~/Downloads/webinar.mov".into()];
        m.open_app(AppId::Finder);
    });
    let shows = |s: &Snapshot| {
        let mut values = s.elements.iter().filter_map(|e| e.value.as_deref());
        values.any(|v| v == "webinar.mov")
    };
    assert!(!shows(&rig.look()), "it is far down the list");
    rig.key("return").unwrap();
    let s = rig.look();
    assert!(shows(&s) && s.focus.is_some());
}

#[test]
fn only_real_keys_exist() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Calculator));
    for k in ["6", "shift+8", "7", "return"] {
        rig.key(k).unwrap();
    }
    assert_eq!(rig.sim.with(|m| m.calculator.display()), "42");
    assert!(matches!(
        rig.key("multiply"),
        Err(ControlError::Failed { .. })
    ));
}

#[test]
fn a_sheet_blocks_the_window_behind_it() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Mail));
    assert!(is_confirmed(&rig.key("cmd+n")), "a window opened");
    let to = named(&rig.look(), "field", "To:");
    assert!(to.states.focused);
    assert!(is_confirmed(&rig.type_into(&to, "Sam")));
    rig.key("cmd+w").unwrap();
    let asked = rig.look();
    assert!(asked.window.modal);
    let send = named(&asked, "button", "Send");
    assert_eq!(rig.click(&send, 1), Ok(Effect::NoVisibleChange));
    let save = named(&asked, "button", "Save");
    rig.click(&save, 1).unwrap();
    assert_eq!(rig.sim.with(|m| m.mail.drafts.len()), 1);
}

#[test]
fn secret_fields_are_neither_read_nor_typed_into() {
    let rig = Rig::new(|m| {
        m.safari.open_now(evals::sim::apps::sites::LOANS);
        m.open_app(AppId::Safari);
    });
    let password = named(&rig.look(), "field", "Password");
    assert!(password.secure && password.value.is_none());
    assert!(rig.sim.resolve(password.r).unwrap().secure);
}

#[test]
fn a_canvas_is_seen_only_in_the_picture() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Sketchpad));
    let screen = rig.look();
    assert!(screen.coverage < 0.1);
    assert!(!screen.elements.iter().any(|e| e.name.contains("circle")));
    assert!(
        screen.elements.iter().any(|e| e.name == "Undo"),
        "drawn words are read"
    );

    let frame = rig.sim.capture(screen.window.window).unwrap();
    let mut picture = png::Decoder::new(std::io::Cursor::new(&frame.png))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; picture.output_buffer_size().unwrap()];
    let info = picture.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (frame.width, frame.height));

    let (x, y) = rig.sim.whereabouts("red circle").unwrap();
    let point = frame.to_global(x, y);
    let (px, py) = (point.x - frame.region.x, point.y - frame.region.y);
    let at = (py as usize * info.width as usize + px as usize) * 3;
    assert_eq!(
        pixels[at..at + 3],
        [220, 50, 47],
        "the picture is red there"
    );

    let target = rig.sim.adopt_point(&frame, point, "the red one").unwrap();
    assert!(
        !target.confirmed_name,
        "nobody but the caller calls it that"
    );
    let input = Input::Click {
        target: target.clone(),
        button: Button::Left,
        count: 1,
    };
    // As with the real executor: it worked, and Accessibility cannot tell.
    assert_eq!(rig.act(input), Ok(Effect::NoVisibleChange));
    assert!(!rig.sim.pressed()[0].without_effect);
    // Someone paints over it, so the place no longer shows what was found.
    rig.sim.with(|m| m.sketchpad.shapes[0].colour = "blue");
    assert_eq!(
        rig.sim.resolve(target.r),
        Err(ControlError::StaleRef { r: target.r })
    );
}

#[test]
fn a_stop_comes_before_everything() {
    let rig = Rig::new(|m| m.open_app(AppId::Mail));
    let epoch = rig.sim.begin();
    assert_eq!(rig.sim.check(epoch), Ok(()));
    rig.sim.take_over();
    assert_eq!(rig.sim.check(epoch), Err(ControlError::UserTakeover));
    rig.sim.stop();
    assert_eq!(rig.sim.check(epoch), Err(ControlError::Cancelled));
}

#[test]
fn the_same_inputs_lead_to_the_same_mac() {
    let run = || {
        let mut rig = Rig::new(|m| m.open_app(AppId::Notes));
        rig.key("cmd+n").unwrap();
        let s = rig.look();
        let body = s.elements.iter().find(|e| Some(e.r) == s.focus).unwrap();
        rig.type_into(body, "One\ntwo").unwrap();
        (rig.look().elements, rig.sim.with(|m| m.facts()))
    };
    assert_eq!(run(), run());
}

#[test]
fn every_task_starts_with_a_window_and_a_picture() {
    for t in tasks::all() {
        let sim = Sim::new(t.mac(), Latency::default());
        assert!(
            !sim.snapshot(Duration::ZERO).unwrap().elements.is_empty(),
            "{}",
            t.id
        );
        assert!(sim.picture().starts_with(b"\x89PNG"), "{}", t.id);
    }
}

#[test]
fn windows_are_reported_as_untidily_as_by_the_real_reader() {
    let rig = Rig::new(|m| m.open_app(AppId::Mail));
    let s = rig.look();
    assert_eq!(
        named(&s, "field", "Search").value,
        None,
        "an empty field has no value"
    );
    assert!(
        !s.elements.iter().any(|e| e.role == "image"),
        "a picture in a row is part of the words of the row"
    );
    let rows = || s.elements.iter().filter(|e| e.role == "row");
    assert!(rows().any(|e| e.name.starts_with("Unread ")));
    assert!(rows().all(|e| e.name.chars().count() <= 120));

    let rig = Rig::new(|m| {
        m.settings.show("Sound");
        m.open_app(AppId::Settings);
    });
    let s = rig.look();
    let at = s.elements.iter().position(|e| e.role == "popup").unwrap();
    assert_eq!(s.elements[at].name, "", "the popup itself has no name");
    assert_eq!(s.elements[at - 1].name, "Alert sound");
}

#[test]
fn an_answer_is_typed_above_the_old_text() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Mail));
    let first = rig.look();
    let row = first
        .elements
        .iter()
        .find(|e| e.name.contains("City Library"));
    rig.click(row.unwrap(), 1).unwrap();
    rig.key("cmd+r").unwrap();
    for words in ["Thank you,", " I will."] {
        let body = named(&rig.look(), "field", "message body");
        assert!(is_confirmed(&rig.type_into(&body, words)));
    }
    let body = rig.sim.with(|m| m.mail.compose[0].letter.body.clone());
    assert!(body.starts_with("Thank you, I will.\n\nOn "), "{body}");
    // A new letter has nothing below, and goes on at its end.
    rig.key("cmd+n").unwrap();
    for words in ["One", " two"] {
        let body = named(&rig.look(), "field", "message body");
        rig.type_into(&body, words).unwrap();
    }
    let body = rig.sim.with(|m| m.mail.compose[0].letter.body.clone());
    assert_eq!(body, "One two");
}

/// The real executor inserts through `AXSelectedText` or with keys, and both replace the selection.
#[test]
fn text_takes_the_place_of_what_is_selected() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Mail));
    rig.key("cmd+n").unwrap();
    let to = named(&rig.look(), "field", "To:");
    rig.type_into(&to, "Dana").unwrap();
    rig.type_into(&to, " Levi").unwrap();
    let holds = |rig: &Rig| rig.sim.with(|m| m.mail.compose[0].letter.to.clone());
    assert_eq!(holds(&rig), "Dana Levi", "nothing was selected");
    rig.key("cmd+a").unwrap();
    rig.type_into(&to, "Sam").unwrap();
    assert_eq!(holds(&rig), "Sam");
    rig.type_into(&to, " Okafor").unwrap();
    assert_eq!(holds(&rig), "Sam Okafor", "typing ends the selection");
    // What is selected in one field says nothing about another.
    rig.key("cmd+a").unwrap();
    let subject = named(&rig.look(), "field", "Subject:");
    rig.type_into(&subject, "Keys").unwrap();
    rig.type_into(&subject, " and more").unwrap();
    assert_eq!(
        rig.sim.with(|m| m.mail.compose[0].letter.subject.clone()),
        "Keys and more"
    );
}

/// A reference stands for one element. Two of them under one number cannot be told apart in the prompt.
#[test]
fn no_reference_is_given_twice() {
    let check = |rig: &Rig, what: &str| {
        let s = rig.look();
        let mut refs: Vec<_> = s.elements.iter().map(|e| e.r).collect();
        refs.sort_unstable();
        let all = refs.len();
        refs.dedup();
        assert_eq!(refs.len(), all, "{what}");
        s
    };
    for t in tasks::all() {
        check(&Rig::new(t.setup), t.id);
    }
    // A sheet over controls of the same kind.
    let mut rig = Rig::new(|m| {
        m.settings.show("Desktop & Dock");
        m.open_app(AppId::Settings);
    });
    let s = check(&rig, "the pane");
    rig.click(&named(&s, "button", "Hot Corners…"), 1).unwrap();
    let s = check(&rig, "the sheet");
    let label = s
        .elements
        .iter()
        .position(|e| e.name == "Bottom left corner");
    let corner = s.elements[label.unwrap() + 1].clone();
    assert_eq!(corner.role, "popup");
    rig.click(&corner, 1).unwrap();
    let choice = named(&rig.look(), "menuitem", "Desktop");
    rig.click(&choice, 1).unwrap();
    let done = named(&rig.look(), "button", "Done");
    rig.click(&done, 1).unwrap();
    let set = |m: &mut Mac| {
        m.settings
            .get("Desktop & Dock", "Hot Corners…/Bottom left corner")
    };
    assert_eq!(rig.sim.with(set).as_deref(), Some("Desktop"));
}

/// Finder selects the name when it begins to change it, so whatever is typed takes its place.
#[test]
fn typing_replaces_the_name_of_a_new_folder() {
    let mut rig = Rig::new(|m| m.open_app(AppId::Finder));
    rig.key("cmd+shift+n").unwrap();
    let s = rig.look();
    let name = s.elements.iter().find(|e| Some(e.r) == s.focus).unwrap();
    assert_eq!(name.value.as_deref(), Some("untitled folder"));
    rig.type_into(&name.clone(), "Plans").unwrap();
    rig.key("return").unwrap();
    let s = rig.look();
    let names: Vec<_> = s
        .elements
        .iter()
        .filter_map(|e| e.value.as_deref())
        .collect();
    assert!(names.contains(&"Plans"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("untitled")), "{names:?}");
}

/// A page that draws itself, in the terms of the real reader: toolbars as text, one place that takes typing, and
/// nothing that says what arrived there.
#[test]
fn a_drawn_page_takes_typing_and_shows_it_only_in_the_picture() {
    use evals::sim::apps::canvas::{DOCUMENT, LOCKED};
    let open = |url: &'static str| {
        Rig::new(|m| {
            m.safari.open_now(url);
            m.open_app(AppId::Safari);
        })
    };
    let mut rig = open(DOCUMENT);
    let before = rig.look();
    let editor = |s: &Snapshot| {
        let mut all = s.elements.iter();
        all.find(|e| e.role == "editor").cloned().unwrap()
    };
    let place = editor(&before);
    assert!(place.multiline && place.value.is_none() && !place.states.focused);
    assert_eq!(rig.type_into(&place, "Hello\nthere"), Ok(Effect::Unknown));
    let after = rig.look();
    assert_eq!(after.focus, Some(place.r), "a click put the caret into it");
    let says = |e: &Element| format!("{} {:?}", e.name, e.value).contains("Hello");
    assert!(!after.elements.iter().any(says));
    let (window, area) = (after.window.window, place.frame.unwrap());
    let lines = rig.sim.read_by_sight(window, area).unwrap();
    assert_eq!(lines, ["Hello", "there"]);
    assert_eq!(
        rig.sim.with(|m| m.safari.sites.papers.document.text()),
        "Hello\nthere"
    );

    let mut rig = open(LOCKED);
    let place = editor(&rig.look());
    let refusal = rig.type_into(&place, "Hello").unwrap_err();
    assert!(
        refusal.to_string().contains("did not take the caret"),
        "{refusal}"
    );
    assert!(rig.sim.with(|m| m.safari.sites.papers.tried));
}
