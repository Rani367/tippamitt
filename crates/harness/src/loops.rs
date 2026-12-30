//! Notices when work goes in circles, and says what to do about it.
//!
//! The first two thresholds follow VLAA-GUI (arXiv 2604.21375).

use contract::Effect;
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

const FAILURES_BEFORE_BAN: u32 = 2;
const SAME_SCREEN_BEFORE_NUDGE: u32 = 3;
const NUDGES_BEFORE_ASKING: u32 = 2;
/// So many tries that lead nowhere call for a new idea, and so many more for the person.
const STRIKES_BEFORE_NUDGE: u32 = 3;
const STRIKES_BEFORE_ASKING: u32 = 5;
/// Nobody watches somebody else fail for longer than this.
const PATIENCE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub turns: u32,
    /// Time spent working. Waiting for the person does not count.
    pub active: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            turns: 40,
            active: Duration::from_secs(300),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Advice {
    Continue,
    /// Tell the model to change its approach.
    Nudge,
    /// Stop and ask the person.
    AskPerson,
    /// The budget is spent.
    OutOfBudget,
}

#[derive(Default)]
struct Tried {
    /// How often it had no effect on the screen `nothing_on`.
    without_change: u32,
    nothing_on: Option<u64>,
    /// The outcome could not be seen, on this screen.
    unknown_on: Option<u64>,
    /// The person or the rules said no to it.
    refused: bool,
}

pub struct Loops {
    limits: Limits,
    turns: u32,
    tried: HashMap<String, Tried>,
    recent: VecDeque<String>,
    screens: HashMap<u64, u32>,
    nudges: u32,
    /// Tries since the last step that brought the task forward.
    strikes: u32,
    /// The working time at that step.
    last_good: Duration,
}

/// How a turn went, with the task in mind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Try {
    /// Something was done that belongs to the task.
    Good,
    /// Something was looked at or found out.
    Neutral,
    /// Nothing came of it, or it led away from the task.
    Useless,
}

impl Loops {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            turns: 0,
            tried: HashMap::new(),
            recent: VecDeque::new(),
            screens: HashMap::new(),
            nudges: 0,
            strikes: 0,
            last_good: Duration::ZERO,
        }
    }

    /// Why this action must not run again, if so. `screen` is the current fingerprint.
    pub fn blocked(&self, action: &str, screen: u64) -> Option<&'static str> {
        let t = self.tried.get(action)?;
        if t.refused {
            Some("the answer to exactly this was no. Do not try it again")
        } else if t.without_change >= FAILURES_BEFORE_BAN && t.nothing_on == Some(screen) {
            Some("already tried without any effect. Use a different method")
        } else if t.unknown_on == Some(screen) {
            Some(
                "its last result is unknown and the screen has not changed since. Check first, do not repeat it",
            )
        } else {
            None
        }
    }

    /// Whether this action is known to lead nowhere on this screen, so that the model is not even offered it.
    pub fn is_useless(&self, action: &str, screen: u64) -> bool {
        self.tried.get(action).is_some_and(|t| {
            t.refused || t.nothing_on == Some(screen) || t.unknown_on == Some(screen)
        })
    }

    /// Everything that is known to lead nowhere on this screen, in the order of its name.
    pub fn useless(&self, screen: u64) -> Vec<&str> {
        let known = self.tried.keys().map(String::as_str);
        let mut all: Vec<&str> = known.filter(|a| self.is_useless(a, screen)).collect();
        all.sort_unstable();
        all
    }

    /// Operations of which several forms were tried on this screen, all in vain. Another shortcut is no new idea then.
    pub fn worn_out(&self, screen: u64) -> Vec<String> {
        const ENOUGH: usize = 3;
        let mut tried: HashMap<&str, usize> = HashMap::new();
        for action in self.useless(screen) {
            *tried
                .entry(action.split(' ').next().unwrap_or_default())
                .or_default() += 1;
        }
        // Pressing something is always possible, and what was pressed in vain is left out by its reference.
        tried.retain(|op, n| *n >= ENOUGH && matches!(*op, "key" | "find" | "scroll" | "menu"));
        tried.into_keys().map(str::to_string).collect()
    }

    pub fn acted(&mut self, action: &str, effect: &Effect, screen: u64) {
        let t = self.tried.entry(action.to_string()).or_default();
        match effect {
            Effect::Confirmed { .. } => *t = Tried::default(),
            Effect::NoVisibleChange => {
                if t.nothing_on.replace(screen) != Some(screen) {
                    t.without_change = 0;
                }
                t.without_change += 1;
            }
            Effect::Unknown => t.unknown_on = Some(screen),
        }
        self.recent.push_back(action.to_string());
        if self.recent.len() > 6 {
            self.recent.pop_front();
        }
    }

    /// It was understood and not accepted, so the very same will not be accepted either until something else changes.
    pub fn turned_down(&mut self, action: &str, screen: u64) {
        let t = self.tried.entry(action.to_string()).or_default();
        (t.nothing_on, t.without_change) = (Some(screen), FAILURES_BEFORE_BAN);
    }

    /// Things were as this action would make them before it ran. Doing it again changes nothing here.
    pub fn was_so_already(&mut self, action: &str, screen: u64) {
        let t = self.tried.entry(action.to_string()).or_default();
        t.nothing_on = Some(screen);
    }

    /// The person said no on a card, or the rules forbid it.
    pub fn refused(&mut self, action: &str) {
        self.tried.entry(action.to_string()).or_default().refused = true;
    }

    /// The person has said how to do what they had said no to.
    pub fn allow_again(&mut self) {
        self.tried.values_mut().for_each(|t| t.refused = false);
    }

    /// Somebody looked at the picture, so what could not be read has been checked.
    pub fn looked(&mut self) {
        self.tried.values_mut().for_each(|t| t.unknown_on = None);
    }

    /// The effect showed up late, so this action is not a dead end.
    pub fn worked(&mut self, action: &str) {
        self.tried.remove(action);
    }

    /// Call once after each model turn, before `after_turn`. A screen that changes all the time looks like progress, so
    /// what the turn was good for is counted as well.
    pub fn after_try(&mut self, went: Try, active: Duration) -> Advice {
        match went {
            Try::Good => {
                self.strikes = 0;
                self.last_good = active;
                return Advice::Continue;
            }
            Try::Neutral => return Advice::Continue,
            Try::Useless => self.strikes += 1,
        }
        let is_slow = active.saturating_sub(self.last_good) >= PATIENCE;
        let is_last = self.strikes > STRIKES_BEFORE_NUDGE && is_slow;
        if self.strikes >= STRIKES_BEFORE_ASKING || is_last {
            self.strikes = 0;
            self.last_good = active;
            Advice::AskPerson
        } else if self.strikes == STRIKES_BEFORE_NUDGE {
            Advice::Nudge
        } else {
            Advice::Continue
        }
    }

    /// Call once after each model turn, with the screen it led to.
    pub fn after_turn(&mut self, screen: u64, active: Duration) -> Advice {
        self.turns += 1;
        if self.turns >= self.limits.turns || active >= self.limits.active {
            return Advice::OutOfBudget;
        }
        let seen = self.screens.entry(screen).or_default();
        *seen += 1;
        let stuck = *seen >= SAME_SCREEN_BEFORE_NUDGE;
        if stuck {
            *seen = 0;
        }
        if !stuck && !self.alternating() {
            return Advice::Continue;
        }
        self.recent.clear();
        self.nudges += 1;
        if self.nudges >= NUDGES_BEFORE_ASKING {
            Advice::AskPerson
        } else {
            Advice::Nudge
        }
    }

    /// A, B, A, B.
    fn alternating(&self) -> bool {
        let r = &self.recent;
        let n = r.len();
        n >= 4 && r[n - 1] == r[n - 3] && r[n - 2] == r[n - 4] && r[n - 1] != r[n - 2]
    }

    /// Another round after a question whose answer changed nothing. What leads nowhere is still known.
    pub fn go_on(&mut self) {
        let tried = std::mem::take(&mut self.tried);
        *self = Self {
            tried,
            last_good: self.last_good,
            ..Self::new(self.limits)
        };
    }

    /// The person gave new input, so old dead ends may be worth another look.
    pub fn renew(&mut self) {
        *self = Self::new(self.limits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loops() -> Loops {
        Loops::new(Limits {
            turns: 10,
            active: Duration::from_secs(60),
        })
    }
    fn done() -> Effect {
        Effect::Confirmed {
            detail: String::new(),
        }
    }

    #[test]
    fn a_dead_button_is_banned_after_two_tries() {
        let mut l = loops();
        l.acted("click r1", &Effect::NoVisibleChange, 7);
        assert_eq!(l.blocked("click r1", 7), None);
        l.acted("click r1", &Effect::NoVisibleChange, 7);
        assert!(l.blocked("click r1", 7).is_some());
        assert_eq!(l.blocked("click r2", 7), None);
        l.worked("click r1");
        assert_eq!(l.blocked("click r1", 7), None);
    }

    #[test]
    fn what_was_turned_down_is_not_tried_again_until_something_changes() {
        let mut l = loops();
        l.turned_down("type r1 17:30", 7);
        assert!(l.blocked("type r1 17:30", 7).is_some());
        assert_eq!(l.blocked("type r1 18:30", 7), None);
        assert_eq!(l.blocked("type r1 17:30", 8), None);
    }

    #[test]
    fn what_did_nothing_here_is_useless_here_and_may_work_elsewhere() {
        let mut l = loops();
        l.acted("click r1", &Effect::NoVisibleChange, 7);
        l.was_so_already("click r2", 7);
        assert_eq!(l.useless(7), ["click r1", "click r2"]);
        assert!(l.useless(8).is_empty(), "the window shows something else");
        l.acted("click r1", &Effect::NoVisibleChange, 8);
        assert_eq!(l.blocked("click r1", 8), None, "only once on this screen");
        l.acted("click r1", &done(), 9);
        assert!(!l.is_useless("click r1", 8), "it works after all");
    }

    #[test]
    fn three_shortcuts_in_vain_are_enough() {
        let mut l = loops();
        for keys in ["down", "space"] {
            l.acted(&format!("key {keys}"), &Effect::NoVisibleChange, 7);
        }
        assert!(l.worn_out(7).is_empty());
        l.acted("key cmd+down", &Effect::NoVisibleChange, 7);
        assert_eq!(l.worn_out(7), ["key"]);
        assert!(l.worn_out(8).is_empty(), "the window shows something else");
        for r in 1..5 {
            l.acted(&format!("click r{r}"), &Effect::NoVisibleChange, 7);
        }
        assert_eq!(l.worn_out(7), ["key"], "other things can still be pressed");
    }

    #[test]
    fn a_no_holds_on_every_screen_until_the_person_says_something_new() {
        let mut l = loops();
        l.refused("click r1");
        l.go_on();
        assert!(l.blocked("click r1", 7).is_some() && l.blocked("click r1", 8).is_some());
        assert!(l.is_useless("click r1", 7));
        l.allow_again();
        assert_eq!(l.blocked("click r1", 7), None);
        l.refused("click r1");
        l.renew();
        assert_eq!(l.blocked("click r1", 7), None);
    }

    #[test]
    fn an_unknown_effect_is_not_repeated_until_the_screen_changes() {
        let mut l = loops();
        l.acted("click r1", &Effect::Unknown, 7);
        assert!(l.blocked("click r1", 7).is_some());
        assert_eq!(l.blocked("click r1", 8), None);
    }

    #[test]
    fn a_look_at_the_picture_counts_as_checking() {
        let mut l = loops();
        l.acted("click r1", &Effect::Unknown, 7);
        l.looked();
        assert_eq!(l.blocked("click r1", 7), None);
    }

    #[test]
    fn the_same_screen_leads_to_a_nudge_and_then_a_question() {
        let mut l = loops();
        let advice: Vec<_> = (0..6).map(|_| l.after_turn(1, Duration::ZERO)).collect();
        use Advice::*;
        assert_eq!(
            advice,
            [Continue, Continue, Nudge, Continue, Continue, AskPerson]
        );
    }

    #[test]
    fn three_useless_tries_need_a_new_idea_and_two_more_the_person() {
        use Advice::*;
        let secs = Duration::from_secs;
        let mut l = loops();
        let advice: Vec<_> = (1..=5)
            .map(|i| l.after_try(Try::Useless, secs(i)))
            .collect();
        assert_eq!(advice, [Continue, Continue, Nudge, Continue, AskPerson]);
        // Slow tries are not all waited for.
        let mut l = loops();
        let advice: Vec<_> = (1..=4)
            .map(|i| l.after_try(Try::Useless, secs(i * 5)))
            .collect();
        assert_eq!(advice, [Continue, Continue, Nudge, AskPerson]);
        // Looking around neither helps nor harms, and something that worked begins anew.
        let mut l = loops();
        for went in [
            Try::Useless,
            Try::Neutral,
            Try::Useless,
            Try::Good,
            Try::Useless,
        ] {
            assert_eq!(l.after_try(went, secs(40)), Continue, "{went:?}");
        }
        assert_eq!(l.after_try(Try::Useless, secs(41)), Continue);
        assert_eq!(l.after_try(Try::Useless, secs(42)), Nudge);
    }

    #[test]
    fn going_back_and_forth_is_noticed_even_when_each_step_works() {
        let mut l = loops();
        for (i, a) in ["a", "b", "a", "b"].iter().enumerate() {
            l.acted(a, &done(), i as u64);
        }
        assert_eq!(l.after_turn(99, Duration::ZERO), Advice::Nudge);
    }

    #[test]
    fn both_budgets_end_the_run() {
        let mut l = loops();
        assert_eq!(
            l.after_turn(1, Duration::from_secs(61)),
            Advice::OutOfBudget
        );
        let mut l = loops();
        let last = (0..10).map(|i| l.after_turn(i, Duration::ZERO)).last();
        assert_eq!(last, Some(Advice::OutOfBudget));
    }
}
