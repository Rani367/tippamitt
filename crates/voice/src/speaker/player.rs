//! Queues rendered speech for the loudspeaker.

use super::output::Fade;
use super::{AudioOutput, Mixer, Pcm, Speaker, Synthesizer};
use crate::capture::drain;
use crate::resample::Resampler;
use crate::{RATE, VoiceError};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Samples in the device's own buffer still have to be heard after ours is empty.
const TAIL: Duration = Duration::from_millis(300);
/// A voice that sends nothing for this long has failed. Without a limit, `talking` could stay true
/// for ever and keep a hands-free session from ever going idle.
const STALL: Duration = Duration::from_secs(5);
/// Extra time for the callback to act on a fade before the output is closed anyway.
const FADE_GRACE: Duration = Duration::from_millis(200);

/// A [`Speaker`] made of any voice and any output. The output is open only while talking.
pub struct PlayerSpeaker {
    voice: Box<dyn Synthesizer>,
    output: Box<dyn AudioOutput>,
    /// Of the person, and used unless a text is in another one. Empty for that of the system.
    first_language: String,
    language: String,
    /// Texts being rendered, oldest first.
    texts: VecDeque<Receiver<Pcm>>,
    playback: Option<Playback>,
    last_sound: Option<Instant>,
}

struct Playback {
    rate: u32,
    queue: Producer<f32>,
    played: Consumer<f32>,
    fade: Arc<Fade>,
    fade_deadline: Option<Instant>,
    /// Converts from the voice's rate, which is kept beside it.
    from_voice: Option<(u32, Resampler)>,
    to_reference: Resampler,
    /// Converted, but the queue had no room yet.
    ready: VecDeque<f32>,
    raw: Vec<f32>,
}

impl PlayerSpeaker {
    pub fn new(voice: Box<dyn Synthesizer>, output: Box<dyn AudioOutput>) -> Self {
        Self {
            voice,
            output,
            first_language: String::new(),
            language: String::new(),
            texts: VecDeque::new(),
            playback: None,
            last_sound: None,
        }
    }

    /// The language of texts that come without one, such as `en-US`.
    pub fn speaking(mut self, language: &str) -> Self {
        self.first_language = language.into();
        self.language = language.into();
        self
    }

    fn open(&mut self) -> Result<(), VoiceError> {
        let mut parts = None;
        self.output.open(&mut |rate| {
            let fade = Arc::new(Fade::default());
            let (queue, consumer) = RingBuffer::new(rate as usize / 2);
            let (producer, played) = RingBuffer::new(rate as usize);
            parts = Some((rate, queue, played, fade.clone()));
            Mixer {
                queue: consumer,
                played: producer,
                fade,
                gain: 1.0,
            }
        })?;
        let Some((rate, queue, played, fade)) = parts else {
            return Err(VoiceError::Playback("the output did not start".into()));
        };
        self.playback = Some(Playback {
            rate,
            queue,
            played,
            fade,
            fade_deadline: None,
            from_voice: None,
            to_reference: Resampler::new(rate, RATE)?,
            ready: VecDeque::new(),
            raw: Vec::new(),
        });
        Ok(())
    }

    fn close(&mut self) {
        self.output.close();
        self.playback = None;
        self.last_sound = None;
    }

    fn advance(&mut self, now: Instant) -> Result<(), VoiceError> {
        if let Some(playback) = &self.playback {
            if !self.output.healthy() {
                return Err(VoiceError::Playback("the loudspeaker disconnected".into()));
            }
            if let Some(deadline) = playback.fade_deadline {
                if !playback.fade.finished.load(Ordering::Acquire) && now < deadline {
                    return Ok(());
                }
                self.close();
            }
        }
        if self.playback.is_none() {
            if self.texts.is_empty() {
                return Ok(());
            }
            self.open()?;
        }
        let busy = self.fill()?;
        let since = *self.last_sound.get_or_insert(now);
        if busy {
            self.last_sound = Some(now);
        } else if self.texts.is_empty() {
            if now.duration_since(since) >= TAIL {
                self.close();
            }
        } else if now.duration_since(since) >= STALL {
            return Err(VoiceError::Playback("the voice did not answer".into()));
        }
        Ok(())
    }

    /// Moves rendered audio into the queue. Returns whether any arrived or is still waiting.
    fn fill(&mut self) -> Result<bool, VoiceError> {
        let Some(playback) = &mut self.playback else {
            return Ok(false);
        };
        let mut active = false;
        loop {
            playback.top_up();
            if !playback.ready.is_empty() {
                return Ok(true);
            }
            let Some(text) = self.texts.front() else {
                break;
            };
            match text.try_recv() {
                Ok(Pcm::Samples { mono, rate }) => {
                    active = true;
                    playback.convert(&mono, rate)?;
                }
                Ok(Pcm::End) | Err(TryRecvError::Disconnected) => {
                    playback.end_text()?;
                    self.texts.pop_front();
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        Ok(active || playback.queue.slots() < playback.queue.buffer().capacity())
    }
}

impl Playback {
    fn top_up(&mut self) {
        let room = self.queue.slots().min(self.ready.len());
        for sample in self.ready.drain(..room) {
            // Cannot fail, because `room` was free and this is the only writer.
            let _ = self.queue.push(sample);
        }
    }

    fn convert(&mut self, mono: &[f32], rate: u32) -> Result<(), VoiceError> {
        if self
            .from_voice
            .as_ref()
            .is_none_or(|(from, _)| *from != rate)
        {
            self.end_text()?;
            self.from_voice = Some((rate, Resampler::new(rate, self.rate)?));
        }
        if let Some((_, resampler)) = &mut self.from_voice {
            self.raw.clear();
            resampler.push(mono, &mut self.raw)?;
            self.ready.extend(&self.raw);
        }
        Ok(())
    }

    /// Lets the last few milliseconds out of the converter.
    fn end_text(&mut self) -> Result<(), VoiceError> {
        if let Some((_, mut resampler)) = self.from_voice.take() {
            self.raw.clear();
            resampler.flush(&mut self.raw)?;
            self.ready.extend(&self.raw);
        }
        Ok(())
    }
}

impl Speaker for PlayerSpeaker {
    fn warm_up(&mut self) {
        self.voice.warm_up(&self.first_language);
    }

    fn set_language(&mut self, language: Option<&str>) {
        self.language = language.unwrap_or(&self.first_language).to_owned();
    }

    fn say(&mut self, text: &str) -> Result<(), VoiceError> {
        if !text.trim().is_empty() {
            self.texts
                .push_back(self.voice.render(text, &self.language)?);
        }
        Ok(())
    }

    fn fade_out(&mut self, time: Duration) {
        self.texts.clear();
        self.voice.stop();
        let Some(playback) = &mut self.playback else {
            return;
        };
        if playback.fade_deadline.is_none() {
            playback.ready.clear();
            playback.from_voice = None;
            let samples = (time.as_secs_f32() * playback.rate as f32).max(1.0) as u32;
            playback.fade.samples.store(samples, Ordering::Release);
            playback.fade_deadline = Some(Instant::now() + time + FADE_GRACE);
        }
    }

    fn talking(&self) -> bool {
        self.playback.is_some() || !self.texts.is_empty()
    }

    fn pump(&mut self, now: Instant) -> Result<(), VoiceError> {
        let result = self.advance(now);
        if result.is_err() {
            self.texts.clear();
            self.voice.stop();
            self.close();
        }
        result
    }

    fn played(&mut self, out: &mut Vec<f32>) {
        let Some(playback) = &mut self.playback else {
            return;
        };
        playback.raw.clear();
        drain(&mut playback.played, &mut playback.raw);
        if let Err(e) = playback.to_reference.push(&playback.raw, out) {
            tracing::debug!(error = %e, "echo reference was skipped");
        }
    }
}

impl Drop for PlayerSpeaker {
    fn drop(&mut self) {
        self.voice.stop();
        self.output.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::{Sender, channel};

    const OUT_RATE: u32 = 48_000;

    #[derive(Clone, Default)]
    struct Voice {
        senders: Arc<Mutex<Vec<Sender<Pcm>>>>,
        stops: Arc<Mutex<u32>>,
        languages: Arc<Mutex<Vec<String>>>,
    }

    impl Synthesizer for Voice {
        fn warm_up(&mut self, _: &str) {}
        fn render(&mut self, _: &str, language: &str) -> Result<Receiver<Pcm>, VoiceError> {
            self.languages.lock().unwrap().push(language.into());
            let (sender, audio) = channel();
            self.senders.lock().unwrap().push(sender);
            Ok(audio)
        }
        fn stop(&mut self) {
            *self.stops.lock().unwrap() += 1;
        }
    }

    #[derive(Clone, Default)]
    struct Output {
        mixer: Arc<Mutex<Option<Mixer>>>,
        lost: Arc<AtomicBool>,
    }

    impl Output {
        /// Pretends the device asked for `ms` of stereo audio, and returns the left channel.
        fn play(&self, ms: usize) -> Vec<f32> {
            let mut out = vec![9.0; ms * OUT_RATE as usize / 1_000 * 2];
            self.mixer
                .lock()
                .unwrap()
                .as_mut()
                .expect("output is closed")
                .render(&mut out, 2);
            assert!(out.chunks(2).all(|f| f[0] == f[1]));
            out.into_iter().step_by(2).collect()
        }
        fn is_open(&self) -> bool {
            self.mixer.lock().unwrap().is_some()
        }
    }

    impl AudioOutput for Output {
        fn open(&mut self, make: super::super::output::MakeMixer<'_>) -> Result<(), VoiceError> {
            *self.mixer.lock().unwrap() = Some(make(OUT_RATE));
            Ok(())
        }
        fn close(&mut self) {
            *self.mixer.lock().unwrap() = None;
        }
        fn healthy(&self) -> bool {
            !self.lost.load(Ordering::Acquire)
        }
    }

    fn speaker() -> (PlayerSpeaker, Voice, Output) {
        let (voice, output) = (Voice::default(), Output::default());
        (
            PlayerSpeaker::new(Box::new(voice.clone()), Box::new(output.clone())),
            voice,
            output,
        )
    }

    fn send(voice: &Voice, index: usize, pcm: Pcm) {
        voice.senders.lock().unwrap()[index].send(pcm).unwrap();
    }

    fn samples(value: f32, ms: usize) -> Pcm {
        Pcm::Samples {
            mono: vec![value; ms * 48],
            rate: OUT_RATE,
        }
    }

    #[test]
    fn plays_everything_in_order_then_closes_the_output() {
        let (mut speaker, voice, output) = speaker();
        let start = Instant::now();
        speaker.say("one").unwrap();
        speaker.say("two").unwrap();
        speaker.say("  ").unwrap();
        // Later than the queue can hold at once, and finished out of order.
        send(&voice, 1, samples(0.25, 100));
        send(&voice, 1, Pcm::End);
        send(&voice, 0, samples(0.5, 700));
        send(&voice, 0, Pcm::End);
        let mut heard = Vec::new();
        let mut now = start;
        while speaker.talking() {
            speaker.pump(now).unwrap();
            if output.is_open() {
                heard.extend(output.play(10));
            }
            now += Duration::from_millis(10);
            assert!(
                now < start + Duration::from_secs(3),
                "never stopped talking"
            );
        }
        assert_eq!(heard.iter().filter(|&&s| s == 0.5).count(), 700 * 48);
        assert_eq!(heard.iter().filter(|&&s| s == 0.25).count(), 100 * 48);
        assert!(heard.iter().position(|&s| s == 0.25) > heard.iter().rposition(|&s| s == 0.5));
        assert!(!output.is_open());
    }

    #[test]
    fn each_text_is_said_in_its_language() {
        let (speaker, voice, _) = speaker();
        let mut speaker = speaker.speaking("en-IL");
        speaker.say("one").unwrap();
        speaker.set_language(Some("he-IL"));
        speaker.say("שתיים").unwrap();
        speaker.set_language(None);
        speaker.say("three").unwrap();
        assert_eq!(
            *voice.languages.lock().unwrap(),
            ["en-IL", "he-IL", "en-IL"]
        );
    }

    #[test]
    fn interrupting_fades_smoothly_and_forgets_the_rest() {
        let (mut speaker, voice, output) = speaker();
        let now = Instant::now();
        speaker.say("long answer").unwrap();
        send(&voice, 0, samples(1.0, 400));
        speaker.pump(now).unwrap();
        assert!(output.play(20).iter().all(|&s| s == 1.0));

        speaker.fade_out(Duration::from_millis(30));
        assert_eq!(*voice.stops.lock().unwrap(), 1);
        let faded = output.play(40);
        assert!(
            faded.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.01),
            "a click, not a fade"
        );
        assert!(faded[..28 * 48].iter().all(|&s| s > 0.0));
        assert!(faded[31 * 48..].iter().all(|&s| s == 0.0));

        // New text must not be swallowed by the old fade.
        speaker.say("new answer").unwrap();
        speaker.pump(now).unwrap();
        send(&voice, 1, samples(0.5, 10));
        speaker.pump(now).unwrap();
        assert_eq!(output.play(10)[0], 0.5);
    }

    #[test]
    fn a_dead_output_or_a_silent_voice_cannot_leave_it_talking() {
        let (mut lost, voice, output) = speaker();
        let now = Instant::now();
        lost.say("hello").unwrap();
        send(&voice, 0, samples(1.0, 100));
        lost.pump(now).unwrap();
        output.lost.store(true, Ordering::Release);
        assert!(matches!(lost.pump(now), Err(VoiceError::Playback(_))));
        assert!(!lost.talking());

        let (mut silent, _voice, _output) = speaker();
        silent.say("hello").unwrap();
        silent.pump(now).unwrap();
        assert!(silent.talking());
        assert!(silent.pump(now + STALL).is_err());
        assert!(!silent.talking());

        let (mut stuck, voice, _output) = speaker();
        stuck.say("hello").unwrap();
        send(&voice, 0, samples(1.0, 100));
        stuck.pump(now).unwrap();
        stuck.fade_out(Duration::from_millis(30));
        stuck.pump(now + Duration::from_secs(1)).unwrap();
        assert!(
            !stuck.talking(),
            "the callback never ran, so the fade has to give up"
        );
    }

    #[test]
    fn reports_exactly_what_was_played() {
        let (mut speaker, voice, output) = speaker();
        speaker.say("hello").unwrap();
        send(&voice, 0, samples(0.5, 200));
        speaker.pump(Instant::now()).unwrap();
        output.play(100);
        let mut reference = Vec::new();
        speaker.played(&mut reference);
        assert_eq!(reference.len(), 1_600);
        assert!((reference[1_000] - 0.5).abs() < 0.01);
    }
}
