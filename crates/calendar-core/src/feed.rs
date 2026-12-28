//! The panel applet's events: what each calendar last answered, or what the window's copy holds of it until
//! then, for the month on show and for today and tomorrow.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};

use crate::Entry;

/// The entries of several calendars, each replaced on its own.
#[derive(Debug, Default)]
pub struct Feed {
    by_calendar: BTreeMap<String, Vec<Entry>>,
    all: Vec<Entry>,
}

impl Feed {
    pub fn set(&mut self, calendar: String, entries: Vec<Entry>) {
        self.by_calendar.insert(calendar, entries);
        self.rebuild();
    }

    /// Drops the calendars `keep` refuses.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.by_calendar.retain(|uid, _| keep(uid));
        self.rebuild();
    }

    pub fn entries(&self) -> &[Entry] {
        &self.all
    }

    fn rebuild(&mut self) {
        self.all = self.by_calendar.values().flatten().cloned().collect();
    }
}

/// The read whose answers are wanted: its range, and the calendars still to answer.
#[derive(Debug, Default)]
pub struct Asked {
    range: Option<(DateTime<Utc>, DateTime<Utc>)>,
    waiting: BTreeSet<String>,
}

impl Asked {
    pub fn ask(&mut self, from: DateTime<Utc>, to: DateTime<Utc>, calendars: Vec<String>) {
        self.range = Some((from, to));
        self.waiting = calendars.into_iter().collect();
    }

    /// Takes that `calendar` answered for [from, to). None when another range is wanted now; else whether
    /// every calendar has answered. An answer to an earlier read of the same range counts, so that a slow
    /// calendar is not starved by reads asked for while it answers.
    pub fn answer(
        &mut self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        calendar: &str,
    ) -> Option<bool> {
        if self.range != Some((from, to)) {
            return None;
        }
        self.waiting.remove(calendar);
        Some(self.waiting.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use chrono_tz::America::New_York;
    use eds_calendar::ical::parse_events;

    use super::*;
    use crate::make_entry;

    fn entries(title: &str) -> Vec<Entry> {
        let text = format!(
            "BEGIN:VEVENT\r\nUID:{title}\r\nSUMMARY:{title}\r\nDTSTART:20270310T150000Z\r\n\
DTEND:20270310T160000Z\r\nEND:VEVENT\r\n"
        );
        parse_events(&text, New_York)
            .into_iter()
            .map(|e| make_entry(e, New_York))
            .collect()
    }

    fn titles(f: &Feed) -> Vec<&str> {
        f.entries()
            .iter()
            .map(|e| e.event.summary.as_str())
            .collect()
    }

    #[test]
    fn each_calendar_replaces_only_its_own_entries_and_a_gone_one_leaves() {
        let mut f = Feed::default();
        f.set("a".into(), entries("kept"));
        f.set("b".into(), entries("old"));
        f.set("b".into(), entries("new"));
        assert_eq!(titles(&f), ["kept", "new"]);
        f.retain(|uid| uid == "b");
        assert_eq!(titles(&f), ["new"]);
    }
}
