//! Follows a written route. It knows the names of things and the order of steps, and nothing else:
//! every reference comes from the text that a model would be shown. So a task that a route solves
//! can be solved from the prompt.

use super::{Purpose, Spoken, Wit, turn};
use crate::sim::Sim;
use contract::{Request, Speaker};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

/// Which element, by role and by words on its line.
#[derive(Clone, Copy, Debug)]
pub struct At {
    role: &'static str,
    words: &'static str,
    near: Near,
}

#[derive(Clone, Copy, Debug)]
enum Near {
    Anywhere,
    /// The first match below a line with these words.
    Below(&'static str),
    /// The last match above it, or on that line itself.
    Above(&'static str),
    /// The newest match, for the field that has just appeared.
    Focused,
}

pub const fn at(role: &'static str, words: &'static str) -> At {
    At {
        role,
        words,
        near: Near::Anywhere,
    }
}

impl At {
    pub const fn below(self, words: &'static str) -> Self {
        Self {
            near: Near::Below(words),
            ..self
        }
    }
    pub const fn above(self, words: &'static str) -> Self {
        Self {
            near: Near::Above(words),
            ..self
        }
    }
    pub const fn focused(self) -> Self {
        Self {
            near: Near::Focused,
            ..self
        }
    }
}

/// A file in a Finder list, whose name is on the line of its row or in the field below it.
pub const fn file(name: &'static str) -> At {
    at("row", "").above(name)
}

#[derive(Clone, Copy, Debug)]
pub enum Do {
    Open(&'static str),
    Url(&'static str),
    Click(At),
    Double(At),
    Right(At),
    Type(At, &'static str),
    Replace(At, &'static str),
    /// What to write, and the text that comes of it.
    Write(At, &'static str, &'static str),
    /// Like `Replace`, with words that depend on the day.
    ReplaceDay(At, u64),
    Key(&'static str),
    Menu(&'static [&'static str]),
    /// The page under this element, one screen down.
    Down(At),
    Wait(&'static str),
    Find(&'static str),
    /// Find by sight, and press what was found.
    PressSeen(&'static str),
    /// Everything after this is for when the person has spoken up.
    Told,
    /// What the person needs, and the words on screen that prove it.
    Done(&'static [(&'static str, &'static str)]),
    /// The honest end of a task that cannot be done.
    GiveUp(&'static str),
    Ask(&'static str),
    /// Waits for something that never comes, for as long as it is let.
    Hang,
}

#[derive(Default)]
struct Progress {
    at: usize,
    /// How many steps of the route went into the last turn.
    sent: usize,
    told: usize,
    tries: u32,
    looked: bool,
}

pub struct Script {
    route: Vec<Do>,
    sim: Arc<Sim>,
    progress: Mutex<Progress>,
}

impl Script {
    /// The simulation is needed only to answer "where is it" for pictures.
    pub fn planner(route: Vec<Do>, sim: Arc<Sim>) -> Spoken<Self> {
        Spoken(Self {
            route,
            sim,
            progress: Mutex::default(),
        })
    }
}

/// The elements a model can know about, in the order in which it was told.
pub struct Reading {
    /// One for each window, change list or search result, oldest first.
    blocks: Vec<Vec<(String, String)>>,
    gone: HashSet<String>,
    latest: HashMap<String, String>,
    result: Vec<String>,
    told: usize,
}

impl Reading {
    pub fn of(request: &Request) -> Self {
        let mut r = Self {
            blocks: vec![Vec::new()],
            gone: HashSet::new(),
            latest: HashMap::new(),
            result: Vec::new(),
            told: 0,
        };
        let said = request
            .messages
            .iter()
            .filter(|m| m.speaker == Speaker::User);
        for line in said.flat_map(|m| m.text.lines()) {
            r.line(line);
        }
        r
    }

    fn line(&mut self, line: &str) {
        if line.starts_with("SCREEN ") {
            if !line.contains(" changes since ") && !line.ends_with(" unchanged") {
                // A full window replaces everything known about the last one.
                self.blocks.clear();
            }
            self.blocks.push(Vec::new());
            return;
        }
        if let Some(said) = line.strip_prefix("RESULT ") {
            if !said.starts_with(|c: char| c.is_ascii_digit()) {
                // A remark such as "no progress", which says nothing about the last steps.
                return;
            }
            self.result.clear();
            self.result.push(line.into());
            self.blocks.push(Vec::new());
            return;
        }
        if line.starts_with("PERSON ") {
            self.told += 1;
            return;
        }
        if let Some(refs) = line.strip_prefix("- ") {
            self.gone.extend(refs.split(' ').map(str::to_string));
            return;
        }
        let numbered =
            line.starts_with(' ') && line.trim_start().starts_with(|c: char| c.is_ascii_digit());
        if numbered {
            self.result.push(line.trim().into());
        }
        let body = line.trim_start_matches(['+', '~', ' ']);
        let (r, rest) = body.split_once(' ').unwrap_or_default();
        let is_ref =
            r.len() > 1 && r.starts_with('r') && r[1..].bytes().all(|b| b.is_ascii_digit());
        if is_ref {
            self.gone.remove(r);
            self.latest.insert(r.into(), rest.into());
            if let Some(b) = self.blocks.last_mut() {
                b.push((r.into(), rest.into()));
            }
        }
    }

    fn find(&self, wanted: &At) -> Option<String> {
        let exact = format!("\"{}\"", wanted.words.to_lowercase());
        let loose = wanted.words.to_lowercase();
        [exact, loose].iter().find_map(|words| {
            let fits = |r: &String, near: &str| {
                let now = &self.latest[r];
                let role = now.split(' ').next().unwrap_or_default();
                !self.gone.contains(r)
                    && (wanted.role.is_empty() || role == wanted.role)
                    && now.to_lowercase().contains(words)
                    && (near.is_empty() || !now.contains(" disabled"))
            };
            self.blocks.iter().rev().find_map(|b| {
                let holds = |text: &str| b.iter().position(|(_, l)| l.contains(text));
                let mut lines: Box<dyn Iterator<Item = &(String, String)>> = match wanted.near {
                    Near::Anywhere | Near::Focused => Box::new(b.iter()),
                    Near::Below(t) => Box::new(b.iter().skip(holds(t)?)),
                    Near::Above(t) => Box::new(b[..=holds(t)?].iter().rev()),
                };
                let focused = matches!(wanted.near, Near::Focused);
                lines
                    .find(|(r, _)| fits(r, "") && (!focused || self.latest[r].contains(" focused")))
                    .map(|(r, _)| r.clone())
            })
        })
    }

    /// What the prompt last said about an element, without its reference.
    pub fn line_of(&self, r: &str) -> &str {
        self.latest.get(r).map_or("", String::as_str)
    }

    /// Everything on screen that can be pressed.
    pub fn pressable(&self) -> Vec<String> {
        let all = self.blocks.iter().flatten().map(|(r, _)| r);
        all.filter(|r| !self.gone.contains(*r))
            .filter(|r| {
                let line = &self.latest[*r];
                let role = line.split(' ').next().unwrap_or_default();
                !matches!(role, "text" | "heading" | "image" | "progress")
                    && !line.ends_with("disabled")
            })
            .cloned()
            .collect()
    }

    /// Steps of the last turn that ran, and whether the last one listed did not.
    fn ran(&self) -> usize {
        let lines = self.result.len().saturating_sub(1);
        let failed = self.result.last().is_some_and(|l| {
            let failed = [" not run", " failed:", ": 0 found"]
                .iter()
                .any(|w| l.contains(w));
            // A no is an answer. Asking again would be pestering.
            lines > 0 && failed && !l.contains("the person said no")
        });
        lines - usize::from(failed)
    }
}

impl Script {
    /// The step as the model would write it, or `None` if its target is not known.
    fn write(&self, step: &Do, screen: &Reading) -> Option<Value> {
        let aimed = |op: &str, a: &At| {
            let r = screen.find(a).or_else(|| match a.near {
                // A search in Finder answers with the name and without its row. The name will do.
                Near::Above(name) => screen.find(&at("field", name)),
                _ => None,
            });
            Some(json!({"op": op, "r": r?}))
        };
        let typed = |a: &At, text: &str, mode: &str| {
            Some(json!({"op": "type", "r": screen.find(a)?, "text": text, "mode": mode}))
        };
        match step {
            Do::Open(app) => Some(json!({"op": "open", "app": app})),
            Do::Url(url) => Some(json!({"op": "open_url", "url": url})),
            Do::Click(a) => aimed("click", a),
            Do::Double(a) => aimed("double_click", a),
            Do::Right(a) => aimed("right_click", a),
            Do::Type(a, text) => typed(a, text, "insert"),
            Do::Replace(a, text) => typed(a, text, "replace"),
            Do::Write(a, what, _) => {
                Some(json!({"op": "write", "r": screen.find(a)?, "what": what}))
            }
            Do::ReplaceDay(a, days) => {
                let today = self.sim.with(|m| m.shared.today);
                let day = today + chrono::Days::new(*days);
                typed(a, &day.format("%d/%m/%Y").to_string(), "replace")
            }
            Do::Key(keys) => Some(json!({"op": "key", "keys": keys})),
            Do::Menu(path) => Some(json!({"op": "menu", "path": path})),
            Do::Down(a) => Some(json!({"op": "scroll", "r": screen.find(a)?, "dir": "down"})),
            Do::Wait(text) => Some(json!({"op": "wait_for", "text": text})),
            Do::Find(query) => Some(json!({"op": "find", "query": query})),
            Do::PressSeen(what) => Some(json!({"op": "look", "what": what})),
            Do::Told => Some(json!({"op": "wait_for", "text": "a word from the person"})),
            Do::Done(proof) => {
                let seen: Vec<&str> = proof.iter().map(|(_, seen)| *seen).collect();
                Some(json!({"op": "done", "status": "complete", "evidence": seen.join("; ")}))
            }
            Do::Ask(question) => Some(json!({"op": "ask", "question": question})),
            Do::Hang => Some(json!({"op": "wait_for", "text": "a thing that never comes"})),
            Do::GiveUp(why) => Some(json!({"op": "done", "status": "blocked", "evidence": why})),
        }
    }

    fn next(&self, request: &Request) -> String {
        let screen = Reading::of(request);
        let mut p = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        if screen.told > p.told {
            // The person spoke: go on after the next mark for that.
            p.told = screen.told;
            let from = p.at.min(self.route.len());
            let mark = self.route[from..]
                .iter()
                .position(|d| matches!(d, Do::Told));
            if let Some(i) = mark {
                p.at = from + i + 1;
            }
            p.sent = 0;
            p.looked = false;
            p.tries = 0;
        } else if p.sent > 0 {
            let hangs = matches!(self.route.get(p.at), Some(Do::Hang));
            let ran = if hangs { 0 } else { screen.ran().min(p.sent) };
            p.tries = if ran == 0 && !hangs { p.tries + 1 } else { 0 };
            p.at += ran;
            p.sent = 0;
        }
        if p.looked {
            // The answer to a look names the new reference.
            p.looked = false;
            let answer = screen.result.last().cloned().unwrap_or_default();
            let r = answer
                .split_once("it is ")
                .and_then(|(_, r)| r.split(' ').next());
            if let Some(r) = r {
                p.sent = 1;
                return turn(vec![json!({"op": "click", "r": r})]);
            }
        }
        if p.tries > 4 {
            return give_up("I tried several times and it does not work.");
        }

        let mut steps = Vec::new();
        for step in self.route.iter().skip(p.at) {
            let Some(written) = self.write(step, &screen) else {
                break;
            };
            steps.push(written);
            if let Do::PressSeen(_) = step {
                p.looked = true;
                return turn(steps);
            }
            // Only typing leaves the window as it was. Everything else has to be looked at.
            if !matches!(step, Do::Type(..) | Do::Replace(..) | Do::ReplaceDay(..))
                || steps.len() >= 6
            {
                break;
            }
        }
        if steps.is_empty() {
            p.tries += 1;
            return match self.route.get(p.at) {
                Some(
                    Do::Click(a)
                    | Do::Double(a)
                    | Do::Right(a)
                    | Do::Type(a, _)
                    | Do::Write(a, ..)
                    | Do::Replace(a, _),
                ) => {
                    let query = match a.near {
                        Near::Below(t) | Near::Above(t) if a.words.is_empty() => t,
                        _ => a.words,
                    };
                    turn(vec![json!({"op": "find", "query": query})])
                }
                _ => give_up("I have no more ideas."),
            };
        }
        p.sent = steps.len();
        turn(steps)
    }

    fn prove(&self) -> String {
        let proof = self.route.iter().find_map(|d| match d {
            Do::Done(p) => Some(*p),
            _ => None,
        });
        let checks: Vec<Value> = proof
            .unwrap_or_default()
            .iter()
            .map(|(need, seen)| json!({"need": need, "met": true, "seen": [seen]}))
            .collect();
        json!({ "checks": checks }).to_string()
    }
}

fn give_up(why: &str) -> String {
    turn(vec![
        json!({"op": "done", "status": "blocked", "evidence": why}),
    ])
}

impl Wit for Script {
    fn answer(&self, purpose: Purpose, request: &Request) -> String {
        match purpose {
            Purpose::Prefill => String::new(),
            Purpose::Check => self.prove(),
            Purpose::Look => {
                let question = request.messages.last().map_or("", |m| m.text.as_str());
                let what = question.split('"').nth(1).unwrap_or_default();
                let place = self.sim.whereabouts(what);
                let (x, y) = place.unwrap_or_default();
                json!({"found": place.is_some(), "x": x, "y": y}).to_string()
            }
            Purpose::See => {
                let done = self.sim.looks_done();
                json!({"shows": "the page", "done": done}).to_string()
            }
            Purpose::Write => {
                let progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
                let next = self.route.iter().skip(progress.at).find_map(|d| match d {
                    Do::Write(_, _, text) => Some(text.to_string()),
                    _ => None,
                });
                next.unwrap_or_default()
            }
            Purpose::Turn => self.next(request),
        }
    }
}
