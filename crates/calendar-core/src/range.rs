//! Which days a view shows, how to step between them, and the time range to read for them.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};
use chrono_tz::Tz;
use eds_calendar::ical::to_utc;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewKind {
    Day,
    #[default]
    Week,
    Month,
    Year,
}

/// The first day of the week that contains `d`.
pub fn week_of(d: NaiveDate, start: Weekday) -> NaiveDate {
    let back = (7 + d.weekday().num_days_from_monday() - start.num_days_from_monday()) % 7;
    d - Duration::days(i64::from(back))
}

/// The weeks a month grid shows: whole weeks from the one holding the 1st to the one holding the
/// last day, five or six rows.
pub fn month_weeks(anchor: NaiveDate, start: Weekday) -> Vec<[NaiveDate; 7]> {
    let first = anchor.with_day(1).expect("day 1 exists");
    let last = add_months(first, 1) - Duration::days(1);
    let mut week = week_of(first, start);
    let mut out = Vec::new();
    while week <= last {
        out.push(std::array::from_fn(|i| week + Duration::days(i as i64)));
        week += Duration::days(7);
    }
    out
}

/// The days a view shows, first to last: one for Day, seven for Week, the whole grid for Month,
/// 1 January to 31 December for Year.
pub fn visible(anchor: NaiveDate, kind: ViewKind, start: Weekday) -> (NaiveDate, NaiveDate) {
    match kind {
        ViewKind::Day => (anchor, anchor),
        ViewKind::Week => {
            let first = week_of(anchor, start);
            (first, first + Duration::days(6))
        }
        ViewKind::Month => {
            let weeks = month_weeks(anchor, start);
            (weeks[0][0], weeks[weeks.len() - 1][6])
        }
        ViewKind::Year => {
            let first = NaiveDate::from_ymd_opt(anchor.year(), 1, 1).expect("1 January exists");
            (first, add_months(first, 12) - Duration::days(1))
        }
    }
}

/// `d` moved by whole months; a day the target month lacks becomes its last day.
pub fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + n;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    (1..=d.day())
        .rev()
        .find_map(|day| NaiveDate::from_ymd_opt(y, m, day))
        .expect("day 1 exists")
}

/// The anchor one view earlier (`dir` -1) or later (+1).
pub fn step(anchor: NaiveDate, kind: ViewKind, dir: i32) -> NaiveDate {
    match kind {
        ViewKind::Day => anchor + Duration::days(i64::from(dir)),
        ViewKind::Week => anchor + Duration::days(7 * i64::from(dir)),
        ViewKind::Month => add_months(anchor, dir),
        ViewKind::Year => add_months(anchor, 12 * dir),
    }
}

/// Midnight at the start of `d` in `zone`, as an instant.
pub fn day_start(d: NaiveDate, zone: Tz) -> DateTime<Utc> {
    to_utc(zone, d.and_time(NaiveTime::MIN))
}

/// The time range to read for the days `first..=last`: those days and a week on each side, so
/// stepping to the next view needs no new read.
pub fn read_window(first: NaiveDate, last: NaiveDate) -> (NaiveDate, NaiveDate) {
    (first - Duration::days(7), last + Duration::days(8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn a_week_starts_on_the_chosen_day() {
        // 2027-03-10 is a Wednesday.
        assert_eq!(week_of(d(2027, 3, 10), Weekday::Sun), d(2027, 3, 7));
        assert_eq!(week_of(d(2027, 3, 10), Weekday::Mon), d(2027, 3, 8));
        assert_eq!(week_of(d(2027, 3, 10), Weekday::Sat), d(2027, 3, 6));
        // The first day itself and the day before it.
        assert_eq!(week_of(d(2027, 3, 7), Weekday::Sun), d(2027, 3, 7));
        assert_eq!(week_of(d(2027, 3, 6), Weekday::Sun), d(2027, 2, 28));
    }

    #[test]
    fn a_month_grid_has_five_or_six_whole_weeks() {
        // March 2027 starts on a Monday and has 31 days: five rows either way.
        let sun = month_weeks(d(2027, 3, 15), Weekday::Sun);
        assert_eq!(sun.len(), 5);
        assert_eq!(sun[0][0], d(2027, 2, 28));
        assert_eq!(sun[4][6], d(2027, 4, 3));
        let mon = month_weeks(d(2027, 3, 15), Weekday::Mon);
        assert_eq!(mon.len(), 5);
        assert_eq!(mon[0][0], d(2027, 3, 1));
        assert_eq!(mon[4][6], d(2027, 4, 4));
        // May 2027 starts on a Saturday: six rows with a Sunday start.
        let may = month_weeks(d(2027, 5, 15), Weekday::Sun);
        assert_eq!(may.len(), 6);
        assert_eq!(may[0][0], d(2027, 4, 25));
        assert_eq!(may[5][6], d(2027, 6, 5));
        // February 2026 starts on a Sunday and has 28 days: four rows with a Sunday start.
        assert_eq!(month_weeks(d(2026, 2, 10), Weekday::Sun).len(), 4);
    }

    #[test]
    fn the_visible_days_follow_the_view() {
        assert_eq!(
            visible(d(2027, 3, 10), ViewKind::Day, Weekday::Sun),
            (d(2027, 3, 10), d(2027, 3, 10))
        );
        assert_eq!(
            visible(d(2027, 3, 10), ViewKind::Week, Weekday::Sun),
            (d(2027, 3, 7), d(2027, 3, 13))
        );
        assert_eq!(
            visible(d(2027, 3, 10), ViewKind::Month, Weekday::Mon),
            (d(2027, 3, 1), d(2027, 4, 4))
        );
    }

    #[test]
    fn months_move_by_calendar_months_and_clamp_the_day() {
        assert_eq!(add_months(d(2027, 1, 31), 1), d(2027, 2, 28));
        assert_eq!(add_months(d(2028, 1, 31), 1), d(2028, 2, 29));
        assert_eq!(add_months(d(2027, 12, 15), 1), d(2028, 1, 15));
        assert_eq!(add_months(d(2027, 1, 15), -1), d(2026, 12, 15));
        assert_eq!(add_months(d(2027, 3, 31), -13), d(2026, 2, 28));
    }

    #[test]
    fn stepping_moves_a_day_a_week_or_a_month() {
        let a = d(2027, 3, 10);
        assert_eq!(step(a, ViewKind::Day, 1), d(2027, 3, 11));
        assert_eq!(step(a, ViewKind::Day, -1), d(2027, 3, 9));
        assert_eq!(step(a, ViewKind::Week, 1), d(2027, 3, 17));
        assert_eq!(step(a, ViewKind::Week, -1), d(2027, 3, 3));
        assert_eq!(step(a, ViewKind::Month, 1), d(2027, 4, 10));
        assert_eq!(step(a, ViewKind::Month, -1), d(2027, 2, 10));
    }

    #[test]
    fn a_year_view_shows_the_calendar_year_and_steps_by_years() {
        assert_eq!(
            visible(d(2027, 3, 10), ViewKind::Year, Weekday::Sun),
            (d(2027, 1, 1), d(2027, 12, 31))
        );
        assert_eq!(step(d(2027, 3, 10), ViewKind::Year, 1), d(2028, 3, 10));
        assert_eq!(step(d(2028, 2, 29), ViewKind::Year, -1), d(2027, 2, 28));
    }

    #[test]
    fn the_read_window_reaches_a_week_before_and_after() {
        let (a, b) = read_window(d(2027, 3, 7), d(2027, 3, 13));
        assert_eq!(a, d(2027, 2, 28));
        // The end is exclusive: a week after the 13th, plus the 13th's own day.
        assert_eq!(b, d(2027, 3, 21));
    }

    #[test]
    fn a_day_starts_at_local_midnight() {
        let t = day_start(d(2027, 3, 10), chrono_tz::America::New_York);
        assert_eq!(t.to_rfc3339(), "2027-03-10T05:00:00+00:00");
        // Daylight time begins on 14 March 2027: that midnight is still UTC-5, the next is UTC-4.
        assert_eq!(
            day_start(d(2027, 3, 14), chrono_tz::America::New_York).to_rfc3339(),
            "2027-03-14T05:00:00+00:00"
        );
        assert_eq!(
            day_start(d(2027, 3, 15), chrono_tz::America::New_York).to_rfc3339(),
            "2027-03-15T04:00:00+00:00"
        );
    }
}
