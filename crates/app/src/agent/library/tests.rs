//! Which model Tip thinks with, and what is fetched, kept and deleted for it. The engine is pretended, and the internet
//! never answers.

use super::*;
use crate::agent::{
    brain::{Engines, Running as Engine},
    rest::{self, Rest},
};
use contract::{BoxFuture, ModelError, Planner, Reply, Request};
use engine::{EngineError, Status, download::Options, exchange::Exchange, net::Transport};
use std::{fs, os::unix::fs::MetadataExt};
use tauri::http::Uri;

struct Silence;

impl Transport for Silence {
    fn get(&self, _: Uri, _: u64) -> BoxFuture<'_, Result<Exchange, String>> {
        Box::pin(std::future::pending())
    }
}

/// Starts at once and has nothing to say.
struct Idle(watch::Sender<Status>);

impl Planner for Idle {
    fn run<'a>(
        &'a self,
        _: Request,
        _: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async { Err(ModelError::NotReady) })
    }
}

impl Engine for Idle {
    fn name(&self) -> String {
        "Idle".into()
    }
    fn status(&self) -> watch::Receiver<Status> {
        self.0.subscribe()
    }
    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

struct Garage;

impl Engines for Garage {
    fn start(&self, _: Order) -> BoxFuture<'static, Result<Arc<dyn Engine>, EngineError>> {
        let engine = Idle(watch::Sender::new(Status::Ready));
        Box::pin(async move { Ok(Arc::new(engine) as Arc<dyn Engine>) })
    }
}

const SMALL: &str = "small";
const OLD: &str = "old";
const NEW: &str = "new";

/// One model for 16 GB, and two for 32 GB, of which the new one is recommended. Those two share what makes them faster.
fn catalogue(revision: char) -> Catalogue {
    let file = |role: &str, path: &str| {
        serde_json::json!({"role": role, "repo": "a/b", "revision": revision.to_string().repeat(40), "path": path,
            "bytes": 4, "sha256": "0".repeat(64)})
    };
    let model = |id: &str, tier: u16, gib: u64, recommended: bool| {
        let mut files = vec![file("weights", &format!("{id}.gguf"))];
        if tier > 16 {
            files.push(file("draft", "draft/model.safetensors"));
        }
        serde_json::json!({"id": id, "name": id, "tier": tier, "recommended": recommended, "licence": "MIT",
            "coordinate_max": 1000, "engines": ["splash", "llama"], "resident_bytes": gib * GIB, "note": "", "files": files})
    };
    let mut list = serde_json::json!({"checked": "today", "models": [
        model(SMALL, 16, 6, true), model(OLD, 32, 19, false), model(NEW, 32, 20, true)]});
    let built_in: serde_json::Value =
        serde_json::from_str(include_str!("../../../../engine/data/catalogue.json")).unwrap();
    list["profiles"] = built_in["profiles"].clone();
    Catalogue::parse(&list.to_string()).unwrap()
}

fn mac(gb: u64) -> Hardware {
    Hardware {
        chip: "Apple M5".into(),
        generation: Some(5),
        memory_bytes: gb * GIB,
        gpu_budget_bytes: gb * GIB * 3 / 4,
        macos: (27, 3),
        free_disk_bytes: 500 * GIB,
    }
}

struct Home {
    dir: tempfile::TempDir,
    catalogue: Catalogue,
}

impl Home {
    /// The model in use, and which are here as a whole.
    fn new(active: &str, here: &[&str]) -> Self {
        let home = Self {
            dir: tempfile::tempdir().unwrap(),
            catalogue: catalogue('a'),
        };
        for id in here {
            home.put(id, |_| true);
        }
        let notes = Kept::<Notes>::open(home.places().notes);
        notes.change(|n| n.active = Some(active.into())).unwrap();
        home
    }

    fn places(&self) -> Places {
        Places::new(self.dir.path())
    }

    fn path(&self, file: &ModelFile) -> PathBuf {
        file.local_path(&self.places().models)
    }

    /// As if these files of the model had been downloaded and checked.
    fn put(&self, id: &str, which: impl Fn(&ModelFile) -> bool) {
        for file in self.catalogue.get(id).unwrap().files.iter() {
            if which(file) {
                let path = self.path(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, "GGUF").unwrap();
                let meta = path.metadata().unwrap();
                let modified_ns =
                    i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec());
                let note = format!(
                    r#"{{"sha256":"{}","bytes":4,"modified_ns":{modified_ns}}}"#,
                    file.sha256
                );
                let mut name = path.into_os_string();
                name.push(".verified");
                fs::write(name, note).unwrap();
            }
        }
    }

    fn has(&self, id: &str) -> bool {
        self.path(&self.catalogue.get(id).unwrap().files[0])
            .exists()
    }

    /// Tippamitt is opened on this Mac.
    fn open(&self, hardware: Hardware) -> Arc<Library> {
        let hub = Arc::new(Hub::default());
        let runtime = Handle::current();
        let places = self.places();
        let brain = Brain::new(
            Arc::new(Garage),
            runtime.clone(),
            hub.clone(),
            Rest::new(rest::PATIENCE),
        );
        let library = Library::new(Setup {
            catalogue: self.catalogue.clone(),
            downloader: Downloader::with(
                &places.models,
                Box::new(Silence),
                Box::new(|_| Ok(u64::MAX)),
                Box::new(|_| Ok(u64::MAX)),
                Options::default(),
            ),
            hardware,
            notes: Arc::new(Kept::open(places.notes.clone())),
            places,
            brain,
            hub,
            runtime,
            network: watch::channel(Network::default()).1,
            hears_only_english: || false,
            hearing: Hearing::new(false),
            stay_up: Box::new(|| None),
            voice_changed: Box::new(|| {}),
        });
        library.open();
        library
    }
}

impl Library {
    fn active(&self) -> Option<String> {
        self.notes.get().active
    }
    fn state(&self) -> EngineState {
        self.brain.status().state
    }
    fn begun(&self) -> Vec<String> {
        lock(&self.running).keys().cloned().collect()
    }
    async fn until(&self, state: EngineState) {
        while self.state() != state {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

fn is_weights(file: &ModelFile) -> bool {
    file.role == engine::catalogue::Role::Weights
}

/// With 26.4 another engine can run, which wants one more file.
#[tokio::test]
async fn an_update_of_macos_does_not_take_away_what_works() {
    let home = Home::new(NEW, &[]);
    home.put(NEW, is_weights);
    let library = home.open(Hardware {
        macos: (26, 4),
        ..mac(32)
    });
    assert_eq!(library.state(), EngineState::Stopped, "ready to start");
    let choice = library.choice(NEW).unwrap();
    assert_eq!(choice.order.model.draft_dir, None);
    assert_eq!(library.begun(), [NEW], "the rest comes meanwhile");

    home.put(NEW, |_| true);
    library.brain.wake();
    library.until(EngineState::Ready).await;
    library.use_what_is_here();
    assert_eq!(library.state(), EngineState::Ready, "nothing is cut off");
    library.brain.let_go().await;
    library.tidy();
    assert_eq!(library.state(), EngineState::Stopped);
    assert!(library.choice(NEW).unwrap().order.model.draft_dir.is_some());
}

#[tokio::test]
async fn a_model_that_is_too_large_for_a_new_mac_makes_way_for_one_that_fits() {
    let home = Home::new(NEW, &[NEW]);
    // Also when it was quit before anything had arrived.
    for _ in 0..2 {
        let library = home.open(mac(16));
        assert_eq!(library.active().as_deref(), Some(SMALL));
        assert_eq!(library.state(), EngineState::NoModel);
        assert_eq!(library.begun(), [SMALL], "nobody is asked again");
        library.close();
    }
    home.put(SMALL, |_| true);
    let library = home.open(mac(16));
    assert_eq!(library.state(), EngineState::Stopped);
    library.sweep();
    assert!(home.has(NEW), "the new one has not shown yet that it works");
    library.brain.wake();
    library.until(EngineState::Ready).await;
    library.sweep();
    assert!(home.has(SMALL) && !home.has(NEW));
}

#[tokio::test]
async fn a_model_that_works_stays_when_macos_has_less_to_give_or_says_nothing() {
    for budget in [20 * GIB, 0] {
        let home = Home::new(NEW, &[NEW]);
        let library = home.open(Hardware {
            gpu_budget_bytes: budget,
            ..mac(32)
        });
        assert_eq!(library.active().as_deref(), Some(NEW));
        assert_eq!(library.state(), EngineState::Stopped);
        assert_eq!(library.begun(), Vec::<String>::new());
        library.brain.wake();
        library.until(EngineState::Ready).await;
        library.sweep();
        assert!(home.has(NEW));
    }
}

#[tokio::test]
async fn a_better_model_comes_beside_the_old_one_which_goes_once_the_new_one_runs() {
    let home = Home::new(OLD, &[OLD]);
    let library = home.open(mac(32));
    assert_eq!(library.active().as_deref(), Some(OLD));
    assert_eq!(library.begun(), [NEW]);
    library.brain.wake();
    library.until(EngineState::Ready).await;
    home.put(NEW, |_| true);
    library.use_what_is_here();
    library.sweep();
    assert_eq!(library.active().as_deref(), Some(OLD), "he is thinking");
    assert!(home.has(OLD) && home.has(NEW));
    library.close();

    let library = home.open(mac(32));
    assert_eq!(library.active().as_deref(), Some(NEW));
    library.brain.wake();
    library.until(EngineState::Ready).await;
    library.sweep();
    assert!(!home.has(OLD) && home.has(NEW));
    assert!(library.choice(NEW).unwrap().order.model.draft_dir.is_some());
}

#[tokio::test]
async fn a_model_that_a_new_version_replaces_is_fetched_without_a_question() {
    let mut home = Home::new(NEW, &[NEW]);
    let old = home.path(&home.catalogue.get(NEW).unwrap().files[0]);
    home.catalogue = catalogue('b');
    let library = home.open(mac(32));
    assert_eq!(library.active().as_deref(), Some(NEW));
    assert_eq!(library.begun(), [NEW]);
    library.close();

    home.put(NEW, |_| true);
    let library = home.open(mac(32));
    assert!(old.exists());
    library.brain.wake();
    library.until(EngineState::Ready).await;
    library.sweep();
    assert!(!old.exists() && home.has(NEW));
}

#[tokio::test]
async fn a_model_that_somebody_has_deleted_takes_another_yes() {
    let library = Home::new(NEW, &[]).open(mac(32));
    assert_eq!((library.active(), library.begun()), (None, vec![]));
}

#[tokio::test]
async fn nothing_goes_beside_a_model_of_the_persons_own() {
    let home = Home::new(OLD, &[OLD]);
    let own = home.dir.path().join("own.gguf");
    fs::write(&own, "GGUF\x03\0\0\0").unwrap();
    let paths = ModelPaths::local(&own, None, None, 1000).unwrap();
    let notes = Kept::<Notes>::open(home.places().notes);
    notes
        .change(|n| {
            n.active = Some(paths.id.clone());
            n.local.push(LocalModel {
                name: "own".into(),
                bytes: 8,
                paths,
            });
        })
        .unwrap();
    let library = home.open(mac(32));
    assert_eq!(library.begun(), Vec::<String>::new());
    library.brain.wake();
    library.until(EngineState::Ready).await;
    library.sweep();
    assert!(home.has(OLD));
}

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
    let offline = DownloadError::Network(String::new());
    assert!(next_try(&offline, 50) <= Some(Duration::from_secs(300)));
    assert_eq!(next_try(&DownloadError::Cancelled, 1), None);
    assert_eq!(next_try(&DownloadError::NoWeights, 1), None);
}

#[test]
fn a_stop_after_progress_is_the_first_one_again() {
    assert_eq!(stops_in_a_row(None, 0), 1);
    assert_eq!(stops_in_a_row(Some((1, 5)), 5), 2);
    assert_eq!(stops_in_a_row(Some((2, 5)), 6), 1);
    assert_eq!(stops_in_a_row(Some((2, 5)), 0), 3, "a damaged part is gone");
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
