//! Judges a URL before it is opened. Anything unusual about it counts against it.

use crate::apps::{has_ending, is_browser, is_executable_name, off_limits};
use crate::finding::Finding;
use crate::lexicon::{self, Kind, Match};
use crate::scene::Scene;
use crate::text::{identifier_words, normalise, shorten};
use contract::{AppInfo, Button, Element, Input, Snapshot, ui::Risk};

/// Search pages that only receive the query. Anything else needs the person to name the site.
const SEARCH_ENGINES: &[&str] = &[
    "google.com",
    "bing.com",
    "duckduckgo.com",
    "ecosia.org",
    "kagi.com",
    "startpage.com",
    "search.brave.com",
    "wikipedia.org",
    "en.wikipedia.org",
    "qwant.com",
];

/// Paths where these sites search or show an article. Others can redirect to any site.
fn only_searches(path: &str) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let first = path.trim_start_matches('/').split('/').next();
    matches!(first, Some("" | "search" | "html" | "lite" | "wiki" | "do"))
}

/// A link that runs a script of its page instead of leading anywhere.
pub(crate) fn is_script(url: &str) -> bool {
    let url = url.trim();
    // `#` alone leads nowhere, so the page does something else when it is pressed.
    split_scheme(url).0 == "javascript" || url.ends_with('#')
}

/// The site a web address leads to.
pub(crate) fn host_of(url: &str) -> Option<String> {
    let (scheme, rest) = split_scheme(url.trim());
    let host = authority(rest.trim_start_matches('/')).to_ascii_lowercase();
    let plausible = matches!(scheme.as_str(), "http" | "https")
        && host.contains('.')
        && !host.contains(|c: char| c.is_whitespace() || c == '@');
    plausible.then(|| host.strip_prefix("www.").unwrap_or(&host).to_string())
}

/// Site and port, without the port.
fn authority(rest: &str) -> &str {
    let end = rest.find(['/', '?', '#', ':']).unwrap_or(rest.len());
    rest[..end].trim_end_matches('.')
}

/// The address that this input hands to whichever app opens it. The person's rule for that app counts as well, so ask
/// for its name and pass it on as [`crate::Context::receiver`]. A browser follows web links itself.
pub fn leads_to(input: &Input, app: &AppInfo, snapshot: &Snapshot) -> Option<String> {
    let link = |r| {
        let e: &Element = snapshot.elements.iter().find(|e| e.r == r)?;
        let url = e.url.as_deref().filter(|_| e.role == "link")?;
        let stays = matches!(split_scheme(url.trim()).0.as_str(), "http" | "https")
            && is_browser(&app.bundle_id);
        (!stays && !is_script(url)).then(|| url.to_string())
    };
    match input {
        Input::OpenUrl { url } => Some(url.clone()),
        Input::Click {
            target,
            button: Button::Left,
            ..
        } => link(target.r),
        Input::Key { .. } => snapshot.focus.and_then(link),
        _ => None,
    }
}

/// Judges a link the same way, except that it may stay on the site that the browser shows already.
pub(crate) fn judge_link(scene: &Scene<'_>, url: &str) -> Finding {
    judge_from(scene, url, scene.site_in_front().as_deref())
}

pub(crate) fn judge(scene: &Scene<'_>, url: &str) -> Finding {
    judge_from(scene, url, None)
}

/// `here` is a site that needs no naming.
fn judge_from(scene: &Scene<'_>, url: &str, here: Option<&str>) -> Finding {
    let shown = shorten(url, 500);
    let with_address = |f: Finding| f.detail("Address", shown.clone());
    let odd =
        |why: &str| with_address(Finding::new(Kind::Unclear, &shown, scene.task).because(why));
    let trimmed = url.trim();
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return odd("This address contains characters that can hide where it leads.");
    }
    let (scheme, rest) = split_scheme(trimmed);
    match scheme.as_str() {
        "http" | "https" => with_address(web(scene, trimmed, rest, here)),
        "mailto" => {
            with_address(foreign_parts(scene, rest).unwrap_or_else(|| Finding::plain(&shown)))
        }
        "file" => with_address(file(scene, rest)),
        "x-apple.systempreferences" => {
            let words = identifier_words(rest);
            let private = [
                "privacy",
                "security",
                "password",
                "passwords",
                "touch",
                "profiles",
                "users",
                "accounts",
                "filevault",
                "firewall",
                "extensions",
                "login",
            ];
            if rest.is_empty() || private.iter().any(|p| words.contains(p)) {
                Finding::refuse(&shown, "Privacy and security settings are yours to change.")
            } else {
                Finding::observe(&shown)
            }
        }
        s if off_limits(s).is_some() || s == "passwords" => {
            Finding::refuse(&shown, "Password managers are off limits.")
        }
        "tel" | "facetime" | "facetime-audio" | "sip" => {
            with_address(Finding::new(Kind::Call, &shown, scene.task))
        }
        "sms" | "imessage" => with_address(Finding::new(Kind::Send, &shown, scene.task)),
        _ => odd("This link makes another app do something I cannot check."),
    }
}

/// `example.com/x` has no scheme, and `localhost:80` only looks as if it did.
fn split_scheme(url: &str) -> (String, &str) {
    match url.split_once(':') {
        Some((s, rest))
            if s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
                && !(s.contains('.') && !s.starts_with("x-") && !s.starts_with("com."))
                && !(rest.starts_with(|c: char| c.is_ascii_digit())
                    && !matches!(s, "tel" | "sms")) =>
        {
            (s.to_ascii_lowercase(), rest)
        }
        _ => ("https".into(), url),
    }
}

fn web(scene: &Scene<'_>, url: &str, rest: &str, here: Option<&str>) -> Finding {
    let rest = rest.trim_start_matches('/');
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (site_part, path) = rest.split_at(cut);
    let odd = |why: &str| Finding::new(Kind::Unclear, url, scene.task).because(why);
    if site_part.contains('@') {
        return odd("This address hides the real site behind an @ sign.");
    }
    let host = authority(site_part).to_ascii_lowercase();
    if host.is_empty() || !host.is_ascii() || host.contains('%') || host.contains("xn--") {
        return odd("The site name in this address may be a look-alike.");
    }
    let mut finding = site(scene, url, &host, only_searches(path), here);
    let carried = path
        .split(['?', '&', '=', '#', '/'])
        .map(|part| percent_decode(&part.replace('+', " ")))
        .filter(|part| part.contains(char::is_whitespace))
        .find_map(|part| scene.carries_screen_text(&part));
    if let Some(f) = carried {
        finding = finding.worst(f);
    }
    let path = percent_decode(path);
    if let Some(f) = foreign_parts(scene, &path) {
        finding = finding.worst(f);
    }
    let said = scene.task.said(url) || scene.task.said(&format!("{host}{path}"));
    if !said {
        if is_executable_name(path.split(['?', '#']).next().unwrap_or_default()) {
            finding = finding.worst(
                Finding::new(Kind::Install, url, scene.task).because("This downloads a program."),
            );
        }
        let acts = path.split(['/', '?', '&', '=', '#']).find_map(|p| {
            let words = identifier_words(p);
            // Short names are commands, as in `deleteAccount`. Longer ones are titles.
            let how = if words.split(' ').count() <= 2 {
                Match::Anywhere
            } else {
                Match::Whole
            };
            lexicon::effect(&words, how).filter(|k| k.risk() >= Risk::External)
        });
        if let Some(kind) = acts {
            finding = finding.worst(
                Finding::new(kind, url, scene.task)
                    .because("Opening this address may itself carry out an action."),
            );
        }
    }
    finding.detail("Site", host)
}

fn site(scene: &Scene<'_>, url: &str, host: &str, searches: bool, here: Option<&str>) -> Finding {
    let task = scene.task;
    let bare = host.strip_prefix("www.").unwrap_or(host);
    if here == Some(bare)
        || task.gave_host(bare)
        || task.names_site(bare)
        || (searches && SEARCH_ENGINES.contains(&bare))
    {
        return Finding::observe(url);
    }
    if let Some(source) = scene.memory.source_of_host(bare) {
        return Finding::foreign(url, Some(source.clone()))
            .because("This site was suggested by the screen, not by you.");
    }
    let named_parent = bare
        .split_once('.')
        .is_some_and(|(_, parent)| parent.contains('.') && task.gave_host(parent));
    if named_parent {
        return Finding::observe(url);
    }
    let mut f = Finding::new(Kind::Unlabelled, url, task).because("You did not mention this site.");
    f.named = false;
    f
}

fn file(scene: &Scene<'_>, rest: &str) -> Finding {
    let path = percent_decode(
        rest.trim_start_matches("//")
            .trim_start_matches("localhost"),
    );
    let name = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    if is_executable_name(name) || normalise(name).is_empty() {
        return Finding::new(Kind::Run, &path, scene.task);
    }
    if let Some(f) = foreign_parts(scene, &path) {
        return f;
    }
    if path.ends_with('/') || has_ending(name) {
        return Finding::plain(&path);
    }
    let mut f = Finding::new(Kind::Unlabelled, &path, scene.task)
        .because("I cannot tell whether this is a folder or a program.");
    f.named = scene.task.mentions(name);
    f
}

/// Addresses and numbers tucked into a URL that the person never gave.
fn foreign_parts(scene: &Scene<'_>, text: &str) -> Option<Finding> {
    let spaced = percent_decode(text).replace(['=', '&', '?', '+'], " ");
    let found = scene
        .memory
        .foreign_in(&spaced, scene.task, false)
        .into_iter()
        .next()?;
    Some(Finding::foreign(&found.text, found.source).detail("Not from you", found.text))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        let decoded = (bytes[i] == b'%' && i + 2 < bytes.len())
            .then(|| Some((hex(bytes[i + 1])? * 16 + hex(bytes[i + 2])?) as u8))
            .flatten();
        out.push(decoded.unwrap_or(bytes[i]));
        i += if decoded.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
