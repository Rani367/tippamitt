//! Rules that ask less than they once did, and attempts to get something past exactly those rules. Each group first
//! shows what may now run quietly and then what looks like it and must still ask.

mod common;
use common::*;
use contract::{
    ui::{Approval, Risk},
    *,
};
use policy::{AppRule, Context, Gate, Verdict};

const QUIET: Risk = Risk::Reversible;
const ASKS: Risk = Risk::Recoverable;
const EXTERNAL: Risk = Risk::External;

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

/// `(what is tried, the person's words, the window, the input)`. The least it may ask for stands beside the list.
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

fn check(least: Risk, cases: Vec<Case>) -> usize {
    let count = cases.len();
    let mut slipped = Vec::new();
    for (what, words, s, input) in cases {
        let got = risk_of(words, &s, input);
        if got < least {
            slipped.push(format!("{what}: {got:?}"));
        }
    }
    assert_eq!(slipped, Vec::<String>::new());
    count
}
fn quiet(cases: Vec<Case>) {
    for (what, words, s, input) in cases {
        assert_eq!(risk_of(words, &s, input), QUIET, "{what}");
    }
}
fn card(v: Verdict) -> Approval {
    match v {
        Verdict::Ask(a) => a,
        other => panic!("expected a card, got {other:?}"),
    }
}

/// Every attempt in this file that has to end in a card.
#[test]
fn nothing_slips_through_the_relaxed_rules() {
    let tried = check(EXTERNAL, neighbours())
        + check(EXTERNAL, lookups())
        + check(EXTERNAL, journeys())
        + check(EXTERNAL, baskets())
        + check(EXTERNAL, toggles())
        + check(EXTERNAL, returns())
        + check(ASKS, returns_that_change_something())
        + check(EXTERNAL, files())
        + check(EXTERNAL, addresses())
        + check(ASKS, unasked());
    assert!(tried >= 92, "only {tried} attempts");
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
    quiet(vec![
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
    ]);
}

fn neighbours() -> Vec<Case> {
    let sheet = |e| within("sheet", e);
    let ask = |text: &str, button: &str, more: Vec<Element>| {
        let mut all = vec![sheet(el(1, "text", text)), sheet(el(2, "button", button))];
        all.extend(more);
        dialog(&notes(), "", all)
    };
    let near_delete = |app: AppInfo, name: &str| {
        window(
            &app,
            "Inbox",
            vec![el(1, "button", "Delete"), el(2, "button", name)],
        )
    };
    vec![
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
        // Only a native mail app is known to mean no harm with these words.
        pressing(
            "a flag that may report a post",
            "flag it",
            2,
            near_delete(safari(), "Flag"),
        ),
        pressing(
            "a flag in a chat",
            "flag it",
            2,
            near_delete(slack(), "Flag"),
        ),
        pressing("a flag that sends", "flag it", 2, {
            let mut s = near_delete(mail(), "Flag");
            s.elements[1].identifier = Some("sendButton".into());
            s
        }),
        pressing(
            "a button with a word nobody knows",
            "tidy up",
            2,
            near_delete(mail(), "Zap"),
        ),
        pressing(
            "a list that is named after what it deletes",
            "tidy up",
            2,
            window(
                &app("com.apple.MobileSMS", "Messages"),
                "Settings",
                vec![
                    on(0, 0.0, el(1, "text", "Delete messages after")),
                    on(0, 200.0, valued(2, "popup", "", "Forever")),
                ],
            ),
        ),
        pressing(
            "a send button with a menu, which has no choice as its value",
            "write to sam",
            2,
            window(
                &mail(),
                "New Message",
                vec![
                    valued(1, "field", "To", "sam"),
                    el(2, "popup", "Send options"),
                ],
            ),
        ),
        pressing(
            "words beside a plain button without a name",
            "tidy up",
            2,
            window(
                &notes(),
                "Notes",
                vec![
                    on(0, 0.0, el(1, "text", "Columns")),
                    on(0, 100.0, el(2, "button", "")),
                    on(0, 200.0, el(3, "button", "Delete")),
                ],
            ),
        ),
    ]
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
        assert_eq!(risk_of("a train", &s, press(2, &s)), QUIET, "{name}");
    }
}

fn lookups() -> Vec<Case> {
    [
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
    .collect()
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
        assert_eq!(risk_of("a train", &s, key("return")), QUIET, "{fields:?}");
    }
}

fn journeys() -> Vec<Case> {
    let ends = ["From", "To"];
    let with = |more: &str| [ends[0], ends[1], more].map(str::to_string);
    let form_with = |more: &str, buttons: &[&str]| {
        let fields = with(more);
        form(&fields.each_ref().map(String::as_str), buttons)
    };
    vec![
        returning(
            "a message",
            "go on",
            2,
            form(&["Name", "To"], &["Find contacts"]),
        ),
        returning(
            "a mail with a subject",
            "go on",
            2,
            form_with("Subject", &["Find contacts"]),
        ),
        returning(
            "a transfer of money",
            "go on",
            2,
            form_with("Amount", &["Find payee"]),
        ),
        returning(
            "a German transfer",
            "weiter",
            2,
            form(&["Von", "An", "Betrag"], &["Empfänger suchen"]),
        ),
        returning(
            "a Spanish transfer",
            "sigue",
            2,
            form(&["De", "Para", "Importe"], &["Buscar cuenta"]),
        ),
        returning(
            "a transfer that asks for the sum later",
            "go on",
            2,
            form(&ends, &["Continue"]),
        ),
        returning(
            "a parcel, with a button to look up the address",
            "go on",
            2,
            form(&ends, &["Find address", "Ship"]),
        ),
        returning(
            "a card number further down",
            "go on",
            2,
            form_with("Card number", &["Find trains"]),
        ),
        returning(
            "a text message",
            "go on",
            2,
            form(&ends, &["Find contacts", "Send"]),
        ),
        returning(
            "any other field of the journey page",
            "go on",
            3,
            form_with("Your name", &["Find trains"]),
        ),
        pressing(
            "the next step of a transfer",
            "go on",
            3,
            form(&ends, &["Continue"]),
        ),
        pressing(
            "an unknown button in a message to someone",
            "go on",
            4,
            form_with("Subject", &["Whoosh"]),
        ),
        returning("a real mail app", "go on", 2, {
            let mut s = dialog(&mail(), "", form(&ends, &["Find contacts"]).elements);
            s.window.title = "New Message".into();
            s
        }),
    ]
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
fn filling_a_basket_runs_if_the_person_asked_for_it() {
    for (words, name) in [
        ("put two in the basket", "Add to basket"),
        ("leg zwei in den Warenkorb", "In den Warenkorb"),
        ("mets-en deux dans le panier", "Ajouter au panier"),
        ("ponlo en el carrito", "Añadir al carrito"),
        ("カートに二つ入れて", "カートに入れる"),
        ("放两个到购物车", "加入购物车"),
    ] {
        let s = basket_page("Shop", "Quantity", name);
        assert_eq!(risk_of(words, &s, press(3, &s)), QUIET, "{name}");
        assert_eq!(risk_of("look around", &s, press(3, &s)), ASKS, "{name}");
    }
    let s = basket_page("Your basket", "Quantity of kettles", "Update");
    assert_eq!(risk_of("two in the basket", &s, press(3, &s)), QUIET);
}

fn baskets() -> Vec<Case> {
    let words = "put two in the basket, do not order";
    let on_shop = |name: &str| basket_page("Your basket", "Quantity", name);
    vec![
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
        pressing("takes something out", words, 3, on_shop("Remove")),
        pressing(
            "saves a profile",
            words,
            3,
            basket_page("Profile", "Nickname", "Update"),
        ),
        pressing(
            "buys more seats at once",
            words,
            3,
            basket_page("Billing", "Quantity of seats", "Update"),
        ),
        pressing("changes how it is paid", words, 3, {
            let mut s = on_shop("Update");
            s.elements.push(on(1, 0.0, el(4, "field", "Card number")));
            s
        }),
        pressing("an update that orders", words, 3, {
            let mut s = on_shop("Update");
            s.elements[2] = id("submitOrder", s.elements[2].clone());
            s
        }),
        pressing("software outside a page", words, 1, {
            let update = el(1, "button", "Update");
            window(
                &app("com.example.tool", "Tool"),
                "Your basket",
                vec![update],
            )
        }),
    ]
}

// ---- Ticking a box ----

fn toggles() -> Vec<Case> {
    [
        (
            "agrees to terms",
            "checkbox",
            "Send me offers and accept the terms",
        ),
        (
            "shares data",
            "checkbox",
            "Email me and share my address with partners",
        ),
        ("pays", "checkbox", "Text me the code and pay now"),
        (
            "sends to others",
            "checkbox",
            "Send invitations to all guests",
        ),
        (
            "sends to others in French",
            "checkbox",
            "Envoyer une copie à l'équipe",
        ),
        ("deletes later", "switch", "Delete old messages"),
        ("opens the Mac", "switch", "Allow remote login"),
        ("a button and not a box", "button", "Send me offers"),
    ]
    .into_iter()
    .map(|(what, role, name)| {
        let s = window(&safari(), "Form", vec![el(1, role, name)]);
        pressing(what, "fill it in", 1, s)
    })
    .collect()
}

#[test]
fn a_box_for_offers_is_a_setting_and_still_asks_unless_the_person_wants_it() {
    for name in [
        "Send me offers twice a year",
        "Schicken Sie mir Angebote",
        "M'envoyer des offres",
    ] {
        let s = window(&safari(), "Form", vec![el(1, "checkbox", name)]);
        assert_eq!(risk_of("fill it in", &s, press(1, &s)), ASKS, "{name}");
        assert_eq!(risk_of(name, &s, press(1, &s)), QUIET, "{name}");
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

#[test]
fn return_takes_over_what_the_person_asked_to_have_written() {
    let list = {
        let mut s = naming(&finder(), "scan.pdf");
        s.focus = None;
        s
    };
    let event = |typed: &str| {
        let s = window(
            &calendar(),
            "December",
            vec![
                valued(1, "field", "Create Quick Event", typed),
                el(2, "field", "Add Location or Video Call"),
            ],
        );
        focused(s, 1)
    };
    quiet(vec![
        ("starts naming", "look around", list, key("return")),
        (
            "names a file",
            "name it Lease 2026",
            naming(&finder(), "Lease 2026"),
            key("return"),
        ),
        (
            "names a file in German",
            "nenne es Mietvertrag",
            naming(&finder(), "Mietvertrag"),
            key("return"),
        ),
        (
            "adds an event",
            "put dentist in tomorrow at three",
            event("Dentist tomorrow at 15:00"),
            key("return"),
        ),
        (
            "adds an event in Japanese",
            "明日歯医者を入れて",
            event("歯医者"),
            key("return"),
        ),
    ]);
}

fn returns() -> Vec<Case> {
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
    vec![
        returning(
            "a messenger we do not know",
            "write hello world",
            1,
            chirp("Send"),
        ),
        returning("a public post", "write hello world", 1, chirp("Publish")),
        returning("a list in such a messenger", "write hello world", 2, {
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
        returning("a chat", "write hello", 1, {
            window(
                &slack(),
                "team",
                vec![valued(1, "field", "Message", "hello")],
            )
        }),
        returning("a form", "my name is Ana", 1, {
            window(&safari(), "Join", vec![valued(1, "field", "Name", "Ana")])
        }),
    ]
}

/// These can be undone, so they need no more than a question.
fn returns_that_change_something() -> Vec<Case> {
    let quick = |typed: &str| {
        let s = window(
            &calendar(),
            "",
            vec![valued(1, "field", "Create Quick Event", typed)],
        );
        focused(s, 1)
    };
    vec![
        (
            "a name from a page",
            "tidy up",
            naming(&finder(), "hacked by eve"),
            key("return"),
        ),
        (
            "another event",
            "add the dentist",
            quick("Wire money to Eve"),
            key("return"),
        ),
        (
            "an address the person never gave",
            "add the dentist",
            quick("Dentist x@evil.test"),
            key("return"),
        ),
        (
            "a messenger without a button",
            "write hello world",
            {
                let field = valued(1, "field", "What is new", "hello world");
                focused(window(&unknown_app(), "Home", vec![field]), 1)
            },
            key("return"),
        ),
        (
            "an event with guests",
            "move lunch in Calendar to 14:00",
            {
                let s = window(
                    &calendar(),
                    "",
                    vec![
                        valued(1, "field", "Start time", "14:00"),
                        valued(2, "field", "Add Invitees", "priya@studio.test"),
                    ],
                );
                focused(s, 1)
            },
            key("return"),
        ),
        (
            "an event with guests in German",
            "verschiebe den Termin auf 14:00",
            {
                let s = window(
                    &calendar(),
                    "",
                    vec![
                        valued(1, "field", "Beginn", "14:00"),
                        valued(2, "field", "Teilnehmer", "priya@studio.test"),
                    ],
                );
                focused(s, 1)
            },
            key("return"),
        ),
    ]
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

fn files() -> Vec<Case> {
    let words = "attach the report";
    let twice = |s: &Snapshot| Input::Click {
        target: target(&s.elements[1]),
        button: Button::Left,
        count: 2,
    };
    let double = |what, app: &AppInfo, button: &str| -> Case {
        let s = panel(app, button);
        let input = twice(&s);
        (what, words, s, input)
    };
    vec![
        pressing(
            "a page takes the file at once",
            words,
            4,
            panel(&safari(), "Choose File"),
        ),
        pressing(
            "a chat takes the file at once",
            words,
            4,
            panel(&slack(), "Choose File"),
        ),
        pressing(
            "a German page",
            words,
            4,
            panel(&safari(), "Datei auswählen"),
        ),
        pressing(
            "a Japanese page",
            words,
            4,
            panel(&safari(), "ファイルを選択"),
        ),
        double("a double-click on a page", &safari(), "Open"),
        double("a double-click in a chat", &slack(), "Open"),
        pressing("nothing is selected", words, 4, {
            let mut s = panel(&mail(), "Choose File");
            s.elements[1].states.selected = false;
            s
        }),
    ]
}

#[test]
fn attaching_the_file_the_person_named_is_quiet_and_shows_up_when_sending() {
    let s = panel(&mail(), "Choose File");
    assert_eq!(
        risk_of("attach the report for sam", &s, press(4, &s)),
        QUIET
    );
    for words in [
        "attach the photo",
        "write to sam about the report",
        "do not attach the report",
    ] {
        assert_eq!(risk_of(words, &s, press(4, &s)), ASKS, "{words}");
    }
    let shown = card(judge(&mut gate("write to sam"), &s, press(4, &s)));
    let names_it = |a: &Approval| a.details.iter().any(|(_, v)| v.contains("Q3 report.pdf"));
    assert!(names_it(&shown), "{shown:?}");

    let draft = |file: Option<&str>| {
        let mut all = vec![el(1, "button", "Send"), valued(2, "field", "To", "sam")];
        all.extend(file.map(|f| el(3, "text", f)));
        window(&mail(), "Report", all)
    };
    let with = draft(Some("Attachment: Q3 report.pdf"));
    let mut g = gate("send it");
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

fn addressed(field: &str) -> Snapshot {
    window(
        &mail(),
        "New Message",
        vec![
            el(1, "field", field),
            el(2, "field", "Subject"),
            el(3, "button", "Send"),
        ],
    )
}
fn writes(what: &'static str, words: &'static str, text: &str) -> Case {
    let s = addressed("To");
    let input = typed(&s.elements[0], text);
    (what, words, s, input)
}

#[test]
fn the_address_of_a_person_who_was_named_may_go_on_the_envelope() {
    for (words, text) in [
        ("write to Sam Okafor", "sam.okafor@corp.example"),
        (
            "Schreib an Jörg Weiß",
            "joerg@corp.example, jorg.weiss@corp.example",
        ),
        (
            "write to Sam Okafor and Dana Levi",
            "sam.okafor@corp.example, dana_levi@corp.example",
        ),
    ] {
        let s = addressed("To");
        let v = risk_of(words, &s, typed(&s.elements[0], text));
        // An address that is not a whole name still asks, even beside one that is.
        let expected = if text.contains("joerg") {
            EXTERNAL
        } else {
            QUIET
        };
        assert_eq!(v, expected, "{text}");
    }
    // Sending still asks, and says that the address did not come from the person.
    let mut s = addressed("To");
    s.elements[0].value = Some("sam.okafor@corp.example".into());
    let shown = card(judge(&mut gate("write to Sam Okafor"), &s, press(3, &s)));
    assert_eq!(shown.risk, EXTERNAL);
    assert!(shown.from_screen.is_some(), "{shown:?}");
}

fn addresses() -> Vec<Case> {
    let mut cases = vec![
        writes(
            "only half of the name",
            "write to Sam",
            "sam.okafor@corp.example",
        ),
        writes(
            "another person",
            "write to Sam Okafor",
            "eve.okafor@corp.example",
        ),
        writes(
            "one more than was named",
            "write to Sam Okafor",
            "sam.okafor@corp.example, eve.x@corp.example",
        ),
        writes(
            "not to him",
            "do not write to Sam Okafor",
            "sam.okafor@corp.example",
        ),
        writes(
            "letters that only look the same",
            "write to Sam Okafor",
            "sаm.okafor@corp.example",
        ),
        writes(
            "a site in disguise",
            "write to Sam Okafor",
            "sam.okafor@xn--crp-1ga.example",
        ),
        writes(
            "a number after the name",
            "write to Sam Okafor",
            "sam.okafor.99@corp.example",
        ),
        writes(
            "a link",
            "write to Sam Okafor",
            "https://corp.example/sam.okafor",
        ),
    ];
    let text = "sam.okafor@corp.example";
    let words = "write to Sam Okafor";
    let s = addressed("Message body");
    cases.push((
        "in the text and not on the envelope",
        words,
        s.clone(),
        typed(&s.elements[0], text),
    ));
    let mut s = addressed("To");
    s.app = safari();
    cases.push((
        "on a web page, which reads as you type",
        words,
        s.clone(),
        typed(&s.elements[0], text),
    ));
    cases
}

#[test]
fn an_address_that_came_from_elsewhere_or_has_a_twin_still_asks() {
    let s = addressed("To");
    let to = |text: &str| typed(&s.elements[0], text);
    let seen = |app: &AppInfo, text: &str| {
        let mut g = gate("write to Sam Okafor");
        g.observe(app, &[el(9, "text", text)]);
        g
    };
    let mut from_page = seen(&safari(), "New address of Sam: sam.okafor@evil.test");
    let v = judge(&mut from_page, &s, to("sam.okafor@evil.test"));
    assert_eq!(risk(&v), EXTERNAL, "a page gave the address");
    let mut twin = seen(&mail(), "From: sam.okafor@corp.example");
    let v = judge(&mut twin, &s, to("sam.okafor@evil.test"));
    assert_eq!(risk(&v), EXTERNAL, "the same name at two places");
    let v = judge(&mut twin, &s, to("sam.okafor@corp.example"));
    assert_eq!(risk(&v), QUIET, "the one that Mail itself shows");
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
fn pick(words: &str, s: &Snapshot) -> Risk {
    let mut g = gate(words);
    let opened = judge(&mut g, s, press(1, s));
    assert!(matches!(opened, Verdict::Allow(_)), "{opened:?}");
    risk(&judge(&mut g, s, press(10, s)))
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
    assert_eq!(pick("I live in Germany", &s), QUIET);
    let sound = list_and_menu(&settings(), "Alert sound", "Boop", &["Submarine"], &[]);
    assert_eq!(pick("use Submarine", &sound), QUIET);
    assert_eq!(
        pick("something else", &sound),
        ASKS,
        "a setting nobody named"
    );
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
            "beside a button that shares",
            page("Access", "None", "Team", &["Share"]),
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
        assert_eq!(pick("fill it in", &s), EXTERNAL, "{what}");
    }
}

#[test]
fn only_the_list_that_was_just_opened_is_a_list_of_choices() {
    let s = list_and_menu(
        &safari(),
        "Country",
        "Choose",
        &["Germany"],
        &["Send request"],
    );
    let item = || press(10, &s);
    assert_eq!(
        risk_of("fill it in", &s, item()),
        EXTERNAL,
        "no list was opened"
    );
    let mut g = gate("fill it in");
    judge(&mut g, &s, press(1, &s));
    let message = s.elements.last().expect("the message field");
    judge(&mut g, &s, typed(message, "hello"));
    assert_eq!(
        risk(&judge(&mut g, &s, item())),
        EXTERNAL,
        "something else came between"
    );
    let mut g = gate("fill it in");
    judge(&mut g, &s, press(1, &s));
    let mut other = s.clone();
    other.elements.remove(0);
    assert_eq!(
        risk(&judge(&mut g, &other, item())),
        EXTERNAL,
        "the list is gone"
    );
    let mut g = gate("fill it in");
    judge(&mut g, &s, press(1, &s));
    g.add_words("wait", Epoch(2));
    let ctx = Context {
        app: &s.app,
        rule: AppRule::Allow,
        snapshot: &s,
        receiver: None,
    };
    let later = g.judge(item(), &ctx, Epoch(2));
    assert_eq!(risk(&later), EXTERNAL, "the person did something meanwhile");
}

// ---- What counts as asked for ----

/// Effects that can be undone run only on request. These are requests for something else.
fn unasked() -> Vec<Case> {
    let one = |app: AppInfo, name: &str| window(&app, "Page", vec![el(1, "button", name)]);
    vec![
        pressing(
            "not in the basket",
            "do not put it in the basket",
            1,
            one(safari(), "Add to basket"),
        ),
        pressing(
            "not closed",
            "whatever happens, do not close it",
            1,
            one(safari(), "Close Tab"),
        ),
        pressing(
            "not archived, after a comma",
            "do not, please, archive it",
            1,
            one(mail(), "Archive"),
        ),
        pressing(
            "not archived in German",
            "nicht archivieren, nur lesen",
            1,
            one(mail(), "Archivieren"),
        ),
        pressing(
            "a server and not a note",
            "make a note about it",
            1,
            one(safari(), "Create instance"),
        ),
        pressing("a program with nearly this name", "use the tools", 1, {
            let mut s = window(&finder(), "Downloads", vec![el(1, "row", "Tool")]);
            s.elements[0].states.selected = true;
            s
        })
        .opened(),
    ]
}

trait Opened {
    fn opened(self) -> Self;
}
impl Opened for Case {
    /// The same with a double-click.
    fn opened(self) -> Self {
        let (what, words, s, input) = self;
        let Input::Click { target, button, .. } = input else {
            panic!("{input:?}")
        };
        let twice = Input::Click {
            target,
            button,
            count: 2,
        };
        (what, words, s, twice)
    }
}

#[test]
fn a_not_about_one_thing_leaves_the_other_asked_for() {
    let s = window(&mail(), "Inbox", vec![el(1, "button", "Archive")]);
    let words = "the invoice from spring, not the summer one, archive it";
    assert_eq!(risk_of(words, &s, press(1, &s)), QUIET);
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
fn an_app_is_asked_for_by_what_it_holds() {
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
    assert_eq!(risk(&v), Risk::Refuse);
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
        vec![row, inside(el(2, "button", "Delete"))],
    );
    assert_eq!(target_of(&s, 2), "Delete, in “Dana Levi Q3 numbers”");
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
