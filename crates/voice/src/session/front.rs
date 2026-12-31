//! From raw microphone samples to clean 16 kHz frames.

use crate::capture::InputFormat;
use crate::echo::EchoCanceller;
use crate::levels::LevelAnalyser;
use crate::resample::{Resampler, mix_down};
use crate::{BLOCK, LevelMeter, RATE, VoiceError};

/// Whose sound may be in what the microphone hears, beside the person's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Echo {
    None,
    /// One of our small sounds.
    Sound,
    /// Our own voice, whose words must not get through.
    Voice,
}

/// So much of our own sound, in samples, teaches the canceller how the room answers: 2 s. Before that it lets a good
/// deal of a longer sound through.
const LESSON: usize = RATE as usize * 2;
/// Louder than this, it teaches something.
const LOUD: f32 = 3e-3;
/// Blocks after a loud place in our sound within which it has arrived in the microphone, also over Bluetooth: 0.4 s.
const ARRIVES: u32 = 40;
/// Louder than the quiet room by this factor of its power, something was heard.
const AUDIBLE: f32 = 4.0;
/// What is louder than something unheard by no more than this is not heard either.
const A_LITTLE: f32 = 1.5;
/// A person is louder than what comes back of us by this factor of the power. Before that was measured, it is taken to
/// be as loud as it was played, which no Mac is.
const LOUDER: f32 = 4.0;
/// How fast the loudness of the quiet room is followed, for each block.
const FOLLOW: f32 = 0.05;

/// Finds out whether the microphone hears our sounds at all. With headphones it does not, and then there is nothing to
/// take out. The canceller would still try, and take the person for an echo.
///
/// Outlives the microphone, because the next one is most likely in the same room.
#[derive(Default)]
pub(super) struct Way {
    /// Power of a block while nobody makes a sound.
    quiet: Option<f32>,
    /// Of the loudest place of ours lately.
    loudest: f32,
    /// After that place: the most that came back so far, and the blocks that are still to come.
    look: Option<(f32, u32)>,
    /// Up to this power nothing of ours comes back.
    unheard: f32,
    /// How much of the power came back the last time.
    share: Option<f32>,
}

impl Way {
    fn played(&mut self, power: f32) {
        // A soft beginning may well be lost in the room, so the loudest place counts.
        if power > self.loudest.max(LOUD * LOUD) {
            (self.loudest, self.look) = (power, Some((0.0, ARRIVES)));
        }
    }

    fn heard(&mut self, power: f32) {
        let Some((most, left)) = &mut self.look else {
            return;
        };
        *most = most.max(power);
        *left -= 1;
        if *left == 0 {
            let is_heard = *most > AUDIBLE * self.quiet.unwrap_or(0.0);
            if is_heard {
                (self.unheard, self.share) = (0.0, Some(*most / self.loudest));
            } else {
                self.unheard = self.unheard.max(self.loudest);
            }
            self.look = None;
        }
    }

    fn rests(&mut self, power: f32) {
        self.loudest = 0.0;
        let quiet = self.quiet.get_or_insert(power);
        *quiet += FOLLOW * (power - *quiet);
    }

    /// So loud is nothing of ours, so it is a person.
    fn is_beyond(&self, power: f32) -> bool {
        power > LOUDER * self.share.unwrap_or(1.0).min(1.0) * self.loudest
    }

    /// Nothing that sounds now can be in the microphone.
    fn is_clear(&self) -> bool {
        self.unheard > 0.0 && self.loudest <= A_LITTLE * self.unheard
    }
}

pub(super) fn power(block: &[f32]) -> f32 {
    block.iter().map(|s| s * s).sum::<f32>() / block.len() as f32
}

/// What came in, in whole blocks.
#[derive(Default)]
pub(super) struct Heard {
    /// For whoever writes down the words. Our small sounds are still in it: they are no words, and taking them out takes
    /// something of the person away as well.
    pub sound: Vec<f32>,
    /// For whoever has to tell whether somebody speaks. As long as the other.
    pub clean: Vec<f32>,
}

pub(super) struct FrontEnd {
    channels: usize,
    resampler: Resampler,
    echo: EchoCanceller,
    analyser: LevelAnalyser,
    mono: Vec<f32>,
    /// 16 kHz samples that do not fill a block yet.
    pending: Vec<f32>,
    reference: Vec<f32>,
    /// What the canceller has learned from, in samples.
    taught: usize,
    way: Way,
}

impl FrontEnd {
    /// `way` is what the last one knew.
    pub fn new(format: InputFormat, way: Way) -> Result<Self, VoiceError> {
        Ok(Self {
            channels: usize::from(format.channels),
            resampler: Resampler::new(format.rate, RATE)?,
            echo: EchoCanceller::new(),
            taught: 0,
            way,
            analyser: LevelAnalyser::new(),
            mono: Vec::new(),
            pending: Vec::new(),
            reference: Vec::new(),
        })
    }

    /// What the loudspeaker played since the last call. Empty while the app is silent.
    pub fn played(&mut self, samples: &[f32], echo: Echo) {
        self.reference.extend_from_slice(samples);
        let whole = self.reference.len() / BLOCK * BLOCK;
        for block in self.reference[..whole].chunks(BLOCK) {
            self.echo.played(block);
            if block.iter().any(|s| s.abs() > LOUD) {
                self.taught += BLOCK;
            }
            if echo == Echo::Sound {
                self.way.played(power(block));
            }
        }
        self.reference.drain(..whole);
    }

    /// The canceller has heard enough of us to know this room, or there is nothing for it to do.
    pub fn knows_room(&self) -> bool {
        self.taught >= LESSON || self.hears_nothing_of_us()
    }

    /// For the next one.
    pub fn way(self) -> Way {
        self.way
    }

    /// This frame is too loud to come from us.
    pub fn is_beyond_us(&self, frame: &[f32]) -> bool {
        self.way.is_beyond(power(frame))
    }

    /// The person wears headphones, or the sound is off.
    pub fn hears_nothing_of_us(&self) -> bool {
        self.way.is_clear()
    }

    /// Appends whole blocks to `out` and updates the meter.
    pub fn process(
        &mut self,
        raw: &[f32],
        echo: Echo,
        speaking: bool,
        meter: &LevelMeter,
        out: &mut Heard,
    ) -> Result<(), VoiceError> {
        self.mono.clear();
        mix_down(raw, self.channels, &mut self.mono);
        self.resampler.push(&self.mono, &mut self.pending)?;
        let whole = self.pending.len() / BLOCK * BLOCK;
        for block in self.pending[..whole].chunks_mut(BLOCK) {
            let came = power(block);
            match echo {
                Echo::None if !speaking => self.way.rests(came),
                Echo::None => {}
                Echo::Sound => {
                    self.way.heard(came);
                    out.sound.extend_from_slice(block);
                    if !self.way.is_clear() {
                        // It learns from every block, and yet would take away the most of a person who is louder than we.
                        let is_person = self.way.is_beyond(came);
                        let mut clean = [0.0; BLOCK];
                        clean.copy_from_slice(block);
                        self.echo.clean(&mut clean);
                        if !is_person {
                            block.copy_from_slice(&clean);
                        }
                    }
                }
                Echo::Voice => self.echo.clean(block),
            }
            if echo != Echo::Sound {
                out.sound.extend_from_slice(block);
            }
            meter.write(self.analyser.update(block, speaking));
        }
        out.clean.extend(self.pending.drain(..whole));
        Ok(())
    }
}
