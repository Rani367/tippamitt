//! Carries out one step: resolve the target again, look again, judge, tell or ask the person if that is called for, act,
//! and report what was read back.

use super::{
    Session,
    input::{Decision, Interrupt},
};
use crate::effects::{Already, Silence, row_around};
use crate::grammar::takes_text;
use crate::journal::Event;
use crate::snapshot::{editor, fingerprint, is_unreadable, quote};
use crate::witness::{self, Reach};
use crate::world::{blocking, joined};
use contract::{
    AppInfo, Button, ControlError, Effect, Input, MediaAction, Perceive, Rect, Ref, Snapshot, Step,
    Target, WindowInfo, WindowRef,
    ui::{Phase, UiEvent},
};
use policy::{Context as Facts, HeadsUp, Note, Permit, Unfit, Until, Verdict, shorten};
use std::{sync::Arc, time::Instant};
use tokio::time::sleep;

/// How often the person is told or asked again because the window kept changing under it.
const MAX_CARDS: u32 = 3;

/// What to do, before its target has been looked up.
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
        let front = match self.read(|p| p.frontmost()).await? {
            Ok(front) => front,
            Err(e) => return Ok(Err(e)),
        };
        if !self.gate.may_read(&front) {
            return Ok(Ok(Arc::new(hidden(front))));
        }
        let deadline = self.config.pace.snapshot_deadline;
        let snapshot = self.read(move |p| p.snapshot(deadline)).await?;
        Ok(or_bare(snapshot, front).map(|s| self.take_in(s)))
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
    fn take_in(&mut self, mut snapshot: Snapshot) -> Arc<Snapshot> {
        if !self.gate.may_read(&snapshot.app) {
            return Arc::new(hidden(snapshot.app));
        }
        policy::shield(&mut snapshot.elements);
        self.gate.observe(&snapshot.app, &snapshot.elements);
        self.task.witness.see(&snapshot);
        Arc::new(snapshot)
    }

    /// Wait until an interrupted action has really ended. This can take seconds with a slow app,
    /// so it comes before looking and judging, and never between judging and acting.
    async fn drain(&mut self) -> Result<(), Interrupt> {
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
        Ok(())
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
        let input = match plan {
            Plan::Fixed(input) => Ok(input.clone()),
            Plan::Step(step) => self.input_for(step.clone(), target, &screen.app),
        };
        Ok(input.map(|input| (input, screen)))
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

    fn find_app(&self, name: &str) -> Result<String, ControlError> {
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

    /// Do one thing, with every check on the way. `expected` is the window the model was shown.
    pub(super) async fn carry_out(
        &mut self,
        plan: &Plan,
        expected: Option<WindowRef>,
    ) -> Result<Ran, Interrupt> {
        self.drain().await?;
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
            let verdict = self.gate.judge(input.clone(), &facts, self.epoch);
            if self.partial.running && !matches!(verdict, Verdict::Allow(_)) {
                // The person is still speaking. Their final words bring us back here.
                return Ok(Ran::Refused("this needs the whole sentence".into()));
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
                    self.hand_over(&reason, until).await?;
                    return Ok(Ran::HandedOver);
                }
                Verdict::HeadsUp(h) => {
                    if let Some(ran) = self.warn_and_act(h, plan, &app).await? {
                        return Ok(ran);
                    }
                    continue;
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
        let began = Instant::now();
        let objection = self.during(sleep(time)).await.err();
        self.task.waited += began.elapsed();
        if let Some(objection) = objection {
            self.gate.decline(&id);
            self.end_heads_up(id, false);
            return Err(objection);
        }
        self.act_as_told(&id, plan, app).await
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

    /// The app that would open the address an input hands over, whose rule counts as well.
    async fn receiver(
        &mut self,
        input: &Input,
        screen: &Snapshot,
    ) -> Result<Result<Option<AppInfo>, ControlError>, Interrupt> {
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

    /// Some obstacles only the person can remove.
    async fn no_access(&mut self, e: ControlError) -> Result<Ran, Interrupt> {
        // Each of them ends with the person typing, or with an app that lets go of the keyboard.
        let reason = match e {
            ControlError::SecureInput => "A protected field or system prompt is in front.",
            ControlError::SecureEntryByOtherApp => {
                "An app has secure keyboard entry switched on, which blocks all typing. Finish what you were entering there, or switch it off in that app's menu."
            }
            ControlError::ScreenLocked => "The Mac is locked. Please unlock it.",
            e => return Ok(Ran::Failed(e)),
        };
        self.hand_over(reason, Until::Entered).await?;
        Ok(Ran::HandedOver)
    }

    async fn execute(
        &mut self,
        permit: Permit,
        input: &Input,
        screen: Arc<Snapshot>,
        was_announced: bool,
    ) -> Result<Ran, Interrupt> {
        let mut label = label(input, &self.apps);
        let note = permit.note().clone();
        self.check_guard()?;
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
            });
        }
        let started = Instant::now();
        let execute = self.world.execute.clone();
        let mut running = blocking(move || execute.execute(permit));
        let result = match self.during(&mut running).await {
            Ok(r) => joined(r),
            Err(i) => {
                self.release(Some(running));
                self.note(
                    Event::Interrupted,
                    &format!("{label}: cut short, it may have happened"),
                );
                return Err(i);
            }
        };
        let silence = result.as_ref().ok();
        let silence = silence.and_then(|effect| silence_of(effect, input, &screen));
        let result = match silence {
            // No change that can be read is no news where nothing can be read.
            Some(Silence::OutOfSight) => Ok(Effect::Unknown),
            _ => result,
        };
        if let (Ok(_), Input::Type { target, text, .. }) = (&result, input)
            && target.role == "editor"
        {
            self.task.drawn_text.push_str(text);
        }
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
            Ok(effect) => {
                let (action, print) = (action_key(input), fingerprint(&screen));
                if effect == Effect::NoVisibleChange && silence.is_none() {
                    self.task.dead_end = Some(label.clone());
                }
                match silence {
                    Some(Silence::Already(_)) => self.task.loops.was_so_already(&action, print),
                    // Pressing it again may well make sense, as with the arrows.
                    Some(Silence::Quiet) => {}
                    Some(Silence::OutOfSight) | None => {
                        self.task.loops.acted(&action, &effect, print)
                    }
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
                });
                Ok(Ran::Effect {
                    effect,
                    was_announced,
                    silence,
                    out,
                    before: screen,
                })
            }
            Err(ControlError::UserTakeover) => Err(self.hold("the person took over")),
            Err(ControlError::Cancelled) => Err(self.halt()),
            Err(e) => self.no_access(e).await,
        }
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
        self.wait_for_person_until(until).await?;
        self.renew()
    }

    /// Whether the loop breaker forbids this step on the current screen.
    pub(super) fn blocked(&self, step: &Step) -> Option<&'static str> {
        let screen = self.shown.as_deref().map(fingerprint).unwrap_or_default();
        self.task.loops.blocked(&step_key(step), screen)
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
    let is_typed = matches!(input, Input::Type { target, .. } if target.role == "editor");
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

/// Copying shows nothing anywhere, and neither does moving or selecting inside the text of a field.
fn is_quiet(input: &Input, screen: &Snapshot) -> bool {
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
        Input::Type { .. } | Input::Menu { .. } | Input::Media { .. } => Reach::Acts,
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
        Some(name) => format!("Write into {}", quote(name, 60)),
        None => "Write the text".into(),
    }
}

fn outcome_word(result: &Result<Effect, ControlError>) -> String {
    match result {
        Ok(Effect::Confirmed { .. }) => "confirmed".into(),
        Ok(Effect::NoVisibleChange) => "no visible change".into(),
        Ok(Effect::Unknown) => "sent, result unknown".into(),
        Err(e) => e.to_string(),
    }
}

fn aim_point(input: &Input) -> Option<(contract::Point, Option<Rect>)> {
    let (Input::Click { target, .. } | Input::Type { target, .. } | Input::Scroll { target, .. }) =
        input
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
