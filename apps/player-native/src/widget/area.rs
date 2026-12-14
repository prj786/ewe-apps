//! The stage's hole: a widget that fills its space, draws nothing (the window is
//! transparent there and the video's sub-surface below shows through), and tells the
//! app where it is whenever that changes — the host sub-surface follows it. The part of
//! libewe ask 3 (`ewe::video`) that a widget can do.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer;
use ewe::iced::advanced::widget::{self, Tree, Widget};
use ewe::iced::advanced::{Clipboard, Shell};
use ewe::iced::mouse;
use ewe::iced::{Element, Event, Length, Rectangle, Size};
use ewe::theme::Theme;

pub struct Area<'a, M> {
    on_bounds: Box<dyn Fn(Rectangle) -> M + 'a>,
}

/// A hole that reports its bounds (logical pixels, the window's coordinates).
pub fn area<'a, M>(on_bounds: impl Fn(Rectangle) -> M + 'a) -> Area<'a, M> {
    Area {
        on_bounds: Box::new(on_bounds),
    }
}

#[derive(Default)]
struct State {
    said: Option<Rectangle>,
}

impl<'a, M> Widget<M, Theme, ewe::iced::Renderer> for Area<'a, M> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        _: &mut Tree,
        _: &ewe::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        _: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &ewe::iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        // every event (a redraw is one) after a layout: say the box when it moved
        let st = tree.state.downcast_mut::<State>();
        let b = layout.bounds();
        if st.said != Some(b) {
            st.said = Some(b);
            shell.publish((self.on_bounds)(b));
        }
    }
    fn draw(
        &self,
        _: &Tree,
        _: &mut ewe::iced::Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}

impl<'a, M: 'a> From<Area<'a, M>> for Element<'a, M, Theme, ewe::iced::Renderer> {
    fn from(a: Area<'a, M>) -> Self {
        Element::new(a)
    }
}
