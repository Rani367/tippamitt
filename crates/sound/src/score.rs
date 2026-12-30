//! The music of the tour: which piece follows which, and at which sample. Only plans, and leaves the playing to the mixer.
//!
//! Every stop has a loop, and between two neighbours there is a lift of a bar. All of them share one tempo, so the music
//! can move on at any bar line without a stumble. The joins are those of the composer: the old loop fades across the line,
//! the lift begins on it, and at the lift's end the new loop fades in under its last notes. That is true for every way, up
//! or down, near or far: each loop is entered from the lift that was written to lead into it.

use crate::{
    Library, Measure,
    mixer::{Bus, Order, Voice, When},
    shelf::Shelf,
};

/// A piece of the plan has to reach the mixer before its time: 60 ms.
const AHEAD: u64 = 2_880;
/// So long before a bar line the old piece begins to go, and so long after it, it is gone. Every piece has 7,680 samples
/// before its first beat, so no beat of the old one is heard over the new one.
const EASE: u32 = 7_200;
const OVERLAP: u32 = 6_720;
/// The whole of it, on one curve.
const CROSS: u32 = EASE + OVERLAP;
/// How far below its own loudness the music plays. The small sounds have to be heard over it, and nobody should have to
/// speak up.
const GAIN: f32 = 0.5;
/// The run-up in the music begins so long before he pushes off, which is on its first beat.
pub(crate) const UPBEAT: u64 = 7_680;
/// From there he flies for a bar, and touches the notch on the next first beat: 1.875 s, as `FLIGHT` in `flight.ts`.
pub(crate) const FLIGHT: u64 = 90_000;

/// The stops of the tour, from the foot of the tree up.
pub const STOPS: usize = 6;

pub(crate) fn tour(stop: usize) -> String {
    format!("tour-{}", stop + 1)
}
/// One of the pieces of the tour, which are large.
pub(crate) fn is_music(name: &str) -> bool {
    name.starts_with("tour-") || name.starts_with("lift-") || name == LEAP_PIECE
}
fn lift(number: usize) -> String {
    format!("lift-{number}")
}
/// The music of the leap, beside the sound that has the same name.
pub const LEAP_PIECE: &str = "leap-music";

/// The lift that was written to lead to this stop. None leads to the first one, and the first lift, which is on its
/// dominant, goes there as well.
fn lift_to(stop: usize) -> usize {
    stop.max(1)
}

/// What has to be in memory to go there, and what is likely to be needed next.
pub(crate) fn needed(from: Option<usize>, to: usize) -> Vec<String> {
    let mut names: Vec<String> = from
        .filter(|from| *from != to)
        .map(|_| lift(lift_to(to)))
        .into_iter()
        .chain([tour(to)])
        .collect();
    if to + 1 < STOPS {
        names.extend([lift(to + 1), tour(to + 1)]);
    } else {
        names.push(LEAP_PIECE.into());
    }
    names
}

/// Something that sounds, or is about to.
#[derive(Clone, Copy, Debug)]
struct Part {
    id: u64,
    /// Its number, or nothing for a loop.
    lift: Option<usize>,
    /// The stop where it is, or where it leads.
    stop: usize,
    begins: u64,
    measure: Measure,
}

impl Part {
    /// The first bar line at or after this sample.
    fn line_after(&self, at: u64) -> u64 {
        let round = self.measure.end();
        let past = at.saturating_sub(self.begins);
        let (rounds, rest) = (past / round, past % round);
        let line = (0..=u64::from(self.measure.bars))
            .map(|n| self.measure.line(n))
            .find(|line| *line >= rest);
        self.begins + rounds * round + line.unwrap_or(round)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Score {
    parts: Vec<Part>,
    leap: Option<u64>,
}

impl Score {
    /// The stop that is heard, or that the music is on its way to.
    pub fn goal(&self) -> Option<usize> {
        self.parts.last().map(|p| p.stop)
    }

    pub fn is_silent(&self) -> bool {
        self.parts.is_empty() && self.leap.is_none()
    }

    /// Moves on to the music of a stop. False if a file for it is not in memory yet. Nothing has changed then.
    pub fn go(
        &mut self,
        to: usize,
        now: u64,
        library: &Library,
        shelf: &mut Shelf,
        orders: &mut Vec<Order>,
    ) -> bool {
        if self.goal() == Some(to) {
            return true;
        }
        let ready = now + AHEAD;
        let Some(home) = library.measure(&tour(to)) else {
            // Nobody has written anything for this stop.
            self.hush(now, CROSS, orders);
            return true;
        };
        let Some(home_clip) = shelf.get(&tour(to)) else {
            return false;
        };
        // The old piece goes before the line. What has come so far goes on, and can be left at its own next line.
        let open = ready + u64::from(EASE);
        let settled = self.parts.iter().rposition(|p| p.begins < open);
        let here = settled.map(|i| self.parts[i]);
        let mut leaves = None;
        let mut new = Vec::new();
        match here {
            None => new.push((None, home_clip, ready, home)),
            // Back before anything of the way was heard.
            Some(here) if here.lift.is_none() && here.stop == to => {}
            // It leads there anyway, and rings on over the loop as it was written.
            Some(here) if here.lift == Some(lift_to(to)) => {
                new.push((None, home_clip, here.begins + here.measure.end(), home));
            }
            Some(here) => {
                let line = here.line_after(open);
                leaves = Some(line);
                let (number, mut begins) = (lift_to(to), line);
                if let Some(measure) = library.measure(&lift(number)) {
                    let Some(clip) = shelf.get(&lift(number)) else {
                        return false;
                    };
                    new.push((Some(number), clip, line, measure));
                    begins += measure.end();
                }
                new.push((None, home_clip, begins, home));
            }
        }

        // The old ones first, so that there is always room for the new ones.
        if let Some(id) = self.leap.take() {
            orders.push(Order::Fade {
                id,
                at: now,
                length: CROSS,
            });
        }
        orders.extend(here.map(|here| Order::Keep(here.id)));
        let kept = settled.map_or(0, |i| i + 1);
        for dropped in self.parts.drain(kept..) {
            orders.push(Order::Fade {
                id: dropped.id,
                at: 0,
                length: 0,
            });
        }
        if let (Some(here), Some(line)) = (here, leaves) {
            orders.push(Order::Fade {
                id: here.id,
                at: line - u64::from(EASE),
                length: CROSS,
            });
        }
        // The one before may still ring. Those before it are over.
        self.parts.drain(..kept.saturating_sub(2));
        for (lift, clip, begins, measure) in new {
            let id = shelf.next_id();
            orders.push(Order::Play(Voice {
                id,
                bus: Bus::Music,
                clip,
                when: When::At(begins),
                from: 0,
                gain: GAIN,
                loops: lift.is_none(),
                // A loop begins in the middle of a sound, because it goes round. A lift begins by itself.
                rise: if lift.is_none() { OVERLAP } else { 0 },
            }));
            self.parts.push(Part {
                id,
                lift,
                stop: to,
                begins,
                measure,
            });
        }
        true
    }

    /// The leap, so that its landing is heard at the sample `lands`. Without a piece for it, the music just goes.
    pub fn leap(
        &mut self,
        lands: u64,
        now: u64,
        library: &Library,
        shelf: &mut Shelf,
        orders: &mut Vec<Order>,
    ) {
        self.hush(now, CROSS, orders);
        let landing = library.measure(LEAP_PIECE).and_then(|m| m.lands);
        if let (Some(landing), Some(clip)) = (landing, shelf.get(LEAP_PIECE)) {
            let id = shelf.next_id();
            // Whatever of it does not fit in before he lands is left out at its beginning.
            let early = lands.saturating_sub(landing as u64).max(now);
            orders.push(Order::Play(Voice {
                id,
                bus: Bus::Music,
                clip,
                when: When::At(early),
                from: (early + landing as u64 - lands) as usize,
                gain: GAIN,
                loops: false,
                rise: 0,
            }));
            self.leap = Some(id);
        }
    }

    /// Everything goes, apart from a leap that rings out.
    pub fn hush(&mut self, now: u64, length: u32, orders: &mut Vec<Order>) {
        for part in self.parts.drain(..) {
            orders.push(Order::Fade {
                id: part.id,
                at: if part.begins > now { 0 } else { now },
                length,
            });
        }
    }

    /// The leap, too.
    pub fn stop(&mut self, now: u64, length: u32, orders: &mut Vec<Order>) {
        self.hush(now, length, orders);
        if let Some(id) = self.leap.take() {
            orders.push(Order::Fade {
                id,
                at: now,
                length,
            });
        }
    }
}

#[cfg(test)]
mod tests;
