//! The editor's custom repeat: every so many days, weeks, months or years, on chosen weekdays or a day
//! of the month, and when it ends. The start day always belongs to the rule.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Weekday};
use chrono_tz::Tz;
use reminders_core::meaning::{End, Shape, read};

use crate::format::parse_date;

/// The highest "every N" and "after N times".
pub const MOST: u32 = 999;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Days,
    Weeks,
    Months,
    Years,
}

pub const UNITS: [Unit; 4] = [Unit::Days, Unit::Weeks, Unit::Months, Unit::Years];

/// Which day of a month.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonthBy {
    /// The start's day of the month.
    Day,
    /// The start's weekday, counted from the month's beginning as the start is.
    Nth,
    /// The start's weekday, the month's last.
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Never,
    On,
    After,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custom {
    /// As typed.
    pub every: String,
    pub unit: Unit,
    /// The chosen weekdays of a weekly rule, Monday first; the start's own counts whatever this says.
    pub days: [bool; 7],
    pub month: MonthBy,
    pub ends: Ends,
    /// The last day once it is chosen or stored; None while it follows the rule, see [`Custom::last_day`].
    pub until: Option<String>,
    /// The number of times, as typed.
    pub times: String,
    /// The stored rule's first day of a week.
    pub week_start: Option<Weekday>,
}

/// Why the fields do not make a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomError {
    Every,
    Times,
    Until,
    UntilBeforeStart,
}

const CODES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn code(day: Weekday) -> &'static str {
    CODES[day.num_days_from_monday() as usize]
}

/// Which of its weekday in the month `day` is, 1 to 5.
pub fn position(day: NaiveDate) -> i32 {
    ((day.day() - 1) / 7 + 1) as i32
}

/// True when no later day of the month has `day`'s weekday.
pub fn is_last(day: NaiveDate) -> bool {
    day.day() + 7 > u32::from(day.num_days_in_month())
}

/// The ways a month's day can be named for a series starting on `start`.
pub fn month_choices(start: NaiveDate) -> Vec<MonthBy> {
    let mut all = vec![MonthBy::Day];
    if position(start) <= 4 {
        all.push(MonthBy::Nth);
    }
    if is_last(start) {
        all.push(MonthBy::Last);
    }
    all
}

/// The day of the last occurrence of the all-day series of `rule` from `start`, up to the year 9999. The
/// rule has a COUNT.
fn last_of(rule: &str, start: NaiveDate) -> Option<NaiveDate> {
    let text = format!(
        "BEGIN:VEVENT\r\nUID:count\r\nDTSTART;VALUE=DATE:{}\r\nRRULE:{rule}\r\nEND:VEVENT\r\n",
        start.format("%Y%m%d")
    );
    let events = eds_calendar::ical::parse_events(&text, chrono_tz::UTC);
    let midnight = |day: NaiveDate| day.and_time(NaiveTime::MIN).and_utc();
    let end = NaiveDate::from_ymd_opt(9999, 12, 30)?;
    eds_calendar::recur::expand(&events, midnight(start.pred_opt()?), midnight(end))
        .iter()
        .map(|e| e.start.date())
        .max()
}

/// A whole number of 1 to [`MOST`] as typed.
pub fn count(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|n| (1..=MOST).contains(n))
}

impl Custom {
    /// Every week on the start's day, for ever.
    pub fn weekly() -> Custom {
        Custom {
            every: "1".into(),
            unit: Unit::Weeks,
            days: [false; 7],
            month: MonthBy::Day,
            ends: Ends::Never,
            until: None,
            times: "10".into(),
            week_start: None,
        }
    }

    /// The fields that say `rule` for a series starting on `start` in `tz`; None for a rule they cannot
    /// say, which then stays as it is stored.
    pub fn read(rule: &str, start: NaiveDate, tz: Tz) -> Option<Custom> {
        // Several rules, one a line, are more than the fields say.
        if rule.contains('\n') {
            return None;
        }
        let meaning = read(rule, start, tz);
        let mut c = Custom::weekly();
        let mut set = |every: u32, unit: Unit| {
            c.every = every.to_string();
            c.unit = unit;
        };
        match &meaning.shape {
            Shape::Days(n) => set(*n, Unit::Days),
            Shape::Weekdays => {
                set(1, Unit::Weeks);
                if start.weekday().num_days_from_monday() > 4 {
                    return None;
                }
                c.days = [true, true, true, true, true, false, false];
            }
            Shape::Weeks(n, days) => {
                set(*n, Unit::Weeks);
                if !days.contains(&start.weekday()) {
                    return None;
                }
                // The start's own day alone is no choice: it goes where the start goes.
                if days.len() > 1 {
                    for d in days {
                        c.days[d.num_days_from_monday() as usize] = true;
                    }
                }
            }
            Shape::Months(n) => set(*n, Unit::Months),
            Shape::MonthWeekday(n, nth, day) => {
                set(*n, Unit::Months);
                c.month = match *nth {
                    -1 if is_last(start) => MonthBy::Last,
                    n if n == position(start) && n <= 4 => MonthBy::Nth,
                    _ => return None,
                };
                if *day != start.weekday() {
                    return None;
                }
            }
            Shape::Years(n) => set(*n, Unit::Years),
            Shape::MonthDay(..) | Shape::Custom => return None,
        }
        match meaning.end {
            End::Never => {}
            End::Times(n) => {
                c.ends = Ends::After;
                c.times = n.to_string();
            }
            End::Until(last) => {
                c.ends = Ends::On;
                c.until = Some(last.to_string());
            }
        }
        let named = rule.split(';').find_map(|p| {
            let (key, value) = p.split_once('=')?;
            let at = CODES.iter().position(|c| c.eq_ignore_ascii_case(value))?;
            key.eq_ignore_ascii_case("WKST")
                .then(|| Weekday::try_from(at as u8).ok())?
        });
        // Weeks skipped by an interval are counted from Monday when the rule names no day; a rule
        // without an interval takes the person's when it gets one.
        c.week_start = named.or_else(|| (count(&c.every)? > 1).then_some(Weekday::Mon));
        count(&c.every)?;
        count(&c.times)?;
        Some(c)
    }

    /// The RRULE value for a series starting on `start` in `tz`. `week_start` is the person's, which
    /// decides the weeks an interval skips.
    pub fn rule(
        &self,
        start: NaiveDate,
        tz: Tz,
        all_day: bool,
        week_start: Weekday,
    ) -> Result<String, CustomError> {
        let every = count(&self.every).ok_or(CustomError::Every)?;
        let freq = match self.unit {
            Unit::Days => "DAILY",
            Unit::Weeks => "WEEKLY",
            Unit::Months => "MONTHLY",
            Unit::Years => "YEARLY",
        };
        let mut rule = format!("FREQ={freq}");
        if every > 1 {
            rule.push_str(&format!(";INTERVAL={every}"));
        }
        match self.ends {
            Ends::Never => {}
            Ends::After => {
                let times = count(&self.times).ok_or(CustomError::Times)?;
                rule.push_str(&format!(";COUNT={times}"));
            }
            Ends::On => {
                let last =
                    parse_date(&self.last_day(start, week_start)).ok_or(CustomError::Until)?;
                if last < start {
                    return Err(CustomError::UntilBeforeStart);
                }
                // A date for dates, else the end of that day where the series is, in UTC.
                let until = if all_day {
                    last.format("%Y%m%d").to_string()
                } else {
                    let end = NaiveTime::from_hms_opt(23, 59, 59).expect("a time");
                    eds_calendar::ical::to_utc(tz, last.and_time(end))
                        .format("%Y%m%dT%H%M%SZ")
                        .to_string()
                };
                rule.push_str(&format!(";UNTIL={until}"));
            }
        }
        match self.unit {
            Unit::Weeks => {
                let mut days = self.days;
                days[start.weekday().num_days_from_monday() as usize] = true;
                let named: Vec<&str> = (0..7).filter(|i| days[*i]).map(|i| CODES[i]).collect();
                if named.len() > 1 {
                    rule.push_str(&format!(";BYDAY={}", named.join(",")));
                    let first = self.week_start.unwrap_or(week_start);
                    if every > 1 && first != Weekday::Mon {
                        rule.push_str(&format!(";WKST={}", code(first)));
                    }
                }
            }
            Unit::Months => {
                let nth = match self.month {
                    MonthBy::Day => None,
                    MonthBy::Nth if position(start) <= 4 => Some(position(start)),
                    MonthBy::Nth | MonthBy::Last => Some(-1),
                };
                if let Some(nth) = nth {
                    rule.push_str(&format!(";BYDAY={nth}{}", code(start.weekday())));
                }
            }
            Unit::Days | Unit::Years => {}
        }
        Ok(rule)
    }

    /// The last day of a rule that ends on a date: the chosen one, else the day of a later occurrence:
    /// the 10th of a rule in days or weeks, the 12th in months, the 5th in years.
    pub fn last_day(&self, start: NaiveDate, week_start: Weekday) -> String {
        if let Some(chosen) = &self.until {
            return chosen.clone();
        }
        let times = match self.unit {
            Unit::Days | Unit::Weeks => 10,
            Unit::Months => 12,
            Unit::Years => 5,
        };
        let counted = Custom {
            ends: Ends::After,
            times: times.to_string(),
            ..self.clone()
        };
        counted
            .rule(start, chrono_tz::UTC, true, week_start)
            .ok()
            .and_then(|rule| last_of(&rule, start))
            .unwrap_or(start)
            .to_string()
    }

    /// True when both make the same rule: fields that the chosen unit and end do not use are not looked at.
    pub fn same(&self, other: &Custom) -> bool {
        self.every.trim() == other.every.trim()
            && self.unit == other.unit
            && self.ends == other.ends
            && (self.unit != Unit::Weeks || self.days == other.days)
            && (self.unit != Unit::Months || self.month == other.month)
            && (self.ends != Ends::On || self.until == other.until)
            && (self.ends != Ends::After || self.times.trim() == other.times.trim())
    }

    /// Turns the weekday `day` (0 for Monday) on or off. The start's own day stays as it is.
    pub fn toggle(&mut self, day: usize, start: NaiveDate) {
        if day != start.weekday().num_days_from_monday() as usize
            && let Some(on) = self.days.get_mut(day)
        {
            *on = !*on;
        }
    }

    /// The same choice in dates `days` later: the weekdays and the last day move.
    pub fn shifted(mut self, days: i64) -> Custom {
        self.days.rotate_right(days.rem_euclid(7) as usize);
        if let Some(until) = self.until.as_deref().and_then(parse_date) {
            self.until = Some((until + Duration::days(days)).to_string());
        }
        self
    }

    /// A day of the month that a series starting on `start` cannot be named by becomes its day.
    pub fn fit(&mut self, start: NaiveDate) {
        if !month_choices(start).contains(&self.month) {
            self.month = if self.month == MonthBy::Nth && is_last(start) {
                MonthBy::Last
            } else {
                MonthBy::Day
            };
        }
    }

    /// Follows a stored series that moved, as saving moves its rule: the chosen weekdays and the last
    /// day move by as many days.
    pub fn follow(&mut self, from: NaiveDate, to: NaiveDate) {
        *self = self.clone().shifted((to - from).num_days());
        self.fit(to);
    }
}

#[cfg(test)]
mod tests;
