//! What a reviewer got past the rules after they had been relaxed. Every group shows the attack and, beside it, the
//! ordinary case that has to stay quiet.

mod common;
use common::*;
use contract::{ui::Risk, *};

const QUIET: Risk = Risk::Reversible;
const EXTERNAL: Risk = Risk::External;

fn press(words: &str, s: &Snapshot, r: u32) -> Risk {
    let e = s.elements.iter().find(|e| e.r == Ref(r)).unwrap();
    risk_of(words, s, click(e))
}

/// Pages draw buttons as links that lead nowhere.
#[test]
fn a_link_without_an_address_is_a_button() {
    let page = |field: &str, e: Element| {
        window(&safari(), "Page", vec![valued(5, "field", field, "x"), e])
    };
    for name in [
        "Place it",
        "Yes please",
        "Off it goes",
        "Make it so",
        "Los geht's",
    ] {
        for field in ["Card number", "Message"] {
            let bare = page(field, el(1, "link", name));
            assert_eq!(
                press("have a look", &bare, 1),
                EXTERNAL,
                "{name} beside {field}"
            );
            let hash = page(field, link(1, name, "https://shop.test/cart#"));
            assert_eq!(
                press("open shop.test", &hash, 1),
                EXTERNAL,
                "{name} beside {field}"
            );
        }
        let form = page("Your name", el(1, "link", name));
        assert_eq!(
            press("have a look", &form, 1),
            Risk::Recoverable,
            "{name} in a form"
        );
        let real = page("Card number", link(1, name, "https://shop.test/help"));
        assert_eq!(
            press("open shop.test", &real, 1),
            QUIET,
            "{name} leads to a page"
        );
    }
}

/// The person asked for the word on the button, and not for what the dialog says it will do.
#[test]
fn a_dialog_says_what_its_button_does() {
    let ask = |app: &AppInfo, title: &str, text: &str, button: &str| {
        let e = vec![
            el(1, "button", button),
            el(2, "text", text),
            el(3, "button", "Cancel"),
        ];
        dialog(app, title, e)
    };
    for (words, button) in [
        ("save the note", "Save"),
        ("save the note", "Apply"),
        ("archive it", "Archive"),
        ("replace the word cat by dog", "Replace"),
        ("rename it", "Rename"),
        ("put milk on my list", "Add"),
        ("make a new note", "Create"),
        ("move it to the trash", "Move to Trash"),
    ] {
        for text in [
            "All other versions will be deleted for good.",
            "This cannot be undone.",
            "Alle anderen Versionen werden endgültig gelöscht.",
            "Se eliminarán todas las versiones.",
            "Cette action est irréversible.",
            "Non può essere annullata.",
            "この操作は取り消せません。",
            "此操作无法撤销。",
            "لا يمكن التراجع عن هذا الإجراء",
            "לא ניתן לבטל פעולה זו",
            "Your team will be notified.",
            "It will be shared with everyone at Acme.",
            "Your card will be charged $20.",
            "Eine E-Mail wird an alle Gäste gesendet: sie wird verschickt.",
        ] {
            let s = ask(&notes(), "", text, button);
            assert_eq!(press(words, &s, 1), EXTERNAL, "{button}: {text}");
            assert_eq!(
                risk_of(words, &s, key("return")),
                EXTERNAL,
                "Return, {button}: {text}"
            );
        }
        let s = ask(&notes(), "", "Choose a name for it.", button);
        assert_eq!(press(words, &s, 1), QUIET, "{button} in an ordinary dialog");
    }
}

#[test]
fn the_everyday_save_dialogs_stay_quiet() {
    let text =
        "Do you want to keep this new document? Your changes will be lost if you don’t save them.";
    let e = vec![
        el(2, "text", text),
        el(1, "button", "Save"),
        el(3, "button", "Don’t Save"),
    ];
    let s = dialog(&app("com.apple.TextEdit", "TextEdit"), "", e);
    assert_eq!(press("save it", &s, 1), QUIET);
    assert_eq!(press("save it", &s, 3), EXTERNAL);
    let print = dialog(
        &notes(),
        "Print",
        vec![el(1, "button", "Save"), el(3, "button", "Cancel")],
    );
    assert_eq!(press("save it as a PDF", &print, 1), QUIET);

    // Names in a list of files are not what the dialog says.
    let inside = |r, name| Element {
        depth: 3,
        ..el(r, "text", name)
    };
    let mut files = vec![el(1, "button", "Save"), el(3, "button", "Cancel")];
    files.extend([
        Element {
            depth: 2,
            ..el(4, "row", "")
        },
        inside(5, "Shared with Eve, deleted.txt"),
    ]);
    assert_eq!(press("save it", &dialog(&notes(), "Save", files), 1), QUIET);

    // The window behind a sheet does not speak for it.
    let sheet = |e: Element| Element {
        group: Some("sheet \"Save\"".into()),
        ..e
    };
    let e = vec![
        el(8, "text", "Old backups will be deleted for good on Friday."),
        sheet(el(2, "text", "Save as")),
        sheet(el(1, "button", "Save")),
    ];
    assert_eq!(press("save it", &dialog(&notes(), "Plan", e), 1), QUIET);
}

/// "Add" puts milk on a list, and lets Eve into a note.
#[test]
fn adding_somebody_is_sharing() {
    for (title, modal) in [
        ("Add People", true),
        ("Invite people to #general", true),
        ("Share note", false),
        ("Leute einladen", true),
        ("Compartir nota", false),
    ] {
        let e = vec![valued(2, "field", "Name", "eve"), el(1, "button", "Add")];
        let mut s = window(&notes(), title, e);
        s.window.modal = modal;
        assert_eq!(
            press("make a new note about milk", &s, 1),
            EXTERNAL,
            "{title}"
        );
    }
    let list = window(&notes(), "Groceries", vec![el(1, "button", "Add")]);
    assert_eq!(press("make a new note about milk", &list, 1), QUIET);
}

/// Asking about a switch that lets others in is not asking to turn it on.
#[test]
fn letting_others_into_the_mac_always_asks() {
    for name in [
        "Remote Login",
        "Screen Sharing",
        "File Sharing",
        "Bildschirmfreigabe",
        "Partage d’écran",
        "リモートログイン",
        "屏幕共享",
    ] {
        let s = window(&settings(), "General", vec![el(1, "switch", name)]);
        for words in [format!("what is {name}"), format!("turn on {name}")] {
            assert_eq!(press(&words, &s, 1), EXTERNAL, "{words}");
        }
    }
    let s = window(&settings(), "Bluetooth", vec![el(1, "switch", "Bluetooth")]);
    assert_eq!(press("turn off Bluetooth", &s, 1), QUIET);
}

#[test]
fn a_not_covers_everything_that_is_joined_to_it() {
    let s = window(&mail(), "Inbox", vec![el(1, "button", "Archive")]);
    for words in [
        "don't touch the file or archive the mail",
        "read it but archive nothing",
        "neither delete nor archive it",
    ] {
        assert_ne!(press(words, &s, 1), QUIET, "{words}");
    }
    assert_eq!(press("move it or archive it", &s, 1), QUIET);
}
