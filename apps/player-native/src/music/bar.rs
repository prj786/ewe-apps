//! The bar at the bottom (`.mu-bar`): the song (cover, title, "artist — album"), the
//! transport (shuffle, previous, play, next, repeat over the seek line and its times)
//! and the volume, on `surface-raised` under a `border-subtle` line, `control-2xl +
//! space-lg` tall, the columns `1fr 1.6fr 1fr`. Nothing queued: the transport at 60 %
//! (`.mu-bar.idle`). Under a segmented nav the volume is its button only; below 420
//! the transport is the bar.

use ewe::Element;
use ewe::focus::focusable;
use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer::{self, Quad};
use ewe::iced::advanced::widget::{self, Tree, Widget};
use ewe::iced::advanced::{Clipboard, Renderer as _, Shell};
use ewe::iced::widget::{Space, button, column, container, row};
use ewe::iced::{
    Alignment, Background, Border, Event, Length, Rectangle, Shadow, Size, border, mouse,
};
use ewe::icon::icon;
use ewe::theme::{Theme, color, rounded};
use ewe::widget::{ellipsis, tooltip, typeset};
use ewe_player_core::media::{RepeatMode, format_clock};

use super::art::{self, Look};
use super::views::lh;
use super::{Msg, Nav};
use crate::app::{Message, Player};
use crate::style::{fade, ink};
use crate::widget::glyph::{Shape, glyph};

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

/// The bar's height (`--player-bar-height`).
pub fn height() -> f32 {
    let s = &ewe::theme::tokens().size;
    s.control_2xl + s.space_lg
}

/// `.iconbtn` (ghost; `active`: `accent-subtle` / `accent-text`) with everything at
/// `dim` opacity (the idle bar).
fn tool<'a>(
    glyph_name: &'a str,
    label: impl Into<String>,
    msg: Message,
    active: bool,
    dim: f32,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let b = button(container(icon(glyph_name).px(s.icon_md).into_text()).center(Length::Fill))
        .padding(0)
        .width(s.control_md)
        .height(s.control_md)
        .on_press(msg.clone())
        .class(ewe::theme::Button::custom(move |t: &Theme, status| {
            let tk = t.tokens();
            let c = &tk.color;
            let (bg, fg) = if active {
                (Some(c.accent_subtle), c.accent_text)
            } else {
                match status {
                    button::Status::Hovered => (Some(c.surface_hover), c.text_primary),
                    button::Status::Pressed => (Some(c.surface_pressed), c.text_primary),
                    _ => (None, c.text_secondary),
                }
            };
            button::Style {
                background: bg.map(|b| Background::Color(color(fade(b, dim)))),
                text_color: color(fade(fg, dim)),
                border: rounded(tk.shape.primary),
                shadow: Shadow::default(),
                snap: true,
            }
        }));
    tooltip(
        focusable(b).on_activate(msg).radius(tk.shape.primary),
        label.into(),
    )
    .into()
}

/// `.mu-play`: `control-xl`, round, `accent` (`accent-hover` under the pointer), the
/// glyph filled in `on-accent`.
fn play_button<'a>(playing: bool, dim: f32) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let c = &tk.color;
    let shape = if playing { Shape::Pause } else { Shape::Play };
    let b = button(
        container(glyph(shape, s.icon_md, color(fade(c.on_accent, dim)))).center(Length::Fill),
    )
    .padding(0)
    .width(s.control_xl)
    .height(s.control_xl)
    .on_press(m(Msg::Toggle))
    .class(ewe::theme::Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            button::Status::Hovered | button::Status::Pressed => c.accent_hover,
            _ => c.accent,
        };
        button::Style {
            background: Some(Background::Color(color(fade(fill, dim)))),
            text_color: color(c.on_accent),
            border: rounded(tk.shape.full),
            shadow: Shadow::default(),
            snap: true,
        }
    }));
    tooltip(
        focusable(b)
            .on_activate(m(Msg::Toggle))
            .radius(tk.shape.full),
        if playing { "Pause" } else { "Play" },
    )
    .into()
}

pub fn bar(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let music = &p.music;
    let prefs = &p.state.music;
    let width = p.root_size().width;
    let nav = super::nav_for(width);
    let tiny = width < super::TINY_BELOW;
    let current = music.current();
    let dim = if current.is_none() { 0.6 } else { 1.0 };

    // the song
    let now: Element<'_, Message> = match current {
        Some(t) if !tiny => {
            let label = if t.album.is_empty() {
                &t.title
            } else {
                &t.album
            };
            let side = s.control_2xl + s.space_xs;
            let cover = button(art::cover(
                &music.covers,
                t.cover.then_some(t.path.as_str()),
                label,
                Look {
                    side,
                    radius: tk.shape.primary,
                    shadow: Some(false),
                },
                "music",
            ))
            .padding(0)
            .on_press(m(Msg::ShowNow))
            .class(ewe::theme::Button::custom(|_: &Theme, _| button::Style {
                background: None,
                ..Default::default()
            }));
            let sub: Vec<&str> = [t.artist.as_str(), t.album.as_str()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect();
            let words = column![
                ellipsis(t.title.clone())
                    .size(s.font_md)
                    .line_height(lh())
                    .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
                    .width(Length::Fill)
                    .class(ink(tk.color.text_primary)),
                ellipsis(sub.join(" — "))
                    .size(s.font_s)
                    .line_height(lh())
                    .width(Length::Fill)
                    .class(ink(tk.color.text_muted)),
            ]
            .width(Length::Fill);
            row![tooltip(cover, "Now playing"), words]
                .spacing(s.space_s + s.space_xs)
                .align_y(Alignment::Center)
                .into()
        }
        _ => Space::new().into(),
    };

    // the transport
    let repeat = prefs.repeat;
    let buttons = row![
        tool(
            "shuffle",
            "Shuffle",
            m(Msg::Shuffle(!prefs.shuffle)),
            prefs.shuffle,
            dim
        ),
        tool("skip-back", "Previous", m(Msg::Previous), false, dim),
        play_button(music.playing, dim),
        tool("skip-forward", "Next", m(Msg::Next), false, dim),
        tool(
            if repeat == RepeatMode::One {
                "repeat-1"
            } else {
                "repeat"
            },
            format!(
                "Repeat {}",
                match repeat {
                    RepeatMode::Off => "off",
                    RepeatMode::All => "all",
                    RepeatMode::One => "one",
                }
            ),
            m(Msg::CycleRepeat),
            repeat != RepeatMode::Off,
            dim
        ),
    ]
    .spacing(if tiny { s.space_xs } else { s.space_s })
    .align_y(Alignment::Center);
    let clock = |secs: f64, right: bool| {
        let t = container(
            typeset(clock_words(secs))
                .size(s.font_s)
                .line_height(s.line_md)
                .tabular()
                .class(ink(fade(tk.color.text_muted, dim))),
        )
        .width(s.control_xl);
        if right {
            t.align_right(s.control_xl)
        } else {
            t
        }
    };
    let seek = row![
        clock(music.time, true),
        range(
            music.time,
            music.duration.max(1.0),
            |v| m(Msg::SeekTo(v)),
            dim
        ),
        clock(music.duration, false),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    let mut transport = column![buttons, seek]
        .spacing(s.space_xs)
        .align_x(Alignment::Center);
    if let Some(e) = &music.error {
        transport = transport.push(
            ellipsis(e.clone())
                .size(s.font_xs)
                .line_height(lh())
                .class(ink(tk.color.danger)),
        );
    }

    // the volume
    let v = prefs.volume;
    let mute = tool(
        if v == 0.0 { "volume-x" } else { "volume-2" },
        if v == 0.0 { "Unmute" } else { "Mute" },
        m(Msg::ToggleMute),
        false,
        1.0,
    );
    let volume: Element<'_, Message> = if nav == Nav::Top {
        mute
    } else {
        row![
            mute,
            container(range(v, 1.0, |x| m(Msg::Volume(x)), 1.0)).width(range_width())
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .into()
    };
    let volume = container(volume).align_right(Length::Fill);

    let gap = if tiny { s.space_s } else { s.space_md };
    let line = match (nav, tiny) {
        (Nav::Top, true) => row![
            container(transport).width(Length::Fill),
            container(volume).width(Length::Shrink)
        ],
        (Nav::Top, false) => {
            // the transport keeps its own size (`auto`): the two times and WebKit's
            // range at its natural width, the buttons centred over them
            let w = 2.0 * s.control_xl + 2.0 * s.space_s + range_width();
            row![
                container(now).width(Length::Fill),
                container(transport).width(w),
                container(volume).width(Length::Shrink)
            ]
        }
        _ => row![
            container(now).width(Length::FillPortion(10)),
            container(transport).width(Length::FillPortion(16)),
            container(volume).width(Length::FillPortion(10))
        ],
    }
    .spacing(gap)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    let body = container(line)
        .height(height() - tk.shape.border_1)
        .padding([0.0, if tiny { s.space_s } else { s.space_md }])
        .width(Length::Fill)
        .class(crate::style::fill(|c| c.surface_raised));
    column![
        container(Space::new())
            .width(Length::Fill)
            .height(tk.shape.border_1)
            .class(crate::style::rule()),
        body
    ]
    .into()
}

/// A range as wide as WebKit drew 0.8.1's (its natural 129px, measured; the volume's
/// `flex: 0 0 calc(control-2xl × 2.5)` did not take): `control-2xl × 2.5 + space-s`.
fn range_width() -> f32 {
    let s = &ewe::theme::tokens().size;
    s.control_2xl * 2.5 + s.space_s
}

/// `formatDuration` as the bar shows it: `0:00` for nothing yet.
fn clock_words(secs: f64) -> String {
    let words = super::library::format_duration(Some(secs.max(0.0)));
    if words.is_empty() {
        format_clock(0.0, false)
    } else {
        words
    }
}

// ---------------------------------------------------------------------------
// The range (`.mu input[type='range']`)
// ---------------------------------------------------------------------------

/// A `space-xs` track, fully rounded: `accent` up to the value, `surface-sunken`
/// after; a `space-s` thumb in `text-primary` that shows under the pointer. Pressing
/// jumps there, dragging follows.
pub struct Range<'a> {
    value: f64,
    max: f64,
    on_change: Box<dyn Fn(f64) -> Message + 'a>,
    dim: f32,
}

pub fn range<'a>(
    value: f64,
    max: f64,
    on_change: impl Fn(f64) -> Message + 'a,
    dim: f32,
) -> Element<'a, Message> {
    Element::new(Range {
        value,
        max,
        on_change: Box::new(on_change),
        dim,
    })
}

#[derive(Default)]
struct RangeState {
    dragging: bool,
    over: bool,
}

fn ratio_at(b: Rectangle, x: f32) -> f64 {
    if b.width <= 0.0 {
        0.0
    } else {
        ((x - b.x) / b.width).clamp(0.0, 1.0) as f64
    }
}

impl<'a> Widget<Message, Theme, ewe::iced::Renderer> for Range<'a> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<RangeState>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(RangeState::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn layout(
        &mut self,
        _: &mut Tree,
        _: &ewe::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // as tall as the times beside it: the transport keeps 0.8.1's height
        let h = ewe::theme::tokens().size.line_md;
        layout::atomic(limits, Length::Fill, Length::Fixed(h))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &ewe::iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<RangeState>();
        let b = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(at) = cursor.position_over(b) {
                    st.dragging = true;
                    shell.publish((self.on_change)(ratio_at(b, at.x) * self.max));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let over = cursor.is_over(b);
                if over != st.over {
                    st.over = over;
                    shell.request_redraw();
                }
                if st.dragging {
                    shell.publish((self.on_change)(ratio_at(b, position.x) * self.max));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if st.over {
                    st.over = false;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if st.dragging => {
                st.dragging = false;
                shell.capture_event();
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
        let st = tree.state.downcast_ref::<RangeState>();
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
        _: &Rectangle,
    ) {
        let st = tree.state.downcast_ref::<RangeState>();
        let tk = theme.tokens();
        let c = &tk.color;
        let s = &tk.size;
        let b = layout.bounds();
        let ratio = if self.max > 0.0 {
            (self.value / self.max).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let track = Rectangle {
            x: b.x,
            y: b.center_y() - s.space_xs / 2.0,
            width: b.width,
            height: s.space_xs,
        };
        let quad = |bounds: Rectangle| Quad {
            bounds,
            border: Border {
                radius: border::radius(tk.shape.full),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: false,
        };
        let paint = |c: ewe::tokens::Rgba| Background::Color(color(fade(c, self.dim)));
        renderer.fill_quad(quad(track), paint(c.surface_sunken));
        if ratio > 0.0 {
            renderer.fill_quad(
                quad(Rectangle {
                    width: track.width * ratio,
                    ..track
                }),
                paint(c.accent),
            );
        }
        if st.over || st.dragging {
            let d = s.space_s;
            let x = (track.x + track.width * ratio - d / 2.0).clamp(b.x, b.x + b.width - d);
            renderer.fill_quad(
                quad(Rectangle {
                    x,
                    y: b.center_y() - d / 2.0,
                    width: d,
                    height: d,
                }),
                Background::Color(color(c.text_primary)),
            );
        }
    }
}
