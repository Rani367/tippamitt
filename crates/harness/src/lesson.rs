//! Doing it for the person, or showing them how. Decided by their own words, never by the model.

use crate::fastpath::plain;
use contract::{Button, Element, Input, MediaAction, Point, Rect, Target, TypeMode, say};
use policy::{clean, shorten};
use std::time::Duration;

/// Said at the start of a request, after a greeting or a "please".
const SHOW: &[&str] = &[
    "show me how to",
    "show me how i",
    "show me how you",
    "show me how its done",
    "show me how it is done",
    "show me how that works",
    "show me how this works",
    "show me the steps",
    "show me what to click",
    "teach me",
    "walk me through",
    "guide me through",
    "talk me through",
    "how do i",
    "how do you",
    "how can i",
    "how would i",
    "how to",
    "i want to learn how",
    "i want to do it myself",
    "help me do it myself",
    "zeig mir wie",
    "zeigen sie mir wie",
    "bring mir bei",
    "wie kann ich",
    "wie mache ich",
    "wie macht man",
    "wie geht das",
    "wie geht man",
    "muestrame como",
    "ensename",
    "como puedo",
    "como se hace",
    "como hago",
    "montre moi comment",
    "montrez moi comment",
    "apprends moi",
    "comment faire",
    "comment je",
    "comment puis je",
    "comment est ce que je",
    "mostrami come",
    "fammi vedere come",
    "insegnami",
    "come faccio",
    "come si fa",
    "come posso",
    "mostra me como",
    "mostre me como",
    "me mostra como",
    "me mostre como",
    "me ensina",
    "ensina me",
    "como faco",
    "como posso",
    "laat me zien hoe",
    "leer me",
    "hoe kan ik",
    "hoe doe ik",
    "使い方を教えて",
    "やり方を教えて",
    "教我",
    "怎么",
    "怎麼",
    "如何",
];
/// Said in the middle of a lesson, or of ordinary work.
const RATHER_SHOW: &[&str] = &[
    "show me instead",
    "just show me",
    "let me do it",
    "ill do it myself",
    "i will do it myself",
    "let me try",
];
const RATHER_DO: &[&str] = &[
    "do it for me",
    "you do it",
    "just do it",
    "do it yourself",
    "can you do it",
    "please do it",
    "do the rest",
    "finish it for me",
    "take over",
    "mach du das",
    "mach es fur mich",
    "hazlo tu",
    "hazlo por mi",
    "fais le pour moi",
    "fais le",
    "fallo tu",
    "faz tu",
    "faz por mim",
    "doe jij het",
];
const LEADS: &[&str] = &[
    "please ",
    "hey tip ",
    "hi tip ",
    "tip ",
    "hey ",
    "ok ",
    "okay ",
    "so ",
    "um ",
    "uh ",
    "can you ",
    "could you ",
    "would you ",
    "no ",
    "bitte ",
    "por favor ",
    "sil te plait ",
    "actually ",
    "and ",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Show,
    Do,
}

/// `None` if the words say nothing about it.
pub fn wish(words: &str, in_a_task: bool) -> Option<Wish> {
    let all = plain(words);
    let w = without_leads(&all);
    let begins = |list: &[&str]| {
        list.iter().any(|p| {
            w.strip_prefix(p)
                .is_some_and(|r| r.is_empty() || r.starts_with(' ') || !p.is_ascii())
        })
    };
    // "Show me how to do it, no, just do it": the last word counts.
    let ends = |list: &[&str]| {
        list.iter().any(|p| {
            all.strip_suffix(p)
                .is_some_and(|r| r.is_empty() || r.ends_with(' '))
        })
    };
    if (in_a_task || w.contains(' ')) && ends(RATHER_DO) {
        return Some(Wish::Do);
    }
    if (begins(SHOW) && !is_no_lesson(w))
        || (in_a_task && (begins(RATHER_SHOW) || ends(RATHER_SHOW)))
    {
        return Some(Wish::Show);
    }
    later_clause(words).map(|_| Wish::Show)
}

/// "How do you do?", and questions about words and feelings that begin like one about a Mac.
fn is_no_lesson(w: &str) -> bool {
    let Some(rest) = w.strip_prefix("how do you ") else {
        return false;
    };
    let mut words = rest.split(' ');
    match words.next().unwrap_or_default() {
        "do" => matches!(words.next(), None | Some("tip" | "today")),
        first => ["say", "feel", "spell", "pronounce", "know", "like", "mean"].contains(&first),
    }
}

/// Where the question begins if a reason comes first, as in "I'd like to know this myself, so walk me through it".
fn later_clause(words: &str) -> Option<usize> {
    /// Plainly said to Tip.
    const TO_TIP: &[&str] = &[
        "show me how",
        "teach me",
        "walk me through",
        "guide me through",
        "talk me through",
        "zeig mir wie",
        "bring mir bei",
        "muestrame como",
        "ensename",
        "montre moi comment",
        "mostrami come",
        "insegnami",
        "me mostra como",
        "laat me zien hoe",
    ];
    /// The whole clause. What it is about was said before.
    const THAT: &[&str] = &[
        "how do i do that",
        "how do i do this",
        "how do i do it",
        "how can i do that",
        "how do you do that",
        "wie mache ich das",
        "wie geht das",
        "como lo hago",
        "como se hace",
        "comment je fais",
        "comment on fait",
        "come si fa",
        "come faccio",
        "como faco isso",
        "hoe doe ik dat",
    ];
    let mut starts = words.match_indices([',', '.', ';', '!']);
    starts.find_map(|(at, mark)| {
        let (before, clause) = (&words[..at], &words[at + mark.len()..]);
        let all = plain(clause);
        let w = without_leads(&all);
        // "Show me how much I spent" is no lesson, wherever it stands.
        let mut plainly = SHOW
            .iter()
            .filter(|p| TO_TIP.iter().any(|t| p.starts_with(t)));
        let is_it = THAT.contains(&w)
            || plainly.any(|p| {
                let rest = w.strip_prefix(p);
                rest.is_some_and(|r| r.is_empty() || r.starts_with(' '))
            });
        // "Write Sam that he should teach me" is a letter.
        (is_it && !policy::asks_to_reach_others(before)).then_some(at + mark.len())
    })
}

fn without_leads(all: &str) -> &str {
    let mut w = all;
    while let Some(rest) = LEADS.iter().find_map(|l| w.strip_prefix(l)) {
        w = rest;
    }
    w
}

/// What they want to learn, without the words that ask for it. "Show me how to send this" is about sending it.
pub fn about(words: &str) -> String {
    let (reason, question) = words.split_at(later_clause(words).unwrap_or_default());
    let all = plain(question);
    let w = without_leads(&all);
    let after = |p: &&str| w.strip_prefix(*p).map(str::trim_start);
    let rest = SHOW.iter().filter_map(after).min_by_key(|r| r.len());
    let Some(rest) = rest.filter(|r| !r.is_empty()) else {
        return words.into();
    };
    let mut starts = question.char_indices().map(|(at, _)| &question[at..]);
    let tail = starts.find(|tail| plain(tail) == rest).unwrap_or(question);
    format!("{reason} {}", tail.trim_start())
        .trim_start()
        .into()
}

/// Said when a step is done, or not worth waiting for.
const NEXT: &[&str] = &[
    "next",
    "next one",
    "next step",
    "done",
    "ok done",
    "ive done it",
    "i did it",
    "did it",
    "got it",
    "skip",
    "skip this",
    "weiter",
    "fertig",
    "hecho",
    "siguiente",
    "listo",
    "suivant",
    "cest fait",
    "avanti",
    "fatto",
    "proximo",
    "feito",
    "volgende",
    "klaar",
];

/// Whether these words only say that the lesson should go on.
pub fn is_next(words: &str) -> bool {
    NEXT.contains(&plain(words).as_str())
}

// ---- What to say about a step ----

/// Steps that the person can do themselves. Opening an app or scrolling is not what they want to learn.
pub fn can_be_shown(input: &Input) -> bool {
    part_of(input).is_some()
}

/// The words for one step, made from the real target and never from what the model says about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// Beside the thing.
    pub slip: String,
    /// The slip once the menu is open.
    pub inside: Option<String>,
    /// In the companion.
    pub whole: String,
}

/// `said` is what the person has asked for. Text that is not theirs is only an example.
pub fn tell(input: &Input, element: Option<&Element>, said: &[String]) -> Told {
    let name = |t: &Target| shorten(&clean(&t.name), 60);
    let one = |slip: String| Told {
        whole: slip.clone(),
        slip,
        inside: None,
    };
    match input {
        Input::Click { target, .. } if name(target).is_empty() => one(say!("Click here")),
        Input::Click {
            target,
            button: Button::Right,
            ..
        } => one(say!("Right-click “{name}”", name = name(target))),
        Input::Click { target, count, .. } if *count > 1 => {
            one(say!("Double-click “{name}”", name = name(target)))
        }
        Input::Click { target, .. } => {
            let name = name(target);
            let is_on = element.and_then(|e| e.states.checked);
            one(match (target.role.as_str(), is_on) {
                ("checkbox" | "switch", Some(true)) => say!("Untick “{name}”", name = name),
                ("checkbox" | "switch", _) => say!("Tick “{name}”", name = name),
                ("field" | "searchfield" | "textarea" | "editor", _) => {
                    say!("Click into “{name}”", name = name)
                }
                _ => say!("Click “{name}”", name = name),
            })
        }
        Input::Type { text, mode, .. } => {
            let is_theirs = {
                let (text, said) = (plain(text), plain(&said.join(" ")));
                format!(" {said} ").contains(&format!(" {text} "))
            };
            let text = shorten(&clean(text), 80);
            one(match (is_theirs, mode) {
                (true, TypeMode::Insert) => say!("Type “{text}”", text = text),
                // A date or a time in the form that the field has is no example, and typed behind the old one it is nothing.
                (_, TypeMode::Replace) => say!("Replace this with “{text}”", text = text),
                (false, _) => say!("Type it here, for example “{text}”", text = text),
            })
        }
        Input::Key { keys, .. } => one(say!("Press {keys}", keys = symbols(keys))),
        Input::Menu { path, .. } => {
            let first = path.first().map(|p| shorten(p, 40)).unwrap_or_default();
            let slip = say!("Open the {name} menu", name = first);
            let rest: Vec<String> = path[path.len().min(1)..]
                .iter()
                .map(|p| format!("“{}”", shorten(p, 60)))
                .collect();
            let Some(last) = rest.last() else {
                return one(slip);
            };
            Told {
                slip,
                inside: Some(say!("Choose {name}", name = last)),
                whole: say!(
                    "Choose {menu}, then {name}",
                    menu = first,
                    name = rest.join(" ▸ ")
                ),
            }
        }
        Input::Media { action } => one(match action {
            MediaAction::PlayPause => say!("Press the play key"),
            MediaAction::Next => say!("Press the next-track key"),
            MediaAction::Previous => say!("Press the previous-track key"),
            MediaAction::VolumeUp => say!("Press the volume-up key"),
            MediaAction::VolumeDown => say!("Press the volume-down key"),
            MediaAction::Mute => say!("Press the mute key"),
        }),
        Input::Drag { from, to, .. } => one(say!(
            "Drag “{name}” to “{place}”",
            name = name(from),
            place = name(to)
        )),
        Input::Select { target, text } => {
            let text = if text.is_empty() {
                name(target)
            } else {
                shorten(&clean(text), 60)
            };
            one(say!("Select “{name}”", name = text))
        }
        Input::Slide { target, to } => one(say!(
            "Move “{name}” to {percent}%",
            name = name(target),
            percent = to
        )),
        // None of them is left to the person.
        Input::Scroll { .. }
        | Input::Hover { .. }
        | Input::OpenApp { .. }
        | Input::OpenUrl { .. }
        | Input::FocusWindow { .. } => one(String::new()),
    }
}

/// `cmd+shift+s` as it stands in menus.
pub(crate) fn symbols(keys: &str) -> String {
    const ORDER: [char; 4] = ['⌃', '⌥', '⇧', '⌘'];
    let mut parts: Vec<&str> = keys.split('+').map(str::trim).collect();
    let last = parts.pop().unwrap_or_default();
    let held: Vec<char> = parts
        .iter()
        .filter_map(|p| match p.to_lowercase().as_str() {
            "cmd" | "command" => Some('⌘'),
            "shift" => Some('⇧'),
            "opt" | "option" | "alt" => Some('⌥'),
            "ctrl" | "control" => Some('⌃'),
            _ => None,
        })
        .collect();
    let mut out: String = ORDER.iter().filter(|c| held.contains(c)).collect();
    let key = match last.to_lowercase().as_str() {
        "return" | "enter" => "Return",
        "escape" | "esc" => "Esc",
        "delete" | "backspace" => "Delete",
        "tab" => "Tab",
        "space" => "Space",
        "up" => "↑",
        "down" => "↓",
        "left" => "←",
        "right" => "→",
        "page_up" | "pageup" => "Page Up",
        "page_down" | "pagedown" => "Page Down",
        "home" => "Home",
        "end" => "End",
        "plus" => "+",
        "minus" => "-",
        _ => &last.to_uppercase(),
    };
    if !out.is_empty() && key.chars().count() > 1 {
        out.push(' ');
    }
    out + key
}

// ---- Has the person done it? ----

/// What the person has to do for a step. `None` if it is not theirs to do.
pub fn part_of(input: &Input) -> Option<Part> {
    Some(match input {
        Input::Click { button, count, .. } => Part::Press {
            right: *button == Button::Right,
            twice: *count > 1,
        },
        Input::Type { text, .. } => Part::Type { text: text.clone() },
        Input::Key { .. } | Input::Media { .. } => Part::Keys,
        Input::Menu { .. } => Part::Menu,
        // Words are selected by letting go of the button inside the thing.
        Input::Select { .. } => Part::Press {
            right: false,
            twice: false,
        },
        Input::Drag { .. } => Part::Drag,
        Input::Slide { .. } => Part::Slide,
        Input::Scroll { .. }
        | Input::Hover { .. }
        | Input::OpenApp { .. }
        | Input::OpenUrl { .. }
        | Input::FocusWindow { .. } => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Press {
        right: bool,
        twice: bool,
    },
    /// The item of a menu. Its frame is known only while the menu is open.
    Menu,
    Type {
        text: String,
    },
    Keys,
    /// Let go inside `Now::goal`.
    Drag,
    /// The value has changed, and the hand has let go of it.
    Slide,
}

/// What can be seen without looking at the keys that were pressed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    /// Buttons let go since the Mac started.
    pub left: u32,
    pub right: u32,
    pub pointer: Point,
    pub since_key: Duration,
    pub since_touch: Duration,
    /// Where the marked thing is, if it can be seen.
    pub frame: Option<Rect>,
    /// Where a drag is meant to end, or the title that opens the menu.
    pub goal: Option<Rect>,
    /// It is no longer in the app at all.
    pub gone: bool,
    /// Its value, or whether it is ticked, chosen or open.
    pub state: String,
    /// Which window is in front, and a digest of what it shows.
    pub window: u64,
    pub digest: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    NotYet,
    Did,
    SomethingElse,
}

pub struct Judge {
    part: Part,
    first: Now,
    last: Now,
    presses: u32,
    elapsed: Duration,
    odd_for: Duration,
}

impl Judge {
    pub fn new(part: Part, now: Now) -> Self {
        Self {
            part,
            last: now.clone(),
            first: now,
            presses: 0,
            elapsed: Duration::ZERO,
            odd_for: Duration::ZERO,
        }
    }

    /// `step` is the time since the last call, and `pause` how long somebody rests who has finished typing.
    pub fn see(&mut self, now: Now, step: Duration, pause: Duration) -> Progress {
        self.elapsed += step;
        // Where it was a moment ago: pressing a button often takes the button away.
        let frame = now.frame.or(self.last.frame);
        let is_in = |f: Option<Rect>| {
            f.is_some_and(|f| {
                Rect {
                    x: f.x - 4.0,
                    y: f.y - 4.0,
                    w: f.w + 8.0,
                    h: f.h + 8.0,
                }
                .contains(now.pointer)
            })
        };
        let (inside, arrived) = (is_in(frame), is_in(now.goal));
        let (left, right) = (
            now.left.wrapping_sub(self.last.left),
            now.right.wrapping_sub(self.last.right),
        );
        let has_typed = now.since_key < self.elapsed;
        let rests = |time: Duration| now.since_key.min(now.since_touch) >= time;
        let elsewhere = now.window != self.first.window;
        let did = match &self.part {
            Part::Press {
                right: wants_right,
                twice,
            } => {
                if inside {
                    self.presses += if *wants_right { right } else { left };
                }
                self.presses >= if *twice { 2 } else { 1 }
                    || (now.state != self.first.state && !now.gone)
            }
            Part::Menu => {
                self.presses += u32::from(arrived) * left;
                // Whoever is quick has chosen before anybody could see the open menu.
                let has_opened = has_typed || self.presses > 0;
                (left > 0 && inside)
                    || (now.digest != self.first.digest && has_opened && rests(pause / 2))
            }
            Part::Type { text } => {
                let (has, had) = (plain(&now.state), plain(&self.first.state));
                let wanted = plain(text);
                (!wanted.is_empty() && has.contains(&wanted) && !had.contains(&wanted))
                    || (has_typed && has != had && !has.is_empty() && rests(pause * 2))
            }
            Part::Drag => left > 0 && arrived,
            Part::Slide => now.state != self.first.state && rests(Duration::from_millis(400)),
            Part::Keys => {
                has_typed && (elsewhere || now.digest != self.first.digest || rests(pause / 2))
            }
        };
        // A field may drop what it cannot read, and then nobody would ever see that something was typed.
        let is_dropped =
            matches!(self.part, Part::Type { .. }) && has_typed && rests(pause * 4) && !did;
        // Something else came of it, such as a window that was closed. A flicker is not worth starting over.
        self.odd_for = if now.gone || elsewhere || is_dropped {
            self.odd_for + step
        } else {
            Duration::ZERO
        };
        let odd = self.odd_for >= Duration::from_millis(600);
        self.last = Now { frame, ..now };
        if did {
            Progress::Did
        } else if odd {
            Progress::SomethingElse
        } else {
            Progress::NotYet
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_wish_to_learn_is_told_from_an_order() {
        for w in [
            "Show me how to turn on dark mode",
            "how do I export this as a PDF?",
            "Hey Tip, could you show me how to rename a file",
            "teach me to use Numbers",
            "um, walk me through making a new calendar",
            "Zeig mir, wie ich ein PDF exportiere",
            "Wie kann ich das drucken?",
            "Muéstrame cómo crear una carpeta",
            "Montre-moi comment imprimer",
            "comment est-ce que je change le fond d’écran",
            "Mostrami come si stampa",
            "come faccio a stampare",
            "Me mostra como imprimir",
            "Laat me zien hoe ik dit print",
            "怎么导出PDF",
            "I'd like to know this myself, so walk me through switching to dark mode",
            "I always forget. Show me how to print this",
            "there's a scan in downloads and I want it to be called Lease, how do I do that",
        ] {
            assert_eq!(wish(w, false), Some(Wish::Show), "{w}");
        }
        for w in [
            "Show me the meetings for tomorrow",
            "show me how much I spent",
            "show me Calendar",
            "show me how many mails came",
            "turn on dark mode",
            "however you like, clean this up",
            "howdy",
            "find the mail about how to print",
            "open the page How to bake bread",
            "write Sam how to get here",
            "where do I change the text size",
            "show me where the archive is",
            "tell Dana I am free, teach me is what she wrote",
            "open Notes, show me how much I spent",
            "send Dana a message, how do I do that on her phone",
            "mail Sam the scan, how do I do that",
        ] {
            assert_eq!(wish(w, false), None, "{w}");
        }
        assert_eq!(wish("Actually, you do it", true), Some(Wish::Do));
        assert_eq!(wish("do it for me", true), Some(Wish::Do));
        assert_eq!(wish("no, just show me", true), Some(Wish::Show));
        assert_eq!(
            wish("show me how to print, no, just do it", false),
            Some(Wish::Do)
        );
        assert_eq!(wish("make it blue", true), None);
    }

    #[test]
    fn what_a_lesson_is_about_is_left_without_the_question() {
        for (words, wanted) in [
            (
                "Show me how to send this mail to Sam",
                "send this mail to Sam",
            ),
            (
                "Hey Tip, how do I delete Dana’s note?",
                "delete Dana’s note?",
            ),
            ("Montre-moi comment imprimer ça", "imprimer ça"),
            ("Teach me", "Teach me"),
            (
                "I always forget. Show me how to print this",
                "I always forget. print this",
            ),
            ("Send it to Sam", "Send it to Sam"),
        ] {
            assert_eq!(about(words), wanted, "{words}");
        }
    }

    fn input_on(role: &str, name: &str) -> Target {
        Target {
            r: contract::Ref(1),
            role: role.into(),
            name: name.into(),
            confirmed_name: true,
            identifier: None,
            secure: false,
            multiline: false,
            frame: None,
            point: None,
        }
    }

    #[test]
    fn a_step_is_told_in_the_words_of_the_real_thing() {
        let said = ["make a list called Groceries".to_string()];
        let slip = |input: Input, checked: Option<bool>| {
            let mut e = crate::fixture::el(1, "checkbox", "Wi-Fi");
            e.states.checked = checked;
            tell(&input, Some(&e), &said).slip
        };
        let click = |role, name, button, count| Input::Click {
            target: input_on(role, name),
            button,
            count,
        };
        let typing = |text: &str, mode| Input::Type {
            target: input_on("field", "Title"),
            text: text.into(),
            mode,
        };
        let on = Some(true);
        for (input, checked, wanted) in [
            (
                click("button", "Save", Button::Left, 1),
                None,
                "Click “Save”",
            ),
            (click("button", "", Button::Left, 1), None, "Click here"),
            (
                click("checkbox", "Wi-Fi", Button::Left, 1),
                on,
                "Untick “Wi-Fi”",
            ),
            (
                click("checkbox", "Wi-Fi", Button::Left, 1),
                Some(false),
                "Tick “Wi-Fi”",
            ),
            (
                click("field", "Title", Button::Left, 1),
                None,
                "Click into “Title”",
            ),
            (
                click("row", "a.pdf", Button::Left, 2),
                None,
                "Double-click “a.pdf”",
            ),
            (
                click("row", "a.pdf", Button::Right, 1),
                None,
                "Right-click “a.pdf”",
            ),
            (
                typing("Groceries", TypeMode::Insert),
                None,
                "Type “Groceries”",
            ),
            (
                typing("Groceries", TypeMode::Replace),
                None,
                "Replace this with “Groceries”",
            ),
            (
                typing("01/02/2030", TypeMode::Replace),
                None,
                "Replace this with “01/02/2030”",
            ),
            (
                typing("Harbour", TypeMode::Insert),
                None,
                "Type it here, for example “Harbour”",
            ),
            (
                Input::Slide {
                    target: input_on("slider", "Speed"),
                    to: 40,
                },
                None,
                "Move “Speed” to 40%",
            ),
        ] {
            assert_eq!(slip(input, checked), wanted);
        }
    }

    #[test]
    fn keys_look_as_they_do_in_menus() {
        for (keys, wanted) in [
            ("cmd+s", "⌘S"),
            ("cmd+shift+opt+n", "⌥⇧⌘N"),
            ("return", "Return"),
            ("cmd+return", "⌘ Return"),
            ("cmd+plus", "⌘+"),
            ("shift+down", "⇧↓"),
        ] {
            assert_eq!(symbols(keys), wanted);
        }
    }

    #[test]
    fn next_is_only_what_says_nothing_else() {
        assert!(is_next("Next!") && is_next("I’ve done it") && is_next("C’est fait"));
        assert!(!is_next("next week") && !is_next("done with Sam") && !is_next(""));
    }

    fn at(x: f64, y: f64) -> Point {
        Point { x, y }
    }
    fn start() -> Now {
        Now {
            left: 7,
            right: 2,
            pointer: at(500.0, 500.0),
            since_key: MS(90_000),
            since_touch: MS(90_000),
            frame: Some(Rect {
                x: 100.0,
                y: 100.0,
                w: 80.0,
                h: 24.0,
            }),
            window: 1,
            digest: 1,
            ..Now::default()
        }
    }
    fn see(j: &mut Judge, n: Now) -> Progress {
        j.see(n, MS(50), MS(1500))
    }
    fn press(right: bool, twice: bool) -> Judge {
        Judge::new(Part::Press { right, twice }, start())
    }

    #[test]
    fn a_press_counts_only_on_the_thing_itself() {
        let mut j = press(false, false);
        assert_eq!(
            see(&mut j, Now { left: 8, ..start() }),
            Progress::NotYet,
            "somewhere else"
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 8,
                    pointer: at(120.0, 110.0),
                    ..start()
                }
            ),
            Progress::NotYet,
            "only on the way there"
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 9,
                    pointer: at(120.0, 110.0),
                    ..start()
                }
            ),
            Progress::Did
        );
        // The button is gone by the time it is looked at.
        let mut j = press(false, false);
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 8,
                    pointer: at(120.0, 110.0),
                    frame: None,
                    gone: true,
                    window: 2,
                    ..start()
                }
            ),
            Progress::Did
        );
    }
    #[test]
    fn the_right_button_and_two_clicks_are_told_apart() {
        let on = at(120.0, 110.0);
        let mut j = press(true, false);
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 8,
                    pointer: on,
                    ..start()
                }
            ),
            Progress::NotYet
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 8,
                    right: 3,
                    pointer: on,
                    ..start()
                }
            ),
            Progress::Did
        );
        let mut j = press(false, true);
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 8,
                    pointer: on,
                    ..start()
                }
            ),
            Progress::NotYet
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 9,
                    pointer: on,
                    ..start()
                }
            ),
            Progress::Did
        );
    }
    #[test]
    fn the_keyboard_and_voiceover_work_as_well() {
        let mut j = press(false, false);
        assert_eq!(
            see(
                &mut j,
                Now {
                    state: "checked".into(),
                    since_key: MS(10),
                    ..start()
                }
            ),
            Progress::Did
        );
    }
    #[test]
    fn typing_ends_with_the_right_words_or_with_a_rest() {
        let part = || Part::Type {
            text: "Harbour report".into(),
        };
        let mut j = Judge::new(part(), start());
        assert_eq!(
            see(
                &mut j,
                Now {
                    state: "Harbour rep".into(),
                    since_key: MS(1),
                    ..start()
                }
            ),
            Progress::NotYet
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    state: "Harbour report".into(),
                    since_key: MS(1),
                    ..start()
                }
            ),
            Progress::Did
        );
        let mut j = Judge::new(part(), start());
        for i in 1..=59 {
            assert_eq!(
                see(
                    &mut j,
                    Now {
                        state: "My own title".into(),
                        since_key: MS(i * 50 - 40),
                        ..start()
                    }
                ),
                Progress::NotYet,
                "{i}"
            );
        }
        assert_eq!(
            see(
                &mut j,
                Now {
                    state: "My own title".into(),
                    since_key: MS(3_000 - 10),
                    ..start()
                }
            ),
            Progress::NotYet
        );
        for _ in 0..3 {
            see(
                &mut j,
                Now {
                    state: "My own title".into(),
                    since_key: MS(3_050),
                    ..start()
                },
            );
        }
        assert_eq!(
            see(
                &mut j,
                Now {
                    state: "My own title".into(),
                    since_key: MS(3_100),
                    ..start()
                }
            ),
            Progress::Did
        );
    }
    #[test]
    fn a_window_that_is_closed_instead_is_noticed_and_a_flicker_is_not() {
        let mut j = press(false, false);
        for _ in 0..5 {
            assert_eq!(
                see(
                    &mut j,
                    Now {
                        window: 2,
                        frame: None,
                        ..start()
                    }
                ),
                Progress::NotYet
            );
        }
        assert_eq!(see(&mut j, start()), Progress::NotYet);
        for _ in 0..11 {
            assert_eq!(
                see(
                    &mut j,
                    Now {
                        window: 2,
                        frame: None,
                        ..start()
                    }
                ),
                Progress::NotYet
            );
        }
        assert_eq!(
            see(
                &mut j,
                Now {
                    window: 2,
                    frame: None,
                    ..start()
                }
            ),
            Progress::SomethingElse
        );
    }
    #[test]
    fn a_shortcut_shows_in_what_it_does() {
        let mut j = Judge::new(Part::Keys, start());
        assert_eq!(
            see(
                &mut j,
                Now {
                    digest: 2,
                    ..start()
                }
            ),
            Progress::NotYet,
            "a clock moved, no key was pressed"
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    digest: 3,
                    since_key: MS(20),
                    ..start()
                }
            ),
            Progress::Did
        );
    }

    #[test]
    fn a_menu_is_done_with_its_item_and_not_with_its_title() {
        let title = Some(Rect {
            x: 60.0,
            y: 0.0,
            w: 40.0,
            h: 24.0,
        });
        let first = Now {
            frame: None,
            goal: title,
            ..start()
        };
        let opened = Now {
            left: 8,
            pointer: at(70.0, 10.0),
            ..first.clone()
        };
        let mut j = Judge::new(Part::Menu, first.clone());
        assert_eq!(see(&mut j, opened.clone()), Progress::NotYet, "only open");
        let chosen = Now {
            left: 9,
            pointer: at(120.0, 110.0),
            frame: start().frame,
            ..opened.clone()
        };
        assert_eq!(see(&mut j, chosen), Progress::Did);

        // Too quick to be seen in the menu, but the window has changed since.
        let mut j = Judge::new(Part::Menu, first.clone());
        assert_eq!(see(&mut j, opened.clone()), Progress::NotYet);
        assert_eq!(
            see(
                &mut j,
                Now {
                    digest: 2,
                    ..opened
                }
            ),
            Progress::Did
        );
        let mut j = Judge::new(Part::Menu, first.clone());
        assert_eq!(
            see(
                &mut j,
                Now {
                    left: 8,
                    digest: 2,
                    ..first
                }
            ),
            Progress::NotYet,
            "pressed somewhere else"
        );
    }

    #[test]
    fn a_drag_ends_inside_its_goal_and_a_slider_when_it_is_let_go() {
        let goal = Some(Rect {
            x: 400.0,
            y: 400.0,
            w: 200.0,
            h: 200.0,
        });
        let first = Now { goal, ..start() };
        let mut j = Judge::new(Part::Drag, first.clone());
        let short = Now {
            left: 8,
            pointer: at(120.0, 110.0),
            ..first.clone()
        };
        assert_eq!(see(&mut j, short), Progress::NotYet, "let go too early");
        assert_eq!(see(&mut j, Now { left: 9, ..first }), Progress::Did);

        let mut j = Judge::new(Part::Slide, start());
        let moving = Now {
            state: "31".into(),
            since_touch: MS(10),
            ..start()
        };
        assert_eq!(
            see(&mut j, moving.clone()),
            Progress::NotYet,
            "still in their hand"
        );
        assert_eq!(
            see(
                &mut j,
                Now {
                    since_touch: MS(450),
                    ..moving
                }
            ),
            Progress::Did
        );
    }

    #[test]
    fn a_field_that_drops_what_was_typed_does_not_hold_up_the_lesson() {
        let part = Part::Type {
            text: "01/02/2030".into(),
        };
        let now = |since_key| Now {
            since_key,
            since_touch: MS(60_000),
            state: "30/12/2029".into(),
            ..Now::default()
        };
        let mut judge = Judge::new(part, now(MS(60_000)));
        let pause = MS(100);
        assert_eq!(judge.see(now(MS(10)), MS(50), pause), Progress::NotYet);
        let mut last = Progress::NotYet;
        for i in 1..40 {
            last = judge.see(now(MS(10 + i * 50)), MS(50), pause);
            if last != Progress::NotYet {
                break;
            }
        }
        assert_eq!(last, Progress::SomethingElse);
    }
}
