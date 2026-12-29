//! Holds the parts together: what the person does goes to the backend in order, and what the backend reports moves
//! the panel, the menu bar and the history.

use crate::{
    backend::{Backend, Origin},
    children, companion,
    history::{History, Recorder},
    hub::Hub,
    login,
    menus::MenuBar,
    pointer::{self, Show},
    settings::{Settings, SettingsFile},
    shortcut,
    talk::{Act, DOUBLE, Escape, HOLD, Talk, watches_escape},
    types::{Fault, HistoryItem},
};
use contract::{
    Point,
    ui::{Phase, UiCommand, UiEvent},
};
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
/// How long the backend gets to stop cleanly when the app quits.
const GRACE: Duration = Duration::from_secs(3);

/// Work for the backend, done one at a time.
enum Job {
    Command(UiCommand, Option<oneshot::Sender<Result<(), Fault>>>),
    Settings(Settings),
}

/// Work for the shell that must not hold up whoever published an event.
enum Chore {
    Phase(Phase),
    /// A click is about to land here, or has landed.
    Click(Option<Point>),
    Pointer(Show),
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
    menu_bar: MenuBar,
    jobs: Sender<Job>,
    chores: Sender<Chore>,
    /// Counts what happens on the panel, so that a late "hide" can tell that it is out of date.
    phases: AtomicU64,
    epoch: AtomicU64,
    /// The tour is open. Listening is only for show, so the hollow stays closed.
    practising: AtomicBool,
    closing: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shell {
    pub fn start(
        app: &AppHandle,
        backend: Arc<dyn Backend>,
        data_dir: PathBuf,
    ) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        let (jobs, job_list) = mpsc::channel();
        let (chores, chore_list) = mpsc::channel();
        let shell = Arc::new(Self {
            app: app.clone(),
            hub: Arc::default(),
            settings: Mutex::new(SettingsFile::open(&data_dir)),
            changing: Mutex::default(),
            history: Mutex::new(History::open(&data_dir)),
            recorder: Mutex::default(),
            talk: Mutex::default(),
            escape: Mutex::default(),
            menu_bar: MenuBar::build(app)?,
            jobs,
            chores,
            phases: AtomicU64::new(0),
            epoch: AtomicU64::new(0),
            practising: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            backend,
            data_dir,
        });
        app.manage(shell.clone());
        shell.hub.settings(shell.settings_now());

        let listener = Arc::downgrade(&shell);
        shell.hub.set_tap(move |event| {
            if let Some(shell) = listener.upgrade() {
                shell.follow(event);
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
        shell.quit_on_signals();
        Ok(shell)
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
        let item = lock(&self.recorder).command(&command, SystemTime::now());
        self.remember(item);
        let _ = self.jobs.send(Job::Command(command, reply));
    }

    pub fn command(&self, command: UiCommand) {
        self.queue(command, None);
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
            Some(Act::Listen) => {
                // The panel comes in while the microphone opens, so no time is lost.
                if !self.practising.load(Ordering::Relaxed) {
                    self.phases.fetch_add(1, Ordering::Relaxed);
                    companion::open(&self.app);
                }
                self.command(UiCommand::StartListening);
            }
            Some(Act::StopListening) => self.command(UiCommand::StopListening),
            Some(Act::Focus) => {
                companion::take_keyboard(&self.app);
            }
            Some(Act::CheckLater(count)) => {
                let shell = self.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(HOLD).await;
                    let act = lock(&shell.talk).still_held(count, Instant::now());
                    shell.act(act);
                });
            }
        }
    }

    pub fn talk_from_menu(self: &Arc<Self>) {
        let now = Instant::now();
        // The same as a tap on the shortcut.
        for act in [lock(&self.talk).press(now), lock(&self.talk).release(now)] {
            if !matches!(act, Some(Act::CheckLater(_))) {
                self.act(act);
            }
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
                    ShortcutState::Pressed => lock(&shell.talk).press(now),
                    ShortcutState::Released => lock(&shell.talk).release(now),
                };
                shell.act(act);
            })
            .map_err(|_| {
                Fault::new(format!(
                    "{} is already used by another app or by macOS. Choose another shortcut.",
                    shortcut::symbols(&keys)
                ))
            })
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
                let twice = lock(&shell.escape).press(Instant::now());
                // Someone typing in the hollow expects one press to be enough.
                if twice || companion::has_keyboard(&shell.app) {
                    shell.command(UiCommand::Stop);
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
        let item = lock(&self.recorder).event(event, SystemTime::now());
        self.remember(item);
        let chore = match event {
            UiEvent::Phase { phase, epoch } => {
                self.epoch.store(*epoch, Ordering::Relaxed);
                lock(&self.talk).phase(*phase);
                // Before the page hears of it.
                if *phase != Phase::Resting {
                    companion::open(&self.app);
                }
                Chore::Phase(*phase)
            }
            UiEvent::Aim { label, at, frame } => {
                let show = Show::Aim {
                    at: *at,
                    frame: *frame,
                    label: label.clone(),
                };
                let _ = self.chores.send(Chore::Pointer(show));
                Chore::Click(Some(*at))
            }
            UiEvent::Landed { ok } => {
                let _ = self.chores.send(Chore::Pointer(Show::Land { ok: *ok }));
                Chore::Click(None)
            }
            UiEvent::Practice { listening, .. } => {
                return lock(&self.talk).practice(*listening);
            }
            _ => return,
        };
        let _ = self.chores.send(chore);
    }

    fn remember(&self, item: Option<HistoryItem>) {
        if let Some(item) = item
            && self.settings().keep_history
        {
            lock(&self.history).add(item);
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
            Chore::Click(at) => self
                .app
                .run_on_main_thread(move || companion::let_click_through(&shell.app, at)),
            Chore::Pointer(show) => self.app.run_on_main_thread(move || pointer::show(show)),
            Chore::Phase(phase) => self.app.run_on_main_thread(move || shell.enter(phase)),
        };
        if let Err(e) = done {
            tracing::debug!("the app is closing: {e}");
        }
    }

    /// On the main thread.
    fn enter(self: &Arc<Self>, phase: Phase) {
        if let Err(e) = self.menu_bar.show_phase(phase) {
            tracing::warn!("the menu bar item was not updated: {e}");
        }
        let turn = self.phases.fetch_add(1, Ordering::Relaxed) + 1;
        // The first Esc is also the person touching the keyboard, so Tip has let go by now. The second one still stops.
        if phase == Phase::Yielded && lock(&self.escape).is_waiting(Instant::now()) {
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
            self.watch_escape(watches_escape(phase));
        }
        if !pointer::stays(phase) {
            pointer::show(Show::Nothing);
        }
        companion::work_through(&self.app, pointer::stays(phase));
        if phase != Phase::Driving {
            companion::let_click_through(&self.app, None);
        }
        match phase {
            Phase::Resting => {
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
                    }
                });
            }
            Phase::Driving => companion::give_keyboard_back(&self.app),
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
        let next = before.with(patch)?;

        let (old_keys, new_keys) = (
            shortcut::parse(&before.shortcut).ok(),
            shortcut::parse(&next.shortcut)?,
        );
        let moved = old_keys != Some(new_keys);
        if moved {
            self.listen_for(new_keys)?;
        }
        let login_moved = !self.backend.is_demo() && before.open_at_login != next.open_at_login;
        let saved = (|| {
            if login_moved {
                login::set(next.open_at_login)?;
            }
            lock(&self.settings).replace(next.clone())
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
        self.hub.settings(next.clone());
        let _ = self.jobs.send(Job::Settings(next.clone()));
        Ok(next)
    }

    pub fn history(&self) -> Vec<HistoryItem> {
        lock(&self.history).items().to_vec()
    }

    /// While Tippamitt is being removed, so that a task that is cut short does not bring the file back.
    pub fn keep_no_history(&self, closed: bool) {
        lock(&self.history).close(closed);
    }

    pub fn clear_history(&self) -> Result<(), Fault> {
        lock(&self.history).clear()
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
