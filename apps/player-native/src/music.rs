//! The music view (`MusicView.tsx`): phase 2's music slice — the library (Albums,
//! Artists, Songs, Playlists, Queue), an album's page, Now playing, the bar with
//! shuffle / repeat, gapless playback through GStreamer, the narrow tiers. Here: the
//! seams the app already calls (a request to play songs, Rescan, the scan's
//! subscription) and a page that says what is queued.

use ewe::Element;
use ewe::iced::widget::{column, container, text};
use ewe::iced::{Length, Subscription, Task};
use ewe::widget::empty_state;
use ewe_player_core::media::{MediaItem, item_title};

use crate::app::{Message, Player};
use crate::style;

#[derive(Debug, Default)]
pub struct Music {
    /// songs asked for (argv, Open files…, a second launch): played by phase 2
    pub queue: Vec<MediaItem>,
}

impl Music {
    pub fn request(&mut self, items: Vec<MediaItem>, append: bool) {
        if !append {
            self.queue.clear();
        }
        self.queue.extend(items);
    }

    pub fn rescan(&mut self) -> Task<Message> {
        Task::none()
    }

    pub fn scanning(&self) -> bool {
        false
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::none()
    }
}

pub fn view(p: &Player) -> Element<'_, Message> {
    let s = &ewe::theme::tokens().size;
    let mut page = column![
        empty_state("music", "Music")
            .description("The music library comes in phase 2 of the port.")
    ]
    .spacing(s.space_md)
    .padding(s.space_lg);
    for it in &p.music.queue {
        page = page.push(text(item_title(it)).size(s.font_md));
    }
    container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(style::fill(|c| c.surface_base))
        .into()
}
