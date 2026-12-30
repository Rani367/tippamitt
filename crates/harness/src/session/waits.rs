//! Requests that wait for something on the screen, while the Mac and Tip are free for others.
//!
//! Each one has a small task of its own that looks on. The session hears of it only once the thing has come.

use super::{
    First, Outcome, Session, Task,
    act::{Plan, Ran, label, outcome_word, weigh},
    hear::Hearing,
    input::{Inbound, Interrupt},
    lookout::{Awaited, Met, Watch, teller},
    turn::{End, Log, says},
};
use crate::effects::all_named;
use crate::journal::Event;
use crate::routine::a_wait;
use crate::snapshot::{fingerprint, quote};
use crate::witness::letters;
use crate::world::{blocking, joined};
use contract::{
    Button, ControlError, Cue, Effect, Entry, Input, Perceive, Ref, Snapshot, Step, Target, Then,
    Watched, WindowRef, say,
    ui::{Phase, UiEvent, Wait},
};
use policy::{Aside, Context as Facts, Verdict, normalise};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc::unbounded_channel,
    task::JoinSet,
    time::{sleep, sleep_until},
};

/// More than that nobody keeps in mind.
const MOST: usize = 3;

/// One request that waits.
struct Parked {
    id: String,
    what: Awaited,
    /// Its words, facts and proofs, and what was done for it.
    task: Task,
    aside: Aside,
    /// Time spent on it before it began to wait.
    worked: Duration,
    since: Instant,
    state: State,
    /// Looks on. Dropping it ends that.
    _watching: JoinSet<()>,
}

enum State {
    Waiting,
    /// It has come, and nothing was done about it yet.
    Come {
        met: Met,
        /// The person has to be told or asked first, or the click takes the pointer.
        is_open: bool,
    },
    /// Everything is done, and the person has not seen what came of it.
    Owed(Outcome),
}

/// Everything that is waited for, in the order in which it began.
#[derive(Default)]
pub(super) struct Waits {
    all: Vec<Parked>,
    /// A result is on screen, and nobody has had the time to read it before this.
    hold: Option<Instant>,
}

impl Waits {
    /// The person gave up one of the things in the last [`UiEvent::Waits`]. `false` if there is no such thing any more.
    pub fn give_up(&mut self, id: &str) -> bool {
        self.keep(|p| p.id != id || matches!(p.state, State::Owed(_)))
    }

    /// Drops what does not pass. `true` if there was something.
    fn keep(&mut self, passes: impl FnMut(&Parked) -> bool) -> bool {
        let before = self.all.len();
        self.all.retain(passes);
        self.all.len() < before
    }

    pub fn has_come(&mut self, id: &str, met: Met) {
        // It may have been given up meanwhile.
        if let Some(p) = self.all.iter_mut().find(|p| p.id == id) {
            p.state = State::Come {
                met,
                is_open: false,
            };
        }
    }

    /// A result has just been shown, and others wait until it was read.
    pub fn hold_for(&mut self, time: Duration) {
        self.hold = Some(Instant::now() + time);
    }

    /// The person has put the result away, or began something else.
    pub fn release(&mut self) {
        self.hold = None;
    }

    /// The first click that can be made now. Those that have to be announced only if `openly`.
    fn click(&self, openly: bool) -> Option<usize> {
        self.all.iter().position(|p| {
            matches!(&p.state, State::Come { met: Met::Yes { r: Some(_), .. }, is_open }
                if p.what.then == Then::Click && *is_open <= openly)
        })
    }

    /// The first one of which there is something to tell, or to go on with.
    fn next(&self) -> Option<usize> {
        let mut all = self.all.iter();
        all.position(|p| !matches!(p.state, State::Waiting))
    }

    /// Resolves when something can be done about a wait between two tasks. Costs nothing while all of them only wait.
    pub async fn due(&self, perceive: &dyn Perceive, phase: Phase, pace: super::Pace) {
        // What the person is about to say comes first. A click behind other windows disturbs nobody.
        let is_free = phase != Phase::Listening;
        if self.click(is_free).is_some() {
            return;
        }
        let next = self.next().filter(|_| is_free);
        let Some(goes_on) = next.map(|at| self.all[at].goes_on()) else {
            return std::future::pending().await;
        };
        if let Some(hold) = self.hold {
            sleep_until(hold.into()).await;
        }
        // Taking the Mac in the middle of a word would be rude.
        while goes_on && !rests(perceive.entry(), pace.typing_pause) {
            sleep(pace.watch).await;
        }
    }
}

fn rests(entry: Entry, pause: Duration) -> bool {
    !entry.protected && entry.since_key.min(entry.since_touch) >= pause
}

impl Parked {
    /// The model has more to do once it has come.
    fn goes_on(&self) -> bool {
        matches!(
            self.state,
            State::Come {
                met: Met::Yes { .. },
                ..
            }
        ) && self.what.then != Then::Tell
    }
}

/// What came of a click that was made without a word.
enum Quiet {
    Done(Outcome),
    /// It has to be announced, asked or made with the pointer.
    NotQuietly,
    /// The person took the Mac at this very moment.
    NotNow,
    /// The person has stopped everything.
    Stopped,
}

impl Session {
    // ---- Beginning to wait ----

    /// Wait for as long as it takes. `Finished` with [`Outcome::Waiting`] if there is something to wait for.
    pub(super) async fn watch_for(
        &mut self,
        until: Cue,
        text: &str,
        then: Then,
        log: &mut Log,
    ) -> Result<End, Interrupt> {
        let refused = |log: &mut Log, why: String| {
            log.push(false, format!("watch not run: {why}"));
            Ok(End::Batch)
        };
        let shown = quote(text, 80);
        if then == Then::Click && until != Cue::Appears {
            return refused(log, "only something that appears can be clicked".into());
        }
        if until != Cue::Download && until != Cue::Changes && letters(text).is_empty() {
            return refused(log, "text has to say what to look for".into());
        }
        if self.waits.all.len() >= MOST {
            return refused(log, "you are waiting for three things already".into());
        }
        if until == Cue::Download {
            return match self.watch_downloads(text, then).await? {
                Ok(outcome) => {
                    log.push(true, "watch: waiting until the download is done".into());
                    Ok(End::Finished(outcome))
                }
                Err(why) => refused(log, why),
            };
        }
        if until == Cue::Gone && log.acted {
            // It may take a moment to come up before it can go.
            self.wait_for(text).await?;
        }
        let screen = if log.acted {
            self.settled().await?
        } else {
            self.glance().await?
        };
        let screen = match screen {
            Ok(s) if self.gate.may_read(&s.app) && s.window.window != WindowRef(0) => s,
            Ok(s) if self.gate.may_read(&s.app) => {
                return refused(log, "no window is open".into());
            }
            Ok(_) => return refused(log, "this app is private".into()),
            Err(e) => return refused(log, quote(&e.to_string(), 200)),
        };
        let what = Awaited {
            until,
            text: text.into(),
            then,
            place: Some((screen.app.clone(), screen.window.window)),
        };
        let is_there = says(text, &screen);
        match until {
            Cue::Gone if !is_there => return refused(log, format!("{shown} is not there now")),
            Cue::Appears if then == Then::Click => {
                if let [one] = all_named(text, false, &screen).as_slice() {
                    return self.click_at_once(*one, what, log).await;
                }
            }
            Cue::Appears if is_there => {
                return refused(
                    log,
                    format!(
                        "{shown} is there already. If they mean something new in this window, use until changes"
                    ),
                );
            }
            _ => {}
        }
        // Read in the same way as later, when it may be behind others.
        let (app, window) = (screen.app.clone(), screen.window.window);
        let first = match self.glance_at(app, window).await? {
            Ok(first) => first,
            Err(e) => return refused(log, quote(&e.to_string(), 200)),
        };
        let open = self.read(|p| p.windows()).await?.unwrap_or_default();
        let open = open
            .into_iter()
            .filter(|(a, _)| *a == screen.app)
            .map(|(_, w)| w.window);
        log.push(true, format!("watch: waiting until {}", what.told()));
        let watch = Watch::window(
            self.world.perceive.clone(),
            self.config.pace,
            what,
            open.collect(),
            &first,
        );
        Ok(End::Finished(Outcome::Waiting(Box::new(watch))))
    }

    /// It has appeared already, so nobody has to wait for it.
    async fn click_at_once(
        &mut self,
        r: Ref,
        what: Awaited,
        log: &mut Log,
    ) -> Result<End, Interrupt> {
        self.known.insert(r);
        let step = Step::Click { r };
        let ran = self.carry_out(&Plan::Step(step), None).await?;
        let outcome = self.clicked(ran, &what).await;
        log.acted = true;
        log.moved = true;
        let is_ok = matches!(outcome, Outcome::Done { verified: true, .. });
        log.push(
            is_ok,
            format!(
                "watch: {} was there already. {}",
                quote(&what.text, 80),
                outcome.summary()
            ),
        );
        if is_ok && !has_more(&self.task.words) {
            return Ok(End::Finished(outcome));
        }
        Ok(End::Batch)
    }

    /// Wait for a download that runs now. The inner error says why there is nothing to wait for.
    pub(super) async fn watch_downloads(
        &mut self,
        text: &str,
        then: Then,
    ) -> Result<Result<Outcome, String>, Interrupt> {
        if self.waits.all.len() >= MOST {
            return Ok(Err("you are waiting for three things already".into()));
        }
        let (tell, notices) = unbounded_channel();
        let eyes = self
            .read(move |p| p.watch(Watched::Downloads, teller(tell)))
            .await?;
        let eyes = match eyes {
            Ok(eyes) => eyes,
            Err(e) => return Ok(Err(quote(&e.to_string(), 200))),
        };
        // Those that run already are told right away.
        self.during(sleep(self.config.pace.downloads)).await?;
        let watch = Watch::downloads(text, then, notices, eyes);
        Ok(match watch {
            Some(watch) => Ok(Outcome::Waiting(Box::new(watch))),
            None => Err("no download is running. Watch for words in the window instead".into()),
        })
    }

    /// Put the task in hand aside and be free for others.
    pub(super) fn park(&mut self, watch: Watch) {
        let Watch { what, mut coming } = watch;
        let id = self.next_id("w");
        let words = what.words();
        self.note(Event::Notice, &words);
        self.context
            .result(format!("RESULT waiting until {}\n", what.told()));
        // What comes after it must never be done before its time.
        self.task.record.acts.push(a_wait(&what.told()));
        self.task.witness.waited();
        let task = std::mem::replace(&mut self.task, Task::new(self.config.limits));
        let mut watching = JoinSet::new();
        let (inbox, name) = (self.inbox.clone(), id.clone());
        watching.spawn(async move {
            let met = match coming.join_next().await {
                Some(Ok(met)) => met,
                Some(Err(_)) | None => Met::Lost(say!("I cannot see any more whether it comes")),
            };
            // Without a session there is nobody to tell.
            if let Some(inbox) = inbox.upgrade() {
                _ = inbox.send(Inbound::Met { id: name, met });
            }
        });
        self.waits.all.push(Parked {
            id,
            what,
            worked: task.started.elapsed(),
            since: Instant::now(),
            task,
            aside: self.gate.set_aside(),
            state: State::Waiting,
            _watching: watching,
        });
        self.forget_request();
        self.tell_waits();
        self.phase(Phase::Done);
    }

    fn tell_waits(&self) {
        let items = self.waits.all.iter().map(|p| Wait {
            id: p.id.clone(),
            words: p.what.words(),
        });
        self.send(UiEvent::Waits {
            items: items.collect(),
        });
    }

    // ---- Giving up ----

    pub(super) fn stop_waiting(&mut self, id: &str) {
        if self.waits.give_up(id) {
            self.note(Event::Interrupted, "stopped waiting");
            self.tell_waits();
        }
    }

    /// The person saw Tip at work and pressed stop, and by then the work had just turned into waiting.
    pub(super) fn stop_new_waits(&mut self) {
        let reaction = self.config.pace.reaction;
        let words = |p: &Parked| p.what.words();
        let new = |p: &&Parked| p.since.elapsed() < reaction;
        let gone: Vec<String> = self.waits.all.iter().filter(new).map(words).collect();
        if self.waits.keep(|p| !new(&p)) {
            for words in gone {
                self.note(Event::Interrupted, &format!("stopped waiting: {words}"));
            }
            self.tell_waits();
        }
    }

    /// After a stop, nothing happens by itself.
    pub(super) fn stop_all_waits(&mut self) {
        for p in &self.waits.all {
            let what = match &p.state {
                State::Owed(outcome) => outcome.summary().to_string(),
                _ => format!("stopped waiting: {}", p.what.words()),
            };
            self.note(Event::Interrupted, &what);
        }
        if self.waits.keep(|_| false) {
            self.tell_waits();
        }
    }

    /// The person does not want this app to be touched or read any more.
    pub(super) fn stop_waits_in(&mut self, bundle_id: &str) {
        let is_there = |p: &Parked| {
            let place = p.what.place.as_ref();
            place.is_some_and(|(app, _)| app.bundle_id == bundle_id)
        };
        if self
            .waits
            .keep(|p| !is_there(p) || matches!(p.state, State::Owed(_)))
        {
            self.tell_waits();
        }
    }

    // ---- When it comes ----

    /// Something can be done about a wait, and no task is in hand. Returns the words with which the person interrupted.
    pub(super) async fn attend(&mut self) -> Option<String> {
        let is_free = self.phase != Phase::Listening;
        if let Some(at) = self.waits.click(is_free) {
            return self.click_between(at).await;
        }
        let parked = self.waits.next().map(|at| self.waits.all.remove(at))?;
        if parked.goes_on() {
            self.go_on(parked).await;
        } else {
            self.show(parked.outcome());
        }
        None
    }

    /// Click what has come, with no task in hand.
    async fn click_between(&mut self, at: usize) -> Option<String> {
        if self.world.guard.check(self.epoch).is_err() {
            self.start_epoch();
        }
        self.click_quietly(at).await;
        let at = self.waits.click(self.phase != Phase::Listening)?;
        if self.phase == Phase::Listening {
            return None;
        }
        self.start_epoch();
        self.hearing = Hearing::default();
        let result = self.click_openly(at).await;
        let goes_on = |at: usize| self.waits.all.get(at).is_some_and(Parked::goes_on);
        match result {
            Ok(()) if goes_on(at) => {
                // That may have to wait for their hands, and meanwhile the Mac is theirs.
                self.phase(Phase::Resting);
                None
            }
            Ok(()) => None,
            Err(Interrupt::Words(words)) => Some(words),
            Err(Interrupt::Speech) => {
                self.phase(Phase::Listening);
                None
            }
            Err(Interrupt::Stop | Interrupt::Held | Interrupt::Closed) => {
                self.phase(Phase::Resting);
                None
            }
        }
    }

    /// Click everything that has come while another task is in hand, between two of its turns.
    pub(super) async fn click_what_came(&mut self) -> Result<(), Interrupt> {
        while let Some(at) = self.waits.click(false) {
            self.click_quietly(at).await;
            self.check_guard()?;
        }
        while let Some(at) = self.waits.click(true) {
            self.click_openly(at).await?;
        }
        Ok(())
    }

    /// The same while the task in hand waits for the person. Nothing is said, and nothing that needs a word is done.
    /// `is_theirs` if the Mac was left to them, and not if they are only asked something.
    pub(super) async fn click_meanwhile(&mut self, is_theirs: bool) {
        while let Some(at) = self.waits.click(false) {
            let known = self.epoch;
            let is_held = self.world.guard.check(known).is_err();
            if is_held && !is_theirs {
                return;
            }
            if is_held {
                // Nothing may run while the person has the Mac, and this click was agreed on before that. It needs
                // neither the pointer nor the window in front.
                self.start_epoch();
                if self.epoch.0 > known.0 + 1 {
                    // A stop that nobody has told us about yet.
                    self.epoch = self.world.guard.stop();
                    self.gate.advance(self.epoch);
                    return;
                }
            }
            self.click_quietly(at).await;
            if is_held {
                self.epoch = self.world.guard.stop();
                self.gate.advance(self.epoch);
            }
        }
    }

    /// Click in a window behind others, without the pointer and without a word. Does not listen meanwhile, because it
    /// takes a fraction of a second, and a stop takes effect in the executor.
    async fn click_quietly(&mut self, at: usize) {
        let mut parked = self.waits.all.remove(at);
        let State::Come {
            met:
                Met::Yes {
                    r: Some(r),
                    window: Some(window),
                    detail,
                },
            ..
        } = parked.state
        else {
            return;
        };
        std::mem::swap(&mut self.task, &mut parked.task);
        let mut gate = self.another_gate();
        gate.take_up(parked.aside, self.epoch);
        let result = self.press(&mut gate, &parked.what, window).await;
        parked.aside = gate.set_aside();
        std::mem::swap(&mut self.task, &mut parked.task);
        let is_over = matches!(result, Quiet::Stopped);
        let is_open = matches!(result, Quiet::NotQuietly);
        parked.state = match result {
            Quiet::Done(outcome) => {
                self.after_click(&mut parked.what, &parked.task, outcome, window)
            }
            Quiet::NotQuietly | Quiet::NotNow | Quiet::Stopped => State::Come {
                met: Met::Yes {
                    r: Some(r),
                    window: Some(window),
                    detail,
                },
                is_open,
            },
        };
        self.waits.all.insert(at, parked);
        if is_over {
            self.stop_all_waits();
        }
    }

    /// What is left of a request once its click was made.
    fn after_click(
        &self,
        what: &mut Awaited,
        task: &Task,
        outcome: Outcome,
        window: WindowRef,
    ) -> State {
        let is_ok = matches!(outcome, Outcome::Done { verified: true, .. });
        if !is_ok || !has_more(&task.words) {
            return State::Owed(outcome);
        }
        what.then = Then::GoOn;
        State::Come {
            met: Met::Yes {
                r: None,
                window: Some(window),
                detail: outcome.summary().to_string(),
            },
            is_open: false,
        }
    }

    /// One click with everything looked up again right before. The task it belongs to is in hand.
    async fn press(&mut self, gate: &mut policy::Gate, what: &Awaited, window: WindowRef) -> Quiet {
        let Some((app, _)) = &what.place else {
            return Quiet::NotQuietly;
        };
        if !gate.may_read(app) {
            return Quiet::NotQuietly;
        }
        let Some((target, screen)) = self.find_awaited(&what.text, window).await else {
            return Quiet::Done(gone_again(what));
        };
        let input = click(target);
        let receiver = match policy::leads_to(&input, app, &screen) {
            None => None,
            Some(url) => {
                let perceive = self.world.perceive.clone();
                joined(blocking(move || perceive.app_for_url(&url)).await).ok()
            }
        };
        let facts = Facts {
            app,
            rule: gate.rule_for(&app.bundle_id),
            snapshot: &screen,
            receiver: receiver.as_ref(),
        };
        let Verdict::Allow(permit) = gate.judge(input.clone(), &facts, self.epoch) else {
            return Quiet::NotQuietly;
        };
        let note = permit.note().clone();
        let execute = self.world.execute.clone();
        let started = Instant::now();
        let result = joined(blocking(move || execute.execute(permit)).await);
        let words = label(&input, &self.apps);
        self.note(
            Event::Step,
            &format!(
                "{words}, which was waited for: {} ({} ms)",
                outcome_word(&result),
                started.elapsed().as_millis()
            ),
        );
        let (result, silence) = weigh(result, &input, &screen);
        let effect = match result {
            Ok(effect) => effect,
            Err(ControlError::Cancelled) => return Quiet::Stopped,
            Err(ControlError::UserTakeover) => return Quiet::NotNow,
            Err(_) => return Quiet::NotQuietly,
        };
        self.task.steps += 1;
        let before = fingerprint(&screen);
        self.book(&input, screen, effect.clone(), silence, note.clone(), false);
        if note.goes_out {
            gate.went_out(app, note);
        }
        let mut verified = matches!(effect, Effect::Confirmed { .. });
        if !verified {
            verified = self.changes_after(window, before).await;
        }
        Quiet::Done(clicked_in(what, verified))
    }

    /// The one thing that is called so, looked up again. Pages draw themselves again, so it may have another number by
    /// now, or be missing for a moment.
    async fn find_awaited(
        &mut self,
        text: &str,
        window: WindowRef,
    ) -> Option<(Target, Arc<Snapshot>)> {
        let pace = self.config.pace;
        let started = Instant::now();
        loop {
            let perceive = self.world.perceive.clone();
            let deadline = pace.snapshot_deadline;
            let screen = joined(blocking(move || perceive.snapshot_of(window, deadline)).await);
            if let Ok(screen) = screen {
                let screen = self.take_in(screen);
                if let [r] = all_named(text, false, &screen).as_slice() {
                    let (perceive, r) = (self.world.perceive.clone(), *r);
                    if let Ok(target) = joined(blocking(move || perceive.resolve(r)).await) {
                        return Some((target, screen));
                    }
                }
            }
            if started.elapsed() >= pace.settle {
                return None;
            }
            sleep(pace.poll).await;
        }
    }

    /// What a click that was waited for comes to, and what it may have set off.
    async fn clicked(&mut self, ran: Ran, what: &Awaited) -> Outcome {
        let summary = match ran {
            Ran::Effect {
                effect,
                out,
                before,
                ..
            } => {
                if let Some(note) = out {
                    self.gate.went_out(&before.app, note);
                }
                let print = fingerprint(&before);
                let verified = matches!(effect, Effect::Confirmed { .. })
                    || self.changes_after(before.window.window, print).await;
                return clicked_in(what, verified);
            }
            Ran::Declined => say!("You said no, so I left it"),
            Ran::Refused(reason) => reason,
            _ => say!(
                "“{text}” appeared in {app}, but I could not click it",
                text = what.text(),
                app = what.app()
            ),
        };
        Outcome::Stuck { summary }
    }

    /// Whether a window looks different within a moment. One that is gone does.
    async fn changes_after(&mut self, window: WindowRef, before: u64) -> bool {
        let pace = self.config.pace;
        let started = Instant::now();
        loop {
            let perceive = self.world.perceive.clone();
            let deadline = pace.snapshot_deadline;
            let now = joined(blocking(move || perceive.snapshot_of(window, deadline)).await);
            let changed = match now {
                Ok(now) => fingerprint(&self.take_in(now)) != before,
                Err(ControlError::NotFound { .. }) => true,
                Err(_) => false,
            };
            if changed || started.elapsed() >= pace.settle {
                return changed;
            }
            sleep(pace.poll).await;
        }
    }

    /// The click with everything that goes with it: a heads-up or a card if it is final, and the window in front if it
    /// takes the pointer.
    async fn click_openly(&mut self, at: usize) -> Result<(), Interrupt> {
        let mut parked = self.waits.all.remove(at);
        let State::Come {
            met:
                Met::Yes {
                    r: Some(r),
                    window: Some(window),
                    ..
                },
            ..
        } = parked.state
        else {
            return Ok(());
        };
        std::mem::swap(&mut self.task, &mut parked.task);
        let mine = self.gate.set_aside();
        self.gate.take_up(parked.aside, self.epoch);
        // A lesson in hand has a setting of its own, which is not meant for this.
        self.gate.set_ask_me(self.config.ask_me);
        let result = self.press_openly(&parked.what, r, window).await;
        self.sight = None;
        parked.aside = self.gate.set_aside();
        self.gate.take_up(mine, self.epoch);
        std::mem::swap(&mut self.task, &mut parked.task);
        self.gate.set_ask_me(self.asks_now());
        let outcome = match result {
            Ok(outcome) => outcome,
            // Everything is over, this one too.
            Err(interrupt @ (Interrupt::Stop | Interrupt::Closed)) => {
                let what = format!("stopped waiting: {}", parked.what.words());
                self.note(Event::Interrupted, &what);
                self.tell_waits();
                return Err(interrupt);
            }
            Err(interrupt) => {
                parked.state = State::Owed(Outcome::Stuck {
                    summary: say!("I left “{text}” alone", text = parked.what.text()),
                });
                self.waits.all.insert(at.min(self.waits.all.len()), parked);
                return Err(interrupt);
            }
        };
        parked.state = self.after_click(&mut parked.what, &parked.task, outcome, window);
        self.waits.all.insert(at.min(self.waits.all.len()), parked);
        Ok(())
    }

    async fn press_openly(
        &mut self,
        what: &Awaited,
        r: Ref,
        window: WindowRef,
    ) -> Result<Outcome, Interrupt> {
        if let Some((app, _)) = &what.place {
            self.sight = Some((app.clone(), window));
        }
        let ran = self.carry_out(&Plan::Step(Step::Click { r }), None).await?;
        if !matches!(ran, Ran::Failed(_)) {
            return Ok(self.clicked(ran, what).await);
        }
        // It takes the pointer, which reaches only what is in front.
        self.sight = None;
        let focus = Plan::Step(Step::Focus { w: window });
        self.carry_out(&focus, None).await?;
        let now = self.settled().await?.ok();
        let found = now.map(|s| all_named(&what.text, false, &s));
        let Some([r]) = found.as_deref() else {
            return Ok(gone_again(what));
        };
        let step = Plan::Step(Step::Click { r: *r });
        let ran = self.carry_out(&step, None).await?;
        Ok(self.clicked(ran, what).await)
    }

    /// Tell the person what came of a request that waited.
    fn show(&mut self, (task, outcome): (Task, Outcome)) {
        self.task = task;
        self.send(UiEvent::Happened {
            request: self.task.words.first().cloned().unwrap_or_default(),
        });
        self.tell_waits();
        self.finish(outcome);
    }

    /// Go on with a request that waited.
    async fn go_on(&mut self, parked: Parked) {
        let State::Come {
            met: Met::Yes { window, detail, .. },
            ..
        } = parked.state
        else {
            return;
        };
        self.start_epoch();
        self.gate.take_up(parked.aside, self.epoch);
        self.task = parked.task.taken_up(parked.worked);
        self.send(UiEvent::Happened {
            request: self.task.words.first().cloned().unwrap_or_default(),
        });
        self.tell_waits();
        self.note(Event::Notice, &detail);
        self.phase(Phase::Thinking);
        self.work(First::Met { detail, window }).await;
    }

    /// Bring back what the request was about, and let the model go on.
    pub(super) async fn pick_up(
        &mut self,
        detail: &str,
        window: Option<WindowRef>,
    ) -> Result<Outcome, Interrupt> {
        if let Some(w) = window {
            let front = self.glance().await?.ok().map(|s| s.window.window);
            if front != Some(w) {
                // If it cannot be brought back, the model sees what is there instead.
                self.carry_out(&Plan::Step(Step::Focus { w }), None).await?;
            }
        }
        // They may have opened more in the meantime.
        self.mark_what_is_open().await?;
        match self.settled().await? {
            Ok(screen) => {
                self.show_screen(screen);
                self.show_drawn(false).await?;
            }
            Err(e) => self.context.screen(format!("SCREEN not readable: {e}\n")),
        }
        self.survey().await?;
        let words = self.task.words.join(". ");
        self.put_task(&words);
        let deeds: Vec<String> = self.done_so_far().iter().map(|d| quote(d, 160)).collect();
        let before = if deeds.is_empty() {
            String::new()
        } else {
            format!(". Done before: {}", deeds.join(", "))
        };
        self.context.result(format!(
            "RESULT what you waited for has happened: {}{before}. Do what is left\n",
            quote(detail, 200)
        ));
        self.converse().await
    }
}

impl Parked {
    /// The end of it, for one that nothing is left to do about.
    fn outcome(self) -> (Task, Outcome) {
        let outcome = match self.state {
            State::Owed(outcome) => outcome,
            State::Come {
                met: Met::Yes { detail, .. },
                ..
            } => Outcome::Done {
                summary: detail,
                verified: true,
            },
            State::Come {
                met: Met::Lost(summary),
                ..
            } => Outcome::Done {
                summary,
                verified: false,
            },
            State::Waiting => Outcome::Stopped,
        };
        (self.task.taken_up(self.worked), outcome)
    }
}

/// Whether the person asked for more than the one click. The model has said that this is all, and a word such as "and"
/// makes it worth asking again. It can say that nothing is left.
fn has_more(words: &[String]) -> bool {
    const JOINERS: &[&str] = &[
        "and",
        "then",
        "after",
        "afterwards",
        "also",
        "und",
        "dann",
        "danach",
        "y",
        "luego",
        "despues",
        "et",
        "puis",
        "ensuite",
        "e",
        "poi",
        "depois",
    ];
    /// Not set apart from the words around them.
    const JOINED: &[&str] = &["ואז", "וגם", "ثم", "それから", "そして", "然后", "然後"];
    let all = words.join(", ");
    words.len() > 1
        || JOINED.iter().any(|j| all.contains(j))
        || normalise(&all).split(' ').any(|w| JOINERS.contains(&w))
}

fn click(target: Target) -> Input {
    Input::Click {
        target,
        button: Button::Left,
        count: 1,
    }
}

fn gone_again(what: &Awaited) -> Outcome {
    Outcome::Stuck {
        summary: say!(
            "“{text}” was gone again before I could click it",
            text = what.text()
        ),
    }
}

fn clicked_in(what: &Awaited, verified: bool) -> Outcome {
    let (text, app) = (what.text(), what.app());
    Outcome::Done {
        summary: if verified {
            say!("Clicked “{text}” in {app}", text = text, app = app)
        } else {
            say!(
                "I clicked “{text}” in {app}, but I could not see what came of it",
                text = text,
                app = app
            )
        },
        verified,
    }
}
