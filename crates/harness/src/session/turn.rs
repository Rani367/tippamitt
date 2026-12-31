//! The model loop: one request, steps that run as they arrive, one result, and again.

use super::{
    Outcome, Session,
    act::{HAS_TO_WAIT, Plan, Ran, label_of_writing, step_key},
    asked,
    drawn::shows_the_end,
    input::Interrupt,
    is_mark,
    model::{Generation, now},
    replay::{NOTES_FOR_A_TEXT, hint},
    write::{self, Trouble},
};
use crate::codec::{CodecError, Piece, TurnReader};
use crate::days::{on_another_day, today};
use crate::diff::{Change, between};
use crate::effects::{
    Silence, Told, all_named, also_selects, called, drawn_again, goes_back, is_meant,
    is_only_selected, likely, named_exactly, needs_a_look, picked, target_of, tell, told_as_text,
    way_out, ways_on,
};
use crate::effects::{only_shows, row_around, search_field};
use crate::ending::{is_a_report, to_them};
use crate::fastpath::{Command, gives_up, spoken_address, spoken_url};
use crate::forms::{in_its_form, in_the_right_year, is_same, moment, order};
use crate::grammar::{
    AHEAD, Choices, NOT_FIRST_FOR_A_MARK, NOT_FOR_A_MARK, NOT_IN_A_LESSON, Thought, shape,
    takes_text,
};
use crate::journal::Event;
use crate::look::{Picture, Seen, locate, shows_it};
use crate::loops::{Advice, Try};
use crate::made::Field;
use crate::memory::standing;
use crate::myself::{instead, set_right};
use crate::route::Route;
use crate::routine::{awaited, is_wait};
use crate::snapshot::{
    editor, fingerprint, header, is_entry, is_loading, is_renaming, is_sheet, is_undecided,
    is_unreadable, line, prune, quote, render,
};
use crate::talk::{asks_who_he_is, claims_a_deed, is_talk};
use crate::verify::{
    Claim, Proof, fewer_than_claimed, is_english, is_read_from, judge, quotes, read_again,
};
use crate::witness::{in_sidebar, letters};
use crate::words::{
    apart, asks_for_a_part, asks_for_a_text, asks_to_check, asks_to_go_on, asks_to_know,
    asks_to_mark, asks_to_move, asks_to_see, asks_to_set, in_full, is_about_each, is_to_stay,
    is_unasked_mark, joins_words, same, says_it_failed, spoken_digits, telling, wanted_mark,
    was_said, without_label, without_place,
};
use contract::{
    ControlError, DoneStatus, Effect, Element, Frame, Input, ModelError, Perceive, PermissionKind,
    Point, Ref, Request, Snapshot, Step, Target, Then, TypeMode, WindowRef, say,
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
/// The same reply so many times in one task is no accident, whatever came in between.
const ROUNDS_WITHOUT_END: u32 = 3;
/// How often the person is asked how to go on. After that the task ends with what is known.
const MAX_CALLS_FOR_HELP: u32 = 1;
/// How often a task goes on by itself after its budget of turns and time is spent.
const MAX_ROUNDS: u32 = 4;
/// Requests of this many words mostly have several parts, which are worth a plan.
const WORDS_WORTH_A_PLAN: usize = 12;
/// How many files and folders are opened one after the other only to look into them, before a word about it and at all.
/// The way into a folder takes three or four.
const MANY_PEEKS: u32 = 5;
const MOST_PEEKS: u32 = 8;
/// Places from searches and looks that can still be pointed at.
const MAX_REMEMBERED: usize = 40;
/// Whoever goes from app to app so often without doing anything there has lost the thread.
const MOST_HOPS: u32 = 3;
const FINDER: &str = "com.apple.finder";

/// Told about a step that was held up by a protected field or a locked screen.
const CLEARED: &str = "something protected was in the way, and the person has dealt with it. Do it now if it is still needed";

/// What one turn did. Written into the conversation even if the turn was cut short.
#[derive(Default)]
pub(super) struct Log {
    reader: TurnReader,
    lines: Vec<String>,
    ok: u32,
    /// Something is different now, or the model has learnt something.
    pub moved: bool,
    /// Something may have changed on screen.
    pub acted: bool,
    /// A step had no place in the request, or led on to yet another app.
    strayed: bool,
    /// It was not believed that the task is finished, which is worth a thought.
    doubted: bool,
    /// Where the last step typed something.
    typed: Option<Ref>,
    /// The text of that step.
    typed_text: String,
    /// Where text was typed last, whatever was pressed since then.
    begun: Option<Ref>,
    /// Text went to the field that had the keyboard, whichever that was.
    has_guessed: bool,
    /// The last step, if it was a click.
    clicked: Option<Ref>,
    /// The last step, if it was a click that brought up what an entry of a list says, such as a note.
    unread: Option<String>,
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
    pub now: Option<Arc<Snapshot>>,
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

    pub fn push(&mut self, ok: bool, text: String) {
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

pub(super) enum End {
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
        let rest = match self.try_shelf(words).await? {
            Ok(outcome) => return Ok(outcome),
            Err(rest) => rest,
        };
        let words = rest.as_str();
        if let Some(summary) = self.about_himself(words) {
            // Nothing to do again, and nothing to look at.
            self.task.record.is_errand = true;
            return Ok(Outcome::Done {
                summary,
                verified: true,
            });
        }
        if self.origin.is_none() {
            self.origin = self.read(|p| p.frontmost()).await?.ok();
        }
        if let Some(app) = &self.origin {
            self.gate.started_in(app);
        }
        self.mark_what_is_open().await?;
        let workplace = self.workplace(words).map(Command::Open);
        self.origin = None;
        let ran_early = self.partial.ran.take().filter(super::Early::is_fresh);
        let mut already = None;
        let mut note = None;
        if self.routed(words, |route| matches!(route, Route::Download)) {
            match self.watch_downloads("", Then::Tell).await? {
                Ok(waiting) => return Ok(waiting),
                Err(why) => note = Some(format!("RESULT watch not run: {why}\n")),
            }
        }
        if let Some(m) = self.quick_command(words) {
            let quick = match ran_early.filter(|e| e.command == m.command) {
                Some(early) => Quick::Ran {
                    confirmed: early.confirmed,
                },
                None => self.fast(&m.command).await?,
            };
            match quick {
                Quick::Ran { confirmed } if m.rest.is_none() => {
                    return Ok(Outcome::Done {
                        summary: told(&m.command),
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
        self.put_task(words);
        hint(&mut self.context, &self.world.shelf.routines(), words);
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

    /// Everything that is open now belongs to the person, and Tip closes none of it unasked.
    pub(super) async fn mark_what_is_open(&mut self) -> Result<(), Interrupt> {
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
        Ok(())
    }

    /// Tell the model what the person wants.
    pub(super) fn put_task(&mut self, words: &str) {
        self.context.sync(&self.world.shelf.memory(), words);
        let asked = asked(
            words,
            self.task.lesson.is_on,
            self.shown.as_deref(),
            self.task.language.as_deref(),
        );
        self.context.task(words, &now(words), asked);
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
            Command::Key { keys, label, .. } => {
                // In a browser cmd+w closes only the tab.
                let front = match *label {
                    crate::fastpath::CLOSE_WINDOW => self.read(|p| p.frontmost()).await?.ok(),
                    _ => None,
                };
                let is_web = front.is_some_and(|app| policy::is_browser(&app.bundle_id));
                let keys = if is_web { "cmd+shift+w" } else { keys };
                Plan::Step(Step::Key { keys: keys.into() })
            }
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
        let mut ran = self.carry_out(&plan, None).await?;
        if let (Command::Menu { keys, .. }, Ran::Failed(ControlError::NotFound { .. })) =
            (command, &ran)
        {
            let keys = Step::Key {
                keys: (*keys).into(),
            };
            ran = self.carry_out(&Plan::Step(keys), None).await?;
        }
        if let (Command::Open(app), Ran::Effect { .. }) = (command, &ran) {
            // It may have been called by a name that it does not show.
            self.wait_until_open(&app.bundle_id).await?;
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
            Ran::NotYet => Quick::NotPossible(CLEARED.into()),
            // Only a lesson leaves steps to the person, and no quick command begins one.
            Ran::Taught { seen, .. } => Quick::Ran { confirmed: seen },
            Ran::Strayed => Quick::NotPossible("the person did something else".into()),
            Ran::Declined => Quick::Closed(say!("You said no, so I left it.")),
            Ran::IsOut => Quick::Closed(say!("That went out already.")),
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
        if !matches!(ran, Ran::Effect { .. }) || !self.wait_until_open(&app.bundle_id).await? {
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
    pub(super) async fn survey(&mut self) -> Result<(), Interrupt> {
        match self.read(|p| p.windows()).await? {
            Ok(open) => self.tell_windows(open),
            Err(e) => tracing::debug!(error = %e, "no list of windows"),
        }
        Ok(())
    }

    /// As brief as possible, given what the model has seen already.
    pub(super) fn describe_screen(&self, screen: &Snapshot) -> String {
        let is_new = self
            .shown
            .as_deref()
            .is_none_or(|old| !asks_for_a_password(old));
        let gate = if is_new && asks_for_a_password(screen) {
            "SIGN IN this page asks for a password, and what they want may be behind that. Click the protected field for it, the person signs in, and then go on\n"
        } else {
            ""
        };
        self.describe_window(screen) + gate
    }

    fn describe_window(&self, screen: &Snapshot) -> String {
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
            self.click_what_came().await?;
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
            // After every change the same things have other numbers.
            let times = reply.as_deref().map(without_refs).map_or(0, |reply| {
                let times = self.task.replies.entry(reply).or_default();
                *times += 1;
                *times
            });
            let goes_round = times >= ROUNDS_WITHOUT_END;
            self.task.last_reply = reply;
            self.task.turns += 1;
            self.task.is_puzzled = !log.moved
                || log.doubted
                || goes_round
                || self.task.barred.is_some()
                || std::mem::take(&mut self.task.is_restarting);
            // Whatever is refused as a restart did begin in the same way.
            if log.start.len() == Log::START && log.ok as usize >= Log::START {
                self.task.began_with = std::mem::take(&mut log.start);
            }
            if let End::Finished(outcome) = result? {
                return Ok(outcome);
            }
            let mut is_still = false;
            if goes_round {
                self.context.result(format!("RESULT note: you have sent this very reply {times} times, only with other refs, and it leads back to the same place. If each time was for another thing that they asked for, go on with what is left. Otherwise take only the next single step, and look at SCREEN before the one after it\n"));
            }
            let mut went = if log.strayed || !log.moved || goes_round {
                Try::Useless
            } else if self.task.witness.count_deeds() > deeds {
                (self.task.hops, self.task.peeks) = (0, 0);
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
                    self.tell_what_slipped();
                    self.tell_what_went(&screen);
                    self.show_screen(screen);
                    is_still = self.show_drawn(log.acted).await?;
                }
                Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
            }
            if is_still && went != Try::Useless {
                // Once may be the caret, which nobody sees move. Twice is no progress.
                self.task.still += 1;
                went = if self.task.still > 1 {
                    Try::Useless
                } else {
                    Try::Neutral
                };
                self.task.is_puzzled |= went == Try::Useless;
            } else if !is_still {
                self.task.still = 0;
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

    /// The place in which Tip has made the same before, if this one here is where it belongs.
    fn is_second(&self, r: Ref, text: &str, before: &Snapshot) -> Option<String> {
        let field = Field::of(before, r)?;
        self.task
            .witness
            .made
            .stands_elsewhere(&before.app.name, &field, text)
    }

    /// Whoever comes back to a place from which something was carried away hears where it is now, or they would look for it
    /// here in vain.
    fn tell_what_went(&mut self, screen: &Snapshot) {
        const MOST: usize = 6;
        let is_back = self
            .shown
            .as_deref()
            .is_some_and(|old| old.window.title != screen.window.title);
        let gone = self.task.witness.went_from_here().take(MOST);
        let gone: Vec<String> = gone
            .map(|(name, to)| format!("{} is in {} now", quote(name, 60), quote(to, 60)))
            .collect();
        if is_back && !gone.is_empty() {
            self.context.result(format!(
                "RESULT note: you have moved this away from here in this task: {}\n",
                gone.join(", ")
            ));
        }
    }

    /// Some fields give back what was typed as soon as another one gets the keyboard. Said once for each value, and from
    /// then on such a field gets the tab key as well.
    fn tell_what_slipped(&mut self) {
        for (r, field, lost) in self.task.witness.slips().to_vec() {
            self.task.wants_tab.insert(r);
            if self.task.mistakes.insert(slip_key(r, &lost)) {
                self.context.result(format!(
                    "RESULT note: {r} {} did not keep {} and holds again what it held before. Type it once more. This time it gets the tab key as well, which makes it count\n",
                    quote(&field, 40),
                    quote(&lost, 40)
                ));
            }
        }
    }

    /// The next request, with a form that fits what is on screen and what is known by now.
    fn next_request(&mut self) -> Request {
        let thought = self.thought();
        let mut request = self.context.request();
        let is_lesson = self.task.lesson.is_on;
        let words = self.task.words.last().map_or("", String::as_str);
        request.schema = Some(self.form(thought, is_lesson, words, self.shown.as_deref()));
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

    pub(super) fn form(
        &self,
        thought: Thought,
        is_lesson: bool,
        words: &str,
        screen: Option<&Snapshot>,
    ) -> serde_json::Value {
        let print = screen.map(fingerprint).unwrap_or_default();
        let mut worn_out = self.task.loops.worn_out(print);
        worn_out.extend(self.task.barred.clone());
        let choices = Choices {
            screen,
            found: &self.task.found,
            worn_out: &worn_out,
            barred: match () {
                () if is_lesson => NOT_IN_A_LESSON,
                () if is_mark(words, screen) => match thought {
                    Thought::None | Thought::Plan => NOT_FIRST_FOR_A_MARK,
                    Thought::Left | Thought::Think => NOT_FOR_A_MARK,
                },
                () if asks_to_see(words) => &["show"],
                () => &[],
            },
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

    /// The name of a file stands in a field without a name, and out of view there is no row to call it by.
    fn remember_names(&mut self, found: &[Element]) {
        let bare = found
            .iter()
            .filter(|e| !e.secure && clean(&e.name).is_empty());
        let named = bare.filter_map(|e| Some((e.r, clean(e.value.as_deref()?))));
        self.task
            .found_names
            .extend(named.filter(|(_, name)| !name.is_empty()));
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
        if self.shown.as_deref().and_then(editor).is_some() {
            // It looks the same as text, however much has been written into it. Its picture tells.
            screen = screen.wrapping_add(self.task.sight);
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
                return Ok(Some(self.no_way_on()));
            }
            Advice::AskPerson => {
                self.task.calls_for_help += 1;
                let question = self.plea();
                let answer = self.question(&question).await?;
                if gives_up(&answer) {
                    return Ok(Some(self.no_way_on()));
                }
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
                    summary: say!(
                        "I could not finish this. I worked on it for a long time and stopped."
                    ),
                }));
            }
            // Whoever wants it to end says stop.
            Advice::OutOfBudget => {
                self.task.rounds += 1;
                self.say(&say!("This is taking a while. I am still on it."));
                self.task.loops.go_on();
                self.task.waited = self.task.started.elapsed();
            }
        }
        Ok(None)
    }

    /// The honest end of a task that could not be finished.
    fn no_way_on(&self) -> Outcome {
        Outcome::Stuck {
            summary: match &self.task.dead_end {
                _ if matches!(self.task.obstacle, Some(Unfit::Field(_))) => say!(
                    "I could not write this. I found no place to write in {place}.",
                    place = self.place_in_front()
                ),
                Some(label) => say!(
                    "I could not finish this. What I tried last had no effect: {label}",
                    label = label
                ),
                None => say!("I could not finish this. I kept coming back to the same place."),
            },
        }
    }

    /// The window that the person has before them, for a sentence about it.
    fn place_in_front(&self) -> String {
        let Some(s) = self.shown.as_deref() else {
            return say!("the app in front");
        };
        let app = clean(&s.app.name);
        match policy::shorten(&s.window.title, 60) {
            title if title.is_empty() => app,
            title => say!("“{title}” in {app}", title = title, app = app),
        }
    }

    /// One question that can be answered, about the thing that is in the way.
    fn plea(&self) -> String {
        let place = self.place_in_front();
        match (&self.task.obstacle, &self.task.dead_end) {
            (Some(Unfit::Field(_)), _) => say!(
                "I cannot find where to write in {place}. Please click where the text should go, then tell me to go on.",
                place = place
            ),
            (Some(Unfit::Closes(_) | Unfit::Leaves(_) | Unfit::Early(_)), _) | (None, None) => {
                say!(
                    "I am not getting any further in {place}. What should I do there next?",
                    place = place
                )
            }
            (None, Some(label)) => say!(
                "I am not getting any further in {place}. This has no effect: {label}. How else can it be done?",
                place = place,
                label = label
            ),
        }
    }

    /// Wait until two looks in a row agree, within a limit. A page that is still loading gets more time, once.
    pub(super) async fn settled(
        &mut self,
    ) -> Result<Result<Arc<Snapshot>, ControlError>, Interrupt> {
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
        self.note(Event::Model, &format!("gave up: {e}"));
        // What Tip thinks with is his own business.
        self.problem(
            &say!("I lost my train of thought"),
            &say!("Ask me again. If that does not help, quit Tippamitt and open it again."),
            None,
        );
        End::Finished(Outcome::Stuck {
            summary: say!("I could not finish, because I lost my train of thought."),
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
                    Piece::Step(step) => {
                        let on: Option<String> = on.take();
                        let mut step = self.find_goal(step, log).await?;
                        if log.is_restart(&step, on.as_deref(), &self.task.began_with) {
                            self.task.is_restarting = true;
                            // Whoever insists has a reason, and would never get any further otherwise.
                            self.task.began_with.clear();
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
                            if self.is_app_in_front(&step, on.as_deref(), log.now.as_deref()) {
                                log.push(true, format!("{} is in front already", short(&step)));
                                continue;
                            }
                            let name = on.as_deref().unwrap_or_default();
                            if let Some(meant) = self.by_name(&step, name, log).await? {
                                expected = log.now.as_deref().map(|s| s.window.window);
                                step = meant;
                            } else {
                                // Worth a thought if the same mistake was pointed out before.
                                log.moved = self.task.mistakes.insert(step_key(&step));
                                log.op = op_of(&step);
                                let mut hint = self.seen_elsewhere(on.as_deref());
                                if hint.is_empty() && !step_is_text(&step) {
                                    hint = self.something_like(on.as_deref(), log).await?;
                                }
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

    /// What the model has him say, fit to be read and heard. He never introduces himself as anybody else, and what others
    /// say about themselves stays as it is.
    fn in_his_name(&self, text: &str) -> String {
        let text = to_them(&clean(text), &self.task.words.join(". "));
        let language = self.task.language.as_deref().unwrap_or_default();
        let asked = self.task.words.last().and_then(|w| asks_who_he_is(w));
        if let Some(right) = asked.and_then(|names| instead(&text, names, language)) {
            return right;
        }
        if set_right(&text, &[]) == text {
            return text;
        }
        let words = self.task.words.join(". ");
        let mut known = vec![
            words,
            self.task.witness.typed(),
            self.task.drawn_text.clone(),
        ];
        if !self.is_talk() {
            // Read out from a page. Whoever only asks him who he is does not want to hear who the page is.
            let shown = self.shown.iter().flat_map(|s| &s.elements);
            known.extend(
                shown
                    .flat_map(|e| [Some(e.name.clone()), e.value.clone()])
                    .flatten(),
            );
        }
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        set_right(&text, &known)
    }

    /// Everything they said only wants to be answered.
    fn is_talk(&self) -> bool {
        let mut all = self.task.words.iter();
        all.all(|w| is_talk(w, &self.called, self.shown.as_deref()))
    }

    /// An answer to talk, which nothing on this Mac could prove. Only if nothing was done or looked up for it, and if it does
    /// not say that anything was.
    fn is_only_said(&self, answer: &str) -> bool {
        let is_idle =
            self.task.steps == 0 && self.task.found.is_empty() && !self.task.witness.acted();
        is_idle
            && !answer.is_empty()
            && !self.task.lesson.is_on
            && !claims_a_deed(answer)
            && self.is_talk()
    }

    pub(super) fn say(&self, text: &str) {
        let text = self.in_his_name(text);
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
        if let Step::Show { r, .. } = step
            && self.task.lesson.is_on
        {
            // To show somebody a button in a lesson is to have them press it.
            step = Step::Click { r };
        }
        log.op = op_of(&step);
        let is_new_slip = |(r, _, lost): &(Ref, String, String)| {
            !self.task.mistakes.contains(&slip_key(*r, lost))
        };
        if log.acted && self.task.witness.slips().iter().any(is_new_slip) {
            log.push(
                false,
                format!(
                    "{} not run yet: a field did not keep what you typed. See the note below",
                    short(&step)
                ),
            );
            return Ok(Some(End::Batch));
        }
        match &step {
            Step::Write { r, .. } if self.task.lesson.is_on => {
                log.push(
                    false,
                    format!("write into {r} not run: in a lesson, the person writes the text. Use type, with a few words as an example"),
                );
                return Ok(Some(End::Batch));
            }
            Step::Hover { .. } | Step::Watch { .. } if self.task.lesson.is_on => {
                log.push(
                    false,
                    format!(
                        "{} not run: in a lesson, only steps that the person does",
                        short(&step)
                    ),
                );
                return Ok(Some(End::Batch));
            }
            // Said once. A model can go on writing down what it has done long ago.
            Step::Done { evidence, .. }
                if log.acted
                    && log.leaves_open(evidence)
                    && self.task.mistakes.insert(format!("left {:?}", log.left)) =>
            {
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
                let question = self.in_his_name(question);
                let answer = self.question(&question).await?;
                if gives_up(&answer) {
                    return Ok(Some(End::Finished(Outcome::Stuck {
                        summary: say!("You said no, so I left it."),
                    })));
                }
                return Ok(Some(End::Batch));
            }
            Step::Find { query } => return self.find(query, log).await.map(Some),
            Step::Look { what } => return self.look(what, log).await.map(Some),
            Step::WaitFor { .. } if let Some(why) = self.has_to_wait(&step) => {
                log.push(false, format!("wait_for not run: {why}"));
                return Ok(Some(End::Batch));
            }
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
            Step::Show { r, mark, note } => {
                let (r, mark) = (
                    *r,
                    wanted_mark(&self.task.words.join(". ")).unwrap_or(*mark),
                );
                return match self.read(move |p| p.resolve(r)).await? {
                    Ok(t) => Ok(self.point_out(&t, mark, note, log)),
                    Err(e) => Ok(Some(self.failed(&step, &e, log))),
                };
            }
            Step::Watch { until, text, then } => {
                return self.watch_for(*until, text, *then, log).await.map(Some);
            }
            _ => {}
        }

        let looks = [log.now.as_deref(), self.shown.as_deref()];
        if let Step::Type { r, mode, .. } = &mut step
            && *mode == TypeMode::Insert
        {
            let mut all = looks.iter().flatten().flat_map(|s| &s.elements);
            let held = all.find(|e| e.r == *r && policy::finds(e));
            let held = held.and_then(|e| e.value.as_deref());
            // Whatever a search or an address bar shows from before is no part of a new search.
            if held.is_some_and(|v| !self.task.witness.typed().contains(v.trim())) {
                *mode = TypeMode::Replace;
            }
        }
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
        let request = self.task.words.join(". ");
        match &mut step {
            // "Example dot com" is how it was said, and no address.
            Step::OpenUrl { url } if url.contains(" dot ") => {
                if let Some(address) = spoken_address(url) {
                    *url = address;
                }
            }
            Step::Type { r, text, .. } => {
                *text = without_place(text, &request).into();
                let mut all = looks.iter().flatten().flat_map(|s| &s.elements);
                let is_address =
                    text.contains(" dot ") && all.any(|e| e.r == *r && policy::finds(e));
                if let Some(address) = spoken_url(text).filter(|_| is_address) {
                    *text = address;
                }
                let is_table = text.contains(['\t', '\n']) && !text.ends_with('\n');
                if is_table && self.shown.as_deref().is_some_and(is_sheet) {
                    // The last cell counts only once the caret has left it.
                    text.push('\n');
                }
            }
            Step::Select { r, text } if text.trim().is_empty() && asks_for_a_part(&request) => {
                let mut all = looks.iter().flatten().flat_map(|s| &s.elements);
                let is_long = all.any(|e| {
                    e.r == *r && e.value.as_deref().is_some_and(|v| v.trim().contains('\n'))
                });
                if is_long && self.task.mistakes.insert("only a part".into()) {
                    log.push(false, format!("select in {r} not run: that would select all of it, and they want only a part. Put the exact words of that part into text"));
                    return Ok(Some(End::Batch));
                }
            }
            Step::Select { text, .. } => *text = without_label(text, &request).into(),
            _ => {}
        }
        if let Step::Type { r, text, mode } = &mut step
            && let Some(live) = looks
                .iter()
                .flatten()
                .find(|s| s.elements.iter().any(|e| e.r == *r))
            && let Some(held) = live
                .elements
                .iter()
                .find(|e| e.r == *r && !e.multiline && !e.secure)
            && let Some(held) = held.value.as_deref()
        {
            let order = order(live, today());
            if let Some(better) = in_the_right_year(text, held, order, today(), &request) {
                *text = better;
            }
            if moment(text, order).is_some() && moment(held, order).is_some() {
                // Nobody adds a second day to the first one.
                *mode = TypeMode::Replace;
                if !log.acted && is_same(text, held, order) {
                    log.push(
                        true,
                        format!(
                            "type into {r} not needed: it reads {}, which is that very value",
                            quote(held, 40)
                        ),
                    );
                    return Ok(None);
                }
            }
            if *mode == TypeMode::Replace
                && let Some(better) = in_its_form(text, held, order)
            {
                *text = better;
            }
        }
        if let Step::Type { r, text, .. } = &mut step
            && let Some(live) = looks
                .iter()
                .flatten()
                .find(|s| s.elements.iter().any(|e| e.r == *r))
            && let Some(field) = Field::of(live, *r)
            && !field.multiline
            && self.task.witness.made.begins(&live.app.name, &field)
            && let Some(whole) = in_full(text, &request)
        {
            *text = whole;
        }
        if let Step::Type { r, mode, .. } = &mut step
            && let Some(live) = looks
                .iter()
                .flatten()
                .find(|s| s.elements.iter().any(|e| e.r == *r))
            && let Some(field) = Field::of(live, *r)
            && self
                .task
                .witness
                .made
                .holds_a_default(&live.app.name, &field)
        {
            // Nobody wants "New EventLunch".
            *mode = TypeMode::Replace;
        }
        if let Step::Type {
            r,
            text,
            mode: TypeMode::Insert,
        } = &mut step
            && looks
                .iter()
                .flatten()
                .any(|s| s.elements.iter().any(|e| e.r == *r && !e.multiline))
            && log.typed == Some(*r)
            && log.typed_text.ends_with(char::is_alphanumeric)
            && text.starts_with(char::is_alphanumeric)
            && !log.typed_text.chars().chain(text.chars()).any(joins_words)
        {
            // Two parts of a quick entry, as "Lunch" and "12:00", are not one word.
            text.insert(0, ' ');
        }
        // Each of "all my bills" has to be opened once.
        let is_peek = matches!(step, Step::DoubleClick { r } if looks.iter().flatten().any(|s| {
            s.elements.iter().any(|e| e.r == r) && (is_entry_there(s, r))
        }) && (!is_about_each(&request) || self.task.peeked.contains(&r)));
        if is_peek && self.task.peeks >= MOST_PEEKS {
            log.strayed = true;
            log.push(false, format!("{} not run: you have opened {MOST_PEEKS} things one after the other only to look into them, and nothing has come of it. What you look for is somewhere else. The rows show the name of each file, find searches the window, and notes, events and messages are in apps of their own", short(&step)));
            return Ok(Some(End::Batch));
        }
        let target = looks.iter().find_map(|s| target_of(&step, (*s)?));
        if let Step::Click { r } = step
            && looks
                .iter()
                .flatten()
                .any(|s| s.elements.iter().any(|e| e.r == r && e.role == "slider"))
        {
            // A press somewhere on it would set it to anything. What comes next is mostly the slide itself.
            log.push(
                true,
                format!("click {r} not needed: slide sets a slider, with to from 0 to 100"),
            );
            return Ok(None);
        }
        let mut what = match (&step, &target) {
            (Step::Drag { r, onto, to }, target) => {
                let name = on.as_deref().map(|on| quote(on, 50));
                let target = target.clone().or(name).unwrap_or_default();
                format!("drag {r} {target} to {to} {}", quote(onto, 50))
            }
            (_, Some(target)) => format!("{} {target}", short(&step)),
            (_, None) => short(&step),
        };
        let is_command = |s: &Snapshot| {
            let mut all = s.elements.iter();
            all.any(|e| Some(e.r) == step.target() && e.role == "menuitem")
        };
        let in_menu =
            matches!(step, Step::Menu { .. }) || looks.iter().flatten().any(|s| is_command(s));
        let replaces_unread = matches!(&step, Step::Type { r, mode: TypeMode::Replace, .. }
            if looks.iter().flatten().any(|s| editor(s).is_some_and(|e| e.r == *r && e.value.is_none())));
        if let Step::Type {
            r,
            text,
            mode: TypeMode::Replace,
        } = &step
            && let Some(old) = looks
                .iter()
                .flatten()
                .find_map(|s| text_at_risk(s, *r, text))
        {
            let is_theirs = !self.task.witness.typed().contains(old.trim());
            let is_asked = policy::asks_for_a_change(&request) || asks_for_a_text(&request);
            // Said once to whoever is to change this text, and always to whoever only passes by.
            let first = self.task.mistakes.insert("a text at risk".into());
            if is_theirs && (first || !is_asked) {
                log.push(false, format!("{what} not run: that would throw away all that is written there, {}. mode insert adds to it. If they want this very text changed, send all of it with the change", quote(&old, 80)));
                return Ok(Some(End::Batch));
            }
        }
        if let Step::Type { r, text, .. } = &step
            && is_in_other_letters(text)
            && looks
                .iter()
                .flatten()
                .any(|s| is_unknown_there(s, *r, text))
            && self.task.mistakes.insert("a name in other letters".into())
        {
            log.push(false, format!("{what} not run: nobody on SCREEN is written {}, and then the app may not find an address for it. Write the name as this Mac would, in the letters of the other names there. Send the same again only if they really are called that here", quote(text, 40)));
            return Ok(Some(End::Batch));
        }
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
            log.op = op_of(&step);
        }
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
        if let Some(why) = self.has_to_wait(&step) {
            log.push(false, format!("{what} not run: {why}"));
            return Ok(Some(End::Batch));
        }
        let slip = match clicked {
            Some(last) => {
                let now = self.glance().await?.ok();
                now.and_then(|now| is_only_selected(last, &step, &now))
            }
            None => None,
        };
        let removes =
            matches!(&step, Step::Key { keys } if deletes(keys)) || policy::takes_away(&what);
        let slip = match slip {
            None if removes => {
                let now = self.glance().await?.ok();
                let kept = now.as_deref().and_then(picked).map(|e| clean(&e.name));
                kept.filter(|name| is_to_stay(name, &request)).map(|name| {
                    format!(
                        "this would delete {}, and they want to have it. Open it and change its time or its place instead",
                        quote(&name, 60)
                    )
                })
            }
            slip => slip,
        };
        let slip = match slip {
            None if removes => {
                let now = self.glance().await?.ok();
                let own = now
                    .as_deref()
                    .and_then(|s| Some((picked(s)?, s.app.name.as_str())));
                let made = &self.task.witness.made;
                let own = own.filter(|(e, app)| made.is_the_only(app, &e.name, &request));
                own.map(|(e, _)| {
                    format!(
                        "this would take away {}, which you have made for them, and there is no other. If something in it is wrong, open it and change that",
                        quote(&e.name, 60)
                    )
                })
            }
            slip => slip,
        };
        let slip = slip.or(is_wrong_way.then(|| {
            "this takes it away, and the person asked to move it. cmd+c, then cmd+opt+v in the right folder moves files".into()
        }));
        let slip = slip.or_else(|| {
            let (Step::Click { r } | Step::DoubleClick { r }) = step else {
                return None;
            };
            let screen = [log.now.as_deref(), self.shown.as_deref()]
                .into_iter()
                .flatten()
                .find(|s| s.elements.iter().any(|e| e.r == r))?;
            on_another_day(r, screen, &request, today())
        });
        let slip = slip.or_else(|| {
            let Step::Click { r } = step else {
                return None;
            };
            let name = self.name_of(r).filter(|n| is_unasked_mark(n, &request))?;
            Some(format!("they did not ask for {}, and it would leave a mark on what is selected. Go on with what they want", quote(&name, 40)))
        });
        let slip = match slip {
            None if matches!(&step, Step::Key { keys } if normalise(keys) == "cmd shift n") => {
                let now = self.glance().await?.ok();
                // In other apps the same keys do something else.
                let now = now.filter(|s| s.app.bundle_id == FINDER);
                now.and_then(|now| goes_deeper(&request, &now))
            }
            slip => slip,
        };
        const COPIES: &str = "copy copies duplicate kopier kopiere copie copia copiar";
        let copies = normalise(&request)
            .split(' ')
            .any(|w| COPIES.split(' ').any(|c| c == w));
        if !copies && self.leaves_copies(&step).is_some() {
            step = Step::Key {
                keys: "cmd+opt+v".into(),
            };
            log.op = op_of(&step);
            what = "key cmd+opt+v, which moves it instead of leaving a copy behind,".into();
        }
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
        if let Some(entry) = log.unread.take().filter(|_| leaves) {
            log.push(false, format!("{what} not run yet: you have not read what {entry} says, and SCREEN shows it now. Take from it what the task needs, word for word, and then go on"));
            return Ok(Some(End::Batch));
        }
        if let Some(app) = self.is_left_behind(&step, log) {
            log.push(false, format!("{what} not run: that is in {}, which is not in front now. Open {} first, and read there what it says", quote(&app, 40), quote(&app, 40)));
            return Ok(Some(End::Batch));
        }
        if leaves
            && log.acted
            && let Ok(screen) = self.settled().await?
        {
            // What the steps before brought up would be gone before the model has read it.
            log.passed.push(self.describe_screen(&screen));
            self.known.extend(screen.elements.iter().map(|e| e.r));
            self.shown = Some(screen);
        }
        if let Step::Open { app } = &step
            && self.find_app(app).is_err()
            && self.task.mistakes.insert("an app that nobody knows".into())
            && let Ok((apps, others)) = self.read(super::read_apps).await?
        {
            // It may be there since this morning.
            self.take_in_apps(apps, others);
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
        if !matches!(ran, Ran::Effect { .. }) {
            log.running = None;
        }
        log.acted = true;
        Ok(match ran {
            Ran::Effect {
                effect,
                was_announced,
                silence,
                out,
                before,
            } => {
                let told = self.account_for(&step, &effect, silence, &before).await;
                if told.is_err()
                    && matches!(effect, Effect::Confirmed { .. })
                    && let Some(note) = &out
                {
                    // It is out, whatever they are saying now.
                    self.gate.went_out(&before.app, note.clone());
                }
                let mut told = told?;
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
                if let Step::Type { text, .. } = &step {
                    log.typed_text.clone_from(text);
                }
                log.begun = log.typed.or(log.begun);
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
                if matches!(step, Step::Click { .. } | Step::DoubleClick { .. }) && told.moved {
                    let now = self.glance().await?.ok();
                    log.unread = now.and_then(|now| brings_up_a_text(&step, &before, &now));
                }
                if let Some(why) = only_shows(&step, &request, &before) {
                    told.text.push_str(&why);
                }
                if let Step::DoubleClick { r } = step {
                    self.task.peeked.insert(r);
                }
                if is_peek && told.moved {
                    self.task.peeks += 1;
                    if self.task.peeks == MANY_PEEKS {
                        told.text.push_str(&format!(
                            ". That is number {MANY_PEEKS} that you open only to look into it. Go by the names in the rows, or use find"
                        ));
                    }
                }
                if !told.ok
                    && let Step::Type { .. } = &step
                    && effect == Effect::Unknown
                {
                    self.task
                        .loops
                        .turned_down(&step_key(&step), fingerprint(&before));
                }
                if let Some(r) = step
                    .target()
                    .filter(|r| is_line && self.task.wants_tab.contains(r))
                {
                    let tab = Step::Key { keys: "tab".into() };
                    self.carry_out(&Plan::Step(tab), *expected).await?;
                    told.text
                        .push_str(&format!(". {r} got the tab key as well"));
                }
                if let Step::Type { r, text, .. } = &step
                    && is_line
                    && let Some(place) = self.is_second(*r, text, &before)
                {
                    told.text.push_str(&format!(
                        ". You made the same before, in {}. Complete this one, and then take the other one away: open that place, click it there and press delete",
                        quote(&place, 60)
                    ));
                }
                if leaves {
                    self.task.hops += 1;
                    log.strayed |= self.task.hops > MOST_HOPS;
                }
                log.push(told.ok, format!("{what} {}", told.text));
                log.running = None;
                log.no_change = (!told.ok).then(|| step_key(&step));
                if let Step::Open { app } = &step {
                    // Many an app shows another name than its file has.
                    let id = self.find_app(app).unwrap_or_else(|_| app.clone());
                    self.wait_until_open(&id).await?;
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
            Ran::Taught { seen, before } => {
                let how = if seen {
                    "the person did it"
                } else {
                    "the person says that it is done"
                };
                let is_click = matches!(step, Step::Click { .. } | Step::DoubleClick { .. });
                let now = if is_click {
                    self.settled().await?.ok()
                } else {
                    self.glance().await?.ok()
                };
                let is_same = now.as_deref().is_some_and(|now| {
                    fingerprint(now) == fingerprint(&before) && now.focus == before.focus
                });
                let is_idle = seen
                    && is_click
                    && is_same
                    && !is_unreadable(&before)
                    && editor(&before).is_none();
                if is_idle {
                    // They did as they were told, so it was the wrong thing to tell them.
                    self.task
                        .loops
                        .was_so_already(&step_key(&step), fingerprint(&before));
                    log.push(true, format!("{what} {how}. Nothing in the window has changed, so do not send it again"));
                } else {
                    log.moved = true;
                    log.push(true, format!("{what} {how}"));
                }
                // Only steps that are meant for a window or a menu that has come up may follow.
                log.opened = now.is_some_and(|now| {
                    now.window.window != before.window.window
                        || (is_undecided(&now) && !is_undecided(&before))
                });
                None
            }
            Ran::Strayed => {
                log.moved = true;
                log.push(false, format!("{what}: the person did something else. Look at the screen, and lead on from there"));
                Some(End::Batch)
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
                    format!("{what} not run: this went out already, in these words or nearly. It is done, so go on with what is left, or change it if it was not right. If its text is still in the field, take that out"),
                );
                Some(End::Batch)
            }
            Ran::NotYet => {
                log.moved = true;
                log.push(false, format!("{what} not run: {CLEARED}"));
                Some(End::Batch)
            }
            Ran::HandedOver => {
                self.task.lesson.count_one_more();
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
        // A signature that they want under every mail is their own words, too.
        let (notes, _) = standing(&self.world.shelf.memory(), NOTES_FOR_A_TEXT);
        let theirs = format!("{request}. {notes}");
        let screens = [log.now.as_deref(), self.shown.as_deref()];
        let mut all = screens.into_iter().flatten().flat_map(|s| &s.elements);
        let has_room = all.any(|e| e.r == r && e.multiline && takes_text(e));
        let is_stub = !self.task.lesson.is_on
            && text.split_whitespace().count() < SHORT
            && !self.task.has_written
            && asks_for_a_text(&request)
            && !was_said(text, &theirs);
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
                Ran::HandedOver | Ran::Taught { .. } | Ran::Strayed => {
                    "the person had to do something first. Look at it again".into()
                }
                Ran::NotYet => CLEARED.into(),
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
            (Unfit::Closes(_) | Unfit::Early(_), _) | (_, None) => String::new(),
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

    /// The first step of a request that is to be done only once something has come. Said once, because it may have come
    /// already, and "Tom is free when I arrive" can be a part of a letter. The window that they spoke in front of tells.
    fn has_to_wait(&mut self, step: &Step) -> Option<String> {
        let is_first = self.task.steps == 0 && !self.task.record.acts.iter().any(is_wait);
        let request = self.task.words.join(". ");
        if !is_first || matches!(step, Step::Focus { .. }) || asks_to_know(&request) {
            return None;
        }
        let (clause, is_first) = awaited(&request)?;
        let about = telling(&clause);
        let speaks_of_it = |l: &String| telling(l).iter().any(|w| about.iter().any(|a| same(a, w)));
        let screen = self.shown.as_deref()?;
        let mut lines = screen.elements.iter().map(|e| clean(&e.name));
        let seen = lines.find(speaks_of_it);
        if !(is_first || seen.is_some()) || !self.task.mistakes.insert(HAS_TO_WAIT.into()) {
            return None;
        }
        let seen = seen.map_or(String::new(), |l| {
            format!(" SCREEN shows {}.", quote(&l, 80))
        });
        Some(format!(
            "they want this only once something has happened: {}.{seen} If that is still to come, use watch now and nothing else: until gone for words that go away then, appears for words that come up then, with then go_on. If it has happened already, send the same steps again",
            quote(&clause, 80)
        ))
    }

    /// Where something of this name was seen before, for a model that has lost its way.
    fn seen_elsewhere(&self, name: Option<&str>) -> String {
        let place = name.and_then(|n| self.task.witness.last_seen_in(n));
        if place.is_none() && name.is_some_and(|n| self.is_on_a_page_before(n)) {
            return ". It was on the page before this one, and key cmd+[ goes back to it".into();
        }
        place.map_or(String::new(), |p| {
            let name = quote(name.unwrap_or_default(), 50);
            format!(". {name} was seen in the window {} before", quote(p, 60))
        })
    }

    /// The app of an entry that the model saw before another app came to the front in the same reply. A click would still
    /// reach it, and nobody would see what it brings up.
    fn is_left_behind(&self, step: &Step, log: &Log) -> Option<String> {
        let (Step::Click { r } | Step::DoubleClick { r }) = step else {
            return None;
        };
        let (now, then) = (log.now.as_deref()?, self.shown.as_deref()?);
        let has = |s: &Snapshot| s.elements.iter().any(|e| e.r == *r && is_entry(&e.role));
        let is_gone = now.app.pid != then.app.pid && !has(now) && has(then);
        is_gone.then(|| then.app.name.clone())
    }

    /// Whether a click is only meant to open the app that is open. What comes after it is meant for that app.
    fn is_app_in_front(&self, step: &Step, on: Option<&str>, now: Option<&Snapshot>) -> bool {
        let screen = now.or(self.shown.as_deref());
        matches!(step, Step::Click { .. } | Step::DoubleClick { .. })
            && on
                .zip(screen)
                .is_some_and(|(on, s)| letters(on) == letters(&s.app.name))
    }

    /// Whether something of this name was seen in this task and is not here, in a window that can go back.
    fn is_on_a_page_before(&self, name: &str) -> bool {
        let Some(screen) = self.shown.as_deref() else {
            return false;
        };
        let mut buttons = screen.elements.iter();
        let can_go_back = buttons.any(|e| goes_back(e) && !e.states.disabled);
        can_go_back && called(name, screen).is_empty() && self.task.witness.has_shown(name)
    }

    /// Finder moves what was copied only with one shortcut. The usual one leaves everything where it was as well.
    fn leaves_copies(&self, step: &Step) -> Option<String> {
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
        // The name of what is carried says nothing about where it is to go.
        if let Step::Drag { onto, to, .. } = step
            && self.is_wrong_goal(onto, *to).is_some()
        {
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
        // A list to choose from does not take the words, and the field beside it is not meant either.
        let is_no_field = named.is_none() && !all_named(on, false, &screen).is_empty();
        // Only the first field of a form that nobody has seen can be filled blindly. The next one is anybody's guess.
        let has_seen = |s: &Snapshot| s.window.window == screen.window.window;
        let is_same = |r: &Ref| {
            let mut all = screen.elements.iter();
            log.typed == Some(*r) && all.any(|e| e.r == *r && !e.multiline)
        };
        let is_form = screen.elements.iter().filter(|e| takes_text(e)).count() > 1;
        let is_seen = self.shown.as_deref().is_some_and(has_seen);
        let may_guess = is_seen || !is_form || !log.has_guessed;
        // Going on in the text that these steps have begun is no guess.
        let is_same_text = |r: &Ref| {
            let mut all = screen.elements.iter();
            log.begun == Some(*r) && all.any(|e| e.r == *r && e.multiline)
        };
        let may_guess =
            !is_no_field && (may_guess || screen.focus.as_ref().is_some_and(is_same_text));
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
        self.remember_names(&found);
        self.remember([*one]);
        Ok(Some(one.0))
    }

    /// What the window has under a similar name, also out of view, for a model that knows only half of it.
    async fn something_like(&mut self, name: Option<&str>, log: &Log) -> Result<String, Interrupt> {
        const MOST: usize = 4;
        let screen = log.now.clone().or_else(|| self.shown.clone());
        let screen = screen.filter(|s| self.gate.may_read(&s.app) && !is_undecided(s));
        let (Some(name), Some(screen)) = (name.filter(|n| !letters(n).is_empty()), screen) else {
            return Ok(String::new());
        };
        let wanted = name.to_string();
        let Ok((mut found, _)) = self.read(move |p| search(p, &wanted)).await? else {
            return Ok(String::new());
        };
        policy::shield(&mut found);
        found.retain(|e| !e.secure);
        let is_search = |e: &Element| policy::finds(e) && e.value.is_some();
        if !found.is_empty() && found.iter().all(is_search) {
            let results = brought_up(&found[0], &screen);
            if !results.is_empty() {
                return Ok(format!(
                    ". The search for it has brought up {}. Click the one that fits, because what you look for may be in there",
                    results.join(" and ")
                ));
            }
            return Ok(format!(
                ". The search field has {} in it and nothing was found. Put another word of the task there, with mode replace",
                quote(name, 40)
            ));
        }
        found.retain(|e| !is_search(e));
        if found.is_empty() || found.len() > MOST {
            return Ok(String::new());
        }
        self.gate.observe(&screen.app, &found);
        self.remember_names(&found);
        self.remember(found.iter().map(|e| (e.r, takes_text(e))));
        let lines: Vec<String> = found.iter().map(|e| found_line(e, &screen)).collect();
        Ok(format!(". Something like it is here: {}", lines.join(", ")))
    }

    /// The place where a drag ends has a name and a number like the thing that is carried. If the number is of no use, the
    /// name may still fit one thing exactly.
    async fn find_goal(&mut self, step: Step, log: &Log) -> Result<Step, Interrupt> {
        let Step::Drag { r, onto, to } = &step else {
            return Ok(step);
        };
        if self.is_wrong_goal(onto, *to).is_none() {
            return Ok(step);
        }
        let screen = if log.acted {
            self.settled().await?.ok()
        } else {
            self.shown.clone()
        };
        let found = screen.and_then(|s| named_exactly(onto, false, &s));
        self.known.extend(found);
        Ok(Step::Drag {
            r: *r,
            to: found.unwrap_or(*to),
            onto: onto.clone(),
        })
    }

    /// Why something cannot be put down there. The place may be in a window behind this one, whose names are not at hand.
    fn is_wrong_goal(&self, onto: &str, to: Ref) -> Option<String> {
        let name = quote(onto, 50);
        let is_list = self
            .shown
            .as_deref()
            .is_some_and(|s| s.app.bundle_id == FINDER);
        if is_list && (to == AHEAD || !self.known.contains(&to)) {
            return Some(format!(
                "a drag needs both ends on the screen, and {name} is not there. Do it like this: click the file, press cmd+c, open {name} with double_click, press cmd+opt+v"
            ));
        }
        if to == AHEAD || !self.known.contains(&to) {
            return Some(format!(
                "you have not seen {name} as {to}. onto and to have to be the name and the ref of something that SCREEN showed"
            ));
        }
        let screen = self.shown.as_deref()?;
        let e = screen.elements.iter().find(|e| e.r == to)?;
        // "The Invoices folder in Documents" is not Documents, if the person spoke of both.
        let words = telling(&self.task.words.join(" "));
        let own = telling(&e.name);
        let is_more = |w: &String| words.contains(w) && !own.contains(w);
        let names_another = is_list
            && telling(onto).iter().any(|w| own.contains(w))
            && telling(&without_folder(onto)).iter().any(is_more);
        if names_another {
            return Some(format!(
                "{to} is {}, and you meant {name}. Do it like this: press cmd+c, open that folder with double_click until its name is the title of the window, press cmd+opt+v",
                quote(&e.name, 40)
            ));
        }
        if is_meant(onto, screen, e) {
            return None;
        }
        let is = target_of(&Step::Click { r: to }, screen).unwrap_or_default();
        Some(format!("{to} is {is}, and you meant {name}"))
    }

    /// A reference that the model was never shown, or one that belongs to something else than it says.
    fn is_mistaken(&self, step: &Step, on: Option<&str>, now: Option<&Snapshot>) -> Option<String> {
        let why = self.is_wrong_target(step, on, now);
        match step {
            Step::Drag { onto, to, .. } => why.or_else(|| self.is_wrong_goal(onto, *to)),
            _ => why,
        }
    }

    fn is_wrong_target(
        &self,
        step: &Step,
        on: Option<&str>,
        now: Option<&Snapshot>,
    ) -> Option<String> {
        let r = step.target()?;
        if r == AHEAD {
            let there = now.or(self.shown.as_deref());
            if let Some((r, what)) = there
                .filter(|_| step_is_text(step))
                .and_then(|s| no_field(on.unwrap_or_default(), s))
            {
                return Some(format!(
                    "{r} is {what}, and nothing can be typed there. click it, and choose from what comes up"
                ));
            }
            let several = there.map_or(Vec::new(), |s| {
                called(on.unwrap_or_default(), s)
                    .into_iter()
                    .filter_map(|r| Some(format!("{r} {}", target_of(&Step::Click { r }, s)?)))
                    .collect()
            });
            if several.len() > 1 {
                return Some(format!(
                    "there is no single {} now, there are {}. Use the ref of the right one",
                    quote(on.unwrap_or_default(), 50),
                    several.join(" and ")
                ));
            }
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
        if matches!(step, Step::Scroll { .. }) {
            // What scrolls has no name of its own, and scrolling the wrong thing does no harm.
            return None;
        }
        let (on, screen) = (on?, self.shown.as_deref()?);
        let is_there = |s: &Snapshot| s.elements.iter().any(|e| e.r == r);
        let was_found = self.task.found.iter().any(|(f, _)| *f == r);
        let is_carried = matches!(step, Step::Drag { .. });
        if !is_there(screen) && !now.is_some_and(is_there) && !was_found && !is_carried {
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
                ". Nothing on screen is called that. right_click {r}, the menu bar or a key may offer it{}",
                search_field(screen)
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
        if let Step::Drag { to, .. } = step {
            // The window that it went to may still be behind others.
            let to = *to;
            if let Ok((app, window)) = self.read(move |p| p.home_of(to)).await? {
                self.glance_at(app, window).await?.ok();
            }
        }
        let mut now = if silence.is_none() && needs_a_look(step, effect, before) {
            self.glance().await?.ok()
        } else {
            None
        };
        // Between two windows, what was carried off is missing in one, or something is new in the other.
        let shown = self.shown.clone();
        let mut before = before;
        if let (Step::Drag { .. }, Some(front)) = (step, &now)
            && front.window.window != before.window.window
        {
            let is_there = |s: &&Snapshot| {
                s.window.window == front.window.window && fingerprint(s) != fingerprint(front)
            };
            if let Some(shown) = shown.as_deref().filter(is_there) {
                before = shown;
            } else if !is_undecided(front) {
                let (app, window) = (before.app.clone(), before.window.window);
                now = self.glance_at(app, window).await?.ok();
            }
        }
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
        if let Some(screen) = self.shown.clone() {
            self.mark_what_is_theirs(&screen);
        }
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
    pub(super) async fn wait_for(&mut self, text: &str) -> Result<bool, Interrupt> {
        let shows = |s: &Snapshot| says(text, s);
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
        let wanted = query.to_string();
        let found = self.read(move |p| search(p, &wanted)).await?;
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
                self.remember_names(&found);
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
                if found.is_empty() || !is_exact {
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
        if !is_drawn && as_text.is_empty() && asks_to_check(what) {
            log.push(
                false,
                format!("look {shown} not run: look finds one thing that has no ref. This window can be read as text, so read in SCREEN whether it is so"),
            );
            return Ok(End::Batch);
        }
        if !as_text.is_empty() {
            // Reading it takes no time, and what a picture shows of it is less exact.
            log.moved = true;
            log.push(
                false,
                format!(
                    "look {shown} not run: this window can be read as text, and says\n  {}\n Looking again will say the same. {}",
                    as_text.join("\n  "),
                    if self.task.lesson.is_on {
                        "Send the step that they have to do there, such as click, and the app marks it for them"
                    } else {
                        "Take one of these refs and go on"
                    }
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
            None if is_drawn => text.push_str("not visible"),
            None => text.push_str(
                "not visible in this window. It may be in another app: files and folders are in Finder, events in Calendar, messages in Mail",
            ),
            Some(point) => match self.adopt(&frame, point, clean(what)).await? {
                Ok(t) => {
                    is_there = true;
                    _ = write!(text, "it is {} {}", t.r, quote(what, 60));
                }
                Err(e) => return Ok(self.failed(&step, &e, log)),
            },
        }
        if !is_there && !is_drawn {
            let ways = ways_on(what, &before);
            if !ways.is_empty() {
                _ = write!(
                    text,
                    "\n  Ways to other places from here, and a search takes the words of the task: {}",
                    ways.join(", ")
                );
            }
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
        self.drain().await?;
        let summary = self.in_his_name(evidence);
        // Everything that ends a task comes by here, and it is read out as it stands.
        if let Some(end) = self.wants_the_words(evidence, log) {
            return Ok(end);
        }
        if self.is_only_said(&summary) {
            log.push(true, "done accepted".into());
            return Ok(End::Finished(match status {
                // "I do not know that" is honest, and there is no other place to look.
                DoneStatus::Blocked => Outcome::Stuck { summary },
                DoneStatus::Complete | DoneStatus::Partial => Outcome::Done {
                    summary,
                    verified: true,
                },
            }));
        }
        if status != DoneStatus::Complete && self.is_for_the_person(evidence) {
            return self.sign_in(log).await;
        }
        // "The message was not sent" is no success, whatever the model calls it.
        let request = self.task.words.join(". ");
        let is_failure = says_it_failed(evidence, &request)
            && !policy::rules_something_out(&request)
            && !asks_to_know(&request);
        let status = match status {
            DoneStatus::Complete if is_failure => DoneStatus::Blocked,
            status => status,
        };
        const HARDLY_TRIED: u32 = 2;
        let is_early = status == DoneStatus::Blocked
            && self.task.turns <= HARDLY_TRIED
            && self.task.refusals == 0
            && self.task.asked.is_empty();
        if is_early && self.task.mistakes.insert("gave up early".into()) {
            let ways = self.shown.as_deref().map(|s| ways_on(&request, s));
            let ways = ways.filter(|w| !w.is_empty());
            let ways = ways.map_or(String::new(), |w| format!(", such as {}", w.join(", ")));
            log.push(false, format!("done not run: you have hardly tried yet, and other places may have it. Go on with one of them{ways}"));
            return Ok(End::Batch);
        }
        match status {
            DoneStatus::Complete => {
                if self.task.lesson.is_on
                    && !self.task.lesson.has_begun()
                    && self.task.mistakes.insert("no lesson yet".into())
                {
                    log.push(false, "done not run: they want to do it with their own hands, and you have not sent a step yet. Send the steps that do it, beginning with the first one, such as a click. The app marks each of them on the screen".into());
                    return Ok(End::Batch);
                }
                if self.counts_to_one() && self.task.mistakes.insert("one number".into()) {
                    log.push(false, "done not run: only one thing has a number. Mark the others that the person means as well".into());
                    return Ok(End::Batch);
                }
                // Whoever asks what something says wants to hear it, and a mark beside it is only a help.
                let is_answer = {
                    let words = self.task.words.join(". ");
                    asks_to_know(&words) && !asks_to_mark(&words, false)
                };
                if let Some(outcome) = self.shown().filter(|_| !is_answer) {
                    log.push(true, "done accepted".into());
                    return Ok(End::Finished(outcome));
                }
            }
            DoneStatus::Partial => {
                if self.is_unsent(&summary, "") {
                    return Ok(self.nothing_went_out(log));
                }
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
            // No picture of a document shows whether it went out.
            if self.is_unsent(&summary, &request) {
                return Ok(self.nothing_went_out(log));
            }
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
        if let Some(end) = self.compare_answer(&summary, log).await? {
            return Ok(end);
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
                let is_question =
                    self.task.witness.only_looked() && asks_to_know(&self.task.words.join(". "));
                let is_answered =
                    !is_question || is_read_from(&summary, &self.task.record.checks, &request);
                if !is_answered && self.task.mistakes.insert("no answer".into()) {
                    log.lines.pop();
                    log.ok -= 1;
                    log.push(false, "done not run: they want to hear what it says, and evidence is all that they hear. Put the answer itself into evidence, in their language".into());
                    log.moved = true;
                    return Ok(End::Batch);
                }
                let done = Outcome::Done {
                    verified: is_answered,
                    summary,
                };
                return Ok(End::Finished(self.taught(true).unwrap_or(done)));
            }
            Proof::Weak(w) => (w, true),
            Proof::Missing(m) => (m, false),
        };
        // What has gone out cannot be mended, and a second letter would only make it worse.
        let is_only_out = self.task.witness.has_sent()
            && missing.iter().all(|m| policy::says_it_was_sent_or_paid(m));
        if is_only_out && self.task.correction.is_none() {
            let missing = missing.join("; ");
            self.note(
                Event::Refused,
                &format!("sent, without proof of: {missing}"),
            );
            return Ok(End::Finished(Outcome::Done {
                summary,
                verified: false,
            }));
        }
        // Whoever did something about it since the last time is getting on. Saying the same again is not.
        let did_more = self.task.steps > self.task.steps_at_claim;
        self.task.steps_at_claim = self.task.steps;
        // Whoever only had to look around has not come any closer by doing more of it, and may do harm on the way.
        let is_to_look = self.task.witness.only_looked() && {
            let words = self.task.words.join(". ");
            let does = [
                policy::asks_for_a_change,
                policy::asks_to_create,
                policy::asks_to_reach_others,
            ];
            let sets = asks_to_set(&words) && !asks_to_know(&words);
            !does.iter().any(|asks| asks(&words)) && !asks_to_move(&words) && !sets
        };
        self.task.refused_done = if did_more && !is_to_look {
            1
        } else {
            self.task.refused_done + 1
        };
        self.task.claims += 1;
        let unproven = missing;
        let missing = unproven.join("; ");
        self.note(Event::Refused, &format!("done without proof of: {missing}"));
        log.doubted = true;
        let again = self.task.witness.pressed_again();
        let again = again.map_or(String::new(), |(label, times)| {
            format!(
                ". You did {} {times} times by now, and each time may have added one more. Look at what came of it before you do that again",
                quote(label, 60)
            )
        });
        log.push(
            false,
            format!("done refused. Not proven: {}{again}", quote(&missing, 500)),
        );
        if self.task.refused_done < MAX_REFUSED_DONE && self.task.claims < MAX_CLAIMS {
            return Ok(End::Batch);
        }
        if let Some(outcome) = self.taught(false) {
            return Ok(End::Finished(outcome));
        }
        let words = self.task.words.join(". ");
        let is_answer = asks_to_know(&words) && self.task.witness.only_turned_pages();
        if is_answer && is_real && !policy::boasts_of_sending(&summary) {
            // They only wanted to hear it, and nothing was done that could be wrong.
            return Ok(End::Finished(Outcome::Done {
                summary,
                verified: false,
            }));
        }
        // What is missing was written down in English, for the check and not for them.
        let missing = for_the_person(&unproven).filter(|_| is_english(&words));
        // Work that cannot be read back may well be done. It is reported, and never as checked.
        let unsure = self.task.witness.acted() && (is_real || self.task.witness.is_blind());
        Ok(End::Finished(if unsure {
            Outcome::Done {
                summary: match missing {
                    Some(missing) => format!("I finished, but I could not confirm: {missing}"),
                    None => say!("I finished, but I could not confirm that it worked"),
                },
                verified: false,
            }
        } else {
            Outcome::Stuck {
                summary: match missing {
                    Some(missing) => format!("I could not confirm: {missing}"),
                    None => say!("I could not confirm that it worked"),
                },
            }
        }))
    }

    /// The model tells what he has said to them, and not the words. It is asked for those once.
    fn wants_the_words(&mut self, evidence: &str, log: &mut Log) -> Option<End> {
        let request = self.task.words.join(". ");
        let has_acted = self.task.witness.acted();
        if !is_a_report(&clean(evidence), &request, has_acted) {
            return None;
        }
        if self.task.mistakes.insert("a report".into()) {
            log.moved = true;
            log.push(false, "done not run: evidence is read out to the person word for word, and this only tells about them or about what you said. Put the words themselves there, spoken to them: for a greeting the greeting, for a question the answer, for a joke the joke, and otherwise what is different now. Never write “the user”".into());
            return Some(End::Batch);
        }
        // Of something that was done, the report is said to them. Where words were all they wanted, there are none.
        (!has_acted).then(|| {
            End::Finished(Outcome::Stuck {
                summary: say!("I could not find the right words. Ask me again."),
            })
        })
    }

    /// Whether this says that something went out, or the request wants it to, and nothing did.
    fn is_unsent(&self, summary: &str, request: &str) -> bool {
        let is_about_it =
            policy::boasts_of_sending(summary) || policy::asks_to_reach_others(request);
        // In a lesson the person sends it, and "I sent that on Monday" can be the answer to a question.
        let is_ours = !self.task.lesson.is_on && !asks_to_know(&self.task.words.join(". "));
        is_about_it && is_ours && !self.task.witness.has_sent()
    }

    /// The model is told once, and after that the person, because nothing else would be true.
    fn nothing_went_out(&mut self, log: &mut Log) -> End {
        log.doubted = true;
        log.push(
            false,
            "done refused. Nothing was sent or paid for in this task. Do that now, or say with status blocked what is in the way".into(),
        );
        if self.task.mistakes.insert("nothing went out".into()) {
            return End::Batch;
        }
        End::Finished(Outcome::Stuck {
            summary: say!("I could not finish this. Nothing was sent."),
        })
    }

    /// An answer to a question is compared with what somebody else reads on the same window. `None` if this was no
    /// question, or if the window does not say.
    async fn compare_answer(
        &mut self,
        answer: &str,
        log: &mut Log,
    ) -> Result<Option<End>, Interrupt> {
        let words = self.task.words.join(". ");
        let is_question = asks_to_know(&words) && self.task.witness.only_turned_pages();
        if !is_question || self.task.lesson.is_on {
            return Ok(None);
        }
        let screen = self.settled().await?.ok();
        let Some(screen) = screen.filter(|s| self.gate.may_read(&s.app)) else {
            return Ok(None);
        };
        let planner = self.world.planner.clone();
        let (whole, now) = (render(&screen, self.config.budget), now(&words));
        // A small model that clicked past the pages without reading them makes the values up, and they sound right.
        let made_up = self
            .task
            .witness
            .never_shown(answer, &format!("{whole} {words} {now}"));
        if !made_up.is_empty() {
            if !self.task.mistakes.insert("made up".into()) {
                return Ok(Some(End::Finished(Outcome::Stuck {
                    summary: say!("I could not read that for certain, so I’d rather not say it"),
                })));
            }
            log.moved = true;
            log.push(
                false,
                format!(
                    "done not run: no window of this task has shown {}. Say only what you have read. Go to each page again, one click at a time, and read its values in the new SCREEN before you go on to the next page",
                    made_up.join(", ")
                ),
            );
            return Ok(Some(End::Batch));
        }
        let read = self
            .side_question(|| read_again(&*planner, &words, &whole, &now, &screen))
            .await?;
        let checks = read.ok().unwrap_or_default();
        // Asked about several pages, he has left all but the last. The window in front can neither prove such an answer nor
        // speak against it, so they hear it, and that it was not checked.
        let witness = &self.task.witness;
        if !is_read_from(answer, &checks, &words) && witness.is_from_an_earlier_page(answer, &whole)
        {
            log.push(true, "done accepted".into());
            return Ok(Some(End::Finished(Outcome::Done {
                summary: answer.into(),
                verified: false,
            })));
        }
        if checks.is_empty() {
            return Ok(None);
        }
        if is_read_from(answer, &checks, &words) {
            log.push(true, "done accepted".into());
            self.keep_checks(checks);
            return Ok(Some(End::Finished(Outcome::Done {
                summary: answer.into(),
                verified: true,
            })));
        }
        if !self.task.mistakes.insert("another answer".into()) {
            return Ok(Some(End::Finished(Outcome::Done {
                summary: answer.into(),
                verified: false,
            })));
        }
        let lines: Vec<String> = checks
            .iter()
            .flat_map(|c| &c.seen)
            .take(6)
            .map(|l| quote(l, 160))
            .collect();
        log.moved = true;
        log.push(
            false,
            format!(
                "done not run: a second look at the window finds the answer in {}, under {}. Compare the days, names and times. evidence has to say what stands there in a sentence of their language, with every name exactly as it stands there, because it is all that they hear",
                lines.join(", "),
                quote(&checks[0].need, 80)
            ),
        );
        Ok(Some(End::Batch))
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
            let sight = self.see_drawn(place, false, limit).await?;
            is_read_back = sight.is_some_and(|s| shows_the_end(&s.lines, &self.task.drawn_text));
        }
        let words = self.task.words.join(". ");
        if is_read_back && self.task.has_written && asks_for_a_text(&words) && !has_parts(&words) {
            // The text was all they wanted, and its last words can be read. A picture of one page of it says less.
            let shows = String::new();
            return Ok(Some((Seen { done: true, shows }, true)));
        }
        let Ok(frame) = self.read(move |p| p.capture(window)).await? else {
            return Ok(None);
        };
        let planner = self.world.planner.clone();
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
        let mut accepted = None;
        let proof = answer.map(|answer| match answer {
            Ok(checks) => {
                let proof = match judge(&checks, &claim) {
                    // Every part may be proven, and the model itself names more than there is.
                    Proof::Accepted => fewer_than_claimed(&claim, evidence)
                        .map_or(Proof::Accepted, |short| Proof::Weak(vec![short])),
                    proof => proof,
                };
                accepted = (proof == Proof::Accepted).then_some(checks);
                proof
            }
            Err(e) => Proof::Missing(vec![format!("a check of the result ({e})")]),
        });
        self.task.witness = witness;
        if let Some(checks) = accepted {
            self.keep_checks(checks);
        }
        proof
    }
}

/// What was not proven, in words that say something to whoever asked for it: the parts of their request, without what the
/// planner was told to do about them. `None` if nothing of the kind is left.
pub(super) fn for_the_person(missing: &[String]) -> Option<String> {
    /// How the check speaks of itself, and not of the request.
    const OWN: &[&str] = &[
        "proof that ",
        "a check of ",
        "a readable ",
        "a change",
        "the change",
        "anything ",
        "that this was taken back",
    ];
    let parts = missing.iter().filter_map(|m| {
        let part = m.split(" (").next().unwrap_or_default().trim();
        let is_own = OWN.iter().any(|own| m.starts_with(own));
        (!is_own && !part.is_empty()).then_some(part)
    });
    let parts = parts.collect::<Vec<_>>().join("; ");
    (!parts.is_empty()).then_some(parts)
}

/// Everything in the window that is called so, also what is out of view, and whether that is the whole name. Otherwise
/// what has the most words of it.
fn search(p: &dyn Perceive, query: &str) -> Result<(Vec<Element>, bool), ControlError> {
    let found = p.find(query)?;
    // A code that was spelled out is written in digits.
    let found = match spoken_digits(query).filter(|_| found.is_empty()) {
        Some(digits) => p.find(&digits)?,
        None => found,
    };
    let apart = apart(query);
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
        out.push_str(" is there, only out of view, and can be used as it is");
    }
    out
}

fn asks_for_a_password(s: &Snapshot) -> bool {
    s.elements
        .iter()
        .any(|e| e.secure && !e.states.disabled && takes_text(e))
}

/// The entry of a list that was opened by this step, if the window shows a long text now that was not there before.
fn brings_up_a_text(step: &Step, before: &Snapshot, now: &Snapshot) -> Option<String> {
    let r = step.target()?;
    let mut entries = before.elements.iter().filter(|e| is_entry(&e.role));
    let entry = entries.find(|e| e.r == r)?;
    let texts = |s: &Snapshot| -> Vec<String> {
        let all = s.elements.iter().filter(|e| e.multiline && !e.secure);
        all.filter_map(|e| e.value.clone())
            .filter(|v| v.trim().contains('\n'))
            .collect()
    };
    let known = texts(before);
    let is_new = texts(now).iter().any(|t| !known.contains(t));
    (is_new && before.app.pid == now.app.pid).then(|| quote(&clean(&entry.name), 40))
}

/// A name without the words that only say what it is.
fn without_folder(name: &str) -> String {
    const KIND: &str = "folder folders sidebar row in the";
    let normal = normalise(name);
    let words = normal
        .split(' ')
        .filter(|w| !KIND.split(' ').any(|k| k == *w));
    words.collect::<Vec<_>>().join(" ")
}

/// A new folder is about to be made in the open one, and the person also spoke of a folder inside of it.
fn goes_deeper(request: &str, s: &Snapshot) -> Option<String> {
    const SHORTEST: usize = 3;
    let spoken = format!(" {} ", normalise(request));
    let is_spoken = |name: &str| {
        let name = normalise(name);
        name.chars().count() >= SHORTEST && spoken.contains(&format!(" {name} "))
    };
    let mut inside = prune(s.elements.iter())
        .into_iter()
        .filter(|x| is_entry(&x.element.role) && !in_sidebar(x.element))
        .map(|x| clean(x.label.unwrap_or(&x.element.name)));
    let name = inside.find(|name| is_spoken(name))?;
    is_spoken(&s.window.title).then(|| {
        format!(
            "it would be made in {}, and they also speak of {}, which is a folder in it. If the new one belongs in there, open {} first. Otherwise do this once more",
            quote(&s.window.title, 40), quote(&name, 40), quote(&name, 40)
        )
    })
}

/// A reply with the names of what it is about, and without their numbers.
fn without_refs(reply: &str) -> String {
    let parts = reply.split("\"r").map(|part| {
        let is_ref = part.starts_with(|c: char| c.is_ascii_digit());
        part.trim_start_matches(|c: char| is_ref && c.is_ascii_digit())
    });
    parts.collect::<Vec<_>>().join("\"r")
}

/// Whether a name is in none of the letters that most address books use.
fn is_in_other_letters(name: &str) -> bool {
    /// Where the letters begin that are not Latin.
    const OTHER: char = '\u{370}';
    let mut letters = name.chars().filter(|c| c.is_alphabetic()).peekable();
    letters.peek().is_some() && letters.all(|c| c >= OTHER)
}

/// Whether this is the address line of a letter, and nobody is called that in a window whose names are in Latin letters.
fn is_unknown_there(s: &Snapshot, r: Ref, name: &str) -> bool {
    let is_line = s
        .elements
        .iter()
        .any(|e| e.r == r && policy::is_address_line(e));
    let texts = || {
        s.elements
            .iter()
            .flat_map(|e| [Some(e.name.as_str()), e.value.as_deref()])
            .flatten()
    };
    is_line && !texts().any(|t| t.contains(name.trim()))
}

/// What a field holds, if it is a text of several lines or sentences and hardly any of it is in what is to replace it.
fn text_at_risk(s: &Snapshot, r: Ref, new: &str) -> Option<String> {
    const LONG: usize = 80;
    let e = s
        .elements
        .iter()
        .find(|e| e.r == r && e.multiline && !e.secure)?;
    let old = e.value.as_deref()?.trim();
    let is_long =
        old.lines().filter(|l| !l.trim().is_empty()).count() > 1 || old.chars().count() > LONG;
    let (was, is) = (telling(old), telling(new));
    let kept = was.iter().filter(|w| is.contains(*w)).count();
    (is_long && kept * 2 < was.len()).then(|| old.to_string())
}

/// The one thing of this name, if it is none that takes text, and what it is.
fn no_field(name: &str, s: &Snapshot) -> Option<(Ref, String)> {
    let r = named_exactly(name, false, s)?;
    let e = s.elements.iter().find(|e| e.r == r)?;
    if takes_text(e) {
        return None;
    }
    Some((r, target_of(&Step::Click { r }, s)?))
}

/// Whether a window has these words, in its title or anywhere in it.
pub(super) fn says(text: &str, s: &Snapshot) -> bool {
    let wanted = clean(text).to_lowercase();
    let has = |s: &str| clean(s).to_lowercase().contains(&wanted);
    let says = |e: &Element| has(&e.name) || (!e.secure && e.value.as_deref().is_some_and(has));
    has(&s.window.title) || s.elements.iter().any(says)
}

/// What an open menu or a form offers, for a model that looks for something else in it.
fn on_offer(s: &Snapshot) -> String {
    let items = s.elements.iter().filter(|e| e.role == "menuitem");
    // The menus of a page that draws itself stand in its toolbar all the time.
    let items = items.filter(|_| editor(s).is_none());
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

/// The keys that take away what is selected.
fn deletes(keys: &str) -> bool {
    let last = keys
        .rsplit('+')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    matches!(last.as_str(), "delete" | "backspace" | "forward_delete")
}

/// Whether a command takes something away that somebody only wanted in another place.
fn moves_to_the_wrong_place(asked: &str, command: &str) -> bool {
    asks_to_move(asked) && policy::takes_away(command) && !policy::asks_to_remove(asked)
}

fn slip_key(r: Ref, lost: &str) -> String {
    format!("slipped {r} {lost}")
}

/// The few entries that a list shows while something is searched for in the field above it. They may be called something
/// else than what was typed, as with "Trackpad" for "tracking". Empty if it shows everything or nothing.
fn brought_up(search: &Element, s: &Snapshot) -> Vec<String> {
    const FEW: usize = 5;
    let shown = prune(s.elements.iter());
    let same = shown.iter().filter(|x| {
        is_entry(&x.element.role) && search.group.is_some() && x.element.group == search.group
    });
    let same: Vec<String> = same.map(|x| line(x.element, x.label)).collect();
    if same.len() > FEW { Vec::new() } else { same }
}

/// Whether this is an entry of a list, or the field with its name inside of it.
fn is_entry_there(s: &Snapshot, r: Ref) -> bool {
    let is_row = s.elements.iter().any(|e| e.r == r && is_entry(&e.role));
    is_row || row_around(s, r).is_some()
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

/// What a quick command did, for the person.
fn told(command: &Command) -> String {
    match command {
        Command::Open(app) => say!("Opened {name}", name = app.name),
        Command::Key { label, .. } | Command::Menu { label, .. } | Command::Media { label, .. } => {
            crate::fastpath::told(label)
        }
        Command::Quit(Some(app)) => say!("Quit {name}", name = app.name),
        Command::Quit(None) => say!("Quit"),
        Command::Type(_) => say!("Typed it"),
        Command::Url(_) => say!("Opened the page"),
    }
}

/// The same for the model, whose prompt is English in every language.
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
        Step::Drag { r, to, .. } => format!("drag {r} to {to}"),
        Step::Select { r, .. } => format!("select in {r}"),
        Step::Slide { r, to } => format!("slide {r} to {to}"),
        Step::Hover { r } => format!("hover {r}"),
        Step::Menu { path } => format!("menu {}", quote(&path.join(" > "), 80)),
        Step::Media { action } => format!("media {action:?}"),
        Step::Open { app } => format!("open {}", quote(app, 40)),
        Step::OpenUrl { .. } => "open_url".into(),
        Step::Focus { w } => format!("focus {w}"),
        Step::WaitFor { .. } => "wait_for".into(),
        Step::Find { .. } => "find".into(),
        Step::Look { .. } => "look".into(),
        Step::Watch { .. } => "watch".into(),
        Step::Show { r, .. } => format!("show {r}"),
        Step::Ask { .. } => "ask".into(),
        Step::Done { .. } => "done".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_reads_what_was_meant_for_the_planner() {
        let missing = [
            "that this was taken back, which was done before the person changed their mind: Click “Thursday”",
            "the lamp (it was so before, or nothing shows that it changed)",
            "anything that has to do with the request",
        ]
        .map(String::from);
        assert_eq!(for_the_person(&missing).as_deref(), Some("the lamp"));
        assert_eq!(for_the_person(&missing[..1]), None);
    }
}
