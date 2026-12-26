//! What the model keeps for the next start, and how it takes it back.

use chrono::Duration;
use reminders_core::Extras;

use super::{Model, make_entry};
use crate::cache::{CalendarCopy, FORMAT, Snapshot};
use crate::range;

impl Model {
    /// The copy to keep, taken at `saved` seconds since 1970: None while a read is under way, or when what
    /// is stored does not cover the days the view shows around today.
    pub fn snapshot(&self, saved: i64) -> Option<Snapshot> {
        if self.loading() || self.sources.is_empty() {
            return None;
        }
        let (first, last) = range::visible(self.today, self.view, self.week_start);
        let (from, to) = self.covered?;
        if from > first || to < last + Duration::days(1) {
            return None;
        }
        let calendars = self
            .calendars()
            .filter_map(|s| {
                let entries = self.by_source.get(&s.uid)?;
                Some(CalendarCopy {
                    uid: s.uid.clone(),
                    writable: !self.server_read_only(&s.uid),
                    address: self
                        .scheduling
                        .get(&s.uid)
                        .map(|(a, _)| a.clone())
                        .unwrap_or_default(),
                    sends_invitations: self.sends_invitations(&s.uid),
                    events: entries.iter().map(|e| e.event.clone()).collect(),
                })
            })
            .collect();
        Some(Snapshot {
            format: FORMAT,
            saved,
            from,
            to,
            sources: self.sources.clone(),
            calendars,
            lists: self.tasks.dated(from, to),
        })
    }

    /// Shows the copy until EDS answers: its events and tasks take no changes, and nothing counts as read.
    pub fn restore(&mut self, copy: Snapshot, extras: &Extras) {
        self.set_sources(copy.sources);
        for c in copy.calendars {
            if self.source(&c.uid).is_none() {
                continue;
            }
            if !c.writable {
                self.read_only.insert(c.uid.clone());
            }
            self.scheduling
                .insert(c.uid.clone(), (c.address, c.sends_invitations));
            let zone = self.zone;
            let entries = c.events.into_iter().map(|e| make_entry(e, zone)).collect();
            self.by_source.insert(c.uid.clone(), entries);
            self.stale.insert(c.uid);
        }
        self.rebuild();
        let backends: Vec<(String, String)> = self
            .task_lists()
            .map(|s| (s.uid.clone(), s.backend.clone()))
            .collect();
        let lists = copy
            .lists
            .into_iter()
            .filter(|l| backends.iter().any(|(uid, _)| *uid == l.uid))
            .collect();
        self.tasks.restore(lists, self.zone, extras, |uid| {
            backends
                .iter()
                .find(|(id, _)| id == uid)
                .map(|(_, b)| b.clone())
                .unwrap_or_default()
        });
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use chrono::{NaiveDate, NaiveDateTime, Weekday};
    use chrono_tz::America::New_York;
    use eds_calendar::ical::parse_events;
    use eds_calendar::{CalendarRead, Event, Kind, RawTodo, Source, TaskRead};

    use super::*;
    use crate::cache::{MAX_AGE_SECS, load, save};
    use crate::range::ViewKind;
    use crate::tasks::TaskKey;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, day).unwrap()
    }

    fn at(day: NaiveDate, h: u32, m: u32) -> NaiveDateTime {
        day.and_hms_opt(h, m, 0).unwrap()
    }

    fn source(uid: &str, kind: Kind) -> Source {
        Source {
            uid: uid.into(),
            kind,
            name: uid.into(),
            color: Some("#e66100".into()),
            enabled: true,
            account: "river@example.test".into(),
            account_uid: "acct".into(),
            provider: "google".into(),
            status: String::new(),
            needs_sign_in: false,
            backend: "caldav".into(),
            order: 3,
        }
    }

    fn event(body: &str) -> Event {
        let text = format!("BEGIN:VEVENT\r\n{body}END:VEVENT\r\n");
        let mut e = parse_events(&text, New_York).remove(0);
        e.source = "a".into();
        e
    }

    /// An all-day event, an occurrence of a series, a moved one, and one written in London.
    fn events() -> Vec<Event> {
        let allday = event(
            "UID:break\r\nSUMMARY:Break\r\nDTSTART;VALUE=DATE:20270308\r\nDTEND;VALUE=DATE:20270311\r\n",
        );
        let mut occurrence = event(
            "UID:standup\r\nSUMMARY:Standup\r\nDTSTART;TZID=America/New_York:20270309T090000\r\n\
DTEND;TZID=America/New_York:20270309T091500\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\n",
        );
        occurrence.repeats = true;
        occurrence.series_rule = Some("FREQ=DAILY".into());
        let moved = event(
            "UID:standup\r\nSUMMARY:Standup late\r\nRECURRENCE-ID;TZID=America/New_York:20270310T090000\r\n\
DTSTART;TZID=America/New_York:20270310T100000\r\nDTEND;TZID=America/New_York:20270310T101500\r\n",
        );
        let london = event(
            "UID:call\r\nSUMMARY:Call\r\nDTSTART;TZID=Europe/London:20270311T150000\r\n\
DTEND;TZID=Europe/London:20270311T160000\r\nORGANIZER;CN=Tomas:mailto:tomas@example.test\r\n\
ATTENDEE;PARTSTAT=TENTATIVE:mailto:river@example.test\r\n",
        );
        vec![allday, occurrence, moved, london]
    }

    fn fresh() -> Model {
        let mut m = Model::new(New_York, Weekday::Sun, at(d(3, 10), 9, 41));
        m.view = ViewKind::Week;
        m
    }

    fn read(events: Vec<Event>) -> Result<CalendarRead, eds_calendar::Error> {
        Ok(CalendarRead {
            events,
            writable: true,
            address: "river@example.test".into(),
            sends_invitations: true,
        })
    }

    fn todos() -> Vec<RawTodo> {
        [
            ("due", "DUE;VALUE=DATE:20270310\r\n"),
            ("overdue", "DUE;VALUE=DATE:20270101\r\n"),
            (
                "old-done",
                "DUE;VALUE=DATE:20270101\r\nSTATUS:COMPLETED\r\n",
            ),
            ("someday", ""),
            ("later", "DUE;VALUE=DATE:20270901\r\n"),
        ]
        .into_iter()
        .map(|(uid, body)| RawTodo {
            uid: uid.into(),
            ics: format!("BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{uid}\r\n{body}END:VTODO\r\n"),
        })
        .collect()
    }

    /// Everything read: calendar `a` with the events, `b` empty, and the task list `t`.
    fn filled() -> Model {
        let mut m = fresh();
        m.set_sources(vec![
            source("a", Kind::Calendar),
            source("b", Kind::Calendar),
            source("t", Kind::TaskList),
        ]);
        let plan = m.plan_read(true).unwrap();
        m.apply(
            plan.seq,
            plan.from,
            plan.to,
            vec![("a".into(), read(events())), ("b".into(), read(vec![]))],
        );
        let tasks = TaskRead {
            todos: todos(),
            writable: true,
        };
        m.tasks.apply(
            vec![("t".into(), Ok(tasks))],
            New_York,
            &Extras::default(),
            |_| "caldav".into(),
        );
        m
    }

    fn shown(m: &Model) -> Vec<(String, NaiveDateTime, NaiveDateTime, bool)> {
        m.entries()
            .iter()
            .map(|e| (e.event.summary.clone(), e.start, e.end, e.as_bar))
            .collect()
    }

    fn restored(copy: Snapshot) -> Model {
        let mut m = fresh();
        m.restore(copy, &Extras::default());
        m
    }

    fn key(uid: &str) -> TaskKey {
        TaskKey {
            source: "t".into(),
            uid: uid.into(),
        }
    }

    #[test]
    fn a_copy_written_and_read_back_shows_the_same_events_and_dated_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().join("cache");
        save(&dir, &filled().snapshot(1000).unwrap()).unwrap();
        let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("shown.json")), 0o600);

        let m = restored(load(&dir, 2000).unwrap());
        assert_eq!(
            shown(&m),
            [
                ("Break".into(), at(d(3, 8), 0, 0), at(d(3, 11), 0, 0), true),
                (
                    "Standup".into(),
                    at(d(3, 9), 9, 0),
                    at(d(3, 9), 9, 15),
                    false
                ),
                (
                    "Standup late".into(),
                    at(d(3, 10), 10, 0),
                    at(d(3, 10), 10, 15),
                    false
                ),
                // 15:00 in London is 10:00 in New York before the clocks change.
                (
                    "Call".into(),
                    at(d(3, 11), 10, 0),
                    at(d(3, 11), 11, 0),
                    false
                ),
            ]
        );
        let standup = &m.entries()[1].event;
        assert!(standup.repeats && standup.series_rule.as_deref() == Some("FREQ=DAILY"));
        assert_eq!(
            eds_calendar::alarm::editable(&standup.alarms),
            [chrono::Duration::minutes(5)]
        );
        assert_eq!(m.entries()[2].key.replaces, Some(at(d(3, 10), 9, 0)));
        assert_eq!(m.entries()[3].event.attendees.len(), 1);
        assert!(m.sends_invitations("a"));
        for uid in ["due", "overdue"] {
            assert!(m.tasks.get(&key(uid)).is_some(), "{uid}");
        }
        for uid in ["old-done", "someday", "later"] {
            assert!(m.tasks.get(&key(uid)).is_none(), "{uid}");
        }
        assert!(!m.covers(d(3, 10)), "a copy was counted as read from EDS");
    }

    #[test]
    fn a_copy_takes_no_changes_until_each_calendar_answers() {
        let mut m = restored(filled().snapshot(0).unwrap());
        assert!(m.is_read_only("a") && m.is_read_only("b"));
        assert!(!m.tasks.caps("t").unwrap().writable);
        // A new event can still go to either: they are not read-only on the server.
        assert_eq!(m.writable_calendars().count(), 2);

        let plan = m.plan_read(true).unwrap();
        assert!(m.loading());
        m.apply(
            plan.seq,
            plan.from,
            plan.to,
            vec![("a".into(), read(vec![events().remove(0)]))],
        );
        assert!(!m.is_read_only("a") && m.is_read_only("b"));
        assert!(m.loading(), "b has not answered");
        assert_eq!(shown(&m).len(), 1, "a's answer replaces its copy");
        assert!(m.snapshot(0).is_none(), "nothing is kept mid-read");
        let err = eds_calendar::Error("timeout".into());
        m.apply(plan.seq, plan.from, plan.to, vec![("b".into(), Err(err))]);
        assert!(!m.loading(), "a failed calendar has answered");
        assert!(
            m.is_read_only("b"),
            "a failed calendar still shows the copy"
        );

        let tasks = TaskRead {
            todos: todos(),
            writable: true,
        };
        m.tasks.apply(
            vec![("t".into(), Ok(tasks))],
            New_York,
            &Extras::default(),
            |_| "caldav".into(),
        );
        assert!(m.tasks.caps("t").unwrap().writable);
    }

    #[test]
    fn a_calendar_or_list_that_is_gone_leaves_with_the_source_list() {
        let mut m = restored(filled().snapshot(0).unwrap());
        m.set_sources(vec![source("b", Kind::Calendar)]);
        assert!(m.entries().is_empty());
        assert!(m.tasks.get(&key("due")).is_none());
    }

    #[test]
    fn a_missing_broken_other_format_or_old_copy_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        assert!(load(dir, 0).is_none());
        fs::write(dir.join("shown.json"), b"{\"format\":1,\"saved\":0,").unwrap();
        assert!(load(dir, 0).is_none());
        let mut copy = filled().snapshot(1000).unwrap();
        save(dir, &copy).unwrap();
        assert!(load(dir, 1000 + MAX_AGE_SECS).is_some());
        assert!(load(dir, 1001 + MAX_AGE_SECS).is_none());
        copy.format += 1;
        save(dir, &copy).unwrap();
        assert!(load(dir, 1000).is_none());
    }

    #[test]
    fn nothing_is_kept_mid_read_or_of_days_away_from_today() {
        let mut m = filled();
        let plan = m.plan_read(true).unwrap();
        assert!(m.snapshot(0).is_none(), "kept before the reads settled");
        m.apply(
            plan.seq,
            plan.from,
            plan.to,
            vec![("a".into(), read(vec![])), ("b".into(), read(vec![]))],
        );
        assert!(m.snapshot(0).is_some());
        m.go_to(d(6, 1));
        let plan = m.plan_read(false).unwrap();
        m.apply(
            plan.seq,
            plan.from,
            plan.to,
            vec![("a".into(), read(vec![])), ("b".into(), read(vec![]))],
        );
        assert!(m.snapshot(0).is_none());
    }
}
