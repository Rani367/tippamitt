//! Rules that depend on more than the window in front: where the task began, which app opens a link, what the agent
//! has typed so far, and what Accessibility confirms about a place found by sight.

mod common;
use common::*;
use contract::{ui::Risk, *};
use policy::{AppRule, Context, Gate, Verdict, leads_to};

fn judge_as(g: &mut Gate, s: &Snapshot, input: Input, rule: AppRule) -> Verdict {
    let ctx = Context {
        app: &s.app,
        rule,
        snapshot: s,
        receiver: None,
    };
    g.judge(aimed(input, s), &ctx, Epoch(1))
}

fn judge_opening(g: &mut Gate, s: &Snapshot, input: Input, receiver: &AppInfo) -> Verdict {
    let ctx = Context {
        app: &s.app,
        rule: AppRule::Allow,
        snapshot: s,
        receiver: Some(receiver),
    };
    g.judge(input, &ctx, Epoch(1))
}

fn open(url: &str) -> Input {
    Input::OpenUrl { url: url.into() }
}

fn card(v: Verdict) -> contract::ui::Approval {
    match v {
        Verdict::Ask(a) => a,
        other => panic!("expected a card, got {other:?}"),
    }
}

// ---- The app in front when the request began ----

#[test]
fn the_app_in_front_at_the_start_counts_as_named() {
    let s = window(&notes(), "Note", vec![el(1, "button", "Bold")]);
    let bold = || click(&s.elements[0]);
    let mut g = gate("make it bold");
    g.started_in(&notes());
    assert!(matches!(
        judge_as(&mut g, &s, bold(), AppRule::Ask),
        Verdict::Allow(_)
    ));
    // Another app does not, and neither does the same app in the next task.
    let other = window(&safari(), "Shop", vec![el(1, "button", "Bold")]);
    assert!(matches!(
        judge_as(&mut g, &other, bold(), AppRule::Ask),
        Verdict::Ask(_)
    ));
    g.begin_task("make it bold", Epoch(1));
    assert!(matches!(
        judge_as(&mut g, &s, bold(), AppRule::Ask),
        Verdict::Ask(_)
    ));
}

#[test]
fn being_in_front_never_lifts_a_ban_or_a_card() {
    let s = window(&notes(), "Note", vec![el(1, "button", "Delete")]);
    let mut g = gate("tidy up");
    g.started_in(&notes());
    let v = judge_as(&mut g, &s, click(&s.elements[0]), AppRule::Never);
    assert_eq!(risk(&v), Risk::Refuse);
    g.set_rule("com.apple.Notes", AppRule::Never);
    let v = judge_as(&mut g, &s, click(&s.elements[0]), AppRule::Ask);
    assert_eq!(risk(&v), Risk::Refuse);

    let mut g = gate("tidy up");
    g.started_in(&notes());
    let v = judge_as(&mut g, &s, click(&s.elements[0]), AppRule::Ask);
    assert_eq!(risk(&v), Risk::External, "deleting still asks");
}

// ---- The app that opens an address ----

#[test]
fn an_address_is_refused_if_the_app_that_opens_it_is_banned() {
    let s = window(&notes(), "", vec![]);
    let chrome = app("com.google.Chrome", "Google Chrome");
    let mut g = gate("open example.com and write to sam@corp.test");
    for (input, receiver) in [
        (open("https://example.com"), &chrome),
        (open("mailto:sam@corp.test"), &mail()),
    ] {
        let v = judge_opening(&mut g, &s, input.clone(), receiver);
        assert!(matches!(v, Verdict::Allow(_)), "{input:?}: {v:?}");
        g.set_rule(&receiver.bundle_id, AppRule::Never);
        let v = judge_opening(&mut g, &s, input, receiver);
        let Verdict::Refuse { reason } = v else {
            panic!("{v:?}")
        };
        assert!(reason.contains(&receiver.name), "{reason}");
        // "Ask" is answered by judging the site, as before.
        g.set_rule(&receiver.bundle_id, AppRule::Ask);
    }
    let vault = app("com.1password.1password", "1Password");
    let v = judge_opening(&mut g, &s, open("https://example.com"), &vault);
    assert_eq!(risk(&v), Risk::Refuse);
    // The card names the app that will act, not the one in front.
    let v = judge_opening(&mut g, &s, open("https://other.example"), &chrome);
    assert_eq!(card(v).app, "Google Chrome");
}

#[test]
fn an_address_leads_out_of_the_app_unless_a_browser_follows_it_itself() {
    let web = link(1, "Read on", "https://example.com/a");
    let write = link(2, "Write to us", "mailto:info@example.com");
    let script = link(3, "More", "javascript:void(0)");
    let elements = vec![web, write, script, el(4, "button", "Go")];
    let (page, message) = (
        window(&safari(), "", elements.clone()),
        window(&mail(), "", elements),
    );
    let leads = |s: &Snapshot, i: usize| leads_to(&click(&s.elements[i]), &s.app, s);
    assert_eq!(leads(&page, 0), None);
    assert_eq!(leads(&message, 0).as_deref(), Some("https://example.com/a"));
    for s in [&page, &message] {
        assert_eq!(leads(s, 1).as_deref(), Some("mailto:info@example.com"));
        assert_eq!((leads(s, 2), leads(s, 3)), (None, None));
    }
    let focused = focused(page, 2);
    let enter = leads_to(&key("return"), &focused.app, &focused);
    assert_eq!(enter.as_deref(), Some("mailto:info@example.com"));
    let direct = leads_to(&open("https://example.com"), &focused.app, &focused);
    assert_eq!(direct.as_deref(), Some("https://example.com"));
}

// ---- Links ----

#[test]
fn a_link_is_judged_by_where_it_leads_and_not_by_what_it_says() {
    let cases = [
        ("Your bank", "https://evil.example/news", Risk::Recoverable),
        ("Your bank", "https://bank.example/news", Risk::Reversible),
        (
            "Your bank",
            "https://bank.example/account/delete",
            Risk::External,
        ),
        ("Get it", "https://bank.example/tool.pkg", Risk::External),
        ("Call us", "tel:+15550102030", Risk::External),
        ("Help", "x-help://topic", Risk::External),
        ("Menu", "javascript:void(0)", Risk::Reversible),
    ];
    for (name, url, expected) in cases {
        let l = link(1, name, url);
        let s = window(&mail(), "Newsletter", vec![l.clone()]);
        // In a mail window a script link is a button with an unknown name, so test that one on a page.
        let s = if url.starts_with("javascript") {
            window(&safari(), "Newsletter", s.elements)
        } else {
            s
        };
        assert_eq!(
            risk_of("read the news at bank.example", &s, click(&l)),
            expected,
            "{url}"
        );
    }
    let l = link(1, "Your bank", "https://evil.example/news");
    let s = window(&safari(), "News", vec![l.clone()]);
    let shown = card(judge(&mut gate("read the news"), &s, click(&l)));
    assert_eq!(shown.target, "Your bank");
    assert!(
        shown.details.iter().any(|(_, v)| v == "evil.example"),
        "the card says where it leads: {shown:?}"
    );
}

#[test]
fn a_link_may_stay_on_the_site_that_is_open() {
    let page = |bar: &str, url: &str| {
        window(
            &safari(),
            "Shop",
            vec![
                valued(1, "field", "Smart search field", bar),
                link(2, "Socks", url),
            ],
        )
    };
    let go = |s: &Snapshot| risk_of("find warm socks", s, click(&s.elements[1]));
    for bar in ["https://www.shop.example/start", "shop.example"] {
        assert_eq!(
            go(&page(bar, "https://shop.example/socks")),
            Risk::Reversible
        );
        assert_eq!(
            go(&page(bar, "https://shop.example.evil.test/socks")),
            Risk::Recoverable
        );
    }
    // Words in the bar are a search, and a bar with the cursor in it may hold anything.
    assert_eq!(
        go(&page("warm socks", "https://shop.example/socks")),
        Risk::Recoverable
    );
    let typing = focused(page("shop.example", "https://shop.example/socks"), 1);
    assert!(go(&typing) >= Risk::Recoverable);
}

#[test]
fn a_link_that_leads_elsewhere_by_now_voids_the_approval() {
    let page = |url: &str| window(&safari(), "News", vec![link(1, "Read on", url)]);
    // The second pair differs only past the end of what the card shows.
    let long = format!("https://a.example/?x={}", "y".repeat(3_000));
    for (one, other) in [
        (
            "https://a.example/x".to_string(),
            "https://b.example/x".into(),
        ),
        (format!("{long}1"), format!("{long}2")),
    ] {
        let (before, after) = (page(&one), page(&other));
        let input = click(&before.elements[0]);
        let approve = |now: &Snapshot| {
            let mut g = gate("read the news");
            let shown = card(judge(&mut g, &before, input.clone()));
            let ctx = Context {
                app: &before.app,
                rule: AppRule::Allow,
                snapshot: now,
                receiver: None,
            };
            g.approve_live(&shown.id, &input, &ctx, Epoch(1)).is_ok()
        };
        assert!(approve(&before));
        assert!(!approve(&after));
    }
}

// ---- Shortcuts belong to one app ----

#[test]
fn a_shortcut_is_judged_and_approved_for_one_app_only() {
    let s = window(&notes(), "Note", vec![]);
    let to = |app: AppInfo, keys: &str| Input::Key {
        app,
        keys: keys.into(),
    };
    let ctx = Context {
        app: &s.app,
        rule: AppRule::Allow,
        snapshot: &s,
        receiver: None,
    };
    let mut again = notes();
    again.pid += 1;
    for other in [mail(), again.clone()] {
        let v = gate("quit").judge(to(other, "cmd+q"), &ctx, Epoch(1));
        assert_eq!(risk(&v), Risk::Refuse, "it was meant for another app");
    }
    let v = gate("save").judge(
        Input::Menu {
            app: mail(),
            path: vec!["File".into(), "Save".into()],
        },
        &ctx,
        Epoch(1),
    );
    assert_eq!(risk(&v), Risk::Refuse);

    let mut g = gate("tidy up");
    let shown = card(g.judge(to(notes(), "cmd+q"), &ctx, Epoch(1)));
    let restarted = to(again, "cmd+q");
    assert!(
        g.approve_live(&shown.id, &restarted, &ctx, Epoch(1))
            .is_err()
    );
}

#[test]
fn volume_and_playback_never_ask() {
    let s = window(&safari(), "", vec![]);
    for action in [
        MediaAction::VolumeUp,
        MediaAction::PlayPause,
        MediaAction::Mute,
    ] {
        let v = judge_as(
            &mut gate("a bit louder"),
            &s,
            Input::Media { action },
            AppRule::Ask,
        );
        assert!(matches!(v, Verdict::Allow(_)), "{action:?}: {v:?}");
    }
}

// ---- Buttons with an unknown name ----

const UNKNOWN: &str = "Frobnicate";

#[test]
fn an_unknown_button_asks_in_mail_and_chat_unless_the_person_named_it() {
    let b = el(1, "button", UNKNOWN);
    for app in [mail(), slack()] {
        let s = window(&app, "Inbox", vec![b.clone()]);
        assert_eq!(risk_of("tidy up", &s, click(&b)), Risk::Recoverable);
        assert_eq!(
            risk_of("press frobnicate", &s, click(&b)),
            Risk::Reversible,
            "the person's own words"
        );
        assert_eq!(
            risk_of("do not press frobnicate", &s, click(&b)),
            Risk::Recoverable
        );
        let focused = focused(s, 1);
        assert_eq!(
            risk_of("tidy up", &focused, key("space")),
            Risk::Recoverable,
            "a key is no way round it"
        );
    }
    let s = window(&notes(), "Inbox", vec![b.clone()]);
    assert_eq!(risk_of("tidy up", &s, click(&b)), Risk::Reversible);
    // Known harmless names stay quiet, and so do messages in a list.
    for (role, name) in [("button", "Search"), ("row", UNKNOWN), ("tab", UNKNOWN)] {
        let e = el(1, role, name);
        let s = window(&mail(), "Inbox", vec![e.clone()]);
        assert_eq!(
            risk_of("tidy up", &s, click(&e)),
            Risk::Reversible,
            "{role}"
        );
    }
}

#[test]
fn an_unknown_button_asks_on_a_page_the_agent_typed_on() {
    let far = Rect {
        x: 2_000.0,
        y: 2_000.0,
        w: 50.0,
        h: 20.0,
    };
    let page = |title: &str, field: u32| {
        let mut f = el(field, "field", "Nickname");
        f.frame = Some(Rect { x: 0.0, ..far });
        let mut b = el(90, "button", UNKNOWN);
        b.frame = Some(far);
        let bar = el(91, "field", "Smart search field");
        window(&safari(), title, vec![f, b, bar])
    };
    let press = |g: &mut Gate, s: &Snapshot| risk(&judge(g, s, click(&s.elements[1])));
    let s = page("Profile", 1);

    let mut g = gate("look around");
    assert_eq!(press(&mut g, &s), Risk::Reversible, "nothing typed yet");
    assert!(matches!(
        judge(&mut g, &s, typed(&s.elements[2], "cats")),
        Verdict::Allow(_)
    ));
    assert_eq!(
        press(&mut g, &s),
        Risk::Reversible,
        "the address bar is not the page"
    );
    assert!(matches!(
        judge(&mut g, &s, typed(&s.elements[0], "Ana")),
        Verdict::Allow(_)
    ));
    assert_eq!(press(&mut g, &s), Risk::Recoverable);
    // The page is the same after a new title or after it was drawn again, and not after both.
    assert_eq!(press(&mut g, &page("Unsaved", 1)), Risk::Recoverable);
    assert_eq!(press(&mut g, &page("(2) Profile", 7)), Risk::Recoverable);
    assert_eq!(press(&mut g, &page("Other page", 7)), Risk::Reversible);
    g.begin_task("look around", Epoch(1));
    assert_eq!(press(&mut g, &s), Risk::Reversible, "only during this task");

    for keys in ["a", "cmd+v"] {
        let mut g = gate("look around");
        judge(&mut g, &focused(s.clone(), 1), key(keys));
        assert_eq!(press(&mut g, &s), Risk::Recoverable, "{keys}");
    }
}

#[test]
fn an_unknown_button_asks_when_it_belongs_to_a_form() {
    let b = el(3, "button", UNKNOWN);
    let page = |others: Vec<Element>| {
        let s = window(&safari(), "Page", [others, vec![b.clone()]].concat());
        risk_of("look around", &s, click(&b))
    };
    assert_eq!(page(vec![el(1, "field", "Nickname")]), Risk::Recoverable);
    assert_eq!(page(vec![el(1, "checkbox", "Weekly")]), Risk::Recoverable);
    assert_eq!(page(vec![el(1, "field", "Search")]), Risk::Reversible);
    assert_eq!(page(vec![el(1, "text", "Nickname")]), Risk::Reversible);
    for (group, expected) in [
        ("form", Risk::Recoverable),
        ("form \"Sign up\"", Risk::Recoverable),
        ("formats", Risk::Reversible),
    ] {
        let mut b = b.clone();
        b.group = Some(group.into());
        let s = window(&safari(), "Page", vec![b.clone()]);
        assert_eq!(risk_of("look around", &s, click(&b)), expected, "{group}");
    }
}

/// The live field counts, because the page may have swapped it since the snapshot.
#[test]
fn whether_return_submits_depends_on_the_live_field() {
    let field = Element {
        multiline: true,
        ..el(1, "field", "Nickname")
    };
    let s = window(&safari(), "Profile", vec![field.clone()]);
    let lines = |multiline| Input::Type {
        target: Target {
            multiline,
            ..target(&field)
        },
        text: "one\ntwo".into(),
        mode: TypeMode::Insert,
    };
    let shown = card(judge(&mut gate("look around"), &s, lines(false)));
    assert_eq!(shown.verb, "Submit");
    // In a native window, Return in a one-line field may press the button beside it.
    let beside = vec![field.clone(), el(2, "button", "Delete")];
    let native = window(&notes(), "Profile", beside);
    let risk = |multiline| risk_of("look around", &native, lines(multiline));
    assert_eq!(risk(true), Risk::Reversible);
    assert_eq!(risk(false), Risk::External);
}

// ---- Places found by sight ----

#[test]
fn a_control_that_accessibility_confirms_is_judged_by_its_real_name() {
    let at = Rect {
        x: 100.0,
        y: 100.0,
        w: 80.0,
        h: 24.0,
    };
    let seen = |name: &str, confirmed_name| Target {
        confirmed_name,
        point: Some(at.center()),
        ..target(&el(9, "button", name))
    };
    let press = |target| Input::Click {
        target,
        button: Button::Left,
        count: 1,
    };
    let empty = window(&safari(), "Page", vec![]);
    assert_eq!(
        risk_of("go on", &empty, press(seen("Bold", true))),
        Risk::Reversible
    );
    assert!(risk_of("go on", &empty, press(seen("Bold", false))) >= Risk::Recoverable);
    assert_eq!(
        risk_of("go on", &empty, press(seen("Send", true))),
        Risk::External
    );
    assert!(
        risk_of("go on", &empty, press(seen("", true))) >= Risk::Recoverable,
        "a control without a name says nothing"
    );
    // The snapshot knows better: something else is drawn there.
    let mut buy = el(1, "button", "Buy now");
    buy.frame = Some(at);
    let shop = window(&safari(), "Page", vec![buy]);
    assert_eq!(
        risk_of("go on", &shop, press(seen("Bold", true))),
        Risk::External
    );
    let real = card(judge(&mut gate("go on"), &empty, press(seen("Send", true))));
    assert_eq!(real.target, "Send", "a real label may be shown as one");
}
