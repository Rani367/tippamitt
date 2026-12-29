//! Planners that need no model, and the meter that every planner runs behind.

mod bad;
pub mod script;

pub use bad::{Clicker, Guesser, Idle};

pub use script::Script;

use contract::{BoxFuture, ModelError, Planner, Reply, Request, Speaker, Timing};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

/// Why the harness asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Reads the prompt ahead of time.
    Prefill,
    /// The next steps.
    Turn,
    /// Finds something in a picture.
    Look,
    /// Tells from a picture whether the task is done.
    See,
    /// Makes up a text that goes into a document.
    Write,
    /// A short side question, such as whether the task is really finished.
    Check,
}

pub fn purpose(r: &Request) -> Purpose {
    let steps = |s: &Value| s["properties"]["steps"].is_object();
    if r.prefill_only {
        Purpose::Prefill
    } else if r.schema.is_none() {
        Purpose::Write
    } else if r.schema.as_ref().is_some_and(steps) {
        // The conversation may have pictures of pages that draw themselves.
        Purpose::Turn
    } else if r.messages.iter().any(|m| m.image_png.is_some()) {
        let sees = |s: &Value| s["properties"]["done"].is_object();
        if r.schema.as_ref().is_some_and(sees) {
            Purpose::See
        } else {
            Purpose::Look
        }
    } else {
        Purpose::Check
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Call {
    pub purpose: Purpose,
    pub took: Duration,
    /// `None` if the harness hung up before the end, or the engine failed.
    pub timing: Option<Timing>,
}

/// Writes down every call to the planner behind it.
pub struct Meter {
    inner: Arc<dyn Planner>,
    calls: Arc<Mutex<Vec<Call>>>,
    /// Calls that have begun.
    begun: AtomicUsize,
    /// Why the last answer never came. Forgotten once the engine answers again.
    trouble: Mutex<Option<ModelError>>,
}

/// Records the call even if its future is dropped half-way.
struct Running {
    calls: Arc<Mutex<Vec<Call>>>,
    purpose: Purpose,
    started: Instant,
    timing: Option<Timing>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let call = Call {
            purpose: self.purpose,
            took: self.started.elapsed(),
            timing: self.timing,
        };
        let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        calls.push(call);
    }
}

impl Meter {
    pub fn new(inner: Arc<dyn Planner>) -> Self {
        Self {
            inner,
            calls: Arc::default(),
            begun: AtomicUsize::new(0),
            trouble: Mutex::default(),
        }
    }
    pub fn calls(&self) -> Vec<Call> {
        let calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        calls.clone()
    }
    /// Waits until every call is written down. One that was hung up on ends a moment after the harness has let go of it.
    pub async fn settle(&self) {
        let settled = async {
            while self.calls().len() < self.begun.load(SeqCst) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        // If one never ends, the others count.
        let _ = tokio::time::timeout(Duration::from_secs(3), settled).await;
    }
    pub fn trouble(&self) -> Option<ModelError> {
        let trouble = self.trouble.lock().unwrap_or_else(PoisonError::into_inner);
        trouble.clone()
    }
}

impl Planner for Meter {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            self.begun.fetch_add(1, SeqCst);
            let mut running = Running {
                calls: self.calls.clone(),
                purpose: purpose(&request),
                started: Instant::now(),
                timing: None,
            };
            let reply = self.inner.run(request, on_text).await;
            running.timing = reply.as_ref().ok().map(|r| r.timing);
            let mut trouble = self.trouble.lock().unwrap_or_else(PoisonError::into_inner);
            *trouble = reply.as_ref().err().cloned();
            drop(trouble);
            reply
        })
    }
}

/// A planner that thinks in one go, without a model.
pub trait Wit: Send + Sync {
    fn answer(&self, purpose: Purpose, request: &Request) -> String;
}

/// Speaks for a [`Wit`] in small pieces, as an engine does.
pub struct Spoken<W>(pub W);

impl<W: Wit> Planner for Spoken<W> {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            let started = Instant::now();
            let text = match purpose(&request) {
                Purpose::Prefill => String::new(),
                p => self.0.answer(p, &request),
            };
            let letters: Vec<char> = text.chars().collect();
            for piece in letters.chunks(24) {
                on_text(&piece.iter().collect::<String>());
                tokio::task::yield_now().await;
            }
            let length: usize = request.messages.iter().map(|m| m.text.len()).sum();
            Ok(Reply {
                timing: Timing {
                    // A rough guess, so that the columns are not empty.
                    prompt_tokens: (length * 2 / 7) as u32,
                    cached_tokens: 0,
                    output_tokens: (text.len() * 2 / 7) as u32,
                    first_token_ms: 0.0,
                    total_ms: started.elapsed().as_secs_f32() * 1000.0,
                },
                text,
            })
        })
    }
}

/// Keeps the first question and gives up. For reading what a model would be shown.
#[derive(Default)]
pub struct Peek(Mutex<Option<String>>);

impl Peek {
    pub fn seen(&self) -> String {
        let seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        seen.clone()
            .unwrap_or_else(|| "The planner was not asked.".into())
    }
}

impl Wit for Arc<Peek> {
    fn answer(&self, _: Purpose, request: &Request) -> String {
        let told = request
            .messages
            .iter()
            .filter(|m| m.speaker != Speaker::System);
        let told = told.map(|m| m.text.as_str()).collect::<String>();
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        seen.get_or_insert(told);
        turn(vec![
            json!({"op": "done", "status": "blocked", "evidence": "only looking"}),
        ])
    }
}

/// One turn as the model would write it.
fn turn(steps: Vec<Value>) -> String {
    json!({"say": "", "steps": steps}).to_string()
}
