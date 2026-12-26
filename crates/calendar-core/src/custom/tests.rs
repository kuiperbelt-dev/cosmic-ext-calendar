//! Rules and dates written by hand. Thursday, March 11, 2027 is the second Thursday of its month; New
//! York's clocks go forward on March 14 and back on November 7.

use chrono::{NaiveDate, Weekday};
use chrono_tz::America::New_York;
use chrono_tz::Asia::Tokyo;

use super::*;

fn day(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, month, day).expect("a date")
}

fn custom(change: impl FnOnce(&mut Custom)) -> Custom {
    let mut c = Custom::weekly();
    change(&mut c);
    c
}

fn rule(c: &Custom, start: NaiveDate) -> Result<String, CustomError> {
    c.rule(start, New_York, false, Weekday::Mon)
}

/// Every second week on Tuesday and Thursday.
fn fortnight() -> Custom {
    custom(|c| {
        c.every = "2".into();
        c.days[1] = true;
    })
}

#[test]
fn each_unit_writes_its_rule() {
    let rows: [(Custom, &str); 8] = [
        (custom(|_| {}), "FREQ=WEEKLY"),
        (fortnight(), "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH"),
        (
            custom(|c| c.days = [true, true, true, false, true, false, false]),
            "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
        ),
        (
            custom(|c| {
                c.unit = Unit::Days;
                c.every = " 3 ".into();
            }),
            "FREQ=DAILY;INTERVAL=3",
        ),
        (custom(|c| c.unit = Unit::Months), "FREQ=MONTHLY"),
        (
            custom(|c| {
                c.unit = Unit::Months;
                c.month = MonthBy::Nth;
            }),
            "FREQ=MONTHLY;BYDAY=2TH",
        ),
        (
            custom(|c| {
                c.unit = Unit::Years;
                c.every = "2".into();
            }),
            "FREQ=YEARLY;INTERVAL=2",
        ),
        (
            custom(|c| {
                c.ends = Ends::After;
                c.times = "5".into();
            }),
            "FREQ=WEEKLY;COUNT=5",
        ),
    ];
    for (c, want) in rows {
        assert_eq!(rule(&c, day(3, 11)).as_deref(), Ok(want));
    }
}

#[test]
fn the_last_weekday_of_a_month_is_counted_from_its_end() {
    // March 25, 2027 is the fourth and last Thursday; April 29 the fifth, so it has no "nth".
    let mut c = custom(|c| {
        c.unit = Unit::Months;
        c.month = MonthBy::Last;
    });
    assert_eq!(
        rule(&c, day(3, 25)).as_deref(),
        Ok("FREQ=MONTHLY;BYDAY=-1TH")
    );
    assert_eq!(
        month_choices(day(3, 25)),
        [MonthBy::Day, MonthBy::Nth, MonthBy::Last]
    );
    assert_eq!(month_choices(day(4, 29)), [MonthBy::Day, MonthBy::Last]);
    assert_eq!(month_choices(day(3, 11)), [MonthBy::Day, MonthBy::Nth]);
    c.month = MonthBy::Nth;
    assert_eq!(
        rule(&c, day(4, 29)).as_deref(),
        Ok("FREQ=MONTHLY;BYDAY=-1TH")
    );
}

#[test]
fn an_end_date_counts_in_the_series_zone() {
    let mut c = custom(|c| c.ends = Ends::On);
    // March 11 in New York ends at 04:59:59 UTC the next day, March 18 (after the change) an hour earlier.
    for (until, want) in [
        ("2027-03-11", "FREQ=WEEKLY;UNTIL=20270312T045959Z"),
        ("2027-03-18", "FREQ=WEEKLY;UNTIL=20270319T035959Z"),
        ("2027-11-11", "FREQ=WEEKLY;UNTIL=20271112T045959Z"),
    ] {
        c.until = Some(until.into());
        assert_eq!(rule(&c, day(3, 11)).as_deref(), Ok(want));
    }
    c.until = Some("2027-03-18".into());
    assert_eq!(
        c.rule(day(3, 11), Tokyo, false, Weekday::Mon).as_deref(),
        Ok("FREQ=WEEKLY;UNTIL=20270318T145959Z")
    );
    assert_eq!(
        c.rule(day(3, 11), New_York, true, Weekday::Mon).as_deref(),
        Ok("FREQ=WEEKLY;UNTIL=20270318")
    );
    // Leap day.
    c.until = Some("2028-02-29".into());
    assert_eq!(
        rule(&c, day(3, 11)).as_deref(),
        Ok("FREQ=WEEKLY;UNTIL=20280301T045959Z")
    );
}

#[test]
fn weeks_start_where_the_person_says_only_when_it_matters() {
    let sunday = |c: &Custom| c.rule(day(3, 11), New_York, false, Weekday::Sun).unwrap();
    assert_eq!(
        sunday(&fortnight()),
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;WKST=SU"
    );
    assert_eq!(
        sunday(&custom(|c| c.days[1] = true)),
        "FREQ=WEEKLY;BYDAY=TU,TH"
    );
    let mut stored = fortnight();
    stored.week_start = Some(Weekday::Sat);
    assert_eq!(
        sunday(&stored),
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;WKST=SA"
    );
}

#[test]
fn what_cannot_be_a_rule_is_named() {
    for (c, want) in [
        (custom(|c| c.every = "0".into()), CustomError::Every),
        (custom(|c| c.every = "1000".into()), CustomError::Every),
        (
            custom(|c| {
                c.ends = Ends::After;
                c.times = String::new();
            }),
            CustomError::Times,
        ),
        (
            custom(|c| {
                c.ends = Ends::On;
                c.until = Some("soon".into());
            }),
            CustomError::Until,
        ),
        (
            custom(|c| {
                c.ends = Ends::On;
                c.until = Some("2027-03-10".into());
            }),
            CustomError::UntilBeforeStart,
        ),
    ] {
        assert_eq!(rule(&c, day(3, 11)), Err(want));
    }
}

#[test]
fn every_rule_it_writes_reads_back_to_the_same_fields() {
    for (start, rule_text) in [
        (day(3, 11), "FREQ=WEEKLY"),
        (day(3, 11), "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;WKST=SU"),
        (day(3, 11), "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"),
        (day(3, 11), "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR,SA,SU"),
        (day(3, 11), "FREQ=DAILY"),
        (day(3, 11), "FREQ=DAILY;INTERVAL=3;COUNT=12"),
        (day(3, 11), "FREQ=MONTHLY;INTERVAL=2"),
        (day(3, 11), "FREQ=MONTHLY;BYDAY=2TH"),
        (day(3, 25), "FREQ=MONTHLY;BYDAY=-1TH"),
        (day(3, 31), "FREQ=MONTHLY"),
        (day(3, 11), "FREQ=YEARLY;INTERVAL=4"),
        (day(3, 11), "FREQ=WEEKLY;UNTIL=20270319T035959Z"),
    ] {
        let c = Custom::read(rule_text, start, New_York).expect(rule_text);
        let written = rule(&c, start).unwrap();
        let again = Custom::read(&written, start, New_York).expect(&written);
        assert_eq!(again.unit, c.unit, "{rule_text}");
        // A week of every day is written as it is shown, by days.
        if rule_text != "FREQ=DAILY" {
            assert_eq!(again, c, "{rule_text} then {written}");
        }
    }
}

#[test]
fn another_apps_rule_that_the_fields_cannot_say_is_not_read() {
    for rule_text in [
        // A weekly rule without the start's day, another day of the month, another weekday, the fifth.
        "FREQ=WEEKLY;BYDAY=TU",
        "FREQ=MONTHLY;BYMONTHDAY=15",
        "FREQ=MONTHLY;BYMONTHDAY=-1",
        "FREQ=MONTHLY;BYDAY=3TH",
        "FREQ=MONTHLY;BYDAY=2FR",
        "FREQ=MONTHLY;BYDAY=-1TH",
        "FREQ=YEARLY;BYDAY=2SU;BYMONTH=5",
        "FREQ=HOURLY",
        "FREQ=DAILY;BYHOUR=9",
        "FREQ=DAILY;INTERVAL=5000",
    ] {
        assert_eq!(
            Custom::read(rule_text, day(3, 11), New_York),
            None,
            "{rule_text}"
        );
    }
}

#[test]
fn an_end_read_from_another_app_is_the_day_in_the_series_zone() {
    let c = Custom::read("FREQ=WEEKLY;UNTIL=20270319T035959Z", day(3, 11), New_York).unwrap();
    assert_eq!((c.ends, c.until.as_deref()), (Ends::On, Some("2027-03-18")));
    let c = Custom::read("FREQ=WEEKLY;UNTIL=20270318T150000Z", day(3, 11), Tokyo).unwrap();
    assert_eq!(c.until.as_deref(), Some("2027-03-19"));
}

#[test]
fn a_moved_start_takes_the_weekdays_with_it() {
    let mut c = fortnight();
    // Thursday to Friday: Tuesday and Thursday become Wednesday and Friday.
    c.follow(day(3, 11), day(3, 12));
    assert_eq!(
        rule(&c, day(3, 12)).as_deref(),
        Ok("FREQ=WEEKLY;INTERVAL=2;BYDAY=WE,FR")
    );
    let mut c = custom(|c| {
        c.unit = Unit::Months;
        c.month = MonthBy::Nth;
    });
    c.follow(day(3, 11), day(4, 29));
    assert_eq!(c.month, MonthBy::Last);
    c.follow(day(4, 29), day(3, 11));
    assert_eq!(c.month, MonthBy::Day);
}

#[test]
fn the_start_days_own_toggle_does_not_switch_off() {
    // March 10, 2027 is a Wednesday.
    let start = day(3, 10);
    let mut c = Custom::weekly();
    c.toggle(2, start);
    assert_eq!(c.days, [false; 7]);
    c.toggle(4, start);
    assert_eq!(c.days, [false, false, false, false, true, false, false]);
    c.toggle(4, start);
    c.toggle(7, start);
    assert_eq!(c.days, [false; 7]);
}

#[test]
fn an_end_nobody_chose_is_the_day_of_a_later_occurrence() {
    let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let last = |unit, every: &str, month, days: &[usize], start: NaiveDate| {
        let mut c = Custom::weekly();
        c.unit = unit;
        c.every = every.into();
        c.month = month;
        for d in days {
            c.days[*d] = true;
        }
        c.last_day(start, Weekday::Mon)
    };
    // March 10, 2027 is the second Wednesday of its month.
    let start = day(3, 10);
    let by_day = MonthBy::Day;
    assert_eq!(last(Unit::Days, "1", by_day, &[], start), "2027-03-19");
    assert_eq!(last(Unit::Weeks, "1", by_day, &[], start), "2027-05-12");
    // Wednesdays and Thursdays of every second week.
    assert_eq!(last(Unit::Weeks, "2", by_day, &[3], start), "2027-05-06");
    assert_eq!(last(Unit::Months, "1", by_day, &[], start), "2028-02-10");
    assert_eq!(
        last(Unit::Months, "1", MonthBy::Nth, &[], start),
        "2028-02-09"
    );
    assert_eq!(last(Unit::Years, "1", by_day, &[], start), "2031-03-10");
    // Only months with a 31st count, and only leap years have February 29.
    let end_of_month = date(2027, 1, 31);
    assert_eq!(
        last(Unit::Months, "1", by_day, &[], end_of_month),
        "2028-08-31"
    );
    let leap = date(2028, 2, 29);
    assert_eq!(last(Unit::Years, "1", by_day, &[], leap), "2044-02-29");
    // Nothing to count while the number cannot be read.
    assert_eq!(last(Unit::Days, "", by_day, &[], start), "2027-03-10");
}

#[test]
fn a_chosen_end_stays_when_the_rule_changes() {
    let start = day(3, 10);
    let mut c = Custom::weekly();
    c.ends = Ends::On;
    assert_eq!(
        rule(&c, start),
        Ok("FREQ=WEEKLY;UNTIL=20270513T035959Z".into())
    );
    c.until = Some("2027-03-11".into());
    c.unit = Unit::Months;
    assert_eq!(c.last_day(start, Weekday::Mon), "2027-03-11");
}

#[test]
fn a_rule_without_a_week_start_counts_weeks_from_monday() {
    // Sunday March 7, 2027: every second week on Sunday and Monday, as another app writes it.
    let c = Custom::read("FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO", day(3, 7), New_York).unwrap();
    assert_eq!(c.week_start, Some(Weekday::Mon));
    let written = c.rule(day(3, 7), New_York, false, Weekday::Sun).unwrap();
    assert!(!written.contains("WKST"), "{written}");
    // A new rule takes the person's.
    let mut new = Custom::weekly();
    new.every = "2".into();
    new.days[0] = true;
    let written = new.rule(day(3, 7), New_York, false, Weekday::Sun).unwrap();
    assert!(written.ends_with(";WKST=SU"), "{written}");
}

#[test]
fn the_choice_moves_with_the_dates_it_is_shown_in() {
    let mut c = Custom::weekly();
    c.days = [true, false, false, false, false, false, true];
    c.until = Some("2027-03-31".into());
    let later = c.clone().shifted(1);
    assert_eq!(later.days, [true, true, false, false, false, false, false]);
    assert_eq!(later.until.as_deref(), Some("2027-04-01"));
    assert_eq!(later.shifted(-1), c);
}

#[test]
fn two_rules_are_not_read() {
    let two = "FREQ=DAILY\nFREQ=WEEKLY";
    assert_eq!(Custom::read(two, day(3, 10), New_York), None);
}
