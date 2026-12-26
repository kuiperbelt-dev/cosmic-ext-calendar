//! What the panel applet shows from a list of entries: dots under days, a day's list, the next event.

use chrono::{Duration, NaiveDate, NaiveDateTime};
use eds_calendar::Status;

use crate::model::Entry;

fn live(e: &Entry) -> bool {
    e.event.status != Status::Canceled
}

/// The calendars with events on `day`, in the order of the first event of each, at most `max`.
pub fn dots(
    entries: &[Entry],
    day: NaiveDate,
    max: usize,
    shown: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut on_day: Vec<&Entry> = entries
        .iter()
        .filter(|e| live(e) && shown(&e.key.source) && e.first <= day && day <= e.last)
        .collect();
    on_day.sort_by_key(|e| (!e.event.all_day, e.start));
    let mut out: Vec<String> = Vec::new();
    for e in on_day {
        if out.len() == max {
            break;
        }
        if !out.contains(&e.key.source) {
            out.push(e.key.source.clone());
        }
    }
    out
}

/// The entries that touch `day`: all-day ones first, then by start time.
pub fn day_list(entries: &[Entry], day: NaiveDate, shown: impl Fn(&str) -> bool) -> Vec<&Entry> {
    let mut v: Vec<&Entry> = entries
        .iter()
        .filter(|e| live(e) && shown(&e.key.source) && e.first <= day && day <= e.last)
        .collect();
    v.sort_by_key(|e| (!e.event.all_day, e.start, e.end));
    v
}

/// The timed event that starts soonest after `now`, within `horizon`.
pub fn next_event(
    entries: &[Entry],
    now: NaiveDateTime,
    horizon: Duration,
    shown: impl Fn(&str) -> bool,
) -> Option<&Entry> {
    entries
        .iter()
        .filter(|e| {
            live(e)
                && shown(&e.key.source)
                && !e.event.all_day
                && e.start > now
                && e.start - now <= horizon
        })
        .min_by_key(|e| (e.start, e.end))
}

/// Whole minutes from `now` to the start, rounded up, so "in 19 min" never reads 0 before the start.
pub fn minutes_until(start: NaiveDateTime, now: NaiveDateTime) -> i64 {
    let secs = (start - now).num_seconds();
    (secs + 59).div_euclid(60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::make_entry;
    use chrono_tz::America::New_York;
    use eds_calendar::ical::parse_events;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn entry(source: &str, uid: &str, dtstart: &str, dtend: &str, extra: &str) -> Entry {
        let tz = ";TZID=America/New_York";
        let text = format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{uid}\r\nDTSTART{tz}:{dtstart}\r\nDTEND{tz}:{dtend}\r\n{extra}END:VEVENT\r\n"
        );
        let mut e = parse_events(&text, New_York).remove(0);
        e.source = source.into();
        make_entry(e, New_York)
    }

    fn all_day(source: &str, uid: &str, from: &str, to: &str) -> Entry {
        let text = format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{uid}\r\nDTSTART;VALUE=DATE:{from}\r\nDTEND;VALUE=DATE:{to}\r\nEND:VEVENT\r\n"
        );
        let mut e = parse_events(&text, New_York).remove(0);
        e.source = source.into();
        make_entry(e, New_York)
    }

    #[test]
    fn dots_are_one_per_calendar_in_order_and_capped() {
        let list = vec![
            entry("work", "a", "20270310T130000", "20270310T140000", ""),
            entry("home", "b", "20270310T090000", "20270310T100000", ""),
            entry("work", "c", "20270310T150000", "20270310T160000", ""),
            entry("gym", "d", "20270310T170000", "20270310T180000", ""),
            entry("misc", "e", "20270310T190000", "20270310T200000", ""),
        ];
        let all = |_: &str| true;
        assert_eq!(
            dots(&list, day("2027-03-10"), 3, all),
            ["home", "work", "gym"]
        );
        assert_eq!(dots(&list, day("2027-03-11"), 3, all), Vec::<String>::new());
        let no_home = |s: &str| s != "home";
        assert_eq!(dots(&list, day("2027-03-10"), 2, no_home), ["work", "gym"]);
    }

    #[test]
    fn a_multi_day_event_dots_every_day_it_touches_and_a_canceled_one_none() {
        let list = vec![
            all_day("trip", "t", "20270309", "20270312"),
            entry(
                "work",
                "x",
                "20270310T090000",
                "20270310T100000",
                "STATUS:CANCELLED\r\n",
            ),
        ];
        let all = |_: &str| true;
        assert_eq!(dots(&list, day("2027-03-09"), 3, all), ["trip"]);
        assert_eq!(dots(&list, day("2027-03-11"), 3, all), ["trip"]);
        assert_eq!(dots(&list, day("2027-03-12"), 3, all), Vec::<String>::new());
        assert_eq!(dots(&list, day("2027-03-10"), 3, all), ["trip"]);
    }

    #[test]
    fn a_days_list_puts_all_day_first_then_start_time() {
        let list = vec![
            entry("a", "late", "20270310T150000", "20270310T160000", ""),
            entry("a", "early", "20270310T090000", "20270310T100000", ""),
            all_day("a", "banner", "20270310", "20270311"),
        ];
        let names: Vec<&str> = day_list(&list, day("2027-03-10"), |_| true)
            .iter()
            .map(|e| e.event.uid.as_str())
            .collect();
        assert_eq!(names, ["banner", "early", "late"]);
    }

    #[test]
    fn the_next_event_is_the_soonest_timed_one_after_now_within_the_horizon() {
        let list = vec![
            all_day("a", "banner", "20270310", "20270311"),
            entry("a", "past", "20270310T080000", "20270310T090000", ""),
            entry("a", "far", "20270312T100000", "20270312T110000", ""),
            entry("a", "soon", "20270310T100000", "20270310T104500", ""),
            entry("a", "later", "20270310T130000", "20270310T140000", ""),
        ];
        let now = dt("2027-03-10 09:41");
        let next = next_event(&list, now, Duration::hours(24), |_| true).unwrap();
        assert_eq!(next.event.uid, "soon");
        assert!(next_event(&list, now, Duration::minutes(10), |_| true).is_none());
    }

    #[test]
    fn the_next_event_excludes_one_starting_this_minute_and_includes_one_at_the_horizon() {
        let now = dt("2027-03-10 09:41");
        let list = vec![
            entry("a", "now", "20270310T094100", "20270310T100000", ""),
            entry("a", "edge", "20270310T095100", "20270310T100000", ""),
        ];
        let next = next_event(&list, now, Duration::minutes(10), |_| true).unwrap();
        assert_eq!(next.event.uid, "edge");
        let only_now = vec![entry("a", "now", "20270310T094100", "20270310T100000", "")];
        assert!(next_event(&only_now, now, Duration::hours(1), |_| true).is_none());
    }

    #[test]
    fn minutes_until_rounds_up() {
        let now = dt("2027-03-10 09:41");
        assert_eq!(minutes_until(dt("2027-03-10 10:00"), now), 19);
        assert_eq!(minutes_until(dt("2027-03-10 09:42"), now), 1);
        let secs = now + Duration::seconds(30);
        assert_eq!(minutes_until(secs, now), 1);
    }
}
