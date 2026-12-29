//! Tells when a window is drawn again. Looks at no picture and keeps none.

use super::{Teller, eyes::Knock};
use crate::capture;
use block2::RcBlock;
use contract::Notice;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCFrameStatus, SCStream, SCStreamConfiguration, SCStreamDelegate,
    SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType, SCWindow,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

/// What came with one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drawn {
    /// Something in the window looks different.
    New,
    /// Nothing changed.
    Same,
    /// The window or the display is gone, for now or for good.
    Nothing,
}

const SEEING: u8 = 0;
const BLIND: u8 = 1;
const ENDED: u8 = 2;

/// What the callbacks know. They run on a queue of their own.
struct Sight {
    state: AtomicU8,
    teller: Arc<Teller>,
    knock: Knock,
}

impl Sight {
    fn drawn(&self, what: Drawn) {
        let now = match what {
            Drawn::New | Drawn::Same => SEEING,
            Drawn::Nothing => BLIND,
        };
        let before = self
            .state
            .try_update(SeqCst, SeqCst, |s| (s != ENDED).then_some(now));
        if what == Drawn::New {
            self.teller.say(Notice::Changed);
        }
        if before == Ok(SEEING) && now == BLIND {
            // The rhythm of its looks depends on this.
            self.knock.knock();
        }
    }

    fn ended(&self) {
        self.state.store(ENDED, SeqCst);
        self.knock.knock();
    }
}

define_class!(
    // SAFETY: `NSObject` has no rules for its subclasses, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Arc<Sight>]
    struct Output;

    // SAFETY: nothing beyond what `NSObject` does.
    unsafe impl NSObjectProtocol for Output {}

    // SAFETY: the signature is the one of the protocol.
    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _: &SCStream, buffer: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Screen {
                self.ivars().drawn(read(buffer));
            }
        }
    }

    // SAFETY: the signature is the one of the protocol.
    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, _: &NSError) {
            self.ivars().ended();
        }
    }
);

impl Output {
    fn new(sight: Arc<Sight>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(sight);
        // SAFETY: the plain initialiser of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

fn read(buffer: &CMSampleBuffer) -> Drawn {
    // SAFETY: asks for the attachments that are there, and makes none.
    let Some(all) = (unsafe { buffer.sample_attachments_array(false) }) else {
        return Drawn::Nothing;
    };
    // SAFETY: the header documents an array of dictionaries with string keys.
    let all = unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(all) };
    let Some(facts) = all.iter().next() else {
        return Drawn::Nothing;
    };
    // SAFETY: an immutable constant, and `NSString` is toll-free bridged to `CFString`.
    let key = unsafe { &*std::ptr::from_ref(SCStreamFrameInfoStatus).cast::<CFString>() };
    let status = facts
        .get(key)
        .and_then(|v| v.downcast::<CFNumber>().ok()?.as_i64());
    meaning(status)
}

fn meaning(status: Option<i64>) -> Drawn {
    match status.map(|s| SCFrameStatus(s as isize)) {
        Some(SCFrameStatus::Complete | SCFrameStatus::Started) => Drawn::New,
        Some(SCFrameStatus::Idle) => Drawn::Same,
        _ => Drawn::Nothing,
    }
}

/// Dropping it ends it.
pub(super) struct Stream {
    stream: Retained<SCStream>,
    sight: Arc<Sight>,
    /// The stream does not promise to keep it.
    _output: Retained<Output>,
}

impl Stream {
    /// Call only with the screen permission. `None` if macOS does not want to, and then looking now and then has to do.
    pub fn start(id: u32, teller: Arc<Teller>, knock: Knock) -> Option<Self> {
        const PATIENCE: Duration = Duration::from_secs(2);
        let content = capture::shareable_content(Instant::now() + PATIENCE)
            .inspect_err(|error| tracing::debug!(%error, "no stream of the window"))
            .ok()?;
        // SAFETY: plain property reads on live objects.
        let window = unsafe { content.windows().iter().find(|w| w.windowID() == id) }?;
        let sight = Arc::new(Sight {
            state: AtomicU8::new(SEEING),
            teller,
            knock,
        });
        let output = Output::new(sight.clone());
        let stream = open(&window, &output, sight.clone())
            .inspect_err(|e| tracing::debug!(code = e.code(), "no stream of the window"))
            .ok()?;
        Some(Self {
            stream,
            sight,
            _output: output,
        })
    }

    pub fn is_seeing(&self) -> bool {
        self.sight.state.load(SeqCst) == SEEING
    }

    pub fn has_ended(&self) -> bool {
        self.sight.state.load(SeqCst) == ENDED
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: stopping a stream that has ended already only reports an error, which nobody waits for.
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

/// Only whether something changed is of interest, so a small picture will do.
fn picture_size(w: f64, h: f64) -> (usize, usize) {
    const LONGEST: f64 = 320.0;
    let shrink = (LONGEST / w.max(h).max(1.0)).min(1.0);
    let side = |s: f64| (s * shrink).max(2.0) as usize;
    (side(w), side(h))
}

fn open(
    window: &SCWindow,
    output: &Output,
    sight: Arc<Sight>,
) -> Result<Retained<SCStream>, Retained<NSError>> {
    /// More would cost more, and nobody could react any faster.
    const FRAMES_A_SECOND: i32 = 15;
    let started = RcBlock::new(move |error: *mut NSError| {
        if !error.is_null() {
            sight.ended();
        }
    });
    // SAFETY: new objects, configured before anything else sees them. The block is copied and holds only what may be used
    // on any thread.
    unsafe {
        let filter =
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), window);
        let size = filter.contentRect().size;
        let (width, height) = picture_size(size.width, size.height);
        let c = SCStreamConfiguration::new();
        c.setWidth(width);
        c.setHeight(height);
        c.setMinimumFrameInterval(CMTime::new(1, FRAMES_A_SECOND));
        c.setQueueDepth(3);
        c.setShowsCursor(false);
        c.setIgnoreShadowsSingleWindow(true);
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &filter,
            &c,
            Some(ProtocolObject::from_ref(output)),
        );
        let queue: DispatchRetained<DispatchQueue> =
            DispatchQueue::new("tip.window-stream", DispatchQueueAttr::SERIAL);
        stream.addStreamOutput_type_sampleHandlerQueue_error(
            ProtocolObject::from_ref(output),
            SCStreamOutputType::Screen,
            Some(&queue),
        )?;
        stream.startCaptureWithCompletionHandler(Some(&started));
        Ok(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_frames_with_something_new_count() {
        let status = |s: SCFrameStatus| Some(s.0 as i64);
        assert_eq!(meaning(status(SCFrameStatus::Complete)), Drawn::New);
        assert_eq!(meaning(status(SCFrameStatus::Started)), Drawn::New);
        assert_eq!(meaning(status(SCFrameStatus::Idle)), Drawn::Same);
        for s in [
            SCFrameStatus::Blank,
            SCFrameStatus::Suspended,
            SCFrameStatus::Stopped,
        ] {
            assert_eq!(meaning(status(s)), Drawn::Nothing);
        }
        assert_eq!(meaning(None), Drawn::Nothing);
    }

    #[test]
    fn the_picture_is_small_and_never_empty() {
        assert_eq!(picture_size(1600.0, 800.0), (320, 160));
        assert_eq!(picture_size(200.0, 100.0), (200, 100));
        assert_eq!(picture_size(0.0, 0.0), (2, 2));
        assert_eq!(picture_size(3000.0, 1.0), (320, 2));
    }
}
