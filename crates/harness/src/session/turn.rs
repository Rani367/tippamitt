//! The model loop: one request, steps that run as they arrive, one result, and again.

use super::{
    Outcome, Session,
    act::{Plan, Ran, aim_at, label_of_writing, step_key},
    drawn::shows_the_end,
    input::Interrupt,
    model::{Generation, now},
    write::{self, Trouble},
};
use crate::codec::{CodecError, Piece, TurnReader};
use crate::diff::{Change, between};
use crate::effects::{
    Silence, Told, also_selects, called, drawn_again, is_meant, is_only_selected, likely,
    named_exactly, needs_a_look, target_of, tell, told_as_text, way_out, ways_on,
};
use crate::fastpath::{self, Command};
use crate::grammar::{AHEAD, Choices, Thought, shape, takes_text};
use crate::journal::Event;
use crate::look::{Picture, Seen, locate, shows_it};
use crate::loops::{Advice, Try};
use crate::snapshot::{
    editor, fingerprint, header, is_loading, is_renaming, is_unreadable, line, prune, quote, render,
};
use crate::verify::{Claim, Proof, judge, quotes};
use crate::witness::letters;
use crate::words::{
    apart, asks_for_a_text, asks_to_go_on, asks_to_move, same, spoken_digits, telling, was_said,
};
use contract::{
    ControlError, DoneStatus, Effect, Element, Frame, Input, ModelError, PermissionKind, Point,
    Ref, Request, Snapshot, Step, Target, TypeMode, WindowRef,
    ui::{Phase, UiEvent},
};
use policy::{Place, Unfit, Until, clean, normalise};
use std::{fmt::Write, sync::Arc, time::Instant};
use tokio::time::{sleep, timeout};

const MAX_FOUND: usize = 12;
const MAX_REFUSED_DONE: u32 = 2;
const MAX_CLAIMS: u32 = 8;
const MAX_REFUSALS: u32 = 3;
const MAX_BAD_TURNS: u32 = 3;
const MAX_CRASHES: u32 = 2;
/// How often the same thing is pressed without a look at what it does, and at all before something else is done.
const ENOUGH_IN_A_ROW: u32 = 5;
const MOST_IN_A_ROW: u32 = 10;
/// How often the person is asked how to go on. After that the task ends with what is known.
const MAX_CALLS_FOR_HELP: u32 = 1;
/// How often a task goes on by itself after its budget of turns and time is spent.
const MAX_ROUNDS: u32 = 4;
/// Requests of this many words mostly have several parts, which are worth a plan.
const WORDS_WORTH_A_PLAN: usize = 12;
/// Places from searches and looks that can still be pointed at.
const MAX_REMEMBERED: usize = 40;
/// Whoever goes from app to app so often without doing anything there has lost the thread.
const MOST_HOPS: u32 = 3;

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
    /// A step had no place in the request, or led on to yet another app.
    strayed: bool,
    /// Where the last step typed something.
    typed: Option<Ref>,
    /// Text went to the field that had the keyboard, whichever that was.
    has_guessed: bool,
    /// The last step, if it was a click.
    clicked: Option<Ref>,
    /// The operation of the last step.
    op: Option<String>,
    /// Windows that the steps have left behind, as they looked then.
    passed: Vec<String>,
    /// The first step opens an app or a page.
    opens: bool,
    /// The first steps, in the words of the model.
    start: Vec<String>,
    /// What the model wrote will still be to do after these steps.
    left: Option<String>,
    /// The person was told or asked about the last step. The rest waits for what came of it, unless there is no rest.
    announced: bool,
    /// Another window or a menu has come up since the model looked.
    opened: bool,
    /// The window in which something was found by its name, after the last one that the model saw.
    now: Option<Arc<Snapshot>>,
    /// The next result needs the whole window, because refs went stale.
    full_screen: bool,
    running: Option<String>,
    /// The last action seemed to do nothing. Slow apps sometimes react a moment later.
    no_change: Option<String>,
}

impl Log {
    /// So many steps in the same order are no accident.
    const START: usize = 2;

    /// Whether the model has named something that comes after these steps. Often it names what these steps do instead,
    /// and then says in the same words that it is done.
    fn leaves_open(&self, evidence: &str) -> bool {
        let done = telling(evidence);
        self.left.as_deref().is_some_and(|left| {
            let left = telling(left);
            let known = left
                .iter()
                .filter(|w| done.iter().any(|d| same(w, d)))
                .count();
            known * 2 < left.len()
        })
    }

    /// Notes how a reply begins. A model that has lost the thread copies its last reply and does everything again.
    fn is_restart(&mut self, step: &Step, on: Option<&str>, last: &[String]) -> bool {
        if self.start.len() >= Self::START {
            return false;
        }
        if self.start.is_empty() {
            // Pressing and selecting the same things once more can make sense, and opening what is open does not.
            self.opens = matches!(step, Step::Open { .. } | Step::OpenUrl { .. });
        }
        // References are new after every change, and names are not.
        let step = match on {
            Some(on) => format!("{on} {:?}", step.clone().with_target(AHEAD)),
            None => format!("{step:?}"),
        };
        self.start.push(step);
        self.opens && self.start == last
    }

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
        if self.origin.is_none() {
            self.origin = self.read(|p| p.frontmost()).await?.ok();
        }
        if let Some(app) = &self.origin {
            self.gate.started_in(app);
        }
        match self.read(|p| p.everything_open()).await? {
            Ok(open) => self.gate.found_open(&open),
            Err(e) => {
                tracing::debug!(error = %e, "no list of windows");
                // The one in front is theirs in any case.
                if let Ok(front) = self.glance().await? {
                    self.gate
                        .found_open(&[(front.app.clone(), front.window.clone())]);
                }
            }
        }
        let workplace = self.workplace(words).map(Command::Open);
        self.origin = None;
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
            // The place for the request is plain to see, and an answer that was begun meanwhile was given there.
            if workplace.as_ref() != Some(&early.command) {
                already = Some(describe(&early.command));
            }
        } else if let Some(open) = workplace.filter(|_| !self.has_ahead(words)) {
            self.quick(&open).await?;
        }

        let untouched = already.is_none() && note.is_none();
        if untouched && self.adopt_ahead(words) {
            return self.converse().await;
        }
        self.forget_ahead();
        self.await_prefill().await?;
        match self.glance().await? {
            Ok(screen) => {
                self.show_screen(screen);
                self.show_drawn(false).await?;
            }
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
                let mut front = self.read(|p| p.frontmost()).await?;
                if let (Some(app), Ok(other)) = (app, &front)
                    && app.bundle_id != other.bundle_id
                {
                    if let Err(why) = self.bring_to_front(app).await? {
                        return not_possible(why);
                    }
                    front = self.read(|p| p.frontmost()).await?;
                }
                let front = match front {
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
                    // In front of a document, the words are meant for it and not for the address bar.
                    Ok(s) => {
                        let document = editor(&s).map(|e| e.r);
                        let has_focus = s.elements.iter().find(|e| Some(e.r) == s.focus);
                        let finds = has_focus.is_some_and(policy::finds);
                        document.filter(|_| finds).or(s.focus).or(document)
                    }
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
        if let (Command::Quit(_), Plan::Fixed(Input::Key { app, .. }), Ran::Effect { .. }) =
            (command, &plan, &ran)
        {
            // It may ask whether to save something, and that also looks like a change.
            return Ok(if self.has_quit(app).await? {
                Quick::Ran { confirmed: true }
            } else {
                Quick::NotPossible(
                    "it is still open. It may ask something first, such as whether to save. The person decides that"
                        .into(),
                )
            });
        }
        if let (Command::Key { keys: "cmd+w", .. }, Ran::Effect { before, .. }) = (command, &ran)
            && !before.window.modal
            && let Ok(now) = self.glance().await?
            && now.window.modal
        {
            return not_possible("it asks something first, and the person decides that");
        }
        Ok(match ran {
            Ran::Effect { effect, .. } => Quick::Ran {
                confirmed: matches!(effect, Effect::Confirmed { .. }),
            },
            Ran::HandedOver => Quick::Ran { confirmed: false },
            Ran::Declined => Quick::Closed("You said no, so I left it.".into()),
            Ran::IsOut => Quick::Closed("That went out already.".into()),
            Ran::Refused(reason) => Quick::Closed(reason),
            Ran::Unfit(unfit) => Quick::NotPossible(unfit.reason().into()),
            Ran::Moved => Quick::NotPossible("the window changed".into()),
            Ran::Failed(e) => Quick::NotPossible(e.to_string()),
        })
    }

    /// An app that is open comes to the front. One that is not does not start for this.
    async fn bring_to_front(
        &mut self,
        app: &contract::AppInfo,
    ) -> Result<Result<(), &'static str>, Interrupt> {
        let open = self.read(|p| p.windows()).await?.unwrap_or_default();
        if !open.iter().any(|(a, _)| a.bundle_id == app.bundle_id) {
            return Ok(Err("it has no window on this screen"));
        }
        let open = Plan::Fixed(Input::OpenApp {
            bundle_id: app.bundle_id.clone(),
        });
        let ran = self.carry_out(&open, None).await?;
        if !matches!(ran, Ran::Effect { .. }) || !self.wait_until_open(&app.name).await? {
            return Ok(Err("it did not come to the front"));
        }
        Ok(Ok(()))
    }

    /// Whether all windows of an app have gone, within a moment.
    async fn has_quit(&mut self, app: &contract::AppInfo) -> Result<bool, Interrupt> {
        let started = Instant::now();
        loop {
            let open = self.read(|p| p.windows()).await?;
            if open.is_ok_and(|all| !all.iter().any(|(a, _)| a.bundle_id == app.bundle_id)) {
                return Ok(true);
            }
            if started.elapsed() >= self.config.pace.quiet {
                return Ok(false);
            }
            self.during(sleep(self.config.pace.poll)).await?;
        }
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
                self.show_drawn(false).await?;
                self.survey().await?;
            }
            let mut log = Log::default();
            let deeds = self.task.witness.count_deeds();
            let result = self.turn(&mut log).await;
            self.write_down(&log);
            // Exactly the same reply once more will not help either. Without its last operation, it has to be another one.
            let reply = log.reader.transcript();
            let is_same = reply.is_some() && reply == self.task.last_reply;
            self.task.barred = log.op.take().filter(|_| is_same);
            self.task.last_reply = reply;
            self.task.turns += 1;
            self.task.is_puzzled = !log.moved
                || self.task.barred.is_some()
                || std::mem::take(&mut self.task.is_restarting);
            // Whatever is refused as a restart did begin in the same way.
            if log.start.len() == Log::START && log.ok as usize >= Log::START {
                self.task.began_with = std::mem::take(&mut log.start);
            }
            if let End::Finished(outcome) = result? {
                return Ok(outcome);
            }
            let mut went = if log.strayed || !log.moved {
                Try::Useless
            } else if self.task.witness.count_deeds() > deeds {
                self.task.hops = 0;
                Try::Good
            } else {
                Try::Neutral
            };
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
                    if changed && !log.strayed && went == Try::Useless {
                        // Something came of it after all, only later.
                        went = Try::Neutral;
                    }
                    if let Some(action) = log.no_change.filter(|_| changed) {
                        self.task.loops.worked(&action);
                    }
                    self.show_screen(screen);
                    self.show_drawn(log.acted).await?;
                }
                Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
            }
            if log.acted {
                self.survey().await?;
            }
            if let Some(last) = &self.task.correction {
                // A long way up by now, and the first words are the ones that stand out.
                let last = quote(last, 300);
                self.context.result(format!(
                    "RESULT note that the person said last: {last}. That wins over what they asked before\n"
                ));
            }
            if let Some(outcome) = self.heed_loops(went).await? {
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
        let print = screen.map(fingerprint).unwrap_or_default();
        let mut worn_out = self.task.loops.worn_out(print);
        worn_out.extend(self.task.barred.clone());
        let choices = Choices {
            screen,
            found: &self.task.found,
            worn_out: &worn_out,
        };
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
        if let Some(cut) = self.task.cut_off.as_ref().filter(|_| log.running.is_some()) {
            _ = writeln!(out, " {}", cut.told);
        } else if let Some(running) = &log.running {
            _ = writeln!(
                out,
                " interrupted during: {}. It may or may not have happened",
                quote(running, 120)
            );
        }
        self.context.result(out);
        for screen in &log.passed {
            self.context.screen(screen.clone());
        }
    }

    /// Notice when work goes in circles. The model gets a chance to think first. The person is asked only if that did not
    /// help, and only once.
    async fn heed_loops(&mut self, went: Try) -> Result<Option<Outcome>, Interrupt> {
        let mut screen = self.shown.as_deref().map(fingerprint).unwrap_or_default();
        let active = self.task.active();
        let by_result = self.task.loops.after_try(went, active);
        if self.shown.as_deref().and_then(editor).is_some() && went == Try::Good {
            // It looks the same as text, however much has been written into it.
            screen = screen.wrapping_add(u64::from(self.task.steps));
        }
        let by_screen = self.task.loops.after_turn(screen, active);
        let advice = match (by_result, by_screen) {
            (Advice::Continue, other) => other,
            (Advice::Nudge, other @ (Advice::AskPerson | Advice::OutOfBudget)) => other,
            (result, _) => result,
        };
        match advice {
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
                        _ if matches!(self.task.obstacle, Some(Unfit::Field(_))) => format!(
                            "I could not write this. I found no place to write in {}.",
                            self.place_in_front()
                        ),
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
                let question = self.plea();
                self.question(&question).await?;
                self.task.obstacle = None;
                self.shown = None;
                if let Ok(screen) = self.glance().await? {
                    // They may have clicked where it goes on.
                    self.show_screen(screen);
                    self.show_drawn(true).await?;
                }
                self.task.loops.go_on();
                self.task.is_puzzled = true;
            }
            Advice::OutOfBudget if self.task.rounds >= MAX_ROUNDS => {
                return Ok(Some(Outcome::Stuck {
                    summary: "I could not finish this. I worked on it for a long time and stopped."
                        .into(),
                }));
            }
            // Whoever wants it to end says stop.
            Advice::OutOfBudget => {
                self.task.rounds += 1;
                self.say("This is taking a while. I am still on it.");
                self.task.loops.go_on();
                self.task.waited = self.task.started.elapsed();
            }
        }
        Ok(None)
    }

    /// The window that the person has before them, for a sentence about it.
    fn place_in_front(&self) -> String {
        let Some(s) = self.shown.as_deref() else {
            return "the app in front".into();
        };
        let app = clean(&s.app.name);
        match policy::shorten(&s.window.title, 60) {
            title if title.is_empty() => app,
            title => format!("“{title}” in {app}"),
        }
    }

    /// One question that can be answered, about the thing that is in the way.
    fn plea(&self) -> String {
        let place = self.place_in_front();
        match (&self.task.obstacle, &self.task.dead_end) {
            (Some(Unfit::Field(_)), _) => format!(
                "I cannot find where to write in {place}. Please click where the text should go, then tell me to go on."
            ),
            (Some(Unfit::Closes(_) | Unfit::Leaves(_)), _) | (None, None) => {
                format!("I am not getting any further in {place}. What should I do there next?")
            }
            (None, Some(label)) => format!(
                "I am not getting any further in {place}. This has no effect: {label}. How else can it be done?"
            ),
        }
    }

    /// Wait until two looks in a row agree, within a limit. A page that is still loading gets more time, once.
    async fn settled(&mut self) -> Result<Result<Arc<Snapshot>, ControlError>, Interrupt> {
        let started = Instant::now();
        let mut calm = started;
        let mut last: Option<u64> = None;
        // Something that was on its way before is not waited for again.
        let is_old = self.shown.as_deref().is_some_and(is_loading);
        loop {
            let screen = self.glance().await?;
            let print = screen.as_ref().ok().map(|s| fingerprint(s));
            let loads = !is_old && screen.as_deref().is_ok_and(is_loading);
            if loads && started.elapsed() < self.config.pace.load {
                calm = Instant::now();
            } else if loads
                || (print.is_some() && print == last)
                || calm.elapsed() >= self.config.pace.settle
            {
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
                    Piece::Left(text) => log.left = Some(text).filter(|t| !is_nothing(t)),
                    Piece::On(name) => on = Some(name),
                    Piece::Step(mut step) => {
                        let on: Option<String> = on.take();
                        if log.is_restart(&step, on.as_deref(), &self.task.began_with) {
                            self.task.is_restarting = true;
                            log.push(false, format!("{} not run: your last reply began with the same steps, and they worked. Go on from what SCREEN shows now, and not from the beginning", short(&step)));
                            return Ok(Answer::End(End::Batch));
                        }
                        let ends = matches!(step, Step::Done { .. });
                        if log.announced && !ends {
                            return Ok(Answer::End(End::Batch));
                        }
                        if log.opened && !ends {
                            // Only what is meant for the new window may follow, and its name says so.
                            let name = on.as_deref().unwrap_or_default();
                            let Some(meant) = self.by_name(&step, name, log).await? else {
                                return Ok(Answer::End(End::Batch));
                            };
                            expected = log.now.as_deref().map(|s| s.window.window);
                            step = meant;
                            log.opened = false;
                        } else if let Some(why) =
                            self.is_mistaken(&step, on.as_deref(), log.now.as_deref())
                        {
                            let name = on.as_deref().unwrap_or_default();
                            if let Some(meant) = self.by_name(&step, name, log).await? {
                                expected = log.now.as_deref().map(|s| s.window.window);
                                step = meant;
                            } else {
                                // Worth a thought if the same mistake was pointed out before.
                                log.moved = self.task.mistakes.insert(step_key(&step));
                                let mut hint = self.seen_elsewhere(on.as_deref());
                                if let Some(last) = log.typed.filter(|_| step_is_text(&step)) {
                                    _ = write!(
                                        hint,
                                        ". To write more into {last}, give its whole text at once, with mode replace"
                                    );
                                }
                                log.push(false, format!("{} not run: {why}{hint}", short(&step)));
                                return Ok(Answer::End(End::Batch));
                            }
                        }
                        if let Some(end) = self.step(step, on, log, &mut expected).await? {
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
        mut step: Step,
        on: Option<String>,
        log: &mut Log,
        expected: &mut Option<WindowRef>,
    ) -> Result<Option<End>, Interrupt> {
        match &step {
            Step::Done { evidence, .. } if log.acted && log.leaves_open(evidence) => {
                let left = quote(log.left.as_deref().unwrap_or_default(), 200);
                log.push(false, format!("done not run, because you wrote that this is still left: {left}. Go on with it"));
                return Ok(Some(End::Batch));
            }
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
            Step::Ask { question } if policy::asks_for_leave(question) => {
                log.push(
                    false,
                    "ask not run: what the person told you to do needs nobody's leave, so do it. Leave out what they did not ask for".into(),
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

        let looks = [log.now.as_deref(), self.shown.as_deref()];
        if let Step::Type { r, text, .. } = &mut step
            && text.contains('\n')
        {
            let mut all = looks.iter().flatten().flat_map(|s| &s.elements);
            if all.find(|e| e.r == *r).is_some_and(|e| !e.multiline) {
                // In a field of one line, a line break would confirm half of it.
                *text = text
                    .split('\n')
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
        let target = looks.iter().find_map(|s| target_of(&step, (*s)?));
        let mut what = match &target {
            Some(target) => format!("{} {target}", short(&step)),
            None => short(&step),
        };
        let is_command = |s: &Snapshot| {
            let mut all = s.elements.iter();
            all.any(|e| Some(e.r) == step.target() && e.role == "menuitem")
        };
        let in_menu =
            matches!(step, Step::Menu { .. }) || looks.iter().flatten().any(|s| is_command(s));
        let replaces_unread = matches!(&step, Step::Type { r, mode: TypeMode::Replace, .. }
            if looks.iter().flatten().any(|s| editor(s).is_some_and(|e| e.r == *r && e.value.is_none())));
        let is_wrong_way = in_menu && moves_to_the_wrong_place(&self.task.words.join(". "), &what);
        let clicked = match step {
            Step::Click { r } => log.clicked.replace(r),
            _ => log.clicked.take(),
        };
        if let (Step::Click { r }, Some(last)) = (&step, clicked)
            && let Ok(now) = self.glance().await?
            && let Some(keys) = also_selects(last, *r, &now)
        {
            what.push_str(&format!(" as well, with {keys}"));
            step = Step::Key { keys: keys.into() };
        }
        log.op = op_of(&step);
        if let Step::Key { keys } = &step
            && names_no_key(keys)
        {
            log.push(
                false,
                format!("{what} not run: this is not a key. For text there is type. click selects one thing, and key shift+down after it adds the next one below. Things that are not next to each other are done one at a time"),
            );
            return Ok(Some(End::Batch));
        }
        let times = self.task.again(&step, target.as_deref());
        if times > MOST_IN_A_ROW {
            log.push(false, format!("{what} not run: that was done {MOST_IN_A_ROW} times in a row already. Look at SCREEN for what came of it, and do something else first"));
            return Ok(Some(End::Batch));
        }
        let slip = match clicked {
            Some(last) => {
                let now = self.glance().await?.ok();
                now.and_then(|now| is_only_selected(last, &step, &now))
            }
            None => None,
        };
        let slip = slip.or(is_wrong_way.then(|| {
            "this takes it away, and the person asked to move it. cmd+c, then cmd+opt+v in the right folder moves files".into()
        }));
        if let Some(why) = slip.or(self.leaves_copies(&step))
            && self.task.mistakes.insert(step_key(&step))
        {
            // Said once. Whoever means it does it again.
            log.push(false, format!("{what} not run: {why}"));
            return Ok(Some(End::Batch));
        }
        if let Some(reason) = self.blocked(&step) {
            log.push(false, format!("{what} not run: {reason}"));
            return Ok(Some(End::Batch));
        }
        if let Step::Click { r } = step
            && let Some(name) = self.name_of(r).or(on.clone())
            && self.is_for_the_person(&name)
        {
            return self.sign_in(log).await.map(Some);
        }
        if let Some((r, brief)) = self.to_be_written(&step, log) {
            return self.write_step(r, &brief, on, log, expected).await;
        }
        if replaces_unread && self.task.mistakes.insert(step_key(&step)) {
            // Said once, as above.
            log.push(false, format!("{what} not run: SCREEN cannot tell what this document holds, and replace would take all of it away. Use mode insert, which types at the caret"));
            return Ok(Some(End::Batch));
        }
        let leaves = matches!(
            step,
            Step::Open { .. } | Step::OpenUrl { .. } | Step::Focus { .. }
        );
        if leaves
            && log.acted
            && let Ok(screen) = self.settled().await?
        {
            // What the steps before brought up would be gone before the model has read it.
            log.passed.push(self.describe_screen(&screen));
            self.known.extend(screen.elements.iter().map(|e| e.r));
            self.shown = Some(screen);
        }
        log.running = Some(what.clone());
        let mut ran = self.carry_out(&Plan::Step(step.clone()), *expected).await?;
        if let Ran::Failed(ControlError::StaleRef { r }) = &ran
            && log.acted
        {
            let found = match self.look_again_for(*r).await? {
                Some(new) => Some(step.clone().with_target(new)),
                None => {
                    let name = on.as_deref().unwrap_or_default();
                    self.by_name(&step, name, log).await?
                }
            };
            if let Some(found) = found {
                step = found;
                if let Some(new) = step.target() {
                    what.push_str(&format!(" (now {new})"));
                }
                ran = self.carry_out(&Plan::Step(step.clone()), None).await?;
            }
        }
        log.running = None;
        log.acted = true;
        Ok(match ran {
            Ran::Effect {
                effect,
                was_announced,
                silence,
                out,
                before,
            } => {
                let mut told = self.account_for(&step, &effect, silence, &before).await?;
                if let Some(note) = out.filter(|_| told.moved) {
                    // Mailboxes and orders often show up later, which must not lead to a second one.
                    if told.opened && effect == Effect::Unknown {
                        told.text
                            .push_str(". It may not be out yet, so read what has come up");
                    } else {
                        self.gate.went_out(&before.app, note);
                        told.text.push_str(
                            ". Unless the window shows a problem, it is out, so do not do it again",
                        );
                    }
                }
                let is_line = matches!(step, Step::Type { .. }) && told.ok;
                log.typed = step.target().filter(|_| is_line);
                if let Some(r) = step.target().filter(|_| is_line)
                    && let Some(now) = &log.now
                    && now.elements.iter().any(|e| e.r == r && !e.multiline)
                    && !self
                        .shown
                        .as_deref()
                        .is_some_and(|s| s.elements.iter().any(|e| e.r == r))
                {
                    told.text.push_str(
                        ". If that is all it takes, press return, or nothing comes of it",
                    );
                }
                log.moved |= told.moved;
                if leaves {
                    self.task.hops += 1;
                    log.strayed |= self.task.hops > MOST_HOPS;
                }
                log.push(told.ok, format!("{what} {}", told.text));
                log.no_change = (!told.ok).then(|| step_key(&step));
                if let Step::Open { app } = &step {
                    self.wait_until_open(app).await?;
                }
                if leaves {
                    *expected = None;
                }
                if matches!(step, Step::OpenUrl { .. }) {
                    // What follows is meant for the page and not for the space where it will be.
                    self.settled().await?.ok();
                }
                log.opened = told.opened;
                log.announced = was_announced;
                // What was announced may take a while to show.
                let is_open = was_announced && !matches!(effect, Effect::Confirmed { .. });
                if times == ENOUGH_IN_A_ROW {
                    if let Some(l) = log.lines.last_mut() {
                        l.push_str(&format!(". That was {times} times in a row. Go on with it only if SCREEN shows that it takes more"));
                    }
                    return Ok(Some(End::Batch));
                }
                (!(told.goes_on || told.opened) || is_open).then_some(End::Batch)
            }
            Ran::Unfit(unfit) => Some(self.leave_out(&what, unfit, &step, log)),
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
            Ran::IsOut => {
                log.push(
                    false,
                    format!("{what} not run: exactly this went out already. It is done, so go on with what is left, or change it if it was not right"),
                );
                Some(End::Batch)
            }
            Ran::HandedOver => {
                log.moved = true;
                log.push(
                    true,
                    format!("{what} left to the person, who is done with it"),
                );
                Some(End::Batch)
            }
            Ran::Failed(e) => {
                if let Step::Type { r, text, .. } = &step
                    && let Ok(now) = self.glance().await?
                    && now.elements.iter().any(|e| {
                        e.r == *r && !e.secure && e.value.as_deref() == Some(text.as_str())
                    })
                {
                    log.push(true, format!("{what} holds exactly that already"));
                    return Ok(None);
                }
                if matches!(e, ControlError::Failed { .. }) {
                    let screen = self.shown.as_deref().map(fingerprint);
                    let nothing = Effect::NoVisibleChange;
                    let loops = &mut self.task.loops;
                    loops.acted(&step_key(&step), &nothing, screen.unwrap_or_default());
                }
                let is_stale = matches!(e, ControlError::StaleRef { .. });
                let end = self.failed(&step, &e, log);
                if let Some(l) = log.lines.last_mut().filter(|_| is_stale) {
                    l.push_str(&self.seen_elsewhere(on.as_deref()));
                }
                Some(end)
            }
        })
    }

    /// The text that has to be made up for this step, if so. A story of one sentence in a step is none: the format leaves
    /// a small model no room for more, so it gets to write it without.
    fn to_be_written(&self, step: &Step, log: &Log) -> Option<(Ref, String)> {
        const SHORT: usize = 80;
        let (r, text) = match step {
            Step::Write { r, what } => return Some((*r, what.clone())),
            Step::Type {
                r,
                text,
                mode: TypeMode::Insert,
            } => (*r, text),
            _ => return None,
        };
        let request = self.task.words.join(". ");
        let screens = [log.now.as_deref(), self.shown.as_deref()];
        let mut all = screens.into_iter().flatten().flat_map(|s| &s.elements);
        let has_room = all.any(|e| e.r == r && e.multiline && takes_text(e));
        let is_stub = text.split_whitespace().count() < SHORT
            && !self.task.has_written
            && asks_for_a_text(&request)
            && !was_said(text, &request);
        (is_stub && has_room).then(|| (r, "all of the text that ASKED wants".into()))
    }

    /// Write a longer text into a field or a document while it is being made up.
    async fn write_step(
        &mut self,
        r: Ref,
        brief: &str,
        on: Option<String>,
        log: &mut Log,
        expected: &mut Option<WindowRef>,
    ) -> Result<Option<End>, Interrupt> {
        let step = Step::Write {
            r,
            what: brief.into(),
        };
        let Some(screen) = log.now.clone().or_else(|| self.shown.clone()) else {
            return Ok(Some(End::Batch));
        };
        let what = match target_of(&step, &screen).or(on) {
            Some(target) => format!("write into {r} {target}"),
            None => format!("write into {r}"),
        };
        let target = match self.read(move |p| p.resolve(r)).await? {
            Ok(t) => t,
            Err(e) => return Ok(Some(self.failed(&step, &e, log))),
        };
        // Before a word is made up for a place that cannot take it.
        if let Some(unfit) = self.gate.takes_no_text(&target, &screen) {
            return Ok(Some(self.leave_out(&what, unfit, &step, log)));
        }
        if let Some(end) = self.go_to_the_end(r, &screen, *expected, log).await? {
            return Ok(Some(end));
        }
        log.op = op_of(&step);
        log.running = Some(label_of_writing(r, &screen));
        let written = self.write_text(r, brief, &screen, *expected).await?;
        log.running = None;
        log.acted = true;
        log.typed = Some(r);
        let has_any = !written.text.is_empty();
        self.task.has_written |= has_any;
        log.moved |= has_any;
        let is_whole = written.trouble.is_none() && has_any;
        if has_any {
            let is_drawn = screen
                .elements
                .iter()
                .any(|e| e.r == r && e.role == "editor");
            log.push(
                is_whole,
                format!("{what} {}", write::told(&written, is_drawn)),
            );
        }
        let why = match written.trouble {
            None if has_any => return Ok(None),
            None => "nothing came to mind. Try again and say more about what it should be".into(),
            Some(Trouble::Model(e)) => clean(&e.to_string()),
            Some(Trouble::Step(ran)) => match ran {
                Ran::Unfit(unfit) => {
                    return Ok(Some(self.leave_out(&what, unfit, &step, log)));
                }
                Ran::Declined => {
                    self.task.loops.refused(&step_key(&step));
                    log.push(false, format!("{what} not run: the person said no"));
                    return Ok(Some(self.count_refusal()));
                }
                Ran::Refused(reason) => {
                    self.task.loops.refused(&step_key(&step));
                    log.push(false, format!("{what} refused: {reason}"));
                    return Ok(Some(self.count_refusal()));
                }
                Ran::Failed(e) => return Ok(Some(self.failed(&step, &e, log))),
                Ran::HandedOver => "the person had to do something first. Look at it again".into(),
                Ran::Moved => "another window is in front now".into(),
                Ran::IsOut => "exactly this went out already".into(),
                Ran::Effect { .. } => {
                    let screen = self.shown.as_deref().map(fingerprint).unwrap_or_default();
                    self.task.loops.was_so_already(&step_key(&step), screen);
                    "the text did not arrive there. Click where it should go and look".into()
                }
            },
        };
        log.push(false, format!("{what} stopped: {why}"));
        Ok(Some(End::Batch))
    }

    /// A document that was just opened has its caret in front of the first word, and "continue this" means behind the last.
    /// Not if the planner has moved the caret already.
    async fn go_to_the_end(
        &mut self,
        r: Ref,
        screen: &Snapshot,
        expected: Option<WindowRef>,
        log: &mut Log,
    ) -> Result<Option<End>, Interrupt> {
        let field = screen.elements.iter().find(|e| e.r == r);
        let Some(field) = field.filter(|_| asks_to_go_on(&self.task.words.join(". "))) else {
            return Ok(None);
        };
        let has_caret = field.states.focused || screen.focus == Some(r);
        let is_drawn = field.role == "editor";
        if self.task.has_written || log.acted || !(is_drawn || has_caret) {
            return Ok(None);
        }
        if !has_caret {
            let click = Plan::Step(Step::Click { r });
            if let Ran::Failed(e) = self.carry_out(&click, expected).await? {
                return Ok(Some(self.failed(&Step::Click { r }, &e, log)));
            }
        }
        let end = Step::Key {
            keys: "cmd+down".into(),
        };
        self.carry_out(&Plan::Step(end), expected).await?;
        Ok(None)
    }

    /// A step that has no place in the request did not run. Says why, and what is the right place.
    fn leave_out(&mut self, what: &str, unfit: Unfit, step: &Step, log: &mut Log) -> End {
        let screen = log.now.as_deref().or(self.shown.as_deref());
        let place = match (&unfit, screen) {
            (Unfit::Closes(_), _) | (_, None) => String::new(),
            (_, Some(s)) => where_to_write(s),
        };
        log.strayed = true;
        log.push(false, format!("{what} not run: {}{place}", unfit.reason()));
        let print = self.shown.as_deref().map(fingerprint).unwrap_or_default();
        self.task.loops.was_so_already(&step_key(step), print);
        if let (Unfit::Field(_), Some(r)) = (&unfit, step.target()) {
            // No other text will fit there either.
            let field = format!("type {r}");
            self.task.loops.was_so_already(&field, print);
        }
        self.task.obstacle = Some(unfit);
        End::Batch
    }

    /// Where something of this name was seen before, for a model that has lost its way.
    fn seen_elsewhere(&self, name: Option<&str>) -> String {
        let place = name.and_then(|n| self.task.witness.last_seen_in(n));
        place.map_or(String::new(), |p| {
            let name = quote(name.unwrap_or_default(), 50);
            format!(". {name} was seen in the window {} before", quote(p, 60))
        })
    }

    /// Finder moves what was copied only with one shortcut. The usual one leaves everything where it was as well.
    fn leaves_copies(&self, step: &Step) -> Option<String> {
        const FINDER: &str = "com.apple.finder";
        let is_paste = matches!(step, Step::Key { keys } if keys.eq_ignore_ascii_case("cmd+v"));
        let is_list = |s: &Snapshot| s.app.bundle_id == FINDER && !is_renaming(s);
        let is_file = self.shown.as_deref().is_some_and(is_list);
        (is_paste && is_file && asks_to_move(&self.task.words.join(". "))).then(|| {
            "cmd+v would leave the old one behind, and the person asked to move it. Press cmd+opt+v"
                .into()
        })
    }

    /// The step before drew the page again, so every number on it is new. Whoever planned both meant the control that is
    /// there now. `None` if it is not plain which one that is.
    async fn look_again_for(&mut self, r: Ref) -> Result<Option<Ref>, Interrupt> {
        let Some(before) = self.shown.clone() else {
            return Ok(None);
        };
        let Ok(now) = self.settled().await? else {
            return Ok(None);
        };
        let is_same_window = now.window.window == before.window.window;
        let found = drawn_again(r, &before, &now).filter(|_| is_same_window);
        self.known.extend(found);
        Ok(found)
    }

    /// The model plans ahead and names what a step before will bring up, or it knows the name and got the number wrong.
    /// Only a name that fits one thing exactly will do. Text may also go to a field that has just got the keyboard.
    async fn by_name(
        &mut self,
        step: &Step,
        on: &str,
        log: &mut Log,
    ) -> Result<Option<Step>, Interrupt> {
        if step.target().is_none() {
            return Ok(None);
        }
        let is_text = step_is_text(step);
        let screen = if log.acted {
            self.settled().await?.ok()
        } else {
            self.shown.clone()
        };
        let Some(screen) = screen else {
            return Ok(None);
        };
        let own = screen.elements.iter().find(|e| Some(e.r) == step.target());
        if own.is_some_and(|e| is_meant(on, &screen, e)) {
            log.now = Some(screen);
            return Ok(Some(step.clone()));
        }
        let replaces = matches!(step, Step::Type { mode, .. } if *mode == TypeMode::Replace);
        let new_focus = || {
            let r = screen.focus.filter(|_| is_text)?;
            let was = self
                .shown
                .as_deref()
                .filter(|s| s.window.window == screen.window.window);
            let is_new = was.is_none_or(|s| s.focus != Some(r));
            let e = screen.elements.iter().find(|e| e.r == r)?;
            // Whoever replaces what stands in a field should know which field it is.
            let has_seen = |s: &Snapshot| s.elements.iter().any(|e| e.r == r);
            let is_known = !replaces
                || self.shown.as_deref().is_some_and(has_seen)
                || e.name.trim().is_empty()
                || e.value.as_deref().unwrap_or_default().is_empty();
            let is_free = takes_text(e) && !e.secure && is_known;
            (is_free && (is_new || step.target() == Some(AHEAD))).then_some(r)
        };
        let named = named_exactly(on, is_text, &screen);
        // Only the first field of a form that nobody has seen can be filled blindly. The next one is anybody's guess.
        let has_seen = |s: &Snapshot| s.window.window == screen.window.window;
        let is_same = |r: &Ref| {
            let mut all = screen.elements.iter();
            log.typed == Some(*r) && all.any(|e| e.r == *r && !e.multiline)
        };
        let is_form = screen.elements.iter().filter(|e| takes_text(e)).count() > 1;
        let is_seen = self.shown.as_deref().is_some_and(has_seen);
        let may_guess = is_seen || !is_form || !log.has_guessed;
        let mut found = named.or_else(|| new_focus().filter(|r| may_guess && !is_same(r)));
        if found.is_none() && is_text && step.target() == Some(AHEAD) {
            // Nothing has the keyboard, and this page has one place for text.
            found = editor(&screen).map(|e| e.r);
        }
        log.has_guessed |= named.is_none() && found.is_some();
        if found.is_none() && !is_text {
            found = self.seen_as(on);
        }
        let was_seen = step.target().is_some_and(|r| self.known.contains(&r));
        if found.is_none() && (log.acted || was_seen) && !is_text {
            found = self.out_of_view(on, &screen).await?;
        }
        self.known.extend(found);
        log.now = Some(screen);
        Ok(found.map(|r| step.clone().with_target(r)))
    }

    /// The one thing that a look has found under such a name. Its picture is all there is to go by.
    fn seen_as(&self, on: &str) -> Option<Ref> {
        let wanted = telling(on);
        let fits = |name: &str| {
            let there = telling(name);
            !wanted.is_empty() && wanted.iter().all(|w| there.contains(w))
        };
        let mut found = self.task.seen.iter().filter(|(_, name)| fits(name));
        let first = found.next()?.0;
        found.next().is_none().then_some(first)
    }

    /// The one thing of this name in a part of the window that is scrolled out of sight.
    async fn out_of_view(
        &mut self,
        name: &str,
        screen: &Snapshot,
    ) -> Result<Option<Ref>, Interrupt> {
        if letters(name).is_empty() || !self.gate.may_read(&screen.app) {
            return Ok(None);
        }
        let wanted = name.to_string();
        let Ok(mut found) = self.read(move |p| p.find(&wanted)).await? else {
            return Ok(None);
        };
        policy::shield(&mut found);
        self.gate.observe(&screen.app, &found);
        let is_it = |e: &&Element| {
            let own = if e.name.is_empty() {
                e.value.as_deref().unwrap_or_default()
            } else {
                &e.name
            };
            !e.secure && !e.states.disabled && letters(own) == letters(name)
        };
        let fits: Vec<(Ref, bool)> = found
            .iter()
            .filter(is_it)
            .map(|e| (e.r, takes_text(e)))
            .collect();
        let [one] = fits.as_slice() else {
            return Ok(None);
        };
        self.remember([*one]);
        Ok(Some(one.0))
    }

    /// A reference that the model was never shown, or one that belongs to something else than it says.
    fn is_mistaken(&self, step: &Step, on: Option<&str>, now: Option<&Snapshot>) -> Option<String> {
        let r = step.target()?;
        if r == AHEAD {
            let there = now.or(self.shown.as_deref());
            let is_menu = |s: &Snapshot| s.elements.iter().any(|e| e.role == "menuitem");
            let there = there
                .filter(|s| step_is_text(step) || is_menu(s))
                .map(on_offer);
            return Some(format!(
                "there is no single {} now. {}",
                quote(on.unwrap_or_default(), 50),
                there.filter(|t| !t.is_empty()).unwrap_or(
                    "right_click, the menu bar or a key may offer it, or a ref below".into()
                )
            ));
        }
        if !self.known.contains(&r) {
            let named =
                on.map(|on| format!("There is no {} on SCREEN with that ref. ", quote(on, 50)));
            return Some(format!(
                "you have not seen {r}. {}Use only refs that SCREEN shows, or right_click, a menu or a key",
                named.unwrap_or_default()
            ));
        }
        let (on, screen) = (on?, self.shown.as_deref()?);
        let is_there = |s: &Snapshot| s.elements.iter().any(|e| e.r == r);
        let was_found = self.task.found.iter().any(|(f, _)| *f == r);
        if !is_there(screen) && !now.is_some_and(is_there) && !was_found {
            // It may still exist in a window behind this one, where nobody would see what a click on it does.
            return Some(format!(
                "{r} is not in the window in front. Use the refs below, or open the window it is in first"
            ));
        }
        if on.parse::<Ref>().is_ok() {
            return Some("on has to be the name of the thing, as SCREEN shows it".into());
        }
        let e = screen.elements.iter().find(|e| e.r == r)?;
        if is_meant(on, screen, e) {
            return None;
        }
        let is = target_of(step, screen).unwrap_or_default();
        let mut why = format!("{r} is {is}, and you meant {}", quote(on, 50));
        let right: Vec<String> = called(on, screen).iter().map(Ref::to_string).collect();
        let there = if step_is_text(step) || screen.elements.iter().any(|e| e.role == "menuitem") {
            on_offer(screen)
        } else {
            String::new()
        };
        why.push_str(&match right.as_slice() {
            [] if !there.is_empty() => format!(". {there}"),
            [] => format!(
                ". Nothing on screen is called that. right_click {r}, the menu bar or a key may offer it"
            ),
            some => format!(", which is {}", some.join(" or ")),
        });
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
        let told = tell(
            step,
            effect,
            silence,
            before,
            now.as_deref(),
            self.task.picked,
        );
        if let Step::Click { r } = step {
            self.task.picked = Some(*r);
        }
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

    /// Wait for words to appear, for as long as something is still going on in the window.
    async fn wait_for(&mut self, text: &str) -> Result<bool, Interrupt> {
        let wanted = clean(text).to_lowercase();
        let has = |s: &str| clean(s).to_lowercase().contains(&wanted);
        let shows = |s: &Snapshot| {
            let says =
                |e: &Element| has(&e.name) || (!e.secure && e.value.as_deref().is_some_and(has));
            has(&s.window.title) || s.elements.iter().any(says)
        };
        let (limit, quiet) = (self.config.pace.wait_for, self.config.pace.quiet);
        let started = Instant::now();
        let mut last = None;
        let mut calm = started;
        loop {
            let screen = self.glance().await?;
            if screen.as_deref().is_ok_and(shows) {
                return Ok(true);
            }
            let print = screen.as_deref().ok().map(fingerprint);
            if print != last || screen.as_deref().is_ok_and(is_loading) {
                (last, calm) = (print, Instant::now());
            }
            if started.elapsed() >= limit || calm.elapsed() >= quiet {
                return Ok(false);
            }
            self.during(sleep(self.config.pace.poll)).await?;
        }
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
        let (wanted, digits, apart) = (query.to_string(), spoken_digits(query), apart(query));
        let found = self
            .read(move |p| {
                let found = p.find(&wanted)?;
                // A code that was spelled out is written in digits.
                let found = match digits.filter(|_| found.is_empty()) {
                    Some(digits) => p.find(&digits)?,
                    None => found,
                };
                if !found.is_empty() || apart.len() < 2 {
                    return Ok((found, true));
                }
                // Few people remember how something is called word for word.
                let mut some: Vec<(usize, Element)> = Vec::new();
                for word in &apart {
                    for e in p.find(word)? {
                        match some.iter_mut().find(|(_, known)| known.r == e.r) {
                            Some((times, _)) => *times += 1,
                            None => some.push((1, e)),
                        }
                    }
                }
                let most = some.iter().map(|(times, _)| *times).max();
                some.retain(|(times, _)| Some(*times) == most);
                // One common word on many lines says nothing.
                if some.len() > MAX_FOUND {
                    some.clear();
                }
                Ok((some.into_iter().map(|(_, e)| e).collect(), false))
            })
            .await?;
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
            Ok((mut found, is_exact)) => {
                policy::shield(&mut found);
                // A field without a name is known to be secret only from the text beside it.
                for e in found.iter_mut().filter(|e| !e.secure) {
                    if readable.elements.iter().any(|k| k.r == e.r && k.secure) {
                        e.secure = true;
                        e.value = None;
                    }
                }
                self.gate.observe(&readable.app, &found);
                if found.is_empty() && is_unreadable(&readable) {
                    return self.look(query, log).await;
                }
                self.remember(found.iter().take(MAX_FOUND).map(|e| (e.r, takes_text(e))));
                log.moved = !found.is_empty() && !is_repeated;
                let mut text = format!("find {shown}: {} found", found.len());
                if !is_exact && !found.is_empty() {
                    text = format!("find {shown}: nothing has all of it, and this has some");
                }
                if is_repeated && !found.is_empty() {
                    text.push_str(", the same as before. Use one of them, or scroll");
                }
                let similar = if found.is_empty() {
                    told_as_text(query, &readable)
                } else {
                    Vec::new()
                };
                if !similar.is_empty() {
                    log.moved = !is_repeated;
                    text = format!(
                        "find {shown}: nothing is called just that. Scrolling will not help, because all of the window was searched. The window has\n  {}",
                        similar.join("\n  ")
                    );
                } else if found.is_empty() {
                    text.push_str(
                        ". The whole window was searched, also what is out of view, so scrolling will not help. It may be on another page, in another folder or app, or under another name",
                    );
                }
                if found.is_empty() {
                    text.push_str(&self.seen_elsewhere(Some(query)));
                }
                let ways = if found.is_empty() {
                    ways_on(query, &readable)
                } else {
                    Vec::new()
                };
                if !ways.is_empty() {
                    _ = write!(
                        text,
                        "\nWays to other pages from here:\n  {}",
                        ways.join("\n  ")
                    );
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
        let is_drawn = is_unreadable(&before) || editor(&before).is_some();
        let as_text = if is_drawn {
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
        let task = self.task.words.join(". ");
        let answer = self
            .side_question(|| locate(&*planner, &frame, what, &task))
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
        self.task.seen.clear();
        let mut text = format!("look {shown}: ");
        let mut is_there = false;
        match picture.place {
            None => text.push_str("not visible"),
            Some(point) => match self.adopt(&frame, point, clean(what)).await? {
                Ok(t) => {
                    is_there = true;
                    _ = write!(text, "it is {} {}", t.r, quote(what, 60));
                }
                Err(e) => return Ok(self.failed(&step, &e, log)),
            },
        }
        text.push_str(&self.describe_picture(&frame, picture).await?);
        if !is_drawn {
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
        let called = name.clone();
        let found = self
            .read(move |p| p.adopt_point(&frame, point, &name))
            .await?;
        if let Ok(t) = &found {
            let is_field = matches!(t.role.as_str(), "field" | "combobox");
            self.task.seen.push((t.r, called));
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
        if let Some((seen, is_read_back)) = self.see_for_itself().await? {
            let shows = clean(&seen.shows);
            if seen.done && is_read_back {
                log.push(
                    true,
                    "done accepted. The text can be read in the document".into(),
                );
                return Ok(End::Finished(Outcome::Done {
                    summary,
                    verified: true,
                }));
            }
            if seen.done {
                log.push(
                    true,
                    format!("done accepted. The picture shows {}", quote(&shows, 200)),
                );
                return Ok(End::Finished(Outcome::Done {
                    summary: format!(
                        "{summary} I could only check that by looking at the picture."
                    ),
                    verified: false,
                }));
            }
            self.task.refused_done += 1;
            log.moved = true;
            log.push(
                false,
                format!("done refused. The picture shows {}", quote(&shows, 200)),
            );
            if self.task.refused_done <= MAX_REFUSED_DONE {
                return Ok(End::Batch);
            }
            return Ok(End::Finished(Outcome::Done {
                summary: format!("I finished, but the picture shows {shows}"),
                verified: false,
            }));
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
        // Whoever did something about it since the last time is getting on. Saying the same again is not.
        let did_more = self.task.steps > self.task.steps_at_claim;
        self.task.steps_at_claim = self.task.steps;
        self.task.refused_done = if did_more {
            1
        } else {
            self.task.refused_done + 1
        };
        self.task.claims += 1;
        let missing = missing.join("; ");
        self.note(Event::Refused, &format!("done without proof of: {missing}"));
        log.push(
            false,
            format!("done refused. Not proven: {}", quote(&missing, 300)),
        );
        if self.task.refused_done < MAX_REFUSED_DONE && self.task.claims < MAX_CLAIMS {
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

    /// What was done last can only be seen, as in a drawing. A look at the picture tells whether it is finished, and what
    /// is missing if not. `None` if there is no picture, or if the window can be read.
    ///
    /// Also tells whether the end of what was typed can be read in the picture, which is more than an impression.
    async fn see_for_itself(&mut self) -> Result<Option<(Seen, bool)>, Interrupt> {
        let screen = self.glance().await?;
        let has_typed = !self.task.drawn_text.is_empty();
        let is_seen_only = |s: &Snapshot| match editor(s) {
            Some(_) => has_typed || self.task.witness.is_blind(),
            None => is_unreadable(s) && self.task.witness.is_blind(),
        };
        let Some(screen) = screen.ok().filter(|s| is_seen_only(s)) else {
            return Ok(None);
        };
        let window = screen.window.window;
        let mut is_read_back = false;
        if let Some(place) = Self::drawn_part(&screen).filter(|_| has_typed) {
            let limit = self.config.pace.sight;
            let sight = self.sight(place, false, limit).await?;
            is_read_back = sight.is_some_and(|s| shows_the_end(&s.lines, &self.task.drawn_text));
        }
        let Ok(frame) = self.read(move |p| p.capture(window)).await? else {
            return Ok(None);
        };
        let planner = self.world.planner.clone();
        let words = self.task.words.join(". ");
        let typed = has_typed.then(|| crate::scribe::summary(&self.task.drawn_text));
        let seen = self
            .side_question(|| shows_it(&*planner, &frame, &words, typed.as_deref()))
            .await?;
        self.task.loops.looked();
        Ok(seen.ok().map(|seen| (seen, is_read_back)))
    }

    async fn prove(&mut self, evidence: &str, screen: &Arc<Snapshot>) -> Result<Proof, Interrupt> {
        let planner = self.world.planner.clone();
        // Lent to the question, because the session goes on listening meanwhile.
        let (words, witness) = (
            self.task.words.clone(),
            std::mem::take(&mut self.task.witness),
        );
        let claim = Claim {
            words: &words,
            screen,
            witness: &witness,
        };
        let answer = self
            .side_question(|| quotes(&*planner, &claim, evidence))
            .await;
        let proof = answer.map(|answer| match answer {
            Ok(checks) => judge(&checks, &claim),
            Err(e) => Proof::Missing(vec![format!("a check of the result ({e})")]),
        });
        self.task.witness = witness;
        proof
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

/// What an open menu or a form offers, for a model that looks for something else in it.
fn on_offer(s: &Snapshot) -> String {
    let items = s.elements.iter().filter(|e| e.role == "menuitem");
    let names: Vec<String> = items.take(20).map(|e| quote(&e.name, 40)).collect();
    if !names.is_empty() {
        return format!(
            "The menu has only {}. For anything else, press escape and take another way",
            names.join(", ")
        );
    }
    let shown = prune(s.elements.iter());
    let fields = shown
        .iter()
        .filter(|x| takes_text(x.element) && !x.element.secure);
    let names: Vec<String> = fields
        .take(12)
        .map(|x| {
            format!(
                "{} {}",
                x.element.r,
                quote(x.label.unwrap_or(&x.element.name), 40)
            )
        })
        .collect();
    if names.len() < 2 {
        return String::new();
    }
    format!(
        "Say which one is meant. The fields here are {}",
        names.join(", ")
    )
}

/// The right place for text in this window, for a model that has just tried a wrong one.
fn where_to_write(s: &Snapshot) -> String {
    const MOST: usize = 3;
    if let Some(e) = editor(s) {
        return format!(
            ". The document is {} {}. type and write go there",
            e.r,
            quote(&e.name, 40)
        );
    }
    let is_place = |e: &&Element| e.multiline && takes_text(e) && !e.secure && !e.states.disabled;
    let places: Vec<String> = prune(s.elements.iter())
        .iter()
        .map(|x| x.element)
        .filter(is_place)
        .take(MOST)
        .map(|e| format!("{} {}", e.r, quote(&e.name, 40)))
        .collect();
    if places.is_empty() {
        return ". SCREEN shows no place for a text in this window. Look for one, click it, and type into \"focused\". If there is none, say so with status blocked".into();
    }
    format!(". Longer text goes into {}", places.join(" or "))
}

/// Whether the model says that nothing is left to do.
fn is_nothing(left: &str) -> bool {
    const NOTHING: &[&str] = &["", "nothing", "none", "nichts", "nada", "rien", "niente"];
    /// Making sure of it is what `done` does.
    const LAST: &[&str] = &["verify", "confirm", "check", "review"];
    const OVER: &[&str] = &["done", "complete", "completed", "finished"];
    let normal = normalise(left);
    let first = normal.split(' ').next().unwrap_or_default();
    NOTHING.contains(&first)
        || LAST.contains(&first)
        || normal.split(' ').any(|w| OVER.contains(&w))
        || ["no further", "no more"]
            .iter()
            .any(|n| normal.starts_with(n))
}

/// Whether a command takes something away that somebody only wanted in another place.
fn moves_to_the_wrong_place(asked: &str, command: &str) -> bool {
    asks_to_move(asked) && policy::takes_away(command) && !policy::asks_to_remove(asked)
}

fn step_is_text(step: &Step) -> bool {
    matches!(step, Step::Type { .. } | Step::Write { .. })
}

/// The name of an operation, as the model writes it.
fn op_of(step: &Step) -> Option<String> {
    let step = serde_json::to_value(step).ok()?;
    step["op"].as_str().map(str::to_string)
}

/// The mouse, or modifiers without a key. Models ask for them to select several things.
fn names_no_key(keys: &str) -> bool {
    let last = keys.rsplit('+').next().unwrap_or_default();
    let is_text = keys.chars().count() > 1 && keys.chars().all(|c| c.is_ascii_digit());
    is_text
        || matches!(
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
        Step::Write { r, .. } => format!("write into {r}"),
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
