//! The loudspeaker.

use crate::{Mixer, RATE, SoundError};
use coreaudio::audio_unit::{
    AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat, audio_format::LinearPcmFlags,
    render_callback,
};
use objc2_core_audio::kAudioDevicePropertyBufferFrameSize;

/// 5 ms. What is asked for waits for the next buffer, so this decides how soon it is heard.
const BUFFER: u32 = 256;

/// Something that asks a mixer for sound.
pub trait Output: Send {
    /// Plays whatever the mixer gives, silence too, until it is closed.
    fn open(&mut self, mixer: Mixer) -> Result<(), SoundError>;
    /// Does nothing if it is closed already.
    fn close(&mut self);
}

/// Wherever the Mac plays sound, as loud as the person has set it. macOS follows them to another loudspeaker, and
/// converts to whatever that one needs.
#[derive(Default)]
pub struct Loudspeaker(Option<AudioUnit>);

impl Output for Loudspeaker {
    fn open(&mut self, mut mixer: Mixer) -> Result<(), SoundError> {
        self.close();
        let mut unit = AudioUnit::new_uninitialized(IOType::DefaultOutput)?;
        // A headset in a call has one channel, and would only get the left one of two.
        let device = unit.stream_format(Scope::Output, Element::Output)?;
        let format = StreamFormat {
            sample_rate: f64::from(RATE),
            sample_format: SampleFormat::F32,
            flags: LinearPcmFlags::IS_FLOAT | LinearPcmFlags::IS_PACKED,
            channels: device.channels.clamp(1, 2),
        };
        unit.set_stream_format(format, Scope::Input, Element::Output)?;
        let short = unit.set_property(
            kAudioDevicePropertyBufferFrameSize,
            Scope::Global,
            Element::Output,
            Some(&BUFFER),
        );
        if let Err(e) = short {
            tracing::debug!("the loudspeaker keeps its long buffer: {e}");
        }
        type Args = render_callback::Args<render_callback::data::Interleaved<f32>>;
        unit.set_render_callback(move |args: Args| {
            mixer.render(args.data.buffer, args.data.channels);
            Ok(())
        })?;
        unit.initialize()?;
        unit.start()?;
        self.0 = Some(unit);
        Ok(())
    }

    fn close(&mut self) {
        if let Some(mut unit) = self.0.take()
            && let Err(e) = unit.stop()
        {
            tracing::warn!("the loudspeaker did not stop cleanly: {e}");
        }
    }
}
