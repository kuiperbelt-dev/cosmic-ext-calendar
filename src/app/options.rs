//! What the editor's Repeat and Alert rows do.

use calendar_core::alerts::{self, Row};
use calendar_core::custom::{self, Custom, Ends, UNITS};
use calendar_core::repeat::Picked;

use super::App;

/// A change to the custom repeat's fields.
#[derive(Clone, Debug)]
pub enum CustomMsg {
    Every(String),
    Unit(usize),
    /// A weekday toggle, 0 for Monday.
    Day(usize),
    Month(usize),
    Ends(usize),
    Times(String),
}

pub const ENDS: [Ends; 3] = [Ends::Never, Ends::On, Ends::After];

/// A change to the alert rows.
#[derive(Clone, Debug)]
pub enum AlertMsg {
    /// Row `.0` picks entry `.1` of its list.
    Pick(usize, usize),
    Number(usize, String),
    Unit(usize, usize),
    Add,
}

/// What an entry of an alert row's list stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlertChoice {
    None,
    Offered(chrono::Duration),
    Custom,
    /// A stored time the list does not offer.
    Stored(chrono::Duration),
}

/// The list of one alert row, and which entry it shows. `row` is None before there is any.
pub fn alert_list(row: Option<&Row>, all_day: bool) -> (Vec<AlertChoice>, usize) {
    let offered = alerts::presets(all_day);
    let mut list = vec![AlertChoice::None];
    list.extend(offered.iter().map(|d| AlertChoice::Offered(*d)));
    list.push(AlertChoice::Custom);
    let at = match row {
        None => 0,
        Some(Row::Typed { .. }) => offered.len() + 1,
        Some(Row::Before(before)) => match offered.iter().position(|d| d == before) {
            Some(i) => i + 1,
            None => {
                list.push(AlertChoice::Stored(*before));
                list.len() - 1
            }
        },
    };
    (list, at)
}

impl App {
    pub(super) fn repeat_chosen(&mut self, at: usize) {
        let zone = self.model.zone;
        let Some(ed) = &mut self.editor else { return };
        let Some((was, now, tz)) = ed.rule_days(zone) else {
            return;
        };
        let later = ed.later();
        match calendar_core::repeat::chosen(ed.own_rule(), at, was, tz) {
            Some(Picked::Rule(rule)) => {
                ed.form.repeat = rule;
                ed.form.custom = None;
            }
            // The fields start from what was chosen, or a week.
            Some(Picked::Custom) if ed.form.custom.is_none() => {
                let chosen = ed.form.repeat.rrule();
                let fields = chosen
                    .and_then(|r| Custom::read(&eds_calendar::follow_date(&r, was, now), now, tz))
                    .map(|c| c.shifted(-later))
                    .unwrap_or_else(Custom::weekly);
                ed.form.custom = Some(fields);
            }
            _ => {}
        }
    }

    pub(super) fn on_custom(&mut self, m: CustomMsg) {
        let zone = self.model.zone;
        let Some(ed) = &mut self.editor else { return };
        let Some((_, now, _)) = ed.rule_days(zone) else {
            return;
        };
        let shown = now - chrono::Duration::days(ed.later());
        let Some(c) = &mut ed.form.custom else { return };
        match m {
            CustomMsg::Every(text) => c.every = text,
            CustomMsg::Times(text) => c.times = text,
            CustomMsg::Unit(i) => c.unit = UNITS.get(i).copied().unwrap_or(c.unit),
            CustomMsg::Ends(i) => c.ends = ENDS.get(i).copied().unwrap_or(c.ends),
            CustomMsg::Day(i) => c.toggle(i, shown),
            CustomMsg::Month(i) => {
                c.month = custom::month_choices(now)
                    .get(i)
                    .copied()
                    .unwrap_or(c.month);
            }
        }
    }

    pub(super) fn on_alert(&mut self, m: AlertMsg) {
        let Some(ed) = &mut self.editor else { return };
        let all_day = ed.form.all_day;
        let rows = &mut ed.form.alerts;
        match m {
            AlertMsg::Pick(at, entry) => {
                let choice = alert_list(rows.get(at), all_day).0.get(entry).cloned();
                let row = match choice {
                    Some(AlertChoice::None) => {
                        if at < rows.len() {
                            rows.remove(at);
                        }
                        return;
                    }
                    Some(AlertChoice::Offered(d) | AlertChoice::Stored(d)) => Row::Before(d),
                    Some(AlertChoice::Custom) => {
                        if matches!(rows.get(at), Some(Row::Typed { .. })) {
                            return;
                        }
                        Row::typed(all_day)
                    }
                    None => return,
                };
                match rows.get_mut(at) {
                    Some(old) => *old = row,
                    None => rows.push(row),
                }
            }
            AlertMsg::Number(at, text) => {
                if let Some(Row::Typed { number, .. }) = rows.get_mut(at) {
                    *number = text;
                }
            }
            AlertMsg::Unit(at, i) => {
                if let Some(Row::Typed { unit, .. }) = rows.get_mut(at)
                    && let Some(u) = alerts::units(all_day).get(i)
                {
                    *unit = *u;
                }
            }
            AlertMsg::Add => {
                // The first of the offered times that no row has.
                let taken = alerts::times(rows, all_day).unwrap_or_default();
                let offered = alerts::presets(all_day);
                let next = offered
                    .iter()
                    .skip(usize::from(!all_day))
                    .find(|d| !taken.contains(d));
                if let Some(next) = next {
                    rows.push(Row::Before(*next));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn a_rows_list_is_none_the_offers_custom_and_a_stored_time() {
        let m = Duration::minutes;
        let (list, at) = alert_list(None, false);
        assert_eq!((list.len(), at), (9, 0));
        assert_eq!(alert_list(Some(&Row::Before(m(10))), false).1, 3);
        let typed = Row::typed(false);
        assert_eq!(alert_list(Some(&typed), false).1, 8);
        let (list, at) = alert_list(Some(&Row::Before(m(-10))), false);
        assert_eq!((at, list.last()), (9, Some(&AlertChoice::Stored(m(-10)))));
        // All day: none, three mornings, custom.
        assert_eq!(alert_list(None, true).0.len(), 5);
    }
}
