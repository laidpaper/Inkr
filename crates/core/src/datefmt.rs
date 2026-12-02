//! Calendar arithmetic for the history page: which local day a time falls on, and how to name it.
//! Written out here (Howard Hinnant's civil-date algorithms) so `core` needs no date crate; the
//! caller supplies the local offset from UTC.

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Days since 1970-01-01 of the local day containing `ts_ms` (unix milliseconds), for a local time
/// `offset_secs` ahead of UTC.
pub fn local_day(ts_ms: i64, offset_secs: i32) -> i64 {
    (ts_ms.div_euclid(1000) + i64::from(offset_secs)).div_euclid(86_400)
}

/// The start of local day `day`, in unix milliseconds.
pub fn day_start_ms(day: i64, offset_secs: i32) -> i64 {
    (day * 86_400 - i64::from(offset_secs)) * 1000
}

/// Year, month (1–12) and day of the month of `days` since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The inverse of [`civil_from_days`].
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from(if month > 2 { month - 3 } else { month + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Monday is 0.
fn weekday(days: i64) -> usize {
    // 1970-01-01 was a Thursday.
    (days + 3).rem_euclid(7) as usize
}

/// "Today", "Yesterday", or like "Tue, 1 Dec 2026".
pub fn day_label(day: i64, today: i64) -> String {
    match today - day {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => {
            let (year, month, date) = civil_from_days(day);
            format!(
                "{}, {date} {} {year}",
                WEEKDAYS[weekday(day)],
                MONTHS[month as usize - 1]
            )
        }
    }
}

/// The local time of day as "14:05".
pub fn time_label(ts_ms: i64, offset_secs: i32) -> String {
    let secs = (ts_ms.div_euclid(1000) + i64::from(offset_secs)).rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29), "a leap day");
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        let dec2 = days_from_civil(2026, 12, 2);
        assert_eq!(civil_from_days(dec2), (2026, 12, 2));
        assert_eq!(weekday(dec2), 2, "2 December 2026 is a Wednesday");
        assert_eq!(weekday(0), 3, "1 January 1970 was a Thursday");
    }

    #[test]
    fn dates_round_trip_over_four_centuries() {
        for days in (-80_000..80_000).step_by(37) {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days, "{y}-{m}-{d}");
            assert!((1..=12).contains(&m) && (1..=31).contains(&d));
        }
    }

    #[test]
    fn the_local_day_follows_the_offset() {
        // 2026-12-02 00:30 UTC.
        let ts = (days_from_civil(2026, 12, 2) * 86_400 + 30 * 60) * 1000;
        let utc_day = days_from_civil(2026, 12, 2);
        assert_eq!(local_day(ts, 0), utc_day);
        assert_eq!(local_day(ts, 7 * 3600), utc_day, "still the 2nd in UTC+7");
        assert_eq!(
            local_day(ts, -3600),
            utc_day - 1,
            "the evening of the 1st in UTC-1"
        );
        // Before 1970 rounds down, not towards zero.
        assert_eq!(local_day(-1, 0), -1);
        assert_eq!(day_start_ms(utc_day, 0), utc_day * 86_400_000);
        assert_eq!(
            day_start_ms(utc_day, 3600),
            utc_day * 86_400_000 - 3_600_000
        );
        assert_eq!(local_day(day_start_ms(utc_day, 5400), 5400), utc_day);
        assert_eq!(
            local_day(day_start_ms(utc_day, 5400) - 1, 5400),
            utc_day - 1
        );
    }

    #[test]
    fn days_are_named() {
        let today = days_from_civil(2026, 12, 2);
        assert_eq!(day_label(today, today), "Today");
        assert_eq!(day_label(today - 1, today), "Yesterday");
        assert_eq!(day_label(today - 2, today), "Mon, 30 Nov 2026");
        assert_eq!(
            day_label(days_from_civil(2024, 2, 29), today),
            "Thu, 29 Feb 2024"
        );
        // A day in the future (clock changes) is just dated.
        assert_eq!(day_label(today + 1, today), "Thu, 3 Dec 2026");
    }

    #[test]
    fn times_of_day() {
        assert_eq!(time_label(0, 0), "00:00");
        assert_eq!(time_label((14 * 3600 + 5 * 60) * 1000, 0), "14:05");
        assert_eq!(
            time_label((23 * 3600 + 30 * 60) * 1000, 3600),
            "00:30",
            "wraps past midnight"
        );
        assert_eq!(time_label(0, -60), "23:59");
    }
}
