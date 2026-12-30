//! The fake engine is a shell script. It "opens its socket" by linking to a fake HTTP server in this test.

mod common;

use common::*;
use contract::{Message, ModelError, Planner, Request, Speaker};
use engine::{
    Catalogue, Engine, EngineError, EngineKind, Hardware, ModelPaths, Setup, Status,
    hardware::GIB,
    launch::Folders,
    process::{
        Options, StartError,
        guard::{GUARD_FAILED, Order},
        record::{Identity, Reaped, Record, reap},
    },
    select::Programs,
};
use std::{
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const GUARD: &str = env!("CARGO_BIN_EXE_engine-guard");

struct Lab {
    dir: TempDir,
}

impl Lab {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// `ready` in the script links the engine's socket to the fake server.
    fn script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.path(name);
        let dir = self.dir.path().display();
        let socket = if name == "splash" {
            "run/splash.sock"
        } else {
            "run/llama.sock"
        };
        let text = format!(
            "#!/bin/sh\ncd '{dir}'\necho $$ >> {name}.pids\nready() {{ ln -s '{dir}/fake.sock' {socket}; }}\n{body}\n"
        );
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn pids(&self, name: &str) -> Vec<i32> {
        fs::read_to_string(self.path(&format!("{name}.pids")))
            .unwrap_or_default()
            .lines()
            .map(|l| l.parse().unwrap())
            .collect()
    }

    fn setup(&self, splash: Option<PathBuf>, llama: Option<PathBuf>) -> Setup {
        let model = ModelPaths {
            id: "local/x".into(),
            weights: "/m/x.gguf".into(),
            projector: Some("/m/p.gguf".into()),
            draft_dir: None,
            coordinate_max: 1000,
            engines: vec![EngineKind::Splash, EngineKind::Llama],
            resident_bytes: 1,
        };
        let hardware = Hardware {
            chip: "Apple M5".into(),
            generation: Some(5),
            memory_bytes: 32 * GIB,
            gpu_budget_bytes: 24 * GIB,
            macos: (27, 3),
            free_disk_bytes: GIB,
        };
        let folders = Folders {
            run: self.path("run"),
            data: self.path("data"),
            log: self.path("log/engine.log"),
        };
        let mut setup = Setup::new(
            Programs {
                guard: GUARD.into(),
                splash,
                llama,
            },
            folders,
            model,
            hardware,
            Catalogue::built_in().unwrap().profiles.remove(0),
        );
        setup.options = Options {
            grace: Duration::from_millis(300),
            backoff: vec![Duration::from_millis(20); 3],
            poll_ready: Duration::from_millis(10),
            check_health: Duration::from_millis(50),
            ..Default::default()
        };
        setup
    }
}

/// Healthy, and sees the red square of the self-test.
fn healthy(_: usize, seen: &Seen) -> Vec<Act> {
    if seen.line.starts_with("POST /v1/chat") {
        let body = format!("{}{}{USAGE}", delta("{\"colour\":\"red\"}"), finish("stop"));
        vec![Act::Send(
            [stream_head(), chunk(body.as_bytes()), b"0\r\n\r\n".to_vec()].concat(),
        )]
    } else {
        json("200 OK", "{\"status\":\"ok\"}")
    }
}

fn alive(pid: i32) -> bool {
    Identity::of(pid).is_some()
}

async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn request() -> Request {
    Request {
        messages: vec![Message {
            speaker: Speaker::User,
            text: "hi".into(),
            image_png: None,
        }],
        schema: None,
        max_tokens: 9,
        think: false,
        prefill_only: false,
    }
}

#[tokio::test]
async fn starts_answers_and_stops_without_leftovers() {
    let lab = Lab::new();
    let fake = Fake::start(lab.dir.path(), healthy);
    // `helper` stands for a process the engine starts itself.
    let splash = lab.script("splash", "printf %s \"$SPLASH_API_KEY\" > key; env > env; echo \"$@\" > args\nsleep 60 & echo $! > helper\nready\nwait");
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    assert_eq!(
        (engine.kind(), engine.fallback_reason()),
        (EngineKind::Splash, None)
    );
    assert_eq!(
        engine.run(request(), &|_| {}).await.unwrap().text,
        "{\"colour\":\"red\"}"
    );

    let key = fs::read_to_string(lab.path("key")).unwrap();
    assert_eq!(key.len(), 64);
    assert!(
        !fs::read_to_string(lab.path("args")).unwrap().contains(&key),
        "every process can read arguments"
    );
    // Cargo sets its own variables for this test. They stand for anything in the person's shell.
    assert!(
        !fs::read_to_string(lab.path("env"))
            .unwrap()
            .contains("CARGO"),
        "the app's environment must not configure the engine"
    );
    let bearer = format!("bearer {key}");
    assert!(
        fake.requests()
            .iter()
            .all(|r| r.header("authorization") == Some(&bearer))
    );
    let self_test: serde_json::Value = serde_json::from_slice(
        &fake
            .requests()
            .iter()
            .find(|r| r.line.starts_with("POST"))
            .unwrap()
            .body,
    )
    .unwrap();
    assert!(
        self_test["messages"][0]["content"][0]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png")
    );
    assert_eq!(
        fs::metadata(lab.path("run")).unwrap().permissions().mode() & 0o777,
        0o700
    );

    let helper: i32 = fs::read_to_string(lab.path("helper"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let leader = lab.pids("splash")[0];
    assert!(alive(helper) && alive(leader));
    assert_eq!(engine.stop().await, Status::Stopped);
    eventually("the engine and its helper end", || {
        !alive(leader) && !alive(helper)
    })
    .await;
    assert!(!lab.path("run/engine.json").exists());
}

#[tokio::test]
async fn an_engine_that_ignores_sigterm_is_killed() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script(
        "splash",
        "trap 'echo asked >> asked' TERM\nready\nwhile :; do sleep 0.05; done",
    );
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    let started = Instant::now();
    assert_eq!(engine.stop().await, Status::Stopped);
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "it gets its grace period first"
    );
    assert_eq!(
        fs::read_to_string(lab.path("asked")).unwrap(),
        "asked\n",
        "and is asked exactly once"
    );
    assert!(!alive(lab.pids("splash")[0]));
}

#[tokio::test]
async fn a_crash_is_reported_then_restarted_with_a_new_key() {
    let lab = Lab::new();
    let fake = Fake::start(lab.dir.path(), |n, seen| {
        // The second chat request dies half way, like an engine that was killed.
        if seen.line.starts_with("POST") && n > 0 && seen.body.windows(4).any(|w| w == b"\"hi\"") {
            vec![Act::Send(
                [stream_head(), chunk(delta("half").as_bytes())].concat(),
            )]
        } else {
            healthy(n, seen)
        }
    });
    let splash = lab.script(
        "splash",
        "ready\nwhile [ ! -e crash ]; do sleep 0.02; done\nrm crash\nexit 7",
    );
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    let mut status = engine.status();
    assert!(matches!(
        engine.run(request(), &|_| {}).await,
        Err(ModelError::Crashed(_))
    ));
    fs::write(lab.path("crash"), "").unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        status
            .wait_for(|s| matches!(s, Status::Restarting { attempt: 1 }))
            .await
            .unwrap();
        status.wait_for(|s| *s == Status::Ready).await.unwrap();
    })
    .await
    .unwrap();
    assert_eq!(lab.pids("splash").len(), 2);
    let keys: std::collections::HashSet<_> = fake
        .requests()
        .iter()
        .map(|r| r.header("authorization").unwrap().to_owned())
        .collect();
    assert_eq!(keys.len(), 2);
    engine.stop().await;
}

#[tokio::test]
async fn restarts_stop_after_repeated_failures_or_when_the_engine_gives_up() {
    // Dies at once after the first good start.
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let llama = lab.script("llama", "[ -e once ] && { echo 'no memory left' >&2; exit 3; }\ntouch once; ready\nwhile [ ! -e crash ]; do sleep 0.02; done");
    let engine = Engine::start(lab.setup(None, Some(llama))).await.unwrap();
    fs::write(lab.path("crash"), "").unwrap();
    let mut status = engine.status();
    let failed = tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|s| matches!(s, Status::Failed { .. })),
    )
    .await
    .unwrap()
    .unwrap()
    .clone();
    assert!(
        matches!(&failed, Status::Failed { reason } if reason.contains("no memory left")),
        "{failed:?}"
    );
    assert_eq!(lab.pids("llama").len(), 4, "one start and three retries");
    assert_eq!(
        engine.run(request(), &|_| {}).await,
        Err(ModelError::NotReady)
    );
    assert_eq!(engine.stop().await, failed);

    // 69 is how Splash says that restarting does not help.
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script(
        "splash",
        "ready\nwhile [ ! -e crash ]; do sleep 0.02; done\nexit 69",
    );
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    fs::write(lab.path("crash"), "").unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        engine
            .status()
            .wait_for(|s| matches!(s, Status::Failed { .. })),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(lab.pids("splash").len(), 1);
}

#[tokio::test]
async fn a_failed_self_test_falls_back_to_the_other_engine() {
    let lab = Lab::new();
    let fake = Fake::start(lab.dir.path(), |n, seen| {
        let first_chat = seen.line.starts_with("POST") && n < 2;
        if first_chat {
            vec![Act::Send(
                [
                    stream_head(),
                    chunk(
                        format!(
                            "{}{}{USAGE}",
                            delta("{\"colour\":\"blue\"}"),
                            finish("stop")
                        )
                        .as_bytes(),
                    ),
                    b"0\r\n\r\n".to_vec(),
                ]
                .concat(),
            )]
        } else {
            healthy(n, seen)
        }
    });
    let splash = lab.script("splash", "ready\nexec sleep 60");
    // The first engine must be gone before the second loads its weights.
    let llama = lab.script(
        "llama",
        "kill -0 $(cat splash.pids) 2>/dev/null && touch overlap\nready\nexec sleep 60",
    );
    let engine = Engine::start(lab.setup(Some(splash), Some(llama)))
        .await
        .unwrap();
    assert_eq!(engine.kind(), EngineKind::Llama);
    assert!(
        engine
            .fallback_reason()
            .unwrap()
            .contains("blue instead of red")
    );
    assert!(!lab.path("overlap").exists());
    drop(fake);
    engine.stop().await;
}

#[tokio::test]
async fn start_errors_say_what_went_wrong() {
    let lab = Lab::new();
    assert!(matches!(
        Engine::start(lab.setup(None, None)).await,
        Err(EngineError::NoneInstalled)
    ));

    let splash = lab.script(
        "splash",
        "echo 'cannot prepare model: not a GGUF file' >&2; exit 1",
    );
    let llama = lab.script("llama", "exec sleep 60");
    let mut setup = lab.setup(Some(splash), Some(llama));
    setup.programs.llama = Some("/nonexistent/llama-server".into());
    let Err(EngineError::AllFailed(text)) = Engine::start(setup).await else {
        panic!("it started")
    };
    assert!(
        text.contains("not a GGUF file") && text.contains("cannot start the engine"),
        "{text}"
    );
}

/// Answers everything until `hung` exists in the lab, and then only takes connections.
fn healthy_until_hung(dir: PathBuf) -> impl Fn(usize, &Seen) -> Vec<Act> + Send + Sync {
    move |n, seen| {
        if dir.join("hung").exists() {
            vec![Act::Hang]
        } else {
            healthy(n, seen)
        }
    }
}

async fn until(engine: &Engine, what: &str, test: impl Fn(&Status) -> bool) {
    let mut status = engine.status();
    let waited = tokio::time::timeout(Duration::from_secs(5), status.wait_for(|s| test(s))).await;
    if !matches!(waited, Ok(Ok(_))) {
        panic!("never happened: {what}, now {:?}", engine.status().borrow());
    }
}

#[tokio::test]
async fn an_engine_that_stops_answering_is_replaced() {
    for name in ["llama", "splash"] {
        let lab = Lab::new();
        let _fake = Fake::start(
            lab.dir.path(),
            healthy_until_hung(lab.dir.path().to_owned()),
        );
        // A new start clears the hang.
        let program = lab.script(name, "rm -f hung\nready\nexec sleep 60");
        let mut setup = if name == "llama" {
            lab.setup(None, Some(program))
        } else {
            lab.setup(Some(program), None)
        };
        setup.options.timeouts.quick = Duration::from_millis(100);
        let engine = Engine::start(setup).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(lab.pids(name).len(), 1, "a healthy engine is left alone");
        fs::write(lab.path("hung"), "").unwrap();
        until(&engine, "a restart", |s| {
            matches!(s, Status::Restarting { .. })
        })
        .await;
        until(&engine, "the new engine", |s| *s == Status::Ready).await;
        let pids = lab.pids(name);
        assert_eq!(pids.len(), 2, "{name}");
        assert!(!alive(pids[0]), "the hung one still holds its memory");
        assert!(engine.run(request(), &|_| {}).await.is_ok());
        engine.stop().await;
    }
}

#[tokio::test]
async fn an_engine_that_is_busy_loading_is_not_hung() {
    let lab = Lab::new();
    // Both engines answer 503 while they load the weights again after an idle time.
    let fake = Fake::start(lab.dir.path(), |n, seen| {
        if seen.line == "GET /health" && n > 4 {
            json("503 Service Unavailable", "{\"status\":\"loading\"}")
        } else {
            healthy(n, seen)
        }
    });
    let llama = lab.script("llama", "ready\nexec sleep 60");
    let engine = Engine::start(lab.setup(None, Some(llama))).await.unwrap();
    let enough = Instant::now() + Duration::from_secs(5);
    while fake.requests().len() < 15 {
        assert!(Instant::now() < enough, "no health checks");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*engine.status().borrow(), Status::Ready);
    assert_eq!(lab.pids("llama").len(), 1);
    engine.stop().await;
}

#[tokio::test]
async fn the_other_engine_takes_over_when_the_first_gives_up() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    // 69 is how Splash says that restarting does not help.
    let splash = lab.script(
        "splash",
        "ready\nwhile [ ! -e crash ]; do sleep 0.02; done\nexit 69",
    );
    let llama = lab.script(
        "llama",
        "kill -0 $(cat splash.pids) 2>/dev/null && touch overlap\nready\nexec sleep 60",
    );
    let engine = Engine::start(lab.setup(Some(splash), Some(llama)))
        .await
        .unwrap();
    assert_eq!(engine.kind(), EngineKind::Splash);
    // Seen by a session that holds the engine as its planner for a long time.
    let mut seen = engine.status();
    fs::write(lab.path("crash"), "").unwrap();
    let next = seen
        .wait_for(|s| *s != Status::Ready)
        .await
        .unwrap()
        .clone();
    assert!(
        matches!(next, Status::Restarting { .. }),
        "not {next:?}: another engine is on its way"
    );
    until(&engine, "the other engine", |s| *s == Status::Ready).await;
    assert_eq!(engine.kind(), EngineKind::Llama);
    let why = engine.fallback_reason().unwrap();
    assert!(why.contains("Splash") && why.contains("69"), "{why}");
    assert!(!lab.path("overlap").exists(), "one at a time");
    assert_eq!(
        engine.run(request(), &|_| {}).await.unwrap().text,
        "{\"colour\":\"red\"}"
    );
    assert_eq!(engine.stop().await, Status::Stopped);
    assert!(!alive(lab.pids("llama")[0]));
}

#[tokio::test]
async fn when_no_engine_is_left_the_failure_names_both() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script(
        "splash",
        "ready\nwhile [ ! -e crash ]; do sleep 0.02; done\nexit 69",
    );
    let llama = lab.script("llama", "echo 'no memory left' >&2; exit 3");
    let engine = Engine::start(lab.setup(Some(splash), Some(llama)))
        .await
        .unwrap();
    fs::write(lab.path("crash"), "").unwrap();
    until(&engine, "the end", |s| {
        matches!(s, Status::Failed { reason }
            if reason.contains("69") && reason.contains("no memory left"))
    })
    .await;
    assert_eq!(lab.pids("splash").len(), 1, "it is not tried again");
}

#[tokio::test]
async fn a_stop_while_the_other_engine_starts_leaves_nothing_running() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script(
        "splash",
        "ready\nwhile [ ! -e crash ]; do sleep 0.02; done\nexit 69",
    );
    // Never gets ready.
    let llama = lab.script("llama", "exec sleep 60");
    let engine = Engine::start(lab.setup(Some(splash), Some(llama)))
        .await
        .unwrap();
    fs::write(lab.path("crash"), "").unwrap();
    eventually("the other engine starts", || !lab.pids("llama").is_empty()).await;
    assert_eq!(engine.stop().await, Status::Stopped);
    assert!(!alive(lab.pids("llama")[0]));
}

#[tokio::test]
async fn an_unkillable_engine_is_never_replaced() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), |n, seen| {
        if seen.line == "GET /health" {
            json(
                "503 Service Unavailable",
                "{\"status\":\"engine_exit_overdue\"}",
            )
        } else {
            healthy(n, seen)
        }
    });
    let splash = lab.script("splash", "ready\nexec sleep 60");
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        engine.status().wait_for(|s| *s == Status::Stuck),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        engine.run(request(), &|_| {}).await,
        Err(ModelError::NotReady)
    );
    assert_eq!(engine.stop().await, Status::Stuck);
    assert_eq!(lab.pids("splash").len(), 1);
}

#[tokio::test]
async fn a_killed_guard_never_leads_to_two_engines() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script("splash", "echo $PPID >> guards\nready\nexec sleep 60");
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    let guards = fs::read_to_string(lab.path("guards")).unwrap();
    let killed = Command::new("/bin/kill")
        .args(["-9", guards.trim()])
        .status();
    assert!(killed.unwrap().success());
    eventually("a second engine starts", || lab.pids("splash").len() == 2).await;
    assert!(
        !alive(lab.pids("splash")[0]),
        "the first one still holds its memory"
    );
    engine.stop().await;
}

#[tokio::test]
async fn a_stop_while_waiting_to_restart_leaves_no_engine_behind() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script("splash", "echo $PPID >> guards\nready\nexec sleep 60");
    let mut setup = lab.setup(Some(splash), None);
    setup.options.backoff = vec![Duration::from_secs(30)];
    let engine = Engine::start(setup).await.unwrap();
    let guards = fs::read_to_string(lab.path("guards")).unwrap();
    // Without its guard, nothing would ever end the engine, not even the end of the app.
    let killed = Command::new("/bin/kill")
        .args(["-9", guards.trim()])
        .status();
    assert!(killed.unwrap().success());
    let mut status = engine.status();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|s| matches!(s, Status::Restarting { .. })),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(engine.stop().await, Status::Stopped);
    assert!(!alive(lab.pids("splash")[0]), "it still holds its memory");
}

#[tokio::test]
async fn a_second_start_in_the_same_app_leaves_the_first_engine_alone() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script("splash", "ready\nexec sleep 60");
    let engine = Engine::start(lab.setup(Some(splash.clone()), None))
        .await
        .unwrap();
    let second = Engine::start(lab.setup(Some(splash.clone()), None)).await;
    assert!(
        matches!(second, Err(EngineError::Start(StartError::InUse))),
        "two engines would take turns killing each other"
    );
    assert_eq!(lab.pids("splash").len(), 1);
    assert!(alive(lab.pids("splash")[0]));
    assert_eq!(*engine.status().borrow(), Status::Ready);

    // Swapping models drops one engine and starts the next at once. That has to wait, not fail.
    drop(engine);
    let engine = Engine::start(lab.setup(Some(splash), None)).await.unwrap();
    assert_eq!(lab.pids("splash").len(), 2);
    assert!(!alive(lab.pids("splash")[0]));
    engine.stop().await;
}

#[tokio::test]
async fn an_engine_in_use_by_a_session_can_be_stopped() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script("splash", "ready\nexec sleep 60");
    let engine = Arc::new(Engine::start(lab.setup(Some(splash), None)).await.unwrap());
    // `harness::World` holds the planner for as long as the session lives.
    let planner: Arc<dyn Planner> = engine.clone();
    assert_eq!(engine.stop().await, Status::Stopped);
    assert!(!alive(lab.pids("splash")[0]));
    assert_eq!(
        engine.stop().await,
        Status::Stopped,
        "stopping twice is fine"
    );
    assert_eq!(
        planner.run(request(), &|_| {}).await,
        Err(ModelError::NotReady)
    );
}

#[tokio::test]
async fn dropping_the_engine_stops_the_process() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script("splash", "ready\nexec sleep 60");
    drop(Engine::start(lab.setup(Some(splash), None)).await.unwrap());
    let pid = lab.pids("splash")[0];
    eventually("the engine ends", || !alive(pid)).await;
}

/// The app stops the engine whenever nobody needs it, and may change its mind in the middle of a start.
#[tokio::test]
async fn an_engine_that_comes_and_goes_leaves_nothing_behind() {
    let lab = Lab::new();
    let _fake = Fake::start(lab.dir.path(), healthy);
    let splash = lab.script(
        "splash",
        "[ -e slow ] && exec sleep 60\nready\nexec sleep 60",
    );
    let start = || Engine::start(lab.setup(Some(splash.clone()), None));
    for round in 1..=3 {
        let engine = start().await.unwrap();
        assert_eq!(engine.stop().await, Status::Stopped);
        assert_eq!(lab.pids("splash").len(), round);
        assert!(lab.pids("splash").iter().all(|pid| !alive(*pid)));
    }

    fs::write(lab.path("slow"), "").unwrap();
    tokio::select! {
        _ = start() => panic!("it never gets ready"),
        () = eventually("the start", || lab.pids("splash").len() == 4) => {}
    }
    fs::remove_file(lab.path("slow")).unwrap();
    // The one that nobody waits for is gone before the next one loads.
    let engine = start().await.unwrap();
    assert!(!alive(lab.pids("splash")[3]) && alive(lab.pids("splash")[4]));
    engine.stop().await;
    assert!(lab.pids("splash").iter().all(|pid| !alive(*pid)));
}

/// Run the guard for an "app" that is really a `sleep`, and return both once the engine is up.
fn guarded(lab: &Lab, engine: &Path) -> (std::process::Child, std::process::Child) {
    guarded_with(lab, engine, Duration::from_millis(200))
}

fn guarded_with(
    lab: &Lab,
    engine: &Path,
    grace: Duration,
) -> (std::process::Child, std::process::Child) {
    let app = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    let owner = Identity::of(app.id() as i32).unwrap();
    let order = Order {
        owner,
        record: lab.path("engine.json"),
        grace,
        program: engine.into(),
        args: vec![],
    };
    let guard = Command::new(GUARD)
        .args(order.to_args())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    (app, guard)
}

#[tokio::test]
async fn the_engine_dies_with_the_app() {
    let lab = Lab::new();
    let script = lab.script("splash", "sleep 60 & echo $! > helper\nwait");
    let (mut app, mut guard) = guarded(&lab, &script);
    eventually("the engine is recorded", || {
        lab.path("engine.json").exists() && lab.path("helper").exists()
    })
    .await;
    let helper: i32 = fs::read_to_string(lab.path("helper"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    app.kill().unwrap();
    app.wait().unwrap();
    eventually("the guard ends", || {
        guard.try_wait().is_ok_and(|s| s.is_some())
    })
    .await;
    eventually("everything ends", || {
        !alive(lab.pids("splash")[0]) && !alive(helper)
    })
    .await;
    assert!(!lab.path("engine.json").exists());

    // An app that is already gone gets no engine at all.
    let owner = Identity {
        pid: std::process::id() as i32,
        started_us: 1,
    };
    let order = Order {
        owner,
        record: lab.path("engine.json"),
        grace: Duration::ZERO,
        program: script.into(),
        args: vec![],
    };
    let status = Command::new(GUARD)
        .args(order.to_args())
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(GUARD_FAILED));
    assert_eq!(lab.pids("splash").len(), 1);
}

#[tokio::test]
async fn an_app_in_a_hurry_does_not_orphan_a_slow_engine() {
    let lab = Lab::new();
    let script = lab.script("splash", "trap '' TERM\nwhile :; do sleep 0.05; done");
    // Ten seconds to stop by itself, as in the real app.
    let (mut app, mut guard) = guarded_with(&lab, &script, Duration::from_secs(10));
    eventually("the engine runs and is recorded", || {
        lab.path("engine.json").exists() && !lab.pids("splash").is_empty()
    })
    .await;
    // At quit the app asks for a normal stop, then sends its children SIGTERM, and kills them a second later.
    drop(guard.stdin.take());
    tokio::time::sleep(Duration::from_millis(200)).await;
    let asked = Command::new("/bin/kill")
        .arg(guard.id().to_string())
        .status();
    assert!(asked.unwrap().success());
    tokio::time::sleep(Duration::from_millis(900)).await;
    let ended = guard.try_wait().unwrap().is_some();
    let _ = guard.kill();
    guard.wait().unwrap();
    let engine = lab.pids("splash")[0];
    let orphan = alive(engine);
    if orphan {
        let _ = Command::new("/bin/kill")
            .args(["-9", &engine.to_string()])
            .status();
    }
    app.kill().unwrap();
    app.wait().unwrap();
    assert!(
        ended && !orphan,
        "the engine outlived the app and its guard"
    );
}

#[tokio::test]
async fn a_guard_that_ends_late_keeps_the_record_of_the_next_engine() {
    let lab = Lab::new();
    let script = lab.script("splash", "exec sleep 60");
    let (mut app, mut guard) = guarded(&lab, &script);
    let path = lab.path("engine.json");
    eventually("the engine is recorded", || path.exists()).await;
    let newer = Record {
        engine: Identity::of(app.id() as i32).unwrap(),
        owner: Identity::current().unwrap(),
    };
    newer.write(&path).unwrap();
    drop(guard.stdin.take());
    guard.wait().unwrap();
    assert_eq!(
        Record::read(&path),
        Some(newer),
        "without it, the next engine could not be cleaned up after a crash"
    );
    app.kill().unwrap();
    app.wait().unwrap();
}

#[tokio::test]
async fn an_engine_left_behind_is_cleaned_up_but_never_a_stranger() {
    let lab = Lab::new();
    let script = lab.script("splash", "exec sleep 60");
    let (mut app, mut guard) = guarded(&lab, &script);
    let record = lab.path("engine.json");
    eventually("the engine runs and is recorded", || {
        record.exists() && !lab.pids("splash").is_empty()
    })
    .await;
    let pid = lab.pids("splash")[0];

    assert_eq!(
        reap(&record, Duration::from_secs(1)).await,
        Reaped::InUse,
        "its app is still running"
    );
    // Now both the guard and the app die without cleaning up.
    guard.kill().unwrap();
    guard.wait().unwrap();
    app.kill().unwrap();
    app.wait().unwrap();
    assert!(alive(pid));
    assert_eq!(reap(&record, Duration::from_secs(1)).await, Reaped::Stopped);
    assert!(!alive(pid) && !record.exists());

    // The pid now belongs to another program that started later.
    let mut stranger = Command::new("/bin/sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .unwrap();
    let now = Identity::of(stranger.id() as i32).unwrap();
    let gone = Identity {
        pid: 1,
        started_us: 1,
    };
    Record {
        engine: Identity {
            started_us: now.started_us - 1,
            ..now
        },
        owner: gone,
    }
    .write(&record)
    .unwrap();
    assert_eq!(reap(&record, Duration::from_secs(1)).await, Reaped::Nothing);
    assert!(stranger.try_wait().unwrap().is_none(), "it must survive");
    stranger.kill().unwrap();
    stranger.wait().unwrap();
}
