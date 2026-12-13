//! The bar's two sliders, drawn as 0.8.1 drew them on the dark gradient:
//!
//! - **seek** (`.vp-seek`): a `space-xs` track in `neutral-0 25%` (a `space-xxs` thicker
//!   under the pointer), the buffered ranges in `neutral-0 30%`, the played part in
//!   `accent`, the white thumb (`icon-sm`, `shadow-sm`) and the hover time in a small
//!   `surface-overlay` bubble above the pointer (`font-size-xs`, `shadow-float`);
//!   pressing jumps there, dragging scrubs.
//! - **volume** (`.vp-volume-slider`): the kit's `.slider` — a `space-xs` track filled in
//!   `accent` (`warning` above 100 %), the rest `neutral-0 25%`, a `neutral-0` thumb with
//!   a `black` 2px ring, a touch larger under the pointer.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer::{self, Quad};
use ewe::iced::advanced::text::{self as adv_text, Renderer as _};
use ewe::iced::advanced::widget::{self, Tree, Widget};
use ewe::iced::advanced::{Clipboard, Renderer as _, Shell};
use ewe::iced::alignment;
use ewe::iced::mouse;
use ewe::iced::{
    Background, Border, Element, Event, Length, Pixels, Point, Rectangle, Shadow, Size, border,
};
use ewe::theme::{Theme, color, shadow};

use crate::style::mix;

pub enum Kind<'a> {
    Seek {
        duration: f64,
        buffered: &'a [(f64, f64)],
    },
    Volume {
        max: f64,
    },
}

pub struct Track<'a, M> {
    kind: Kind<'a>,
    value: f64,
    on_change: Box<dyn Fn(f64) -> M + 'a>,
    on_release: Option<M>,
    width: Length,
}

/// The seek bar: `value` seconds of `duration`.
pub fn seek<'a, M>(
    value: f64,
    duration: f64,
    buffered: &'a [(f64, f64)],
    on_change: impl Fn(f64) -> M + 'a,
) -> Track<'a, M> {
    Track {
        kind: Kind::Seek { duration, buffered },
        value,
        on_change: Box::new(on_change),
        on_release: None,
        width: Length::Fill,
    }
}

/// The volume slider: `value` of `max` (1.5 = 150 %).
pub fn volume<'a, M>(value: f64, max: f64, on_change: impl Fn(f64) -> M + 'a) -> Track<'a, M> {
    Track {
        kind: Kind::Volume { max },
        value,
        on_change: Box::new(on_change),
        on_release: None,
        width: Length::Fill,
    }
}

impl<'a, M> Track<'a, M> {
    pub fn on_release(mut self, m: M) -> Self {
        self.on_release = Some(m);
        self
    }
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }
    fn max(&self) -> f64 {
        match self.kind {
            Kind::Seek { duration, .. } => duration,
            Kind::Volume { max } => max,
        }
    }
}

#[derive(Default)]
struct State {
    dragging: bool,
    /// The pointer's x inside the bar, while it is over it.
    hover: Option<f32>,
}

/// Where `x` falls along `bounds`, 0 … 1 (the music bar's range too).
pub(crate) fn ratio_at(bounds: Rectangle, x: f32) -> f64 {
    if bounds.width <= 0.0 {
        0.0
    } else {
        ((x - bounds.x) / bounds.width).clamp(0.0, 1.0) as f64
    }
}

impl<'a, M: Clone> Widget<M, Theme, ewe::iced::Renderer> for Track<'a, M> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }
    fn layout(
        &mut self,
        _: &mut Tree,
        _: &ewe::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let h = ewe::theme::tokens().size.control_sm;
        layout::atomic(limits, self.width, Length::Fixed(h))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &ewe::iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let max = self.max();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(bounds) {
                    st.dragging = true;
                    if max > 0.0 {
                        shell.publish((self.on_change)(ratio_at(bounds, p.x) * max));
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let over = cursor.position_over(bounds).map(|p| p.x - bounds.x);
                if over != st.hover {
                    st.hover = over;
                    shell.request_redraw();
                }
                if st.dragging && max > 0.0 {
                    shell.publish((self.on_change)(ratio_at(bounds, position.x) * max));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if st.hover.take().is_some() {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if st.dragging => {
                st.dragging = false;
                if let Some(m) = self.on_release.clone() {
                    shell.publish(m);
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                if let Kind::Volume { max } = self.kind {
                    let y = match delta {
                        mouse::ScrollDelta::Lines { y, .. }
                        | mouse::ScrollDelta::Pixels { y, .. } => *y,
                    };
                    if y != 0.0 {
                        let step = if y > 0.0 { 0.05 } else { -0.05 };
                        shell.publish((self.on_change)((self.value + step).clamp(0.0, max)));
                        shell.capture_event();
                    }
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &ewe::iced::Renderer,
    ) -> mouse::Interaction {
        let st = tree.state.downcast_ref::<State>();
        if st.dragging || cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut ewe::iced::Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_ref::<State>();
        let tk = theme.tokens();
        let c = &tk.color;
        let s = &tk.size;
        let b = layout.bounds();
        let hovered = st.hover.is_some() || st.dragging;
        let max = self.max();
        let ratio = if max > 0.0 {
            (self.value / max).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let thick = match self.kind {
            Kind::Seek { .. } if hovered => s.space_xs + s.space_xxs,
            _ => s.space_xs,
        };
        let track = Rectangle {
            x: b.x,
            y: b.center_y() - thick / 2.0,
            width: b.width,
            height: thick,
        };
        let round = Border {
            radius: border::radius(tk.shape.full),
            ..Border::default()
        };
        let quad = |bounds: Rectangle| Quad {
            bounds,
            border: round,
            shadow: Shadow::default(),
            snap: false,
        };
        renderer.fill_quad(quad(track), Background::Color(mix(c.neutral_0, 0.25)));
        match self.kind {
            Kind::Seek { duration, buffered } => {
                if duration > 0.0 {
                    for &(a, e) in buffered {
                        let x0 = (a / duration).clamp(0.0, 1.0) as f32;
                        let x1 = (e / duration).clamp(0.0, 1.0) as f32;
                        if x1 > x0 {
                            let r = Rectangle {
                                x: track.x + x0 * track.width,
                                width: (x1 - x0) * track.width,
                                ..track
                            };
                            renderer.fill_quad(quad(r), Background::Color(mix(c.neutral_0, 0.30)));
                        }
                    }
                }
                if ratio > 0.0 {
                    renderer.fill_quad(
                        quad(Rectangle {
                            width: ratio * track.width,
                            ..track
                        }),
                        Background::Color(color(c.accent)),
                    );
                }
                if hovered {
                    let d = s.icon_sm;
                    let cx = track.x + ratio * track.width;
                    let thumb = Rectangle {
                        x: cx - d / 2.0,
                        y: b.center_y() - d / 2.0,
                        width: d,
                        height: d,
                    };
                    renderer.fill_quad(
                        Quad {
                            bounds: thumb,
                            border: round,
                            shadow: shadow(tk.shadow.sm),
                            snap: false,
                        },
                        Background::Color(color(c.neutral_0)),
                    );
                }
                if let (Some(x), true) = (st.hover, duration > 0.0) {
                    let at = ratio_at(b, b.x + x) * duration;
                    draw_bubble(
                        renderer,
                        theme,
                        Point::new(b.x + x, b.y),
                        &ewe_player_core::media::format_clock(at, false),
                        viewport,
                    );
                }
            }
            Kind::Volume { max } => {
                let boosted = self.value > 1.0 + 1e-6 && max > 1.0;
                let fill = if boosted { c.warning } else { c.accent };
                if ratio > 0.0 {
                    renderer.fill_quad(
                        quad(Rectangle {
                            width: ratio * track.width,
                            ..track
                        }),
                        Background::Color(color(fill)),
                    );
                }
                let d = if hovered { s.icon_sm * 1.15 } else { s.icon_sm };
                let cx =
                    (track.x + ratio * track.width).clamp(b.x + d / 2.0, b.x + b.width - d / 2.0);
                let thumb = Rectangle {
                    x: cx - d / 2.0,
                    y: b.center_y() - d / 2.0,
                    width: d,
                    height: d,
                };
                renderer.fill_quad(
                    Quad {
                        bounds: thumb,
                        border: Border {
                            color: color(c.black),
                            width: tk.shape.border_2,
                            radius: border::radius(tk.shape.full),
                        },
                        shadow: shadow(tk.shadow.sm),
                        snap: false,
                    },
                    Background::Color(color(c.neutral_0)),
                );
            }
        }
    }
}

/// `.vp-seek-hover`: the time under the pointer, centred over it, `space-xxs` above
/// the bar.
fn draw_bubble(
    renderer: &mut ewe::iced::Renderer,
    theme: &Theme,
    at: Point,
    label: &str,
    viewport: &Rectangle,
) {
    let tk = theme.tokens();
    let s = &tk.size;
    let size = s.font_xs;
    let line = s.line_xs;
    // tabular figures: every digit is about as wide as a "0" of this face and size
    let w = label.chars().count() as f32 * size * 0.62 + s.space_s * 2.0;
    let h = line + s.space_xxs * 2.0;
    let x = (at.x - w / 2.0)
        .max(viewport.x)
        .min(viewport.x + viewport.width - w);
    let r = Rectangle {
        x,
        y: at.y - s.space_xxs - h,
        width: w,
        height: h,
    };
    renderer.with_layer(*viewport, |renderer| {
        renderer.fill_quad(
            Quad {
                bounds: r,
                border: Border {
                    radius: border::radius(tk.shape.secondary),
                    ..Border::default()
                },
                shadow: shadow(tk.shadow.float),
                snap: true,
            },
            Background::Color(color(tk.color.surface_overlay)),
        );
        renderer.fill_text(
            adv_text::Text {
                content: label.to_string(),
                bounds: Size::new(r.width, r.height),
                size: Pixels(size),
                line_height: adv_text::LineHeight::Absolute(Pixels(line)),
                font: ewe::font::SANS,
                align_x: adv_text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                shaping: adv_text::Shaping::Basic,
                wrapping: adv_text::Wrapping::None,
            },
            Point::new(r.center_x(), r.center_y()),
            color(tk.color.text_primary),
            *viewport,
        );
    });
}

impl<'a, M: Clone + 'a> From<Track<'a, M>> for Element<'a, M, Theme, ewe::iced::Renderer> {
    fn from(t: Track<'a, M>) -> Self {
        Element::new(t)
    }
}
