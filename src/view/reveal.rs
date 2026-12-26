//! Scrolling the sidebar so a color menu that opened below its end can be seen.

use cosmic::app::Task;
use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::operation::{Outcome, Scrollable};
use cosmic::iced::widget::scrollable::AbsoluteOffset;
use cosmic::iced::{Rectangle, Vector};
use cosmic::widget::Id;

use crate::app::Message;

pub static SIDEBAR: std::sync::LazyLock<Id> = std::sync::LazyLock::new(|| Id::new("sidebar-list"));
pub static MENU: std::sync::LazyLock<Id> = std::sync::LazyLock::new(|| Id::new("color-menu"));

/// How far the list has to scroll for `menu` to end inside `view`, its content having moved up by `moved`.
/// The menu's top never goes above the view's.
fn overflow(view: Rectangle, moved: f32, menu: Rectangle) -> f32 {
    let top = menu.y - moved;
    let below = top + menu.height - (view.y + view.height);
    below.min(top - view.y).max(0.0)
}

#[derive(Default)]
struct Measure {
    view: Option<(Rectangle, f32)>,
    menu: Option<Rectangle>,
}

impl Operation<f32> for Measure {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&*MENU) {
            self.menu = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&*SIDEBAR) {
            self.view = Some((bounds, translation.y));
        }
    }

    fn finish(&self) -> Outcome<f32> {
        match (self.view, self.menu) {
            (Some((view, moved)), Some(menu)) => Outcome::Some(overflow(view, moved, menu)),
            _ => Outcome::None,
        }
    }
}

/// Measures the open menu and scrolls the sidebar by what of it is out of sight.
pub fn menu() -> Task<Message> {
    cosmic::iced::runtime::task::widget(Measure::default())
        .map(|y| cosmic::Action::App(Message::RevealBy(y)))
}

pub fn scroll(y: f32) -> Task<Message> {
    cosmic::iced::widget::operation::scroll_by(SIDEBAR.clone(), AbsoluteOffset { x: 0.0, y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_is_scrolled_into_view_and_no_further_than_its_top() {
        let rect = |y, height| Rectangle {
            x: 0.0,
            y,
            width: 200.0,
            height,
        };
        let view = rect(100.0, 400.0);
        assert_eq!(overflow(view, 0.0, rect(200.0, 100.0)), 0.0);
        assert_eq!(overflow(view, 0.0, rect(450.0, 100.0)), 50.0);
        assert_eq!(overflow(view, 30.0, rect(480.0, 100.0)), 50.0);
        // Taller than the view: its top comes to the view's.
        assert_eq!(overflow(view, 0.0, rect(150.0, 600.0)), 50.0);
    }
}
