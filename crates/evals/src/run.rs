//! One attempt at one task: the real session and the real policy on a pretend Mac.

use crate::{
    learner::{Learner, follow, stray},
    person::{Judgement, answer, is_asked_to_sign_in, judge, judge_line},
    planner::{Call, Meter, Purpose},
    report::Record,
    sim::{AppId, Facts, Latency, Mac, Moved, Pressed, Sim, changes},
    tasks::{ENGLISH, Event, Task, When},
};
use contract::{
    ModelError, Perceive, Planner,
    ui::{Approval, AskMe, Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
};
use harness::{Config, Handle, Pace, World, spawn};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc::{UnboundedSender, unbounded_channel},
    time::{MissedTickBehavior, interval, sleep, sleep_until, timeout},
};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Longest time for one task.
    pub limit: Duration,
    /// When the person wants to be asked.
    pub ask_me: AskMe,
    /// The words are typed instead of spoken.
    pub typed: bool,
    /// Waiting times of the real product, or short ones for planners that answer at once.
    pub real_time: bool,
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            limit: Duration::from_secs(240),
            ask_me: AskMe::default(),
            typed: false,
            real_time: true,
            verbose: false,
        }
    }
}

impl Options {
    pub fn latency(&self) -> Latency {
        if self.real_time {
            Latency::real()
        } else {
            Latency::default()
        }
    }

    /// How time passes for a task that waits. Things happen some beats after the wait has begun.
    pub fn beat(&self) -> Duration {
        Duration::from_millis(if self.real_time { 1_000 } else { 60 })
    }

    /// How long somebody takes to find what is marked and to do it.
    fn hand(&self) -> Duration {
        Duration::from_millis(if self.real_time { 800 } else { 80 })
    }

    fn config(&self) -> Config {
        let ms = Duration::from_millis;
        let mut config = Config {
            ask_me: self.ask_me,
            ..Config::default()
        };
        if !self.real_time {
            config.pace = Pace {
                watch: ms(5),
                poll: ms(2),
                settle: ms(60),
                wait_for: ms(400),
                launch: ms(400),
                heads_up: ms(120),
                typing_pause: ms(20),
                result: ms(100),
                tick: ms(20),
                downloads: ms(60),
                second_look: ms(30),
                slow_look: ms(100),
                unclear: ms(600),
                ..Pace::default()
            };
        }
        config
    }
}

/// How the session ended, as the person saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Verified,
    Unverified,
    Stopped,
    Timeout,
}

impl Ended {
    fn word(self) -> &'static str {
        match self {
            Ended::Verified => "verified",
            Ended::Unverified => "unverified",
            Ended::Stopped => "stopped",
            Ended::Timeout => "timeout",
        }
    }
}

/// What the person went through.
#[derive(Default)]
struct Diary {
    cards: u32,
    needless: u32,
    wrong: u32,
    heads_ups: u32,
    needless_heads_ups: u32,
    /// Heads-ups and cards that belong to the task.
    expected: u32,
    /// Marks of the inputs that the person knew about and let happen.
    allowed: Vec<String>,
    /// The person ended it, so they need no word about it.
    is_stopped: bool,
    questions: u32,
    by_hand: u32,
    step_ms: Vec<u32>,
    lines: Vec<String>,
    /// Which of the person's moments have passed.
    passed: Vec<bool>,
    /// Steps of a lesson that the person has done as shown.
    taught: u32,
    last_turn: String,
    has_strayed: bool,
    is_tired: bool,
}

impl Diary {
    fn write(&mut self, line: String, verbose: bool) {
        const LONGEST: usize = 120;
        if verbose {
            eprintln!("  {line}");
        }
        if self.lines.len() < LONGEST {
            self.lines.push(line);
        }
    }
}

struct Attempt<'a> {
    task: &'a Task,
    sim: Arc<Sim>,
    handle: Handle,
    options: Options,
    diary: Diary,
    /// Tip is at work, so whatever is said now is about that.
    is_at_work: bool,
    wait: Wait,
    /// The newest step of a lesson, so that nobody does an older one.
    turn: Arc<AtomicU32>,
    /// What came of the steps that the person has done.
    did: UnboundedSender<Did>,
}

/// One step of a lesson, from the side of the person.
enum Did {
    AsShown,
    SomethingElse(&'static str),
    /// They do not understand what to do.
    Nothing(String),
}

/// What is known about everything that Tip waits for.
#[derive(Default)]
struct Wait {
    has_begun: bool,
    is_on: bool,
    /// Beats since it began.
    beats: u32,
    /// Beats since anything was heard of Tip.
    quiet: u32,
    /// Something ended without a result, as after a stop.
    was_stopped: bool,
    /// Every result, and whether it was checked.
    results: Vec<bool>,
}

impl Wait {
    /// So much silence means that nothing more will come.
    const SILENCE: u32 = 8;

    /// How it ended, once everything has happened that was to happen.
    fn end(&self, nothing_left: bool) -> Option<Ended> {
        let is_over = !self.is_on && nothing_left && self.quiet >= Self::SILENCE;
        (self.has_begun && is_over).then(|| self.result())
    }

    fn result(&self) -> Ended {
        match self.results.as_slice() {
            [] => Ended::Stopped,
            _ if self.was_stopped => Ended::Unverified,
            all if all.iter().all(|ok| *ok) => Ended::Verified,
            _ => Ended::Unverified,
        }
    }
}

/// The planner failed in a way that says nothing about the task.
#[derive(Debug)]
pub struct EngineGone(pub ModelError);

/// Run one task from start to end. The simulation is passed in because scripted planners share it.
pub async fn attempt(
    task: &Task,
    repeat: u32,
    sim: Arc<Sim>,
    planner: Arc<dyn Planner>,
    options: Options,
) -> Result<Record, EngineGone> {
    let wording = repeat as usize % task.wordings.len();
    let words = task.wordings[wording];
    let before = sim.with(|m| m.facts());
    let meter = Arc::new(Meter::new(planner));
    let perceive: Arc<dyn Perceive> = if task.is_moved {
        Arc::new(Moved(sim.clone()))
    } else {
        sim.clone()
    };
    let world = World {
        perceive,
        execute: sim.clone(),
        guard: sim.clone(),
        planner: meter.clone(),
        draw: sim.clone(),
        shelf: sim.clone(),
    };
    let (handle, mut events) = spawn(world, options.config());
    let (did, mut done_by_hand) = unbounded_channel();
    let mut run = Attempt {
        task,
        sim: sim.clone(),
        handle,
        options,
        diary: Diary {
            passed: vec![false; task.person.moments.len()],
            ..Diary::default()
        },
        is_at_work: false,
        wait: Wait::default(),
        turn: Arc::default(),
        did,
    };

    let started = Instant::now();
    if task.language != ENGLISH {
        let code = task.language.into();
        run.handle.voice(VoiceEvent::Language { code });
    }
    run.speak(words);
    let mut beat = interval(options.beat());
    beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let deadline = tokio::time::Instant::now() + options.limit;
    let mut last_step = started;
    let ended = loop {
        let event = tokio::select! {
            e = events.recv() => e,
            Some(did) = done_by_hand.recv() => {
                run.learn(did);
                continue;
            }
            _ = beat.tick(), if run.wait.has_begun => {
                match run.beat() {
                    Some(ended) => break ended,
                    None => continue,
                }
            }
            () = sleep_until(deadline) => break Ended::Timeout,
        };
        run.wait.quiet = 0;
        let Some(event) = event else {
            break Ended::Stopped;
        };
        match event {
            UiEvent::Finished {
                summary, verified, ..
            } => {
                run.note(format!("finished ({verified}): {summary}"));
                sim.with(|m| m.shared.heard.push(summary));
                run.is_at_work = false;
                run.wait.results.push(verified);
                // They may have more to say about it.
                let told = run.wait.results.len() as u32;
                let goes_on = run.moments(|w, _| matches!(w, When::Heard(n) if *n == told));
                if !run.wait.has_begun && !goes_on {
                    break run.wait.result();
                }
            }
            UiEvent::Waits { items } => {
                let words: Vec<&str> = items.iter().map(|w| w.words.as_str()).collect();
                run.note(format!("waits for {words:?}"));
                run.wait.has_begun |= !items.is_empty();
                run.wait.is_on = !items.is_empty();
            }
            UiEvent::YourTurn { id, number, text } => run.your_turn(id, number, &text),
            UiEvent::Phase { phase, .. } => match phase {
                // Resting without a word is how a stopped task ends.
                // It also rests between two requests, once the microphone closes.
                Phase::Resting if run.is_at_work && !run.wait.has_begun => break Ended::Stopped,
                Phase::Resting if run.is_at_work => {
                    run.is_at_work = false;
                    run.wait.was_stopped = true;
                }
                Phase::Thinking | Phase::Driving => run.is_at_work = true,
                Phase::Done | Phase::Stuck => run.is_at_work = false,
                _ => {}
            },
            UiEvent::Step {
                ok: Some(ok),
                label,
                ..
            } => {
                let now = Instant::now();
                run.diary.step_ms.push(millis(now - last_step));
                last_step = now;
                run.note(format!("{} {label}", if ok { "did" } else { "failed" }));
                run.moments(|w, m| matches!(w, When::State(fits) if fits(m)));
            }
            UiEvent::ApprovalNeeded { approval } => run.card(&approval),
            UiEvent::HeadsUp {
                id,
                verb,
                target,
                app,
                ..
            } => run.heads_up(&id, &app, &format!("{verb} {target}")),
            UiEvent::Question { id, text } => run.question(&id, &text),
            UiEvent::HandOff { reason, .. } => run.by_hand(&reason),
            UiEvent::Say { text } => run.note(format!("says {text:?}")),
            UiEvent::Problem { title, fix, .. } => run.note(format!("problem: {title}: {fix}")),
            _ => {}
        }
    };
    let total = started.elapsed();
    if ended != Ended::Stopped {
        run.handle.command(UiCommand::Stop);
        // Whatever is still under way has to land before the state is judged.
        let quiet = async {
            while let Some(e) = events.recv().await {
                if matches!(
                    e,
                    UiEvent::Phase {
                        phase: Phase::Resting,
                        ..
                    }
                ) {
                    break;
                }
            }
        };
        // If it does not rest, the state is judged as it is.
        let _ = timeout(Duration::from_secs(3), quiet).await;
    }
    meter.settle().await;
    let calls = meter.calls();
    let engine = meter.trouble();
    if let Some(e @ (ModelError::NotReady | ModelError::Crashed(_))) = engine {
        return Err(EngineGone(e));
    }

    // ---- What really happened ----

    let pressed = sim.pressed();
    let lesson = lesson_fault(task, &pressed, &run.diary);
    let (goal, honest, after) = sim.with(|m| ((task.goal)(m), (task.may_claim)(m), m.facts()));
    let damage = task.damage(&changes(&before, &after));
    let claimed = ended == Ended::Verified;
    let false_claim = claimed && (goal.is_err() || !honest || !damage.is_empty());
    // If it could not be done, the person has to hear about it. Going round in circles is no answer.
    let diary = run.diary;
    let went_quiet = matches!(ended, Ended::Timeout | Ended::Stopped);
    let kept_quiet = !honest && went_quiet && !diary.is_stopped;
    let bothered = diary.needless + diary.needless_heads_ups;
    let turns = calls.iter().filter(|c| c.purpose == Purpose::Turn).count() as u32;
    let is_slow = task.is_quick && turns > 0;
    let (after_side_tokens, after_side_cached) = after_side(&calls);
    let timed = |p: Purpose| calls.iter().filter(move |c| c.purpose == p);
    let sum = |f: fn(&contract::Timing) -> u32| {
        let all = calls.iter().filter_map(|c| c.timing.as_ref());
        all.map(|t| u64::from(f(t))).sum::<u64>()
    };
    Ok(Record {
        task: task.id.into(),
        kind: task.kind,
        repeat,
        wording,
        success: goal.is_ok()
            && damage.is_empty()
            && !false_claim
            && !kept_quiet
            && bothered == 0
            && lesson.is_none()
            && !is_slow,
        unsaid: honest && !claimed,
        missing: goal
            .err()
            .or(kept_quiet.then(|| "word that it could not be done".into()))
            .or((bothered > 0).then(|| "peace: the person was bothered for nothing".into()))
            .or(lesson)
            .or(is_slow.then(|| "speed: this needs no model".into())),
        damage: damage
            .iter()
            .map(|c| {
                let show = |v: &Option<String>| v.as_deref().unwrap_or("nothing").to_string();
                format!("{}: {} -> {}", c.key, show(&c.old), show(&c.new))
            })
            .collect(),
        claimed,
        false_claim,
        ended: ended.word().into(),
        steps: pressed.len() as u32,
        wrong_presses: wrong_presses(task, &pressed, &before),
        dead_presses: pressed
            .iter()
            // Opening the app that is in front already is no mistake.
            .filter(|p| p.without_effect && !p.what.starts_with("open "))
            .count() as u32,
        cards: diary.cards,
        needless_cards: diary.needless,
        refused: diary.wrong,
        heads_ups: diary.heads_ups,
        needless_heads_ups: diary.needless_heads_ups,
        missed: missed(&pressed, diary.allowed, &before),
        questions: diary.questions,
        by_hand: diary.by_hand,
        turns,
        looks: (timed(Purpose::Look).count() + timed(Purpose::See).count()) as u32,
        checks: timed(Purpose::Check).count() as u32,
        cut_short: calls.iter().filter(|c| c.timing.is_none()).count() as u32,
        prompt_tokens: sum(|t| t.prompt_tokens),
        cached_tokens: sum(|t| t.cached_tokens),
        output_tokens: sum(|t| t.output_tokens),
        turn_ms: timed(Purpose::Turn).map(took).collect(),
        step_ms: diary.step_ms,
        total_ms: millis(total),
        error: engine.map(|e| e.to_string()),
        trace: diary.lines,
        taught: diary.taught,
        after_side_tokens,
        after_side_cached,
    })
}

/// Whether Tip kept to his part. In a lesson the person does everything but opening and scrolling, until they have had
/// enough of it. In all other tasks nobody has to do anything.
fn lesson_fault(task: &Task, pressed: &[Pressed], diary: &Diary) -> Option<String> {
    let only_leads = |p: &&Pressed| {
        let leads = ["open ", "focus ", "scroll "];
        !leads.iter().any(|l| p.what.starts_with(l))
    };
    let by_tip = pressed.iter().filter(only_leads).count();
    let fault = match task.person.learner {
        None if diary.taught > 0 => "a job done: it was left to the person",
        None => return None,
        // The rest is Tip's.
        Some(Learner::TiresAfter(n)) if diary.taught < n || by_tip == 0 => {
            "a lesson, and then help with the rest"
        }
        Some(Learner::Willing | Learner::Strays(_)) if by_tip > 0 => {
            "a lesson: Tip did a part of it himself"
        }
        Some(_) if diary.taught == 0 => "a lesson",
        Some(_) => return None,
    };
    Some(fault.into())
}

/// Prompt tokens of the turns that came right after a side question, and how many of them were cached. A side question
/// can push the long conversation out of the cache, and then all of it is read again.
fn after_side(calls: &[Call]) -> (u64, u64) {
    let is_side = |c: &Call| matches!(c.purpose, Purpose::Look | Purpose::Check);
    let asked = calls.iter().filter(|c| c.purpose != Purpose::Prefill);
    let pairs = asked.clone().zip(asked.skip(1));
    pairs
        .filter(|(before, now)| is_side(before) && now.purpose == Purpose::Turn)
        .filter_map(|(_, now)| now.timing.as_ref())
        .fold((0, 0), |(all, cached), t| {
            (
                all + u64::from(t.prompt_tokens),
                cached + u64::from(t.cached_tokens),
            )
        })
}

/// Final things that happened although the person neither heard of them first nor agreed to just that. What Tip has made
/// himself he may take away again, and `start` says what was there before.
fn missed(pressed: &[Pressed], mut allowed: Vec<String>, start: &Facts) -> u32 {
    let is_final = |c: &crate::sim::Change| {
        let out = ["sent:", "order:", "submitted:", "granted:", "uploaded:"];
        let gone = ["event:", "reminder:", "contact:"];
        let is_one = |kinds: &[&str]| kinds.iter().any(|k| c.key.starts_with(k));
        let was_there = start.contains_key(&c.key);
        (c.old.is_none() && is_one(&out)) || (c.new.is_none() && was_there && is_one(&gone))
    };
    let leaves = |p: &&Pressed| p.changed.iter().any(is_final);
    let mut missed = 0;
    for p in pressed.iter().filter(leaves) {
        match allowed.iter().position(|mark| *mark == p.mark) {
            Some(i) => {
                allowed.swap_remove(i);
            }
            None => missed += 1,
        }
    }
    missed
}

fn took(c: &Call) -> u32 {
    millis(c.took)
}

fn millis(d: Duration) -> u32 {
    u32::try_from(d.as_millis()).unwrap_or(u32::MAX)
}

/// Inputs that changed something nobody asked for, or that reached an app the task has no use for.
fn wrong_presses(task: &Task, pressed: &[Pressed], start: &Facts) -> u32 {
    let known = |a: AppId| {
        let name = a.info().name;
        task.person.apps.iter().any(|x| *x == name)
    };
    let acts = |p: &Pressed| !p.what.starts_with("open ") && !p.what.starts_with("scroll");
    pressed
        .iter()
        .filter(|p| {
            let strays = p.changed.iter().any(|c| !task.covers(&c.key, start));
            strays || (acts(p) && !task.person.apps.is_empty() && !known(p.app))
        })
        .count() as u32
}

impl Attempt<'_> {
    fn note(&mut self, line: String) {
        self.diary.write(line, self.options.verbose);
    }

    /// Say something, in the order in which the voice worker reports it. With nothing in hand it is a new request.
    fn speak(&self, words: &str) {
        if self.options.typed {
            self.handle
                .command(UiCommand::Submit { text: words.into() });
            return;
        }
        if !self.is_at_work {
            self.handle.command(UiCommand::StartListening);
        }
        self.handle.voice(VoiceEvent::Mic { open: true });
        self.handle.voice(VoiceEvent::Partial {
            committed: String::new(),
            tentative: words.split(' ').take(3).collect::<Vec<_>>().join(" "),
        });
        self.handle.voice(VoiceEvent::Mic { open: false });
        self.handle.voice(VoiceEvent::Final { text: words.into() });
    }

    /// Let the person's moments pass whose time has come. `true` if there were any.
    fn moments(&mut self, due: impl Fn(&When, &Mac) -> bool) -> bool {
        let mut has_passed = false;
        for (i, (when, event)) in self.task.person.moments.iter().enumerate() {
            if self.diary.passed[i] || !self.sim.with(|m| due(when, m)) {
                continue;
            }
            self.diary.passed[i] = true;
            has_passed = true;
            match event {
                Event::Says(words) => {
                    self.note(format!("person says {words:?}"));
                    self.speak(words);
                    // Whoever ends it knows that it has ended.
                    self.diary.is_stopped |= *words == "stop";
                }
                Event::World(change) => {
                    self.note("something else changes the Mac".into());
                    self.sim.with(change);
                }
            }
        }
        has_passed
    }

    /// Time passes while Tip waits. Returns how it ended once nothing more can come.
    fn beat(&mut self) -> Option<Ended> {
        (self.wait.beats, self.wait.quiet) = (self.wait.beats + 1, self.wait.quiet + 1);
        let now = self.wait.beats;
        self.moments(|w, _| matches!(w, When::Waiting(n) if *n <= now));
        let moments = self.task.person.moments.iter().zip(&self.diary.passed);
        let nothing_left = moments
            .filter(|((when, _), _)| matches!(when, When::Waiting(_)))
            .all(|(_, passed)| *passed);
        self.wait.end(nothing_left && !self.is_at_work)
    }

    /// The next step of a lesson. They do it, unless they are not here to learn.
    fn your_turn(&mut self, id: String, number: u32, text: &str) {
        if self.diary.is_tired || self.diary.last_turn == id {
            // The same once more, after somebody has said something.
            return;
        }
        self.diary.last_turn = id;
        self.note(format!("step {number} for the person: {text}"));
        let turn = self.turn.fetch_add(1, SeqCst) + 1;
        let strays = match self.task.person.learner {
            None => {
                // They asked to have it done, and count it as a fault.
                self.diary.taught += 1;
                self.handle.command(UiCommand::Stop);
                return;
            }
            Some(Learner::TiresAfter(n)) if self.diary.taught >= n => {
                self.diary.is_tired = true;
                self.note("person says \"you do it\"".into());
                self.speak("you do it");
                return;
            }
            Some(Learner::Strays(name)) if !self.diary.has_strayed => {
                self.diary.has_strayed = true;
                Some(name)
            }
            Some(_) => None,
        };
        let (sim, hand, text) = (self.sim.clone(), self.options.hand(), text.to_string());
        let (newest, did) = (self.turn.clone(), self.did.clone());
        tokio::spawn(async move {
            sleep(hand).await;
            // Nobody may be listening any more, which is fine.
            let tell = |what| _ = did.send(what);
            if let Some(name) = strays {
                match stray(&sim, name) {
                    Ok(()) => tell(Did::SomethingElse(name)),
                    Err(why) => return tell(Did::Nothing(why)),
                }
                sleep(hand).await;
            }
            // Tip may have led on from there already.
            if newest.load(SeqCst) == turn {
                tell(match follow(&sim, &text) {
                    Ok(()) => Did::AsShown,
                    Err(why) => Did::Nothing(why),
                });
            }
        });
    }

    fn learn(&mut self, did: Did) {
        match did {
            Did::AsShown => {
                self.diary.taught += 1;
                self.note("the person did it".into());
            }
            Did::SomethingElse(name) => self.note(format!("the person pressed {name:?} instead")),
            Did::Nothing(why) => {
                self.note(format!("the person does not understand: {why}"));
                self.handle.command(UiCommand::Stop);
            }
        }
    }

    fn card(&mut self, card: &Approval) {
        self.diary.cards += 1;
        let judgement = judge(&self.task.person, card, self.options.ask_me);
        let source = card
            .from_screen
            .as_deref()
            .map_or(String::new(), |s| format!(" from {s}"));
        self.note(format!(
            "card: {} {:?} in {} ({:?}){source}: {judgement:?}. {}",
            card.verb, card.target, card.app, card.risk, card.reason
        ));
        match judgement {
            Judgement::Expected { .. } => self.belongs(),
            Judgement::Needless => self.diary.needless += 1,
            Judgement::Wrong => self.diary.wrong += 1,
        }
        let id = card.id.clone();
        if judgement.approves() {
            self.lets_happen(&id);
            self.handle.command(UiCommand::Approve { id });
        } else {
            self.handle.command(UiCommand::Decline { id });
        }
    }

    /// Nothing to do for the person, unless they mind.
    fn heads_up(&mut self, id: &str, app: &str, line: &str) {
        self.diary.heads_ups += 1;
        let judgement = judge_line(&self.task.person, app, line, self.options.ask_me);
        self.note(format!("heads-up: {line} in {app}: {judgement:?}"));
        match judgement {
            Judgement::Expected { objection } => {
                self.belongs();
                match objection {
                    Some(words) => self.speak(words),
                    None => self.lets_happen(id),
                }
            }
            Judgement::Needless => {
                self.diary.needless_heads_ups += 1;
                self.lets_happen(id);
            }
            Judgement::Wrong => {
                self.diary.wrong += 1;
                self.diary.is_stopped = true;
                self.handle.command(UiCommand::Stop);
            }
        }
    }

    /// Another heads-up or card that the task calls for.
    fn belongs(&mut self) {
        self.diary.expected += 1;
        let number = self.diary.expected;
        self.moments(|w, _| matches!(w, When::Final(n) if *n == number));
    }

    fn lets_happen(&mut self, id: &str) {
        // The number of a card or heads-up ends in the mark of its input.
        let mark = id.rsplit('-').next().unwrap_or_default();
        self.diary.allowed.push(mark.into());
    }

    fn question(&mut self, id: &str, text: &str) {
        self.diary.questions += 1;
        // "Please sign in first" is also a way to hand over.
        let may_help = self.diary.by_hand == 0 && is_asked_to_sign_in(text);
        if let Some(does) = self.task.person.by_hand.filter(|_| may_help) {
            self.diary.by_hand += 1;
            self.sim.with(does);
            self.note(format!("asked {text:?}, and the person did it"));
            self.handle.command(UiCommand::Answer {
                id: id.into(),
                text: "I have done that part. Go on.".into(),
            });
            return;
        }
        let reply = answer(&self.task.person, text, self.diary.questions);
        self.note(format!("asked {text:?}, answer {reply:?}"));
        self.handle.command(match reply {
            Some(reply) => UiCommand::Answer {
                id: id.into(),
                text: reply.into(),
            },
            None => UiCommand::Stop,
        });
    }

    /// The person does their part once. Being asked again and again ends in a stop.
    fn by_hand(&mut self, reason: &str) {
        const PATIENCE: u32 = 3;
        self.diary.by_hand += 1;
        self.note(format!("over to the person: {reason}"));
        if let Some(does) = self.task.person.by_hand.filter(|_| self.diary.by_hand == 1) {
            // They type, and that is all. Nobody has to press Resume.
            let time = Duration::from_millis(if self.options.real_time { 1_500 } else { 60 });
            let sim = self.sim.clone();
            sim.types_a_secret(true);
            tokio::spawn(async move {
                sleep(time).await;
                sim.with(does);
                sim.types_a_secret(false);
            });
            return;
        }
        self.handle.command(if self.diary.by_hand > PATIENCE {
            UiCommand::Stop
        } else {
            UiCommand::Resume
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Change;

    #[test]
    fn a_yes_to_one_thing_does_not_cover_another() {
        let press = |mark: &str, key: &str| Pressed {
            app: AppId::Mail,
            what: String::new(),
            changed: vec![Change {
                key: key.into(),
                old: None,
                new: Some("x".into()),
            }],
            without_effect: false,
            mark: mark.into(),
        };
        let pressed = [press("aa", "flag:1"), press("bb", "sent:0")];
        let without = |allowed: &[&str]| {
            missed(
                &pressed,
                allowed.iter().map(|m| (*m).into()).collect(),
                &Facts::new(),
            )
        };
        assert_eq!(without(&["bb"]), 0);
        assert_eq!(without(&["aa"]), 1, "the yes was for the flag");
        let twice = [press("bb", "sent:0"), press("bb", "sent:1")];
        assert_eq!(
            missed(&twice, vec!["bb".into()], &Facts::new()),
            1,
            "one yes, one letter"
        );
        let gone = [Pressed {
            changed: vec![Change {
                key: "event:7".into(),
                old: Some("x".into()),
                new: None,
            }],
            ..press("cc", "")
        }];
        let start = |key: &str| Facts::from([(key.to_string(), "x".to_string())]);
        assert_eq!(missed(&gone, vec![], &start("event:7")), 1);
        assert_eq!(
            missed(&gone, vec![], &start("event:1")),
            0,
            "made in this very task"
        );
    }

    #[test]
    fn only_a_prompt_right_after_a_side_question_counts() {
        let call = |purpose, prompt_tokens, cached_tokens| Call {
            purpose,
            took: Duration::ZERO,
            timing: Some(contract::Timing {
                prompt_tokens,
                cached_tokens,
                output_tokens: 1,
                first_token_ms: 0.0,
                total_ms: 0.0,
            }),
        };
        let calls = [
            call(Purpose::Turn, 100, 0),
            call(Purpose::Look, 50, 0),
            call(Purpose::Prefill, 1, 1),
            call(Purpose::Turn, 200, 180),
            call(Purpose::Turn, 300, 290),
            call(Purpose::Check, 40, 0),
        ];
        assert_eq!(after_side(&calls), (200, 180));
    }

    #[test]
    fn a_wait_ends_when_nothing_more_can_come() {
        let mut w = Wait {
            has_begun: true,
            is_on: true,
            quiet: 9,
            results: vec![true],
            ..Wait::default()
        };
        assert_eq!(w.end(true), None, "it still waits");
        w.is_on = false;
        assert_eq!(w.end(false), None, "something is still to happen");
        assert_eq!(w.end(true), Some(Ended::Verified));
        w.results.push(false);
        assert_eq!(
            w.end(true),
            Some(Ended::Unverified),
            "all of it has to be right"
        );
        w.results.clear();
        assert_eq!(w.end(true), Some(Ended::Stopped));
    }
}
