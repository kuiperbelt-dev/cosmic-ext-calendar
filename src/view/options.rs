//! The editor's custom repeat and alert rows, and the words for an alert.

use calendar_core::alerts::{self, Row, Unit};
use calendar_core::custom::{self, Custom, Ends, MonthBy, UNITS};
use calendar_core::format::{parse_date, time_label};
use calendar_core::names::{weekday_long, weekday_short};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Weekday};
use chrono_tz::Tz;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, column, row, text};
use cosmic::{Element, theme};
use eds_calendar::alarm::{Action, Alarm, Trigger};

use crate::app::{AlertChoice, AlertMsg, App, CustomMsg, ENDS, Message, alert_list};
use crate::editing::{DateField, Editor};
use crate::fl;
use crate::view::editor::{date_button, date_text, dropdown_padding, labeled, labeled_under};
use crate::view::keys;

const NUMBER_W: f32 = 64.0;
const DAY_W: f32 = 48.0;

/// How long before the start, in words. An all-day event's mornings are named by their day.
pub fn before_words(before: Duration, all_day: bool, h24: bool) -> String {
    let minutes = before.num_minutes();
    let nine = NaiveTime::from_hms_opt(9, 0, 0).expect("nine");
    let morning = minutes + 9 * 60;
    if all_day && morning >= 0 && morning % (24 * 60) == 0 {
        let time = time_label(nine, h24);
        let days = morning / (24 * 60);
        return if days == 0 {
            fl!("alert-on-day", time = time)
        } else {
            fl!("alert-morning", when = ahead(morning), time = time)
        };
    }
    match minutes {
        0 => fl!("alert-at-start"),
        m if m < 0 => fl!("alert-after", count = (-m)),
        m => ahead(m),
    }
}

/// `minutes` before, in the largest unit that says it exactly.
fn ahead(minutes: i64) -> String {
    const DAY: i64 = 24 * 60;
    if minutes % (7 * DAY) == 0 {
        fl!("alert-weeks", count = (minutes / (7 * DAY)))
    } else if minutes % DAY == 0 {
        fl!("alert-days", count = (minutes / DAY))
    } else if minutes % 60 == 0 {
        fl!("alert-hours", count = (minutes / 60))
    } else {
        fl!("alert-minutes", count = minutes)
    }
}

/// An alarm in words, whatever its kind. `zone` is the shown one.
pub fn alarm_words(alarm: &Alarm, all_day: bool, h24: bool, zone: Tz) -> String {
    let when = match alarm.trigger {
        Trigger::Start(before) => before_words(before, all_day, h24),
        Trigger::End(before) => match before.num_minutes() {
            0 => fl!("alert-at-end"),
            m if m < 0 => fl!("alert-after-end", count = (-m)),
            m => fl!("alert-before-end", count = m),
        },
        Trigger::At(utc) => {
            let at = utc.and_utc().with_timezone(&zone).naive_local();
            let when = format!("{}, {}", date_text(at.date()), time_label(at.time(), h24));
            fl!("alert-at", when = when)
        }
    };
    let when = match alarm.action {
        Action::Display => when,
        Action::Email => fl!("alert-email", when = when),
        Action::Audio => fl!("alert-sound", when = when),
        Action::Other => fl!("alert-other", when = when),
    };
    if alarm.repeats {
        fl!("alert-repeats", when = when)
    } else {
        when
    }
}

fn list<'a>(
    names: Vec<String>,
    at: usize,
    pick: impl Fn(usize) -> Message + Send + Sync + 'static,
) -> Element<'a, Message> {
    let dropdown = widget::dropdown(names, Some(at), pick).padding(dropdown_padding());
    keys::escape_closes_list(dropdown, Message::ListClosed)
}

fn number<'a>(value: &'a str, typed: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    widget::text_input("", value)
        .on_input(typed)
        .on_submit(|_| Message::SaveForm)
        .width(Length::Fixed(NUMBER_W))
        .into()
}

fn line<'a>(parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    row::with_children(parts)
        .spacing(theme::spacing().space_xs)
        .align_y(Alignment::Center)
        .into()
}

/// The three rows of a custom repeat for a series starting on `start` in its own zone. Weekdays and the
/// last day are in the shown dates. The middle one keeps its
/// place when the unit has nothing to choose.
pub fn custom_rows<'a>(
    app: &'a App,
    ed: &'a Editor,
    c: &'a Custom,
    start: NaiveDate,
) -> Element<'a, Message> {
    let sp = theme::spacing();
    let msg = |m: CustomMsg| Message::FormCustom(m);
    let shown = start - Duration::days(ed.later());
    let count = count_of(&c.every);
    let units = vec![
        fl!("every-days", count = count),
        fl!("every-weeks", count = count),
        fl!("every-months", count = count),
        fl!("every-years", count = count),
    ];
    let unit = UNITS.iter().position(|u| *u == c.unit).unwrap_or(0);
    let every = labeled_under(
        fl!("editor-every"),
        line(vec![
            number(&c.every, move |t| msg(CustomMsg::Every(t))),
            list(units, unit, move |i| msg(CustomMsg::Unit(i))),
        ]),
    );
    let on: Element<'a, Message> = match c.unit {
        custom::Unit::Weeks => {
            let own = shown.weekday().num_days_from_monday() as usize;
            let mut day = app.model.week_start;
            let mut toggles = Vec::with_capacity(7);
            for _ in 0..7 {
                let i = day.num_days_from_monday() as usize;
                toggles.push(day_toggle(day, c.days[i] || i == own));
                day = day.succ();
            }
            labeled_under(
                fl!("editor-on"),
                row::with_children(toggles).spacing(sp.space_xxxs),
            )
        }
        custom::Unit::Months => {
            let choices = custom::month_choices(start);
            let weekday = weekday_long(start.weekday());
            let names = choices
                .iter()
                .map(|m| match m {
                    MonthBy::Day => fl!("month-on-day", day = start.day().to_string()),
                    MonthBy::Nth => fl!(
                        "month-on-nth",
                        nth = super::repeat::position(custom::position(start)),
                        day = weekday.clone()
                    ),
                    MonthBy::Last => fl!(
                        "month-on-nth",
                        nth = super::repeat::position(-1),
                        day = weekday.clone()
                    ),
                })
                .collect();
            let at = choices.iter().position(|m| *m == c.month).unwrap_or(0);
            labeled_under(
                fl!("editor-on"),
                list(names, at, move |i| msg(CustomMsg::Month(i))),
            )
        }
        custom::Unit::Days | custom::Unit::Years => widget::space::vertical()
            .height(Length::Fixed(f32::from(sp.space_l)))
            .into(),
    };
    let names = vec![fl!("ends-never"), fl!("ends-on"), fl!("ends-after")];
    let at = ENDS.iter().position(|e| *e == c.ends).unwrap_or(0);
    let mut ends = vec![list(names, at, move |i| msg(CustomMsg::Ends(i)))];
    match c.ends {
        Ends::Never => {}
        Ends::On => {
            let until = c.last_day(shown, ed.form.week_start);
            let words = parse_date(&until).map_or_else(|| until.clone(), date_text);
            ends.push(date_button(app, ed, DateField::Until, words));
        }
        Ends::After => {
            ends.push(number(&c.times, move |t| msg(CustomMsg::Times(t))));
            ends.push(text::body(fl!("ends-times")).into());
        }
    }
    column::with_children(vec![
        every,
        on,
        labeled_under(fl!("editor-stops"), line(ends)),
    ])
    .spacing(sp.space_xs)
    .into()
}

fn day_toggle<'a>(day: Weekday, on: bool) -> Element<'a, Message> {
    let at = day.num_days_from_monday() as usize;
    let words = text::body(weekday_short(day));
    let face = widget::container(words)
        .center_x(Length::Fixed(DAY_W))
        .center_y(Length::Fixed(f32::from(theme::spacing().space_l)));
    let toggle = button::custom(face).padding(0).selected(on).class(if on {
        theme::Button::Suggested
    } else {
        theme::Button::Standard
    });
    toggle
        .on_press(Message::FormCustom(CustomMsg::Day(at)))
        .into()
}

/// The number a unit is worded for: what is typed, or many while it cannot be read.
fn count_of(typed: &str) -> u32 {
    typed.trim().parse().unwrap_or(2)
}

fn units_names(all_day: bool, h24: bool, count: u32) -> Vec<String> {
    let nine = NaiveTime::from_hms_opt(9, 0, 0).expect("nine");
    alerts::units(all_day)
        .iter()
        .map(|u| match (u, all_day) {
            (Unit::Minutes, _) => fl!("unit-minutes-before", count = count),
            (Unit::Hours, _) => fl!("unit-hours-before", count = count),
            (Unit::Days, false) => fl!("unit-days-before", count = count),
            (Unit::Weeks, false) => fl!("unit-weeks-before", count = count),
            (Unit::Days, true) => fl!(
                "unit-days-morning",
                count = count,
                time = time_label(nine, h24)
            ),
            (Unit::Weeks, true) => fl!(
                "unit-weeks-morning",
                count = count,
                time = time_label(nine, h24)
            ),
        })
        .collect()
}

/// The alert rows: one for each alert, or one saying none, then the stored alarms that are not edited.
pub fn alert_rows<'a>(app: &'a App, ed: &'a Editor) -> Element<'a, Message> {
    let sp = theme::spacing();
    let f = &ed.form;
    let kept: Vec<&Alarm> = ed.entry.as_ref().map_or_else(Vec::new, |e| {
        e.event
            .alarms
            .iter()
            .filter(|a| a.editable().is_none())
            .collect()
    });
    let mut rows = column::with_capacity(alerts::MOST + 1).spacing(sp.space_xs);
    let shown = f.alerts.len().max(1);
    for at in 0..shown {
        let one = f.alerts.get(at);
        let (choices, selected) = alert_list(one, f.all_day);
        let names = choices
            .iter()
            .map(|c| match c {
                AlertChoice::None => fl!("alert-none"),
                AlertChoice::Custom => fl!("repeat-custom-row"),
                AlertChoice::Offered(d) | AlertChoice::Stored(d) => {
                    before_words(*d, f.all_day, f.h24)
                }
            })
            .collect();
        let mut parts = vec![list(names, selected, move |i| {
            Message::FormAlert(AlertMsg::Pick(at, i))
        })];
        let mut typed = None;
        if let Some(Row::Typed { number: n, unit }) = one {
            let units = alerts::units(f.all_day);
            let u = units.iter().position(|x| x == unit).unwrap_or(0);
            typed = Some(line(vec![
                number(n, move |t| Message::FormAlert(AlertMsg::Number(at, t))),
                list(units_names(f.all_day, f.h24, count_of(n)), u, move |i| {
                    Message::FormAlert(AlertMsg::Unit(at, i))
                }),
            ]));
        }
        let more =
            at + 1 == shown && !f.alerts.is_empty() && f.alerts.len() + kept.len() < alerts::MOST;
        if more {
            parts.push(
                button::text(fl!("editor-alert-add"))
                    .on_press(Message::FormAlert(AlertMsg::Add))
                    .into(),
            );
        }
        let label = if at == 0 {
            fl!("editor-alert")
        } else {
            String::new()
        };
        rows = rows.push(labeled(label, line(parts)));
        // A typed number has its own line under its list.
        if let Some(typed) = typed {
            rows = rows.push(labeled(String::new(), typed));
        }
    }
    for (n, alarm) in kept.into_iter().enumerate() {
        let label = if n == 0 && f.alerts.is_empty() {
            fl!("editor-alert")
        } else {
            String::new()
        };
        let words = alarm_words(alarm, f.all_day, f.h24, app.model.zone);
        rows = rows.push(labeled(label, text::body(words)));
    }
    rows.into()
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDateTime;
    use chrono_tz::America::New_York;

    use super::*;

    /// Fluent puts isolation marks around what it fills in.
    fn plain(s: String) -> String {
        s.replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn alert_times_are_named_in_words() {
        for (minutes, words) in [
            (0, "At start"),
            (1, "1 minute before"),
            (10, "10 minutes before"),
            (60, "1 hour before"),
            (90, "90 minutes before"),
            (1440, "1 day before"),
            (2880, "2 days before"),
            (10080, "1 week before"),
            (-15, "15 minutes after the start"),
            // Nine hours either way is a morning only for an all-day event.
            (900, "15 hours before"),
        ] {
            let got = before_words(Duration::minutes(minutes), false, true);
            assert_eq!(plain(got), words, "{minutes}");
        }
        for (minutes, words) in [
            (-540, "On the day at 09:00"),
            (900, "1 day before at 09:00"),
            (9540, "1 week before at 09:00"),
            (1440, "1 day before"),
        ] {
            let got = before_words(Duration::minutes(minutes), true, true);
            assert_eq!(plain(got), words, "{minutes}");
        }
    }

    #[test]
    fn a_unit_follows_the_number_typed_before_it() {
        let words = |typed, all_day| {
            let names = units_names(all_day, true, count_of(typed));
            names.into_iter().map(plain).collect::<Vec<_>>()
        };
        assert_eq!(words("1", false)[2], "day before");
        assert_eq!(words(" 1 ", false)[0], "minute before");
        assert_eq!(words("2", false)[3], "weeks before");
        assert_eq!(words("0", false)[1], "hours before");
        assert_eq!(words("", false)[0], "minutes before");
        assert_eq!(
            words("1", true),
            ["day before at 09:00", "week before at 09:00"]
        );
    }

    #[test]
    fn other_alarms_say_what_they_are() {
        let at = NaiveDateTime::parse_from_str("2027-03-10 14:00", "%Y-%m-%d %H:%M").unwrap();
        for (action, trigger, repeats, words) in [
            (
                Action::Email,
                Trigger::Start(Duration::minutes(30)),
                false,
                "30 minutes before, by email",
            ),
            (
                Action::Audio,
                Trigger::Start(Duration::hours(1)),
                true,
                "1 hour before, with sound, repeating",
            ),
            (
                Action::Display,
                Trigger::End(Duration::minutes(5)),
                false,
                "5 minutes before the end",
            ),
            (
                Action::Display,
                Trigger::At(at),
                false,
                "At Wed, Mar 10, 2027, 09:00",
            ),
        ] {
            let alarm = Alarm {
                action,
                trigger,
                repeats,
            };
            assert_eq!(plain(alarm_words(&alarm, false, true, New_York)), words);
        }
    }
}
