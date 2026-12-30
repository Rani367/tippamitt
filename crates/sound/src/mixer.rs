//! What runs inside the audio callback. It never allocates, locks, waits or frees.

use crate::Clip;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering},
};

/// More than can ever sound at the same time: a sound and the ones it cuts off, two pieces of music and a lift, the forest.
const VOICES: usize = 16;
const ORDERS: usize = 64;
/// How long what was played is kept for the echo canceller.
const PLAYED: usize = crate::RATE as usize;
/// The first and last samples of a file, so that no edge can click.
const EDGE: f32 = 48.0;
/// The least time to fade in what begins in the middle: 10 ms.
const CUT: u32 = 480;

/// Things that get louder and softer together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bus {
    Cue,
    Music,
    Forest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    Now,
    /// At this sample of the output. If it is too late for that, the beginning is left out, and it stays in step.
    At(u64),
    /// So long after another voice has begun. If that one is gone, now.
    After(u64, u64),
}

pub(crate) struct Voice {
    pub id: u64,
    pub bus: Bus,
    pub clip: Arc<Clip>,
    pub when: When,
    /// The first sample to be heard.
    pub from: usize,
    pub gain: f32,
    pub loops: bool,
    /// Fades in over so many samples.
    pub rise: u32,
}

pub(crate) enum Order {
    Play(Voice),
    /// Fades a voice out over `length` samples from `at` on. One that has not begun by then never does.
    Fade {
        id: u64,
        at: u64,
        length: u32,
    },
    /// Fades out every sound at once, and nothing that belongs to the tour.
    Hush(u32),
    /// Takes back a fade that has not begun.
    Keep(u64),
    Level {
        bus: Bus,
        to: f32,
        length: u32,
    },
}

/// What the callback tells everybody else.
#[derive(Debug, Default)]
pub(crate) struct Clock {
    /// Samples played so far. The next buffer begins here.
    pub now: AtomicU64,
    pub voices: AtomicU32,
}

/// The other end of a [`Mixer`].
pub(crate) struct Desk {
    pub orders: Producer<Order>,
    /// Freed on this side.
    pub spent: Consumer<Arc<Clip>>,
    pub clock: Arc<Clock>,
}

struct Sounding {
    voice: Voice,
    begins: u64,
    /// Fades in from here, over so many samples.
    rise: (u64, u32),
    fall: Option<(u64, u32)>,
}

/// Straight from one value to another.
#[derive(Clone, Copy)]
struct Ramp {
    from: f32,
    to: f32,
    since: u64,
    length: u32,
}

impl Ramp {
    fn at(&self, now: u64) -> f32 {
        let part = share(now, self.since, self.length);
        self.from + (self.to - self.from) * part
    }
}

/// How much of `length` samples has passed, from 0 to 1.
fn share(now: u64, since: u64, length: u32) -> f32 {
    if length == 0 {
        1.0
    } else {
        (now.saturating_sub(since) as f32 / length as f32).min(1.0)
    }
}

/// Without a corner at either end.
fn smooth(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

pub struct Mixer {
    orders: Consumer<Order>,
    spent: Producer<Arc<Clip>>,
    played: Producer<f32>,
    clock: Arc<Clock>,
    now: u64,
    voices: [Option<Sounding>; VOICES],
    levels: [Ramp; 3],
}

impl Mixer {
    pub(crate) fn new() -> (Self, Desk, Consumer<f32>) {
        let (give, orders) = RingBuffer::new(ORDERS);
        // Everything that sounds and everything that was ordered fits, so nothing is ever freed in the callback.
        let (spent, take) = RingBuffer::new(VOICES + ORDERS);
        let (played, heard) = RingBuffer::new(PLAYED);
        let clock = Arc::<Clock>::default();
        let still = Ramp {
            from: 1.0,
            to: 1.0,
            since: 0,
            length: 0,
        };
        let mixer = Self {
            orders,
            spent,
            played,
            clock: clock.clone(),
            now: 0,
            voices: [const { None }; VOICES],
            levels: [still; 3],
        };
        let desk = Desk {
            orders: give,
            spent: take,
            clock,
        };
        (mixer, desk, heard)
    }

    /// Fills one interleaved buffer.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        out.fill(0.0);
        let channels = channels.max(1);
        let frames = out.len() / channels;
        while self.spent.slots() > VOICES
            && let Ok(order) = self.orders.pop()
        {
            self.obey(order);
        }
        for slot in &mut self.voices {
            if let Some(sounding) = slot
                && sounding.add_to(out, channels, self.now, &self.levels)
                && let Some(over) = slot.take()
            {
                let _ = self.spent.push(over.voice.clip);
            }
        }
        for frame in out.chunks_mut(channels) {
            for sample in frame.iter_mut() {
                *sample = sample.clamp(-1.0, 1.0);
            }
            // A full ring means that no microphone is open.
            let _ = self
                .played
                .push(frame.iter().sum::<f32>() / channels as f32);
        }
        self.now += frames as u64;
        let sounding = self.voices.iter().flatten().count() as u32;
        self.clock.voices.store(sounding, Ordering::Release);
        self.clock.now.store(self.now, Ordering::Release);
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Play(voice) => {
                let now = self.now;
                let begins = match voice.when {
                    When::Now => now,
                    When::At(at) => at,
                    When::After(id, later) => {
                        self.find(id).map_or(now, |s| (s.begins + later).max(now))
                    }
                };
                match self.voices.iter_mut().find(|v| v.is_none()) {
                    Some(free) => {
                        // Whatever begins in the middle would click.
                        let is_cut = begins < self.now || voice.from > 0;
                        let least = if is_cut { CUT } else { 0 };
                        *free = Some(Sounding {
                            begins,
                            rise: (begins.max(self.now), voice.rise.max(least)),
                            fall: None,
                            voice,
                        });
                    }
                    None => drop(self.spent.push(voice.clip)),
                }
            }
            Order::Fade { id, at, length } => {
                let at = at.max(self.now);
                if let Some(sounding) = self.find(id) {
                    sounding.fade(at, length);
                }
            }
            Order::Hush(length) => {
                let now = self.now;
                let sounds = self.voices.iter_mut().flatten();
                for sounding in sounds.filter(|s| s.voice.bus == Bus::Cue) {
                    sounding.fade(now, length);
                }
            }
            Order::Keep(id) => {
                let now = self.now;
                if let Some(sounding) = self.find(id)
                    && sounding.fall.is_some_and(|(at, _)| at > now)
                {
                    sounding.fall = None;
                }
            }
            Order::Level { bus, to, length } => {
                let level = &mut self.levels[bus as usize];
                *level = Ramp {
                    from: level.at(self.now),
                    to,
                    since: self.now,
                    length,
                };
            }
        }
    }

    fn find(&mut self, id: u64) -> Option<&mut Sounding> {
        self.voices.iter_mut().flatten().find(|s| s.voice.id == id)
    }
}

impl Sounding {
    /// The earlier end counts.
    fn fade(&mut self, at: u64, length: u32) {
        if self.fall.is_none_or(|(then, _)| at < then) {
            self.fall = Some((at, length));
        }
    }

    /// Returns whether it is over.
    fn add_to(&self, out: &mut [f32], channels: usize, now: u64, levels: &[Ramp; 3]) -> bool {
        let Voice {
            clip, from, loops, ..
        } = &self.voice;
        let level = &levels[self.voice.bus as usize];
        let length = clip.frames.len() as u64;
        for (i, frame) in out.chunks_mut(channels).enumerate() {
            let at = now + i as u64;
            let fall = match self.fall {
                Some((begins, length)) if at >= begins => {
                    // Whoever has not begun when it is to end never sounds.
                    if self.begins >= begins || at >= begins + u64::from(length) {
                        return true;
                    }
                    smooth(1.0 - share(at, begins, length))
                }
                _ => 1.0,
            };
            if at < self.begins {
                continue;
            }
            let age = at - self.begins;
            let place = age + *from as u64;
            let (place, edge) = if *loops {
                (place % length, 1.0)
            } else if place < length {
                let nearest = (place + 1).min(length - place);
                (place, (nearest as f32 / EDGE).min(1.0))
            } else {
                return true;
            };
            let rise = smooth(share(at, self.rise.0, self.rise.1));
            let gain = self.voice.gain * fall * rise * edge * level.at(at);
            let [left, right] = clip.frames[place as usize];
            let [left, right] = [left, right].map(|s| f32::from(s) / -f32::from(i16::MIN) * gain);
            match frame {
                [one] => *one += (left + right) / 2.0,
                [first, second, ..] => {
                    *first += left;
                    *second += right;
                }
                [] => {}
            }
        }
        false
    }
}
