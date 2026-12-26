//! A sidebar row's menu button and the menu of colors under the row. The menu is part of the sidebar, so
//! Tab reaches it and it is in the accessibility tree.

use calendar_core::colors::PALETTE;
use cosmic::iced::widget::container::Style;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::color_picker::ColorPickerUpdate;
use cosmic::widget::{self, button, column, container, icon, mouse_area, row, text, tooltip};
use cosmic::{Element, theme};
use eds_calendar::{Kind, Source};

use super::style::{self, parse_hex};
use crate::app::{App, ColorMsg, Message};
use crate::fl;

const SWATCH: f32 = 22.0;
const MORE_W: f32 = 20.0;
pub const PICKER_W: f32 = 300.0;
const PER_ROW: usize = 6;

fn msg(m: ColorMsg) -> Message {
    Message::Color(m)
}

fn label(name: &str) -> String {
    match name {
        "red" => fl!("color-red"),
        "pink" => fl!("color-pink"),
        "orange" => fl!("color-orange"),
        "yellow" => fl!("color-yellow"),
        "light-green" => fl!("color-light-green"),
        "green" => fl!("color-green"),
        "blue" => fl!("color-blue"),
        "indigo" => fl!("color-indigo"),
        "lavender" => fl!("color-lavender"),
        "purple" => fl!("color-purple"),
        "brown" => fl!("color-brown"),
        _ => fl!("color-gray"),
    }
}

/// The row of a source: `main`, then the menu button, which shows while the pointer is over the row, the
/// button has the keyboard or its menu is open. A right click opens the menu too.
pub fn row_with_menu<'a>(
    app: &'a App,
    s: &'a Source,
    main: Element<'a, Message>,
) -> Element<'a, Message> {
    let menu = app.color_menu.as_ref().filter(|m| m.uid == s.uid);
    let visible = menu.is_some() || app.hover_row.as_ref() == Some(&s.uid);
    // A glyph, not an icon: it takes the button's text color, so it can blend in until wanted.
    // No container around it: a container would give it the theme's text color back.
    let dots = text::title4("⋮")
        .width(Length::Fixed(MORE_W))
        .align_x(Alignment::Center);
    let more = button::custom(dots)
        .padding(0)
        .class(more_style(visible))
        .name(fl!("color-of", name = s.name.clone()))
        .on_press(msg(ColorMsg::Menu(s.uid.clone())));
    let line = row::with_capacity(2)
        .align_y(Alignment::Center)
        .push(container(main).width(Length::Fill))
        .push(more);
    let line = mouse_area(line)
        .on_enter(msg(ColorMsg::Enter(s.uid.clone())))
        .on_exit(msg(ColorMsg::Leave(s.uid.clone())))
        .on_right_press(msg(ColorMsg::Menu(s.uid.clone())));
    // A column even with the menu closed, so opening it does not move the keyboard focus.
    let mut col = column::with_capacity(2).push(line);
    if menu.is_some() {
        col = col.push(card(s));
    }
    col.into()
}

fn more_style(visible: bool) -> theme::Button {
    fn look(t: &cosmic::Theme, shown: bool, focused: bool, over: bool) -> button::Style {
        let c = t.cosmic();
        let mut s = button::Style::new();
        s.border_radius = c.corner_radii.radius_s.into();
        s.text_color = Some(if shown || focused {
            c.on_bg_color().into()
        } else {
            // The renderer draws see-through text solid, so it takes the ground's color.
            c.bg_color().into()
        });
        if over {
            s.background = Some(Background::Color(c.bg_component_color().into()));
        }
        if focused {
            s.outline_width = 2.0;
            s.outline_color = c.accent.base.into();
        }
        s
    }
    theme::Button::Custom {
        active: Box::new(move |focused, t| look(t, visible, focused, false)),
        disabled: Box::new(move |t| look(t, visible, false, false)),
        hovered: Box::new(|focused, t| look(t, true, focused, true)),
        pressed: Box::new(|focused, t| look(t, true, focused, true)),
    }
}

/// A round sample of `color`, checked when it is the source's own.
fn sample<'a>(color: Color, current: bool) -> Element<'a, Message> {
    let mark: Element<'a, Message> = if current {
        icon::from_name("object-select-symbolic").size(14).into()
    } else {
        widget::space::horizontal().width(0.0).into()
    };
    container(mark)
        .center(Length::Fixed(SWATCH))
        .class(theme::Container::custom(move |t| Style {
            background: Some(Background::Color(color)),
            icon_color: Some(style::on_color(t, color)),
            border: Border {
                radius: (SWATCH / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }))
        .into()
}

fn swatch<'a>(uid: &str, name: &str, hex: &str, current: bool) -> Element<'a, Message> {
    let color = parse_hex(hex).unwrap_or(Color::TRANSPARENT);
    let name = label(name);
    let spoken = if current {
        fl!("color-current", name = name.clone())
    } else {
        name.clone()
    };
    let pick = button::custom(sample(color, current))
        .padding(2)
        .class(theme::Button::Icon)
        .name(spoken)
        .on_press(msg(ColorMsg::Pick(uid.to_string(), hex.to_string())));
    tooltip(pick, text::caption(name), tooltip::Position::Top).into()
}

fn card<'a>(s: &'a Source) -> Element<'a, Message> {
    let sp = theme::spacing();
    let current = s.color.as_deref();
    let mut col = column::with_capacity(3).spacing(sp.space_xxxs);
    for chunk in PALETTE.chunks(PER_ROW) {
        let mut r = row::with_capacity(PER_ROW);
        for (name, hex) in chunk {
            r = r.push(swatch(&s.uid, name, hex, current == Some(*hex)));
        }
        col = col.push(r);
    }
    let own = current.filter(|c| PALETTE.iter().all(|(_, hex)| hex != c));
    let mut custom = row::with_capacity(2)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center);
    if let Some(color) = own.and_then(parse_hex) {
        custom = custom.push(sample(color, true));
    }
    custom = custom.push(text::body(fl!("color-custom")));
    col = col.push(
        button::custom(custom)
            .padding(sp.space_xxs)
            .width(Length::Fill)
            .class(theme::Button::MenuItem)
            .on_press(msg(ColorMsg::Custom)),
    );
    // A list's menu is where somebody looks when one of its tasks is missing.
    if s.kind == Kind::TaskList && s.backend == "gtasks" {
        col = col.push(
            container(text::caption(fl!("task-google-repeats")).width(Length::Fill))
                .padding(sp.space_xxs),
        );
    }
    container(col)
        .id(super::reveal::MENU.clone())
        .padding(sp.space_xxs)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .class(theme::Container::Card)
        .into()
}

/// The dialog a custom color is mixed in.
pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    let menu = app.color_menu.as_ref()?;
    let picker = menu.picker.as_ref()?;
    let name = app.model.source(&menu.uid)?.name.clone();
    let mix = picker.builder(|u| msg(ColorMsg::Picker(u))).build(
        fl!("color-recent"),
        fl!("color-copy"),
        fl!("color-copied"),
    );
    Some(
        widget::dialog()
            .title(fl!("color-of", name = name))
            .control(
                container(container(mix).width(Length::Fixed(PICKER_W))).center_x(Length::Fill),
            )
            .primary_action(
                button::suggested(fl!("color-use"))
                    .id(crate::app::DIALOG_PRIMARY.clone())
                    .on_press(msg(ColorMsg::Picker(ColorPickerUpdate::AppliedColor))),
            )
            .secondary_action(
                button::standard(fl!("cancel"))
                    .on_press(msg(ColorMsg::Picker(ColorPickerUpdate::Cancel))),
            )
            .into(),
    )
}
