//! The words for a repeat rule, the same wherever one is named.

use calendar_core::names::{month_short, weekday_long, weekday_short};
use calendar_core::repeat::{End, Meaning, PLAIN, Shape, read, row};
use chrono::{Datelike, NaiveDate, Weekday};
use chrono_tz::Tz;
use eds_calendar::Repeat;

use crate::fl;

/// The names of the plain rows, in the order of `PLAIN`, for a series starting on `start`.
pub fn plain_names(start: NaiveDate) -> Vec<String> {
    PLAIN
        .iter()
        .map(|r| match r {
            Repeat::Daily => fl!("repeat-daily"),
            Repeat::Weekdays => fl!("repeat-weekdays"),
            Repeat::Weekly => fl!("repeat-weekly", day = weekday_long(start.weekday())),
            Repeat::Monthly => fl!("repeat-monthly"),
            Repeat::Yearly => fl!("repeat-yearly"),
            _ => fl!("repeat-never"),
        })
        .collect()
}

/// The words for the dropdown's row of a stored rule that nothing else says.
pub fn own_words(meaning: &Meaning, rule: &str, start: NaiveDate) -> String {
    if meaning.shape != Shape::Custom {
        return words(meaning, start);
    }
    other(rule)
}

/// A rule too particular for a few words, by how often it comes.
fn other(rule: &str) -> String {
    if rule.contains('\n') {
        return fl!("repeat-other");
    }
    let upper = rule.to_ascii_uppercase();
    match upper.split(';').find_map(|p| p.strip_prefix("FREQ=")) {
        Some("DAILY") => fl!("repeat-other-daily"),
        Some("WEEKLY") => fl!("repeat-other-weekly"),
        Some("MONTHLY") => fl!("repeat-other-monthly"),
        Some("YEARLY") => fl!("repeat-other-yearly"),
        _ => fl!("repeat-custom"),
    }
}

/// What `rule` says of a series starting on `start` in the zone `tz`.
pub fn say(rule: &str, start: NaiveDate, tz: Tz) -> String {
    own_words(&read(rule, start, tz), rule, start)
}

/// What a repeating event's own rule says, in the dates it is shown on, the event being shown on `day`;
/// None for a moved instance, which has no rule.
pub fn of(event: &eds_calendar::Event, day: NaiveDate) -> Option<String> {
    let rule = event.series_rule.as_deref()?;
    let meaning = read(rule, event.start.date(), event.tz);
    let later = (event.start.date() - day).num_days();
    Some(own_words(
        &calendar_core::repeat::shown(meaning, later),
        rule,
        day,
    ))
}

/// A date with its year, such as "Mar 11, 2026".
pub fn dated(day: NaiveDate) -> String {
    fl!(
        "repeat-date",
        month = month_short(day.month()),
        day = day.day(),
        year = day.year().to_string()
    )
}

/// The words for a rule's meaning: a plain row's name where one says it.
pub fn words(meaning: &Meaning, start: NaiveDate) -> String {
    if let Some(row) = row(meaning, start)
        && let Some(at) = PLAIN.iter().position(|p| *p == row)
    {
        return plain_names(start).swap_remove(at);
    }
    let ended = meaning.end != End::Never;
    let what = match &meaning.shape {
        // Before an end, a weekly one goes by one word.
        Shape::Weeks(1, days) if ended && days.as_slice() == [start.weekday()] => {
            fl!("repeat-short-weekly")
        }
        Shape::Days(1) => fl!("repeat-daily"),
        Shape::Days(n) => fl!("repeat-every-days", count = n.to_owned()),
        Shape::Weekdays => fl!("repeat-weekdays"),
        Shape::Weeks(1, days) => fl!("repeat-weekly", day = day_names(days)),
        Shape::Weeks(n, days) => {
            fl!(
                "repeat-every-weeks",
                count = n.to_owned(),
                days = day_names(days)
            )
        }
        Shape::Months(1) => fl!("repeat-monthly"),
        Shape::Months(n) => fl!("repeat-every-months", count = n.to_owned()),
        Shape::MonthDay(1, -1) => fl!("repeat-month-last"),
        Shape::MonthDay(n, -1) => fl!("repeat-every-months-last", count = n.to_owned()),
        Shape::MonthDay(1, d) => fl!("repeat-month-day", day = d.to_string()),
        Shape::MonthDay(n, d) => {
            fl!(
                "repeat-every-months-day",
                count = n.to_owned(),
                day = d.to_string()
            )
        }
        Shape::MonthWeekday(1, nth, d) => {
            fl!(
                "repeat-month-nth",
                nth = position(*nth),
                day = weekday_long(*d)
            )
        }
        Shape::MonthWeekday(n, nth, d) => fl!(
            "repeat-every-months-nth",
            count = n.to_owned(),
            nth = position(*nth),
            day = weekday_long(*d)
        ),
        Shape::Years(1) => fl!("repeat-yearly"),
        Shape::Years(n) => fl!("repeat-every-years", count = n.to_owned()),
        Shape::Custom => return fl!("repeat-custom"),
    };
    match meaning.end {
        End::Never => what,
        End::Times(n) => fl!("repeat-times", rule = what, count = n),
        End::Until(last) => {
            // The year is said when it is not the start's.
            let month = month_short(last.month());
            let date = if last.year() == start.year() {
                fl!("repeat-day-month", month = month, day = last.day())
            } else {
                dated(last)
            };
            fl!("repeat-until", rule = what, date = date)
        }
    }
}

/// One day by its full name, more by their short ones.
fn day_names(days: &[Weekday]) -> String {
    match days {
        [one] => weekday_long(*one),
        _ => {
            let mut names: Vec<String> = days.iter().map(|d| weekday_short(*d)).collect();
            let last = names.pop().unwrap_or_default();
            fl!("repeat-and", first = names.join(", "), last = last)
        }
    }
}

pub fn position(nth: i32) -> String {
    match nth {
        1 => fl!("repeat-first"),
        2 => fl!("repeat-second"),
        3 => fl!("repeat-third"),
        4 => fl!("repeat-fourth"),
        5 => fl!("repeat-fifth"),
        _ => fl!("repeat-last"),
    }
}

#[cfg(test)]
mod tests {
    use chrono_tz::America::New_York;

    use super::*;

    #[test]
    fn rules_are_named_in_words() {
        // Thursday, March 11, 2027.
        let start = NaiveDate::from_ymd_opt(2027, 3, 11).unwrap();
        for (rule, words) in [
            ("FREQ=WEEKLY;WKST=SU;BYDAY=TH", "Weekly on Thursday"),
            ("FREQ=WEEKLY;BYDAY=WE,MO", "Weekly on Mon and Wed"),
            ("FREQ=WEEKLY;BYDAY=TU", "Weekly on Tuesday"),
            (
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=TH",
                "Every 2 weeks on Thursday",
            ),
            (
                "FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2",
                "Monthly on the second Tuesday",
            ),
            ("FREQ=MONTHLY;BYDAY=-1FR", "Monthly on the last Friday"),
            ("FREQ=MONTHLY;BYMONTHDAY=15", "Monthly on day 15"),
            ("FREQ=MONTHLY;BYMONTHDAY=-1", "Monthly on the last day"),
            ("FREQ=MONTHLY;INTERVAL=3", "Every 3 months"),
            ("FREQ=DAILY;INTERVAL=2", "Every 2 days"),
            ("FREQ=WEEKLY;UNTIL=20270207", "Weekly until Feb 7"),
            ("FREQ=WEEKLY;UNTIL=20280207", "Weekly until Feb 7, 2028"),
            (
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;UNTIL=20270603",
                "Every 2 weeks on Tue and Thu until Jun 3",
            ),
            ("FREQ=WEEKLY;BYDAY=MO,WE,FR", "Weekly on Mon, Wed and Fri"),
            ("FREQ=YEARLY;BYDAY=2SU;BYMONTH=5", "Other yearly repeat"),
            ("FREQ=DAILY;COUNT=10", "Daily, 10 times"),
            ("FREQ=MONTHLY;COUNT=1", "Monthly, once"),
            (
                "FREQ=WEEKLY;BYDAY=MO,WE;COUNT=4",
                "Weekly on Mon and Wed, 4 times",
            ),
            ("FREQ=DAILY;BYHOUR=9", "Other daily repeat"),
        ] {
            let said = say(rule, start, New_York).replace(['\u{2068}', '\u{2069}'], "");
            assert_eq!(said, words, "{rule}");
        }
    }
}
