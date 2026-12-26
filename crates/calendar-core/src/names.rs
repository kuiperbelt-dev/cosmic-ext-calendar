//! Month and weekday names in the language of the date locale (`LC_ALL`, `LC_TIME`, `LANG`).
//!
//! The names come from chrono's locale tables, so they do not depend on which locales the computer
//! has generated. An unknown locale, `C` and `POSIX` give English.

use chrono::{Locale, NaiveDate, Weekday};

/// The locale for a name such as `de_DE.UTF-8`, `fr_CA@euro` or `pt`; English when it has no table.
pub fn locale_for(name: &str) -> Locale {
    let base = name.split(['.', '@']).next().unwrap_or("");
    if let Ok(l) = Locale::try_from(base) {
        return l;
    }
    // A bare language ("de") or a region without a table: try the language's usual region.
    let lang = base.split('_').next().unwrap_or("");
    Locale::try_from(format!("{lang}_{}", lang.to_ascii_uppercase()).as_str())
        .or_else(|_| Locale::try_from(lang))
        .unwrap_or(Locale::en_US)
}

/// The locale in force for dates, from the environment.
pub fn env_locale() -> Locale {
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    let (a, t, l) = (get("LC_ALL"), get("LC_TIME"), get("LANG"));
    locale_for(crate::locale::pick_locale(&a, &t, &l))
}

fn format(locale: Locale, date: NaiveDate, spec: &str) -> String {
    date.format_localized(spec, locale).to_string()
}

/// A month's full name, 1 to 12.
pub fn month_in(locale: Locale, month: u32) -> String {
    let d = NaiveDate::from_ymd_opt(2027, month.clamp(1, 12), 1).expect("a month");
    format(locale, d, "%B")
}

/// A month's abbreviation, 1 to 12.
pub fn month_short_in(locale: Locale, month: u32) -> String {
    let d = NaiveDate::from_ymd_opt(2027, month.clamp(1, 12), 1).expect("a month");
    format(locale, d, "%b")
}

/// A weekday's abbreviation.
pub fn weekday_short_in(locale: Locale, day: Weekday) -> String {
    format(locale, any_day(day), "%a")
}

/// A weekday's full name.
pub fn weekday_long_in(locale: Locale, day: Weekday) -> String {
    format(locale, any_day(day), "%A")
}

/// A date for a day of the week: 1 March 2027 is a Monday.
fn any_day(day: Weekday) -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 3, 1).expect("a date")
        + chrono::Duration::days(day.num_days_from_monday().into())
}

pub fn month(m: u32) -> String {
    month_in(env_locale(), m)
}

pub fn month_short(m: u32) -> String {
    month_short_in(env_locale(), m)
}

pub fn weekday_short(d: Weekday) -> String {
    weekday_short_in(env_locale(), d)
}

pub fn weekday_long(d: Weekday) -> String {
    weekday_long_in(env_locale(), d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_names_for_an_english_or_unknown_locale() {
        let en = locale_for("en_US.UTF-8");
        assert_eq!(month_in(en, 3), "March");
        assert_eq!(weekday_short_in(en, Weekday::Mon), "Mon");
        assert_eq!(month_short_in(en, 3), "Mar");
        assert_eq!(month_short_in(locale_for("de_DE"), 12), "Dez");
        assert_eq!(weekday_long_in(en, Weekday::Sun), "Sunday");
        assert_eq!(month_in(locale_for("C"), 12), "December");
        assert_eq!(month_in(locale_for(""), 1), "January");
        assert_eq!(month_in(locale_for("xx_YY"), 2), "February");
    }

    #[test]
    fn german_names_for_a_german_locale() {
        let de = locale_for("de_DE.UTF-8");
        assert_eq!(month_in(de, 3), "März");
        assert_eq!(weekday_long_in(de, Weekday::Mon), "Montag");
        assert_eq!(weekday_long_in(de, Weekday::Sat), "Samstag");
    }

    #[test]
    fn a_bare_language_and_a_modifier_find_a_table() {
        assert_eq!(month_in(locale_for("fr"), 2), "février");
        assert_eq!(month_in(locale_for("es_ES@euro"), 1), "enero");
        assert_eq!(month_in(locale_for("de_AT"), 3), "März");
    }

    #[test]
    fn every_month_and_weekday_has_a_name() {
        let ja = locale_for("ja_JP.UTF-8");
        for m in 1..=12 {
            assert!(!month_in(ja, m).is_empty());
        }
        assert_eq!(weekday_short_in(ja, Weekday::Mon), "月");
    }
}
