//! Resumable, verified model downloads.
//!
//! A file is written to `<name>.part` and only takes its real name after its SHA-256 matches the catalogue.
//! Interrupting, pausing or dropping a download keeps the part, and the next run continues it.

use crate::{
    EngineKind,
    catalogue::{Catalogue, Model, ModelFile, ModelPaths, Role, VoiceModel},
    exchange::Exchange,
    hardware::{DISK_RESERVE, GIB, available_space, free_space},
    net::{Https, Transport, UrlError, check_redirect, check_url},
};
use aws_lc_rs::digest;
use bytes::Bytes;
use http_body_util::BodyExt;
use hyper::{
    Response, StatusCode,
    body::Incoming,
    header::{CONTENT_LENGTH, CONTENT_RANGE, LOCATION},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashSet, VecDeque},
    ffi::CString,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read},
    os::unix::{ffi::OsStrExt, fs::FileExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    time::{Duration, Instant, UNIX_EPOCH},
};
use tokio::{sync::watch, task::spawn_blocking, time};

const MAX_REDIRECTS: usize = 5;
const WRITE_CHUNK: usize = 1 << 20;
/// How far below a folder [`Downloader::adopt`] looks, and at how many entries, so that a whole home folder is no trap.
const ADOPT_DEPTH: usize = 5;
const ADOPT_ENTRIES: usize = 20_000;
/// A download that was just dropped lets go of its file within this time.
const LOCK_PATIENCE: Duration = Duration::from_millis(250);

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("there is not enough disk space: {need} bytes are needed and {have} are free")]
    DiskFull { need: u64, have: u64 },
    #[error("{file} does not match its published checksum and was deleted")]
    WrongHash { file: String },
    #[error("{file} has a different size than published")]
    WrongSize { file: String },
    #[error(transparent)]
    Url(#[from] UrlError),
    #[error("the server refused {file} (HTTP {status})")]
    Refused { file: String, status: u16 },
    #[error("the connection kept failing: {0}")]
    Network(String),
    #[error("another copy of the app is already downloading {0}")]
    Busy(String),
    #[error("the download was cancelled")]
    Cancelled,
    #[error("secure connections are not available: {0}")]
    Tls(#[from] rustls::Error),
    #[error("the model entry has no weights file")]
    NoWeights,
    #[error("cannot write {path}: {source}", path = path.display())]
    Disk { path: PathBuf, source: io::Error },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Reading what is already on disk.
    #[default]
    Checking,
    Downloading,
    Paused,
    /// Waiting to reconnect.
    Retrying,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub stage: Stage,
    pub file: String,
    /// Across all files of the model.
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Command {
    #[default]
    Run,
    Pause,
    Cancel,
}

/// The person's side of a running download.
#[derive(Debug)]
pub struct Controller(watch::Sender<Command>);

impl Controller {
    /// Close the connection and keep what has arrived.
    pub fn pause(&self) {
        self.set(Command::Pause);
    }
    pub fn resume(&self) {
        self.set(Command::Run);
    }
    /// Stop for good and delete the unfinished file. Finished files stay.
    pub fn cancel(&self) {
        self.set(Command::Cancel);
    }
    fn set(&self, command: Command) {
        self.0.send_if_modified(|c| {
            let change = *c != Command::Cancel && *c != command;
            if change {
                *c = command;
            }
            change
        });
    }
}

/// The download's side. Losing the [`Controller`] leaves the download running.
#[derive(Clone, Debug)]
pub struct Control(watch::Receiver<Command>);

pub fn control() -> (Controller, Control) {
    let (tx, rx) = watch::channel(Command::Run);
    (Controller(tx), Control(rx))
}

impl Control {
    fn now(&self) -> Command {
        *self.0.borrow()
    }

    /// Resolves once the command is no longer `Run`.
    async fn interrupted(&mut self) {
        if self.0.wait_for(|c| *c != Command::Run).await.is_err() {
            std::future::pending().await
        }
    }

    /// Resolves once the command is no longer `Pause`.
    async fn unpaused(&mut self) {
        // An error means the controller is gone, so nobody could ever resume. Carry on instead.
        let _ = self.0.wait_for(|c| *c != Command::Pause).await;
    }
}

/// Ends the reading of a large file early: when the person cancels, or when nobody waits for the result any more.
/// Reading 30 GB takes long enough for both, and the file stays locked meanwhile.
struct Halt {
    control: Control,
    abandoned: Arc<AtomicBool>,
}

impl Halt {
    fn is_due(&self) -> bool {
        self.abandoned.load(SeqCst) || self.control.now() == Command::Cancel
    }
}

/// Reports, by being dropped, that nobody waits any more.
struct Waiting(Arc<AtomicBool>);

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.store(true, SeqCst);
    }
}

/// How much of a model is on this Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredState {
    /// [`Downloader::fetch`] continues it.
    Partial,
    /// Every file is there, but not yet checked. [`Downloader::check`] does that without downloading anything.
    Unchecked,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Stored {
    pub id: String,
    pub state: StoredState,
    /// Space taken now, including files that other models share.
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Consecutive failures without a single new byte before giving up.
    pub max_failures: u32,
    pub first_backoff: Duration,
    pub max_backoff: Duration,
    /// Longest silence before the connection counts as lost.
    pub stall: Duration,
    /// Free space that must remain after the download.
    pub reserve: u64,
    /// Stop mid-download when free space falls below this.
    pub floor: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_failures: 8,
            first_backoff: Duration::from_millis(500),
            max_backoff: Duration::from_secs(30),
            stall: Duration::from_secs(30),
            reserve: DISK_RESERVE,
            floor: 2 * GIB,
        }
    }
}

type Space = Box<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

pub struct Downloader {
    root: PathBuf,
    transport: Box<dyn Transport>,
    available: Space,
    free: Space,
    options: Options,
}

/// How one connection ended, when the file is not complete yet.
enum Broken {
    Interrupted,
    Retry(String),
    Fatal(DownloadError),
}

impl From<DownloadError> for Broken {
    fn from(e: DownloadError) -> Self {
        Broken::Fatal(e)
    }
}

impl Downloader {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, DownloadError> {
        Ok(Self::with(
            root,
            Box::new(Https::new()?),
            Box::new(available_space),
            Box::new(free_space),
            Options::default(),
        ))
    }

    /// Choose the transport, and how to ask for the room on the disk: with what macOS can clear away, before a download
    /// begins, and without it while one runs. Address checks still apply to every request.
    pub fn with(
        root: impl Into<PathBuf>,
        transport: Box<dyn Transport>,
        available: Space,
        free: Space,
        options: Options,
    ) -> Self {
        Self {
            root: root.into(),
            transport,
            available,
            free,
            options,
        }
    }

    /// The model's files, if all were downloaded and verified and have not changed since.
    pub fn installed(&self, model: &Model, engines: &[EngineKind]) -> Option<ModelPaths> {
        let whole = model
            .files_for(engines)
            .iter()
            .all(|f| Receipt::matches(&f.local_path(&self.root), f));
        if whole {
            model.paths(&self.root, engines)
        } else {
            None
        }
    }

    /// Where a voice file is, if it was downloaded and verified and has not changed since. The others that it needs are
    /// beside it.
    pub fn installed_voice(&self, voice: &VoiceModel) -> Option<PathBuf> {
        let mut files = voice.files().into_iter();
        let whole = files.all(|f| Receipt::matches(&f.local_path(&self.root), f));
        whole.then(|| voice.file.local_path(&self.root))
    }

    /// The catalogue's models of which at least a part is on this Mac, in catalogue order.
    pub fn stored(&self, catalogue: &Catalogue, engines: &[EngineKind]) -> Vec<Stored> {
        catalogue
            .models
            .iter()
            .filter(|m| self.has_weights(m))
            .map(|model| Stored {
                id: model.id.clone(),
                state: self.state_of(&model.files_for(engines)),
                bytes: model.files.iter().map(|f| self.on_disk(f)).sum(),
            })
            .collect()
    }

    /// `None` if nothing of it is here.
    pub fn stored_voice(&self, voice: &VoiceModel) -> Option<Stored> {
        let files = voice.files();
        let bytes = files.iter().map(|f| self.on_disk(f)).sum();
        (bytes > 0).then(|| Stored {
            id: voice.id.clone(),
            state: self.state_of(&files),
            bytes,
        })
    }

    fn state_of(&self, needed: &[&ModelFile]) -> StoredState {
        let every = |test: &dyn Fn(&Path, &ModelFile) -> bool| {
            needed.iter().all(|f| test(&f.local_path(&self.root), f))
        };
        if every(&Receipt::matches) {
            StoredState::Ready
        } else if every(&|path, f| size(path) == f.bytes) {
            StoredState::Unchecked
        } else {
            StoredState::Partial
        }
    }

    fn on_disk(&self, file: &ModelFile) -> u64 {
        let path = file.local_path(&self.root);
        size(&path) + size(&part_path(&path))
    }

    /// Take over files of this model that are already somewhere in `folder`, by name and size. The originals stay where
    /// they are, and on the same disk the copies take no space. Returns how many files were found.
    ///
    /// Nothing is trusted yet: [`fetch`](Self::fetch) checks each file, and downloads only what is missing.
    pub fn adopt(
        &self,
        model: &Model,
        engines: &[EngineKind],
        folder: &Path,
    ) -> Result<usize, DownloadError> {
        let here = files_below(folder);
        let mut found = 0;
        for file in model.files_for(engines) {
            let target = file.local_path(&self.root);
            if size(&target) == file.bytes {
                continue;
            }
            let name = Path::new(&file.path).file_name();
            let Some(source) = here
                .iter()
                .find(|p| p.file_name() == name && size(p) == file.bytes)
            else {
                continue;
            };
            self.take_over(source, &target, file.bytes)?;
            found += 1;
        }
        Ok(found)
    }

    fn take_over(&self, source: &Path, target: &Path, bytes: u64) -> Result<(), DownloadError> {
        let failed = |e| disk_error(target, e);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        let draft = with_suffix(target, ".adopting");
        for leftover in [&draft, target] {
            match fs::remove_file(leftover) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(e)),
                _ => {}
            }
        }
        if clone_file(source, &draft).is_err() {
            // Another disk, or one that cannot share blocks.
            self.require_room_for(bytes)?;
            if let Err(e) = fs::copy(source, &draft) {
                let _ = fs::remove_file(&draft);
                return Err(failed(e));
            }
        }
        fs::rename(&draft, target).map_err(failed)
    }

    /// Delete a model, finished or not, and return the space this freed. Files that another model on this Mac needs stay.
    /// Stop the engine first if it uses this model, because the space is only free once the files are closed.
    pub fn delete(&self, model: &Model, catalogue: &Catalogue) -> Result<u64, DownloadError> {
        let shared: HashSet<PathBuf> = catalogue
            .models
            .iter()
            .filter(|m| m.id != model.id && self.has_weights(m))
            .flat_map(|m| &m.files)
            .map(|f| f.local_path(&self.root))
            .collect();
        self.delete_files(
            model
                .files
                .iter()
                .map(|f| f.local_path(&self.root))
                .filter(|path| !shared.contains(path)),
        )
    }

    pub fn delete_voice(&self, voice: &VoiceModel) -> Result<u64, DownloadError> {
        self.delete_files(voice.files().into_iter().map(|f| f.local_path(&self.root)))
    }

    /// Whether files are here that an earlier version of the app has downloaded and this one does not know.
    pub fn has_outdated(&self, catalogue: &Catalogue) -> bool {
        !self.unneeded(catalogue, |_| true).is_empty()
    }

    /// Deletes what was downloaded once and is of no use any more: every model but the ones to `keep`, and what an earlier
    /// version of the app needed. Returns the space this freed.
    ///
    /// Only files with our own note beside them go, and unfinished downloads that nobody is working on. Files for speech
    /// stay, and so does everything in the places of the person's `own` models.
    pub fn sweep(&self, catalogue: &Catalogue, keep: &[&str], own: &[&Path]) -> u64 {
        let unneeded = self.unneeded(catalogue, |m| keep.contains(&m.id.as_str()));
        unneeded
            .into_iter()
            .filter(|path| !own.iter().any(|o| path.starts_with(o)))
            .map(|path| {
                self.delete_files([path]).unwrap_or_else(|e| {
                    tracing::warn!("an old file stays behind: {e}");
                    0
                })
            })
            .sum()
    }

    /// What was downloaded, finished or not, and is not in the catalogue as a part of speech or of a model that is needed.
    fn unneeded(&self, catalogue: &Catalogue, is_needed: impl Fn(&Model) -> bool) -> Vec<PathBuf> {
        let models = catalogue.models.iter().filter(|m| is_needed(m));
        let needed: HashSet<PathBuf> = models
            .flat_map(|m| &m.files)
            .chain(catalogue.voice.iter().flat_map(VoiceModel::files))
            .map(|f| f.local_path(&self.root))
            .collect();
        let downloaded: HashSet<PathBuf> = files_below(&self.root)
            .iter()
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| e == "verified" || e == "part")
            })
            .map(|p| p.with_extension(""))
            .collect();
        downloaded.difference(&needed).cloned().collect()
    }

    fn delete_files(&self, files: impl IntoIterator<Item = PathBuf>) -> Result<u64, DownloadError> {
        let own: Vec<PathBuf> = files.into_iter().collect();
        // Nothing is deleted while any of it is being downloaded. The locks are held until the end.
        let mut locks = Vec::new();
        for path in &own {
            match File::open(part_path(path)) {
                Ok(part) => match part.try_lock() {
                    Ok(()) => locks.push(part),
                    Err(TryLockError::WouldBlock) => {
                        return Err(DownloadError::Busy(path.display().to_string()));
                    }
                    Err(TryLockError::Error(e)) => return Err(disk_error(path, e)),
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(disk_error(path, e)),
            }
        }
        let mut freed = 0;
        for path in &own {
            // The note goes first, so that a half-deleted model never looks complete.
            for path in [receipt_path(path), path.clone(), part_path(path)] {
                let bytes = size(&path);
                match fs::remove_file(&path) {
                    Ok(()) => freed += bytes,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(disk_error(&path, e)),
                }
            }
            // Fails, as it should, for a folder that still holds something.
            for folder in path.ancestors().skip(1).take_while(|p| *p != self.root) {
                if fs::remove_dir(folder).is_err() {
                    break;
                }
            }
        }
        Ok(freed)
    }

    /// Projectors and drafts are shared, so only its weights tell that a model is here.
    fn has_weights(&self, model: &Model) -> bool {
        model.files.iter().any(|f| {
            let path = f.local_path(&self.root);
            f.role == Role::Weights && (path.exists() || part_path(&path).exists())
        })
    }

    /// Fetch what is missing for these engines. Dropping the future stops the download and keeps the part.
    pub async fn fetch(
        &self,
        model: &Model,
        engines: &[EngineKind],
        control: &mut Control,
        progress: &watch::Sender<Progress>,
    ) -> Result<ModelPaths, DownloadError> {
        let paths = model
            .paths(&self.root, engines)
            .ok_or(DownloadError::NoWeights)?;
        self.fetch_files(&model.files_for(engines), control, progress)
            .await?;
        Ok(paths)
    }

    /// The same for the files that speech uses.
    pub async fn fetch_voice(
        &self,
        voice: &VoiceModel,
        control: &mut Control,
        progress: &watch::Sender<Progress>,
    ) -> Result<PathBuf, DownloadError> {
        self.fetch_files(&voice.files(), control, progress).await?;
        Ok(voice.file.local_path(&self.root))
    }

    /// Checks files that are all here but have no note of it, and downloads nothing. A wrong one is deleted.
    pub async fn check(
        &self,
        files: &[&ModelFile],
        control: &mut Control,
        progress: &watch::Sender<Progress>,
    ) -> Result<(), DownloadError> {
        let mut state = Progress {
            total_bytes: files.iter().map(|f| f.bytes).sum(),
            ..Default::default()
        };
        for file in files {
            state.file.clone_from(&file.path);
            progress.send_replace(state.clone());
            let target = file.local_path(&self.root);
            if !Receipt::matches(&target, file) {
                let (path, expected) = (target.clone(), (*file).clone());
                let found = reading(&target, control, move |halt| {
                    adopt_existing(&path, &expected, halt)
                })
                .await?;
                if !matches!(found, Found::Verified) {
                    return Err(DownloadError::WrongHash {
                        file: file.path.clone(),
                    });
                }
            }
            state.done_bytes += file.bytes;
        }
        state.stage = Stage::Done;
        progress.send_replace(state);
        Ok(())
    }

    async fn fetch_files(
        &self,
        files: &[&ModelFile],
        control: &mut Control,
        progress: &watch::Sender<Progress>,
    ) -> Result<(), DownloadError> {
        let mut state = Progress {
            total_bytes: files.iter().map(|f| f.bytes).sum(),
            ..Default::default()
        };
        progress.send_replace(state.clone());

        let missing: Vec<_> = files
            .iter()
            .filter(|f| !Receipt::matches(&f.local_path(&self.root), f))
            .collect();
        let on_disk = |f: &ModelFile| {
            let path = f.local_path(&self.root);
            if size(&path) == f.bytes {
                // Whole, only without its note. If the check then fails, the space is looked at again.
                f.bytes
            } else {
                size(&part_path(&path)).min(f.bytes)
            }
        };
        let to_fetch: u64 = missing.iter().map(|f| f.bytes - on_disk(f)).sum();
        if to_fetch > 0 {
            self.require_room_for(to_fetch)?;
        }

        for file in files {
            let base = state.done_bytes;
            state.file.clone_from(&file.path);
            let mut report = |stage, done| {
                state.stage = stage;
                state.done_bytes = base + done;
                progress.send_replace(state.clone());
            };
            if !Receipt::matches(&file.local_path(&self.root), file) {
                self.fetch_file(file, control, &mut report).await?;
            }
            report(Stage::Downloading, file.bytes);
        }
        state.stage = Stage::Done;
        progress.send_replace(state);
        Ok(())
    }

    async fn fetch_file(
        &self,
        file: &ModelFile,
        control: &mut Control,
        report: &mut (dyn FnMut(Stage, u64) + Send),
    ) -> Result<(), DownloadError> {
        let target = file.local_path(&self.root);
        report(Stage::Checking, 0);
        let (path, expected) = (target.clone(), file.clone());
        match reading(&target, control, move |halt| {
            adopt_existing(&path, &expected, halt)
        })
        .await?
        {
            Found::Verified => return Ok(()),
            Found::Wrong => self.require_room_for(file.bytes)?,
            Found::Nothing => {}
        }
        let (path, bytes) = (part_path(&target), file.bytes);
        let mut part = reading(&target, control, move |halt| Part::open(path, bytes, halt))
            .await?
            .ok_or_else(|| DownloadError::Busy(file.path.clone()))?;

        let mut failures = 0;
        while part.written < file.bytes {
            match control.now() {
                Command::Run => {}
                Command::Pause => {
                    report(Stage::Paused, part.written);
                    control.unpaused().await;
                    continue;
                }
                Command::Cancel => {
                    part.discard();
                    return Err(DownloadError::Cancelled);
                }
            }
            let before = part.written;
            let result = self.receive(file, &mut part, control, report).await;
            // Whatever arrived before the connection broke still counts.
            part.flush().await?;
            match result {
                Ok(()) | Err(Broken::Interrupted) => {}
                Err(Broken::Fatal(e)) => return Err(e),
                Err(Broken::Retry(why)) => {
                    failures = if part.written > before {
                        1
                    } else {
                        failures + 1
                    };
                    tracing::warn!(file = file.path, failures, "download interrupted: {why}");
                    if failures >= self.options.max_failures {
                        return Err(DownloadError::Network(why));
                    }
                    report(Stage::Retrying, part.written);
                    let wait = self
                        .options
                        .first_backoff
                        .saturating_mul(1 << (failures - 1).min(16))
                        .min(self.options.max_backoff);
                    tokio::select! { () = time::sleep(wait) => {}, () = control.interrupted() => {} }
                }
            }
        }

        let (expected, place) = (file.clone(), target.clone());
        let matches = blocking(&target, move || part.finish(&place, &expected)).await?;
        if matches {
            Ok(())
        } else {
            Err(DownloadError::WrongHash {
                file: file.path.clone(),
            })
        }
    }

    /// One connection, from the current offset until the file ends or the connection does.
    async fn receive(
        &self,
        file: &ModelFile,
        part: &mut Part,
        control: &mut Control,
        report: &mut (dyn FnMut(Stage, u64) + Send),
    ) -> Result<(), Broken> {
        report(Stage::Downloading, part.written);
        let mut exchange = tokio::select! {
            r = time::timeout(self.options.stall, self.open(file, part.written)) => r.map_err(|_| Broken::Retry("no answer in time".into()))??,
            () = control.interrupted() => return Err(Broken::Interrupted),
        };
        let response = &exchange.response;
        match response.status() {
            StatusCode::PARTIAL_CONTENT if continues(response, part.written, file.bytes) => {}
            // The server ignored the range and starts over, so we do too.
            StatusCode::OK => {
                if header(response, CONTENT_LENGTH).is_some_and(|l| l != file.bytes.to_string()) {
                    return Err(DownloadError::WrongSize {
                        file: file.path.clone(),
                    }
                    .into());
                }
                part.restart().map_err(|e| disk_error(&part.path, e))?;
            }
            StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {
                part.restart().map_err(|e| disk_error(&part.path, e))?;
                return Err(Broken::Retry(
                    "the server answered with a different range".into(),
                ));
            }
            s if s.is_server_error()
                || matches!(
                    s,
                    StatusCode::TOO_MANY_REQUESTS | StatusCode::REQUEST_TIMEOUT
                ) =>
            {
                return Err(Broken::Retry(format!("HTTP {}", s.as_u16())));
            }
            s => {
                return Err(DownloadError::Refused {
                    file: file.path.clone(),
                    status: s.as_u16(),
                }
                .into());
            }
        }

        let body = exchange.response.body_mut();
        loop {
            let frame = tokio::select! {
                f = time::timeout(self.options.stall, body.frame()) => f.map_err(|_| Broken::Retry("the connection went silent".into()))?,
                () = control.interrupted() => return Err(Broken::Interrupted),
            };
            let bytes: Bytes = match frame {
                None if part.received() < file.bytes => {
                    return Err(Broken::Retry("the connection closed early".into()));
                }
                None => return Ok(()),
                Some(Err(e)) => return Err(Broken::Retry(e.to_string())),
                Some(Ok(frame)) => frame.into_data().unwrap_or_default(),
            };
            if part.received() + bytes.len() as u64 > file.bytes {
                part.discard();
                return Err(DownloadError::WrongSize {
                    file: file.path.clone(),
                }
                .into());
            }
            part.buffer.extend_from_slice(&bytes);
            if part.buffer.len() >= WRITE_CHUNK {
                self.require(self.options.floor, &self.free)?;
                part.flush().await?;
                report(Stage::Downloading, part.written);
            }
        }
    }

    /// Follow redirects by hand, checking each address before using it.
    async fn open(&self, file: &ModelFile, offset: u64) -> Result<Exchange, Broken> {
        let mut uri = check_url(&file.url()).map_err(DownloadError::from)?;
        for _ in 0..=MAX_REDIRECTS {
            let exchange = self
                .transport
                .get(uri.clone(), offset)
                .await
                .map_err(Broken::Retry)?;
            if !exchange.response.status().is_redirection() {
                return Ok(exchange);
            }
            let location = header(&exchange.response, LOCATION)
                .ok_or(UrlError::Malformed)
                .map_err(DownloadError::from)?;
            uri = check_redirect(&uri, location).map_err(DownloadError::from)?;
        }
        Err(Broken::Retry("too many redirects".into()))
    }

    fn require_room_for(&self, bytes: u64) -> Result<(), DownloadError> {
        self.require(bytes + self.options.reserve, &self.available)
    }

    fn require(&self, need: u64, space: &Space) -> Result<(), DownloadError> {
        let have = space(&self.root).map_err(|e| disk_error(&self.root, e))?;
        if have < need {
            Err(DownloadError::DiskFull { need, have })
        } else {
            Ok(())
        }
    }
}

async fn blocking<T: Send + 'static>(
    path: &Path,
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, DownloadError> {
    spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(io::Error::other(e)))
        .map_err(|e| disk_error(path, e))
}

/// Like [`blocking`], for work that reads whole files. `None` means that it was halted.
async fn reading<T: Send + 'static>(
    path: &Path,
    control: &Control,
    work: impl FnOnce(&Halt) -> io::Result<Option<T>> + Send + 'static,
) -> Result<T, DownloadError> {
    let waiting = Waiting(Arc::default());
    let halt = Halt {
        control: control.clone(),
        abandoned: waiting.0.clone(),
    };
    blocking(path, move || work(&halt))
        .await?
        .ok_or(DownloadError::Cancelled)
}

/// Shares the blocks of the original until one of them changes. Only within one APFS volume.
fn clone_file(from: &Path, to: &Path) -> io::Result<()> {
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (c(from)?, c(to)?);
    // SAFETY: both are NUL-terminated paths that live until the call returns.
    if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Regular files, nearest first. Follows links to files, as model caches use them, but not to folders.
fn files_below(folder: &Path) -> Vec<PathBuf> {
    let (mut files, mut seen) = (Vec::new(), 0);
    let mut folders = VecDeque::from([(folder.to_path_buf(), 0)]);
    while let Some((folder, depth)) = folders.pop_front() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > ADOPT_ENTRIES {
                return files;
            }
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth < ADOPT_DEPTH => {
                    folders.push_back((path, depth + 1));
                }
                Ok(kind) if !kind.is_dir() && path.is_file() => files.push(path),
                _ => {}
            }
        }
    }
    files
}

/// 0 for a file that is not there.
fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

fn disk_error(path: &Path, source: io::Error) -> DownloadError {
    if matches!(
        source.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    ) {
        return DownloadError::DiskFull {
            need: WRITE_CHUNK as u64,
            have: free_space(path).unwrap_or(0),
        };
    }
    DownloadError::Disk {
        path: path.into(),
        source,
    }
}

fn header(response: &Response<Incoming>, name: hyper::header::HeaderName) -> Option<&str> {
    response.headers().get(name)?.to_str().ok()
}

/// Whether a 206 answer starts exactly where the part ends and describes the same file.
fn continues(response: &Response<Incoming>, offset: u64, total: u64) -> bool {
    header(response, CONTENT_RANGE)
        .is_some_and(|r| r == format!("bytes {offset}-{}/{total}", total - 1))
}

fn part_path(target: &Path) -> PathBuf {
    with_suffix(target, ".part")
}

fn receipt_path(target: &Path) -> PathBuf {
    with_suffix(target, ".verified")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn hex(digest: digest::Digest) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Bytes read, or `None` if it was halted.
fn hash_into(
    hasher: &mut digest::Context,
    file: &mut File,
    halt: &Halt,
) -> io::Result<Option<u64>> {
    let (mut buffer, mut total) = (vec![0; WRITE_CHUNK], 0);
    loop {
        if halt.is_due() {
            return Ok(None);
        }
        match file.read(&mut buffer)? {
            0 => return Ok(Some(total)),
            n => {
                hasher.update(&buffer[..n]);
                total += n as u64;
            }
        }
    }
}

/// An unfinished file, hashed as it is written. The lock keeps a second app instance out.
struct Part {
    path: PathBuf,
    file: Arc<File>,
    hasher: digest::Context,
    /// Bytes on disk and in `hasher`.
    written: u64,
    /// Bytes received but not written yet.
    buffer: Vec<u8>,
}

impl Part {
    /// The outer `None` means halted, and the inner one that another process holds the part. A cancelled part is gone.
    fn open(path: PathBuf, expected: u64, halt: &Halt) -> io::Result<Option<Option<Self>>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        let tried = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if halt.is_due() => return Ok(None),
                Err(TryLockError::WouldBlock) if tried.elapsed() < LOCK_PATIENCE => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(TryLockError::WouldBlock) => return Ok(Some(None)),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        if file.metadata()?.len() > expected {
            file.set_len(0)?;
        }
        let mut hasher = digest::Context::new(&digest::SHA256);
        let written = hash_into(&mut hasher, &mut file, halt)?;
        let part = Self {
            path,
            file: Arc::new(file),
            hasher,
            written: written.unwrap_or_default(),
            buffer: Vec::new(),
        };
        if written.is_some() {
            return Ok(Some(Some(part)));
        }
        if halt.control.now() == Command::Cancel {
            part.discard();
        }
        Ok(None)
    }

    fn received(&self) -> u64 {
        self.written + self.buffer.len() as u64
    }

    async fn flush(&mut self) -> Result<(), DownloadError> {
        let (file, offset, buffer, mut hasher) = (
            self.file.clone(),
            self.written,
            std::mem::take(&mut self.buffer),
            self.hasher.clone(),
        );
        let length = buffer.len() as u64;
        self.hasher = blocking(&self.path, move || {
            if let Err(e) = file.write_all_at(&buffer, offset) {
                // Cut off a torn tail, so that the part stays a clean prefix of the file.
                file.set_len(offset)?;
                return Err(e);
            }
            hasher.update(&buffer);
            Ok(hasher)
        })
        .await?;
        self.written += length;
        Ok(())
    }

    fn restart(&mut self) -> io::Result<()> {
        self.file.set_len(0)?;
        self.hasher = digest::Context::new(&digest::SHA256);
        self.written = 0;
        self.buffer.clear();
        Ok(())
    }

    fn discard(&self) {
        if let Err(e) = fs::remove_file(&self.path) {
            tracing::warn!("cannot delete an unfinished download: {e}");
        }
    }

    /// `false` when the hash is wrong, in which case the part is gone.
    fn finish(self, target: &Path, expected: &ModelFile) -> io::Result<bool> {
        if hex(self.hasher.clone().finish()) != expected.sha256 {
            self.discard();
            return Ok(false);
        }
        self.file.sync_all()?;
        fs::rename(&self.path, target)?;
        Receipt::write(target, expected)?;
        Ok(true)
    }
}

/// What was in the place of a finished file that has no receipt.
enum Found {
    Nothing,
    Verified,
    /// Something else, which is deleted now.
    Wrong,
}

/// Take over a complete file that has no receipt. Deletes it if it is not the right one. `None` if halted.
fn adopt_existing(target: &Path, expected: &ModelFile, halt: &Halt) -> io::Result<Option<Found>> {
    let mut file = match File::open(target) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some(Found::Nothing)),
        Err(e) => return Err(e),
    };
    let mut hasher = digest::Context::new(&digest::SHA256);
    if file.metadata()?.len() == expected.bytes {
        if hash_into(&mut hasher, &mut file, halt)?.is_none() {
            return Ok(None);
        }
        if hex(hasher.finish()) == expected.sha256 {
            Receipt::write(target, expected)?;
            return Ok(Some(Found::Verified));
        }
    }
    fs::remove_file(target)?;
    Ok(Some(Found::Wrong))
}

/// Written beside a verified file, so that start-up need not read 30 GB again.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct Receipt {
    sha256: String,
    bytes: u64,
    modified_ns: u128,
}

impl Receipt {
    fn of(target: &Path, sha256: &str) -> io::Result<Self> {
        let meta = fs::metadata(target)?;
        let modified_ns = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Ok(Self {
            sha256: sha256.into(),
            bytes: meta.len(),
            modified_ns,
        })
    }

    fn write(target: &Path, expected: &ModelFile) -> io::Result<()> {
        fs::write(
            receipt_path(target),
            serde_json::to_vec(&Self::of(target, &expected.sha256)?)?,
        )
    }

    fn matches(target: &Path, expected: &ModelFile) -> bool {
        let saved = fs::read(receipt_path(target))
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok());
        saved.is_some_and(|s| {
            s.bytes == expected.bytes
                && Self::of(target, &expected.sha256).is_ok_and(|now| now == s)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_volume_is_told_apart_from_other_write_errors() {
        let path = Path::new("/tmp/x");
        assert!(matches!(
            disk_error(path, io::Error::from_raw_os_error(libc::ENOSPC)),
            DownloadError::DiskFull { .. }
        ));
        assert!(matches!(
            disk_error(path, io::Error::from_raw_os_error(libc::EACCES)),
            DownloadError::Disk { .. }
        ));
    }

    #[test]
    fn cancel_is_final() {
        let (controller, control) = control();
        controller.pause();
        assert_eq!(control.now(), Command::Pause);
        controller.cancel();
        controller.resume();
        assert_eq!(control.now(), Command::Cancel);
    }
}
