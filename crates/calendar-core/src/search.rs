//! Finding events by their words: title, place, notes and the people invited.

use std::collections::HashMap;

use chrono::NaiveDate;

use crate::model::Entry;

/// What a search found, ready for a list.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// Matches on `today` or later, soonest first.
    pub upcoming: Vec<Entry>,
    /// Matches that are over, latest first.
    pub earlier: Vec<Entry>,
    /// Matches left out to keep the list short.
    pub more: usize,
}

impl Found {
    pub fn len(&self) -> usize {
        self.upcoming.len() + self.earlier.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The match at `i`, counting through `upcoming` and then `earlier`.
    pub fn get(&self, i: usize) -> Option<&Entry> {
        self.upcoming
            .get(i)
            .or_else(|| self.earlier.get(i.checked_sub(self.upcoming.len())?))
    }
}

/// Events with their searchable words prepared, so each keystroke only compares.
#[derive(Default)]
pub struct Index {
    items: Vec<(String, Entry)>,
}

fn haystack(e: &Entry) -> String {
    let ev = &e.event;
    let mut parts = vec![
        ev.summary.as_str(),
        ev.location.as_str(),
        ev.description.as_str(),
    ];
    for p in ev.organizer.iter().chain(&ev.attendees) {
        parts.push(p.name.as_str());
        parts.push(p.email.as_str());
    }
    // A line break between fields keeps one word from matching across two of them.
    parts.join("\n").to_lowercase()
}

impl Index {
    pub fn new(entries: Vec<Entry>) -> Index {
        Index {
            items: entries.into_iter().map(|e| (haystack(&e), e)).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The events that hold every word of `query`, in calendars `shown` accepts. The occurrences of a
    /// series that match alike count once: the next one, or the last one when the series is over. At
    /// most `limit` are listed, upcoming ones first. A query without words finds nothing.
    pub fn find(
        &self,
        query: &str,
        today: NaiveDate,
        limit: usize,
        shown: impl Fn(&str) -> bool,
    ) -> Found {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Found::default();
        }
        let mut series: HashMap<(&str, &str, &str), &Entry> = HashMap::new();
        let mut single: Vec<&Entry> = Vec::new();
        for (text, e) in &self.items {
            if !shown(&e.key.source) || !words.iter().all(|w| text.contains(w)) {
                continue;
            }
            if !e.event.repeats {
                single.push(e);
                continue;
            }
            let like = (e.key.source.as_str(), e.key.uid.as_str(), text.as_str());
            let kept = series.entry(like).or_insert(e);
            let better = match (e.last >= today, kept.last >= today) {
                (true, true) => e.start < kept.start,
                (false, false) => e.start > kept.start,
                (ahead, _) => ahead,
            };
            if better {
                *kept = e;
            }
        }
        single.extend(series.into_values());
        let (mut upcoming, mut earlier): (Vec<&Entry>, Vec<&Entry>) =
            single.into_iter().partition(|e| e.last >= today);
        let order = |a: &&Entry, b: &&Entry| {
            (a.start, &a.event.summary, &a.key.uid).cmp(&(b.start, &b.event.summary, &b.key.uid))
        };
        upcoming.sort_by(order);
        earlier.sort_by(|a, b| order(b, a));
        let total = upcoming.len() + earlier.len();
        upcoming.truncate(limit);
        earlier.truncate(limit - upcoming.len());
        let more = total - upcoming.len() - earlier.len();
        Found {
            upcoming: upcoming.into_iter().cloned().collect(),
            earlier: earlier.into_iter().cloned().collect(),
            more,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::make_entry;
    use chrono_tz::America::New_York;
    use eds_calendar::ical::parse_events;

    #[test]
    fn title_place_notes_and_guests_are_searched_without_regard_to_case() {
        let entry = |uid: &str, day: &str, body: &str| {
            let text = format!(
                "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART;VALUE=DATE:{day}\r\n{body}\r\nEND:VEVENT\r\n"
            );
            make_entry(parse_events(&text, New_York).remove(0), New_York)
        };
        let all = vec![
            entry("t", "20270311", "SUMMARY:Harbor walk"),
            entry("p", "20270312", "LOCATION:HARBOR Room"),
            entry("n", "20270313", "DESCRIPTION:meet at the harbor"),
            entry(
                "g",
                "20270314",
                "ATTENDEE;CN=Pat Harbor:mailto:pat@example.test",
            ),
            entry("no", "20270315", "SUMMARY:Dentist"),
        ];
        let today = NaiveDate::from_ymd_opt(2027, 3, 10).unwrap();
        let found = Index::new(all).find("harbor", today, 100, |_| true);
        let uids: Vec<&str> = found.upcoming.iter().map(|e| e.key.uid.as_str()).collect();
        assert_eq!(uids, ["t", "p", "n", "g"]);
    }
}
