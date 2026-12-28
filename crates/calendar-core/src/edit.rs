//! Creating, editing and moving events: the editor's form, and the arithmetic of dragging.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use chrono_tz::Tz;
use eds_calendar::ical::to_utc;
use eds_calendar::{Draft, Repeat};

use crate::alerts;
use crate::custom::{Custom, CustomError};
use crate::format::{field_time, parse_date, parse_time};
use crate::model::Entry;

/// Why a form cannot be saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormError {
    StartDate,
    StartTime,
    EndDate,
    EndTime,
    EndBeforeStart,
    Repeat(CustomError),
    Alert,
}

/// What the editor shows and the user types. Times are in the shown time zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub title: String,
    pub location: String,
    pub notes: String,
    /// The calendar's source UID.
    pub calendar: String,
    pub all_day: bool,
    pub start_date: String,
    pub start_time: String,
    /// For an all-day event this is the last day, not the day after.
    pub end_date: String,
    pub end_time: String,
    pub repeat: Repeat,
    /// The custom repeat's fields, while it is the chosen row.
    pub custom: Option<Custom>,
    /// The fields that say the stored rule as it was opened.
    pub custom_was: Option<Custom>,
    /// The repeat the event was opened with.
    pub repeat_was: Repeat,
    /// The series' zone and how many days its stored date is after the shown one; None for a new event,
    /// which is written in the shown zone.
    pub series: Option<(Tz, i64)>,
    /// The person's first day of a week.
    pub week_start: Weekday,
    pub alerts: Vec<alerts::Row>,
    /// The alert times the event was opened with.
    pub alerts_was: Vec<Duration>,
    /// The alert a new event was given. It is there while the event has a time, and All day takes it off.
    pub offered: Option<Duration>,
    /// The rows as they were before All day was last switched, and what the switch made of them.
    pub alerts_switched: Option<(Vec<alerts::Row>, Vec<alerts::Row>)>,
    pub h24: bool,
}

pub const DEFAULT_LENGTH: Duration = Duration::hours(1);

impl Form {
    /// A new event starting at `start`, one hour long.
    pub fn new_at(start: NaiveDateTime, calendar: String, h24: bool) -> Form {
        Form::new_span(start, start + DEFAULT_LENGTH, calendar, h24)
    }

    /// A new event from `start` to `end`.
    pub fn new_span(start: NaiveDateTime, end: NaiveDateTime, calendar: String, h24: bool) -> Form {
        Form {
            title: String::new(),
            location: String::new(),
            notes: String::new(),
            calendar,
            all_day: false,
            start_date: start.date().to_string(),
            start_time: field_time(start.time(), h24),
            end_date: end.date().to_string(),
            end_time: field_time(end.time(), h24),
            repeat: Repeat::Never,
            custom: None,
            custom_was: None,
            repeat_was: Repeat::Never,
            series: None,
            week_start: Weekday::Mon,
            alerts: Vec::new(),
            alerts_was: Vec::new(),
            offered: None,
            alerts_switched: None,
            h24,
        }
    }

    /// A form with an existing occurrence's values.
    pub fn from_entry(e: &Entry, h24: bool) -> Form {
        let repeat = match (&e.event.series_rule, e.event.repeats) {
            (Some(r), _) => Repeat::from_rrule(Some(r)),
            // A moved instance has no rule of its own; the series' rule is left alone.
            (None, true) => Repeat::Unchanged,
            (None, false) => Repeat::Never,
        };
        let day = e.event.start.date();
        let rule = e.event.series_rule.as_deref();
        // The fields are in the shown dates.
        let later = (day - e.start.date()).num_days();
        let custom_was = rule
            .and_then(|r| Custom::read(r, day, e.event.tz))
            .map(|c| c.shifted(-later));
        // A rule one of the dropdown's plain rows says is shown by that row.
        let plain = rule.is_some_and(|r| {
            crate::repeat::row(&crate::repeat::read(r, day, e.event.tz), day).is_some()
        });
        let custom = custom_was.clone().filter(|_| !plain);
        let alerts = eds_calendar::alarm::editable(&e.event.alarms);
        let (end_date, end_time) = if e.event.all_day {
            (e.last, NaiveTime::MIN)
        } else {
            (e.end.date(), e.end.time())
        };
        Form {
            title: e.event.summary.clone(),
            location: e.event.location.clone(),
            notes: e.event.description.clone(),
            calendar: e.key.source.clone(),
            all_day: e.event.all_day,
            start_date: e.start.date().to_string(),
            start_time: field_time(e.start.time(), h24),
            end_date: end_date.to_string(),
            end_time: field_time(end_time, h24),
            repeat: repeat.clone(),
            custom,
            custom_was,
            repeat_was: repeat,
            series: Some((e.event.tz, later)),
            week_start: Weekday::Mon,
            alerts: alerts
                .iter()
                .map(|d| alerts::Row::of(*d, e.event.all_day))
                .collect(),
            alerts_was: alerts,
            offered: None,
            alerts_switched: None,
            h24,
        }
    }

    /// The same words, time and alerts as a new event in `calendar`, on its own: it repeats no more.
    pub fn copy_in(self, calendar: String) -> Form {
        Form {
            calendar,
            repeat: Repeat::Never,
            repeat_was: Repeat::Never,
            custom: None,
            custom_was: None,
            series: None,
            alerts_was: Vec::new(),
            ..self
        }
    }

    /// Gives a new event the alert new events start with: a timed one has it, an all-day one none.
    pub fn offer_alert(&mut self, before: Option<Duration>) {
        self.offered = before;
        self.alerts_switched = None;
        self.alerts = match before {
            Some(before) if !self.all_day => vec![alerts::Row::of(before, false)],
            _ => Vec::new(),
        };
    }

    /// The first day the form names, when it reads.
    pub fn start_day(&self) -> Option<NaiveDate> {
        parse_date(&self.start_date)
    }

    /// The day the form starts on and, unless it is all day, the time; None while they do not read.
    pub fn start_parts(&self) -> Option<(NaiveDate, Option<NaiveTime>)> {
        let day = self.start_day()?;
        if self.all_day {
            return Some((day, None));
        }
        Some((day, Some(parse_time(&self.start_time)?)))
    }

    /// The draft to write, in `zone`.
    pub fn draft(&self, zone: Tz) -> Result<Draft, FormError> {
        let start_day = parse_date(&self.start_date).ok_or(FormError::StartDate)?;
        let end_day = parse_date(&self.end_date).ok_or(FormError::EndDate)?;
        let (start, end) = if self.all_day {
            if end_day < start_day {
                return Err(FormError::EndBeforeStart);
            }
            (
                start_day.and_time(NaiveTime::MIN),
                (end_day + Duration::days(1)).and_time(NaiveTime::MIN),
            )
        } else {
            let st = parse_time(&self.start_time).ok_or(FormError::StartTime)?;
            let et = parse_time(&self.end_time).ok_or(FormError::EndTime)?;
            let (s, e) = (start_day.and_time(st), end_day.and_time(et));
            if e < s {
                return Err(FormError::EndBeforeStart);
            }
            (s, e)
        };
        // Fields that say what is stored leave it as it is written there.
        let repeat = match &self.custom {
            Some(custom) if self.custom_was.as_ref().is_some_and(|was| was.same(custom)) => {
                self.repeat_was.clone()
            }
            Some(custom) => {
                let (tz, _) = self.series.unwrap_or((zone, 0));
                // The rule is in the series' dates, which another time of day can put on another day.
                let day = if self.all_day {
                    start_day
                } else {
                    to_utc(zone, start).with_timezone(&tz).date_naive()
                };
                let later = (day - start_day).num_days();
                Repeat::Other(
                    custom
                        .clone()
                        .shifted(later)
                        .rule(day, tz, self.all_day, self.week_start)
                        .map_err(FormError::Repeat)?,
                )
            }
            None => self.repeat.clone(),
        };
        // Two rules as stored are no rule to write back.
        let repeat = match &repeat {
            Repeat::Other(rule) if repeat == self.repeat_was && rule.contains('\n') => {
                Repeat::Unchanged
            }
            _ => repeat,
        };
        let times = alerts::times(&self.alerts, self.all_day).ok_or(FormError::Alert)?;
        let mut were = self.alerts_was.clone();
        were.sort_by(|a, b| b.cmp(a));
        were.dedup();
        Ok(Draft {
            summary: self.title.trim().to_string(),
            location: self.location.clone(),
            description: self.notes.clone(),
            all_day: self.all_day,
            start,
            end,
            zone,
            repeat,
            alarms: (times != were).then_some(times),
        })
    }

    /// Turns "all day" on or off, keeping the length sensible: an hour from the start when it goes off.
    pub fn set_all_day(&mut self, on: bool) {
        if on == self.all_day {
            return;
        }
        let before_switch = self.alerts.clone();
        self.all_day = on;
        // Switching back gives the rows back as they were.
        let offered = self.offered.map(|d| alerts::Row::of(d, false));
        self.alerts = match self.alerts_switched.take() {
            Some((before, after)) if after == self.alerts => before,
            // The alert it was offered is for a time of day: all day has none, and a time brings it.
            _ if on && offered.as_ref().is_some_and(|o| self.alerts == [o.clone()]) => Vec::new(),
            None if !on && self.alerts.is_empty() => offered.into_iter().collect(),
            _ => alerts::switched(&self.alerts, on),
        };
        self.alerts_switched = Some((before_switch, self.alerts.clone()));
        if !on
            && let (Some(d), Some(t)) = (parse_date(&self.start_date), parse_time(&self.start_time))
        {
            let end = d.and_time(t) + DEFAULT_LENGTH;
            if parse_date(&self.end_date).is_none_or(|e| e <= d) {
                self.end_date = end.date().to_string();
                self.end_time = field_time(end.time(), self.h24);
            }
        }
    }

    /// The start time is being typed into the form, which was `from` when the typing began. The end follows a
    /// whole time at once, with the length it had then; until one is there it stays as it was.
    pub fn typing_start(&mut self, from: &Form) {
        self.end_date.clone_from(&from.end_date);
        self.end_time.clone_from(&from.end_time);
        if time_is_complete(&self.start_time) {
            self.start_moved(from);
        }
    }

    /// Moves the end by as much as the start moved, so a changed start keeps the event's length.
    pub fn start_moved(&mut self, before: &Form) {
        if let (Some(from), Some(to)) = (before.start_day(), self.start_day())
            && from != to
        {
            // A stored series moves with its start; a new one keeps the days that were chosen.
            let series = self.series;
            for custom in [&mut self.custom, &mut self.custom_was]
                .into_iter()
                .flatten()
            {
                match series.filter(|_| self.repeat_was != Repeat::Never) {
                    Some((_, later)) => {
                        let later = Duration::days(later);
                        custom.follow(from + later, to + later);
                    }
                    None => custom.fit(to),
                }
            }
        }
        let (Some(s0), Some(s1), Some(e0)) = (
            span_start(before),
            span_start(self),
            parse_date(&before.end_date),
        ) else {
            return;
        };
        let end0 = if before.all_day {
            Some(e0.and_time(NaiveTime::MIN))
        } else {
            parse_time(&before.end_time).map(|t| e0.and_time(t))
        };
        let Some(end0) = end0 else { return };
        let end1 = end0 + (s1 - s0);
        self.end_date = end1.date().to_string();
        if !self.all_day {
            self.end_time = field_time(end1.time(), self.h24);
        }
    }
}

/// True when a typed time cannot be the beginning of another one: it says AM or PM, or has two digits of
/// minutes. "3" may still become "3pm", and "1" may become "15:00".
fn time_is_complete(text: &str) -> bool {
    if parse_time(text).is_none() {
        return false;
    }
    let t = text.trim().to_ascii_lowercase().replace('.', "");
    t.ends_with("am")
        || t.ends_with("pm")
        || t.split_once(':').is_some_and(|(_, m)| m.len() == 2)
        || (t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()))
}

fn span_start(f: &Form) -> Option<NaiveDateTime> {
    let d = parse_date(&f.start_date)?;
    let t = if f.all_day {
        NaiveTime::MIN
    } else {
        parse_time(&f.start_time)?
    };
    Some(d.and_time(t))
}

/// Minutes a dragged event snaps to.
pub const SNAP_MINUTES: i64 = 15;
/// Pointer travel, in pixels, before a press becomes a drag.
pub const DRAG_THRESHOLD: f32 = 4.0;

/// How far a pointer travel moved an event: whole columns sideways, minutes (in steps of
/// [`SNAP_MINUTES`]) up or down.
pub fn drag_shift(dx: f32, dy: f32, column_w: f32, hour_h: f32) -> (i64, i64) {
    let days = if column_w > 0.0 {
        (dx / column_w).round() as i64
    } else {
        0
    };
    let steps = (dy / hour_h * 60.0 / SNAP_MINUTES as f32).round() as i64;
    (days, steps * SNAP_MINUTES)
}

/// A timed event moved by `days` and `minutes`. It stays within the day it lands on: a move up or
/// down stops at midnight at either end, and a move across days keeps the time of day.
pub fn shifted(
    start: NaiveDateTime,
    end: NaiveDateTime,
    days: i64,
    minutes: i64,
) -> (NaiveDateTime, NaiveDateTime) {
    let length = (end - start).min(Duration::hours(24));
    let day = start.date() + Duration::days(days);
    let from_midnight = (start - start.date().and_time(NaiveTime::MIN)).num_minutes();
    let latest = (24 * 60 - length.num_minutes()).max(0);
    let at = (from_midnight + minutes).clamp(0, latest);
    let new_start = day.and_time(NaiveTime::MIN) + Duration::minutes(at);
    (new_start, new_start + length)
}

/// The new end after the bottom edge is dragged by `minutes`: no earlier than one step after the
/// start, and no later than the midnight that closes the day the event ends on.
pub fn resized(start: NaiveDateTime, end: NaiveDateTime, minutes: i64) -> NaiveDateTime {
    let earliest = (start + Duration::minutes(SNAP_MINUTES)).min(end);
    let midnight = end.date().and_time(NaiveTime::MIN);
    let latest = if end == midnight && end > start {
        end
    } else {
        midnight + Duration::days(1)
    };
    (end + Duration::minutes(minutes)).clamp(earliest, latest.max(earliest))
}

/// The day shift of a drag, kept inside the columns shown: `column` is where the event starts, of `columns`.
pub fn clamp_days(days: i64, column: usize, columns: usize) -> i64 {
    let min = -(column as i64);
    let max = columns.saturating_sub(1 + column) as i64;
    days.clamp(min, max)
}

/// Quarter hours in a day: the slots of the Week and Day grids a press can land on.
pub const QUARTERS: u32 = 96;

/// The span a press and drag on empty grid selects: the quarter pressed, and the quarter under the pointer
/// after it moved `dy` pixels, both included. Returns the first quarter and the quarter after the last.
pub fn quarter_span(pressed: u32, dy: f32, quarter_h: f32) -> (u32, u32) {
    let last = QUARTERS as i64 - 1;
    let steps = if quarter_h > 0.0 {
        (dy / quarter_h).round() as i64
    } else {
        0
    };
    let there = (pressed as i64 + steps).clamp(0, last);
    let from = (pressed as i64).min(there);
    let to = (pressed as i64).max(there);
    (from as u32, to as u32 + 1)
}

/// An event moved by whole days, keeping its times and length.
pub fn shifted_days(
    start: NaiveDateTime,
    end: NaiveDateTime,
    days: i64,
) -> (NaiveDateTime, NaiveDateTime) {
    let by = Duration::days(days);
    (start + by, end + by)
}

/// The whole days a bar drag moves, kept inside the days shown: the event covers `first..=last` (day
/// indexes in the grid), the grid has `total` days.
pub fn clamp_span(days: i64, first: i64, last: i64, total: i64) -> i64 {
    days.clamp(-first, (total - 1 - last).max(-first))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::New_York;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn form() -> Form {
        Form::new_at(dt("2027-03-10 09:30"), "cal".into(), false)
    }

    /// Types `text` into the start time letter by letter, as the editor does, and returns the form.
    fn typed_start(from: &Form, text: &str) -> Form {
        let mut f = from.clone();
        for n in 1..=text.len() {
            f.start_time = text[..n].into();
            f.typing_start(from);
        }
        f
    }

    #[test]
    fn the_end_keeps_the_length_while_an_afternoon_start_is_typed() {
        // 09:30 to 10:30 on March 10.
        let from = form();
        for (text, end) in [
            ("3pm", "4:00 PM"),
            ("3:00 PM", "4:00 PM"),
            ("15:00", "4:00 PM"),
            ("12:30pm", "1:30 PM"),
            ("1500", "4:00 PM"),
        ] {
            let f = typed_start(&from, text);
            assert_eq!(
                (f.end_date.as_str(), f.end_time.as_str()),
                ("2027-03-10", end),
                "{text}"
            );
            assert!(f.draft(New_York).is_ok(), "{text}");
        }
    }

    #[test]
    fn a_new_events_alert_is_for_a_time_of_day_only() {
        let quarter = Duration::minutes(15);
        let draft_alarms = |f: &Form| f.draft(New_York).unwrap().alarms;
        let mut f = form();
        f.offer_alert(Some(quarter));
        assert_eq!(draft_alarms(&f), Some(vec![quarter]));
        f.set_all_day(true);
        assert_eq!(draft_alarms(&f), None);
        f.set_all_day(false);
        assert_eq!(draft_alarms(&f), Some(vec![quarter]));
        // Started as all day, from the all-day row: none until it has a time.
        let mut f = form();
        f.set_all_day(true);
        f.offer_alert(Some(quarter));
        assert_eq!(draft_alarms(&f), None);
        f.set_all_day(false);
        assert_eq!(draft_alarms(&f), Some(vec![quarter]));
        // Taken off by hand, it stays off.
        let mut f = form();
        f.offer_alert(Some(quarter));
        f.alerts.clear();
        f.set_all_day(true);
        f.set_all_day(false);
        assert_eq!(draft_alarms(&f), None);
        // "None" in the settings.
        let mut f = form();
        f.offer_alert(None);
        assert_eq!(draft_alarms(&f), None);
    }

    #[test]
    fn each_bad_field_is_named() {
        let mut f = form();
        f.start_date = "soon".into();
        assert_eq!(f.draft(New_York), Err(FormError::StartDate));
        let mut f = form();
        f.start_time = "25:00".into();
        assert_eq!(f.draft(New_York), Err(FormError::StartTime));
        let mut f = form();
        f.end_date = "".into();
        assert_eq!(f.draft(New_York), Err(FormError::EndDate));
        let mut f = form();
        f.end_time = "pm".into();
        assert_eq!(f.draft(New_York), Err(FormError::EndTime));
        let mut f = form();
        f.end_time = "9:00 AM".into();
        assert_eq!(f.draft(New_York), Err(FormError::EndBeforeStart));
    }

    #[test]
    fn an_all_day_form_ends_the_day_after_its_last_day() {
        let mut f = form();
        f.set_all_day(true);
        f.end_date = "2027-03-12".into();
        // The time fields are not read for an all-day event.
        f.start_time = "garbage".into();
        let d = f.draft(New_York).unwrap();
        assert!(d.all_day);
        assert_eq!(
            (d.start, d.end),
            (dt("2027-03-10 00:00"), dt("2027-03-13 00:00"))
        );
        f.end_date = "2027-03-09".into();
        assert_eq!(f.draft(New_York), Err(FormError::EndBeforeStart));
    }

    #[test]
    fn moving_the_start_moves_the_end_with_it() {
        let before = form();
        let mut f = before.clone();
        f.start_date = "2027-03-12".into();
        f.start_time = "11:00 PM".into();
        f.start_moved(&before);
        // Was 9:30 to 10:30; the start moved 2 days and 13.5 hours.
        assert_eq!(
            (f.end_date.as_str(), f.end_time.as_str()),
            ("2027-03-13", "12:00 AM")
        );
        assert!(f.draft(New_York).is_ok());
    }

    #[test]
    fn a_moved_event_keeps_its_length_and_stays_inside_its_day() {
        let (s, e) = (dt("2027-03-10 09:00"), dt("2027-03-10 10:30"));
        assert_eq!(
            shifted(s, e, 0, 60),
            (dt("2027-03-10 10:00"), dt("2027-03-10 11:30"))
        );
        assert_eq!(
            shifted(s, e, 2, -30),
            (dt("2027-03-12 08:30"), dt("2027-03-12 10:00"))
        );
        assert_eq!(
            shifted(s, e, 0, -600),
            (dt("2027-03-10 00:00"), dt("2027-03-10 01:30"))
        );
        assert_eq!(
            shifted(s, e, -1, 1200),
            (dt("2027-03-09 22:30"), dt("2027-03-10 00:00"))
        );
    }

    #[test]
    fn a_bar_moves_by_whole_days_and_keeps_its_times() {
        let (s, e) = shifted_days(dt("2027-03-10 00:00"), dt("2027-03-12 00:00"), 3);
        assert_eq!((s, e), (dt("2027-03-13 00:00"), dt("2027-03-15 00:00")));
        let (s, e) = shifted_days(dt("2027-03-10 22:00"), dt("2027-03-11 23:00"), -1);
        assert_eq!((s, e), (dt("2027-03-09 22:00"), dt("2027-03-10 23:00")));
    }

    #[test]
    fn a_resize_moves_the_end_within_bounds() {
        let at = |s| dt(s);
        let (s, e) = (at("2027-03-09 11:00"), at("2027-03-09 12:00"));
        assert_eq!(resized(s, e, 45), at("2027-03-09 12:45"));
        assert_eq!(resized(s, e, -30), at("2027-03-09 11:30"));
        // Never shorter than one step, never past the midnight that closes the day.
        assert_eq!(resized(s, e, -300), at("2027-03-09 11:15"));
        assert_eq!(resized(s, e, 24 * 60), at("2027-03-10 00:00"));
        // An event already ending at midnight stays there when pulled down.
        let late = (at("2027-03-09 23:00"), at("2027-03-10 00:00"));
        assert_eq!(resized(late.0, late.1, 60), at("2027-03-10 00:00"));
        assert_eq!(resized(late.0, late.1, -15), at("2027-03-09 23:45"));
        // One shorter than a step is not lengthened by an upward pull.
        let brief = (at("2027-03-09 09:00"), at("2027-03-09 09:05"));
        assert_eq!(resized(brief.0, brief.1, -15), at("2027-03-09 09:05"));
        // Past midnight the bound is the midnight after the end.
        let night = (at("2027-03-09 22:00"), at("2027-03-10 01:00"));
        assert_eq!(resized(night.0, night.1, 24 * 60), at("2027-03-11 00:00"));
    }

    /// A stored weekly series of two days, opened on its Wednesday occurrence.
    fn entry(rule: &str, alarms: &str) -> Entry {
        let text = format!(
            "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Gym\r\nDTSTART;TZID=America/New_York:20270310T090000\r\n\
             DTEND;TZID=America/New_York:20270310T100000\r\nRRULE:{rule}\r\n{alarms}END:VEVENT\r\n"
        );
        let mut event = eds_calendar::ical::parse_events(&text, New_York).remove(0);
        event.series_rule = event.rrule.take();
        crate::model::make_entry(event, New_York)
    }

    const ALARM: &str = "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT45M\r\nEND:VALARM\r\n";

    #[test]
    fn opening_and_saving_changes_neither_rule_nor_alarms() {
        for rule in [
            "FREQ=WEEKLY;WKST=SU;BYDAY=MO,WE",
            "FREQ=WEEKLY;BYDAY=WE;UNTIL=20270324T130000Z",
            "FREQ=MONTHLY;BYMONTHDAY=15",
        ] {
            let f = Form::from_entry(&entry(rule, ALARM), true);
            let d = f.draft(New_York).unwrap();
            assert_eq!(d.repeat, Repeat::Other(rule.into()), "{rule}");
            assert_eq!(d.alarms, None);
        }
        let f = Form::from_entry(&entry("FREQ=WEEKLY", ""), true);
        assert_eq!(f.draft(New_York).unwrap().repeat, Repeat::Weekly);
    }

    #[test]
    fn a_copy_is_one_new_event_with_the_same_time_and_alert() {
        let f =
            Form::from_entry(&entry("FREQ=WEEKLY;BYDAY=MO,WE", ALARM), true).copy_in("b".into());
        assert_eq!(f.calendar, "b");
        let d = f.draft(New_York).unwrap();
        assert_eq!(d.summary, "Gym");
        assert_eq!(d.start, dt("2027-03-10 09:00"));
        assert_eq!(d.repeat, Repeat::Never);
        assert_eq!(d.alarms, Some(vec![chrono::Duration::minutes(45)]));
    }

    #[test]
    fn changed_fields_make_the_rule_and_the_alerts() {
        let mut f = Form::from_entry(&entry("FREQ=WEEKLY;BYDAY=MO,WE", ALARM), true);
        f.custom.as_mut().unwrap().every = "2".into();
        f.alerts.push(alerts::Row::Before(Duration::days(1)));
        let d = f.draft(New_York).unwrap();
        assert_eq!(
            d.repeat,
            Repeat::Other("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE".into())
        );
        assert_eq!(
            d.alarms,
            Some(vec![Duration::days(1), Duration::minutes(45)])
        );
        f.alerts.clear();
        assert_eq!(f.draft(New_York).unwrap().alarms, Some(Vec::new()));
        f.custom.as_mut().unwrap().every = String::new();
        assert_eq!(
            f.draft(New_York),
            Err(FormError::Repeat(CustomError::Every))
        );
    }

    #[test]
    fn a_rule_is_written_on_the_days_of_the_series_zone() {
        // 23:00 on Wednesday in New York is Thursday in Tokyo, where the editor shows it.
        let text = "BEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=America/New_York:20270310T230000\r\n\
                    DTEND;TZID=America/New_York:20270310T233000\r\nRRULE:FREQ=WEEKLY;BYDAY=WE\r\nEND:VEVENT\r\n";
        let mut event = eds_calendar::ical::parse_events(text, New_York).remove(0);
        event.series_rule = event.rrule.take();
        let mut f = Form::from_entry(
            &crate::model::make_entry(event, chrono_tz::Asia::Tokyo),
            true,
        );
        assert_eq!(f.start_date, "2027-03-11");
        // Tuesday and the last day as shown: Monday and March 31 where the series is.
        let mut custom = Custom::weekly();
        custom.days[1] = true;
        custom.ends = crate::custom::Ends::On;
        custom.until = Some("2027-04-01".into());
        f.custom = Some(custom);
        assert_eq!(
            f.draft(chrono_tz::Asia::Tokyo).unwrap().repeat,
            Repeat::Other("FREQ=WEEKLY;UNTIL=20270401T035959Z;BYDAY=MO,WE".into())
        );
    }

    #[test]
    fn chosen_days_stay_the_shown_ones_when_the_time_changes_too() {
        // 9:00 on Thursday in Tokyo is 19:00 on Wednesday in New York; 8:00 there is still Wednesday in Tokyo.
        let text = "BEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=Asia/Tokyo:20270311T090000\r\n\
                    DTEND;TZID=Asia/Tokyo:20270311T093000\r\nRRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\n";
        let mut event = eds_calendar::ical::parse_events(text, New_York).remove(0);
        event.series_rule = event.rrule.take();
        let mut f = Form::from_entry(&crate::model::make_entry(event, New_York), true);
        assert_eq!((&*f.start_date, &*f.start_time), ("2027-03-10", "19:00"));
        let mut custom = Custom::weekly();
        custom.days[2] = true;
        custom.days[4] = true;
        f.custom = Some(custom);
        let rule = |f: &Form| f.draft(New_York).unwrap().repeat;
        let days = |d: &str| Repeat::Other(format!("FREQ=WEEKLY;BYDAY={d}"));
        assert_eq!(rule(&f), days("TH,SA"));
        f.start_time = "8:00".into();
        f.end_time = "8:30".into();
        assert_eq!(rule(&f), days("WE,FR"));
        // An all-day series is on the days it shows.
        f.all_day = true;
        assert_eq!(rule(&f), days("WE,FR"));
    }

    #[test]
    fn a_moved_start_takes_the_custom_days_and_all_day_takes_the_alerts() {
        let mut f = Form::from_entry(&entry("FREQ=WEEKLY;BYDAY=MO,WE", ALARM), true);
        let before = f.clone();
        f.start_date = "2027-03-11".into();
        f.start_moved(&before);
        assert_eq!(
            f.custom.as_ref().unwrap().days,
            [false, true, false, true, false, false, false]
        );
        // Still the same choice, so the stored rule goes on to be moved as it is.
        assert_eq!(
            f.draft(New_York).unwrap().repeat,
            Repeat::Other("FREQ=WEEKLY;BYDAY=MO,WE".into())
        );
        let timed = f.alerts.clone();
        f.set_all_day(true);
        assert_eq!(f.alerts, [alerts::Row::Before(Duration::hours(-9))]);
        f.set_all_day(false);
        assert_eq!(f.alerts, timed);
    }

    #[test]
    fn a_new_event_keeps_the_chosen_days_when_its_start_moves() {
        // Wednesday March 10 with Friday chosen, moved to Monday March 15.
        let mut f = form();
        let mut custom = Custom::weekly();
        custom.days[4] = true;
        f.custom = Some(custom);
        let before = f.clone();
        f.start_date = "2027-03-15".into();
        f.start_moved(&before);
        assert_eq!(
            f.draft(New_York).unwrap().repeat,
            Repeat::Other("FREQ=WEEKLY;BYDAY=MO,FR".into())
        );
    }
}
