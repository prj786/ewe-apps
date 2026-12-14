//! Song rows (`TrackRows`): number · cover, title and artist · album · length · ✕,
//! as `.mu-track` lays them out (`36px 2fr 1.2fr 56px auto`, `control-xl + space-xs`
//! tall). Under the pointer a row is `glass-hover`, its number becomes a play button
//! and the queue's ✕ shows; a double click plays the list from it. Only the rows in
//! view are built ([`window`]): a library of 50 000 songs costs what a screen of them
//! costs.

use ewe::Element;
use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::mouse::{Click, click};
use ewe::iced::advanced::renderer::{self, Quad};
use ewe::iced::advanced::widget::{self, Operation, Tree, Widget};
use ewe::iced::advanced::{Clipboard, Renderer as _, Shell};
use ewe::iced::widget::{Space, button, column, container, row};
use ewe::iced::{
    Alignment, Background, Border, Event, Length, Rectangle, Shadow, Size, border, mouse,
};
use ewe::icon::icon;
use ewe::theme::{Theme, color};
use ewe::widget::{ellipsis, icon_button, typeset};
use ewe_player_core::library::Track;

use super::art::{self, Look};
use super::library::format_duration;
use super::views::lh;
use super::{List, Msg};
use crate::app::{Message, Player};
use crate::style::ink;

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

/// One row's height (`calc(var(--control-xl) + var(--space-xs))`).
pub fn row_height() -> f32 {
    let s = &ewe::theme::tokens().size;
    s.control_xl + s.space_xs
}

/// What kind of list the rows are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// the cover and the album column (`showAlbum`, all but an album's page)
    pub album: bool,
    /// the song's own number (an album's page), else its place
    pub numbers: bool,
    /// the ✕ (the queue)
    pub removable: bool,
    /// no album column below 420 (`@container app (width < 420px)`)
    pub tiny: bool,
}

/// Which rows of `n` are in view: `top` is where the first row starts in the
/// scrolled content, `scroll` the content's offset and the viewport's height. A few
/// rows more on each side, so a header whose height is a guess shows no hole.
pub fn window(n: usize, top: f32, scroll: (f32, f32), fallback: f32) -> (usize, usize) {
    let h = row_height();
    // the window may have grown since the last scroll said its height
    let viewport = scroll.1.max(fallback);
    let from = ((scroll.0 - top) / h).floor() as isize - 4;
    let to = ((scroll.0 + viewport - top) / h).ceil() as isize + 4;
    let first = from.clamp(0, n as isize) as usize;
    let last = to.clamp(first as isize, n as isize) as usize;
    (first, last)
}

/// Rows `first..last` of `songs` between spacers as tall as the rows left out.
pub fn rows<'a>(
    p: &'a Player,
    list: List,
    songs: &[&'a Track],
    shape: Shape,
    (first, last): (usize, usize),
) -> Element<'a, Message> {
    let h = row_height();
    let mut col = column![Space::new().height(first as f32 * h)];
    for (k, track) in songs.iter().enumerate().take(last).skip(first) {
        col = col.push(track_row(p, list, k, track, shape));
    }
    col.push(Space::new().height((songs.len() - last) as f32 * h))
        .width(Length::Fill)
        .into()
}

/// One song: `i` is its place in `list`.
pub fn track_row<'a>(
    p: &'a Player,
    list: List,
    i: usize,
    track: &'a Track,
    shape: Shape,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let music = &p.music;
    let current = music.current().is_some_and(|c| c.path == track.path)
        && (!shape.removable || music.index == i);
    let eq = current && music.playing;
    let number = if shape.numbers {
        track.track.map(|n| n as usize).unwrap_or(i + 1)
    } else {
        i + 1
    };
    let build = |hovered: bool| -> Element<'a, Message> {
        let num: Element<'a, Message> = if eq {
            icon("audio-lines")
                .px(s.icon_md)
                .into_text()
                .class(ink(tk.color.accent_text))
                .into()
        } else if hovered {
            button(
                icon("play")
                    .px(s.icon_md)
                    .into_text()
                    .class(ink(tk.color.text_primary)),
            )
            .padding(0)
            .class(ewe::theme::Button::custom(|_: &Theme, _| button::Style {
                background: None,
                ..Default::default()
            }))
            .on_press(m(Msg::PlayFrom(list, i)))
            .into()
        } else {
            typeset(number.to_string())
                .size(s.font_s)
                .line_height(s.line_md)
                .tabular()
                .class(ink(tk.color.text_muted))
                .into()
        };
        let num = container(num).center_x(s.control_xl - s.space_xs);
        let title = ellipsis(track.title.clone())
            .size(s.font_md)
            .line_height(lh())
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .width(Length::Fill)
            .class(ink(if current {
                tk.color.accent_text
            } else {
                tk.color.text_primary
            }));
        let artist = if track.artist.is_empty() {
            "Unknown artist".to_string()
        } else {
            track.artist.clone()
        };
        let sub = ellipsis(artist)
            .size(s.font_s)
            .line_height(lh())
            .width(Length::Fill)
            .class(ink(tk.color.text_muted));
        let words = column![title, sub].width(Length::Fill);
        let mut cell = row![]
            .spacing(s.space_s + s.space_xs)
            .align_y(Alignment::Center);
        if shape.album {
            let label = if track.album.is_empty() {
                &track.title
            } else {
                &track.album
            };
            cell = cell.push(art::cover(
                &music.covers,
                track.cover.then_some(track.path.as_str()),
                label,
                Look {
                    side: s.control_lg,
                    radius: tk.shape.slight,
                    shadow: None,
                },
                "music",
            ));
        }
        cell = cell.push(words);
        let time = container(
            typeset(format_duration(track.duration))
                .size(s.font_s)
                .line_height(s.line_md)
                .tabular()
                .class(ink(tk.color.text_muted)),
        )
        .align_right(Length::Fill);
        let mut line = row![num, container(cell).width(Length::FillPortion(20))]
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .height(row_height())
            .padding([0.0, s.space_s]);
        if shape.album && !shape.tiny {
            line = line.push(
                container(
                    ellipsis(track.album.clone())
                        .size(s.font_s)
                        .line_height(lh())
                        .width(Length::Fill)
                        .class(ink(tk.color.text_muted)),
                )
                .width(Length::FillPortion(12)),
            );
            line = line.push(container(time).width(s.control_2xl + s.space_s));
        } else if shape.album {
            line = line.push(container(time).width(s.control_2xl + s.space_s));
        } else {
            // an album's page has no album column: the length takes its place (the
            // grid's auto-placement in 0.8.1) and the last two stay empty
            line = line.push(container(time).width(Length::FillPortion(12)));
            line = line.push(Space::new().width(s.control_2xl + s.space_s));
        }
        if !shape.removable {
            // the empty `auto` column still has its gap before it
            line = line.push(Space::new().width(0.0));
        }
        if shape.removable {
            let x: Element<'a, Message> = if hovered {
                icon_button("x", "Remove from queue")
                    .size(ewe::widget::ControlSize::Sm)
                    .no_tooltip()
                    .on_press(m(Msg::Remove(i)))
                    .into()
            } else {
                Space::new().width(s.control_sm).height(s.control_sm).into()
            };
            line = line.push(x);
        }
        line.into()
    };
    Element::new(Swap {
        normal: build(false),
        hovered: build(true),
        on_double: Some(m(Msg::PlayFrom(list, i))),
    })
}

// ---------------------------------------------------------------------------
// The row widget
// ---------------------------------------------------------------------------

/// A row that shows `hovered` instead of `normal` while the pointer is over it, on
/// `glass-hover` with `secondary` corners, and sends `on_double` on a double click.
pub struct Swap<'a> {
    pub normal: Element<'a, Message>,
    pub hovered: Element<'a, Message>,
    pub on_double: Option<Message>,
}

#[derive(Default)]
struct State {
    over: bool,
    last: Option<Click>,
}

impl Swap<'_> {
    fn shown(&self, over: bool) -> usize {
        usize::from(over)
    }
}

impl<'a> Widget<Message, Theme, ewe::iced::Renderer> for Swap<'a> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.normal), Tree::new(&self.hovered)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.normal, &self.hovered]);
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &ewe::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let a = self
            .normal
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let b = self
            .hovered
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, limits);
        let size = Size::new(limits.max().width, a.size().height.max(b.size().height));
        layout::Node::with_children(size, vec![a, b])
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &ewe::iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds) && cursor.is_over(*viewport);
        {
            let st = tree.state.downcast_mut::<State>();
            if st.over != over {
                st.over = over;
                shell.request_redraw();
            }
        }
        let k = self.shown(over);
        let child = if k == 0 {
            &mut self.normal
        } else {
            &mut self.hovered
        };
        let child_layout = layout.children().nth(k).expect("a child");
        child.as_widget_mut().update(
            &mut tree.children[k],
            event,
            child_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(at) = cursor.position_over(bounds)
            && over
        {
            let st = tree.state.downcast_mut::<State>();
            let c = Click::new(at, mouse::Button::Left, st.last);
            st.last = Some(c);
            if c.kind() == click::Kind::Double
                && let Some(msg) = self.on_double.clone()
            {
                shell.publish(msg);
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &ewe::iced::Renderer,
    ) -> mouse::Interaction {
        let st = tree.state.downcast_ref::<State>();
        let k = self.shown(st.over);
        let child = if k == 0 { &self.normal } else { &self.hovered };
        child.as_widget().mouse_interaction(
            &tree.children[k],
            layout.children().nth(k).expect("a child"),
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &ewe::iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        // the words are the same in both: the resting row speaks for it
        self.normal.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().expect("a child"),
            renderer,
            operation,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut ewe::iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        if st.over {
            let tk = theme.tokens();
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: Border {
                        radius: border::radius(tk.shape.secondary),
                        ..Border::default()
                    },
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(color(tk.color.glass_hover)),
            );
        }
        let k = self.shown(st.over);
        let child = if k == 0 { &self.normal } else { &self.hovered };
        child.as_widget().draw(
            &tree.children[k],
            renderer,
            theme,
            style,
            layout.children().nth(k).expect("a child"),
            cursor,
            viewport,
        );
    }
}
