//! The repeat dropdown's rows, and which of them a rule selects. `reminders_core::meaning` reads the rule.

use chrono::{Duration, NaiveDate, Weekday};
use chrono_tz::Tz;
use eds_calendar::Repeat;
use reminders_core::meaning::Plain;

use crate::custom::Custom;
pub use reminders_core::meaning::{End, Meaning, Shape};

/// What `rule` says of a series starting on `start` in `tz`. A series with several rules, one a line, says
/// nothing a few words can.
pub fn read(rule: &str, start: NaiveDate, tz: Tz) -> Meaning {
    if rule.contains('\n') {
        return Meaning {
            shape: Shape::Custom,
            end: End::Never,
        };
    }
    reminders_core::meaning::read(rule, start, tz)
}

/// `meaning` of a series whose dates are `later` days after the shown ones, in the shown dates.
pub fn shown(mut meaning: Meaning, later: i64) -> Meaning {
    if later == 0 {
        return meaning;
    }
    let by = (-later).rem_euclid(7);
    let turned = |days: &[Weekday]| {
        let mut days: Vec<Weekday> = days
            .iter()
            .map(|d| (0..by).fold(*d, |d, _| d.succ()))
            .collect();
        days.sort_by_key(Weekday::num_days_from_monday);
        days
    };
    meaning.shape = match meaning.shape {
        Shape::Weeks(n, days) => Shape::Weeks(n, turned(&days)),
        Shape::Weekdays => {
            use Weekday::{Fri, Mon, Thu, Tue, Wed};
            Shape::Weeks(1, turned(&[Mon, Tue, Wed, Thu, Fri]))
        }
        other => other,
    };
    if let End::Until(last) = meaning.end {
        meaning.end = End::Until(last - Duration::days(later));
    }
    meaning
}

/// The dropdown's plain rows, in order.
pub const PLAIN: [Repeat; 6] = [
    Repeat::Never,
    Repeat::Daily,
    Repeat::Weekdays,
    Repeat::Weekly,
    Repeat::Monthly,
    Repeat::Yearly,
];

/// The plain row that says the same for a series starting on `start`.
pub fn row(meaning: &Meaning, start: NaiveDate) -> Option<Repeat> {
    Some(match meaning.plain(start)? {
        Plain::Daily => Repeat::Daily,
        Plain::Weekdays => Repeat::Weekdays,
        Plain::Weekly => Repeat::Weekly,
        Plain::Monthly => Repeat::Monthly,
        Plain::Yearly => Repeat::Yearly,
    })
}

/// The repeat dropdown of one form: the plain rows, a row for a rule that neither they nor the custom
/// fields say, and "Custom…".
#[derive(Debug, PartialEq, Eq)]
pub struct Choices {
    /// What the event's own rule says when nothing else does: one more row after the plain ones.
    pub own: Option<Meaning>,
    pub selected: usize,
}

impl Choices {
    /// The row that opens the custom fields.
    pub fn custom(&self) -> usize {
        PLAIN.len() + usize::from(self.own.is_some())
    }
}

/// The dropdown for a form that has chosen `chosen`, or the custom fields when `custom`, on an event
/// whose stored rule is `own`. The series starts on `was` and the form moves that to `now`; the rule's
/// days move along, as saving moves them.
pub fn choices(
    own: Option<&str>,
    chosen: &Repeat,
    custom: bool,
    was: NaiveDate,
    now: NaiveDate,
    tz: Tz,
) -> Choices {
    let moved = own.map(|rule| {
        let mut m = read(&eds_calendar::follow_date(rule, was, now), now, tz);
        if let End::Until(last) = m.end {
            m.end = End::Until(last + (now - was));
        }
        m
    });
    let said = moved.as_ref().and_then(|m| row(m, now));
    let fields = own.is_some_and(|rule| Custom::read(rule, was, tz).is_some());
    let extra = moved.filter(|_| said.is_none() && !fields);
    let mut all = Choices {
        own: extra,
        selected: 0,
    };
    let at = |r: &Repeat| PLAIN.iter().position(|p| p == r);
    let untouched = own.is_some_and(|rule| *chosen == Repeat::from_rrule(Some(rule)));
    all.selected = match (custom, untouched, said) {
        (true, ..) => Some(all.custom()),
        (false, true, Some(said)) => at(&said),
        (false, true, None) => Some(PLAIN.len()),
        (false, false, _) => at(chosen),
    }
    .unwrap_or(0);
    all
}

/// What picking a row of the dropdown chooses.
#[derive(Debug, PartialEq, Eq)]
pub enum Picked {
    Rule(Repeat),
    Custom,
}

/// What row `index` stands for. The row that stands for the stored rule, plain or its own, gives that
/// rule back, so that it is saved as it was stored.
pub fn chosen(own: Option<&str>, index: usize, was: NaiveDate, tz: Tz) -> Option<Picked> {
    let stored = own.map(|rule| {
        let said = row(&read(rule, was, tz), was);
        let own_row = said.is_none() && Custom::read(rule, was, tz).is_none();
        (Repeat::from_rrule(Some(rule)), said, own_row)
    });
    let own_row = stored.as_ref().is_some_and(|(_, _, own_row)| *own_row);
    if index == PLAIN.len() + usize::from(own_row) {
        return Some(Picked::Custom);
    }
    Some(Picked::Rule(match (stored, PLAIN.get(index)) {
        (Some((stored, Some(said), _)), Some(plain)) if *plain == said => stored,
        (_, Some(plain)) => plain.clone(),
        (Some((stored, _, true)), None) if index == PLAIN.len() => stored,
        _ => return None,
    }))
}

#[cfg(test)]
mod tests;
