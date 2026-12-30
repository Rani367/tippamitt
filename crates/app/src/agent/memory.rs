//! Hears from macOS when memory runs short.

use block2::RcBlock;
use dispatch2::{
    _dispatch_source_type_memorypressure, DispatchObject, DispatchQueue, DispatchRetained,
    DispatchSource, GlobalQueueIdentifier, dispatch_source_memorypressure_flags_t as Pressure,
};

/// Listens until it is dropped.
pub struct MemoryWatch(DispatchRetained<DispatchSource>);

// SAFETY: dispatch objects may be used and released from any thread.
unsafe impl Send for MemoryWatch {}
// SAFETY: as above.
unsafe impl Sync for MemoryWatch {}

impl MemoryWatch {
    /// `short` runs on a system thread, with `false` once there is enough again.
    pub fn start(short: impl Fn(bool) + Send + Sync + 'static) -> Self {
        let is_short =
            Pressure::DISPATCH_MEMORYPRESSURE_WARN.0 | Pressure::DISPATCH_MEMORYPRESSURE_CRITICAL.0;
        let wanted = is_short | Pressure::DISPATCH_MEMORYPRESSURE_NORMAL.0;
        let queue = DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(
            dispatch2::DispatchQoS::Utility,
        ));
        // SAFETY: the type is a system constant, and the handle is unused for it.
        let source = unsafe {
            DispatchSource::new(
                (&raw const _dispatch_source_type_memorypressure).cast_mut(),
                0,
                wanted as usize,
                Some(&queue),
            )
        };
        let heard = source.clone();
        let handler = RcBlock::new(move || {
            short(heard.data() & is_short as usize != 0);
        });
        // SAFETY: the source copies the block, which captures only thread-safe values.
        unsafe { source.set_event_handler_with_block(RcBlock::as_ptr(&handler)) };
        source.activate();
        Self(source)
    }
}

impl Drop for MemoryWatch {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_and_ends_quietly() {
        drop(MemoryWatch::start(|_| {}));
    }
}
