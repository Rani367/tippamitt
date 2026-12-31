//! While another app plays something aloud, the microphone is only open for somebody who has asked to be heard.
//!
//! The loudspeakers of the Mac are nearer to its microphone than the person, so every line of a film sounds like a request.
//! Being stricter with the words was tried with a pretended room. A film 12 dB softer than the person already hid nearly
//! every "stop" from the recogniser, and its own "Stop!" and "Wait!" still ended the work. A microphone that hears neither
//! well is worse than one that is plainly closed. The shortcut and the button open it as ever, Escape twice and "Stop" end
//! the work, and with headphones nothing changes.

use super::{Core, Desk, lock, speech::Manner};
use contract::ui::{Phase, UiEvent};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{task::spawn_blocking, time::sleep};

/// How often the Mac is asked while a microphone is open or would be. One look takes about 4 ms, and it takes longer than
/// this until the first words of a film are written down.
const LOOK: Duration = Duration::from_millis(300);
/// Anything shorter is a sound of some app.
const BEGINS: Duration = Duration::from_millis(900);
/// The last words of a film are still on their way for so long, and another video may follow.
const ENDS: Duration = Duration::from_millis(1_500);

#[derive(Debug, Default)]
pub struct Film {
    /// It was heard at the last look, and since when.
    since: Option<Instant>,
    /// When it was heard last.
    last: Option<Instant>,
    /// How the microphone was open before it was closed for the film.
    before: Option<Manner>,
    /// A task looks at the Mac every moment.
    is_watched: bool,
}

impl Film {
    fn look(&mut self, plays: bool, now: Instant) {
        if plays {
            self.since.get_or_insert(now);
            self.last = Some(now);
        } else {
            self.since = None;
        }
    }

    /// Words that come in now may be its words.
    fn may_speak(&self, now: Instant) -> bool {
        self.last.is_some_and(|at| now.duration_since(at) < ENDS)
    }

    /// How the microphone would be open without it.
    pub fn before(&self) -> Option<Manner> {
        self.before
    }

    fn has_begun(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|at| now.duration_since(at) >= BEGINS)
    }
}

impl Core {
    /// The person has not asked to be heard, and what comes in now is most likely the film.
    pub(super) fn is_the_film(&self, desk: &Desk) -> bool {
        // They were speaking before it began, and he hears them out.
        let is_heard_out = desk.director.phase() == Phase::Listening;
        !desk.talk.is_pressed() && !is_heard_out && desk.film.may_speak(Instant::now())
    }

    /// The microphone would open by itself now. True if it stays closed for a film, and opens after it.
    pub(super) fn waits_for_film(self: &Arc<Self>, desk: &mut Desk, manner: Manner) -> bool {
        if !self.mac.plays_aloud() {
            return false;
        }
        desk.film.look(true, Instant::now());
        self.keep_closed(desk, manner);
        true
    }

    fn keep_closed(self: &Arc<Self>, desk: &mut Desk, manner: Manner) {
        desk.film.before = Some(manner);
        self.publish(desk, UiEvent::Playing { on: true });
        self.watch_film(desk);
    }

    /// It opens after all, or nobody needs it any more.
    pub(super) fn forget_film(self: &Arc<Self>, desk: &mut Desk) {
        if desk.film.before.take().is_some() {
            self.publish(desk, UiEvent::Playing { on: false });
        }
    }

    /// Looks at the Mac for as long as the microphone is open, or would be without the film.
    pub(super) fn watch_film(self: &Arc<Self>, desk: &mut Desk) {
        if std::mem::replace(&mut desk.film.is_watched, true) {
            return;
        }
        let core = self.clone();
        self.runtime.spawn(async move {
            loop {
                let mac = core.mac.clone();
                let Ok(plays) = spawn_blocking(move || mac.plays_aloud()).await else {
                    return;
                };
                if !core.follow_film(&mut lock(&core.desk), plays) {
                    return;
                }
                sleep(LOOK).await;
            }
        });
    }

    /// False once there is nothing to look for any more.
    fn follow_film(self: &Arc<Self>, desk: &mut Desk, plays: bool) -> bool {
        let now = Instant::now();
        desk.film.look(plays, now);
        let has_left = desk.director.phase() == Phase::Resting || !self.hearing.may_open();
        if has_left {
            self.forget_film(desk);
        }
        if desk.film.has_begun(now)
            && !desk.practice
            && self.is_the_film(desk)
            && let Some(manner) = desk.talk.manner_if_open()
        {
            self.close_microphone(desk);
            self.keep_closed(desk, manner);
        } else if !desk.film.may_speak(now)
            && desk.talk.is_closed()
            && let Some(manner) = desk.film.before
        {
            self.listen_again(desk, manner, true);
        }
        desk.film.is_watched = !desk.talk.is_closed() || desk.film.before.is_some();
        desk.film.is_watched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_sound_is_no_film_and_a_pause_does_not_end_one() {
        let (mut film, start) = (Film::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        film.look(true, at(0));
        assert!(film.may_speak(at(1)), "whatever it says is not for him");
        film.look(true, at(300));
        film.look(false, at(600));
        film.look(true, at(900));
        assert!(!film.has_begun(at(1_200)));
        film.look(true, at(1_800));
        assert!(film.has_begun(at(1_800)));
        film.look(false, at(2_100));
        assert!(film.may_speak(at(3_000)));
        assert!(!film.may_speak(at(3_400)));
    }
}
