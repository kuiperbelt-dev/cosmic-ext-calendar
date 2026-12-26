//! The second time zone: finding one by name, and what its clock reads beside the local hours.

use chrono::{NaiveDate, NaiveTime};
use chrono_tz::{TZ_VARIANTS, Tz};
use eds_calendar::ical::to_utc;

/// The zones whose name holds `query`, at most `limit`, those whose city starts with it first. Case is
/// ignored, and a space stands for the underscore of a name such as `New_York`.
pub fn matching(query: &str, limit: usize) -> Vec<Tz> {
    let query = query.trim().to_lowercase().replace(' ', "_");
    if query.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, &str, Tz)> = TZ_VARIANTS
        .iter()
        .filter_map(|tz| {
            let name = tz.name();
            let lower = name.to_lowercase();
            let city = lower.rsplit('/').next().unwrap_or(&lower);
            lower
                .contains(&query)
                .then(|| (!city.starts_with(&query), name, *tz))
        })
        .collect();
    found.sort_by_key(|(later, name, _)| (*later, *name));
    found.into_iter().take(limit).map(|f| f.2).collect()
}

/// The city a zone is named for, as people write it: "America/Argentina/Buenos_Aires" is "Buenos Aires".
pub fn city(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

/// What a clock in `other` reads when it is `hour` o'clock in `local` on `day`.
pub fn hour_in(day: NaiveDate, hour: u32, local: Tz, other: Tz) -> NaiveTime {
    let wall = day.and_time(NaiveTime::MIN) + chrono::Duration::hours(i64::from(hour));
    to_utc(local, wall).with_timezone(&other).time()
}

/// The short name a zone goes by on `day`, such as `EST`, or an offset such as `+0530`.
pub fn short_name(day: NaiveDate, zone: Tz) -> String {
    let noon = day.and_time(NaiveTime::MIN) + chrono::Duration::hours(12);
    to_utc(zone, noon)
        .with_timezone(&zone)
        .format("%Z")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::New_York;
    use chrono_tz::{Asia, Europe};

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, day).unwrap()
    }

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn an_hour_reads_in_the_other_zone_following_both_daylight_rules() {
        assert_eq!(hour_in(d(3, 10), 9, New_York, Europe::London), t(14, 0));
        // New York has sprung forward on 14 March, London not until 28 March.
        assert_eq!(hour_in(d(3, 17), 9, New_York, Europe::London), t(13, 0));
        assert_eq!(hour_in(d(3, 10), 9, New_York, Asia::Kolkata), t(19, 30));
        assert_eq!(short_name(d(3, 10), New_York), "EST");
        assert_eq!(short_name(d(3, 17), New_York), "EDT");
        assert_eq!(short_name(d(3, 10), Asia::Kolkata), "IST");
    }

    #[test]
    fn a_zone_goes_by_its_city() {
        assert_eq!(city("America/Argentina/Buenos_Aires"), "Buenos Aires");
        assert_eq!(city("America/Blanc-Sablon"), "Blanc-Sablon");
        assert_eq!(city("UTC"), "UTC");
    }

    #[test]
    fn zones_are_found_by_part_of_a_name_with_cities_first() {
        assert_eq!(matching("new york", 5), [New_York]);
        assert_eq!(matching("LONDON", 5), [Europe::London]);
        // "Europe/..." all hold "europe", and the limit holds.
        assert_eq!(matching("europe", 3).len(), 3);
        // Cities that start with the words come before zones that only hold them.
        let names: Vec<&str> = matching("port", 2).iter().map(|z| z.name()).collect();
        assert_eq!(names, ["Africa/Porto-Novo", "America/Port-au-Prince"]);
        assert!(matching("  ", 5).is_empty());
        assert!(matching("atlantis", 5).is_empty());
    }
}
