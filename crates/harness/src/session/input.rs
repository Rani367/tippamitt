//! Everything that can arrive while work is going on, and what it does to that work.

use super::{Session, ear::Awaits, hear::Hearing, lookout::Met};
use crate::fastpath::{Aside, Control, aside, control};
use crate::journal::Event;
use contract::{
    AppInfo, ControlError, Entry,
    ui::{Approval, AskMe, Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
};
use policy::{AppRule, Until};
use std::{
    future::Future,
    pin::pin,
    time::{Duration, Instant},
};
use tokio::time::{MissedTickBehavior, interval};

#[derive(Debug)]
pub(super) enum Inbound {
    Ui(UiCommand),
    Voice(VoiceEvent),
    Rule(String, AppRule),
    AskMe(AskMe),
    /// What a request waited for has come, or cannot come any more.
    Met {
        id: String,
        met: Met,
    },
    /// The person has cleared the journal.
    Forget,
    /// The apps on this Mac by now, and their other names.
    Apps(Vec<AppInfo>, Vec<AppInfo>),
    /// The engine has started, and has read nothing yet.
    Engine,
}

/// What there is to do between two tasks.
pub(super) enum Next {
    Input(Inbound),
    /// Something that was waited for has come.
    Due,
}

/// Why work was cut short. The epoch has already moved on by the time one of these exists.
#[derive(Debug)]
pub(super) enum Interrupt {
    Stop,
    /// The person began to speak. The words are still to come.
    Speech,
    Words(String),
    /// The person took over the Mac, or said "wait".
    Held,
    /// The interface is gone.
    Closed,
}

/// Tells when the person has finished their part of a hand-off.
struct Handed {
    until: Until,
    since: Instant,
    /// They were in a protected field at some point.
    was_protected: bool,
}

impl Handed {
    fn new(until: Until) -> Self {
        Self {
            until,
            since: Instant::now(),
            was_protected: false,
        }
    }

    /// `pause` is how long somebody stops who is done. Without protection there is less to go by, so it takes twice as
    /// long.
    fn is_over(&mut self, now: Entry, pause: Duration) -> bool {
        self.was_protected |= now.protected;
        let rests = |pause| now.since_key.min(now.since_touch) >= pause;
        let has_typed = now.since_key < self.since.elapsed();
        !now.protected
            && match self.until {
                Until::Entered => self.was_protected && rests(pause),
                Until::Typed => (has_typed || self.was_protected) && rests(pause * 2),
                Until::Told => false,
            }
    }
}

pub(super) enum Decision {
    Approved,
    Declined,
}

impl Session {
    pub(super) async fn next(&mut self) -> Option<Next> {
        if let Some(i) = self.deferred.pop_front() {
            return Some(Next::Input(i));
        }
        loop {
            tokio::select! {
                biased;
                input = self.inputs.recv() => {
                    if let Some(i) = &input {
                        self.keeping.notice(i);
                    }
                    return input.map(Next::Input);
                }
                () = self.waits.due(&*self.world.perceive, self.phase, self.config.pace) => {
                    return Some(Next::Due);
                }
                text = self.keeping.offered() => self.make_offer(text),
            }
        }
    }

    /// Await `work`, but give way at once to a stop, a takeover or words that are for him.
    pub(super) async fn during<T>(
        &mut self,
        work: impl Future<Output = T>,
    ) -> Result<T, Interrupt> {
        self.during_which(Awaits::Nothing, work).await
    }

    pub(super) async fn during_which<T>(
        &mut self,
        awaits: Awaits,
        work: impl Future<Output = T>,
    ) -> Result<T, Interrupt> {
        let mut work = pin!(work);
        let mut watch = interval(self.config.pace.watch);
        watch.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                input = self.inputs.recv() => {
                    let input = self.receive(input, awaits);
                    if let Some(i) = input.and_then(|i| self.sort(i)) {
                        return Err(i);
                    }
                }
                _ = watch.tick() => self.check_guard()?,
                out = &mut work => return Ok(out),
            }
        }
    }

    /// An input, without what the microphone has heard of others. `None` if nothing is left of it.
    pub(super) fn receive(
        &mut self,
        input: Option<Inbound>,
        awaits: Awaits,
    ) -> Option<Option<Inbound>> {
        match input {
            Some(input) => self.sift(input, awaits).map(Some),
            None => Some(None),
        }
    }

    /// `Guard::check` only reads shared state, so it is called directly. The same for a "stop" that nothing has followed.
    pub(super) fn check_guard(&mut self) -> Result<(), Interrupt> {
        self.check_ear()?;
        match self.world.guard.check(self.epoch) {
            Ok(()) => Ok(()),
            Err(ControlError::UserTakeover) => Err(self.hold("the person took over")),
            Err(_) => Err(self.halt()),
        }
    }

    /// "Stop" and "wait" with nothing behind them.
    pub(super) fn check_ear(&mut self) -> Result<(), Interrupt> {
        match self.ear.has_said() {
            Some(Control::Stop) => Err(self.halt()),
            Some(Control::Pause) => Err(self.hold("the person said wait")),
            _ => Ok(()),
        }
    }

    pub(super) fn halt(&mut self) -> Interrupt {
        // Words from before the stop must not start the next task.
        self.deferred.clear();
        self.forget_ahead();
        self.clear_drawing();
        self.stop_all_waits();
        self.epoch = self.world.guard.stop();
        self.gate.advance(self.epoch);
        self.release(None);
        self.note(Event::Interrupted, "stopped");
        Interrupt::Stop
    }

    /// Voids approvals and queued steps, but starts nothing new until the person is ready.
    pub(super) fn hold(&mut self, why: &str) -> Interrupt {
        self.forget_ahead();
        self.epoch = self.world.guard.stop();
        self.gate.advance(self.epoch);
        self.release(None);
        self.note(Event::Interrupted, why);
        Interrupt::Held
    }

    /// What an input means for work in progress. `None` if it does not affect it.
    pub(super) fn sort(&mut self, input: Option<Inbound>) -> Option<Interrupt> {
        let Some(input) = input else {
            self.halt();
            return Some(Interrupt::Closed);
        };
        self.hearing.heard(&input);
        match input {
            Inbound::Rule(id, rule) => {
                self.set_rule(id, rule);
                None
            }
            Inbound::AskMe(ask_me) => {
                self.set_ask_me(ask_me);
                None
            }
            // Seen to between two turns, or while the person is waited for.
            Inbound::Met { id, met } => {
                self.waits.has_come(&id, met);
                None
            }
            Inbound::Forget => {
                self.keeping = Default::default();
                None
            }
            Inbound::Apps(apps, others) => {
                self.take_in_apps(apps, others);
                None
            }
            // The task asks again by itself, and its question has everything in it.
            Inbound::Engine => None,
            Inbound::Ui(UiCommand::Stop) => Some(self.halt()),
            Inbound::Ui(UiCommand::Submit { text }) if self.partial.running => {
                self.defer(Inbound::Ui(UiCommand::Submit { text }))
            }
            Inbound::Ui(UiCommand::Submit { text }) => self.words(text),
            // Before a single word is known, because they have called him, and the old request may be exactly what they want to
            // stop.
            Inbound::Ui(UiCommand::StartListening)
            | Inbound::Voice(VoiceEvent::Mic { open: true } | VoiceEvent::Resumed)
                if !self.partial.running =>
            {
                Some(self.speech())
            }
            Inbound::Ui(UiCommand::StopWaiting { id }) => {
                self.stop_waiting(&id);
                None
            }
            // Answers to a card or question that is no longer open.
            Inbound::Ui(_) => None,
            Inbound::Voice(VoiceEvent::Partial {
                committed,
                tentative,
            }) => {
                self.transcript(&committed, &tentative, false);
                let so_far = format!("{committed} {tentative}");
                match control(&so_far) {
                    Some(Control::Stop) => Some(self.halt()),
                    Some(Control::Pause) => Some(self.hold("the person said wait")),
                    _ if self.partial.running || so_far.trim().is_empty() => None,
                    _ => Some(self.speech()),
                }
            }
            Inbound::Voice(VoiceEvent::Final { text }) if self.partial.running => {
                self.defer(Inbound::Voice(VoiceEvent::Final { text }))
            }
            Inbound::Voice(VoiceEvent::Final { text }) => {
                self.transcript(&text, "", true);
                self.words(text)
            }
            Inbound::Voice(VoiceEvent::Paused { text })
                if !self.partial.running && !text.trim().is_empty() =>
            {
                Some(self.speech())
            }
            Inbound::Voice(VoiceEvent::Failed { kind, message }) => {
                self.note(Event::Problem, &format!("could not hear: {message}"));
                self.send(UiEvent::Say { text: message });
                let lost = kind.loses_words() && !self.partial.running;
                lost.then(|| self.hold("the person's words were lost"))
            }
            Inbound::Voice(VoiceEvent::Language { code }) => {
                self.language = Some(code);
                None
            }
            Inbound::Voice(
                VoiceEvent::Mic { .. }
                | VoiceEvent::Paused { .. }
                | VoiceEvent::Resumed
                | VoiceEvent::NameWatch { .. }
                | VoiceEvent::Called
                | VoiceEvent::Talking { .. }
                | VoiceEvent::Ended { .. },
            ) => None,
        }
    }

    fn defer(&mut self, input: Inbound) -> Option<Interrupt> {
        self.deferred.push_back(input);
        None
    }

    /// The person speaks to him, which makes everything planned so far stale.
    fn speech(&mut self) -> Interrupt {
        // Only their words or Resume end a takeover. A noise does not.
        if let Err(ControlError::UserTakeover) = self.world.guard.check(self.epoch) {
            return self.hold("the person took over");
        }
        if let Err(stopped) = self.renew() {
            return stopped;
        }
        self.note(Event::Interrupted, "the person began to speak");
        Interrupt::Speech
    }

    fn words(&mut self, text: String) -> Option<Interrupt> {
        match control(&text) {
            Some(Control::Stop) => Some(self.halt()),
            Some(Control::Pause) => Some(self.hold("the person said wait")),
            Some(Control::Resume) => None,
            None if text.trim().is_empty() => None,
            None if self.is_aside(&text) => {
                match aside(&text) {
                    Some(Aside::StopWaiting) => self.stop_all_waits(),
                    // In a lesson the drawing is the lesson.
                    _ if self.task.lesson.is_on => return Some(self.halt()),
                    _ => self.clear_drawing(),
                }
                None
            }
            None => Some(self.renew().err().unwrap_or(Interrupt::Words(text))),
        }
    }

    /// Whether these words are about something beside the work in hand, which goes on.
    pub(super) fn is_aside(&self, words: &str) -> bool {
        match aside(words) {
            Some(Aside::StopWaiting) => true,
            Some(Aside::Clear) => self.shows_drawing(),
            None => false,
        }
    }

    /// Nothing moves until the person says so.
    pub(super) async fn wait_for_resume(&mut self) -> Result<(), Interrupt> {
        self.wait_for_person_until(Until::Told).await
    }

    /// The same, but goes on by itself once the person has finished what was left to them.
    pub(super) async fn wait_for_person_until(&mut self, until: Until) -> Result<(), Interrupt> {
        let began = Instant::now();
        let pause = self.config.pace.typing_pause;
        // Whoever has told him to wait, or lost their words, has something to say to him.
        let awaits = match until {
            Until::Told => Awaits::Request,
            Until::Entered | Until::Typed => Awaits::Nothing,
        };
        let mut handed = Handed::new(until);
        let mut look = interval(self.config.pace.watch.max(pause / 10));
        look.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let result = loop {
            let input = tokio::select! {
                biased;
                input = self.inputs.recv() => match self.receive(input, awaits) {
                    Some(input) => input,
                    None => continue,
                },
                _ = look.tick() => {
                    // Whoever is speaking right now has more to say about it.
                    if self.phase == Phase::Yielded
                        && handed.is_over(self.world.perceive.entry(), pause)
                    {
                        self.note(Event::HandOff, "the person is done");
                        break Ok(());
                    }
                    continue;
                }
            };
            match &input {
                Some(Inbound::Ui(UiCommand::Resume)) => break Ok(()),
                Some(
                    Inbound::Ui(UiCommand::Submit { text })
                    | Inbound::Voice(VoiceEvent::Final { text }),
                ) if control(text) == Some(Control::Resume) => {
                    break Ok(());
                }
                _ => {}
            }
            let shown = match &input {
                Some(
                    Inbound::Ui(UiCommand::StartListening)
                    | Inbound::Voice(VoiceEvent::Mic { open: true }),
                ) => Some(Phase::Listening),
                Some(Inbound::Voice(
                    VoiceEvent::Mic { open: false }
                    | VoiceEvent::Failed { .. }
                    | VoiceEvent::Ended { .. },
                )) => Some(Phase::Yielded),
                _ => None,
            };
            match self.sort(input) {
                Some(Interrupt::Speech | Interrupt::Held) | None => {}
                Some(other) => break Err(other),
            }
            if let Some(phase) = shown.filter(|p| *p != self.phase) {
                self.phase(phase);
            }
            self.click_meanwhile(true).await;
        };
        self.hearing = Hearing::default();
        self.task.waited += began.elapsed();
        result
    }

    /// Show a card and wait for as long as it takes. Only the buttons count: a spoken "yes" could
    /// come from the speakers, and any speech voids the card.
    pub(super) async fn decide(&mut self, card: Approval) -> Result<Decision, Interrupt> {
        let id = card.id.clone();
        self.note(
            Event::Approval,
            &format!("asked: {} {} in {}", card.verb, card.target, card.app),
        );
        self.phase(Phase::Asking);
        self.send(UiEvent::ApprovalNeeded { approval: card });
        let result = self
            .wait_for_person(Awaits::Card, |command| match command {
                UiCommand::Approve { id: i } if *i == id => Some(Decision::Approved),
                UiCommand::Decline { id: i } if *i == id => Some(Decision::Declined),
                _ => None,
            })
            .await;
        self.send(UiEvent::ApprovalClosed { id: id.clone() });
        let word = match &result {
            Ok(Decision::Approved) => "approved",
            Ok(Decision::Declined) => {
                self.gate.decline(&id);
                "declined"
            }
            Err(_) => "closed without an answer",
        };
        self.note(Event::Approval, word);
        result
    }

    /// Ask in words. The answer is the person speaking, so it can widen the task.
    pub(super) async fn question(&mut self, text: &str) -> Result<String, Interrupt> {
        let id = self.next_id("q");
        self.phase(Phase::Asking);
        self.send(UiEvent::Question {
            id: id.clone(),
            text: text.into(),
        });
        let answer = self
            .wait_for_person(Awaits::Words, |command| match command {
                UiCommand::Answer { id: i, text } if *i == id && !text.trim().is_empty() => {
                    Some(text.clone())
                }
                _ => None,
            })
            .await?;
        if control(&answer) == Some(Control::Stop) {
            return Err(self.halt());
        }
        self.renew()?;
        // "Okafor. Remember that Sam means Sam Okafor." If that is all they say, it is the answer as well.
        let answer = Some(self.keep_along(&answer))
            .filter(|rest| !rest.is_empty())
            .unwrap_or(answer);
        self.gate.add_words(&answer, self.epoch);
        // "Only to Sam" says how it should be done after all, and "no, leave it" does not.
        if !policy::rules_something_out(&answer) {
            self.task.loops.allow_again();
        }
        self.context.sync(&self.world.shelf.memory(), &answer);
        self.context.answer(&answer);
        self.note(Event::Words, &answer);
        self.task.words.push(answer.clone());
        Ok(answer)
    }

    async fn wait_for_person<T>(
        &mut self,
        awaits: Awaits,
        mut pick: impl FnMut(&UiCommand) -> Option<T>,
    ) -> Result<T, Interrupt> {
        let began = Instant::now();
        let mut watch = interval(self.config.pace.watch);
        watch.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let result = loop {
            let input = tokio::select! {
                biased;
                input = self.inputs.recv() => match self.receive(input, awaits) {
                    Some(input) => input,
                    None => continue,
                },
                _ = watch.tick() => {
                    // The person needs the mouse to answer, so only a stop counts here.
                    match self.world.guard.check(self.epoch) {
                        Ok(()) | Err(ControlError::UserTakeover) => continue,
                        Err(_) => break Err(self.halt()),
                    }
                }
            };
            if let Some(Inbound::Ui(command)) = &input
                && let Some(t) = pick(command)
            {
                break Ok(t);
            }
            if let Some(i) = self.sort(input) {
                break Err(i);
            }
            self.click_meanwhile(false).await;
        };
        self.task.waited += began.elapsed();
        result
    }
}
