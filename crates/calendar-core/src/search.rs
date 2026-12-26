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

    fn entry(source: &str, uid: &str, day: &str, body: &str) -> Entry {
        let text = format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART;VALUE=DATE:{day}\r\n{body}END:VEVENT\r\n"
        );
        let mut e = parse_events(&text, New_York).remove(0);
        e.source = source.into();
        make_entry(e, New_York)
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, 10).unwrap()
    }

    fn uids(list: &[Entry]) -> Vec<&str> {
        list.iter().map(|e| e.key.uid.as_str()).collect()
    }

    fn find(entries: Vec<Entry>, query: &str) -> Found {
        Index::new(entries).find(query, today(), 100, |_| true)
    }

    #[test]
    fn title_place_notes_and_guests_are_searched_without_regard_to_case() {
        let all = || {
            vec![
                entry("a", "t", "20270311", "SUMMARY:Harbor walk\r\n"),
                entry("a", "p", "20270312", "LOCATION:HARBOR Room\r\n"),
                entry("a", "n", "20270313", "DESCRIPTION:meet at the harbor\r\n"),
                entry(
                    "a",
                    "g",
                    "20270314",
                    "ATTENDEE;CN=Pat Harbor:mailto:pat@example.test\r\n",
                ),
                entry(
                    "a",
                    "m",
                    "20270315",
                    "ATTENDEE:mailto:x@harbor.example.test\r\n",
                ),
                entry(
                    "a",
                    "o",
                    "20270316",
                    "ORGANIZER;CN=Harbor Office:mailto:o@example.test\r\n",
                ),
                entry("a", "no", "20270317", "SUMMARY:Dentist\r\n"),
            ]
        };
        assert_eq!(
            uids(&find(all(), "harbor").upcoming),
            ["t", "p", "n", "g", "m", "o"]
        );
        assert!(find(all(), "   ").is_empty());
    }

    #[test]
    fn every_word_has_to_be_somewhere_in_the_event() {
        let all = || {
            vec![
                entry(
                    "a",
                    "both",
                    "20270311",
                    "SUMMARY:Design review\r\nLOCATION:Harbor\r\n",
                ),
                entry("a", "one", "20270312", "SUMMARY:Design\r\n"),
                // The end of one field and the start of the next are not one word.
                entry("a", "split", "20270313", "SUMMARY:har\r\nLOCATION:bor\r\n"),
            ]
        };
        assert_eq!(uids(&find(all(), "harbor design").upcoming), ["both"]);
        assert_eq!(uids(&find(all(), "harbor").upcoming), ["both"]);
    }

    #[test]
    fn upcoming_matches_come_soonest_first_and_past_ones_latest_first() {
        let f = find(
            vec![
                entry("a", "old", "20260105", "SUMMARY:run\r\n"),
                entry("a", "later", "20270401", "SUMMARY:run\r\n"),
                entry("a", "today", "20270310", "SUMMARY:run\r\n"),
                entry("a", "yesterday", "20270309", "SUMMARY:run\r\n"),
            ],
            "run",
        );
        assert_eq!(uids(&f.upcoming), ["today", "later"]);
        assert_eq!(uids(&f.earlier), ["yesterday", "old"]);
        assert_eq!(f.get(2).map(|e| e.key.uid.as_str()), Some("yesterday"));
        assert!(f.get(4).is_none());
    }

    #[test]
    fn a_series_counts_once_by_its_next_occurrence_or_else_its_last() {
        let series = |uid: &str, days: &[&str]| -> Vec<Entry> {
            days.iter()
                .map(|d| {
                    let mut e = entry("a", uid, d, "SUMMARY:standup\r\n");
                    e.event.repeats = true;
                    e
                })
                .collect()
        };
        let mut all = series("live", &["20270301", "20270315", "20270311", "20270322"]);
        all.extend(series("over", &["20260101", "20260301", "20260201"]));
        let f = find(all, "standup");
        let days = |l: &[Entry]| l.iter().map(|e| e.first.to_string()).collect::<Vec<_>>();
        assert_eq!(days(&f.upcoming), ["2027-03-11"]);
        assert_eq!(days(&f.earlier), ["2026-03-01"]);
        assert_eq!(f.more, 0);
    }

    #[test]
    fn hidden_calendars_are_left_out_and_a_long_list_is_cut() {
        let all: Vec<Entry> = ["20270311", "20270312", "20270313", "20260101", "20260102"]
            .iter()
            .map(|d| entry("a", d, d, "SUMMARY:x\r\n"))
            .chain([entry("b", "hidden", "20270311", "SUMMARY:x\r\n")])
            .collect();
        let f = Index::new(all).find("x", today(), 4, |s| s != "b");
        assert_eq!(uids(&f.upcoming), ["20270311", "20270312", "20270313"]);
        assert_eq!(uids(&f.earlier), ["20260102"]);
        assert_eq!(f.more, 1);
    }
}
