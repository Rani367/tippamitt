//! Every sample of the pretended music says which piece it is from and where in it, so nothing has to be judged by ear.

use super::*;
use crate::{
    Clip, Entry,
    mixer::{Desk, Mixer},
};

mod composer;

/// A bar that is not a whole number of samples, as in real music.
const BAR: f64 = 36_000.4;
const BARS: u32 = 4;
/// Places are told apart up to here.
const PLACES: usize = 30_000;

/// What stands on the left side of a piece: 100 to 105 for the loops, 201 to 205 for the lifts, 300 for the leap.
fn code(name: &str) -> i16 {
    let number = || name[5..].parse::<i16>().unwrap();
    match &name[..4] {
        "tour" => 99 + number(),
        "lift" => 200 + number(),
        _ => 300,
    }
}

fn piece(name: &str, bars: u32, tail: usize, lands: Option<usize>) -> (String, Entry, Clip) {
    let bar = if name.starts_with("tour") {
        (BAR * f64::from(BARS)).round() / f64::from(BARS)
    } else {
        BAR
    };
    let length = (bar * f64::from(bars)).round() as usize + tail;
    let frames = (0..length)
        .map(|i| [code(name) * 100, (i % PLACES) as i16])
        .collect();
    let music = Some(Measure { bar, bars, lands });
    let entry = Entry {
        length,
        music,
        ..Entry::default()
    };
    (name.into(), entry, Clip::new(frames))
}

fn pieces() -> Vec<(String, Entry, Clip)> {
    let loops = (1..=STOPS).map(|n| piece(&format!("tour-{n}"), BARS, 0, None));
    // One and two bars, with some room after them.
    let lifts = (1..STOPS).map(|n| piece(&format!("lift-{n}"), 1 + n as u32 % 2, 2_000, None));
    let leap = piece(LEAP_PIECE, 1, 200_000, Some(100_000));
    loops.chain(lifts).chain([leap]).collect()
}

struct Stage {
    library: Library,
    shelf: Shelf,
    score: Score,
    mixer: Mixer,
    desk: Desk,
    /// Everything that was played.
    out: Vec<[f32; 2]>,
}

impl Stage {
    fn new(pieces: Vec<(String, Entry, Clip)>) -> Self {
        let mut shelf = Shelf::default();
        for (name, _, clip) in &pieces {
            shelf.put(name.clone(), clip.clone());
        }
        let (mixer, desk, _) = Mixer::new();
        Self {
            library: Library::of(pieces),
            shelf,
            score: Score::default(),
            mixer,
            desk,
            out: Vec::new(),
        }
    }

    fn now(&self) -> u64 {
        self.out.len() as u64
    }

    fn order(&mut self, orders: Vec<Order>) {
        for order in orders {
            assert!(self.desk.orders.push(order).is_ok());
        }
    }

    fn go(&mut self, to: usize) -> bool {
        let (now, mut orders) = (self.now(), Vec::new());
        let has_gone = self
            .score
            .go(to, now, &self.library, &mut self.shelf, &mut orders);
        self.order(orders);
        has_gone
    }

    fn play_until(&mut self, end: u64) {
        while self.now() < end {
            let mut block = [0.0; 2 * 256];
            self.mixer.render(&mut block, 2);
            self.out.extend(block.chunks(2).map(|f| [f[0], f[1]]));
        }
        while self.desk.spent.pop().is_ok() {}
    }

    /// The piece that is heard alone at this sample, and the place in it.
    fn at(&self, sample: u64) -> (i16, usize) {
        let [piece, place] =
            self.out[sample as usize].map(|s| (s / GAIN * 32_768.0).round() as i16);
        (piece / 100, place as usize)
    }

    /// Bar lines of what began at this sample.
    fn line(begins: u64, number: u64) -> u64 {
        let round = (BAR * f64::from(BARS)).round();
        begins + (round * number as f64 / f64::from(BARS)).round() as u64
    }
}

/// Everything is heard alone from here on.
fn settled(at: u64) -> u64 {
    at + u64::from(OVERLAP) + 10
}

/// Goes from one stop to another in the middle of a bar, and returns the sample at which the lift began.
fn climb(stage: &mut Stage, from: usize, to: usize, lift: i16) {
    assert!(stage.go(from));
    let begins = AHEAD;
    let asked = Stage::line(begins, 6) + 7_000;
    stage.play_until(asked);
    let asked = stage.now();
    assert!(stage.go(to));
    stage.play_until(asked + 400_000);

    // The loop goes on to the next line, and makes room for the lift just before it.
    let round = (BAR * f64::from(BARS)).round() as u64;
    let line = begins + round + (3.0 * round as f64 / f64::from(BARS)).round() as u64;
    assert!(line > asked && line < asked + BAR.ceil() as u64);
    let last = line - u64::from(EASE) - 1;
    let place = ((last - begins) % round) as usize % PLACES;
    assert_eq!(stage.at(last), (100 + from as i16, place));
    // The lift begins there, and has the place to itself before its first beat.
    let later = settled(line);
    assert_eq!(
        stage.at(later),
        (200 + lift, (later - line) as usize % PLACES),
        "{from} to {to}"
    );
    // The next loop begins where the lift has its last line, although the lift rings on.
    let bars = 1 + lift as u32 % 2;
    let home = line + (BAR * f64::from(bars)).round() as u64;
    let later = settled(home).max(home + 2_100);
    assert_eq!(
        stage.at(later),
        (100 + to as i16, (later - home) as usize % PLACES)
    );
}

#[test]
fn a_loop_goes_round_without_a_seam() {
    let mut stage = Stage::new(pieces());
    assert!(stage.go(0));
    let round = (BAR * f64::from(BARS)).round() as u64;
    stage.play_until(AHEAD + 4 * round);
    for sample in AHEAD + u64::from(OVERLAP)..stage.now() {
        let place = ((sample - AHEAD) % round) as usize;
        assert_eq!(stage.at(sample), (100, place % PLACES), "sample {sample}");
    }
}

#[test]
fn every_way_goes_over_a_lift_at_the_next_bar_line() {
    // Up, down, and far in both directions.
    for (from, to, lift) in [
        (0, 1, 1),
        (2, 3, 3),
        (3, 2, 2),
        (1, 0, 1),
        (0, 5, 5),
        (5, 0, 1),
    ] {
        climb(&mut Stage::new(pieces()), from, to, lift);
    }
}

#[test]
fn somebody_who_turns_back_in_time_hears_nothing_of_it() {
    let mut stage = Stage::new(pieces());
    stage.go(1);
    stage.play_until(Stage::line(AHEAD, 5) + 6_000);
    let asked = stage.now();
    stage.go(2);
    stage.play_until(asked + 5_000);
    stage.go(1);
    stage.play_until(asked + 200_000);
    let round = (BAR * f64::from(BARS)).round() as u64;
    for sample in asked..stage.now() {
        let place = ((sample - AHEAD) % round) as usize;
        assert_eq!(stage.at(sample), (101, place % PLACES));
    }
}

#[test]
fn a_new_goal_during_a_lift_waits_for_its_next_line() {
    let mut stage = Stage::new(pieces());
    stage.go(0);
    stage.play_until(Stage::line(AHEAD, 4) + 6_000);
    stage.go(1);
    // Somewhere in the first of the two bars of the first lift.
    let round = (BAR * f64::from(BARS)).round() as u64;
    let line = AHEAD + round + (round as f64 / f64::from(BARS)).round() as u64;
    stage.play_until(line + 9_000);
    stage.go(4);
    stage.play_until(line + 400_000);
    let next = line + BAR.round() as u64;
    let last = BAR.round() as usize - EASE as usize - 1;
    assert_eq!(stage.at(line + last as u64), (201, last % PLACES));
    // The fourth lift has one bar, and then the fifth loop begins.
    let home = next + BAR.round() as u64;
    assert_eq!(stage.at(home - 1).0, 204);
    let later = settled(home);
    assert_eq!(stage.at(later), (104, (later - home) as usize % PLACES));
}

#[test]
fn who_comes_too_late_for_a_line_leaves_at_the_next_one() {
    // The planner is asked between two blocks, so these are the last block before the limit and the first one after it.
    let line = Stage::line(AHEAD, 3);
    let limit = line - u64::from(EASE) - AHEAD;
    for (asked, leaves) in [
        (limit - limit % 256, line),
        (limit - limit % 256 + 256, Stage::line(AHEAD, 4)),
        (line - 200, Stage::line(AHEAD, 4)),
    ] {
        let mut stage = Stage::new(pieces());
        stage.go(1);
        stage.play_until(asked);
        stage.go(2);
        stage.play_until(leaves + 20_000);
        let round = Stage::line(0, u64::from(BARS));
        for sample in AHEAD + u64::from(OVERLAP)..leaves - u64::from(EASE) {
            let place = ((sample - AHEAD) % round) as usize % PLACES;
            assert_eq!(stage.at(sample), (101, place), "asked at {asked}: {sample}");
        }
        let alone = settled(leaves);
        assert_eq!(stage.at(alone), (202, (alone - leaves) as usize));
    }
}

#[test]
fn a_change_of_mind_under_way_never_cuts_off_what_has_begun() {
    let (line, bar) = (Stage::line(AHEAD, 1), BAR.round() as u64);
    // From the second stop to the third, over a lift of one bar, and then somewhere else.
    let changed = |asked: u64, to: usize| {
        let mut stage = Stage::new(pieces());
        stage.go(1);
        stage.play_until(2_000);
        stage.go(2);
        stage.play_until(asked);
        stage.go(to);
        stage.play_until(line + 300_000);
        stage
    };
    // The old loop has begun to go. It does not come back, and the way back has its own lift.
    let stage = changed(line - 5_000, 1);
    assert_eq!(stage.at(settled(line)).0, 202);
    assert_eq!(stage.at(settled(line + bar)).0, 201);
    // The first lift has two bars.
    assert_eq!(stage.at(settled(line + 3 * bar)).0, 101);

    // Too late for the end of the lift: the loop comes, and is left again after its first bar.
    let home = line + bar;
    let stage = changed(home - 5_000, 3);
    assert_eq!(stage.at(settled(home)).0, 102);
    assert_eq!(stage.at(home + bar - u64::from(EASE) - 300).0, 102);
    let left = settled(home + bar);
    assert_eq!(stage.at(left).0, 203);

    // Both ways over the first lift are the same, so nobody hears it twice.
    let mut stage = Stage::new(pieces());
    stage.go(0);
    stage.play_until(2_000);
    stage.go(1);
    stage.play_until(line + 9_000);
    stage.go(0);
    stage.play_until(line + 300_000);
    let home = line + (2.0 * BAR).round() as u64;
    assert_eq!(stage.at(home - 1).0, 201);
    let later = settled(home);
    assert_eq!(stage.at(later), (100, (later - home) as usize));
}

#[test]
fn a_lift_that_still_rings_goes_with_everything_else() {
    let mut stage = Stage::new(pieces());
    stage.go(1);
    stage.play_until(2_000);
    stage.go(2);
    // The second lift has one bar and rings on over the third loop.
    stage.play_until(Stage::line(AHEAD, 2) + 500);
    stage.go(3);
    let (now, mut orders) = (stage.now(), Vec::new());
    stage.score.hush(now, 100, &mut orders);
    stage.order(orders);
    stage.play_until(now + 5_000);
    assert_ne!(stage.out[now as usize], [0.0, 0.0]);
    assert!(
        stage.out[now as usize + 100..]
            .iter()
            .all(|f| *f == [0.0; 2])
    );
}

#[test]
fn the_landing_in_the_music_is_the_landing_on_the_screen() {
    let mut stage = Stage::new(pieces());
    stage.go(5);
    stage.play_until(200_000);
    let (now, mut orders) = (stage.now(), Vec::new());
    let lands = now + 480 + FLIGHT;
    stage
        .score
        .leap(lands, now, &stage.library, &mut stage.shelf, &mut orders);
    stage.order(orders);
    stage.play_until(now + 300_000);
    assert_eq!(stage.at(lands), (300, 100_000 % PLACES));
    // It rings out to its end, also when the page is gone.
    let end = lands + (BAR.round() as u64 + 200_000 - 100_000);
    assert_ne!(stage.out[end as usize - 100], [0.0, 0.0]);
    assert_eq!(stage.out[end as usize + 10], [0.0, 0.0]);
    assert_eq!(stage.score.goal(), None);
}

#[test]
fn a_late_landing_in_the_music_waits_for_him() {
    let mut all = pieces();
    all.retain(|(name, ..)| name != LEAP_PIECE);
    all.push(piece(LEAP_PIECE, 1, 200_000, Some(20_000)));
    let mut stage = Stage::new(all);
    let mut orders = Vec::new();
    stage
        .score
        .leap(FLIGHT, 0, &stage.library, &mut stage.shelf, &mut orders);
    stage.order(orders);
    stage.play_until(100_000);
    assert_eq!(stage.at(FLIGHT), (300, 20_000));
    assert_eq!(stage.out[FLIGHT as usize - 20_001], [0.0, 0.0]);
}

#[test]
fn nothing_moves_before_the_files_are_there() {
    let all = pieces();
    let mut stage = Stage::new(all.clone());
    stage.shelf = Shelf::default();
    assert!(!stage.go(0) && stage.score.is_silent());
    for (name, _, clip) in all {
        if name != "lift-1" {
            stage.shelf.put(name, clip);
        }
    }
    assert!(stage.go(0));
    stage.play_until(100_000);
    assert!(!stage.go(1), "the lift is missing");
    assert_eq!(stage.score.goal(), Some(0));
    for name in needed(Some(0), 1) {
        assert!(["lift-1", "tour-2", "lift-2", "tour-3"].contains(&name.as_str()));
    }
    assert!(needed(None, 5).contains(&LEAP_PIECE.to_string()));
}

#[test]
fn a_stop_without_music_is_quiet_and_a_missing_lift_is_left_out() {
    let mut all = pieces();
    all.retain(|(name, ..)| name != "tour-3" && name != "lift-1");
    let mut stage = Stage::new(all);
    stage.go(0);
    stage.play_until(150_000);
    assert!(stage.go(1));
    let asked = stage.now();
    stage.play_until(asked + BAR.ceil() as u64 + u64::from(EASE + OVERLAP) + 100);
    assert_eq!(
        stage.at(stage.now() - 1).0,
        101,
        "straight on, at the bar line"
    );
    assert!(stage.go(2) && stage.score.is_silent());
    stage.play_until(stage.now() + 40_000);
    assert_eq!(*stage.out.last().unwrap(), [0.0, 0.0]);
}
