//! Tip's real sounds in a pretended room, with a recorded voice, to prove that he does not take himself for a person and
//! still hears one.

use super::*;
use crate::resample::Resampler;
use std::path::Path;

const EFFECTS: &str = "../../assets/sound/effects";
/// How loud the sounds come back, from headphones to a Mac that is far too loud. The sounds themselves are at -20 to
/// -30 dB, and the room is quiet, so the second one is just about heard.
const GAINS: [f32; 6] = [0.0, 0.02, 0.05, 0.1, 0.3, 1.0];
/// The way through macOS, the loudspeaker and the air, in samples: 10, 30 and 60 ms.
const DELAYS: [usize; 3] = [160, 480, 960];

/// All of them with an optimised build. Without, they take turns, or this would run for minutes.
fn delays(turn: usize) -> Vec<usize> {
    if cfg!(debug_assertions) {
        vec![DELAYS[turn % DELAYS.len()]]
    } else {
        DELAYS.into()
    }
}

/// One channel at the given rate.
fn recorded(path: &str, rate: u32) -> Vec<f32> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let frames = sound::read_frames::<f32>(&path, 0, None).unwrap();
    let mono: Vec<f32> = frames.iter().map(|[l, r]| (l + r) / 2.0).collect();
    let mut out = Vec::new();
    let mut resampler = Resampler::new(sound::RATE, rate).unwrap();
    resampler.push(&mono, &mut out).unwrap();
    out
}

fn effect(name: &str) -> Sound {
    let played = recorded(&format!("{EFFECTS}/{name}.wav"), sound::RATE);
    Sound::new(name, played)
}

/// The takes of every sound that can be heard for so long at most, as the app counts it: until it has fallen by 30 dB.
fn effects(most: Duration) -> Vec<Sound> {
    let takes = sound::Cue::ALL.iter().flat_map(|c| c.takes());
    takes
        .map(|name| effect(name))
        .filter(|sound| {
            let loudest = sound.played.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            let end = sound
                .played
                .iter()
                .rposition(|s| s.abs() > loudest * 0.0316);
            end.unwrap() < (most.as_secs_f32() * sound::RATE as f32) as usize
        })
        .collect()
}

/// The first words of the recording, spoken by a voice that Tip does not know.
fn person() -> Vec<f32> {
    let all = recorded("tests/data/hey-tippamitt.wav", RATE);
    let begins = all.iter().position(|s| s.abs() > 0.02).unwrap();
    all[begins..begins + RATE as usize * 3 / 2].to_vec()
}

/// The same noise every time, from -1 to 1.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// A sound, and the same with the walls behind it as the microphone would hear it at its rate.
struct Sound {
    name: String,
    played: Vec<f32>,
    in_room: Vec<f32>,
}

impl Sound {
    fn new(name: &str, played: Vec<f32>) -> Self {
        const WALLS: usize = RATE as usize / 8;
        let mut noise = Noise(9);
        let walls = (20..WALLS).step_by(7).map(|i| {
            let fade = (-(i as f32) * 5.0 / WALLS as f32).exp();
            (i, 0.35 * noise.next() * fade)
        });
        let mut plain = Vec::new();
        let mut resampler = Resampler::new(sound::RATE, RATE).unwrap();
        resampler.push(&played, &mut plain).unwrap();
        let mut in_room = vec![0.0; plain.len() + WALLS];
        for (later, part) in std::iter::once((0, 1.0)).chain(walls) {
            for (out, sample) in in_room[later..].iter_mut().zip(&plain) {
                *out += sample * part;
            }
        }
        Self {
            name: name.into(),
            played,
            in_room,
        }
    }

    /// Late, and bent by a small loudspeaker.
    fn echo(&self, gain: f32, delay: usize) -> Vec<f32> {
        let sound = self.in_room.iter().map(|s| (s * gain).tanh());
        std::iter::repeat_n(0.0, delay).chain(sound).collect()
    }
}

/// Nobody plays anything.
fn silence() -> Sound {
    Sound {
        name: "silence".into(),
        played: Vec::new(),
        in_room: Vec::new(),
    }
}

#[derive(Default)]
struct Tape {
    played: Vec<f32>,
    /// What the session told us.
    person: Vec<bool>,
}

#[derive(Clone, Default)]
struct Loudspeaker(Arc<Mutex<Tape>>);

impl OwnSounds for Loudspeaker {
    fn played(&mut self, out: &mut Vec<f32>) {
        out.append(&mut self.0.lock().unwrap().played);
    }
    fn person(&mut self, speaks: bool) {
        self.0.lock().unwrap().person.push(speaks);
    }
}

struct Room {
    rig: Rig,
    tape: Loudspeaker,
    noise: Noise,
    gain: f32,
    delay: usize,
}

impl Room {
    fn new(mode: Mode, gain: f32, delay: usize) -> Self {
        Self::with(Box::new(EnergyVad::new()), mode, gain, delay)
    }

    fn with(activity: Box<dyn VoiceActivity>, mode: Mode, gain: f32, delay: usize) -> Self {
        let world = Shared::default();
        let parts = Parts {
            activity,
            ..parts(&world)
        };
        let mut rig = Rig::with_parts(parts, world, SessionConfig::default());
        let tape = Loudspeaker::default();
        rig.engine.share(Box::new(tape.clone()));
        // Played before anybody listened, so it teaches nothing.
        tape.0.lock().unwrap().played = vec![0.5; 48_000];
        rig.start(mode);
        let mut room = Self {
            rig,
            tape,
            noise: Noise(5),
            gain,
            delay,
        };
        room.play(&silence(), &[], 500);
        room
    }

    /// Plays a sound while the person says something `after` so many milliseconds. Returns when that was noticed, in
    /// milliseconds after they began.
    fn play(&mut self, sound: &Sound, words: &[f32], after: usize) -> Option<usize> {
        let echo = sound.echo(self.gain, self.delay);
        self.tape.0.lock().unwrap().person.clear();
        let begins = after * STEP / 10;
        let length = echo.len().max(begins + words.len());
        let mut noticed = None;
        // And some quiet behind it.
        for step in 0..length / STEP + 70 {
            let at = |list: &[f32], i: usize| list.get(i).copied().unwrap_or(0.0);
            let played = (step * 3 * STEP..(step + 1) * 3 * STEP).map(|i| at(&sound.played, i));
            self.tape.0.lock().unwrap().played.extend(played);
            let audio = (step * STEP..(step + 1) * STEP).map(|i| {
                let said = i.checked_sub(begins).map_or(0.0, |i| at(words, i));
                at(&echo, i) + said + 0.0006 * self.noise.next()
            });
            self.rig.step(audio.collect());
            let speaks = self.tape.0.lock().unwrap().person.last() == Some(&true);
            if speaks && noticed.is_none() {
                noticed = Some((step + 1) * 10 - after.min((step + 1) * 10));
            }
        }
        noticed
    }

    /// Has heard enough of Tip to know the room.
    fn learn(&mut self) {
        for _ in 0..6 {
            assert_eq!(self.play(&effect("heard"), &[], 0), None);
        }
    }

    /// How much of the words is in what the recogniser was given, from 0 to 1, wherever they begin.
    fn kept(&self, words: &[f32]) -> f32 {
        let fed = self.rig.get(|w| w.fed.clone());
        // Every so many samples are enough to find the place.
        let alike = |at: usize, step: usize| {
            let pairs = fed[at..].iter().zip(words).step_by(step);
            let (both, own) = pairs.fold((0.0, 0.0), |(b, o), (x, w)| (b + x * w, o + w * w));
            both / own
        };
        let last = fed.len().saturating_sub(words.len());
        let near = (0..last)
            .max_by(|a, b| alike(*a, 97).total_cmp(&alike(*b, 97)))
            .unwrap_or(0);
        (near.saturating_sub(8)..(near + 8).min(last))
            .map(|at| alike(at, 1))
            .fold(0.0, f32::max)
    }

    /// The person speaks over this sound, is noticed soon, and is heard whole. The sound fades as soon as they are noticed.
    fn is_talked_to(&mut self, sound: &Sound, words: &[f32], most: usize) {
        let (name, gain, before) = (&sound.name, self.gain, self.turns());
        self.rig.set(|w| w.fed.clear());
        let noticed = self.play(sound, words, 200);
        let late = noticed.unwrap_or_else(|| panic!("{name}, {gain}: nobody was heard"));
        assert!(late <= most, "{name}, {gain}: {late} ms");
        assert_eq!(self.turns(), before + 1, "{name}, {gain}");
        let kept = self.kept(words);
        assert!(kept > 0.94, "{name}, {gain}: {kept} of the words");
        // The end of the turn.
        self.rig.quiet(1_500);
    }

    fn turns(&self) -> usize {
        self.rig.get(|w| w.utterances)
    }
}

#[test]
fn without_the_canceller_every_sound_would_be_a_request() {
    let mut rig = Rig::new(&[]);
    rig.start(Mode::HandsFree);
    rig.quiet(500);
    rig.hear(&effect("sent").echo(0.1, 480));
    assert_eq!(rig.get(|w| w.utterances), 1, "or the room proves nothing");
}

#[test]
fn from_the_first_one_on_no_short_sound_is_taken_for_a_person() {
    let sounds = effects(Duration::from_millis(1_600));
    assert!(sounds.len() > 36, "{}", sounds.len());
    for (i, sound) in sounds.iter().enumerate() {
        for (j, gain) in GAINS.into_iter().enumerate() {
            for delay in delays(i + j) {
                let mut room = Room::new(Mode::HandsFree, gain, delay);
                let name = &sound.name;
                assert_eq!(room.play(sound, &[], 0), None, "{name}, {gain}, {delay}");
                assert_eq!(room.turns(), 0, "{name}, {gain}, {delay}");
            }
        }
    }
}

#[test]
fn nor_is_one_once_the_room_is_known() {
    let sounds = effects(Duration::from_millis(1_600));
    // Only the real detector copes with one that comes back as loud as it was played, see below.
    for (i, gain) in GAINS.into_iter().filter(|g| *g < 1.0).enumerate() {
        for delay in delays(i) {
            let mut room = Room::new(Mode::HandsFree, gain, delay);
            room.learn();
            for sound in &sounds {
                let name = &sound.name;
                assert_eq!(room.play(sound, &[], 0), None, "{name}, {gain}, {delay}");
            }
            assert_eq!(room.turns(), 0);
        }
    }
}

#[test]
fn holding_the_key_a_sound_is_not_a_word() {
    let mut room = Room::new(Mode::PushToTalk, 0.3, 480);
    assert_eq!(room.play(&effect("sent"), &[], 0), None);
    room.rig.finish();
    room.rig.quiet(300);
    let events = room.rig.take_events();
    assert_eq!(failure(last_words(&events).0), VoiceFailure::NothingHeard);
}

/// What the person says over a sound arrives from its first syllable on, however loud the sound is.
#[test]
fn whoever_speaks_over_a_sound_is_heard_whole() {
    let words = person();
    let names = ["sent", "needs-you", "heard", "step-1", "page-up"];
    let gains: &[f32] = if cfg!(debug_assertions) {
        &[0.0, 0.3]
    } else {
        &[0.0, 0.1, 0.3, 1.0]
    };
    for gain in gains.iter().copied() {
        // At first, when nothing is known about the room, and later on.
        for name in names {
            let mut room = Room::new(Mode::HandsFree, gain, 480);
            room.is_talked_to(&effect(name), &words, 1_600);
        }
        let mut room = Room::new(Mode::HandsFree, gain, 480);
        room.learn();
        for name in names {
            let sound = effect(name);
            room.play(&sound, &[], 0);
            let most = match gain {
                0.0 => 150,
                0.1 => 600,
                _ => 1_600,
            };
            room.is_talked_to(&sound, &words, most);
        }
    }
}

/// A short answer may be over before the sound is. In a loud room it takes a few sounds before it is noticed there.
#[test]
fn a_short_answer_within_a_sound_counts() {
    let words = &person()[..RATE as usize / 2];
    for gain in [0.0, 0.02, 0.05, 0.1, 0.3] {
        let mut room = Room::new(Mode::HandsFree, gain, 480);
        assert_eq!(room.play(&effect("needs-you"), &[], 0), None);
        // How loud it came back is remembered from one microphone to the next.
        room.rig.stop();
        room.rig.quiet(100);
        room.rig.start(Mode::HandsFree);
        room.play(&silence(), &[], 500);
        if gain > 0.05 {
            room.learn();
        }
        let sound = effect("needs-you");
        assert!(room.play(&sound, words, 150).is_some(), "{gain}");
        assert_eq!(room.turns(), 1, "{gain}");
        let kept = room.kept(words);
        assert!(kept > 0.95, "{gain}: {kept}");
    }
}

#[test]
fn nothing_that_goes_on_for_ever_makes_tip_deaf() {
    let mut room = Room::new(Mode::HandsFree, 0.0, 480);
    let hum: Vec<f32> = (0..4 * sound::RATE)
        .map(|i| 0.1 * (i as f32 * 0.03).sin())
        .collect();
    let hum = Sound::new("hum", hum);
    let noticed = room.play(&hum, &person(), 1_700).unwrap();
    assert!(noticed < 500, "{noticed}");
}

#[test]
fn the_end_of_the_words_is_told_as_well() {
    let mut room = Room::new(Mode::HandsFree, 0.3, 480);
    room.play(&silence(), &person(), 100);
    room.rig.quiet(3_000);
    assert_eq!(room.tape.0.lock().unwrap().person, [true, false]);
    room.play(&silence(), &person(), 100);
    room.rig.stop();
    room.rig.quiet(100);
    assert_eq!(room.tape.0.lock().unwrap().person.last(), Some(&false));
}

/// The detector that the app really uses, if its file is here.
#[cfg(feature = "parakeet")]
#[test]
fn the_real_detector_agrees() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../app/bundle/vendor/voice/silero-vad-v6.2-F32.gguf");
    if !file.exists() {
        return eprintln!("skipped, because {} is not here", file.display());
    }
    let room = |gain| {
        let vad = crate::SileroVad::load(&file).unwrap();
        Room::with(Box::new(vad), Mode::HandsFree, gain, 480)
    };
    for gain in GAINS {
        let mut room = room(gain);
        for sound in effects(Duration::from_millis(1_600)) {
            assert_eq!(room.play(&sound, &[], 0), None, "{}, {gain}", sound.name);
        }
        assert_eq!(room.turns(), 0);
    }
    for gain in [0.1, 0.3] {
        let mut room = room(gain);
        room.learn();
        let late = room.play(&effect("needs-you"), &person(), 200).unwrap();
        assert!(late < 700, "{gain}: {late}");
    }
}
