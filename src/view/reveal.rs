//! Scrolling the sidebar so a color menu that opened below its end can be seen.

use cosmic::app::Task;
use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::operation::{Outcome, Scrollable};
use cosmic::iced::widget::scrollable::AbsoluteOffset;
use cosmic::iced::{Rectangle, Vector};
use cosmic::widget::Id;

use crate::app::Message;

/// The container around the sidebar. Its list is the first scrollable inside.
pub static SIDEBAR: std::sync::LazyLock<Id> = std::sync::LazyLock::new(|| Id::new("sidebar"));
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
    /// The sidebar has been reached, so the next scrollable is its list.
    inside: bool,
    view: Option<(Rectangle, f32)>,
    menu: Option<Rectangle>,
}

impl Operation<f32> for Measure {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&*SIDEBAR) {
            self.inside = true;
        } else if id == Some(&*MENU) {
            self.menu = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if self.inside && self.view.is_none() {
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

/// Scrolls the sidebar's list down by `by`.
struct Scroll {
    inside: bool,
    done: bool,
    by: f32,
}

impl Operation<Message> for Scroll {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Message>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle) {
        self.inside |= id == Some(&*SIDEBAR);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if self.inside && !self.done {
            self.done = true;
            state.scroll_by(
                AbsoluteOffset { x: 0.0, y: self.by },
                bounds,
                content_bounds,
            );
        }
    }
}

/// Measures the open menu and scrolls the sidebar by what of it is out of sight.
pub fn menu() -> Task<Message> {
    cosmic::iced::runtime::task::widget(Measure::default())
        .map(|y| cosmic::Action::App(Message::RevealBy(y)))
}

pub fn scroll(y: f32) -> Task<Message> {
    cosmic::iced::runtime::task::widget(Scroll {
        inside: false,
        done: false,
        by: y,
    })
    .map(cosmic::Action::App)
}
