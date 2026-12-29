use chrono::{DateTime, Datelike, Days, Duration, NaiveTime, TimeZone};
/// The first due time after `after`. Days count from Monday = 0. A time that the clocks skip moves on by an hour.
pub fn next_due<Z: TimeZone>(days: &[u8], at: NaiveTime, after: &DateTime<Z>) -> Option<DateTime<Z>> {
    let zone = after.timezone();
    let first = after.date_naive();
    (0..=7).filter_map(|n| first.checked_add_days(Days::new(n)))
        .filter(|d| days.contains(&(d.weekday().num_days_from_monday() as u8)))
        .filter_map(|d| {
            // `earliest` gives the later of two for `Local` in chrono 0.4, so compare them here.
            let first = |t| match zone.from_local_datetime(&t) {
                chrono::LocalResult::Single(a) => Some(a),
                chrono::LocalResult::Ambiguous(a, b) => Some(a.min(b)),
                chrono::LocalResult::None => None,
            };
            let t = d.and_time(at);
            first(t).or_else(|| first(t + Duration::hours(1)))
        })
        .find(|t| t > after)
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Local;
    // Run with TZ=Europe/Berlin.
    fn t(s: &str) -> DateTime<Local> { DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Local) }
    fn hm(h: u32, m: u32) -> NaiveTime { NaiveTime::from_hms_opt(h, m, 0).unwrap() }
    #[test]
    fn due() {
        let s = |d: &[u8], at, after: &str| next_due(d, at, &t(after)).unwrap().to_rfc3339();
        assert_eq!(s(&[4], hm(16, 0), "2026-12-29T12:00:00+01:00"), "2027-01-01T16:00:00+01:00");
        assert_eq!(s(&[4], hm(16, 0), "2027-01-01T16:00:00+01:00"), "2027-01-08T16:00:00+01:00");
        assert_eq!(s(&[4], hm(16, 0), "2027-01-01T15:59:59+01:00"), "2027-01-01T16:00:00+01:00");
        // Clocks go forward on 28 March 2027 and back on 31 October 2027.
        assert_eq!(s(&[6], hm(2, 30), "2027-03-27T12:00:00+01:00"), "2027-03-28T03:30:00+02:00");
        let first = s(&[6], hm(2, 30), "2027-10-30T12:00:00+02:00");
        assert_eq!(first, "2027-10-31T02:30:00+02:00");
        assert_eq!(s(&[6], hm(2, 30), &first), "2027-11-07T02:30:00+01:00");
        assert!(next_due(&[], hm(1, 0), &Local::now()).is_none());
    }
}
