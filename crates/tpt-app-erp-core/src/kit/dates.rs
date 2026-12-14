//! Calendar dates as the server sends them (`YYYY-MM-DD`), with the day arithmetic the calendar screens need: the
//! weekly timesheet grid, the berth map and the haul-out calendar. The app has no date library, so this is the one
//! place that turns a date into a day number and back. Days are counted from 1970-01-01.

/// Parse a strict `YYYY-MM-DD` date into its day number. Anything else, including a day that does not exist, is `None`.
pub fn parse_ymd(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

/// The `YYYY-MM-DD` text of a day number.
pub fn format_ymd(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The day number of a Unix time in seconds, in UTC.
pub fn day_of_unix(seconds: u64) -> i64 {
    (seconds / 86_400) as i64
}

/// The day of the week, Monday as 0 and Sunday as 6.
pub fn weekday(days: i64) -> u32 {
    // 1970-01-01 was a Thursday, which is 3 counting Monday as 0.
    (days + 3).rem_euclid(7) as u32
}

/// The Monday on or before a day. The timesheet week starts on a Monday.
pub fn monday_on_or_before(days: i64) -> i64 {
    days - i64::from(weekday(days))
}

/// The day number `n` days after `days` (negative goes back).
pub fn add_days(days: i64, n: i64) -> i64 {
    days + n
}

/// The day number of a civil date. Howard Hinnant's algorithm, valid for the proleptic Gregorian calendar.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day number, as year, month and day.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_epoch_is_a_thursday_and_day_zero() {
        assert_eq!(parse_ymd("1970-01-01"), Some(0));
        assert_eq!(weekday(0), 3);
    }

    #[test]
    fn a_date_round_trips_through_its_day_number() {
        for text in ["2026-12-07", "2024-02-29", "1999-12-31", "2000-03-01"] {
            let days = parse_ymd(text).expect("a real date parses");
            assert_eq!(format_ymd(days), text);
        }
    }

    #[test]
    fn a_date_that_does_not_exist_is_refused() {
        assert_eq!(parse_ymd("2026-02-29"), None);
        assert_eq!(parse_ymd("2026-13-01"), None);
        assert_eq!(parse_ymd("2026-1-01"), None);
        assert_eq!(parse_ymd("26-12-07"), None);
        assert_eq!(parse_ymd(""), None);
    }

    #[test]
    fn the_week_starts_on_the_monday_on_or_before_the_day() {
        // 2026-12-15 is a Tuesday; the Monday before it is 2026-12-14.
        let tuesday = parse_ymd("2026-12-15").unwrap();
        assert_eq!(format_ymd(monday_on_or_before(tuesday)), "2026-12-14");
        let monday = parse_ymd("2026-12-14").unwrap();
        assert_eq!(monday_on_or_before(monday), monday);
        assert_eq!(weekday(monday), 0);
    }

    #[test]
    fn days_add_across_a_month_and_a_leap_day() {
        let start = parse_ymd("2024-02-27").unwrap();
        assert_eq!(format_ymd(add_days(start, 2)), "2024-02-29");
        assert_eq!(format_ymd(add_days(start, 3)), "2024-03-01");
        assert_eq!(add_days(start, -1), parse_ymd("2024-02-26").unwrap());
    }

    #[test]
    fn a_unix_time_gives_its_utc_day() {
        // 2026-12-15 00:00:00 UTC.
        let day = parse_ymd("2026-12-15").unwrap();
        assert_eq!(day_of_unix((day as u64) * 86_400 + 3_599), day);
        assert_eq!(day_of_unix((day as u64) * 86_400 + 86_400), day + 1);
    }
}
