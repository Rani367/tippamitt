//! Looks on until something has come: words in a window, a change, or the end of a download. Every request that waits has
//! one of these beside the session, so a busy window never keeps the session from hearing the person.

use super::turn::says;
use crate::effects::all_named;
use crate::grammar::takes_text;
use crate::share::Share;
use crate::snapshot::{is_clock, quote};
use crate::witness::letters;
use crate::world::{blocking, joined};
use contract::{
    AppInfo, ControlError, Cue, Element, Loading, Notice, Perceive, Ref, Snapshot, Tell, Then,
    Watched, WindowRef, say,
};
use policy::{clean, shorten};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
    task::JoinSet,
    time::{sleep_until, timeout},
};

/// What is waited for, and what is to be done then.
#[derive(Clone, Debug)]
pub(super) struct Awaited {
    pub until: Cue,
    pub text: String,
    pub then: Then,
    /// Downloads belong to no window.
    pub place: Option<(AppInfo, WindowRef)>,
}

impl Awaited {
    pub fn app(&self) -> String {
        let app = self.place.as_ref().map(|(app, _)| app.name.as_str());
        shorten(&clean(app.unwrap_or_default()), 60)
    }

    pub fn text(&self) -> String {
        shorten(&clean(&self.text), 60)
    }

    /// What the person reads while it is waited for.
    pub fn words(&self) -> String {
        let (text, app) = (self.text(), self.app());
        match (self.until, self.then) {
            (Cue::Appears, Then::Click) => {
                say!(
                    "I’ll click “{text}” when it appears in {app}",
                    text = text,
                    app = app
                )
            }
            (Cue::Appears, Then::Tell) => {
                say!(
                    "I’ll tell you when “{text}” appears in {app}",
                    text = text,
                    app = app
                )
            }
            (Cue::Appears, Then::GoOn) => {
                say!(
                    "I’ll go on when “{text}” appears in {app}",
                    text = text,
                    app = app
                )
            }
            (Cue::Gone, Then::GoOn) => {
                say!(
                    "I’ll go on when “{text}” is gone in {app}",
                    text = text,
                    app = app
                )
            }
            (Cue::Gone, _) => {
                say!(
                    "I’ll tell you when “{text}” is gone in {app}",
                    text = text,
                    app = app
                )
            }
            (Cue::Changes, Then::GoOn) => {
                say!("I’ll go on when something changes in {app}", app = app)
            }
            (Cue::Changes, _) => {
                say!("I’ll tell you when something changes in {app}", app = app)
            }
            (Cue::Download, Then::GoOn) => say!("I’ll go on when the download is done"),
            (Cue::Download, _) => say!("I’ll tell you when the download is done"),
        }
    }

    /// The same for the model.
    pub fn told(&self) -> String {
        let text = quote(&self.text, 80);
        match self.until {
            Cue::Appears => format!("{text} appears"),
            Cue::Gone => format!("{text} is gone"),
            Cue::Changes => "something changes".into(),
            Cue::Download => "the download is done".into(),
        }
    }
}

/// How a wait ends.
#[derive(Debug)]
pub(super) enum Met {
    /// It has come. `r` is what appeared, if exactly one thing can be clicked, and `window` where that was.
    Yes {
        r: Option<Ref>,
        window: Option<WindowRef>,
        detail: String,
    },
    /// It cannot come any more.
    Lost(String),
}

/// Somebody who looks on for one request, and has begun to. Dropping it ends that.
#[derive(Debug)]
pub(super) struct Watch {
    pub what: Awaited,
    /// How it ends.
    pub coming: JoinSet<Met>,
}

impl Watch {
    fn new(what: Awaited, coming: impl Future<Output = Met> + Send + 'static) -> Self {
        const LONGEST: Duration = Duration::from_secs(12 * 60 * 60);
        let mut all = JoinSet::new();
        all.spawn(async move {
            let met = timeout(LONGEST, coming).await;
            met.unwrap_or_else(|_| {
                Met::Lost(say!("I stopped waiting, because nothing came for 12 hours"))
            })
        });
        Self { what, coming: all }
    }

    /// Looks at the window that was in front, which showed `first`, and at others that its app opens beside `open`.
    pub fn window(
        perceive: Arc<dyn Perceive>,
        pace: super::Pace,
        what: Awaited,
        open: HashSet<WindowRef>,
        first: &Snapshot,
    ) -> Self {
        let lookout = Lookout {
            perceive,
            what: what.clone(),
            app: first.app.clone(),
            start: first.window.window,
            known: open,
            first: Facets::of(first),
            pace,
        };
        Self::new(what, lookout.run())
    }

    /// Follows the downloads that run, or the one that is called so. `None` if there is none. Dropping `eyes` would end
    /// the notices.
    pub fn downloads(
        text: &str,
        then: Then,
        mut notices: UnboundedReceiver<Notice>,
        eyes: Box<dyn Send>,
    ) -> Option<Self> {
        let mut early = Vec::new();
        while let Ok(notice) = notices.try_recv() {
            early.push(notice);
        }
        let mut names = early.iter().filter_map(|n| match n {
            Notice::Download { name, .. } => Some(letters(name)),
            _ => None,
        });
        let wanted = letters(text);
        let is_named = !wanted.is_empty() && names.clone().any(|n| n.contains(&wanted));
        names.next()?;
        let only = is_named.then_some(wanted);
        let what = Awaited {
            until: Cue::Download,
            text: text.into(),
            then,
            place: None,
        };
        Some(Self::new(what, async move {
            let met = follow_downloads(only.as_deref(), early, notices).await;
            drop(eyes);
            met
        }))
    }
}

pub(super) fn teller(tell: UnboundedSender<Notice>) -> Tell {
    Box::new(move |notice| {
        // Nobody is interested any more.
        _ = tell.send(notice);
    })
}

/// Until one of them has ended. With `only`, the one whose name has these letters. `early` was told already.
async fn follow_downloads(
    only: Option<&str>,
    early: Vec<Notice>,
    mut notices: UnboundedReceiver<Notice>,
) -> Met {
    let mut early = early.into_iter();
    let mut shares: HashMap<u64, f32> = HashMap::new();
    loop {
        let next = match early.next() {
            Some(notice) => Some(notice),
            None => notices.recv().await,
        };
        let Some(notice) = next else {
            return Met::Lost(say!("I cannot follow the download any more"));
        };
        let Notice::Download {
            id,
            name,
            share,
            state,
        } = notice
        else {
            continue;
        };
        if only.is_some_and(|only| !letters(&name).contains(only)) {
            continue;
        }
        if let Some(share) = share {
            shares.insert(id, share);
        }
        let name = shorten(&clean(&name), 80);
        match state {
            Loading::Running => {}
            Loading::Finished => {
                return Met::Yes {
                    r: None,
                    window: None,
                    detail: say!("{name} has finished downloading", name = name),
                };
            }
            Loading::Ended => {
                return Met::Lost(match shares.get(&id) {
                    Some(share) => say!(
                        "The download of {name} stopped at {percent}%",
                        name = name,
                        percent = (share.clamp(0.0, 1.0) * 100.0).floor()
                    ),
                    None => say!("The download of {name} stopped", name = name),
                });
            }
        }
    }
}

/// Looks at one window, and at others that its app opens meanwhile.
struct Lookout {
    perceive: Arc<dyn Perceive>,
    what: Awaited,
    app: AppInfo,
    start: WindowRef,
    /// Windows that the app had open at the start.
    known: HashSet<WindowRef>,
    first: Facets,
    pace: super::Pace,
}

/// What a window says, without what the person does in it, such as typing and selecting.
#[derive(PartialEq, Eq)]
struct Facets(HashSet<String>);

impl Facets {
    fn of(s: &Snapshot) -> Self {
        let says = s
            .elements
            .iter()
            .filter(|e| !takes_text(e) && !e.secure && e.role != "progress" && !is_clock(&e.name));
        Self(says.map(facet).chain([s.window.title.clone()]).collect())
    }
}

fn facet(e: &Element) -> String {
    let value = e.value.as_deref().unwrap_or_default();
    format!("{} {value} {:?}", e.name, e.states.checked)
}

/// One look.
#[derive(Default)]
struct Reading {
    windows: Vec<Snapshot>,
    /// The window of the start is no longer there.
    is_closed: bool,
    /// The app has no window at all.
    is_empty: bool,
}

/// What has to be seen twice before it counts, and since when it is so.
#[derive(Default)]
struct Doubts {
    gone: Option<Instant>,
    several: Option<Instant>,
    closed: Option<Instant>,
}

impl Lookout {
    async fn run(self) -> Met {
        let start = self.start;
        let (tell, mut notices) = unbounded_channel();
        let mut eyes: HashMap<WindowRef, Option<Box<dyn Send>>> = HashMap::new();
        eyes.insert(start, self.open_eyes(start, tell.clone()).await);
        let (mut share, mut doubts) = (Share::default(), Doubts::default());
        let mut has_closed = false;
        let mut due = Instant::now();
        loop {
            tokio::select! {
                biased;
                notice = notices.recv() => {
                    has_closed |= matches!(notice, Some((window, Notice::Gone)) if window == start);
                    due = due.min(share.noticed(Instant::now()));
                    continue;
                }
                _ = sleep_until(due.into()) => {}
            }
            let began = Instant::now();
            let reading = self.read().await;
            let end = Instant::now();
            share.has_read(end, end - began);
            // Without somebody to tell, a window may only be on another desktop, so it takes longer to be sure.
            let is_blind = eyes.values().any(Option::is_none);
            let sure = match (has_closed, is_blind) {
                (true, _) => Some(self.pace.second_look),
                (false, true) => Some(self.pace.slow_look * 3),
                (false, false) => None,
            };
            if let Some(met) = self.compare(&reading, &mut doubts, sure, end) {
                return met;
            }
            let windows = reading.windows.iter().map(|s| s.window.window);
            let new: Vec<WindowRef> = windows.filter(|w| !eyes.contains_key(w)).collect();
            for window in new {
                eyes.insert(window, self.open_eyes(window, tell.clone()).await);
            }
            // Something may have been missed, and without eyes this is the only way. Those on a closed window see nothing of
            // the next one that its app opens.
            let mut rest = if is_blind || has_closed {
                self.pace.slow_look
            } else {
                self.pace.rare_look
            };
            if doubts.gone.is_some() || doubts.closed.is_some() {
                rest = rest.min(self.pace.second_look);
            }
            if doubts.several.is_some() {
                rest = rest.min(self.pace.slow_look);
            }
            due = end + rest;
        }
    }

    /// `None` if nothing on this Mac can tell. It is looked at now and then instead.
    async fn open_eyes(
        &self,
        window: WindowRef,
        tell: UnboundedSender<(WindowRef, Notice)>,
    ) -> Option<Box<dyn Send>> {
        let perceive = self.perceive.clone();
        let tell: Tell = Box::new(move |notice| {
            // Nobody is interested any more.
            _ = tell.send((window, notice));
        });
        let eyes = blocking(move || perceive.watch(Watched::Window(window), tell)).await;
        joined(eyes)
            .inspect_err(|e| tracing::debug!(error = %e, "looking now and then instead"))
            .ok()
    }

    async fn read(&self) -> Reading {
        const MOST_NEW: usize = 3;
        let (perceive, known) = (self.perceive.clone(), self.known.clone());
        let (start, app) = (self.start, self.app.clone());
        let deadline = self.pace.snapshot_deadline;
        let reading = blocking(move || {
            let open = perceive.windows()?;
            let open = open.into_iter().filter(|(a, _)| *a == app);
            let open: Vec<WindowRef> = open.map(|(_, w)| w.window).collect();
            let new = open.iter().filter(|w| **w != start && !known.contains(w));
            let mut reading = Reading {
                is_empty: open.is_empty(),
                ..Reading::default()
            };
            for window in [&start].into_iter().chain(new.take(MOST_NEW)) {
                match perceive.snapshot_of(*window, deadline) {
                    Ok(mut s) => {
                        policy::shield(&mut s.elements);
                        reading.windows.push(s);
                    }
                    Err(e) => {
                        tracing::debug!(error = %e, "could not look at {window}");
                        let is_slow = matches!(e, ControlError::AppHung { .. });
                        reading.is_closed |= *window == start && !open.contains(window) && !is_slow;
                    }
                }
            }
            // Behind the lock screen, apps seem to have no windows.
            if perceive.entry().protected {
                reading.is_closed = false;
            }
            Ok(reading)
        });
        joined(reading.await).unwrap_or_default()
    }

    fn compare(
        &self,
        now: &Reading,
        doubts: &mut Doubts,
        sure: Option<Duration>,
        at: Instant,
    ) -> Option<Met> {
        let (text, app) = (self.what.text(), self.what.app());
        let has_come = |r, window, detail| {
            Some(Met::Yes {
                r,
                window: Some(window),
                detail,
            })
        };
        // Whether something has been so for a while. It has to be so without a break.
        let since = |doubt: &mut Option<Instant>, is_so: bool, long: Duration| {
            if !is_so {
                *doubt = None;
                return false;
            }
            at.duration_since(*doubt.get_or_insert(at)) >= long
        };
        // `sure` is how long the window has to be missing before it counts as closed, if it can at all.
        let is_closed = now.is_closed && sure.is_some();
        let is_over = since(
            &mut doubts.closed,
            is_closed && now.is_empty,
            sure.unwrap_or_default(),
        );
        let shows = |s: &&Snapshot| says(&self.what.text, s);
        match self.what.until {
            Cue::Appears if self.what.then == Then::Click => {
                let named = now.windows.iter().flat_map(|s| {
                    let named = all_named(&self.what.text, false, s);
                    named.into_iter().map(|r| (r, s.window.window))
                });
                let named: Vec<(Ref, WindowRef)> = named.collect();
                if let [(r, window)] = named.as_slice() {
                    let detail = say!("“{text}” appeared in {app}", text = text, app = app);
                    return has_come(Some(*r), *window, detail);
                }
                let first = named.first().map(|(_, window)| *window);
                if since(&mut doubts.several, named.len() > 1, self.pace.unclear)
                    && let Some(window) = first
                {
                    let detail = say!(
                        "“{text}” appeared more than once in {app}",
                        text = text,
                        app = app
                    );
                    return has_come(None, window, detail);
                }
            }
            Cue::Appears => {
                if let Some(s) = now.windows.iter().find(shows) {
                    let detail = say!("“{text}” appeared in {app}", text = text, app = app);
                    return has_come(None, s.window.window, detail);
                }
            }
            Cue::Gone => {
                let is_gone = !now.windows.iter().any(|s| s.partial || shows(&s))
                    && (!now.windows.is_empty() || (is_closed && !now.is_empty));
                // Pages are empty for a moment while they load.
                if since(&mut doubts.gone, is_gone, self.pace.second_look) {
                    let window = now.windows.first().map(|s| s.window.window);
                    return Some(Met::Yes {
                        r: None,
                        window,
                        detail: say!("“{text}” is gone in {app}", text = text, app = app),
                    });
                }
            }
            Cue::Changes => {
                let mut all = now.windows.iter();
                if let Some(s) = all.find(|s| s.window.window == self.start) {
                    let facets = Facets::of(s);
                    // What is missing says nothing if the reading was cut short.
                    let is_same =
                        facets == self.first || (s.partial && facets.0.is_subset(&self.first.0));
                    if !is_same {
                        return has_come(None, s.window.window, self.news(s, &facets));
                    }
                }
            }
            Cue::Download => {}
        }
        is_over.then(|| {
            Met::Lost(match self.what.until {
                Cue::Changes => say!("{app} was closed before anything changed", app = app),
                _ => say!(
                    "{app} was closed while I waited for “{text}”",
                    app = app,
                    text = text
                ),
            })
        })
    }

    /// What is new in a window, in its own words.
    fn news(&self, s: &Snapshot, now: &Facets) -> String {
        let app = self.what.app();
        let is_new = |e: &&Element| {
            let facet = facet(e);
            now.0.contains(&facet) && !self.first.0.contains(&facet)
        };
        let words = s.elements.iter().filter(is_new).map(|e| {
            let value = e.value.as_deref().unwrap_or_default();
            clean(if value.is_empty() { &e.name } else { value })
        });
        match words.max_by_key(|w| w.chars().count()) {
            Some(words) if !words.is_empty() => say!(
                "New in {app}: “{text}”",
                app = app,
                text = shorten(&words, 120)
            ),
            _ => say!("Something changed in {app}", app = app),
        }
    }
}
