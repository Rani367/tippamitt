//! Carries out one step: resolve the target again, look again, judge, tell or ask the person if that is called for, act,
//! and report what was read back.

use super::{
    CutShort, Session,
    ear::Awaits,
    input::{Decision, Interrupt},
};
use crate::days::today;
use crate::effects::{Already, Silence, brings_a_file, row_around};
use crate::forms::{has_times, is_misplaced};
use crate::grammar::takes_text;
use crate::journal::Event;
use crate::lesson;
use crate::made::{Again, Field, makes_new};
use crate::memory;
use crate::routine::{is_wait, waits};
use crate::snapshot::{editor, fingerprint, is_entry, is_undecided, is_unreadable, prune, quote};
use crate::witness::{self, Reach};
use crate::words::{is_name_of_a_place, is_unread, longer_than_said};
use crate::world::{blocking, joined};
use contract::{
    AppInfo, Button, ControlError, Effect, Input, MediaAction, Perceive, Rect, Ref, Snapshot, Step,
    Target, WindowInfo, WindowRef, say,
    ui::{Phase, UiEvent},
};
use policy::{Context as Facts, HeadsUp, Note, Permit, Unfit, Until, Verdict, normalise, shorten};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{sync::oneshot, time::sleep};

/// Marks that the model has been told once that the request is meant for later.
pub(super) const HAS_TO_WAIT: &str = "has to wait";

const LOCKED: &str = "The Mac is locked. Please unlock it.";

/// How often the person is told or asked again because the window kept changing under it.
const MAX_CARDS: u32 = 3;

/// What to do, before its target has been looked up.
#[expect(
    clippy::large_enum_variant,
    reason = "there is only ever one, and it is lent and never moved"
)]
pub(super) enum Plan {
    Step(Step),
    Fixed(Input),
}

pub(super) enum Ran {
    Effect {
        effect: Effect,
        /// The person was told or asked, so the rest has to wait for what came of it.
        was_announced: bool,
        /// Why no change could be seen, if that is no sign of failure.
        silence: Option<Silence>,
        /// What may have reached other people or cost money.
        out: Option<Note>,
        /// The window as it was just before.
        before: Arc<Snapshot>,
    },
    Declined,
    /// The person did this part.
    HandedOver,
    /// Something was in the way that only the person could remove. They have, and this is still to do.
    NotYet,
    /// In a lesson. The person did it, or only said so.
    Taught {
        seen: bool,
        before: Arc<Snapshot>,
    },
    /// In a lesson. The person went somewhere else.
    Strayed,
    Refused(String),
    /// Exactly this went out before in this task.
    IsOut,
    /// It has no place in this request. Nothing happened, and another way may be fine.
    Unfit(Unfit),
    /// Another window came to the front since the model last looked.
    Moved,
    Failed(ControlError),
}

impl Session {
    /// Run a blocking read off the async threads.
    pub(super) async fn read<T: Send + 'static>(
        &mut self,
        f: impl FnOnce(&dyn Perceive) -> Result<T, ControlError> + Send + 'static,
    ) -> Result<Result<T, ControlError>, Interrupt> {
        let perceive = self.world.perceive.clone();
        self.during(blocking(move || f(&*perceive)))
            .await
            .map(joined)
    }

    /// The window in front, for use while a task runs. A stop does not wait for a slow app.
    pub(super) async fn glance(
        &mut self,
    ) -> Result<Result<Arc<Snapshot>, ControlError>, Interrupt> {
        if let Some((app, window)) = self.sight.clone() {
            return self.glance_at(app, window).await;
        }
        loop {
            let front = match self.read(|p| p.frontmost()).await? {
                Ok(front) => front,
                Err(e) => return Ok(Err(e)),
            };
            if policy::is_lock_screen(&front) {
                self.wait_until_unlocked().await?;
                continue;
            }
            if !self.gate.may_read(&front) {
                return Ok(Ok(Arc::new(hidden(front))));
            }
            let deadline = self.config.pace.snapshot_deadline;
            match self.read(move |p| p.snapshot(deadline)).await? {
                Err(ControlError::ScreenLocked) => self.wait_until_unlocked().await?,
                snapshot => return Ok(or_bare(snapshot, front).map(|s| self.take_in(s))),
            }
        }
    }

    /// The Mac was locked over the work, or has slept. Nothing is there to see until the person is back.
    async fn wait_until_unlocked(&mut self) -> Result<(), Interrupt> {
        self.hand_over(LOCKED, Until::Entered).await
    }

    /// One window, wherever it is.
    pub(super) async fn glance_at(
        &mut self,
        app: AppInfo,
        window: WindowRef,
    ) -> Result<Result<Arc<Snapshot>, ControlError>, Interrupt> {
        if !self.gate.may_read(&app) {
            return Ok(Ok(Arc::new(hidden(app))));
        }
        let deadline = self.config.pace.snapshot_deadline;
        let snapshot = self.read(move |p| p.snapshot_of(window, deadline)).await?;
        Ok(snapshot.map(|s| self.take_in(s)))
    }

    /// `glance` for use between tasks, when there is nothing to interrupt.
    pub(super) async fn look_around(&mut self) -> Result<Arc<Snapshot>, ControlError> {
        let perceive = self.world.perceive.clone();
        let front = joined(blocking(move || perceive.frontmost()).await)?;
        if !self.gate.may_read(&front) {
            return Ok(Arc::new(hidden(front)));
        }
        let (perceive, deadline) = (
            self.world.perceive.clone(),
            self.config.pace.snapshot_deadline,
        );
        let snapshot = joined(blocking(move || perceive.snapshot(deadline)).await);
        or_bare(snapshot, front).map(|s| self.take_in(s))
    }

    /// The front app can change between asking for it and reading it, so check again. An app that
    /// must not be read leaves an empty window with only its name.
    pub(super) fn take_in(&mut self, snapshot: Snapshot) -> Arc<Snapshot> {
        let is_readable = self.gate.may_read(&snapshot.app);
        let snapshot = self.screened(snapshot);
        if is_readable {
            self.task.witness.see(&snapshot);
        }
        snapshot
    }

    /// Without what must stay private.
    pub(super) fn screened(&mut self, mut snapshot: Snapshot) -> Arc<Snapshot> {
        if !self.gate.may_read(&snapshot.app) {
            return Arc::new(hidden(snapshot.app));
        }
        policy::shield(&mut snapshot.elements);
        self.gate.observe(&snapshot.app, &snapshot.elements);
        Arc::new(snapshot)
    }

    /// Wait until an interrupted action has really ended. This can take seconds with a slow app,
    /// so it comes before looking and judging, and never between judging and acting.
    pub(super) async fn drain(&mut self) -> Result<(), Interrupt> {
        while let Some(mut draining) = self.draining.take() {
            match self.during(&mut draining).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => tracing::error!("cleaning up after the last action failed"),
                Err(interrupt) => {
                    // Interrupted again, which may have begun a clean-up of its own. Keep both.
                    let later = self.draining.take();
                    self.draining = Some(tokio::spawn(async move {
                        for cleanup in [Some(draining), later].into_iter().flatten() {
                            if cleanup.await.is_err() {
                                tracing::error!("cleaning up after the last action failed");
                            }
                        }
                    }));
                    return Err(interrupt);
                }
            }
        }
        self.book_what_was_cut_short().await
    }

    /// Look up the live target and the window around it. Nothing is ever redirected to a similar element, and a
    /// shortcut or menu choice goes to the app in this very window or nowhere.
    async fn aim(
        &mut self,
        plan: &Plan,
    ) -> Result<Result<(Input, Arc<Snapshot>), ControlError>, Interrupt> {
        let target = match plan {
            Plan::Step(step) => step.target(),
            Plan::Fixed(_) => None,
        };
        let target = match target {
            Some(r) => match self.read(move |p| p.resolve(r)).await? {
                Ok(t) => Some(t),
                Err(e) => return Ok(Err(e)),
            },
            None => None,
        };
        let elsewhere = match plan {
            Plan::Fixed(input) => ignores_window(input),
            Plan::Step(step) => matches!(
                step,
                Step::Open { .. } | Step::OpenUrl { .. } | Step::Focus { .. } | Step::Media { .. }
            ),
        };
        let screen = match self.glance().await? {
            Ok(s) => s,
            // Opening another app has nothing to do with the one in front, which macOS may keep to itself.
            Err(e @ ControlError::PermissionDenied { .. }) if elsewhere => {
                match self.read(|p| p.frontmost()).await? {
                    Ok(front) => Arc::new(hidden(front)),
                    Err(_) => return Ok(Err(e)),
                }
            }
            Err(e) => return Ok(Err(e)),
        };
        let input = match (plan, target) {
            (Plan::Step(Step::Drag { to, .. }), Some(from)) => {
                return self.aim_drag(from, *to, screen).await;
            }
            (Plan::Fixed(input), _) => Ok(input.clone()),
            (Plan::Step(step), target) => self.input_for(step.clone(), target, &screen.app),
        };
        Ok(input.map(|input| (input, screen)))
    }

    /// Both ends of a drag. What is picked up may be in a window that is not in front any more, and then that window is
    /// the one to judge by.
    async fn aim_drag(
        &mut self,
        from: Target,
        to: Ref,
        front: Arc<Snapshot>,
    ) -> Result<Result<(Input, Arc<Snapshot>), ControlError>, Interrupt> {
        let shows = |s: &Snapshot, r: Ref| s.elements.iter().any(|e| e.r == r);
        let to = match self.read(move |p| p.resolve(to)).await? {
            Ok(t) => t,
            Err(e) => return Ok(Err(e)),
        };
        let mut behind = None;
        let into = if shows(&front, to.r) {
            front.app.clone()
        } else {
            let r = to.r;
            match self.read(move |p| p.home_of(r)).await? {
                Ok((app, window)) => {
                    behind = (window != front.window.window).then(|| (app.clone(), window));
                    app
                }
                Err(e) => return Ok(Err(e)),
            }
        };
        let screen = if shows(&front, from.r) {
            front
        } else {
            let r = from.r;
            let (app, window) = match self.read(move |p| p.home_of(r)).await? {
                Ok(home) => home,
                Err(e) => return Ok(Err(e)),
            };
            if window == front.window.window {
                front
            } else {
                let source = match self.glance_at(app, window).await? {
                    Ok(s) => s,
                    Err(e) => return Ok(Err(e)),
                };
                // The last look before it lands is at the place that gains something, so that this can be told.
                self.glance().await?.ok();
                source
            }
        };
        if let Some((app, window)) = behind {
            self.glance_at(app, window).await?.ok();
        }
        Ok(Ok((Input::Drag { from, to, into }, screen)))
    }

    fn input_for(
        &self,
        step: Step,
        target: Option<Target>,
        front: &AppInfo,
    ) -> Result<Input, ControlError> {
        let click = |target, button, count| Input::Click {
            target,
            button,
            count,
        };
        Ok(match (step, target) {
            (Step::Click { .. }, Some(t)) => click(t, Button::Left, 1),
            (Step::DoubleClick { .. }, Some(t)) => click(t, Button::Left, 2),
            (Step::RightClick { .. }, Some(t)) => click(t, Button::Right, 1),
            (Step::Type { text, mode, .. }, Some(target)) => Input::Type { target, text, mode },
            (Step::Scroll { dir, .. }, Some(target)) => Input::Scroll { target, dir },
            (Step::Select { text, .. }, Some(target)) => Input::Select { target, text },
            (Step::Slide { to, .. }, Some(target)) => Input::Slide { target, to },
            (Step::Hover { .. }, Some(target)) => Input::Hover { target },
            (Step::Key { keys }, _) => Input::Key {
                app: front.clone(),
                keys,
            },
            (Step::Menu { path }, _) => Input::Menu {
                app: front.clone(),
                path,
            },
            (Step::Media { action }, _) => Input::Media { action },
            (Step::OpenUrl { url }, _) => Input::OpenUrl { url },
            (Step::Focus { w }, _) => Input::FocusWindow { window: w },
            (Step::Open { app }, _) => Input::OpenApp {
                bundle_id: self.find_app(&app)?,
            },
            (other, _) => {
                return Err(ControlError::Failed {
                    message: format!("{other:?} is not an action"),
                });
            }
        })
    }

    pub(super) fn find_app(&self, name: &str) -> Result<String, ControlError> {
        let wanted = name.trim().to_lowercase();
        let named =
            |a: &&AppInfo| a.name.to_lowercase() == wanted || a.bundle_id.to_lowercase() == wanted;
        if let Some(a) = self.apps.iter().find(named) {
            return Ok(a.bundle_id.clone());
        }
        let partly: Vec<&AppInfo> = self
            .apps
            .iter()
            .filter(|a| !wanted.is_empty() && a.name.to_lowercase().contains(&wanted))
            .collect();
        match partly.as_slice() {
            [one] => Ok(one.bundle_id.clone()),
            [] => Err(ControlError::NotFound {
                what: format!("an app called {}", shorten(name, 40)),
            }),
            many => {
                let names: Vec<&str> = many.iter().take(5).map(|a| a.name.as_str()).collect();
                Err(ControlError::NotFound {
                    what: format!(
                        "one app called {}. There are: {}",
                        shorten(name, 40),
                        names.join(", ")
                    ),
                })
            }
        }
    }

    /// Whether something final is about to happen although the person named a moment for it and nobody has waited. Said
    /// once, because "Tom is free when I arrive" can also be a part of a letter.
    fn may_be_too_early(&mut self) -> bool {
        waits(&self.task.words.join(". "))
            && !self.task.record.acts.iter().any(is_wait)
            && self.task.mistakes.insert(HAS_TO_WAIT.into())
    }

    /// What the person and the check see for a step. What has no name of its own and is out of view keeps the one under which
    /// a search has found it.
    fn label_of(&self, input: &Input, screen: &Snapshot) -> String {
        let mut shown = as_shown(input, screen);
        if let Input::Click { target, .. } | Input::Drag { from: target, .. } = &mut shown
            && target.name.trim().is_empty()
            && let Some(name) = self.task.found_names.get(&target.r)
        {
            target.name.clone_from(name);
            return label(&shown, &self.apps);
        }
        match input {
            Input::Type { .. } => label(&shown, &self.apps),
            _ => self.label_in(input, screen),
        }
    }

    /// Text that would make something twice, take the name of something that was there before, or put a day where a name
    /// belongs. Mostly said once, because whoever means it does it again. The name of what is the person's stays.
    fn is_slip(&mut self, input: &Input, screen: &Snapshot) -> Option<String> {
        let Input::Type { target, text, .. } = input else {
            return None;
        };
        let request = self.task.words.join(". ");
        let field = Field::of(screen, target.r)?;
        let app = &screen.app.name;
        let made = &self.task.witness.made;
        if let Some(theirs) = made.renames_theirs(app, &field, text, &request) {
            let theirs = quote(&theirs, 60);
            if made.has_any() || policy::asks_to_create(&request) {
                return Some(format!(
                    "this is the name of {theirs}, which was there before and which they did not speak of. What is new has fields of its own. Open that, or make it first"
                ));
            }
            // Nobody spoke of anything new that it could be mixed up with, so they may want just this.
            if self.task.mistakes.insert("their name".into()) {
                return Some(format!(
                    "this is the name of {theirs}, which was there before and which they did not speak of. If they do want this one to have another name, do it again"
                ));
            }
        }
        let shown = quote(text.lines().next().unwrap_or_default(), 60);
        let (kind, why) = if let Some(why) = is_misplaced(target.r, text, &request, screen, today())
        {
            ("misplaced", why)
        } else if let Some(why) = made
            .begins(app, &field)
            .then(|| is_for_a_place(text, &request, made.called_for_by(app)?, screen))
            .flatten()
        {
            ("a place", why)
        } else if let Some(said) =
            longer_than_said(text, &request).filter(|_| field.is_name() && has_times(screen))
        {
            (
                "longer",
                format!(
                    "they want it to be called {} and no more. A place, a day and a time go into fields of their own",
                    quote(&said, 60)
                ),
            )
        } else if made.begins(app, &field) && is_unread(text, &request) {
            (
                "unread",
                format!(
                    "{shown} is only their word for what they were told. Open the place where it was said, read it, and write down what it says"
                ),
            )
        } else {
            match self
                .task
                .witness
                .would_repeat(screen, &field, text, &request)?
            {
                Again::Elsewhere {
                    is_better_here: true,
                    ..
                } => return None,
                Again::Here => (
                    "again",
                    format!(
                        "you have made {shown} in this task already, and it is in this very list. Do not make a second one. Leave this with escape, take away what is empty, and go on with the one that is there"
                    ),
                ),
                Again::Elsewhere { title, .. } => (
                    "again",
                    format!(
                        "you have made {shown} in this task already. It is in {}. Leave this with escape, open that place, and complete what is there instead of making it once more",
                        quote(&title, 60)
                    ),
                ),
            }
        };
        let is_crowd = kind == "again" && made.is_crowd(app, text);
        let is_first = self
            .task
            .mistakes
            .insert(format!("{kind} {}", normalise(text)));
        (is_first || is_crowd).then_some(why)
    }

    /// What the person wants in all their mails and is not in this one. Said once. Only what can be looked for counts,
    /// such as the words to sign with.
    fn is_unheeded(&mut self, input: &Input, screen: &Snapshot) -> Option<String> {
        // An order in a shop is no mail, and nobody signs it.
        let is_letter = screen.elements.iter().any(policy::is_address_line);
        if !is_letter || matches!(input, Input::OpenApp { .. } | Input::Drag { .. }) {
            return None;
        }
        let memory = self.world.shelf.memory();
        let typed = self.task.witness.typed();
        let (wish, words) = memory::to_sign_with(&memory.instructions)?;
        let has_it = normalise(&typed).contains(&normalise(&words));
        if typed.is_empty() || has_it || !self.task.mistakes.insert("unheeded".into()) {
            return None;
        }
        Some(format!(
            "the person wants {} in every mail, and this one has no {}. Put it below your text, and then send it",
            quote(&wish, 160),
            quote(&words, 80)
        ))
    }

    /// Do one thing, with every check on the way. `expected` is the window the model was shown.
    pub(super) async fn carry_out(
        &mut self,
        plan: &Plan,
        expected: Option<WindowRef>,
    ) -> Result<Ran, Interrupt> {
        self.drain().await?;
        self.hear_before_acting().await?;
        for _ in 0..MAX_CARDS {
            let (input, screen) = match self.aim(plan).await? {
                Ok(found) => found,
                Err(e) => return self.no_access(e).await,
            };
            if expected.is_some_and(|w| w != screen.window.window) && !ignores_window(&input) {
                return Ok(Ran::Moved);
            }
            let app = match self.app_for(&input, &screen).await? {
                Ok(a) => a,
                Err(e) => return Ok(Ran::Failed(e)),
            };
            let receiver = match self.receiver(&input, &screen).await? {
                Ok(r) => r,
                Err(e) => return Ok(Ran::Failed(e)),
            };
            let facts = Facts {
                app: &app,
                rule: self.gate.rule_for(&app.bundle_id),
                snapshot: &screen,
                receiver: receiver.as_ref(),
            };
            if let Some(why) = self.is_slip(&input, &screen) {
                return Ok(Ran::Unfit(Unfit::Early(why)));
            }
            // What Tip has made himself in this task he may take away again.
            self.gate.is_from_us(self.task.witness.picked_own(&screen));
            let mut verdict = self.gate.judge(input.clone(), &facts, self.epoch);
            if self.partial.running && !matches!(verdict, Verdict::Allow(_)) {
                // The person is still speaking. Their final words bring us back here.
                return Ok(Ran::Refused("this needs the whole sentence".into()));
            }
            if self.task.lesson.is_on
                && lesson::can_be_shown(&input)
                && let Some(goes_out) = self.leave_to_them(&mut verdict)
            {
                return self.teach(&input, &screen, goes_out).await;
            }
            let card = match verdict {
                Verdict::Allow(permit) => {
                    return self.execute(permit, &input, screen, false).await;
                }
                Verdict::Refuse { reason } => {
                    self.note(
                        Event::Refused,
                        &format!("{}: {reason}", label(&input, &self.apps)),
                    );
                    return Ok(Ran::Refused(reason));
                }
                Verdict::IsOut => return Ok(Ran::IsOut),
                Verdict::Unfit(unfit) => {
                    let what = label(&input, &self.apps);
                    self.note(Event::Refused, &format!("{what}: {}", unfit.reason()));
                    return Ok(Ran::Unfit(unfit));
                }
                Verdict::HandOff { reason, until } => {
                    self.mark_what_is_theirs(&screen);
                    self.hand_over(&reason, until).await?;
                    return Ok(Ran::HandedOver);
                }
                Verdict::HeadsUp(h) if self.may_be_too_early() => {
                    self.gate.decline(&h.id);
                    return Ok(Ran::Unfit(Unfit::Early(
                        "they said when it is to be done. If that is still to come, use watch first, with go_on. If it has happened already, or is only part of what they want to say, do this once more"
                            .into(),
                    )));
                }
                Verdict::HeadsUp(h) if let Some(why) = self.is_unheeded(&input, &screen) => {
                    self.gate.decline(&h.id);
                    return Ok(Ran::Unfit(Unfit::Early(why)));
                }
                Verdict::HeadsUp(h) => {
                    let line = format!("{} {}", h.verb, h.target);
                    // Two photos can be liked, and one answer is one answer.
                    let is_letter = policy::asks_to_reach_others(&self.task.words.join(". "));
                    let is_again = is_letter && self.task.announced.contains(&line);
                    if is_again && self.task.mistakes.insert("once more".into()) {
                        self.gate.decline(&h.id);
                        return Ok(Ran::Unfit(Unfit::Early(format!(
                            "this would be the second time: {}. Do it again only if they asked for two of them",
                            quote(&line, 120)
                        ))));
                    }
                    match self.warn_and_act(h, plan, &app).await {
                        Ok(None) => continue,
                        Ok(Some(ran)) => {
                            if matches!(ran, Ran::Effect { .. }) {
                                self.task.announced.insert(line);
                            }
                            return Ok(ran);
                        }
                        Err(interrupt) => {
                            if let Some(cut) = &mut self.task.cut_short {
                                cut.line = Some(line);
                            }
                            return Err(interrupt);
                        }
                    }
                }
                Verdict::Ask(card) => card,
            };
            let id = card.id.clone();
            if let Decision::Declined = self.decide(card).await? {
                let label = label(&input, &self.apps);
                self.task.witness.declined(&label);
                return Ok(Ran::Declined);
            }
            if let Some(ran) = self.act_as_told(&id, plan, &app).await? {
                return Ok(ran);
            }
        }
        Ok(Ran::Refused(
            "the window kept changing before this could be done".into(),
        ))
    }

    /// The same, and once more if the person had to clear the way for it first.
    pub(super) async fn carry_through(
        &mut self,
        plan: &Plan,
        expected: Option<WindowRef>,
    ) -> Result<Ran, Interrupt> {
        match self.carry_out(plan, expected).await? {
            Ran::NotYet => self.carry_out(plan, expected).await,
            ran => Ok(ran),
        }
    }

    /// Say what is about to happen, and do it unless the person objects. `None` if it is something else by then.
    async fn warn_and_act(
        &mut self,
        h: HeadsUp,
        plan: &Plan,
        app: &AppInfo,
    ) -> Result<Option<Ran>, Interrupt> {
        let id = h.id.clone();
        self.note(
            Event::Notice,
            &format!("{} {} in {}", h.verb, h.target, h.app),
        );
        // Before the event, because the person's hand counts as an objection from this phase on.
        self.phase(Phase::Driving);
        let time = self.config.pace.heads_up;
        self.send(UiEvent::HeadsUp {
            id: h.id,
            verb: h.verb,
            target: h.target,
            app: h.app,
            seconds: time.as_secs_f32(),
        });
        if let Some(objection) = self.count_down(time).await {
            self.gate.decline(&id);
            self.end_heads_up(id, false);
            return Err(objection);
        }
        self.act_as_told(&id, plan, app).await
    }

    /// Waits this long for them to object. What somebody is just saying may still become a "no".
    pub(super) async fn count_down(&mut self, time: Duration) -> Option<Interrupt> {
        let began = Instant::now();
        let objection = self
            .during_which(Awaits::Objection, sleep(time))
            .await
            .err();
        self.task.waited += began.elapsed();
        match objection {
            None => self.hear_before_acting().await.err(),
            objection => objection,
        }
    }

    fn end_heads_up(&self, id: String, went_ahead: bool) {
        let word = if went_ahead {
            "went ahead"
        } else {
            "called off"
        };
        self.note(Event::Notice, word);
        self.send(UiEvent::HeadsUpOver { id, went_ahead });
    }

    /// Look at everything again, and do what the person was told if it is still that. `None` if it has changed.
    async fn act_as_told(
        &mut self,
        id: &str,
        plan: &Plan,
        app: &AppInfo,
    ) -> Result<Option<Ran>, Interrupt> {
        let is_heads_up = self.gate.is_heads_up(id);
        let result = self.permit_again(id, plan, app).await;
        if is_heads_up {
            self.end_heads_up(id.into(), matches!(result, Ok(Ok(Some(_)))));
        }
        match result? {
            Ok(Some((permit, live, now))) => self.execute(permit, &live, now, true).await.map(Some),
            Ok(None) => Ok(None),
            Err(e) => self.no_access(e).await.map(Some),
        }
    }

    async fn permit_again(
        &mut self,
        id: &str,
        plan: &Plan,
        app: &AppInfo,
    ) -> Result<Result<Option<(Permit, Input, Arc<Snapshot>)>, ControlError>, Interrupt> {
        let (live, now) = match self.aim(plan).await? {
            Ok(found) => found,
            Err(e) => return Ok(Err(e)),
        };
        let receiver = match self.receiver(&live, &now).await? {
            Ok(r) => r,
            Err(e) => return Ok(Err(e)),
        };
        let facts = Facts {
            app,
            rule: self.gate.rule_for(&app.bundle_id),
            snapshot: &now,
            receiver: receiver.as_ref(),
        };
        let permit = self.gate.approve_live(id, &live, &facts, self.epoch);
        Ok(Ok(match permit {
            Ok(permit) => Some((permit, live, now)),
            Err(e) => {
                self.note(Event::Approval, &e.to_string());
                None
            }
        }))
    }
    /// The app an input is aimed at. Focusing a window can aim at one that is not in front.
    async fn app_for(
        &mut self,
        input: &Input,
        screen: &Snapshot,
    ) -> Result<Result<AppInfo, ControlError>, Interrupt> {
        let Input::FocusWindow { window } = input else {
            return Ok(Ok(screen.app.clone()));
        };
        let window = *window;
        let found = self.read(|p| p.windows()).await?.and_then(|all| {
            all.into_iter()
                .find(|(_, w)| w.window == window)
                .map(|(a, _)| a)
                .ok_or(ControlError::NotFound {
                    what: format!("window {window}"),
                })
        });
        Ok(found)
    }

    /// The app that something is dropped on, or that would open the address an input hands over. Its rule counts as well.
    async fn receiver(
        &mut self,
        input: &Input,
        screen: &Snapshot,
    ) -> Result<Result<Option<AppInfo>, ControlError>, Interrupt> {
        if let Input::Drag { into, .. } = input {
            return Ok(Ok(Some(into.clone())));
        }
        let Some(url) = policy::leads_to(input, &screen.app, screen) else {
            return Ok(Ok(None));
        };
        let found = self.read(move |p| p.app_for_url(&url)).await?;
        Ok(match (found, input) {
            (Ok(app), _) => Ok(Some(app)),
            (Err(e), Input::OpenUrl { .. }) => Err(e),
            // A link that no app opens does nothing outside its own app.
            (Err(_), _) => Ok(None),
        })
    }

    /// What the person has cut short by speaking may have landed all the same. Then it counts like everything else, or it
    /// would be done a second time.
    async fn book_what_was_cut_short(&mut self) -> Result<(), Interrupt> {
        let Some(cut) = &self.task.cut_short else {
            return Ok(());
        };
        let was_open = is_undecided(&cut.screen);
        // Something that asks first is not out yet.
        let now = if cut.note.goes_out && !was_open {
            self.glance().await?.ok()
        } else {
            None
        };
        let is_open = now.is_some_and(|now| is_undecided(&now));
        let Some(mut cut) = self.task.cut_short.take() else {
            return Ok(());
        };
        let effect = match cut.effect.try_recv() {
            Ok(effect) if effect != Effect::NoVisibleChange => effect,
            _ => return Ok(()),
        };
        let (Ok(effect), silence) = weigh(Ok(effect), &cut.input, &cut.screen) else {
            return Ok(());
        };
        if cut.note.goes_out && !(is_open && effect == Effect::Unknown) {
            self.gate.went_out(&cut.screen.app, cut.note.clone());
        }
        self.task.announced.extend(cut.line);
        self.book(
            &cut.input,
            cut.screen,
            effect,
            silence,
            cut.note,
            cut.was_announced,
        );
        Ok(())
    }

    /// Some obstacles only the person can remove.
    async fn no_access(&mut self, e: ControlError) -> Result<Ran, Interrupt> {
        // Each of them ends with the person typing, or with an app that lets go of the keyboard.
        let reason = match e {
            ControlError::SecureInput => "A protected field or system prompt is in front.",
            ControlError::SecureEntryByOtherApp => {
                "An app has secure keyboard entry switched on, which blocks all typing. Finish what you were entering there, or switch it off in that app's menu."
            }
            ControlError::ScreenLocked => LOCKED,
            e => return Ok(Ran::Failed(e)),
        };
        self.hand_over(reason, Until::Entered).await?;
        Ok(Ran::NotYet)
    }

    async fn execute(
        &mut self,
        permit: Permit,
        input: &Input,
        screen: Arc<Snapshot>,
        was_announced: bool,
    ) -> Result<Ran, Interrupt> {
        let mut label = self.label_of(input, &screen);
        let note = permit.note().clone();
        self.check_guard()?;
        // A drawing belongs to what was asked before. A click behind other windows leaves it alone.
        if !self.task.lesson.is_on && self.sight.is_none() {
            self.clear_drawing();
        }
        // A text that arrives in pieces is one step for whoever watches.
        let known = self.writing.as_ref().and_then(|w| w.index);
        if known.is_none() || self.phase != Phase::Driving {
            self.phase(Phase::Driving);
        }
        let index = known.unwrap_or(self.task.steps + 1);
        if let Some(writing) = &mut self.writing {
            writing.index = Some(index);
            label.clone_from(&writing.label);
        }
        let is_more = known.is_some();
        self.task.steps = self.task.steps.max(index);
        // Said again for each piece, because only what follows an aim is held back until the pointer has arrived.
        self.send(UiEvent::Step {
            index,
            label: label.clone(),
            ok: None,
        });
        if let Some((at, frame)) = aim_point(input).filter(|_| !is_more) {
            self.send(UiEvent::Aim {
                label: label.clone(),
                at,
                frame,
                to: match input {
                    Input::Drag { to, .. } => aim_at(to).map(|(p, _)| p),
                    _ => None,
                },
            });
        }
        let started = Instant::now();
        let execute = self.world.execute.clone();
        let mut running = blocking(move || execute.execute(permit));
        let result = match self.during(&mut running).await {
            Ok(r) => joined(r),
            Err(i) => {
                let (tell, effect) = oneshot::channel();
                self.release(Some((running, tell)));
                // Of a text that is being written, what has arrived is known already.
                if self.writing.is_none() {
                    self.task.cut_short = Some(CutShort {
                        input: input.clone(),
                        screen,
                        note,
                        was_announced,
                        line: None,
                        effect,
                    });
                }
                self.note(
                    Event::Interrupted,
                    &format!("{label}: cut short, it may have happened"),
                );
                return Err(i);
            }
        };
        let (result, silence) = weigh(result, input, &screen);
        let ok =
            matches!(result, Ok(Effect::Confirmed { .. } | Effect::Unknown)) || silence.is_some();
        if !is_more {
            self.send(UiEvent::Landed { ok });
        }
        if self.writing.is_none() || !ok {
            self.send(UiEvent::Step {
                index,
                label: label.clone(),
                ok: Some(ok),
            });
        }
        self.note(
            Event::Step,
            &format!(
                "{label}: {} ({} ms)",
                outcome_word(&result),
                started.elapsed().as_millis()
            ),
        );
        match result {
            Ok(effect) => Ok(self.book(input, screen, effect, silence, note, was_announced)),
            Err(ControlError::UserTakeover) => Err(self.hold("the person took over")),
            Err(ControlError::Cancelled) => Err(self.halt()),
            Err(e) => self.no_access(e).await,
        }
    }

    /// Write down what landed, for the proof at the end, against going in circles, and for doing it again.
    pub(super) fn book(
        &mut self,
        input: &Input,
        screen: Arc<Snapshot>,
        effect: Effect,
        silence: Option<Silence>,
        note: Note,
        was_announced: bool,
    ) -> Ran {
        let label = match &self.writing {
            Some(writing) => writing.label.clone(),
            None => self.label_of(input, &screen),
        };
        if let Input::Type { target, text, .. } = input
            && target.role == "editor"
        {
            self.task.drawn_text.push_str(text);
        }
        if effect != Effect::NoVisibleChange || silence.is_some() {
            self.record(input, &screen);
        }
        let (action, print) = (action_key(input), fingerprint(&screen));
        if effect == Effect::NoVisibleChange && silence.is_none() {
            self.task.dead_end = Some(label.clone());
        }
        match silence {
            Some(Silence::Already(_)) => self.task.loops.was_so_already(&action, print),
            // Pressing it again may well make sense, as with the arrows.
            Some(Silence::Quiet) => {}
            // In a page that draws itself no text ever changes, so nothing would make it fit again.
            Some(Silence::OutOfSight) if editor(&screen).is_some() => {}
            Some(Silence::OutOfSight) | None => self.task.loops.acted(&action, &effect, print),
        }
        let sent = note.goes_out;
        let out = sent.then(|| note.clone());
        let details = note.details.into_iter().filter(|_| sent || was_announced);
        let details = details.map(|(k, v)| format!("{k} {v}"));
        self.task.witness.landed(witness::Input {
            label: &label,
            said: typed(input).into_iter().chain(details).collect(),
            line: line_typed(input, &screen),
            sent,
            effect: &effect,
            reach: reach(input, &screen),
            field: field_typed(input, &screen),
            leaves: leaves(input, &screen),
            brings_a_file: silence == Some(Silence::Quiet) && matches!(input, Input::Click { .. }),
            beside: beside(input, &screen),
        });
        Ran::Effect {
            effect,
            was_announced,
            silence,
            out,
            before: screen,
        }
    }

    fn label_in(&self, input: &Input, screen: &Snapshot) -> String {
        match input {
            Input::Click { .. }
            | Input::Drag { .. }
            | Input::Slide { .. }
            | Input::Select { .. } => label(&as_shown(input, screen), &self.apps),
            _ => label(input, &self.apps),
        }
    }

    /// The person did it with their own hands, in a lesson.
    pub(super) fn book_theirs(&mut self, input: &Input, screen: &Snapshot, sent: bool) {
        self.task.witness.landed(witness::Input {
            label: &self.label_of(input, screen),
            said: typed(input).into_iter().collect(),
            line: line_typed(input, screen),
            sent,
            effect: &Effect::Confirmed {
                detail: "the person did it".into(),
            },
            reach: reach(input, screen),
            field: field_typed(input, screen),
            leaves: leaves(input, screen),
            brings_a_file: false,
            beside: beside(input, screen),
        });
    }

    /// The person does this part. No window is read or captured until they are done, which macOS tells us, or they do.
    pub(super) async fn hand_over(&mut self, reason: &str, until: Until) -> Result<(), Interrupt> {
        self.note(Event::HandOff, reason);
        let id = self.next_id("h");
        self.phase(Phase::Yielded);
        self.send(UiEvent::HandOff {
            id,
            reason: reason.into(),
        });
        let done = self.wait_for_person_until(until).await;
        if self.task.lesson.is_on {
            self.clear_drawing();
        }
        done?;
        self.renew()
    }

    /// Whether the loop breaker forbids this step on the current screen.
    pub(super) fn blocked(&self, step: &Step) -> Option<&'static str> {
        let screen = self.shown.as_deref().map(fingerprint).unwrap_or_default();
        self.task.loops.blocked(&step_key(step), screen)
    }
}

/// What an answer of the executor is worth. No change that can be read is no news where nothing can be read.
pub(super) fn weigh(
    result: Result<Effect, ControlError>,
    input: &Input,
    screen: &Snapshot,
) -> (Result<Effect, ControlError>, Option<Silence>) {
    let effect = result.as_ref().ok();
    let silence = effect.and_then(|effect| silence_of(effect, input, screen));
    match silence {
        Some(Silence::OutOfSight) => (Ok(Effect::Unknown), silence),
        // It may well have brought the file, so it counts as something that was done.
        Some(Silence::Quiet) if matches!(input, Input::Click { .. }) => {
            (Ok(Effect::Unknown), silence)
        }
        _ => (result, silence),
    }
}

/// Accessibility cannot see what this input is aimed at, so its silence says nothing about success.
fn is_out_of_sight(input: &Input, screen: &Snapshot) -> bool {
    let is_drawn = |t: &Target| {
        t.role == "editor" || (t.point.is_some() && (!t.confirmed_name || t.role == "text"))
    };
    // A key goes to the caret, and a command of a toolbar or a menu changes the text around it.
    let is_in_drawing = match input {
        Input::Key { .. } => {
            let caret = editor(screen).filter(|e| screen.focus == Some(e.r) || e.states.focused);
            caret.is_some()
        }
        Input::Menu { .. } => editor(screen).is_some(),
        Input::Click { target, .. } => editor(screen).is_some() && target.role != "field",
        // Neither what is carried about in a picture nor what is marked in it can be read.
        Input::Drag { from, to, .. } => {
            to.role == "editor" || (editor(screen).is_some() && from.point.is_some())
        }
        Input::Select { target, .. } => target.role == "editor",
        _ => false,
    };
    match input {
        _ if is_in_drawing => true,
        Input::Click { target, .. } | Input::Type { target, .. } if is_drawn(target) => true,
        Input::Click { .. } | Input::Type { .. } | Input::Key { .. } | Input::Menu { .. } => {
            is_unreadable(screen)
        }
        _ => false,
    }
}

/// Why an input shows no change, where that is as it should be.
fn silence_of(effect: &Effect, input: &Input, screen: &Snapshot) -> Option<Silence> {
    if let Some(already) = was_so(input, screen)
        // A field that has the keyboard reports so after every click.
        && (*effect == Effect::NoVisibleChange || already == Already::Focused)
    {
        return Some(Silence::Already(already));
    }
    // Of what is typed into a page that draws itself, "unknown" is all that anybody can say.
    let is_typed = match input {
        Input::Type { target, .. } => target.role == "editor",
        Input::Key { .. } => editor(screen).is_some() && is_out_of_sight(input, screen),
        _ => false,
    };
    if *effect == Effect::Unknown && is_typed {
        return Some(Silence::OutOfSight);
    }
    if *effect != Effect::NoVisibleChange {
        return None;
    }
    if is_out_of_sight(input, screen) {
        Some(Silence::OutOfSight)
    } else {
        is_quiet(input, screen).then_some(Silence::Quiet)
    }
}

/// What a single click brings about, if it is so before the click.
fn was_so(input: &Input, screen: &Snapshot) -> Option<Already> {
    let Input::Click {
        target,
        button: Button::Left,
        count: 0 | 1,
    } = input
    else {
        return None;
    };
    let e = screen.elements.iter().find(|e| e.r == target.r)?;
    // The name of a file is a field inside its row, and a click on it selects the row. A button in a row does more.
    let row = row_around(screen, e.r).filter(|_| matches!(e.role.as_str(), "field" | "text"));
    if e.states.selected || row.is_some_and(|row| row.states.selected) {
        Some(Already::Selected)
    } else if takes_text(e) && (e.states.focused || screen.focus == Some(e.r)) {
        Some(Already::Focused)
    } else {
        (e.role == "radio" && e.states.checked == Some(true)).then_some(Already::On)
    }
}

/// Copying and pointing show nothing anywhere, and neither does moving or selecting inside the text of a field.
fn is_quiet(input: &Input, screen: &Snapshot) -> bool {
    if matches!(input, Input::Select { .. } | Input::Hover { .. }) {
        return true;
    }
    if let Input::Click { target, .. } = input {
        let is_button = matches!(target.role.as_str(), "button" | "link" | "menuitem");
        return is_button && target.confirmed_name && brings_a_file(&target.name);
    }
    let Input::Key { keys, .. } = input else {
        return false;
    };
    let keys = keys.to_lowercase();
    let last = keys.rsplit('+').next().unwrap_or_default();
    let has_text = |r: Ref| {
        let mut all = screen.elements.iter();
        all.any(|e| e.r == r && takes_text(e))
    };
    let moves = matches!(last, "left" | "right" | "up" | "down" | "home" | "end");
    keys == "cmd+c" || ((moves || keys == "cmd+a") && screen.focus.is_some_and(has_text))
}

/// What was typed into a field of one line, which mostly has to be confirmed before it counts.
fn line_typed(input: &Input, screen: &Snapshot) -> Option<String> {
    let Input::Type { target, text, .. } = input else {
        return None;
    };
    let mut all = screen.elements.iter();
    let is_long = all.any(|e| e.r == target.r && e.multiline);
    (!is_long).then(|| text.clone())
}

/// Why this name does not belong to an entry, if they gave it to a list or a folder that has a button of its own here. `by`
/// is what was pressed for the entry.
fn is_for_a_place(name: &str, request: &str, by: &str, s: &Snapshot) -> Option<String> {
    let kind = is_name_of_a_place(name, request)?;
    let names_kind = |label: &str| normalise(label).split(' ').any(|w| w == kind);
    let has_shortcut_of_its_own = by.starts_with("cmd ") && by != "cmd n";
    if names_kind(by) || has_shortcut_of_its_own {
        return None;
    }
    let mut all = s.elements.iter().filter(|e| !e.states.disabled);
    let button = all.find(|e| e.role == "button" && makes_new(&e.name) && names_kind(&e.name))?;
    Some(format!(
        "{} is the name they gave to a {kind}, and this is only an entry in the one that is open. Leave this with escape, take away what is empty, and then click {} {}, which makes a {kind}",
        quote(name, 60),
        button.r,
        quote(&button.name, 40)
    ))
}

/// The field that text goes into, as it is before.
fn field_typed(input: &Input, screen: &Snapshot) -> Option<Field> {
    match input {
        Input::Type { target, mode, .. } => Some(Field {
            is_added_to: *mode == contract::TypeMode::Insert,
            ..Field::of(screen, target.r)?
        }),
        _ => None,
    }
}

/// What the control that was pressed belongs to, if its name alone does not tell.
pub(super) fn beside(input: &Input, screen: &Snapshot) -> Option<String> {
    let Input::Click { target, .. } = input else {
        return None;
    };
    let mut twins = screen
        .elements
        .iter()
        .filter(|e| e.role == target.role && e.name == target.name);
    twins.nth(1)?;
    policy::place_of(&screen.elements, target.r).map(|p| p.words)
}

/// Whether an input goes on to something else, so that nothing that was begun here gets its name any more.
fn leaves(input: &Input, screen: &Snapshot) -> bool {
    match input {
        Input::OpenApp { .. } | Input::OpenUrl { .. } | Input::FocusWindow { .. } => true,
        Input::Click { target, .. } => {
            is_entry(&target.role) || row_around(screen, target.r).is_some()
        }
        _ => false,
    }
}

fn typed(input: &Input) -> Option<String> {
    match input {
        Input::Type { text, .. } => Some(text.clone()),
        Input::OpenUrl { url } => Some(url.clone()),
        _ => None,
    }
}

fn reach(input: &Input, screen: &Snapshot) -> Reach {
    let finds_in = |r: Option<Ref>| {
        let mut all = screen.elements.iter();
        r.is_some_and(|r| all.any(|e| e.r == r && policy::finds(e)))
    };
    match input {
        Input::Scroll { .. } => Reach::Scrolls,
        Input::Key { keys, .. } => {
            let last = keys.rsplit('+').next().unwrap_or_default().to_lowercase();
            match last.as_str() {
                "page_down" | "page_up" | "pagedown" | "pageup" | "home" | "end" => Reach::Scrolls,
                "up" | "down" | "left" | "right" | "tab" | "escape" => Reach::Looks,
                _ if matches!(
                    keys.to_lowercase().as_str(),
                    "cmd+f" | "cmd+l" | "cmd+c" | "cmd+a"
                ) =>
                {
                    Reach::Looks
                }
                _ if finds_in(screen.focus) => Reach::Finds,
                _ => Reach::Acts,
            }
        }
        Input::OpenApp { .. } | Input::OpenUrl { .. } | Input::FocusWindow { .. } => Reach::Looks,
        Input::Click {
            button: Button::Right,
            ..
        } => Reach::Looks,
        Input::Click { target, .. } => match target.role.as_str() {
            "link" => Reach::Follows,
            "row" | "cell" | "tab" | "listitem" | "treeitem" | "text" | "heading" | "field"
            | "textarea" | "searchfield" => Reach::Looks,
            _ if target.confirmed_name && policy::only_moves_about(&target.name) => Reach::Finds,
            _ => Reach::Acts,
        },
        Input::Type { target, .. } if finds_in(Some(target.r)) => Reach::Finds,
        Input::Select { .. } | Input::Hover { .. } => Reach::Looks,
        Input::Type { .. }
        | Input::Drag { .. }
        | Input::Slide { .. }
        | Input::Menu { .. }
        | Input::Media { .. } => Reach::Acts,
    }
}

fn hidden(app: AppInfo) -> Snapshot {
    empty(app, "private, not readable")
}

/// An app without a window is nothing unusual on a Mac. Its menus and shortcuts work, and mostly open one.
fn or_bare(
    snapshot: Result<Snapshot, ControlError>,
    front: AppInfo,
) -> Result<Snapshot, ControlError> {
    match snapshot {
        Err(ControlError::NotFound { .. }) => Ok(empty(front, "no window is open")),
        other => other,
    }
}

fn empty(app: AppInfo, title: &str) -> Snapshot {
    Snapshot {
        id: 0,
        app,
        window: WindowInfo {
            window: WindowRef(0),
            title: title.into(),
            frame: Rect::default(),
            modal: false,
        },
        focus: None,
        elements: Vec::new(),
        partial: false,
        coverage: 1.0,
    }
}

/// Means the same whatever window is in front.
fn ignores_window(input: &Input) -> bool {
    matches!(
        input,
        Input::OpenApp { .. }
            | Input::OpenUrl { .. }
            | Input::FocusWindow { .. }
            | Input::Media { .. }
            // Both ends were looked up where they are.
            | Input::Drag { .. }
    )
}

/// Identifies "the same action on the same target" across turns, for both forms of an action. Written as the model
/// writes it, because it is also told what leads nowhere.
pub(super) fn step_key(step: &Step) -> String {
    match step {
        Step::Click { r } => format!("click {r}"),
        Step::DoubleClick { r } => format!("double_click {r}"),
        Step::RightClick { r } => format!("right_click {r}"),
        Step::Type { r, text, .. } => format!("type {r} {text}"),
        Step::Write { r, what } => format!("write {r} {what}"),
        Step::Scroll { r, dir } => format!("scroll {r} {dir:?}"),
        Step::Drag { r, to, .. } => format!("drag {r} {to}"),
        Step::Select { r, text } => format!("select {r} {text}"),
        Step::Slide { r, to } => format!("slide {r} {to}"),
        Step::Hover { r } => format!("hover {r}"),
        Step::Key { keys } => format!("key {keys}"),
        Step::Menu { path } => format!("menu {}", path.join(">")),
        Step::Media { action } => format!("media {action:?}"),
        Step::OpenUrl { url } => format!("url {url}"),
        other => format!("{other:?}"),
    }
}

fn action_key(input: &Input) -> String {
    match input {
        Input::Click {
            target,
            button,
            count,
        } => {
            let op = match (button, count) {
                (Button::Right, _) => "right_click",
                (Button::Left, 0 | 1) => "click",
                (Button::Left, _) => "double_click",
            };
            format!("{op} {}", target.r)
        }
        Input::Type { target, text, .. } => format!("type {} {text}", target.r),
        Input::Scroll { target, dir } => format!("scroll {} {dir:?}", target.r),
        Input::Drag { from, to, .. } => format!("drag {} {}", from.r, to.r),
        Input::Select { target, text } => format!("select {} {text}", target.r),
        Input::Slide { target, to } => format!("slide {} {to}", target.r),
        Input::Hover { target } => format!("hover {}", target.r),
        Input::Key { keys, .. } => format!("key {keys}"),
        Input::Menu { path, .. } => format!("menu {}", path.join(">")),
        Input::Media { action } => format!("media {action:?}"),
        Input::OpenUrl { url } => format!("url {url}"),
        Input::OpenApp { bundle_id } => format!("open {bundle_id}"),
        Input::FocusWindow { window } => format!("focus {window}"),
    }
}

/// What the person sees while a text is being written.
pub(super) fn label_of_writing(r: Ref, screen: &Snapshot) -> String {
    let field = screen.elements.iter().find(|e| e.r == r);
    let name = field.filter(|e| e.role != "editor").map(|e| e.name.trim());
    let name = name.filter(|n| !n.is_empty());
    let title = Some(screen.window.title.trim()).filter(|t| !t.is_empty());
    match name.or(title) {
        Some(name) => say!("Write into {name}", name = quote(name, 60)),
        None => say!("Write the text"),
    }
}

pub(super) fn outcome_word(result: &Result<Effect, ControlError>) -> String {
    match result {
        Ok(Effect::Confirmed { .. }) => "confirmed".into(),
        Ok(Effect::NoVisibleChange) => "no visible change".into(),
        Ok(Effect::Unknown) => "sent, result unknown".into(),
        Err(e) => e.to_string(),
    }
}

fn aim_point(input: &Input) -> Option<(contract::Point, Option<Rect>)> {
    let (Input::Click { target, .. }
    | Input::Type { target, .. }
    | Input::Scroll { target, .. }
    | Input::Drag { from: target, .. }
    | Input::Select { target, .. }
    | Input::Slide { target, .. }
    | Input::Hover { target }) = input
    else {
        return None;
    };
    aim_at(target)
}

pub(super) fn aim_at(t: &Target) -> Option<(contract::Point, Option<Rect>)> {
    t.point
        .or_else(|| t.frame.map(|f| f.center()))
        .map(|p| (p, t.frame))
}

/// What the window shows as the name of a thing that has none itself, or another one.
pub(super) fn name_shown(r: Ref, screen: &Snapshot) -> Option<String> {
    let shown = prune(screen.elements.iter());
    let found = shown.iter().find(|x| x.element.r == r)?;
    found.label.map(str::to_string)
}

/// The same input with its things called as the window shows them. The name of a file stands in a field inside its row,
/// and the row itself is called by everything else about it. Only for words, and never for the executor.
pub(super) fn as_shown(input: &Input, screen: &Snapshot) -> Input {
    let rename = |t: &mut Target| {
        if let Some(name) = name_shown(t.r, screen) {
            t.name = name;
        }
    };
    let mut input = input.clone();
    // The field with the name inside a row is no thing of its own, and a click on it selects the row.
    if let Input::Click { target, .. } = &mut input
        && target.name.trim().is_empty()
        && target.role == "field"
        && let Some(name) = row_around(screen, target.r).and_then(|row| name_shown(row.r, screen))
    {
        target.name = name;
    }
    match &mut input {
        Input::Drag { from, to, .. } => [from, to].into_iter().for_each(rename),
        Input::Click { target, .. }
        | Input::Type { target, .. }
        | Input::Select { target, .. }
        | Input::Slide { target, .. } => rename(target),
        _ => {}
    }
    input
}

/// What the person sees for a step, built from the real target. Typed text is not repeated.
pub(super) fn label(input: &Input, apps: &[AppInfo]) -> String {
    let name = |t: &Target| {
        if t.name.trim().is_empty() {
            format!("the {}", shorten(&t.role, 20))
        } else {
            quote(&t.name, 60)
        }
    };
    match input {
        Input::Click {
            target,
            button: Button::Right,
            ..
        } => format!("Open the menu of {}", name(target)),
        Input::Click {
            target, count: 1, ..
        } => format!("Click {}", name(target)),
        Input::Click { target, .. } => format!("Double-click {}", name(target)),
        Input::Type { target, text, .. } => format!(
            "Type {} characters into {}",
            text.chars().count(),
            name(target)
        ),
        Input::Key { keys, .. } => format!("Press {}", shorten(keys, 40)),
        Input::Scroll { target, dir } => format!(
            "Scroll {} {}",
            name(target),
            format!("{dir:?}").to_lowercase()
        ),
        Input::Drag { from, to, .. } => format!("Drag {} to {}", name(from), name(to)),
        Input::Select { target, text } if text.is_empty() => format!("Select {}", name(target)),
        Input::Select { target, text } => {
            format!("Select {} in {}", quote(text, 40), name(target))
        }
        Input::Slide { target, to } => format!("Set {} to {to}%", name(target)),
        Input::Hover { target } => format!("Point at {}", name(target)),
        Input::Menu { path, .. } => format!("Choose {}", shorten(&path.join(" ▸ "), 120)),
        Input::Media { action } => match action {
            MediaAction::PlayPause => "Play or pause",
            MediaAction::Next => "Next track",
            MediaAction::Previous => "Previous track",
            MediaAction::VolumeUp => "Turn the volume up",
            MediaAction::VolumeDown => "Turn the volume down",
            MediaAction::Mute => "Switch the sound off or on",
        }
        .into(),
        Input::OpenApp { bundle_id } => {
            format!(
                "Open {}",
                apps.iter()
                    .find(|a| a.bundle_id == *bundle_id)
                    .map_or(bundle_id.as_str(), |a| a.name.as_str())
            )
        }
        Input::OpenUrl { url } => format!("Open {}", shorten(url, 120)),
        Input::FocusWindow { window } => format!("Switch to window {window}"),
    }
}
