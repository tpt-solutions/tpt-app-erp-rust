//! The calendar both marina views share: a fixed window of days from a chosen start, and the placing of a record on it.
//! A stay or a haul-out occupies the days from its start up to, not including, its end, the same half-open rule the
//! server uses for overlaps. A record that falls outside the window is clipped to it, and one that does not touch it
//! is left out.

use tpt_app_erp_core::app::now_unix;
use tpt_app_erp_core::kit::dates::{add_days, day_of_unix, format_ymd, parse_ymd};

/// How many days the calendar shows.
pub const WINDOW_DAYS: i64 = 14;

/// A window that starts on `from` (a `YYYY-MM-DD` text), with one label per day. `None` if the start is not a date.
pub fn window(from: &str) -> Option<(i64, Vec<String>)> {
    let start = parse_ymd(from.trim())?;
    let days = (0..WINDOW_DAYS)
        .map(|n| format_ymd(add_days(start, n)))
        .collect();
    Some((start, days))
}

/// Today, as the start of a window when the user has not chosen one.
pub fn today() -> String {
    format_ymd(day_of_unix(now_unix()))
}

/// The slot a record occupies within a window: its first and one-past-last day offsets, clipped to the window. `None`
/// if the record does not touch the window, or a date is not readable.
pub fn span(start: &str, end: &str, window_start: i64) -> Option<(usize, usize)> {
    let from = parse_ymd(start)? - window_start;
    let to = parse_ymd(end)? - window_start;
    let clipped_from = from.max(0);
    let clipped_to = to.min(WINDOW_DAYS);
    (clipped_from < clipped_to).then_some((clipped_from as usize, clipped_to as usize))
}

/// Whether a stay still holds its berth. Cancelled and no-show stays do not.
pub fn holds_berth(status: &str) -> bool {
    !matches!(status, "Cancelled" | "NoShow")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_lists_fourteen_days_from_its_start() {
        let (start, days) = window("2026-12-30").expect("a date opens a window");
        assert_eq!(days.len(), 14);
        assert_eq!(days[0], "2026-12-30");
        assert_eq!(days[2], "2027-01-01");
        assert_eq!(start, parse_ymd("2026-12-30").unwrap());
        assert!(window("30/12/2026").is_none());
    }

    #[test]
    fn a_stay_occupies_its_start_day_up_to_but_not_including_its_end() {
        let (start, _) = window("2026-12-01").unwrap();
        // 1 to 3 December: nights of the 1st and the 2nd, so the 3rd is free.
        assert_eq!(span("2026-12-01", "2026-12-03", start), Some((0, 2)));
    }

    #[test]
    fn a_record_outside_the_window_is_clipped_or_left_out() {
        let (start, _) = window("2026-12-10").unwrap();
        // Starts before the window and ends inside it.
        assert_eq!(span("2026-12-08", "2026-12-12", start), Some((0, 2)));
        // Runs past the end of the window.
        assert_eq!(span("2026-12-22", "2026-12-30", start), Some((12, 14)));
        // Entirely before the window.
        assert_eq!(span("2026-11-01", "2026-11-05", start), None);
        // Starts on the day the window ends.
        assert_eq!(span("2026-12-24", "2026-12-28", start), None);
    }

    #[test]
    fn a_cancelled_or_no_show_stay_does_not_hold_its_berth() {
        assert!(holds_berth("Confirmed"));
        assert!(!holds_berth("Cancelled"));
        assert!(!holds_berth("NoShow"));
    }
}
