//! Does a routine again without the model. Every step finds its control in the live window and goes through the same gate
//! as any other. As soon as one does not fit, the model gets the rest.

use super::{
    Outcome, Session,
    act::{Plan, Ran},
    input::Interrupt,
    keep::Record,
    model::now,
    turn::for_the_person,
};
use crate::ask::ask;
use crate::context::Context;
use crate::effects::{needs_a_look, tell as account};
use crate::journal::Event;
use crate::memory::standing;
use crate::route::Values;
use crate::routine::{Spotted, alike, fill, fill_url, locate, tell, with_gaps};
use crate::snapshot::{fingerprint, quote};
use crate::verify::{Check, Claim, Proof, as_last_time, is_english, judge, quotes, to_keep};
use contract::keep::{Act, End, Last, Origin, Routine, Spot};
use contract::{
    AppInfo, ControlError, Direction, Effect, Input, PermissionKind, Ref, Snapshot, Step,
    WindowRef, say,
    ui::{Phase, UiEvent},
};
use policy::{boasts_of_sending, clean, normalise};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Instant};
use tokio::time::sleep;

const COMPOSE: &str = include_str!("../prompt/compose.txt");
/// In tokens, for the notes that go into a question about one text.
pub(super) const NOTES_FOR_A_TEXT: usize = 300;

/// The routine that a task does again.
pub(super) struct Run {
    id: String,
    values: Vec<String>,
    /// The step that did not fit, from where on the model did it, and how many steps were written down by then.
    failed: Option<(usize, usize)>,
}

/// What came of one step.
enum Fit {
    Done,
    /// It does not fit, and this is why.
    No(String),
    End(Outcome),
}

/// What came of looking for a control.
enum Spotting {
    Found(Ref, Arc<Snapshot>),
    /// Nothing, or several things, and nobody guesses.
    Unclear,
    /// macOS does not let us see it.
    Denied(ControlError),
}

impl Session {
    /// A routine from the list, or one whose time has come. Returns the words of the task that it is.
    pub(super) fn run_routine(&mut self, id: &str, values: Vec<String>) -> Option<String> {
        let routines = self.world.shelf.routines();
        let routine = routines.iter().find(|r| r.id == id)?;
        if values.len() != routine.gaps.len() || values.iter().any(|v| v.trim().is_empty()) {
            tracing::warn!(id, "a routine was started without all of its values");
            return None;
        }
        self.forget_request();
        let words = fill(&routine.say, &values);
        self.keeping.to_run = Some((routine.clone(), values));
        Some(words)
    }

    pub(super) async fn replay(
        &mut self,
        words: &str,
        routine: &Routine,
        values: Values,
    ) -> Result<Outcome, Interrupt> {
        // The engine is free for others, and the model reads the window only if it has to help.
        self.forget_ahead();
        self.shown = None;
        self.told.clear();
        let origin = match self.origin.take() {
            Some(app) => Some(app),
            None => self.read(|p| p.frontmost()).await?.ok(),
        };
        self.put_task(words);
        let values = self.missing_values(routine, values).await?;
        // Whoever runs a routine asks for what they asked for when they taught it. The name of something that was shown
        // by hand may have been proposed, so only the values count there.
        let said = fill(&routine.say, &values);
        let theirs = if routine.by_hand {
            values.join(". ")
        } else {
            said.clone()
        };
        self.gate.add_words(&theirs, self.epoch);
        if let Some(app) = &origin {
            self.gate.started_in(app);
        }
        self.mark_what_is_open().await?;
        self.task.words = vec![words.to_string()];
        if normalise(words) != normalise(&said) {
            self.task.words.push(said.clone());
        }
        self.task.record.run = Some(Run {
            id: routine.id.clone(),
            values: values.clone(),
            failed: None,
        });

        let mut app = String::new();
        for (i, act) in routine.acts.iter().enumerate() {
            self.gate.repeats_their_hand(routine.by_hand);
            let next = routine.acts.get(i + 1);
            let fit = self
                .perform(act, next, &values, routine, &said, &mut app)
                .await;
            self.gate.repeats_their_hand(false);
            match fit {
                Ok(Fit::Done) => {}
                Ok(Fit::End(outcome)) => return Ok(outcome),
                Ok(Fit::No(why)) => {
                    let n = i + 1;
                    self.note(Event::Model, &format!("step {n} does not fit: {why}"));
                    let record = &mut self.task.record;
                    if let Some(run) = &mut record.run {
                        run.failed = Some((i, record.acts.len()));
                    }
                    self.show_whatever_is_there().await;
                    self.survey().await?;
                    self.context.result(progress(routine, &values, i, &why));
                    self.task.is_puzzled = true;
                    return self.converse().await;
                }
                Err(interrupt) => {
                    if !matches!(interrupt, Interrupt::Stop | Interrupt::Closed) {
                        // The model goes on from here, and has not seen anything of it yet.
                        self.show_whatever_is_there().await;
                        let why = "the person spoke up or took over";
                        self.context.result(progress(routine, &values, i, why));
                    }
                    return Err(interrupt);
                }
            }
        }
        self.conclude(routine, &values, &said).await
    }

    /// The window as it is, for the model. Nothing interrupts this, because it may run after an interruption.
    pub(super) async fn show_whatever_is_there(&mut self) {
        self.shown = None;
        match self.look_around().await {
            Ok(screen) => {
                let sight = self.sight_between(&screen).await;
                self.show_screen(screen);
                self.take_sight(sight);
            }
            Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
        }
    }

    // ---- One step ----

    async fn perform(
        &mut self,
        act: &Act,
        next: Option<&Act>,
        values: &[String],
        routine: &Routine,
        said: &str,
        app: &mut String,
    ) -> Result<Fit, Interrupt> {
        let no = |why: &str| Ok(Fit::No(why.into()));
        match act {
            Act::Sight { .. } => return no("this is only found by sight"),
            Act::Type {
                origin: Origin::Read,
                ..
            } => return no("its text has to be read on the screen again"),
            Act::Type {
                origin: Origin::MadeUp,
                ..
            } => return no("its text has to be made up again, with write"),
            Act::Open { app: id, name } => return self.bring_up(id, name, app).await,
            Act::OpenUrl { url } => {
                let url = fill_url(url, values);
                return self.fulfil(Step::OpenUrl { url }, None).await;
            }
            Act::Media { action } => {
                return self.fulfil(Step::Media { action: *action }, None).await;
            }
            Act::Scroll { at, dir } => {
                self.scroll_if_needed(at, *dir, next, values).await?;
                return Ok(Fit::Done);
            }
            _ => {}
        }
        let Some(at) = spot_of(act) else {
            let step = match act {
                Act::Menu { path } => Step::Menu {
                    path: path.iter().map(|p| fill(p, values)).collect(),
                },
                Act::Key { keys } => Step::Key { keys: keys.clone() },
                _ => return no("nobody knows this step"),
            };
            let Ok(screen) = self.settled().await? else {
                return no("the window cannot be read");
            };
            if screen.app.bundle_id != *app {
                return no("another app is in front");
            }
            return self.fulfil(step, Some(&screen)).await;
        };
        let mut text = match act {
            Act::Type { text, .. } | Act::Select { text, .. } => fill(text, values),
            _ => String::new(),
        };
        if let Act::Type {
            origin: Origin::Anew,
            ..
        } = act
        {
            text = match self.compose(routine, &text, said).await? {
                Some(text) => text,
                None => return no("its text could not be written"),
            };
        }
        let (r, screen) = match self.spot(at, values, app).await? {
            Spotting::Found(r, screen) => (r, screen),
            Spotting::Unclear => return no("nothing here fits it, or more than one thing does"),
            Spotting::Denied(e) => return Ok(self.not_allowed_here(&e)),
        };
        let element = screen.elements.iter().find(|e| e.r == r);
        let step = match act {
            Act::Click { to, .. } => {
                let is_on = element.and_then(|e| e.states.checked);
                if to.is_some() && is_on == *to {
                    // A click would switch it back.
                    return Ok(Fit::Done);
                }
                Step::Click { r }
            }
            Act::DoubleClick { .. } => Step::DoubleClick { r },
            Act::RightClick { .. } => Step::RightClick { r },
            Act::Type { mode, .. } => {
                if element.is_some_and(|e| !e.multiline) {
                    // In a field of one line, a line break would confirm half of it.
                    text = text
                        .split('\n')
                        .map(str::trim)
                        .collect::<Vec<_>>()
                        .join(" ");
                }
                Step::Type {
                    r,
                    text,
                    mode: *mode,
                }
            }
            Act::Select { .. } => Step::Select { r, text },
            Act::Slide { to, .. } => Step::Slide { r, to: *to },
            Act::Hover { .. } => Step::Hover { r },
            Act::Drag { to, .. } => match locate(to, values, &screen) {
                Spotted::One(there) => Step::Drag {
                    r,
                    onto: fill(&to.name, values),
                    to: there,
                },
                Spotted::None | Spotted::Many => return no("the place to put it is not in view"),
            },
            _ => return no("nobody knows this step"),
        };
        self.fulfil(step, Some(&screen)).await
    }

    /// Carry out one step in this very window, and see whether it did what such a step does.
    async fn fulfil(&mut self, step: Step, screen: Option<&Snapshot>) -> Result<Fit, Interrupt> {
        let plan = Plan::Step(step.clone());
        let window = screen.map(|s| s.window.window);
        Ok(match self.carry_through(&plan, window).await? {
            Ran::Effect {
                effect,
                silence,
                out,
                before,
                ..
            } => {
                let now = if silence.is_none() && needs_a_look(&step, &effect, &before) {
                    let now = self.glance().await;
                    if now.is_err()
                        && matches!(effect, Effect::Confirmed { .. })
                        && let Some(note) = &out
                    {
                        // It is out, whatever they are saying now.
                        self.gate.went_out(&before.app, note.clone());
                    }
                    now?.ok()
                } else {
                    None
                };
                let told = account(&step, &effect, silence, &before, now.as_deref(), None);
                // If something asks before it goes out, it may not be out yet.
                let is_open = told.opened && effect == Effect::Unknown;
                if let Some(note) = out.filter(|_| told.moved && !is_open) {
                    self.gate.went_out(&before.app, note);
                }
                if told.ok {
                    Fit::Done
                } else {
                    Fit::No(told.text)
                }
            }
            // The person did it, or it went out in this very task.
            Ran::HandedOver | Ran::IsOut => Fit::Done,
            Ran::Declined => Fit::End(Outcome::Stuck {
                summary: say!("You said no, so I left it."),
            }),
            Ran::Refused(summary) => Fit::End(Outcome::Stuck { summary }),
            Ran::Failed(e @ ControlError::PermissionDenied { .. }) => self.not_allowed_here(&e),
            Ran::Failed(e) => Fit::No(e.to_string()),
            Ran::Unfit(unfit) => Fit::No(unfit.reason().into()),
            Ran::NotYet => Fit::No("something protected was in the way".into()),
            _ => Fit::No("another window came to the front".into()),
        })
    }

    /// Open an app and wait until it is in front.
    async fn bring_up(&mut self, id: &str, name: &str, app: &mut String) -> Result<Fit, Interrupt> {
        let is_there = |s: &Snapshot| s.app.bundle_id == id && s.window.window != WindowRef(0);
        if self.glance().await?.as_deref().is_ok_and(is_there) {
            app.replace_range(.., id);
            return Ok(Fit::Done);
        }
        let open = Plan::Fixed(Input::OpenApp {
            bundle_id: id.into(),
        });
        match self.carry_through(&open, None).await? {
            Ran::Effect { .. } | Ran::HandedOver => {}
            Ran::Declined => {
                return Ok(Fit::End(Outcome::Stuck {
                    summary: say!("You said no, so I left it."),
                }));
            }
            Ran::Refused(summary) => return Ok(Fit::End(Outcome::Stuck { summary })),
            Ran::Failed(e @ ControlError::PermissionDenied { .. }) => {
                return Ok(self.not_allowed_here(&e));
            }
            Ran::Failed(e) => return Ok(Fit::No(e.to_string())),
            Ran::Unfit(unfit) => return Ok(Fit::No(unfit.reason().into())),
            _ => return Ok(Fit::No(format!("{} did not open", quote(name, 40)))),
        }
        let started = Instant::now();
        loop {
            let front = self.read(|p| p.frontmost()).await?;
            if front.is_ok_and(|a: AppInfo| a.bundle_id == id) {
                app.replace_range(.., id);
                return Ok(Fit::Done);
            }
            if started.elapsed() >= self.config.pace.launch {
                return Ok(Fit::No(format!("{} did not open", quote(name, 40))));
            }
            self.during(sleep(self.config.pace.poll)).await?;
        }
    }

    async fn scroll_if_needed(
        &mut self,
        at: &Spot,
        dir: Direction,
        next: Option<&Act>,
        values: &[String],
    ) -> Result<(), Interrupt> {
        let Ok(screen) = self.settled().await? else {
            return Ok(());
        };
        let is_there = |s: &Spot| matches!(locate(s, values, &screen), Spotted::One(_));
        if next.and_then(spot_of).is_some_and(is_there) {
            return Ok(());
        }
        // Whether it helped shows in the next step.
        if let Spotted::One(r) = locate(at, values, &screen) {
            self.fulfil(Step::Scroll { r, dir }, Some(&screen)).await?;
        }
        Ok(())
    }

    // ---- Finding things ----

    /// Wait until the control is there and the window has come to rest. What is scrolled out of sight is searched for
    /// once.
    async fn spot(
        &mut self,
        spot: &Spot,
        values: &[String],
        app: &str,
    ) -> Result<Spotting, Interrupt> {
        let (settle, limit) = (self.config.pace.settle, self.config.pace.wait_for);
        let started = Instant::now();
        let mut last = None;
        let mut has_searched = false;
        loop {
            match self.glance().await? {
                Err(e @ ControlError::PermissionDenied { .. }) => return Ok(Spotting::Denied(e)),
                Ok(screen) if screen.app.bundle_id == app => {
                    let print = fingerprint(&screen);
                    let is_calm = last == Some(print);
                    last = Some(print);
                    match locate(spot, values, &screen) {
                        Spotted::One(r) if is_calm => return Ok(Spotting::Found(r, screen)),
                        Spotted::Many if is_calm && started.elapsed() * 4 > limit => {
                            return Ok(Spotting::Unclear);
                        }
                        Spotted::None if is_calm && !has_searched && started.elapsed() > settle => {
                            has_searched = true;
                            if let Some(r) = self.out_of_sight(spot, values, &screen).await? {
                                return Ok(Spotting::Found(r, screen));
                            }
                        }
                        _ => {}
                    }
                }
                Ok(_) | Err(_) => last = None,
            }
            if started.elapsed() >= limit {
                return Ok(Spotting::Unclear);
            }
            self.during(sleep(self.config.pace.poll)).await?;
        }
    }

    /// The control in a part of the window that the look does not cover.
    async fn out_of_sight(
        &mut self,
        spot: &Spot,
        values: &[String],
        screen: &Snapshot,
    ) -> Result<Option<Ref>, Interrupt> {
        let query = fill(&spot.name, values);
        if query.trim().is_empty() || !self.gate.may_read(&screen.app) {
            return Ok(None);
        }
        let Ok(mut elements) = self.read(move |p| p.find(&query)).await? else {
            return Ok(None);
        };
        policy::shield(&mut elements);
        self.gate.observe(&screen.app, &elements);
        let rest = Snapshot {
            elements,
            ..screen.clone()
        };
        Ok(match locate(spot, values, &rest) {
            Spotted::One(r) => Some(r),
            Spotted::None | Spotted::Many => None,
        })
    }

    /// Only the person can allow this, and the model could do nothing about it either.
    fn not_allowed_here(&mut self, e: &ControlError) -> Fit {
        let ControlError::PermissionDenied {
            kind,
            bundle_id,
            name,
        } = e
        else {
            return Fit::No(e.to_string());
        };
        match (kind, bundle_id) {
            (PermissionKind::Control, Some(id)) => self.send(UiEvent::AppNotAllowed {
                bundle_id: id.clone(),
                name: name.clone(),
            }),
            _ => self.problem(
                &say!("macOS has not allowed this yet"),
                &say!(
                    "Allow {name} in System Settings, then ask again.",
                    name = name
                ),
                Some((*kind).into()),
            ),
        }
        Fit::End(Outcome::Stuck {
            summary: say!("I need permission for {name}.", name = name),
        })
    }

    /// The text for a field, for the day and the words of now. The screen is not in the question, so nothing on it can
    /// change the text.
    async fn compose(
        &mut self,
        routine: &Routine,
        before: &str,
        said: &str,
    ) -> Result<Option<String>, Interrupt> {
        #[derive(Deserialize)]
        struct Composed {
            text: String,
        }
        self.phase(Phase::Thinking);
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["text"],
            "properties": {"text": {"type": "string", "maxLength": 2_000}}
        });
        let question = format!(
            "ASKED_THEN {} (then {})\nTYPED {}\nASKED_NOW {} (now {})\n{}",
            quote(&fill(&routine.say, &routine.gaps), 1_000),
            routine.made,
            serde_json::Value::from(before),
            quote(said, 1_000),
            now(said),
            standing(&self.world.shelf.memory(), NOTES_FOR_A_TEXT).0
        );
        let planner = self.world.planner.clone();
        let answer = self
            .side_question(|| {
                ask::<Composed>(
                    &*planner,
                    COMPOSE,
                    question.clone(),
                    None,
                    schema.clone(),
                    900,
                )
            })
            .await?;
        let text = answer.ok().map(|a| a.text);
        Ok(text.filter(|t| !t.trim().is_empty()))
    }

    // ---- The end ----

    /// The same proof as last time, looked for again. Only without one is the model asked, once.
    async fn conclude(
        &mut self,
        routine: &Routine,
        values: &[String],
        said: &str,
    ) -> Result<Outcome, Interrupt> {
        let summary = if routine.done.is_empty() {
            say!("“{words}” is done", words = said)
        } else {
            clean(&fill(&routine.done, values))
        };
        // The sentence claims more than the lines that prove it.
        let is_boast = |s: &Self| boasts_of_sending(&summary) && !s.task.witness.has_sent();
        let started = Instant::now();
        let screen = loop {
            let screen = self.settled().await?;
            if let Ok(screen) = &screen {
                let checks = as_last_time(&routine.proofs, values, &self.task.witness);
                let claim = Claim {
                    words: &self.task.words,
                    screen,
                    witness: &self.task.witness,
                };
                let is_proven = !checks.is_empty() && judge(&checks, &claim) == Proof::Accepted;
                if is_proven && !is_boast(self) {
                    self.keep_checks(checks);
                    return Ok(Outcome::Done {
                        summary,
                        verified: true,
                    });
                }
            }
            if routine.proofs.is_empty() || started.elapsed() >= self.config.pace.settle {
                break screen;
            }
            self.during(sleep(self.config.pace.poll)).await?;
        };
        let missing = match screen {
            Ok(screen) => match self.ask_for_proof(&summary, &screen).await? {
                Some((Proof::Accepted, checks)) if !is_boast(self) => {
                    let proofs = to_keep(&checks, values);
                    self.keep_checks(checks);
                    self.keep_change(&routine.id, |r| r.proofs = proofs);
                    return Ok(Outcome::Done {
                        summary,
                        verified: true,
                    });
                }
                Some((Proof::Weak(what) | Proof::Missing(what), _)) => {
                    for_the_person(&what).unwrap_or_default()
                }
                Some((Proof::Accepted, _)) | None => String::new(),
            },
            Err(_) => String::new(),
        };
        // What is missing was written down in English, for the check and not for them.
        let summary = if missing.is_empty() || !is_english(said) {
            say!(
                "I did “{words}” the way it went last time, and could not check the result",
                words = said
            )
        } else {
            say!(
                "I did “{words}” the way it went last time, but I could not confirm: {missing}",
                words = said,
                missing = missing
            )
        };
        Ok(Outcome::Done {
            summary,
            verified: false,
        })
    }

    /// One short question. An engine that is away is not waited for, because everything is done already.
    async fn ask_for_proof(
        &mut self,
        summary: &str,
        screen: &Arc<Snapshot>,
    ) -> Result<Option<(Proof, Vec<Check>)>, Interrupt> {
        let planner = self.world.planner.clone();
        // Lent to the question, because the session goes on listening meanwhile.
        let words = self.task.words.clone();
        let witness = std::mem::take(&mut self.task.witness);
        let claim = Claim {
            words: &words,
            screen,
            witness: &witness,
        };
        let answer = self.during(quotes(&*planner, &claim, summary)).await;
        let judged = answer.map(|checks| {
            let checks = checks.ok()?;
            Some((judge(&checks, &claim), checks))
        });
        self.task.witness = witness;
        judged
    }

    /// Write down how the run ended. If the model had to find another way at the same step for the second time, its way is
    /// kept: once may be a pop-up, and twice is a new layout.
    pub(super) fn end_run(&mut self, record: &Record, outcome: &Outcome) {
        let Some(run) = &record.run else {
            return;
        };
        let end = match outcome {
            Outcome::Done { verified: true, .. } => End::Checked,
            Outcome::Done { .. } => End::NotChecked,
            Outcome::Stuck { .. } => End::Stuck,
            // One that waits is not over yet, and comes back here.
            Outcome::Stopped | Outcome::Waiting(_) => End::Stopped,
        };
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let is_corrected = self.task.correction.is_some();
        let failed = run.failed.filter(|_| end == End::Checked && !is_corrected);
        // What did fit stays as it was, with its marks for what has to be written anew.
        let its_way =
            failed.map(|(step, from)| (step, with_gaps(&record.acts[from..], &run.values)));
        let proofs = to_keep(&record.checks, &run.values);
        self.keep_change(&run.id, |r| {
            r.last = Some(Last { at, end });
            match its_way {
                Some((step, its_way)) if r.stumbled == Some(step) && !its_way.is_empty() => {
                    r.acts.truncate(step);
                    r.acts.extend(its_way);
                    (r.proofs, r.stumbled) = (proofs, None);
                }
                its_way if end == End::Checked && !is_corrected => {
                    r.stumbled = its_way.map(|(step, _)| step);
                }
                _ => {}
            }
        });
    }

    /// The person has asked for nothing here, so a full disk is no news for them.
    fn keep_change(&mut self, id: &str, change: impl FnOnce(&mut Routine)) {
        if let Err(why) = self.change_routine(id, change) {
            tracing::warn!(why, "a routine was not changed");
        }
    }
}

/// The control that a step is about.
fn spot_of(act: &Act) -> Option<&Spot> {
    match act {
        Act::Click { at, .. }
        | Act::DoubleClick { at }
        | Act::RightClick { at }
        | Act::Type { at, .. }
        | Act::Scroll { at, .. }
        | Act::Drag { at, .. }
        | Act::Select { at, .. }
        | Act::Slide { at, .. }
        | Act::Hover { at } => Some(at),
        Act::Open { .. }
        | Act::Key { .. }
        | Act::Menu { .. }
        | Act::OpenUrl { .. }
        | Act::Media { .. }
        | Act::Sight { .. } => None,
    }
}

/// Something like this was done before, so the model need not work it out again.
pub(super) fn hint(context: &mut Context, routines: &[Routine], words: &str) {
    if let Some(routine) = alike(words, routines) {
        let why = "the request differs, so change what has to be different";
        context.result(progress(routine, &routine.gaps, 0, why));
    }
}

/// Where a routine stands, for the model that goes on from there.
fn progress(routine: &Routine, values: &[String], done: usize, why: &str) -> String {
    let (before, open) = routine.acts.split_at(done);
    let list = |acts: &[Act], from: usize| -> String {
        let lines = (from + 1..).zip(acts);
        lines
            .map(|(n, act)| format!(" {n} {}\n", tell(act, values)))
            .collect()
    };
    let done_now = if before.is_empty() {
        String::new()
    } else {
        format!("DONE NOW\n{}", list(before, 0))
    };
    format!(
        "ROUTINE {} was done before in these steps\n{done_now}STILL TO DO, as it went last time. Step {} is open because {}\n{}",
        quote(&routine.name, 60),
        done + 1,
        quote(why, 160),
        list(open, done)
    )
}
