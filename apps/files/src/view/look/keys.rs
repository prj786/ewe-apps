//! The quick look's keyboard: a layer that takes every key press the content
//! under it did not (`addEventListener('keydown', onKey, true)` in viewer.tsx
//! stopped them all), turns the ones it knows into messages, and keeps the rest
//! from the panes below — no arrow moves the selection behind the overlay, no
//! letter types into the filter, and Space does not open another look.

use ewe::iced::advanced::layout::{Layout, Limits, Node};
use ewe::iced::advanced::renderer;
use ewe::iced::advanced::widget::{Operation, Tree, Widget, tree};
use ewe::iced::advanced::{Clipboard, Shell, mouse, overlay};
use ewe::iced::keyboard::{self, Key, Modifiers};
use ewe::iced::{Event, Length, Rectangle, Size, Vector};
use ewe::theme::Theme;
use ewe::{Element, Renderer};

/// What a key press means (a message, or nothing).
type KeyMap<'a, Message> = Box<dyn Fn(&Key, Modifiers) -> Option<Message> + 'a>;

/// Wraps `content`; `map` names the message of a key (or none).
pub struct Catch<'a, Message> {
    content: Element<'a, Message>,
    map: KeyMap<'a, Message>,
}

pub fn catch<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    map: impl Fn(&Key, Modifiers) -> Option<Message> + 'a,
) -> Catch<'a, Message> {
    Catch {
        content: content.into(),
        map: Box::new(map),
    }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Catch<'a, Message> {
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
        self.content.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> Node {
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
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event {
            if let Some(m) = (self.map)(key, *modifiers) {
                shell.publish(m);
            }
            shell.capture_event();
        }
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

impl<'a, Message: 'a> From<Catch<'a, Message>> for Element<'a, Message> {
    fn from(c: Catch<'a, Message>) -> Self {
        Element::new(c)
    }
}
