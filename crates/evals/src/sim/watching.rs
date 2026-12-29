//! Tells what has changed while Tip waits. Nothing on the pretend Mac changes by itself, so it is enough to compare after
//! every input and after everything that a task's script does.

use super::{
    AppId, Mac, Sim,
    bridge::{failed, lock},
    shared::Download,
};
use contract::{ControlError, Loading, Notice, Tell, Watched, WindowRef};
use std::sync::{Arc, Mutex, Weak};

/// The state that the listener knows.
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// A digest of the window. `None` once it is gone.
    Window(Option<u64>),
    Download(f32, Loading),
}

pub(super) struct Watcher {
    what: What,
    tell: Tell,
    known: Mutex<Vec<Known>>,
}

enum What {
    Window(AppId, String),
    Downloads,
}

impl Watcher {
    fn look(&self, mac: &Mac) -> Vec<Known> {
        match &self.what {
            What::Window(app, key) => vec![Known::Window(mac.digest_of(*app, key))],
            What::Downloads => {
                let state = |d: &Download| Known::Download(d.share, d.state);
                mac.shared.downloads.iter().map(state).collect()
            }
        }
    }

    /// What is new, compared with what was known.
    fn news(&self, mac: &Mac) -> Vec<Notice> {
        let now = self.look(mac);
        let old = std::mem::replace(&mut *lock(&self.known), now.clone());
        let is_new = |(i, now): &(usize, &Known)| old.get(*i) != Some(*now);
        now.iter()
            .enumerate()
            .filter(is_new)
            .filter_map(|(i, now)| match now {
                Known::Window(Some(_)) => Some(Notice::Changed),
                Known::Window(None) => Some(Notice::Gone),
                Known::Download(..) => notice(i, mac.shared.downloads.get(i)?),
            })
            .collect()
    }
}

fn notice(id: usize, d: &Download) -> Option<Notice> {
    Some(Notice::Download {
        id: id as u64,
        name: d.name.into(),
        share: Some(d.share),
        state: d.state,
    })
}

impl Sim {
    /// The state may be different now. The listeners are called without any lock, because they may look at once.
    pub(super) fn announce(&self) {
        let watchers: Vec<Arc<Watcher>> = {
            let mut all = lock(&self.watchers);
            all.retain(|w| w.strong_count() > 0);
            all.iter().filter_map(Weak::upgrade).collect()
        };
        for w in watchers {
            let news = w.news(&lock(&self.inner).mac);
            news.into_iter().for_each(|n| (w.tell)(n));
        }
    }

    pub(super) fn listen(&self, what: Watched, tell: Tell) -> Result<Box<dyn Send>, ControlError> {
        let what = match what {
            Watched::Downloads => What::Downloads,
            Watched::Window(w) => {
                let (app, key) = self.window(w)?;
                What::Window(app, key)
            }
        };
        let watcher = Arc::new(Watcher {
            what,
            tell,
            known: Mutex::default(),
        });
        let running: Vec<Notice> = {
            let inner = lock(&self.inner);
            *lock(&watcher.known) = watcher.look(&inner.mac);
            let all = inner.mac.shared.downloads.iter().enumerate();
            let runs = all.filter(|(_, d)| d.state == Loading::Running);
            runs.filter_map(|(i, d)| notice(i, d)).collect()
        };
        lock(&self.watchers).push(Arc::downgrade(&watcher));
        if matches!(watcher.what, What::Downloads) {
            // Those that are under way already are told of at once, as by macOS.
            running.into_iter().for_each(|n| (watcher.tell)(n));
        }
        Ok(Box::new(watcher))
    }

    pub(super) fn window(&self, w: WindowRef) -> Result<(AppId, String), ControlError> {
        let inner = lock(&self.inner);
        let known = inner.window_of(w).ok_or(ControlError::WindowChanged)?;
        if inner.mac.view(known.0, &known.1).is_none() {
            return Err(failed("this window is closed"));
        }
        Ok(known)
    }
}
