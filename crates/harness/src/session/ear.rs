//! The door between the microphone and the work. Whatever somebody pressed for passes. Everything else that the microphone
//! hears may come from a television or somebody else in the room, and passes only if it is for him. See [`crate::heed`].
//!
//! What is certainly for him passes at the first word that says so. What is only likely to be for him counts where nobody
//! else has been talking, and not before the person pauses: until then the next action waits, and the thought is kept.

use super::{
    Session,
    input::{Inbound, Interrupt},
};
use crate::{
    fastpath::{Command, Control, control},
    heed::{
        Heed, after_control, heed, is_likely, last_sentence, may_be_a_request, may_be_an_answer,
        without_name,
    },
    journal::Event,
    lesson::{is_next, wish},
    route::Route,
};
use contract::{ui::UiCommand, voice::VoiceEvent};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use tokio::time::sleep;

/// What Tip is doing while the words come in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Awaits {
    /// He works, and nobody has to say anything.
    Nothing,
    /// He has said what he is about to do. A mere "no" is enough to keep him from it.
    Objection,
    /// He shows a card, and does nothing without a press. A mere "no" closes it, unless others have been talking.
    Card,
    /// He has asked something, or looks on. Whatever is said is for him, unless others have been talking.
    Words,
    /// He has nothing to do, or was told to wait. Whatever is said is for him, unless others have been talking.
    Request,
}

/// Somebody may have begun to say something to him, and the next action waits for the rest of it no longer than this.
const LONGEST_DOUBT: Duration = Duration::from_millis(2_500);
/// Of a remark that never ended, no more words than this. The rest is the room.
const MOST_WORDS: usize = 24;
/// In one task. However much is said around him, he gets on.
const MOST_DOUBT: Duration = Duration::from_secs(10);
/// Nobody says that much to somebody at work without a word that is for him.
const STORY: usize = 16;
/// "Stop" with nothing behind it for this long is a stop, also where it is so loud that nobody can hear them pause.
const ALONE: Duration = Duration::from_millis(700);

/// What decides whether words begin a task when there is none. The app asks as well, before it shows that he listens.
#[derive(Clone, Debug, Default)]
pub(super) struct Door(Arc<Mutex<Room>>);

#[derive(Debug, Default)]
struct Room {
    /// When others were last known to be talking to each other.
    others: Option<Instant>,
    /// They have just told him to stop, and are perhaps still speaking.
    has_stopped: bool,
}

impl Door {
    /// Two remarks that were for somebody else, or a long one, make it a room with others in it, and that is remembered for
    /// this long. Films have pauses.
    const REMEMBERED: Duration = Duration::from_secs(60);

    fn room(&self) -> MutexGuard<'_, Room> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn has_others(&self) -> bool {
        let others = self.room().others;
        others.is_some_and(|at| at.elapsed() < Self::REMEMBERED)
    }

    /// What of these words may be a request.
    pub fn request_in<'a>(&self, words: &'a str) -> Option<&'a str> {
        let has_others = self.has_others();
        let mut room = self.room();
        let words = if room.has_stopped {
            after_control(words)?
        } else {
            words
        };
        let is_request = !(has_others || room.has_stopped) || may_be_a_request(words);
        if has_others && !is_request {
            // They are still at it.
            room.others = Some(Instant::now());
        }
        is_request.then_some(words)
    }
}

#[derive(Debug, Default)]
pub(super) struct Ear {
    pub door: Door,
    /// The last remark that was for somebody else.
    remark: Option<Instant>,
    /// They have pressed something or called him, and what follows is for him, all of it.
    asked: bool,
    /// What was said for him so far in this turn, and since when.
    meant: Option<(String, Instant)>,
    /// They have paused after that.
    has_paused: bool,
    /// He has taken it. Whatever else is said in this turn is for others.
    is_taken: bool,
    /// Something is being said that may be for him.
    doubt: Option<Doubt>,
    /// How long actions have waited for that in this task.
    waited: Duration,
    /// Answers that were begun at a pause of this turn, before it was over.
    guesses: u32,
}

#[derive(Clone, Copy, Debug)]
struct Doubt {
    since: Instant,
    /// It is "stop" or "wait", and may go on as "stop the car".
    control: Option<(Control, Instant)>,
}

impl Ear {
    /// He has heard them out. The rest of this turn, if there is any, is for others.
    pub fn is_heard_out(&mut self) {
        (self.asked, self.doubt, self.meant) = (false, None, None);
        self.has_paused = false;
    }

    /// They have paused. Whether an answer may begin before they have finished. Whoever has called him beside a television
    /// never seems to finish, and every line of it would throw another answer away.
    pub fn may_guess(&mut self) -> bool {
        const MOST: u32 = 4;
        self.guesses += 1;
        self.guesses <= MOST
    }

    /// What they had said for him when they paused.
    pub fn before_the_pause(&self) -> Option<String> {
        let (words, _) = self.meant.as_ref().filter(|_| self.has_paused)?;
        Some(words.clone())
    }

    /// Somebody has said something that is not for him.
    fn is_for_others(&mut self, words: &str, is_final: bool) {
        /// "Nice" is said by whoever watches him.
        const MUTTERED: usize = 1;
        let (now, length) = (Instant::now(), words.split_whitespace().count());
        if length > STORY || (is_final && self.has_just_heard_others()) {
            self.door.room().others = Some(now);
        }
        if is_final && length > MUTTERED {
            self.remark = Some(now);
        }
    }

    fn has_just_heard_others(&self) -> bool {
        self.remark
            .is_some_and(|at| at.elapsed() < Door::REMEMBERED)
    }

    /// Nobody seems to be there but the person.
    fn is_alone_with_them(&self) -> bool {
        !self.has_just_heard_others() && !self.door.has_others()
    }

    /// Another task begins.
    pub fn begins_work(&mut self) {
        self.waited = Duration::ZERO;
        self.end_turn();
    }

    fn end_turn(&mut self) {
        self.is_heard_out();
        (self.is_taken, self.guesses) = (false, 0);
        self.door.room().has_stopped = false;
    }

    fn doubts(&mut self, control: Option<Control>) {
        let now = Instant::now();
        // A "no" from long ago does not use up the patience for this one.
        let before = self.doubt.filter(|d| d.since.elapsed() < LONGEST_DOUBT);
        let same = before
            .and_then(|d| d.control)
            .filter(|(c, _)| Some(*c) == control);
        self.doubt = Some(Doubt {
            since: before.map_or(now, |d| d.since),
            control: same.or(control.map(|c| (c, now))),
        });
    }

    fn is_in_doubt(&self) -> bool {
        self.doubt
            .is_some_and(|d| d.since.elapsed() < LONGEST_DOUBT)
            && self.waited < MOST_DOUBT
    }

    /// What they have said for him, if it is time to go by that. `rests` is how long nothing has come, and `patience` how long
    /// that may be.
    pub fn take_remark(&mut self, rests: Duration, patience: Duration) -> Option<String> {
        let (_, since) = self.meant.as_ref().filter(|_| !self.asked)?;
        if rests < patience && since.elapsed() < patience * 2 {
            return None;
        }
        let (words, _) = self.meant.take()?;
        self.is_taken = true;
        Some(first_words(&words, MOST_WORDS))
    }

    /// Whoever has said "stop" or "wait" and nothing else. Only once.
    pub fn has_said(&mut self) -> Option<Control> {
        let (control, _) = self
            .doubt
            .and_then(|d| d.control)
            .filter(|(_, since)| since.elapsed() >= ALONE)?;
        self.doubt = None;
        self.door.room().has_stopped = control == Control::Stop;
        Some(control)
    }
}

fn first_words(words: &str, most: usize) -> String {
    let all: Vec<&str> = words.split_whitespace().take(most).collect();
    all.join(" ")
}

fn words_of(input: &Inbound) -> Option<String> {
    match input {
        Inbound::Voice(VoiceEvent::Partial {
            committed,
            tentative,
        }) => Some(format!("{committed}{tentative}")),
        Inbound::Voice(VoiceEvent::Paused { text } | VoiceEvent::Final { text }) => {
            Some(text.clone())
        }
        _ => None,
    }
}

/// The same event with only what is for him.
fn with_words(input: &Inbound, words: &str) -> Inbound {
    let is_all = |whole: String| whole.trim() == words.trim();
    let words = words.to_string();
    Inbound::Voice(match input {
        // All of it is for him, and what is only a guess so far still shows as one.
        Inbound::Voice(VoiceEvent::Partial {
            committed,
            tentative,
        }) if is_all(format!("{committed}{tentative}")) => VoiceEvent::Partial {
            committed: committed.clone(),
            tentative: tentative.clone(),
        },
        Inbound::Voice(VoiceEvent::Partial { .. }) => VoiceEvent::Partial {
            committed: words,
            tentative: String::new(),
        },
        Inbound::Voice(VoiceEvent::Paused { .. }) => VoiceEvent::Paused { text: words },
        _ => VoiceEvent::Final { text: words },
    })
}

impl Session {
    /// What of an input is for him. `None` if nothing is.
    pub(super) fn sift(&mut self, input: Inbound, awaits: Awaits) -> Option<Inbound> {
        match &input {
            Inbound::Ui(UiCommand::StartListening)
            | Inbound::Voice(VoiceEvent::Mic { open: true }) => {
                self.ear.asked = true;
                if matches!(input, Inbound::Voice(_)) {
                    self.ear.door.room().has_stopped = false;
                }
            }
            Inbound::Voice(VoiceEvent::Failed { kind, message }) => {
                let is_theirs = self.ear.asked
                    || self.ear.meant.is_some()
                    || self.ear.is_in_doubt()
                    || matches!(awaits, Awaits::Words | Awaits::Request);
                self.ear.end_turn();
                if kind.loses_words() && !is_theirs {
                    self.note(
                        Event::Problem,
                        &format!("could not hear the room: {message}"),
                    );
                    return None;
                }
            }
            Inbound::Voice(VoiceEvent::Ended { .. }) => self.ear.end_turn(),
            // It says that somebody goes on whose words count.
            Inbound::Voice(VoiceEvent::Resumed) => {
                let counts = self.ear.asked
                    || self.ear.meant.is_some()
                    || matches!(awaits, Awaits::Words | Awaits::Request);
                return counts.then_some(input);
            }
            _ => {}
        }
        let Some(words) = words_of(&input) else {
            return Some(input);
        };
        let is_partial = matches!(input, Inbound::Voice(VoiceEvent::Partial { .. }));
        let is_final = matches!(input, Inbound::Voice(VoiceEvent::Final { .. }));
        if words.trim().is_empty() {
            // Whatever had been heard was taken back, also the "stop".
            self.ear.door.room().has_stopped = false;
        }
        let is_stopped = self.ear.door.room().has_stopped;
        let out = match awaits {
            Awaits::Request if is_stopped || !self.ear.asked => {
                let words = self.ear.door.request_in(&words);
                words.map(|words| with_words(&input, without_name(words)))
            }
            Awaits::Words if !self.ear.asked && !self.is_an_answer(&words, is_partial) => {
                self.ear.is_for_others(&words, is_final);
                None
            }
            _ if self.ear.asked || matches!(awaits, Awaits::Words | Awaits::Request) => {
                // Their first word ends the question, and the rest of the answer is still to come.
                self.ear.asked |= awaits == Awaits::Words && !words.trim().is_empty();
                Some(with_words(&input, without_name(&words)))
            }
            // "Stop" always counts.
            _ if self.ear.is_taken && control(last_sentence(&words)).is_none() => {
                self.ear.doubt = None;
                None
            }
            _ => self.sift_words(&input, &words, awaits),
        };
        if is_final {
            // What follows his name alone is for him, and somebody who says "no" may well go on.
            let is_called = matches!(out, Some(Inbound::Voice(VoiceEvent::Resumed)));
            let doubt = self.ear.doubt.filter(|d| d.control.is_none());
            self.ear.end_turn();
            (self.ear.asked, self.ear.doubt) = (is_called, doubt);
        }
        out
    }

    fn sift_words(&mut self, input: &Inbound, words: &str, awaits: Awaits) -> Option<Inbound> {
        let is_partial = matches!(input, Inbound::Voice(VoiceEvent::Partial { .. }));
        let is_final = matches!(input, Inbound::Voice(VoiceEvent::Final { .. }));
        let has_others = self.ear.door.has_others();
        let is_alone = self.ear.is_alone_with_them();
        let task = self.task.words.join(". ");
        let objects = match awaits {
            Awaits::Objection => true,
            Awaits::Card => !has_others,
            _ => false,
        };
        let heed = match heed(words, &task) {
            Heed::Perhaps if objects => Heed::Him(last_sentence(words)),
            heed @ (Heed::Nobody | Heed::Perhaps) => {
                let part = if self.knows(last_sentence(words)) {
                    last_sentence(words)
                } else if is_alone && (self.knows_alone(words) || is_likely(words, &task)) {
                    words
                } else {
                    ""
                };
                match part {
                    "" => heed,
                    // Another word may make something else of it.
                    _ if is_partial && self.ear.meant.is_none() => Heed::Perhaps,
                    part => Heed::Him(part),
                }
            }
            heed => heed,
        };
        self.ear.has_paused = !is_partial && !is_final;
        match heed {
            // "Stop" may go on as "stop the car". Until they pause nothing happens, and then it counts.
            Heed::Him(part) if control(part).is_some() => {
                if is_partial && matches!(awaits, Awaits::Nothing) {
                    self.ear.doubts(control(part));
                    return None;
                }
                self.ear.door.room().has_stopped =
                    !is_final && control(part) == Some(Control::Stop);
                Some(Inbound::Voice(VoiceEvent::Final { text: part.into() }))
            }
            Heed::Him(part) => {
                let since = self.ear.meant.take().map(|(_, since)| since);
                self.ear.meant = Some((part.into(), since.unwrap_or_else(Instant::now)));
                self.ear.doubt = None;
                Some(with_words(input, part))
            }
            Heed::Called | Heed::Perhaps if !is_final => {
                self.ear.doubts(None);
                None
            }
            Heed::Called => Some(Inbound::Voice(VoiceEvent::Resumed)),
            // "No" was all, and he has stopped for it.
            Heed::Perhaps if self.ear.meant.is_some() => Some(with_words(input, words)),
            // It began like something for him, and he waits for the end of it.
            _ if is_final && self.ear.meant.is_some() => Some(with_words(input, "")),
            Heed::Perhaps => None,
            Heed::Nobody => {
                self.ear.doubt = None;
                self.ear.is_for_others(words, is_final);
                None
            }
        }
    }

    /// Whether these words may be the answer to his question. Where others are talking it has to sound like one, and it does
    /// not count before they pause.
    fn is_an_answer(&self, words: &str, is_partial: bool) -> bool {
        let task = self.task.words.join(". ");
        !self.ear.door.has_others()
            || matches!(heed(words, &task), Heed::Him(_) | Heed::Called)
            || (!is_partial && may_be_an_answer(words, &task))
    }

    /// Whether these words have a meaning of their own for him in any room: something beside the work, or a command that
    /// names an app or a page.
    fn knows(&self, words: &str) -> bool {
        self.is_aside(words)
            || (self.task.lesson.is_on && is_next(words))
            || self.routed(words, |route| match route {
                Route::Quick(quick) => matches!(
                    quick.command,
                    Command::Open(_) | Command::Quit(Some(_)) | Command::Url(_)
                ),
                _ => false,
            })
    }

    /// The same where nobody else is there: any quick command, a question about himself, something to remember. In every
    /// film somebody asks "who are you?". A greeting is no reason to stop.
    fn knows_alone(&self, words: &str) -> bool {
        wish(words, true).is_some()
            || self.routed(words, |route| match route {
                Route::Model => false,
                Route::Myself(asked) => !asked.is_hello(),
                _ => true,
            })
    }

    /// Before anything is done: somebody may be saying "no", and nobody knows yet what comes after it. The thought behind the
    /// action is kept.
    pub(super) async fn hear_before_acting(&mut self) -> Result<(), Interrupt> {
        const LOOK: Duration = Duration::from_millis(20);
        let began = Instant::now();
        while self.ear.is_in_doubt() {
            self.during(sleep(LOOK)).await?;
        }
        let waited = began.elapsed();
        if waited >= LOOK {
            self.ear.waited += waited;
            self.task.waited += waited;
        }
        Ok(())
    }
}
