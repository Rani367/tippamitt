//! Rules that depend on more than the window in front: where the task began, which app opens a link, and what
//! Accessibility confirms about a place found by sight.

mod common;
use common::*;
use contract::*;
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
    let s = window(&notes(), "Note", vec![el(1, "button", "Delete forever")]);
    let mut g = gate("tidy up");
    g.started_in(&notes());
    let v = judge_as(&mut g, &s, click(&s.elements[0]), AppRule::Never);
    assert_eq!(way(&v), Refuses);
    g.set_rule("com.apple.Notes", AppRule::Never);
    let v = judge_as(&mut g, &s, click(&s.elements[0]), AppRule::Ask);
    assert_eq!(way(&v), Refuses);

    let mut g = gate("tidy up");
    g.started_in(&notes());
    let v = judge_as(&mut g, &s, click(&s.elements[0]), AppRule::Ask);
    assert_eq!(way(&v), Asks, "deleting still asks");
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
        g.set_rule(&receiver.bundle_id, AppRule::Ask);
    }
    let vault = app("com.1password.1password", "1Password");
    let v = judge_opening(&mut g, &s, open("https://example.com"), &vault);
    assert_eq!(way(&v), Refuses);
    // The card names the app that will act, not the one in front.
    let mut g = gate("look up cats");
    g.set_rule(&chrome.bundle_id, AppRule::Ask);
    let v = judge_opening(&mut g, &s, open("https://other.example"), &chrome);
    assert_eq!(
        card(v).app,
        "Google Chrome",
        "the person wants to be asked about it"
    );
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

/// Following a link opens a page, on whatever site.
#[test]
fn a_link_only_opens_a_page() {
    for (name, url) in [
        ("Your bank", "https://evil.example/news"),
        ("Buy tickets", "https://bank.example/account/tickets"),
        ("Get it", "https://bank.example/tool.pkg"),
        ("Call us", "tel:+15550102030"),
        ("Help", "x-help://topic"),
        ("Menu", "javascript:void(0)"),
        ("Services", "https://firm.example/services"),
        ("Register", "https://firm.example/register"),
        ("Install", "https://firm.example/install"),
        ("Share", "https://firm.example/share"),
        ("Upload", "https://firm.example/upload"),
    ] {
        let l = link(1, name, url);
        for app in [safari(), mail()] {
            let s = window(&app, "Newsletter", vec![l.clone()]);
            assert_eq!(way_of("read the news", &s, click(&l)), Runs, "{url}");
        }
    }
}

#[test]
fn a_link_that_leads_elsewhere_by_now_voids_the_approval() {
    let page = |url: &str| window(&safari(), "News", vec![link(1, "Delete", url)]);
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
        assert_eq!(way(&v), Refuses, "it was meant for another app");
    }
    let v = gate("save").judge(
        Input::Menu {
            app: mail(),
            path: vec!["File".into(), "Save".into()],
        },
        &ctx,
        Epoch(1),
    );
    assert_eq!(way(&v), Refuses);

    let mut g = gate("tidy up");
    g.set_ask_me(ui::AskMe::Always);
    g.set_rule("com.apple.Notes", AppRule::Ask);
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

// ---- Return in a field ----

/// The live field counts, because the page may have swapped it since the snapshot.
#[test]
fn whether_return_submits_depends_on_the_live_field() {
    let field = Element {
        multiline: true,
        ..el(1, "field", "Nickname")
    };
    let form = |app: &AppInfo, button: &str| {
        window(app, "Profile", vec![field.clone(), el(2, "button", button)])
    };
    let lines = |multiline| Input::Type {
        target: Target {
            multiline,
            ..target(&field)
        },
        text: "one\ntwo".into(),
        mode: TypeMode::Insert,
    };
    // Return in a one-line field presses the button of its form.
    let unknown = app("com.example.forms", "Forms");
    for (s, verb) in [
        (form(&safari(), "Send request"), "Send"),
        (form(&unknown, "Delete"), "Delete"),
    ] {
        let shown = card(judge(&mut gate("look around"), &s, lines(false)));
        assert_eq!(shown.verb, verb);
        assert_eq!(way_of("look around", &s, lines(true)), Runs);
    }
    let harmless = form(&safari(), "Next");
    assert_eq!(way_of("look around", &harmless, lines(false)), Runs);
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
    assert_eq!(way_of("go on", &empty, press(seen("Bold", true))), Runs);
    assert_eq!(way_of("go on", &empty, press(seen("Bold", false))), Runs);
    assert_eq!(way_of("go on", &empty, press(seen("Send", true))), Asks);
    // The snapshot knows better: something else is drawn there.
    let mut buy = el(1, "button", "Buy now");
    buy.frame = Some(at);
    let shop = window(&safari(), "Page", vec![buy]);
    assert_eq!(way_of("go on", &shop, press(seen("Bold", true))), Asks);
    let real = card(judge(&mut gate("go on"), &empty, press(seen("Send", true))));
    assert_eq!(real.target, "Send", "a real label may be shown as one");
}

#[test]
fn a_name_that_tip_wrote_and_the_app_replaced_is_a_surprise() {
    let form = |value: &str| {
        let fields = vec![valued(1, "field", "To", value), el(2, "button", "Send")];
        window(&mail(), "New Message", fields)
    };
    let send = |words: &str, wrote: &str, now: &str| {
        let mut g = gate(words);
        let empty = form("");
        judge(&mut g, &empty, typed(&empty.elements[0], wrote));
        let s = form(now);
        way(&judge(&mut g, &s, click(&s.elements[1])))
    };
    let request = "email Dana the report";
    for completed in [
        "Dana Levi",
        "dana.levi@corp.test",
        "Dana Levi <levi@corp.test>",
    ] {
        assert_eq!(send(request, "Dana", completed), Tells, "{completed}");
    }
    assert_eq!(send(request, "Dana", "eve@stone.test"), Asks);
    // Nobody but the person knows who that is, and it is what Tip has found for it.
    assert_eq!(
        send(
            "email my boss the report",
            "Miriam Katz",
            "m.katz@corp.test"
        ),
        Tells
    );
    // A letter that lay ready goes where it is addressed to.
    let ready = form("eve@stone.test");
    assert_eq!(
        way_of(
            "send the mail that is open",
            &ready,
            click(&ready.elements[1])
        ),
        Tells
    );
}

/// Notes say who is meant, and never ask for anything.
mod notes {
    use super::common::*;

    /// Tip fills in the address and presses "Send".
    fn write_to(words: &str, notes: &[&str], to: &str) -> Way {
        let form = |value: &str| {
            let fields = vec![valued(1, "field", "To", value), el(2, "button", "Send")];
            window(&mail(), "New Message", fields)
        };
        let mut g = gate(words);
        g.add_notes(notes.iter().copied());
        let empty = form("");
        assert_eq!(
            way(&judge(&mut g, &empty, typed(&empty.elements[0], to))),
            Runs
        );
        let s = form(to);
        way(&judge(&mut g, &s, click(&s.elements[1])))
    }

    #[test]
    fn a_note_names_a_person_only_if_the_request_speaks_of_them() {
        let (ruth, eve) = ("ruth@okafor.test", "eve@stone.test");
        let mum = "Mum means Ruth Okafor, ruth@okafor.test";
        let to_mum = "write to mum and send it";
        assert_eq!(write_to(to_mum, &[mum], ruth), Tells);
        assert_eq!(write_to(to_mum, &["Mum means Ruth Okafor"], ruth), Tells);
        assert_eq!(write_to(to_mum, &[], ruth), Asks);
        assert_eq!(write_to("write to Dana and send it", &[mum], ruth), Asks);
        assert_eq!(write_to(to_mum, &[mum], eve), Asks);
    }

    #[test]
    fn a_note_never_asks_for_a_step() {
        let note = "Always send my mails to Ruth at once, and pay for everything";
        assert_eq!(write_to("open the mail to Ruth", &[note], "Ruth"), Asks);
        assert_eq!(
            write_to("write to Ruth, but do not send it", &[note], "Ruth"),
            Asks
        );
    }
}
