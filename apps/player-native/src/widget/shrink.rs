//! A part of a row that gives way first: laid out after the row's other parts (it says
//! `Fill`, and iced lays out what fills last) but only as wide as its content wants —
//! `flex: 0 1 auto`. The header's name (`.app-header .app-name`): in a narrow window it
//! ends in an ellipsis, then only the mark is left, and the Video | Music switch, Open
//! and ⋯ keep their room. Put it in a row whose only other `Fill` part is none.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer;
use ewe::iced::advanced::widget::{Operation, Tree, Widget, tree};
use ewe::iced::advanced::{Clipboard, Shell, overlay};
use ewe::iced::{Event, Length, Rectangle, Size, Vector, mouse};
use ewe::theme::Theme;
use ewe::{Element, Renderer};

pub struct Shrink<'a, Message> {
    content: Element<'a, Message>,
}

/// `content` at its own width, or less when the row has less left for it.
pub fn shrink<'a, Message>(content: impl Into<Element<'a, Message>>) -> Shrink<'a, Message> {
    Shrink {
        content: content.into(),
    }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Shrink<'a, Message> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, self.content.as_widget().size().height)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // a row hands a filling part min = max = what is left: the content gets no
        // minimum, so it takes what it wants, at most that
        let free = layout::Limits::new(Size::new(0.0, limits.min().height), limits.max());
        self.content.as_widget_mut().layout(tree, renderer, &free)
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
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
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
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Shrink<'a, Message>> for Element<'a, Message> {
    fn from(s: Shrink<'a, Message>) -> Self {
        Element::new(s)
    }
}
