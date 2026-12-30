//! Which apps get special treatment, decided by bundle id.

use crate::lexicon::Kind;
use crate::text::{has_phrase, normalise};

/// Prompts of macOS itself, which only the person answers.
pub(crate) fn is_system_prompt(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.securityagent",
            "com.apple.usernotificationcenter",
            "com.apple.accessibility.universalaccessauthwarn",
            "com.apple.universalaccessauthwarn",
            "com.apple.coreservices.uiagent",
            "com.apple.localauthentication",
            "com.apple.coreauth",
            "com.apple.loginwindow",
            "com.apple.tcc",
            "com.apple.authorizationhost",
            "com.apple.screensaver",
        ],
    )
}

/// What is in front while the Mac is locked, or while its screen saver runs.
pub fn is_lock_screen(app: &contract::AppInfo) -> bool {
    starts_with_any(
        &app.bundle_id,
        &["com.apple.loginwindow", "com.apple.screensaver"],
    )
}

/// These start on "Never", because Tip has nothing to do there. The person can change that.
pub(crate) fn is_password_manager(bundle_id: &str) -> bool {
    let id = bundle_id.to_ascii_lowercase();
    [
        "1password",
        "onepassword",
        "bitwarden",
        "lastpass",
        "dashlane",
        "keepass",
        "keepermac",
        "keepersecurity",
        "nordpass",
        "enpass",
        "proton.pass",
        "protonpass",
        "strongbox",
        "macpass",
        "roboform",
        "keychain",
        "com.apple.passwords",
        "authy",
        "authenticator",
    ]
    .iter()
    .any(|p| id.contains(p))
}

fn starts_with_any(bundle_id: &str, prefixes: &[&str]) -> bool {
    let id = bundle_id.to_ascii_lowercase();
    prefixes.iter().any(|p| id.starts_with(p))
}

pub(crate) fn is_terminal(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.terminal",
            "com.googlecode.iterm2",
            "dev.warp.",
            "net.kovidgoyal.kitty",
            "org.alacritty",
            "io.alacritty",
            "com.github.wez.wezterm",
            "org.wezfurlong.wezterm",
            "com.mitchellh.ghostty",
            "co.zeit.hyper",
            "org.tabby",
            "com.raphaelamorim.rio",
            "com.termius",
            "org.contourterminal",
            "com.panic.prompt",
            "com.microsoft.rdc",
            "org.xquartz",
        ],
    )
}

/// Editors and automation tools, where one key can run a program.
pub(crate) fn is_developer_tool(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.scripteditor",
            "com.apple.automator",
            "com.apple.shortcuts",
            "com.apple.dt.",
            "com.microsoft.vscode",
            "com.vscodium",
            "com.todesktop.",
            "com.exafunction.windsurf",
            "com.jetbrains.",
            "com.google.android.studio",
            "dev.zed.",
            "com.sublimetext",
            "com.panic.nova",
            "com.runningwithcrayons.alfred",
            "com.raycast.",
            "org.jupyter",
            "org.jkiss.dbeaver",
            "com.tinyapp.tableplus",
            "com.postmanlabs",
        ],
    )
}

pub(crate) fn is_browser(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.safari",
            "com.google.chrome",
            "org.chromium.",
            "org.mozilla.",
            "com.microsoft.edgemac",
            "company.thebrowser.",
            "com.brave.browser",
            "com.operasoftware.",
            "com.vivaldi.",
            "com.kagi.kagimacos",
            "com.duckduckgo.",
            "ai.perplexity.comet",
            "com.openai.atlas",
            "app.zen-browser.",
            "net.waterfox.",
            "org.torproject.",
        ],
    )
}

/// Apps where Return in the message box sends.
pub(crate) fn is_chat(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.mobilesms",
            "com.apple.ichat",
            "com.tinyspeck.slackmacgap",
            "com.hnc.discord",
            "net.whatsapp.",
            "desktop.whatsapp",
            "ru.keepcoder.telegram",
            "org.telegram.",
            "com.tdesktop.",
            "org.whispersystems.signal",
            "com.microsoft.teams",
            "com.facebook.archon",
            "com.tencent.",
            "jp.naver.line",
            "us.zoom.",
            "com.skype.",
            "com.viber.",
            "im.riot.",
            "org.mattermost.",
            "com.linear",
            "notion.id",
            "com.openai.",
            "com.anthropic.",
            "com.apple.facetime",
        ],
    )
}

/// Native mail apps, where Return in the body only starts a new line.
pub(crate) fn is_mail(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.mail",
            "com.microsoft.outlook",
            "com.readdle.smartemail",
            "com.mimestream.",
            "it.bloop.airmail",
            "org.mozilla.thunderbird",
            "com.superhuman.",
            "com.freron.mailmate",
            "ch.protonmail.",
            "com.canarymail.",
        ],
    )
}

pub(crate) fn is_settings(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &["com.apple.systempreferences", "com.apple.systemsettings"],
    )
}

/// Where software comes from, so that "Update" there means an update.
pub(crate) fn installs(bundle_id: &str) -> bool {
    is_settings(bundle_id)
        || starts_with_any(
            bundle_id,
            &[
                "com.apple.appstore",
                "com.apple.installer",
                "com.apple.softwareupdate",
                "com.setapp.",
                "com.macpaw.site",
            ],
        )
}

/// Calendars, where changing an entry can also tell the guests.
pub(crate) fn is_calendar(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.ical",
            "com.flexibits.fantastical",
            "com.busymac.",
            "com.microsoft.outlook",
            "notion.calendar",
        ],
    )
}

/// Apps that put what is deleted into a bin of their own.
pub(crate) fn has_a_bin(bundle_id: &str) -> bool {
    is_mail(bundle_id)
        || is_finder(bundle_id)
        || starts_with_any(
            bundle_id,
            &["com.apple.notes", "com.apple.photos", "com.apple.freeform"],
        )
}

/// Apps whose entries are records and not parts of a document, so that the Delete key is more than editing.
pub(crate) fn keeps_records(bundle_id: &str) -> bool {
    is_chat(bundle_id)
        || starts_with_any(
            bundle_id,
            &[
                "com.apple.ical",
                "com.apple.reminders",
                "com.apple.addressbook",
            ],
        )
}

/// Apps of macOS that keep what is typed on this Mac, or in the person's own account. Return in one of their fields
/// takes over what was typed and sends it to nobody. Any app that is not listed may be a messenger.
pub(crate) fn keeps_to_itself(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.finder",
            "com.apple.ical",
            "com.apple.reminders",
            "com.apple.notes",
            "com.apple.systempreferences",
            "com.apple.addressbook",
            "com.apple.textedit",
            "com.apple.preview",
            "com.apple.calculator",
            "com.apple.clock",
            "com.apple.iwork.",
            "com.apple.photos",
        ],
    )
}

/// What people call the things in an app that comes with macOS. Asking for one of them asks for its app.
pub(crate) fn things_in(bundle_id: &str) -> &'static [&'static str] {
    match bundle_id.to_ascii_lowercase().as_str() {
        "com.apple.finder" => &[
            "folder",
            "file",
            "ordner",
            "datei",
            "carpeta",
            "archivo",
            "dossier",
            "fichier",
            "pasta",
            "ficheiro",
            "arquivo",
            "cartella",
            "フォルダ",
            "ファイル",
            "文件夹",
            "文件",
            "檔案",
            "مجلد",
            "ملف",
            "תיקייה",
            "תיקיה",
            "קובץ",
        ],
        "com.apple.mail" => &[
            "email",
            "e mail",
            "correo",
            "courriel",
            "メール",
            "邮件",
            "郵件",
            "بريد",
            "מייל",
            "דואל",
        ],
        "com.apple.notes" => &[
            "note",
            "notiz",
            "nota",
            "メモ",
            "备忘录",
            "備忘錄",
            "ملاحظة",
            "פתק",
        ],
        "com.apple.ical" => &[
            "appointment",
            "termin",
            "kalender",
            "calendario",
            "calendrier",
            "rendez vous",
            "予定",
            "日程",
            "日历",
            "日曆",
            "موعد",
            "تقويم",
            "יומן",
            "פגישה",
        ],
        "com.apple.reminders" => &[
            "reminder",
            "erinnerung",
            "recordatorio",
            "rappel",
            "lembrete",
            "promemoria",
            "リマインダー",
            "提醒",
            "تذكير",
            "תזכורת",
        ],
        "com.apple.systempreferences" => &[
            "setting",
            "preference",
            "bluetooth",
            "wi fi",
            "wifi",
            "dark mode",
            "light mode",
            "night shift",
            "einstellungen",
            "dunkelmodus",
            "ajustes",
            "modo oscuro",
            "reglages",
            "mode sombre",
            "impostazioni",
            "modalita scura",
            "definicoes",
            "configuracoes",
            "modo escuro",
            "設定",
            "ダークモード",
            "设置",
            "深色模式",
            "設置",
            "الإعدادات",
            "الوضع الداكن",
            "הגדרות",
            "מצב כהה",
        ],
        _ => &[],
    }
}

/// The name of a document at the start of a text, as lists show files and mail apps show attachments.
pub(crate) fn document_name(text: &str) -> Option<&str> {
    const DOCUMENTS: &[&str] = &[
        "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "key", "pages", "numbers", "txt",
        "rtf", "md", "csv", "zip", "png", "jpg", "jpeg", "heic", "gif", "tiff", "svg", "mov",
        "mp4", "mp3", "m4a", "wav", "html", "json", "xml", "ics", "vcf", "eml", "psd", "ai",
        "sketch", "odt", "ods", "epub", "dmg", "pkg", "sql", "log", "kdbx", "pem", "p12",
    ];
    let is_last = |w: &&str| {
        let w = w
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        w.rsplit_once('.')
            .is_some_and(|(stem, ending)| !stem.is_empty() && DOCUMENTS.contains(&ending))
    };
    let last = text.split_whitespace().find(is_last)?;
    // `split_whitespace` returns parts of `text`, so the end of the part is a place in it.
    let end = last.as_ptr() as usize - text.as_ptr() as usize + last.len();
    text.get(..end)
}

pub(crate) fn is_finder(bundle_id: &str) -> bool {
    bundle_id.eq_ignore_ascii_case("com.apple.finder")
}

/// What opening a file with this name does, if that is more than showing it. Opening an app is only opening an app.
pub(crate) fn opening_does(name: &str) -> Option<Kind> {
    const RUNS: &[&str] = &[
        "command",
        "sh",
        "zsh",
        "bash",
        "tool",
        "terminal",
        "scpt",
        "scptd",
        "applescript",
        "workflow",
        "action",
        "shortcut",
        "jar",
        "py",
        "rb",
        "pl",
        "exe",
        "bat",
    ];
    const INSTALLS: &[&str] = &[
        "pkg",
        "mpkg",
        "msi",
        "prefpane",
        "mobileconfig",
        "safariextz",
        "kext",
        "plugin",
        "saver",
    ];
    let name = name.trim().trim_end_matches('/').to_lowercase();
    let (stem, ending) = name.rsplit_once('.')?;
    if stem.is_empty() {
        None
    } else if RUNS.contains(&ending) {
        Some(Kind::Run)
    } else {
        INSTALLS.contains(&ending).then_some(Kind::Install)
    }
}

/// The same for an item in a file list. `texts` are its name and columns, because the name may lack its ending.
pub(crate) fn opening_item_does(texts: &[&str]) -> Option<Kind> {
    const SCRIPTS: &[&str] = &["unix executable file", "shell script"];
    let says = |words: &str| texts.iter().any(|t| has_phrase(&normalise(t), words));
    let mut parts = texts
        .iter()
        .flat_map(|t| std::iter::once(*t).chain(t.split_whitespace()));
    if SCRIPTS.iter().any(|w| says(w)) {
        Some(Kind::Run)
    } else if says("installer package") {
        Some(Kind::Install)
    } else {
        parts.find_map(opening_does)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_and_password_managers_are_told_from_ordinary_apps() {
        assert!(is_system_prompt("com.apple.SecurityAgent"));
        for id in [
            "com.1password.1password",
            "com.bitwarden.desktop",
            "com.apple.Passwords",
            "com.apple.keychainaccess",
        ] {
            assert!(is_password_manager(id) && !is_system_prompt(id), "{id}");
        }
        for id in ["com.apple.mail", "com.apple.Notes", "com.apple.Safari"] {
            assert!(!is_password_manager(id) && !is_system_prompt(id), "{id}");
        }
    }

    #[test]
    fn scripts_run_installers_install_and_apps_only_open() {
        assert_eq!(opening_does("setup.command"), Some(Kind::Run));
        assert_eq!(opening_does("Tool.PKG"), Some(Kind::Install));
        for name in [
            "report.pdf",
            ".sh",
            "Notes.app",
            "Sketchpad 4.2.dmg",
            "Taxes",
        ] {
            assert_eq!(opening_does(name), None, "{name}");
        }
        assert_eq!(
            opening_item_does(&["fix", "Yesterday 4 KB Terminal shell script"]),
            Some(Kind::Run)
        );
        assert_eq!(opening_item_does(&["Notes", "Application"]), None);
    }
}
