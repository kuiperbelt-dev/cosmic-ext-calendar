//! The event a notification asks to be shown: `--show-event SOURCE UID RID START`.

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use eds_calendar::write::rid_of;

use crate::model::{Entry, EventKey};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Show {
    pub source: String,
    pub uid: String,
    /// The occurrence's identifier in its series; empty for an event that does not repeat.
    pub rid: String,
    /// When the occurrence starts.
    pub start: DateTime<Utc>,
}

impl Show {
    /// The four words after `--show-event`; None when they are not those.
    pub fn parse(words: &[String]) -> Option<Show> {
        let [source, uid, rid, start] = words else {
            return None;
        };
        if source.is_empty() || uid.is_empty() {
            return None;
        }
        Some(Show {
            source: source.clone(),
            uid: uid.clone(),
            rid: rid.clone(),
            start: DateTime::parse_from_rfc3339(start)
                .ok()?
                .with_timezone(&Utc),
        })
    }

    /// The words [`Show::parse`] reads.
    pub fn words(&self) -> [String; 4] {
        [
            self.source.clone(),
            self.uid.clone(),
            self.rid.clone(),
            self.start.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        ]
    }

    /// The day the views have to show for it.
    pub fn day(&self, zone: Tz) -> NaiveDate {
        self.start.with_timezone(&zone).date_naive()
    }

    /// The occurrence asked for among `entries`: the one that starts then, else the one its identifier
    /// names, else one of the same event on that day.
    pub fn find(&self, entries: &[Entry], zone: Tz) -> Option<EventKey> {
        let day = self.day(zone);
        let mine = || {
            entries
                .iter()
                .filter(|e| e.key.source == self.source && e.key.uid == self.uid)
        };
        mine()
            .find(|e| e.event.start_utc() == self.start)
            .or_else(|| mine().find(|e| !self.rid.is_empty() && rid_of(&e.event) == self.rid))
            .or_else(|| mine().find(|e| e.first <= day && day <= e.last))
            .map(|e| e.key.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::make_entry;
    use chrono_tz::America::New_York;
    use eds_calendar::ical::parse_events;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    fn entry(source: &str, uid: &str, start: &str) -> Entry {
        let text = format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART;TZID=America/New_York:{start}\r\nDURATION:PT1H\r\nEND:VEVENT\r\n"
        );
        let mut e = parse_events(&text, New_York).remove(0);
        e.source = source.into();
        make_entry(e, New_York)
    }

    #[test]
    fn the_four_words_are_read_and_anything_else_is_not() {
        let s = Show::parse(&words(&["src", "a", "", "2027-03-11T15:00:00Z"])).unwrap();
        assert_eq!(
            (s.source.as_str(), s.uid.as_str(), s.rid.as_str()),
            ("src", "a", "")
        );
        assert_eq!(s.start.to_rfc3339(), "2027-03-11T15:00:00+00:00");
        assert_eq!(s.words()[3], "2027-03-11T15:00:00Z");
        assert_eq!(Show::parse(&words(&["src", "a", ""])), None);
        assert_eq!(Show::parse(&words(&["src", "a", "", "tomorrow"])), None);
        assert_eq!(
            Show::parse(&words(&["", "a", "", "2027-03-11T15:00:00Z"])),
            None
        );
    }

    #[test]
    fn the_day_is_the_one_in_the_shown_zone() {
        let s = Show::parse(&words(&["src", "a", "", "2027-03-12T03:00:00Z"])).unwrap();
        assert_eq!(
            s.day(New_York),
            NaiveDate::from_ymd_opt(2027, 3, 11).unwrap()
        );
    }

    #[test]
    fn the_occurrence_that_starts_then_wins_over_others_of_the_series_and_calendars() {
        let entries = [
            entry("other", "a", "20270311T100000"),
            entry("src", "a", "20270310T100000"),
            entry("src", "a", "20270311T100000"),
        ];
        let s = Show::parse(&words(&["src", "a", "", "2027-03-11T15:00:00Z"])).unwrap();
        assert_eq!(s.find(&entries, New_York), Some(entries[2].key.clone()));
    }

    #[test]
    fn an_occurrence_moved_since_is_found_on_its_day_and_an_absent_one_is_not() {
        let entries = [entry("src", "a", "20270311T140000")];
        let s = Show::parse(&words(&["src", "a", "", "2027-03-11T15:00:00Z"])).unwrap();
        assert_eq!(s.find(&entries, New_York), Some(entries[0].key.clone()));
        let other_day = Show::parse(&words(&["src", "a", "", "2027-03-20T15:00:00Z"])).unwrap();
        assert_eq!(other_day.find(&entries, New_York), None);
        let other_uid = Show::parse(&words(&["src", "b", "", "2027-03-11T15:00:00Z"])).unwrap();
        assert_eq!(other_uid.find(&entries, New_York), None);
    }
}
