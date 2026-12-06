//! A wrapper that notices what happens around its content: a mouse press
//! outside it (the operations panel closes, an inline rename commits — "blur"
//! in the old page) and Esc (the rename stops). The press is not taken: it goes
//! on to whatever is under the pointer, as a click outside did in the web page.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Operation, Tree};
use ewe::iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use ewe::iced::keyboard::{self, key};
use ewe::iced::{Event, Length, Rectangle, Size, Vector};
use ewe::{Element, Renderer, Theme};

/// `content`, watched. Build with [`watch`].
pub struct Watch<'a, Message> {
    content: Element<'a, Message>,
    on_outside: Option<Message>,
    on_escape: Option<Message>,
}

/// Watch `content` for presses outside it and for Esc.
pub fn watch<'a, Message>(content: impl Into<Element<'a, Message>>) -> Watch<'a, Message> {
    Watch {
        content: content.into(),
        on_outside: None,
        on_escape: None,
    }
}

impl<'a, Message> Watch<'a, Message> {
    /// Sent when a mouse button goes down anywhere outside the content.
    pub fn on_outside(mut self, message: Message) -> Self {
        self.on_outside = Some(message);
        self
    }
    /// Sent when Esc is pressed (taken: the content does not see it).
    pub fn on_escape(mut self, message: Message) -> Self {
        self.on_escape = Some(message);
        self
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Watch<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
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
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let (
            Some(m),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key::Named::Escape),
                ..
            }),
        ) = (&self.on_escape, event)
        {
            shell.publish(m.clone());
            shell.capture_event();
            return;
        }
        if let (Some(m), Event::Mouse(mouse::Event::ButtonPressed(_)), Some(at)) =
            (&self.on_outside, event, cursor.position())
            && !layout.bounds().contains(at)
        {
            shell.publish(m.clone());
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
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
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Watch<'a, Message>> for Element<'a, Message> {
    fn from(w: Watch<'a, Message>) -> Self {
        Element::new(w)
    }
}
