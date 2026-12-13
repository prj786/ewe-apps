//! The play and pause glyphs filled (`.vp-play .icon { fill: currentColor }`): Lucide's
//! `play` / `pause` shapes in their 24-unit box, filled and stroked (2 units, round
//! joins) in one colour. The Lucide font only has the outlines.

use ewe::iced::mouse;
use ewe::iced::widget::canvas::{self, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use ewe::iced::{Color, Element, Length, Point, Rectangle, Renderer, Size};
use ewe::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Play,
    Pause,
}

struct Glyph {
    shape: Shape,
    color: Color,
}

impl<M> canvas::Program<M, Theme> for Glyph {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let k = bounds.width.min(bounds.height) / 24.0;
        let p = |x: f32, y: f32| Point::new(x * k, y * k);
        let path = match self.shape {
            Shape::Play => Path::new(|b| {
                b.move_to(p(6.0, 3.0));
                b.line_to(p(20.0, 12.0));
                b.line_to(p(6.0, 21.0));
                b.close();
            }),
            Shape::Pause => Path::new(|b| {
                b.rectangle(p(6.0, 4.0), Size::new(4.0 * k, 16.0 * k));
                b.rectangle(p(14.0, 4.0), Size::new(4.0 * k, 16.0 * k));
            }),
        };
        frame.fill(&path, self.color);
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(self.color)
                .with_width(2.0 * k)
                .with_line_join(LineJoin::Round)
                .with_line_cap(LineCap::Round),
        );
        vec![frame.into_geometry()]
    }
}

/// A filled play or pause glyph `size` px square in `color`.
pub fn glyph<'a, M: 'a>(shape: Shape, size: f32, color: Color) -> Element<'a, M, Theme, Renderer> {
    canvas::Canvas::new(Glyph { shape, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}
