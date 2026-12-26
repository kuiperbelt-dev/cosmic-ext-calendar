//! Shared pieces of the views: calendar colors, chips, dividers and names.

use calendar_core::Entry;
use chrono::Weekday;
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::widget::container::Style;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, container, row};
use cosmic::{Element, theme};

use crate::app::{App, Message};

/// Space between the edge of a chip and its text.
pub const CHIP_PAD: f32 = 4.0;
/// The colored stripe at the left of an event.
pub const STRIPE_W: f32 = 3.0;
/// Corner radii of chips and their stripes: the theme's smallest step.
pub fn radius(t: &cosmic::Theme) -> [f32; 4] {
    t.cosmic().corner_radii.radius_xs
}

/// A calendar's color from EDS's `#rrggbb`.
pub fn parse_hex(hex: &str) -> Option<Color> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// How bright a color looks, from 0 to 1 (WCAG relative luminance).
fn luminance(c: Color) -> f32 {
    let linear = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// Whichever of two inks stands out more against `ground`.
fn readable(ground: Color, one: Color, other: Color) -> Color {
    let contrast = |ink| {
        let (a, b) = (luminance(ink), luminance(ground));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    if contrast(one) >= contrast(other) {
        one
    } else {
        other
    }
}

/// The theme's ink for a mark on a solid calendar color: its ground color or the one written on it.
pub fn on_color(t: &cosmic::Theme, ground: Color) -> Color {
    let c = t.cosmic();
    readable(ground, c.bg_color().into(), c.on_bg_color().into())
}

/// The color of the calendar an entry belongs to, when it has one; views fall back to the accent.
pub fn entry_color(app: &App, e: &Entry) -> Option<Color> {
    app.model
        .source(&e.key.source)
        .and_then(|s| s.color.as_deref())
        .and_then(parse_hex)
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// `content` filling its space, tinted with the accent while `lit`: where a dragged event would land.
pub fn drop_tint<'a>(content: Element<'a, Message>, lit: bool) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(theme::Container::custom(move |t| Style {
            background: lit
                .then(|| Background::Color(with_alpha(t.cosmic().accent.base.into(), 0.18))),
            ..Default::default()
        }))
        .into()
}

/// Text on one line, cut with an ellipsis at the end of its width.
pub fn one_line<'a>(t: widget::Text<'a, cosmic::Theme>) -> widget::Text<'a, cosmic::Theme> {
    t.wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
}

/// How strongly an event's tint shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    Normal,
    Strong,
    Past,
    /// An invitation still waiting for an answer: an outline with no fill.
    Unanswered,
}

impl Weight {
    fn alpha(self) -> f32 {
        match self {
            Weight::Normal => 0.28,
            Weight::Strong => 0.45,
            Weight::Past => 0.12,
            Weight::Unanswered => 0.0,
        }
    }
}

/// A colored block for an event: a tinted card with a stripe on its left edge. `selected` outlines
/// it in the accent color.
pub fn chip<'a>(
    content: Element<'a, Message>,
    color: Option<Color>,
    weight: Weight,
    selected: bool,
    height: Length,
) -> Element<'a, Message> {
    let stripe = container(widget::space::horizontal().width(STRIPE_W))
        .height(Length::Fill)
        .class(theme::Container::custom(move |t| Style {
            background: Some(Background::Color(
                color.unwrap_or_else(|| t.cosmic().accent.base.into()),
            )),
            border: Border {
                radius: radius(t).into(),
                ..Default::default()
            },
            ..Default::default()
        }));
    let body = container(content)
        .padding([1.0, CHIP_PAD])
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true);
    container(row::with_capacity(2).push(stripe).push(body))
        .width(Length::Fill)
        .height(height)
        .clip(true)
        .class(theme::Container::custom(move |t| {
            let base = color.unwrap_or_else(|| t.cosmic().accent.base.into());
            Style {
                background: Some(Background::Color(with_alpha(base, weight.alpha()))),
                text_color: Some(if weight == Weight::Past {
                    with_alpha(t.cosmic().on_bg_color().into(), 0.6)
                } else {
                    t.cosmic().on_bg_color().into()
                }),
                border: if selected {
                    Border {
                        radius: radius(t).into(),
                        width: 2.0,
                        color: t.cosmic().accent.base.into(),
                    }
                } else {
                    Border {
                        radius: radius(t).into(),
                        width: if weight == Weight::Unanswered {
                            1.0
                        } else {
                            0.0
                        },
                        color: base,
                    }
                },
                ..Default::default()
            }
        }))
        .into()
}

/// A one-pixel line across, in the theme's divider color.
pub fn hline<'a, M: 'a>() -> Element<'a, M> {
    container(widget::space::vertical().height(1.0))
        .width(Length::Fill)
        .class(theme::Container::custom(|t| Style {
            background: Some(Background::Color(t.cosmic().bg_divider().into())),
            ..Default::default()
        }))
        .into()
}

/// A one-pixel line down.
pub fn vline<'a, M: 'a>() -> Element<'a, M> {
    container(widget::space::horizontal().width(1.0))
        .height(Length::Fill)
        .class(theme::Container::custom(|t| Style {
            background: Some(Background::Color(t.cosmic().bg_divider().into())),
            ..Default::default()
        }))
        .into()
}

/// A day's number, in an accent circle when it is today.
pub fn day_number<'a, M: 'a>(n: u32, today: bool, dim: bool, size: f32) -> Element<'a, M> {
    let label = if today {
        widget::text::heading(n.to_string())
    } else {
        widget::text::body(n.to_string())
    };
    container(label)
        .center(Length::Fixed(size))
        .class(theme::Container::custom(move |t| {
            let c = t.cosmic();
            if today {
                Style {
                    background: Some(Background::Color(c.accent.base.into())),
                    text_color: Some(c.on_accent_color().into()),
                    border: Border {
                        radius: (size / 2.0).into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            } else {
                Style {
                    text_color: Some(if dim {
                        with_alpha(c.on_bg_color().into(), 0.5)
                    } else {
                        c.on_bg_color().into()
                    }),
                    ..Default::default()
                }
            }
        }))
        .align_y(Alignment::Center)
        .into()
}

/// Names come from the date locale, not from the translation files.
pub fn month_name(m: u32) -> String {
    calendar_core::names::month(m)
}

pub fn weekday_short(d: Weekday) -> String {
    calendar_core::names::weekday_short(d)
}

/// The first letter of a weekday's name.
pub fn weekday_initial(d: Weekday) -> String {
    weekday_short(d).chars().take(1).collect()
}

pub fn weekday_long(d: Weekday) -> String {
    calendar_core::names::weekday_long(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_takes_the_ink_that_stands_out() {
        let (dark, light) = (Color::from_rgb8(0, 0, 0), Color::from_rgb8(255, 255, 255));
        let ink = |hex| readable(parse_hex(hex).unwrap(), dark, light);
        assert_eq!(ink("#f6bf26"), dark);
        assert_eq!(ink("#e67c73"), dark);
        assert_eq!(ink("#3f51b5"), light);
        assert_eq!(ink("#0b8043"), light);
        assert_eq!(readable(parse_hex("#f6bf26").unwrap(), light, dark), dark);
    }

    #[test]
    fn a_calendar_color_parses_from_hex() {
        let c = parse_hex("#e66100").unwrap();
        assert_eq!(c, Color::from_rgb8(0xe6, 0x61, 0x00));
        assert_eq!(parse_hex("e66100"), None);
        assert_eq!(parse_hex("#e661"), None);
        assert_eq!(parse_hex("#gg0000"), None);
    }
}
