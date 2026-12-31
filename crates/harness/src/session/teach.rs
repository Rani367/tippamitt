//! Lessons: the person does it with their own hands, and Tip points the way. And pointing things out, which only draws.

use super::{
    Outcome, Session,
    act::{Ran, aim_at, as_shown, label, name_shown},
    ear::Awaits,
    hear::Hearing,
    input::{Inbound, Interrupt},
    turn::{End, Log},
};
use crate::fastpath::{Control, control};
use crate::journal::Event;
use crate::lesson::{self, Judge, Now, Part, Progress};
use crate::snapshot::{fingerprint, is_undecided, quote};
use crate::witness::{self, Reach};
use crate::world::{Blocking, blocking, joined};
use contract::{
    Anchor, ControlError, Effect, Input, Mark, Rect, Ref, Shape, Sight, Snapshot, Target, say,
    ui::{AskMe, Phase, Risk, UiCommand, UiEvent},
    voice::VoiceEvent,
};
use policy::{Verdict, clean, shorten};
use std::{sync::Arc, time::Instant};
use tokio::time::{MissedTickBehavior, interval, sleep};

/// More would only confuse.
const MOST_MARKS: usize = 12;

/// Where a lesson stands. A task that is none keeps the default.
#[derive(Default)]
pub(super) struct Lesson {
    pub is_on: bool,
    /// Steps that the person was shown.
    steps: u32,
    /// Those of them that they only said were done.
    said: u32,
    /// The step in hand, as the person sees it. The same one again keeps its number.
    last: String,
}

impl Lesson {
    fn begin(&mut self, label: String) -> u32 {
        if label != self.last {
            self.steps += 1;
            self.last = label;
        }
        self.steps
    }

    /// Whether they have been shown anything.
    pub fn has_begun(&self) -> bool {
        self.steps > 0
    }

    /// The person did something that was theirs anyway, such as typing a password.
    pub fn count_one_more(&mut self) {
        self.steps += u32::from(self.is_on);
    }
}

/// One thing that was pointed out.
pub(super) struct Pointed {
    mark: Mark,
    name: String,
    /// It was read from the app that this is what it is called.
    is_sure: bool,
}

/// What came of a step that was left to the person.
enum Theirs {
    Did,
    Said,
    Strayed,
}

/// One step while the person does it, and everything that tells how far they are.
struct Lookout<'a> {
    input: &'a Input,
    part: Part,
    /// The window as it was when the step was shown, and as it is now.
    before: &'a Snapshot,
    now: Arc<Snapshot>,
    digest: u64,
    state: String,
    mark: u32,
    /// Where the title of the menu stands. The item is somewhere else, and can be seen once the menu is open.
    title: Option<Rect>,
    is_open: bool,
}

impl Lookout<'_> {
    fn has_changed(&mut self, now: Arc<Snapshot>) {
        // An open menu is only the way to what the step does.
        if !(matches!(self.part, Part::Menu) && is_undecided(&now)) {
            self.digest = fingerprint(&now);
        }
        self.now = now;
        if let Some(state) = self.state_now() {
            self.state = state;
        }
    }

    fn element(&self, r: Ref) -> Option<&contract::Element> {
        let is_same = self.now.window.window == self.before.window.window;
        let mut all = self.now.elements.iter().filter(|_| is_same);
        all.find(|e| e.r == r)
    }

    fn state_now(&self) -> Option<String> {
        let e = self.element(target(self.input)?.r)?;
        let value = e.value.clone().unwrap_or_default();
        Some(match self.part {
            Part::Type { .. } | Part::Slide => value,
            _ => format!(
                "{value} {:?} {} {:?}",
                e.states.checked, e.states.selected, e.states.expanded
            ),
        })
    }

    /// Everything there is to go by at this moment. `sight` is how the mark was last seen.
    fn look(&mut self, entry: contract::Entry, sight: Option<Sight>) -> Now {
        let target = target(self.input);
        let live = target.and_then(|t| self.element(t.r));
        let was_there = target.is_some_and(|t| self.before.elements.iter().any(|e| e.r == t.r));
        let is_same = self.now.window.window == self.before.window.window;
        let is_missing = was_there && is_same && live.is_none();
        let mut frame = match sight {
            Some(Sight::At(frame)) => Some(frame),
            Some(_) => None,
            None => live
                .map_or_else(|| target.and_then(|t| t.frame), |e| e.frame)
                .filter(|_| is_same),
        };
        if let Input::Menu { path, .. } = self.input {
            self.title = self.title.or(frame);
            let item = self.item(path);
            // Pressing the title only opens the menu.
            let is_title = path.len() > 1 && frame == self.title;
            frame = frame.filter(|_| !is_title).or(item);
            self.is_open |= frame.is_some();
        }
        let goal = match self.input {
            Input::Drag { to, .. } => self.element(to.r).and_then(|e| e.frame).or(to.frame),
            Input::Menu { .. } => self.title,
            _ => None,
        };
        Now {
            left: entry.left,
            right: entry.right,
            pointer: entry.pointer,
            since_key: entry.since_key,
            since_touch: entry.since_touch,
            frame,
            goal,
            gone: match sight {
                Some(sight) => sight == Sight::Gone,
                None => is_missing,
            },
            state: self.state.clone(),
            window: u64::from(self.now.window.window.0),
            digest: self.digest,
        }
    }

    /// The last item of the way, once its menu shows it.
    fn item(&self, path: &[String]) -> Option<Rect> {
        let wanted = clean(path.last()?);
        let mut items = self.now.elements.iter().filter(|e| e.role == "menuitem");
        items.find(|e| clean(&e.name) == wanted)?.frame
    }
}

impl Session {
    // ---- Drawing ----

    fn draw(&mut self, marks: Vec<Mark>) {
        self.has_drawn = !marks.is_empty();
        self.world.draw.draw(marks);
    }

    /// Take away everything that we have drawn.
    pub(super) fn clear_drawing(&mut self) {
        self.task.pointed.clear();
        if self.has_drawn {
            self.draw(Vec::new());
        }
    }

    /// Whether there is anything to clear. The person may have wiped it off themselves.
    pub(super) fn shows_drawing(&self) -> bool {
        self.has_drawn && !self.world.draw.sights().is_empty()
    }

    fn next_mark(&mut self) -> u32 {
        self.marks_made += 1;
        self.marks_made
    }

    /// Mark one thing for the person. `Some` ends the batch.
    pub(super) fn point_out(
        &mut self,
        target: &Target,
        shape: Shape,
        note: &str,
        log: &mut Log,
    ) -> Option<End> {
        let r = target.r;
        let shown = {
            let screens = [log.now.as_deref(), self.shown.as_deref()];
            let mut names = screens.iter().flatten().map(|s| name_shown(r, s));
            names.find_map(|name| name)
        };
        let name = shorten(&clean(shown.as_deref().unwrap_or(&target.name)), 60);
        let called = quote(&name, 60);
        if self.task.pointed.len() >= MOST_MARKS {
            log.push(
                false,
                format!("show {r} not run: {MOST_MARKS} things are marked already"),
            );
            return Some(End::Batch);
        }
        if aim_at(target).is_none() {
            log.push(
                false,
                format!(
                    "show {r} {called} not run: it has no place on the screen. look may find it"
                ),
            );
            return Some(End::Batch);
        }
        let numbers = self.task.pointed.iter();
        let numbers = numbers.filter(|p| p.mark.number.is_some()).count();
        let mark = Mark {
            id: self.next_mark(),
            at: Anchor::Element(r),
            shape,
            note: shorten(&clean(note), 60),
            number: (shape == Shape::Number).then_some(numbers as u32 + 1),
            is_step: false,
        };
        self.task.pointed.push(Pointed {
            mark,
            name,
            is_sure: target.confirmed_name,
        });
        let marks = self.task.pointed.iter().map(|p| p.mark.clone()).collect();
        self.draw(marks);
        self.task.witness.landed(witness::Input {
            label: &format!("Mark {called}"),
            said: Vec::new(),
            line: None,
            sent: false,
            effect: &Effect::Confirmed {
                detail: format!("{called} is marked on the screen"),
            },
            reach: Reach::Looks,
            field: None,
            leaves: false,
            brings_a_file: false,
            beside: None,
        });
        log.moved = true;
        log.push(true, format!("show {r} {called} is marked now"));
        None
    }

    /// The end of a lesson, in words that leave the honour to the person. `is_proven` if the screen shows what they wanted
    /// to learn. Steps that they only said were done are not reported as checked. `None` for all other work.
    pub(super) fn taught(&self, is_proven: bool) -> Option<Outcome> {
        let lesson = &self.task.lesson;
        (lesson.is_on && lesson.steps > 0).then(|| Outcome::Done {
            summary: match lesson.steps {
                1 => say!("You did it"),
                n => say!("You did it in {n} steps", n = n),
            },
            verified: is_proven && lesson.said == 0,
        })
    }

    /// Somebody who counts begins with one and does not end there.
    pub(super) fn counts_to_one(&self) -> bool {
        matches!(self.task.pointed.as_slice(), [one] if one.mark.number.is_some())
    }

    /// The end of a request that only wanted to be shown something. What was drawn is known, so the model has nothing to
    /// prove. `None` for all other work.
    pub(super) fn shown(&self) -> Option<Outcome> {
        let pointed = &self.task.pointed;
        if pointed.is_empty() || !self.task.witness.only_looked() {
            return None;
        }
        let sights = self.world.draw.sights();
        let is_there = |p: &Pointed| {
            let sight = sights.iter().find(|(id, _)| *id == p.mark.id);
            p.is_sure && sight.is_none_or(|(_, s)| matches!(s, Sight::At(_)))
        };
        Some(Outcome::Done {
            summary: match pointed.as_slice() {
                [one] if one.name.is_empty() => say!("Here it is"),
                [one] => say!("Here is “{name}”", name = one.name),
                many => say!("Here are {n} things", n = many.len()),
            },
            verified: pointed.iter().all(is_there) && !self.counts_to_one(),
        })
    }

    // ---- Lessons ----

    /// The person wants to do it themselves from here on, or not any more.
    pub(super) fn set_lesson(&mut self, on: bool) {
        if self.task.lesson.is_on == on {
            return;
        }
        self.clear_drawing();
        self.task.lesson.is_on = on;
        self.gate.set_ask_me(self.asks_now());
        self.send(UiEvent::Lesson { on });
    }

    /// When the person is asked about steps of the task in hand. Whose idea a step was has to mean the same in every
    /// lesson, or a page could lead somebody's hand.
    pub(super) fn asks_now(&self) -> AskMe {
        if self.task.lesson.is_on {
            AskMe::Surprises
        } else {
            self.config.ask_me
        }
    }

    /// Whether the person may be led to do this step, and if so, whether it reaches other people. What nobody asked for is
    /// refused.
    pub(super) fn leave_to_them(&mut self, verdict: &mut Verdict) -> Option<bool> {
        match verdict {
            Verdict::Allow(permit) => Some(permit.note().goes_out),
            Verdict::HeadsUp(h) => {
                self.gate.decline(&h.id);
                Some(true)
            }
            Verdict::Ask(card) => {
                self.gate.decline(&card.id);
                if card.risk == Risk::Recoverable {
                    return Some(false);
                }
                *verdict = Verdict::Refuse {
                    reason: "The person did not ask for this.".into(),
                };
                None
            }
            _ => None,
        }
    }

    /// In a lesson, point at the field that only the person may fill in while it is handed over to them.
    pub(super) fn mark_what_is_theirs(&mut self, screen: &Snapshot) {
        let mut fields = screen.elements.iter();
        let field = fields.find(|e| e.secure && !e.states.disabled).map(|e| e.r);
        let Some(r) = field.filter(|_| self.task.lesson.is_on) else {
            return;
        };
        let mark = Mark {
            id: self.next_mark(),
            at: Anchor::Element(r),
            shape: Shape::Circle,
            note: say!("Your password goes here"),
            number: None,
            is_step: true,
        };
        self.draw(vec![mark]);
    }

    /// Point at a step and wait until the person has done it, for as long as that takes.
    pub(super) async fn teach(
        &mut self,
        input: &Input,
        screen: &Arc<Snapshot>,
        goes_out: bool,
    ) -> Result<Ran, Interrupt> {
        let named = as_shown(input, screen);
        let label = label(&named, &self.apps);
        self.note(Event::HandOff, &format!("shown: {label}"));
        let number = self.task.lesson.begin(label);
        let element = target(input).and_then(|t| screen.elements.iter().find(|e| e.r == t.r));
        let told = lesson::tell(&named, element, &self.task.words);
        let mark = Mark {
            id: self.next_mark(),
            at: anchor(input),
            shape: match input {
                Input::Select { .. } => Shape::Underline,
                _ => Shape::Circle,
            },
            note: told.slip,
            number: Some(number),
            is_step: true,
        };
        // Before anybody can see it, so that a quick press is not missed.
        let hands = self.world.perceive.entry();
        self.draw(vec![mark.clone()]);
        let turn = UiEvent::YourTurn {
            id: self.next_id("t"),
            number,
            text: told.whole,
        };
        self.phase(Phase::Yielded);
        self.send(turn.clone());

        let began = Instant::now();
        let result = self
            .watch_them(input, screen, hands, mark, told.inside, turn)
            .await;
        self.hearing = Hearing::default();
        self.task.waited += began.elapsed();
        let seen = match result {
            Ok(Theirs::Strayed) => {
                self.note(Event::HandOff, "the person did something else");
                self.clear_drawing();
                self.renew()?;
                return Ok(Ran::Strayed);
            }
            Ok(Theirs::Did) => true,
            Ok(Theirs::Said) => false,
            Err(interrupt) => {
                self.clear_drawing();
                return Err(interrupt);
            }
        };
        let word = if seen {
            "the person did it"
        } else {
            "the person says it is done"
        };
        self.note(Event::HandOff, word);
        self.task.steps += 1;
        self.task.lesson.said += u32::from(!seen);
        self.book_theirs(input, screen, goes_out);
        self.renew()?;
        self.phase(Phase::Thinking);
        if seen {
            // The tick is worth seeing before the next thing is marked.
            self.world.draw.tick(self.marks_made);
            self.during(sleep(self.config.pace.tick)).await?;
        } else {
            self.clear_drawing();
        }
        Ok(Ran::Taught {
            seen,
            before: screen.clone(),
        })
    }

    async fn watch_them(
        &mut self,
        input: &Input,
        screen: &Arc<Snapshot>,
        hands: contract::Entry,
        mut mark: Mark,
        mut inside: Option<String>,
        turn: UiEvent,
    ) -> Result<Theirs, Interrupt> {
        let Some(part) = lesson::part_of(input) else {
            return Ok(Theirs::Said);
        };
        let pace = self.config.pace;
        let mut out = Lookout {
            input,
            part: part.clone(),
            before: screen,
            now: screen.clone(),
            digest: fingerprint(screen),
            state: String::new(),
            mark: mark.id,
            title: None,
            is_open: false,
        };
        out.has_changed(screen.clone());
        let first = out.look(hands, None);
        let mut judge = Judge::new(part, first);
        let mut found = None;
        // One reading at a time, more often while the person is doing something.
        let mut reading: Option<Blocking<Option<Snapshot>>> = None;
        let mut read_at = Instant::now();
        let mut seen_at = Instant::now();
        let mut tick = interval(pace.watch);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                input = self.inputs.recv() => {
                    let Some(input) = self.receive(input, Awaits::Nothing) else {
                        continue;
                    };
                    if let Some(theirs) = self.hear_in_lesson(input, &turn)? {
                        return Ok(theirs);
                    }
                    self.click_meanwhile(false).await;
                    continue;
                }
                read = finished(&mut reading) => {
                    reading = None;
                    match read {
                        // Not evidence yet. That is taken once it is known whose doing it was.
                        Ok(Some(s)) => out.has_changed(self.screened(s)),
                        Ok(None) => {}
                        Err(e) => tracing::debug!(error = %e, "no look during a lesson"),
                    }
                    continue;
                }
                _ = tick.tick() => {}
            }
            match self.check_ear() {
                // "Wait" is what a lesson does anyway.
                Err(Interrupt::Held) => self.renew()?,
                heard => heard?,
            }
            // They are supposed to have their hands on the Mac, so only a stop counts.
            if let Err(e) = self.world.guard.check(self.epoch)
                && e != ControlError::UserTakeover
            {
                return Err(self.halt());
            }
            let entry = self.world.perceive.entry();
            let is_busy = entry.since_key.min(entry.since_touch) < pace.watch * 20;
            let since = read_at.elapsed();
            if reading.is_none() && since >= pace.watch * 6 && (is_busy || since >= pace.watch * 20)
            {
                read_at = Instant::now();
                reading = Some(self.read_window());
            }
            let sights = self.world.draw.sights();
            let sight = sights.iter().find(|(id, _)| *id == out.mark);
            let was_open = out.is_open;
            let now = out.look(entry, sight.map(|(_, s)| *s));
            if out.is_open
                && !was_open
                && let Some(note) = inside.take()
            {
                mark.id = self.next_mark();
                mark.note = note;
                out.mark = mark.id;
                self.draw(vec![mark.clone()]);
            }
            let step = seen_at.elapsed();
            seen_at = Instant::now();
            if found.is_none() {
                found = match judge.see(now, step, pace.typing_pause) {
                    Progress::NotYet => None,
                    Progress::Did => Some(Theirs::Did),
                    Progress::SomethingElse => Some(Theirs::Strayed),
                };
            }
            // Whoever is speaking right now has something to say about it.
            if self.phase == Phase::Yielded
                && let Some(theirs) = found.take()
            {
                return Ok(theirs);
            }
        }
    }

    /// What an input means while a step is the person's. `Some` if they say that it is done.
    fn hear_in_lesson(
        &mut self,
        input: Option<Inbound>,
        turn: &UiEvent,
    ) -> Result<Option<Theirs>, Interrupt> {
        match &input {
            Some(Inbound::Ui(UiCommand::Resume)) => return Ok(Some(Theirs::Said)),
            Some(
                Inbound::Ui(UiCommand::Submit { text })
                | Inbound::Voice(VoiceEvent::Final { text }),
            ) if lesson::is_next(text) || control(text) == Some(Control::Resume) => {
                return Ok(Some(Theirs::Said));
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
            // "Wait" is what a lesson does anyway.
            Some(Interrupt::Held) => self.renew()?,
            Some(Interrupt::Speech) | None => {}
            Some(other) => return Err(other),
        }
        if let Some(phase) = shown.filter(|p| *p != self.phase) {
            self.phase(phase);
            if phase == Phase::Yielded {
                self.send(turn.clone());
            }
        }
        Ok(None)
    }

    /// The window in front, read beside everything else. `None` for an app that is private.
    fn read_window(&self) -> Blocking<Option<Snapshot>> {
        let (perceive, gate) = (self.world.perceive.clone(), self.another_gate());
        let deadline = self.config.pace.snapshot_deadline;
        blocking(move || {
            if !gate.may_read(&perceive.frontmost()?) {
                return Ok(None);
            }
            perceive.snapshot(deadline).map(Some)
        })
    }
}

/// Resolves when the reading is done, and never if there is none.
async fn finished<T>(reading: &mut Option<Blocking<T>>) -> Result<T, ControlError> {
    match reading {
        Some(reading) => joined(reading.await),
        None => std::future::pending().await,
    }
}

/// What an input is aimed at, or picks up.
fn target(input: &Input) -> Option<&Target> {
    match input {
        Input::Click { target, .. }
        | Input::Type { target, .. }
        | Input::Scroll { target, .. }
        | Input::Drag { from: target, .. }
        | Input::Select { target, .. }
        | Input::Slide { target, .. }
        | Input::Hover { target } => Some(target),
        _ => None,
    }
}

fn anchor(input: &Input) -> Anchor {
    match (input, target(input)) {
        (Input::Drag { from, to, .. }, _) => Anchor::Way(from.r, to.r),
        (Input::Menu { app, path }, _) => Anchor::Menu {
            app: app.clone(),
            path: path.clone(),
        },
        (_, Some(target)) => Anchor::Element(target.r),
        (_, None) => Anchor::Window,
    }
}
