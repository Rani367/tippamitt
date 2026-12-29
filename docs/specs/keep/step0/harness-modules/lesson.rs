//! Doing it for the person, or showing them how. Decided by their own words, never by the model.

use crate::fastpath::plain;
use contract::{Point, Rect};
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
    "wie geht",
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
    let mut w = all.as_str();
    while let Some(rest) = LEADS.iter().find_map(|l| w.strip_prefix(l)) {
        w = rest;
    }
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
    if begins(SHOW) || (in_a_task && (begins(RATHER_SHOW) || ends(RATHER_SHOW))) {
        return Some(Wish::Show);
    }
    None
}

// ---- Has the person done it? ----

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
    /// Where a drag is meant to end.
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
                (left > 0 && inside)
                    || (now.digest != self.first.digest && has_typed && rests(pause / 2))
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
        // Something else came of it, such as a window that was closed. A flicker is not worth starting over.
        self.odd_for = if now.gone || elsewhere {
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
}
