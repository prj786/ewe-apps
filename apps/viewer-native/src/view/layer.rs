//! A child drawn in a layer of its own, clipped to its bounds.
//!
//! iced 0.14's `container(..).clip(true)` only narrows the viewport its child
//! is told about — it starts no layer — and a canvas draws its geometry without
//! one. The software renderer draws an image with its *layer's* clip (it skips
//! the image's own), so a picture zoomed past the stage was painted over the
//! header and the toolbar, under their text (the header's background lost).
//! [`layer`] starts a layer at the child's bounds, so whatever it draws stays
//! there. (A libewe ask: clip canvas images to the frame's clip.)

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer;
use ewe::iced::advanced::widget::{Operation, Tree, Widget};
use ewe::iced::advanced::{Clipboard, Shell, overlay};
use ewe::iced::{Element, Event, Length, Rectangle, Size, Vector, mouse};

/// `content` in a layer clipped to its own bounds.
pub fn layer<'a, M, Theme, R>(
    content: impl Into<Element<'a, M, Theme, R>>,
) -> Element<'a, M, Theme, R>
where
    M: 'a,
    Theme: 'a,
    R: renderer::Renderer + 'a,
{
    Element::new(Layer {
        content: content.into(),
    })
}

struct Layer<'a, M, Theme, R> {
    content: Element<'a, M, Theme, R>,
}

impl<M, Theme, R> Widget<M, Theme, R> for Layer<'_, M, Theme, R>
where
    R: renderer::Renderer,
{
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

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &R,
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
        renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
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
        renderer: &R,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        renderer.with_layer(bounds, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, R>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
