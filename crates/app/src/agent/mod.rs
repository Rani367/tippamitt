//! The real backend: joins the harness, the Mac, the voice and the model.
//!
//! # Who knows what
//!
//! There is one epoch counter, [`control::Liveness`]. The harness, the executor and every stop share it, so a stop takes
//! effect in the call that asks for it, however busy the rest is.
//!
//! [`Core`] keeps one small set of facts, the [`Desk`], behind one lock, and publishes to the hub only while holding it.
//! That is what keeps events from the harness, the voice and the timers in one order.

mod aloud;
mod brain;
mod clock;
mod cues;
#[cfg(feature = "dev")]
mod dev;
mod director;
#[cfg(feature = "parakeet")]
mod ears;
mod film;
mod library;
mod mac;
mod memory;
mod name;
mod notes;
mod pace;
mod programs;
mod rest;
mod shelf;
mod speech;
#[cfg(test)]
mod tests;
mod tongues;
mod words;
mod writing;

pub use brain::{Engines, Order, Running};
pub use mac::{Mac, Watch, languages};
pub(crate) use notes::Places;
pub(crate) use programs::resource;
pub(crate) use shelf::{Files, request};

use crate::{
    backend::{Backend, Origin},
    hub::Hub,
    network::{Monitor, Network},
    settings::Settings,
    sounds::{Cue, Moment, Sounds, Speaker},
    types::{
        AppEntry, AppRule, EngineStatus, Fault, Hardware, Memory, Model, PermissionKind,
        PermissionState, Permissions, Routine, Schedule, SpeechLanguage,
    },
    uninstall::BUNDLE_ID,
};
use brain::Brain;
use contract::{
    Draw, Perceive,
    keep::Shelf,
    say,
    ui::{Phase, UiCommand, UiEvent, Wait},
    voice::VoiceEvent,
};
use control::{Board, Control, Liveness, Placed};
use cues::{Cues, Do, Told};
use director::Director;
use engine::{Catalogue, Downloader, download::DownloadError};
use film::Film;
use harness::World;
use library::Library;
use memory::MemoryWatch;
use notes::{Kept, Notes, Rules};
use objc2_foundation::MainThreadMarker;
use pace::{Aim, Paced};
use policy::{Execute, Gate};
use rest::{Need, Rest};
use speech::{Retry, Talk};
use std::{
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use tokio::{
    runtime::{self, Runtime},
    sync::{
        Notify,
        mpsc::{UnboundedReceiver, unbounded_channel},
        watch,
    },
};
use voice::{EventSink, Hearing, VoiceError, VoiceSession};
use writing::{Field, Writing};

/// One that was not checked stays at least this long, because the person should look.
const UNCHECKED_SHOWN: Duration = Duration::from_secs(14);
/// Time to read an offer below the result, and to take it up.
const OFFER_SHOWN: Duration = Duration::from_secs(14);
/// Long enough to read what Tip waits for from now on.
const WAIT_SHOWN: Duration = Duration::from_secs(4);
/// How often macOS is asked what it allows: while something is missing, and when all is well.
const POLL_MISSING: Duration = Duration::from_secs(1);
const POLL_COMPLETE: Duration = Duration::from_secs(5);

/// How long a result stays on screen: as long as somebody needs who reads slowly, and no longer, because it lies over the
/// app that they want to go on in.
fn time_to_read(summary: &str, verified: bool) -> Duration {
    let words = summary.split_whitespace().count().min(240) as u32;
    let read = Duration::from_secs(2) + words * Duration::from_millis(500);
    read.max(if verified {
        Duration::from_secs(4)
    } else {
        UNCHECKED_SHOWN
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type MakeVoice = Box<dyn Fn(EventSink, Hearing) -> Result<VoiceSession, VoiceError> + Send + Sync>;
type MakeDownloader = Box<dyn Fn(&Path) -> Result<Downloader, DownloadError> + Send + Sync>;
type Remember = Box<dyn Fn(Arc<Kept<Notes>>) + Send + Sync>;
/// To be told whether anything is drawn, from any thread and whenever that changes. Returns at once.
pub type Drawn = Box<dyn Fn(bool) + Send + Sync>;
type MakeDraw = Box<dyn FnOnce(Drawn) -> Arc<dyn Draw> + Send>;

/// Everything at the edges, so that tests can put something else there.
pub struct Parts {
    /// The same counter that `execute` checks.
    pub live: Arc<Liveness>,
    pub perceive: Arc<dyn Perceive>,
    pub execute: Arc<dyn Execute>,
    /// Draws over other apps.
    pub draw: MakeDraw,
    /// Moves the mitt to this point, along with the thing that is dragged there.
    pub carry: pace::Carry,
    /// How long a step is shown on screen before it happens.
    pub shown: Duration,
    pub mac: Arc<dyn Mac>,
    pub voice: MakeVoice,
    /// The person speaks nothing but English to Tip.
    pub hears_only_english: fn() -> bool,
    /// What kind of internet there is.
    pub network: watch::Receiver<Network>,
    pub engines: Arc<dyn Engines>,
    pub catalogue: Catalogue,
    pub downloader: MakeDownloader,
    pub sounds: Arc<dyn Sounds>,
    /// How long nobody has to need Tip before he gives his memory back.
    pub patience: Duration,
    /// Rules, history limit and our own bundle id are filled in at the start.
    pub harness: harness::Config,
}

pub struct Agent {
    parts: Mutex<Option<Parts>>,
    /// Tells the system part where to remember what it asked for.
    remember: Remember,
    core: OnceLock<Arc<Core>>,
    runtime: Mutex<Option<Runtime>>,
    /// Watches the network for as long as the app runs.
    _monitor: Option<Monitor>,
}

/// What the desk of the person at the reception would hold: who is speaking, and what is on.
struct Desk {
    director: Director,
    talk: Talk,
    film: Film,
    writing: Writing,
    /// The tour is open: words are shown and lead to nothing.
    practice: bool,
    retry: Retry,
    /// Typed or repeated words, which the harness does not send back. They belong to the task that is about to begin.
    asked: Option<String>,
    /// The request in hand was spoken, so an answer may be, too.
    by_voice: bool,
    /// Counts published phases and the times set for putting away, so that a timer can tell that it is out of date.
    turn: u64,
    cues: Cues,
    /// Words wait until then for the sound before them.
    words_from: Instant,
    /// So many notes are written down.
    noted: usize,
    /// Names for the recogniser, from the last look.
    words: Vec<String>,
    /// What Tip waits for, by id.
    waits: Vec<String>,
    /// Something new is waited for, and that is how the task in hand ends.
    armed: bool,
    /// What was waited for has come, and its result has not been shown yet. The person may be away.
    came: bool,
    /// The person does it with their own hands, so nobody takes over.
    is_lesson: bool,
    /// Something is drawn over other apps.
    drawing: bool,
}

impl Desk {
    /// Tip does nothing, shows nothing and hears nothing.
    fn is_free(&self) -> bool {
        self.director.phase() == Phase::Resting
            && self.talk.is_closed()
            && !self.writing.is_open
            && !self.practice
            && !self.is_lesson
            && !self.drawing
    }

    fn need(&self) -> Need {
        let phase = self.director.phase();
        let is_busy = self.director.in_task() || phase == Phase::Listening || self.is_lesson;
        let writes = self.writing.is_open || self.writing.is_written_in();
        if is_busy || !self.talk.is_closed() || writes {
            Need::Busy
        } else if phase == Phase::Resting {
            Need::Nothing
        } else {
            Need::Shown
        }
    }
}

struct Core {
    hub: Arc<Hub>,
    runtime: runtime::Handle,
    perceive: Arc<dyn Perceive>,
    mac: Arc<dyn Mac>,
    sounds: Arc<dyn Sounds>,
    harness: harness::Handle,
    paced: Arc<Paced>,
    brain: Arc<Brain>,
    rest: Arc<Rest>,
    library: Arc<Library>,
    places: Places,
    rules: Kept<Rules>,
    shelf: Arc<Files>,
    draw: Arc<dyn Draw>,
    settings: Mutex<Settings>,
    desk: Mutex<Desk>,
    voice: Mutex<Option<VoiceSession>>,
    /// Gives leave to open the microphone, unless it is off or somebody is typing.
    hearing: Hearing,
    /// macOS lets us have the microphone.
    access: AtomicBool,
    /// Something was just asked of macOS, so its answer is worth a look.
    look_again: Notify,
    /// The microphone is really open.
    mic: AtomicBool,
    /// Counts how often Tip was silenced.
    hushed: AtomicU64,
    /// Held while Tip works, so that the display does not go dark over a long task.
    awake: Mutex<Option<Watch>>,
    memory: Mutex<Option<MemoryWatch>>,
    app_names: OnceLock<Vec<String>>,
    closed: AtomicBool,
    /// A request from the command line is being carried out.
    #[cfg(feature = "dev")]
    tried: AtomicBool,
}

impl Agent {
    /// The real thing. Shows no prompt and opens nothing yet.
    pub fn system(main: MainThreadMarker) -> Result<Self, Fault> {
        let live = Arc::new(Liveness::new());
        let control = Arc::new(Control::new(main, live.clone()));
        let mac = Arc::new(mac::System::new(control.clone()));
        let catalogue = Catalogue::built_in().map_err(|e| {
            tracing::error!("the built-in catalogue cannot be read: {e}");
            Fault::new("This copy of Tippamitt is damaged. Install it again.")
        })?;
        let (tell, network) = watch::channel(Network::default());
        let monitor = Monitor::start(tell);
        let listener = network.clone();
        let parts = Parts {
            live,
            perceive: control.clone(),
            execute: control.clone(),
            draw: Box::new(move |drawn| {
                Arc::new(Board::new(control, move |marks: Vec<Placed>| {
                    drawn(!marks.is_empty());
                    crate::pointer::show_marks(marks);
                }))
            }),
            carry: Box::new(crate::pointer::carry),
            shown: pace::SHOWN,
            mac: mac.clone(),
            voice: Box::new(move |events, hearing| {
                tongues::voice(events, hearing, listener.clone())
            }),
            network,
            hears_only_english: tongues::hears_only_english,
            engines: Arc::new(brain::System(programs::find())),
            catalogue,
            downloader: Box::new(|models| Downloader::new(models)),
            sounds: Arc::new(Speaker::system()),
            patience: rest::PATIENCE,
            harness: harness::Config {
                locale: mac::locale(),
                ..harness::Config::default()
            },
        };
        let agent = Self::with(parts);
        Ok(Self {
            _monitor: monitor,
            remember: Box::new(move |notes| mac.remember_in(notes)),
            ..agent
        })
    }

    pub fn with(parts: Parts) -> Self {
        Self {
            parts: Mutex::new(Some(parts)),
            remember: Box::new(|_| {}),
            core: OnceLock::new(),
            runtime: Mutex::default(),
            _monitor: None,
        }
    }

    fn core(&self) -> Result<&Arc<Core>, Fault> {
        self.core
            .get()
            .ok_or_else(|| Fault::new("Tip did not start. Quit Tippamitt and open it again."))
    }

    /// For the journal of the harness, which tests print when something goes wrong.
    pub fn journal(&self) -> String {
        self.core
            .get()
            .map(|c| c.harness.export_journal())
            .unwrap_or_default()
    }
}

impl Core {
    fn gate(&self) -> Gate {
        let mut gate = Gate::default();
        gate.protect(BUNDLE_ID);
        for (id, rule) in self.rules.get() {
            gate.set_rule(&id, policy_rule(rule));
        }
        gate
    }

    // What the harness reports.

    async fn follow(self: Arc<Self>, mut events: UnboundedReceiver<UiEvent>) {
        while let Some(event) = events.recv().await {
            let mut desk = lock(&self.desk);
            let ready = desk.director.take(event, || self.brain.no_answer());
            for event in ready {
                self.publish(&mut desk, event);
            }
        }
    }

    /// The only way to the pages. Sounds and speech follow what is published.
    fn publish(self: &Arc<Self>, desk: &mut Desk, event: UiEvent) {
        let event = desk.writing.retell(event);
        match &event {
            UiEvent::Phase { phase, .. } => {
                desk.turn += 1;
                if *phase == Phase::Thinking {
                    self.mac.prepare();
                    // The weights may have been given back while Tip only waited.
                    if desk.came {
                        self.brain.wake();
                    }
                }
                if matches!(phase, Phase::Resting | Phase::Listening) {
                    self.forget_what_came(desk);
                }
                if *phase == Phase::Listening {
                    // Only now is it known that somebody speaks to him, and not just anybody in the room.
                    self.hushed.fetch_add(1, Ordering::SeqCst);
                    self.with_voice(VoiceSession::hush);
                }
                if *phase == Phase::Resting {
                    desk.is_lesson = false;
                    self.forget_field(desk);
                }
            }
            // Always before the aim of the same step.
            UiEvent::Step { ok: None, .. } => self.paced.aim(Aim::Nothing),
            UiEvent::Aim { to, .. } => self.paced.aim(to.map_or(Aim::At, Aim::Carry)),
            UiEvent::Happened { .. } => {
                desk.came = true;
                self.paced.hurry(true);
            }
            UiEvent::Lesson { on } => desk.is_lesson = *on,
            // It goes with the result, and that has gone already.
            UiEvent::Offer { .. } if desk.director.phase() != Phase::Done => return,
            _ => {}
        }
        self.sound(desk, &event);
        self.hub.event(event.clone());
        #[cfg(feature = "dev")]
        dev::tell(self, &event);
        match &event {
            UiEvent::Phase { phase, .. } => {
                self.follow_work(desk);
                if *phase == Phase::Thinking
                    && let Some(committed) = desk.asked.take()
                {
                    self.publish(
                        desk,
                        UiEvent::Transcript {
                            committed,
                            tentative: String::new(),
                            done: true,
                        },
                    );
                }
                if std::mem::take(&mut desk.armed) && *phase == Phase::Done {
                    self.put_away_later(desk, WAIT_SHOWN);
                }
            }
            UiEvent::Waits { items } => self.follow_waits(desk, items),
            UiEvent::Lesson { .. } => self.follow_work(desk),
            // No sound: the person sees and hears that the step before was right.
            UiEvent::YourTurn { text, .. } => self.say(desk, &aloud::aloud(text)),
            UiEvent::Offer { .. } => self.put_away_later(desk, OFFER_SHOWN),
            UiEvent::ApprovalNeeded { approval } => self.say(
                desk,
                &format!(
                    "I need your answer. {} {} in {}?",
                    approval.verb, approval.target, approval.app
                ),
            ),
            UiEvent::HeadsUp { verb, target, .. } => self.say(desk, &format!("{verb} {target}.")),
            UiEvent::Question { text, .. } => {
                self.say(desk, text);
                self.listen_for_answer(desk);
            }
            UiEvent::HandOff { reason, .. } => self.say(desk, reason),
            UiEvent::Problem { title, fix, .. } => self.say(desk, &format!("{title}. {fix}")),
            UiEvent::AppNotAllowed { name, .. } => {
                self.say(desk, &format!("macOS has not allowed {name} yet."));
            }
            UiEvent::Say { text } => self.say(desk, text),
            UiEvent::Finished {
                summary, verified, ..
            } if desk.director.phase() == Phase::Done => {
                let came = self.forget_what_came(desk);
                self.say(desk, &aloud::ending(summary, *verified));
                let shown = time_to_read(summary, *verified);
                if came {
                    self.put_away_once_seen(desk, shown);
                } else {
                    self.put_away_later(desk, shown);
                }
            }
            _ => {}
        }
    }

    /// What was waited for has come and is told now, or something else has begun. True if it had come.
    fn forget_what_came(&self, desk: &mut Desk) -> bool {
        self.paced.hurry(false);
        std::mem::take(&mut desk.came)
    }

    fn follow_waits(self: &Arc<Self>, desk: &mut Desk, items: &[Wait]) {
        for new in items.iter().filter(|w| !desk.waits.contains(&w.id)) {
            desk.armed = true;
            self.say(desk, &new.words);
        }
        desk.waits = items.iter().map(|w| w.id.clone()).collect();
    }

    /// Follows what the board says, from its own thread.
    async fn follow_drawing(self: Arc<Self>, mut drawn: UnboundedReceiver<bool>) {
        while let Some(on) = drawn.recv().await {
            let mut desk = lock(&self.desk);
            if desk.drawing != on {
                desk.drawing = on;
                self.publish(&mut desk, UiEvent::Drawing { on });
            }
        }
    }

    /// Takes the place of an earlier time, if there was one.
    fn put_away_later(self: &Arc<Self>, desk: &mut Desk, after: Duration) {
        desk.turn += 1;
        self.runtime
            .spawn(self.clone().put_away_after(desk.turn, after));
    }

    async fn put_away_after(self: Arc<Self>, turn: u64, after: Duration) {
        tokio::time::sleep(after).await;
        let mut desk = lock(&self.desk);
        if desk.turn == turn {
            self.put_away(&mut desk);
        }
    }

    /// For a result that nobody was waiting for in front of the screen. The time begins when the person is back.
    fn put_away_once_seen(self: &Arc<Self>, desk: &mut Desk, after: Duration) {
        desk.turn += 1;
        let (core, turn) = (self.clone(), desk.turn);
        let (shown, before) = (Instant::now(), self.perceive.entry().pointer);
        self.runtime.spawn(async move {
            loop {
                // Rarely, once they have been away for long.
                let pause = shown.elapsed() / 10;
                tokio::time::sleep(pause.clamp(Duration::from_secs(1), Duration::from_secs(15)))
                    .await;
                if lock(&core.desk).turn != turn {
                    return;
                }
                let hands = core.perceive.entry();
                if hands.since_key.min(hands.since_touch) < shown.elapsed()
                    || hands.pointer != before
                {
                    break;
                }
            }
            core.put_away_after(turn, after).await;
        });
    }

    fn put_away(self: &Arc<Self>, desk: &mut Desk) {
        if let Some(rest) = desk.director.put_away() {
            self.publish(desk, rest);
            // An offer goes with the result, and one that came meanwhile may take its place.
            self.harness.command(UiCommand::Dismiss);
        }
    }

    /// For as long as there is work, the display stays on. Called whenever the phase or what the person does with Tip has
    /// changed, which also says whether he is needed. Their hands on the mouse and the keys do not stop him: only Esc twice,
    /// "Stop" and their words do.
    fn follow_work(&self, desk: &Desk) {
        self.rest.need(desk.need());
        let works = matches!(desk.director.phase(), Phase::Thinking | Phase::Driving);
        let mut awake = lock(&self.awake);
        if !works {
            *awake = None;
        } else if awake.is_none() {
            *awake = self.mac.stay_awake();
        }
    }

    // Sound and speech.

    /// Whatever is published may have a sound.
    fn sound(self: &Arc<Self>, desk: &mut Desk, event: &UiEvent) {
        let noted = self.shelf.memory().notes.len();
        let told = Told {
            by_voice: desk.by_voice,
            speaks: lock(&self.settings).spoken_replies,
            is_lesson: desk.is_lesson,
            has_kept: noted > desk.noted,
            is_own_fault: matches!(event, UiEvent::Problem { .. })
                && matches!(
                    self.brain.no_answer(),
                    Some(director::NoAnswer::Engine(_) | director::NoAnswer::Stuck)
                ),
        };
        let all = desk.cues.follow(event, told, Instant::now());
        // What the person writes on the page between two tasks is not news.
        if matches!(event, UiEvent::Phase { .. }) || all.contains(&Do::Play(Cue::Memory)) {
            desk.noted = noted;
        }
        for one in all {
            match one {
                Do::Play(cue) => self.play(desk, cue),
                Do::PlayAfter(pause, cue) => {
                    let (core, mark) = (self.clone(), desk.cues.mark());
                    self.runtime.spawn(async move {
                        tokio::time::sleep(pause).await;
                        let mut desk = lock(&core.desk);
                        if desk.cues.is_still(mark, cue) {
                            core.play(&mut desk, cue);
                        }
                    });
                }
                Do::Fade(cue, over) => self.sounds.fade(cue, over),
                Do::Attend(on) => self.sounds.attend(on),
            }
        }
    }

    fn play(&self, desk: &mut Desk, cue: Cue) {
        desk.words_from = Instant::now() + self.sounds.cue(cue);
    }

    /// Tip's hand comes down on something.
    fn pats(&self) {
        if lock(&self.desk).cues.steps(Instant::now()) {
            self.sounds.cue(Cue::Step);
        }
    }

    /// The model answers in the language of the request and the app speaks its own, so each text is spoken in the language
    /// that it is in. The sound comes first, and then the words.
    fn say(self: &Arc<Self>, desk: &Desk, text: &str) {
        if !lock(&self.settings).spoken_replies || text.trim().is_empty() {
            return;
        }
        let language =
            tongues::of(text).unwrap_or_else(|| contract::words::now().code().to_owned());
        if desk.words_from <= Instant::now() {
            self.with_voice(|v| v.say_in(text, &language));
            return;
        }
        let (core, text) = (self.clone(), text.to_owned());
        let (from, hushed) = (desk.words_from, self.hushed.load(Ordering::SeqCst));
        self.runtime.spawn(async move {
            tokio::time::sleep_until(from.into()).await;
            if core.hushed.load(Ordering::SeqCst) == hushed {
                core.with_voice(|v| v.say_in(text, &language));
            }
        });
    }

    /// False if there is no voice session, or it has ended.
    fn with_voice(&self, act: impl FnOnce(&VoiceSession) -> Result<(), VoiceError>) -> bool {
        lock(&self.voice).as_ref().is_some_and(|voice| {
            act(voice)
                .inspect_err(|e| tracing::error!("the voice session is gone: {e}"))
                .is_ok()
        })
    }

    // What the person does.

    fn obey(self: &Arc<Self>, command: UiCommand, from: Origin) -> Result<(), Fault> {
        let mut desk = lock(&self.desk);
        let desk = &mut *desk;
        match command {
            UiCommand::StartListening if !self.hearing.may_open() => {
                if desk.practice {
                    // The page says what the shortcut does, and that is all there is to it.
                    self.practised(desk, true, "", "", false);
                    self.end_practice(desk);
                } else {
                    self.begin_writing(desk);
                }
            }
            UiCommand::StopListening if !self.hearing.may_open() => self.end_writing(desk),
            UiCommand::Field {
                has_keyboard,
                has_words,
            } => self.follow_field(
                desk,
                Field {
                    has_keyboard,
                    has_words,
                },
            ),
            UiCommand::Microphone { on: true } => self.speak(desk),
            // It came with the settings, and is closed by now.
            UiCommand::Microphone { on: false } => {}
            UiCommand::StartListening => {
                if !desk.practice {
                    // Loading takes a few seconds, about as long as a sentence.
                    self.brain.wake();
                    self.harness.command(UiCommand::StartListening);
                }
                self.listen(desk, from);
            }
            UiCommand::StopListening => {
                self.finish_listening(desk);
                if !desk.practice {
                    self.harness.command(UiCommand::StopListening);
                }
            }
            // The tour answers typed words by itself.
            UiCommand::Submit { .. } if desk.practice => {}
            UiCommand::Submit { text } => {
                self.leave_field(desk);
                self.close_microphone(desk);
                desk.by_voice = false;
                if !desk.director.has_work() {
                    desk.retry = Retry::Ask(text.clone());
                }
                self.ask(desk, text);
            }
            UiCommand::DoItForMe => {
                self.pressed_instead(desk);
                desk.by_voice = false;
                // As if they had said it.
                self.ask(desk, "Do it for me".into());
            }
            UiCommand::Answer { .. } => {
                self.leave_field(desk);
                self.close_microphone(desk);
                self.harness.command(command);
            }
            UiCommand::Resume if desk.director.has_work() || desk.writing.is_open => {
                self.leave_field(desk);
                self.harness.command(command);
            }
            UiCommand::Resume => self.try_again(desk),
            UiCommand::Stop => self.stop(desk),
            UiCommand::Dismiss => self.put_away(desk),
            UiCommand::Practice { on } => self.practise(desk, on),
            UiCommand::Run { routine, values } => {
                self.run(desk, &routine, values)?;
                self.pressed_instead(desk);
            }
            UiCommand::Approve { .. }
            | UiCommand::Decline { .. }
            | UiCommand::StopWaiting { .. }
            | UiCommand::Remember { .. } => self.harness.command(command),
        }
        Ok(())
    }

    /// Does a routine again, with one value for each gap.
    fn run(self: &Arc<Self>, desk: &mut Desk, id: &str, values: Vec<String>) -> Result<(), Fault> {
        // Not in the middle of a task, whose words it would change.
        if desk.director.in_task() {
            return Err(Fault::new(say!(
                "I am busy. Try again when I have finished."
            )));
        }
        self.leave_field(desk);
        let routines = self.shelf.routines();
        let routine = routines
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Fault::new(say!("This routine is gone.")))?;
        let request = shelf::request(routine, &values)
            .ok_or_else(|| Fault::new(say!("Fill in every gap first.")))?;
        desk.by_voice = false;
        self.typed_in(&request);
        desk.retry = Retry::Ask(request.clone());
        desk.asked = Some(request);
        if clock::needs_model(routine) {
            self.brain.wake();
        }
        self.harness.command(UiCommand::Run {
            routine: id.to_owned(),
            values,
        });
        Ok(())
    }

    fn try_again(self: &Arc<Self>, desk: &mut Desk) {
        match desk.retry.clone() {
            Retry::Nothing => self.put_away(desk),
            Retry::Listen if !self.hearing.may_open() => self.begin_writing(desk),
            Retry::Listen => {
                self.brain.wake();
                self.harness.command(UiCommand::StartListening);
                self.listen(desk, Origin::Page);
            }
            Retry::Ask(text) => self.ask(desk, text),
        }
    }

    fn ask(&self, desk: &mut Desk, text: String) {
        desk.asked = Some(text.clone());
        // If the engine gave up before, this is the moment to try that again as well.
        self.brain.wake();
        self.typed_in(&text);
        self.harness.command(UiCommand::Submit { text });
    }

    /// Tells in which language these words are, that nobody has spoken.
    fn typed_in(&self, words: &str) {
        let code = tongues::typed(words);
        self.harness.voice(VoiceEvent::Language { code });
    }

    fn stop(self: &Arc<Self>, desk: &mut Desk) {
        // First, because this raises the epoch here and now.
        self.harness.command(UiCommand::Stop);
        self.draw.draw(Vec::new());
        let is_working = desk.director.has_work();
        let is_there = desk.director.phase() == Phase::Listening || !desk.talk.is_closed();
        // Whoever only closes the field needs no answer to that.
        let was_busy = is_working || (is_there && self.hearing.may_open());
        self.leave_field(desk);
        self.close_microphone(desk);
        // Also what was to be said in a moment.
        self.hushed.fetch_add(1, Ordering::SeqCst);
        self.with_voice(VoiceSession::hush);
        if desk.practice {
            self.end_practice(desk);
        } else if was_busy {
            // Whoever only listened is sent home.
            let cue = if is_working {
                Cue::Stopped
            } else {
                Cue::Sleeping
            };
            desk.cues.stops();
            self.play(desk, cue);
        }
    }

    /// Every app there is, with what the person and macOS say about it.
    fn apps(&self) -> Vec<AppEntry> {
        let gate = self.gate();
        let apps = self.perceive.installed_apps().unwrap_or_default();
        apps.into_iter()
            .filter(|a| a.bundle_id != BUNDLE_ID && !a.bundle_id.is_empty())
            .map(|app| {
                AppEntry {
                    icon_png_base64: self.mac.icon(&app.bundle_id),
                    allowed_by_macos: self.mac.can_control(&app.bundle_id),
                    // System prompts are off limits whatever is chosen.
                    rule: if gate.may_read(&app) {
                        shown_rule(gate.rule_for(&app.bundle_id))
                    } else {
                        AppRule::Never
                    },
                    bundle_id: app.bundle_id,
                    name: app.name,
                }
            })
            .collect()
    }

    async fn poll_permissions(self: Arc<Self>) {
        loop {
            let mac = self.mac.clone();
            let Ok(now) = tokio::task::spawn_blocking(move || mac.permissions()).await else {
                return;
            };
            // Nobody waits for a microphone that is off.
            let can_hear = allows(now.microphone) || lock(&self.settings).microphone_off;
            let complete = can_hear && allows(now.screen) && allows(now.control);
            let has_microphone = allows(now.microphone);
            // The pages know it before he begins to listen.
            self.hub.permissions(now);
            self.follow_access(has_microphone);
            let pause = if complete {
                POLL_COMPLETE
            } else {
                POLL_MISSING
            };
            let _ = tokio::time::timeout(pause, self.look_again.notified()).await;
        }
    }

    /// What Tip thinks with is the first thing to go, as soon as nobody needs him.
    fn memory_is_short(&self, is_short: bool) {
        self.rest.memory_is_short(is_short);
        // The Mac has a voice of its own, and what hears better is back in a moment.
        if is_short {
            self.with_voice(VoiceSession::free_memory);
        }
    }

    /// Nobody has needed Tip for a while.
    async fn give_back(self: Arc<Self>) {
        let core = self.clone();
        let _ = tokio::task::spawn_blocking(move || core.library.sweep()).await;
        self.brain.rest().await;
        self.library.tidy();
        // Whoever turns to him does so with the desk locked.
        let _desk = lock(&self.desk);
        if self.rest.is_due() {
            self.with_voice(VoiceSession::free_memory);
        }
    }

    /// Asks macOS. Never for a microphone that nobody is going to use.
    fn request(&self, kind: PermissionKind) -> Result<(), Fault> {
        if kind == PermissionKind::Microphone && lock(&self.settings).microphone_off {
            return Ok(());
        }
        self.mac.request(kind)
    }

    /// Closes the microphone and drops the session, which can take a while if the speech service hangs.
    fn end_voice(&self, patience: Duration) {
        let Some(voice) = lock(&self.voice).take() else {
            return;
        };
        let (done, wait) = mpsc::channel();
        thread::spawn(move || {
            drop(voice);
            let _ = done.send(());
        });
        if wait.recv_timeout(patience).is_err() {
            tracing::warn!("the voice session did not end in time");
        }
    }
}

fn allows(state: PermissionState) -> bool {
    matches!(state, PermissionState::Granted | PermissionState::SomeApps)
}

fn policy_rule(rule: AppRule) -> policy::AppRule {
    match rule {
        AppRule::Ask => policy::AppRule::Ask,
        AppRule::Allow => policy::AppRule::Allow,
        AppRule::Never => policy::AppRule::Never,
    }
}

fn shown_rule(rule: policy::AppRule) -> AppRule {
    match rule {
        policy::AppRule::Ask => AppRule::Ask,
        policy::AppRule::Allow => AppRule::Allow,
        policy::AppRule::Never => AppRule::Never,
    }
}

impl Backend for Agent {
    fn start(&self, hub: Arc<Hub>, settings: Settings, data_dir: &Path) -> Result<(), Fault> {
        let parts = lock(&self.parts)
            .take()
            .ok_or_else(|| Fault::new("Tip was started twice."))?;
        let inside = |e: &dyn std::fmt::Display| {
            tracing::error!("Tip could not start: {e}");
            Fault::new("Quit Tippamitt and open it again. If that does not help, restart your Mac.")
        };
        let runtime = runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .thread_name("agent")
            .enable_all()
            .build()
            .map_err(|e| inside(&e))?;
        let handle = runtime.handle().clone();
        *lock(&self.runtime) = Some(runtime);
        let _inside = handle.enter();

        let places = Places::new(data_dir);
        places.keep_out_of_backups();
        let notes = Arc::new(Kept::<Notes>::open(places.notes.clone()));
        (self.remember)(notes.clone());
        let rules = Kept::<Rules>::open(places.rules.clone());
        let hardware = parts.mac.hardware(&places.models).map_err(|e| inside(&e))?;
        let rest = Rest::new(parts.patience);
        let brain = Brain::new(parts.engines, handle.clone(), hub.clone(), rest.clone());
        let paced = Arc::new(Paced::new(
            parts.execute,
            parts.live.clone(),
            parts.shown,
            parts.carry,
        ));
        let shelf = Arc::new(Files::open(&places));
        // Through a channel, because the board may call while it holds a lock that `draw` needs.
        let (tell, drawn) = unbounded_channel();
        let draw = (parts.draw)(Box::new(move |on| {
            let _ = tell.send(on);
        }));

        let mut config = parts.harness;
        config.own_apps.push(BUNDLE_ID.into());
        config.ask_me = settings.ask_me;
        config.rules.extend(
            rules
                .get()
                .into_iter()
                .map(|(id, rule)| (id, policy_rule(rule))),
        );
        if let Some(profile) = parts.catalogue.profile(hardware.tier()) {
            const SMALL: u32 = 12_000;
            config.fold_at = profile.history_tokens();
            if profile.conversation_tokens <= SMALL {
                config.notes_budget /= 2;
            }
            // Splash keeps what it has read by itself.
            let engine = engine::hardware::recommend(&hardware, &parts.catalogue);
            config.has_prompt_cache = profile.llama.prompt_cache_mib > 0
                || engine.engines.first() == Some(&engine::EngineKind::Splash);
        }
        #[cfg(feature = "dev")]
        let trial = dev::order()?.map(|order| (order, config.clone()));
        let (harness, events) = harness::spawn(
            World {
                perceive: parts.perceive.clone(),
                execute: paced.clone(),
                guard: parts.live.clone(),
                planner: brain.clone(),
                draw: draw.clone(),
                shelf: shelf.clone(),
            },
            config,
        );

        // Nothing that understands speech is loaded or fetched before somebody can speak.
        let access = allows(parts.mac.permissions().microphone);
        let hearing = Hearing::new(!settings.microphone_off && access);
        let reader = harness.clone();
        brain.on_ready(move || reader.engine_has_started());

        let voice_changed = Arc::new(OnceLock::<std::sync::Weak<Core>>::new());
        let library = Library::new(library::Setup {
            downloader: (parts.downloader)(&places.models).map_err(|e| inside(&e))?,
            catalogue: parts.catalogue,
            hardware,
            places: places.clone(),
            notes,
            brain: brain.clone(),
            hub: hub.clone(),
            runtime: handle.clone(),
            network: parts.network,
            hears_only_english: parts.hears_only_english,
            hearing: hearing.clone(),
            stay_up: {
                let mac = parts.mac.clone();
                Box::new(move || mac.stay_up())
            },
            voice_changed: {
                let core = voice_changed.clone();
                Box::new(move || {
                    if let Some(core) = core.get().and_then(std::sync::Weak::upgrade) {
                        core.use_voice_files();
                    }
                })
            },
        });
        let core = Arc::new(Core {
            hub,
            runtime: handle.clone(),
            perceive: parts.perceive,
            mac: parts.mac,
            sounds: parts.sounds,
            harness,
            paced,
            brain,
            rest: rest.clone(),
            library,
            places,
            rules,
            shelf,
            draw,
            settings: Mutex::new(settings),
            desk: Mutex::new(Desk {
                director: Director::default(),
                talk: Talk::default(),
                film: Film::default(),
                writing: Writing::default(),
                practice: false,
                retry: Retry::Nothing,
                asked: None,
                by_voice: false,
                turn: 0,
                cues: Cues::default(),
                words_from: Instant::now(),
                noted: 0,
                words: Vec::new(),
                waits: Vec::new(),
                armed: false,
                came: false,
                is_lesson: false,
                drawing: false,
            }),
            voice: Mutex::default(),
            hearing,
            access: AtomicBool::new(access),
            look_again: Notify::new(),
            mic: AtomicBool::new(false),
            hushed: AtomicU64::new(0),
            awake: Mutex::default(),
            memory: Mutex::default(),
            app_names: OnceLock::new(),
            closed: AtomicBool::new(false),
            #[cfg(feature = "dev")]
            tried: AtomicBool::new(false),
        });
        let _ = voice_changed.set(Arc::downgrade(&core));
        {
            let settings = lock(&core.settings);
            core.sounds.choose(settings.sounds, settings.music);
        }
        let hand = Arc::downgrade(&core);
        core.paced.on_pat(move || {
            if let Some(core) = hand.upgrade() {
                core.pats();
            }
        });

        let listener = Arc::downgrade(&core);
        let sink: EventSink = Box::new(move |event: VoiceEvent| {
            if let Some(core) = listener.upgrade() {
                core.heard(event);
            }
        });
        let voice = (parts.voice)(sink, core.hearing.clone());
        match voice {
            Ok(voice) => *lock(&core.voice) = Some(voice),
            // Typing works without it.
            Err(e) => tracing::error!("no voice: {e}"),
        }
        if let Some(own) = core.sounds.own() {
            core.with_voice(|voice| voice.share(own));
        }
        core.use_voice_files();
        handle.spawn(core.clone().follow(events));
        handle.spawn(core.clone().follow_drawing(drawn));
        handle.spawn(core.clone().poll_permissions());
        core.library.open();
        core.look_for_words_later();
        core.follow_name();
        core.follow_clock();
        let short = Arc::downgrade(&core);
        *lock(&core.memory) = Some(MemoryWatch::start(move |is_short| {
            if let Some(core) = short.upgrade() {
                core.memory_is_short(is_short);
            }
        }));
        let resting = core.clone();
        handle.spawn(rest::follow(rest, move || resting.clone().give_back()));
        #[cfg(feature = "dev")]
        if let Some((order, config)) = trial {
            dev::carry_out(&core, order, config);
        }
        self.core
            .set(core)
            .map_err(|_| Fault::new("Tip was started twice."))
    }

    fn send(&self, command: UiCommand, from: Origin) -> Result<(), Fault> {
        self.core()?.obey(command, from)
    }

    fn get_ready(&self) {
        // Looking at the screen from a command line needs no model.
        #[cfg(feature = "dev")]
        if matches!(dev::order(), Ok(Some(_))) {
            return;
        }
        if let Ok(core) = self.core() {
            core.brain.get_ready();
        }
    }

    fn hold(&self) {
        if let Ok(core) = self.core() {
            core.hold(&mut lock(&core.desk));
        }
    }

    fn clear_drawing(&self) {
        if let Ok(core) = self.core() {
            core.draw.draw(Vec::new());
        }
    }

    fn settings_changed(&self, settings: Settings) {
        let Ok(core) = self.core() else { return };
        let before = std::mem::replace(&mut *lock(&core.settings), settings.clone());
        core.harness.set_ask_me(settings.ask_me);
        core.sounds.choose(settings.sounds, settings.music);
        if before.spoken_replies && !settings.spoken_replies {
            core.with_voice(VoiceSession::hush);
        }
        core.follow_microphone(&mut lock(&core.desk));
        if before.hands_free && !settings.hands_free {
            let mut desk = lock(&core.desk);
            core.finish_listening(&mut desk);
            core.forget_film(&mut desk);
        }
        core.follow_name();
    }

    fn moment(&self, moment: Moment) {
        if let Ok(core) = self.core() {
            crate::sounds::follow(&*core.sounds, moment);
        }
    }

    fn permissions(&self) -> Permissions {
        match self.core() {
            Ok(core) => core.mac.permissions(),
            Err(_) => Permissions {
                microphone: PermissionState::Unknown,
                screen: PermissionState::Unknown,
                control: PermissionState::Unknown,
                control_name: control::permissions::control_pane_name().into(),
                per_app_control: false,
            },
        }
    }

    fn has_microphone(&self) -> bool {
        self.core().is_ok_and(|core| core.has_microphone())
    }

    fn request_permission(&self, kind: PermissionKind) -> Result<(), Fault> {
        self.core()?.request(kind)
    }

    fn open_permission_settings(&self, kind: PermissionKind) -> Result<(), Fault> {
        if self.core()?.mac.open_settings(kind) {
            Ok(())
        } else {
            Err(Fault::new(
                "System Settings did not open. Open it yourself, then go to Privacy & Security.",
            ))
        }
    }

    fn allow_app(&self, bundle_id: &str) -> Result<(), Fault> {
        self.core()?.mac.allow_app(bundle_id);
        Ok(())
    }

    fn hardware(&self) -> Hardware {
        match self.core() {
            Ok(core) => core.library.hardware(),
            Err(_) => Hardware {
                chip: "Mac".into(),
                memory_gb: 0,
                free_disk_gb: 0,
                macos: String::new(),
                supported: false,
            },
        }
    }

    fn models(&self) -> Vec<Model> {
        self.core().map(|c| c.library.models()).unwrap_or_default()
    }

    fn download_model(&self, id: &str, anyway: bool) -> Result<(), Fault> {
        self.core()?.library.download(id, anyway)
    }

    fn pause_download(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.pause(id)
    }

    fn cancel_download(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.cancel(id)
    }

    fn activate_model(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.activate(id)
    }

    fn remove_model(&self, id: &str) -> Result<(), Fault> {
        self.core()?.library.remove(id)
    }

    fn add_local_model(&self, path: &Path) -> Result<Model, Fault> {
        self.core()?.library.add(path)
    }

    fn engine(&self) -> EngineStatus {
        self.core().map_or_else(
            |fault| EngineStatus {
                state: crate::types::EngineState::Failed,
                name: String::new(),
                detail: fault.0,
            },
            |c| c.brain.status(),
        )
    }

    fn apps(&self) -> Vec<AppEntry> {
        self.core().map(|c| c.apps()).unwrap_or_default()
    }

    fn set_app_rule(&self, bundle_id: &str, rule: AppRule) -> Result<(), Fault> {
        let core = self.core()?;
        let app = contract::AppInfo {
            bundle_id: bundle_id.to_owned(),
            name: String::new(),
            pid: 0,
        };
        let mut gate = Gate::default();
        gate.protect(BUNDLE_ID);
        gate.set_rule(bundle_id, policy_rule(rule));
        if rule != AppRule::Never && !gate.may_read(&app) {
            return Err(Fault::new(
                "Tip never uses its own window or the security prompts of macOS.",
            ));
        }
        core.rules.change(|rules| {
            rules.insert(bundle_id.to_owned(), rule);
        })?;
        core.harness.set_rule(bundle_id, policy_rule(rule));
        Ok(())
    }

    fn memory(&self) -> Result<Memory, Fault> {
        Ok((*self.core()?.shelf.memory()).clone())
    }

    fn save_memory(&self, memory: Memory) -> Result<Memory, Fault> {
        self.core()?.shelf.save_memory(memory)
    }

    fn routines(&self) -> Result<Vec<Routine>, Fault> {
        Ok(self.core()?.shelf.shown())
    }

    fn save_routine(
        &self,
        id: &str,
        name: &str,
        schedule: Option<Schedule>,
    ) -> Result<Routine, Fault> {
        self.core()?.shelf.save_routine(id, name, schedule)
    }

    fn remove_routine(&self, id: &str) -> Result<(), Fault> {
        self.core()?.shelf.remove_routine(id)
    }

    fn restore_routine(&self, id: &str) -> Result<Routine, Fault> {
        self.core()?.shelf.restore_routine(id)
    }

    fn speech_languages(&self) -> Result<Vec<SpeechLanguage>, Fault> {
        tongues::all()
    }

    fn forget_requests(&self) {
        if let Ok(core) = self.core() {
            core.harness.clear_journal();
        }
    }

    fn erase(&self) -> Result<(), Fault> {
        // Tip did not start, so nothing runs. The shell deletes the whole folder next.
        let Some(core) = self.core.get() else {
            return Ok(());
        };
        // Before the stop, because a routine that is cut short writes down how it ended.
        core.shelf.close(true);
        core.stop(&mut lock(&core.desk));
        core.library.close();
        core.end_voice(Duration::from_secs(3));
        core.runtime.block_on(core.brain.let_go());
        core.places.erase().map_err(|e| {
            core.shelf.close(false);
            tracing::warn!("cannot erase everything: {e}");
            Fault::new("Some files could not be deleted. Try again.")
        })
    }

    fn shutdown(&self, grace: Duration) {
        if let Some(core) = self.core.get()
            && !core.closed.swap(true, Ordering::SeqCst)
        {
            core.harness.command(UiCommand::Stop);
            core.draw.draw(Vec::new());
            *lock(&core.awake) = None;
            *lock(&core.memory) = None;
            core.library.close();
            // Both at once, so that a slow one does not use up the time of the other.
            thread::scope(|s| {
                s.spawn(|| core.end_voice(grace));
                s.spawn(|| {
                    // The timer needs to know its runtime.
                    let _inside = core.runtime.enter();
                    let closing = tokio::time::timeout(grace, core.brain.close());
                    if core.runtime.block_on(closing).is_err() {
                        tracing::warn!("the engine did not stop in time");
                    }
                });
            });
        }
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_background();
        }
    }
}

/// The two voice files that come with the app, or where they are in development.
#[cfg(feature = "parakeet")]
fn shipped_voice() -> Option<std::path::PathBuf> {
    programs::resource("voice")
}
