//! Carries news from the backend to every open page. A new subscriber first gets a snapshot, then every change,
//! with nothing lost or repeated in between. Knows nothing about windows, so it can be tested on its own.

use crate::{
    flight::News,
    progress::Progress,
    settings::Settings,
    types::{
        DownloadProgress, EngineStatus, HistoryItem, ModelState, Notch, Page, Permissions, Signal,
    },
};
use contract::ui::UiEvent;
use std::{
    collections::BTreeMap,
    marker::PhantomData,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};
use tokio::sync::watch;

/// At most 60 signals a second.
const SIGNAL_GAP: Duration = Duration::from_nanos(16_700_000);

/// The number of the page's channel. Unique within one page, not between pages.
pub type SubscriberId = u32;
/// Returns false when the page is gone, which ends the subscription.
pub type Deliver<T> = Box<dyn Fn(&T) -> bool + Send + Sync>;

/// What a topic remembers for pages that open later.
trait Memory: Default {
    type Item;
    fn keep(&mut self, item: &Self::Item);
    fn replay(&self) -> Vec<Self::Item>;
}

impl Memory for Progress {
    type Item = UiEvent;
    fn keep(&mut self, item: &UiEvent) {
        Progress::keep(self, item);
    }
    fn replay(&self) -> Vec<UiEvent> {
        Progress::replay(self)
    }
}

/// Only the newest value matters.
struct Latest<T>(Option<T>);

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Clone> Memory for Latest<T> {
    type Item = T;
    fn keep(&mut self, item: &T) {
        self.0 = Some(item.clone());
    }
    fn replay(&self) -> Vec<T> {
        self.0.iter().cloned().collect()
    }
}

/// For what only matters to pages that are open now.
struct Nothing<T>(PhantomData<T>);

impl<T> Default for Nothing<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T> Memory for Nothing<T> {
    type Item = T;
    fn keep(&mut self, _: &T) {}
    fn replay(&self) -> Vec<T> {
        Vec::new()
    }
}

/// One entry for each download that is still of interest. Finished and cancelled ones show up in the model list.
#[derive(Default)]
struct Downloads(BTreeMap<String, DownloadProgress>);

impl Memory for Downloads {
    type Item = DownloadProgress;
    fn keep(&mut self, item: &DownloadProgress) {
        if matches!(item.state, ModelState::Available | ModelState::Ready) {
            self.0.remove(&item.id);
        } else {
            self.0.insert(item.id.clone(), item.clone());
        }
    }
    fn replay(&self) -> Vec<DownloadProgress> {
        self.0.values().cloned().collect()
    }
}

struct Subscriber<T> {
    id: SubscriberId,
    /// The window it belongs to.
    owner: String,
    deliver: Deliver<T>,
}

struct Topic<M: Memory>(Mutex<(M, Vec<Subscriber<M::Item>>)>);

impl<M: Memory> Default for Topic<M> {
    fn default() -> Self {
        Self(Mutex::new((M::default(), Vec::new())))
    }
}

impl<M: Memory> Topic<M> {
    fn lock(&self) -> MutexGuard<'_, (M, Vec<Subscriber<M::Item>>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock is held while delivering, so all pages see the same order.
    fn publish(&self, item: &M::Item) {
        let (memory, subscribers) = &mut *self.lock();
        memory.keep(item);
        subscribers.retain(|s| (s.deliver)(item));
    }

    fn subscribe(&self, id: SubscriberId, owner: &str, deliver: Deliver<M::Item>) {
        let (memory, subscribers) = &mut *self.lock();
        if memory.replay().iter().all(&deliver) {
            subscribers.push(Subscriber {
                id,
                owner: owner.to_owned(),
                deliver,
            });
        }
    }

    fn drop_where(&self, gone: impl Fn(&Subscriber<M::Item>) -> bool) {
        self.lock().1.retain(|s| !gone(s));
    }
}

type Tap = Box<dyn Fn(&UiEvent) + Send + Sync>;
type Keeper = Box<dyn Fn(HistoryItem) + Send + Sync>;

pub struct Hub {
    events: Topic<Progress>,
    downloads: Topic<Downloads>,
    permissions: Topic<Latest<Permissions>>,
    engine: Topic<Latest<EngineStatus>>,
    signals: Topic<Latest<Signal>>,
    notch: Topic<Latest<Option<Notch>>>,
    hover: Topic<Latest<bool>>,
    settings: Topic<Latest<Settings>>,
    pages: Topic<Nothing<Page>>,
    flight: Topic<Nothing<News>>,
    newest: watch::Sender<Signal>,
    tap: OnceLock<Tap>,
    keeper: OnceLock<Keeper>,
}

impl Default for Hub {
    fn default() -> Self {
        Self {
            events: Topic::default(),
            downloads: Topic::default(),
            permissions: Topic::default(),
            engine: Topic::default(),
            signals: Topic::default(),
            notch: Topic::default(),
            hover: Topic::default(),
            settings: Topic::default(),
            pages: Topic::default(),
            flight: Topic::default(),
            newest: watch::Sender::new(Signal::default()),
            tap: OnceLock::new(),
            keeper: OnceLock::new(),
        }
    }
}

// For the backend. Every method may be called from any thread and returns quickly.
impl Hub {
    /// Something the person should see. Events reach every page in the order they are published.
    pub fn event(&self, event: UiEvent) {
        if let Some(tap) = self.tap.get() {
            tap(&event);
        }
        self.events.publish(&event);
    }

    /// Something for the history that no event tells of, because nothing has happened.
    pub fn keep(&self, item: HistoryItem) {
        if let Some(keeper) = self.keeper.get() {
            keeper(item);
        }
    }

    /// The live voice, as often as it is measured. Pages get the newest value at most 60 times a second.
    /// Takes a short lock, so call it from an ordinary thread and not from the audio callback.
    pub fn signal(&self, signal: Signal) {
        self.newest.send_if_modified(|old| {
            let changed = *old != signal;
            *old = signal;
            changed
        });
    }

    pub fn download(&self, progress: DownloadProgress) {
        self.downloads.publish(&progress);
    }

    /// Sends nothing when nothing changed, so a backend may simply poll.
    pub fn permissions(&self, permissions: Permissions) {
        if self.permissions.lock().0.0.as_ref() != Some(&permissions) {
            self.permissions.publish(&permissions);
        }
    }

    pub fn engine(&self, status: EngineStatus) {
        if self.engine.lock().0.0.as_ref() != Some(&status) {
            self.engine.publish(&status);
        }
    }
}

// For the pages, and whoever else wants to listen. A new listener first gets what is known already.
impl Hub {
    /// Sees each event before any page does. It must not publish anything itself.
    pub(crate) fn set_tap(&self, tap: impl Fn(&UiEvent) + Send + Sync + 'static) {
        assert!(self.tap.set(Box::new(tap)).is_ok(), "the tap is set once");
    }

    /// Who writes the history. It must not publish anything either.
    pub(crate) fn set_keeper(&self, keeper: impl Fn(HistoryItem) + Send + Sync + 'static) {
        assert!(
            self.keeper.set(Box::new(keeper)).is_ok(),
            "the history has one keeper"
        );
    }

    pub fn on_event(&self, owner: &str, id: SubscriberId, deliver: Deliver<UiEvent>) {
        self.events.subscribe(id, owner, deliver);
    }

    pub fn on_signal(&self, owner: &str, id: SubscriberId, deliver: Deliver<Signal>) {
        self.signals.subscribe(id, owner, deliver);
    }

    pub fn on_download(&self, owner: &str, id: SubscriberId, deliver: Deliver<DownloadProgress>) {
        self.downloads.subscribe(id, owner, deliver);
    }

    pub fn on_permissions(&self, owner: &str, id: SubscriberId, deliver: Deliver<Permissions>) {
        self.permissions.subscribe(id, owner, deliver);
    }

    pub fn on_engine(&self, owner: &str, id: SubscriberId, deliver: Deliver<EngineStatus>) {
        self.engine.subscribe(id, owner, deliver);
    }

    pub(crate) fn notch(&self, notch: Option<Notch>) {
        self.notch.publish(&notch);
    }

    /// Whether the pointer is over the hollow. WebKit only follows it while its window has the keyboard.
    pub(crate) fn hover(&self, is_over: bool) {
        self.hover.publish(&is_over);
    }

    pub(crate) fn settings(&self, settings: Settings) {
        self.settings.publish(&settings);
    }

    /// Asks the open main window to go to a page.
    pub(crate) fn page(&self, page: Page) {
        self.pages.publish(&page);
    }

    /// What becomes of Tip's flight out of the tour.
    pub(crate) fn flight(&self, news: &News) {
        self.flight.publish(news);
    }

    pub(crate) fn on_flight(&self, owner: &str, id: SubscriberId, deliver: Deliver<News>) {
        self.flight.subscribe(id, owner, deliver);
    }

    pub(crate) fn on_notch(&self, owner: &str, id: SubscriberId, deliver: Deliver<Option<Notch>>) {
        self.notch.subscribe(id, owner, deliver);
    }

    pub(crate) fn on_hover(&self, owner: &str, id: SubscriberId, deliver: Deliver<bool>) {
        self.hover.subscribe(id, owner, deliver);
    }

    pub(crate) fn on_settings(&self, owner: &str, id: SubscriberId, deliver: Deliver<Settings>) {
        self.settings.subscribe(id, owner, deliver);
    }

    pub(crate) fn on_page(&self, owner: &str, id: SubscriberId, deliver: Deliver<Page>) {
        self.pages.subscribe(id, owner, deliver);
    }

    /// A page can only end its own subscriptions.
    pub(crate) fn unsubscribe(&self, owner: &str, id: SubscriberId) {
        self.drop_all(|o, i| i == id && o == owner);
    }

    /// The page was closed or loaded again.
    pub(crate) fn forget(&self, owner: &str) {
        self.drop_all(|o, _| o == owner);
    }

    fn drop_all(&self, gone: impl Fn(&str, SubscriberId) -> bool) {
        self.events.drop_where(|s| gone(&s.owner, s.id));
        self.signals.drop_where(|s| gone(&s.owner, s.id));
        self.downloads.drop_where(|s| gone(&s.owner, s.id));
        self.permissions.drop_where(|s| gone(&s.owner, s.id));
        self.engine.drop_where(|s| gone(&s.owner, s.id));
        self.notch.drop_where(|s| gone(&s.owner, s.id));
        self.hover.drop_where(|s| gone(&s.owner, s.id));
        self.settings.drop_where(|s| gone(&s.owner, s.id));
        self.pages.drop_where(|s| gone(&s.owner, s.id));
        self.flight.drop_where(|s| gone(&s.owner, s.id));
    }

    /// Passes the newest signal on, then waits out the gap. Sleeps for as long as the voice does not change.
    pub(crate) async fn pump_signals(&self) {
        let mut newest = self.newest.subscribe();
        while newest.changed().await.is_ok() {
            let signal = newest.borrow_and_update().clone();
            self.signals.publish(&signal);
            tokio::time::sleep(SIGNAL_GAP).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::EngineState;
    use contract::ui::Phase;
    use std::sync::Arc;

    type Seen<T> = Arc<Mutex<Vec<T>>>;

    fn listener<T: Clone + Send + 'static>() -> (Seen<T>, Deliver<T>) {
        let seen: Seen<T> = Arc::default();
        let writer = seen.clone();
        (
            seen,
            Box::new(move |item: &T| {
                writer.lock().unwrap().push(item.clone());
                true
            }),
        )
    }
    fn phase(phase: Phase) -> UiEvent {
        UiEvent::Phase { phase, epoch: 1 }
    }
    fn progress(id: &str, state: ModelState) -> DownloadProgress {
        DownloadProgress {
            id: id.into(),
            state,
            done_bytes: 1,
            total_bytes: 2,
            bytes_per_second: 3,
            trouble: None,
        }
    }

    #[test]
    fn a_snapshot_comes_first_and_changes_follow() {
        let hub = Hub::default();
        hub.event(phase(Phase::Listening));
        let (seen, deliver) = listener();
        hub.on_event("main", 1, deliver);
        hub.event(phase(Phase::Thinking));
        assert_eq!(
            *seen.lock().unwrap(),
            [phase(Phase::Listening), phase(Phase::Thinking)]
        );
    }

    #[test]
    fn nothing_is_lost_or_doubled_when_pages_open_during_a_storm() {
        let hub = Arc::new(Hub::default());
        let sender = std::thread::spawn({
            let hub = hub.clone();
            move || {
                (0..2_000u32).for_each(|index| {
                    hub.event(UiEvent::Step {
                        index,
                        label: String::new(),
                        ok: None,
                    })
                })
            }
        });
        let pages: Vec<_> = (0..20)
            .map(|_| {
                let (seen, deliver) = listener();
                hub.on_event("main", 1, deliver);
                seen
            })
            .collect();
        sender.join().unwrap();
        for seen in pages {
            let steps: Vec<u32> = seen
                .lock()
                .unwrap()
                .iter()
                .filter_map(|e| {
                    if let UiEvent::Step { index, .. } = e {
                        Some(*index)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(steps, (0..2_000).collect::<Vec<_>>());
        }
    }

    #[test]
    fn pages_end_only_their_own_subscriptions() {
        let hub = Hub::default();
        let (seen, deliver) = listener();
        hub.on_event("main", 7, deliver);
        hub.unsubscribe("companion", 7);
        hub.event(phase(Phase::Listening));
        assert_eq!(seen.lock().unwrap().len(), 2);
        hub.unsubscribe("main", 7);
        hub.event(phase(Phase::Thinking));
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!(
            Arc::strong_count(&seen),
            1,
            "the channel to the page is released"
        );
    }

    #[test]
    fn closed_and_reloaded_pages_are_forgotten() {
        let hub = Hub::default();
        let (seen, deliver) = listener();
        hub.on_permissions("main", 1, deliver);
        hub.on_engine("companion", 1, Box::new(|_| false));
        hub.forget("main");
        assert_eq!(Arc::strong_count(&seen), 1);
        hub.engine(EngineStatus {
            state: EngineState::Ready,
            name: "a".into(),
            detail: String::new(),
        });
        assert!(
            hub.engine.lock().1.is_empty(),
            "a dead page is dropped at the first message"
        );
    }

    #[test]
    fn only_open_downloads_are_replayed() {
        let hub = Hub::default();
        for (id, state) in [
            ("a", ModelState::Downloading),
            ("b", ModelState::Downloading),
            ("a", ModelState::Paused),
            ("b", ModelState::Ready),
        ] {
            hub.download(progress(id, state));
        }
        let (seen, deliver) = listener();
        hub.on_download("main", 1, deliver);
        assert_eq!(*seen.lock().unwrap(), [progress("a", ModelState::Paused)]);
    }

    #[test]
    fn settings_reach_both_windows_and_a_page_request_is_not_repeated_later() {
        let hub = Hub::default();
        hub.settings(Settings::default());
        let (mine, to_main) = listener();
        let (theirs, to_companion) = listener();
        hub.on_settings("main", 1, to_main);
        hub.on_settings("companion", 1, to_companion);
        let sounds_off = Settings {
            sounds: false,
            ..Settings::default()
        };
        hub.settings(sounds_off.clone());
        for seen in [mine, theirs] {
            assert_eq!(
                *seen.lock().unwrap(),
                [Settings::default(), sounds_off.clone()]
            );
        }
        hub.page(Page::Memory);
        let (seen, deliver) = listener();
        hub.on_page("main", 2, deliver);
        hub.page(Page::Apps);
        assert_eq!(*seen.lock().unwrap(), [Page::Apps]);
    }

    #[test]
    fn an_unchanged_status_is_sent_once() {
        let hub = Hub::default();
        let (seen, deliver) = listener();
        hub.on_engine("main", 1, deliver);
        let status = EngineStatus {
            state: EngineState::Starting,
            name: "a".into(),
            detail: String::new(),
        };
        hub.engine(status.clone());
        hub.engine(status);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_tap_runs_before_the_pages() {
        let hub = Hub::default();
        let order: Seen<&str> = Arc::default();
        let (first, second) = (order.clone(), order.clone());
        hub.on_event(
            "main",
            1,
            Box::new(move |_| {
                second.lock().unwrap().push("page");
                true
            }),
        );
        order.lock().unwrap().clear();
        hub.set_tap(move |_| first.lock().unwrap().push("tap"));
        hub.event(phase(Phase::Done));
        assert_eq!(*order.lock().unwrap(), ["tap", "page"]);
    }

    #[tokio::test(start_paused = true)]
    async fn signals_are_the_newest_at_most_sixty_times_a_second() {
        let hub = Arc::new(Hub::default());
        let (seen, deliver) = listener();
        hub.on_signal("companion", 1, deliver);
        let pump = tokio::spawn({
            let hub = hub.clone();
            async move { hub.pump_signals().await }
        });
        for i in 0..1_000 {
            hub.signal(Signal {
                level: i as f32,
                speaking: true,
                bands: vec![],
            });
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        let count = seen.lock().unwrap().len();
        assert!((50..=61).contains(&count), "{count} in one second");
        assert_eq!(
            seen.lock().unwrap().last().unwrap().level,
            999.0,
            "the last value always arrives"
        );

        // At rest, repeating the same value costs nothing.
        for _ in 0..100 {
            hub.signal(Signal {
                level: 999.0,
                speaking: true,
                bands: vec![],
            });
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(seen.lock().unwrap().len(), count);
        pump.abort();
    }
}
