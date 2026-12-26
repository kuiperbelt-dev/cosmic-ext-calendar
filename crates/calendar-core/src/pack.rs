//! Placing things on a grid: bars that span days (the all-day row, the weeks of a month) and
//! timed events that overlap inside one day column.

/// Something that covers days `first..=last`, counted from the first visible day. Either end may lie
/// outside the visible columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub id: usize,
    pub first: i64,
    pub last: i64,
}

/// A span placed in a row of the bars area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub id: usize,
    /// The first visible column it covers.
    pub col: usize,
    /// How many visible columns it covers.
    pub span: usize,
    pub row: usize,
    /// It began before the first visible column.
    pub cut_start: bool,
    /// It goes on after the last visible column.
    pub cut_end: bool,
}

/// Puts spans into rows, top to bottom, so no two bars in a row share a column. Earlier starts and
/// longer spans go first; ties keep the input order. Spans outside `0..cols` are dropped.
pub fn pack_bars(spans: &[Span], cols: usize) -> Vec<Bar> {
    let last_col = cols as i64 - 1;
    let mut order: Vec<&Span> = spans
        .iter()
        .filter(|s| s.last >= 0 && s.first <= last_col && s.first <= s.last)
        .collect();
    order.sort_by_key(|s| (s.first.max(0), -(s.last - s.first), s.id));
    // The last column each row is busy up to, inclusive.
    let mut rows: Vec<i64> = Vec::new();
    let mut out = Vec::new();
    for s in order {
        let (a, b) = (s.first.max(0), s.last.min(last_col));
        let row = rows.iter().position(|busy| *busy < a).unwrap_or_else(|| {
            rows.push(-1);
            rows.len() - 1
        });
        rows[row] = b;
        out.push(Bar {
            id: s.id,
            col: a as usize,
            span: (b - a + 1) as usize,
            row,
            cut_start: s.first < 0,
            cut_end: s.last > last_col,
        });
    }
    out
}

/// A timed event of one day: minutes from midnight, `end` exclusive and at most 1440.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timed {
    pub id: usize,
    pub start: u32,
    pub end: u32,
}

/// Where an event sits across its column, as fractions of the column's width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub id: usize,
    pub left: f32,
    pub width: f32,
}

/// How far each overlapping event is pushed in, as a fraction of the width; at most two steps.
const CASCADE_STEP: f32 = 1.0 / 3.0;
const CASCADE_MAX_STEPS: usize = 2;
/// An event shorter than this still takes this long when deciding what overlaps.
pub const MIN_MINUTES: u32 = 30;

/// Cascades overlapping events: an event that starts while an earlier one is still running starts a
/// third of the width further in, up to two thirds. Events that do not overlap use the full width.
pub fn cascade(items: &[Timed]) -> Vec<Placed> {
    let mut order: Vec<&Timed> = items.iter().collect();
    order.sort_by_key(|t| (t.start, std::cmp::Reverse(t.end), t.id));
    // (end, lane) of the events still running.
    let mut active: Vec<(u32, usize)> = Vec::new();
    let mut out = Vec::new();
    for t in order {
        active.retain(|(end, _)| *end > t.start);
        let lane = (0..)
            .find(|l| !active.iter().any(|(_, a)| a == l))
            .expect("a free lane");
        active.push((t.end.max(t.start + MIN_MINUTES), lane));
        let step = lane.min(CASCADE_MAX_STEPS) as f32 * CASCADE_STEP;
        out.push(Placed {
            id: t.id,
            left: step,
            width: 1.0 - step,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: usize, first: i64, last: i64) -> Span {
        Span { id, first, last }
    }

    fn at(bars: &[Bar], id: usize) -> (usize, usize, usize) {
        let b = bars.iter().find(|b| b.id == id).unwrap();
        (b.col, b.span, b.row)
    }

    #[test]
    fn bars_that_share_a_day_go_to_different_rows() {
        let bars = pack_bars(&[s(0, 1, 3), s(1, 2, 2), s(2, 4, 5), s(3, 3, 4)], 7);
        assert_eq!(at(&bars, 0), (1, 3, 0));
        assert_eq!(at(&bars, 1), (2, 1, 1));
        // Bar 0 still covers column 3, so bar 3 takes row 1, which is free from column 3 on.
        assert_eq!(at(&bars, 3), (3, 2, 1));
        // Bar 0 has ended by column 4, so row 0 is free again.
        assert_eq!(at(&bars, 2), (4, 2, 0));
    }

    #[test]
    fn a_longer_bar_starting_the_same_day_goes_first() {
        let bars = pack_bars(&[s(0, 2, 2), s(1, 2, 5)], 7);
        assert_eq!(at(&bars, 1).2, 0);
        assert_eq!(at(&bars, 0).2, 1);
    }

    #[test]
    fn a_bar_is_cut_at_the_edges_and_says_so() {
        let bars = pack_bars(&[s(0, -3, 1), s(1, 5, 9), s(2, -2, 12)], 7);
        let b0 = bars.iter().find(|b| b.id == 0).unwrap();
        assert_eq!(
            (b0.col, b0.span, b0.cut_start, b0.cut_end),
            (0, 2, true, false)
        );
        let b1 = bars.iter().find(|b| b.id == 1).unwrap();
        assert_eq!(
            (b1.col, b1.span, b1.cut_start, b1.cut_end),
            (5, 2, false, true)
        );
        let b2 = bars.iter().find(|b| b.id == 2).unwrap();
        assert_eq!(
            (b2.col, b2.span, b2.cut_start, b2.cut_end),
            (0, 7, true, true)
        );
    }

    #[test]
    fn a_span_outside_the_columns_is_dropped() {
        assert!(pack_bars(&[s(0, -5, -1), s(1, 7, 9)], 7).is_empty());
        // One column wide view: a span ending on column 0 stays.
        assert_eq!(pack_bars(&[s(0, -1, 0)], 1).len(), 1);
    }

    fn t(id: usize, start: u32, end: u32) -> Timed {
        Timed { id, start, end }
    }

    fn placed(p: &[Placed], id: usize) -> (f32, f32) {
        let x = p.iter().find(|x| x.id == id).unwrap();
        (x.left, x.width)
    }

    #[test]
    fn events_that_do_not_overlap_use_the_whole_column() {
        let p = cascade(&[t(0, 540, 600), t(1, 600, 660)]);
        assert_eq!(placed(&p, 0), (0.0, 1.0));
        assert_eq!(placed(&p, 1), (0.0, 1.0));
    }

    #[test]
    fn a_later_overlapping_event_starts_a_third_further_in() {
        let p = cascade(&[t(0, 780, 870), t(1, 810, 870)]);
        assert_eq!(placed(&p, 0), (0.0, 1.0));
        let (left, width) = placed(&p, 1);
        assert!((left - 1.0 / 3.0).abs() < 1e-6 && (width - 2.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn the_cascade_stops_after_two_steps_and_resets_when_the_cluster_ends() {
        let p = cascade(&[
            t(0, 600, 700),
            t(1, 610, 700),
            t(2, 620, 700),
            t(3, 630, 700),
            t(4, 800, 830),
        ]);
        assert!((placed(&p, 2).0 - 2.0 / 3.0).abs() < 1e-6);
        assert!((placed(&p, 3).0 - 2.0 / 3.0).abs() < 1e-6);
        assert_eq!(placed(&p, 4), (0.0, 1.0));
    }

    #[test]
    fn a_lane_frees_up_when_its_event_ends() {
        // 0 runs 10:00-12:00, 1 runs 10:30-11:00, 2 starts 11:00 and takes 1's lane again.
        let p = cascade(&[t(0, 600, 720), t(1, 630, 660), t(2, 660, 690)]);
        assert_eq!(placed(&p, 1).0, placed(&p, 2).0);
        assert!(placed(&p, 2).0 > 0.0);
    }

    #[test]
    fn a_zero_length_event_still_blocks_its_slot_for_the_next_one() {
        let p = cascade(&[t(0, 600, 600), t(1, 610, 640)]);
        assert!(placed(&p, 1).0 > 0.0);
    }
}
