//! Downloads that a browser announces to the rest of the Mac. No file or folder is opened.
//!
//! macOS calls everything here on the main thread, so all of it lives there.

use super::Teller;
use block2::RcBlock;
use contract::{ControlError, Loading, Notice, Tell};
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol},
};
use objc2_foundation::{
    NSDictionary, NSFileManager, NSKeyValueChangeKey, NSKeyValueObservingOptions, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSProgress, NSProgressFileOperationKindCopying,
    NSProgressFileOperationKindKey, NSProgressFileURLKey, NSProgressUnpublishingHandler,
    NSSearchPathDirectory, NSSearchPathDomainMask, NSString, NSURL, ns_string,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::NonNull,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

/// Ends when it is dropped.
pub(crate) struct Listening {
    id: u64,
    teller: Arc<Teller>,
}

/// Which files belong to something unfinished.
const UNFINISHED: [&str; 3] = [".crdownload", ".download", ".part"];
/// A share of the whole that counts as all of it.
const WHOLE: f64 = 0.999;

static LAST: AtomicU64 = AtomicU64::new(0);

fn new_id() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

thread_local! {
    /// By the id of its [`Listening`]. Only the main thread has any.
    static OPEN: RefCell<HashMap<u64, Subscription>> = RefCell::default();
}

struct Subscription {
    subscriber: Retained<AnyObject>,
    /// What is running now. Shared with the callbacks.
    running: Rc<RefCell<HashMap<u64, Retained<Follower>>>>,
}

pub(super) fn watch(tell: Tell) -> Result<Listening, ControlError> {
    let folder = NSFileManager::defaultManager()
        .URLsForDirectory_inDomains(
            NSSearchPathDirectory::DownloadsDirectory,
            NSSearchPathDomainMask::UserDomainMask,
        )
        .firstObject()
        .and_then(|url| url.path())
        .ok_or_else(|| ControlError::NotFound {
            what: "the Downloads folder".into(),
        })?;
    Ok(watch_in(folder.to_string().into(), tell))
}

/// Everything that is announced for files in this folder.
pub(crate) fn watch_in(folder: PathBuf, tell: Tell) -> Listening {
    let teller = Teller::new(tell);
    let listening = Listening {
        id: new_id(),
        teller: teller.clone(),
    };
    let id = listening.id;
    DispatchQueue::main().exec_async(move || {
        let subscription = Subscription::open(&folder, teller);
        OPEN.with_borrow_mut(|open| open.insert(id, subscription));
    });
    listening
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.teller.hush();
        let id = self.id;
        // The queue keeps the order, so this always comes after the beginning.
        DispatchQueue::main().exec_async(move || {
            let ended = OPEN.with_borrow_mut(|open| open.remove(&id));
            drop(ended);
        });
    }
}

impl Subscription {
    fn open(folder: &Path, teller: Arc<Teller>) -> Self {
        let running: Rc<RefCell<HashMap<u64, Retained<Follower>>>> = Default::default();
        let url = NSURL::fileURLWithPath_isDirectory(
            &NSString::from_str(&folder.to_string_lossy()),
            true,
        );
        let all = running.clone();
        let began = RcBlock::new(move |progress: NonNull<NSProgress>| {
            // SAFETY: macOS passes a live object.
            let Some(progress) = (unsafe { Retained::retain(progress.as_ptr()) }) else {
                return std::ptr::null_mut();
            };
            if !is_download(&progress) {
                return std::ptr::null_mut();
            }
            let id = new_id();
            let follower = Follower::begin(id, progress, teller.clone());
            all.borrow_mut().insert(id, follower);
            let all = all.clone();
            let over = RcBlock::new(move || {
                let follower = all.borrow_mut().remove(&id);
                if let Some(follower) = follower {
                    follower.end();
                }
            });
            autoreleased(over)
        });
        // SAFETY: the block is copied, and it is called on this thread, the main one.
        let subscriber = unsafe {
            NSProgress::addSubscriberForFileURL_withPublishingHandler(&url, RcBlock::as_ptr(&began))
        };
        Self {
            subscriber,
            running,
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: the object that adding a subscriber returned, removed once.
        unsafe { NSProgress::removeSubscriber(&self.subscriber) };
        // Whatever still runs is not watched any more, and its observer has to leave before it goes.
        let left = std::mem::take(&mut *self.running.borrow_mut());
        for follower in left.values() {
            follower.leave();
        }
    }
}

/// Whoever calls a block does not own the object that it returns.
fn autoreleased(block: RcBlock<dyn Fn()>) -> NSProgressUnpublishingHandler {
    let block = RcBlock::into_raw(block);
    // SAFETY: a block is an object, and this is the one reference that `into_raw` gave up.
    if let Some(owned) = unsafe { Retained::from_raw(block.cast::<AnyObject>()) } {
        let _ = Retained::autorelease_ptr(owned);
    }
    block
}

/// Finder announces copies into the folder in the same way.
fn is_download(progress: &NSProgress) -> bool {
    // SAFETY: immutable constants exported by Foundation.
    let (key, copying) = unsafe {
        (
            NSProgressFileOperationKindKey,
            NSProgressFileOperationKindCopying,
        )
    };
    let kind = progress.userInfo().objectForKey(key);
    kind.and_then(|k| k.downcast::<NSString>().ok())
        .is_none_or(|k| *k != *copying)
}

struct Facts {
    id: u64,
    progress: Retained<NSProgress>,
    teller: Arc<Teller>,
    /// The last percent that was told.
    told: Cell<Option<i64>>,
    is_watching: Cell<bool>,
}

define_class!(
    // SAFETY: `NSObject` has no rules for its subclasses, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Facts]
    struct Follower;

    // SAFETY: nothing beyond what `NSObject` does.
    unsafe impl NSObjectProtocol for Follower {}

    impl Follower {
        // SAFETY: the signature is the one of `NSObject`.
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(
            &self,
            _: Option<&NSString>,
            _: Option<&AnyObject>,
            _: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _: *mut c_void,
        ) {
            self.tell_share();
        }
    }
);

impl Follower {
    fn begin(id: u64, progress: Retained<NSProgress>, teller: Arc<Teller>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Facts {
            id,
            progress,
            teller,
            told: Cell::new(None),
            is_watching: Cell::new(true),
        });
        // SAFETY: the plain initialiser of `NSObject`.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        // SAFETY: `leave` takes the observer away before either object goes, and there is no context.
        unsafe {
            this.ivars()
                .progress
                .addObserver_forKeyPath_options_context(
                    &this,
                    ns_string!("fractionCompleted"),
                    NSKeyValueObservingOptions::empty(),
                    std::ptr::null_mut(),
                );
        }
        this.tell_share();
        this
    }

    fn share(&self) -> Option<f64> {
        let progress = &self.ivars().progress;
        (!progress.isIndeterminate()).then(|| progress.fractionCompleted().clamp(0.0, 1.0))
    }

    /// Whole percents only. Browsers report far more often.
    fn tell_share(&self) {
        let share = self.share();
        let percent = share.map_or(-1, |s| (s * 100.0) as i64);
        if self.ivars().told.replace(Some(percent)) != Some(percent) {
            self.tell(share, Loading::Running);
        }
    }

    fn tell(&self, share: Option<f64>, state: Loading) {
        let facts = self.ivars();
        facts.teller.say(Notice::Download {
            id: facts.id,
            name: name_of(&facts.progress),
            share: share.map(|s| s as f32),
            state,
        });
    }

    /// Nobody announces it any more. macOS does not say why, so the last share decides.
    fn end(&self) {
        self.leave();
        let share = self.share();
        self.tell(share, ending(share));
    }

    fn leave(&self) {
        if self.ivars().is_watching.replace(false) {
            // SAFETY: it was added in `begin` and is removed once.
            unsafe {
                self.ivars()
                    .progress
                    .removeObserver_forKeyPath(self, ns_string!("fractionCompleted"));
            }
        }
    }
}

/// A download of unknown size ends the same way whether it is complete or not, so nothing is claimed about it.
fn ending(share: Option<f64>) -> Loading {
    if share.is_some_and(|s| s >= WHOLE) {
        Loading::Finished
    } else {
        Loading::Ended
    }
}

/// `fileURL` of what macOS passes on is empty. The dictionary has it.
fn name_of(progress: &NSProgress) -> String {
    // SAFETY: an immutable constant exported by Foundation.
    let key = unsafe { NSProgressFileURLKey };
    let url = progress.userInfo().objectForKey(key);
    let name = url
        .and_then(|u| u.downcast::<NSURL>().ok())
        .and_then(|u| u.lastPathComponent())
        .map(|n| n.to_string())
        .unwrap_or_default();
    finished_name(&crate::text::line(&name, crate::text::MAX_NAME)).to_owned()
}

fn finished_name(name: &str) -> &str {
    let cut = |end: &&str| name.strip_suffix(*end).filter(|n| !n.is_empty());
    UNFINISHED.iter().find_map(cut).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_called_what_they_will_be_called() {
        for (now, later) in [
            ("Xcode.dmg.crdownload", "Xcode.dmg"),
            ("Xcode.dmg.download", "Xcode.dmg"),
            ("film.mkv.part", "film.mkv"),
            ("notes.pdf", "notes.pdf"),
            (".part", ".part"),
            ("", ""),
        ] {
            assert_eq!(finished_name(now), later);
        }
    }

    #[test]
    fn only_a_whole_download_is_finished() {
        assert_eq!(ending(Some(1.0)), Loading::Finished);
        assert_eq!(ending(Some(0.9995)), Loading::Finished);
        assert_eq!(ending(Some(0.98)), Loading::Ended);
        assert_eq!(ending(None), Loading::Ended);
    }
}
