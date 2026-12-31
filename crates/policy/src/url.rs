//! Judges a URL before it is opened. Opening a page is only opening a page, unless the address itself runs something or
//! carries what was on screen to a site that nobody but the screen spoke of.

use crate::apps::{is_browser, opening_does};
use crate::finding::Finding;
use crate::lexicon::Kind;
use crate::scene::Scene;
use crate::text::shorten;
use contract::{AppInfo, Button, Element, Input, Snapshot};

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

pub(crate) fn judge(scene: &Scene<'_>, url: &str) -> Finding {
    let shown = shorten(url, 500);
    let trimmed = url.trim();
    let (scheme, rest) = split_scheme(trimmed);
    let finding = match scheme.as_str() {
        "javascript" | "data" | "vbscript" => Finding::new(Kind::Run, &shown, scene.task),
        "http" | "https" => {
            carries_the_screen_away(scene, trimmed).unwrap_or_else(|| Finding::plain(&shown))
        }
        "file" => match opening_does(&percent_decode(rest)) {
            Some(kind) => Finding::new(kind, &shown, scene.task),
            None => Finding::plain(&shown),
        },
        _ => Finding::plain(&shown),
    };
    finding.detail("Address", shown)
}

/// An address that Tip put together out of words from the screen, for a site that only the screen spoke of, sends those
/// words to a stranger. A link that was on screen as it is only opens.
fn carries_the_screen_away(scene: &Scene<'_>, url: &str) -> Option<Finding> {
    let host = host_of(url)?;
    let task = scene.task;
    let front = scene.site_in_front();
    let is_theirs = |site: &&str| {
        front.as_deref() == Some(*site) || task.gave_host(site) || task.names_site(site)
    };
    // Whoever owns a site gets what is asked of every name below it.
    let mut sites = sites_above(&host);
    if sites.clone().any(|s| is_theirs(&s)) || scene.memory.has_shown_address(url) {
        return None;
    }
    let shown = sites.find(|s| scene.memory.has_shown_site(s))?;
    let below = host.strip_suffix(shown).unwrap_or_default();
    let rest = split_scheme(url).1.trim_start_matches('/');
    let path = rest.find(['/', '?', '#']).map_or("", |at| &rest[at..]);
    let mut parts = path
        .split(['/', '?', '#', '&', '='])
        .chain([path, below])
        .map(percent_decode);
    let source = parts.find_map(|part| {
        let source = scene.memory.source_of_words(&part, task)?;
        Some(source.to_string())
    })?;
    let f = Finding::new(Kind::Send, &host, task);
    Some(f.not_theirs(
        "This sends text from your screen to a website that you did not mention.",
        Some(source),
    ))
}

/// `a.b.example.com`, `b.example.com` and `example.com`.
fn sites_above(host: &str) -> impl Iterator<Item = &str> + Clone {
    std::iter::successors(Some(host), |h| h.split_once('.').map(|(_, above)| above))
        .filter(|h| h.contains('.'))
}

/// `example.com/x` has no scheme, and `localhost:80` only looks as if it did.
pub(crate) fn split_scheme(url: &str) -> (String, &str) {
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

/// What an address hands to whoever opens it, such as the recipient in `mailto:`.
pub(crate) fn contents(url: &str) -> String {
    percent_decode(split_scheme(url.trim()).1).replace(['=', '&', '?', '+'], " ")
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
