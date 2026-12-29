//! The model loop: one request, steps that run as they arrive, one result, and again.

use super::{
    Outcome, Session,
    act::{Plan, Ran, aim_at, step_key},
    input::Interrupt,
    model::{Generation, now},
};
use crate::codec::{CodecError, Piece, TurnReader};
use crate::diff::{Change, between};
use crate::effects::{
    Silence, Told, called, is_meant, likely, needs_a_look, target_of, tell, told_as_text, way_out,
};
use crate::fastpath::{self, Command};
use crate::grammar::{Choices, Thought, shape, takes_text};
use crate::journal::Event;
use crate::look::{Picture, locate};
use crate::loops::Advice;
use crate::snapshot::{fingerprint, header, is_unreadable, line, prune, quote, render};
use crate::verify::{Claim, Proof, judge, quotes};
use contract::{
    ControlError, DoneStatus, Effect, Element, Frame, Input, ModelError, PermissionKind, Point,
    Ref, Request, Snapshot, Step, Target, WindowRef,
    ui::{Phase, UiEvent},
};
use policy::{Place, Until, clean, normalise};
use std::{fmt::Write, sync::Arc, time::Instant};
use tokio::time::{sleep, timeout};

const MAX_FOUND: usize = 12;
const MAX_REFUSED_DONE: u32 = 2;
const MAX_REFUSALS: u32 = 3;
const MAX_BAD_TURNS: u32 = 3;
const MAX_CRASHES: u32 = 2;
/// How often the person is asked how to go on. After that the task ends with what is known.
const MAX_CALLS_FOR_HELP: u32 = 1;
/// Requests of this many words mostly have several parts, which are worth a plan.
const WORDS_WORTH_A_PLAN: usize = 12;
/// Places from searches and looks that can still be pointed at.
const MAX_REMEMBERED: usize = 40;

/// What one turn did. Written into the conversation even if the turn was cut short.
#[derive(Default)]
struct Log {
    reader: TurnReader,
    lines: Vec<String>,
    ok: u32,
    /// Something is different now, or the model has learnt something.
    moved: bool,
    /// Something may have changed on screen.
    acted: bool,
    /// The next result needs the whole window, because refs went stale.
    full_screen: bool,
    running: Option<String>,
    /// The last action seemed to do nothing. Slow apps sometimes react a moment later.
    no_change: Option<String>,
}

impl Log {
    fn push(&mut self, ok: bool, text: String) {
        self.ok += u32::from(ok);
        self.lines.push(format!(" {} {text}", self.lines.len() + 1));
    }
}

/// What came of one request.
enum Answer {
    End(End),
    /// The engine is away, and nothing was asked.
    NotReady,
}

enum End {
    /// The batch is over and the model should look at the result.
    Batch,
    Finished(Outcome),
}

/// What became of a fast command.
pub(super) enum Quick {
    Ran {
        confirmed: bool,
    },
    /// The person or the rules said no, so the model must not try either.
    Closed(String),
    /// The model may find another way.
    NotPossible(String),
}

impl Session {
    // ---- Fast path ----

    /// First pass over a new task: a fast command if one matches, otherwise the model.
    pub(super) async fn begin(&mut self, words: &str) -> Result<Outcome, Interrupt> {
        let front = match self.origin.take() {
            Some(app) => Some(app),
            None => self.read(|p| p.frontmost()).await?.ok(),
        };
        if let Some(app) = front {
            self.gate.started_in(&app);
        }
        let ran_early = self.partial.ran.take().filter(super::Early::is_fresh);
        let mut already = None;
        let mut note = None;
        if let Some(m) = fastpath::parse(words, &self.apps, &self.config.search_url) {
            let quick = match ran_early.filter(|e| e.command == m.command) {
                Some(early) => Quick::Ran {
                    confirmed: early.confirmed,
                },
                None => self.fast(&m.command).await?,
            };
            match quick {
                Quick::Ran { confirmed } if m.rest.is_none() => {
                    return Ok(Outcome::Done {
                        summary: describe(&m.command),
                        verified: confirmed,
                    });
                }
                Quick::Ran { .. } => already = Some(describe(&m.command)),
                Quick::Closed(reason) => return Ok(Outcome::Stuck { summary: reason }),
                Quick::NotPossible(reason) => {
                    note = Some(format!(
                        "RESULT {} did not work: {reason}\n",
                        describe(&m.command)
                    ))
                }
            }
        } else if let Some(early) = ran_early {
            already = Some(describe(&early.command));
        }

        let untouched = already.is_none() && note.is_none();
        if untouched && self.adopt_ahead(words) {
            return self.converse().await;
        }
        self.forget_ahead();
        self.await_prefill().await?;
        match self.glance().await? {
            Ok(screen) => self.show_screen(screen),
            Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
        }
        self.survey().await?;
        self.context.task(words, &now());
        // The window was shown before the words were known.
        if let Some(screen) = self.shown.as_deref() {
            self.context
                .screen(hints(std::slice::from_ref(&words.to_string()), screen));
        }
        if let Some(done) = already {
            self.context
                .result(format!("RESULT already done: {}\n", quote(&done, 200)));
        }
        if let Some(note) = note {
            self.context.result(note);
        }
        self.converse().await
    }

    /// `Ok(None)` if it did not run. Used while the person is still speaking.
    pub(super) async fn quick(&mut self, command: &Command) -> Result<Option<bool>, Interrupt> {
        Ok(match self.fast(command).await? {
            Quick::Ran { confirmed } => Some(confirmed),
            Quick::Closed(_) | Quick::NotPossible(_) => None,
        })
    }

    async fn fast(&mut self, command: &Command) -> Result<Quick, Interrupt> {
        let not_possible = |s: &str| Ok(Quick::NotPossible(s.into()));
        let plan = match command {
            Command::Open(app) => Plan::Fixed(Input::OpenApp {
                bundle_id: app.bundle_id.clone(),
            }),
            Command::Key { keys, .. } => Plan::Step(Step::Key {
                keys: (*keys).into(),
            }),
            Command::Menu { path, .. } => Plan::Step(Step::Menu {
                path: path.iter().map(|p| (*p).into()).collect(),
            }),
            Command::Media { action, .. } => Plan::Step(Step::Media { action: *action }),
            Command::Url(url) => Plan::Fixed(Input::OpenUrl { url: url.clone() }),
            Command::Quit(app) => {
                // The app of this one answer is the only one that may get the shortcut.
                let front = match self.read(|p| p.frontmost()).await? {
                    Ok(front) => front,
                    Err(e) => return not_possible(&e.to_string()),
                };
                if app.as_ref().is_some_and(|a| a.bundle_id != front.bundle_id) {
                    return not_possible("it is not in front");
                }
                Plan::Fixed(Input::Key {
                    app: front,
                    keys: "cmd+q".into(),
                })
            }
            Command::Type(text) => {
                let focus = match self.glance().await? {
                    Ok(s) => s.focus,
                    Err(e) => return not_possible(&e.to_string()),
                };
                let Some(r) = focus else {
                    return not_possible("no text field has the focus");
                };
                match self.read(move |p| p.resolve(r)).await? {
                    Ok(target) => Plan::Fixed(Input::Type {
                        target,
                        text: text.clone(),
                        mode: contract::TypeMode::Insert,
                    }),
                    Err(e) => return not_possible(&e.to_string()),
                }
            }
        };
        let ran = self.carry_out(&plan, None).await?;
        if let (Command::Open(app), Ran::Effect { .. }) = (command, &ran) {
            self.wait_until_open(&app.name).await?;
        }
        Ok(match ran {
            Ran::Effect { effect, .. } => Quick::Ran {
                confirmed: matches!(effect, Effect::Confirmed { .. }),
            },
            Ran::HandedOver => Quick::Ran { confirmed: false },
            Ran::Declined => Quick::Closed("You said no, so I left it.".into()),
            Ran::Refused(reason) => Quick::Closed(reason),
            Ran::Moved => Quick::NotPossible("the window changed".into()),
            Ran::Failed(e) => Quick::NotPossible(e.to_string()),
        })
    }

    /// Let a running prefill finish, because the real request would read the same text again.
    async fn await_prefill(&mut self) -> Result<(), Interrupt> {
        if let Some(mut prefill) = self.prefill.take() {
            let limit = self.config.pace.prefill;
            if self
                .during(timeout(limit, prefill.join_next()))
                .await?
                .is_err()
            {
                tracing::debug!("the prefill took too long");
            }
        }
        Ok(())
    }

    /// Tell the model what the screen shows now.
    pub(super) fn show_screen(&mut self, screen: Arc<Snapshot>) {
        self.context.screen(self.describe_screen(&screen));
        self.known.extend(screen.elements.iter().map(|e| e.r));
        self.shown = Some(screen);
    }

    /// Look which windows are open, and tell the model if that has changed.
    async fn survey(&mut self) -> Result<(), Interrupt> {
        match self.read(|p| p.windows()).await? {
            Ok(open) => self.tell_windows(open),
            Err(e) => tracing::debug!(error = %e, "no list of windows"),
        }
        Ok(())
    }

    /// As brief as possible, given what the model has seen already.
    pub(super) fn describe_screen(&self, screen: &Snapshot) -> String {
        let budget = self.config.budget;
        let whole = match self.shown.as_deref() {
            None => render(screen, budget),
            Some(old) => match between(old, screen, budget) {
                Change::Nothing => return format!("{} unchanged\n", header(screen)),
                Change::Diff(t) => return t,
                Change::Full(t) => t,
            },
        };
        whole + &hints(&self.task.words, screen)
    }

    // ---- The model ----

    pub(super) async fn converse(&mut self) -> Result<Outcome, Interrupt> {
        loop {
            if self.phase != Phase::Thinking {
                self.phase(Phase::Thinking);
            }
            // An answer that is on its way belongs to the conversation as it is.
            if self.next.is_none()
                && self.fold_if_long(self.config.fold_at)
                && let Ok(screen) = self.glance().await?
            {
                self.show_screen(screen);
                self.survey().await?;
            }
            let mut log = Log::default();
            let result = self.turn(&mut log).await;
            self.write_down(&log);
            self.task.turns += 1;
            self.task.is_puzzled = !log.moved;
            if let End::Finished(outcome) = result? {
                return Ok(outcome);
            }
            if log.full_screen {
                self.shown = None;
            }
            let screen = if log.acted {
                self.settled().await?
            } else {
                self.glance().await?
            };
            match screen {
                Ok(screen) => {
                    let changed = self
                        .shown
                        .as_deref()
                        .is_some_and(|old| fingerprint(old) != fingerprint(&screen));
                    if let Some(action) = log.no_change.filter(|_| changed) {
                        self.task.loops.worked(&action);
                    }
                    self.show_screen(screen);
                }
                Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
            }
            if log.acted {
                self.survey().await?;
            }
            if let Some(outcome) = self.heed_loops().await? {
                return Ok(outcome);
            }
        }
    }

    /// The next request, with a form that fits what is on screen and what is known by now.
    fn next_request(&mut self) -> Request {
        let thought = self.thought();
        let mut request = self.context.request();
        request.schema = Some(self.form(thought, self.shown.as_deref()));
        request
    }

    /// What is worth writing down before the next steps. A surprise is worth a thought, and a single command is not.
    fn thought(&self) -> Thought {
        if self.task.is_puzzled {
            Thought::Think
        } else if !self.task.words.iter().any(|w| has_parts(w)) {
            Thought::None
        } else if self.task.turns == 0 {
            Thought::Plan
        } else {
            Thought::Left
        }
    }

    pub(super) fn form(&self, thought: Thought, screen: Option<&Snapshot>) -> serde_json::Value {
        let choices = Choices {
            screen,
            found: &self.task.found,
        };
        let print = screen.map(fingerprint).unwrap_or_default();
        shape(thought, &choices, |action| {
            self.task.loops.is_useless(action, print)
        })
    }

    /// Places that a search or a look has found stay usable although the window does not list them.
    fn remember(&mut self, found: impl IntoIterator<Item = (Ref, bool)>) {
        let before = self.task.found.len();
        self.task.found.extend(found);
        self.known
            .extend(self.task.found[before..].iter().map(|(r, _)| *r));
        let extra = self.task.found.len().saturating_sub(MAX_REMEMBERED);
        self.task.found.drain(..extra);
    }

    fn write_down(&mut self, log: &Log) {
        if let Some(text) = log.reader.transcript() {
            self.context.assistant(text);
        }
        let mut out = format!("RESULT {}/{} ok\n", log.ok, log.lines.len());
        for l in &log.lines {
            _ = writeln!(out, "{l}");
        }
        if let Some(running) = &log.running {
            _ = writeln!(
                out,
                " interrupted during: {}. It may or may not have happened",
                quote(running, 120)
            );
        }
        self.context.result(out);
    }

    /// Notice when work goes in circles. The model gets a chance to think first. The person is asked only if that did not
    /// help, and only once.
    async fn heed_loops(&mut self) -> Result<Option<Outcome>, Interrupt> {
        let screen = self.shown.as_deref().map(fingerprint).unwrap_or_default();
        match self.task.loops.after_turn(screen, self.task.active()) {
            Advice::Continue => {}
            Advice::Nudge => {
                let useless = self.task.loops.useless(screen);
                self.context
                    .result(way_out(&useless, self.shown.as_deref()));
                self.task.is_puzzled = true;
            }
            Advice::AskPerson if self.task.calls_for_help >= MAX_CALLS_FOR_HELP => {
                return Ok(Some(Outcome::Stuck {
                    summary: match &self.task.dead_end {
                        Some(label) => format!(
                            "I could not finish this. What I tried last had no effect: {label}"
                        ),
                        None => {
                            "I could not finish this. I kept coming back to the same place.".into()
                        }
                    },
                }));
            }
            Advice::AskPerson => {
                self.task.calls_for_help += 1;
                let question = match &self.task.dead_end {
                    Some(label) => format!(
                        "I am not getting any further. This has no effect here: {label}. How else can it be done?"
                    ),
                    None => format!(
                        "I am not getting any further in {}. What should I do next?",
                        self.shown
                            .as_deref()
                            .map_or("this app".into(), |s| clean(&s.app.name))
                    ),
                };
                self.question(&question).await?;
                self.task.loops.go_on();
                self.task.is_puzzled = true;
            }
            Advice::OutOfBudget => {
                self.question("This is taking a while. Shall I keep going?")
                    .await?;
                self.task.loops.go_on();
                self.task.waited = self.task.started.elapsed();
            }
        }
        Ok(None)
    }

    /// Wait until two looks in a row agree, within a limit.
    async fn settled(&mut self) -> Result<Result<Arc<Snapshot>, ControlError>, Interrupt> {
        let started = Instant::now();
        let mut last: Option<u64> = None;
        loop {
            let screen = self.glance().await?;
            let print = screen.as_ref().ok().map(|s| fingerprint(s));
            if (print.is_some() && print == last) || started.elapsed() >= self.config.pace.settle {
                return Ok(screen);
            }
            last = print;
            self.during(sleep(self.config.pace.poll)).await?;
        }
    }

    /// One answer. The same question is asked again if the engine was away.
    async fn turn(&mut self, log: &mut Log) -> Result<End, Interrupt> {
        let mut since = None;
        loop {
            let generation = match self.next.take() {
                Some(begun) => begun,
                None => {
                    let request = self.next_request();
                    self.generate(request)
                }
            };
            match self.read_answer(generation, log).await? {
                Answer::End(end) => return Ok(end),
                Answer::NotReady if self.engine_may_return(&mut since).await? => {}
                Answer::NotReady => return Ok(self.no_model(&ModelError::NotReady)),
            }
        }
    }

    fn no_model(&mut self, e: &ModelError) -> End {
        self.problem("The model stopped working", &e.to_string(), None);
        End::Finished(Outcome::Stuck {
            summary: "I could not finish, because the model stopped working.".into(),
        })
    }

    /// Steps run while the rest is still being written. Leaving this function drops the request, which tells the
    /// engine to stop.
    async fn read_answer(
        &mut self,
        mut generation: Generation,
        log: &mut Log,
    ) -> Result<Answer, Interrupt> {
        let mut expected = self.shown.as_deref().map(|s| s.window.window);
        while let Some(delta) = self.during(generation.text.recv()).await? {
            let pieces = match log.reader.feed(&delta) {
                Ok(p) => p,
                Err(e) => return Ok(Answer::End(self.bad_turn(&e, log))),
            };
            let mut on = None;
            for piece in pieces {
                match piece {
                    Piece::Say(text) => self.say(&text),
                    Piece::On(name) => on = Some(name),
                    Piece::Step(step) => {
                        if let Some(why) = self.is_mistaken(&step, on.take()) {
                            log.moved = true;
                            log.push(false, format!("{} not run: {why}", short(&step)));
                            return Ok(Answer::End(End::Batch));
                        }
                        if let Some(end) = self.step(step, log, &mut expected).await? {
                            return Ok(Answer::End(end));
                        }
                    }
                }
            }
        }

        let reply = match self.during(generation.reply.join_next()).await? {
            Some(Ok(r)) => r,
            Some(Err(_)) | None => Err(ModelError::Crashed("the request failed".into())),
        };
        match reply {
            Ok(reply) => {
                let t = reply.timing;
                self.note(
                    Event::Model,
                    &format!(
                        "{} of {} prompt tokens cached, {:.0} ms",
                        t.cached_tokens, t.prompt_tokens, t.total_ms
                    ),
                );
                Ok(Answer::End(match log.reader.finish() {
                    Ok(()) => {
                        self.task.bad_turns = 0;
                        End::Batch
                    }
                    Err(e) => self.bad_turn(&e, log),
                }))
            }
            Err(ModelError::NotReady) => Ok(Answer::NotReady),
            Err(ModelError::Truncated { .. }) => {
                Ok(Answer::End(self.bad_turn(&CodecError::TooLong, log)))
            }
            // The engine is started again by itself. What already ran is known, so the task can go on from there.
            Err(ModelError::Crashed(why)) if self.task.crashes < MAX_CRASHES => {
                self.task.crashes += 1;
                self.note(Event::Model, &format!("the engine stopped: {why}"));
                log.push(false, "not run: the end of the answer was lost".into());
                Ok(Answer::End(End::Batch))
            }
            Err(e) => Ok(Answer::End(self.no_model(&e))),
        }
    }

    fn bad_turn(&mut self, error: &CodecError, log: &mut Log) -> End {
        self.task.bad_turns += 1;
        log.push(
            false,
            format!(
                "not run: {}. Reply with the JSON object described above",
                clean(&error.to_string())
            ),
        );
        if self.task.bad_turns >= MAX_BAD_TURNS {
            return End::Finished(Outcome::Stuck {
                summary: "I could not work out the next step.".into(),
            });
        }
        End::Batch
    }

    fn say(&self, text: &str) {
        let text = clean(text);
        if !text.is_empty() {
            self.send(UiEvent::Say { text });
        }
    }

    /// Run one step. `Some` ends the batch.
    async fn step(
        &mut self,
        step: Step,
        log: &mut Log,
        expected: &mut Option<WindowRef>,
    ) -> Result<Option<End>, Interrupt> {
        match &step {
            Step::Done { status, evidence } => {
                return self.claim(*status, evidence, log).await.map(Some);
            }
            Step::Ask { question } if self.is_for_the_person(question) => {
                return self.sign_in(log).await.map(Some);
            }
            Step::Ask { question } if policy::names_secret(question) => {
                log.push(
                    false,
                    "ask not run: passwords and codes are never asked for".into(),
                );
                return Ok(Some(self.count_refusal()));
            }
            Step::Ask { question } if self.task.asked.contains(&normalise(question)) => {
                log.push(
                    false,
                    "ask not run: you asked that before, and there is no other answer. Find another way, or finish with status partial and say what is missing"
                        .into(),
                );
                return Ok(Some(End::Batch));
            }
            Step::Ask { question } => {
                self.task.asked.insert(normalise(question));
                log.moved = true;
                log.push(true, "asked the person".into());
                self.question(&clean(question)).await?;
                return Ok(Some(End::Batch));
            }
            Step::Find { query } => return self.find(query, log).await.map(Some),
            Step::Look { what } => return self.look(what, log).await.map(Some),
            Step::WaitFor { text } => {
                let seen = self.wait_for(text).await?;
                // The model waited for this window, so it may act in it.
                *expected = None;
                log.acted = true;
                log.moved |= seen;
                let what = quote(text, 80);
                log.push(
                    seen,
                    if seen {
                        format!("wait_for {what} appeared")
                    } else {
                        format!("wait_for {what} did not appear")
                    },
                );
                return Ok((!seen).then_some(End::Batch));
            }
            Step::Show { r, note } => {
                let r = *r;
                match self.read(move |p| p.resolve(r)).await? {
                    Ok(t) => {
                        if let Some((at, frame)) = aim_at(&t) {
                            self.send(UiEvent::Aim {
                                label: clean(note),
                                at,
                                frame,
                            });
                        }
                        log.moved = true;
                        log.push(true, format!("show {r} done"));
                        return Ok(None);
                    }
                    Err(e) => return Ok(Some(self.failed(&step, &e, log))),
                }
            }
            _ => {}
        }

        let target = self.shown.as_deref().and_then(|s| target_of(&step, s));
        let what = match target {
            Some(target) => format!("{} {target}", short(&step)),
            None => short(&step),
        };
        if let Step::Key { keys } = &step
            && names_no_key(keys)
        {
            log.push(
                false,
                format!("{what} not run: this is not a key. click selects one thing, and key shift+down after it adds the next one below. Things that are not next to each other are done one at a time"),
            );
            return Ok(Some(End::Batch));
        }
        if let Some(reason) = self.blocked(&step) {
            log.push(false, format!("{what} not run: {reason}"));
            return Ok(Some(End::Batch));
        }
        if let Step::Click { r } = step
            && let Some(name) = self.name_of(r)
            && self.is_for_the_person(&name)
        {
            return self.sign_in(log).await.map(Some);
        }
        log.running = Some(what.clone());
        let ran = self.carry_out(&Plan::Step(step.clone()), *expected).await?;
        log.running = None;
        log.acted = true;
        let moves_on = matches!(
            step,
            Step::Open { .. } | Step::OpenUrl { .. } | Step::Focus { .. }
        );
        Ok(match ran {
            Ran::Effect {
                effect,
                was_announced,
                silence,
                sent,
                before,
            } => {
                let mut told = self.account_for(&step, &effect, silence, &before).await?;
                if sent && told.moved {
                    // Mailboxes and orders often show up later, which must not lead to a second one.
                    told.text.push_str(
                        ". Unless the window shows a problem, it is out, so do not do it again",
                    );
                }
                log.moved |= told.moved;
                log.push(told.ok, format!("{what} {}", told.text));
                log.no_change = (!told.ok).then(|| step_key(&step));
                if let Step::Open { app } = &step {
                    self.wait_until_open(app).await?;
                }
                if moves_on {
                    *expected = None;
                }
                (!told.goes_on || was_announced).then_some(End::Batch)
            }
            Ran::Moved => {
                log.push(
                    false,
                    format!("{what} not run: another window is in front now"),
                );
                Some(End::Batch)
            }
            Ran::Declined => {
                self.task.loops.refused(&step_key(&step));
                log.push(
                    false,
                    format!("{what} not run: the person said no. Do not try it another way"),
                );
                Some(self.count_refusal())
            }
            Ran::Refused(reason) => {
                self.task.loops.refused(&step_key(&step));
                log.push(
                    false,
                    format!("{what} refused: {reason} Do not try it another way"),
                );
                Some(self.count_refusal())
            }
            Ran::HandedOver => {
                log.moved = true;
                log.push(
                    true,
                    format!("{what} left to the person, who is done with it"),
                );
                Some(End::Batch)
            }
            Ran::Failed(e) => Some(self.failed(&step, &e, log)),
        })
    }

    /// A reference that the model was never shown, or one that belongs to something else than it says.
    fn is_mistaken(&self, step: &Step, on: Option<String>) -> Option<String> {
        let r = step.target()?;
        if !self.known.contains(&r) {
            return Some(format!(
                "you have not seen {r}. Wait for the window, then use the refs it shows"
            ));
        }
        let (on, screen) = (on?, self.shown.as_deref()?);
        let e = screen.elements.iter().find(|e| e.r == r)?;
        if is_meant(&on, screen, e) {
            return None;
        }
        let is = target_of(step, screen).unwrap_or_default();
        let mut why = format!("{r} is {is}, and you meant {}", quote(&on, 50));
        let right: Vec<String> = called(&on, screen).iter().map(Ref::to_string).collect();
        if !right.is_empty() {
            _ = write!(why, ", which is {}", right.join(" or "));
        }
        Some(why)
    }

    /// Put what came of a step into words. If something changed that the executor could not attribute to it, look what.
    async fn account_for(
        &mut self,
        step: &Step,
        effect: &Effect,
        silence: Option<Silence>,
        before: &Snapshot,
    ) -> Result<Told, Interrupt> {
        let now = if silence.is_none() && needs_a_look(step, effect, before) {
            self.glance().await?.ok()
        } else {
            None
        };
        let told = tell(step, effect, silence, before, now.as_deref());
        if *effect == Effect::Unknown && silence.is_none() && told.moved {
            // The window did change, so the same step may make sense again when it looks as it did before.
            self.task.loops.worked(&step_key(step));
        }
        Ok(told)
    }

    fn name_of(&self, r: Ref) -> Option<String> {
        let screen = self.shown.as_deref()?;
        let e = screen.elements.iter().find(|e| e.r == r)?;
        Some(e.name.clone())
    }

    /// Whether these words are about signing in while the page in front waits for a password. Nobody but the person can
    /// do that part, so asking about it or pressing the button leads nowhere. Said once for each window.
    fn is_for_the_person(&self, words: &str) -> bool {
        let waits = |s: &Snapshot| {
            let is_secret = |e: &Element| e.secure && !e.states.disabled;
            s.elements.iter().any(is_secret) && !self.task.handed_over.contains(&s.window.title)
        };
        (policy::speaks_of_signing_in(words) || policy::names_secret(words))
            && self.shown.as_deref().is_some_and(waits)
    }

    /// Leave a page that asks for a password to the person.
    async fn sign_in(&mut self, log: &mut Log) -> Result<End, Interrupt> {
        if let Some(title) = self.shown.as_deref().map(|s| s.window.title.clone()) {
            self.task.handed_over.insert(title);
        }
        log.push(
            true,
            "signing in was left to the person, who is done with it. Go on with the task".into(),
        );
        log.acted = true;
        log.moved = true;
        log.full_screen = true;
        self.hand_over(
            "This page asks for a password. Please sign in yourself, and I will go on after that.",
            Until::Entered,
        )
        .await?;
        Ok(End::Batch)
    }

    fn count_refusal(&mut self) -> End {
        self.task.refusals += 1;
        if self.task.refusals >= MAX_REFUSALS {
            return End::Finished(Outcome::Stuck {
                summary: "I stopped, because this needs something I may not do.".into(),
            });
        }
        End::Batch
    }

    fn failed(&mut self, step: &Step, e: &ControlError, log: &mut Log) -> End {
        let what = short(step);
        match e {
            ControlError::StaleRef { r } => {
                log.full_screen = true;
                log.push(
                    false,
                    format!("{what} not run: {r} is stale. Use the refs below"),
                );
            }
            ControlError::PermissionDenied {
                kind,
                bundle_id,
                name,
            } => return self.not_allowed(*kind, bundle_id.as_deref(), name),
            e => log.push(
                false,
                format!("{what} failed: {}", quote(&e.to_string(), 200)),
            ),
        }
        End::Batch
    }

    /// The person can put this right, and then ask again.
    fn not_allowed(&mut self, kind: PermissionKind, bundle_id: Option<&str>, name: &str) -> End {
        const TITLE: &str = "macOS has not allowed this yet";
        match (kind, bundle_id) {
            (PermissionKind::Control, Some(id)) => {
                self.note(Event::Problem, &format!("{TITLE}: {name}"));
                self.send(UiEvent::AppNotAllowed {
                    bundle_id: id.into(),
                    name: name.into(),
                });
            }
            (PermissionKind::Control, None) => self.problem(
                TITLE,
                &format!(
                    "This needs access to the whole Mac: {name}. Allow that in System Settings, then ask again."
                ),
                Some(kind.into()),
            ),
            (PermissionKind::ScreenRecording, _) => self.problem(
                TITLE,
                &format!("Allow {name} in System Settings, then ask again."),
                Some(kind.into()),
            ),
        }
        End::Finished(Outcome::Stuck {
            summary: format!("I need permission for {name}."),
        })
    }

    async fn wait_for(&mut self, text: &str) -> Result<bool, Interrupt> {
        let wanted = clean(text).to_lowercase();
        let has = |s: &str| clean(s).to_lowercase().contains(&wanted);
        self.poll_until(self.config.pace.wait_for, |s| {
            s.is_ok_and(|s| {
                has(&s.window.title)
                    || s.elements
                        .iter()
                        .any(|e| has(&e.name) || (!e.secure && e.value.as_deref().is_some_and(has)))
            })
        })
        .await
    }

    /// Launching takes time. Typing into the old window meanwhile would be wrong.
    async fn wait_until_open(&mut self, app: &str) -> Result<bool, Interrupt> {
        let wanted = app.trim().to_lowercase();
        let is_it = |name: &str, bundle_id: &str| {
            name.to_lowercase().contains(&wanted) || bundle_id.to_lowercase() == wanted
        };
        self.poll_until(self.config.pace.launch, |s| match s {
            Ok(s) => is_it(&s.app.name, &s.app.bundle_id),
            // It is in front, and macOS does not let us read it. Waiting changes nothing about that.
            Err(ControlError::PermissionDenied {
                name, bundle_id, ..
            }) => is_it(name, bundle_id.as_deref().unwrap_or_default()),
            Err(_) => false,
        })
        .await
    }

    async fn poll_until(
        &mut self,
        limit: std::time::Duration,
        met: impl Fn(Result<&Snapshot, &ControlError>) -> bool,
    ) -> Result<bool, Interrupt> {
        let started = Instant::now();
        loop {
            if met(self.glance().await?.as_deref()) {
                return Ok(true);
            }
            if started.elapsed() >= limit {
                return Ok(false);
            }
            self.during(sleep(self.config.pace.poll)).await?;
        }
    }

    async fn find(&mut self, query: &str, log: &mut Log) -> Result<End, Interrupt> {
        let shown = quote(query, 80);
        let print = self.shown.as_deref().map(fingerprint).unwrap_or_default();
        let key = format!("find {}", clean(query).to_lowercase());
        let is_repeated = self.task.loops.is_useless(&key, print);
        self.task.loops.was_so_already(&key, print);
        let readable = match self.glance().await? {
            Ok(s) if self.gate.may_read(&s.app) => s,
            Ok(_) => {
                log.push(false, format!("find {shown} not run: this app is private"));
                return Ok(End::Batch);
            }
            Err(e) => {
                return Ok(self.failed(
                    &Step::Find {
                        query: query.into(),
                    },
                    &e,
                    log,
                ));
            }
        };
        let wanted = query.to_string();
        let found = self.read(move |p| p.find(&wanted)).await?;
        // The search ran in whichever app was in front by then, which may be a private one.
        let front = self.read(|p| p.frontmost()).await?;
        if !front.is_ok_and(|a| a.pid == readable.app.pid && a.bundle_id == readable.app.bundle_id)
        {
            log.push(
                false,
                format!("find {shown} not run: another app came to the front"),
            );
            return Ok(End::Batch);
        }
        match found {
            Ok(mut found) => {
                policy::shield(&mut found);
                // A field without a name is known to be secret only from the text beside it.
                for e in found.iter_mut().filter(|e| !e.secure) {
                    if readable.elements.iter().any(|k| k.r == e.r && k.secure) {
                        e.secure = true;
                        e.value = None;
                    }
                }
                self.gate.observe(&readable.app, &found);
                self.remember(found.iter().take(MAX_FOUND).map(|e| (e.r, takes_text(e))));
                log.moved = !found.is_empty() && !is_repeated;
                let mut text = format!("find {shown}: {} found", found.len());
                if is_repeated {
                    text.push_str(", the same as before. Use one of them, or scroll");
                }
                for e in found.iter().take(MAX_FOUND) {
                    _ = write!(text, "\n  {}", found_line(e, &readable));
                }
                log.push(!found.is_empty(), text);
            }
            Err(e) => {
                return Ok(self.failed(
                    &Step::Find {
                        query: query.into(),
                    },
                    &e,
                    log,
                ));
            }
        }
        Ok(End::Batch)
    }

    /// Find something by sight, in a separate conversation, and turn it into a normal ref.
    async fn look(&mut self, what: &str, log: &mut Log) -> Result<End, Interrupt> {
        let step = Step::Look { what: what.into() };
        let shown = quote(what, 80);
        let before = match self.glance().await? {
            Ok(s) if self.gate.may_read(&s.app) => s,
            Ok(_) => {
                log.push(false, format!("look {shown} not run: this app is private"));
                return Ok(End::Batch);
            }
            Err(e) => return Ok(self.failed(&step, &e, log)),
        };
        let as_text = if is_unreadable(&before) {
            Vec::new()
        } else {
            told_as_text(what, &before)
        };
        if !as_text.is_empty() {
            // Reading it takes no time, and what a picture shows of it is less exact.
            log.moved = true;
            log.push(
                false,
                format!(
                    "look {shown} not run: this window can be read as text, and says\n  {}",
                    as_text.join("\n  ")
                ),
            );
            return Ok(End::Batch);
        }
        let window = before.window.window;
        let frame = match self.read(move |p| p.capture(window)).await? {
            Ok(f) => f,
            Err(e) => return Ok(self.failed(&step, &e, log)),
        };
        let planner = self.world.planner.clone();
        let answer = self
            .side_question(|| locate(&*planner, &frame, what))
            .await?;
        if answer.is_ok() {
            self.task.loops.looked();
        }
        let picture = match answer {
            Ok(p) => p,
            Err(e) => {
                log.push(
                    false,
                    format!("look {shown} failed: {}", clean(&e.to_string())),
                );
                return Ok(End::Batch);
            }
        };
        // The picture is seconds old by now. A window that moved would shift every coordinate.
        let after = self.glance().await?;
        if !after
            .as_ref()
            .is_ok_and(|a| a.window.window == window && a.window.frame == before.window.frame)
        {
            log.push(
                false,
                format!("look {shown}: the window moved meanwhile. Look again"),
            );
            return Ok(End::Batch);
        }
        let frame = Arc::new(frame);
        let mut text = format!("look {shown}: ");
        let mut is_there = false;
        match picture.place {
            None => text.push_str("not visible"),
            Some(point) => match self.adopt(&frame, point, clean(what)).await? {
                Ok(t) => {
                    is_there = true;
                    _ = write!(text, "it is {} {}", t.r, quote(&t.role, 20));
                }
                Err(e) => return Ok(self.failed(&step, &e, log)),
            },
        }
        text.push_str(&self.describe_picture(&frame, picture).await?);
        if !is_unreadable(&before) {
            text.push_str(
                "\n  SCREEN has the words of this window as text. To check files, fields or settings, read it there",
            );
        }
        log.moved = is_there;
        log.push(is_there, text);
        Ok(End::Batch)
    }

    /// Turn a place in the picture into something that can be pointed at.
    async fn adopt(
        &mut self,
        frame: &Arc<Frame>,
        point: Point,
        name: String,
    ) -> Result<Result<Target, ControlError>, Interrupt> {
        let frame = frame.clone();
        let found = self
            .read(move |p| p.adopt_point(&frame, point, &name))
            .await?;
        if let Ok(t) = &found {
            let is_field = matches!(t.role.as_str(), "field" | "combobox");
            self.remember([(t.r, is_field)]);
        }
        Ok(found)
    }

    /// What else the picture shows, with a reference for each thing that has a name. The model that plans never sees the
    /// picture itself.
    async fn describe_picture(
        &mut self,
        frame: &Arc<Frame>,
        picture: Picture,
    ) -> Result<String, Interrupt> {
        let mut out = String::new();
        if !clean(&picture.shows).is_empty() {
            _ = write!(out, "\n  the picture shows {}", quote(&picture.shows, 240));
        }
        for (name, point) in picture.others {
            // A place that cannot be used is only left out.
            if let Ok(t) = self.adopt(frame, point, clean(&name)).await? {
                _ = write!(out, "\n  {} is {}", t.r, quote(&name, 60));
            }
        }
        Ok(out)
    }

    /// The model says it is finished. Believe it only with proof that can be read again now.
    async fn claim(
        &mut self,
        status: DoneStatus,
        evidence: &str,
        log: &mut Log,
    ) -> Result<End, Interrupt> {
        let summary = clean(evidence);
        if status != DoneStatus::Complete && self.is_for_the_person(evidence) {
            return self.sign_in(log).await;
        }
        match status {
            DoneStatus::Complete => {}
            DoneStatus::Partial => {
                return Ok(End::Finished(Outcome::Done {
                    summary,
                    verified: false,
                }));
            }
            DoneStatus::Blocked => {
                let screen = self.glance().await?;
                return Ok(match screen {
                    // The person can allow the app, which helps them more than hearing that it cannot be seen.
                    Err(ControlError::PermissionDenied {
                        kind,
                        bundle_id,
                        name,
                    }) => self.not_allowed(kind, bundle_id.as_deref(), &name),
                    _ => End::Finished(Outcome::Stuck { summary }),
                });
            }
        }
        let proof = match self.settled().await? {
            Err(ControlError::PermissionDenied {
                kind,
                bundle_id,
                name,
            }) => return Ok(self.not_allowed(kind, bundle_id.as_deref(), &name)),
            Err(e) => Proof::Missing(vec![format!("a readable screen ({e})")]),
            Ok(screen) => self.prove(evidence, &screen).await?,
        };
        let (missing, is_real) = match proof {
            // The parts are proven, and the sentence that the person would read claims more than that.
            Proof::Accepted
                if policy::boasts_of_sending(&summary) && !self.task.witness.has_sent() =>
            {
                (vec!["that anything was sent or paid for".into()], true)
            }
            Proof::Accepted => {
                log.push(true, "done accepted".into());
                return Ok(End::Finished(Outcome::Done {
                    summary,
                    verified: true,
                }));
            }
            Proof::Weak(w) => (w, true),
            Proof::Missing(m) => (m, false),
        };
        self.task.refused_done += 1;
        let missing = missing.join("; ");
        self.note(Event::Refused, &format!("done without proof of: {missing}"));
        log.push(
            false,
            format!("done refused. Not proven: {}", quote(&missing, 300)),
        );
        if self.task.refused_done < MAX_REFUSED_DONE {
            return Ok(End::Batch);
        }
        // Work that cannot be read back may well be done. It is reported, and never as checked.
        let unsure = self.task.witness.acted() && (is_real || self.task.witness.is_blind());
        Ok(End::Finished(if unsure {
            Outcome::Done {
                summary: format!("I finished, but I could not confirm: {missing}"),
                verified: false,
            }
        } else {
            Outcome::Stuck {
                summary: format!("I could not confirm: {missing}"),
            }
        }))
    }

    async fn prove(&mut self, evidence: &str, screen: &Arc<Snapshot>) -> Result<Proof, Interrupt> {
        let (planner, words) = (self.world.planner.clone(), self.task.words.clone());
        let (budget, account) = (self.config.budget, self.task.witness.account());
        let answer = self
            .side_question(|| quotes(&*planner, &words, &account, screen, evidence, budget))
            .await?;
        Ok(match answer {
            Ok(checks) => {
                let claim = Claim {
                    words: &words,
                    screen,
                    witness: &self.task.witness,
                };
                judge(&checks, &claim)
            }
            Err(e) => Proof::Missing(vec![format!("a check of the result ({e})")]),
        })
    }
}

/// A search result with the row it is in or the words beside it, because several may have the same name.
fn found_line(e: &Element, readable: &Snapshot) -> String {
    let shown = prune(readable.elements.iter());
    let in_view = shown.iter().find(|s| s.element.r == e.r);
    let mut out = line(e, in_view.and_then(|s| s.label));
    let own = clean(e.value.as_deref().unwrap_or(&e.name));
    match policy::place_of(&readable.elements, e.r) {
        Some(Place {
            row: Some(row),
            words,
        }) => {
            _ = write!(out, " in row {row}");
            if words != own {
                _ = write!(out, " {}", quote(&words, 80));
            }
        }
        Some(Place { row: None, words }) => _ = write!(out, " beside {}", quote(&words, 80)),
        None => {
            if let Some(group) = &e.group {
                _ = write!(out, " in {}", clean(group));
            }
        }
    }
    if !readable.elements.iter().any(|r| r.r == e.r) {
        out.push_str(" out of view, can be used as it is");
    }
    out
}

/// The mouse, or modifiers without a key. Models ask for them to select several things.
fn names_no_key(keys: &str) -> bool {
    let last = keys.rsplit('+').next().unwrap_or_default();
    matches!(
        last.trim().to_lowercase().as_str(),
        "click" | "leftclick" | "left_click" | "drag" | "cmd" | "shift" | "opt" | "ctrl"
    )
}

/// The lines of a long window that have most to do with the request, once more.
pub(super) fn hints(words: &[String], screen: &Snapshot) -> String {
    let found = likely(&words.join(". "), screen);
    found.iter().map(|l| format!("MATCH {l}\n")).collect()
}

/// Whether a request is long enough to have more than one part. Counts letters where words are not set apart.
pub(super) fn has_parts(words: &str) -> bool {
    let dense = words
        .chars()
        .filter(|c| matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{0E00}'..='\u{0E7F}'))
        .count();
    words.split_whitespace().count() + dense / 2 >= WORDS_WORTH_A_PLAN
}

fn describe(command: &Command) -> String {
    match command {
        Command::Open(app) => format!("Opened {}", app.name),
        Command::Key { label, .. } | Command::Menu { label, .. } | Command::Media { label, .. } => {
            (*label).into()
        }
        Command::Quit(Some(app)) => format!("Quit {}", app.name),
        Command::Quit(None) => "Quit".into(),
        Command::Type(_) => "Typed it".into(),
        Command::Url(_) => "Opened the page".into(),
    }
}

/// How a step is named in results. Short, because the model wrote the full version itself.
fn short(step: &Step) -> String {
    match step {
        Step::Click { r } => format!("click {r}"),
        Step::DoubleClick { r } => format!("double_click {r}"),
        Step::RightClick { r } => format!("right_click {r}"),
        Step::Type { r, .. } => format!("type into {r}"),
        Step::Key { keys } => format!("key {}", clean(keys)),
        Step::Scroll { r, .. } => format!("scroll {r}"),
        Step::Menu { path } => format!("menu {}", quote(&path.join(" > "), 80)),
        Step::Media { action } => format!("media {action:?}"),
        Step::Open { app } => format!("open {}", quote(app, 40)),
        Step::OpenUrl { .. } => "open_url".into(),
        Step::Focus { w } => format!("focus {w}"),
        Step::WaitFor { .. } => "wait_for".into(),
        Step::Find { .. } => "find".into(),
        Step::Look { .. } => "look".into(),
        Step::Show { r, .. } => format!("show {r}"),
        Step::Ask { .. } => "ask".into(),
        Step::Done { .. } => "done".into(),
    }
}
