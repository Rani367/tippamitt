//! The model comes and goes, with a pretended engine and a pretended clock.

use super::{super::brain::*, super::director::NoAnswer, super::lock, *};
use crate::{hub::Hub, types::EngineState};
use contract::{BoxFuture, ModelError, Planner, Reply, Request, Timing};
use engine::{Catalogue, EngineError, Hardware, Mode, ModelPaths, Status, launch::Folders};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
};
use tokio::{runtime::Handle, time::sleep};

const LOADING: Duration = Duration::from_secs(5);
const STOPPING: Duration = Duration::from_secs(1);
const SECOND: Duration = Duration::from_secs(1);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Everything that holds memory, from the first moment of loading to the last of stopping.
#[derive(Default)]
struct Garage {
    here: Arc<AtomicUsize>,
    most: AtomicUsize,
    started: AtomicUsize,
    refuses: AtomicBool,
    /// The names of the models that were started.
    names: Mutex<Vec<String>>,
}

struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

struct Car {
    status: watch::Sender<Status>,
    place: Mutex<Option<Place>>,
}

impl Engines for Garage {
    fn start(&self, order: Order) -> BoxFuture<'static, Result<Arc<dyn Running>, EngineError>> {
        self.started.fetch_add(1, SeqCst);
        lock(&self.names).push(order.model.id);
        let now = self.here.fetch_add(1, SeqCst) + 1;
        self.most.fetch_max(now, SeqCst);
        let place = Place(self.here.clone());
        let refuses = self.refuses.load(SeqCst);
        Box::pin(async move {
            sleep(LOADING).await;
            if refuses {
                return Err(EngineError::AllFailed("it said no".into()));
            }
            Ok(Arc::new(Car {
                status: watch::Sender::new(Status::Ready),
                place: Mutex::new(Some(place)),
            }) as Arc<dyn Running>)
        })
    }
}

impl Planner for Car {
    /// Takes as many seconds as it may write tokens.
    fn run<'a>(
        &'a self,
        request: Request,
        _: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        Box::pin(async move {
            sleep(SECOND * request.max_tokens).await;
            Ok(Reply {
                text: "yes".into(),
                timing: Timing::default(),
            })
        })
    }
}

impl Running for Car {
    fn name(&self) -> String {
        "Splash".into()
    }
    fn status(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }
    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {
            sleep(STOPPING).await;
            lock(&self.place).take();
        })
    }
}

struct Home {
    garage: Arc<Garage>,
    rest: Arc<Rest>,
    brain: Arc<Brain>,
    /// How often an engine had just started and had read nothing.
    fresh: Arc<AtomicUsize>,
}

fn choice(name: &str) -> Option<Choice> {
    let folder = std::path::PathBuf::new;
    let hardware = Hardware {
        chip: "Apple M5".into(),
        generation: Some(5),
        memory_bytes: 0,
        gpu_budget_bytes: 0,
        macos: (27, 3),
        free_disk_bytes: 0,
    };
    Some(Choice {
        name: name.into(),
        order: Order {
            model: ModelPaths {
                id: name.into(),
                weights: folder(),
                projector: None,
                draft_dir: None,
                coordinate_max: 1000,
                engines: vec![],
                resident_bytes: 0,
            },
            hardware,
            profile: Catalogue::built_in().unwrap().profiles.remove(0),
            mode: Mode::Steady,
            folders: Folders {
                run: folder(),
                data: folder(),
                log: folder(),
            },
        },
    })
}

fn question(seconds: u32) -> Request {
    Request {
        messages: vec![],
        schema: None,
        max_tokens: seconds,
        think: false,
        prefill_only: false,
    }
}

impl Home {
    /// Settled in, and nobody has called yet.
    async fn new() -> Self {
        let garage = Arc::new(Garage::default());
        let rest = Rest::new(PATIENCE);
        let brain = Brain::new(
            garage.clone(),
            Handle::current(),
            Arc::new(Hub::default()),
            rest.clone(),
        );
        let fresh = Arc::<AtomicUsize>::default();
        let count = fresh.clone();
        brain.on_ready(move || {
            count.fetch_add(1, SeqCst);
        });
        let owner = brain.clone();
        tokio::spawn(follow(rest.clone(), move || {
            let brain = owner.clone();
            async move { brain.rest().await }
        }));
        brain.choose(choice("mine"), false);
        sleep(SECOND).await;
        Self {
            garage,
            rest,
            brain,
            fresh,
        }
    }

    /// Settled in, and just called.
    async fn awake() -> Self {
        let home = Self::new().await;
        home.brain.wake();
        sleep(LOADING + SECOND / 10).await;
        assert_eq!((home.here(), home.state()), (1, EngineState::Ready));
        home
    }

    fn here(&self) -> usize {
        self.garage.here.load(SeqCst)
    }
    fn started(&self) -> usize {
        self.garage.started.load(SeqCst)
    }
    fn most(&self) -> usize {
        self.garage.most.load(SeqCst)
    }
    fn state(&self) -> EngineState {
        self.brain.status().state
    }
    async fn ask(&self, seconds: u32) -> Result<Reply, ModelError> {
        self.brain.run(question(seconds), &|_| {}).await
    }

    /// The memory goes when nobody has needed Tip for the usual time, and not before.
    async fn rests_from_now_on(&self) {
        sleep(PATIENCE - SECOND).await;
        assert_eq!(self.here(), 1, "too early");
        sleep(STOPPING + SECOND * 2).await;
        assert_eq!((self.here(), self.state()), (0, EngineState::Stopped));
        assert_eq!(self.brain.no_answer(), None, "nothing is wrong with him");
    }
}

#[tokio::test(start_paused = true)]
async fn the_memory_goes_back_after_a_while_and_stays_there() {
    let home = Home::new().await;
    sleep(HOUR).await;
    assert_eq!(home.started(), 0, "nobody has called");
    home.brain.wake();
    sleep(LOADING).await;
    home.rests_from_now_on().await;
    sleep(HOUR * 24).await;
    assert_eq!((home.started(), home.here()), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn whatever_needs_him_holds_it_and_the_time_begins_anew_afterwards() {
    for need in [Need::Busy, Need::Shown] {
        let home = Home::awake().await;
        home.rest.need(need);
        sleep(HOUR * 3).await;
        assert_eq!(home.here(), 1, "{need:?}");
        // A task ends with a result that somebody reads.
        home.rest.need(Need::Shown);
        sleep(HOUR).await;
        assert_eq!(home.here(), 1, "{need:?}");
        home.rest.need(Need::Nothing);
        home.rests_from_now_on().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_question_from_the_background_holds_it_until_it_is_answered() {
    let home = Home::awake().await;
    let long = 2 * 60 * 60;
    assert!(home.ask(long).await.is_ok());
    assert_eq!(home.here(), 1);
    home.rests_from_now_on().await;
}

#[tokio::test(start_paused = true)]
async fn every_call_begins_the_time_anew() {
    let home = Home::awake().await;
    for _ in 0..5 {
        sleep(PATIENCE - SECOND).await;
        home.brain.wake();
    }
    assert_eq!((home.here(), home.started()), (1, 1));
    home.rests_from_now_on().await;
}

#[tokio::test(start_paused = true)]
async fn when_memory_is_short_it_goes_at_once_but_never_from_under_his_work() {
    let home = Home::awake().await;
    sleep(PATIENCE / 2).await;
    home.rest.memory_is_short(true);
    sleep(STOPPING + SECOND / 10).await;
    assert_eq!((home.here(), home.state()), (0, EngineState::Stopped));

    // It is still short when somebody calls, and they come first.
    home.brain.wake();
    home.rest.need(Need::Busy);
    sleep(HOUR).await;
    assert_eq!(home.here(), 1);
    // A result can be read without him.
    home.rest.need(Need::Shown);
    sleep(SHORTLY + STOPPING + SECOND).await;
    assert_eq!(home.here(), 0);

    // Nobody has called, so he does not get in the way.
    home.brain.get_ready();
    sleep(HOUR).await;
    assert_eq!(home.started(), 2);
    home.rest.memory_is_short(false);
    home.brain.get_ready();
    sleep(LOADING + SECOND).await;
    assert_eq!((home.started(), home.here()), (3, 1));
}

#[tokio::test(start_paused = true)]
async fn a_start_that_nobody_waits_for_gives_way_when_memory_is_short() {
    let home = Home::new().await;
    home.brain.get_ready();
    sleep(SECOND).await;
    home.rest.memory_is_short(true);
    sleep(LOADING * 4).await;
    assert_eq!((home.here(), home.state()), (0, EngineState::Stopped));
    home.brain.wake();
    home.rest.need(Need::Busy);
    sleep(LOADING + SECOND).await;
    assert_eq!((home.here(), home.state()), (1, EngineState::Ready));
}

#[tokio::test(start_paused = true)]
async fn words_that_arrive_while_he_wakes_up_are_answered_a_little_later() {
    let home = Home::new().await;
    home.brain.wake();
    sleep(SECOND).await;
    // The harness keeps the words and asks again. A second call starts nothing.
    home.brain.wake();
    assert_eq!(home.ask(1).await, Err(ModelError::NotReady));
    assert_eq!(home.brain.no_answer(), None, "nobody is told of a problem");
    assert_eq!(home.fresh.load(SeqCst), 0);
    sleep(LOADING).await;
    assert_eq!(home.fresh.load(SeqCst), 1, "now he can read ahead");
    assert!(home.ask(1).await.is_ok());
    assert_eq!((home.started(), home.most()), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn after_a_rest_a_question_alone_brings_him_back() {
    let home = Home::awake().await;
    home.rests_from_now_on().await;
    assert_eq!(home.ask(1).await, Err(ModelError::NotReady));
    sleep(LOADING + SECOND).await;
    assert!(home.ask(1).await.is_ok());
    assert_eq!((home.fresh.load(SeqCst), home.most()), (2, 1));
}

#[tokio::test(start_paused = true)]
async fn somebody_who_calls_while_the_memory_is_going_gets_a_new_start_and_never_two() {
    let home = Home::awake().await;
    sleep(PATIENCE + STOPPING / 2).await;
    assert_eq!((home.here(), home.state()), (1, EngineState::Stopped));
    home.brain.wake();
    home.rest.need(Need::Busy);
    assert_eq!(home.state(), EngineState::Starting);
    sleep(STOPPING + LOADING).await;
    assert_eq!((home.here(), home.state()), (1, EngineState::Ready));
    assert_eq!((home.started(), home.most()), (2, 1));
}

#[tokio::test(start_paused = true)]
async fn a_second_start_that_fails_is_told_and_tried_again_with_the_next_call() {
    let home = Home::awake().await;
    home.rests_from_now_on().await;
    home.garage.refuses.store(true, SeqCst);
    home.brain.wake();
    sleep(LOADING + SECOND).await;
    assert!(matches!(home.brain.no_answer(), Some(NoAnswer::Engine(_))));
    assert!(matches!(home.ask(1).await, Err(ModelError::Rejected(_))));
    assert_eq!(home.here(), 0, "nothing stays behind");
    home.garage.refuses.store(false, SeqCst);
    home.brain.wake();
    assert_eq!(home.brain.no_answer(), None);
    sleep(LOADING + SECOND).await;
    assert!(home.ask(1).await.is_ok());
    assert_eq!(home.most(), 1);
}

/// The panel says so about once a second for as long as somebody writes in it.
#[tokio::test(start_paused = true)]
async fn whoever_writes_in_the_panel_keeps_him_and_does_not_start_him_again_and_again() {
    let write = async |home: &Home| {
        for _ in 0..60 {
            home.brain.get_ready();
            sleep(SECOND).await;
        }
    };
    let home = Home::awake().await;
    home.rest.memory_is_short(true);
    write(&home).await;
    assert_eq!(
        (home.here(), home.started()),
        (1, 1),
        "not while they write"
    );
    sleep(SHORTLY + STOPPING).await;
    assert_eq!(home.here(), 0);
    home.rest.memory_is_short(false);

    home.garage.refuses.store(true, SeqCst);
    write(&home).await;
    assert_eq!((home.here(), home.started()), (0, 2), "one try is enough");
    // Their words are a call, and that tries again.
    home.garage.refuses.store(false, SeqCst);
    home.brain.wake();
    sleep(LOADING + SECOND).await;
    assert_eq!((home.here(), home.state()), (1, EngineState::Ready));
}

#[tokio::test(start_paused = true)]
async fn another_model_chosen_in_the_middle_of_a_start_takes_its_place() {
    let home = Home::new().await;
    home.brain.wake();
    sleep(SECOND).await;
    home.brain.choose(choice("other"), true);
    sleep(LOADING + SECOND).await;
    assert_eq!((home.here(), home.most()), (1, 1));
    assert_eq!(*lock(&home.garage.names), ["mine", "other"]);
    assert_eq!(home.brain.status().detail, "other");
    home.rests_from_now_on().await;
}

#[tokio::test(start_paused = true)]
async fn quitting_at_any_moment_leaves_no_engine_behind() {
    for (moment, wait) in [
        ("loading", SECOND),
        ("ready", LOADING + SECOND),
        ("going", LOADING + PATIENCE + STOPPING / 2),
        ("resting", LOADING + PATIENCE + HOUR),
    ] {
        let home = Home::new().await;
        home.brain.wake();
        sleep(wait).await;
        home.brain.close().await;
        assert_eq!(home.here(), 0, "{moment}");
        home.brain.wake();
        sleep(HOUR).await;
        assert_eq!((home.here(), home.started()), (0, 1), "{moment}");
    }
}
