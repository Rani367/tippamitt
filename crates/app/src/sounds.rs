//! Tip's sounds and the music of the tour: what the pages tell of, and what this Mac says about whether anybody wants to
//! hear it. The playing itself, and when a sound may be heard at all, are in the crate `sound`.

use crate::{agent, uninstall::BUNDLE_ID};
use chrono::Timelike;
use objc2_app_kit::NSWorkspace;
use serde::Deserialize;
use serde_json::Value;
pub use sound::{Cue, Ear, Tour};
use sound::{Facts, Library, Loudspeaker, Played, Player, Surroundings};
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};
use voice::OwnSounds;

/// Where sounds go. Tests listen in with a fake. Every call returns at once.
pub trait Sounds: Send + Sync {
    /// Returns how long words should wait for it.
    fn cue(&self, cue: Cue) -> Duration;
    fn fade(&self, cue: Cue, over: Duration);
    /// Something is going on, so a sound may be wanted at any moment.
    fn attend(&self, on: bool);
    /// The person may be about to touch something that has a sound.
    fn warm(&self);
    fn ear(&self, ear: Ear);
    /// Tip began to say real words, or has stopped.
    fn tip(&self, speaks: bool);
    fn choose(&self, sounds: bool, music: bool);
    fn tour(&self, tour: Tour);
    /// For the microphone, which has to tell them from a person.
    fn own(&self) -> Option<Box<dyn OwnSounds>>;
}

/// The stops of the tour, bottom to top, as `TOUR` in `ui/src/onboarding/moments.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    Start,
    Settling,
    Permissions,
    Hello,
    Try,
    Home,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Up,
    Down,
}

/// What Tip does in the practice window, which sounds like the real thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rehearsal {
    Step,
    Tick,
    HeadsUp,
    Sent,
    Stopped,
    Pleased,
}

/// `Moment` in `ui/src/onboarding/moments.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Moment {
    Stop { stop: Stop },
    Climb { way: Way, to: Stop },
    Landed,
    Leap,
    Cut,
    Button,
    Acorn,
    Settled,
    Over,
    Hello,
    Curious,
    Reach,
    Leaf,
    Practice { what: Rehearsal },
    Ready,
    Switch { on: bool },
    Asleep,
}

/// What is heard of a moment.
pub fn follow(sounds: &dyn Sounds, moment: Moment) {
    let cue = match moment {
        Moment::Stop { stop } => return sounds.tour(Tour::At(stop as usize)),
        Moment::Climb { way, to } => {
            sounds.tour(Tour::At(to as usize));
            match way {
                Way::Up => Cue::PageUp,
                Way::Down => Cue::PageDown,
            }
        }
        Moment::Leap => return sounds.tour(Tour::Leap),
        Moment::Cut => return sounds.tour(Tour::Cut),
        Moment::Over => return sounds.tour(Tour::Over),
        Moment::Ready => return sounds.warm(),
        // Seen, and said aloud by VoiceOver. The music goes on.
        Moment::Settled => return,
        Moment::Landed => Cue::Paw,
        Moment::Button => Cue::Button,
        Moment::Acorn => Cue::Memory,
        Moment::Hello => Cue::Hello,
        Moment::Curious => Cue::Curious,
        Moment::Reach => Cue::Bark,
        Moment::Leaf => Cue::Leaf,
        Moment::Asleep => Cue::Asleep,
        Moment::Switch { on: true } => Cue::SwitchOn,
        Moment::Switch { on: false } => Cue::SwitchOff,
        Moment::Practice { what } => match what {
            Rehearsal::Step => Cue::Step,
            Rehearsal::Tick => Cue::Tick,
            Rehearsal::HeadsUp => Cue::HeadsUp,
            Rehearsal::Sent => Cue::Sent,
            Rehearsal::Stopped => Cue::Stopped,
            Rehearsal::Pleased => Cue::Pleased,
        },
    };
    sounds.cue(cue);
}

/// The Mac's loudspeaker, and the files that come with the app. Without them there is silence.
pub struct Speaker(Option<Arc<Player>>);

impl Speaker {
    /// Opens nothing yet.
    pub fn system() -> Self {
        let library = agent::resource("sound").map(|folder| Library::open(&folder));
        let library = match library {
            Some(Ok(library)) => library,
            Some(Err(e)) => {
                tracing::warn!("no sounds: {e}");
                return Self(None);
            }
            None => return Self(None),
        };
        let loudspeaker = Box::new(Loudspeaker::default());
        let player = Player::new(library, loudspeaker, Arc::new(Mac::default()))
            .inspect_err(|e| tracing::warn!("no sounds: {e}"));
        Self(player.ok().map(Arc::new))
    }

    /// Somebody else's loudspeaker.
    pub fn with(player: Player) -> Self {
        Self(Some(Arc::new(player)))
    }
}

impl Sounds for Speaker {
    fn cue(&self, cue: Cue) -> Duration {
        self.0.as_ref().map_or(Duration::ZERO, |p| p.cue(cue))
    }
    fn fade(&self, cue: Cue, over: Duration) {
        self.0.iter().for_each(|p| p.fade(cue, over));
    }
    fn attend(&self, on: bool) {
        self.0.iter().for_each(|p| p.attend(on));
    }
    fn warm(&self) {
        self.0.iter().for_each(|p| p.warm());
    }
    fn ear(&self, ear: Ear) {
        self.0.iter().for_each(|p| p.ear(ear));
    }
    fn tip(&self, speaks: bool) {
        self.0.iter().for_each(|p| p.tip(speaks));
    }
    fn choose(&self, sounds: bool, music: bool) {
        self.0.iter().for_each(|p| p.choose(sounds, music));
    }
    fn tour(&self, tour: Tour) {
        self.0.iter().for_each(|p| p.tour(tour));
    }
    fn own(&self) -> Option<Box<dyn OwnSounds>> {
        let player = self.0.clone()?;
        let played = player.played();
        Some(Box::new(Own { player, played }))
    }
}

/// Between the loudspeaker and the microphone.
struct Own {
    player: Arc<Player>,
    played: Played,
}

impl OwnSounds for Own {
    fn played(&mut self, out: &mut Vec<f32>) {
        self.played.take(out);
    }
    fn person(&mut self, speaks: bool) {
        self.player.person(speaks);
    }
}

/// A look at the screen this long ago says nothing about now.
const LATELY: Duration = Duration::from_secs(5);

/// What this Mac says. Shows no prompt and needs no permission.
#[derive(Default)]
struct Mac {
    /// Whether somebody watched the screen at the last look.
    watched: Mutex<Option<(Instant, bool)>>,
}

impl Surroundings for Mac {
    fn look(&self) -> Facts {
        Facts {
            in_call: voice::microphone_users().iter().any(|id| id != BUNDLE_ID),
            in_focus: has_focus(),
            is_shared: self.is_shared(screen_is_watched()),
            voice_over: NSWorkspace::sharedWorkspace().isVoiceOverEnabled(),
        }
    }
}

impl Mac {
    /// Tip looks at the screen himself, for a moment at a time. Somebody else is still there at the next look.
    fn is_shared(&self, is_watched: bool) -> bool {
        let mut last = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        let before = last.replace((Instant::now(), is_watched));
        let was_watched = before
            .filter(|(at, _)| at.elapsed() < LATELY)
            .is_none_or(|(_, was)| was);
        is_watched && was_watched
    }
}

/// Whether anything records the screen or sends it somewhere. macOS has no public way to ask, so this one may be missing
/// one day, and then nobody is thought to watch.
fn screen_is_watched() -> bool {
    type Ask = unsafe extern "C" fn() -> bool;
    static ASK: OnceLock<Option<Ask>> = OnceLock::new();
    let ask = ASK.get_or_init(|| {
        // SAFETY: a name that ends with a zero, looked up among the libraries that are loaded already.
        let found =
            unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"CGSIsScreenWatcherPresent".as_ptr()) };
        // SAFETY: the function takes nothing and returns a C `bool`. A null pointer becomes `None`.
        unsafe { std::mem::transmute::<*mut libc::c_void, Option<Ask>>(found) }
    });
    // SAFETY: as above. It only reads a flag of the window server.
    ask.is_some_and(|ask| unsafe { ask() })
}

/// Whether a Focus is on. macOS tells only those that it lets read this folder, which whole-Mac access includes, and
/// refuses everybody else without a question.
fn has_focus() -> bool {
    let Some(home) = std::env::home_dir() else {
        return false;
    };
    let read = |name: &str| read_json(&home.join("Library/DoNotDisturb/DB").join(name));
    let Some(now) = read("Assertions.json") else {
        return false;
    };
    let time = chrono::Local::now();
    is_on(&now)
        || read("ModeConfigurations.json")
            .is_some_and(|modes| is_planned(&modes, time.hour() * 60 + time.minute()))
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Turned on by hand, on this Mac or on another device.
fn is_on(assertions: &Value) -> bool {
    assertions["data"][0]["storeAssertionRecords"]
        .as_array()
        .is_some_and(|records| !records.is_empty())
}

/// Turned on by the clock. `now` is in minutes since midnight. On days on which the plan does not count it is quiet too,
/// which is the better mistake.
fn is_planned(modes: &Value, now: u32) -> bool {
    /// How the file says that a plan is in use.
    const IN_USE: u64 = 2;
    let Some(modes) = modes["data"][0]["modeConfigurations"].as_object() else {
        return false;
    };
    let plans = modes
        .values()
        .filter_map(|mode| mode["triggers"]["triggers"].as_array())
        .flatten()
        .filter(|plan| plan["enabledSetting"].as_u64() == Some(IN_USE));
    plans.into_iter().any(|plan| {
        let at = |edge: &str| {
            let part = |unit: &str| plan[format!("timePeriod{edge}Time{unit}")].as_u64();
            Some((part("Hour")? * 60 + part("Minute")?) as u32)
        };
        match (at("Start"), at("End")) {
            (Some(start), Some(end)) if start <= end => (start..end).contains(&now),
            // Over midnight.
            (Some(start), Some(end)) => now >= start || now < end,
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeSet;

    /// Writes down what it is told.
    #[derive(Default)]
    struct Ear(Mutex<Vec<String>>);

    impl Ear {
        fn note(&self, what: String) {
            self.0.lock().unwrap().push(what);
        }
    }

    impl Sounds for Ear {
        fn cue(&self, cue: Cue) -> Duration {
            self.note(format!("{cue:?}"));
            Duration::ZERO
        }
        fn fade(&self, _: Cue, _: Duration) {}
        fn attend(&self, _: bool) {}
        fn warm(&self) {
            self.note("warm".into());
        }
        fn ear(&self, _: super::Ear) {}
        fn tip(&self, _: bool) {}
        fn choose(&self, _: bool, _: bool) {}
        fn tour(&self, tour: Tour) {
            self.note(format!("{tour:?}"));
        }
        fn own(&self) -> Option<Box<dyn OwnSounds>> {
            None
        }
    }

    fn heard(moment: Value) -> Vec<String> {
        let ear = Ear::default();
        follow(&ear, serde_json::from_value(moment).unwrap());
        ear.0.into_inner().unwrap()
    }

    #[test]
    fn every_moment_of_the_pages_is_known_here_and_no_other() {
        let pages = include_str!("../../../ui/src/onboarding/moments.ts");
        let kinds = |text: &str, before: &str| -> BTreeSet<String> {
            let parts = text.split(before).skip(1);
            parts
                .map(|p| p.split('"').next().unwrap().to_owned())
                .collect()
        };
        let start = pages.find("export type Moment =").unwrap();
        let theirs = &pages[start..start + pages[start..].find(";\n").unwrap()];
        let theirs = kinds(theirs, "{ type: \"");
        // What the reader of the messages says when it is given nonsense names every one that it knows.
        let refusal = serde_json::from_value::<Moment>(json!({ "type": "?" })).unwrap_err();
        let ours: BTreeSet<String> = refusal
            .to_string()
            .split('`')
            .skip(3)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        assert_eq!(theirs, ours);

        let line = pages
            .lines()
            .find_map(|l| l.strip_prefix("export const TOUR = ["))
            .unwrap();
        let stops: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        assert_eq!(stops.len(), sound::STOPS);
        for (i, stop) in stops.iter().enumerate() {
            let stop: Stop = serde_json::from_value(json!(stop)).unwrap();
            assert_eq!(stop as usize, i);
        }
    }

    #[test]
    fn moments_become_sounds_and_music() {
        for (moment, wanted) in [
            (json!({ "type": "stop", "stop": "try" }), vec!["At(4)"]),
            (
                json!({ "type": "climb", "way": "down", "from": "home", "to": "start" }),
                vec!["At(0)", "PageDown"],
            ),
            (json!({ "type": "landed", "stop": "home" }), vec!["Paw"]),
            (json!({ "type": "acorn", "count": 3 }), vec!["Memory"]),
            (json!({ "type": "leap" }), vec!["Leap"]),
            (json!({ "type": "cut" }), vec!["Cut"]),
            (json!({ "type": "settled" }), vec![]),
            (json!({ "type": "over" }), vec!["Over"]),
            (json!({ "type": "switch", "on": false }), vec!["SwitchOff"]),
            (json!({ "type": "ready" }), vec!["warm"]),
            (
                json!({ "type": "practice", "what": "heads_up" }),
                vec!["HeadsUp"],
            ),
        ] {
            assert_eq!(heard(moment.clone()), wanted, "{moment}");
        }
    }

    #[test]
    fn a_focus_is_noticed_whoever_turned_it_on() {
        assert!(!is_on(&json!({ "data": [{}] })) && !is_on(&json!(null)));
        assert!(!is_on(
            &json!({ "data": [{ "storeAssertionRecords": [] }] })
        ));
        assert!(is_on(
            &json!({ "data": [{ "storeAssertionRecords": [{ "assertionDetails": {} }] }] })
        ));

        let plan = |setting: u32, from: (u32, u32), to: (u32, u32)| {
            json!({ "data": [{ "modeConfigurations": {
                "com.apple.sleep": { "triggers": {} },
                "com.apple.focus.work": { "triggers": { "triggers": [{
                    "enabledSetting": setting,
                    "timePeriodStartTimeHour": from.0, "timePeriodStartTimeMinute": from.1,
                    "timePeriodEndTimeHour": to.0, "timePeriodEndTimeMinute": to.1,
                }] } },
            } }] })
        };
        let day = plan(2, (9, 30), (17, 0));
        for (now, wanted) in [(9 * 60 + 29, false), (9 * 60 + 30, true), (17 * 60, false)] {
            assert_eq!(is_planned(&day, now), wanted, "{now}");
        }
        let night = plan(2, (22, 0), (7, 0));
        for (now, wanted) in [
            (23 * 60, true),
            (60, true),
            (7 * 60, false),
            (12 * 60, false),
        ] {
            assert_eq!(is_planned(&night, now), wanted, "{now}");
        }
        assert!(!is_planned(&plan(1, (0, 0), (23, 59)), 600), "switched off");
        assert!(!is_planned(&json!({}), 600));
    }

    #[test]
    fn tips_own_look_at_the_screen_is_not_somebody_watching() {
        let mac = Mac::default();
        assert!(
            mac.is_shared(true),
            "nobody has looked before, so better quiet"
        );
        assert!(!mac.is_shared(false));
        assert!(!mac.is_shared(true), "one look may be his own");
        assert!(mac.is_shared(true));
        assert!(!mac.is_shared(false));
    }

    #[test]
    fn looking_around_needs_no_permission() {
        // Whatever it says, it comes back at once and shows nothing.
        let began = Instant::now();
        Mac::default().look();
        assert!(began.elapsed() < Duration::from_secs(1));
    }
}
