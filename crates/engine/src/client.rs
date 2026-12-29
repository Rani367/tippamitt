//! HTTP over a private UNIX socket. One connection per request, so that dropping a request closes its
//! connection, which is how both engines learn that they should stop generating.

use crate::{
    EngineKind,
    exchange::Exchange,
    sse::SseDecoder,
    wire::{self, Assembly},
};
use bytes::Bytes;
use contract::{BoxFuture, ModelError, Planner, Reply, Request, Timing};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method,
    header::{AUTHORIZATION, CONTENT_TYPE, HOST},
};
use hyper_util::rt::TokioIo;
use std::{
    fmt,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{net::UnixStream, time};

const MAX_ERROR_BODY: usize = 64 << 10;

#[derive(Clone, Copy, Debug)]
pub struct Timeouts {
    /// For small requests, such as health checks.
    pub quick: Duration,
    /// Longest silence. Does not apply to llama-server before its first token, because it reads the whole
    /// prompt, and perhaps loads the weights again, without a sign of life.
    pub stall: Duration,
    /// Longest whole request.
    pub total: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            quick: Duration::from_secs(5),
            stall: Duration::from_secs(60),
            total: Duration::from_secs(180),
        }
    }
}

/// Talks to one launch of one engine. Cheap to clone.
#[derive(Clone)]
pub struct Client(Arc<Inner>);

struct Inner {
    engine: EngineKind,
    socket: PathBuf,
    key: String,
    model: String,
    timeouts: Timeouts,
}

impl fmt::Debug for Client {
    /// Leaves out the key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("engine", &self.0.engine)
            .field("socket", &self.0.socket)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(
        engine: EngineKind,
        socket: PathBuf,
        key: String,
        model: String,
        timeouts: Timeouts,
    ) -> Self {
        Self(Arc::new(Inner {
            engine,
            socket,
            key,
            model,
            timeouts,
        }))
    }

    pub fn engine(&self) -> EngineKind {
        self.0.engine
    }

    /// Status and body of a small request.
    pub async fn quick(&self, method: Method, path: &str) -> Result<(u16, Bytes), ModelError> {
        let work = async {
            let mut exchange = self.send(method, path, Bytes::new()).await?;
            let status = exchange.response.status().as_u16();
            let body = Limited::new(exchange.response.body_mut(), MAX_ERROR_BODY)
                .collect()
                .await;
            Ok((
                status,
                body.map_err(|e| ModelError::Crashed(e.to_string()))?
                    .to_bytes(),
            ))
        };
        time::timeout(self.0.timeouts.quick, work)
            .await
            .map_err(|_| ModelError::Timeout)?
    }

    async fn send(&self, method: Method, path: &str, body: Bytes) -> Result<Exchange, ModelError> {
        let stream = UnixStream::connect(&self.0.socket)
            .await
            .map_err(|_| ModelError::NotReady)?;
        let request = hyper::Request::builder()
            .method(method)
            .uri(path)
            .header(HOST, "localhost")
            .header(AUTHORIZATION, format!("Bearer {}", self.0.key))
            .header(CONTENT_TYPE, "application/json")
            .body(Full::new(body))
            .map_err(|e| ModelError::Rejected(e.to_string()))?;
        Exchange::start(TokioIo::new(stream), request)
            .await
            .map_err(crashed)
    }

    async fn generate(
        &self,
        request: Request,
        on_text: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Reply, ModelError> {
        let started = Instant::now();
        let stall = self.0.timeouts.stall;
        let body = wire::request_body(&request, &self.0.model)?;
        let patience = match self.0.engine {
            EngineKind::Splash => stall,
            EngineKind::Llama => self.0.timeouts.total,
        };
        let mut exchange = time::timeout(
            patience,
            self.send(Method::POST, "/v1/chat/completions", body.into()),
        )
        .await
        .map_err(|_| ModelError::Timeout)??;
        let status = exchange.response.status().as_u16();
        // Borrowed, not moved out, so that the connection lives exactly as long as this function.
        let body = exchange.response.body_mut();
        if status != 200 {
            let detail = time::timeout(stall, Limited::new(body, MAX_ERROR_BODY).collect()).await;
            let detail = detail
                .ok()
                .and_then(Result::ok)
                .map(|b| b.to_bytes())
                .unwrap_or_default();
            return Err(wire::http_error(status, &detail));
        }

        let (mut decoder, mut events, mut reply) = (
            SseDecoder::default(),
            Vec::new(),
            Assembly::new(self.0.engine),
        );
        let mut first_token = None;
        while !reply.done {
            let frame = match time::timeout(stall, body.frame())
                .await
                .map_err(|_| ModelError::Timeout)?
            {
                Some(Ok(frame)) => frame,
                // The answer itself is whole. Only the closing marker is missing.
                None | Some(Err(_)) if reply.complete() => break,
                None => {
                    return Err(ModelError::Crashed(
                        "it stopped in the middle of a reply".into(),
                    ));
                }
                Some(Err(e)) => return Err(crashed(e)),
            };
            let Ok(data) = frame.into_data() else {
                continue;
            };
            decoder
                .push(&data, &mut events)
                .map_err(|e| ModelError::Crashed(e.to_string()))?;
            for event in events.drain(..) {
                if let Some(text) = reply.event(&event)? {
                    first_token.get_or_insert_with(|| started.elapsed());
                    if !request.prefill_only {
                        on_text(&text);
                    }
                }
            }
        }
        if reply.cut_off() && !request.prefill_only {
            // The caller has seen the text as it arrived, so it knows which steps were complete.
            return Err(ModelError::Truncated {
                max_tokens: request.max_tokens,
            });
        }
        let (tokens, total) = (reply.tokens(), started.elapsed());
        let ms = |d: Duration| d.as_secs_f32() * 1000.0;
        Ok(Reply {
            text: if request.prefill_only {
                String::new()
            } else {
                reply.text
            },
            timing: Timing {
                prompt_tokens: tokens.prompt,
                cached_tokens: tokens.cached,
                output_tokens: tokens.output,
                first_token_ms: ms(first_token.unwrap_or(total)),
                total_ms: ms(total),
            },
        })
    }
}

fn crashed(error: hyper::Error) -> ModelError {
    ModelError::Crashed(error.to_string())
}

impl Planner for Client {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            time::timeout(self.0.timeouts.total, self.generate(request, on_text))
                .await
                .map_err(|_| ModelError::Timeout)?
        })
    }
}
