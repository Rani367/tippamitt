//! The outcome of looking at one input, before the person's rules and approvals apply.

use crate::lexicon::Kind;
use crate::task::Task;
use contract::ui::Risk;

#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub risk: Risk,
    pub kind: Kind,
    pub target: String,
    /// Where the control stands, such as `in “Dana, Q3 numbers”`, when its own name may not say enough.
    pub place: Option<String>,
    pub reason: String,
    /// The person's own words ask for this.
    pub named: bool,
    pub from_screen: Option<String>,
    pub details: Vec<(String, String)>,
}

impl Finding {
    pub fn new(kind: Kind, target: &str, task: &Task) -> Self {
        Self {
            risk: kind.risk(),
            kind,
            target: target.to_string(),
            place: None,
            reason: kind.reason().to_string(),
            named: task.names(kind),
            from_screen: None,
            details: Vec::new(),
        }
    }

    fn bare(risk: Risk, kind: Kind, target: &str, reason: &str) -> Self {
        Self {
            risk,
            kind,
            target: target.to_string(),
            place: None,
            reason: reason.to_string(),
            named: false,
            from_screen: None,
            details: Vec::new(),
        }
    }

    pub fn plain(target: &str) -> Self {
        Self::bare(Risk::Reversible, Kind::Plain, target, Kind::Plain.reason())
    }

    pub fn observe(target: &str) -> Self {
        Self::bare(
            Risk::Observe,
            Kind::Plain,
            target,
            "This only looks or moves around.",
        )
    }

    pub fn hand_off(target: &str, reason: &str) -> Self {
        Self::bare(Risk::HandOff, Kind::Plain, target, reason)
    }

    pub fn refuse(target: &str, reason: &str) -> Self {
        Self::bare(Risk::Refuse, Kind::Plain, target, reason)
    }

    pub fn foreign(target: &str, source: Option<String>) -> Self {
        let mut f = Self::bare(
            Risk::External,
            Kind::Foreign,
            target,
            Kind::Foreign.reason(),
        );
        f.from_screen = source;
        f
    }

    pub fn because(mut self, reason: &str) -> Self {
        self.reason = reason.to_string();
        self
    }

    pub fn detail(mut self, label: &str, value: impl Into<String>) -> Self {
        self.details.push((label.to_string(), value.into()));
        self
    }

    fn rank(&self) -> (Risk, bool, bool) {
        (self.risk, !self.named, self.from_screen.is_some())
    }

    /// Keep the finding that asks more of the person, without losing where content came from.
    pub fn worst(self, other: Self) -> Self {
        let (mut keep, drop) = if other.rank() > self.rank() {
            (other, self)
        } else {
            (self, other)
        };
        if keep.from_screen.is_none() {
            keep.from_screen = drop.from_screen;
        }
        for d in drop.details {
            if !keep.details.contains(&d) {
                keep.details.push(d);
            }
        }
        keep
    }
}
