//! Requests to the model: starting one early while the person pauses, and waiting while the engine is being restarted.

use super::{
    Session, asked,
    input::Interrupt,
    replay::hint,
    turn::{has_parts, hints},
};
use crate::ask::AskError;
use crate::context::Context;
use crate::days::{is_weekday, meant};
use crate::fastpath::{self, same_words};
use crate::grammar::Thought;
use crate::journal::Event;
use crate::lesson::is_next;
use crate::memory::{Heard, heard};
use crate::route::Route;
use contract::{ModelError, Reply, Request, Snapshot, WindowRef, say, ui::UiEvent};
use std::{future::Future, sync::Arc, time::Instant};
use tokio::{
    sync::mpsc::{UnboundedReceiver, unbounded_channel},
    task::JoinSet,
    time::{sleep, timeout},
};

/// One answer being written. Dropping it tells the engine to stop.
pub(super) struct Generation {
    pub text: UnboundedReceiver<String>,
    pub reply: JoinSet<Result<Reply, ModelError>>,
}

/// An answer to words that may still change. Nothing in it is read before the final words are known to be the same.
pub(super) struct Ahead {
    words: String,
    /// The conversation as the model saw it, with those words in it.
    context: Context,
    shown: Option<Arc<Snapshot>>,
    told: Vec<WindowRef>,
    /// The window of which it has a picture.
    pictured: Option<WindowRef>,
    generation: Generation,
}

/// The time the person said something, as the model sees it. Counting days is easy to get wrong, so the next one is
/// written out, and so is a day of the week that they name.
pub(super) fn now(words: &str) -> String {
    let now = chrono::Local::now();
    let next = now.date_naive() + chrono::Days::new(1);
    let named = meant(words, now.date_naive());
    let named = named.filter(|(_, day)| *day != next && *day != now.date_naive());
    let named = named.map(|(name, day)| {
        // "Friday is Friday" helps nobody.
        let form = if is_weekday(&name.to_lowercase()) {
            "%Y-%m-%d"
        } else {
            "%A %Y-%m-%d"
        };
        format!(", {name} is {}", day.format(form))
    });
    format!(
        "{}, tomorrow is {}{}",
        now.format("%A %Y-%m-%d %H:%M"),
        next.format("%A %Y-%m-%d"),
        named.unwrap_or_default()
    )
}

impl Session {
    pub(super) fn generate(&mut self, request: Request) -> Generation {
        let planner = self.world.planner.clone();
        let (deltas, text) = unbounded_channel::<String>();
        // The same text is perhaps being read already. Reading it twice would take longer than waiting.
        let (prefill, limit) = (self.prefill.take(), self.config.pace.prefill);
        let mut reply = JoinSet::new();
        reply.spawn(async move {
            if let Some(mut prefill) = prefill
                && timeout(limit, prefill.join_next()).await.is_err()
            {
                tracing::debug!("the prefill took too long");
            }
            let on_text = move |t: &str| {
                // The receiver goes away when a batch ends early.
                _ = deltas.send(t.to_string());
            };
            planner.run(request, &on_text).await
        });
        Generation { text, reply }
    }

    // ---- Ahead of the final words ----

    /// The person paused while no task runs. If their words need the model, let it begin.
    pub(super) async fn think_ahead(&mut self, words: &str) {
        let known = |a: &Ahead| same_words(&a.words, words);
        if self.ahead.as_ref().is_some_and(known) {
            return;
        }
        self.ahead = None;
        let is_lesson = self.routed(words, |route| match route {
            Route::Lesson => Some(true),
            Route::Model => Some(false),
            // No answer is needed for these.
            _ => None,
        });
        let Some(is_lesson) = is_lesson else {
            return;
        };
        let is_control = fastpath::control(words).is_some() || self.is_aside(words);
        if is_control || words.trim().is_empty() || !self.ear.may_guess() {
            return;
        }
        let Ok(screen) = self.look_around().await else {
            return;
        };
        let mut context = self.context.clone();
        context.screen(self.describe_screen(&screen));
        let mut pictured = self.pictured;
        if let Some((window, sight)) = self.sight_between(&screen).await {
            pictured = Some(window);
            context.screen(sight.describe());
            if let Some(png) = sight.png {
                context.picture(png);
            }
        }
        let open = self.open_windows().await;
        let told = match self.describe_windows(open) {
            Some((text, refs)) => {
                context.screen(text);
                refs
            }
            None => self.told.clone(),
        };
        context.sync(&self.world.shelf.memory(), words);
        let asked = asked(words, is_lesson, Some(&screen), self.language.as_deref());
        context.task(words, &now(words), asked);
        hint(&mut context, &self.world.shelf.routines(), words);
        context.screen(hints(&[words.to_string()], &screen));
        let thought = if has_parts(words) {
            Thought::Plan
        } else {
            Thought::None
        };
        let form = self.form(thought, is_lesson, words, Some(&screen));
        self.begin_ahead(words, context, form, Some(screen), (told, pictured));
    }

    /// The person paused while correcting a running task.
    pub(super) fn think_ahead_of_correction(&mut self, words: &str) {
        let known = |a: &Ahead| same_words(&a.words, words);
        if self.ahead.as_ref().is_some_and(known) {
            return;
        }
        self.ahead = None;
        let is_next = self.task.lesson.is_on && is_next(words);
        // What is to be remembered comes first, and the answer would not know of it yet.
        let is_note = matches!(heard(words), Some(Heard::Keep { .. }));
        let is_control = fastpath::control(words).is_some()
            || self.is_aside(words)
            || self.about_himself(words).is_some()
            || is_next
            || is_note;
        if words.trim().is_empty() || is_control || !self.ear.may_guess() {
            return;
        }
        let mut context = self.context.clone();
        context.correction(words, &self.done_so_far());
        context.result(self.switch_note(words));
        let (shown, told) = (self.shown.clone(), self.told.clone());
        let pictured = self.pictured;
        let form = self.form(
            Thought::Think,
            self.task.lesson.is_on,
            words,
            shown.as_deref(),
        );
        self.begin_ahead(words, context, form, shown, (told, pictured));
    }

    fn begin_ahead(
        &mut self,
        words: &str,
        mut context: Context,
        form: serde_json::Value,
        shown: Option<Arc<Snapshot>>,
        (told, pictured): (Vec<WindowRef>, Option<WindowRef>),
    ) {
        let mut request = context.request();
        request.schema = Some(form);
        self.ahead = Some(Ahead {
            words: words.to_string(),
            generation: self.generate(request),
            context,
            shown,
            told,
            pictured,
        });
    }

    /// More was said, or something else than the model heard.
    pub(super) fn drop_ahead_unless(&mut self, words: &str) {
        if self
            .ahead
            .as_ref()
            .is_some_and(|a| !same_words(&a.words, words))
        {
            self.ahead = None;
        }
    }

    /// Whether an answer to these words is on its way.
    pub(super) fn has_ahead(&self, words: &str) -> bool {
        let ahead = self.ahead.as_ref();
        ahead.is_some_and(|a| same_words(&a.words, words))
    }

    /// The final words are known. Use the answer that is on its way if it is an answer to them.
    pub(super) fn adopt_ahead(&mut self, words: &str) -> bool {
        if !self.has_ahead(words) {
            self.ahead = None;
            return false;
        }
        let Some(ahead) = self.ahead.take() else {
            return false;
        };
        self.context = ahead.context;
        let refs = ahead.shown.iter().flat_map(|s| &s.elements).map(|e| e.r);
        self.known.extend(refs);
        self.shown = ahead.shown;
        self.told = ahead.told;
        self.pictured = ahead.pictured;
        self.next = Some(ahead.generation);
        true
    }

    pub(super) fn forget_ahead(&mut self) {
        self.ahead = None;
        self.next = None;
    }

    // ---- While the engine is away ----

    /// The engine has started, and nothing that was asked before has reached it. No task runs.
    pub(super) async fn read_again(&mut self) {
        let ahead = self.ahead.take();
        let request = self.context.prefill();
        self.start_prefill(request);
        if let Some(ahead) = ahead {
            self.think_ahead(&ahead.words).await;
        }
    }

    /// The engine is not running. Wait a moment before trying again. `false` once that has gone on for too long.
    pub(super) async fn engine_may_return(
        &mut self,
        since: &mut Option<Instant>,
    ) -> Result<bool, Interrupt> {
        let pause = self.config.pace.engine_poll;
        match since {
            Some(since) if since.elapsed() >= self.config.pace.engine => return Ok(false),
            Some(_) => {}
            None => {
                *since = Some(Instant::now());
                self.note(Event::Model, "waiting for the engine");
                self.send(UiEvent::Say {
                    text: say!("I need a moment to wake up. Then I’ll go on."),
                });
            }
        }
        self.during(sleep(pause)).await?;
        // Not work, so it does not count towards the limit of the task.
        self.task.waited += pause;
        Ok(true)
    }

    /// Ask a side question, again if the engine goes away meanwhile. Such questions change nothing.
    pub(super) async fn side_question<T, F>(
        &mut self,
        mut ask: impl FnMut() -> F,
    ) -> Result<Result<T, AskError>, Interrupt>
    where
        F: Future<Output = Result<T, AskError>>,
    {
        let mut since = None;
        loop {
            let answer = self.during(ask()).await?;
            let away = matches!(
                answer,
                Err(AskError::Model(
                    ModelError::NotReady | ModelError::Crashed(_)
                ))
            );
            if !away || !self.engine_may_return(&mut since).await? {
                return Ok(answer);
            }
        }
    }
}
