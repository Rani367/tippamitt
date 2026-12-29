//! One session: a single async task that owns all state, takes commands and speech, and emits
//! events. Because there is one owner, a stop is seen at every point where work waits.

mod act;
mod drawn;
mod hear;
mod input;
mod model;
mod turn;
mod write;

use crate::context::Context;
use crate::fastpath::{self, Command};
use crate::journal::{Entry, Event, Journal};
use crate::loops::{Limits, Loops};
use crate::snapshot::Budget;
use crate::witness::Witness;
use crate::words::replaces;
use crate::world::World;
use contract::{
    AppInfo, Epoch, Ref, Request, Snapshot, Step, WindowInfo, WindowRef,
    ui::{AskMe, Permission, Phase, UiCommand, UiEvent},
    voice::{VoiceEvent, VoiceFailure},
};
use hear::Hearing;
use input::{Inbound, Interrupt};
use model::{Ahead, Generation};
use policy::{AppRule, Gate, Unfit};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
    task::{JoinHandle, JoinSet},
};
use write::Writing;

/// Waiting times. The defaults suit a real Mac; tests shorten them.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pub snapshot_deadline: Duration,
    /// How often a stop or takeover signalled by the executor side is noticed.
    pub watch: Duration,
    pub poll: Duration,
    /// Longest wait for a window to stop changing after a batch.
    pub settle: Duration,
    /// Longest wait for a page that says it is loading.
    pub load: Duration,
    pub wait_for: Duration,
    /// A window in which nothing happens for this long will not show what is waited for.
    pub quiet: Duration,
    pub launch: Duration,
    /// After a sound that may be speech, how long to wait for more of it before carrying on. Also how long the
    /// microphone may take to open.
    pub silence: Duration,
    /// After the microphone closes, how long to wait for the final words. Must be longer than speech recognition may
    /// take, or the task stops although they were on their way.
    pub final_words: Duration,
    /// How long a heads-up is shown before the step goes ahead.
    pub heads_up: Duration,
    /// Somebody who has stopped typing for this long is done with it.
    pub typing_pause: Duration,
    /// Longest time for reading a page that draws itself from its picture.
    pub sight: Duration,
    /// How long a prefill may still run once the words are known.
    pub prefill: Duration,
    /// How long to wait for an engine that is being started again, and how often to try. Loading a model of 20 GB takes
    /// most of a minute, and it may take a second attempt.
    pub engine: Duration,
    pub engine_poll: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        let ms = Duration::from_millis;
        Self {
            snapshot_deadline: ms(150),
            watch: ms(50),
            poll: ms(80),
            settle: ms(600),
            load: ms(4_000),
            wait_for: ms(5_000),
            quiet: ms(2_500),
            launch: ms(8_000),
            silence: ms(8_000),
            final_words: ms(7_000),
            heads_up: ms(2_000),
            typing_pause: ms(1_500),
            sight: ms(1_800),
            prefill: ms(4_000),
            engine: ms(120_000),
            engine_poll: ms(500),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub locale: String,
    /// The person's exceptions. Apps without one may be used.
    pub rules: HashMap<String, AppRule>,
    pub ask_me: AskMe,
    /// Our own bundle ids, which must never be operated.
    pub own_apps: Vec<String>,
    /// `{}` is replaced by the encoded query.
    pub search_url: String,
    pub limits: Limits,
    pub budget: Budget,
    /// Fold the conversation once its history is this long, in tokens.
    pub fold_at: usize,
    pub pace: Pace,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            locale: "en".into(),
            rules: HashMap::new(),
            ask_me: AskMe::default(),
            own_apps: Vec::new(),
            search_url: "https://duckduckgo.com/?q={}".into(),
            limits: Limits::default(),
            budget: Budget::default(),
            fold_at: 12_000,
            pace: Pace::default(),
        }
    }
}

/// Controls a running session. Every call returns at once. Dropping the last handle ends it.
#[derive(Clone)]
pub struct Handle {
    inbox: UnboundedSender<Inbound>,
    journal: Arc<Mutex<Journal>>,
    world: World,
}

impl Handle {
    pub fn command(&self, command: UiCommand) {
        if command == UiCommand::Stop {
            // Takes effect here and now, however busy the session is.
            self.world.guard.stop();
        }
        self.send(Inbound::Ui(command));
    }

    pub fn voice(&self, event: VoiceEvent) {
        self.send(Inbound::Voice(event));
    }

    pub fn set_rule(&self, bundle_id: &str, rule: AppRule) {
        self.send(Inbound::Rule(bundle_id.into(), rule));
    }

    pub fn set_ask_me(&self, ask_me: AskMe) {
        self.send(Inbound::AskMe(ask_me));
    }

    pub fn journal(&self) -> Vec<Entry> {
        lock(&self.journal).entries()
    }

    /// The journal as JSON lines, for the person to save if they want to.
    pub fn export_journal(&self) -> String {
        lock(&self.journal).export()
    }

    pub fn clear_journal(&self) {
        lock(&self.journal).clear();
    }

    fn send(&self, message: Inbound) {
        if self.inbox.send(message).is_err() {
            tracing::warn!("the session has ended");
        }
    }
}

fn lock(journal: &Mutex<Journal>) -> std::sync::MutexGuard<'_, Journal> {
    journal.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Start a session on the current tokio runtime.
pub fn spawn(world: World, config: Config) -> (Handle, UnboundedReceiver<UiEvent>) {
    let (inbox, inputs) = unbounded_channel();
    let (events, out) = unbounded_channel();
    let journal = Arc::<Mutex<Journal>>::default();
    let handle = Handle {
        inbox,
        journal: journal.clone(),
        world: world.clone(),
    };
    tokio::spawn(Session::new(world, config, inputs, events, journal).run());
    (handle, out)
}

/// How a task ended.
#[derive(Debug)]
enum Outcome {
    Done { summary: String, verified: bool },
    Stuck { summary: String },
    Stopped,
}

/// Facts about the task in hand.
struct Task {
    started: Instant,
    /// Time spent waiting for the person.
    waited: Duration,
    words: Vec<String>,
    /// The last words that put something in the place of what was asked before.
    correction: Option<String>,
    /// What was seen to happen, as proof for the final check.
    witness: Witness,
    steps: u32,
    refused_done: u32,
    /// How often the model has said that it is finished, and how many steps had been taken by the last time.
    claims: u32,
    steps_at_claim: u32,
    refusals: u32,
    bad_turns: u32,
    /// How often the engine ended in the middle of an answer.
    crashes: u32,
    loops: Loops,
    turns: u32,
    /// The last turn led nowhere, or something came as a surprise. The next one begins with a thought.
    is_puzzled: bool,
    calls_for_help: u32,
    /// How often its budget was spent already.
    rounds: u32,
    /// The last press and how often in a row it came.
    in_a_row: (String, u32),
    /// The last reply of the model, and the operation it may not use next because it wrote exactly that again.
    last_reply: Option<String>,
    barred: Option<String>,
    /// How the last longer reply began.
    began_with: Vec<String>,
    is_restarting: bool,
    /// The last input that had no effect, as the person saw it.
    dead_end: Option<String>,
    /// Places from searches and looks, and whether they take text.
    found: Vec<(Ref, bool)>,
    /// What the last look has found, by name.
    seen: Vec<(Ref, String)>,
    /// The entry of a list that was clicked last.
    picked: Option<Ref>,
    /// Steps with a wrong target that were pointed out already.
    mistakes: HashSet<String>,
    /// Questions that the person has answered.
    asked: HashSet<String>,
    /// Titles of windows in which signing in was left to the person.
    handed_over: HashSet<String>,
    /// Pictures in the conversation that belong to this task.
    pictures: u32,
    /// What was typed into a page that draws its text, so that it can be looked for in the picture.
    drawn_text: String,
    /// The last step that had no place in the request.
    obstacle: Option<Unfit>,
    /// A text that was to be made up is in place.
    has_written: bool,
    /// The person interrupted such a text, and it has not gone on yet.
    cut_off: Option<CutOff>,
    /// Changes of app since something was last done.
    hops: u32,
}

/// A text that the person has interrupted.
struct CutOff {
    r: Ref,
    /// It stands in a page that draws itself, which has another reference with a caret than without.
    is_drawn: bool,
    /// What the model is told.
    told: String,
}

struct Session {
    world: World,
    config: Config,
    inputs: UnboundedReceiver<Inbound>,
    /// Arrived while something short was running that must not be interrupted by speech.
    deferred: VecDeque<Inbound>,
    events: UnboundedSender<UiEvent>,
    journal: Arc<Mutex<Journal>>,
    gate: Gate,
    context: Context,
    apps: Vec<AppInfo>,
    epoch: Epoch,
    phase: Phase,
    /// The window as the model last saw it.
    shown: Option<Arc<Snapshot>>,
    /// Every reference that the model was ever shown.
    known: HashSet<Ref>,
    /// The open windows that the model was told about.
    told: Vec<WindowRef>,
    task: Task,
    prefill: Option<JoinSet<()>>,
    /// The answer to what the person has said so far, begun while they paused.
    ahead: Option<Ahead>,
    /// The answer that the next turn reads, if it was begun early.
    next: Option<Generation>,
    /// The window of which the model has seen a picture, because its page draws itself.
    pictured: Option<WindowRef>,
    /// The text that is going into a document right now.
    writing: Option<Writing>,
    /// The person speaking up during a task.
    hearing: Hearing,
    /// The app in front when the person began their request.
    origin: Option<AppInfo>,
    /// Cleans up after an interrupted action. The next action waits for it.
    draining: Option<JoinHandle<()>>,
    partial: Partial,
    questions: u64,
}

/// Speech so far, for commands that may start early.
#[derive(Default)]
struct Partial {
    last: Option<Command>,
    /// Already carried out while the person was speaking.
    ran: Option<Early>,
    running: bool,
}

struct Early {
    command: Command,
    confirmed: bool,
    at: Instant,
}

impl Early {
    /// The final words follow within seconds. Much later, the same words are a new request.
    const FRESH: Duration = Duration::from_secs(10);

    fn is_fresh(&self) -> bool {
        self.at.elapsed() < Self::FRESH
    }
}

impl Session {
    fn new(
        world: World,
        config: Config,
        inputs: UnboundedReceiver<Inbound>,
        events: UnboundedSender<UiEvent>,
        journal: Arc<Mutex<Journal>>,
    ) -> Self {
        let mut gate = Gate::default();
        config
            .rules
            .iter()
            .for_each(|(id, rule)| gate.set_rule(id, *rule));
        gate.set_ask_me(config.ask_me);
        config.own_apps.iter().for_each(|id| gate.protect(id));
        Self {
            context: Context::new(&[], &config.locale),
            task: Task::new(config.limits),
            world,
            config,
            inputs,
            deferred: VecDeque::new(),
            events,
            journal,
            gate,
            apps: Vec::new(),
            epoch: Epoch::default(),
            phase: Phase::Resting,
            shown: None,
            known: HashSet::new(),
            told: Vec::new(),
            prefill: None,
            ahead: None,
            next: None,
            pictured: None,
            writing: None,
            hearing: Hearing::default(),
            origin: None,
            draining: None,
            partial: Partial::default(),
            questions: 0,
        }
    }

    async fn run(mut self) {
        self.learn_apps().await;
        self.phase(Phase::Resting);
        while let Some(input) = self.next_input().await {
            if let Some(words) = self.idle(input).await {
                self.run_task(words).await;
            }
        }
        self.world.guard.stop();
        self.release(None);
    }

    async fn learn_apps(&mut self) {
        let perceive = self.world.perceive.clone();
        match crate::world::joined(crate::world::blocking(move || perceive.installed_apps()).await)
        {
            Ok(apps) => {
                self.gate.know_apps(&apps);
                self.context = Context::new(&apps, &self.config.locale);
                self.apps = apps;
            }
            Err(e) => self.problem("I could not list your apps", &e.to_string(), None),
        }
    }

    // ---- Between tasks ----

    /// Handle input while no task runs. Returns the words of a new task.
    async fn idle(&mut self, input: Inbound) -> Option<String> {
        match input {
            Inbound::Rule(id, rule) => self.gate.set_rule(&id, rule),
            Inbound::AskMe(ask_me) => self.gate.set_ask_me(ask_me),
            Inbound::Ui(UiCommand::StartListening) => {
                self.forget_request();
                self.phase(Phase::Listening);
                self.warm_up().await;
            }
            Inbound::Ui(UiCommand::Submit { text }) => return self.new_words(&text),
            Inbound::Ui(UiCommand::Stop) => {
                self.forget_request();
                self.epoch = self.world.guard.stop();
                self.gate.advance(self.epoch);
                self.release(None);
                self.phase(Phase::Resting);
            }
            Inbound::Ui(_) => {}
            Inbound::Voice(VoiceEvent::Mic { open: true }) => self.phase(Phase::Listening),
            Inbound::Voice(VoiceEvent::Mic { open: false }) if self.phase == Phase::Listening => {
                self.phase(Phase::Resting)
            }
            Inbound::Voice(VoiceEvent::Partial {
                committed,
                tentative,
            }) => {
                self.transcript(&committed, &tentative, false);
                self.drop_ahead_unless(&format!("{committed}{tentative}"));
                let so_far = format!("{committed} {tentative}");
                if !so_far.trim().is_empty() {
                    self.note_origin().await;
                }
                self.start_early(&so_far).await;
            }
            Inbound::Voice(VoiceEvent::Paused { text }) => {
                self.note_origin().await;
                self.think_ahead(&text).await;
            }
            Inbound::Voice(VoiceEvent::Resumed) => self.forget_ahead(),
            Inbound::Voice(VoiceEvent::Final { text }) => {
                self.transcript(&text, "", true);
                return self.new_words(&text);
            }
            Inbound::Voice(VoiceEvent::Failed { kind, message }) => {
                self.forget_request();
                let permission =
                    (kind == VoiceFailure::MicrophoneAccess).then_some(Permission::Microphone);
                self.problem("I could not hear you", &message, permission);
                self.phase(Phase::Resting);
            }
            Inbound::Voice(VoiceEvent::Ended { .. }) => {
                self.forget_request();
                if self.phase == Phase::Listening {
                    self.phase(Phase::Resting);
                }
            }
            Inbound::Voice(
                VoiceEvent::Mic { .. } | VoiceEvent::BargeIn | VoiceEvent::Talking { .. },
            ) => {}
        }
        None
    }

    fn new_words(&mut self, text: &str) -> Option<String> {
        let text = text.trim().to_string();
        if !text.is_empty() && fastpath::control(&text).is_none() {
            return Some(text);
        }
        self.forget_request();
        self.phase(Phase::Resting);
        None
    }

    /// Nothing the person began to say is waiting any more.
    fn forget_request(&mut self) {
        self.partial = Partial::default();
        self.origin = None;
        self.forget_ahead();
    }

    /// Remember the app in front as the person begins to speak.
    async fn note_origin(&mut self) {
        if self.origin.is_some() {
            return;
        }
        let perceive = self.world.perceive.clone();
        let front = crate::world::blocking(move || perceive.frontmost()).await;
        match crate::world::joined(front) {
            Ok(app) => self.origin = Some(app),
            Err(e) => tracing::debug!(error = %e, "no app in front"),
        }
    }

    /// Read the screen and warm the engine's cache while the person is still talking.
    async fn warm_up(&mut self) {
        match self.look_around().await {
            Ok(screen) => {
                let sight = self.sight_between(&screen).await;
                self.show_screen(screen);
                if let Some((window, sight)) = sight {
                    self.pictured = Some(window);
                    self.add_sight(sight);
                }
                let open = self.open_windows().await;
                self.tell_windows(open);
            }
            // Reported when the task starts, if it still matters then.
            Err(e) => tracing::debug!(error = %e, "no early snapshot"),
        }
        let request = self.context.prefill();
        self.start_prefill(request);
    }

    fn start_prefill(&mut self, request: Request) {
        let planner = self.world.planner.clone();
        let mut prefill = JoinSet::new();
        prefill.spawn(async move {
            if let Err(e) = planner.run(request, &|_| {}).await {
                tracing::debug!(error = %e, "prefill failed");
            }
        });
        // Replacing an older one ends it.
        self.prefill = Some(prefill);
    }

    /// Two partials that agree on a reversible command are enough to begin. So are two that agree on the app in which
    /// the rest will happen.
    async fn start_early(&mut self, words: &str) {
        let command = match fastpath::parse(words, &self.apps, &self.config.search_url) {
            Some(m) => Some(m)
                .filter(|m| m.command.is_early() && m.rest.is_none())
                .map(|m| m.command),
            None => self.workplace(words).map(Command::Open),
        };
        let agreed = command.is_some() && command == self.partial.last;
        self.partial.last.clone_from(&command);
        let Some(command) = command.filter(|_| agreed && self.partial.ran.is_none()) else {
            return;
        };
        self.start_epoch();
        self.task = Task::new(self.config.limits);
        self.gate.begin_task(words, self.epoch);
        if let Some(app) = &self.origin {
            self.gate.started_in(app);
        }
        self.partial.running = true;
        let result = self.quick(&command).await;
        self.partial.running = false;
        match result {
            Ok(confirmed) => {
                // If it did not run, the final words try again.
                self.partial.ran = confirmed.map(|confirmed| Early {
                    command,
                    confirmed,
                    at: Instant::now(),
                });
                self.phase(Phase::Listening);
            }
            Err(_) => self.phase(Phase::Resting),
        }
    }

    /// The app that the person names as the place for their request, unless they are there already or want to be asked.
    fn workplace(&self, words: &str) -> Option<AppInfo> {
        let is_there = |a: &AppInfo| {
            let front = self.origin.as_ref();
            front.is_some_and(|o| o.bundle_id == a.bundle_id)
        };
        fastpath::workplace(words, &self.apps, self.origin.as_ref())
            .filter(|a| !is_there(a) && self.gate.rule_for(&a.bundle_id) == AppRule::Allow)
    }

    // ---- A task ----

    /// Run a task to its end. New words from the person steer it rather than replace it.
    async fn run_task(&mut self, words: String) {
        self.start_epoch();
        self.writing = None;
        self.task = Task::new(self.config.limits);
        self.task.words.push(words.clone());
        self.hearing = Hearing::default();
        self.gate.begin_task(&words, self.epoch);
        self.note(Event::Task, &words);
        self.phase(Phase::Thinking);

        let mut fresh = Some(words);
        let outcome = loop {
            let result = match fresh.take() {
                Some(words) => self.begin(&words).await,
                None => self.converse().await,
            };
            let interrupt = match result {
                Ok(outcome) => break outcome,
                Err(i) => i,
            };
            match self.recover(interrupt).await {
                Ok(()) => self.phase(Phase::Thinking),
                Err(outcome) => break outcome,
            }
        };
        self.finish(outcome);
    }

    /// Bring an interrupted task back to a state in which it can go on, or end it.
    async fn recover(&mut self, interrupt: Interrupt) -> Result<(), Outcome> {
        let next = match interrupt {
            Interrupt::Speech => self.hear_out().await,
            Interrupt::Held => {
                self.phase(Phase::Yielded);
                self.wait_for_resume().await
            }
            other => Err(other),
        };
        match next {
            Ok(()) => {
                self.renew().map_err(|_| Outcome::Stopped)?;
                self.context.result(
                    "RESULT paused and resumed. Look at the screen again before acting.\n".into(),
                );
                Ok(())
            }
            Err(Interrupt::Words(words)) => self.steer(&words).map_err(|_| Outcome::Stopped),
            Err(Interrupt::Stop | Interrupt::Closed) => Err(Outcome::Stopped),
            // Both waits resolve these themselves.
            Err(Interrupt::Speech | Interrupt::Held) => Ok(()),
        }
    }

    /// New words from the person change the running task.
    fn steer(&mut self, words: &str) -> Result<(), Interrupt> {
        self.renew()?;
        self.gate.add_words(words, self.epoch);
        if replaces(words) {
            self.task.witness.corrected();
            self.task.correction = Some(words.to_string());
            // They want something else than the rest of it.
            self.task.cut_off = None;
        }
        if !self.adopt_ahead(words) {
            let done = self.done_so_far();
            self.context.correction(words, &done);
        }
        self.task.is_puzzled = true;
        self.task.calls_for_help = 0;
        self.task.rounds = 0;
        self.note(Event::Words, words);
        self.task.words.push(words.to_string());
        self.task.loops.renew();
        self.task.refused_done = 0;
        Ok(())
    }

    /// What was done before the person spoke up, because their words may take some of it back.
    fn done_so_far(&self) -> Vec<String> {
        self.task.witness.deeds()
    }

    fn finish(&mut self, outcome: Outcome) {
        let seconds = self.task.started.elapsed().as_secs_f32();
        let steps = self.task.steps;
        self.forget_request();
        let (summary, verified, phase) = match outcome {
            Outcome::Done { summary, verified } => (summary, verified, Phase::Done),
            Outcome::Stuck { summary } => (summary, false, Phase::Stuck),
            Outcome::Stopped => {
                self.context
                    .result("RESULT the person stopped the task.\n".into());
                self.note(Event::Finished, "stopped");
                self.phase(Phase::Resting);
                return;
            }
        };
        self.note(
            Event::Finished,
            &format!("{summary} (verified: {verified}, {steps} steps)"),
        );
        self.context.result(format!(
            "RESULT task closed: {}\n",
            crate::snapshot::quote(&summary, 240)
        ));
        self.send(UiEvent::Finished {
            summary,
            verified,
            seconds,
            steps,
        });
        self.phase(phase);
        self.fold_if_long(self.config.fold_at / 2);
    }

    /// Shorten the history in one step. The next request reads it once from the start.
    fn fold_if_long(&mut self, limit: usize) -> bool {
        if self.context.history_tokens() <= limit {
            return false;
        }
        self.context.fold();
        if self.context.history_tokens() > limit {
            self.context.forget_all_but_last(12);
        }
        tracing::debug!(tokens = self.context.tokens(), "folded the conversation");
        self.shown = None;
        self.pictured = None;
        self.told.clear();
        true
    }

    // ---- Other windows ----

    /// Everything that is open, for use between tasks.
    async fn open_windows(&self) -> Vec<(AppInfo, WindowInfo)> {
        let perceive = self.world.perceive.clone();
        let open = crate::world::blocking(move || perceive.windows()).await;
        crate::world::joined(open).unwrap_or_else(|e| {
            tracing::debug!(error = %e, "no list of windows");
            Vec::new()
        })
    }

    /// Tell the model which windows there are, so that it can go back to one it has not seen. Said again only when a
    /// window came or went.
    fn tell_windows(&mut self, open: Vec<(AppInfo, WindowInfo)>) {
        if let Some((text, refs)) = self.describe_windows(open) {
            self.context.screen(text);
            self.told = refs;
        }
    }

    /// One line, or `None` if the model knows it already. Private apps are left out, because titles say a lot.
    fn describe_windows(
        &self,
        mut open: Vec<(AppInfo, WindowInfo)>,
    ) -> Option<(String, Vec<WindowRef>)> {
        const MOST: usize = 12;
        open.retain(|(app, _)| self.gate.may_read(app));
        // From front to back they would change places all the time.
        open.sort_by_key(|(_, w)| w.window);
        open.truncate(MOST);
        let refs: Vec<WindowRef> = open.iter().map(|(_, w)| w.window).collect();
        if refs.len() < 2 || refs == self.told {
            return None;
        }
        let list: Vec<String> = open
            .iter()
            .map(|(app, w)| {
                let app = crate::snapshot::quote(&app.name, 40);
                if w.title.trim().is_empty() {
                    format!("{} {app}", w.window)
                } else {
                    format!(
                        "{} {app} {}",
                        w.window,
                        crate::snapshot::quote(&w.title, 60)
                    )
                }
            })
            .collect();
        Some((format!("WINDOWS {}\n", list.join(", ")), refs))
    }

    // ---- Small helpers ----

    /// Start a new epoch for a new task. Everything planned or approved before is void.
    fn start_epoch(&mut self) {
        self.epoch = self.world.guard.begin();
        self.gate.advance(self.epoch);
    }

    /// Start a new epoch inside a running task. A stop can come from another thread at any moment,
    /// and beginning again would silently undo it, so an unseen one ends the task here. A takeover
    /// is lifted, because this runs only for the person's own words or their Resume.
    fn renew(&mut self) -> Result<(), Interrupt> {
        let known = self.epoch;
        let taken_over = matches!(
            self.world.guard.check(known),
            Err(contract::ControlError::UserTakeover)
        );
        self.start_epoch();
        if self.epoch.0 > known.0 + 1 && !taken_over {
            return Err(self.halt());
        }
        Ok(())
    }

    /// Let go of every key and button now, and again once an interrupted action has returned.
    fn release(&mut self, running: Option<crate::world::Blocking<contract::Effect>>) {
        let execute = self.world.execute.clone();
        let earlier = self.draining.take();
        self.draining = Some(tokio::spawn(async move {
            let let_go =
                |e: Arc<dyn policy::Execute>| tokio::task::spawn_blocking(move || e.release_all());
            let mut results = vec![let_go(execute.clone()).await];
            if let Some(running) = running {
                if let Ok(Err(e)) = running.await {
                    tracing::debug!(error = %e, "an interrupted action ended");
                }
                results.push(let_go(execute).await);
            }
            if let Some(earlier) = earlier {
                results.push(earlier.await);
            }
            if results.iter().any(Result::is_err) {
                tracing::error!("could not release held keys");
            }
        }));
    }

    fn phase(&mut self, phase: Phase) {
        self.phase = phase;
        self.send(UiEvent::Phase {
            phase,
            epoch: self.epoch.0,
        });
    }

    fn transcript(&self, committed: &str, tentative: &str, done: bool) {
        self.send(UiEvent::Transcript {
            committed: committed.into(),
            tentative: tentative.into(),
            done,
        });
    }

    fn problem(&self, title: &str, fix: &str, permission: Option<Permission>) {
        self.note(Event::Problem, &format!("{title}: {fix}"));
        self.send(UiEvent::Problem {
            title: title.into(),
            fix: fix.into(),
            permission,
        });
    }

    fn note(&self, event: Event, text: &str) {
        lock(&self.journal).add(event, text);
    }

    /// The interface may already be gone during shutdown, which is fine.
    fn send(&self, event: UiEvent) {
        if self.events.send(event).is_err() {
            tracing::debug!("nobody is listening to events");
        }
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.questions += 1;
        format!("{prefix}{}", self.questions)
    }
}

impl Task {
    fn new(limits: Limits) -> Self {
        Self {
            started: Instant::now(),
            waited: Duration::ZERO,
            words: Vec::new(),
            correction: None,
            witness: Witness::default(),
            steps: 0,
            refused_done: 0,
            claims: 0,
            steps_at_claim: 0,
            refusals: 0,
            bad_turns: 0,
            crashes: 0,
            loops: Loops::new(limits),
            turns: 0,
            is_puzzled: false,
            calls_for_help: 0,
            rounds: 0,
            in_a_row: Default::default(),
            last_reply: None,
            barred: None,
            began_with: Vec::new(),
            is_restarting: false,
            dead_end: None,
            found: Vec::new(),
            seen: Vec::new(),
            picked: None,
            mistakes: HashSet::new(),
            asked: HashSet::new(),
            handed_over: HashSet::new(),
            pictures: 0,
            drawn_text: String::new(),
            obstacle: None,
            has_written: false,
            cut_off: None,
            hops: 0,
        }
    }

    /// Counts how often the same thing is pressed in a row. A page that draws itself again gives it a new number every
    /// time, so it is known by its words. Going through a list with the arrows is not counted.
    fn again(&mut self, step: &Step, target: Option<&str>) -> u32 {
        let press = match (step, target) {
            (Step::Click { .. } | Step::DoubleClick { .. }, Some(target)) => target.to_string(),
            (Step::Key { keys }, _) if !fastpath::moves(keys) => keys.clone(),
            _ => String::new(),
        };
        if press.is_empty() || press != self.in_a_row.0 {
            self.in_a_row = (press, 0);
        }
        self.in_a_row.1 += 1;
        if self.in_a_row.0.is_empty() {
            1
        } else {
            self.in_a_row.1
        }
    }

    fn active(&self) -> Duration {
        self.started.elapsed().saturating_sub(self.waited)
    }
}
