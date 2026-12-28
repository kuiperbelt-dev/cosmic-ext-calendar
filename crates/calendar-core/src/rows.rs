//! Which of a row of days' bars and lines fit in the rows there are: the weeks of a month and the
//! all-day row. Bars and lines take rows of one height.

use std::collections::HashSet;

use chrono::NaiveTime;

use crate::pack::Bar;

/// The kinds of line in a Month day, in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Event,
    OpenTask,
    DoneTask,
}

/// A Month day's lines as listed: events, then open tasks, then finished ones, each kind by time with the
/// untimed first. A day with too many for its rows cuts from the end.
pub fn month_order<T>(mut lines: Vec<(Kind, Option<NaiveTime>, T)>) -> Vec<T> {
    lines.sort_by_key(|(kind, time, _)| (*kind, *time));
    lines.into_iter().map(|(_, _, line)| line).collect()
}

/// What one day shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Day {
    /// The row of each line shown, in the lines' order.
    pub lines: Vec<usize>,
    /// How many of the day's bars and lines are not shown.
    pub more: usize,
    /// The row that says so; None when nothing is hidden, or there is no row at all.
    pub more_row: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fit {
    /// Whether each bar is drawn, in the order given.
    pub bars: Vec<bool>,
    pub days: Vec<Day>,
}

/// Fits the bars, and `lines[d]` lines for each day `d`, into `rows` rows. A day's lines fill the rows
/// its bars leave free, from the top, above a lower bar too. When something of a day is hidden, its
/// lowest free row counts it; a day whose rows are all bars gives up the lowest bar for that, on every
/// day the bar covers.
pub fn fit(bars: &[Bar], lines: &[usize], rows: usize) -> Fit {
    let covers = |b: &Bar, d: usize| b.col <= d && d < b.col + b.span;
    let mut shown: Vec<bool> = bars.iter().map(|b| b.row < rows).collect();
    loop {
        let mut drop = None;
        let days: Vec<Day> = lines
            .iter()
            .enumerate()
            .map(|(d, &count)| {
                let taken = |r: usize, shown: &[bool]| {
                    bars.iter()
                        .zip(shown)
                        .any(|(b, s)| *s && b.row == r && covers(b, d))
                };
                let mut free: Vec<usize> = (0..rows).filter(|r| !taken(*r, &shown)).collect();
                let hidden_bars = bars
                    .iter()
                    .zip(&shown)
                    .filter(|(b, s)| !**s && covers(b, d))
                    .count();
                if hidden_bars == 0 && count <= free.len() {
                    free.truncate(count);
                    return Day {
                        lines: free,
                        more: 0,
                        more_row: None,
                    };
                }
                let more_row = free.pop();
                if more_row.is_none() {
                    // The lowest bar of this day makes way for the count.
                    drop = drop.or_else(|| {
                        (0..bars.len())
                            .filter(|&i| shown[i] && covers(&bars[i], d))
                            .max_by_key(|&i| bars[i].row)
                    });
                }
                free.truncate(count);
                Day {
                    more: hidden_bars + count - free.len(),
                    lines: free,
                    more_row,
                }
            })
            .collect();
        match drop {
            Some(i) => shown[i] = false,
            None => return Fit { bars: shown, days },
        }
    }
}

/// The events that no week draws any part of, each week fitted into `rows` rows. A week is its bars, whose ids are
/// their events, and the lines of each day: an event, or None for something else.
pub fn hidden(
    weeks: impl IntoIterator<Item = (Vec<Bar>, Vec<Vec<Option<usize>>>)>,
    rows: usize,
) -> HashSet<usize> {
    let (mut all, mut drawn) = (HashSet::new(), HashSet::new());
    for (bars, lines) in weeks {
        let counts: Vec<usize> = lines.iter().map(Vec::len).collect();
        let fit = fit(&bars, &counts, rows);
        all.extend(bars.iter().map(|b| b.id));
        let shown = bars.iter().zip(&fit.bars).filter(|(_, shown)| **shown);
        drawn.extend(shown.map(|(b, _)| b.id));
        for (day, fit) in lines.iter().zip(&fit.days) {
            all.extend(day.iter().flatten());
            drawn.extend(day.iter().take(fit.lines.len()).flatten());
        }
    }
    all.retain(|id| !drawn.contains(id));
    all
}

/// How a day of Week or Day is headed: its name and number on one line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayHead {
    /// The name is its first letter alone.
    pub initial: bool,
    /// The side of the number's circle.
    pub circle: f32,
}

/// The head of a day column `column` wide.
pub fn day_head(column: f32) -> DayHead {
    // A short name such as "Wed", the gap and a full circle.
    const NAMED: f32 = 72.0;
    // A first letter and the gap beside it.
    const LETTER: f32 = 14.0;
    DayHead {
        initial: column < NAMED,
        circle: if column < NAMED {
            (column - LETTER).clamp(18.0, 32.0)
        } else {
            32.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(col: usize, span: usize, row: usize) -> Bar {
        Bar {
            id: 0,
            col,
            span,
            row,
            cut_start: false,
            cut_end: false,
        }
    }

    #[test]
    fn an_event_is_hidden_when_no_week_has_room_for_it() {
        let named = |id: usize, b: Bar| Bar { id, ..b };
        // Two rows. Day 0: a task and events 1, 2, 3, so the task and a count. Event 9 is a bar of both weeks, under
        // another one in the first alone.
        let first = (
            vec![
                named(8, bar(1, 1, 0)),
                named(9, bar(1, 1, 1)),
                named(7, bar(1, 1, 2)),
            ],
            vec![vec![None, Some(1), Some(2), Some(3)], vec![Some(4)]],
        );
        let second = (vec![named(9, bar(0, 1, 0))], vec![vec![Some(5)], vec![]]);
        let mut got: Vec<usize> = hidden([first, second], 2).into_iter().collect();
        got.sort_unstable();
        assert_eq!(got, [1, 2, 3, 4, 7]);
    }
}
