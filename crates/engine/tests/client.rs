mod common;

use common::*;
use contract::{Message, ModelError, Planner, Request, Speaker};
use engine::{Client, EngineKind, client::Timeouts};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tempfile::tempdir;

const QUICK: Timeouts = Timeouts {
    quick: Duration::from_millis(300),
    stall: Duration::from_millis(300),
    total: Duration::from_secs(5),
};

fn client(fake: &Fake) -> Client {
    Client::new(
        EngineKind::Splash,
        fake.socket.clone(),
        "key-1".into(),
        "m".into(),
        QUICK,
    )
}

fn request() -> Request {
    Request {
        messages: vec![Message {
            speaker: Speaker::User,
            text: "hi".into(),
            image_png: None,
        }],
        schema: Some(serde_json::json!({"type": "object"})),
        max_tokens: 50,
        think: false,
        prefill_only: false,
    }
}

/// Run one request against a fixed script of server actions.
async fn run(
    script: impl Fn() -> Vec<Act> + Send + Sync + 'static,
) -> (Result<contract::Reply, ModelError>, String) {
    let dir = tempdir().unwrap();
    let fake = Fake::start(dir.path(), move |_, _| script());
    let heard = Mutex::new(String::new());
    let reply = client(&fake)
        .run(request(), &|t| heard.lock().unwrap().push_str(t))
        .await;
    (reply, heard.into_inner().unwrap())
}

#[tokio::test]
async fn a_stream_cut_at_every_byte_gives_the_same_reply() {
    let text = "{\"say\":\"d\u{e9}j\u{e0} \u{1f600}\"}";
    let (a, b) = text.split_at(9);
    let events = format!(
        ": keep-alive\r\n\r\n{}{}{}{USAGE}",
        delta(a),
        delta(b),
        finish("stop")
    )
    .into_bytes();
    let dir = tempdir().unwrap();
    let stream = events.clone();
    let fake = Fake::start(dir.path(), move |n, _| {
        // The last run sends every byte on its own.
        let parts: Vec<&[u8]> = if n < stream.len() {
            vec![&stream[..n], &stream[n..]]
        } else {
            stream.chunks(1).collect()
        };
        let mut acts = vec![Act::Send(stream_head())];
        for part in parts.into_iter().filter(|p| !p.is_empty()) {
            acts.push(Act::Send(chunk(part)));
            acts.push(Act::Sleep(Duration::from_micros(200)));
        }
        acts.push(Act::Send(b"0\r\n\r\n".to_vec()));
        acts
    });
    let client = client(&fake);
    for cut in 0..=events.len() {
        let heard = Mutex::new(String::new());
        let reply = client
            .run(request(), &|t| heard.lock().unwrap().push_str(t))
            .await
            .unwrap_or_else(|e| panic!("cut at {cut}: {e}"));
        assert_eq!(reply.text, text, "cut at {cut}");
        assert_eq!(heard.into_inner().unwrap(), text);
        let t = reply.timing;
        assert_eq!(
            (t.prompt_tokens, t.cached_tokens, t.output_tokens),
            (100, 64, 7)
        );
        assert!(t.first_token_ms > 0.0 && t.first_token_ms <= t.total_ms);
    }
    let seen = &fake.requests()[0];
    assert_eq!(seen.line, "POST /v1/chat/completions");
    assert_eq!(seen.header("authorization"), Some("bearer key-1"));
    assert_eq!(seen.header("host"), Some("localhost"));
}

#[tokio::test]
async fn dropping_a_request_hangs_up_on_the_engine() {
    let dir = tempdir().unwrap();
    let fake = Fake::start(dir.path(), |n, _| {
        if n == 0 {
            vec![
                Act::Send([stream_head(), chunk(delta("a").as_bytes())].concat()),
                Act::Hang,
            ]
        } else {
            vec![Act::Hang]
        }
    });
    let client = client(&fake);
    let mut hung_up = fake.hung_up.clone();
    for expected in 1..=2 {
        // First while text is arriving, then while the engine is still reading the prompt.
        let request = client.run(request(), &|_| {});
        assert!(
            tokio::time::timeout(Duration::from_millis(100), request)
                .await
                .is_err()
        );
        tokio::time::timeout(Duration::from_secs(1), hung_up.wait_for(|n| *n == expected))
            .await
            .expect("the connection stayed open")
            .unwrap();
    }
}

#[tokio::test]
async fn an_engine_that_dies_mid_reply_is_a_crash_and_keeps_no_half_answer() {
    let (reply, heard) = run(|| {
        vec![Act::Send(
            [stream_head(), chunk(delta("{\"say\":").as_bytes())].concat(),
        )]
    })
    .await;
    assert!(matches!(reply, Err(ModelError::Crashed(_))), "{reply:?}");
    assert_eq!(heard, "{\"say\":");
    // It closes the connection cleanly, but without finishing the reply.
    let (reply, _) = run(|| {
        vec![Act::Send(
            [
                stream_head(),
                chunk(delta("x").as_bytes()),
                b"0\r\n\r\n".to_vec(),
            ]
            .concat(),
        )]
    })
    .await;
    assert!(matches!(reply, Err(ModelError::Crashed(_))), "{reply:?}");
    // It dies before answering at all.
    let (reply, _) = run(Vec::new).await;
    assert!(matches!(reply, Err(ModelError::Crashed(_))), "{reply:?}");
}

#[tokio::test]
async fn malformed_and_error_events_are_reported() {
    let with = |event: &'static str| {
        run(move || {
            vec![
                Act::Send([stream_head(), chunk(event.as_bytes())].concat()),
                Act::Hang,
            ]
        })
    };
    assert!(matches!(
        with("data: {not json\n\n").await.0,
        Err(ModelError::Crashed(_))
    ));
    assert!(matches!(
        with("data: \n\n").await.0,
        Err(ModelError::Crashed(_))
    ));
    assert_eq!(with("data: {\"error\":{\"message\":\"context too long\",\"type\":\"invalid_request_error\"}}\n\n").await.0, Err(ModelError::Rejected("context too long".into())));
    assert_eq!(
        with("data: {\"error\":{\"message\":\"engine lost\",\"type\":\"server_error\"}}\n\n")
            .await
            .0,
        Err(ModelError::Crashed("engine lost".into()))
    );
}

#[tokio::test]
async fn silence_times_out_at_every_stage() {
    let started = Instant::now();
    assert_eq!(run(|| vec![Act::Hang]).await.0, Err(ModelError::Timeout));
    assert_eq!(
        run(|| vec![
            Act::Send([stream_head(), chunk(delta("a").as_bytes())].concat()),
            Act::Hang
        ])
        .await
        .0,
        Err(ModelError::Timeout)
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    // Steady keep-alives are not silence, but the total limit still holds.
    let dir = tempdir().unwrap();
    let fake = Fake::start(dir.path(), |_, _| {
        let mut acts = vec![Act::Send(stream_head())];
        acts.extend((0..100).flat_map(|_| {
            [
                Act::Send(chunk(b": ping\n\n")),
                Act::Sleep(Duration::from_millis(50)),
            ]
        }));
        acts
    });
    let client = Client::new(
        EngineKind::Splash,
        fake.socket.clone(),
        String::new(),
        "m".into(),
        Timeouts {
            total: Duration::from_millis(600),
            ..QUICK
        },
    );
    let started = Instant::now();
    assert_eq!(
        client.run(request(), &|_| {}).await,
        Err(ModelError::Timeout)
    );
    assert!(started.elapsed() >= Duration::from_millis(600));
}

#[tokio::test]
async fn llama_server_may_read_a_long_prompt_in_silence() {
    // It sends not even its headers before the first token, and M1 and M2 Macs need minutes for a long prompt.
    let slow = || {
        let answer = format!("{}{}{USAGE}", delta("ok"), finish("stop"));
        vec![
            Act::Sleep(QUICK.stall * 2),
            Act::Send(
                [
                    stream_head(),
                    chunk(answer.as_bytes()),
                    b"0\r\n\r\n".to_vec(),
                ]
                .concat(),
            ),
        ]
    };
    let dir = tempdir().unwrap();
    let fake = Fake::start(dir.path(), move |_, _| slow());
    let ask = |engine, total| {
        let timeouts = Timeouts { total, ..QUICK };
        let client = Client::new(
            engine,
            fake.socket.clone(),
            String::new(),
            "m".into(),
            timeouts,
        );
        async move { client.run(request(), &|_| {}).await }
    };
    let reply = ask(EngineKind::Llama, QUICK.total).await;
    assert_eq!(reply.map(|r| r.text), Ok("ok".into()));
    assert_eq!(
        ask(EngineKind::Llama, QUICK.stall).await,
        Err(ModelError::Timeout),
        "but not for ever"
    );
    assert_eq!(
        ask(EngineKind::Splash, QUICK.total).await,
        Err(ModelError::Timeout),
        "Splash sends a keep-alive every two seconds, so its silence means trouble"
    );
}

#[tokio::test]
async fn http_errors_keep_their_meaning() {
    assert_eq!(
        run(|| json("503 Service Unavailable", "{}")).await.0,
        Err(ModelError::NotReady)
    );
    assert_eq!(
        run(|| json("400 Bad Request", r#"{"error":{"message":"bad schema"}}"#))
            .await
            .0,
        Err(ModelError::Rejected("bad schema".into()))
    );
    let gone = Client::new(
        EngineKind::Llama,
        "/nonexistent/e.sock".into(),
        String::new(),
        "m".into(),
        QUICK,
    );
    assert_eq!(
        gone.run(request(), &|_| {}).await,
        Err(ModelError::NotReady)
    );
}

#[tokio::test]
async fn a_reply_that_ran_out_of_tokens_is_told_apart_from_a_failure() {
    let script = || {
        vec![Act::Send(
            [
                stream_head(),
                chunk(format!("{}{}{USAGE}", delta("{\"say\":\"hal"), finish("length")).as_bytes()),
                b"0\r\n\r\n".to_vec(),
            ]
            .concat(),
        )]
    };
    // The harness has already run the steps that were complete, so everything that arrived must have been passed on.
    // Any other error would end the person's task as "the model stopped working".
    let (reply, heard) = run(script).await;
    assert_eq!(reply, Err(ModelError::Truncated { max_tokens: 50 }));
    assert_eq!(heard, "{\"say\":\"hal");

    // Prefill always stops at its one token, and says nothing.
    let dir = tempdir().unwrap();
    let fake = Fake::start(dir.path(), move |_, _| script());
    let warm = Request {
        prefill_only: true,
        ..request()
    };
    let reply = client(&fake)
        .run(warm, &|t| panic!("prefill spoke: {t}"))
        .await
        .unwrap();
    assert_eq!((reply.text.as_str(), reply.timing.cached_tokens), ("", 64));
    let body: serde_json::Value = serde_json::from_slice(&fake.requests()[0].body).unwrap();
    assert_eq!(body["max_tokens"], 1);
}
