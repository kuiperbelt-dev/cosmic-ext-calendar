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
            alerts_switched: None,
            h24,
        }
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
        self.alerts = match self.alerts_switched.take() {
            Some((before, after)) if after == self.alerts => before,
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

    #[test]
    fn a_form_names_its_start_with_a_time_only_when_it_is_not_all_day() {
        let day = NaiveDate::from_ymd_opt(2027, 3, 10).unwrap();
        let start = day.and_hms_opt(14, 30, 0).unwrap();
        let mut f = Form::new_at(start, "a".into(), true);
        assert_eq!(f.start_parts(), Some((day, Some(start.time()))));
        f.start_time = "soon".into();
        assert_eq!(f.start_parts(), None);
        f.all_day = true;
        assert_eq!(f.start_parts(), Some((day, None)));
    }

    #[test]
    fn a_new_form_starts_an_hour_long_at_the_chosen_time() {
        let f = form();
        assert_eq!(
            (
                f.start_date.as_str(),
                f.start_time.as_str(),
                f.end_time.as_str()
            ),
            ("2027-03-10", "9:30 AM", "10:30 AM")
        );
        let d = f.draft(New_York).unwrap();
        assert_eq!(
            (d.start, d.end),
            (dt("2027-03-10 09:30"), dt("2027-03-10 10:30"))
        );
        assert_eq!(d.zone, New_York);
        assert_eq!(d.repeat, Repeat::Never);
    }

    #[test]
    fn typed_text_becomes_the_draft() {
        let mut f = form();
        f.title = "  Lunch ".into();
        f.start_date = "3/12/2027".into();
        f.start_time = "12:15 pm".into();
        f.end_date = "2027-03-12".into();
        f.end_time = "13:00".into();
        let d = f.draft(New_York).unwrap();
        assert_eq!(d.summary, "Lunch");
        assert_eq!(
            (d.start, d.end),
            (dt("2027-03-12 12:15"), dt("2027-03-12 13:00"))
        );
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
    fn leaving_all_day_gives_an_hour_when_the_end_is_not_after_the_start() {
        let mut f = form();
        f.set_all_day(true);
        f.end_date = f.start_date.clone();
        f.set_all_day(false);
        let d = f.draft(New_York).unwrap();
        assert_eq!(d.end - d.start, Duration::hours(1));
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
    fn a_drag_snaps_to_quarter_hours_and_whole_columns() {
        // 56 px an hour: 14 px is 15 minutes.
        assert_eq!(drag_shift(0.0, 14.0, 100.0, 56.0), (0, 15));
        assert_eq!(drag_shift(0.0, 6.0, 100.0, 56.0), (0, 0));
        assert_eq!(drag_shift(0.0, 8.0, 100.0, 56.0), (0, 15));
        assert_eq!(drag_shift(0.0, -56.0, 100.0, 56.0), (0, -60));
        assert_eq!(drag_shift(149.0, 0.0, 100.0, 56.0), (1, 0));
        assert_eq!(drag_shift(151.0, 0.0, 100.0, 56.0), (2, 0));
        assert_eq!(drag_shift(-260.0, 0.0, 100.0, 56.0), (-3, 0));
        assert_eq!(drag_shift(50.0, 0.0, 0.0, 56.0), (0, 0));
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
    fn a_day_shift_stays_inside_the_shown_columns() {
        assert_eq!(clamp_days(3, 5, 7), 1);
        assert_eq!(clamp_days(-9, 2, 7), -2);
        assert_eq!(clamp_days(4, 0, 1), 0);
        assert_eq!(clamp_days(-1, 3, 7), -1);
    }

    #[test]
    fn a_moved_instance_keeps_its_series_rule_unknown() {
        let mut e = eds_calendar::ical::parse_events(
            "BEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20270304T090000Z\r\nDTSTART:20270304T100000Z\r\nDTEND:20270304T101500Z\r\nEND:VEVENT\r\n",
            New_York,
        );
        assert_eq!(e.len(), 1);
        let ev = e.remove(0);
        assert!(ev.repeats && ev.series_rule.is_none());
    }

    #[test]
    fn a_new_span_form_shows_both_ends() {
        let f = Form::new_span(
            dt("2027-03-10 09:15"),
            dt("2027-03-11 00:00"),
            "cal".into(),
            true,
        );
        assert_eq!(
            (
                f.start_date.as_str(),
                f.start_time.as_str(),
                f.end_date.as_str(),
                f.end_time.as_str()
            ),
            ("2027-03-10", "09:15", "2027-03-11", "00:00")
        );
    }

    #[test]
    fn a_press_on_a_quarter_selects_it_and_a_drag_extends_it() {
        assert_eq!(quarter_span(36, 0.0, 14.0), (36, 37));
        assert_eq!(quarter_span(36, 28.0, 14.0), (36, 39));
        assert_eq!(quarter_span(36, -28.0, 14.0), (34, 37));
        // Less than half a quarter of travel stays in the pressed quarter.
        assert_eq!(quarter_span(36, 6.0, 14.0), (36, 37));
        assert_eq!(quarter_span(94, 100.0, 14.0), (94, 96));
        assert_eq!(quarter_span(1, -100.0, 14.0), (0, 2));
    }

    #[test]
    fn a_bar_moves_by_whole_days_and_keeps_its_times() {
        let (s, e) = shifted_days(dt("2027-03-10 00:00"), dt("2027-03-12 00:00"), 3);
        assert_eq!((s, e), (dt("2027-03-13 00:00"), dt("2027-03-15 00:00")));
        let (s, e) = shifted_days(dt("2027-03-10 22:00"), dt("2027-03-11 23:00"), -1);
        assert_eq!((s, e), (dt("2027-03-09 22:00"), dt("2027-03-10 23:00")));
    }

    #[test]
    fn a_bar_cannot_leave_the_days_shown() {
        // A bar on days 2..=3 of 7: at most 2 left, 3 right.
        assert_eq!(clamp_span(-5, 2, 3, 7), -2);
        assert_eq!(clamp_span(5, 2, 3, 7), 3);
        assert_eq!(clamp_span(1, 2, 3, 7), 1);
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
    fn a_stored_rule_and_alarm_fill_the_fields() {
        let f = Form::from_entry(&entry("FREQ=WEEKLY;BYDAY=MO,WE", ALARM), true);
        let custom = f.custom.unwrap();
        assert_eq!(custom.days, [true, false, true, false, false, false, false]);
        assert_eq!(
            f.alerts,
            [alerts::Row::Typed {
                number: "45".into(),
                unit: alerts::Unit::Minutes
            }]
        );
        // A plain row says a plain rule, and one the fields cannot say has none.
        assert_eq!(
            Form::from_entry(&entry("FREQ=WEEKLY", ""), true).custom,
            None
        );
        let other = Form::from_entry(&entry("FREQ=MONTHLY;BYMONTHDAY=15", ""), true);
        assert_eq!((other.custom, other.custom_was), (None, None));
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
    fn a_stored_end_reads_in_the_shown_dates() {
        let text = "BEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=Asia/Tokyo:20270310T090000\r\n\
                    DTEND;TZID=Asia/Tokyo:20270310T093000\r\n\
                    RRULE:FREQ=WEEKLY;BYDAY=WE,FR;UNTIL=20270319T145959Z\r\nEND:VEVENT\r\n";
        let mut event = eds_calendar::ical::parse_events(text, New_York).remove(0);
        event.series_rule = event.rrule.take();
        let f = Form::from_entry(&crate::model::make_entry(event, New_York), true);
        // Wednesday morning in Tokyo is Tuesday evening in New York, and so for Friday the 19th.
        assert_eq!(f.start_date, "2027-03-09");
        let custom = f.custom.unwrap();
        assert_eq!(custom.days, [false, true, false, true, false, false, false]);
        assert_eq!(custom.until.as_deref(), Some("2027-03-18"));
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

    #[test]
    fn the_start_day_alone_is_not_a_chosen_day() {
        let wednesday = NaiveDate::from_ymd_opt(2027, 3, 10).unwrap();
        let mut f = form();
        f.custom = Custom::read("FREQ=WEEKLY", wednesday, New_York);
        let before = f.clone();
        f.start_date = "2027-03-15".into();
        f.start_moved(&before);
        assert_eq!(
            f.draft(New_York).unwrap().repeat,
            Repeat::Other("FREQ=WEEKLY".into())
        );
    }

    #[test]
    fn an_event_that_did_not_repeat_keeps_the_chosen_days() {
        let mut single = entry("FREQ=DAILY", "");
        single.event.series_rule = None;
        single.event.repeats = false;
        let mut f = Form::from_entry(&single, true);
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

    #[test]
    fn a_moved_series_shows_the_end_it_will_save() {
        let rule = "FREQ=WEEKLY;UNTIL=20270603T130000Z";
        let mut f = Form::from_entry(&entry(rule, ""), true);
        let before = f.clone();
        // Five weeks later.
        f.start_date = "2027-04-14".into();
        f.start_moved(&before);
        assert_eq!(f.custom.unwrap().until.as_deref(), Some("2027-07-08"));
    }

    #[test]
    fn two_rules_left_alone_are_not_written() {
        let mut two = entry("FREQ=DAILY", "");
        two.event.series_rule = Some("FREQ=DAILY\nFREQ=WEEKLY".into());
        let f = Form::from_entry(&two, true);
        assert_eq!(f.custom, None);
        assert_eq!(f.draft(New_York).unwrap().repeat, Repeat::Unchanged);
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
}
