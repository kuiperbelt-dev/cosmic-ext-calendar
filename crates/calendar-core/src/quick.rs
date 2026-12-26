//! Quick add: what a typed line makes. The reading of dates, times and the rest is `reminders_core`'s;
//! here are the Event / Task choice the words imply and the event draft.

use chrono::{Duration, NaiveDateTime, NaiveTime};
use chrono_tz::Tz;
use eds_calendar::{Draft, Repeat};
use reminders_core::Due;
use reminders_core::quick_event::QuickEvent;

use crate::edit::DEFAULT_LENGTH;

/// The leading words that make a line a task.
const TASK_LEADS: [&str; 3] = ["remind me to ", "task ", "todo "];

/// The line without the words that make it a task, when it starts with them.
pub fn task_text(text: &str) -> Option<&str> {
    let text = text.trim_start();
    TASK_LEADS.iter().find_map(|lead| {
        let head = text.get(..lead.len())?;
        head.eq_ignore_ascii_case(lead).then(|| &text[lead.len()..])
    })
}

/// The event a read line makes. A line with no date or time starts at `fallback`; a timed event with no
/// end is an hour long.
pub fn event_draft(q: &QuickEvent, fallback: NaiveDateTime, zone: Tz) -> Draft {
    let (all_day, start, end) = match q.start {
        Some(Due::Date(day)) => {
            let start = day.and_time(NaiveTime::MIN);
            (true, start, start + Duration::days(1))
        }
        Some(Due::DateTime(start)) => (false, start, q.end.unwrap_or(start + DEFAULT_LENGTH)),
        None => (false, fallback, fallback + DEFAULT_LENGTH),
    };
    Draft {
        summary: q.title.clone(),
        location: q.place.clone().unwrap_or_default(),
        description: String::new(),
        all_day,
        start,
        end,
        zone,
        repeat: match &q.repeat {
            Some(r) => Repeat::from_rrule(Some(r.rrule())),
            None => Repeat::Never,
        },
        alarms: None,
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use chrono_tz::America::New_York;
    use reminders_core::quick_event::parse_event;

    use super::*;

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2027, 3, d)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    /// Wednesday 10 March 2027, 09:41, with 10:00 on show as the fallback.
    fn draft(line: &str) -> Draft {
        event_draft(&parse_event(line, at(10, 9, 41)), at(10, 10, 0), New_York)
    }

    #[test]
    fn a_task_lead_is_taken_off() {
        assert_eq!(task_text("task pay rent"), Some("pay rent"));
        assert_eq!(task_text("Todo pay rent"), Some("pay rent"));
        assert_eq!(task_text("  remind me to call Ana"), Some("call Ana"));
        assert_eq!(task_text("taskforce meeting"), None);
        assert_eq!(task_text("lunch task"), None);
        assert_eq!(task_text("täsk"), None);
    }

    #[test]
    fn a_timed_line_is_an_hour_unless_it_says_otherwise() {
        let d = draft("lunch friday noon at Cafe");
        assert!(!d.all_day);
        assert_eq!((d.start, d.end), (at(12, 12, 0), at(12, 13, 0)));
        assert_eq!((d.summary.as_str(), d.location.as_str()), ("lunch", "Cafe"));
        let d = draft("lunch friday noon to 2:30pm");
        assert_eq!((d.start, d.end), (at(12, 12, 0), at(12, 14, 30)));
    }

    #[test]
    fn a_date_alone_is_one_whole_day() {
        let d = draft("holiday friday");
        assert!(d.all_day);
        assert_eq!((d.start, d.end), (at(12, 0, 0), at(13, 0, 0)));
    }

    #[test]
    fn a_line_without_a_date_starts_at_the_fallback_and_repeats_are_kept() {
        let d = draft("planning");
        assert_eq!((d.start, d.end), (at(10, 10, 0), at(10, 11, 0)));
        assert_eq!(d.repeat, Repeat::Never);
        assert_eq!(draft("gym every week 7am").repeat, Repeat::Weekly);
        assert_eq!(
            draft("gym every monday 7am").repeat,
            Repeat::Other("FREQ=WEEKLY;BYDAY=MO".into())
        );
    }
}
