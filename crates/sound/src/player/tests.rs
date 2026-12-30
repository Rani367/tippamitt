use super::*;
use crate::{Entry, RATE};
use std::sync::mpsc;

const BLOCK: usize = 256;

/// A loudspeaker that nobody hears. It asks for sound at the pace of a real one, and writes everything down.
#[derive(Clone, Default)]
struct Pretend(Arc<Mutex<Tape>>);

#[derive(Default)]
struct Tape {
    /// Of the left side, over all openings.
    out: Vec<f32>,
    /// When each block was asked for.
    asked: Vec<Instant>,
    opened: usize,
    is_open: bool,
    stop: Option<mpsc::Sender<()>>,
}

impl Output for Pretend {
    fn open(&mut self, mut mixer: Mixer) -> Result<(), SoundError> {
        let (stop, stopped) = mpsc::channel();
        let mut tape = self.0.lock().unwrap();
        (tape.is_open, tape.stop) = (true, Some(stop));
        tape.opened += 1;
        let tape = self.0.clone();
        thread::spawn(move || {
            let began = Instant::now();
            for n in 0_u32.. {
                let at = began + time(BLOCK) * n;
                let pause = at.saturating_duration_since(Instant::now());
                if stopped.recv_timeout(pause) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
                let mut block = [0.0; 2 * BLOCK];
                let asked = Instant::now();
                mixer.render(&mut block, 2);
                let mut tape = tape.lock().unwrap();
                tape.asked.push(asked);
                tape.out.extend(block.iter().step_by(2));
            }
        });
        Ok(())
    }
    fn close(&mut self) {
        let mut tape = self.0.lock().unwrap();
        (tape.is_open, tape.stop) = (false, None);
    }
}

#[derive(Default)]
struct World(Mutex<Facts>);

impl Surroundings for World {
    fn look(&self) -> Facts {
        *self.0.lock().unwrap()
    }
}

/// Every sound is a steady level of its own, in thousandths, and as long as in the real set.
fn level(cue: Cue) -> i16 {
    let place = Cue::ALL.iter().position(|c| *c == cue).unwrap();
    10 + 10 * place as i16
}
const FOREST: i16 = 500;

fn of(level: i16, length: usize, heard: usize) -> (Entry, Clip) {
    let entry = Entry {
        length,
        heard,
        ..Entry::default()
    };
    // Rounded so that dividing by 32768 brings it back.
    let sample = (f32::from(level) / 1_000.0 * 32_768.0).round() as i16;
    (entry, Clip::new(vec![[sample; 2]; length]))
}

fn library() -> Library {
    let second = RATE as usize;
    let sounds = Cue::ALL.into_iter().flat_map(|cue| {
        let length = match cue {
            Cue::HeadsUp => 2 * second,
            Cue::Leap => 85_395,
            _ => second / 2,
        };
        cue.takes().iter().map(move |name| {
            let (entry, clip) = of(level(cue), length, length);
            (name.to_string(), entry, clip)
        })
    });
    let (entry, clip) = of(FOREST, second, second);
    Library::of(sounds.chain([(BED.to_string(), entry, clip)]))
}

struct Room {
    player: Player,
    tape: Pretend,
    world: Arc<World>,
}

impl Room {
    fn new() -> Self {
        Self::with(library())
    }
    fn with(library: Library) -> Self {
        let (tape, world) = (Pretend::default(), Arc::new(World::default()));
        let player = Player::new(library, Box::new(tape.clone()), world.clone()).unwrap();
        Self {
            player,
            tape,
            world,
        }
    }
    /// Tip is there, and everything is in memory.
    fn awake() -> Self {
        let room = Self::new();
        room.player.attend(true);
        wait(150);
        room
    }
    fn heard(&self) -> Vec<f32> {
        self.tape.0.lock().unwrap().out.clone()
    }
    fn is_open(&self) -> bool {
        self.tape.0.lock().unwrap().is_open
    }
    /// The first sample with this level at the least.
    fn first(&self, level: i16) -> Option<usize> {
        let least = f32::from(level) / 1_000.0 * 0.8;
        self.heard().iter().position(|s| *s > least)
    }
    fn last_level(&self) -> f32 {
        *self.heard().last().unwrap()
    }
}

fn wait(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

#[test]
fn at_rest_nothing_is_open_and_nothing_is_asked() {
    let room = Room::new();
    wait(50);
    assert!(!room.is_open());
    // A sound opens the loudspeaker, and a while later everything is closed again.
    room.player.cue(Cue::Sent);
    wait(100);
    assert!(room.is_open() && room.first(level(Cue::Sent)).is_some());
    wait(1_300);
    assert!(!room.is_open());
    let mut left = Vec::new();
    room.player.played().take(&mut left);
    assert!(left.is_empty());
    room.player.cue(Cue::Heard);
    wait(100);
    assert_eq!(room.tape.0.lock().unwrap().opened, 2);
}

#[test]
fn a_sound_begins_within_fifteen_milliseconds() {
    let room = Room::awake();
    // The Mac may be busy with something else at one moment, but not at every one.
    let mut late: Vec<Duration> = (0..9)
        .map(|_| {
            let from = room.heard().len();
            let asked = Instant::now();
            room.player.cue(Cue::NeedsYou);
            wait(60);
            let tape = room.tape.0.lock().unwrap();
            let first = tape.out[from..].iter().position(|s| *s > 0.0).unwrap();
            let block = (from + first) / BLOCK;
            // Its last sample is handed over at the end of the block.
            let late = tape.asked[block].saturating_duration_since(asked) + time(BLOCK);
            drop(tape);
            room.player.fade(Cue::NeedsYou, Duration::from_millis(1));
            wait(30);
            late
        })
        .collect();
    late.sort();
    assert!(late[4] < Duration::from_millis(15), "{late:?}");
}

/// Every step from one sample to the next is far smaller than the sounds themselves.
fn assert_smooth(out: &[f32]) {
    let most = out
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(most < 0.012, "a jump of {most}");
}

#[test]
fn one_sound_takes_the_place_of_another_without_a_click() {
    let room = Room::awake();
    room.player.cue(Cue::HeadsUp);
    wait(300);
    // Weaker, so nobody hears it.
    room.player.cue(Cue::Heard);
    wait(100);
    room.player.cue(Cue::Stopped);
    wait(300);
    let out = room.heard();
    assert_smooth(&out);
    let of = |cue| f32::from(level(cue)) / 1_000.0;
    let is = |sample: f32, wanted: f32| (sample - wanted).abs() < 0.001;
    let change = out.iter().rposition(|s| is(*s, of(Cue::HeadsUp))).unwrap();
    let gone = change + RATE as usize * 45 / 1_000;
    assert!(
        out[gone..].iter().all(|s| is(*s, of(Cue::Stopped))),
        "alone after 40 ms"
    );
}

#[test]
fn the_answer_follows_the_heads_up_at_two_seconds_sharp() {
    let room = Room::awake();
    room.player.cue(Cue::HeadsUp);
    wait(1_900);
    room.player.cue(Cue::Sent);
    wait(400);
    let out = room.heard();
    let begins = out.iter().position(|s| *s > 0.0).unwrap();
    let sent = f32::from(level(Cue::Sent)) / 1_000.0;
    let then = begins + 2 * RATE as usize;
    // Fifty samples are the edges of the two.
    assert!(out[then + 50] > sent * 0.99 && out[then - 60] < sent * 0.99);
    assert!(
        out[then - 2] < 0.005 && out[then + 2] < 0.01,
        "one after the other"
    );
}

#[test]
fn whoever_speaks_is_not_talked_over() {
    let room = Room::awake();
    room.player.cue(Cue::NeedsYou);
    wait(100);
    let from = room.heard().len();
    room.player.person(true);
    wait(200);
    let out = room.heard();
    let gone = from + RATE as usize * 80 / 1_000;
    assert!(out[gone..].iter().all(|s| *s == 0.0), "gone after 60 ms");
    assert_smooth(&out);
    room.player.cue(Cue::Sent);
    room.player.cue(Cue::Stopped);
    wait(100);
    assert_eq!(room.last_level(), 0.0);
    room.player.person(false);
    wait(100);
    let stopped = f32::from(level(Cue::Stopped)) / 1_000.0;
    assert!(
        (room.last_level() - stopped).abs() < 0.001,
        "it may come later"
    );
}

#[test]
fn a_call_silences_everything_until_it_is_over() {
    let room = Room::new();
    room.world.0.lock().unwrap().in_call = true;
    room.player.attend(true);
    room.player.tour(Tour::At(0));
    wait(300);
    for cue in Cue::ALL {
        room.player.cue(cue);
    }
    wait(300);
    assert!(room.heard().iter().all(|s| *s == 0.0));
    assert_eq!(
        room.player.cue(Cue::Sent),
        Duration::ZERO,
        "words need not wait"
    );
    *room.world.0.lock().unwrap() = Facts::default();
    wait(4_500);
    assert!(room.last_level() > 0.4, "the forest is back");
}

#[test]
fn the_forest_goes_while_the_microphone_is_open_and_comes_back() {
    let room = Room::new();
    room.player.tour(Tour::At(3));
    wait(2_300);
    let full = f32::from(FOREST) / 1_000.0;
    assert!((room.last_level() - full).abs() < 0.01);
    room.player.ear(Ear::Opening);
    wait(320);
    assert_eq!(room.last_level(), 0.0);
    room.player.ear(Ear::Open);
    room.player.ear(Ear::Closed);
    wait(800);
    assert_eq!(room.last_level(), 0.0, "not yet");
    wait(1_500);
    assert!((room.last_level() - full).abs() < 0.01);
    room.player.tip(true);
    wait(300);
    assert!((room.last_level() - full * UNDER_WORDS).abs() < 0.01);
    room.player.tour(Tour::Over);
    wait(1_100);
    assert_eq!(room.last_level(), 0.0);
    assert_smooth(&room.heard());
}

#[test]
fn he_lands_when_the_flight_is_over() {
    let room = Room::new();
    room.player.choose(true, true);
    room.player.tour(Tour::At(5));
    wait(100);
    room.player.choose(false, true);
    room.player.choose(true, true);
    wait(1_200);
    let from = room.heard().len();
    room.player.tour(Tour::Leap);
    wait(2_400);
    let out = &room.heard()[from..];
    // Both stand on the forest, whose level is known by then.
    let steps: Vec<usize> = (100..out.len())
        .filter(|i| out[*i] - out[i - 50] > 0.15)
        .collect();
    let first = steps[0];
    let second = steps.iter().find(|i| **i > first + 1_000).unwrap();
    assert!(
        (second - first).abs_diff(FLIGHT as usize) < 30,
        "{}",
        second - first
    );
}

#[test]
fn nothing_lands_when_the_flight_is_cut_short() {
    let room = Room::with(with_music());
    room.player.tour(Tour::At(5));
    wait(1_200);
    room.player.tour(Tour::Leap);
    wait(500);
    assert!(room.last_level() > 0.1);
    room.player.tour(Tour::Cut);
    wait(700);
    let from = room.heard().len();
    wait(1_600);
    assert!(room.heard()[from..].iter().all(|s| *s == 0.0));
    room.player.tour(Tour::Over);
    assert_smooth(&room.heard());
}

#[test]
fn without_files_and_without_wishes_there_is_silence() {
    let room = Room::with(Library::default());
    room.player.cue(Cue::Sent);
    room.player.tour(Tour::At(0));
    room.player.tour(Tour::Leap);
    room.player.tour(Tour::Over);
    wait(200);
    assert!(room.heard().iter().all(|s| *s == 0.0));

    let room = Room::new();
    room.player.choose(false, false);
    room.player.attend(true);
    room.player.tour(Tour::At(0));
    room.player.cue(Cue::Sent);
    wait(200);
    assert!(!room.is_open(), "not even opened");
    assert_eq!(room.player.cue(Cue::Sent), Duration::ZERO);
}

/// Steady levels again: 0.1 to 0.15 for the loops, 0.21 to 0.25 for the lifts, 0.4 for the leap. Bars of 0.25 s.
fn with_music() -> Library {
    let bar = RATE as usize / 4;
    let piece = |name: String, level: i16, bars: u32, lands| {
        let (mut entry, clip) = of(level, bar * bars as usize, bar * bars as usize);
        entry.music = Some(crate::Measure {
            bar: bar as f64,
            bars,
            lands,
        });
        (name, entry, clip)
    };
    let loops = (1..=6).map(|n| piece(format!("tour-{n}"), 90 + 10 * n, 4, None));
    let lifts = (1..6).map(|n| piece(format!("lift-{n}"), 200 + 10 * n, 2, None));
    let leap = piece(crate::LEAP_PIECE.into(), 400, 12, Some(3 * bar + 60_000));
    Library::of(loops.chain(lifts).chain([leap]).collect::<Vec<_>>())
}

#[test]
fn the_first_notes_of_the_tour_are_heard() {
    // Also when the loudspeaker was opened a moment ago for something else.
    for is_warm in [false, true] {
        let room = Room::with(with_music());
        if is_warm {
            room.player.warm();
            wait(100);
        }
        room.player.tour(Tour::At(0));
        wait(600);
        let out = room.heard();
        let begins = out.iter().position(|s| *s > 0.0).unwrap();
        let full = out.iter().position(|s| (s - 0.05).abs() < 0.0005);
        assert!(
            full.is_some_and(|full| full - begins < RATE as usize * 15 / 100),
            "warm: {is_warm}, from {begins} to {full:?}"
        );
    }
}

#[test]
fn the_music_climbs_along_and_makes_room() {
    let room = Room::with(with_music());
    // As it is heard: 6 dB below the file.
    let is = |level: f32| {
        let now = room.last_level();
        assert!(
            (now - level / 2.0).abs() < 0.002,
            "{now} and not {level} / 2"
        );
    };
    room.player.tour(Tour::At(0));
    wait(1_800);
    is(0.10);
    room.player.tour(Tour::At(1));
    wait(1_500);
    is(0.11);
    // Far up, and back to the foot.
    room.player.tour(Tour::At(5));
    wait(1_500);
    is(0.15);
    room.player.tour(Tour::At(0));
    wait(1_500);
    is(0.10);

    room.player.tip(true);
    wait(350);
    is(0.10 * UNDER_WORDS);
    room.player.tip(false);
    wait(1_200);
    is(0.10);
    // Speaking to Tip: nothing at all until a second after the microphone has closed.
    room.player.ear(Ear::Open);
    wait(350);
    is(0.0);
    room.player.ear(Ear::Closed);
    wait(900);
    is(0.0);
    wait(1_300);
    is(0.10);

    room.player.choose(true, false);
    wait(700);
    is(0.0);
    room.player.choose(true, true);
    wait(1_800);
    is(0.10);

    room.player.tour(Tour::Leap);
    room.player.tour(Tour::Over);
    wait(700);
    is(0.40);
    // It rings out, and then the loudspeaker is closed.
    wait(3_200);
    assert!(!room.is_open());
    assert_smooth(&room.heard());
}
