//! Routines that run by themselves when their time has come.
//!
//! Nothing wakes up unless a routine has a time. Then it is at least once a minute, because timers stand still while the
//! Mac sleeps.

use super::{Core, lock, shelf};
use crate::{
    history,
    types::{HistoryItem, Outcome},
};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone, Weekday};
use contract::{
    keep::{Act, End, Last, Routine, Shelf},
    say,
};
use std::{sync::Arc, time::Duration};

const MINUTE: Duration = Duration::from_secs(60);
/// How often to look whether the person has finished, once a routine is due.
const LOOK: Duration = Duration::from_secs(5);
/// Nobody has touched the Mac for this long.
const REST: Duration = Duration::from_secs(20);

/// Such as `16:00`.
pub fn time(at: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(at, "%H:%M").ok()
}

/// A time that the clocks skip moves on by an hour, and of one that comes twice the first counts.
fn moment<Z: TimeZone>(day: NaiveDate, at: NaiveTime, zone: &Z) -> Option<DateTime<Z>> {
    let on = |time| match zone.from_local_datetime(&time) {
        chrono::LocalResult::Single(t) => Some(t),
        // `earliest` gives the later of two for `Local`.
        chrono::LocalResult::Ambiguous(a, b) => Some(a.min(b)),
        chrono::LocalResult::None => None,
    };
    let time = day.and_time(at);
    on(time).or_else(|| on(time + TimeDelta::hours(1)))
}

/// The first time after `after`. Monday is 0.
fn next_due<Z: TimeZone>(days: &[u8], at: NaiveTime, after: &DateTime<Z>) -> Option<DateTime<Z>> {
    let (zone, first) = (after.timezone(), after.date_naive());
    (0..=7)
        .filter_map(|n| first.checked_add_days(Days::new(n)))
        .filter(|day| days.contains(&(day.weekday().num_days_from_monday() as u8)))
        .filter_map(|day| moment(day, at, &zone))
        .find(|t| t > after)
}

fn midnight<Z: TimeZone>(now: &DateTime<Z>) -> DateTime<Z> {
    moment(now.date_naive(), NaiveTime::MIN, &now.timezone()).unwrap_or_else(|| now.clone())
}

/// The first time that has not been dealt with, which can lie in the past.
fn due<Z: TimeZone>(routine: &Routine, now: &DateTime<Z>) -> Option<DateTime<Z>> {
    let schedule = routine.schedule.as_ref()?;
    // Days after the clock of the Mac was wrong once.
    let handled =
        i64::try_from(schedule.handled).map_or(now.timestamp(), |h| h.min(now.timestamp()));
    let after = now.timezone().timestamp_opt(handled, 0).single()?;
    next_due(&schedule.days, time(&schedule.at)?, &after)
}

/// When it runs next by itself, for the page. A time of today that still waits for the person to finish counts.
pub fn next<Z: TimeZone>(routine: &Routine, now: &DateTime<Z>) -> Option<u64> {
    let mut due = due(routine, now)?;
    if due < midnight(now) {
        let schedule = routine.schedule.as_ref()?;
        due = next_due(&schedule.days, time(&schedule.at)?, &midnight(now))?;
    }
    due.timestamp().try_into().ok()
}

/// What there is to do now.
#[derive(Debug, PartialEq)]
enum Look {
    /// No routine has a time.
    Nothing,
    /// This one should have run at `at`, before today. Everything up to `until` is given up.
    Missed {
        id: String,
        at: u64,
        on: Weekday,
        until: u64,
    },
    /// These should run, the first one first.
    Due(Vec<String>),
    /// `wakes_model`: the next one needs the model, and is less than a minute away.
    Later { pause: Duration, wakes_model: bool },
}

fn look<Z: TimeZone>(routines: &[Routine], now: &DateTime<Z>) -> Look {
    let today = midnight(now);
    let mut all: Vec<(DateTime<Z>, &Routine)> = routines
        .iter()
        .filter_map(|r| due(r, now).map(|t| (t, r)))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let Some((first, routine)) = all.first() else {
        return Look::Nothing;
    };
    if *first < today {
        // Of one that should have run every day of a holiday, only the last time is worth a word.
        let last = last_before(&today, routine).unwrap_or_else(|| first.clone());
        return Look::Missed {
            id: routine.id.clone(),
            at: last.timestamp().try_into().unwrap_or_default(),
            on: last.weekday(),
            // So that a time at midnight still counts for today.
            until: (today.timestamp() - 1).try_into().unwrap_or_default(),
        };
    }
    if first <= now {
        let due = all.iter().take_while(|(t, _)| t <= now);
        return Look::Due(due.map(|(_, r)| r.id.clone()).collect());
    }
    let left = |t: &DateTime<Z>| {
        let left = t.clone().signed_duration_since(now);
        left.to_std().unwrap_or_default()
    };
    let to_wake = all
        .iter()
        .find(|(_, r)| needs_model(r))
        .map(|(t, _)| left(t));
    let pause = match to_wake {
        Some(time) if time > MINUTE => left(first).min(time - MINUTE),
        _ => left(first),
    };
    Look::Later {
        // Not before the time itself, and never in a hurry.
        pause: pause.clamp(Duration::from_millis(50), MINUTE),
        wakes_model: to_wake.is_some_and(|time| time <= MINUTE),
    }
}

fn last_before<Z: TimeZone>(today: &DateTime<Z>, routine: &Routine) -> Option<DateTime<Z>> {
    let schedule = routine.schedule.as_ref()?;
    let at = time(&schedule.at)?;
    let mut time = next_due(&schedule.days, at, &before(today, 8)?)?;
    while let Some(next) = next_due(&schedule.days, at, &time).filter(|t| t < today) {
        time = next;
    }
    Some(time)
}

fn before<Z: TimeZone>(day: &DateTime<Z>, days: u64) -> Option<DateTime<Z>> {
    let day_before = day.date_naive().checked_sub_days(Days::new(days))?;
    moment(day_before, NaiveTime::MIN, &day.timezone())
}

/// Some step has to be written anew or looked for.
pub fn needs_model(routine: &Routine) -> bool {
    routine.acts.iter().any(|act| match act {
        Act::Type { origin, .. } => !origin.is_fixed(),
        Act::Sight { .. } => true,
        _ => false,
    })
}

fn name_of(day: Weekday) -> String {
    match day {
        Weekday::Mon => say!("Monday"),
        Weekday::Tue => say!("Tuesday"),
        Weekday::Wed => say!("Wednesday"),
        Weekday::Thu => say!("Thursday"),
        Weekday::Fri => say!("Friday"),
        Weekday::Sat => say!("Saturday"),
        Weekday::Sun => say!("Sunday"),
    }
}

fn missed(routine: &Routine, on: Weekday) -> HistoryItem {
    let values = routine.schedule.as_ref().map_or(&[][..], |s| &s.values);
    history::line(
        shelf::request(routine, values).unwrap_or_else(|| routine.name.clone()),
        say!(
            "“{name}” did not run on {day}: the Mac was busy or asleep",
            name = routine.name,
            day = name_of(on)
        ),
        Outcome::Stuck,
    )
}

impl Core {
    /// Called once at the start.
    pub(super) fn follow_clock(self: &Arc<Self>) {
        self.runtime.spawn(self.clone().watch_clock());
    }

    async fn watch_clock(self: Arc<Self>) {
        // Dealt with on disk, and still to be started: the person came back at that very moment.
        let mut owed: Option<(String, DateTime<Local>)> = None;
        loop {
            let now = Local::now();
            let pause = match owed.take() {
                Some((id, since)) if since.date_naive() != now.date_naive() => {
                    let at = since.timestamp().try_into().unwrap_or_default();
                    self.give_up(&id, at, since.weekday(), at);
                    continue;
                }
                Some((id, since)) => {
                    if !self.run_by_itself(&id) {
                        owed = Some((id, since));
                    }
                    // Long enough for the work to be seen by the next look.
                    tokio::time::sleep(LOOK).await;
                    continue;
                }
                None => match look(&self.shelf.routines(), &now) {
                    Look::Nothing => None,
                    Look::Missed { id, at, on, until } => {
                        if self.give_up(&id, at, on, until) {
                            continue;
                        }
                        Some(MINUTE)
                    }
                    Look::Due(ids) => {
                        if self.is_left_alone()
                            && let Some(id) = ids.into_iter().next()
                        {
                            let until = now.timestamp().try_into().unwrap_or_default();
                            match self.shelf.handle(&id, until, None) {
                                Ok(()) => {
                                    owed = Some((id, now));
                                    continue;
                                }
                                // Without a note on disk it would run again after a restart.
                                Err(fault) => tracing::warn!("a routine was not started: {fault}"),
                            }
                        }
                        Some(LOOK)
                    }
                    Look::Later { pause, wakes_model } => {
                        if wakes_model {
                            self.brain.get_ready();
                        }
                        Some(pause)
                    }
                },
            };
            let pause = async {
                match pause {
                    Some(pause) => tokio::time::sleep(pause).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = self.shelf.changed() => {}
                () = pause => {}
            }
        }
    }

    /// Nothing of ours is on screen, and nobody works with the Mac or watches a film on it.
    pub(super) fn is_left_alone(&self) -> bool {
        if !lock(&self.desk).is_free() {
            return false;
        }
        let hands = self.perceive.entry();
        !hands.protected
            && hands.since_key >= REST
            && hands.since_touch >= REST
            && !self.mac.keeps_display_awake()
    }

    /// False if it has to wait.
    fn run_by_itself(self: &Arc<Self>, id: &str) -> bool {
        if !self.is_left_alone() {
            return false;
        }
        let routines = self.shelf.routines();
        let Some(routine) = routines.iter().find(|r| r.id == id) else {
            return true;
        };
        let values = routine.schedule.as_ref().map(|s| s.values.clone());
        let mut desk = lock(&self.desk);
        if !desk.is_free() {
            return false;
        }
        if let Err(fault) = self.run(&mut desk, id, values.unwrap_or_default()) {
            tracing::warn!("a routine was not started: {fault}");
        }
        true
    }

    fn give_up(&self, id: &str, at: u64, on: Weekday, until: u64) -> bool {
        let routines = self.shelf.routines();
        let Some(routine) = routines.iter().find(|r| r.id == id) else {
            return true;
        };
        let last = Last {
            at,
            end: End::Missed,
        };
        if let Err(fault) = self.shelf.handle(id, until, Some(last)) {
            tracing::warn!("a routine that was missed could not be noted: {fault}");
            return false;
        }
        self.hub.keep(missed(routine, on));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, MappedLocalTime, NaiveDateTime};
    use contract::keep::{Origin, Schedule, Spot};

    /// Two hours ahead in summer and one in winter, as in Berlin in 2027.
    #[derive(Clone, Copy, Debug)]
    struct Berlin;

    fn utc(text: &str) -> NaiveDateTime {
        text.parse().unwrap()
    }
    fn hours(n: i32) -> FixedOffset {
        FixedOffset::east_opt(n * 3_600).unwrap()
    }

    impl TimeZone for Berlin {
        type Offset = FixedOffset;
        fn from_offset(_: &FixedOffset) -> Self {
            Self
        }
        fn offset_from_local_date(&self, day: &NaiveDate) -> MappedLocalTime<FixedOffset> {
            self.offset_from_local_datetime(&day.and_time(NaiveTime::MIN))
        }
        fn offset_from_local_datetime(&self, t: &NaiveDateTime) -> MappedLocalTime<FixedOffset> {
            let fits = |n: i32| {
                let there = *t - TimeDelta::hours(n.into());
                (self.offset_from_utc_datetime(&there) == hours(n)).then(|| hours(n))
            };
            match (fits(1), fits(2)) {
                // In the wrong order, as `Local` has been seen to do.
                (Some(late), Some(early)) => MappedLocalTime::Ambiguous(late, early),
                (Some(only), None) | (None, Some(only)) => MappedLocalTime::Single(only),
                (None, None) => MappedLocalTime::None,
            }
        }
        fn offset_from_utc_date(&self, day: &NaiveDate) -> FixedOffset {
            self.offset_from_utc_datetime(&day.and_time(NaiveTime::MIN))
        }
        fn offset_from_utc_datetime(&self, t: &NaiveDateTime) -> FixedOffset {
            let summer = utc("2027-03-28T01:00:00")..utc("2027-10-31T01:00:00");
            hours(if summer.contains(t) { 2 } else { 1 })
        }
    }

    fn at(text: &str) -> DateTime<Berlin> {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Berlin)
    }
    fn unix(text: &str) -> u64 {
        at(text).timestamp().try_into().unwrap()
    }

    fn routine(id: &str, days: &[u8], time: &str, handled: &str) -> Routine {
        Routine {
            id: id.into(),
            name: "Weekly report".into(),
            say: vec![
                contract::keep::Piece::Text("send the report to ".into()),
                contract::keep::Piece::Gap(0),
            ],
            gaps: vec!["Sam".into()],
            acts: vec![],
            proofs: vec![],
            done: vec![],
            by_hand: false,
            made: String::new(),
            stumbled: None,
            schedule: Some(Schedule {
                days: days.to_vec(),
                at: time.into(),
                values: vec!["Dana".into()],
                handled: unix(handled),
            }),
            last: None,
        }
    }

    const FRIDAY: u8 = 4;
    const DAILY: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];

    #[test]
    fn the_next_time_is_right_also_when_the_clocks_change() {
        let next = |days: &[u8], time: &str, after: &str| {
            let time = super::time(time).unwrap();
            next_due(days, time, &at(after)).unwrap().to_rfc3339()
        };
        let friday = [FRIDAY];
        for (after, wanted) in [
            ("2026-12-29T12:00:00+01:00", "2027-01-01T16:00:00+01:00"),
            ("2027-01-01T16:00:00+01:00", "2027-01-08T16:00:00+01:00"),
            ("2027-01-01T15:59:59+01:00", "2027-01-01T16:00:00+01:00"),
        ] {
            assert_eq!(next(&friday, "16:00", after), wanted);
        }
        // Forward on 28 March, back on 31 October, both on a Sunday.
        let skipped = next(&[6], "02:30", "2027-03-27T12:00:00+01:00");
        assert_eq!(skipped, "2027-03-28T03:30:00+02:00");
        let first = next(&[6], "02:30", "2027-10-30T12:00:00+02:00");
        assert_eq!(first, "2027-10-31T02:30:00+02:00");
        let once = next(&[6], "02:30", &first);
        assert_eq!(once, "2027-11-07T02:30:00+01:00", "not twice in one night");
        assert_eq!(next_due(&[], NaiveTime::MIN, &at(&first)), None);
    }

    #[test]
    fn a_routine_waits_for_its_time_and_then_for_the_person_until_midnight() {
        let all = [routine(
            "a",
            &[FRIDAY],
            "16:00",
            "2026-12-29T12:00:00+01:00",
        )];
        let look = |now: &str| super::look(&all, &at(now));
        assert_eq!(
            super::look::<Berlin>(&[], &at("2027-01-01T00:00:00+01:00")),
            Look::Nothing
        );
        let later = |seconds| Look::Later {
            pause: Duration::from_secs(seconds),
            wakes_model: false,
        };
        assert_eq!(
            look("2026-12-31T09:00:00+01:00"),
            later(60),
            "the Mac may sleep"
        );
        assert_eq!(look("2027-01-01T15:59:48+01:00"), later(12));
        let due = Look::Due(vec!["a".into()]);
        assert_eq!(look("2027-01-01T16:00:00+01:00"), due);
        assert_eq!(look("2027-01-01T23:59:59+01:00"), due);
        assert_eq!(
            look("2027-01-02T00:00:00+01:00"),
            Look::Missed {
                id: "a".into(),
                at: unix("2027-01-01T16:00:00+01:00"),
                on: Weekday::Fri,
                until: unix("2027-01-01T23:59:59+01:00"),
            }
        );
    }

    #[test]
    fn a_long_absence_is_one_line_and_today_still_counts() {
        let mut all = [routine("a", &DAILY, "09:00", "2026-12-20T09:00:01+01:00")];
        let now = at("2027-01-04T10:00:00+01:00");
        let Look::Missed {
            at: missed,
            until,
            on,
            ..
        } = look(&all, &now)
        else {
            panic!("nothing was missed");
        };
        assert_eq!(
            (missed, on),
            (unix("2027-01-03T09:00:00+01:00"), Weekday::Sun)
        );
        all[0].schedule.as_mut().unwrap().handled = until;
        assert_eq!(look(&all, &now), Look::Due(vec!["a".into()]));
        // Also at midnight itself.
        all[0].schedule.as_mut().unwrap().at = "00:00".into();
        assert_eq!(look(&all, &now), Look::Due(vec!["a".into()]));
    }

    #[test]
    fn two_at_once_run_in_the_order_of_their_times() {
        let handled = "2026-12-31T12:00:00+01:00";
        let all = [
            routine("late", &[FRIDAY], "16:00", handled),
            routine("early", &[FRIDAY], "15:00", handled),
            routine("evening", &[FRIDAY], "20:00", handled),
        ];
        assert_eq!(
            look(&all, &at("2027-01-01T16:05:00+01:00")),
            Look::Due(vec!["early".into(), "late".into()])
        );
    }

    #[test]
    fn the_model_is_woken_a_minute_before_a_routine_that_needs_it() {
        let mut all = [routine(
            "a",
            &[FRIDAY],
            "16:00",
            "2026-12-31T12:00:00+01:00",
        )];
        let wakes = |all: &[Routine], now: &str| match look(all, &at(now)) {
            Look::Later { pause, wakes_model } => (pause.as_secs(), wakes_model),
            other => panic!("{other:?}"),
        };
        assert_eq!(wakes(&all, "2027-01-01T15:59:30+01:00"), (30, false));
        all[0].acts = vec![Act::Type {
            at: Spot {
                role: "field".into(),
                name: vec![],
                identifier: None,
                beside: vec![],
                group: None,
            },
            text: vec![],
            mode: contract::TypeMode::Insert,
            origin: Origin::Anew,
        }];
        assert_eq!(wakes(&all, "2027-01-01T15:58:30+01:00"), (30, false));
        assert_eq!(wakes(&all, "2027-01-01T15:59:00+01:00"), (60, true));
    }

    #[test]
    fn a_clock_that_was_wrong_once_stops_nothing() {
        let all = [routine("a", &DAILY, "09:00", "2031-01-01T09:00:00+01:00")];
        let now = at("2027-01-04T08:59:50+01:00");
        assert!(matches!(look(&all, &now), Look::Later { pause, .. } if pause.as_secs() == 10));
    }

    #[test]
    fn the_page_shows_the_time_that_is_waited_for_and_never_a_missed_one() {
        let routine = routine("a", &[FRIDAY], "16:00", "2026-12-25T16:00:01+01:00");
        let next = |now: &str| super::next(&routine, &at(now));
        let first = Some(unix("2027-01-01T16:00:00+01:00"));
        assert_eq!(next("2026-12-29T12:00:00+01:00"), first);
        assert_eq!(next("2027-01-01T18:00:00+01:00"), first);
        let second = Some(unix("2027-01-08T16:00:00+01:00"));
        assert_eq!(next("2027-01-02T00:00:00+01:00"), second);
    }

    #[test]
    fn a_missed_run_is_told_with_its_own_words() {
        let item = missed(
            &routine("a", &[FRIDAY], "16:00", "2027-01-01T16:00:01+01:00"),
            Weekday::Fri,
        );
        assert_eq!(item.request, "send the report to Dana");
        assert_eq!(
            item.summary,
            "“Weekly report” did not run on Friday: the Mac was busy or asleep"
        );
        assert_eq!((item.outcome, item.steps.len()), (Outcome::Stuck, 0));
    }
}
