//! The queue: its page (Save as playlist…, Shuffle / Unshuffle over the songs, each
//! with its ✕) and the head's ⋯ menu ("Queue and playlists": Save queue as playlist…,
//! Open playlist…, Add files…, Send to phone, Clear queue — and, with no nav column,
//! Rescan).

use ewe::Element;
use ewe::widget::{Menu, menu, menu_item};

use super::rows::Shape;
use super::views::{actions_height, actions_row, empty_line, scroller, small, song_list};
use super::{List, Msg, Nav};
use crate::app::{Message, Player};

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

pub fn queue_page(p: &Player) -> Element<'_, Message> {
    let music = &p.music;
    if music.queue.is_empty() {
        return scroller(
            p,
            empty_line(p, "The queue is empty. Play an album or add files.".into()),
        );
    }
    let shuffle = p.state.music.shuffle;
    let actions = actions_row(vec![
        small(
            "save",
            "Save as playlist…",
            ewe::theme::Button::Secondary,
            Some(m(Msg::SaveQueue)),
            false,
        ),
        small(
            "shuffle",
            if shuffle { "Unshuffle" } else { "Shuffle" },
            ewe::theme::Button::Ghost,
            Some(m(Msg::Shuffle(!shuffle))),
            false,
        ),
    ]);
    let shape = Shape {
        album: true,
        numbers: false,
        removable: true,
        tiny: p.root_size().width < super::TINY_BELOW,
    };
    let songs = music.queue.iter().collect();
    let list = song_list(p, List::Queue, songs, shape, actions_height());
    scroller(
        p,
        ewe::iced::widget::column![actions, list].width(ewe::iced::Length::Fill),
    )
}

/// The ⋯ menu (`queueMenu`).
pub fn queue_menu(p: &Player, nav: Nav) -> Menu<'_, Message> {
    let music = &p.music;
    let empty = music.queue.is_empty();
    let mut card = menu()
        .item(
            menu_item("Save queue as playlist…")
                .icon("save")
                .disabled(empty)
                .on_press(m(Msg::SaveQueue)),
        )
        .item(
            menu_item("Open playlist…")
                .icon("folder-open")
                .on_press(m(Msg::OpenPlaylist(None))),
        )
        .item(
            menu_item("Add files…")
                .icon("plus")
                .on_press(m(Msg::AddFiles)),
        );
    // "Send to <phone>" for the song playing (feat/send-to-phone)
    if music.current().is_some() && !p.phones.is_empty() {
        if let [only] = p.phones.as_slice() {
            card = card.item(
                menu_item(format!("Send to {}", only.name))
                    .icon("smartphone")
                    .on_press(m(Msg::SendTo(only.clone()))),
            );
        } else {
            card = card.item(
                menu_item("Send to phone")
                    .icon("smartphone")
                    .submenu(menu().items(p.phones.iter().map(|ph| {
                        menu_item(ph.name.clone())
                            .icon("smartphone")
                            .on_press(m(Msg::SendTo(ph.clone())))
                    }))),
            );
        }
    }
    card = card.divider().item(
        menu_item("Clear queue")
            .icon("trash-2")
            .danger()
            .disabled(empty)
            .on_press(m(Msg::ClearQueue)),
    );
    // no nav column in a narrow window: its Rescan button lives here
    if nav == Nav::Top {
        let scanning = music.scanning();
        card = card.divider().item(
            menu_item(if scanning {
                "Scanning…"
            } else {
                "Rescan the music folder"
            })
            .icon("rotate-cw")
            .disabled(scanning)
            .on_press(m(Msg::Rescan)),
        );
    }
    card
}
