//! When to read a window again of which something changed. The first change after a calm moment is read at once. A window
//! that never rests, such as a film, gets a small share of the time.

use std::time::{Duration, Instant};

const CALM: Duration = Duration::from_secs(1);
/// Reading takes at most one part in this many.
const SHARE: u32 = 20;
const LONGEST: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(crate) struct Share {
    noticed: Option<Instant>,
    /// When the last reading ended, and how long it took.
    read: Option<(Instant, Duration)>,
}

impl Share {
    /// Something changed. Returns when to look, which is never later than two seconds from the last look.
    pub fn noticed(&mut self, now: Instant) -> Instant {
        let calm = self
            .noticed
            .is_none_or(|t| now.saturating_duration_since(t) >= CALM);
        self.noticed = Some(now);
        match self.read {
            Some((end, took)) if !calm => (end + (took * (SHARE - 1)).min(LONGEST)).max(now),
            _ => now,
        }
    }

    pub fn has_read(&mut self, end: Instant, took: Duration) {
        self.read = Some((end, took));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: fn(u64) -> Duration = Duration::from_millis;

    /// Notices at these times, in milliseconds, with readings of `cost`. Returns when each reading began.
    fn readings(notices: impl Iterator<Item = u64>, cost: u64) -> Vec<u64> {
        let start = Instant::now();
        let (mut share, mut out, mut due, mut busy) =
            (Share::default(), vec![], None::<Instant>, start);
        let mut notices = notices.peekable();
        for t in 0..60_000 {
            let now = start + MS(t);
            if notices.next_if_eq(&t).is_some() {
                due = Some(share.noticed(now));
            }
            if due.is_some_and(|d| d <= now) && busy <= now {
                out.push(t);
                due = None;
                busy = now + MS(cost);
                share.has_read(busy, MS(cost));
            }
        }
        out
    }

    #[test]
    fn a_calm_window_is_read_at_once_and_a_film_costs_little() {
        assert_eq!(
            readings([5_000, 9_000, 20_000].into_iter(), 40),
            [5_000, 9_000, 20_000]
        );
        let film = readings((0..60_000).step_by(66), 40);
        let share = film.len() as f64 * 40.0 / 60_000.0;
        println!(
            "film: {} readings a minute, {:.1}% of the time, longest gap {} ms",
            film.len(),
            share * 100.0,
            film.windows(2).map(|w| w[1] - w[0]).max().unwrap()
        );
        assert!(share <= 0.05 && film.windows(2).all(|w| w[1] - w[0] < 2_100));
        // The last change of a burst is never missed.
        let burst = readings((3_000..3_400).step_by(66), 40);
        assert!(burst.last().unwrap() >= &3_330, "{burst:?}");
    }
}
