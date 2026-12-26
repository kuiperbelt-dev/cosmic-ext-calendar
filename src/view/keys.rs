//! Keys that a widget inside would otherwise take, or that depend on what it shows, decided from the
//! key event itself.

use cosmic::iced::core::event::Event;
use cosmic::iced::core::widget::{Id, Operation, Tree, tree};
use cosmic::iced::core::{
    Clipboard, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout, mouse, overlay,
    renderer,
};
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::{Element, Renderer, Theme};

#[derive(Clone, Copy)]
enum Rule {
    /// Ctrl+Enter sends the message, and the widgets inside never see the press.
    CtrlEnter,
    /// Escape closes the dropdown's list while it is open, and sends the message.
    ClosesList,
}

/// Ctrl+Enter anywhere reaching `content` is `message`. A field's own submit cannot tell it from Enter.
pub fn ctrl_enter<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    message: M,
) -> Element<'a, M> {
    Element::new(Keys {
        content: content.into(),
        rule: Rule::CtrlEnter,
        message,
    })
}

/// `dropdown` with its list closed by Escape. `message` says that the press has been used up.
pub fn escape_closes_list<'a, M: Clone + 'a>(
    dropdown: impl Into<Element<'a, M>>,
    message: M,
) -> Element<'a, M> {
    Element::new(Keys {
        content: dropdown.into(),
        rule: Rule::ClosesList,
        message,
    })
}

/// A widget that stands for `content` in the tree, and looks at its key presses first.
struct Keys<'a, M> {
    content: Element<'a, M>,
    rule: Rule,
    message: M,
}

impl<M: Clone> Widget<M, Theme, Renderer> for Keys<'_, M> {
    fn id(&self) -> Option<Id> {
        self.content.as_widget().id()
    }

    fn set_id(&mut self, id: Id) {
        self.content.as_widget_mut().set_id(id);
    }

    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.as_widget_mut().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let pressed = match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if !shell.is_event_captured() =>
            {
                Some((key, modifiers))
            }
            _ => None,
        };
        if let Some((Key::Named(named), modifiers)) = pressed {
            match self.rule {
                Rule::CtrlEnter if *named == Named::Enter && modifiers.command() => {
                    shell.publish(self.message.clone());
                    shell.capture_event();
                    return;
                }
                Rule::ClosesList if *named == Named::Escape => {
                    // A list that is open is the dropdown's overlay.
                    let open = self
                        .content
                        .as_widget_mut()
                        .overlay(tree, layout, renderer, viewport, Vector::ZERO)
                        .is_some();
                    if open {
                        use cosmic::widget::dropdown::{State, operation::Dropdown as _};
                        tree.state.downcast_mut::<State>().close();
                        shell.publish(self.message.clone());
                        shell.capture_event();
                        shell.request_redraw();
                    }
                }
                _ => {}
            }
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        rectangles: &mut cosmic::iced::core::clipboard::DndDestinationRectangles,
    ) {
        self.content
            .as_widget()
            .drag_destinations(tree, layout, renderer, rectangles);
    }
}
