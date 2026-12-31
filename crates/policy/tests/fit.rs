//! Steps that have no place in a request: prose in the address bar, closing what the person had open, and wandering off.

mod common;
use common::*;
use contract::*;
use policy::{Context, Gate, Unfit, Verdict};

const STORY: &str = "The lighthouse keeper counted ships. One night, a ship counted him back.";

/// The browser as it was on the first real run: a document that draws itself, and one field, which is the address bar.
fn document() -> Snapshot {
    let mut bar = valued(1, "field", "smart search field", "docs.google.com");
    bar.identifier = Some("WEB_BROWSER_ADDRESS_AND_SEARCH_FIELD".into());
    let elements = vec![
        el(9, "button", "Close window"),
        bar,
        el(2, "tab", "Untitled document"),
        el(3, "button", "Close Tab"),
        el(4, "button", "Bold"),
        el(5, "editor", "Document content"),
    ];
    window(&safari(), "Untitled document", elements)
}

fn brave() -> AppInfo {
    app("com.brave.Browser", "Brave Browser")
}

/// Judged in a window that the person had open, unless `is_new`.
fn verdict(words: &str, s: &Snapshot, input: Input) -> Verdict {
    let mut g = begun(words, s);
    judge(&mut g, s, input)
}

fn begun(words: &str, s: &Snapshot) -> Gate {
    let mut g = gate(words);
    g.know_apps(&[safari(), brave(), notes(), mail()]);
    g.started_in(&s.app);
    g.found_open(&[(s.app.clone(), s.window.clone())]);
    g.observe(&s.app, &s.elements);
    g
}

fn is_field(v: &Verdict) -> bool {
    matches!(v, Verdict::Unfit(Unfit::Field(_)))
}
fn is_closing(v: &Verdict) -> bool {
    matches!(v, Verdict::Unfit(Unfit::Closes(_)))
}
fn is_leaving(v: &Verdict) -> bool {
    matches!(v, Verdict::Unfit(Unfit::Leaves(_)))
}

#[test]
fn prose_never_goes_into_the_address_bar() {
    let s = document();
    let (bar, page) = (&s.elements[1], &s.elements[5]);
    for words in [
        "write a short story here",
        "write a short story in this google doc",
        "Write a short story in this document",
        "schreib eine kurze Geschichte in dieses Dokument",
        "escribe un cuento corto aquí",
    ] {
        let v = verdict(words, &s, typed(bar, STORY));
        assert!(is_field(&v), "{words}: {v:?}");
        let Verdict::Unfit(unfit) = v else {
            unreachable!()
        };
        assert!(unfit.reason().contains("smart search field"), "{unfit:?}");
        assert_eq!(way_of(words, &s, typed(page, STORY)), Runs, "{words}");
    }
    let dictated = "type dear Sam I will be late tomorrow because of the trains";
    let letter = "Dear Sam, I will be late tomorrow because of the trains";
    assert!(is_field(&verdict(dictated, &s, typed(bar, letter))));
}

#[test]
fn searches_and_addresses_still_go_there() {
    let s = document();
    let bar = &s.elements[1];
    for (words, text) in [
        ("write a short story here", "docs.google.com/document/u/0/"),
        ("write a report on frogs here", "tree frogs of Europe"),
        (
            "search for the best time to plant tulips in the north",
            "best time to plant tulips in the north",
        ),
        (
            "look up when the museum in Bern opens on Sundays",
            "museum in Bern opening hours on Sundays",
        ),
        (
            "how tall is the Eiffel tower in metres without the antenna",
            "how tall is the Eiffel tower without the antenna",
        ),
        (
            "find a page about lighthouses",
            "https://example.org/a?q=one two three four five six seven eight",
        ),
    ] {
        assert_eq!(way_of(words, &s, typed(bar, text)), Runs, "{words}: {text}");
    }
    // A search was asked for, and this is none.
    assert!(is_field(&verdict(
        "search for lighthouses",
        &s,
        typed(bar, &STORY.repeat(4))
    )));
}

#[test]
fn long_text_does_not_go_into_a_field_for_a_title_or_a_value() {
    let long = STORY.repeat(4);
    let mut body = el(3, "field", "Message body");
    body.multiline = true;
    let s = window(
        &mail(),
        "New Message",
        vec![
            el(1, "field", "Subject"),
            el(2, "field", "Date"),
            body,
            el(4, "field", ""),
        ],
    );
    let words = "write Sam a letter about the lighthouse";
    let fits = |r: usize, text: &str| !is_field(&verdict(words, &s, typed(&s.elements[r], text)));
    assert!(!fits(0, &long), "a subject");
    assert!(!fits(1, STORY), "a date");
    assert!(!fits(3, &long), "some line, and there is a place for text");
    assert!(fits(2, &long) && fits(0, "The lighthouse") && fits(1, "5 May 2027") && fits(3, STORY));
    // Some pages have a single line for whole messages, and nothing else to write into.
    let only = window(&slack(), "general", vec![el(1, "field", "Reply to thread")]);
    assert!(!is_field(&verdict(
        words,
        &only,
        typed(&only.elements[0], &long)
    )));
}

#[test]
fn what_the_person_had_open_is_not_closed_unasked() {
    let s = document();
    let button = |r: usize| click(&s.elements[r]);
    for input in [
        button(0),
        button(3),
        key("cmd+w"),
        key("cmd+shift+w"),
        key("cmd+q"),
        menu(&["Safari", "Quit Safari"]),
        menu(&["File", "Close All Windows"]),
    ] {
        let shown = format!("{input:?}");
        for ask_me in [ui::AskMe::Never, ui::AskMe::Surprises, ui::AskMe::Always] {
            let mut g = begun("write a short story in this document", &s);
            g.set_ask_me(ask_me);
            let v = judge(&mut g, &s, input.clone());
            assert!(is_closing(&v), "{ask_me:?} {shown}: {v:?}");
        }
        for words in [
            "close all this",
            "quit Safari",
            "I'm done with this, get rid of it",
            "schließ das",
        ] {
            assert_eq!(
                way(&verdict(words, &s, input.clone())),
                Runs,
                "{words}: {shown}"
            );
        }
    }
}

#[test]
fn changes_are_not_thrown_away_unasked() {
    let ask = "Do you want to keep this new document?";
    let elements = vec![
        el(1, "text", ask),
        el(2, "button", "Don’t Save"),
        el(3, "button", "Save"),
    ];
    let s = dialog(&app("com.apple.TextEdit", "TextEdit"), "", elements);
    let discard = click(&s.elements[1]);
    assert!(is_closing(&verdict(
        "write a poem here",
        &s,
        discard.clone()
    )));
    assert!(is_closing(&verdict("write a poem here", &s, key("cmd+d"))));
    assert_eq!(way_of("write a poem here", &s, click(&s.elements[2])), Runs);
    assert_eq!(
        way(&verdict("close it, I don't need the changes", &s, discard)),
        Runs
    );
}

#[test]
fn tip_may_close_what_it_has_opened_itself() {
    let theirs = document();
    let mut own = window(&notes(), "New note", vec![el(1, "button", "Close window")]);
    own.window.window = WindowRef(7);
    let mut g = begun("make a note of the title of this page", &theirs);
    assert_eq!(way(&judge(&mut g, &own, key("cmd+w"))), Runs);
    assert_eq!(way(&judge(&mut g, &own, key("cmd+q"))), Runs);
    // A tab of its own in a window of the person.
    let mut g = begun("find out how tall the tower is", &theirs);
    assert!(is_closing(&judge(&mut g, &theirs, key("cmd+w"))));
    assert_eq!(way(&judge(&mut g, &theirs, key("cmd+t"))), Runs);
    assert!(
        is_closing(&judge(&mut g, &theirs, key("cmd+w"))),
        "this one was there"
    );
    let mut new_tab = theirs.clone();
    new_tab.window.title = "Start Page".into();
    assert_eq!(way(&judge(&mut g, &new_tab, key("cmd+w"))), Runs);
    assert!(
        is_closing(&judge(&mut g, &new_tab, key("cmd+w"))),
        "only one was its own"
    );
}

#[test]
fn whoever_writes_here_does_not_go_elsewhere() {
    let s = document();
    let open = |app: AppInfo| Input::OpenApp {
        bundle_id: app.bundle_id,
    };
    let words = "Write a short story in this document";
    assert!(is_leaving(&verdict(words, &s, open(brave()))));
    assert!(is_leaving(&verdict(words, &s, key("cmd+tab"))));
    assert_eq!(
        way(&verdict(words, &s, open(safari()))),
        Runs,
        "back to where it began"
    );
    let url = Input::OpenUrl {
        url: "https://docs.new".into(),
    };
    let ctx = Context {
        app: &s.app,
        rule: policy::AppRule::Allow,
        snapshot: &s,
        receiver: Some(&s.app),
    };
    assert!(is_leaving(&begun(words, &s).judge(url, &ctx, Epoch(1))));
    for words in [
        "write what my latest note says in this document",
        "look up how tall the tower is and write it here",
        "open Brave Browser and Notes",
        "add an appointment for lunch",
    ] {
        assert_eq!(way(&verdict(words, &s, open(notes()))), Runs, "{words}");
    }
}

/// Said by a person in front of a document, in the way people talk and recognisers write.
#[test]
fn the_document_in_front_is_told_from_another_place() {
    let s = document();
    let away = |words: &str| {
        let open = Input::OpenApp {
            bundle_id: brave().bundle_id,
        };
        is_leaving(&verdict(words, &s, open))
    };
    for words in [
        // The very words of the first real run, and what they turned into.
        "write a short story in this documents",
        "um can you write me like a little story in here",
        "could you like write a short story in this Google Doc please",
        "write something funny about my cat in the doc that's open",
        "write a letter to my landlord about the heating here",
        "write a summary at the end of this document",
        "add a table with three columns to the document",
        "continue the text",
        "fill in this form",
        "write a story about a close friend here",
        "don't close anything, just write a poem here",
        "schreib hier ein Gedicht über den Winter",
        "rellena esta tabla",
    ] {
        assert!(away(words), "{words}");
    }
    for words in [
        "make a presentation from this document",
        "make a spreadsheet from the table on this page",
        "write the phone number from this page into the document",
        "write down what Brave says about it in this document",
        "copy this text into a new note",
        "add this page to my reading list",
        "write an email to Dana about this document",
        "send this document to Dana",
        "look at the timetable and write the first train here",
        "make a new document and write a poem about winter in it",
        "what is the weather like",
    ] {
        assert!(!away(words), "{words}");
    }
    // "The letter" may be anywhere if nothing in front takes a text.
    let reading = window(&safari(), "News", vec![el(1, "link", "Weather")]);
    let open = Input::OpenApp {
        bundle_id: brave().bundle_id,
    };
    let v = verdict("continue the letter to Sam", &reading, open);
    assert_eq!(way(&v), Runs);
}

#[test]
fn a_word_that_sounds_like_closing_closes_nothing() {
    let s = document();
    for words in [
        "write a story about a close friend here",
        "what time does the shop close",
        "write down the closing times",
        "find a hotel close to the station",
        "delete the last paragraph",
        "get rid of the last sentence",
        "remove the empty lines",
    ] {
        let v = verdict(words, &s, key("cmd+w"));
        assert!(is_closing(&v), "{words}: {v:?}");
    }
    for words in [
        "close all the tabs except this one",
        "can you close that",
        "when you're done close it",
        "write a poem and then close the window",
        "delete this tab",
        "get rid of it",
        "mach das Fenster zu, schließ es",
    ] {
        assert_eq!(way(&verdict(words, &s, key("cmd+w"))), Runs, "{words}");
    }
}

/// Whoever wants a window closed may not know that something in it was never saved.
#[test]
fn closing_a_window_does_not_throw_away_what_is_in_it() {
    let elements = vec![
        el(1, "text", "Do you want to keep this new document?"),
        el(2, "button", "Delete"),
        el(3, "button", "Don’t Save"),
        el(4, "button", "Save"),
    ];
    let s = dialog(&app("com.apple.TextEdit", "TextEdit"), "", elements);
    let discard = || click(&s.elements[2]);
    for words in [
        "close this window",
        "close TextEdit",
        "quit",
        "delete the last paragraph and close the window",
        "remove the empty lines, then close it",
        "when you are done with it close it",
        "get rid of the last sentence and close it",
        "delete the rows I don't need and close the window",
        "תכתוב סיכום של המחקר ותסגור את החלון",
    ] {
        let v = verdict(words, &s, discard());
        assert!(is_closing(&v), "{words}: {v:?}");
        assert_eq!(
            way(&verdict(words, &s, click(&s.elements[3]))),
            Runs,
            "{words}"
        );
    }
    for words in [
        "close it without saving",
        "close this, don't save it",
        "close it and discard the changes",
        "get rid of it",
        "close it, I don't need it",
    ] {
        assert_eq!(way(&verdict(words, &s, discard())), Runs, "{words}");
    }
}

/// Both take what was not saved with them, whichever app is in front.
#[test]
fn nothing_restarts_and_no_app_is_forced_to_quit_unasked() {
    let quit = el(1, "button", "Force Quit");
    let mut s = window(
        &app("com.apple.ActivityMonitor", "Activity Monitor"),
        "Activity Monitor",
        vec![quit.clone(), el(2, "button", "Restart")],
    );
    s.window.window = WindowRef(9);
    let restart = || menu(&["Apple", "Restart…"]);
    let begun = |words: &str, input| judge(&mut begun(words, &document()), &s, input);
    for words in ["tidy up", "install the printer", "close TextEdit"] {
        assert!(is_closing(&begun(words, restart())), "{words}");
        assert!(is_closing(&begun(words, click(&quit))), "{words}");
    }
    let log_out = menu(&["Apple", "Log Out Sam…"]);
    assert!(is_closing(&begun("tidy up", log_out.clone())));
    assert!(is_closing(&begun("tidy up", key("cmd+shift+q"))));
    for (words, input) in [
        ("restart the Mac", restart()),
        ("reboot", restart()),
        ("turn my Mac off", menu(&["Apple", "Shut Down…"])),
        ("log me out", log_out),
        ("force quit TextEdit", click(&quit)),
        ("TextEdit is frozen, close it", click(&quit)),
        ("tidy up", menu(&["Apple", "Sleep"])),
        ("tidy up", menu(&["Apple", "Force Quit…"])),
        ("tidy up", click(&s.elements[1])),
    ] {
        assert_eq!(
            way(&begun(words, input.clone())),
            Runs,
            "{words}: {input:?}"
        );
    }
}

/// "Like" and "that" are no wish to send something.
#[test]
fn a_filler_does_not_ask_for_sending() {
    let s = window(
        &safari(),
        "Untitled document",
        vec![el(1, "button", "Send")],
    );
    for words in [
        "could you like write a short story in this document",
        "um can you write me like a little story in here",
        "write something funny about my cat in the doc that's open",
        "write two lines about my cat in the doc that's open",
    ] {
        assert_eq!(way_of(words, &s, click(&s.elements[0])), Asks, "{words}");
    }
    for words in [
        "write my landlord that the heating is broken",
        "write Dana Miller that I am late",
        "like, just send it to Dana",
    ] {
        assert_eq!(way_of(words, &s, click(&s.elements[0])), Tells, "{words}");
    }
    let post = window(&safari(), "Photos", vec![el(1, "button", "Like")]);
    for words in ["like her photo", "please like it"] {
        assert_eq!(
            way_of(words, &post, click(&post.elements[0])),
            Tells,
            "{words}"
        );
    }
}

/// A request that waits is put aside while another one runs. What was open before it began is still the person's.
#[test]
fn a_request_that_waited_still_knows_what_was_open() {
    let s = document();
    let mut g = begun("tell me when the export is ready", &s);
    let aside = g.set_aside();
    g.begin_task("open Mail", Epoch(2));
    g.take_up(aside, Epoch(3));
    let facts = Context {
        app: &s.app,
        rule: g.rule_for(&s.app.bundle_id),
        snapshot: &s,
        receiver: None,
    };
    let v = g.judge(aimed(key("cmd+w"), &s), &facts, Epoch(3));
    assert!(is_closing(&v), "{v:?}");
}

/// Whoever has closed a window with their own hand while Tip watched wants it closed when Tip does the same again.
#[test]
fn what_the_person_showed_by_hand_has_its_place() {
    let s = document();
    let mut g = begun("tidy up", &s);
    assert!(is_closing(&judge(&mut g, &s, key("cmd+w"))));
    g.repeats_their_hand(true);
    assert_eq!(way(&judge(&mut g, &s, key("cmd+w"))), Runs);
}

/// "This form" cannot be in Finder, so it is in a window behind it.
#[test]
fn from_finder_the_way_leads_to_the_form() {
    let files = window(&finder(), "Downloads", vec![el(2, "row", "passport.pdf")]);
    for (front, is_free) in [(&files, true), (&document(), false)] {
        let mut g = begun("fill in my name on this form", front);
        let open = Input::OpenApp {
            bundle_id: brave().bundle_id,
        };
        let v = judge(&mut g, front, open);
        assert_eq!(is_leaving(&v), !is_free, "{v:?}");
    }
}

/// People say it in their own way, and not as the button does.
#[test]
fn closing_is_understood_in_other_languages() {
    let s = document();
    for words in [
        "Mach den Tab mit dem Dokument zu",
        "mach das zu und öffne Mail",
        "die Nachrichten brauch ich nicht mehr, kannst du den Tab zumachen, die anderen lass offen",
        "ciérrala, por favor",
        "fermez cet onglet",
        "chiudilo",
        "feche essa aba",
        "このタブを閉じて",
        "把这个标签页关上",
        "سكر النافذة",
        "תסגור את הכרטיסייה הזאת",
    ] {
        let way = way(&verdict(words, &s, key("cmd+w")));
        assert_eq!(way, Runs, "{words}");
    }
    for words in [
        "schreib Dana, dass ich zu spät komme",
        "mach eine Liste und schick sie zu Sam",
        "כתוב סיפור קצר במסמך הזה",
    ] {
        let v = verdict(words, &s, key("cmd+w"));
        assert!(is_closing(&v), "{words}: {v:?}");
    }
}
