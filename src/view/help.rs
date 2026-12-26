//! The keyboard shortcuts and About drawers.

use std::collections::HashMap;

use cosmic::Application;
use cosmic::Element;
use cosmic::widget::about::About;
use cosmic::widget::menu::KeyBind;
use cosmic::widget::{self, icon, settings, text};

use crate::app::{App, MenuAction, Message};
use crate::fl;

pub fn about() -> About {
    let repository = env!("CARGO_PKG_REPOSITORY");
    About::default()
        .name(crate::APP_NAME)
        .icon(icon::from_name(App::APP_ID))
        .version(env!("CARGO_PKG_VERSION"))
        // The developer name in the metainfo file.
        .author("Preston Brown")
        .comments(fl!("about-comments"))
        .license(env!("CARGO_PKG_LICENSE"))
        .license_url("https://spdx.org/licenses/GPL-3.0-or-later.html")
        .links([
            (fl!("about-repository"), repository.to_string()),
            (fl!("about-support"), format!("{repository}/issues")),
        ])
}

/// The actions of each group, in the order listed. An action with a key belongs to exactly one.
fn groups() -> [(String, Vec<(MenuAction, String)>); 4] {
    use MenuAction as A;
    [
        (
            fl!("keys-general"),
            vec![
                (A::Find, fl!("menu-search")),
                (A::Settings, fl!("menu-settings")),
                (A::Shortcuts, fl!("menu-shortcuts")),
                (A::CloseWindow, fl!("menu-close")),
                (A::Quit, fl!("menu-quit")),
            ],
        ),
        (
            fl!("keys-views"),
            vec![
                (A::Day, fl!("menu-day")),
                (A::Week, fl!("menu-week")),
                (A::Month, fl!("menu-month")),
                (A::Year, fl!("menu-year")),
                (A::ToggleSidebar, fl!("menu-sidebar")),
            ],
        ),
        (
            fl!("keys-moving"),
            vec![
                (A::Today, fl!("menu-today")),
                (A::Previous, fl!("menu-previous")),
                (A::Next, fl!("menu-next")),
                (A::CursorLeft, fl!("keys-cursor-left")),
                (A::CursorRight, fl!("keys-cursor-right")),
                (A::CursorUp, fl!("keys-cursor-up")),
                (A::CursorDown, fl!("keys-cursor-down")),
                (A::Refresh, fl!("menu-refresh")),
            ],
        ),
        (
            fl!("keys-events"),
            vec![
                (A::NewEvent, fl!("menu-new-event")),
                (A::FocusNext, fl!("menu-focus-next")),
                (A::FocusPrevious, fl!("menu-focus-previous")),
                (A::OpenFocused, fl!("keys-open")),
                (A::EditSelected, fl!("edit")),
                (A::DeleteSelected, fl!("delete")),
                (A::Undo, fl!("keys-undo")),
            ],
        ),
    ]
}

/// A key as people read it: "Ctrl+F", "Esc", and "Ctrl+?" however the question mark is typed.
fn key_text(bind: &KeyBind) -> String {
    let shown = bind.to_string().replace(" + ", "+");
    if shown == "Ctrl+Shift+/" || shown == "Ctrl+Shift+?" {
        return "Ctrl+?".to_string();
    }
    shown
}

/// The keys bound to `action`, written out.
fn keys_of(binds: &HashMap<KeyBind, MenuAction>, action: MenuAction) -> String {
    let mut keys: Vec<String> = binds
        .iter()
        .filter(|(_, a)| **a == action)
        .map(|(k, _)| key_text(k))
        .collect();
    keys.sort_by_key(|k| (k.len(), k.clone()));
    keys.dedup();
    keys.join(", ")
}

pub fn shortcuts(app: &App) -> Element<'_, Message> {
    let binds = app.every_keybind();
    let mut sections = Vec::new();
    for (i, (title, actions)) in groups().into_iter().enumerate() {
        let mut section = settings::section().title(title);
        for (action, label) in actions {
            let keys = keys_of(binds, action);
            if !keys.is_empty() {
                section = section.add(settings::item(label, text::caption(keys)));
            }
        }
        // Escape is the toolkit's own key and is in no key map.
        if i == 0 {
            section = section.add(settings::item(fl!("keys-escape"), text::caption("Esc")));
        }
        sections.push(section.into());
    }
    widget::settings::view_column(sections).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_read_as_people_write_them() {
        let binds = crate::app::keybinds();
        assert_eq!(keys_of(&binds, MenuAction::Shortcuts), "Ctrl+?");
        assert_eq!(keys_of(&binds, MenuAction::Find), "Ctrl+F");
    }

    #[test]
    fn every_key_the_window_answers_is_listed_once() {
        let listed: Vec<MenuAction> = groups()
            .into_iter()
            .flat_map(|(_, a)| a.into_iter().map(|(a, _)| a))
            .collect();
        for action in crate::app::keybinds().into_values() {
            let times = listed.iter().filter(|a| **a == action).count();
            assert_eq!(times, 1, "{action:?}");
        }
    }
}
