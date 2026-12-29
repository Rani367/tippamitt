//! The whole way from the command line and over HTTP, with a small stand-in for the engine.

use contract::{ModelError, Planner, Request, Speaker};
use engine::EngineKind;
use evals::{
    planner::Script,
    run::{Options, attempt},
    server::{Address, Server},
    sim::Sim,
    tasks,
};
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command, sync::Arc};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::{TcpListener, UnixListener},
};

/// Answers one request the way an OpenAI-compatible server does.
async fn serve(stream: impl AsyncRead + AsyncWrite + Unpin, planner: Arc<dyn Planner>) {
    let mut stream = BufReader::new(stream);
    let (mut line, mut length, mut first) = (String::new(), 0, String::new());
    while stream.read_line(&mut line).await.is_ok_and(|n| n > 2) {
        if first.is_empty() {
            first.clone_from(&line);
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap();
        }
        line.clear();
    }
    let mut out = String::from("HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n");
    if first.starts_with("POST /v1/chat/completions ") {
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.unwrap();
        let reply = planner.run(request(&body), &|_| {}).await.unwrap();
        for piece in reply.text.as_bytes().chunks(40) {
            let piece = std::str::from_utf8(piece).unwrap();
            let chunk = json!({"choices": [{"delta": {"content": piece}}]});
            out.push_str(&format!("data: {chunk}\n\n"));
        }
        let usage = json!({"choices": [], "usage": {
            "prompt_tokens": 1000, "completion_tokens": 20, "prompt_tokens_details": {"cached_tokens": 900}
        }});
        out.push_str(&format!("data: {usage}\n\ndata: [DONE]\n\n"));
    }
    stream.write_all(out.as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
}

fn request(body: &[u8]) -> Request {
    let v: Value = serde_json::from_slice(body).unwrap();
    let messages = v["messages"].as_array().unwrap().iter().map(|m| {
        let parts = m["content"].as_array();
        let text = parts.map_or(&m["content"], |p| &p[p.len() - 1]["text"]);
        contract::Message {
            speaker: match m["role"].as_str().unwrap() {
                "system" => Speaker::System,
                "assistant" => Speaker::Assistant,
                _ => Speaker::User,
            },
            text: text.as_str().unwrap().into(),
            image_png: parts.map(|_| Vec::new()),
        }
    });
    Request {
        messages: messages.collect(),
        schema: v["response_format"]["json_schema"].get("schema").cloned(),
        max_tokens: 100,
        think: false,
        prefill_only: v["max_tokens"] == 1,
    }
}

fn quick() -> Options {
    Options {
        real_time: false,
        ..Options::default()
    }
}

async fn solve(name: &str, listen: impl AsyncFnOnce(Arc<dyn Planner>) -> Address) {
    let task = tasks::select(name).unwrap()[0];
    let sim = Arc::new(Sim::new(task.mac(), quick().latency()));
    let planner = Arc::new(Script::planner(task.route.to_vec(), sim.clone()));
    let address = listen(planner).await;
    let server = Server::connect(address, EngineKind::Splash, "m", "key").unwrap();
    assert_eq!(server.is_up().await, Ok(200));
    let client = Arc::new(server.client.clone());
    let r = attempt(task, 0, sim, client, quick()).await.unwrap();
    assert!(r.success, "{r:#?}");
    let calls = u64::from(r.turns + r.looks + r.checks);
    assert!(calls > 1 && r.prompt_tokens >= 1000 * calls, "{r:#?}");
    assert!(r.cached_tokens * 10 == r.prompt_tokens * 9, "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_is_solved_over_tcp() {
    solve("reply-dana", async |planner| {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((s, _)) = listener.accept().await {
                tokio::spawn(serve(s, planner.clone()));
            }
        });
        Address::Tcp(address)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_with_pictures_is_solved_over_a_unix_socket() {
    let path = folder("socket").join("engine.sock");
    let at = path.clone();
    solve("recolour", async |planner| {
        let listener = UnixListener::bind(&at).unwrap();
        tokio::spawn(async move {
            while let Ok((s, _)) = listener.accept().await {
                tokio::spawn(serve(s, planner.clone()));
            }
        });
        Address::Socket(at)
    })
    .await;
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn hanging_up_reaches_the_server() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = Address::Tcp(listener.local_addr().unwrap());
    let server = Server::connect(address, EngineKind::Splash, "m", "key").unwrap();
    let client = server.client.clone();
    let asking = tokio::spawn(async move { client.quick(hyper::Method::GET, "/v1/models").await });
    let (mut stream, _) = listener.accept().await.unwrap();
    asking.abort();
    let mut rest = Vec::new();
    let end = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        stream.read_to_end(&mut rest),
    );
    assert!(
        end.await.is_ok(),
        "the connection closes when the harness hangs up"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_is_not_there_is_an_error_and_not_a_failed_task() {
    let nowhere = Address::Socket(folder("nowhere").join("none.sock"));
    let server = Server::connect(nowhere, EngineKind::Splash, "m", "key").unwrap();
    assert_eq!(server.is_up().await, Err(ModelError::NotReady));
}

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("evals-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn the_command_line_runs_resumes_and_compares() {
    let out = folder("cli");
    let evals = |args: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_evals"))
            .args(args.split(' '))
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&result.stdout).into_owned();
        let errors = String::from_utf8_lossy(&result.stderr).into_owned();
        (result.status.success(), text + &errors)
    };
    let lines = |label: &str| {
        let text = std::fs::read_to_string(out.join(format!("{label}.jsonl"))).unwrap();
        text.lines().count()
    };
    let some = "--tasks multiply,dark-mode,send-approved";
    let (ok, text) = evals(&format!("run --label good --planner reference {some}"));
    assert!(ok && text.contains("success 3 of 3"), "{text}");
    // Twice each now, of which the first half is there already.
    let (ok, text) = evals(&format!(
        "run --label good --planner reference {some} --repeat 2"
    ));
    assert!(ok && text.contains("3 results are already there"), "{text}");
    assert!(text.contains("success 6 of 6"), "{text}");
    assert_eq!(lines("good"), 7);
    let (ok, text) = evals("run --label good --planner idle");
    assert!(!ok && text.contains("other settings"), "{text}");

    let (ok, text) = evals(&format!("run --label bad --planner idle {some}"));
    assert!(ok && text.contains("success 0 of 3"), "{text}");
    let (ok, text) = evals("compare good bad");
    assert!(ok && text.contains("only A 3, only B 0"), "{text}");
    let (ok, text) = evals("summary bad");
    assert!(
        ok && text.contains("claims of success 0, false 0"),
        "{text}"
    );

    let (ok, text) = evals("run --label late --planner reference --minutes 0");
    assert!(ok && text.contains("the time is up"), "{text}");
    let (ok, text) = evals("run --label far --tcp 192.0.2.1:80");
    assert!(!ok && text.contains("not on this computer"), "{text}");
    std::fs::remove_dir_all(out).unwrap();
}
