//! The editor's alert rows: the offered times before the start, and one typed as a number and unit.
//! An all-day event's are at 9 in the morning.

use chrono::Duration;

/// The most alerts an event can have, as Google keeps five.
pub const MOST: usize = 5;

/// The highest number typed before a unit.
const MOST_TYPED: i64 = 999;

/// What an all-day alert is before the day's midnight: 9 in the morning is nine hours after it.
const MORNING: i64 = 9 * 60;
const DAY: i64 = 24 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Minutes,
    Hours,
    Days,
    Weeks,
}

impl Unit {
    fn minutes(self) -> i64 {
        match self {
            Unit::Minutes => 1,
            Unit::Hours => 60,
            Unit::Days => DAY,
            Unit::Weeks => 7 * DAY,
        }
    }
}

/// The units a typed alert can be in.
pub fn units(all_day: bool) -> &'static [Unit] {
    if all_day {
        &[Unit::Days, Unit::Weeks]
    } else {
        &[Unit::Minutes, Unit::Hours, Unit::Days, Unit::Weeks]
    }
}

/// The offered alerts, as the time before the start.
pub fn presets(all_day: bool) -> Vec<Duration> {
    let minutes: &[i64] = if all_day {
        // On the day, the day before and a week before, each at 9 in the morning.
        &[-MORNING, DAY - MORNING, 7 * DAY - MORNING]
    } else {
        &[0, 5, 10, 15, 30, 60, DAY]
    };
    minutes.iter().map(|m| Duration::minutes(*m)).collect()
}

/// One alert row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// An offered time, or a stored one that no number and unit say.
    Before(Duration),
    /// A typed number of a unit; for an all-day event, days or weeks before at 9 in the morning.
    Typed { number: String, unit: Unit },
}

impl Row {
    /// The row that shows a stored alert `before` the start.
    pub fn of(before: Duration, all_day: bool) -> Row {
        let minutes = before.num_minutes();
        let whole = before == Duration::minutes(minutes);
        let ahead = if all_day { minutes + MORNING } else { minutes };
        if presets(all_day).contains(&before) || !whole || ahead <= 0 {
            return Row::Before(before);
        }
        units(all_day)
            .iter()
            .rev()
            .find(|u| ahead % u.minutes() == 0)
            // A number that could not be typed is shown as the time it is.
            .filter(|u| ahead / u.minutes() <= MOST_TYPED)
            .map_or(Row::Before(before), |u| Row::Typed {
                number: (ahead / u.minutes()).to_string(),
                unit: *u,
            })
    }

    /// A row for typing, with a number to start from.
    pub fn typed(all_day: bool) -> Row {
        let unit = if all_day { Unit::Days } else { Unit::Minutes };
        Row::Typed {
            number: if all_day { "2" } else { "45" }.into(),
            unit,
        }
    }

    /// How long before the start; None while the number does not read.
    pub fn before(&self, all_day: bool) -> Option<Duration> {
        match self {
            Row::Before(d) => Some(*d),
            Row::Typed { number, unit } => {
                let n: i64 = number
                    .trim()
                    .parse()
                    .ok()
                    .filter(|n| (0..=MOST_TYPED).contains(n))?;
                let ahead = n * unit.minutes();
                Some(Duration::minutes(if all_day {
                    ahead - MORNING
                } else {
                    ahead
                }))
            }
        }
    }
}

/// The times the rows ask for, the first to fire first, each once; None while one does not read.
pub fn times(rows: &[Row], all_day: bool) -> Option<Vec<Duration>> {
    let mut all: Vec<Duration> = rows
        .iter()
        .map(|r| r.before(all_day))
        .collect::<Option<_>>()?;
    all.sort_by(|a, b| b.cmp(a));
    all.dedup();
    Some(all)
}

/// The rows of an event whose All day was switched to `all_day`: a time of day becomes a morning and
/// back.
pub fn switched(rows: &[Row], all_day: bool) -> Vec<Row> {
    rows.iter()
        .filter_map(|r| r.before(!all_day))
        .map(|before| {
            let minutes = before.num_minutes();
            let to = if all_day {
                match minutes {
                    m if m < DAY => -MORNING,
                    m => m / DAY * DAY - MORNING,
                }
            } else {
                match minutes + MORNING {
                    // On the day: at the start.
                    m if m < DAY => 0,
                    m => m / DAY * DAY,
                }
            };
            Row::of(Duration::minutes(to), all_day)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(n: i64) -> Duration {
        Duration::minutes(n)
    }

    fn typed(number: &str, unit: Unit) -> Row {
        Row::Typed {
            number: number.into(),
            unit,
        }
    }

    #[test]
    fn a_stored_time_shows_as_its_preset_or_as_a_number_and_unit() {
        for (minutes, row) in [
            (0, Row::Before(m(0))),
            (15, Row::Before(m(15))),
            (1440, Row::Before(m(1440))),
            (45, typed("45", Unit::Minutes)),
            (120, typed("2", Unit::Hours)),
            (2880, typed("2", Unit::Days)),
            (20160, typed("2", Unit::Weeks)),
            (1500, typed("25", Unit::Hours)),
            // After the start: shown as it is.
            (-10, Row::Before(m(-10))),
        ] {
            assert_eq!(Row::of(m(minutes), false), row, "{minutes}");
        }
    }

    #[test]
    fn every_stored_time_can_be_saved_as_it_is() {
        // 1 day 15 minutes, 2 days 30 minutes, 1050 minutes and 1000 days, then a sweep.
        let odd = [1455, 2910, 1050, 1_440_000];
        for minutes in odd.into_iter().chain((-20_000..1_500_000).step_by(5)) {
            for all_day in [false, true] {
                let before = m(minutes);
                let row = Row::of(before, all_day);
                assert_eq!(row.before(all_day), Some(before), "{minutes} {all_day}");
            }
        }
    }

    #[test]
    fn all_day_times_are_mornings() {
        assert_eq!(presets(true), [m(-540), m(900), m(9540)]);
        for (minutes, row) in [
            (-540, Row::Before(m(-540))),
            (2340, typed("2", Unit::Days)),
            (19620, typed("2", Unit::Weeks)),
            // Midnight before the day, which is no 9 in the morning.
            (1440, Row::Before(m(1440))),
        ] {
            assert_eq!(Row::of(m(minutes), true), row, "{minutes}");
        }
        assert_eq!(typed("3", Unit::Days).before(true), Some(m(3780)));
        assert_eq!(typed("3", Unit::Days).before(false), Some(m(4320)));
    }

    #[test]
    fn rows_give_each_time_once_in_the_order_they_fire() {
        let rows = [
            Row::Before(m(10)),
            typed("1", Unit::Hours),
            typed("10", Unit::Minutes),
        ];
        assert_eq!(times(&rows, false), Some(vec![m(60), m(10)]));
        assert_eq!(times(&[typed("soon", Unit::Hours)], false), None);
        assert_eq!(times(&[typed("1000", Unit::Minutes)], false), None);
    }

    #[test]
    fn switching_all_day_keeps_the_day_of_each_alert() {
        let timed = [
            Row::Before(m(15)),
            Row::Before(m(1440)),
            typed("2", Unit::Days),
        ];
        let days = switched(&timed, true);
        assert_eq!(
            days,
            [
                Row::Before(m(-540)),
                Row::Before(m(900)),
                typed("2", Unit::Days)
            ]
        );
        assert_eq!(
            switched(&days, false),
            [
                Row::Before(m(0)),
                Row::Before(m(1440)),
                typed("2", Unit::Days)
            ]
        );
    }
}
