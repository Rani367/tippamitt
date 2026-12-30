//! The real music, played by the planner and the mixer, against the same way joined as the composer joined it.

use super::*;
use crate::read_frames;
use std::{collections::HashMap, path::Path};

const MUSIC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/sound/music");
/// A bar of six eighths, 64 beats a minute.
const BAR: usize = 90_000;
/// The composer's fades: the old piece goes from so long before the line to so long after it, and a loop comes in as long.
const BEFORE: usize = 7_200;
const AFTER: usize = 6_720;
/// The first downbeat after the start of `leap.wav`.
const LANDS: usize = 97_680;
/// From the order to leap to its first sample, as `PUSH` in the player.
const PUSH: usize = 480;
/// Sixteen bits, and fades that end one sample later. Far below anything that can be heard: 80 dB below full.
const APART: f32 = 0.000_1;

type Frames = Vec<[f32; 2]>;

struct Music {
    plain: HashMap<String, Frames>,
    pieces: Vec<(String, Entry, Clip)>,
}

impl Music {
    fn read() -> Self {
        let mut music = Self {
            plain: HashMap::new(),
            pieces: Vec::new(),
        };
        let loops = (1..=STOPS).map(|n| (format!("tour-{n}"), 12, None));
        let lifts = (1..STOPS).map(|n| (format!("lift-{n}"), 1, None));
        let leap = [(LEAP_PIECE.to_string(), 1, Some(LANDS))];
        for (name, bars, lands) in loops.chain(lifts).chain(leap) {
            let file = if lands.is_some() { "leap" } else { &name };
            let path = Path::new(MUSIC).join(format!("{file}.wav"));
            let plain: Frames = read_frames(&path, 0, None).unwrap();
            let clip = Clip::new(read_frames(&path, 0, None).unwrap());
            let entry = Entry {
                length: plain.len(),
                music: Some(Measure {
                    bar: BAR as f64,
                    bars,
                    lands,
                }),
                ..Entry::default()
            };
            music.plain.insert(name.clone(), plain);
            music.pieces.push((name, entry, clip));
        }
        music
    }

    /// `route` in the composer's `render.py`: so many bars at each stop, joined sample by sample.
    fn route(&self, bars: [usize; STOPS]) -> Frames {
        let slope = |i: usize, n: usize| smooth(i as f64 / (n - 1) as f64) as f32;
        let mut out: Frames = Vec::new();
        let mut add = |at: usize, frames: &mut dyn Iterator<Item = [f32; 2]>| {
            for (i, [left, right]) in frames.enumerate() {
                if out.len() <= at + i {
                    out.resize(at + i + 1, [0.0; 2]);
                }
                out[at + i][0] += left;
                out[at + i][1] += right;
            }
        };
        let mut at = 0;
        for (stop, bars) in bars.into_iter().enumerate() {
            let (piece, end) = (&self.plain[&tour(stop)], bars * BAR);
            add(
                at,
                &mut (0..end + AFTER).map(|i| {
                    let rise = if i < AFTER { slope(i, AFTER) } else { 1.0 };
                    let gone = (i + BEFORE).checked_sub(end);
                    let fall = gone.map_or(1.0, |i| 1.0 - slope(i, BEFORE + AFTER));
                    piece[i % piece.len()].map(|s| s * rise * fall)
                }),
            );
            at += end;
            let next = if stop + 1 < STOPS {
                &self.plain[&lift(stop + 1)]
            } else {
                &self.plain[LEAP_PIECE]
            };
            add(at, &mut next.iter().copied());
            at += BAR;
        }
        out
    }

    /// The same way through the app. Everybody leaves in the middle of a bar, and leaps when he likes.
    fn climb(&self, bars: [usize; STOPS]) -> Frames {
        let mut stage = Stage::new(self.pieces.clone());
        let mut at = AHEAD;
        for (stop, bars) in bars.into_iter().enumerate() {
            assert!(stage.go(stop));
            at += (bars * BAR) as u64;
            stage.play_until(at - 50_000);
            at += BAR as u64;
        }
        // He leaps so that he lands where the composer's leap does. The player gives the order at the start of a block.
        let line = at - BAR as u64;
        let now = line - PUSH as u64;
        stage.play_until(now - 255);
        assert!(stage.now() <= now);
        let (asked, mut orders) = (stage.now(), Vec::new());
        stage.score.leap(
            line + LANDS as u64,
            asked,
            &stage.library,
            &mut stage.shelf,
            &mut orders,
        );
        stage.order(orders);
        stage.play_until(line + self.plain[LEAP_PIECE].len() as u64);
        stage.out[AHEAD as usize..]
            .iter()
            .map(|f| f.map(|s| s / GAIN))
            .collect()
    }
}

/// `ramp` in the composer's `band.py`.
fn smooth(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

fn largest_difference(one: &[[f32; 2]], other: &[[f32; 2]]) -> f32 {
    let pairs = one.iter().flatten().zip(other.iter().flatten());
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// The page tells of the leap by its own clock, so both have to mean the same moments.
#[test]
fn he_lands_on_the_beat_that_was_written_for_it() {
    assert_eq!((UPBEAT + FLIGHT) as usize, LANDS);
    let number = |text: &str, name: &str| -> f64 {
        let from = text.find(&format!("{name} = ")).unwrap() + name.len() + 3;
        let rest = &text[from..];
        let end = rest.find([',', ';']).unwrap();
        rest[..end].parse().unwrap()
    };
    let flight = include_str!("../../../../../ui/src/flight/flight.ts");
    let home = include_str!("../../../../../ui/src/onboarding/home.ts");
    let samples = |seconds: f64| (seconds * f64::from(crate::RATE)).round() as u64;
    assert_eq!(samples(number(flight, "FLIGHT")), FLIGHT);
    assert_eq!(samples(number(home, "UPBEAT")), UPBEAT + PUSH as u64);
}

#[test]
fn the_app_joins_the_music_as_its_composer_did() {
    let music = Music::read();
    // Leaving every stop after every bar takes a while without an optimised build. One loop goes round either way.
    let ways: Vec<[usize; STOPS]> = if cfg!(debug_assertions) {
        vec![[2, 12, 3, 1, 5, 1]]
    } else {
        (1..=12).map(|bars| [bars; STOPS]).collect()
    };
    for bars in ways {
        let (theirs, ours) = (music.route(bars), music.climb(bars));
        let line = (bars.iter().sum::<usize>() + STOPS - 1) * BAR;
        // He leaps when the person says so, and not at a bar line. The last loop stays until then.
        let (until, from) = (line - BEFORE, line + CROSS as usize);
        let climb = largest_difference(&ours[..until], &theirs[..until]);
        assert!(climb < APART, "after {bars:?} bars: {climb}");
        let leap = largest_difference(&ours[from..theirs.len()], &theirs[from..]);
        assert!(leap < APART, "the leap after {bars:?} bars: {leap}");
    }
}
