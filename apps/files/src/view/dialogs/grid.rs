//! `.props-grid`: `grid-template-columns: max-content 1fr` — the labels' column
//! is as wide as its widest label, the values take the rest and wrap. iced has
//! no such grid (a `row` per pair cannot share a max-content column), so this
//! small widget lays the pairs out: labels first, then the values beside them.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Operation, Tree};
use ewe::iced::advanced::{Clipboard, Shell, Widget, mouse, renderer};
use ewe::iced::{Event, Length, Point, Rectangle, Size, Vector};
use ewe::{Element, Renderer, Theme};

/// Pairs of a label and a value, `gap_x` apart across and `gap_y` down.
pub struct KeyGrid<'a, Message> {
    cells: Vec<Element<'a, Message>>,
    gap_x: f32,
    gap_y: f32,
}

/// A grid of `(label, value)` pairs.
pub fn key_grid<'a, Message>(
    pairs: impl IntoIterator<Item = (Element<'a, Message>, Element<'a, Message>)>,
    gap_x: f32,
    gap_y: f32,
) -> KeyGrid<'a, Message> {
    let mut cells = Vec::new();
    for (k, v) in pairs {
        cells.push(k);
        cells.push(v);
    }
    KeyGrid {
        cells,
        gap_x,
        gap_y,
    }
}

impl<'a, Message: 'a> From<KeyGrid<'a, Message>> for Element<'a, Message> {
    fn from(g: KeyGrid<'a, Message>) -> Self {
        Element::new(g)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for KeyGrid<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.cells.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.cells);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let mut nodes: Vec<layout::Node> = vec![layout::Node::default(); self.cells.len()];
        // the labels at their own width: the widest one sets the column
        let mut column = 0.0_f32;
        for (i, (cell, state)) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .step_by(2)
        {
            let node = cell.as_widget_mut().layout(
                state,
                renderer,
                &layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY)),
            );
            column = column.max(node.size().width);
            nodes[i] = node;
        }
        let value_width = (width - column - self.gap_x).max(0.0);
        let mut y = 0.0;
        let pairs = self.cells.len() / 2;
        for row in 0..pairs {
            let (k, v) = (2 * row, 2 * row + 1);
            let node = self.cells[v].as_widget_mut().layout(
                &mut tree.children[v],
                renderer,
                &layout::Limits::new(Size::ZERO, Size::new(value_width, f32::INFINITY))
                    .width(value_width),
            );
            let height = nodes[k].size().height.max(node.size().height);
            nodes[k] = std::mem::take(&mut nodes[k]).move_to(Point::new(0.0, y));
            nodes[v] = node.move_to(Point::new(column + self.gap_x, y));
            y += height;
            if row + 1 < pairs {
                y += self.gap_y;
            }
        }
        layout::Node::with_children(Size::new(width, y), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.traverse(&mut |op| {
            for ((cell, state), l) in self
                .cells
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                cell.as_widget_mut().operate(state, l, renderer, op);
            }
        });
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
        for ((cell, state), l) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            cell.as_widget_mut().update(
                state, event, l, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.cells
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((c, s), l)| {
                c.as_widget()
                    .mouse_interaction(s, l, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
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
        for ((cell, state), l) in self.cells.iter().zip(&tree.children).zip(layout.children()) {
            cell.as_widget()
                .draw(state, renderer, theme, style, l, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<ewe::iced::advanced::overlay::Element<'b, Message, Theme, Renderer>> {
        ewe::iced::advanced::overlay::from_children(
            &mut self.cells,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
