mod common;

use common::*;
use contract::BoxFuture;
use engine::{
    EngineKind,
    catalogue::Catalogue,
    download::{
        Control, Controller, DownloadError, Downloader, Options, Progress, Stage, Stored,
        StoredState, control,
    },
    exchange::Exchange,
    net::{Transport, UrlError, range_request},
};
use hyper::Uri;
use hyper_util::rt::TokioIo;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};
use tokio::{net::UnixStream, sync::watch};

const LLAMA: &[EngineKind] = &[EngineKind::Llama];

/// Sends every request to the fake, whatever its host. The fake sees the intended host in the `host` header.
struct ToFake(PathBuf);

impl Transport for ToFake {
    fn get(&self, uri: Uri, offset: u64) -> BoxFuture<'_, Result<Exchange, String>> {
        Box::pin(async move {
            let stream = UnixStream::connect(&self.0)
                .await
                .map_err(|e| e.to_string())?;
            let request = range_request(&uri, offset).map_err(|e| e.to_string())?;
            Exchange::start(TokioIo::new(stream), request)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

struct Lab {
    dir: TempDir,
    catalogue: Catalogue,
    data: Vec<u8>,
    /// With what macOS can clear away.
    available: Arc<AtomicU64>,
    free: Arc<AtomicU64>,
    progress: watch::Sender<Progress>,
}

impl Lab {
    fn new() -> Self {
        let data: Vec<u8> = (0..3_500_000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let sha: String = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &data)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let catalogue = serde_json::json!({"checked": "today", "models": [{
            "id": "tiny", "name": "Tiny", "tier": 16, "recommended": true, "licence": "MIT", "coordinate_max": 1000,
            "engines": ["llama"], "resident_bytes": 1, "note": "", "files": [{
                "role": "weights", "repo": "a/b", "revision": "0123456789012345678901234567890123456789",
                "path": "tiny.gguf", "bytes": data.len(), "sha256": sha}]}]});
        Self {
            dir: tempdir().unwrap(),
            catalogue: Catalogue::parse(&catalogue.to_string()).unwrap(),
            data,
            available: Arc::new(AtomicU64::new(u64::MAX)),
            free: Arc::new(AtomicU64::new(u64::MAX)),
            progress: watch::channel(Progress::default()).0,
        }
    }

    fn downloader(&self, fake: &Fake) -> Downloader {
        let (available, free) = (self.available.clone(), self.free.clone());
        let options = Options {
            max_failures: 3,
            first_backoff: Duration::from_millis(5),
            stall: Duration::from_millis(400),
            reserve: 1000,
            floor: 500,
            ..Default::default()
        };
        Downloader::with(
            self.root(),
            Box::new(ToFake(fake.socket.clone())),
            Box::new(move |_| Ok(available.load(Ordering::SeqCst))),
            Box::new(move |_| Ok(free.load(Ordering::SeqCst))),
            options,
        )
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("models")
    }
    fn target(&self) -> PathBuf {
        self.catalogue.models[0].files[0].local_path(&self.root())
    }
    fn part(&self) -> PathBuf {
        self.target().with_extension("gguf.part")
    }

    async fn fetch(&self, fake: &Fake) -> Result<engine::ModelPaths, DownloadError> {
        let (_controller, mut control) = control();
        self.fetch_with(fake, &mut control).await
    }
    async fn fetch_with(
        &self,
        fake: &Fake,
        control: &mut Control,
    ) -> Result<engine::ModelPaths, DownloadError> {
        let downloader = self.downloader(fake);
        let work = downloader.fetch(&self.catalogue.models[0], LLAMA, control, &self.progress);
        tokio::time::timeout(Duration::from_secs(20), work)
            .await
            .expect("the download hangs")
    }
}

/// Serve `data` from the requested offset, but only `limit` bytes of it.
fn serve(data: &[u8], seen: &Seen, limit: usize) -> Act {
    let from = seen.offset();
    let body = &data[from..data.len().min(from.saturating_add(limit))];
    let length = ("content-length", (data.len() - from).to_string());
    Act::Send(if from == 0 {
        response("200 OK", &[length], body)
    } else {
        response(
            "206 Partial Content",
            &[
                length,
                (
                    "content-range",
                    format!("bytes {from}-{}/{}", data.len() - 1, data.len()),
                ),
            ],
            body,
        )
    })
}

fn no_leftovers(path: &Path) {
    assert!(!path.exists(), "{} was left behind", path.display());
}

#[tokio::test]
async fn an_interrupted_download_continues_where_it_stopped() {
    let lab = Lab::new();
    let data = lab.data.clone();
    let fake = Fake::start(lab.dir.path(), move |n, seen| {
        vec![serve(
            &data,
            seen,
            if n < 2 { 1_300_000 } else { usize::MAX },
        )]
    });
    let paths = lab.fetch(&fake).await.unwrap();
    assert_eq!(fs::read(&paths.weights).unwrap(), lab.data);
    no_leftovers(&lab.part());
    let offsets: Vec<_> = fake.requests().iter().map(Seen::offset).collect();
    assert_eq!(
        offsets,
        [0, 1_300_000, 2_600_000],
        "no byte is fetched twice"
    );
    assert!(
        fake.requests()
            .iter()
            .all(|r| r.header("authorization").is_none())
    );
    let last = lab.progress.borrow().clone();
    assert_eq!(
        (last.stage, last.done_bytes, last.total_bytes),
        (Stage::Done, 3_500_000, 3_500_000)
    );

    // Verified files are neither fetched nor read again, until they change.
    lab.fetch(&fake).await.unwrap();
    assert_eq!(fake.requests().len(), 3);
    let downloader = lab.downloader(&fake);
    assert!(
        downloader
            .installed(&lab.catalogue.models[0], LLAMA)
            .is_some()
    );
    fs::write(lab.target(), b"tampered").unwrap();
    assert!(
        downloader
            .installed(&lab.catalogue.models[0], LLAMA)
            .is_none()
    );
    lab.fetch(&fake).await.unwrap();
    assert_eq!(fs::read(lab.target()).unwrap(), lab.data);
}

#[tokio::test]
async fn a_new_run_resumes_the_part_of_an_old_one() {
    let lab = Lab::new();
    fs::create_dir_all(lab.part().parent().unwrap()).unwrap();
    fs::write(lab.part(), &lab.data[..2_000_000]).unwrap();
    let data = lab.data.clone();
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        vec![serve(&data, seen, usize::MAX)]
    });
    lab.fetch(&fake).await.unwrap();
    assert_eq!(fake.requests()[0].header("range"), Some("bytes=2000000-"));
    assert_eq!(fs::read(lab.target()).unwrap(), lab.data);
}

#[tokio::test]
async fn a_server_that_ignores_ranges_starts_the_file_over() {
    let lab = Lab::new();
    fs::create_dir_all(lab.part().parent().unwrap()).unwrap();
    fs::write(lab.part(), vec![7; 1000]).unwrap();
    let data = lab.data.clone();
    let fake = Fake::start(lab.dir.path(), move |_, _| {
        vec![serve(&data, &Seen::default(), usize::MAX)]
    });
    lab.fetch(&fake).await.unwrap();
    assert_eq!(fs::read(lab.target()).unwrap(), lab.data);
}

#[tokio::test]
async fn a_wrong_hash_is_deleted_and_never_installed() {
    let lab = Lab::new();
    let mut data = lab.data.clone();
    data[1_234_567] ^= 1;
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        vec![serve(&data, seen, usize::MAX)]
    });
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::WrongHash { .. })
    ));
    no_leftovers(&lab.part());
    no_leftovers(&lab.target());
}

#[tokio::test]
async fn wrong_sizes_are_refused() {
    let lab = Lab::new();
    let longer = [lab.data.clone(), vec![0; 10]].concat();
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        vec![serve(&longer, seen, usize::MAX)]
    });
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::WrongSize { .. })
    ));
    drop(fake);
    fs::remove_file(lab.dir.path().join("fake.sock")).unwrap();
    // The same, but the server does not announce the length.
    let longer = [lab.data.clone(), vec![0; 10]].concat();
    let fake = Fake::start(lab.dir.path(), move |_, _| {
        vec![Act::Send(response("200 OK", &[], &longer))]
    });
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::WrongSize { .. })
    ));
    no_leftovers(&lab.target());
}

#[tokio::test]
async fn a_full_disk_stops_before_and_during_the_download() {
    let lab = Lab::new();
    let data = lab.data.clone();
    let free = lab.free.clone();
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        // Something else fills the disk while the download runs.
        free.store(100, Ordering::SeqCst);
        vec![serve(&data, seen, usize::MAX)]
    });
    lab.available.store(3_500_999, Ordering::SeqCst);
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::DiskFull {
            need: 3_501_000,
            have: 3_500_999
        })
    ));
    assert!(
        fake.requests().is_empty(),
        "nothing is fetched when it cannot fit"
    );

    // macOS could clear enough away to begin, and then does not do it in time.
    lab.available.store(u64::MAX, Ordering::SeqCst);
    lab.free.store(2_000, Ordering::SeqCst);
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::DiskFull {
            need: 500,
            have: 100
        })
    ));
    assert!(
        lab.part().exists(),
        "the part is kept for when there is room again"
    );
    no_leftovers(&lab.target());
}

#[tokio::test]
async fn redirects_only_reach_allowed_hosts() {
    let lab = Lab::new();
    let data = lab.data.clone();
    let good = Fake::start(lab.dir.path(), move |_, seen| match seen.header("host") {
        Some("huggingface.co") => vec![Act::Send(response(
            "302 Found",
            &[("location", "https://us.aws.cdn.hf.co/blob?sig=1".into())],
            b"",
        ))],
        _ => vec![serve(&data, seen, usize::MAX)],
    });
    lab.fetch(&good).await.unwrap();
    let requests = good.requests();
    assert_eq!(
        requests[0].line,
        "GET /a/b/resolve/0123456789012345678901234567890123456789/tiny.gguf"
    );
    assert_eq!(requests[1].header("host"), Some("us.aws.cdn.hf.co"));

    for (location, error) in [
        (
            "https://evil.example/tiny.gguf",
            UrlError::HostNotAllowed("evil.example".into()),
        ),
        (
            "https://hf.co.evil.example/x",
            UrlError::HostNotAllowed("hf.co.evil.example".into()),
        ),
        ("http://huggingface.co/x", UrlError::NotHttps),
    ] {
        let lab = Lab::new();
        let fake = Fake::start(lab.dir.path(), move |_, _| {
            vec![Act::Send(response(
                "302 Found",
                &[("location", location.into())],
                b"",
            ))]
        });
        match lab.fetch(&fake).await {
            Err(DownloadError::Url(e)) => assert_eq!(e, error),
            other => panic!("{location}: {other:?}"),
        }
        assert_eq!(
            fake.requests().len(),
            1,
            "the refused host must not be contacted"
        );
    }
}

#[tokio::test]
async fn failures_without_progress_give_up_and_refusals_do_not_retry() {
    let lab = Lab::new();
    let fake = Fake::start(lab.dir.path(), |_, _| json("502 Bad Gateway", "{}"));
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::Network(_))
    ));
    assert_eq!(fake.requests().len(), 3);

    let lab = Lab::new();
    let fake = Fake::start(lab.dir.path(), |_, _| json("404 Not Found", "{}"));
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::Refused { status: 404, .. })
    ));
    assert_eq!(fake.requests().len(), 1);
}

/// Start a download that stalls after 2 MB, and wait until those have arrived.
async fn stalled(
    lab: Arc<Lab>,
    fake: Arc<Fake>,
) -> (
    Controller,
    tokio::task::JoinHandle<Result<engine::ModelPaths, DownloadError>>,
) {
    let (controller, mut control) = control();
    let mut progress = lab.progress.subscribe();
    let task = tokio::spawn(async move { lab.fetch_with(&fake, &mut control).await });
    progress.wait_for(|p| p.done_bytes > 0).await.unwrap();
    (controller, task)
}

fn stalling_once(lab: &Lab) -> Fake {
    let data = lab.data.clone();
    Fake::start(lab.dir.path(), move |n, seen| {
        if n == 0 {
            vec![serve(&data, seen, 2_000_000), Act::Hang]
        } else {
            vec![serve(&data, seen, usize::MAX)]
        }
    })
}

#[tokio::test]
async fn pause_hangs_up_and_resume_continues() {
    let lab = Arc::new(Lab::new());
    let fake = Arc::new(stalling_once(&lab));
    let (controller, task) = stalled(lab.clone(), fake.clone()).await;
    controller.pause();
    lab.progress
        .subscribe()
        .wait_for(|p| p.stage == Stage::Paused)
        .await
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        fake.hung_up.clone().wait_for(|n| *n == 1),
    )
    .await
    .expect("the connection stayed open")
    .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.requests().len(), 1, "a paused download stays quiet");

    controller.resume();
    task.await.unwrap().unwrap();
    assert!(fake.requests()[1].offset() > 0);
    assert_eq!(fs::read(lab.target()).unwrap(), lab.data);
}

#[tokio::test]
async fn cancel_deletes_the_part() {
    let lab = Arc::new(Lab::new());
    let fake = Arc::new(stalling_once(&lab));
    let (controller, task) = stalled(lab.clone(), fake.clone()).await;
    assert!(lab.part().exists());
    // A second instance must not write to the same part.
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::Busy(_))
    ));
    controller.cancel();
    assert!(matches!(task.await.unwrap(), Err(DownloadError::Cancelled)));
    no_leftovers(&lab.part());
}

/// A whole file whose note was lost, for example in a crash right after the download.
fn without_note(lab: &Lab) {
    fs::create_dir_all(lab.target().parent().unwrap()).unwrap();
    fs::write(lab.target(), &lab.data).unwrap();
}

#[tokio::test]
async fn a_whole_file_without_its_note_needs_no_disk_space() {
    let lab = Lab::new();
    without_note(&lab);
    lab.available.store(10, Ordering::SeqCst);
    let fake = Fake::start(lab.dir.path(), |_, _| json("500 Oops", "{}"));
    lab.fetch(&fake).await.unwrap();
    assert!(fake.requests().is_empty(), "nothing had to be fetched");

    // The right size but the wrong content: now it does need the space, and says so before it downloads.
    let lab = Lab::new();
    without_note(&lab);
    fs::write(lab.target(), vec![0; lab.data.len()]).unwrap();
    lab.available.store(10, Ordering::SeqCst);
    let fake = Fake::start(lab.dir.path(), |_, _| json("500 Oops", "{}"));
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::DiskFull { have: 10, .. })
    ));
    assert!(fake.requests().is_empty());
}

#[tokio::test]
async fn a_model_from_another_program_is_checked_and_used_without_a_download() {
    let lab = Lab::new();
    let elsewhere = lab.dir.path().join("cache/some/model");
    fs::create_dir_all(&elsewhere).unwrap();
    let original = elsewhere.join("tiny.gguf");
    fs::write(&original, &lab.data).unwrap();
    // Not enough room for a copy: sharing the blocks needs none.
    lab.available.store(10, Ordering::SeqCst);
    let fake = Fake::start(lab.dir.path(), |_, _| json("500 Oops", "{}"));
    let downloader = lab.downloader(&fake);
    let model = lab
        .catalogue
        .recognise(&original)
        .expect("known by name and size")
        .clone();
    assert_eq!(
        downloader
            .adopt(&model, LLAMA, &lab.dir.path().join("cache"))
            .unwrap(),
        1
    );
    assert!(
        downloader.installed(&model, LLAMA).is_none(),
        "not trusted before it is checked"
    );
    lab.fetch(&fake).await.unwrap();
    assert!(downloader.installed(&model, LLAMA).is_some());
    assert!(fake.requests().is_empty() && original.exists());
    assert_eq!(
        downloader.adopt(&model, LLAMA, &elsewhere).unwrap(),
        0,
        "it is there already"
    );
}

#[tokio::test]
async fn a_file_that_only_looks_right_is_not_adopted() {
    let lab = Lab::new();
    let elsewhere = lab.dir.path().join("cache");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("tiny.gguf"), &lab.data[1..]).unwrap();
    fs::write(elsewhere.join("other.gguf"), &lab.data).unwrap();
    let fake = Fake::start(lab.dir.path(), |_, _| json("404 Gone", "{}"));
    let (downloader, model) = (lab.downloader(&fake), &lab.catalogue.models[0]);
    for name in ["tiny.gguf", "other.gguf"] {
        assert!(lab.catalogue.recognise(&elsewhere.join(name)).is_none());
    }
    assert_eq!(downloader.adopt(model, LLAMA, &elsewhere).unwrap(), 0);

    // The right name and size, but another content: found, then thrown out by the check. The original stays.
    fs::write(elsewhere.join("tiny.gguf"), vec![0; lab.data.len()]).unwrap();
    assert_eq!(downloader.adopt(model, LLAMA, &elsewhere).unwrap(), 1);
    assert!(matches!(
        lab.fetch(&fake).await,
        Err(DownloadError::Refused { .. })
    ));
    assert!(!lab.target().exists() && elsewhere.join("tiny.gguf").exists());
}

#[tokio::test]
async fn voice_files_use_the_same_checks() {
    let lab = Lab::new();
    let f = &lab.catalogue.models[0].files[0];
    let list = serde_json::json!({"checked": "today", "models": [], "voice": [{
        "id": "ear", "name": "Ear", "licence": "MIT", "bundled": false, "resident_bytes": 1, "note": "", "file": {
            "role": "voice", "repo": "a/ear", "revision": f.revision, "path": "ear.gguf", "bytes": f.bytes, "sha256": f.sha256},
        "more": [{"role": "voice", "repo": "a/ear", "revision": f.revision, "path": "ear.json", "bytes": f.bytes, "sha256": f.sha256}]}]});
    let catalogue = Catalogue::parse(&list.to_string()).unwrap();
    let voice = catalogue.voice("ear").unwrap();
    let data = lab.data.clone();
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        vec![serve(&data, seen, usize::MAX)]
    });
    let downloader = lab.downloader(&fake);
    assert_eq!(downloader.stored_voice(voice), None);
    let (_controller, mut control) = control();
    let path = downloader
        .fetch_voice(voice, &mut control, &lab.progress)
        .await
        .unwrap();
    assert_eq!(downloader.installed_voice(voice).as_ref(), Some(&path));
    let beside = path.with_file_name("ear.json");
    let kept = fs::read(&beside).unwrap();
    fs::remove_file(&beside).unwrap();
    assert_eq!(downloader.installed_voice(voice), None, "all or nothing");
    assert_eq!(
        downloader.stored_voice(voice).unwrap().state,
        StoredState::Partial
    );
    fs::write(&beside, kept).unwrap();
    let (_controller, mut control) = engine::download::control();
    downloader
        .fetch_voice(voice, &mut control, &lab.progress)
        .await
        .unwrap();
    assert_eq!(
        downloader.stored_voice(voice).unwrap().state,
        StoredState::Ready
    );
    assert_eq!(
        downloader.delete_voice(voice).unwrap() as usize / 1000,
        2 * lab.data.len() / 1000
    );
    assert_eq!(downloader.stored_voice(voice), None);
}

/// Takes many seconds to read, and no space on disk.
const HUGE: u64 = 64 << 30;

fn huge(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::File::create(path).unwrap().set_len(HUGE).unwrap();
}

/// A lab whose only file has this size, according to the catalogue.
fn lab_of(bytes: u64) -> Lab {
    let mut lab = Lab::new();
    lab.catalogue.models[0].files[0].bytes = bytes;
    lab
}

#[tokio::test]
async fn cancelling_does_not_wait_for_a_large_file_to_be_read() {
    // Once a whole file without its note, and once an unfinished one.
    let (whole, unfinished) = (lab_of(HUGE), lab_of(HUGE + 1));
    huge(&whole.target());
    huge(&unfinished.part());
    for lab in [&whole, &unfinished] {
        let fake = Fake::start(lab.dir.path(), |_, _| json("500 Oops", "{}"));
        let (controller, mut control) = control();
        let started = Instant::now();
        let cancel = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            controller.cancel();
        };
        let (result, ()) = tokio::join!(lab.fetch_with(&fake, &mut control), cancel);
        assert!(
            matches!(result, Err(DownloadError::Cancelled)),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        no_leftovers(&lab.part());
    }
    assert!(whole.target().exists(), "a finished file stays");
}

#[tokio::test]
async fn a_dropped_download_can_be_started_again_at_once() {
    let lab = lab_of(HUGE + 1);
    huge(&lab.part());
    let fake = Fake::start(lab.dir.path(), |_, _| json("500 Oops", "{}"));
    let first = tokio::time::timeout(Duration::from_millis(100), lab.fetch(&fake)).await;
    assert!(first.is_err(), "it was still reading");
    assert!(lab.part().exists(), "dropping keeps the part");
    // The second attempt gets the file, instead of "another copy of the app is downloading".
    let (controller, mut control) = control();
    let cancel = async {
        tokio::time::sleep(LOCK_CHECK).await;
        controller.cancel();
    };
    let (second, ()) = tokio::join!(lab.fetch_with(&fake, &mut control), cancel);
    assert!(
        matches!(second, Err(DownloadError::Cancelled)),
        "{second:?}"
    );
}

/// Longer than a download waits for a file that someone else has locked.
const LOCK_CHECK: Duration = Duration::from_millis(500);

/// Two models that share a projector.
fn twins(lab: &Lab) -> Catalogue {
    let file = |role: &str, path: &str| {
        let f = &lab.catalogue.models[0].files[0];
        serde_json::json!({"role": role, "repo": "a/b", "revision": f.revision, "path": path, "bytes": f.bytes, "sha256": f.sha256})
    };
    let model = |id: &str, recommended: bool| {
        serde_json::json!({"id": id, "name": id, "tier": 16, "recommended": recommended, "licence": "MIT",
            "coordinate_max": 1000, "engines": ["llama"], "resident_bytes": 1, "note": "",
            "files": [file("weights", &format!("{id}.gguf")), file("projector", "eyes.gguf")]})
    };
    let json = serde_json::json!({"checked": "today", "models": [model("one", true), model("two", false)]});
    Catalogue::parse(&json.to_string()).unwrap()
}

#[tokio::test]
async fn models_on_disk_are_listed_and_deleted_without_harming_others() {
    let lab = Lab::new();
    let data = lab.data.clone();
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        vec![serve(&data, seen, usize::MAX)]
    });
    let (catalogue, downloader) = (twins(&lab), lab.downloader(&fake));
    let (one, two) = (&catalogue.models[0], &catalogue.models[1]);
    let path = |m: usize, f: usize| catalogue.models[m].files[f].local_path(&lab.root());
    let bytes = lab.data.len() as u64;
    assert_eq!(downloader.stored(&catalogue, LLAMA), []);

    let (_controller, mut control) = control();
    downloader
        .fetch(one, LLAMA, &mut control, &lab.progress)
        .await
        .unwrap();
    let stored = |id: &str, state, bytes| Stored {
        id: id.into(),
        state,
        bytes,
    };
    assert_eq!(
        downloader.stored(&catalogue, LLAMA),
        [stored("one", StoredState::Ready, 2 * bytes)],
        "a shared projector does not make the other model present"
    );
    fs::write(path(1, 0).with_extension("gguf.part"), &lab.data[..1000]).unwrap();
    fs::remove_file(path(0, 0).with_extension("gguf.verified")).unwrap();
    assert_eq!(
        downloader.stored(&catalogue, LLAMA),
        [
            stored("one", StoredState::Unchecked, 2 * bytes),
            stored("two", StoredState::Partial, bytes + 1000)
        ]
    );

    let freed = downloader.delete(one, &catalogue).unwrap();
    assert_eq!(freed, bytes);
    no_leftovers(&path(0, 0));
    assert!(path(0, 1).exists(), "the other model needs the projector");
    downloader
        .fetch(two, LLAMA, &mut control, &lab.progress)
        .await
        .unwrap();
    assert_eq!(
        downloader.stored(&catalogue, LLAMA),
        [stored("two", StoredState::Ready, 2 * bytes)]
    );
    let freed = downloader.delete(two, &catalogue).unwrap();
    assert!(freed >= 2 * bytes, "{freed}");
    assert_eq!(downloader.stored(&catalogue, LLAMA), []);
    let left: Vec<_> = fs::read_dir(lab.root()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(downloader.delete(two, &catalogue).unwrap(), 0);
}

#[tokio::test]
async fn a_model_is_not_deleted_while_it_is_downloaded() {
    let lab = Arc::new(Lab::new());
    let fake = Arc::new(stalling_once(&lab));
    let (controller, task) = stalled(lab.clone(), fake.clone()).await;
    let downloader = lab.downloader(&fake);
    let model = &lab.catalogue.models[0];
    assert!(matches!(
        downloader.delete(model, &lab.catalogue),
        Err(DownloadError::Busy(_))
    ));
    assert!(lab.part().exists());
    controller.cancel();
    assert!(task.await.unwrap().is_err());
}

#[tokio::test]
async fn what_nothing_needs_any_more_goes_and_nothing_else_does() {
    let lab = Lab::new();
    let data = lab.data.clone();
    let fake = Fake::start(lab.dir.path(), move |_, seen| {
        vec![serve(&data, seen, usize::MAX)]
    });
    let (catalogue, downloader) = (twins(&lab), lab.downloader(&fake));
    let (one, two) = (&catalogue.models[0], &catalogue.models[1]);
    let (_controller, mut control) = control();
    for model in [one, two] {
        downloader
            .fetch(model, LLAMA, &mut control, &lab.progress)
            .await
            .unwrap();
    }
    assert!(!downloader.has_outdated(&catalogue));

    // Left by an earlier version of the app, which had another revision and another model.
    let write = |name: &str| {
        let path = lab.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "x").unwrap();
        path
    };
    let old = ["a__b/ffffffffffff/one.gguf", "c__d/ffffffffffff/x.gguf"].map(|name| {
        write(&format!("{name}.verified"));
        write(name)
    });
    let unfinished = write("c__d/ffffffffffff/y.gguf.part");
    let busy = write("c__d/eeeeeeeeeeee/z.gguf.part");
    let lock = fs::File::open(&busy).unwrap();
    lock.lock().unwrap();
    // Neither of these is ours to delete: one was never downloaded, and the person chose the other themselves.
    let strange = write("e__f/ffffffffffff/theirs.gguf");
    let own = write("g__h/ffffffffffff/own.gguf");
    write("g__h/ffffffffffff/own.gguf.verified");
    assert!(downloader.has_outdated(&catalogue));

    let freed = downloader.sweep(&catalogue, &["two"], &[&own]);
    assert!(freed >= lab.data.len() as u64, "{freed}");
    for gone in old.iter().chain([&unfinished]) {
        no_leftovers(gone);
    }
    assert!(!lab.root().join("c__d/ffffffffffff").exists());
    for kept in [&busy, &strange, &own] {
        assert!(kept.exists(), "{}", kept.display());
    }
    assert!(downloader.installed(one, LLAMA).is_none());
    assert!(
        downloader.installed(two, LLAMA).is_some(),
        "also the projector that both had"
    );
    drop(lock);
}

/// Fetches one public 2 KB file through the real redirect chain.
#[tokio::test]
#[ignore = "needs the internet"]
async fn the_real_hub_serves_a_pinned_file() {
    let dir = tempdir().unwrap();
    let catalogue = serde_json::json!({"checked": "today", "models": [{
        "id": "config", "name": "Config", "tier": 16, "recommended": true, "licence": "Apache-2.0", "coordinate_max": 1000,
        "engines": ["llama"], "resident_bytes": 1, "note": "", "files": [{
            "role": "weights", "repo": "incoai/Qwen4-35B-A3B-DFlash2", "revision": "c57d1bbcaafd9d1f76926faeec721d46328d4272",
            "path": "config.json", "bytes": 2072, "sha256": "62812584d0cb5a1824a8141d7996cd546a97df952fe785a8e6e0c07e96a0801f"}]}]});
    let catalogue = Catalogue::parse(&catalogue.to_string()).unwrap();
    let (_controller, mut control) = control();
    let paths = Downloader::new(dir.path())
        .unwrap()
        .fetch(
            &catalogue.models[0],
            LLAMA,
            &mut control,
            &watch::channel(Progress::default()).0,
        )
        .await
        .unwrap();
    assert_eq!(fs::metadata(paths.weights).unwrap().len(), 2072);
}
