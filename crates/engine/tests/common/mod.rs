//! A tiny HTTP server on a UNIX socket that controls every byte it sends.
#![allow(dead_code)] // Each test file uses a different part.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    sync::watch,
    task::JoinHandle,
};

#[derive(Clone, Debug, Default)]
pub struct Seen {
    /// Method and path.
    pub line: String,
    /// Lower-case header block.
    pub headers: String,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(": "))
    }
    pub fn offset(&self) -> usize {
        self.header("range").map_or(0, |r| {
            r.trim_start_matches("bytes=")
                .trim_end_matches('-')
                .parse()
                .unwrap()
        })
    }
}

pub enum Act {
    Send(Vec<u8>),
    Sleep(Duration),
    /// Keep the connection open and send nothing more.
    Hang,
}

type Handler = dyn Fn(usize, &Seen) -> Vec<Act> + Send + Sync;

pub struct Fake {
    pub socket: PathBuf,
    pub seen: Arc<Mutex<Vec<Seen>>>,
    /// Connections the client closed while the server was still busy with them.
    pub hung_up: watch::Receiver<usize>,
    task: JoinHandle<()>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Fake {
    /// `handler` gets the number of the request, from 0, and the request.
    pub fn start(
        dir: &Path,
        handler: impl Fn(usize, &Seen) -> Vec<Act> + Send + Sync + 'static,
    ) -> Self {
        let socket = dir.join("fake.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (hung_up_tx, hung_up) = watch::channel(0);
        let (log, handler, hung_up_tx) = (
            seen.clone(),
            Arc::<Handler>::from(Box::new(handler) as Box<Handler>),
            Arc::new(hung_up_tx),
        );
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(
                    stream,
                    log.clone(),
                    handler.clone(),
                    hung_up_tx.clone(),
                ));
            }
        });
        Self {
            socket,
            seen,
            hung_up,
            task,
        }
    }

    pub fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

async fn serve(
    mut stream: UnixStream,
    log: Arc<Mutex<Vec<Seen>>>,
    handler: Arc<Handler>,
    hung_up: Arc<watch::Sender<usize>>,
) {
    let Some(request) = read_request(&mut stream).await else {
        return;
    };
    let number = {
        let mut log = log.lock().unwrap();
        log.push(request.clone());
        log.len() - 1
    };
    let (mut read, mut write) = stream.split();
    let script = async {
        for act in handler(number, &request) {
            match act {
                Act::Send(bytes) => write.write_all(&bytes).await?,
                Act::Sleep(time) => tokio::time::sleep(time).await,
                Act::Hang => std::future::pending().await,
            }
        }
        std::io::Result::Ok(())
    };
    let mut byte = [0];
    // A client that hangs up shows as an end of input or as a failed write, whichever comes first.
    let finished = tokio::select! {
        result = script => result.is_ok(),
        _ = read.read(&mut byte) => false,
    };
    if !finished {
        hung_up.send_modify(|n| *n += 1);
    }
}

async fn read_request(stream: &mut UnixStream) -> Option<Seen> {
    let mut raw = Vec::new();
    let head = loop {
        if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if stream.read_buf(&mut raw).await.ok()? == 0 {
            return None;
        }
    };
    let text = String::from_utf8(raw[..head].to_vec()).unwrap();
    let (line, headers) = text.split_once("\r\n").unwrap();
    let mut seen = Seen {
        line: line.trim_end_matches(" HTTP/1.1").into(),
        headers: headers.to_lowercase().replace("\r\n", "\n"),
        body: raw[head + 4..].to_vec(),
    };
    let length: usize = seen
        .header("content-length")
        .map_or(0, |l| l.parse().unwrap());
    while seen.body.len() < length {
        if stream.read_buf(&mut seen.body).await.ok()? == 0 {
            return None;
        }
    }
    Some(seen)
}

pub fn response(status: &str, headers: &[(&str, String)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nconnection: close\r\n");
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("\r\n");
    [out.as_bytes(), body].concat()
}

pub fn json(status: &str, body: &str) -> Vec<Act> {
    vec![Act::Send(response(
        status,
        &[("content-length", body.len().to_string())],
        body.as_bytes(),
    ))]
}

/// The head of a streamed reply. The body ends when the connection closes.
pub fn stream_head() -> Vec<u8> {
    response(
        "200 OK",
        &[
            ("content-type", "text/event-stream".into()),
            ("transfer-encoding", "chunked".into()),
        ],
        b"",
    )
}

pub fn chunk(data: &[u8]) -> Vec<u8> {
    [format!("{:x}\r\n", data.len()).as_bytes(), data, b"\r\n"].concat()
}

pub fn delta(text: &str) -> String {
    format!(
        "data: {}\n\n",
        serde_json::json!({"choices": [{"index": 0, "delta": {"content": text}, "finish_reason": null}]})
    )
}

pub fn finish(reason: &str) -> String {
    format!(
        "data: {}\n\n",
        serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": reason}]})
    )
}

pub const USAGE: &str = "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":7,\"prompt_tokens_details\":{\"cached_tokens\":64}}}\n\ndata: [DONE]\n\n";
