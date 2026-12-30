//! The music of the tour: which piece follows which, and at which sample. Only plans, and leaves the playing to the mixer.
//!
//! Every stop has a loop, and between two neighbours there is a lift of one or two bars. All of them share one tempo, so the
//! music can move on at any bar line without a stumble: the loop goes on to the next line, the lift begins there, and the
//! loop of the new stop follows on the line at its end. That is true for every way, up or down, near or far: what counts
//! is the lift beside the stop where the climb ends.

use crate::{
    Library, Measure,
    mixer::{Bus, Order, Voice, When},
    shelf::Shelf,
};

/// A piece of the plan has to reach the mixer before its time: 60 ms.
const AHEAD: u64 = 2_880;
/// The first loop comes in slowly.
const RISE: u32 = 72_000;
/// A loop begins in the middle of a sound, because it goes round. After a lift 3 ms are enough to hide that.
const JOIN: u32 = 144;
/// The notes of a loop ring on over the next bar line for this long.
const RING: u32 = 28_800;
/// The loop makes room for the leap.
const LEAP: u32 = 14_400;
/// How far below its own loudness the music plays. The small sounds have to be heard over it, and nobody should have to
/// speak up.
const GAIN: f32 = 0.5;
/// The leap takes this long, as `duration` in `climb.ts`.
pub(crate) const FLIGHT: u64 = 60_000;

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

/// The lift on the side from which the climb comes.
fn lift_to(from: usize, to: usize) -> String {
    lift(if from < to { to } else { to + 1 })
}

/// What has to be in memory to go there, and what is likely to be needed next.
pub(crate) fn needed(from: Option<usize>, to: usize) -> Vec<String> {
    let mut names: Vec<String> = from
        .filter(|from| *from != to)
        .map(|from| lift_to(from, to))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Loop,
    Lift,
}

/// Something that sounds, or is about to.
#[derive(Clone, Copy, Debug)]
struct Part {
    id: u64,
    kind: Kind,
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
        let (ready, mark) = (now + AHEAD, orders.len());
        // Of what was planned only the part stays that is heard by then.
        let heard = self
            .parts
            .iter()
            .rposition(|p| p.begins <= ready)
            .map(|i| self.parts[i]);
        let Some(home) = library.measure(&tour(to)) else {
            // Nobody has written anything for this stop.
            self.hush(now, RING, orders);
            return true;
        };
        let Some(home_clip) = shelf.get(&tour(to)) else {
            return false;
        };
        if let Some(id) = self.leap.take() {
            orders.push(Order::Fade {
                id,
                at: now,
                length: LEAP,
            });
        }
        let mut play = |shelf: &mut Shelf, kind, clip, begins, measure, rise| {
            let id = shelf.next_id();
            orders.push(Order::Play(Voice {
                id,
                bus: Bus::Music,
                clip,
                when: When::At(begins),
                from: 0,
                gain: GAIN,
                loops: kind == Kind::Loop,
                rise,
            }));
            Part {
                id,
                kind,
                stop: to,
                begins,
                measure,
            }
        };
        let Some(here) = heard else {
            let part = play(shelf, Kind::Loop, home_clip, ready, home, RISE);
            self.parts = vec![part];
            return true;
        };
        let mut plan = vec![here];
        if here.stop == to {
            // Back to where it came from before the bar was over, or on to where the lift leads anyway.
            if here.kind == Kind::Lift {
                let begins = here.begins + here.measure.end();
                plan.push(play(shelf, Kind::Loop, home_clip, begins, home, JOIN));
            }
        } else {
            let line = here.line_after(ready);
            let name = lift_to(here.stop, to);
            let mut begins = line;
            if let Some(measure) = library.measure(&name) {
                let Some(clip) = shelf.get(&name) else {
                    return false;
                };
                plan.push(play(shelf, Kind::Lift, clip, line, measure, 0));
                begins += measure.end();
            }
            plan.push(play(shelf, Kind::Loop, home_clip, begins, home, JOIN));
        }
        let mut changes = vec![Order::Keep(here.id)];
        for old in self.parts.iter().filter(|p| p.begins > ready) {
            changes.push(Order::Fade {
                id: old.id,
                at: 0,
                length: 0,
            });
        }
        // A lift that leads on by itself rings out as it was written.
        if here.stop != to {
            changes.push(Order::Fade {
                id: here.id,
                at: plan[1].begins,
                length: RING,
            });
        }
        // Before the new ones, so that there is always room for them.
        orders.splice(mark..mark, changes);
        self.parts = plan;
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
        self.hush(now, LEAP, orders);
        let landing = library.measure(LEAP_PIECE).and_then(|m| m.lands);
        if let (Some(landing), Some(clip)) = (landing, shelf.get(LEAP_PIECE)) {
            let id = shelf.next_id();
            // The flight is shorter than the way to the landing in the piece, so the music leaps in with him.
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
