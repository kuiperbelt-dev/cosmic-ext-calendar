use Weekday::{Tue, Wed};
use chrono::{NaiveDate, Weekday};
use chrono_tz::America::New_York;
use eds_calendar::Repeat;

use super::*;

fn day(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, month, day).expect("a date")
}

/// A rule of a series starting on Thursday, March 11, 2027: the second Thursday of the month.
fn thursday(rule: &str) -> Meaning {
    read(rule, day(3, 11), New_York)
}

fn forever(shape: Shape) -> Meaning {
    Meaning {
        shape,
        end: End::Never,
    }
}

#[test]
fn rules_that_mean_a_plain_row_select_it() {
    let rows = [
        // Google
        ("FREQ=WEEKLY;BYDAY=TH", Repeat::Weekly),
        ("FREQ=WEEKLY;WKST=SU;BYDAY=TH", Repeat::Weekly),
        // Outlook
        ("FREQ=WEEKLY;INTERVAL=1;BYDAY=TH;WKST=SU", Repeat::Weekly),
        ("FREQ=MONTHLY;BYMONTHDAY=11", Repeat::Monthly),
        ("FREQ=YEARLY;BYMONTH=3;BYMONTHDAY=11", Repeat::Yearly),
        (
            "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;INTERVAL=1;WKST=SU",
            Repeat::Weekdays,
        ),
        // Apple
        ("FREQ=YEARLY;INTERVAL=1", Repeat::Yearly),
        ("FREQ=DAILY;INTERVAL=1", Repeat::Daily),
        // Nextcloud
        ("FREQ=WEEKLY;BYDAY=FR,TH,WE,TU,MO", Repeat::Weekdays),
        ("FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=11", Repeat::Monthly),
        // Evolution
        ("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR", Repeat::Weekdays),
        ("freq=weekly;byday=th", Repeat::Weekly),
        ("FREQ=WEEKLY;BYDAY=SU,MO,TU,WE,TH,FR,SA", Repeat::Daily),
        ("FREQ=YEARLY;BYMONTH=3", Repeat::Yearly),
    ];
    for (rule, want) in rows {
        assert_eq!(row(&thursday(rule), day(3, 11)), Some(want), "{rule}");
    }
}

#[test]
fn a_rule_the_plain_rows_do_not_say_selects_none_of_them() {
    for rule in [
        "FREQ=WEEKLY;BYDAY=TU",
        "FREQ=WEEKLY;INTERVAL=2",
        "FREQ=MONTHLY;BYMONTHDAY=15",
        "FREQ=DAILY;COUNT=10",
        "FREQ=HOURLY",
    ] {
        assert_eq!(row(&thursday(rule), day(3, 11)), None, "{rule}");
    }
}

#[test]
fn an_extra_row_stands_for_a_rule_nothing_else_says() {
    // Tuesdays, on a series that began on a Wednesday.
    let own = "FREQ=WEEKLY;BYDAY=TU";
    let untouched = Repeat::from_rrule(Some(own));
    let c = choices(
        Some(own),
        &untouched,
        false,
        day(3, 10),
        day(3, 10),
        New_York,
    );
    assert_eq!(c.custom(), 7);
    assert_eq!(
        (c.own, c.selected),
        (Some(forever(Shape::Weeks(1, vec![Tue]))), 6)
    );
    // Another row is chosen: the extra row stays, to go back to.
    let c = choices(
        Some(own),
        &Repeat::Daily,
        false,
        day(3, 10),
        day(3, 10),
        New_York,
    );
    assert_eq!((c.own.is_some(), c.selected), (true, 1));
    let c = choices(
        Some(own),
        &untouched,
        true,
        day(3, 10),
        day(3, 10),
        New_York,
    );
    assert_eq!(c.selected, 7);
    let pick = |i| chosen(Some(own), i, day(3, 10), New_York);
    assert_eq!(pick(6), Some(Picked::Rule(untouched)));
    assert_eq!(pick(3), Some(Picked::Rule(Repeat::Weekly)));
    assert_eq!(pick(7), Some(Picked::Custom));
    assert_eq!(pick(8), None);
    assert_eq!(chosen(None, 6, day(3, 10), New_York), Some(Picked::Custom));
}

#[test]
fn a_rule_the_custom_fields_say_gets_no_row_of_its_own() {
    let own = "FREQ=WEEKLY;BYDAY=MO,WE";
    let stored = Repeat::from_rrule(Some(own));
    let c = choices(Some(own), &stored, true, day(3, 10), day(3, 10), New_York);
    assert_eq!((c.custom(), c.selected, c.own), (6, 6, None));
    assert_eq!(
        chosen(Some(own), 6, day(3, 10), New_York),
        Some(Picked::Custom)
    );
}

#[test]
fn the_row_that_means_the_stored_rule_gives_the_stored_rule() {
    let own = "FREQ=WEEKLY;WKST=SU;BYDAY=TH";
    let stored = Repeat::Other(own.into());
    let c = choices(Some(own), &stored, false, day(3, 11), day(3, 11), New_York);
    assert_eq!((c.custom(), c.selected, c.own), (6, 3, None));
    assert_eq!(
        chosen(Some(own), 3, day(3, 11), New_York),
        Some(Picked::Rule(stored))
    );
    assert_eq!(
        chosen(Some(own), 0, day(3, 11), New_York),
        Some(Picked::Rule(Repeat::Never))
    );
}

#[test]
fn the_rows_follow_the_date_as_saving_does() {
    // Thursday to Friday: still the Weekly row.
    let own = "FREQ=WEEKLY;BYDAY=TH";
    let c = choices(
        Some(own),
        &Repeat::Other(own.into()),
        false,
        day(3, 11),
        day(3, 12),
        New_York,
    );
    assert_eq!((c.own, c.selected), (None, 3));
    // Tuesdays, moved a day on with the series, and the last day with them.
    let own = "FREQ=WEEKLY;BYDAY=TU;UNTIL=20270320";
    let c = choices(
        Some(own),
        &Repeat::Other(own.into()),
        false,
        day(3, 11),
        day(3, 12),
        New_York,
    );
    assert_eq!(
        c.own,
        Some(Meaning {
            shape: Shape::Weeks(1, vec![Wed]),
            end: End::Until(day(3, 21)),
        })
    );
}

#[test]
fn a_rule_reads_in_the_dates_it_is_shown_on() {
    use chrono::Weekday::{Fri, Mon, Sat, Sun, Thu, Tue, Wed};
    let start = NaiveDate::from_ymd_opt(2027, 3, 11).unwrap();
    let said = |rule, later| shown(read(rule, start, chrono_tz::UTC), later);
    // Shown a day before the series has it: Monday is Sunday, Thursday Wednesday.
    let out = said("FREQ=WEEKLY;BYDAY=MO,TH;UNTIL=20270318", 1);
    assert_eq!(out.shape, Shape::Weeks(1, vec![Wed, Sun]));
    assert_eq!(
        out.end,
        End::Until(NaiveDate::from_ymd_opt(2027, 3, 17).unwrap())
    );
    // And a day after.
    let out = said("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", -1);
    assert_eq!(out.shape, Shape::Weeks(1, vec![Tue, Wed, Thu, Fri, Sat]));
    assert_eq!(
        said("FREQ=WEEKLY;BYDAY=MO", 0).shape,
        Shape::Weeks(1, vec![Mon])
    );
    // Two rules are nothing a few words can say.
    assert_eq!(said("FREQ=DAILY\nFREQ=WEEKLY", 0).shape, Shape::Custom);
}
