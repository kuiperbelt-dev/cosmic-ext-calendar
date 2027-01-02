//! An event as another program gets it: the calendar file made from what is stored, and the file's name.

use eds_calendar::ical::zone_from_tzid;
use eds_calendar::text::{split_line, unfold};

/// The properties of an event that another program gets. Whatever is not named here stays: notes, guests, the
/// organizer, attachments, alarms, links and everything a program keeps for itself.
const GIVEN: &[&str] = &[
    "UID",
    "DTSTAMP",
    "CREATED",
    "LAST-MODIFIED",
    "SEQUENCE",
    "SUMMARY",
    "LOCATION",
    "GEO",
    "DTSTART",
    "DTEND",
    "DURATION",
    "RRULE",
    "RDATE",
    "EXRULE",
    "EXDATE",
    "RECURRENCE-ID",
    "STATUS",
    "TRANSP",
    "CLASS",
    "PRIORITY",
    "COLOR",
    "CATEGORIES",
];
/// The parameters that stay on them.
const PARAMS: &[&str] = &["TZID", "VALUE", "RANGE", "LANGUAGE"];

/// `stored`, the texts of one event, as one calendar file; None when they hold no event. A series keeps its rule and
/// its changed days. Only the properties in [`GIVEN`] are in it.
pub fn calendar_file(stored: &[String]) -> Option<String> {
    let mut out =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Kuiperbelt//Calendar//EN\r\n");
    let mut known = |tzid: &str| zone_from_tzid(tzid).map(|tz| tz.name());
    let events: Vec<String> = stored
        .iter()
        .flat_map(|t| events(t, GIVEN, |_| usize::MAX, &mut known))
        .collect();
    for event in &events {
        out.push_str(event);
    }
    out.push_str("END:VCALENDAR\r\n");
    (!events.is_empty()).then_some(out)
}

/// Every VEVENT of `text`, holding only its own properties named in `kept`: nothing of the components inside it.
/// A value is cut to `longest` characters for its name, and a time zone takes the name `zone` has for it.
pub(crate) fn events(
    text: &str,
    kept: &[&str],
    longest: fn(&str) -> usize,
    zone: &mut dyn FnMut(&str) -> Option<&'static str>,
) -> Vec<String> {
    let mut events = Vec::new();
    let mut event: Option<String> = None;
    // How many components inside the event are open.
    let mut inside = 0usize;
    for line in unfold(text) {
        let Some((name, params, value)) = split_line(&line) else {
            continue;
        };
        let vevent = value.trim().eq_ignore_ascii_case("VEVENT");
        match (name.as_str(), &mut event) {
            ("BEGIN", None) if vevent => event = Some("BEGIN:VEVENT\r\n".into()),
            ("BEGIN", Some(_)) => inside += 1,
            ("END", Some(_)) if inside > 0 => inside -= 1,
            ("END", Some(_)) if vevent => {
                if let Some(mut done) = event.take() {
                    done.push_str("END:VEVENT\r\n");
                    events.push(done);
                }
            }
            (name, Some(event)) if inside == 0 && kept.contains(&name) => {
                let end = value.char_indices().nth(longest(name));
                let cut = end.map_or(value, |(at, _)| &value[..at]);
                // A cut must not leave half of an escaped character.
                let backslashes = cut.len() - cut.trim_end_matches('\\').len();
                push_property(
                    event,
                    name,
                    &params,
                    &cut[..cut.len() - backslashes % 2],
                    zone,
                );
            }
            _ => {}
        }
    }
    events
}

/// One property as a folded line, with the parameters in [`PARAMS`] and its time zone under the name `zone` has.
fn push_property(
    out: &mut String,
    name: &str,
    params: &[(String, String)],
    value: &str,
    zone: &mut dyn FnMut(&str) -> Option<&'static str>,
) {
    let mut line = name.to_string();
    for (key, stored) in params.iter().filter(|(k, _)| PARAMS.contains(&k.as_str())) {
        let known = (key == "TZID").then(|| zone(stored)).flatten();
        let v: String = known
            .unwrap_or(stored)
            .chars()
            .filter(|c| !c.is_control() && *c != '"')
            .collect();
        let quote = if v.contains([':', ';', ',']) {
            "\""
        } else {
            ""
        };
        line.push_str(&format!(";{key}={quote}{v}{quote}"));
    }
    line.push(':');
    line.extend(value.chars().filter(|c| !c.is_control() || *c == '\t'));
    // A line holds at most 75 bytes; the rest follows on lines that start with a space.
    let mut room = 75;
    let mut used = 0;
    for c in line.chars() {
        if used + c.len_utf8() > room {
            out.push_str("\r\n ");
            (room, used) = (74, 0);
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

/// The name of the file for the event called `title`; `untitled` where nothing of it can be a file's name.
pub fn file_name(title: &str, untitled: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| if c == '/' || c == '\\' { '_' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    let clean = clean.trim_start_matches(|c: char| c == '.' || c.is_whitespace());
    let mut end = clean.len().min(120);
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    match clean[..end].trim_end() {
        "" => format!("{untitled}.ics"),
        name => format!("{name}.ics"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_given_away_holds_only_what_is_on_the_list_and_keeps_its_changed_days() {
        let series = "BEGIN:VEVENT\r\nUID:r\r\nSUMMARY;ALTREP=\"file:///x\":Run\r\nDESCRIPTION:secret\r\n\
            X-ALT-DESC:secret\r\nCOMMENT:secret\r\nATTENDEE;CN=Ann:mailto:a@example.org\r\nORGANIZER:mailto:b@example.org\r\n\
            CONTACT:secret\r\nATTACH:https://example.org/f\r\nCONFERENCE:https://meet.example\r\nX-GOOGLE-CONFERENCE:secret\r\n\
            LOCATION:Park\r\nDTSTART;TZID=Eastern Standard Time:20270301T090000\r\nRRULE:FREQ=WEEKLY\r\n\
            BEGIN:VALARM\r\nDESCRIPTION:secret\r\nSUMMARY:secret\r\nEND:VALARM\r\nEND:VEVENT\r\n";
        let day = "BEGIN:VEVENT\r\nUID:r\r\nRECURRENCE-ID:20270308T090000\r\nSUMMARY:Long run\r\nDESCR\r\n IPTION:secret\r\n\
            END:VEVENT\r\n";
        assert_eq!(
            calendar_file(&[series.into(), day.into()]).unwrap(),
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Kuiperbelt//Calendar//EN\r\n\
             BEGIN:VEVENT\r\nUID:r\r\nSUMMARY:Run\r\nLOCATION:Park\r\nDTSTART;TZID=America/New_York:20270301T090000\r\n\
             RRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:r\r\nRECURRENCE-ID:20270308T090000\r\n\
             SUMMARY:Long run\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
    }
}
