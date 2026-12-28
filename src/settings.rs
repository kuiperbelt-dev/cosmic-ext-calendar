//! The user's settings, kept with cosmic-config.

use std::collections::BTreeMap;

use calendar_core::{ViewKind, WeekStart};
use cosmic::cosmic_config::{
    self, ConfigSet, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry,
};

#[derive(Clone, Debug, PartialEq, Eq, CosmicConfigEntry)]
#[version = 1]
pub struct Config {
    pub view: ViewKind,
    pub week_start: WeekStart,
    /// UIDs of the calendars the sidebar has switched off.
    pub hidden: Vec<String>,
    pub sidebar_open: bool,
    /// Show a second column of hours in Week and Day.
    pub show_second_zone: bool,
    /// The zone of that column, such as `Europe/London`; empty until one is chosen.
    pub second_zone: String,
    /// The user chose to work without online accounts, so the first-run screen stays away.
    pub local_only: bool,
    /// Colors of calendars and task lists that EDS would not store, as `#rrggbb` by source UID.
    pub colors: BTreeMap<String, String>,
    /// Tasks of the task lists are drawn on the views.
    pub show_tasks: bool,
    pub show_completed: bool,
    /// The accounts, by EDS source UID, whose tasks Google is asked about.
    pub google_tasks: Vec<String>,
    /// The calendar a new event was last added to, by source UID.
    pub last_calendar: String,
    /// The alert a new timed event starts with, in minutes before it; None for no alert.
    pub new_alert: Option<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            view: ViewKind::Week,
            week_start: WeekStart::Locale,
            hidden: Vec::new(),
            sidebar_open: true,
            show_second_zone: false,
            second_zone: String::new(),
            local_only: false,
            colors: BTreeMap::new(),
            show_tasks: true,
            show_completed: true,
            google_tasks: Vec::new(),
            last_calendar: String::new(),
            new_alert: Some(15),
        }
    }
}

impl Config {
    /// Applies `edit` and saves each setting it changed; without a store the change lasts for this run.
    pub fn change(
        &mut self,
        store: Option<&cosmic_config::Config>,
        edit: impl FnOnce(&mut Config),
    ) -> Result<(), cosmic_config::Error> {
        let before = self.clone();
        edit(self);
        let Some(store) = store else {
            return Ok(());
        };
        // Every field is named, so a new one cannot be left unsaved.
        macro_rules! save {
            ($($field:ident),*) => {{
                let Config { $($field),* } = &*self;
                $(if *$field != before.$field {
                    store.set(stringify!($field), $field)?;
                })*
            }};
        }
        save!(
            view,
            week_start,
            hidden,
            sidebar_open,
            show_second_zone,
            second_zone,
            local_only,
            colors,
            show_tasks,
            show_completed,
            google_tasks,
            last_calendar,
            new_alert
        );
        Ok(())
    }

    /// The saved settings, or the defaults when none are saved or the store cannot be opened.
    pub fn load() -> Config {
        match cosmic_config::Config::new(crate::APP_ID, Config::VERSION) {
            Ok(c) => Config::get_entry(&c).unwrap_or_else(|(_, partial)| partial),
            Err(_) => Config::default(),
        }
    }
}

pub fn handle() -> Option<cosmic_config::Config> {
    cosmic_config::Config::new(crate::APP_ID, Config::VERSION).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_changed_is_there_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("calendar-settings-{}", std::process::id()));
        let store =
            || cosmic_config::Config::with_custom_path("test", Config::VERSION, dir.clone());
        let handle = store().unwrap();
        let mut c = Config::default();
        c.change(Some(&handle), |c| {
            c.view = ViewKind::Month;
            c.week_start = WeekStart::Monday;
            c.hidden = vec!["a".into()];
            c.sidebar_open = false;
            c.show_second_zone = true;
            c.second_zone = "Europe/London".into();
            c.local_only = true;
            c.colors = BTreeMap::from([("a".into(), "#d50000".into())]);
            c.show_tasks = false;
            c.show_completed = false;
            c.google_tasks = vec!["acct".into()];
            c.last_calendar = "work".into();
            c.new_alert = None;
        })
        .unwrap();
        let read = |h: cosmic_config::Config| Config::get_entry(&h).unwrap_or_else(|(_, c)| c);
        let after = read(store().unwrap());
        assert_eq!(after.view, ViewKind::Month);
        assert_eq!(after.week_start, WeekStart::Monday);
        assert_eq!(after.hidden, ["a"]);
        assert!(!after.sidebar_open);
        assert!(after.show_second_zone);
        assert_eq!(after.second_zone, "Europe/London");
        assert!(after.local_only);
        assert_eq!(after.colors.get("a").map(String::as_str), Some("#d50000"));
        assert!(!after.show_tasks);
        assert!(!after.show_completed);
        assert_eq!(after.google_tasks, ["acct"]);
        assert_eq!(after.last_calendar, "work");
        assert_eq!(after.new_alert, None);

        c.change(Some(&handle), |c| c.local_only = false).unwrap();
        assert!(!read(store().unwrap()).local_only);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
