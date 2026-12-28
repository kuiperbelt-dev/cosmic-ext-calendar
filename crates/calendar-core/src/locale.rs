//! The first day of the week, from the locale's region (CLDR's rules).

use chrono::Weekday;
use serde::{Deserialize, Serialize};

/// The setting: follow the locale, or a fixed day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeekStart {
    #[default]
    Locale,
    Saturday,
    Sunday,
    Monday,
}

const SATURDAY: &[&str] = &[
    "AE", "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD", "SY",
];
const SUNDAY: &[&str] = &[
    "AG", "AS", "BD", "BR", "BS", "BT", "BW", "BZ", "CA", "CO", "DM", "DO", "ET", "GT", "GU", "HK",
    "HN", "ID", "IL", "IN", "JM", "JP", "KE", "KH", "KR", "LA", "MH", "MM", "MO", "MT", "MX", "MZ",
    "NI", "NP", "PA", "PE", "PH", "PK", "PR", "PT", "PY", "SA", "SG", "SV", "TH", "TT", "TW", "UM",
    "US", "VE", "VI", "WS", "YE", "ZA", "ZW",
];

/// The region of a locale name such as `en_US.UTF-8` or `de_DE@euro`, upper-cased; None for `C`,
/// `POSIX` and names without a region.
pub fn region_of(locale: &str) -> Option<String> {
    let name = locale.split(['.', '@']).next()?;
    let (_, region) = name.split_once('_')?;
    (region.len() == 2 && region.chars().all(|c| c.is_ascii_alphabetic()))
        .then(|| region.to_ascii_uppercase())
}

/// The locale in force for dates: the first non-empty of `LC_ALL`, `LC_TIME`, `LANG`.
pub fn pick_locale<'a>(lc_all: &'a str, lc_time: &'a str, lang: &'a str) -> &'a str {
    [lc_all, lc_time, lang]
        .into_iter()
        .find(|v| !v.is_empty())
        .unwrap_or("")
}

fn env_region() -> Option<String> {
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    let (a, t, l) = (get("LC_ALL"), get("LC_TIME"), get("LANG"));
    region_of(pick_locale(&a, &t, &l))
}

/// The first weekday of a region; Monday where the region is unknown.
pub fn region_week_start(region: Option<&str>) -> Weekday {
    match region {
        Some(r) if SATURDAY.contains(&r) => Weekday::Sat,
        Some(r) if SUNDAY.contains(&r) => Weekday::Sun,
        _ => Weekday::Mon,
    }
}

/// The first day of the week for a setting, following the environment's locale for `Locale`.
pub fn week_start(setting: WeekStart) -> Weekday {
    resolve(setting, env_region().as_deref())
}

/// [`week_start`] with the region given.
pub fn resolve(setting: WeekStart, region: Option<&str>) -> Weekday {
    match setting {
        WeekStart::Locale => region_week_start(region),
        WeekStart::Saturday => Weekday::Sat,
        WeekStart::Sunday => Weekday::Sun,
        WeekStart::Monday => Weekday::Mon,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_start_their_week_as_cldr_says() {
        assert_eq!(region_week_start(Some("US")), Weekday::Sun);
        assert_eq!(region_week_start(Some("JP")), Weekday::Sun);
        assert_eq!(region_week_start(Some("DE")), Weekday::Mon);
        assert_eq!(region_week_start(Some("GB")), Weekday::Mon);
        assert_eq!(region_week_start(Some("EG")), Weekday::Sat);
        assert_eq!(region_week_start(None), Weekday::Mon);
    }
}
