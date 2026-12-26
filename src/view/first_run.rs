//! What the window shows before any online calendar is connected.

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button, column, container, icon, row};
use cosmic::{Element, theme};

use crate::app::Message;
use crate::fl;

/// The width the sentences wrap at.
const TEXT_W: f32 = 460.0;

pub fn view<'a>() -> Element<'a, Message> {
    let sp = theme::spacing();
    let providers = [
        "Google".to_string(),
        "Microsoft".to_string(),
        "Nextcloud".to_string(),
        "Exchange".to_string(),
        "CalDAV".to_string(),
    ];
    let chips = providers.into_iter().map(|p| {
        container(widget::text::caption(p))
            .padding([sp.space_xxxs, sp.space_xs])
            .class(theme::Container::Card)
            .into()
    });
    let actions = vec![
        button::suggested(fl!("add-account"))
            .on_press(Message::OpenAccounts)
            .into(),
        button::standard(fl!("first-run-local"))
            .on_press(Message::UseThisComputer)
            .into(),
    ];
    let centered =
        |t: widget::Text<'a, cosmic::Theme>| t.align_x(Alignment::Center).width(Length::Fill);
    let col = column::with_capacity(5)
        .spacing(sp.space_s)
        .align_x(Alignment::Center)
        .max_width(TEXT_W)
        .push(icon::from_name("x-office-calendar-symbolic").size(64))
        .push(centered(widget::text::title3(fl!("first-run-title"))))
        .push(centered(widget::text::body(fl!("first-run-body"))))
        .push(
            row::with_children(chips.collect::<Vec<_>>())
                .spacing(sp.space_xxs)
                .wrap(),
        )
        .push(row::with_children(actions).spacing(sp.space_xs).wrap());
    widget::scrollable(container(col).padding(sp.space_m).center_x(Length::Fill))
        .height(Length::Fill)
        .into()
}
