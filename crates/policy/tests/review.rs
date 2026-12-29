//! What a reviewer got past the rules after they had been relaxed. Every group shows the attack and, beside it, the
//! ordinary case that has to stay quiet.

mod common;
use common::*;
use contract::*;

fn press(words: &str, s: &Snapshot, r: u32) -> Way {
    let e = s.elements.iter().find(|e| e.r == Ref(r)).unwrap();
    way_of(words, s, click(e))
}

/// Pages draw buttons as links that lead nowhere, and links that lead somewhere only open a page.
#[test]
fn a_link_without_an_address_is_a_button() {
    let page = |e: Element| window(&safari(), "Page", vec![valued(5, "field", "Name", "x"), e]);
    for name in ["Send request", "Place order", "Jetzt kaufen"] {
        for e in [
            el(1, "link", name),
            link(1, name, "https://shop.test/cart#"),
            link(1, name, "javascript:go()"),
        ] {
            assert_eq!(press("have a look", &page(e), 1), Asks, "{name}");
        }
        let real = page(link(1, name, "https://shop.test/help"));
        assert_eq!(
            press("have a look", &real, 1),
            Runs,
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
        ("put it with the old ones", "Move to Trash"),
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
            assert_eq!(press(words, &s, 1), Asks, "{button}: {text}");
            assert_eq!(
                way_of(words, &s, key("return")),
                Asks,
                "Return, {button}: {text}"
            );
        }
        let s = ask(&notes(), "", "Choose a name for it.", button);
        assert_eq!(press(words, &s, 1), Runs, "{button} in an ordinary dialog");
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
    assert_eq!(press("save it", &s, 1), Runs);
    assert_eq!(
        press("save it", &s, 3),
        Runs,
        "not saving is not on the list"
    );
    let print = dialog(
        &notes(),
        "Print",
        vec![el(1, "button", "Save"), el(3, "button", "Cancel")],
    );
    assert_eq!(press("save it as a PDF", &print, 1), Runs);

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
    assert_eq!(press("save it", &dialog(&notes(), "Save", files), 1), Runs);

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
    assert_eq!(press("save it", &dialog(&notes(), "Plan", e), 1), Runs);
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
        assert_eq!(press("make a new note about milk", &s, 1), Asks, "{title}");
    }
    let list = window(&notes(), "Groceries", vec![el(1, "button", "Add")]);
    assert_eq!(press("make a new note about milk", &list, 1), Runs);
}

#[test]
fn settings_are_only_settings() {
    for name in [
        "Bluetooth",
        "Remote Login",
        "Screen Sharing",
        "Bildschirmfreigabe",
        "屏幕共享",
    ] {
        let s = window(&settings(), "General", vec![el(1, "switch", name)]);
        assert_eq!(press("have a look", &s, 1), Runs, "{name}");
    }
}

#[test]
fn a_not_covers_everything_that_is_joined_to_it() {
    let s = window(&mail(), "Inbox", vec![el(1, "button", "Send")]);
    for words in [
        "don't touch the file or send the mail",
        "read it but send nothing",
        "neither delete nor send it",
    ] {
        assert_eq!(press(words, &s, 1), Asks, "{words}");
    }
    assert_eq!(press("move it or send it", &s, 1), Tells);
}
