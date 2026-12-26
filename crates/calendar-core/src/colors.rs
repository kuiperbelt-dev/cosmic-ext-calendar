//! The colors a calendar or task list can be given, and the ones kept here because EDS would not take them.

use std::collections::BTreeMap;

use eds_calendar::Source;
/// The named colors of a sidebar row's menu, the ones Listastic offers for the same lists. The name is the
/// key of its translated label.
pub use reminders_core::colors::PALETTE;

/// Puts the colors kept here, by source UID, over the ones EDS holds.
pub fn apply(sources: &mut [Source], own: &BTreeMap<String, String>) {
    for s in sources {
        if let Some(color) = own.get(&s.uid) {
            s.color = Some(color.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use eds_calendar::Kind;

    use super::*;

    fn source(uid: &str, color: &str) -> Source {
        Source {
            uid: uid.into(),
            kind: Kind::Calendar,
            name: uid.into(),
            color: Some(color.into()),
            enabled: true,
            account: String::new(),
            account_uid: String::new(),
            provider: String::new(),
            status: String::new(),
            needs_sign_in: false,
            backend: "local".into(),
            order: 0,
        }
    }

    #[test]
    fn a_color_kept_here_goes_over_the_one_eds_holds() {
        let mut list = [source("a", "#111111"), source("b", "#222222")];
        let own = BTreeMap::from([("b".to_string(), "#d50000".to_string())]);
        apply(&mut list, &own);
        assert_eq!(list[0].color.as_deref(), Some("#111111"));
        assert_eq!(list[1].color.as_deref(), Some("#d50000"));
    }
}
