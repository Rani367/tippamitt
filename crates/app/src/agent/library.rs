//! The models on this Mac and on their way here.

use super::{
    brain::{Brain, Choice, Order},
    lock,
    notes::{Kept, LocalModel, Notes, Places},
};
use crate::{
    hub::Hub,
    network::Network,
    types::{
        DownloadProgress, EngineState, Fault, Hardware as Shown, Model, ModelKind, ModelState,
        Trouble,
    },
};
use engine::{
    Catalogue, Downloader, EngineKind, Hardware, Mode, ModelFile, ModelPaths, Profile, VoiceModel,
    download::{Controller, DownloadError, Progress, Stage, StoredState, control},
    hardware::{DISK_RESERVE, GIB, free_space, recommend},
    launch::Folders,
    select,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    runtime::Handle,
    sync::watch,
    task::JoinHandle,
    time::{Instant, MissedTickBehavior, interval},
};
use voice::Hearing;

/// How often the pages hear about a download.
const TICK: Duration = Duration::from_millis(250);
const GONE: &str = "That model is not in the list any more. Open the list again.";

struct Running {
    controller: Controller,
    what: Work,
    task: JoinHandle<()>,
}

pub struct Library {
    me: Weak<Self>,
    catalogue: Catalogue,
    downloader: Downloader,
    hardware: Hardware,
    places: Places,
    notes: Arc<Kept<Notes>>,
    brain: Arc<Brain>,
    hub: Arc<Hub>,
    runtime: Handle,
    running: Mutex<HashMap<String, Running>>,
    /// The last word on each download that is not in the plain state of its files.
    latest: Mutex<HashMap<String, DownloadProgress>>,
    /// How often in a row a download has stopped, by the id of its model.
    stops: Mutex<HashMap<String, usize>>,
    network: watch::Receiver<Network>,
    /// The person wants it although it costs them something. Counts until they are on a better connection.
    agreed: AtomicBool,
    /// What waits for a connection that costs nothing.
    held: Mutex<BTreeSet<String>>,
    hears_only_english: fn() -> bool,
    hearing: Hearing,
    /// Runs when a voice file has arrived or was removed.
    voice_changed: Box<dyn Fn() + Send + Sync>,
}

/// What to do about a model that is not ready.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    /// Check what is here and download the rest.
    Fetch,
    /// Only check. Nobody asked for a download.
    Check,
}

#[cfg(feature = "parakeet")]
fn is_ears(id: &str) -> bool {
    id == super::ears::BETTER_EARS
}
/// Without the feature nothing can use them.
#[cfg(not(feature = "parakeet"))]
fn is_ears(_: &str) -> bool {
    false
}

/// Either kind, as the catalogue has it.
enum Entry<'a> {
    Agent(&'a engine::Model),
    Voice(&'a VoiceModel),
}

pub struct Setup {
    pub catalogue: Catalogue,
    pub downloader: Downloader,
    pub hardware: Hardware,
    pub places: Places,
    pub notes: Arc<Kept<Notes>>,
    pub brain: Arc<Brain>,
    pub hub: Arc<Hub>,
    pub runtime: Handle,
    pub network: watch::Receiver<Network>,
    /// The person speaks nothing else to Tip.
    pub hears_only_english: fn() -> bool,
    /// Off for somebody who only types.
    pub hearing: Hearing,
    pub voice_changed: Box<dyn Fn() + Send + Sync>,
}

impl Library {
    pub fn new(setup: Setup) -> Arc<Self> {
        let Setup {
            catalogue,
            downloader,
            hardware,
            places,
            notes,
            brain,
            hub,
            runtime,
            network,
            hears_only_english,
            hearing,
            voice_changed,
        } = setup;
        let library = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            catalogue,
            downloader,
            hardware,
            places,
            notes,
            brain,
            hub,
            runtime,
            running: Mutex::default(),
            latest: Mutex::default(),
            stops: Mutex::default(),
            network,
            agreed: AtomicBool::new(false),
            held: Mutex::default(),
            hears_only_english,
            hearing,
            voice_changed,
        });
        let follower = Self::follow_network(library.me.clone(), library.network.clone());
        library.runtime.spawn(follower);
        library
    }

    // What the connection costs.

    async fn follow_network(me: Weak<Self>, mut network: watch::Receiver<Network>) {
        while network.changed().await.is_ok() {
            let now = *network.borrow_and_update();
            let Some(library) = me.upgrade() else { return };
            if !now.costly {
                library.agreed.store(false, Ordering::SeqCst);
            }
            if library.is_too_dear() {
                library.hold_all();
            } else if now.online {
                library.go_on();
            }
        }
    }

    /// Nothing is fetched through a phone or on a plan that counts, unless the person said so.
    fn is_too_dear(&self) -> bool {
        self.network.borrow().costly && !self.agreed.load(Ordering::SeqCst)
    }

    fn hold_all(&self) {
        let running = lock(&self.running);
        let fetching = running
            .iter()
            .filter(|(_, run)| run.what == Work::Fetch && !run.task.is_finished());
        for (id, run) in fetching {
            lock(&self.held).insert(id.clone());
            run.controller.pause();
        }
    }

    /// Whatever waited for this connection, or was cut off by the last one.
    fn go_on(&self) {
        let mut ids = std::mem::take(&mut *lock(&self.held));
        ids.extend(
            lock(&self.latest)
                .values()
                .filter(|p| p.state == ModelState::Failed && p.trouble == Some(Trouble::Offline))
                .map(|p| p.id.clone()),
        );
        for id in ids {
            if let Err(fault) = self.begin(&id, Work::Fetch) {
                tracing::warn!("{fault}");
            }
        }
    }

    fn wait_for_better(&self, id: &str, entry: &Entry<'_>) {
        lock(&self.held).insert(id.to_owned());
        self.publish(DownloadProgress {
            id: id.to_owned(),
            state: ModelState::Paused,
            done_bytes: self.bytes_here(id),
            total_bytes: self.bytes(entry),
            bytes_per_second: 0,
            trouble: Some(Trouble::Costly),
        });
    }

    fn bytes_here(&self, id: &str) -> u64 {
        let stored = self.stored();
        stored.iter().find(|s| s.0 == id).map_or(0, |s| s.2)
    }

    pub fn profile(&self) -> Option<&Profile> {
        self.catalogue.profile(self.hardware.tier())
    }

    /// Picks up where the last launch stopped: the model in use, and downloads that were cut off. Nobody is asked again
    /// about something that they wanted.
    pub fn open(&self) {
        let mut ready = None;
        let here = self.stored();
        // Somebody has cleared out the disk. He has to settle in again, and the pages can only say so if nothing else
        // claims to be in use.
        if let Some(id) = self.notes.get().active
            && !here.iter().any(|(known, ..)| *known == id)
            && self.choice(&id).is_none()
            && let Err(fault) = self.notes.change(|n| n.active = None)
        {
            tracing::warn!("{fault}");
        }
        for stored in here {
            let is_agent = matches!(self.entry(&stored.0), Some(Entry::Agent(_)));
            match stored.1 {
                StoredState::Ready if is_agent => ready = ready.or(Some(stored.0)),
                StoredState::Ready => {}
                StoredState::Partial if is_agent => {
                    if let Err(fault) = self.begin(&stored.0, Work::Fetch) {
                        tracing::warn!("{fault}");
                    }
                }
                // Whole, but the app ended before the check, or the file has changed since. Nothing is downloaded for this.
                StoredState::Unchecked => {
                    if let Err(fault) = self.begin(&stored.0, Work::Check) {
                        tracing::warn!("{fault}");
                    }
                }
                StoredState::Partial => self.publish(DownloadProgress {
                    id: stored.0.clone(),
                    state: ModelState::Paused,
                    done_bytes: stored.2,
                    total_bytes: self.entry(&stored.0).map_or(0, |e| self.bytes(&e)),
                    bytes_per_second: 0,
                    trouble: None,
                }),
            }
        }
        if self.notes.get().active.is_none()
            && let Some(id) = ready
            && let Err(fault) = self.notes.change(|n| n.active = Some(id))
        {
            tracing::warn!("{fault}");
        }
        let active = self.notes.get().active.and_then(|id| self.choice(&id));
        self.brain.choose(active, false);
        self.fetch_better_ears();
    }

    /// Whether these files are of any use on this Mac.
    fn helps(&self, voice: &VoiceModel) -> bool {
        // Beside a language model there is no room for it on the smallest Macs.
        self.hardware.memory_bytes >= 24 * GIB
            && (!is_ears(&voice.id) || (self.hearing.is_on() && (self.hears_only_english)()))
    }

    /// The person has chosen to type only, and what makes Tip hear better rests where it is. Or they speak again, and it
    /// goes on.
    pub fn follow_hearing(&self) {
        if self.hearing.is_on() {
            return self.fetch_better_ears();
        }
        let running = lock(&self.running);
        for (_, run) in running.iter().filter(|(id, _)| is_ears(id)) {
            run.controller.pause();
        }
    }

    /// Once Tip has settled in, what makes him hear better comes as well. Nobody is asked or told, and it stays away where
    /// it does not help.
    fn fetch_better_ears(&self) {
        let Some(me) = self.me.upgrade() else { return };
        self.runtime.spawn_blocking(move || {
            let active = me.notes.get().active;
            let has_settled_in = active.is_some_and(|id| me.choice(&id).is_some());
            let ears = me.catalogue.voice.iter().find(|v| is_ears(&v.id));
            let Some(ears) = ears.filter(|v| has_settled_in && me.helps(v)) else {
                return;
            };
            let is_here = |(id, state, _): &(String, StoredState, u64)| {
                *id == ears.id && *state == StoredState::Ready
            };
            if !me.stored().iter().any(is_here)
                && let Err(fault) = me.begin(&ears.id, Work::Fetch)
            {
                tracing::info!("the better ears stay away: {fault}");
            }
        });
    }

    /// Id, state and bytes on disk of everything from the catalogue that is here at least in part.
    fn stored(&self) -> Vec<(String, StoredState, u64)> {
        let engines = select::order(&self.hardware, &[EngineKind::Splash, EngineKind::Llama]);
        let agents = self.downloader.stored(&self.catalogue, &engines);
        let voices = self
            .catalogue
            .voice
            .iter()
            .filter_map(|v| self.downloader.stored_voice(v));
        agents
            .into_iter()
            .chain(voices)
            .map(|s| (s.id, s.state, s.bytes))
            .collect()
    }

    fn engines(&self, model: &engine::Model) -> Vec<EngineKind> {
        select::order(&self.hardware, &model.engines)
    }

    fn entry(&self, id: &str) -> Option<Entry<'_>> {
        self.catalogue
            .get(id)
            .map(Entry::Agent)
            .or_else(|| self.catalogue.voice(id).map(Entry::Voice))
    }

    /// Everything it needs on this Mac.
    fn files<'a>(&self, entry: &Entry<'a>) -> Vec<&'a ModelFile> {
        match entry {
            Entry::Agent(m) => m.files_for(&self.engines(m)),
            Entry::Voice(v) => v.files(),
        }
    }

    fn bytes(&self, entry: &Entry<'_>) -> u64 {
        self.files(entry).iter().map(|f| f.bytes).sum()
    }

    pub fn models(&self) -> Vec<Model> {
        let notes = self.notes.get();
        let stored: HashMap<_, _> = self
            .stored()
            .into_iter()
            .map(|(id, state, bytes)| (id, (state, bytes)))
            .collect();
        let free = free_space(&self.places.models).unwrap_or(self.hardware.free_disk_bytes);
        let missing = |id: &str, bytes: u64| match stored.get(id) {
            Some((StoredState::Ready | StoredState::Unchecked, _)) => 0,
            here => lacking(bytes, here.map_or(0, |(_, bytes)| *bytes), free),
        };
        let latest = lock(&self.latest).clone();
        let state = |id: &str| {
            latest.get(id).map_or(
                match stored.get(id) {
                    Some((StoredState::Ready, _)) => ModelState::Ready,
                    Some(_) => ModelState::Paused,
                    None => ModelState::Available,
                },
                |p| p.state,
            )
        };
        let gb = |bytes: u64| (bytes as f64 / 1e8).round() as f32 / 10.0;
        let best = recommend(&self.hardware, &self.catalogue)
            .model
            .map(|m| m.id.as_str());
        let agents = self.catalogue.models.iter().map(|m| Model {
            id: m.id.clone(),
            kind: ModelKind::Agent,
            name: m.name.clone(),
            source: source(m.files.first().map_or("", |f| &f.repo)),
            license: m.licence.clone(),
            download_bytes: self.bytes(&Entry::Agent(m)),
            missing_bytes: missing(&m.id, self.bytes(&Entry::Agent(m))),
            memory_gb: gb(m.resident_bytes),
            recommended: best == Some(&m.id),
            fits: self.hardware.fits(m) && !self.engines(m).is_empty(),
            note: m.note.clone(),
            state: state(&m.id),
            active: notes.active.as_deref() == Some(&m.id),
        });
        let locals = notes.local.iter().map(|m| Model {
            id: m.paths.id.clone(),
            kind: ModelKind::Agent,
            name: m.name.clone(),
            source: "On this Mac".into(),
            license: "Not known".into(),
            download_bytes: m.bytes,
            missing_bytes: 0,
            memory_gb: gb(m.paths.resident_bytes),
            recommended: false,
            fits: true,
            note: if m.paths.projector.is_some() {
                "Added by you, and not tested with Tip."
            } else {
                "Added by you, and not tested with Tip. Without its “mmproj” file beside it, it cannot look at pictures."
            }
            .into(),
            state: ModelState::Ready,
            active: notes.active.as_deref() == Some(&m.paths.id),
        });
        let voices = self
            .catalogue
            .voice
            .iter()
            .filter(|v| cfg!(feature = "parakeet") && !v.bundled)
            .map(|v| Model {
                id: v.id.clone(),
                kind: ModelKind::Voice,
                name: v.name.clone(),
                source: source(&v.file.repo),
                license: v.licence.clone(),
                download_bytes: v.bytes(),
                missing_bytes: missing(&v.id, v.bytes()),
                memory_gb: gb(v.resident_bytes),
                recommended: false,
                fits: self.helps(v),
                note: v.note.clone(),
                state: state(&v.id),
                active: state(&v.id) == ModelState::Ready,
            });
        agents.chain(locals).chain(voices).collect()
    }

    pub fn hardware(&self) -> Shown {
        let hw = &self.hardware;
        let supported = recommend(hw, &self.catalogue).model.is_some();
        let free = free_space(&self.places.models).unwrap_or(hw.free_disk_bytes);
        Shown {
            chip: hw.chip.clone(),
            memory_gb: (hw.memory_bytes / GIB) as u32,
            free_disk_gb: (free / 1_000_000_000) as u32,
            macos: format!("{}.{}", hw.macos.0, hw.macos.1),
            supported,
        }
    }

    // Downloads.

    /// Starts, goes on, or only checks what is already here. `anyway`: also through a connection that costs the person
    /// something.
    pub fn download(&self, id: &str, anyway: bool) -> Result<(), Fault> {
        if anyway {
            self.agreed.store(true, Ordering::SeqCst);
            self.go_on();
        }
        self.begin(id, Work::Fetch)
    }

    fn begin(&self, id: &str, what: Work) -> Result<(), Fault> {
        let entry = self.entry(id).ok_or_else(|| Fault::new(GONE))?;
        if let Entry::Agent(model) = &entry
            && self.engines(model).is_empty()
        {
            return Err(Fault::new("This Mac cannot run that model."));
        }
        if what == Work::Fetch && is_ears(id) && !self.hearing.is_on() {
            return Ok(());
        }
        if what == Work::Fetch && self.is_too_dear() {
            self.wait_for_better(id, &entry);
            return Ok(());
        }
        let mut running = lock(&self.running);
        if let Some(run) = running.get(id).filter(|r| !r.task.is_finished()) {
            run.controller.resume();
            return Ok(());
        }
        self.publish(DownloadProgress {
            id: id.into(),
            state: ModelState::Queued,
            done_bytes: 0,
            total_bytes: self.bytes(&entry),
            bytes_per_second: 0,
            trouble: None,
        });
        let me = self
            .me
            .upgrade()
            .ok_or_else(|| Fault::new("Tippamitt is closing."))?;
        let (controller, control) = control();
        let id = id.to_owned();
        let task = self.runtime.spawn(me.fetch(id.clone(), what, control));
        let run = Running {
            controller,
            what,
            task,
        };
        running.insert(id, run);
        Ok(())
    }

    async fn fetch(
        self: Arc<Self>,
        id: String,
        what: Work,
        mut control: engine::download::Control,
    ) {
        let Some(entry) = self.entry(&id) else { return };
        let whole = self
            .stored()
            .iter()
            .any(|(i, state, _)| *i == id && *state == StoredState::Unchecked);
        let (progress, updates) = watch::channel(Progress::default());
        let work = async {
            if what == Work::Check {
                let files = self.files(&entry);
                return self.downloader.check(&files, &mut control, &progress).await;
            }
            match &entry {
                Entry::Agent(model) => self
                    .downloader
                    .fetch(model, &self.engines(model), &mut control, &progress)
                    .await
                    .map(drop),
                Entry::Voice(voice) => self
                    .downloader
                    .fetch_voice(voice, &mut control, &progress)
                    .await
                    .map(drop),
            }
        };
        let result = tokio::select! {
            result = work => result,
            () = self.report(&id, whole, updates) => return,
        };
        self.finished(&id, &entry, result);
    }

    /// Tells the pages how it goes, with the rate of the last few seconds.
    async fn report(&self, id: &str, whole: bool, updates: watch::Receiver<Progress>) {
        let mut ticks = interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut rate = Rate::default();
        loop {
            ticks.tick().await;
            let now = updates.borrow().clone();
            if now.total_bytes == 0 {
                continue;
            }
            let state = match now.stage {
                // Reading what is there already, before anything is fetched.
                Stage::Checking if whole => ModelState::Checking,
                Stage::Checking => ModelState::Queued,
                Stage::Downloading | Stage::Retrying => ModelState::Downloading,
                Stage::Paused => ModelState::Paused,
                Stage::Done => ModelState::Checking,
            };
            let moving = now.stage == Stage::Downloading;
            self.publish(DownloadProgress {
                id: id.into(),
                state,
                done_bytes: now.done_bytes,
                total_bytes: now.total_bytes,
                bytes_per_second: rate.at(now.done_bytes, Instant::now(), moving),
                trouble: (state == ModelState::Paused && lock(&self.held).contains(id))
                    .then_some(Trouble::Costly),
            });
        }
    }

    fn finished(&self, id: &str, entry: &Entry<'_>, result: Result<(), DownloadError>) {
        let total_bytes = self.bytes(entry);
        let tell = |state, done_bytes, trouble| {
            self.publish(DownloadProgress {
                id: id.into(),
                state,
                done_bytes,
                total_bytes,
                bytes_per_second: 0,
                trouble,
            });
        };
        match result {
            Ok(()) => {
                lock(&self.stops).remove(id);
                tell(ModelState::Ready, total_bytes, None);
                match entry {
                    Entry::Voice(_) => (self.voice_changed)(),
                    // The first model goes to work at once. Its first start is the longest one, so not later.
                    Entry::Agent(_) if self.notes.get().active.is_none() => {
                        if let Err(fault) = self.activate(id) {
                            tracing::warn!("{fault}");
                        }
                    }
                    // It was chosen before, and could not be used until now.
                    Entry::Agent(_)
                        if self.notes.get().active.as_deref() == Some(id)
                            && self.brain.status().state == EngineState::NoModel =>
                    {
                        self.brain.choose(self.choice(id), false);
                    }
                    Entry::Agent(_) => {}
                }
                if matches!(entry, Entry::Agent(_)) {
                    self.fetch_better_ears();
                }
            }
            Err(DownloadError::Cancelled) => {
                lock(&self.stops).remove(id);
                self.forget_files(entry);
                tell(ModelState::Available, 0, None);
            }
            Err(e) => {
                tracing::warn!("the download of {id} stopped: {e}");
                let done = self.bytes_here(id).min(total_bytes);
                tell(ModelState::Failed, done, Some(trouble(&e)));
                self.carry_on_later(id, &e);
            }
        }
    }

    /// Goes on by itself once that makes sense, unless the person is quicker. Room on the disk is looked for often, because
    /// they may be making some right now.
    fn carry_on_later(&self, id: &str, error: &DownloadError) {
        let stops = {
            let mut stops = lock(&self.stops);
            let stops = stops.entry(id.to_owned()).or_default();
            *stops += 1;
            *stops
        };
        let room = match error {
            DownloadError::DiskFull { need, .. } => Some(*need),
            _ => None,
        };
        let Some(wait) = next_try(error, stops) else {
            return;
        };
        let (me, id) = (self.me.clone(), id.to_owned());
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(wait).await;
                let Some(library) = me.upgrade() else { return };
                let is_open = |p: &DownloadProgress| p.state == ModelState::Failed;
                if !lock(&library.latest).get(&id).is_some_and(is_open) {
                    return;
                }
                let free = || free_space(&library.places.models).unwrap_or(u64::MAX);
                if room.is_some_and(|need| free() < need) {
                    continue;
                }
                if let Err(fault) = library.begin(&id, Work::Fetch) {
                    tracing::warn!("{fault}");
                }
                return;
            }
        });
    }

    fn forget_files(&self, entry: &Entry<'_>) {
        let result = match entry {
            Entry::Agent(model) => self.downloader.delete(model, &self.catalogue),
            Entry::Voice(voice) => self.downloader.delete_voice(voice),
        };
        if let Err(e) = result {
            tracing::warn!("some files stay behind: {e}");
        }
    }

    pub fn pause(&self, id: &str) -> Result<(), Fault> {
        if let Some(run) = lock(&self.running).get(id) {
            run.controller.pause();
        }
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<(), Fault> {
        let entry = self.entry(id).ok_or_else(|| Fault::new(GONE))?;
        lock(&self.held).remove(id);
        if let Some(run) = lock(&self.running)
            .get(id)
            .filter(|r| !r.task.is_finished())
        {
            run.controller.cancel();
            return Ok(());
        }
        // Cut off in an earlier launch, or failed.
        self.forget_files(&entry);
        self.publish(DownloadProgress {
            id: id.into(),
            state: ModelState::Available,
            done_bytes: 0,
            total_bytes: self.bytes(&entry),
            bytes_per_second: 0,
            trouble: None,
        });
        Ok(())
    }

    fn publish(&self, progress: DownloadProgress) {
        {
            let mut latest = lock(&self.latest);
            // These two are what the files on disk say anyway.
            if matches!(progress.state, ModelState::Available | ModelState::Ready) {
                latest.remove(&progress.id);
            } else {
                latest.insert(progress.id.clone(), progress.clone());
            }
        }
        self.hub.download(progress);
    }

    // The model in use.

    /// `None` if it is not complete.
    fn choice(&self, id: &str) -> Option<Choice> {
        let (name, paths) = match self.catalogue.get(id) {
            Some(model) => (
                model.name.clone(),
                self.downloader.installed(model, &self.engines(model))?,
            ),
            None => {
                let notes = self.notes.get();
                let mut own = notes.local.iter();
                let local = own.find(|m| m.paths.id == id && m.paths.weights.exists())?;
                (local.name.clone(), local.paths.clone())
            }
        };
        Some(Choice {
            name,
            order: Order {
                model: paths,
                hardware: self.hardware.clone(),
                profile: self.profile()?.clone(),
                mode: Mode::Steady,
                folders: Folders {
                    run: self.places.run.clone(),
                    data: self.places.engine_data.clone(),
                    log: self.places.log.clone(),
                },
            },
        })
    }

    pub fn activate(&self, id: &str) -> Result<(), Fault> {
        let choice = self
            .choice(id)
            .ok_or_else(|| Fault::new("Download this model first."))?;
        self.notes.change(|n| n.active = Some(id.to_owned()))?;
        self.brain.choose(Some(choice), true);
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<(), Fault> {
        let was_active = self.notes.get().active.as_deref() == Some(id);
        self.notes.change(|n| {
            n.local.retain(|m| m.paths.id != id);
            if was_active {
                n.active = None;
            }
        })?;
        if was_active {
            // The files are only free once the engine has closed them.
            self.runtime.block_on(self.brain.let_go());
        }
        let result = match self.entry(id) {
            Some(Entry::Agent(model)) => self.downloader.delete(model, &self.catalogue),
            Some(Entry::Voice(voice)) => self.downloader.delete_voice(voice),
            // The person's own file stays where it is.
            None => Ok(0),
        };
        result.map_err(|e| match e {
            DownloadError::Busy(_) => {
                Fault::new("It is still being downloaded. Cancel the download first.")
            }
            e => Fault::new(format!("Some files could not be deleted: {e}.")),
        })?;
        if matches!(self.entry(id), Some(Entry::Voice(_))) {
            (self.voice_changed)();
        }
        Ok(())
    }

    /// A model that is already on this Mac. One that the catalogue knows is taken over without a download. Any other
    /// is used where it is.
    pub fn add(&self, path: &Path) -> Result<Model, Fault> {
        let found = Found::at(path)?;
        let id = match self.catalogue.recognise(&found.weights) {
            Some(model) => {
                let engines = self.engines(model);
                self.downloader
                    .adopt(model, &engines, &found.folder)
                    .map_err(|e| Fault::new(explain(&e)))?;
                self.download(&model.id, false)?;
                model.id.clone()
            }
            None => self.add_own(&found)?,
        };
        self.models()
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| Fault::new(GONE))
    }

    fn add_own(&self, found: &Found) -> Result<String, Fault> {
        let paths = ModelPaths::local(
            &found.weights,
            found.projector.as_deref(),
            found.draft.as_deref(),
            1000,
        )
        .map_err(|e| Fault::new(format!("{e}. It has to be a GGUF file.")))?;
        let id = paths.id.clone();
        let local = LocalModel {
            name: found
                .weights
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            bytes: paths.resident_bytes,
            paths,
        };
        self.notes.change(|n| {
            n.local.retain(|m| m.paths.id != local.paths.id);
            n.local.push(local);
        })?;
        Ok(id)
    }

    /// Ends every download. What has arrived stays.
    pub fn close(&self) {
        lock(&self.held).clear();
        for (_, run) in lock(&self.running).drain() {
            run.task.abort();
        }
    }

    /// Where a voice file is, if it was downloaded.
    #[cfg(feature = "parakeet")]
    pub fn voice_file(&self, id: &str) -> Option<PathBuf> {
        self.downloader.installed_voice(self.catalogue.voice(id)?)
    }
}

/// What lies around the file or in the folder that the person picked.
struct Found {
    weights: PathBuf,
    projector: Option<PathBuf>,
    draft: Option<PathBuf>,
    folder: PathBuf,
}

impl Found {
    fn at(path: &Path) -> Result<Self, Fault> {
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let entries: Vec<PathBuf> = folder
            .read_dir()
            .map_err(|e| Fault::new(format!("That folder cannot be read: {e}.")))?
            .flatten()
            .map(|e| e.path())
            .collect();
        let is_gguf = |p: &&PathBuf| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
        };
        let sees = |p: &Path| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase().contains("mmproj"))
        };
        let size = |p: &&PathBuf| p.metadata().map_or(0, |m| m.len());
        let weights = if path.is_file() {
            path.to_path_buf()
        } else {
            let all = entries.iter().filter(is_gguf).filter(|p| !sees(p));
            all.max_by_key(size).cloned().ok_or_else(|| {
                Fault::new("There is no GGUF file in that folder. Choose the model file itself.")
            })?
        };
        if sees(&weights) {
            return Err(Fault::new(
                "That file only helps a model to see. Choose the model file beside it.",
            ));
        }
        let projector = entries.iter().filter(is_gguf).find(|p| sees(p)).cloned();
        let draft = entries
            .iter()
            .find(|p| p.join("config.json").is_file() && p.join("model.safetensors").is_file())
            .cloned();
        Ok(Self {
            weights,
            projector,
            draft,
            folder: folder.to_path_buf(),
        })
    }
}

fn source(repo: &str) -> String {
    format!("huggingface.co/{repo}")
}

/// Bytes a second over the last few seconds.
#[derive(Default)]
struct Rate(std::collections::VecDeque<(Instant, u64)>);

impl Rate {
    const WINDOW: Duration = Duration::from_secs(4);

    fn at(&mut self, done: u64, now: Instant, moving: bool) -> u64 {
        // After a break the old pace says nothing.
        if !moving || self.0.back().is_some_and(|(_, before)| done < *before) {
            self.0.clear();
        }
        if !moving {
            return 0;
        }
        self.0.push_back((now, done));
        while self.0.len() > 2 && now.duration_since(self.0[0].0) > Self::WINDOW {
            self.0.pop_front();
        }
        let (since, first) = self.0[0];
        let seconds = now.duration_since(since).as_secs_f64();
        if seconds < 0.5 {
            return 0;
        }
        ((done - first) as f64 / seconds) as u64
    }
}

/// How long to wait before a download that has stopped so many times in a row goes on. `None` if that would be no use.
fn next_try(error: &DownloadError, stops: usize) -> Option<Duration> {
    const WAITS: [Duration; 3] = [
        Duration::from_secs(60),
        Duration::from_secs(5 * 60),
        Duration::from_secs(30 * 60),
    ];
    const LOOK: Duration = Duration::from_secs(10);
    match error {
        DownloadError::Cancelled
        | DownloadError::Url(_)
        | DownloadError::Tls(_)
        | DownloadError::NoWeights => None,
        DownloadError::DiskFull { .. } => Some(LOOK),
        // It was deleted, and a fresh copy is mostly right.
        DownloadError::WrongHash { .. } | DownloadError::WrongSize { .. } if stops == 1 => {
            Some(Duration::ZERO)
        }
        _ => Some(WAITS[stops.clamp(1, WAITS.len()) - 1]),
    }
}

/// What the pages have words for. The details are in the log.
fn trouble(error: &DownloadError) -> Trouble {
    match error {
        DownloadError::DiskFull { .. } => Trouble::Full,
        DownloadError::Network(_) => Trouble::Offline,
        DownloadError::WrongHash { .. } | DownloadError::WrongSize { .. } => Trouble::Broken,
        DownloadError::Url(_) | DownloadError::Tls(_) | DownloadError::NoWeights => {
            Trouble::Damaged
        }
        DownloadError::Refused { .. }
        | DownloadError::Busy(_)
        | DownloadError::Disk { .. }
        | DownloadError::Cancelled => Trouble::Refused,
    }
}

/// How many bytes of room are missing for a download, on top of what macOS needs for itself.
fn lacking(total: u64, here: u64, free: u64) -> u64 {
    match total.saturating_sub(here) {
        0 => 0,
        left => (left + DISK_RESERVE).saturating_sub(free),
    }
}

/// For somebody who points at a file of their own.
fn explain(error: &DownloadError) -> String {
    let gb = |bytes: &u64| bytes.div_ceil(1_000_000_000);
    match error {
        DownloadError::DiskFull { need, have } => format!(
            "Your disk is full. Make {} GB of room and I’ll carry on.",
            gb(&need.saturating_sub(*have)).max(1)
        ),
        DownloadError::WrongHash { .. } | DownloadError::WrongSize { .. } => {
            "Something arrived damaged, so I’m fetching it again.".into()
        }
        DownloadError::Network(_) => {
            "The connection was lost. I’ll carry on when you are online again.".into()
        }
        DownloadError::Refused { .. } => "That did not work just now. I’ll try again later.".into(),
        DownloadError::Busy(_) => "Another copy of Tippamitt is downloading it already.".into(),
        DownloadError::Disk { source, .. } => {
            format!("Your disk could not be written to: {source}. I’ll try again later.")
        }
        DownloadError::Url(_) | DownloadError::Tls(_) | DownloadError::NoWeights => {
            "Something is wrong with this copy of Tippamitt. Install it again.".into()
        }
        DownloadError::Cancelled => "You stopped it.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_rate_is_of_the_last_seconds_and_starts_over_after_a_break() {
        let (mut rate, start) = (Rate::default(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(rate.at(0, at(0), true), 0, "nothing to go by yet");
        assert_eq!(rate.at(100_000, at(1_000), true), 100_000);
        for s in 2..12u64 {
            rate.at(100_000 + (s - 1) * 300_000, at(s * 1_000), true);
        }
        assert_eq!(rate.at(100_000 + 11 * 300_000, at(12_000), true), 300_000);
        assert_eq!(rate.at(5_000_000, at(13_000), false), 0);
        assert_eq!(rate.at(5_000_000, at(60_000), true), 0);
    }

    #[test]
    fn what_has_stopped_goes_on_by_itself_if_that_can_help() {
        let full = DownloadError::DiskFull { need: 20, have: 8 };
        let refused = DownloadError::Refused {
            file: String::new(),
            status: 503,
        };
        assert!(next_try(&full, 50) <= Some(Duration::from_secs(10)));
        let waits: Vec<_> = (1..6).filter_map(|n| next_try(&refused, n)).collect();
        assert!(waits.is_sorted() && waits.len() == 5);
        assert!(waits[0] <= Duration::from_secs(60) && waits[4] <= Duration::from_secs(3_600));
        assert_eq!(next_try(&DownloadError::Cancelled, 1), None);
        assert_eq!(next_try(&DownloadError::NoWeights, 1), None);
    }

    #[test]
    fn room_is_only_missing_for_what_is_still_to_come() {
        const GB: u64 = 1_000_000_000;
        assert_eq!(lacking(20 * GB, 0, 9 * GB), 11 * GB + DISK_RESERVE);
        assert_eq!(lacking(20 * GB, 12 * GB, 9 * GB), DISK_RESERVE - GB);
        assert_eq!(lacking(20 * GB, 0, 400 * GB), 0);
        assert_eq!(lacking(20 * GB, 20 * GB, 0), 0, "it is all here");
    }

    #[test]
    fn a_picked_folder_or_file_leads_to_everything_that_belongs_to_the_model() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::write(at("big.gguf"), [0; 50]).unwrap();
        fs::write(at("small.gguf"), [0; 5]).unwrap();
        fs::write(at("mmproj-big.gguf"), [0; 90]).unwrap();
        fs::create_dir(at("draft")).unwrap();
        fs::write(at("draft/config.json"), "{}").unwrap();
        fs::write(at("draft/model.safetensors"), "").unwrap();
        let folder = Found::at(dir.path()).unwrap();
        assert_eq!(folder.weights, at("big.gguf"));
        assert_eq!(folder.projector, Some(at("mmproj-big.gguf")));
        assert_eq!(folder.draft, Some(at("draft")));
        assert_eq!(
            Found::at(&at("small.gguf")).unwrap().weights,
            at("small.gguf")
        );
        assert!(Found::at(&at("mmproj-big.gguf")).is_err());
        assert!(Found::at(&at("draft")).is_err());
    }
}
