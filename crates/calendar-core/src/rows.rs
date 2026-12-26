//! Which of a row of days' bars and lines fit in the rows there are: the weeks of a month and the
//! all-day row. Bars and lines take rows of one height.

use std::collections::HashSet;

use crate::pack::Bar;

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

    fn day(lines: &[usize], more: usize, more_row: Option<usize>) -> Day {
        Day {
            lines: lines.to_vec(),
            more,
            more_row,
        }
    }

    #[test]
    fn each_day_uses_the_rows_its_own_bars_leave() {
        // Day 0 is under three bars, day 1 under one, day 2 under none.
        let bars = [bar(0, 2, 0), bar(0, 1, 1), bar(0, 1, 2)];
        let got = fit(&bars, &[1, 3, 4], 4);
        assert_eq!(got.bars, [true, true, true]);
        assert_eq!(
            got.days,
            [
                day(&[3], 0, None),
                day(&[1, 2, 3], 0, None),
                day(&[0, 1, 2, 3], 0, None),
            ]
        );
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

    #[test]
    fn lines_fill_the_rows_above_a_lower_bar() {
        let got = fit(&[bar(0, 1, 2)], &[3], 4);
        assert_eq!(got.days, [day(&[0, 1, 3], 0, None)]);
    }

    #[test]
    fn an_exact_fit_shows_no_count_and_one_more_line_shows_two() {
        assert_eq!(fit(&[], &[3], 3).days, [day(&[0, 1, 2], 0, None)]);
        assert_eq!(fit(&[], &[4], 3).days, [day(&[0, 1], 2, Some(2))]);
    }

    #[test]
    fn with_no_row_at_all_everything_is_counted() {
        let got = fit(&[bar(0, 1, 0)], &[2, 0], 0);
        assert_eq!(got.bars, [false]);
        assert_eq!(got.days, [day(&[], 3, None), day(&[], 0, None)]);
    }

    #[test]
    fn bars_that_do_not_fit_are_counted_on_each_day_they_cover() {
        let bars = [bar(0, 2, 0), bar(0, 1, 1), bar(0, 2, 2)];
        let got = fit(&bars, &[0, 0], 2);
        // Day 0 has no free row for its count, so its lower bar makes way.
        assert_eq!(got.bars, [true, false, false]);
        assert_eq!(got.days, [day(&[], 2, Some(1)), day(&[], 1, Some(1))]);
    }

    #[test]
    fn a_bar_that_makes_way_frees_its_row_on_its_other_days() {
        // One row: the bar over both days goes because day 0 has a line to count.
        let got = fit(&[bar(0, 2, 0)], &[1, 0], 1);
        assert_eq!(got.bars, [false]);
        assert_eq!(got.days, [day(&[], 2, Some(0)), day(&[], 1, Some(0))]);
    }

    /// The week of December 27: two events on Tuesday, one on Wednesday, four one-day bars on Friday.
    #[test]
    fn a_day_with_things_shows_a_line_or_a_count_at_every_height() {
        let bars = [bar(5, 1, 0), bar(5, 1, 1), bar(5, 1, 2), bar(5, 1, 3)];
        let lines = [0, 0, 2, 1, 0, 0, 0];
        let week = |rows| {
            let got = fit(&bars, &lines, rows);
            (got.bars, [2, 3, 5].map(|d: usize| got.days[d].clone()))
        };
        assert_eq!(
            week(0),
            (
                vec![false; 4],
                [day(&[], 2, None), day(&[], 1, None), day(&[], 4, None)]
            )
        );
        assert_eq!(
            week(1),
            (
                vec![false; 4],
                [
                    day(&[], 2, Some(0)),
                    day(&[0], 0, None),
                    day(&[], 4, Some(0))
                ]
            )
        );
        assert_eq!(
            week(2),
            (
                vec![true, false, false, false],
                [
                    day(&[0, 1], 0, None),
                    day(&[0], 0, None),
                    day(&[], 3, Some(1))
                ]
            )
        );
        assert_eq!(
            week(4),
            (
                vec![true; 4],
                [day(&[0, 1], 0, None), day(&[0], 0, None), day(&[], 0, None)]
            )
        );
    }

    #[test]
    fn the_count_goes_above_a_bar_that_fills_the_lowest_row() {
        let got = fit(&[bar(0, 1, 2)], &[4], 3);
        assert_eq!(got.bars, [true]);
        assert_eq!(got.days, [day(&[0], 3, Some(1))]);
    }

    #[test]
    fn a_narrow_day_column_has_a_letter_and_a_circle_that_fit_it() {
        let head = |initial, circle| DayHead { initial, circle };
        // The week at 600 wide beside the sidebar, at 360 wide, and with two hour columns there.
        assert_eq!(day_head(38.0), head(true, 24.0));
        assert_eq!(day_head(39.0), head(true, 25.0));
        assert_eq!(day_head(30.0), head(true, 18.0));
        assert_eq!(day_head(60.0), head(true, 32.0));
        assert_eq!(day_head(71.0), head(true, 32.0));
        assert_eq!(day_head(72.0), head(false, 32.0));
    }
}
