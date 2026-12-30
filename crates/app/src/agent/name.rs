//! Whether Tip may listen for its name.
//!
//! The switch is hidden until the detector is good enough: people and voices that it was not trained with have to be heard
//! nine times out of ten. Until then `TIPPAMITT_WAKE=1` turns it on for a test.

use super::{Core, Desk, lock};
use crate::{settings::Settings, types::PermissionState, uninstall::BUNDLE_ID};
use contract::ui::{NameOff, UiEvent};
use std::{sync::Arc, time::Duration};
use tokio::{task::spawn_blocking, time::sleep};
use voice::AppleNameCheck;

/// Turn this on together with the row in Settings, once the detector has passed (voice-and-languages.md, section 3). Then
/// Tip can no longer say that his microphone only opens when he is called (`About::Listening` in `harness/src/myself.rs`).
const HAS_PASSED: bool = false;
/// How often the Mac is asked whether anything speaks against it. One look takes about 4 ms.
const LOOK: Duration = Duration::from_secs(3);
/// When the recogniser that checks the name could not be fetched.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// What is known about waiting for the name.
#[derive(Debug, Default)]
pub struct Waiting {
    wanted: bool,
    /// A task looks at the Mac every few seconds.
    is_watched: bool,
    /// What the voice session was told last.
    told: bool,
    /// Whether the Mac allows it. `None` before the first look.
    answer: Option<Result<(), NameOff>>,
    /// The voice session waits right now, and its microphone is open for nothing else.
    pub on: bool,
    /// The open microphone is the one that was opened for the name.
    pub has_microphone: bool,
}

impl Waiting {
    /// Why not, for the pages.
    pub fn off(&self) -> Option<NameOff> {
        self.answer?.err().filter(|_| self.wanted && !self.on)
    }

    /// Whether this opening or closing is about the microphone that waits, and not about one that somebody speaks into.
    pub fn takes_microphone(&mut self, open: bool) -> bool {
        let is_ours = if open { self.on } else { self.has_microphone };
        self.has_microphone = is_ours && open;
        is_ours
    }

    /// `is_busy`: the tour is open, or they are typing.
    fn should_wait(&self, is_busy: bool) -> bool {
        self.wanted && !is_busy && self.answer == Some(Ok(()))
    }
}

/// The state of the Mac, as far as it matters here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Now {
    has_access: bool,
    is_locked: bool,
    saves_power: bool,
    /// Another app uses a microphone, for a call or a recording.
    is_in_use: bool,
    /// There is one that is not a Bluetooth one.
    has_quiet_microphone: bool,
}

fn may_wait(mac: &Now) -> Result<(), NameOff> {
    match mac {
        Now {
            has_access: false, ..
        } => Err(NameOff::NoAccess),
        Now {
            is_locked: true, ..
        } => Err(NameOff::Locked),
        Now {
            is_in_use: true, ..
        } => Err(NameOff::InUse),
        Now {
            saves_power: true, ..
        } => Err(NameOff::Power),
        Now {
            has_quiet_microphone: false,
            ..
        } => Err(NameOff::Bluetooth),
        _ => Ok(()),
    }
}

/// Apps that are not we. A process without a bundle id is no app, and the list leaves it out.
fn others(users: &[String]) -> bool {
    users.iter().any(|id| id != BUNDLE_ID)
}

fn is_wanted(settings: &Settings, test: Option<&str>) -> bool {
    !settings.microphone_off && (test == Some("1") || (HAS_PASSED && settings.wake_word))
}

impl Core {
    /// Called at the start and whenever the settings change.
    pub(super) fn follow_name(self: &Arc<Self>) {
        let test = std::env::var("TIPPAMITT_WAKE").ok();
        let wanted = is_wanted(&lock(&self.settings), test.as_deref());
        let mut desk = lock(&self.desk);
        if desk.talk.name.wanted != wanted {
            desk.talk.name.wanted = wanted;
            self.wait_or_not(&mut desk);
        }
        if wanted && !desk.talk.name.is_watched {
            desk.talk.name.is_watched = true;
            self.runtime.spawn(self.clone().watch_mac());
        }
        #[cfg(feature = "parakeet")]
        self.fetch_better_voice();
    }

    /// Tells the voice session if anything has changed.
    pub(super) fn wait_or_not(self: &Arc<Self>, desk: &mut Desk) {
        let wait = desk
            .talk
            .name
            .should_wait(desk.practice || desk.writing.is_written_in());
        if desk.talk.name.told != wait {
            desk.talk.name.told = wait;
            self.with_voice(|voice| voice.wait_for_name(wait));
        }
    }

    /// Runs only while the name is wanted.
    async fn watch_mac(self: Arc<Self>) {
        while let Ok(Err(e)) = spawn_blocking(AppleNameCheck::prepare).await {
            tracing::warn!("the name cannot be checked: {e}");
            sleep(RETRY).await;
        }
        loop {
            let mac = self.mac.clone();
            let look = spawn_blocking(move || Now {
                has_access: mac.permissions().microphone == PermissionState::Granted,
                is_locked: voice::is_locked(),
                saves_power: voice::saves_power(),
                is_in_use: others(&voice::microphone_users()),
                has_quiet_microphone: voice::has_quiet_microphone(),
            });
            let Ok(now) = look.await else { return };
            {
                let mut desk = lock(&self.desk);
                if !desk.talk.name.wanted {
                    (desk.talk.name.is_watched, desk.talk.name.answer) = (false, None);
                    return;
                }
                let answer = Some(may_wait(&now));
                if desk.talk.name.answer != answer {
                    desk.talk.name.answer = answer;
                    self.wait_or_not(&mut desk);
                    let (on, off) = (desk.talk.name.on, desk.talk.name.off());
                    self.publish(&mut desk, UiEvent::NameWatch { on, off });
                }
            }
            sleep(LOOK).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINE: Now = Now {
        has_access: true,
        is_locked: false,
        saves_power: false,
        is_in_use: false,
        has_quiet_microphone: true,
    };

    #[test]
    fn each_reason_is_told_and_the_gravest_first() {
        let but = |change: fn(&mut Now)| {
            let mut now = FINE;
            change(&mut now);
            may_wait(&now)
        };
        assert_eq!(may_wait(&FINE), Ok(()));
        assert_eq!(but(|n| n.has_access = false), Err(NameOff::NoAccess));
        assert_eq!(but(|n| n.is_locked = true), Err(NameOff::Locked));
        assert_eq!(but(|n| n.is_in_use = true), Err(NameOff::InUse));
        assert_eq!(but(|n| n.saves_power = true), Err(NameOff::Power));
        assert_eq!(
            but(|n| n.has_quiet_microphone = false),
            Err(NameOff::Bluetooth)
        );
        assert_eq!(may_wait(&Now::default()), Err(NameOff::NoAccess));
    }

    #[test]
    fn a_call_counts_and_our_own_microphone_does_not() {
        let users = |ids: &[&str]| ids.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        assert!(!others(&[]));
        assert!(!others(&users(&[BUNDLE_ID])));
        assert!(others(&users(&[BUNDLE_ID, "us.zoom.xos"])));
    }

    #[test]
    fn nobody_can_turn_it_on_before_it_is_good_enough() {
        let settings = Settings {
            wake_word: true,
            ..Settings::default()
        };
        assert_eq!(is_wanted(&settings, None), HAS_PASSED);
        assert!(!is_wanted(&Settings::default(), None));
        assert!(!is_wanted(&settings, Some("0")) || HAS_PASSED);
        assert!(is_wanted(&Settings::default(), Some("1")));
        let off = Settings {
            microphone_off: true,
            ..settings
        };
        assert!(!is_wanted(&off, Some("1")), "no microphone, no name");
    }

    #[test]
    fn it_waits_only_when_wanted_allowed_and_outside_the_tour() {
        let mut waiting = Waiting {
            wanted: true,
            ..Waiting::default()
        };
        assert!(!waiting.should_wait(false), "nobody has looked yet");
        waiting.answer = Some(Ok(()));
        assert!(waiting.should_wait(false) && !waiting.should_wait(true));
        assert_eq!(waiting.off(), None);
        waiting.answer = Some(Err(NameOff::InUse));
        assert!(!waiting.should_wait(false));
        assert_eq!(waiting.off(), Some(NameOff::InUse));
        waiting.wanted = false;
        assert_eq!(waiting.off(), None, "off because nobody wants it");
    }
}
