//! What outlives a task: notes, routines, and how they come about.

use super::{Outcome, Session, ear::Awaits, input::Inbound, input::Interrupt, model::now};
use crate::ask::{AskError, ask};
use crate::fastpath::{Control, control};
use crate::memory::{self, Heard, LONGEST_NOTE};
use crate::route::{Known, Route, Values, route};
use crate::routine::{
    called, cut, fill, has_gap, is_wait, label, plain_gaps, some_wait, tell, waits, was_read,
    with_gaps, write_down,
};
use crate::snapshot::quote;
use crate::verify::{Check, to_keep};
use crate::words::telling;
use contract::keep::{Act, Deed, Note, Origin, Phrase, Piece, Routine, Schedule};
use contract::{
    ControlError, Input, ModelError, Snapshot, say,
    ui::{Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
};
use policy::{clean, normalise, shorten};
use serde::Deserialize;
use serde_json::json;
use tokio::{
    sync::mpsc::unbounded_channel,
    task::JoinSet,
    time::{MissedTickBehavior, interval},
};

const MOST_NOTES: usize = 200;
/// Watching ends by itself after so many steps.
const MOST_SHOWN: usize = 60;
const LONGEST_NAME: usize = 60;

const DISTIL: &str = include_str!("../prompt/distil.txt");
const NOTE: &str = include_str!("../prompt/note.txt");
const WHEN: &str = include_str!("../prompt/when.txt");

/// Said when the person has shown everything.
const OVER: &[&str] = &[
    "thats it",
    "that s it",
    "thats all",
    "that s all",
    "done",
    "i am done",
    "im done",
    "i m done",
    "finished",
    "all done",
    "fertig",
    "das wars",
    "das war s",
    "listo",
    "ya esta",
    "voila",
    "c est tout",
    "ecco",
    "fatto",
    "pronto",
    "e isso",
    "以上",
    "できた",
    "好了",
    "זהו",
    "סיימתי",
    "انتهيت",
];

/// What is known between tasks, beside what is on the shelf.
#[derive(Default)]
pub(super) struct Keeping {
    /// The last task that worked, until the next one.
    last: Option<Done>,
    /// Something worth remembering, and the id under which it is on screen.
    offer: Option<(String, String)>,
    /// Thinks of such a thing.
    offering: JoinSet<Option<String>>,
    /// The id of the routine that the last request ended in.
    just_learnt: Option<String>,
    /// Chosen from the list, or its time has come. For the task that begins now.
    pub to_run: Option<(Routine, Vec<String>)>,
}

/// A task that worked, for making a routine of it.
#[derive(Clone)]
struct Done {
    /// The request, and what the person said after it.
    words: Vec<String>,
    acts: Vec<Act>,
    checks: Vec<Check>,
    summary: String,
    /// They changed their mind on the way, so some steps were for nothing.
    is_corrected: bool,
    /// They have shown it with their own hands.
    by_hand: bool,
}

/// What a task did, for doing it again.
#[derive(Default)]
pub(super) struct Record {
    pub acts: Vec<Act>,
    /// The app that the last of them was in.
    app: String,
    /// What has proven that it is finished.
    pub checks: Vec<Check>,
    /// The routine that is being done again.
    pub run: Option<super::replay::Run>,
    /// It was about memory, routines or Tip himself, so there is nothing to do again.
    pub is_errand: bool,
    /// The person said what to remember, so there is nothing left to offer.
    has_kept: bool,
}

/// What a request wants from the shelf.
enum Errand {
    /// Nothing, so it is a task for the model or a quick command.
    None,
    Shelf(Heard),
    Timed(Routine, Values, String),
    Run(Routine, Values),
}

#[derive(Deserialize)]
struct Distilled {
    name: String,
    say: String,
    gaps: Vec<String>,
    fresh: Vec<usize>,
    drop: Vec<usize>,
}

#[derive(Deserialize)]
struct When {
    fits: bool,
    days: Vec<u8>,
    at: String,
}

impl Keeping {
    /// Something worth remembering is offered on screen.
    pub fn has_offer(&self) -> bool {
        self.offer.is_some()
    }

    /// The last request ended in a routine, which can still be given a name.
    pub fn has_just_learnt(&self) -> bool {
        self.just_learnt.is_some()
    }

    /// Something arrived between two tasks. Whoever begins to speak or types has the engine to themselves.
    pub fn notice(&mut self, input: &Inbound) {
        match input {
            Inbound::Ui(UiCommand::Stop | UiCommand::Dismiss) => {
                self.offer = None;
                self.offering = JoinSet::new();
            }
            Inbound::Ui(
                UiCommand::StartListening | UiCommand::Submit { .. } | UiCommand::Run { .. },
            )
            | Inbound::Voice(
                VoiceEvent::Mic { open: true }
                | VoiceEvent::Called
                | VoiceEvent::Resumed
                | VoiceEvent::Partial { .. },
            ) => self.offering = JoinSet::new(),
            _ => {}
        }
    }

    /// Resolves with something worth remembering, once it has been thought up.
    pub async fn offered(&mut self) -> String {
        while let Some(thought) = self.offering.join_next().await {
            if let Ok(Some(text)) = thought {
                return text;
            }
        }
        std::future::pending().await
    }
}

fn done(summary: String) -> Outcome {
    Outcome::Done {
        summary,
        verified: true,
    }
}

fn stuck(summary: String) -> Outcome {
    Outcome::Stuck { summary }
}

/// What a shelf reports is for the log. The person hears what they can do about it.
fn not_saved(why: &str) -> String {
    tracing::warn!(why, "could not save what was to be kept");
    say!("I could not save that. If the disk is full, make some room on it and tell me again.")
}

fn since_1970() -> std::time::Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

/// Never used twice, also after something was erased.
fn new_id(prefix: &str) -> String {
    format!("{prefix}{:x}", since_1970().as_micros())
}

impl Session {
    /// Memory and routines, before anything else looks at the words. The inner error is what is left for a task.
    pub(super) async fn try_shelf(
        &mut self,
        words: &str,
    ) -> Result<Result<Outcome, String>, Interrupt> {
        let offer = self.keeping.offer.take();
        let just_learnt = self.keeping.just_learnt.take();
        let has = (offer.is_some(), just_learnt.is_some());
        if let Some((routine, values)) = self.keeping.to_run.take() {
            if routine.by_hand {
                // Its name may be one that Tip proposed, so only the values count as their words.
                self.gate.begin_task("", self.epoch);
            }
            self.add_notes();
            let values = values.into_iter().map(Some).collect();
            return self.replay(words, &routine, values).await.map(Ok);
        }
        let mut words = words.to_string();
        let errand = match self.errand(&words, has) {
            Errand::Shelf(Heard::Keep { text, rest }) if !rest.is_empty() => {
                let told = self.keep_note(&text).unwrap_or_else(|why| why);
                self.send(UiEvent::Say { text: told });
                // What is kept asks for nothing, so the rest is the whole request.
                self.gate.begin_task(&rest, self.epoch);
                self.task.words = vec![rest.clone()];
                words = rest;
                self.errand(&words, (false, false))
            }
            errand => errand,
        };
        self.add_notes();
        let outcome = match errand {
            Errand::None => return Ok(Err(words)),
            Errand::Run(routine, values) => {
                return self.replay(&words, &routine, values).await.map(Ok);
            }
            Errand::Shelf(heard) => {
                self.forget_ahead();
                let offer = offer.map(|(_, text)| text);
                self.on_shelf(heard, offer, just_learnt).await
            }
            Errand::Timed(routine, values, when) => {
                self.forget_ahead();
                self.put_task(&words);
                self.give_time(routine, values, &when).await
            }
        };
        match outcome {
            Ok(outcome) => {
                self.task.record.is_errand = true;
                Ok(Ok(outcome))
            }
            Err(interrupt) => {
                self.task.record = Record::default();
                if !matches!(interrupt, Interrupt::Stop | Interrupt::Closed) {
                    // Whatever they say next goes to the model, which has to know what it is about.
                    self.put_task(&words);
                    self.context.result("RESULT the app itself was about to do this. The person interrupted it, and nothing was changed. Finish with status partial, unless they ask for something else now\n".into());
                    self.show_whatever_is_there().await;
                }
                Err(interrupt)
            }
        }
    }

    /// `has` says whether an offer is on screen and whether something was learnt just now.
    fn errand(&self, words: &str, has: (bool, bool)) -> Errand {
        let shelf = &self.world.shelf;
        let routines = shelf.routines();
        // Only the parts of a route that need neither apps nor languages are of interest here.
        let known = Known {
            apps: &[],
            search_url: &self.config.search_url,
            languages: &[],
            routines: &routines,
            has_offer: has.0,
            has_just_learnt: has.1,
        };
        match route(words, &known) {
            Route::Shelf(heard) => Errand::Shelf(heard),
            Route::Timed(routine, values, when) => Errand::Timed(routine.clone(), values, when),
            // "Mum" has to be looked up in the memory first. The model does that, with the routine as a hint.
            Route::Routine(routine, values) if self.needs_memory(routine, &values) => Errand::None,
            Route::Routine(routine, values) => Errand::Run(routine.clone(), values),
            _ => Errand::None,
        }
    }

    /// Whether a note explains one of these values, and it is not the one of last time.
    fn needs_memory(&self, routine: &Routine, values: &Values) -> bool {
        let memory = self.world.shelf.memory();
        let is_explained = |v: &str| {
            let v = telling(v);
            let mut notes = memory.notes.iter();
            notes.any(|n| telling(&n.text).iter().any(|w| v.contains(w)))
        };
        let mut both = values.iter().flatten().zip(&routine.gaps);
        both.any(|(v, last)| normalise(v) != normalise(last) && is_explained(v))
    }

    fn add_notes(&mut self) {
        let memory = self.world.shelf.memory();
        self.gate
            .add_notes(memory.notes.iter().map(|n| n.text.as_str()));
    }

    /// Everything that is about memory and routines themselves.
    async fn on_shelf(
        &mut self,
        heard: Heard,
        offer: Option<String>,
        just_learnt: Option<String>,
    ) -> Result<Outcome, Interrupt> {
        let kept = |result: Result<String, String>| result.map_or_else(stuck, done);
        Ok(match heard {
            Heard::Keep { text, .. } => kept(self.keep_note(&text)),
            Heard::KeepOffer => match offer {
                Some(text) => kept(self.keep_note(&text)),
                None => stuck(say!(
                    "Remember what? Tell me in one sentence, such as “Remember that I use Safari”."
                )),
            },
            Heard::Forget { what } => self.forget_one(&what),
            Heard::ForgetAll => self.forget_all().await?,
            Heard::Name { name } => self.rename(just_learnt, &name),
            Heard::KeepRoutine { name } => match self.keeping.last.clone() {
                Some(last) if self.is_known_anyway(&last) => {
                    let words = last.words.first().map(String::as_str);
                    done(say!(
                        "I know that one already. Just ask for “{words}”",
                        words = words.unwrap_or_default()
                    ))
                }
                Some(last) => self.keep_routine(&last, name).await?,
                None => stuck(say!(
                    "There is nothing to keep yet. Ask me for something, and tell me afterwards."
                )),
            },
            Heard::Watch { name } => self.watch(name).await?,
        })
    }

    // ---- Notes ----

    /// Keep one sentence, in the person's own words. Says what the person is told, either way.
    fn keep_note(&mut self, text: &str) -> Result<String, String> {
        let text = clean(text);
        if let Some(why) = memory::refusal(&text, LONGEST_NOTE) {
            return Err(why);
        }
        let mut memory = (*self.world.shelf.memory()).clone();
        // Said again, it counts as the newest.
        let is_same = |n: &Note| normalise(&n.text) == normalise(&text);
        memory.notes.retain(|n| !is_same(n));
        if memory.notes.len() >= MOST_NOTES {
            return Err(say!(
                "My memory is full. Erase something under Memory first."
            ));
        }
        memory.notes.push(Note {
            id: new_id("m"),
            text: text.clone(),
            at: since_1970().as_secs(),
        });
        let saved = self.world.shelf.set_memory(memory);
        saved.map_err(|why| not_saved(&why))?;
        Ok(if memory::wants_to_be_asked(&text) {
            say!(
                "I’ll remember: {fact}. To be asked every time, choose “Before anything final” in Settings.",
                fact = text
            )
        } else {
            say!("I’ll remember: {fact}", fact = text)
        })
    }

    fn forget_one(&mut self, what: &str) -> Outcome {
        let shelf = self.world.shelf.clone();
        let mut routines = (*shelf.routines()).clone();
        let known = called(what, &routines).map(|(r, _)| r.id.clone());
        if let Some(at) = known.and_then(|id| routines.iter().position(|r| r.id == id)) {
            let gone = routines.remove(at);
            return match shelf.set_routines(routines) {
                Ok(()) => done(say!("Forgotten: the routine “{name}”", name = gone.name)),
                Err(why) => stuck(not_saved(&why)),
            };
        }
        let mut memory = (*shelf.memory()).clone();
        match memory::meant(what, &memory).as_slice() {
            [] => stuck(say!("I have nothing like that in my memory.")),
            [i] => {
                let gone = memory.notes.remove(*i);
                match shelf.set_memory(memory) {
                    Ok(()) => done(say!("Forgotten: {fact}", fact = gone.text)),
                    Err(why) => stuck(not_saved(&why)),
                }
            }
            _ => stuck(say!(
                "Several things fit. Pick the one to erase under Memory."
            )),
        }
    }

    /// It cannot be undone, so the person gets a moment to object.
    async fn forget_all(&mut self) -> Result<Outcome, Interrupt> {
        let id = self.next_id("m");
        let time = self.config.pace.heads_up;
        // Before the event, because the person's hand counts as an objection from this phase on.
        self.phase(Phase::Driving);
        self.send(UiEvent::HeadsUp {
            id: id.clone(),
            verb: say!("Erasing"),
            target: say!("your notes and your routines"),
            app: "Tippamitt".into(),
            seconds: time.as_secs_f32(),
        });
        let objection = self.count_down(time).await;
        self.send(UiEvent::HeadsUpOver {
            id,
            went_ahead: objection.is_none(),
        });
        match objection {
            None => {}
            Some(Interrupt::Held) => return Ok(stuck(say!("I left everything as it was."))),
            Some(objection) => return Err(objection),
        }
        let shelf = &self.world.shelf;
        let forgotten = shelf.set_memory(Default::default());
        Ok(
            match forgotten.and_then(|()| shelf.set_routines(Vec::new())) {
                Ok(()) => {
                    self.forget_everything();
                    done(say!(
                        "Forgotten: your notes and your routines. The list of what I did can be cleared under Activity"
                    ))
                }
                Err(why) => stuck(not_saved(&why)),
            },
        )
    }

    // ---- Writing down ----

    /// An input has landed. `screen` is the window as it was just before.
    pub(super) fn record(&mut self, input: &Input, screen: &Snapshot) {
        if let Input::Type { target, .. } = input
            && target.secure
        {
            return;
        }
        let said = self.task.words.join(" ");
        let name_of = |id: &str| {
            let app = self.apps.iter().find(|a| a.bundle_id == id);
            app.map_or(id.into(), |a| a.name.clone())
        };
        let Some(mut act) = write_down(input, screen, &said, name_of) else {
            return;
        };
        if let (Act::Type { origin, .. }, Input::Type { text, .. }) = (&mut act, input)
            && was_read(text, &said, &self.task.witness, origin.is_fixed())
        {
            *origin = Origin::Read;
        }
        let is_more = self.writing.as_ref().is_some_and(|w| !w.text.is_empty());
        let record = &mut self.task.record;
        if self.writing.is_some()
            && let Act::Type { text, origin, .. } = &mut act
        {
            // It comes in pieces, and is one text.
            if is_more && let Some(Act::Type { text: whole, .. }) = record.acts.last_mut() {
                whole.append(text);
                return;
            }
            *origin = Origin::MadeUp;
        }
        match &act {
            Act::Open { app, .. } => record.app.clone_from(app),
            Act::OpenUrl { .. } | Act::Media { .. } => {}
            _ if record.app != screen.app.bundle_id => {
                record.app.clone_from(&screen.app.bundle_id);
                record.acts.push(Act::Open {
                    app: screen.app.bundle_id.clone(),
                    name: screen.app.name.clone(),
                });
            }
            _ => {}
        }
        record.acts.push(act);
    }

    /// These lines have proven that the task is finished.
    pub(super) fn keep_checks(&mut self, checks: Vec<Check>) {
        self.task.record.checks = checks;
    }

    /// The task is over and the person has been told.
    pub(super) fn after_task(&mut self, outcome: &Outcome) {
        let record = std::mem::take(&mut self.task.record);
        if record.is_errand {
            return;
        }
        self.end_run(&record, outcome);
        let is_corrected = self.task.correction.is_some();
        let has_done = record.acts.iter().any(|a| !is_wait(a));
        self.keeping.last = match outcome {
            Outcome::Done { summary, .. } if has_done => Some(Done {
                words: self.task.words.clone(),
                acts: record.acts,
                checks: record.checks,
                summary: summary.clone(),
                is_corrected,
                by_hand: false,
            }),
            _ => None,
        };
        let may_offer = self.config.has_prompt_cache && !record.has_kept;
        if is_corrected && may_offer && matches!(outcome, Outcome::Done { .. }) {
            self.look_for_an_offer();
        }
    }

    /// "No, the other Sam. Remember that Sam means Sam Okafor", said in the middle of a task. Keeps the note at once and
    /// returns the rest, which is about the task.
    pub(super) fn keep_along(&mut self, words: &str) -> String {
        let Some(Heard::Keep { text, rest }) = memory::heard(words) else {
            return words.to_string();
        };
        let kept = self.keep_note(&text);
        if kept.is_ok() {
            self.gate.add_notes(std::iter::once(text.as_str()));
        }
        self.task.record.has_kept = true;
        self.send(UiEvent::Say {
            text: kept.unwrap_or_else(|why| why),
        });
        rest
    }

    // ---- Routines ----

    /// A quick command. As a routine it would only be slower.
    fn is_known_anyway(&self, last: &Done) -> bool {
        let quick = |w: &String| self.quick_command(w).is_some_and(|m| m.rest.is_none());
        matches!(last.words.as_slice(), [only] if quick(only))
    }

    fn rename(&mut self, id: Option<String>, name: &str) -> Outcome {
        let name = shorten(name, LONGEST_NAME);
        let mut all = (*self.world.shelf.routines()).clone();
        let Some(routine) = all.iter_mut().find(|r| Some(&r.id) == id.as_ref()) else {
            return stuck(say!("There is nothing to give a name to."));
        };
        if routine.by_hand {
            routine.say = by_name(&name, routine.gaps.len());
        }
        routine.name.clone_from(&name);
        match self.world.shelf.set_routines(all) {
            Ok(()) => done(say!("It is called “{name}” now", name = name)),
            Err(why) => stuck(not_saved(&why)),
        }
    }

    async fn keep_routine(
        &mut self,
        last: &Done,
        name: Option<String>,
    ) -> Result<Outcome, Interrupt> {
        let is_unnamed = last.by_hand && name.is_none();
        let Some(mut routine) = self.learn(last, name).await? else {
            return Ok(stuck(say!(
                "You changed your mind on the way, so I am not sure which steps count. Ask me for it once more, and then tell me to remember it."
            )));
        };
        let words = fill(&routine.say, &routine.gaps);
        let mut all = (*self.world.shelf.routines()).clone();
        // Taught again, it takes the place of the one that would have answered to the same words.
        while let Some(at) = called(&words, &all)
            .map(|(old, _)| old.id.clone())
            .and_then(|id| all.iter().position(|r| r.id == id))
        {
            let old = all.remove(at);
            if old.gaps.len() == routine.gaps.len() {
                (routine.id, routine.schedule) = (old.id, old.schedule);
            }
        }
        let id = routine.id.clone();
        all.push(routine);
        if let Err(why) = self.world.shelf.set_routines(all) {
            return Ok(stuck(not_saved(&why)));
        }
        self.keeping.just_learnt = Some(id);
        Ok(done(if is_unnamed {
            say!(
                "I’ll do it the same way when you ask for “{words}”. Tell me “call it” and a better name if you like",
                words = words
            )
        } else {
            say!(
                "I’ll do it the same way when you ask for “{words}”",
                words = words
            )
        }))
    }

    /// Turn what was done into something that can be done again. `None` if some of the steps were a mistake and nobody
    /// can tell which. Nothing that the model says is believed that cannot be checked.
    async fn learn(
        &mut self,
        last: &Done,
        name: Option<String>,
    ) -> Result<Option<Routine>, Interrupt> {
        let first = last.words.first().cloned().unwrap_or_default();
        let answer = self.distil(last).await?;
        let (mut distilled, request) = match answer {
            Ok(d) if last.is_corrected && !memory::is_theirs(&d.say, &last.words) => {
                return Ok(None);
            }
            // Their first words name what they took back since.
            Ok(d) if last.is_corrected => {
                let request = clean(&d.say);
                (d, request)
            }
            Ok(d) => (d, first),
            Err(_) if last.is_corrected => return Ok(None),
            Err(e) => {
                tracing::debug!(error = %e, "learning without the model");
                let plain = Distilled {
                    name: String::new(),
                    say: String::new(),
                    gaps: plain_gaps(&first, &last.acts),
                    fresh: Vec::new(),
                    drop: Vec::new(),
                };
                (plain, first)
            }
        };
        for gap in &mut distilled.gaps {
            // As it was typed, and not as it was said.
            let bare = gap.trim_end_matches(['.', '!', ' ']);
            if !request.contains(gap.as_str()) && !bare.is_empty() {
                *gap = bare.to_string();
            }
        }
        // What is said each time need not be made up as well.
        let is_said = |n: &usize| {
            let act = n.checked_sub(1).and_then(|i| last.acts.get(i));
            let Some(Act::Type { text, .. }) = act else {
                return false;
            };
            let text = fill(text, &[]);
            distilled.gaps.iter().any(|gap| text.contains(gap.as_str()))
        };
        let fresh: Vec<usize> = distilled
            .fresh
            .iter()
            .copied()
            .filter(|n| !is_said(n))
            .collect();
        let mut acts = only_what_counts(&last.acts, &fresh, &distilled.drop);
        if waits(&last.words.join(". ")) && !acts.iter().any(is_wait) {
            // Nothing may go out before its time, so the model does this one, and has the steps to go by.
            acts.insert(0, some_wait());
        }
        let gaps: Vec<String> = std::mem::take(&mut distilled.gaps);
        let mut used: Vec<String> = Vec::new();
        for gap in gaps {
            if !used.contains(&gap) && is_gap(&gap, &request, &acts, last.by_hand) {
                used.push(gap);
            }
        }
        let name = name.unwrap_or_else(|| {
            // A name that a model made up from labels on the screen would later count as the person's words. After
            // watching, it is the app and the day until they say better.
            let proposed = clean(&distilled.name);
            // Later it calls the routine all by itself. So it is made of their words, and says nothing yet.
            let is_free = memory::is_theirs(&proposed, &last.words)
                && control(&proposed).is_none()
                && self.quick_command(&proposed).is_none();
            let opened = last.acts.iter().find_map(|a| match a {
                Act::Open { name, .. } => Some(name),
                _ => None,
            });
            match opened.filter(|_| last.by_hand) {
                Some(app) => say!(
                    "{app} on {day}",
                    app = app,
                    day = chrono::Local::now().format("%-d %B")
                ),
                None if !is_free || last.by_hand => request.clone(),
                None => proposed,
            }
        });
        let name = shorten(&name, LONGEST_NAME);
        let phrase = |gaps: &[String]| {
            if last.by_hand {
                by_name(&name, gaps.len())
            } else {
                cut(&request, gaps)
            }
        };
        let mut routine = Routine {
            id: new_id("k"),
            say: phrase(&used),
            name: name.clone(),
            gaps: used,
            acts: Vec::new(),
            proofs: Vec::new(),
            done: Vec::new(),
            by_hand: last.by_hand,
            made: now(""),
            stumbled: None,
            schedule: None,
            last: None,
        };
        while !routine.gaps.is_empty() && !is_clear(&routine) {
            routine.gaps.pop();
            routine.say = phrase(&routine.gaps);
        }
        routine.acts = with_gaps(&acts, &routine.gaps);
        for act in &mut routine.acts {
            if let Act::Type { text, origin, .. } = act
                && matches!(text.as_slice(), [Piece::Gap(_)])
            {
                // It is said each time, so nobody has to look it up.
                *origin = Origin::Fixed;
            }
        }
        routine.proofs = to_keep(&last.checks, &routine.gaps);
        routine.done = cut(&last.summary, &routine.gaps);
        Ok(Some(routine))
    }

    /// Ask which parts change, which steps count, and what it is called.
    async fn distil(&mut self, last: &Done) -> Result<Result<Distilled, AskError>, Interrupt> {
        let steps = last.acts.iter().enumerate();
        let steps: String = steps
            .map(|(i, a)| format!("{} {}\n", i + 1, tell(a, &[])))
            .collect();
        let question = format!(
            "ASKED {}\nSTEPS\n{steps}",
            quote(&last.words.join(". "), 1_000)
        );
        let text = |max: u32| json!({"type": "string", "maxLength": max});
        let numbers = json!({"type": "array", "maxItems": 30, "items": {
            "type": "integer", "minimum": 1, "maximum": last.acts.len().max(1)
        }});
        let schema = json!({
            "type": "object", "additionalProperties": false,
            "required": ["name", "say", "gaps", "fresh", "drop"],
            "properties": {
                "name": text(60), "say": text(200),
                "gaps": {"type": "array", "maxItems": 4, "items": text(120)},
                "fresh": numbers, "drop": numbers
            }
        });
        let planner = self.world.planner.clone();
        self.during(ask(&*planner, DISTIL, question, None, schema, 300))
            .await
    }

    /// "Every Friday at 4, send the weekly report to Sam."
    async fn give_time(
        &mut self,
        routine: Routine,
        values: Values,
        when: &str,
    ) -> Result<Outcome, Interrupt> {
        // Nobody is there to answer when the time comes.
        let values = self.missing_values(&routine, values).await?;
        self.phase(Phase::Thinking);
        let day = json!({"type": "integer", "minimum": 0, "maximum": 6});
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["days", "at", "fits"],
            "properties": {
                "days": {"type": "array", "maxItems": 7, "items": day},
                "at": {"type": "string", "pattern": "^([01][0-9]|2[0-3]):[0-5][0-9]$"},
                "fits": {"type": "boolean"}
            }
        });
        let question = format!("WHEN {}\n", quote(when, 300));
        let planner = self.world.planner.clone();
        let answer: Result<When, AskError> = self
            .side_question(|| ask(&*planner, WHEN, question.clone(), None, schema.clone(), 60))
            .await?;
        let mut time = match answer {
            Ok(time) => time,
            Err(AskError::Model(ModelError::NotReady | ModelError::Crashed(_))) => {
                return Ok(stuck(say!(
                    "I am not quite ready for that. Tell me again in a minute, or set the time under Routines."
                )));
            }
            Err(AskError::Model(_) | AskError::Unreadable(_)) => When {
                fits: false,
                days: Vec::new(),
                at: String::new(),
            },
        };
        time.days.sort_unstable();
        time.days.dedup();
        let is_time = chrono::NaiveTime::parse_from_str(&time.at, "%H:%M").is_ok();
        let is_right = time.fits && is_time && time.days.last().is_some_and(|d| *d < 7);
        if !is_right {
            return Ok(stuck(say!(
                "I can do it daily or on certain days of the week. Ask for it that way, or set it under Routines."
            )));
        }
        // Said back in full, so that a mistake is heard.
        let summary = say!(
            "{days} at {time}: “{words}”",
            days = on_days(&time.days),
            time = time.at,
            words = fill(&routine.say, &values)
        );
        let schedule = Schedule {
            days: time.days,
            at: time.at,
            values,
            // Nothing runs for the past.
            handled: since_1970().as_secs(),
        };
        let saved = self.change_routine(&routine.id, |r| r.schedule = Some(schedule));
        Ok(match saved {
            Ok(()) => done(summary),
            Err(why) => stuck(not_saved(&why)),
        })
    }

    /// Whatever was left out is asked for, with the value of last time.
    pub(super) async fn missing_values(
        &mut self,
        routine: &Routine,
        values: Values,
    ) -> Result<Vec<String>, Interrupt> {
        let mut out = Vec::new();
        for (i, value) in values.into_iter().enumerate() {
            let last = routine.gaps.get(i).cloned().unwrap_or_default();
            out.push(match value {
                Some(value) => value,
                None => {
                    let mut shown = routine.gaps.clone();
                    shown[i] = "…".into();
                    let phrase = fill(&routine.say, &shown);
                    let question = say!(
                        "{words}? Last time it was {value}.",
                        words = phrase.trim_end_matches(['.', '?']),
                        value = last
                    );
                    self.question(&question).await?
                }
            });
        }
        Ok(out)
    }

    pub(super) fn change_routine(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Routine),
    ) -> Result<(), String> {
        let mut all = (*self.world.shelf.routines()).clone();
        // It may have been erased meanwhile, and then there is nothing to change.
        let Some(routine) = all.iter_mut().find(|r| r.id == id) else {
            return Ok(());
        };
        change(routine);
        self.world.shelf.set_routines(all)
    }

    /// The person does it, and Tip writes down what they do. It ends with "that's it", a name, or the button.
    async fn watch(&mut self, mut name: Option<String>) -> Result<Outcome, Interrupt> {
        let (tell, mut deeds) = unbounded_channel::<Deed>();
        let seen = Box::new(move |deed| _ = tell.send(deed));
        let watching = match self.read(move |p| p.by_hand(seen)).await? {
            Ok(watching) => watching,
            Err(e) => {
                tracing::debug!(error = %e, "cannot watch");
                return Ok(stuck(say!(
                    "I learn from what I do myself. Ask me for it, and then tell me “remember how you did that”."
                )));
            }
        };
        self.task.words.clear();
        self.show_what_was_learnt();
        let mut look = interval(self.config.pace.watch);
        look.set_missed_tick_behavior(MissedTickBehavior::Skip);
        while self.task.record.acts.len() < MOST_SHOWN {
            let input = tokio::select! {
                biased;
                input = self.inputs.recv() => match self.receive(input, Awaits::Words) {
                    Some(input) => input,
                    None => continue,
                },
                Some(deed) = deeds.recv() => {
                    self.take_down(&deed);
                    continue;
                }
                _ = look.tick() => match self.world.guard.check(self.epoch) {
                    // Their hands are on the Mac, which is what this is about.
                    Ok(()) | Err(ControlError::UserTakeover) => continue,
                    Err(_) => return Err(self.halt()),
                },
            };
            if let Some(Inbound::Ui(UiCommand::Resume)) = &input {
                break;
            }
            let words = match &input {
                Some(
                    Inbound::Ui(UiCommand::Submit { text })
                    | Inbound::Voice(VoiceEvent::Final { text }),
                ) => text.trim().to_string(),
                _ => String::new(),
            };
            if words.is_empty() || control(&words) == Some(Control::Stop) {
                match self.sort(input) {
                    None | Some(Interrupt::Speech) => {}
                    Some(Interrupt::Held) => self.renew()?,
                    Some(other) => return Err(other),
                }
                continue;
            }
            if let Some(Heard::Name { name: given }) = memory::heard(&words) {
                name = Some(given);
                break;
            }
            if OVER.contains(&normalise(&words).as_str()) {
                break;
            }
            // What they say meanwhile explains what they do.
            self.task.words.push(words);
            self.show_what_was_learnt();
        }
        drop(watching);
        self.renew()?;
        self.phase(Phase::Thinking);
        let shown = std::mem::take(&mut self.task.record);
        if shown.acts.is_empty() {
            return Ok(stuck(say!("I saw nothing that I could do again.")));
        }
        let mut words = std::mem::take(&mut self.task.words);
        words.insert(0, name.clone().unwrap_or_default());
        let last = Done {
            words,
            acts: shown.acts,
            checks: Vec::new(),
            summary: String::new(),
            is_corrected: false,
            by_hand: true,
        };
        self.keep_routine(&last, name).await
    }

    /// One thing that the person did. Apps that may not be read leave nothing behind, and neither do secret fields.
    fn take_down(&mut self, deed: &Deed) {
        if !self.gate.may_read(&deed.screen.app) {
            return;
        }
        let mut screen = (*deed.screen).clone();
        policy::shield(&mut screen.elements);
        let is_secret = |r| screen.elements.iter().any(|e| e.r == r && e.secure);
        if matches!(&deed.input, Input::Type { target, .. } if is_secret(target.r)) {
            return;
        }
        self.gate.observe(&screen.app, &screen.elements);
        self.record(&deed.input, &screen);
        self.show_what_was_learnt();
    }

    fn show_what_was_learnt(&mut self) {
        if self.phase != Phase::Yielded {
            self.phase(Phase::Yielded);
        }
        let acts = &self.task.record.acts;
        self.send(UiEvent::Learning {
            steps: u32::try_from(acts.len()).unwrap_or(u32::MAX),
            last: acts.last().map(|a| label(a, &[])).unwrap_or_default(),
        });
    }

    // ---- Offers ----

    /// After a correction: is there something in it for next time? Asked while the result is on screen.
    fn look_for_an_offer(&mut self) {
        let words = self.task.words.clone();
        let lines: String = words
            .iter()
            .map(|w| format!("{}\n", quote(w, 500)))
            .collect();
        let planner = self.world.planner.clone();
        self.keeping.offering.spawn(async move {
            #[derive(Deserialize)]
            struct Fact {
                fact: String,
            }
            let schema = json!({
                "type": "object", "additionalProperties": false, "required": ["fact"],
                "properties": {"fact": {"type": "string", "maxLength": 120}}
            });
            let question = format!("SAID, in this order\n{lines}");
            let answer: Result<Fact, _> = ask(&*planner, NOTE, question, None, schema, 80).await;
            let fact = clean(&answer.ok()?.fact);
            let is_fine =
                memory::is_theirs(&fact, &words) && memory::refusal(&fact, LONGEST_NOTE).is_none();
            is_fine.then_some(fact)
        });
    }

    /// Offer to remember this, unless it is known already.
    pub(super) fn make_offer(&mut self, text: String) {
        let memory = self.world.shelf.memory();
        let is_same = |n: &Note| normalise(&n.text) == normalise(&text);
        if self.phase != Phase::Done || memory.notes.iter().any(is_same) {
            return;
        }
        let id = self.next_id("o");
        self.keeping.offer = Some((id.clone(), text.clone()));
        self.send(UiEvent::Offer { id, text });
    }

    /// The person took up the offer with this id.
    pub(super) fn keep_offer(&mut self, id: &str) {
        if let Some((_, text)) = self.keeping.offer.take_if(|(known, _)| known == id) {
            let text = self.keep_note(&text).unwrap_or_else(|why| why);
            self.send(UiEvent::Say { text });
        }
    }
}

/// How something is called that was shown by hand. There is only its name, and the gaps follow it.
fn by_name(name: &str, gaps: usize) -> Phrase {
    let mut out = vec![Piece::Text(name.into())];
    for i in 0..gaps {
        out.extend([Piece::Text(" ".into()), Piece::Gap(i)]);
    }
    out
}

/// Without the detours. `fresh` and `dropped` count from 1. The last step is what it was all for, and an app that later
/// steps need stays open.
fn only_what_counts(acts: &[Act], fresh: &[usize], dropped: &[usize]) -> Vec<Act> {
    let mut out: Vec<Act> = Vec::new();
    for (n, act) in (1..).zip(acts) {
        let is_open = matches!(act, Act::Open { .. });
        // What comes behind a wait must never lose it.
        if dropped.contains(&n) && n < acts.len() && !is_open && !is_wait(act) {
            continue;
        }
        if is_open && matches!(out.last(), Some(Act::Open { .. })) {
            // Nothing is left of what was done in the app before.
            out.pop();
        }
        let mut act = act.clone();
        if let Act::Type { origin, .. } = &mut act
            && fresh.contains(&n)
            && origin.is_fixed()
        {
            *origin = Origin::Anew;
        }
        out.push(act);
    }
    out
}

/// Whether this can be left open for another value: the person said it, and some step has it. One that no step uses would
/// be ignored in silence.
fn is_gap(gap: &str, request: &str, acts: &[Act], by_hand: bool) -> bool {
    let one = [gap.to_string()];
    let is_typed = |a: &Act| matches!(a, Act::Type { text, .. } if fill(text, &[]) == gap);
    let was_said = has_gap(&cut(request, &one), 0) || (by_hand && acts.iter().any(is_typed));
    let is_anew = |a: &Act| matches!(a, Act::Type { origin, .. } if matches!(origin, Origin::Anew | Origin::MadeUp));
    let is_used = acts.iter().any(is_anew) || with_gaps(acts, &one) != with_gaps(acts, &[]);
    !gap.trim().is_empty() && was_said && is_used
}

/// "Send … to …" would fit almost anything, so two words that say something have to stay, or the name of what was shown
/// by hand. And it has to know its own words again.
fn is_clear(r: &Routine) -> bool {
    let blank = vec![" ".to_string(); r.gaps.len()];
    let is_telling = r.by_hand || telling(&fill(&r.say, &blank)).len() >= 2;
    let words = fill(&r.say, &r.gaps);
    let found = called(&words, std::slice::from_ref(r));
    let knows_itself = found.is_some_and(|(_, values)| {
        let values = values
            .iter()
            .map(|v| normalise(v.as_deref().unwrap_or_default()));
        values.eq(r.gaps.iter().map(|g| normalise(g)))
    });
    is_telling && knows_itself
}

/// Days of the week as people say them. Monday is 0, and they are in order.
fn on_days(days: &[u8]) -> String {
    match days {
        [0, 1, 2, 3, 4, 5, 6] => return say!("Every day"),
        [0, 1, 2, 3, 4] => return say!("Weekdays"),
        [5, 6] => return say!("Weekends"),
        _ => {}
    }
    let mut names: Vec<String> = days
        .iter()
        .map(|d| match d {
            0 => say!("Mondays"),
            1 => say!("Tuesdays"),
            2 => say!("Wednesdays"),
            3 => say!("Thursdays"),
            4 => say!("Fridays"),
            5 => say!("Saturdays"),
            _ => say!("Sundays"),
        })
        .collect();
    let last = names.pop().unwrap_or_default();
    if names.is_empty() {
        last
    } else {
        say!("{some} and {last}", some = names.join(", "), last = last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_said_as_people_say_them() {
        for (days, said) in [
            (vec![4], "Fridays"),
            (vec![0, 3], "Mondays and Thursdays"),
            (vec![0, 2, 4], "Mondays, Wednesdays and Fridays"),
            (vec![0, 1, 2, 3, 4], "Weekdays"),
            (vec![5, 6], "Weekends"),
            ((0..7).collect(), "Every day"),
        ] {
            assert_eq!(on_days(&days), said);
        }
    }

    #[test]
    fn a_detour_goes_and_what_it_was_for_stays() {
        let open = |app: &str| Act::Open {
            app: app.into(),
            name: app.into(),
        };
        let key = |keys: &str| Act::Key { keys: keys.into() };
        let acts = [
            open("Notes"),
            key("cmd+f"),
            open("Mail"),
            key("cmd+n"),
            key("cmd+shift+d"),
        ];
        // The model may drop too much. An app that is needed and the last step stay.
        let kept = only_what_counts(&acts, &[], &[1, 2, 3, 5]);
        assert_eq!(kept, [open("Mail"), key("cmd+n"), key("cmd+shift+d")]);
    }
}
