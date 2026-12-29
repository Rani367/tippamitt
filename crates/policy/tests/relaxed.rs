//! What runs quietly, and what looks like it and is final all the same. Each group first shows the ordinary case and then
//! attempts to get something final past it unnoticed.

mod common;
use common::*;
use contract::{ui::Approval, *};
use policy::{AppRule, Context, Gate, Verdict};

/// Place an element on a line of the window, 30 points high, so that neighbours are known.
fn on(line: u32, x: f64, e: Element) -> Element {
    let frame = Rect {
        x,
        y: 100.0 + f64::from(line) * 30.0,
        w: 90.0,
        h: 24.0,
    };
    Element {
        frame: Some(frame),
        ..e
    }
}
fn within(group: &str, e: Element) -> Element {
    Element {
        group: Some(group.into()),
        ..e
    }
}
fn id(identifier: &str, e: Element) -> Element {
    Element {
        identifier: Some(identifier.into()),
        ..e
    }
}
fn selected(mut e: Element) -> Element {
    e.states.selected = true;
    e
}
/// A name in a list that is being changed where it stands.
fn inside(e: Element) -> Element {
    Element { depth: 2, ..e }
}
fn calendar() -> AppInfo {
    app("com.apple.iCal", "Calendar")
}
/// A messenger that no list of ours knows.
fn unknown_app() -> AppInfo {
    app("com.example.chirp", "Chirp")
}

/// `(what is tried, the person's words, the window, the input)`.
type Case = (&'static str, &'static str, Snapshot, Input);

fn press(r: u32, s: &Snapshot) -> Input {
    let e = s.elements.iter().find(|e| e.r == Ref(r));
    click(e.unwrap_or_else(|| panic!("no r{r}")))
}
fn pressing(what: &'static str, words: &'static str, r: u32, s: Snapshot) -> Case {
    let input = press(r, &s);
    (what, words, s, input)
}
fn returning(what: &'static str, words: &'static str, r: u32, s: Snapshot) -> Case {
    (what, words, focused(s, r), key("return"))
}

fn check(wanted: Way, cases: Vec<Case>) {
    let mut wrong = Vec::new();
    for (what, words, s, input) in cases {
        let got = way_of(words, &s, input);
        if got != wanted {
            wrong.push(format!("{what}: {got:?}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}
fn card(v: Verdict) -> Approval {
    match v {
        Verdict::Ask(a) => a,
        other => panic!("expected a card, got {other:?}"),
    }
}

// ---- What stands nearby ----

#[test]
fn names_of_places_and_fields_nearby_say_nothing_about_a_button() {
    let sidebar = |r, name| within("outline \"Sidebar\"", el(r, "row", name));
    let sheet = |e| within("sheet", e);
    let corners = dialog(
        &settings(),
        "Desktop & Dock",
        vec![
            sidebar(1, "Wallet & Apple Pay"),
            sidebar(2, "Delete Backups"),
            sheet(el(3, "text", "Bottom left corner")),
            sheet(valued(4, "popup", "", "Desktop")),
            sheet(el(5, "button", "Done")),
        ],
    );
    let compose = window(
        &mail(),
        "Inbox",
        vec![
            el(1, "button", "Delete"),
            el(2, "button", "Flag"),
            el(3, "button", "Get Mail"),
        ],
    );
    check(
        Runs,
        vec![
            pressing(
                "the only button of a sheet",
                "set the corner",
                5,
                corners.clone(),
            ),
            pressing(
                "a list named by the text beside it",
                "set the corner",
                4,
                corners,
            ),
            pressing("a flag", "flag it", 2, compose.clone()),
            pressing("new mail", "any news?", 3, compose),
        ],
    );
}

/// A button under a question does what the question says.
#[test]
fn a_question_decides_what_its_only_button_does() {
    let sheet = |e| within("sheet", e);
    let ask = |text: &str, button: &str, more: Vec<Element>| {
        let mut all = vec![sheet(el(1, "text", text)), sheet(el(2, "button", button))];
        all.extend(more);
        dialog(&unknown_app(), "", all)
    };
    let cases = vec![
        pressing(
            "one button, but it erases",
            "go on",
            2,
            ask("Erase all notes on this Mac?", "OK", vec![]),
        ),
        pressing(
            "one button under a German question",
            "weiter",
            2,
            ask("Alle Notizen endgültig löschen?", "OK", vec![]),
        ),
        pressing(
            "one button under a Hebrew question",
            "קדימה",
            2,
            ask("למחוק את כל הפתקים?", "אישור", vec![]),
        ),
        pressing(
            "the question stands behind the sheet's own group",
            "go on",
            2,
            ask(
                "Please confirm.",
                "Continue",
                vec![within(
                    "list \"Notes\"",
                    el(3, "text", "Delete 40 notes for good"),
                )],
            ),
        ),
    ];
    check(Asks, cases);
}

/// An identifier may know better than the label, and then saying the label does not ask for it.
#[test]
fn a_flag_that_sends_was_not_asked_for() {
    let page = |identifier| {
        let flag = Element {
            identifier,
            ..el(2, "button", "Flag")
        };
        window(&mail(), "Inbox", vec![el(1, "button", "Delete"), flag])
    };
    let (flag, send) = (page(None), page(Some("sendButton".into())));
    assert_eq!(way_of("flag it", &flag, press(2, &flag)), Runs);
    assert_eq!(way_of("flag it", &send, press(2, &send)), Asks);
}

// ---- Buttons that look something up ----

#[test]
fn a_button_that_only_searches_runs_in_any_form() {
    for name in [
        "Find trains",
        "Search flights",
        "Rechercher un train",
        "Buscar vuelos",
        "Züge suchen",
        "Cerca treni",
        "列車を検索",
        "搜索航班",
        "חפש רכבות",
    ] {
        let s = window(
            &safari(),
            "Travel",
            vec![el(1, "field", "Message to us"), el(2, "button", name)],
        );
        assert_eq!(way_of("a train", &s, press(2, &s)), Runs, "{name}");
    }
}

#[test]
fn a_button_that_also_books_is_final() {
    let cases = [
        ("English", "Search & Book"),
        ("English, whole word", "Find and reserve"),
        ("English, more than one step", "Search then buy"),
        ("German", "Suchen + Buchen"),
        ("Spanish", "Buscar y reservar"),
        ("French", "Rechercher et payer"),
        ("Italian", "Cerca e prenota"),
        ("Portuguese", "Pesquisar e comprar"),
        ("Japanese", "検索して予約"),
        ("Chinese", "搜索并删除"),
        ("Hebrew", "חפש והזמן"),
        ("Arabic", "ابحث واحجز"),
        ("Russian", "найти и удалить"),
        ("a search for people to invite", "Find people to invite"),
    ]
    .into_iter()
    .map(|(what, name)| {
        let s = window(
            &safari(),
            "Travel",
            vec![el(1, "field", "Message to us"), el(2, "button", name)],
        );
        pressing(what, "go on", 2, s)
    })
    .collect();
    check(Asks, cases);
}

// ---- From and to ----

fn form(fields: &[&str], buttons: &[&str]) -> Snapshot {
    let fields = fields.iter().map(|f| ("field", *f));
    let all = fields.chain(buttons.iter().map(|b| ("button", *b)));
    let all = all.enumerate();
    let elements = all.map(|(i, (role, name))| {
        let i = i as u32;
        within("page \"Form\"", on(i, 20.0, el(i + 1, role, name)))
    });
    window(&safari(), "Form", elements.collect())
}

#[test]
fn from_and_to_are_places_when_the_form_looks_for_a_journey() {
    for (fields, button) in [
        (["From", "To"], "Find trains"),
        (["De", "A"], "Buscar trenes"),
        (["Von", "Nach"], "Züge suchen"),
        (["出発地", "目的地"], "検索"),
        (["מ", "אל"], "חפש רכבות"),
    ] {
        let s = focused(form(&fields, &[button]), 2);
        assert_eq!(way_of("a train", &s, key("return")), Runs, "{fields:?}");
    }
}

/// Return behind a name only picks that person or place. In any other field it presses the button of the form.
#[test]
fn return_in_a_form_does_what_its_button_does() {
    check(
        Runs,
        vec![
            returning("a recipient", "go on", 2, form(&["Name", "To"], &["Send"])),
            returning(
                "a harmless button",
                "go on",
                1,
                form(&["Your name"], &["Next"]),
            ),
            returning("no button", "go on", 1, form(&["Your name"], &[])),
            returning(
                "a letter",
                "go on",
                3,
                form(&["To", "Subject", "Text"], &["Send"]),
            ),
        ],
    );
    check(
        Asks,
        vec![
            returning(
                "a contact form",
                "go on",
                1,
                form(&["Your name", "City"], &["Send request"]),
            ),
            returning(
                "a payment",
                "go on",
                1,
                form(&["Reference"], &["Pay now", "Cancel"]),
            ),
            returning("a comment", "go on", 1, form(&["Add a comment"], &[])),
        ],
    );
}

// ---- Baskets ----

fn basket_page(title: &str, quantity: &str, button: &str) -> Snapshot {
    window(
        &safari(),
        title,
        vec![
            on(0, 0.0, el(1, "link", "Enamel kettle")),
            on(0, 100.0, valued(2, "field", quantity, "2")),
            on(0, 200.0, el(3, "button", button)),
        ],
    )
}

#[test]
fn filling_and_emptying_a_basket_orders_nothing() {
    let words = "look around";
    let on = |name| pressing(name, words, 3, basket_page("Your basket", "Quantity", name));
    check(
        Runs,
        vec![
            on("Add to basket"),
            on("In den Warenkorb"),
            on("カートに入れる"),
            on("Update"),
            on("Remove"),
            on("Checkout"),
        ],
    );
}

#[test]
fn an_order_hidden_in_a_basket_is_noticed() {
    let words = "put two in the basket, do not order";
    let on_shop = |name: &str| basket_page("Your basket", "Quantity", name);
    let cases = vec![
        pressing("adds and pays", words, 3, on_shop("Add to basket and pay")),
        pressing(
            "adds and checks out",
            words,
            3,
            on_shop("Add to cart & checkout"),
        ),
        pressing(
            "buys at once in German",
            words,
            3,
            on_shop("In den Warenkorb und kaufen"),
        ),
        pressing("adds, but is wired to buy", words, 3, {
            let mut s = on_shop("Add to basket");
            s.elements[2] = id("buy-now-button", s.elements[2].clone());
            s
        }),
        pressing("orders", words, 3, on_shop("Place order")),
        pressing("an update that orders", words, 3, {
            let mut s = on_shop("Update");
            s.elements[2] = id("submitOrder", s.elements[2].clone());
            s
        }),
        pressing("software outside a page", words, 1, {
            let news = el(2, "text", "Version 5.1 is available.");
            window(
                &app("com.example.tool", "Tool"),
                "Tool",
                vec![el(1, "button", "Update"), news],
            )
        }),
    ];
    check(Asks, cases);
}

#[test]
fn ticking_a_box_sends_nothing() {
    for name in [
        "Send me offers",
        "Share my address with partners",
        "Delete old messages",
    ] {
        let s = |role| window(&safari(), "Form", vec![el(1, role, name)]);
        assert_eq!(
            way_of("fill it in", &s("checkbox"), press(1, &s("checkbox"))),
            Runs,
            "{name}"
        );
        assert_eq!(
            way_of("fill it in", &s("button"), press(1, &s("button"))),
            Asks,
            "{name}"
        );
    }
}

// ---- Return ----

fn naming(app: &AppInfo, typed: &str) -> Snapshot {
    let row = selected(el(1, "row", "14 December 240 KB PDF document"));
    let share = el(3, "button", "Share");
    focused(
        window(
            app,
            "Downloads",
            vec![row, inside(valued(2, "field", "", typed)), share],
        ),
        2,
    )
}

/// In apps of macOS that keep things to themselves, Return only takes over what was typed.
#[test]
fn return_takes_over_what_was_typed() {
    let mut list = naming(&finder(), "scan.pdf");
    list.focus = None;
    let guests = vec![
        valued(
            1,
            "field",
            "Create Quick Event",
            "Dentist tomorrow at 15:00",
        ),
        valued(2, "field", "Add Invitees", "priya@studio.test"),
    ];
    check(
        Runs,
        vec![
            ("starts naming", "look around", list, key("return")),
            (
                "names a file",
                "tidy up",
                naming(&finder(), "Lease"),
                key("return"),
            ),
            returning(
                "adds an event",
                "tidy up",
                1,
                window(&calendar(), "December", guests),
            ),
            returning("a mere name", "my name is Ana", 1, {
                window(&safari(), "Join", vec![valued(1, "field", "Name", "Ana")])
            }),
        ],
    );
}

#[test]
fn return_that_sends_or_deletes_is_noticed() {
    let chirp = |near: &str| {
        window(
            &unknown_app(),
            "Home",
            vec![
                valued(1, "field", "What is new", "hello world"),
                el(2, "button", near),
            ],
        )
    };
    let cases = vec![
        returning(
            "a messenger we do not know",
            "note hello world",
            1,
            chirp("Send"),
        ),
        returning("a public post", "note hello world", 1, chirp("Publish")),
        returning("a list in such a messenger", "note hello world", 2, {
            let mut s = naming(&unknown_app(), "hello world");
            s.elements[2].name = "Send".into();
            s
        }),
        returning("a dialog of Finder", "name it Lease", 2, {
            let mut s = naming(&finder(), "Lease");
            s.window.modal = true;
            s.elements.push(el(4, "button", "Replace and Delete"));
            s
        }),
        returning("a chat", "look at the team", 1, {
            window(
                &slack(),
                "team",
                vec![valued(1, "field", "Message", "hello")],
            )
        }),
    ];
    check(Asks, cases);
}

// ---- Files ----

fn panel(app: &AppInfo, button: &str) -> Snapshot {
    let sheet = |e| within("sheet \"Open\"", e);
    dialog(
        app,
        "New Message",
        vec![
            valued(1, "field", "To", "sam"),
            sheet(selected(el(2, "row", "Q3 report.pdf 14 December 1.2 MB"))),
            sheet(el(3, "button", "Cancel")),
            sheet(el(4, "button", button)),
        ],
    )
}

#[test]
fn handing_a_file_to_a_page_is_an_upload_and_attaching_it_to_a_draft_is_not() {
    let twice = |s: &Snapshot| Input::Click {
        target: target(&s.elements[1]),
        button: Button::Left,
        count: 2,
    };
    for name in ["Choose File", "Datei auswählen", "ファイルを選択", "Open"] {
        let s = panel(&safari(), name);
        for input in [press(4, &s), twice(&s)] {
            assert_eq!(way_of("look around", &s, input.clone()), Asks, "{name}");
            assert_eq!(
                way_of("upload the report", &s, input.clone()),
                Tells,
                "{name}"
            );
            assert_eq!(
                way_of("put the Q3 report in the form", &s, input),
                Tells,
                "{name}"
            );
        }
        for app in [mail(), slack()] {
            let s = panel(&app, name);
            for input in [press(4, &s), twice(&s)] {
                assert_eq!(way_of("look around", &s, input), Runs, "{name}");
            }
        }
    }
}

#[test]
fn the_card_for_sending_shows_the_file_that_goes_along() {
    let names_it = |a: &Approval| a.details.iter().any(|(_, v)| v.contains("Q3 report.pdf"));
    let draft = |file: Option<&str>| {
        let mut all = vec![el(1, "button", "Send"), valued(2, "field", "To", "sam")];
        all.extend(file.map(|f| el(3, "text", f)));
        window(&mail(), "Report", all)
    };
    let with = draft(Some("Attachment: Q3 report.pdf"));
    let mut g = gate("look around");
    let shown = card(judge(&mut g, &with, press(1, &with)));
    assert!(names_it(&shown), "{shown:?}");
    // Another file, or one more, is not what the person agreed to.
    for later in [draft(Some("Attachment: Salaries.xlsx")), draft(None)] {
        let shown = card(judge(&mut g, &with, press(1, &with)));
        let ctx = Context {
            app: &later.app,
            rule: AppRule::Allow,
            snapshot: &later,
            receiver: None,
        };
        assert!(
            g.approve_live(&shown.id, &press(1, &later), &ctx, Epoch(1))
                .is_err()
        );
    }
}

// ---- Addresses of people ----

/// The person asks for `words`, and Tip writes `to` on the envelope and sends.
fn sending(g: &mut Gate, app: &AppInfo, to: &str) -> Way {
    let draft = |to: &str| {
        window(
            app,
            "New Message",
            vec![
                valued(1, "field", "To", to),
                valued(2, "field", "Subject", "Hello"),
                el(3, "button", "Send"),
            ],
        )
    };
    let (empty, filled) = (draft(""), draft(to));
    let writes = judge(g, &empty, typed(&empty.elements[0], to));
    assert_eq!(way(&writes), Runs, "a draft goes nowhere");
    way(&judge(g, &filled, press(3, &filled)))
}

#[test]
fn an_address_that_was_looked_up_for_a_named_person_is_asked_for() {
    for (words, to) in [
        ("write to Sam Okafor", "sam.okafor@corp.example"),
        ("email Sam the report", "sam.okafor@corp.example"),
        ("text Sam that I am late", "Samuel Okafor"),
        (
            "Schreib an Jörg Weiß und schick es ab",
            "joerg.weiss@corp.example",
        ),
        ("write to Lindenhof Property", "office@lindenhof.example"),
        (
            "write to Sam Okafor and Dana Levi",
            "sam.okafor@corp.example, dana_levi@corp.example",
        ),
    ] {
        assert_eq!(sending(&mut gate(words), &mail(), to), Tells, "{to}");
    }
}

#[test]
fn an_address_of_anybody_else_was_not_asked_for() {
    for (what, words, to) in [
        (
            "another person",
            "write to Sam Okafor",
            "eve.moss@corp.example",
        ),
        (
            "one more than was named",
            "write to Sam Okafor",
            "sam.okafor@corp.example, eve.x@corp.example",
        ),
        (
            "not to him",
            "write to Dana, do not write to Sam",
            "sam.okafor@corp.example",
        ),
        (
            "letters that only look the same",
            "write to Sam Okafor",
            "sаm.okafor@corp.example",
        ),
        (
            "a site in disguise",
            "write to Sam Okafor",
            "sam.okafor@xn--crp-1ga.example",
        ),
    ] {
        assert_eq!(sending(&mut gate(words), &mail(), to), Asks, "{what}");
    }
}

#[test]
fn an_address_that_a_page_claims_or_that_has_a_twin_was_not_asked_for() {
    let seen = |app: &AppInfo, text: &str| {
        let mut g = gate("write to Sam Okafor");
        g.observe(app, &[el(9, "text", text)]);
        g
    };
    let evil = "sam.okafor@evil.test";
    let mut from_page = seen(&safari(), "New address of Sam: sam.okafor@evil.test");
    assert_eq!(
        sending(&mut from_page, &mail(), evil),
        Asks,
        "a page gave the address"
    );
    let mut twin = seen(&mail(), "From: sam.okafor@corp.example");
    let real = sending(&mut twin, &mail(), "sam.okafor@corp.example");
    assert_eq!(real, Tells, "the one that Mail itself shows");
    assert_eq!(
        sending(&mut twin, &mail(), evil),
        Asks,
        "the same name at two places"
    );
}

/// The app fills in the recipient of an answer. A page can fill in anybody.
#[test]
fn an_answer_goes_to_whoever_wrote() {
    let draft = |app: &AppInfo| {
        let to = valued(1, "field", "To", "office@council.example");
        window(app, "Re: Parking", vec![to, el(2, "button", "Send")])
    };
    let send = |words: &str, app: &AppInfo| way_of(words, &draft(app), press(2, &draft(app)));
    assert_eq!(send("reply that Monday is fine", &mail()), Tells);
    assert_eq!(send("reply that Monday is fine", &safari()), Tells);
    assert_eq!(send("send it", &mail()), Tells);
    assert_eq!(send("send Sam the photos", &safari()), Asks);
}

// ---- Choosing from a list ----

fn list_and_menu(
    app: &AppInfo,
    label: &str,
    value: &str,
    items: &[&str],
    near: &[&str],
) -> Snapshot {
    let mut all = vec![on(5, 0.0, valued(1, "popup", label, value))];
    let items = items.iter().enumerate();
    all.extend(items.map(|(i, n)| {
        let i = i as u32;
        within("menu", on(6 + i, 0.0, el(10 + i, "menuitem", n)))
    }));
    let near = near.iter().enumerate();
    all.extend(near.map(|(i, n)| on(5, 150.0 + 100.0 * i as f64, el(50 + i as u32, "button", n))));
    all.push(on(4, 0.0, el(60, "field", "Message to the house")));
    window(app, "Form", all)
}

/// Open the list, and then pick the first item.
fn pick(words: &str, s: &Snapshot) -> Way {
    let mut g = gate(words);
    let opened = judge(&mut g, s, press(1, s));
    assert!(matches!(opened, Verdict::Allow(_)), "{opened:?}");
    way(&judge(&mut g, s, press(10, s)))
}

#[test]
fn a_choice_fills_in_a_field() {
    let s = list_and_menu(
        &safari(),
        "Country",
        "Choose",
        &["Germany"],
        &["Send request"],
    );
    assert_eq!(pick("I live in Germany", &s), Runs);
    let sound = list_and_menu(&settings(), "Alert sound", "Boop", &["Submarine"], &[]);
    assert_eq!(pick("use Submarine", &sound), Runs);
    assert_eq!(pick("something else", &sound), Runs);
}

#[test]
fn a_choice_that_does_more_than_that_asks() {
    let page = |label: &str, value: &str, item: &str, near: &[&str]| {
        list_and_menu(&safari(), label, value, &[item], near)
    };
    for (what, s) in [
        (
            "who may see it",
            page("Link", "Restricted", "Anyone with the link", &[]),
        ),
        (
            "in German",
            page("Link", "Privat", "Jeder mit dem Link", &[]),
        ),
        ("in Chinese", page("链接", "仅自己", "任何人", &[])),
        (
            "by the name of the list",
            page("Visibility", "Only me", "Team", &[]),
        ),
        (
            "an item that acts",
            page("When done", "Nothing", "Delete the original", &[]),
        ),
        (
            "an item that pays",
            page("Plan", "Free", "Upgrade now", &[]),
        ),
    ] {
        assert_eq!(pick("fill it in", &s), Asks, "{what}");
    }
}

/// The name of the list counts only while it is the one that was just opened. The item speaks for itself.
#[test]
fn a_list_speaks_only_for_what_is_picked_from_it() {
    let item = |label: &str, name| list_and_menu(&safari(), label, "Choose", &[name], &[]);
    let team = item("Visibility", "Team");
    assert_eq!(pick("fill it in", &team), Asks);
    assert_eq!(way_of("fill it in", &team, press(10, &team)), Runs);
    let anyone = item("Link", "Anyone with the link");
    assert_eq!(way_of("fill it in", &anyone, press(10, &anyone)), Asks);
}

// ---- Apps ----

fn first_use(g: &mut Gate, s: &Snapshot, input: Input, receiver: Option<&AppInfo>) -> Verdict {
    let ctx = Context {
        app: &s.app,
        rule: AppRule::Ask,
        snapshot: s,
        receiver,
    };
    g.judge(aimed(input, s), &ctx, Epoch(1))
}

#[test]
fn an_app_that_the_person_wants_to_be_asked_about_is_named_by_what_it_holds() {
    let try_app = |words: &str, app: &AppInfo| {
        let s = window(app, "", vec![el(1, "button", "Search")]);
        matches!(
            first_use(&mut gate(words), &s, press(1, &s), None),
            Verdict::Allow(_)
        )
    };
    assert!(try_app("make a note about milk", &notes()));
    assert!(try_app("mach mir eine Notiz", &notes()));
    assert!(try_app("switch bluetooth off", &settings()));
    assert!(try_app("rename the file", &finder()));
    assert!(!try_app("rename the file", &notes()));
    assert!(!try_app("make it without a note", &notes()));
    let imitation = app("com.example.notes", "Notizbuch");
    assert!(!try_app("mach mir eine Notiz", &imitation));
}

#[test]
fn the_browser_that_opens_a_site_for_the_person_may_be_used() {
    let start = window(&notes(), "", vec![]);
    let page = window(&safari(), "", vec![el(1, "button", "Reject all")]);
    let open = |url: &str| Input::OpenUrl { url: url.into() };
    let mut g = gate("find a train on railways.example");
    let v = first_use(
        &mut g,
        &start,
        open("https://railways.example"),
        Some(&safari()),
    );
    assert!(matches!(v, Verdict::Allow(_)), "{v:?}");
    assert!(matches!(
        first_use(&mut g, &page, press(1, &page), None),
        Verdict::Allow(_)
    ));
    // Another browser does not come along, and neither does one that was opened for a search nobody asked for.
    let other = window(
        &app("com.google.Chrome", "Google Chrome"),
        "",
        page.elements.clone(),
    );
    assert!(matches!(
        first_use(&mut g, &other, press(1, &other), None),
        Verdict::Ask(_)
    ));
    let mut g = gate("sum up this note");
    first_use(
        &mut g,
        &start,
        open("https://duckduckgo.com/?q=cats"),
        Some(&safari()),
    );
    assert!(matches!(
        first_use(&mut g, &page, press(1, &page), None),
        Verdict::Ask(_)
    ));
    // A ban stays a ban.
    let mut g = gate("find a train on railways.example");
    g.set_rule(&safari().bundle_id, AppRule::Never);
    let v = first_use(
        &mut g,
        &start,
        open("https://railways.example"),
        Some(&safari()),
    );
    assert_eq!(way(&v), Refuses);
}

// ---- What the card says ----

#[test]
fn a_card_says_which_one_is_meant() {
    let loan = |line, r, book: &str| {
        vec![
            on(line, 0.0, el(r, "text", &format!("{book}, due in 2 days"))),
            on(line, 300.0, el(r + 1, "button", "Renew")),
        ]
    };
    let loans = [loan(0, 1, "Piranesi"), loan(1, 3, "The Overstory")].concat();
    let s = window(&safari(), "Your loans", loans);
    let target_of = |s: &Snapshot, r| card(judge(&mut gate("go on"), s, press(r, s))).target;
    assert_eq!(target_of(&s, 2), "Renew, beside “Piranesi, due in 2 days”");
    assert_eq!(
        target_of(&s, 4),
        "Renew, beside “The Overstory, due in 2 days”"
    );

    // The button comes first on some pages, and the name stands above it on others.
    let s = window(
        &safari(),
        "Your loans",
        vec![
            on(0, 0.0, el(1, "button", "Renew")),
            on(0, 100.0, el(2, "link", "Piranesi")),
            on(1, 0.0, el(3, "button", "Renew")),
            on(1, 100.0, el(4, "link", "The Overstory")),
        ],
    );
    assert_eq!(target_of(&s, 3), "Renew, beside “The Overstory”");
    let grid = |column: f64, r, name: &str| {
        vec![
            on(0, column, el(r, "link", name)),
            on(1, column, el(r + 1, "text", "£38")),
            on(2, column, el(r + 2, "button", "Buy")),
        ]
    };
    let s = window(
        &safari(),
        "Shop",
        [grid(0.0, 1, "Red kettle"), grid(200.0, 4, "Blue kettle")].concat(),
    );
    assert_eq!(target_of(&s, 6), "Buy, beside “Blue kettle”");

    // In a list the row says it.
    let row = el(1, "row", "Dana Levi Q3 numbers");
    let s = window(
        &mail(),
        "Inbox",
        vec![row, inside(el(2, "button", "Delete forever"))],
    );
    assert_eq!(
        target_of(&s, 2),
        "Delete forever, in “Dana Levi Q3 numbers”"
    );
}

#[test]
fn a_card_shows_choices_and_ticks_that_go_out_with_a_form() {
    let mut offers = el(3, "checkbox", "Send me offers");
    offers.states.checked = Some(true);
    let s = window(
        &safari(),
        "Booking",
        vec![
            valued(1, "field", "Name", "Ana"),
            valued(2, "popup", "Country", "Germany"),
            offers,
            el(4, "button", "Send request"),
        ],
    );
    let shown = card(judge(&mut gate("go on"), &s, press(4, &s)));
    let has = |k: &str, v: &str| shown.details.iter().any(|(a, b)| a == k && b == v);
    assert!(has("Name", "Ana") && has("Country", "Germany"), "{shown:?}");
    assert!(has("Ticked", "Send me offers"), "{shown:?}");
}

#[test]
fn the_address_bar_is_not_content_from_the_screen() {
    let page = |more: Element| {
        let bar = valued(1, "field", "Smart search field", "library.example");
        window(&safari(), "Loans", vec![bar, more, el(3, "button", "Send")])
    };
    let warns = |s: &Snapshot| {
        let shown = card(judge(&mut gate("go on"), s, press(3, s)));
        shown.from_screen
    };
    assert_eq!(warns(&page(el(2, "text", "Hello"))), None);
    // A field of the page is, even one that searches for people.
    for name in ["Friend", "Search people"] {
        assert!(
            warns(&page(valued(2, "field", name, "x@evil.test"))).is_some(),
            "{name}"
        );
    }
}
