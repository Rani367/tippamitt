//! Which sounds there are, which of two is the stronger one, and how each may be used. `assets/sound/effects.md` is the
//! source of all of it.

use std::time::Duration;

/// Something that can be heard. Some have several takes, and never the same one twice in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    /// The microphone is about to open for somebody who is in no hurry.
    Listening,
    /// The request was understood, or something is done that nobody could check.
    Heard,
    /// He has been thinking for three seconds.
    Thinking,
    /// A click or a key press.
    Step,
    /// The two seconds before something final.
    HeadsUp,
    /// Done, and checked.
    Sent,
    /// A question, or a part that only the person can do.
    NeedsYou,
    Stopped,
    Stuck,
    /// The first time after a start, or after an hour of sleep.
    Waking,
    /// The person sends him home.
    Sleeping,
    /// Something was kept.
    Memory,
    Tick,
    Button,
    SwitchOn,
    SwitchOff,
    PageUp,
    PageDown,
    /// A mitten reaches for the trunk.
    Bark,
    /// A foot touches wood.
    Paw,
    Leap,
    Landing,
    Leaf,
    // Tip's own voice.
    Hello,
    Curious,
    Pleased,
    Sorry,
    Asleep,
}

/// The stronger one wins, and the other is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rank {
    /// Pats that come in rows.
    Pat,
    Little,
    /// The answer to the person's own finger.
    Touch,
    Heard,
    Listening,
    HeadsUp,
    Sent,
    Stuck,
    NeedsYou,
    Stopped,
}

impl Cue {
    pub const ALL: [Cue; 28] = [
        Cue::Listening,
        Cue::Heard,
        Cue::Thinking,
        Cue::Step,
        Cue::HeadsUp,
        Cue::Sent,
        Cue::NeedsYou,
        Cue::Stopped,
        Cue::Stuck,
        Cue::Waking,
        Cue::Sleeping,
        Cue::Memory,
        Cue::Tick,
        Cue::Button,
        Cue::SwitchOn,
        Cue::SwitchOff,
        Cue::PageUp,
        Cue::PageDown,
        Cue::Bark,
        Cue::Paw,
        Cue::Leap,
        Cue::Landing,
        Cue::Leaf,
        Cue::Hello,
        Cue::Curious,
        Cue::Pleased,
        Cue::Sorry,
        Cue::Asleep,
    ];
    /// What a request may need, the likeliest first.
    pub(crate) const AT_WORK: [Cue; 11] = [
        Cue::Listening,
        Cue::Heard,
        Cue::Step,
        Cue::Sent,
        Cue::NeedsYou,
        Cue::Stopped,
        Cue::HeadsUp,
        Cue::Thinking,
        Cue::Stuck,
        Cue::Waking,
        Cue::Memory,
    ];
    pub(crate) const IN_THE_TOUR: [Cue; 11] = [
        Cue::Button,
        Cue::PageUp,
        Cue::PageDown,
        Cue::Bark,
        Cue::Paw,
        Cue::Hello,
        Cue::Leaf,
        Cue::Memory,
        Cue::Curious,
        Cue::Leap,
        Cue::Landing,
    ];

    /// Its takes, by the names of their files.
    pub fn takes(self) -> &'static [&'static str] {
        match self {
            Cue::Listening => &["listening"],
            Cue::Heard => &["heard"],
            Cue::Thinking => &["thinking"],
            Cue::Step => &["step-1", "step-2", "step-3", "step-4", "step-5", "step-6"],
            Cue::HeadsUp => &["heads-up"],
            Cue::Sent => &["sent"],
            Cue::NeedsYou => &["needs-you"],
            Cue::Stopped => &["stopped"],
            Cue::Stuck => &["stuck"],
            Cue::Waking => &["waking"],
            Cue::Sleeping => &["sleeping"],
            Cue::Memory => &["memory"],
            Cue::Tick => &["tick"],
            Cue::Button => &["button"],
            Cue::SwitchOn => &["switch-on"],
            Cue::SwitchOff => &["switch-off"],
            Cue::PageUp => &["page-up"],
            Cue::PageDown => &["page-down"],
            Cue::Bark => &["bark-1", "bark-2", "bark-3", "bark-4", "bark-5", "bark-6"],
            Cue::Paw => &["paw-1", "paw-2", "paw-3", "paw-4"],
            Cue::Leap => &["leap"],
            Cue::Landing => &["landing"],
            Cue::Leaf => &["leaf-1", "leaf-2", "leaf-3"],
            Cue::Hello => &["tip-hello"],
            Cue::Curious => &["tip-curious"],
            Cue::Pleased => &["tip-pleased"],
            Cue::Sorry => &["tip-sorry"],
            Cue::Asleep => &["tip-asleep"],
        }
    }

    pub(crate) fn rank(self) -> Rank {
        match self {
            Cue::Stopped => Rank::Stopped,
            Cue::NeedsYou => Rank::NeedsYou,
            Cue::Stuck | Cue::Sorry => Rank::Stuck,
            Cue::Sent => Rank::Sent,
            Cue::HeadsUp => Rank::HeadsUp,
            Cue::Listening => Rank::Listening,
            Cue::Heard => Rank::Heard,
            Cue::Tick
            | Cue::Button
            | Cue::SwitchOn
            | Cue::SwitchOff
            | Cue::PageUp
            | Cue::PageDown => Rank::Touch,
            Cue::Step | Cue::Bark | Cue::Paw => Rank::Pat,
            Cue::Thinking
            | Cue::Waking
            | Cue::Sleeping
            | Cue::Memory
            | Cue::Leap
            | Cue::Landing
            | Cue::Leaf
            | Cue::Hello
            | Cue::Curious
            | Cue::Pleased
            | Cue::Asleep => Rank::Little,
        }
    }

    /// Tip says it himself.
    pub(crate) fn is_word(self) -> bool {
        matches!(
            self,
            Cue::Hello | Cue::Curious | Cue::Pleased | Cue::Sorry | Cue::Asleep
        )
    }

    /// Comes right after somebody has spoken, or while the microphone still closes.
    pub(crate) fn may_come_later(self) -> bool {
        matches!(self, Cue::Stopped | Cue::Sleeping)
    }

    /// The sound comes first, then the words, and an ear opens after what announces it.
    pub fn before_words(self) -> Duration {
        Duration::from_millis(match self {
            // The hollow has opened by then, and an ear may follow.
            Cue::Listening | Cue::Waking => 350,
            Cue::Heard | Cue::Sent => 600,
            Cue::Memory => 700,
            Cue::NeedsYou => 900,
            Cue::Stuck | Cue::Sorry => 1_200,
            _ => 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_file_that_the_listener_approved_has_its_place() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/sound/effects");
        let files: BTreeSet<String> = std::fs::read_dir(folder)
            .unwrap()
            .filter_map(|f| f.unwrap().file_name().into_string().ok())
            .filter_map(|f| f.strip_suffix(".wav").map(str::to_owned))
            .collect();
        assert_eq!(files.len(), 44);
        let ours: BTreeSet<String> = Cue::ALL
            .iter()
            .flat_map(|c| c.takes())
            .chain(&[crate::BED])
            .map(|n| n.to_string())
            .collect();
        assert_eq!(files, ours);
    }

    #[test]
    fn the_order_is_the_one_in_the_notes() {
        let row = [
            Cue::Stopped,
            Cue::NeedsYou,
            Cue::Stuck,
            Cue::Sent,
            Cue::HeadsUp,
            Cue::Listening,
            Cue::Heard,
        ];
        assert!(row.windows(2).all(|w| w[0].rank() > w[1].rank()));
        for cue in Cue::ALL {
            assert!(
                row.contains(&cue) || cue == Cue::Sorry || cue.rank() < Cue::Heard.rank(),
                "{cue:?}"
            );
        }
    }
}
