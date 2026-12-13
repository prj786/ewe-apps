//! An album's page (`AlbumHeader` + its songs) and Now playing (`NowPlaying`: the
//! song's cover, title, artist · album and path over the queue). The hero
//! (`.mu-hero`): the cover (`control-2xl × 4`, Now playing `× 5`, `rounded`,
//! `shadow-float`) beside its words; under a segmented nav the cover stands over them.

use ewe::Element;
use ewe::iced::widget::{Space, column, container, row};
use ewe::iced::{Alignment, Length, Padding};
use ewe::widget::{button as kit_button, ellipsis};

use super::art::{self, Look};
use super::library::{format_duration, join_parts, plural};
use super::rows::Shape;
use super::views::{content_width, empty_line, lh, scroller, semibold, song_list};
use super::{List, Msg, Nav};
use crate::app::{Message, Player};
use crate::style::ink;

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

/// The words beside a hero's cover and how tall they are (for where the songs start).
struct Words<'a> {
    overline: &'a str,
    title: String,
    lines: Vec<String>,
    actions: Option<Element<'a, Message>>,
}

/// `.mu-hero`: `space-md` above, `space-lg` under, `space-s` at the sides; returns
/// the element and its height.
fn hero<'a>(
    p: &'a Player,
    cover: impl Fn(f32) -> Element<'a, Message>,
    side: f32,
    words: Words<'a>,
    centre: bool,
) -> (Element<'a, Message>, f32) {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let top = super::nav_for(p.root_size().width) == Nav::Top;
    let side = if top {
        side.min(content_width(p) - 2.0 * s.space_s)
    } else {
        side
    };
    let mut text = column![
        ellipsis(words.overline)
            .size(s.font_xs)
            .line_height(lh())
            .font(semibold())
            .class(ink(tk.color.text_muted)),
        ellipsis(words.title)
            .size(s.font_3xl)
            .line_height(crate::video::view::px(s.line_3xl))
            .font(semibold())
            .width(Length::Fill)
            .class(ink(tk.color.text_primary)),
    ]
    .spacing(s.space_s)
    .width(Length::Fill);
    let mut text_h = s.line_md + s.space_s + s.line_3xl;
    for l in words.lines {
        text = text.push(
            ellipsis(l)
                .size(s.font_s)
                .line_height(lh())
                .width(Length::Fill)
                .class(ink(tk.color.text_muted)),
        );
        text_h += s.space_s + s.line_md;
    }
    if let Some(a) = words.actions {
        text = text.push(container(a).padding(Padding {
            top: s.space_xs,
            ..Default::default()
        }));
        text_h += s.space_s + s.space_xs + s.control_md;
    }
    let pad = Padding {
        top: s.space_md,
        right: s.space_s,
        bottom: s.space_lg,
        left: s.space_s,
    };
    if top {
        let h = s.space_md + side + s.space_md + text_h + s.space_lg;
        let el = column![cover(side), text]
            .spacing(s.space_md)
            .align_x(Alignment::Start)
            .padding(pad)
            .width(Length::Fill)
            .into();
        (el, h)
    } else {
        let h = s.space_md + side.max(text_h) + s.space_lg;
        let el = row![cover(side), text]
            .spacing(s.space_lg)
            .align_y(if centre {
                Alignment::Center
            } else {
                Alignment::End
            })
            .padding(pad)
            .width(Length::Fill)
            .into();
        (el, h)
    }
}

/// An album's page: its header, then its songs with their own numbers.
pub fn album_page(p: &Player, a: usize) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let lib = &p.music.lib;
    let album = &lib.albums[a];
    let cover_path = album.cover.map(|k| lib.tracks[k].path.as_str());
    let label = if album.title.is_empty() {
        album.artist.as_str()
    } else {
        album.title.as_str()
    };
    let year = album.year.map(|y| y.to_string()).unwrap_or_default();
    let sub = join_parts(&[
        if album.artist.is_empty() {
            "Unknown artist"
        } else {
            &album.artist
        },
        &year,
        &plural(album.tracks.len(), "song"),
        &format_duration(Some(album.total)),
    ]);
    let actions = row![
        kit_button("Play")
            .primary()
            .icon("play")
            .on_press(m(Msg::PlayAlbum(a, false))),
        kit_button("Shuffle")
            .icon("shuffle")
            .on_press(m(Msg::PlayAlbum(a, true))),
        kit_button("Add to queue")
            .ghost()
            .icon("list-plus")
            .on_press(m(Msg::AddAlbum(a))),
    ]
    .spacing(s.space_s);
    let (head, h) = hero(
        p,
        |side| {
            art::cover(
                &p.music.covers,
                cover_path,
                label,
                Look {
                    side,
                    radius: tk.shape.rounded,
                    shadow: Some(true),
                },
                "music",
            )
        },
        s.control_2xl * 4.0,
        Words {
            overline: "Album",
            title: if album.title.is_empty() {
                "Unknown album".into()
            } else {
                album.title.clone()
            },
            lines: vec![sub],
            actions: Some(actions.into()),
        },
        false,
    );
    let songs = album.tracks.iter().map(|&i| &lib.tracks[i]).collect();
    let shape = Shape {
        album: false,
        numbers: true,
        removable: false,
        tiny: p.root_size().width < super::TINY_BELOW,
    };
    let list = song_list(p, List::Album(a), songs, shape, h);
    scroller(p, column![head, list].width(Length::Fill))
}

/// Now playing: the song over the queue; "Nothing is playing." without one.
pub fn now_page(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let music = &p.music;
    let Some(track) = music.current() else {
        return scroller(p, empty_line(p, "Nothing is playing.".into()));
    };
    let label = if track.album.is_empty() {
        track.title.as_str()
    } else {
        track.album.as_str()
    };
    let (head, h) = hero(
        p,
        |side| {
            art::cover(
                &music.covers,
                track.cover.then_some(track.path.as_str()),
                label,
                Look {
                    side,
                    radius: tk.shape.rounded,
                    shadow: Some(true),
                },
                "music",
            )
        },
        s.control_2xl * 5.0,
        Words {
            overline: "Now playing",
            title: track.title.clone(),
            lines: vec![
                join_parts(&[
                    if track.artist.is_empty() {
                        "Unknown artist"
                    } else {
                        &track.artist
                    },
                    &track.album,
                ]),
                track.path.clone(),
            ],
            actions: None,
        },
        true,
    );
    let songs = music.queue.iter().collect();
    let shape = Shape {
        album: true,
        numbers: false,
        removable: true,
        tiny: p.root_size().width < super::TINY_BELOW,
    };
    let list = song_list(p, List::Queue, songs, shape, h);
    scroller(p, column![head, list, Space::new()].width(Length::Fill))
}
