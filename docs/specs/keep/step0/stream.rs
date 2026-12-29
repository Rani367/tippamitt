//! Tells when a window is drawn again. Keeps no picture.
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::*;

/// What came with one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// Something in the window looks different.
    New,
    /// Nothing changed.
    Same,
    /// The window or the display is gone, for now or for good.
    Nothing,
}

pub struct Ivars {
    tell: Box<dyn Fn(Drawn) + Send + Sync>,
}

define_class!(
    // SAFETY: `NSObject` has no rules for its subclasses, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "TipWindowStream"]
    #[ivars = Ivars]
    pub struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _: &SCStream, buffer: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Screen {
                (self.ivars().tell)(read(buffer));
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, _: &NSError) {
            (self.ivars().tell)(Drawn::Nothing);
        }
    }
);

impl Output {
    pub fn new(tell: impl Fn(Drawn) + Send + Sync + 'static) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars {
            tell: Box::new(tell),
        });
        // SAFETY: the plain initialiser of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

pub fn read(buffer: &CMSampleBuffer) -> Drawn {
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
    let status = unsafe { &*(SCStreamFrameInfoStatus as *const _ as *const CFString) };
    let status = facts
        .get(status)
        .and_then(|v| v.downcast::<CFNumber>().ok()?.as_i64());
    match status.map(|s| SCFrameStatus(s as isize)) {
        Some(SCFrameStatus::Complete | SCFrameStatus::Started) => Drawn::New,
        Some(SCFrameStatus::Idle) => Drawn::Same,
        _ => Drawn::Nothing,
    }
}

/// Call only with the screen permission. Stop it with `stopCaptureWithCompletionHandler`.
pub fn start(
    window: &SCWindow,
    tell: impl Fn(Drawn) + Send + Sync + 'static,
) -> Result<Retained<SCStream>, Retained<NSError>> {
    // SAFETY: new objects, configured before anything else sees them.
    unsafe {
        let filter =
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), window);
        let size = filter.contentRect().size;
        let c = SCStreamConfiguration::new();
        // Only where something changed is of interest, so a small picture will do.
        let shrink = (320.0 / size.width.max(size.height)).min(1.0);
        c.setWidth((size.width * shrink).max(2.0) as usize);
        c.setHeight((size.height * shrink).max(2.0) as usize);
        c.setMinimumFrameInterval(CMTime::new(1, 15));
        c.setQueueDepth(3);
        c.setShowsCursor(false);
        c.setIgnoreShadowsSingleWindow(true);
        let output = Output::new(tell);
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &filter,
            &c,
            Some(ProtocolObject::from_ref(&*output)),
        );
        let queue: DispatchRetained<DispatchQueue> =
            DispatchQueue::new("tip.window-stream", DispatchQueueAttr::SERIAL);
        stream.addStreamOutput_type_sampleHandlerQueue_error(
            ProtocolObject::from_ref(&*output),
            SCStreamOutputType::Screen,
            Some(&queue),
        )?;
        stream.startCaptureWithCompletionHandler(Some(&RcBlock::new(|_: *mut NSError| {})));
        Ok(stream)
    }
}
