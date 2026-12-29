//! Does a routine again without the model. As soon as a step does not fit, the model gets the rest.

use super::{
    Outcome, Session,
    act::{Plan, Ran},
    input::Interrupt,
    model::now,
};
use crate::ask::ask;
use crate::journal::Event;
use crate::routine::{Spotted, alike, fill, locate, tell, with_gaps};
use crate::snapshot::{fingerprint, quote};
use crate::verify::{Check, Claim, Proof as Judged, judge};
use contract::keep::{Act, Mark, Origin, Phrase, Proof, Routine};
use contract::{Direction, Input, Ref, Snapshot, Step};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Instant};
use tokio::time::sleep;

const COMPOSE: &str = include_str!("../prompt/compose.txt");

enum Fit {
    Done,
    /// It does not fit, and this is why.
    No(String),
    End(Outcome),
}

/// Which routine is on, so that a better way is learnt from the model.
pub(super) struct Running {
    id: String,
    values: Vec<String>,
    /// The step that did not fit.
    failed: usize,
}

impl Session {
    pub(super) async fn replay(
        &mut self,
        words: &str,
        routine: &Routine,
        values: Vec<Option<String>>,
    ) -> Result<Outcome, Interrupt> {
        self.shown = None;
        self.told.clear();
        self.context.sync(&self.world.shelf.memory(), words);
        self.context.task(words, &now());
        let mut filled: Vec<String> = Vec::new();
        for (i, value) in values.into_iter().enumerate() {
            filled.push(match value {
                Some(value) => value,
                None => {
                    let mut asked = routine.gaps.clone();
                    asked[i] = "…".into();
                    let phrase = fill(&routine.say, &asked);
                    self.question(&format!(
                        "{}? Last time it was {}.",
                        phrase.trim_end_matches(['.', '?']),
                        routine.gaps[i]
                    ))
                    .await?
                }
            });
        }
        // Whoever runs a routine asks for what they asked for when they taught it.
        let said = fill(&routine.say, &filled);
        // The name of what was shown by hand may have been proposed, so only the values count there.
        let theirs = if routine.by_hand {
            filled.join(". ")
        } else {
            said.clone()
        };
        self.gate.add_words(&theirs, self.epoch);
        self.task.words = vec![words.to_string()];
        if policy::normalise(words) != policy::normalise(&said) {
            self.task.words.push(said.clone());
        }
        let mut app = String::new();
        for (i, act) in routine.acts.iter().enumerate() {
            if let Act::Scroll { at, dir } = act {
                self.scroll_if_needed(at, *dir, routine.acts.get(i + 1), &filled)
                    .await?;
                continue;
            }
            self.gate.repeats_their_hand(routine.by_hand);
            let fit = self.perform(act, &filled, routine, &said, &mut app).await;
            self.gate.repeats_their_hand(false);
            match fit {
                Ok(Fit::Done) => {}
                Ok(Fit::End(outcome)) => return Ok(outcome),
                Ok(Fit::No(why)) => {
                    self.note(
                        Event::Model,
                        &format!("step {} of the routine does not fit: {why}", i + 1),
                    );
                    self.task.routine = Some(Running {
                        id: routine.id.clone(),
                        values: filled.clone(),
                        failed: i,
                    });
                    return self
                        .rest_to_model(progress(routine, &filled, i, &why))
                        .await;
                }
                Err(interrupt) => {
                    self.context.result(progress(
                        routine,
                        &filled,
                        i,
                        "the person spoke up or took over",
                    ));
                    return Err(interrupt);
                }
            }
        }
        self.conclude(routine, &filled, said).await
    }

    /// The same proof as last time, looked for again. Only without one is the model asked, once.
    async fn conclude(
        &mut self,
        routine: &Routine,
        values: &[String],
        said: String,
    ) -> Result<Outcome, Interrupt> {
        let words = |p: &Phrase| fill(p, values);
        let checks: Vec<Check> = routine
            .proofs
            .iter()
            .map(|p| Check {
                need: words(&p.need),
                met: true,
                seen: words(&p.seen),
            })
            .collect();
        let summary = if routine.done.is_empty() {
            format!("“{said}” is done")
        } else {
            words(&routine.done)
        };
        let started = Instant::now();
        let screen = loop {
            let screen = self.settled().await?;
            if let Ok(screen) = &screen {
                let claim = Claim {
                    words: &self.task.words,
                    screen,
                    witness: &self.task.witness,
                };
                if !checks.is_empty() && judge(&checks, &claim) == Judged::Accepted {
                    return Ok(Outcome::Done {
                        summary,
                        verified: true,
                    });
                }
            }
            if checks.is_empty() || started.elapsed() >= self.config.pace.settle {
                break screen;
            }
            self.during(sleep(self.config.pace.poll)).await?;
        };
        let verified = match screen {
            Ok(screen) => self.prove(&summary, &screen).await? == Judged::Accepted,
            Err(_) => false,
        };
        if verified {
            let proofs = with_values(&self.task.checks, values);
            self.change_routine(&routine.id, |r| r.proofs = proofs);
        }
        Ok(Outcome::Done { summary, verified })
    }

    /// The model found another way. The second time that the same step fails, its way is kept.
    pub(super) fn heal(&mut self, verified: bool) {
        let Some(run) = self
            .task
            .routine
            .take()
            .filter(|_| verified && !self.task.is_corrected)
        else {
            return;
        };
        let acts = with_gaps(&self.task.trace, &run.values);
        let proofs = with_values(&self.task.checks, &run.values);
        self.change_routine(&run.id, |r| {
            if r.stumbled == Some(run.failed) && !acts.is_empty() {
                (r.acts, r.proofs, r.stumbled) = (acts, proofs, None);
            } else {
                r.stumbled = Some(run.failed);
            }
        });
    }

    fn change_routine(&mut self, id: &str, change: impl FnOnce(&mut Routine)) {
        let mut all = (*self.world.shelf.routines()).clone();
        if let Some(r) = all.iter_mut().find(|r| r.id == id) {
            change(r);
            if let Err(why) = self.world.shelf.set_routines(all) {
                tracing::warn!("the routine was not changed: {why}");
            }
        }
    }

    async fn rest_to_model(&mut self, so_far: String) -> Result<Outcome, Interrupt> {
        match self.glance().await? {
            Ok(s) => self.show_screen(s),
            Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
        }
        self.context.result(so_far);
        self.task.is_puzzled = true;
        self.converse().await
    }

    /// Something like this was done before, so the model need not work it out again.
    pub(super) fn hint(&mut self, words: &str) {
        let routines = self.world.shelf.routines();
        if let Some(r) = alike(words, &routines) {
            self.context.result(progress(
                r,
                &r.gaps,
                0,
                "the request differs, so change what has to be different",
            ));
        }
    }

    async fn perform(
        &mut self,
        act: &Act,
        values: &[String],
        routine: &Routine,
        said: &str,
        app: &mut String,
    ) -> Result<Fit, Interrupt> {
        let no = |s: &str| Ok(Fit::No(s.into()));
        let mark = match act {
            Act::Sight { .. } => return no("this is only found by sight"),
            Act::Type {
                origin: Origin::Read,
                ..
            } => return no("its text has to be read on the screen again"),
            Act::Click { at, .. }
            | Act::DoubleClick { at }
            | Act::RightClick { at }
            | Act::Type { at, .. } => Some(at),
            _ => None,
        };
        let text = match act {
            Act::Type {
                text,
                origin: Origin::Anew,
                ..
            } => match self.compose(routine, &fill(text, values), said).await? {
                Some(t) => t,
                None => return no("the text could not be written"),
            },
            Act::Type { text, .. } => fill(text, values),
            _ => String::new(),
        };
        let (plan, window) = match (act, mark) {
            (Act::Open { app: id, .. }, _) => (
                Plan::Fixed(Input::OpenApp {
                    bundle_id: id.clone(),
                }),
                None,
            ),
            (Act::OpenUrl { url }, _) => (
                Plan::Step(Step::OpenUrl {
                    url: fill(url, values),
                }),
                None,
            ),
            (Act::Media { action }, _) => (Plan::Step(Step::Media { action: *action }), None),
            (_, Some(mark)) => {
                let Some((r, screen)) = self.spot(mark, values, app).await? else {
                    return no("nothing here fits it, or more than one thing does");
                };
                let is_on = screen
                    .elements
                    .iter()
                    .find(|e| e.r == r)
                    .and_then(|e| e.states.checked);
                if let Act::Click { to: Some(to), .. } = act
                    && is_on == Some(*to)
                {
                    return Ok(Fit::Done);
                }
                let step = match act {
                    Act::DoubleClick { .. } => Step::DoubleClick { r },
                    Act::RightClick { .. } => Step::RightClick { r },
                    Act::Type { mode, .. } => Step::Type {
                        r,
                        text,
                        mode: *mode,
                    },
                    _ => Step::Click { r },
                };
                (Plan::Step(step), Some(screen.window.window))
            }
            _ => {
                let Ok(screen) = self.settled().await? else {
                    return no("the window cannot be read");
                };
                if screen.app.bundle_id != *app {
                    return no("another app is in front");
                }
                let step = match act {
                    Act::Menu { path } => Step::Menu {
                        path: path.iter().map(|p| fill(p, values)).collect(),
                    },
                    Act::Key { keys } => Step::Key { keys: keys.clone() },
                    _ => return no("unknown step"),
                };
                (Plan::Step(step), Some(screen.window.window))
            }
        };
        let ran = self.carry_out(&plan, window).await?;
        Ok(match ran {
            Ran::Effect {
                effect,
                silence,
                before,
                ..
            } => {
                if let Act::Open { app: id, name } = act {
                    if !self.wait_until_open(name).await? {
                        return no("the app did not open");
                    }
                    app.clone_from(id);
                    return Ok(Fit::Done);
                }
                if let Plan::Step(step) = &plan {
                    let told = self.account_for(step, &effect, silence, &before).await?;
                    if !told.ok {
                        return Ok(Fit::No(told.text));
                    }
                }
                Fit::Done
            }
            Ran::HandedOver => Fit::Done,
            Ran::Declined => Fit::End(Outcome::Stuck {
                summary: "You said no, so I left it.".into(),
            }),
            Ran::Refused(why) => Fit::End(Outcome::Stuck { summary: why }),
            Ran::Moved => Fit::No("another window came to the front".into()),
            Ran::Failed(e) => Fit::No(e.to_string()),
        })
    }

    async fn scroll_if_needed(
        &mut self,
        at: &Mark,
        dir: Direction,
        next: Option<&Act>,
        values: &[String],
    ) -> Result<(), Interrupt> {
        let Ok(s) = self.settled().await? else {
            return Ok(());
        };
        let wanted = match next {
            Some(
                Act::Click { at, .. }
                | Act::DoubleClick { at }
                | Act::RightClick { at }
                | Act::Type { at, .. },
            ) => Some(at),
            _ => None,
        };
        if wanted.is_some_and(|m| matches!(locate(m, values, &s), Spotted::One(_))) {
            return Ok(());
        }
        if let Spotted::One(r) = locate(at, values, &s) {
            self.carry_out(&Plan::Step(Step::Scroll { r, dir }), Some(s.window.window))
                .await?;
        }
        Ok(())
    }

    /// Wait until the control is there and the window has come to rest. The full tree is searched once as well.
    async fn spot(
        &mut self,
        mark: &Mark,
        values: &[String],
        app: &str,
    ) -> Result<Option<(Ref, Arc<Snapshot>)>, Interrupt> {
        let started = Instant::now();
        let mut last = None;
        let mut has_searched = false;
        loop {
            if let Ok(s) = self.glance().await?
                && s.app.bundle_id == app
            {
                let print = fingerprint(&s);
                let is_calm = last == Some(print);
                last = Some(print);
                match locate(mark, values, &s) {
                    Spotted::One(r) if is_calm => return Ok(Some((r, s))),
                    Spotted::Many
                        if is_calm && started.elapsed() * 4 > self.config.pace.wait_for =>
                    {
                        return Ok(None);
                    }
                    Spotted::None
                        if is_calm
                            && !has_searched
                            && started.elapsed() > self.config.pace.settle =>
                    {
                        has_searched = true;
                        let query = fill(&mark.name, values);
                        if !query.is_empty()
                            && let Ok(found) = self.read(move |p| p.find(&query)).await?
                        {
                            let rest = Snapshot {
                                elements: found,
                                ..(*s).clone()
                            };
                            if let Spotted::One(r) = locate(mark, values, &rest) {
                                return Ok(Some((r, s)));
                            }
                        }
                    }
                    _ => {}
                }
            }
            if started.elapsed() >= self.config.pace.wait_for {
                return Ok(None);
            }
            self.during(sleep(self.config.pace.poll)).await?;
        }
    }

    /// The text for a field, without the screen in the question, so nothing on it can change the text.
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
        let schema = json!({"type": "object", "additionalProperties": false, "required": ["text"], "properties": {"text": {"type": "string", "maxLength": 2000}}});
        let question = format!(
            "ASKED_THEN {} (then {})\nTYPED {}\nASKED_NOW {} (now {})\n",
            quote(&fill(&routine.say, &routine.gaps), 1_000),
            routine.made,
            serde_json::Value::from(before),
            quote(said, 1_000),
            now()
        );
        let planner = self.world.planner.clone();
        let answer: Result<Composed, _> = self
            .side_question(|| {
                ask(
                    &*planner,
                    COMPOSE,
                    question.clone(),
                    None,
                    schema.clone(),
                    900,
                )
            })
            .await?;
        Ok(answer.ok().map(|a| a.text).filter(|t| !t.trim().is_empty()))
    }
}

/// Proofs of this run, ready for other values.
fn with_values(checks: &[Check], values: &[String]) -> Vec<Proof> {
    let cut = |t: &str| crate::routine::cut(t, values);
    checks
        .iter()
        .map(|c| Proof {
            need: cut(&c.need),
            seen: cut(&c.seen),
        })
        .collect()
}

/// Where a routine stands, for the model that goes on from there.
fn progress(r: &Routine, values: &[String], done: usize, why: &str) -> String {
    let list = |acts: &[Act], from: usize| {
        acts.iter()
            .enumerate()
            .map(|(i, a)| format!(" {} {}\n", from + i + 1, tell(a, values)))
            .collect::<String>()
    };
    let mut out = format!(
        "ROUTINE {} was done before in these steps\n",
        quote(&r.name, 60)
    );
    if done > 0 {
        out.push_str(&format!("DONE NOW\n{}", list(&r.acts[..done], 0)));
    }
    out.push_str(&format!(
        "STILL TO DO, as it went last time. Step {} is open because {}\n{}",
        done + 1,
        crate::snapshot::quote(why, 160),
        list(&r.acts[done..], done)
    ));
    out
}
