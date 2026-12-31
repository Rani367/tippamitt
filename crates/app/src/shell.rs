//! Holds the parts together: what the person does goes to the backend in order, and what the backend reports moves
//! the panel, the menu bar and the history.

use crate::{
    agent::languages,
    backend::{Backend, Origin},
    children,
    clashes::{self, Owner},
    companion,
    history::{History, Recorder},
    hub::Hub,
    login,
    menus::{self, MenuBar},
    pointer::{self, Show},
    settings::{Settings, SettingsFile},
    shortcut,
    sounds::Moment,
    talk::{Act, DOUBLE, Escape, Escaping, HOLD, Stance, Talk, turns_microphone_off},
    taps::{self, Edge},
    types::{Fault, HistoryItem},
    window,
};
use contract::{
    Point, say,
    ui::{Phase, UiCommand, UiEvent, Wait},
    words::{self, Tongue},
};
use objc2_foundation::MainThreadMarker;
use serde_json::{Map, Value};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::sync::oneshot;

/// How long the panel stays after Tip has come to rest. The hollow has closed by then, and the panel is clear. Someone who
/// speaks up again within this time does not even wait for the panel.
const CLOSING: Duration = Duration::from_millis(1_200);
/// The app has just started, and everything else goes first.
const BEFORE_NEWS: Duration = Duration::from_secs(4);
/// The window goes first, and nobody who is quitting hears that Tip stays.
const AFTER_WINDOW: Duration = Duration::from_millis(800);
/// Until his face is over the rim and his mitt goes up.
const BEFORE_HELLO: Duration = Duration::from_millis(450);
/// Time to read one sentence twice.
const NEWS_SHOWN: Duration = Duration::from_secs(14);
/// How long the backend gets to stop cleanly when the app quits.
const GRACE: Duration = Duration::from_secs(3);

/// Work for the backend, done one at a time.
enum Job {
    Command(UiCommand, Option<oneshot::Sender<Result<(), Fault>>>),
    ClearDrawing,
    GetReady,
    /// The shortcut is held down.
    Hold,
    Settings(Settings),
}

/// Work for the shell that must not hold up whoever published an event.
enum Chore {
    Phase(Phase),
    /// Esc may mean something else now.
    Escape,
    /// The person is about to press keys in another app.
    ForOtherApps,
    /// Clicks are about to land here, or have landed.
    Clicks(Vec<Point>),
    Pointer(Show),
    Waits(Vec<Wait>),
    NameWatch(bool),
    Microphone(bool),
    SaveHistory,
    Flush(Sender<()>),
}

pub struct Shell {
    app: AppHandle,
    pub backend: Arc<dyn Backend>,
    pub hub: Arc<Hub>,
    pub data_dir: PathBuf,
    settings: Mutex<SettingsFile>,
    /// Held while settings are being changed, so that two changes cannot mix.
    changing: Mutex<()>,
    history: Mutex<History>,
    recorder: Mutex<Recorder>,
    talk: Mutex<Talk>,
    escape: Mutex<Escape>,
    stance: Mutex<Stance>,
    menu_bar: MenuBar,
    jobs: Sender<Job>,
    chores: Sender<Chore>,
    /// Counts what happens on the panel, so that a late "hide" can tell that it is out of date.
    phases: AtomicU64,
    epoch: AtomicU64,
    /// The tour is open. Listening is only for show, so the hollow stays closed.
    practising: AtomicBool,
    closing: AtomicBool,
    /// The person has pressed the shortcut and may begin to type, and the field is not there yet.
    awaits_field: AtomicBool,
    /// Somebody is typing in the field.
    is_written_to: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks whether something else on this Mac uses the shortcut, and takes the next best if so. True if it did. On the main
/// thread.
fn settle_shortcut(file: &mut SettingsFile) -> bool {
    let main = MainThreadMarker::new().expect("the shell starts on the main thread");
    let settings = file.get().clone();
    // A shortcut that takes something from VoiceOver still wakes Tip, so whoever chose one keeps it.
    let dictation = clashes::dictation_has_control_twice();
    let is_lost = |keys: &Shortcut| {
        (dictation && shortcut::is_control_twice(keys))
            || matches!(clashes::owner(keys, main), Some(Owner::Macos | Owner::App))
    };
    let next = shortcut::instead_of(&settings.shortcut, is_lost, clashes::is_shared);
    let Some(next) = next else {
        return false;
    };
    let moved = Settings {
        shortcut: next.into(),
        shortcut_before: Some(settings.shortcut),
        ..settings
    };
    if let Err(fault) = file.replace(moved) {
        tracing::warn!("{fault}");
        return false;
    }
    true
}

/// Said at the notch, or at the top of the screen where there is none.
fn where_he_is() -> String {
    say!(
        "I’m staying up here and in the menu bar. To quit me, click my picture there and choose “Quit Tippamitt”"
    )
}

impl Shell {
    pub fn start(
        app: &AppHandle,
        backend: Arc<dyn Backend>,
        data_dir: PathBuf,
    ) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        let (jobs, job_list) = mpsc::channel();
        let (chores, chore_list) = mpsc::channel();
        let mut settings = SettingsFile::open(&data_dir);
        words::set(settings.get().tongue(&languages()));
        let moved = settle_shortcut(&mut settings);
        let shell = Arc::new(Self {
            app: app.clone(),
            hub: Arc::default(),
            settings: Mutex::new(settings),
            changing: Mutex::default(),
            history: Mutex::new(History::open(&data_dir)),
            recorder: Mutex::default(),
            talk: Mutex::default(),
            escape: Mutex::default(),
            stance: Mutex::default(),
            menu_bar: MenuBar::build(app)?,
            jobs,
            chores,
            phases: AtomicU64::new(0),
            epoch: AtomicU64::new(0),
            practising: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            awaits_field: AtomicBool::new(false),
            is_written_to: AtomicBool::new(false),
            backend,
            data_dir,
        });
        app.manage(shell.clone());
        // It was made before anybody knew the language.
        if words::now() != Tongue::En {
            shell.rename_menus();
        }
        pointer::set_text_size(shell.settings().text_size.scale());
        shell.hub.settings(shell.settings_now());

        let listener = Arc::downgrade(&shell);
        shell.hub.set_tap(move |event| {
            if let Some(shell) = listener.upgrade() {
                shell.follow(event);
            }
        });
        let keeper = Arc::downgrade(&shell);
        shell.hub.set_keeper(move |item| {
            if let Some(shell) = keeper.upgrade() {
                shell.remember([item]);
            }
        });
        let worker = shell.clone();
        thread::Builder::new()
            .name("backend".into())
            .spawn(move || worker.work(job_list))?;
        let helper = shell.clone();
        thread::Builder::new()
            .name("shell".into())
            .spawn(move || chore_list.iter().for_each(|chore| helper.chore(chore)))?;
        let pump = shell.hub.clone();
        tauri::async_runtime::spawn(async move { pump.pump_signals().await });

        match shortcut::parse(&shell.settings().shortcut)
            .and_then(|keys| shell.listen_for(keys).map(|()| keys))
        {
            Ok(keys) => shell.menu_bar.show_shortcut(Some(&keys))?,
            Err(fault) => tracing::error!("the shortcut does not work: {fault}"),
        }
        shell.listen_for_taps()?;
        // The tour shows the shortcut anyway.
        if moved && shell.settings().onboarded {
            shell.mention_shortcut();
        }
        shell.quit_on_signals();
        Ok(shell)
    }

    /// Comes out for a moment and says which keys wake Tip from now on.
    fn mention_shortcut(self: &Arc<Self>) {
        let Settings {
            shortcut,
            shortcut_before: Some(before),
            ..
        } = self.settings()
        else {
            return;
        };
        let summary = say!(
            "Something else on this Mac uses {before}, so from now on you wake me with {keys}",
            before = shortcut::spoken(&before),
            keys = shortcut::spoken(&shortcut)
        );
        let shell = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(BEFORE_NEWS).await;
            // Whoever is busy with Tip already has found out how to wake him.
            if lock(&shell.talk).is_idle() {
                shell.mention(summary, false).await;
            }
        });
    }

    /// The main window is gone. Most apps would have quit, so the first time Tip says where he is and how to quit him.
    pub fn say_where(self: &Arc<Self>) {
        let shell = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(AFTER_WINDOW).await;
            // Asked only now, because the window may have been closed twice in this time.
            if shell.settings().told_where || shell.closing.load(Ordering::SeqCst) {
                return;
            }
            // Somebody who is busy with him, or has opened the window again, knows. The next time is early enough.
            if !lock(&shell.talk).is_idle() || window::is_open(&shell.app) {
                return;
            }
            let writer = shell.clone();
            let saved = tauri::async_runtime::spawn_blocking(move || {
                let told = ("told_where".to_owned(), Value::Bool(true));
                writer.change_settings(Map::from_iter([told]))
            });
            match saved.await {
                Ok(Ok(_)) => shell.mention(where_he_is(), false).await,
                // Otherwise he would say it every time.
                Ok(Err(fault)) => tracing::warn!("Tip does not say where he is: {fault}"),
                Err(e) => tracing::error!("Tip does not say where he is: {e}"),
            }
        });
    }

    /// He has come home from the tour. He looks out, waves, and says how to call him.
    pub fn welcome(self: &Arc<Self>) {
        // Whoever has called him already knows.
        if !lock(&self.talk).is_idle() {
            return;
        }
        let summary = say!(
            "I’m home. Press {keys} whenever you need me",
            keys = shortcut::spoken(&self.settings().shortcut)
        );
        let (speaker, shell) = (self.clone(), self.clone());
        tauri::async_runtime::spawn(async move { shell.mention(summary, true).await });
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(BEFORE_HELLO).await;
            speaker.backend.moment(Moment::Hello);
        });
    }

    /// Comes out for a moment with one sentence. The first time he also waves.
    async fn mention(&self, summary: String, waves: bool) {
        let turn = self.phases.load(Ordering::Relaxed);
        let epoch = self.epoch.load(Ordering::Relaxed);
        let phase = |phase| UiEvent::Phase { phase, epoch };
        self.hub.event(phase(Phase::Done));
        if waves {
            self.hub.event(UiEvent::Hello);
        }
        self.hub.event(UiEvent::Finished {
            summary,
            verified: true,
            seconds: 0.0,
            steps: 0,
        });
        tokio::time::sleep(NEWS_SHOWN).await;
        // Showing it counts as one.
        if self.phases.load(Ordering::Relaxed) <= turn + 1 {
            self.hub.event(phase(Phase::Resting));
        }
    }

    // What the person does.

    fn work(&self, jobs: mpsc::Receiver<Job>) {
        let started = self
            .backend
            .start(self.hub.clone(), self.settings(), &self.data_dir);
        if let Err(fault) = started {
            self.report("Tip could not start", fault);
        }
        self.hub.permissions(self.backend.permissions());
        self.hub.engine(self.backend.engine());
        for job in jobs {
            match job {
                Job::Command(command, reply) => {
                    let from = if reply.is_some() {
                        Origin::Page
                    } else {
                        Origin::Shortcut
                    };
                    let result = self.backend.send(command, from);
                    match (reply, result) {
                        (Some(reply), result) => drop(reply.send(result)),
                        // The shortcut or the menu asked, so no page can show what went wrong.
                        (None, Err(fault)) => self.report("Tip could not do that", fault),
                        (None, Ok(())) => {}
                    }
                }
                Job::ClearDrawing => self.backend.clear_drawing(),
                Job::GetReady => self.backend.get_ready(),
                Job::Hold => self.backend.hold(),
                Job::Settings(settings) => self.backend.settings_changed(settings),
            }
        }
    }

    fn report(&self, title: &str, fault: Fault) {
        self.hub.event(UiEvent::Phase {
            phase: Phase::Stuck,
            epoch: self.epoch.load(Ordering::Relaxed),
        });
        self.hub.event(UiEvent::Problem {
            title: title.into(),
            fix: fault.0,
            permission: None,
        });
    }

    fn queue(&self, command: UiCommand, reply: Option<oneshot::Sender<Result<(), Fault>>>) {
        if let UiCommand::Practice { on } = command {
            self.practising.store(on, Ordering::Relaxed);
            lock(&self.talk).practice(false);
        }
        self.follow_field(&command);
        let items = lock(&self.recorder).command(&command, SystemTime::now());
        self.remember(items);
        let _ = self.jobs.send(Job::Command(command, reply));
    }

    /// What the person types and sends turns the microphone off, before the words themselves arrive. In the tour typed words
    /// lead to nothing.
    fn follow_field(&self, command: &UiCommand) {
        let writes = matches!(
            command,
            UiCommand::Field {
                has_keyboard: true,
                has_words: true
            }
        );
        // These two are about something else, and whoever is typing goes on. After anything else Tip may need the keyboard.
        if !matches!(
            command,
            UiCommand::StopWaiting { .. } | UiCommand::Remember { .. }
        ) {
            self.is_written_to.store(writes, Ordering::Relaxed);
        }
        let is_button = matches!(command, UiCommand::Microphone { .. });
        if let Some(off) = turns_microphone_off(command)
            && (is_button || !self.practising.load(Ordering::Relaxed))
        {
            self.turn_microphone(off);
        }
    }

    fn turn_microphone(&self, off: bool) {
        {
            let mut settings = lock(&self.settings);
            if settings.get().microphone_off == off {
                return;
            }
            // It is off all the same, until the app quits.
            if let Err(fault) = settings.turn_microphone(off) {
                tracing::warn!("{fault}");
            }
            let _ = self.jobs.send(Job::Settings(settings.get().clone()));
        }
        self.hub.settings(self.settings_now());
    }

    pub fn command(&self, command: UiCommand) {
        self.queue(command, None);
    }

    /// Somebody has opened Tippamitt or is writing to Tip, and probably wants him soon.
    pub fn get_ready(&self) {
        let _ = self.jobs.send(Job::GetReady);
    }

    /// Like [`Self::command`], and reports what the backend said.
    pub async fn send(&self, command: UiCommand) -> Result<(), Fault> {
        let (reply, answer) = oneshot::channel();
        self.queue(command, Some(reply));
        answer.await.unwrap_or_else(|_| {
            Err(Fault::new(
                "Tip has stopped. Quit Tippamitt and open it again.",
            ))
        })
    }

    fn act(self: &Arc<Self>, act: Option<Act>) {
        match act {
            None => {}
            Some(Act::Listen(count)) => {
                // The panel comes in while the microphone opens, so no time is lost.
                if !self.practising.load(Ordering::Relaxed) {
                    self.phases.fetch_add(1, Ordering::Relaxed);
                    companion::open(&self.app);
                }
                self.command(UiCommand::StartListening);
                self.check_later(count);
            }
            Some(Act::Hold) => drop(self.jobs.send(Job::Hold)),
            Some(Act::StopListening) => self.command(UiCommand::StopListening),
            Some(Act::Focus) => {
                // The tour has a field of its own.
                let awaits =
                    lock(&self.talk).is_awaited() && !self.practising.load(Ordering::Relaxed);
                self.awaits_field.store(awaits, Ordering::Relaxed);
                companion::take_keyboard(&self.app);
            }
            Some(Act::CheckLater(count)) => self.check_later(count),
            Some(Act::Write) => {
                if !self.practising.load(Ordering::Relaxed) {
                    self.phases.fetch_add(1, Ordering::Relaxed);
                    companion::open(&self.app);
                    // At once, so that the first letters are not typed into another app. The page keeps them for the field.
                    self.awaits_field.store(true, Ordering::Relaxed);
                    let app = self.app.clone();
                    let _ = self
                        .app
                        .run_on_main_thread(move || companion::take_keyboard(&app));
                }
                self.command(UiCommand::StartListening);
            }
            Some(Act::PutAway) => {
                self.awaits_field.store(false, Ordering::Relaxed);
                self.command(UiCommand::StopListening);
            }
        }
    }

    /// Whether the key is still down then.
    fn check_later(self: &Arc<Self>, count: u64) {
        let shell = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(HOLD).await;
            let act = lock(&shell.talk).still_held(count, Instant::now());
            shell.act(act);
        });
    }

    pub fn talk_from_menu(self: &Arc<Self>) {
        let now = Instant::now();
        // The same as a tap on the shortcut.
        let presses = [self.pressed(now), lock(&self.talk).release(now)];
        for act in presses {
            if !matches!(act, Some(Act::CheckLater(_))) {
                self.act(act);
            }
        }
    }

    /// The microphone is off, or somebody is typing at this moment.
    fn is_for_typing(&self) -> bool {
        self.is_written_to.load(Ordering::Relaxed)
            || self.settings().microphone_off
            || !self.backend.has_microphone()
    }

    /// The shortcut went down. On the main thread.
    fn pressed(&self, now: Instant) -> Option<Act> {
        if self.is_for_typing() {
            let has_keyboard = companion::has_keyboard(&self.app);
            lock(&self.talk).press_to_write(has_keyboard)
        } else {
            lock(&self.talk).press(now)
        }
    }

    fn listen_for(self: &Arc<Self>, keys: Shortcut) -> Result<(), Fault> {
        let shell = Arc::downgrade(self);
        self.app
            .global_shortcut()
            .on_shortcut(keys, move |_, _, event| {
                let Some(shell) = shell.upgrade() else { return };
                let now = Instant::now();
                let act = match event.state {
                    ShortcutState::Pressed => shell.pressed(now),
                    ShortcutState::Released => lock(&shell.talk).release(now),
                };
                shell.act(act);
            })
            .map_err(|_| {
                Fault::new(say!(
                    "Another app already uses {keys}. Try another one.",
                    keys = shortcut::symbols(&keys)
                ))
            })
    }

    /// Control twice does what the first shortcut does, for everybody who has not chosen another one. Behind the lock screen
    /// macOS keeps shortcuts from us but not the state of the keys, and nobody could see who listens there.
    fn listen_for_taps(self: &Arc<Self>) -> std::io::Result<()> {
        let shell = Arc::downgrade(self);
        let is_wanted = move || {
            shell.upgrade().is_some_and(|shell| {
                shortcut::parse(&shell.settings().shortcut)
                    .is_ok_and(|keys| shortcut::is_control_twice(&keys))
                    && !voice::is_locked()
            })
        };
        let shell = Arc::downgrade(self);
        let tell = move |edge| {
            let Some(shell) = shell.upgrade() else { return };
            let app = shell.app.clone();
            let _ = app.run_on_main_thread(move || {
                let now = Instant::now();
                let act = match edge {
                    Edge::Pressed => shell.pressed(now),
                    Edge::Released => lock(&shell.talk).release(now),
                };
                shell.act(act);
            });
        };
        taps::watch(is_wanted, tell)
    }

    fn watch_escape(self: &Arc<Self>, watch: bool) {
        // A measurement must not take Esc away from whoever works on this Mac meanwhile.
        #[cfg(debug_assertions)]
        let watch = watch && !companion::is_measured();
        let (keys, escape) = (
            self.app.global_shortcut(),
            Shortcut::new(None, Code::Escape),
        );
        if watch == keys.is_registered(escape) {
            return;
        }
        let shell = Arc::downgrade(self);
        let result = if watch {
            keys.on_shortcut(escape, move |_, _, event| {
                let Some(shell) = shell
                    .upgrade()
                    .filter(|_| event.state == ShortcutState::Pressed)
                else {
                    return;
                };
                let writes = shell.is_for_typing();
                let means = lock(&shell.stance).escape(writes);
                match means {
                    Some(Escaping::Clear) => {
                        let _ = shell.jobs.send(Job::ClearDrawing);
                    }
                    Some(Escaping::Once) => shell.command(UiCommand::Stop),
                    // Also right after his work has ended, see `enter`.
                    Some(Escaping::Twice) | None => {
                        let twice = lock(&shell.escape).press(Instant::now());
                        // Someone typing in the hollow expects one press to be enough.
                        if twice || companion::has_keyboard(&shell.app) {
                            shell.command(UiCommand::Stop);
                        }
                    }
                }
            })
        } else {
            keys.unregister(escape)
        };
        if let Err(e) = result {
            tracing::warn!("Esc cannot be watched: {e}");
        }
    }

    // What the backend reports.

    /// Runs before any page sees the event, so history is complete when a page reads it on `finished`.
    fn follow(&self, event: &UiEvent) {
        let items = lock(&self.recorder).event(event, SystemTime::now());
        self.remember(items);
        let is_new_stance = lock(&self.stance).follow(event);
        let chore = match event {
            UiEvent::Phase { phase, epoch } => {
                self.epoch.store(*epoch, Ordering::Relaxed);
                taps::tip_works(pointer::stays(*phase));
                lock(&self.talk).phase(*phase);
                // Before the page hears of it.
                if *phase != Phase::Resting {
                    companion::open(&self.app);
                }
                Chore::Phase(*phase)
            }
            UiEvent::Learning { steps: 0, .. } => Chore::ForOtherApps,
            UiEvent::Microphone { open } => Chore::Microphone(*open),
            _ if is_new_stance => Chore::Escape,
            UiEvent::Waits { items } => Chore::Waits(items.clone()),
            UiEvent::NameWatch { on, .. } => Chore::NameWatch(*on),
            UiEvent::Aim {
                label,
                at,
                frame,
                to,
            } => {
                let show = Show::Aim {
                    at: *at,
                    frame: *frame,
                    label: label.clone(),
                };
                let _ = self.chores.send(Chore::Pointer(show));
                Chore::Clicks([Some(*at), *to].into_iter().flatten().collect())
            }
            UiEvent::Landed { ok } => {
                let _ = self.chores.send(Chore::Pointer(Show::Land { ok: *ok }));
                Chore::Clicks(Vec::new())
            }
            UiEvent::Practice { listening, .. } => {
                return lock(&self.talk).practice(*listening);
            }
            _ => return,
        };
        let _ = self.chores.send(chore);
    }

    fn remember(&self, items: impl IntoIterator<Item = HistoryItem>) {
        let mut items = items.into_iter().peekable();
        if items.peek().is_some() && self.settings().keep_history {
            let mut history = lock(&self.history);
            items.for_each(|item| history.add(item));
            let _ = self.chores.send(Chore::SaveHistory);
        }
    }

    fn chore(self: &Arc<Self>, chore: Chore) {
        let shell = self.clone();
        let done = match chore {
            Chore::SaveHistory => {
                if let Err(fault) = lock(&self.history).save() {
                    tracing::warn!("{fault}");
                }
                Ok(())
            }
            Chore::Flush(reply) => {
                let _ = reply.send(());
                Ok(())
            }
            Chore::Clicks(at) => self
                .app
                .run_on_main_thread(move || companion::let_clicks_through(&shell.app, &at)),
            Chore::Escape => self
                .app
                .run_on_main_thread(move || shell.watch_escape_if_needed()),
            Chore::ForOtherApps => self
                .app
                .run_on_main_thread(move || companion::give_keyboard_back(&shell.app)),
            Chore::Waits(items) => self.app.run_on_main_thread(move || {
                if let Err(e) = shell.menu_bar.show_waits(&items) {
                    tracing::warn!("the menu does not show what Tip waits for: {e}");
                }
            }),
            Chore::NameWatch(on) => self.app.run_on_main_thread(move || {
                if let Err(e) = shell.menu_bar.show_name_watch(on) {
                    tracing::warn!("the menu bar item was not updated: {e}");
                }
            }),
            Chore::Microphone(open) => self.app.run_on_main_thread(move || {
                if let Err(e) = shell.menu_bar.show_microphone(open) {
                    tracing::warn!("the menu bar item was not updated: {e}");
                }
                shell.watch_escape_if_needed();
            }),
            Chore::Pointer(show) => self.app.run_on_main_thread(move || pointer::show(show)),
            Chore::Phase(phase) => self.app.run_on_main_thread(move || shell.enter(phase)),
        };
        if let Err(e) = done {
            tracing::debug!("the app is closing: {e}");
        }
    }

    /// On the main thread.
    fn watch_escape_if_needed(self: &Arc<Self>) {
        let writes = self.is_for_typing();
        let wanted = lock(&self.stance).escape(writes).is_some();
        self.watch_escape(wanted);
    }

    /// On the main thread.
    fn enter(self: &Arc<Self>, phase: Phase) {
        if let Err(e) = self.menu_bar.show_phase(phase) {
            tracing::warn!("the menu bar item was not updated: {e}");
        }
        let turn = self.phases.fetch_add(1, Ordering::Relaxed) + 1;
        // Between the two presses his work may have come to an end, or turned into waiting for something. The second one still
        // stops.
        if matches!(phase, Phase::Yielded | Phase::Done)
            && lock(&self.escape).is_waiting(Instant::now())
        {
            let shell = self.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(DOUBLE).await;
                let _ = shell.app.clone().run_on_main_thread(move || {
                    if shell.phases.load(Ordering::Relaxed) == turn {
                        shell.watch_escape(false);
                    }
                });
            });
        } else {
            self.watch_escape_if_needed();
        }
        // In a lesson the mitt rests beside the thing that the person is to press.
        let is_their_turn = lock(&self.stance).is_their_turn();
        if !pointer::stays(phase) && !is_their_turn {
            pointer::show(Show::Nothing);
        }
        companion::work_through(&self.app, pointer::stays(phase));
        if phase != Phase::Driving {
            companion::let_clicks_through(&self.app, &[]);
        }
        // The first letter makes the work rest, and what was on its way before it must not take the keyboard away.
        let writes = self.is_written_to.load(Ordering::Relaxed);
        match phase {
            Phase::Resting => {
                companion::give_keyboard_back(&self.app);
                let shell = self.clone();
                tauri::async_runtime::spawn(async move {
                    // As long as nothing has happened since, and longer while the person writes in the panel.
                    let mut waits = true;
                    while waits {
                        tokio::time::sleep(CLOSING).await;
                        let (sender, hidden) = oneshot::channel();
                        let late = shell.clone();
                        let _ = shell.app.run_on_main_thread(move || {
                            let current = late.phases.load(Ordering::Relaxed) == turn;
                            let _ = sender.send(!current || companion::hide(&late.app));
                        });
                        waits = !hidden.await.unwrap_or(true);
                        if waits {
                            shell.get_ready();
                        }
                    }
                });
            }
            // Something of Tip's may have taken it since the press, such as a click that was under way.
            Phase::Listening if self.awaits_field.swap(false, Ordering::Relaxed) => {
                companion::take_keyboard(&self.app);
            }
            // They go on in their own app, and do not have to click there first. While he still listens, the next request
            // may just as well be typed.
            Phase::Done | Phase::Stuck if !writes && !lock(&self.stance).hears() => {
                companion::give_keyboard_back(&self.app);
            }
            Phase::Driving if !writes => companion::give_keyboard_back(&self.app),
            Phase::Yielded if is_their_turn && !writes => companion::give_keyboard_back(&self.app),
            _ => {}
        }
    }

    // Settings and history.

    pub fn settings(&self) -> Settings {
        lock(&self.settings).get().clone()
    }

    /// Also asks macOS about the login item, because the person can change it in System Settings.
    pub fn settings_now(&self) -> Settings {
        let mut settings = self.settings();
        if !self.backend.is_demo()
            && let Some(on) = login::is_on()
        {
            settings.open_at_login = on;
        }
        settings
    }

    /// Blocking. All of the patch takes effect, or none of it.
    pub fn change_settings(self: &Arc<Self>, patch: Map<String, Value>) -> Result<Settings, Fault> {
        let _turn = lock(&self.changing);
        let before = self.settings_now();
        let turns_microphone = patch.contains_key("microphone_off");
        let mut next = before.with(patch)?;

        let (old_keys, new_keys) = (
            shortcut::parse(&before.shortcut).ok(),
            shortcut::parse(&next.shortcut)?,
        );
        let moved = old_keys != Some(new_keys);
        if moved {
            shortcut::refuse(&new_keys, self.owner_of(new_keys)?)?;
            self.listen_for(new_keys)?;
            next.shortcut_before = None;
        }
        let login_moved = !self.backend.is_demo() && before.open_at_login != next.open_at_login;
        let saved = (|| {
            if login_moved {
                login::set(next.open_at_login)?;
            }
            // The backend hears of it before anybody else can act on it. Whoever has just turned the microphone off and
            // presses the shortcut must not be heard first.
            let mut settings = lock(&self.settings);
            // Something may have been typed and sent meanwhile.
            if !turns_microphone {
                next.microphone_off = settings.get().microphone_off;
            }
            settings.replace(next.clone())?;
            words::set(next.tongue(&languages()));
            let _ = self.jobs.send(Job::Settings(next.clone()));
            Ok(())
        })();
        if let Err(fault) = saved {
            if moved {
                let _ = self.app.global_shortcut().unregister(new_keys);
            }
            if login_moved {
                let _ = login::set(before.open_at_login);
            }
            return Err(fault);
        }
        if moved {
            if let Some(old) = old_keys {
                let _ = self.app.global_shortcut().unregister(old);
            }
            let _ = self.menu_bar.show_shortcut(Some(&new_keys));
        }
        if before.language != next.language {
            self.rename_menus();
        }
        if before.text_size != next.text_size {
            pointer::set_text_size(next.text_size.scale());
        }
        self.hub.settings(next.clone());
        Ok(next)
    }

    /// Only the main thread may ask.
    fn owner_of(&self, keys: Shortcut) -> Result<Option<Owner>, Fault> {
        let (tell, told) = mpsc::channel();
        let asked = self.app.run_on_main_thread(move || {
            let main = MainThreadMarker::new().expect("on the main thread");
            let _ = tell.send(clashes::owner(&keys, main));
        });
        // Without an answer `tell` is gone as well.
        asked
            .ok()
            .and_then(|()| told.recv().ok())
            .ok_or_else(|| Fault::new(say!("Tippamitt is closing.")))
    }

    fn rename_menus(self: &Arc<Self>) {
        let shell = self.clone();
        let _ = self.app.run_on_main_thread(move || {
            let app = &shell.app;
            let renamed = shell
                .menu_bar
                .write_words()
                .and_then(|()| app.set_menu(menus::app_menu(app)?).map(drop));
            if let Err(e) = renamed {
                tracing::warn!("the menus keep their old language: {e}");
            }
        });
    }

    pub fn history(&self) -> Vec<HistoryItem> {
        let items = lock(&self.recorder).settle(SystemTime::now());
        self.remember(items);
        lock(&self.history).items().to_vec()
    }

    /// While Tippamitt is being removed, so that a task that is cut short does not bring the file back.
    pub fn keep_no_history(&self, closed: bool) {
        lock(&self.history).close(closed);
    }

    pub fn clear_history(&self) -> Result<(), Fault> {
        lock(&self.history).clear()?;
        self.backend.forget_requests();
        Ok(())
    }

    // The end.

    /// `kill`, Ctrl-C and logging out all quit in the same clean way as the menu.
    fn quit_on_signals(&self) {
        use tokio::signal::unix::{SignalKind, signal};
        for kind in [
            SignalKind::terminate(),
            SignalKind::interrupt(),
            SignalKind::hangup(),
        ] {
            let app = self.app.clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(mut signal) = signal(kind) {
                    signal.recv().await;
                    app.exit(0);
                    // Only reached if the main thread is stuck. Nothing we started may stay behind.
                    tokio::time::sleep(GRACE * 3).await;
                    children::end_all(Duration::from_secs(1));
                    std::process::exit(1);
                }
            });
        }
    }

    /// On the main thread, as the last thing the app does. Always comes back within a few seconds.
    pub fn shut_down(&self) {
        if self.closing.swap(true, Ordering::SeqCst) {
            return;
        }
        let items = lock(&self.recorder).quit();
        self.remember(items);
        let (saved, wait_saved) = mpsc::channel();
        let _ = self.chores.send(Chore::Flush(saved));
        let (stopped, wait_stopped) = mpsc::channel();
        let backend = self.backend.clone();
        thread::spawn(move || {
            backend.shutdown(GRACE);
            let _ = stopped.send(());
        });
        if wait_stopped
            .recv_timeout(GRACE + Duration::from_millis(500))
            .is_err()
        {
            tracing::warn!("the agent did not stop in time");
        }
        let _ = wait_saved.recv_timeout(Duration::from_secs(1));
        let forced = children::end_all(Duration::from_secs(1));
        if forced > 0 {
            tracing::warn!("{forced} child processes had to be ended by force");
        }
    }
}
