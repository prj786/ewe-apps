//! Playlists: the page (Open playlist…, Save queue as playlist…, the `.m3u` files
//! found under the music folder) and saving the queue (App.tsx's `savePlaylist`: the
//! portal's save dialog in `<music>/Playlists`, `Playlist.m3u` offered, `.m3u` added
//! when the name has none; "Artist - Title" and the length per song; written on a
//! worker; the library rescanned so the new list shows). Opening one goes through
//! the app's `open_targets` like any `.m3u`.

use ewe::Element;
use ewe::iced::Task;
use ewe_player_core::media::{base_name, stem_of};
use ewe_player_core::playlist::PlaylistEntry;

use super::Msg;
use super::art::{self, Look};
use super::library::tilde;
use super::views::{
    actions_row, content_width, empty_line, grid_columns, person_row, scroller, small,
};
use crate::app::{Message, Player};

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

pub fn playlists_page(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let music = &p.music;
    let lib = &music.lib;
    let actions = actions_row(vec![
        small(
            "folder-open",
            "Open playlist…",
            ewe::theme::Button::Secondary,
            Some(m(Msg::OpenPlaylist(None))),
            false,
        ),
        small(
            "save",
            "Save queue as playlist…",
            ewe::theme::Button::Ghost,
            (!music.queue.is_empty()).then(|| m(Msg::SaveQueue)),
            false,
        ),
    ]);
    if lib.playlists.is_empty() {
        let root = lib.root_label();
        let words = format!(
            "No .m3u playlists in {} yet.",
            if root.is_empty() {
                "your Music folder"
            } else {
                &root
            }
        );
        return scroller(
            p,
            ewe::iced::widget::column![actions, empty_line(p, words)]
                .width(ewe::iced::Length::Fill),
        );
    }
    let gap = s.space_xs;
    let (cols, w) = grid_columns(content_width(p), s.panel_sm * 0.66, gap);
    let h = s.control_2xl + 2.0 * s.space_s;
    let mut grid = ewe::iced::widget::column![].spacing(gap);
    for chunk in lib.playlists.chunks(cols) {
        let mut line = ewe::iced::widget::row![].spacing(gap);
        for path in chunk {
            let name = stem_of(base_name(path)).to_string();
            let cell = person_row(
                p,
                art::cover(
                    &p.music.covers,
                    None,
                    path,
                    Look {
                        side: s.control_2xl,
                        radius: s.control_2xl / 2.0,
                        shadow: None,
                    },
                    "list-music",
                ),
                name,
                tilde(path),
                m(Msg::OpenPlaylist(Some(path.clone()))),
            );
            line = line.push(
                ewe::iced::widget::container(ewe::widget::tooltip(cell, path.clone()))
                    .width(w)
                    .height(h),
            );
        }
        grid = grid.push(line);
    }
    scroller(
        p,
        ewe::iced::widget::column![actions, grid].width(ewe::iced::Length::Fill),
    )
}

impl Player {
    /// "Save queue as playlist…": the save dialog in `<music>/Playlists`.
    pub fn save_queue_dialog(&mut self) -> Task<Message> {
        if self.music.queue.is_empty() {
            return Task::none();
        }
        let req = ewe::dialog::SaveRequest::new("Save playlist")
            .folder(self.places.playlists.clone())
            .name("Playlist.m3u")
            .filter(ewe::dialog::FileFilter::new("Playlist").glob("*.m3u"));
        ewe::dialog::save_file(req).map(|p| m(Msg::SavePicked(p)))
    }

    /// The queue written to `path` (`.m3u` added when the name has no list ending).
    pub fn save_queue_to(&mut self, path: Option<std::path::PathBuf>) -> Task<Message> {
        let Some(path) = path else {
            return Task::none();
        };
        let entries = entries_of(&self.music.queue);
        ewe::desktop::blocking(move || save(path, &entries)).map(|r| m(Msg::Saved(r)))
    }
}

/// The queue as playlist entries ("Artist - Title", the length).
pub fn entries_of(queue: &[ewe_player_core::library::Track]) -> Vec<PlaylistEntry> {
    queue
        .iter()
        .map(|t| PlaylistEntry {
            path: t.path.clone(),
            title: Some(if t.artist.is_empty() {
                t.title.clone()
            } else {
                format!("{} - {}", t.artist, t.title)
            }),
            duration: t.duration,
        })
        .collect()
}

/// Write the list (a worker); the file's name, or why not.
pub fn save(path: std::path::PathBuf, entries: &[PlaylistEntry]) -> Result<String, String> {
    let lower = path.to_string_lossy().to_lowercase();
    let path = if lower.ends_with(".m3u") || lower.ends_with(".m3u8") {
        path
    } else {
        let mut s = path.into_os_string();
        s.push(".m3u");
        s.into()
    };
    ewe_player_core::playlist::save(&path, entries).map_err(|e| e.to_string())?;
    Ok(path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default())
}
