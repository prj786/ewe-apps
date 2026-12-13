//! A row of the playlist (`.pl-row`): `surface-hover` under the pointer and while it
//! holds keyboard focus (`:focus-visible`), a trailing control (the remove button) that
//! shows only then (`visibility: hidden` until `:hover` / `:focus-within` — its space
//! stays), Enter and a double click play it, Delete removes it. A press focuses the row
//! without a ring (0.8.1's `li tabindex="0"` with `outline: none`). The trailing control
//! is no Tab stop: from the keyboard the row's own Delete does what it does.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::mouse::click::{self, Click};
use ewe::iced::advanced::renderer::{self, Quad};
use ewe::iced::advanced::widget::operation::{Focusable, Operation};
use ewe::iced::advanced::widget::{Tree, Widget, tree};
use ewe::iced::advanced::{Clipboard, Shell, overlay};
use ewe::iced::keyboard::{self, Key, key::Named};
use ewe::iced::{Event, Length, Point, Rectangle, Size, Vector, mouse};
use ewe::theme::{Theme, bg, rounded};
use ewe::{Element, Renderer};

pub struct Row<'a, Message> {
    /// `[content, trailing?]`
    children: Vec<Element<'a, Message>>,
    on_activate: Option<Message>,
    on_delete: Option<Message>,
}

/// A playlist row around `content` (a row of its own height).
pub fn row<'a, Message>(content: impl Into<Element<'a, Message>>) -> Row<'a, Message> {
    Row {
        children: vec![content.into()],
        on_activate: None,
        on_delete: None,
    }
}

impl<'a, Message> Row<'a, Message> {
    /// Shown at the end while the row is hovered or focused.
    pub fn trailing(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.children.truncate(1);
        self.children.push(e.into());
        self
    }
    /// Enter and a double click. Without it the row is no Tab stop.
    pub fn on_activate(mut self, m: Message) -> Self {
        self.on_activate = Some(m);
        self
    }
    /// The Delete key.
    pub fn on_delete(mut self, m: Message) -> Self {
        self.on_delete = Some(m);
        self
    }
}

#[derive(Debug, Default)]
struct State {
    focused: bool,
    /// focus came from the keyboard (Tab): the row looks hovered
    visible: bool,
    hovered: bool,
    last_click: Option<Click>,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
        self.visible = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
        self.visible = false;
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for Row<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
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
        let max = limits.max();
        let width = max.width;
        let trailing = match (self.children.get_mut(1), tree.children.get_mut(1)) {
            (Some(t), Some(tt)) => Some(t.as_widget_mut().layout(
                tt,
                renderer,
                &layout::Limits::new(Size::ZERO, max),
            )),
            _ => None,
        };
        let tw = trailing.as_ref().map_or(0.0, |n| n.size().width);
        let content = self.children[0].as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new((width - tw).max(0.0), max.height)),
        );
        let ch = content.size().height;
        let h = trailing.as_ref().map_or(ch, |n| ch.max(n.size().height));
        let mut nodes = vec![content.move_to(Point::new(0.0, (h - ch) / 2.0))];
        if let Some(n) = trailing {
            let s = n.size();
            nodes.push(n.move_to(Point::new(width - s.width, (h - s.height) / 2.0)));
        }
        layout::Node::with_children(Size::new(width, h), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.on_activate.is_some() {
            let st = tree.state.downcast_mut::<State>();
            operation.focusable(None, layout.bounds(), st);
        }
        let content = &mut self.children[0];
        let ct = &mut tree.children[0];
        let cl = layout.children().next();
        operation.traverse(&mut |op| {
            if let Some(cl) = cl {
                content.as_widget_mut().operate(ct, cl, renderer, op);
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
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        let (show_trailing, was_hovered) = {
            let st = tree.state.downcast_ref::<State>();
            (over || st.focused, st.hovered)
        };
        if was_hovered != over {
            tree.state.downcast_mut::<State>().hovered = over;
            shell.request_redraw();
        }
        let mut ls = layout.children();
        if let Some(cl) = ls.next() {
            self.children[0].as_widget_mut().update(
                &mut tree.children[0],
                event,
                cl,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        if let (Some(t), Some(tt), Some(tl)) = (
            self.children.get_mut(1),
            tree.children.get_mut(1),
            ls.next(),
        ) {
            let c = if show_trailing {
                cursor
            } else {
                mouse::Cursor::Unavailable
            };
            t.as_widget_mut()
                .update(tt, event, tl, c, renderer, clipboard, shell, viewport);
        }
        let st = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                match cursor.position_over(bounds) {
                    Some(p) => {
                        if self.on_activate.is_some() {
                            let was_visible = st.visible;
                            st.focused = true;
                            st.visible = false;
                            if was_visible {
                                shell.request_redraw();
                            }
                        }
                        let c = Click::new(p, mouse::Button::Left, st.last_click);
                        if c.kind() == click::Kind::Double
                            && let Some(m) = &self.on_activate
                        {
                            shell.publish(m.clone());
                        }
                        st.last_click = Some(c);
                    }
                    None if st.focused => {
                        st.unfocus();
                        shell.request_redraw();
                    }
                    None => {}
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. })
                if st.focused && !shell.is_event_captured() =>
            {
                let m = match key {
                    Key::Named(Named::Enter) => self.on_activate.clone(),
                    Key::Named(Named::Delete) => self.on_delete.clone(),
                    _ => None,
                };
                if let Some(m) = m {
                    shell.publish(m);
                    shell.capture_event();
                }
            }
            _ => {}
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
        use ewe::iced::advanced::Renderer as _;
        let st = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        let tk = theme.tokens();
        if over || (st.focused && st.visible) {
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: rounded(tk.shape.secondary),
                    shadow: Default::default(),
                    snap: true,
                },
                bg(tk.color.surface_hover),
            );
        }
        let mut ls = layout.children();
        if let Some(cl) = ls.next() {
            self.children[0].as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                cl,
                cursor,
                viewport,
            );
        }
        if (over || st.focused)
            && let (Some(t), Some(tt), Some(tl)) =
                (self.children.get(1), tree.children.get(1), ls.next())
        {
            t.as_widget()
                .draw(tt, renderer, theme, style, tl, cursor, viewport);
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
        let st = tree.state.downcast_ref::<State>();
        let show = cursor.is_over(layout.bounds()) || st.focused;
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .enumerate()
            .filter(|(i, _)| *i == 0 || show)
            .map(|(_, ((c, t), l))| {
                c.as_widget()
                    .mouse_interaction(t, l, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Row<'a, Message>> for Element<'a, Message> {
    fn from(r: Row<'a, Message>) -> Self {
        Element::new(r)
    }
}
