//! Date and time fields of macOS hold a moment and not a text. It is written here in one fixed way, the day as
//! 2027-01-31 and the time as 16:05, so that it can be read, typed and compared like any other value.

/// What such a field shows and takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shows {
    Day,
    Time,
    Both,
}

impl Shows {
    /// `None` for roles that hold a text.
    pub fn of(role: &str) -> Option<Self> {
        match role {
            "AXDateField" => Some(Self::Day),
            "AXTimeField" => Some(Self::Time),
            "AXDateTimeArea" => Some(Self::Both),
            _ => None,
        }
    }
}

/// A moment as the wall clock of this Mac shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Moment {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    /// Minutes since midnight.
    pub minutes: i64,
}

const MINUTE: i64 = 60;
const DAY: i64 = 24 * 60 * MINUTE;
/// From the first of January 1970, where the reckoning of days below begins, to 2001, where macOS begins.
const EPOCH: i64 = 11_323;

/// Days since 1970 of a date in the Gregorian calendar, after Howard Hinnant's `days_from_civil`.
fn days_from(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn date_from(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let years = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * years + years / 4 - years / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = years + era * 400 + i64::from(month <= 2);
    (year, month, of_year - (153 * shifted + 2) / 5 + 1)
}

impl Moment {
    /// `seconds` is what macOS counts from 2001 in Greenwich, and `offset` how far this Mac is ahead of that.
    pub fn from_seconds(seconds: f64, offset: f64) -> Self {
        let local = (seconds + offset).floor() as i64;
        let (year, month, day) = date_from(local.div_euclid(DAY) + EPOCH);
        Self {
            year,
            month,
            day,
            minutes: local.rem_euclid(DAY) / MINUTE,
        }
    }

    pub fn to_seconds(self, offset: f64) -> f64 {
        let days = days_from(self.year, self.month, self.day) - EPOCH;
        (days * DAY + self.minutes * MINUTE) as f64 - offset
    }

    pub fn shown(self, as_: Shows) -> String {
        let day = format!("{:04}-{:02}-{:02}", self.year, self.month, self.day);
        let time = format!("{:02}:{:02}", self.minutes / 60, self.minutes % 60);
        match as_ {
            Shows::Day => day,
            Shows::Time => time,
            Shows::Both => format!("{day} {time}"),
        }
    }

    /// This moment with the day, the time or both of them as typed. `None` if the text says neither in the form in which
    /// they are shown.
    pub fn with(self, text: &str) -> Option<Self> {
        let mut out = self;
        let mut has_any = false;
        for word in text.split([' ', 'T']).filter(|w| !w.is_empty()) {
            if let Some((hour, minute)) = word.split_once(':') {
                let (hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
                let is_real = (0..24).contains(&hour) && (0..60).contains(&minute);
                out.minutes = is_real.then_some(hour * 60 + minute)?;
            } else {
                let parts: Vec<i64> = word
                    .split('-')
                    .map(|p| p.parse().ok())
                    .collect::<Option<_>>()?;
                let [year, month, day] = parts[..] else {
                    return None;
                };
                // The 30th of February would be read back as another day.
                let is_real = (1..=9_999).contains(&year)
                    && date_from(days_from(year, month.clamp(1, 12), day)) == (year, month, day);
                (out.year, out.month, out.day) = is_real.then_some((year, month, day))?;
            }
            has_any = true;
        }
        has_any.then_some(out)
    }

    /// The parts of a field that is edited one by one, by the attributes that lead to them. A clock with two halves has
    /// one more, and `has_halves` tells.
    pub fn segments(self, shows: Shows, has_halves: bool) -> Vec<(&'static str, String)> {
        let hour = self.minutes / 60;
        let mut out = Vec::new();
        if shows != Shows::Time {
            // The year first, or a 29th of February would not be there yet.
            out.push(("AXYearField", self.year.to_string()));
            out.push(("AXMonthField", self.month.to_string()));
            out.push(("AXDayField", self.day.to_string()));
        }
        if shows != Shows::Day {
            let shown = if has_halves {
                (hour + 11) % 12 + 1
            } else {
                hour
            };
            out.push(("AXHourField", shown.to_string()));
            out.push(("AXMinuteField", format!("{:02}", self.minutes % 60)));
            if has_halves {
                out.push(("AXAMPMField", if hour < 12 { "AM" } else { "PM" }.into()));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_are_read_and_written_by_the_clock_of_this_mac() {
        assert_eq!(days_from(2001, 1, 1), EPOCH);
        let hour = 3_600.0;
        // The first second of 2001 in Greenwich is still the year before in New York.
        assert_eq!(
            Moment::from_seconds(0.0, 0.0).shown(Shows::Both),
            "2001-01-01 00:00"
        );
        assert_eq!(
            Moment::from_seconds(0.0, -5.0 * hour).shown(Shows::Both),
            "2000-12-31 19:00"
        );
        for (seconds, offset) in [
            (0.0, 0.0),
            (825_000_000.0, 2.0 * hour),
            (-1.0e9, -9.5 * hour),
            (1.0e9 + 60.0, 5.75 * hour),
        ] {
            let m = Moment::from_seconds(seconds, offset);
            assert!((m.to_seconds(offset) - seconds).abs() < 60.0, "{m:?}");
        }
        for (y, m, d) in [(2024, 2, 29), (2000, 2, 29), (1999, 12, 31), (2100, 3, 1)] {
            assert_eq!(date_from(days_from(y, m, d)), (y, m, d));
        }
    }

    #[test]
    fn only_what_was_typed_changes() {
        let m = Moment {
            year: 2026,
            month: 5,
            day: 4,
            minutes: 9 * 60 + 30,
        };
        let with = |text: &str| m.with(text).map(|m| m.shown(Shows::Both));
        assert_eq!(with("2027-01-31").as_deref(), Some("2027-01-31 09:30"));
        assert_eq!(with("16:05").as_deref(), Some("2026-05-04 16:05"));
        assert_eq!(
            with("2027-01-31 16:05").as_deref(),
            Some("2027-01-31 16:05")
        );
        for text in [
            "",
            "2027-02-30",
            "2027-13-01",
            "25:00",
            "31/01/2027",
            "soon",
            "5 pm",
        ] {
            assert_eq!(with(text), None, "{text}");
        }
    }

    #[test]
    fn a_field_in_segments_is_filled_one_by_one() {
        let m = Moment {
            year: 2027,
            month: 1,
            day: 31,
            minutes: 5,
        };
        let names = |shows, halves| -> Vec<String> {
            let all = m.segments(shows, halves);
            all.into_iter()
                .map(|(name, value)| format!("{name} {value}"))
                .collect()
        };
        assert_eq!(
            names(Shows::Day, false),
            ["AXYearField 2027", "AXMonthField 1", "AXDayField 31"]
        );
        assert_eq!(
            names(Shows::Time, false),
            ["AXHourField 0", "AXMinuteField 05"]
        );
        assert_eq!(
            names(Shows::Time, true),
            ["AXHourField 12", "AXMinuteField 05", "AXAMPMField AM"]
        );
    }
}
