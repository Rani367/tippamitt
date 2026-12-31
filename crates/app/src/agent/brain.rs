//! The model in use: started when it is needed, one at a time, and stopped when nobody has needed it for a while, before
//! the next one and at the end of the app.

use super::{director::NoAnswer, lock, rest::Rest};
use crate::{
    hub::Hub,
    types::{EngineState, EngineStatus},
};
use contract::{BoxFuture, ModelError, Planner, Reply, Request};
use engine::{
    Engine, EngineError, Hardware, Mode, ModelPaths, Profile, Setup, Status,
    launch::Folders,
    process::{Options, StartError},
    select::Programs,
};
use std::{
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Duration,
};
use tokio::{runtime::Handle, sync::watch};

/// The app gives everything three seconds at the end, and the engine is only one part of that.
const GRACE: Duration = Duration::from_secs(2);
/// An engine may let go of the model by itself after such a time without a question. It cannot know that a card still waits
/// for an answer, so [`Rest`] decides that, and this only has to be longer than any card.
const NEVER_BY_ITSELF: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Everything one start needs.
#[derive(Clone, Debug)]
pub struct Order {
    pub model: ModelPaths,
    pub hardware: Hardware,
    pub profile: Profile,
    pub mode: Mode,
    pub folders: Folders,
}

/// Starts engines. Tests have one of their own.
pub trait Engines: Send + Sync {
    fn start(&self, order: Order) -> BoxFuture<'static, Result<Arc<dyn Running>, EngineError>>;
}

/// An engine that has passed its self-test.
pub trait Running: Planner {
    /// For example `Splash`.
    fn name(&self) -> String;
    fn status(&self) -> watch::Receiver<Status>;
    /// Resolves when its memory is free.
    fn stop(&self) -> BoxFuture<'_, ()>;
}

/// Splash and llama-server as child processes.
pub struct System(pub Programs);

impl Engines for System {
    fn start(&self, order: Order) -> BoxFuture<'static, Result<Arc<dyn Running>, EngineError>> {
        let programs = self.0.clone();
        Box::pin(async move {
            let mut setup = Setup::new(
                programs,
                order.folders,
                order.model,
                order.hardware,
                order.profile,
            );
            setup.mode = order.mode;
            setup.idle_release = NEVER_BY_ITSELF;
            setup.options = Options {
                grace: GRACE,
                ..Options::default()
            };
            let engine = Engine::start(setup).await?;
            if let Some(why) = engine.fallback_reason() {
                tracing::warn!("using {} instead: {why}", engine.kind());
            }
            Ok(Arc::new(engine) as Arc<dyn Running>)
        })
    }
}

impl Running for Engine {
    fn name(&self) -> String {
        self.kind().to_string()
    }
    fn status(&self) -> watch::Receiver<Status> {
        Engine::status(self)
    }
    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            Engine::stop(self).await;
        })
    }
}

/// What the person chose.
#[derive(Clone, Debug)]
pub struct Choice {
    pub name: String,
    pub order: Order,
}

struct State {
    choice: Option<Choice>,
    running: Option<Arc<dyn Running>>,
    /// The choice that the running engine was started for.
    runs_for: u64,
    status: EngineStatus,
    /// A start is under way.
    starting: bool,
    closed: bool,
}

type Ready = Box<dyn Fn() + Send + Sync>;

pub struct Brain {
    me: Weak<Self>,
    /// Who needs it, and since when nobody does.
    rest: Arc<Rest>,
    engines: Arc<dyn Engines>,
    runtime: Handle,
    hub: Arc<Hub>,
    state: Mutex<State>,
    /// Held while an engine is started or stopped, so that two never share the memory.
    one_at_a_time: tokio::sync::Mutex<()>,
    /// Counts choices, and starts that nobody waits for any more. A start for an older number is dropped, which ends its
    /// processes. Changes only while `state` is locked.
    choices: watch::Sender<u64>,
    /// Told whenever an engine has started and has read nothing yet.
    ready: OnceLock<Ready>,
}

/// The name of the chosen model is the detail.
fn stopped(choice: Option<&str>) -> EngineStatus {
    EngineStatus {
        state: if choice.is_some() {
            EngineState::Stopped
        } else {
            EngineState::NoModel
        },
        name: String::new(),
        detail: choice.unwrap_or_default().into(),
    }
}

impl Brain {
    pub fn new(
        engines: Arc<dyn Engines>,
        runtime: Handle,
        hub: Arc<Hub>,
        rest: Arc<Rest>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            rest,
            engines,
            runtime,
            hub,
            state: Mutex::new(State {
                choice: None,
                running: None,
                runs_for: 0,
                status: stopped(None),
                starting: false,
                closed: false,
            }),
            one_at_a_time: tokio::sync::Mutex::default(),
            choices: watch::Sender::new(0),
            ready: OnceLock::new(),
        })
    }

    /// Set once. Runs whenever an engine has started and has read nothing yet.
    pub fn on_ready(&self, ready: impl Fn() + Send + Sync + 'static) {
        let is_first = self.ready.set(Box::new(ready)).is_ok();
        debug_assert!(is_first, "one listener is enough");
    }

    pub fn status(&self) -> EngineStatus {
        lock(&self.state).status.clone()
    }

    /// Why a request cannot be answered now and will not be soon. `None` while an engine runs or starts.
    pub fn no_answer(&self) -> Option<NoAnswer> {
        let state = lock(&self.state);
        match (&state.choice, state.status.state) {
            (None, _) => Some(NoAnswer::NoModel),
            (_, EngineState::Stuck) => Some(NoAnswer::Stuck),
            (_, EngineState::Failed) => Some(NoAnswer::Engine(state.status.detail.clone())),
            _ => None,
        }
    }

    /// Use another model. Whatever ran before is stopped first. With `now` it starts at once, and otherwise with the
    /// first request.
    pub fn choose(&self, choice: Option<Choice>, now: bool) {
        let number = self.set_choice(choice);
        if let Some(me) = self.me.upgrade() {
            self.runtime.spawn(async move {
                // A request can be quicker than this, and has started the new one already.
                me.put_down(|state| state.runs_for < number).await;
                if now {
                    me.wake();
                }
            });
        }
    }

    /// Use no model any more. Resolves once a running engine has closed its files. One that is only starting is ended by
    /// its guard.
    pub async fn let_go(&self) {
        self.set_choice(None);
        self.put_down(|_| true).await;
    }

    /// The number of the new choice.
    fn set_choice(&self, choice: Option<Choice>) -> u64 {
        let number = {
            let mut state = lock(&self.state);
            state.choice = choice;
            self.drop_start(&mut state)
        };
        self.tell();
        number
    }

    /// Whatever is starting is not wanted any more.
    fn drop_start(&self, state: &mut State) -> u64 {
        state.status = stopped(state.choice.as_ref().map(|c| c.name.as_str()));
        state.starting = false;
        self.choices.send_modify(|n| *n += 1);
        *self.choices.borrow()
    }

    /// Somebody may turn to Tip soon, or is writing to him, and then this comes about once a second. Keeps an engine that is
    /// here. Starts one only if the Mac has the memory to spare and the last start did not fail: that one waits for
    /// [`Self::wake`].
    pub fn get_ready(&self) {
        self.rest.touch();
        let has_failed = matches!(
            self.status().state,
            EngineState::Failed | EngineState::Stuck
        );
        if !self.rest.is_short() && !has_failed {
            self.wake();
        }
    }

    /// Somebody turns to Tip. Starts the chosen model unless it runs or starts already. A start that failed is tried again.
    pub fn wake(&self) {
        let (choice, number) = {
            let mut state = lock(&self.state);
            // While the state is locked, so that `rest` either sees this or has taken the engine already.
            self.rest.touch();
            if state.closed || state.starting || state.running.is_some() {
                return;
            }
            let Some(choice) = state.choice.clone() else {
                return;
            };
            state.starting = true;
            state.status = EngineStatus {
                state: EngineState::Starting,
                name: String::new(),
                detail: choice.name.clone(),
            };
            (choice, *self.choices.borrow())
        };
        self.tell();
        if let Some(me) = self.me.upgrade() {
            self.runtime
                .spawn(async move { me.bring_up(choice, number).await });
        }
    }

    async fn bring_up(self: Arc<Self>, choice: Choice, number: u64) {
        let _turn = self.one_at_a_time.lock().await;
        let mut choices = self.choices.subscribe();
        if *choices.borrow_and_update() != number {
            return;
        }
        let started = tokio::select! {
            // Dropping the start closes the engine's lifeline, and its guard ends it.
            _ = choices.changed() => return,
            started = self.engines.start(choice.order) => started,
        };
        let mut is_ready = false;
        let unwanted = {
            let mut state = lock(&self.state);
            if state.closed || *self.choices.borrow() != number {
                started.ok()
            } else {
                state.starting = false;
                match started {
                    Ok(engine) => {
                        state.status = EngineStatus {
                            state: EngineState::Ready,
                            name: engine.name(),
                            detail: choice.name.clone(),
                        };
                        self.runtime
                            .spawn(self.clone().follow(engine.clone(), choice.name));
                        state.running = Some(engine);
                        state.runs_for = number;
                        is_ready = true;
                        // The first start after an update can take minutes, and those do not count.
                        self.rest.touch();
                    }
                    Err(e) => {
                        tracing::error!("the model did not start: {e}");
                        state.status = match e {
                            EngineError::Start(StartError::Stuck) => stuck(),
                            e => failed(&explain(&e)),
                        };
                    }
                }
                None
            }
        };
        if let Some(engine) = unwanted {
            engine.stop().await;
        }
        self.tell();
        if is_ready {
            self.tell_ready();
        }
    }

    fn tell_ready(&self) {
        if let Some(ready) = self.ready.get() {
            ready();
        }
    }

    /// Passes on what happens to a running engine until it is replaced or gives up.
    async fn follow(self: Arc<Self>, engine: Arc<dyn Running>, model: String) {
        let mut updates = engine.status();
        loop {
            let status = updates.borrow_and_update().clone();
            let (has_ended, is_back) = {
                let mut state = lock(&self.state);
                if !state
                    .running
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &engine))
                {
                    return;
                }
                let was_away = state.status.state == EngineState::Starting;
                let show = |state| EngineStatus {
                    state,
                    name: engine.name(),
                    detail: model.clone(),
                };
                state.status = match status {
                    Status::Ready => show(EngineState::Ready),
                    Status::Restarting { .. } => show(EngineState::Starting),
                    Status::Failed { reason } => {
                        tracing::error!("the engine gave up: {reason}");
                        failed("It stopped several times in a row.")
                    }
                    Status::Stuck => stuck(),
                    Status::Stopped => stopped(Some(&model)),
                };
                let has_ended = matches!(
                    state.status.state,
                    EngineState::Failed | EngineState::Stuck | EngineState::Stopped
                );
                if has_ended {
                    state.running = None;
                }
                let is_back = was_away && state.status.state == EngineState::Ready;
                (has_ended, is_back)
            };
            self.tell();
            if is_back {
                self.tell_ready();
            }
            // Holding on to one that is over would keep whatever it still owns.
            if has_ended || updates.changed().await.is_err() {
                return;
            }
        }
    }

    /// Gives the memory back if nobody needs Tip any more, and returns once it is free. The next [`Self::wake`] starts the
    /// model again.
    pub async fn rest(&self) {
        {
            let mut state = lock(&self.state);
            if state.starting && self.rest.is_due() {
                self.drop_start(&mut state);
            }
        }
        self.put_down(|_| self.rest.is_due()).await;
        self.tell();
    }

    /// Stops the engine, if there is one and it `may` go, and waits until its memory is free. The choice stays.
    async fn put_down(&self, may: impl Fn(&State) -> bool) {
        let _turn = self.one_at_a_time.lock().await;
        let running = {
            let mut state = lock(&self.state);
            if !may(&state) {
                return;
            }
            let running = state.running.take();
            if let (Some(_), Some(choice), false) = (&running, &state.choice, state.starting) {
                state.status = stopped(Some(&choice.name));
            }
            running
        };
        if let Some(engine) = running {
            engine.stop().await;
            self.tell();
        }
    }

    /// For the end of the app.
    pub async fn close(&self) {
        {
            let mut state = lock(&self.state);
            state.closed = true;
            self.drop_start(&mut state);
        }
        self.put_down(|_| true).await;
    }

    fn tell(&self) {
        self.hub.engine(self.status());
    }
}

impl Planner for Brain {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            let _question = self.rest.question();
            let running = lock(&self.state).running.clone();
            if let Some(engine) = running {
                return engine.run(request, on_text).await;
            }
            if self.no_answer().is_some() {
                return Err(ModelError::Rejected("no model is running".into()));
            }
            self.wake();
            Err(ModelError::NotReady)
        })
    }
}

fn failed(detail: &str) -> EngineStatus {
    EngineStatus {
        state: EngineState::Failed,
        name: String::new(),
        detail: detail.into(),
    }
}

fn stuck() -> EngineStatus {
    EngineStatus {
        state: EngineState::Stuck,
        name: String::new(),
        detail: "Its old process hangs inside macOS and still holds the memory.".into(),
    }
}

/// For the person. The engine's own words are in the log.
fn explain(error: &EngineError) -> String {
    match error {
        EngineError::NoneInstalled => {
            "This copy of Tippamitt has no engine that can run it on this Mac.".into()
        }
        EngineError::Start(StartError::InUse) => {
            "Another copy of Tippamitt is using a model. Quit that one first.".into()
        }
        EngineError::Start(StartError::Stopped) => "It was stopped while it started.".into(),
        EngineError::AllFailed(_) => {
            "It ended while it was starting. Close other large apps and try again.".into()
        }
        EngineError::Start(e) => format!("{e}."),
    }
}
