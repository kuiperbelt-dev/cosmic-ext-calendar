//! Times of day as the views write them.

use chrono::{NaiveTime, Timelike};

/// `9 AM`, `9:30 AM`, or `09:30` on a 24-hour clock.
pub fn time_label(t: NaiveTime, h24: bool) -> String {
    if h24 {
        return format!("{:02}:{:02}", t.hour(), t.minute());
    }
    let (hour, mark) = twelve(t.hour());
    if t.minute() == 0 {
        format!("{hour} {mark}")
    } else {
        format!("{hour}:{:02} {mark}", t.minute())
    }
}

fn twelve(h: u32) -> (u32, &'static str) {
    let mark = if h < 12 { "AM" } else { "PM" };
    (if h.is_multiple_of(12) { 12 } else { h % 12 }, mark)
}

/// `10 – 11:30 AM` (the mark once when both ends share it), `9 AM – 1 PM`, or `10:00 – 11:30`.
pub fn range_label(start: NaiveTime, end: NaiveTime, h24: bool) -> String {
    if h24 {
        return format!("{} – {}", time_label(start, true), time_label(end, true));
    }
    let same_half = (start.hour() < 12) == (end.hour() < 12);
    if same_half {
        let first = time_label(start, false);
        let first = first.rsplit_once(' ').map_or(first.as_str(), |(h, _)| h);
        format!("{first} – {}", time_label(end, false))
    } else {
        format!("{} – {}", time_label(start, false), time_label(end, false))
    }
}

/// The label of an hour row in the grid: `9 AM` or `09:00`.
pub fn hour_label(hour: u32, h24: bool) -> String {
    time_label(
        NaiveTime::from_hms_opt(hour % 24, 0, 0).expect("an hour"),
        h24,
    )
}

/// A time of day as typed: `9`, `9:30`, `9:30 pm`, `9pm`, `21:00`, `0930`. A bare hour of 1 to 7 on a
/// 12-hour clock means the afternoon only when `pm` is given; None when it is not a time.
pub fn parse_time(text: &str) -> Option<NaiveTime> {
    let t = text.trim().to_ascii_lowercase().replace('.', "");
    let (body, mark) = match t
        .strip_suffix("am")
        .map(|b| (b, Some(false)))
        .or_else(|| t.strip_suffix("pm").map(|b| (b, Some(true))))
    {
        Some((b, m)) => (b.trim(), m),
        None => (t.as_str(), None),
    };
    let (h, m) = if let Some((h, m)) = body.split_once(':') {
        (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?)
    } else if body.len() == 4 && body.chars().all(|c| c.is_ascii_digit()) {
        (body[..2].parse().ok()?, body[2..].parse().ok()?)
    } else {
        (body.parse::<u32>().ok()?, 0)
    };
    let h = match mark {
        Some(pm) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            h % 12 + if pm { 12 } else { 0 }
        }
        None => h,
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

/// A date as typed: `2027-03-10`, or `3/10/2027` (month first).
pub fn parse_date(text: &str) -> Option<chrono::NaiveDate> {
    let t = text.trim();
    chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .or_else(|_| chrono::NaiveDate::parse_from_str(t, "%m/%d/%Y"))
        .ok()
}

/// A time as the editor shows it in its field: `9:30 AM` or `09:30`.
pub fn field_time(t: NaiveTime, h24: bool) -> String {
    if h24 {
        return time_label(t, true);
    }
    let (hour, mark) = twelve(t.hour());
    format!("{hour}:{:02} {mark}", t.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_times_are_read_on_either_clock() {
        let ok = |s: &str| parse_time(s).map(|t| (t.hour(), t.minute()));
        assert_eq!(ok("9"), Some((9, 0)));
        assert_eq!(ok("9:30"), Some((9, 30)));
        assert_eq!(ok("9:30 pm"), Some((21, 30)));
        assert_eq!(ok("9PM"), Some((21, 0)));
        assert_eq!(ok("12 am"), Some((0, 0)));
        assert_eq!(ok("12:15 PM"), Some((12, 15)));
        assert_eq!(ok("21:00"), Some((21, 0)));
        assert_eq!(ok("0930"), Some((9, 30)));
        assert_eq!(ok("a.m."), None);
        assert_eq!(ok("13 pm"), None);
        assert_eq!(ok("24:00"), None);
        assert_eq!(ok("9:75"), None);
        assert_eq!(ok(""), None);
    }

    #[test]
    fn typed_dates_are_read_year_first_or_month_first() {
        let d = chrono::NaiveDate::from_ymd_opt(2027, 3, 10);
        assert_eq!(parse_date("2027-03-10"), d);
        assert_eq!(parse_date(" 3/10/2027 "), d);
        assert_eq!(parse_date("2027-13-10"), None);
        assert_eq!(parse_date("10 March"), None);
    }
}
