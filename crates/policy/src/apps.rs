//! Which apps get special treatment, decided by bundle id.

use crate::text::{has_phrase, normalise};

/// Apps the agent must never operate, with the reason shown to the person.
pub(crate) fn off_limits(bundle_id: &str) -> Option<&'static str> {
    let id = bundle_id.to_ascii_lowercase();
    const SYSTEM_PROMPTS: &[&str] = &[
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
        "com.apple.systempreferences.securityremoteservice",
    ];
    const PASSWORD_MANAGERS: &[&str] = &[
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
    ];
    if SYSTEM_PROMPTS.iter().any(|p| id.starts_with(p)) {
        Some("This is a macOS security prompt. Only you can answer it.")
    } else if PASSWORD_MANAGERS.iter().any(|p| id.contains(p)) {
        Some("Password managers are off limits.")
    } else {
        None
    }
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

pub(crate) fn is_installer(bundle_id: &str) -> bool {
    starts_with_any(
        bundle_id,
        &[
            "com.apple.installer",
            "com.apple.appstore",
            "com.apple.softwareupdate",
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

/// Opening one of these runs code or installs something.
pub(crate) fn is_executable_name(name: &str) -> bool {
    const RUNNABLE: &[&str] = &[
        "app",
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
        "pkg",
        "mpkg",
        "dmg",
        "iso",
        "jar",
        "py",
        "rb",
        "pl",
        "prefpane",
        "mobileconfig",
        "safariextz",
        "webloc",
        "inetloc",
        "fileloc",
        "kext",
        "plugin",
        "saver",
        "exe",
        "msi",
        "bat",
    ];
    let name = name.trim().trim_end_matches('/').to_lowercase();
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && RUNNABLE.contains(&ext))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Program,
    /// A folder or a document.
    Plain,
    /// No ending and no kind. Finder hides the ending of apps, so this may be one.
    Unclear,
}

/// What a file list says about an item. `texts` are its name and columns.
pub(crate) fn item_kind(texts: &[&str]) -> Item {
    const PROGRAM: &[&str] = &[
        "application",
        "unix executable file",
        "shell script",
        "installer package",
        "disk image",
    ];
    const FOLDER: &[&str] = &[
        "folder",
        "carpeta",
        "dossier",
        "ordner",
        "pasta",
        "cartella",
        "フォルダ",
        "文件夹",
        "檔案夾",
        "مجلد",
        "תיקייה",
        "תיקיה",
    ];
    let normal: Vec<String> = texts.iter().map(|t| normalise(t)).collect();
    let says = |words: &[&str]| {
        let mut words = words.iter().map(|w| normalise(w));
        words.any(|w| normal.iter().any(|t| has_phrase(t, &w)))
    };
    let mut parts = texts
        .iter()
        .flat_map(|t| std::iter::once(*t).chain(t.split_whitespace()));
    if says(PROGRAM) || parts.clone().any(is_executable_name) {
        Item::Program
    } else if says(FOLDER) || parts.any(has_ending) {
        Item::Plain
    } else {
        Item::Unclear
    }
}

/// `report.pdf`, but not `v1.2 beta` or a size such as `4.5`.
pub(crate) fn has_ending(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ending)| {
        !stem.is_empty()
            && (1..=8).contains(&ending.len())
            && ending.chars().all(|c| c.is_ascii_alphanumeric())
            && ending.contains(|c: char| c.is_ascii_alphabetic())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_apps_are_recognised() {
        for id in [
            "com.apple.SecurityAgent",
            "com.1password.1password",
            "com.bitwarden.desktop",
            "com.apple.Passwords",
            "com.apple.keychainaccess",
        ] {
            assert!(off_limits(id).is_some(), "{id}");
        }
        for id in ["com.apple.mail", "com.apple.Notes", "com.apple.Safari"] {
            assert!(off_limits(id).is_none(), "{id}");
        }
    }

    #[test]
    fn runnable_files_are_recognised() {
        assert!(is_executable_name("setup.command"));
        assert!(is_executable_name("Tool.PKG"));
        assert!(!is_executable_name("report.pdf"));
        assert!(!is_executable_name(".sh"));
    }
}
