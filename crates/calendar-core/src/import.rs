//! A calendar file somebody else wrote, made into events that can be added. Only the properties named here get
//! through: no attachments, no alerts, no guests, and no address that anything would fetch.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, Offset, TimeZone};
use chrono_tz::{TZ_VARIANTS, Tz};
use eds_calendar::Event;
use eds_calendar::ical::{parse_events, zone_from_tzid};
use eds_calendar::text::{escape, split_line, unfold};
use eds_calendar::write::new_uid;

use crate::share::events;

/// The most a file may hold, in bytes and in events.
pub const MAX_BYTES: usize = 5 << 20;
pub const MAX_EVENTS: usize = 2000;

const KEPT: &[&str] = &[
    "UID",
    "SUMMARY",
    "LOCATION",
    "DESCRIPTION",
    "GEO",
    "DTSTART",
    "DTEND",
    "DURATION",
    "RRULE",
    "RDATE",
    "EXDATE",
    "RECURRENCE-ID",
    "STATUS",
    "TRANSP",
    "CLASS",
    "PRIORITY",
    "COLOR",
    "CATEGORIES",
];

/// Zones tried first for a file's own description of one, so that it gets a name people know.
const COMMON: &[Tz] = &[
    Tz::UTC,
    Tz::America__New_York,
    Tz::America__Chicago,
    Tz::America__Denver,
    Tz::America__Phoenix,
    Tz::America__Los_Angeles,
    Tz::America__Anchorage,
    Tz::Pacific__Honolulu,
    Tz::America__Halifax,
    Tz::America__Sao_Paulo,
    Tz::Europe__London,
    Tz::Europe__Berlin,
    Tz::Europe__Athens,
    Tz::Europe__Moscow,
    Tz::Asia__Dubai,
    Tz::Asia__Kolkata,
    Tz::Asia__Shanghai,
    Tz::Asia__Tokyo,
    Tz::Australia__Sydney,
    Tz::Pacific__Auckland,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Nothing in it could be read as an event or a task.
    Unreadable,
    TooLarge,
    TooMany,
    /// It calls events off and holds nothing to add.
    Cancels,
}

/// One event of a file, a series with its changed days.
#[derive(Clone, Debug)]
pub struct Item {
    pub uid: String,
    /// The VEVENT texts, the series first.
    pub parts: Vec<String>,
    /// The first of them, as read.
    pub event: Event,
    /// It named a time zone nothing is known of, and is read in the person's own.
    pub unknown_zone: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    /// In the order of their start.
    pub items: Vec<Item>,
    pub tasks: usize,
    /// Events that have no start, or repeat more often than by the hour.
    pub unreadable: usize,
    /// It was sent as an invitation or names guests.
    pub invitation: bool,
}

fn longest(name: &str) -> usize {
    match name {
        "SUMMARY" | "LOCATION" | "CATEGORIES" => 1000,
        "DESCRIPTION" => 10_000,
        "EXDATE" | "RDATE" => 20_000,
        _ => 255,
    }
}

/// The events of `files`, for a person in `zone`; `year` is the one a file's own time zones are compared in.
pub fn read(files: &[Vec<u8>], zone: Tz, year: i32) -> Result<Found, Refused> {
    if files.iter().map(Vec::len).sum::<usize>() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let mut found = Found::default();
    let (mut cancels, mut count) = (false, 0);
    // Each UID's series and changed days, in the order the file names them.
    let mut order: Vec<String> = Vec::new();
    let mut by_uid: HashMap<String, Vec<(String, Event, bool)>> = HashMap::new();
    for bytes in files {
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim_start_matches('\u{feff}');
        let (mut method_cancel, mut events_here) = (false, 0);
        for line in unfold(text) {
            let Some((name, _, value)) = split_line(&line) else {
                continue;
            };
            let value = value.trim().to_ascii_uppercase();
            match (name.as_str(), value.as_str()) {
                ("BEGIN", "VTODO") => found.tasks += 1,
                ("BEGIN", "VEVENT") => events_here += 1,
                ("METHOD", "CANCEL") => method_cancel = true,
                ("METHOD", "REQUEST") | ("ATTENDEE", _) => found.invitation = true,
                _ => {}
            }
        }
        if method_cancel {
            cancels = true;
            continue;
        }
        count += events_here;
        if count > MAX_EVENTS {
            return Err(Refused::TooMany);
        }
        let own = own_zones(text, zone, year);
        let unknown = Cell::new(false);
        let mut name_of = |tzid: &str| {
            let known = zone_from_tzid(tzid).or_else(|| own.get(tzid.trim()).copied());
            unknown.set(unknown.get() || known.is_none());
            Some(known.unwrap_or(zone).name())
        };
        // One at a time, so an unknown zone is noted on the event that names it.
        for block in blocks(text, "VEVENT") {
            let made = events(&block, KEPT, longest, &mut name_of).pop();
            let lost = unknown.replace(false);
            let read = made.and_then(|text| {
                let event = parse_events(&text, zone).into_iter().next()?;
                let often = event.rrule.as_deref().is_some_and(|r| {
                    let r = r.to_ascii_uppercase();
                    r.contains("FREQ=SECONDLY") || r.contains("FREQ=MINUTELY")
                });
                (!often).then_some((text, event))
            });
            let Some((text, event)) = read else {
                found.unreadable += 1;
                continue;
            };
            let uid = match event.uid.trim() {
                "" => new_uid(chrono::Utc::now()),
                _ => event.uid.clone(),
            };
            if !by_uid.contains_key(&uid) {
                order.push(uid.clone());
            }
            by_uid.entry(uid).or_default().push((text, event, lost));
        }
    }
    for uid in order {
        let Some(mut parts) = by_uid.remove(&uid) else {
            continue;
        };
        // The series before its changed days; a second series under one UID is the same event again.
        parts.sort_by_key(|(_, e, _)| e.recurrence_id.is_some());
        if parts[0].1.recurrence_id.is_none() {
            let lost = parts.iter().any(|p| p.2);
            let event = parts[0].1.clone();
            let texts = parts.into_iter().enumerate();
            let texts = texts.filter(|(n, p)| *n == 0 || p.1.recurrence_id.is_some());
            let texts = texts.map(|(_, p)| stamped(&p.0, &uid)).collect();
            found.items.push(item(uid, texts, event, lost));
        } else {
            // Single dates of a series the file does not hold: each is an event of its own.
            for (n, (text, mut event, lost)) in parts.into_iter().enumerate() {
                let uid = match n {
                    0 => uid.clone(),
                    _ => new_uid(chrono::Utc::now()),
                };
                (event.recurrence_id, event.repeats) = (None, false);
                let text = stamped(&without(&text, "RECURRENCE-ID"), &uid);
                found.items.push(item(uid, vec![text], event, lost));
            }
        }
    }
    found.items.sort_by_key(|i| i.event.start_utc());
    if found.items.is_empty() && found.tasks == 0 {
        return Err(if cancels {
            Refused::Cancels
        } else {
            Refused::Unreadable
        });
    }
    Ok(found)
}

fn item(uid: String, parts: Vec<String>, mut event: Event, unknown_zone: bool) -> Item {
    event.uid.clone_from(&uid);
    Item {
        uid,
        parts,
        event,
        unknown_zone,
    }
}

/// `part` without its lines named `name`.
fn without(part: &str, name: &str) -> String {
    let lines = unfold(part);
    let kept = lines
        .iter()
        .filter(|l| !l.is_empty() && split_line(l).is_none_or(|(n, _, _)| n != name));
    kept.map(|l| format!("{l}\r\n")).collect()
}

/// `part` under the UID `uid`, with the time it was made.
fn stamped(part: &str, uid: &str) -> String {
    let now = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let uid: String = uid.chars().filter(|c| !c.is_control()).collect();
    let rest = without(part, "UID");
    rest.replacen(
        "BEGIN:VEVENT\r\n",
        &format!("BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:{now}\r\n"),
        1,
    )
}

/// `part` with an alert `before` its start, which says `summary`.
pub fn with_alert(part: &str, before: chrono::Duration, summary: &str) -> String {
    let minutes = before.num_minutes().max(0);
    let says = escape(summary);
    let alarm = format!(
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:{says}\r\nTRIGGER:-PT{minutes}M\r\nEND:VALARM\r\n"
    );
    part.replacen("END:VEVENT", &format!("{alarm}END:VEVENT"), 1)
}

/// The text of every component `kind`, with what is inside it.
fn blocks(text: &str, kind: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<String> = None;
    for line in unfold(text) {
        let marks = |word: &str| {
            split_line(&line)
                .is_some_and(|(n, _, v)| n == word && v.trim().eq_ignore_ascii_case(kind))
        };
        if open.is_none() && marks("BEGIN") {
            open = Some(String::new());
        }
        let Some(block) = &mut open else {
            continue;
        };
        block.push_str(&line);
        block.push('\n');
        if marks("END") {
            blocks.extend(open.take());
        }
    }
    blocks
}

/// The zones the file describes under names nothing else knows, each as the zone that keeps the same time.
fn own_zones(text: &str, person: Tz, year: i32) -> BTreeMap<String, Tz> {
    let mut zones = BTreeMap::new();
    for block in blocks(text, "VTIMEZONE").into_iter().take(20) {
        let mut tzid = String::new();
        let mut observances: Vec<Observance> = Vec::new();
        for line in unfold(&block) {
            let Some((name, _, value)) = split_line(&line) else {
                continue;
            };
            let value = value.trim();
            match (name.as_str(), observances.last_mut()) {
                ("TZID", None) => tzid = value.to_string(),
                ("BEGIN", _) if !value.eq_ignore_ascii_case("VTIMEZONE") => {
                    observances.push(Observance::default());
                }
                ("DTSTART", Some(o)) => {
                    o.start = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok();
                }
                ("TZOFFSETTO", Some(o)) => o.offset = offset(value),
                ("RRULE", Some(o)) => o.rule = Some(value.to_ascii_uppercase()),
                _ => {}
            }
        }
        if zone_from_tzid(&tzid).is_some() {
            continue;
        }
        // The offset in the middle of each month.
        let months: Vec<(NaiveDateTime, i32)> = (1..=12)
            .filter_map(|m| {
                let at = NaiveDate::from_ymd_opt(year, m, 15)?.and_hms_opt(12, 0, 0)?;
                Some((at, offset_at(&observances, at)?))
            })
            .collect();
        if months.len() < 12 {
            continue;
        }
        let keeps = |tz: &Tz| {
            let mut all = months.iter();
            all.all(|(at, o)| tz.offset_from_utc_datetime(at).fix().local_minus_utc() == *o)
        };
        let tried = std::iter::once(&person).chain(COMMON).chain(&TZ_VARIANTS);
        if let Some(tz) = tried.into_iter().find(|tz| keeps(tz)) {
            zones.insert(tzid, *tz);
        }
    }
    zones
}

#[derive(Default)]
struct Observance {
    start: Option<NaiveDateTime>,
    offset: Option<i32>,
    rule: Option<String>,
}

/// `-0500` or `+053000` as seconds.
fn offset(value: &str) -> Option<i32> {
    let (sign, digits) = match value.split_at_checked(1)? {
        ("+", d) => (1, d),
        ("-", d) => (-1, d),
        _ => return None,
    };
    let part = |at: usize| digits.get(at..at + 2)?.parse::<i32>().ok();
    Some(sign * (part(0)? * 3600 + part(2)? * 60 + part(4).unwrap_or(0)))
}

/// The offset in force at `at`: that of the change that came last before it.
fn offset_at(observances: &[Observance], at: NaiveDateTime) -> Option<i32> {
    let changes = observances.iter().flat_map(|o| {
        let years = [at.year() - 1, at.year()];
        let dates = years.into_iter().filter_map(|y| onset(o, y));
        let dates: Vec<_> = dates.chain(o.start).filter(|d| *d <= at).collect();
        dates.into_iter().filter_map(|d| Some((d, o.offset?)))
    });
    let last = changes.max_by_key(|(d, _)| *d).map(|(_, o)| o);
    last.or_else(|| observances.iter().find_map(|o| o.offset))
}

/// When the yearly rule of `o` (`BYMONTH=3;BYDAY=2SU`) changes the clock in `year`.
fn onset(o: &Observance, year: i32) -> Option<NaiveDateTime> {
    let (rule, start) = (o.rule.as_deref()?, o.start?);
    let part = |name: &str| rule.split(';').find_map(|p| p.strip_prefix(name));
    if part("UNTIL=")
        .and_then(|u| u.get(..4)?.parse::<i32>().ok())
        .is_some_and(|until| until < year)
        || year < start.year()
    {
        return None;
    }
    let month: u32 = part("BYMONTH=")?.parse().ok()?;
    let day = part("BYDAY=")?;
    let (nth, weekday) = day.split_at_checked(day.len().checked_sub(2)?)?;
    let weekday = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .position(|w| *w == weekday)? as u32;
    let nth: i32 = nth.parse().ok()?;
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let until_first = (weekday + 7 - first.weekday().num_days_from_monday()) % 7;
    let mut date = first.checked_add_days(Days::new(u64::from(until_first)))?;
    if nth > 0 {
        date = date.checked_add_days(Days::new(7 * u64::try_from(nth - 1).ok()?.min(4)))?;
    } else {
        // Counted from the month's end: -1 is the last one.
        while date.checked_add_days(Days::new(7))?.month() == month {
            date = date.checked_add_days(Days::new(7))?;
        }
        date = date.checked_sub_days(Days::new(7 * u64::from(nth.unsigned_abs().min(5) - 1)))?;
    }
    Some(date.and_time(start.time()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strangers_file_keeps_only_what_is_on_the_list_and_its_series_whole() {
        let file = "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VTIMEZONE\r\nTZID:Our Office\r\n\
            BEGIN:STANDARD\r\nDTSTART:20071104T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\n\
            TZOFFSETTO:-0600\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20070311T020000\r\n\
            RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\nTZOFFSETTO:-0500\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n\
            BEGIN:VEVENT\r\nUID:r\r\nRECURRENCE-ID;TZID=Our Office:20270308T090000\r\n\
            DTSTART;TZID=Our Office:20270308T100000\r\nSUMMARY:Late\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:r\r\nSUMMARY:Standup\r\nDTSTART;TZID=Our Office:20270301T090000\r\n\
            RRULE:FREQ=WEEKLY\r\nATTACH:file:///home/me/key\r\nATT\r\n ACH;VALUE=URI:file:///x\r\n\
            ATTENDEE:mailto:a@example.org\r\nORGANIZER:mailto:b@example.org\r\nURL:https://example.org/t\r\n\
            BEGIN:VALARM\r\nACTION:PROCEDURE\r\nATTACH:file:///bin/sh\r\nEND:VALARM\r\nEND:VEVENT\r\n\
            END:VCALENDAR\r\n";
        let found = read(&[file.into()], Tz::Europe__Berlin, 2027).unwrap();
        let [item] = &found.items[..] else {
            panic!("{:?}", found.items)
        };
        assert!(found.invitation && !item.unknown_zone);
        let lines: Vec<&str> = item.parts.iter().flat_map(|p| p.lines()).collect();
        let lines: Vec<&str> = lines
            .into_iter()
            .filter(|l| !l.starts_with("DTSTAMP:"))
            .collect();
        assert_eq!(
            lines,
            [
                "BEGIN:VEVENT",
                "UID:r",
                "SUMMARY:Standup",
                "DTSTART;TZID=America/Chicago:20270301T090000",
                "RRULE:FREQ=WEEKLY",
                "END:VEVENT",
                "BEGIN:VEVENT",
                "UID:r",
                "RECURRENCE-ID;TZID=America/Chicago:20270308T090000",
                "DTSTART;TZID=America/Chicago:20270308T100000",
                "SUMMARY:Late",
                "END:VEVENT",
            ]
        );
    }
}
