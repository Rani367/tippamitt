//! One session: a single async task that owns all state, takes commands and speech, and emits
//! events. Because there is one owner, a stop is seen at every point where work waits.

mod act;
mod drawn;
mod ear;
mod hear;
mod input;
mod keep;
mod lookout;
mod model;
mod replay;
mod teach;
mod turn;
mod waits;
mod write;

use crate::context::{Asked, Context};
use crate::ending::to_them;
use crate::fastpath::{self, Command, Control, Match, same_words};
use crate::grammar::takes_text;
use crate::journal::{Entry, Event, Journal};
use crate::lesson::{Wish, about, is_next, wish};
use crate::loops::{Limits, Loops};
use crate::route::{Known, Route, english_name, route};
use crate::snapshot::Budget;
use crate::witness::Witness;
use crate::words::{asks_to_mark, replaces};
use crate::world::World;
use contract::{
    AppInfo, Effect, Epoch, Input, Ref, Request, Snapshot, Step, WindowInfo, WindowRef, say,
    ui::{AskMe, Permission, Phase, UiCommand, UiEvent},
    voice::{VoiceEvent, VoiceFailure},
};
use ear::{Awaits, Door, Ear};
use hear::Hearing;
use input::{Inbound, Interrupt, Next};
use keep::{Keeping, Record};
use lookout::Watch;
use model::{Ahead, Generation};
use policy::{AppRule, Gate, Note, Unfit};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use teach::{Lesson, Pointed};
use tokio::{
    sync::{
        mpsc::{UnboundedReceiver, UnboundedSender, WeakUnboundedSender, unbounded_channel},
        oneshot,
    },
    task::{JoinHandle, JoinSet},
};
use waits::Waits;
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
    /// Somebody has said something to him in a room where it never gets quiet, so nobody can hear when they have finished.
    /// Once nothing for him has followed for this long, he goes by what he has, and in any case after twice that time.
    pub remark: Duration,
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
    /// How long to wait for an engine that is being started, and how often to try. After an update that can take minutes, and
    /// another engine may have to take over. One that has given up is not waited for.
    pub engine: Duration,
    pub engine_poll: Duration,
    /// How long a result stays before one that came meanwhile takes its place.
    pub result: Duration,
    /// A stop that comes this soon after work has turned into waiting was meant for the work.
    pub reaction: Duration,
    /// How long a step of a lesson stays ticked off before the next one is marked.
    pub tick: Duration,
    /// Within this time, downloads that run already are known.
    pub downloads: Duration,
    /// While something is waited for: how soon to look again before believing that it is gone, how often to look where
    /// nothing tells of a change, and how often where something does.
    pub second_look: Duration,
    pub slow_look: Duration,
    pub rare_look: Duration,
    /// Several things have the name that is waited for. After this time the model decides which one is meant.
    pub unclear: Duration,
    /// How old the list of apps may be when the person begins a request. They install some while Tip runs.
    pub apps: Duration,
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
            remark: ms(3_000),
            final_words: ms(7_000),
            heads_up: ms(2_000),
            typing_pause: ms(1_500),
            sight: ms(1_800),
            prefill: ms(4_000),
            engine: ms(620_000),
            engine_poll: ms(500),
            result: ms(4_000),
            reaction: ms(1_000),
            tick: ms(350),
            downloads: ms(300),
            second_look: ms(500),
            slow_look: ms(2_000),
            rare_look: ms(30_000),
            unclear: ms(10_000),
            apps: ms(60_000),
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
    /// Most of what the person wants remembered that every conversation begins with, in tokens.
    pub notes_budget: usize,
    /// The engine keeps a long conversation while it answers something else. Without that, a question that can be done
    /// without is not asked, because everything would be read again after it.
    pub has_prompt_cache: bool,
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
            notes_budget: 600,
            has_prompt_cache: true,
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
    door: Door,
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

    /// Nothing is being done, nobody has called, and the microphone is open for the next request. Whether these words may be
    /// one, or belong to others who have been talking in the room, or to the "stop" before.
    pub fn may_begin_with(&self, words: &str) -> bool {
        self.door.request_in(words).is_some()
    }

    pub fn set_rule(&self, bundle_id: &str, rule: AppRule) {
        self.send(Inbound::Rule(bundle_id.into(), rule));
    }

    pub fn set_ask_me(&self, ask_me: AskMe) {
        self.send(Inbound::AskMe(ask_me));
    }

    /// The engine has started, for the first time or again, and has read nothing yet. Unless a task runs, it reads what every
    /// request begins with, so that the next one is answered sooner.
    pub fn engine_has_started(&self) {
        self.send(Inbound::Engine);
    }

    pub fn journal(&self) -> Vec<Entry> {
        lock(&self.journal).entries()
    }

    /// The journal as JSON lines, for the person to save if they want to.
    pub fn export_journal(&self) -> String {
        lock(&self.journal).export()
    }

    /// Forgets everything about earlier tasks, also what would be needed to do the last one again.
    pub fn clear_journal(&self) {
        lock(&self.journal).clear();
        self.send(Inbound::Forget);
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
    // Weak, because the session ends with the last handle.
    let own = (inbox.downgrade(), inputs);
    let session = Session::new(world.clone(), config, own, events, journal.clone());
    let handle = Handle {
        inbox,
        journal,
        world,
        door: session.ear.door.clone(),
    };
    tokio::spawn(session.run());
    (handle, out)
}

/// The apps on this Mac, and the names that they have in the person's other languages.
fn read_apps(
    perceive: &dyn contract::Perceive,
) -> Result<(Vec<AppInfo>, Vec<AppInfo>), contract::ControlError> {
    Ok((perceive.installed_apps()?, perceive.other_names()))
}

/// How a task ended.
#[derive(Debug)]
enum Outcome {
    Done {
        summary: String,
        verified: bool,
    },
    Stuck {
        summary: String,
    },
    Stopped,
    /// It goes on once something has come.
    Waiting(Box<Watch>),
}

impl Outcome {
    /// What the person reads about it. Empty if there is nothing to say.
    fn summary(&self) -> &str {
        match self {
            Self::Done { summary, .. } | Self::Stuck { summary } => summary,
            Self::Stopped | Self::Waiting(_) => "",
        }
    }
}

/// How work on a request begins.
enum First {
    /// With the person's words.
    Words(String),
    /// With what the request had waited for, and the window where that was.
    Met {
        detail: String,
        window: Option<WindowRef>,
    },
}

/// Facts about the task in hand.
struct Task {
    started: Instant,
    /// Time spent waiting for the person.
    waited: Duration,
    words: Vec<String>,
    /// The language of the first of them, such as `he-IL`. Others may be asked for in another one while this one waits.
    language: Option<String>,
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
    /// How often each reply was sent, by its text.
    replies: HashMap<String, u32>,
    barred: Option<String>,
    /// How the last longer reply began.
    began_with: Vec<String>,
    is_restarting: bool,
    /// The last input that had no effect, as the person saw it.
    dead_end: Option<String>,
    /// Places from searches and looks, and whether they take text.
    found: Vec<(Ref, bool)>,
    /// What those are called that have no name of their own, such as the field with the name of a file.
    found_names: HashMap<Ref, String>,
    /// What the last look has found, by name.
    seen: Vec<(Ref, String)>,
    /// The entry of a list that was clicked last.
    picked: Option<Ref>,
    /// Steps with a wrong target that were pointed out already.
    mistakes: HashSet<String>,
    /// Questions that the person has answered.
    asked: HashSet<String>,
    /// Final steps that were announced and done, such as "Sending to Sam".
    announced: HashSet<String>,
    /// Titles of windows in which signing in was left to the person.
    handed_over: HashSet<String>,
    lesson: Lesson,
    /// Things that were marked because the person asked where or what they are.
    pointed: Vec<Pointed>,
    /// For doing it again.
    record: Record,
    /// Pictures in the conversation that belong to this task.
    pictures: u32,
    /// A digest of what the picture of such a page showed last, and how many turns in a row left it as it was.
    sight: u64,
    still: u32,
    /// What was typed into a page that draws its text, so that it can be looked for in the picture.
    drawn_text: String,
    /// The last step that had no place in the request.
    obstacle: Option<Unfit>,
    /// A text that was to be made up is in place.
    has_written: bool,
    /// The person interrupted such a text, and it has not gone on yet.
    cut_off: Option<CutOff>,
    /// The person interrupted an action, and nobody has looked yet what came of it.
    cut_short: Option<CutShort>,
    /// Changes of app since something was last done.
    hops: u32,
    /// Files and folders that were opened one after the other without doing anything with them.
    peeks: u32,
    /// Everything that was opened that way.
    peeked: HashSet<Ref>,
    /// Fields that gave back what was typed, and need the tab key to keep it.
    wants_tab: HashSet<Ref>,
}

/// A text that the person has interrupted.
struct CutOff {
    r: Ref,
    /// It stands in a page that draws itself, which has another reference with a caret than without.
    is_drawn: bool,
    /// What the model is told.
    told: String,
}

/// An action that the person has interrupted. Its input may have landed all the same.
struct CutShort {
    input: Input,
    /// The window as it was just before.
    screen: Arc<Snapshot>,
    note: Note,
    was_announced: bool,
    /// The line that announced it.
    line: Option<String>,
    /// What came of it, once it has returned.
    effect: oneshot::Receiver<Effect>,
}

struct Session {
    world: World,
    /// The person's settings are kept up to date in here.
    config: Config,
    inputs: UnboundedReceiver<Inbound>,
    /// For what looks on beside the session.
    inbox: WeakUnboundedSender<Inbound>,
    /// Arrived while something short was running that must not be interrupted by speech.
    deferred: VecDeque<Inbound>,
    events: UnboundedSender<UiEvent>,
    journal: Arc<Mutex<Journal>>,
    gate: Gate,
    context: Context,
    apps: Vec<AppInfo>,
    /// The same, followed by the names that they have in the person's other languages. Only for reading a request.
    called: Vec<AppInfo>,
    /// When these two were read.
    learnt: Instant,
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
    /// Whether what the microphone hears is for him.
    ear: Ear,
    /// The app in front when the person began their request.
    origin: Option<AppInfo>,
    /// Cleans up after an interrupted action. The next action waits for it.
    draining: Option<JoinHandle<()>>,
    partial: Partial,
    waits: Waits,
    keeping: Keeping,
    /// The person wants everything forgotten, which waits for the end of the task in hand.
    has_to_forget: bool,
    /// The window to look at instead of the one in front, for a click behind other windows.
    sight: Option<(AppInfo, WindowRef)>,
    /// Something of ours is drawn on the screen, as far as we know.
    has_drawn: bool,
    marks_made: u32,
    /// The language of the person's last words, such as `he-IL`.
    language: Option<String>,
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
        (inbox, inputs): (WeakUnboundedSender<Inbound>, UnboundedReceiver<Inbound>),
        events: UnboundedSender<UiEvent>,
        journal: Arc<Mutex<Journal>>,
    ) -> Self {
        let gate = gate_for(&config);
        Self {
            context: Context::new(
                &[],
                &config.locale,
                &world.shelf.memory(),
                config.notes_budget,
            ),
            task: Task::new(config.limits),
            world,
            config,
            inputs,
            inbox,
            deferred: VecDeque::new(),
            events,
            journal,
            gate,
            apps: Vec::new(),
            called: Vec::new(),
            learnt: Instant::now(),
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
            ear: Ear::default(),
            origin: None,
            draining: None,
            partial: Partial::default(),
            waits: Waits::default(),
            keeping: Keeping::default(),
            has_to_forget: false,
            sight: None,
            has_drawn: false,
            marks_made: 0,
            language: None,
            questions: 0,
        }
    }

    async fn run(mut self) {
        self.learn_apps().await;
        self.phase(Phase::Resting);
        while let Some(next) = self.next().await {
            let words = match next {
                Next::Input(input) => match self.sift(input, Awaits::Request) {
                    Some(input) => self.idle(input).await,
                    None => None,
                },
                Next::Due => self.attend().await,
            };
            if let Some(words) = words {
                self.run_task(words).await;
            }
            if self.has_to_forget {
                self.forget_conversation();
            }
        }
        self.clear_drawing();
        self.world.guard.stop();
        self.release(None);
    }

    async fn learn_apps(&mut self) {
        let perceive = self.world.perceive.clone();
        let read = crate::world::blocking(move || read_apps(&*perceive));
        match crate::world::joined(read.await) {
            Ok((apps, others)) => {
                self.know_apps(apps, others);
                self.context = self.new_conversation();
            }
            Err(e) => self.problem(&say!("I could not list your apps"), &e.to_string(), None),
        }
    }

    /// A conversation in which nobody has said anything yet.
    fn new_conversation(&self) -> Context {
        let (locale, budget) = (&self.config.locale, self.config.notes_budget);
        Context::new(&self.apps, locale, &self.world.shelf.memory(), budget)
    }

    /// "Forget everything". What the model has heard goes as soon as no task needs it any more.
    fn forget_everything(&mut self) {
        self.keeping = Keeping::default();
        self.has_to_forget = true;
    }

    fn forget_conversation(&mut self) {
        self.has_to_forget = false;
        self.forget_ahead();
        self.prefill = None;
        self.context = self.new_conversation();
        self.task = Task::new(self.config.limits);
        self.shown = None;
        self.pictured = None;
        self.told.clear();
        self.known.clear();
    }

    fn know_apps(&mut self, apps: Vec<AppInfo>, others: Vec<AppInfo>) {
        self.gate.know_apps(&apps);
        self.called = [apps.clone(), others].concat();
        self.apps = apps;
        self.learnt = Instant::now();
    }

    /// Look beside everything else whether there are other apps by now. The answer comes as [`Inbound::Apps`].
    fn look_for_new_apps(&mut self) {
        if self.learnt.elapsed() < self.config.pace.apps {
            return;
        }
        self.learnt = Instant::now();
        let (perceive, inbox) = (self.world.perceive.clone(), self.inbox.clone());
        tokio::task::spawn_blocking(move || match read_apps(&*perceive) {
            Ok((apps, others)) => {
                if let Some(inbox) = inbox.upgrade() {
                    // Without a session nobody needs it.
                    let _ = inbox.send(Inbound::Apps(apps, others));
                }
            }
            Err(e) => tracing::debug!(error = %e, "no list of apps"),
        });
    }

    /// Takes in a newer list. The model has the first one and hears only of what is new.
    fn take_in_apps(&mut self, apps: Vec<AppInfo>, others: Vec<AppInfo>) {
        let is_known = |a: &AppInfo| self.apps.iter().any(|k| k.bundle_id == a.bundle_id);
        let new: Vec<String> = apps
            .iter()
            .filter(|a| !is_known(a))
            .map(|a| crate::snapshot::quote(&a.name, 40))
            .collect();
        if !new.is_empty() {
            self.context
                .result(format!("RESULT new apps on this Mac: {}\n", new.join(", ")));
        }
        self.know_apps(apps, others);
    }

    // ---- Between tasks ----

    /// Handle input while no task runs. Returns the words of a new task.
    async fn idle(&mut self, input: Inbound) -> Option<String> {
        match input {
            Inbound::Rule(id, rule) => self.set_rule(id, rule),
            Inbound::AskMe(ask_me) => self.set_ask_me(ask_me),
            Inbound::Met { id, met } => self.waits.has_come(&id, met),
            Inbound::Forget => self.forget_everything(),
            Inbound::Apps(apps, others) => self.take_in_apps(apps, others),
            Inbound::Engine => self.read_again().await,
            Inbound::Ui(UiCommand::StartListening) => {
                self.look_for_new_apps();
                self.forget_request();
                self.phase(Phase::Listening);
                self.warm_up().await;
            }
            Inbound::Ui(UiCommand::Submit { text }) => {
                self.look_for_new_apps();
                return self.new_words(&text);
            }
            // Closes a hollow that was perhaps opened by accident, so what is waited for goes on.
            Inbound::Ui(UiCommand::Stop) => {
                self.forget_request();
                self.clear_drawing();
                self.stop_new_waits();
                self.epoch = self.world.guard.stop();
                self.gate.advance(self.epoch);
                self.release(None);
                self.phase(Phase::Resting);
            }
            Inbound::Ui(UiCommand::Dismiss) => self.waits.release(),
            Inbound::Ui(UiCommand::StopWaiting { id }) => self.stop_waiting(&id),
            Inbound::Ui(UiCommand::Remember { id }) => self.keep_offer(&id),
            Inbound::Ui(UiCommand::Run { routine, values }) => {
                return self.run_routine(&routine, values);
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
                self.problem(&say!("I could not hear you"), &message, permission);
                self.phase(Phase::Resting);
            }
            Inbound::Voice(VoiceEvent::Ended { .. }) => {
                self.forget_request();
                if self.phase == Phase::Listening {
                    self.phase(Phase::Resting);
                }
            }
            Inbound::Voice(VoiceEvent::Language { code }) => self.language = Some(code),
            Inbound::Voice(
                VoiceEvent::Mic { .. }
                | VoiceEvent::NameWatch { .. }
                | VoiceEvent::Called
                | VoiceEvent::Talking { .. },
            ) => {}
        }
        None
    }

    fn new_words(&mut self, text: &str) -> Option<String> {
        let text = text.trim().to_string();
        match (fastpath::control(&text), fastpath::aside(&text)) {
            // Whoever says it while nothing else goes on can only mean this. "Never mind" closes the hollow.
            (Some(Control::Stop), _) if !same_words(&text, "never mind") => {
                self.stop_all_waits();
                self.clear_drawing();
            }
            (Some(_), _) => {}
            (None, Some(fastpath::Aside::StopWaiting)) => self.stop_all_waits(),
            (None, Some(fastpath::Aside::Clear)) if self.shows_drawing() => self.clear_drawing(),
            (None, _) if !text.is_empty() => return Some(text),
            (None, _) => {}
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
                self.take_sight(sight);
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
        let command = match self.quick_command(words) {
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

    /// The quick command that these words are. Asked for the final words, for an answer that is begun early and for
    /// commands that start early, so that these three never disagree.
    fn quick_command(&self, words: &str) -> Option<Match> {
        self.routed(words, |route| match route {
            Route::Quick(quick) => Some(quick),
            _ => None,
        })
    }

    /// The answer to a question about Tip himself. `None` if these words are anything else.
    fn about_himself(&self, words: &str) -> Option<String> {
        self.routed(words, |route| match route {
            Route::Myself(asked) if asked.is_hello() && !self.task.is_new() => {
                Some(asked.hello_at_work())
            }
            Route::Myself(asked) => Some(asked.answer()),
            _ => None,
        })
    }

    /// What these words are, by the one order in which requests are read.
    fn routed<T>(&self, words: &str, read: impl FnOnce(Route<'_>) -> T) -> T {
        let routines = self.world.shelf.routines();
        let known = Known {
            apps: &self.called,
            search_url: &self.config.search_url,
            languages: self.language.as_slice(),
            routines: &routines,
            has_offer: self.keeping.has_offer(),
            has_just_learnt: self.keeping.has_just_learnt(),
        };
        read(route(words, &known))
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
        self.task.language.clone_from(&self.language);
        self.hearing = Hearing::default();
        self.ear.begins_work();
        self.waits.release();
        let is_lesson = self.routed(&words, |route| matches!(route, Route::Lesson));
        let wanted = if is_lesson {
            about(&words)
        } else {
            words.clone()
        };
        self.gate.begin_task(&wanted, self.epoch);
        self.note(Event::Task, &words);
        // Before the phase, because from then on the person's hand on the mouse would count as a takeover.
        self.set_lesson(is_lesson);
        self.phase(Phase::Thinking);
        self.work(First::Words(words)).await;
    }

    /// Work on the task in hand to its end, or until it has to wait for something.
    async fn work(&mut self, first: First) {
        let mut first = Some(first);
        let outcome = loop {
            let result = match first.take() {
                Some(First::Words(words)) => self.begin(&words).await,
                Some(First::Met { detail, window }) => self.pick_up(&detail, window).await,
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
        match outcome {
            Outcome::Waiting(watch) => self.park(*watch),
            outcome => self.finish(outcome),
        }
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
            Err(Interrupt::Words(words)) if self.task.lesson.is_on && is_next(&words) => {
                self.context.result(
                    "RESULT the person says that this is done. Look at the screen, and lead on from there\n"
                        .into(),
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
        let mut rest = self.keep_along(words);
        if let Some(answer) = self.about_himself(&rest) {
            self.say(&answer);
            rest.clear();
        }
        if rest.is_empty() {
            // Nothing about the task has changed, apart from what the model knows now.
            self.context.sync(&self.world.shelf.memory(), "");
            self.context.result(
                "RESULT paused and resumed. Look at the screen again before acting.\n".into(),
            );
            return Ok(());
        }
        let words = rest.as_str();
        self.gate.add_words(words, self.epoch);
        let switch = self.switch(words);
        if switch.is_none() && replaces(words) {
            self.task.witness.corrected();
            self.task.correction = Some(words.to_string());
            // They want something else than the rest of it.
            self.task.cut_off = None;
        }
        if !self.adopt_ahead(words) {
            self.context.sync(&self.world.shelf.memory(), words);
            let done = self.done_so_far();
            let note = self.switch_note(words);
            self.context.correction(words, &done);
            self.context.result(note);
        }
        // The marks of the last step belong to what was asked before.
        if self.task.lesson.is_on {
            self.clear_drawing();
        }
        if let Some(wish) = switch {
            self.set_lesson(wish == Wish::Show);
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

    /// Whether these words turn work into a lesson, or the other way round. Only the person can do that.
    fn switch(&self, words: &str) -> Option<Wish> {
        let now = if self.task.lesson.is_on {
            Wish::Show
        } else {
            Wish::Do
        };
        wish(words, true).filter(|w| *w != now)
    }

    /// The same for the model, also for an answer that is begun early. Empty if nothing changes.
    fn switch_note(&self, words: &str) -> String {
        match self.switch(words) {
            Some(Wish::Show) => {
                "RESULT the person wants to do the rest themselves. Send the steps that are left, and the app shows them\n"
            }
            Some(Wish::Do) => "RESULT the person wants you to do the rest\n",
            None => "",
        }
        .into()
    }

    /// What was done before the person spoke up, because their words may take some of it back.
    fn done_so_far(&self) -> Vec<String> {
        self.task.witness.deeds()
    }

    fn finish(&mut self, outcome: Outcome) {
        let seconds = self.task.started.elapsed().as_secs_f32();
        let steps = self.task.steps;
        self.forget_request();
        self.set_lesson(false);
        let (summary, verified, phase) = match &outcome {
            Outcome::Done { summary, verified } => (summary.clone(), *verified, Phase::Done),
            Outcome::Stuck { summary } => (summary.clone(), false, Phase::Stuck),
            // One that waits was put aside before it could get here.
            Outcome::Stopped | Outcome::Waiting(_) => {
                self.context
                    .result("RESULT the person stopped the task.\n".into());
                self.note(Event::Finished, "stopped");
                self.waits.release();
                self.phase(Phase::Resting);
                self.after_task(&outcome);
                return;
            }
        };
        let summary = to_them(&summary, &self.task.words.join(". "));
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
        self.waits.hold_for(self.config.pace.result);
        self.after_task(&outcome);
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

    fn set_rule(&mut self, bundle_id: String, rule: AppRule) {
        self.gate.set_rule(&bundle_id, rule);
        if rule == AppRule::Never {
            self.stop_waits_in(&bundle_id);
        }
        self.config.rules.insert(bundle_id, rule);
    }

    /// In a lesson it counts from the end of it.
    fn set_ask_me(&mut self, ask_me: AskMe) {
        self.config.ask_me = ask_me;
        self.gate.set_ask_me(self.asks_now());
    }

    /// A gate that knows the person's settings and no request.
    fn another_gate(&self) -> Gate {
        let mut gate = gate_for(&self.config);
        gate.know_apps(&self.apps);
        gate
    }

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

    /// Let go of every key and button now, and again once an interrupted action has returned. Tells what came of it.
    fn release(
        &mut self,
        running: Option<(crate::world::Blocking<Effect>, oneshot::Sender<Effect>)>,
    ) {
        let execute = self.world.execute.clone();
        let earlier = self.draining.take();
        self.draining = Some(tokio::spawn(async move {
            let let_go =
                |e: Arc<dyn policy::Execute>| tokio::task::spawn_blocking(move || e.release_all());
            let mut results = vec![let_go(execute.clone()).await];
            if let Some((running, tell)) = running {
                match running.await {
                    // The task may be over by now, and then nobody wants to know.
                    Ok(Ok(effect)) => _ = tell.send(effect),
                    Ok(Err(e)) => tracing::debug!(error = %e, "an interrupted action ended"),
                    Err(_) => {}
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

/// How a request is meant, beside what it says. The same for an answer that is begun early.
fn asked(
    words: &str,
    is_lesson: bool,
    screen: Option<&Snapshot>,
    language: Option<&str>,
) -> Asked<'static> {
    Asked {
        is_lesson,
        is_mark: !is_lesson && is_mark(words, screen),
        answer_in: language.and_then(english_name),
    }
}

/// Whether something is to be pointed out. Where a text is being written, a line under a word belongs to the text.
fn is_mark(words: &str, screen: Option<&Snapshot>) -> bool {
    let is_writing = screen.is_some_and(|s| {
        let mut all = s.elements.iter();
        all.any(|e| e.multiline && takes_text(e))
    });
    asks_to_mark(words, is_writing)
}

fn gate_for(config: &Config) -> Gate {
    let mut gate = Gate::default();
    let rules = config.rules.iter();
    rules.for_each(|(id, rule)| gate.set_rule(id, *rule));
    gate.set_ask_me(config.ask_me);
    config.own_apps.iter().for_each(|id| gate.protect(id));
    gate
}

impl Task {
    /// Nothing was thought or done for it yet.
    fn is_new(&self) -> bool {
        self.turns == 0 && self.steps == 0 && self.words.len() < 2
    }

    /// The same task after it has waited, which was no work.
    fn taken_up(self, worked: Duration) -> Self {
        let now = Instant::now();
        Self {
            started: now.checked_sub(worked).unwrap_or(now),
            ..self
        }
    }

    fn new(limits: Limits) -> Self {
        Self {
            started: Instant::now(),
            waited: Duration::ZERO,
            words: Vec::new(),
            language: None,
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
            replies: HashMap::new(),
            barred: None,
            began_with: Vec::new(),
            is_restarting: false,
            dead_end: None,
            found: Vec::new(),
            found_names: HashMap::new(),
            seen: Vec::new(),
            picked: None,
            mistakes: HashSet::new(),
            asked: HashSet::new(),
            announced: HashSet::new(),
            handed_over: HashSet::new(),
            lesson: Lesson::default(),
            pointed: Vec::new(),
            record: Record::default(),
            pictures: 0,
            sight: 0,
            still: 0,
            drawn_text: String::new(),
            obstacle: None,
            has_written: false,
            cut_off: None,
            cut_short: None,
            hops: 0,
            peeks: 0,
            peeked: HashSet::new(),
            wants_tab: HashSet::new(),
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
