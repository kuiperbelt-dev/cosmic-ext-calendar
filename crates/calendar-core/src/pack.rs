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

/// Events that start this close together, in minutes, would print their titles on each other.
const TITLE_MINUTES: u32 = 40;

/// Lays out overlapping events. Those whose titles would meet stand side by side; a later one starts a
/// third of the width further in, up to two thirds, over the earlier ones. Events that do not overlap use
/// the full width.
pub fn cascade(items: &[Timed]) -> Vec<Placed> {
    let mut order: Vec<&Timed> = items.iter().collect();
    order.sort_by_key(|t| (t.start, std::cmp::Reverse(t.end), t.id));
    let until = |t: &Timed| t.end.max(t.start + MIN_MINUTES);
    // Runs of overlapping events that each start soon after the one before.
    let mut groups: Vec<Vec<&Timed>> = Vec::new();
    for t in order {
        match groups.last_mut() {
            Some(group)
                if group
                    .last()
                    .is_some_and(|p| t.start - p.start < TITLE_MINUTES)
                    && group.iter().any(|p| until(p) > t.start) =>
            {
                group.push(t);
            }
            _ => groups.push(vec![t]),
        }
    }
    // (end, lane) of the groups still running.
    let mut active: Vec<(u32, usize)> = Vec::new();
    let mut out = Vec::new();
    for group in groups {
        let start = group[0].start;
        active.retain(|(end, _)| *end > start);
        let lane = (0..)
            .find(|l| !active.iter().any(|(_, a)| a == l))
            .expect("a free lane");
        let end = group.iter().map(|t| until(t)).max().unwrap_or(start);
        active.push((end, lane));
        let step = lane.min(CASCADE_MAX_STEPS) as f32 * CASCADE_STEP;
        // Each member takes the first column that is free when it starts.
        let mut columns: Vec<u32> = Vec::new();
        let at: Vec<usize> = group
            .iter()
            .map(|t| {
                let free = columns.iter().position(|end| *end <= t.start);
                let column = free.unwrap_or(columns.len());
                match free {
                    Some(c) => columns[c] = until(t),
                    None => columns.push(until(t)),
                }
                column
            })
            .collect();
        let width = (1.0 - step) / columns.len() as f32;
        out.extend(group.iter().zip(at).map(|(t, column)| Placed {
            id: t.id,
            left: step + column as f32 * width,
            width,
        }));
    }
    out
}
