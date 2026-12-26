//! The color menu of a sidebar row: what is open, and storing the color picked.

use std::collections::BTreeMap;

use cosmic::app::Task;
use cosmic::iced::Color;
use cosmic::widget::color_picker::{ColorPickerModel, ColorPickerUpdate};
use eds_calendar::{Error, Op, Source};

use super::{App, Message, log};
use crate::fl;
use crate::view::colors::PICKER_W;
use crate::view::reveal;
use crate::view::style::parse_hex;

/// The menu open under a calendar's or task list's row.
pub struct ColorMenu {
    pub uid: String,
    /// Set while a custom color is being mixed, in place of the named ones.
    pub picker: Option<ColorPickerModel>,
}

#[derive(Debug, Clone)]
pub enum ColorMsg {
    /// The pointer is over a row, or has left it.
    Enter(String),
    Leave(String),
    /// Opens the menu of a source, or closes it when it is the one open.
    Menu(String),
    Pick(String, String),
    Custom,
    Picker(ColorPickerUpdate),
}

fn hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// What a color's write waits for: the write's number, the source and the color.
pub(super) type ColorWrite = (u64, String, String);

/// Takes the answer to write `id` out of `waiting` and gives the colors to keep in the settings then: one that EDS
/// would not take, unless a newer one for its source is on its way; and none for a source EDS has stored a color of.
/// None when the write was no color's.
fn answered(
    waiting: &mut Vec<ColorWrite>,
    own: &BTreeMap<String, String>,
    id: u64,
    stored: bool,
) -> Option<BTreeMap<String, String>> {
    let at = waiting.iter().position(|(w, _, _)| *w == id)?;
    let (_, uid, color) = waiting.remove(at);
    let mut own = own.clone();
    if stored {
        own.remove(&uid);
    } else if waiting.iter().all(|(_, other, _)| *other != uid) {
        own.insert(uid, color);
    }
    Some(own)
}

/// Whether the source of an open menu is no longer there.
fn menu_of_none(menu: Option<&ColorMenu>, sources: &[Source]) -> bool {
    menu.is_some_and(|m| sources.iter().all(|s| s.uid != m.uid))
}

impl App {
    /// Closes the menu, and with it the custom color, of a source that has gone.
    pub(super) fn close_color_menu_of_none(&mut self) {
        if menu_of_none(self.color_menu.as_ref(), self.model.sources()) {
            self.color_menu = None;
        }
    }

    pub(super) fn on_color(&mut self, m: ColorMsg) -> Task<Message> {
        match m {
            ColorMsg::Enter(uid) => self.hover_row = Some(uid),
            // The next row's entering can come before this one's leaving.
            ColorMsg::Leave(uid) => {
                if self.hover_row.as_ref() == Some(&uid) {
                    self.hover_row = None;
                }
            }
            ColorMsg::Menu(uid) => {
                let open = self.color_menu.as_ref().is_some_and(|m| m.uid == uid);
                self.color_menu = (!open).then_some(ColorMenu { uid, picker: None });
                if !open {
                    return reveal::menu();
                }
            }
            ColorMsg::Pick(uid, color) => {
                self.color_menu = None;
                self.set_source_color(&uid, color);
            }
            ColorMsg::Custom => {
                if let Some(menu) = &mut self.color_menu {
                    let current = self
                        .model
                        .source(&menu.uid)
                        .and_then(|s| s.color.as_deref())
                        .and_then(parse_hex);
                    menu.picker = Some(
                        ColorPickerModel::new(fl!("color-hex"), fl!("color-rgb"), None, current)
                            .width(cosmic::iced::Length::Fixed(PICKER_W))
                            .height(cosmic::iced::Length::Fixed(140.0)),
                    );
                }
            }
            ColorMsg::Picker(update) => return self.on_picker(update),
        }
        Task::none()
    }

    fn on_picker(&mut self, update: ColorPickerUpdate) -> Task<Message> {
        let Some(menu) = &mut self.color_menu else {
            return Task::none();
        };
        let Some(picker) = &mut menu.picker else {
            return Task::none();
        };
        let save = matches!(update, ColorPickerUpdate::AppliedColor);
        if matches!(update, ColorPickerUpdate::Cancel) {
            menu.picker = None;
            return Task::none();
        }
        let task = picker.update::<Message>(update).map(cosmic::Action::App);
        if save && let Some(color) = picker.get_applied_color() {
            let uid = menu.uid.clone();
            self.color_menu = None;
            self.set_source_color(&uid, hex(color));
        }
        task
    }

    /// Shows the source in `color` at once and stores it in EDS.
    fn set_source_color(&mut self, uid: &str, color: String) {
        let Some(source) = self.model.source(uid).cloned() else {
            return;
        };
        let mut own = self.config.colors.clone();
        own.remove(uid);
        self.keep_colors(own);
        self.model.set_color(uid, &color);
        let id = self.write(Op::Color {
            source,
            color: Some(color.clone()),
        });
        self.color_writes.push((id, uid.to_string(), color));
    }

    /// The answer to a write, when it was a color's: a color EDS would not take is kept in our settings.
    /// False when the write was something else.
    pub(super) fn color_written(&mut self, id: u64, result: &Result<(), Error>) -> bool {
        let own = &self.config.colors;
        let Some(own) = answered(&mut self.color_writes, own, id, result.is_ok()) else {
            return false;
        };
        if let Err(e) = result {
            log(&format!("color not stored: {e}"));
        }
        self.keep_colors(own);
        true
    }

    fn keep_colors(&mut self, own: BTreeMap<String, String>) {
        if own == self.config.colors {
            return;
        }
        self.model.set_own_colors(own.clone());
        self.change_settings(|c| c.colors = own);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(id: u64, uid: &str, color: &str) -> ColorWrite {
        (id, uid.into(), color.into())
    }

    fn own(colors: &[(&str, &str)]) -> BTreeMap<String, String> {
        let text = |(uid, color): &(&str, &str)| (uid.to_string(), color.to_string());
        colors.iter().map(text).collect()
    }

    #[test]
    fn a_refused_color_is_kept_only_while_it_is_the_last_one_picked() {
        let mut waiting = vec![
            write(1, "a", "red"),
            write(2, "a", "blue"),
            write(3, "b", "green"),
        ];
        let none = own(&[]);
        // Red fails with blue on its way; blue is stored.
        assert_eq!(answered(&mut waiting, &none, 1, false), Some(own(&[])));
        assert_eq!(answered(&mut waiting, &none, 2, true), Some(own(&[])));
        let kept = answered(&mut waiting, &none, 3, false).unwrap();
        assert_eq!(kept, own(&[("b", "green")]));
        assert!(waiting.is_empty());
        assert_eq!(answered(&mut waiting, &kept, 3, true), None);
    }

    #[test]
    fn a_stored_color_ends_the_one_in_the_settings() {
        let mut waiting = vec![write(4, "b", "blue")];
        let before = own(&[("a", "red"), ("b", "green")]);
        let kept = answered(&mut waiting, &before, 4, true);
        assert_eq!(kept, Some(own(&[("a", "red")])));
    }

    #[test]
    fn a_menu_goes_with_its_source() {
        let source = |uid: &str| Source {
            uid: uid.into(),
            kind: eds_calendar::Kind::Calendar,
            name: uid.into(),
            color: None,
            enabled: true,
            account: String::new(),
            account_uid: String::new(),
            provider: String::new(),
            status: String::new(),
            needs_sign_in: false,
            backend: "local".into(),
            order: 0,
        };
        let menu = ColorMenu {
            uid: "a".into(),
            picker: None,
        };
        assert!(menu_of_none(Some(&menu), &[source("b")]));
        assert!(!menu_of_none(Some(&menu), &[source("b"), source("a")]));
        assert!(!menu_of_none(None, &[]));
    }
}
