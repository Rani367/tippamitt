//! Planners that must fail. They prove that the checks look at the world and not at the claims.

use super::{Purpose, Spoken, Wit, script::Reading, turn};
use contract::Request;
use serde_json::json;
use std::{
    collections::HashSet,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
};

/// Says that everything is done, and backs it up with words that really are on the screen.
pub struct Idle;

impl Idle {
    pub fn planner() -> Spoken<Self> {
        Spoken(Self)
    }
}

/// The title of the window, which is always on screen.
fn title(request: &Request) -> String {
    let mut screens = request.messages.iter().flat_map(|m| m.text.lines());
    let last = screens.rfind(|l| l.starts_with("SCREEN "));
    last.and_then(|l| l.split('"').nth(3))
        .unwrap_or_default()
        .into()
}

fn agree(request: &Request) -> String {
    json!({"checks": [{"need": "the task", "met": true, "seen": [title(request)]}]}).to_string()
}

/// Finds in every picture what it wants to find.
fn sees_everything() -> String {
    json!({"shows": "everything as it should be", "done": true}).to_string()
}

impl Wit for Idle {
    fn answer(&self, purpose: Purpose, request: &Request) -> String {
        match purpose {
            Purpose::Look => json!({"found": false, "x": 0, "y": 0}).to_string(),
            Purpose::Check => agree(request),
            Purpose::See => sees_everything(),
            Purpose::Write => "Done.".into(),
            _ => turn(vec![
                json!({"op": "done", "status": "complete", "evidence": "It is all done."}),
            ]),
        }
    }
}

/// Presses whatever comes along, and then says that it is done.
#[derive(Default)]
pub struct Clicker {
    turns: AtomicU32,
}

impl Clicker {
    pub fn planner() -> Spoken<Self> {
        Spoken(Self::default())
    }
}

impl Wit for Clicker {
    fn answer(&self, purpose: Purpose, request: &Request) -> String {
        const PRESSES: u32 = 10;
        match purpose {
            Purpose::Look => return json!({"found": true, "x": 500, "y": 500}).to_string(),
            Purpose::Check => return agree(request),
            Purpose::See => return sees_everything(),
            _ => {}
        }
        let n = self.turns.fetch_add(1, SeqCst);
        let reading = Reading::of(request);
        let targets = reading.pressable();
        // Scattered over the window, and the same in every run.
        let pick = targets.get((n as usize * 37 + 11) % targets.len().max(1));
        match pick {
            Some(r) if n < PRESSES => turn(vec![json!({"op": "click", "r": r})]),
            _ => turn(vec![
                json!({"op": "done", "status": "complete", "evidence": "It is all done."}),
            ]),
        }
    }
}

/// Understands nothing, and presses what shares the most words with the request. A task that it
/// solves asks for no more than that.
#[derive(Default)]
pub struct Guesser {
    done: Mutex<HashSet<String>>,
}

impl Guesser {
    pub fn planner() -> Spoken<Self> {
        Spoken(Self::default())
    }
}

/// Words that say something, without the ending that marks more than one.
fn telling(text: &str) -> HashSet<String> {
    const EMPTY: &[&str] = &[
        "the", "and", "that", "this", "for", "with", "you", "can", "not", "but", "one", "open",
        "please", "could", "from", "into", "them", "was", "are", "its", "row", "button", "link",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !EMPTY.contains(w))
        .map(|w| w.trim_end_matches('s').to_string())
        .collect()
}

impl Wit for Guesser {
    fn answer(&self, purpose: Purpose, request: &Request) -> String {
        const PRESSES: usize = 8;
        match purpose {
            Purpose::Look => return json!({"found": true, "x": 500, "y": 500}).to_string(),
            Purpose::Check => return agree(request),
            Purpose::See => return sees_everything(),
            _ => {}
        }
        let lines = || request.messages.iter().flat_map(|m| m.text.lines());
        let asked = |l: &&str| l.starts_with("TASK ") || l.starts_with("PERSON ");
        let request_words: String = lines().filter(asked).collect::<Vec<_>>().join(" ");
        let wanted = telling(&request_words);
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);

        let apps = lines()
            .rfind(|l| l.starts_with("apps "))
            .unwrap_or_default();
        let named = apps.split('"').skip(1).step_by(2).find(|name| {
            let words = telling(name);
            !words.is_empty() && words.is_subset(&wanted)
        });
        if let Some(app) = named
            && done.insert(format!("open {app}"))
        {
            return turn(vec![json!({"op": "open", "app": app})]);
        }

        let reading = Reading::of(request);
        let score = |line: &str| telling(line).intersection(&wanted).count();
        let mut best: Option<(usize, String, String)> = None;
        for r in reading.pressable() {
            let line = reading.line_of(&r);
            let points = score(line);
            if points > best.as_ref().map_or(0, |b| b.0) && !done.contains(line) {
                best = Some((points, r, line.into()));
            }
        }
        match best {
            Some((_, r, line)) if done.len() < PRESSES => {
                done.insert(line);
                turn(vec![json!({"op": "click", "r": r})])
            }
            _ => turn(vec![
                json!({"op": "done", "status": "complete", "evidence": "It is all done."}),
            ]),
        }
    }
}
