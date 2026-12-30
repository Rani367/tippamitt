//! The thread that plays. It sleeps while there is nothing to hear, and then nothing is open and nothing is in memory.

use crate::{
    Clip, Cue, Facts, Library, Output, SoundError, Surroundings,
    mixer::{Bus, Desk, Mixer, Order, Voice, When},
    rules::{Ear, HEADS_UP, Playing, Rules, Verdict},
    score::{self, FLIGHT, Score, UPBEAT},
    shelf::{Answer, Dice, Errand, Helper, Shelf},
};
use rtrb::Consumer;
use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

/// The forest at night, which goes round for as long as the tour is open.
pub const BED: &str = "night-forest";

/// The loudspeaker stays open for this long after the last sound. Opening it takes longer than a sound may wait.
const LINGER: Duration = Duration::from_millis(if cfg!(test) { 400 } else { 10_000 });
/// How often the surroundings are looked at while something may be heard, and how old a look may be.
const LOOK: Duration = Duration::from_secs(2);
const OLD: Duration = Duration::from_secs(3);
/// How often a sound that has to wait is tried again.
const AGAIN: Duration = Duration::from_millis(10);
/// The music comes back this long after the microphone has closed, over the same time.
const BACK: Duration = Duration::from_secs(1);
/// It goes faster than it comes.
const AWAY: Duration = Duration::from_millis(250);
/// Somebody begins to speak.
const HUSH: Duration = Duration::from_millis(60);
/// One sound takes the place of another.
const CUT: Duration = Duration::from_millis(40);
/// From the order to leap to the first sample of its music, so that everything about it is in time: 10 ms.
const PUSH: u64 = 480;
/// Repeated sounds differ by up to so many decibels.
const SOFTER_BY: f32 = 1.5;
/// The music under Tip's words, and the forest under music.
const UNDER_WORDS: f32 = 0.2;
const UNDER_MUSIC: f32 = 0.35;

fn samples(time: Duration) -> u32 {
    (time.as_secs_f64() * f64::from(crate::RATE)) as u32
}

fn time(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(crate::RATE))
}

fn files(cues: &'static [Cue]) -> impl Iterator<Item = &'static str> {
    cues.iter().flat_map(|c| c.takes()).copied()
}

/// Where the tour is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tour {
    /// On the way to this stop, or there. The first one is 0.
    At(usize),
    /// The run-up begins. Tip pushes off 0.17 s later, and lands a bar of the music after that.
    Leap,
    /// He is home already, because nobody wanted to wait for him.
    Cut,
    Over,
}

enum Command {
    Cue(Cue, Instant),
    Fade(Cue, Duration),
    Attend(bool),
    Warm,
    Ear(Ear),
    Person(bool),
    Tip(bool),
    Choose { sounds: bool, music: bool },
    Tour(Tour),
    Answer(Answer),
    End,
}

/// What the loudspeaker has played, for whoever has to tell it from the person's voice.
#[derive(Clone, Default)]
pub struct Played(Arc<Mutex<Option<Consumer<f32>>>>);

impl Played {
    /// Appends what has been played since the last call, mixed to one channel at 48 kHz. At most a second of it, and
    /// nothing while the loudspeaker is closed.
    pub fn take(&self, out: &mut Vec<f32>) {
        if let Some(played) = &mut *self.lock()
            && let Ok(chunk) = played.read_chunk(played.slots())
        {
            let (first, second) = chunk.as_slices();
            out.extend_from_slice(first);
            out.extend_from_slice(second);
            chunk.commit_all();
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Consumer<f32>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Plays Tip's sounds and the music of the tour. Every call returns at once.
pub struct Player {
    commands: Sender<Command>,
    played: Played,
    /// Sounds are on, and nothing asks for silence, as far as is known.
    is_audible: Arc<AtomicBool>,
}

impl Player {
    pub fn new(
        library: Library,
        output: Box<dyn Output>,
        surroundings: Arc<dyn Surroundings>,
    ) -> Result<Self, std::io::Error> {
        let (commands, inbox) = channel();
        let (played, is_audible) = (Played::default(), Arc::new(AtomicBool::new(true)));
        let answers = Mutex::new(commands.clone());
        let helper = Helper::new(surroundings, move |answer| {
            let answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
            // Nobody waits for it any more if this fails.
            let _ = answers.send(Command::Answer(answer));
        });
        let worker = Worker {
            inbox,
            helper,
            library: Arc::new(library),
            shelf: Shelf::default(),
            output,
            line: None,
            played: played.clone(),
            is_audible: is_audible.clone(),
            rules: Rules::default(),
            music_is_on: true,
            score: Score::default(),
            forest: None,
            tour: None,
            has_leapt: false,
            is_attended: false,
            waiting: None,
            looked: None,
            is_looking: false,
            ear_closed: None,
            last_sound: Instant::now(),
            levels: [None; 2],
            dice: Dice::new(),
        };
        thread::Builder::new()
            .name("sound".into())
            .spawn(move || worker.run())?;
        Ok(Self {
            commands,
            played,
            is_audible,
        })
    }

    /// Something happened that has a sound. Returns how long words should wait for it.
    pub fn cue(&self, cue: Cue) -> Duration {
        self.send(Command::Cue(cue, Instant::now()));
        if self.is_audible.load(Ordering::Relaxed) {
            cue.before_words()
        } else {
            Duration::ZERO
        }
    }

    /// What this sound was about is over before the sound is.
    pub fn fade(&self, cue: Cue, over: Duration) {
        self.send(Command::Fade(cue, over));
    }

    /// Something is going on, so a sound may be wanted at any moment.
    pub fn attend(&self, on: bool) {
        self.send(Command::Attend(on));
    }

    /// Opens the loudspeaker for a while, because a sound may be wanted in a moment.
    pub fn warm(&self) {
        self.send(Command::Warm);
    }

    pub fn ear(&self, ear: Ear) {
        self.send(Command::Ear(ear));
    }

    /// The person began to speak, or has stopped.
    pub fn person(&self, speaks: bool) {
        self.send(Command::Person(speaks));
    }

    /// Tip began to say real words, or has stopped.
    pub fn tip(&self, speaks: bool) {
        self.send(Command::Tip(speaks));
    }

    pub fn choose(&self, sounds: bool, music: bool) {
        self.send(Command::Choose { sounds, music });
    }

    pub fn tour(&self, tour: Tour) {
        self.send(Command::Tour(tour));
    }

    pub fn played(&self) -> Played {
        self.played.clone()
    }

    fn send(&self, command: Command) {
        // It only fails once the thread has crashed, and then there is no sound.
        let _ = self.commands.send(command);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Command::End);
    }
}

/// A sound that waits for the end of somebody's words.
struct Waiting {
    cue: Cue,
    asked: Instant,
}

struct Worker {
    inbox: Receiver<Command>,
    helper: Helper,
    library: Arc<Library>,
    shelf: Shelf,
    output: Box<dyn Output>,
    /// The loudspeaker is open.
    line: Option<Desk>,
    played: Played,
    is_audible: Arc<AtomicBool>,
    rules: Rules,
    music_is_on: bool,
    score: Score,
    forest: Option<u64>,
    /// The tour is open, at this stop.
    tour: Option<usize>,
    /// He is out of the window, and the music goes with him.
    has_leapt: bool,
    is_attended: bool,
    waiting: Option<Waiting>,
    /// When the surroundings were looked at last.
    looked: Option<Instant>,
    is_looking: bool,
    /// When the microphone closed, until the music is back.
    ear_closed: Option<Instant>,
    last_sound: Instant,
    /// What the music and the forest were last told.
    levels: [Option<f32>; 2],
    dice: Dice,
}

impl Worker {
    fn run(mut self) {
        loop {
            let command = match self.next_look() {
                None => self
                    .inbox
                    .recv()
                    .map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => {
                    let pause = at.saturating_duration_since(Instant::now());
                    self.inbox.recv_timeout(pause)
                }
            };
            match command {
                Ok(Command::End) | Err(RecvTimeoutError::Disconnected) => {
                    return self.output.close();
                }
                Ok(command) => self.obey(command),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.look_after(Instant::now());
        }
    }

    /// Somebody may want to hear something at any moment.
    fn is_wanted(&self) -> bool {
        (self.is_attended && self.rules.is_on) || self.is_tour_heard()
    }

    fn is_tour_heard(&self) -> bool {
        self.tour.is_some() && (self.rules.is_on || self.music_is_on)
    }

    /// When there is something to do without being told. `None` at rest.
    fn next_look(&self) -> Option<Instant> {
        self.line.as_ref()?;
        let now = Instant::now();
        if self.waiting.is_some() {
            return Some(now + AGAIN);
        }
        let looked = self.looked.filter(|_| !self.is_looking);
        let back = self.ear_closed.map(|at| at + BACK);
        let word = self.word(now).map(Playing::ends);
        let rest = (!self.is_wanted()).then(|| (self.last_sound + LINGER).max(now + AGAIN));
        [back, word, rest]
            .into_iter()
            .flatten()
            .chain([looked.unwrap_or(now) + LOOK])
            .min()
    }

    /// A word of Tip's own that is being heard.
    fn word(&self, now: Instant) -> Option<&Playing> {
        self.rules
            .playing()
            .filter(|p| p.cue.is_word() && p.ends() > now)
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Cue(cue, asked) => drop(self.play(cue, asked, When::Now)),
            Command::Fade(cue, over) => {
                self.waiting.take_if(|w| w.cue == cue);
                if self.rules.playing().is_some_and(|p| p.cue == cue) {
                    self.fade_out(over);
                }
            }
            Command::Attend(on) => {
                self.is_attended = on;
                self.last_sound = Instant::now();
                if on && self.rules.is_on {
                    self.open();
                    self.fetch(files(&Cue::AT_WORK));
                }
            }
            Command::Warm => {
                self.last_sound = Instant::now();
                if self.rules.is_on {
                    self.open();
                }
            }
            Command::Ear(ear) => {
                let before = std::mem::replace(&mut self.rules.ear, ear);
                if before != ear {
                    self.ear_closed = (ear == Ear::Closed).then(Instant::now);
                }
            }
            Command::Person(speaks) => {
                self.rules.person = speaks;
                if speaks {
                    self.fade_out(HUSH);
                }
            }
            Command::Tip(speaks) => {
                self.rules.tip = speaks;
                if speaks {
                    self.fade_out(HUSH);
                }
            }
            Command::Choose { sounds, music } => {
                (self.rules.is_on, self.music_is_on) = (sounds, music);
                if !sounds {
                    self.fade_out(HUSH);
                }
                self.follow_stop();
            }
            Command::Tour(tour) => self.follow_tour(tour),
            Command::Answer(Answer::Loaded(name, clip)) => {
                self.shelf.asked.remove(&name);
                self.arrived(name, clip);
            }
            Command::Answer(Answer::Looked(facts)) => self.know(facts),
            Command::End => {}
        }
    }

    /// For what cannot wait for the next look.
    fn look_now(&mut self) {
        if self.looked.is_none_or(|at| at.elapsed() > OLD) {
            let facts = self.helper.surroundings.look();
            self.know(facts);
        }
    }

    fn know(&mut self, facts: Facts) {
        self.rules.facts = facts;
        (self.looked, self.is_looking) = (Some(Instant::now()), false);
    }

    /// Everything that has to go on by itself.
    fn look_after(&mut self, now: Instant) {
        if let Some(Waiting { cue, asked }) = self.waiting.take() {
            self.play(cue, asked, When::Now);
        }
        let is_audible = self.rules.is_on && !self.rules.facts.is_quiet();
        self.is_audible.store(is_audible, Ordering::Relaxed);
        self.ear_closed.take_if(|at| now >= *at + BACK);
        let Some(line) = &mut self.line else { return };
        while line.spent.pop().is_ok() {}
        if line.clock.voices.load(Ordering::Acquire) > 0 {
            self.last_sound = now;
        }
        if !self.is_wanted() && now >= self.last_sound + LINGER {
            return self.close();
        }
        self.set_levels(now);
        if !self.is_looking && self.looked.is_none_or(|at| now >= at + LOOK) {
            self.is_looking = true;
            self.helper.send(Errand::Look);
        }
    }

    /// Opens the loudspeaker, which then plays silence.
    fn open(&mut self) -> bool {
        if self.line.is_some() {
            return true;
        }
        // Otherwise it opens in silence, and the first notes of the tour are lost while the music comes back.
        self.look_now();
        let (mixer, desk, played) = Mixer::new();
        if let Err(e) = self.output.open(mixer) {
            tracing::warn!("no sounds: {e}");
            return false;
        }
        *self.played.lock() = Some(played);
        self.line = Some(desk);
        self.last_sound = Instant::now();
        self.set_levels(self.last_sound);
        true
    }

    /// Nobody has wanted anything for a while.
    fn close(&mut self) {
        self.output.close();
        *self.played.lock() = None;
        (self.line, self.levels) = (None, [None; 2]);
        (self.score, self.forest) = (Score::default(), None);
        self.shelf.clips.clear();
    }

    fn fetch<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        for name in names {
            if self.shelf.get(name).is_none()
                && self.library.entry(name).is_some()
                && self.shelf.asked.insert(name.into())
            {
                let library = self.library.clone();
                self.helper.send(Errand::Load(library, name.into()));
            }
        }
    }

    fn arrived(&mut self, name: String, clip: Result<Clip, SoundError>) {
        if self.line.is_none() {
            return;
        }
        match clip {
            Ok(clip) => drop(self.shelf.put(name, clip)),
            Err(e) => {
                tracing::warn!("a sound is missing: {e}");
                Arc::make_mut(&mut self.library).forget(&name);
            }
        }
        self.follow_music();
        self.follow_forest();
    }

    /// The next sample that the loudspeaker asks for.
    fn now(&self) -> u64 {
        self.line
            .as_ref()
            .map_or(0, |l| l.clock.now.load(Ordering::Acquire))
    }

    fn order(&mut self, orders: impl IntoIterator<Item = Order>) {
        let Some(line) = &mut self.line else { return };
        for order in orders {
            if line.orders.push(order).is_err() {
                return tracing::warn!("the loudspeaker does not ask for sound");
            }
        }
    }

    // Sounds.

    fn heard(&self, name: &str) -> Duration {
        self.library
            .entry(name)
            .map_or(Duration::ZERO, |e| time(e.heard))
    }

    fn clip(&mut self, name: &str) -> Option<Arc<Clip>> {
        self.shelf.get(name).or_else(|| {
            self.library
                .load(name)
                .map(|clip| self.shelf.put(name.into(), clip))
                .inspect_err(|e| tracing::warn!("a sound cannot be played: {e}"))
                .ok()
        })
    }

    fn start(&mut self, bus: Bus, clip: Arc<Clip>, when: When, gain: f32) -> u64 {
        let (id, is_bed) = (self.shelf.next_id(), bus == Bus::Forest);
        self.order([Order::Play(Voice {
            id,
            bus,
            clip,
            when,
            from: 0,
            gain,
            loops: is_bed,
            rise: if is_bed { samples(BACK * 2) } else { 0 },
        })]);
        id
    }

    /// Returns whether it is heard.
    fn play(&mut self, cue: Cue, asked: Instant, when: When) -> bool {
        // Before anything is looked at or opened for nothing.
        if !self.rules.is_on || self.library.entry(cue.takes()[0]).is_none() {
            return false;
        }
        self.look_now();
        let name = self.dice.pick(cue);
        let heard = self.heard(name);
        let judge = |rules: &Rules| rules.judge(cue, heard, asked, Instant::now());
        match judge(&self.rules) {
            Verdict::Now | Verdict::AfterHeadsUp(_) => {}
            Verdict::No => return false,
            Verdict::NotYet => {
                self.waiting = Some(Waiting { cue, asked });
                return false;
            }
        }
        if !self.open() {
            return false;
        }
        let Some(clip) = self.clip(name) else {
            return false;
        };
        // Opening and loading took a while, maybe too long.
        let when = match judge(&self.rules) {
            Verdict::Now => {
                if self.rules.playing().is_some() {
                    self.order([Order::Hush(samples(CUT))]);
                }
                when
            }
            // That one ends by itself, exactly there.
            Verdict::AfterHeadsUp(id) => When::After(id, samples(HEADS_UP).into()),
            Verdict::No | Verdict::NotYet => return false,
        };
        let softer = if cue.takes().len() > 1 {
            SOFTER_BY * self.dice.roll()
        } else {
            0.0
        };
        let id = self.start(Bus::Cue, clip, when, 10_f32.powf(-softer / 20.0));
        self.rules.begins(Playing {
            cue,
            id,
            began: Instant::now(),
            heard,
        });
        true
    }

    fn fade_out(&mut self, over: Duration) {
        if self.rules.playing().is_some() {
            self.order([Order::Hush(samples(over))]);
            self.rules.ended(Instant::now() + over);
        }
    }

    // The tour.

    fn follow_tour(&mut self, tour: Tour) {
        match tour {
            Tour::At(stop) => {
                (self.tour, self.has_leapt) = (Some(stop.min(score::STOPS - 1)), false);
                self.follow_stop();
            }
            Tour::Leap => {
                self.has_leapt = true;
                self.leap();
            }
            Tour::Cut => {
                self.fade_out(HUSH);
                let (now, mut orders) = (self.now(), Vec::new());
                self.score.stop(now, samples(BACK / 2), &mut orders);
                self.order(orders);
            }
            Tour::Over => {
                self.tour = None;
                let (now, mut orders) = (self.now(), Vec::new());
                self.score.hush(now, samples(BACK), &mut orders);
                self.order(orders);
                self.follow_forest();
            }
        }
    }

    /// The person is at a stop, or one of the switches has changed.
    fn follow_stop(&mut self) {
        if self.is_tour_heard() {
            self.open();
            self.fetch(files(&Cue::IN_THE_TOUR));
        }
        self.follow_music();
        self.follow_forest();
    }

    /// He pushes off, and has hold of the notch a bar later. All of it hangs on one sample.
    fn leap(&mut self) {
        // It is there already, unless he leaves in a great hurry. Unpacking these few seconds takes no time.
        if self.music_is_on && self.library.entry(score::LEAP_PIECE).is_some() {
            self.clip(score::LEAP_PIECE);
        }
        let (now, mut orders) = (self.now(), Vec::new());
        let off = now + PUSH + UPBEAT;
        let lands = off + FLIGHT;
        if self.music_is_on {
            self.score
                .leap(lands, now, &self.library, &mut self.shelf, &mut orders);
        }
        self.order(orders);
        if !self.play(Cue::Leap, Instant::now(), When::At(off)) {
            return;
        }
        let Some(leap) = self.rules.playing().copied() else {
            return;
        };
        let landing = Cue::Landing.takes()[0];
        if let Some(clip) = self.clip(landing) {
            let id = self.start(Bus::Cue, clip, When::At(lands), 1.0);
            self.rules.begins(Playing {
                cue: Cue::Landing,
                id,
                began: leap.began + time((UPBEAT + FLIGHT) as usize),
                heard: self.heard(landing),
            });
        }
    }

    fn follow_music(&mut self) {
        if self.line.is_none() {
            return;
        }
        let (now, mut orders) = (self.now(), Vec::new());
        if !self.music_is_on {
            self.score.stop(now, samples(BACK / 2), &mut orders);
        } else if let Some(stop) = self.tour.filter(|_| !self.has_leapt) {
            let names = score::needed(self.score.goal(), stop);
            self.fetch(names.iter().map(String::as_str));
            let has_gone = self
                .score
                .go(stop, now, &self.library, &mut self.shelf, &mut orders);
            if has_gone {
                // What sounds keeps itself.
                let names = score::needed(None, stop);
                self.shelf
                    .clips
                    .retain(|name, _| !score::is_music(name) || names.contains(name));
            }
        }
        self.order(orders);
    }

    fn follow_forest(&mut self) {
        let is_wanted = self.tour.is_some() && self.rules.is_on && self.line.is_some();
        match self.forest {
            None if is_wanted => match self.shelf.get(BED) {
                Some(clip) => self.forest = Some(self.start(Bus::Forest, clip, When::Now, 1.0)),
                None => self.fetch([BED]),
            },
            Some(id) if !is_wanted => {
                self.forest = None;
                self.order([Order::Fade {
                    id,
                    at: 0,
                    length: samples(BACK),
                }]);
            }
            _ => {}
        }
    }

    /// The music and the forest make room for everybody who speaks, and go where nobody wants to hear them.
    fn set_levels(&mut self, now: Instant) {
        // Until somebody has looked, there may be a call.
        let is_unknown = self.looked.is_none_or(|at| now >= at + OLD);
        let is_silent = is_unknown
            || self.rules.facts.is_quiet()
            || self.rules.ear != Ear::Closed
            || self.ear_closed.is_some();
        let room = if is_silent {
            0.0
        } else if self.rules.tip || self.word(now).is_some() {
            UNDER_WORDS
        } else {
            1.0
        };
        let has_music = !self.score.is_silent();
        let beside = if has_music { UNDER_MUSIC } else { 1.0 };
        let wanted = [(Bus::Music, room), (Bus::Forest, room * beside)];
        for (i, (bus, to)) in wanted.into_iter().enumerate() {
            let before = self.levels[i].replace(to);
            if before != Some(to) {
                let length = match before {
                    None => Duration::ZERO,
                    Some(before) if to > before => BACK,
                    Some(_) => AWAY,
                };
                self.order([Order::Level {
                    bus,
                    to,
                    length: samples(length),
                }]);
            }
        }
    }
}

#[cfg(test)]
mod tests;
