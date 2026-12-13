//! The start screen (`StartScreen.tsx` + `app.css` `.st-*`): the hero — "ewe Player",
//! "Open a video or a song, or drop one here." and Open files… / Open folder… / Open
//! URL… / Music — then "Recent videos" (tiles: the freedesktop thumbnail, a resume bar
//! and "Continue at 12:34" for a file left part-way, else when it was opened) and
//! "Recent songs" (the first eight), from our own entries in `recently-used.xbel`
//! (`ewe_player_core::recents`, the 40 newest that still exist).
//!
//! The recents are read on a worker each time the screen shows (0.8.1 read them when the
//! page mounted): a subscription that lives while the page is the start screen. The
//! thumbnails come from [`crate::pictures`] (made and decoded off the UI thread).

use ewe::Element;
use ewe::iced::font::Weight;
use ewe::iced::widget::{Space, button, column, container, image, row, scrollable, stack, text};
use ewe::iced::{Alignment, ContentFit, Length, Padding, Subscription, Task};
use ewe::icon::{IconSize, icon};
use ewe::theme::{Button, Container, Text, Theme, bg, color, rounded, shadow};
use ewe::widget::ellipsis::ellipsis;
use ewe::widget::{button as ewe_button, empty_state};
use ewe_player_core::media::{self, Kind, format_clock};
use ewe_player_core::recents::RecentItem;

use crate::app::{Message, Page, Player};
use crate::pictures::Want;
use crate::state::Mode;
use crate::style;
use crate::video::view::{px, weight};

/// "Recent songs" lists this many.
const SONGS: usize = 8;

/// The start screen's own state.
#[derive(Debug, Clone, Default)]
pub struct Start {
    /// our recent files, newest first (`None` until read)
    pub recents: Option<Vec<RecentItem>>,
}

impl Start {
    pub fn videos(&self) -> impl Iterator<Item = &RecentItem> {
        self.of(Kind::Video)
    }
    pub fn songs(&self) -> impl Iterator<Item = &RecentItem> {
        self.of(Kind::Audio)
    }
    fn of(&self, kind: Kind) -> impl Iterator<Item = &RecentItem> {
        self.recents
            .iter()
            .flatten()
            .filter(move |r| media::media_kind(&r.name) == Some(kind))
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// the recents, read
    Recents(Vec<RecentItem>),
    /// a tile or a song: open it (`openTargets([path], [], false)`)
    Open(String),
}

impl Player {
    pub fn update_start(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Recents(list) => {
                // the thumbnails are asked for by `pictures::subscription` (`tile_wants`)
                self.start.recents = Some(list);
                Task::none()
            }
            Msg::Open(path) => crate::app::open_targets(vec![path], Vec::new(), false),
        }
    }
}

/// The recents, read each time the start screen shows.
pub fn subscription(p: &Player) -> Subscription<Message> {
    if p.page() != Page::Start {
        return Subscription::none();
    }
    Subscription::run(read_recents).map(|v| Message::Start(Msg::Recents(v)))
}

fn read_recents() -> impl ewe::iced::futures::Stream<Item = Vec<RecentItem>> {
    use ewe::iced::futures::SinkExt;
    ewe::iced::stream::channel(
        1,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Vec<RecentItem>>| {
            // the disk is read on a thread of our own, never on the UI thread
            let (tx, rx) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(ewe_player_core::recents::read("ewe Player"));
            });
            if let Ok(v) = rx.await {
                let _ = out.send(v).await;
            }
            std::future::pending::<()>().await;
        },
    )
}

/// `timeAgo` (`@ewe/shared` format.ts) in en-US words: "Just now", "5 min ago", "3 h ago"
/// (today), "Yesterday", the weekday within a week, else "Dec 3" (", 2025" another year).
pub fn time_ago(
    time: chrono::DateTime<chrono::Local>,
    now: chrono::DateTime<chrono::Local>,
) -> String {
    let seconds = (now - time).num_seconds().max(0);
    if seconds < 60 {
        return "Just now".into();
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes} min ago");
    }
    let hours = minutes / 60;
    let day = |t: chrono::DateTime<chrono::Local>| t.date_naive();
    if hours < 24 && day(time) == day(now) {
        return format!("{hours} h ago");
    }
    let days = (day(now) - day(time)).num_days();
    if days <= 1 {
        return "Yesterday".into();
    }
    if days < 7 {
        return time.format("%a").to_string();
    }
    use chrono::Datelike;
    if time.year() == now.year() {
        time.format("%b %-d").to_string()
    } else {
        time.format("%b %-d, %Y").to_string()
    }
}

/// What a tile says under its name.
fn subline(p: &Player, r: &RecentItem) -> String {
    if let Some(s) = p.state.positions.get(&r.path) {
        return format!("Continue at {}", format_clock(s.position, false));
    }
    let when = chrono::DateTime::parse_from_rfc3339(&r.modified)
        .map(|t| t.with_timezone(&chrono::Local))
        .unwrap_or_else(|_| chrono::Local::now());
    time_ago(when, chrono::Local::now())
}

pub fn view(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let actions = row![
        ewe_button("Open files…")
            .primary()
            .icon("folder-open")
            .on_press(Message::OpenFiles),
        ewe_button("Open folder…")
            .icon("folder")
            .on_press(Message::OpenFolder),
        ewe_button("Open URL…")
            .icon("link")
            .on_press(Message::UrlDialog(true)),
        ewe_button("Music")
            .ghost()
            .icon("music")
            .on_press(Message::Mode(Mode::Music)),
    ]
    .spacing(s.space_s);
    let hero = column![
        empty_state("play", "ewe Player")
            .description("Open a video or a song, or drop one here.")
            // `.st-hero .empty { padding: 0 }`
            .padding_y(0.0, 0.0),
        actions.wrap().align_x(Alignment::Center)
    ]
    .spacing(s.space_md)
    .align_x(Alignment::Center)
    .padding(Padding {
        top: s.space_lg,
        ..Padding::ZERO
    });
    let mut page = column![
        container(hero)
            .width(Length::Fill)
            .align_x(Alignment::Center)
    ]
    .spacing(s.space_lg);

    let inner = inner_width(p);
    let videos: Vec<&RecentItem> = p.start.videos().collect();
    if !videos.is_empty() {
        page = page.push(section("Recent videos", video_grid(p, &videos)));
    }
    let songs: Vec<&RecentItem> = p.start.songs().take(SONGS).collect();
    if !songs.is_empty() {
        page = page.push(section("Recent songs", song_grid(&songs, inner)));
    }

    let st = container(page).width(Length::Fill).padding(Padding {
        top: s.space_lg,
        right: s.space_lg,
        bottom: s.space_xl,
        left: s.space_lg,
    });
    container(scrollable(st).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .class(style::fill(|c| c.surface_raised))
        .into()
}

/// `.st-section`: an h2 (`font-size-lg`, semibold) `space-s` over its content.
fn section<'a>(title: &'a str, content: Element<'a, Message>) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    column![
        text(title)
            .size(s.font_lg)
            .line_height(px(s.line_lg))
            .font(weight(Weight::Semibold)),
        content
    ]
    .spacing(s.space_s)
    .into()
}

/// `grid-template-columns: repeat(auto-fill, minmax(min(<min>, 100%), 1fr))`: how many
/// columns `width` holds and how wide each is.
pub fn columns(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let min = min.min(width).max(1.0);
    let n = (((width + gap) / (min + gap)).floor() as usize).max(1);
    (n, ((width - gap * (n as f32 - 1.0)) / n as f32).max(0.0))
}

fn grid<'a>(cells: Vec<Element<'a, Message>>, n: usize, gap: f32) -> Element<'a, Message> {
    let mut rows = column![].spacing(gap);
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        let mut r = row![].spacing(gap);
        for c in cells.by_ref().take(n) {
            r = r.push(c);
        }
        rows = rows.push(r);
    }
    rows.into()
}

/// The page's content box: the root less `.st`'s padding (lg on both sides).
fn inner_width(p: &Player) -> f32 {
    let s = &ewe::theme::tokens().size;
    (p.root_size().width - 2.0 * s.space_lg).max(0.0)
}

/// The video grid: how many columns, each how wide (`--player-tile`: control-2xl × 3.5).
fn tile_columns(p: &Player) -> (usize, f32) {
    let s = &ewe::theme::tokens().size;
    columns(inner_width(p), s.control_2xl * 3.5, s.space_md) // ewe-lint: allow (the kit's calc)
}

/// The thumbnail's box in a tile `width` wide: the tile less its padding, 16:9, and
/// what its picture is asked for as.
fn thumb_box(path: &str, width: f32) -> (f32, f32, Want) {
    let tk = ewe::theme::tokens();
    let tw = (width - 2.0 * tk.size.space_s).max(0.0);
    let th = tw * 9.0 / 16.0; // ewe-lint: allow (16:9)
    (tw, th, Want::new(path, tw, th, tk.shape.primary))
}

/// The thumbnails the screen shows now (`pictures::subscription` asks for them).
pub fn tile_wants(p: &Player) -> Vec<Want> {
    let (_, w) = tile_columns(p);
    p.start.videos().map(|r| thumb_box(&r.path, w).2).collect()
}

fn video_grid<'a>(p: &'a Player, items: &[&'a RecentItem]) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let (n, w) = tile_columns(p);
    let cells = items.iter().map(|r| tile(p, r, w)).collect();
    grid(cells, n, s.space_md)
}

/// `.st-tile`: the thumbnail (16:9, `surface-sunken`, the film glyph under the picture,
/// the resume bar at its foot), the name, the line under it.
fn tile<'a>(p: &'a Player, r: &'a RecentItem, width: f32) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let (tw, th, want) = thumb_box(&r.path, width);
    let mut layers: Vec<Element<'_, Message>> = vec![
        container(
            icon("film")
                .size(IconSize::Xl)
                .into_text()
                .class(Text::Muted),
        )
        .center(Length::Fill)
        .into(),
    ];
    // cut to cover the box and rounded on the worker (tiny-skia rounds no image)
    if let Some(h) = p.picture(&want) {
        layers.push(
            image(h)
                .content_fit(ContentFit::Fill)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        );
    }
    if let Some(saved) = p.state.positions.get(&r.path) {
        let part = (saved.position / saved.duration.max(1.0)).clamp(0.0, 1.0) as f32;
        let bar = stack![
            container(Space::new())
                .width(Length::Fill)
                .height(s.space_xs)
                .class(progress(false)),
            container(Space::new())
                .width(tw * part)
                .height(s.space_xs)
                .class(progress(true)),
        ];
        layers.push(
            container(bar)
                .height(Length::Fill)
                .width(Length::Fill)
                .align_bottom(Length::Fill)
                .into(),
        );
    }
    let thumb = container(stack(layers))
        .width(tw)
        .height(th)
        .clip(true)
        .class(thumb_look());
    let content = column![
        thumb,
        // the page's text keeps the body's line height (`line-height-md`), small or not
        ellipsis(media::stem_of(&r.name).to_string())
            .size(s.font_md)
            .line_height(px(s.line_md))
            .font(weight(Weight::Medium))
            .width(Length::Fill),
        ellipsis(subline(p, r))
            .size(s.font_s)
            .line_height(px(s.line_md))
            .class(Text::Muted)
            .width(Length::Fill),
    ]
    .spacing(s.space_xs);
    button(content)
        .padding(s.space_s)
        .width(width)
        .class(hover_look(tk.shape.rounded, false))
        .on_press(Message::Start(Msg::Open(r.path.clone())))
        .into()
}

fn song_grid<'a>(items: &[&'a RecentItem], width: f32) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let (n, w) = columns(width, s.panel_sm, s.space_xxs);
    let cells = items
        .iter()
        .map(|r| {
            let line = row![
                icon("music").size(IconSize::Sm).into_text(),
                ellipsis(media::stem_of(&r.name).to_string())
                    .size(s.font_md)
                    .width(Length::Fill)
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .height(Length::Fill);
            button(line)
                .padding(Padding {
                    left: s.space_s,
                    right: s.space_s,
                    ..Padding::ZERO
                })
                .width(w)
                .height(s.control_lg)
                .class(hover_look(ewe::theme::tokens().shape.secondary, true))
                .on_press(Message::Start(Msg::Open(r.path.clone())))
                .into()
        })
        .collect();
    grid(cells, n, s.space_xxs)
}

/// `.st-thumb`: `surface-sunken`, `text-muted`, the `primary` radius, `shadow-sm`.
fn thumb_look() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        ewe::iced::widget::container::Style {
            background: Some(bg(tk.color.surface_sunken)),
            text_color: Some(color(tk.color.text_muted)),
            border: rounded(tk.shape.primary),
            shadow: shadow(tk.shadow.sm),
            ..Default::default()
        }
    })
}

/// `.st-progress`: the track (`surface-pressed`) and what was watched (`accent`).
fn progress(done: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let c = &t.tokens().color;
        ewe::iced::widget::container::Style {
            background: Some(bg(if done { c.accent } else { c.surface_pressed })),
            ..Default::default()
        }
    })
}

/// `.st-tile` / `.st-song`: nothing at rest, `surface-hover` under the pointer; a song is
/// `text-secondary`, `text-primary` when hovered.
fn hover_look(radius: f32, song: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let hot = matches!(
            status,
            ewe::iced::widget::button::Status::Hovered | ewe::iced::widget::button::Status::Pressed
        );
        let ink = if song && !hot {
            c.text_secondary
        } else {
            c.text_primary
        };
        ewe::iced::widget::button::Style {
            background: hot.then(|| bg(c.surface_hover)),
            text_color: color(ink),
            border: rounded(radius),
            shadow: Default::default(),
            snap: true,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn time_ago_says_it_as_0_8_1_did() {
        let now = chrono::Local
            .with_ymd_and_hms(2026, 12, 13, 18, 0, 0)
            .unwrap();
        let ago = |s: i64| time_ago(now - chrono::Duration::seconds(s), now);
        assert_eq!(ago(10), "Just now");
        assert_eq!(ago(-500), "Just now");
        assert_eq!(ago(5 * 60), "5 min ago");
        assert_eq!(ago(8 * 3600), "8 h ago");
        assert_eq!(ago(20 * 3600), "Yesterday");
        assert_eq!(ago(2 * 86_400), "Fri");
        let dec3 = chrono::Local
            .with_ymd_and_hms(2026, 12, 3, 10, 0, 0)
            .unwrap();
        assert_eq!(time_ago(dec3, now), "Dec 3");
        let old = chrono::Local
            .with_ymd_and_hms(2025, 7, 9, 10, 0, 0)
            .unwrap();
        assert_eq!(time_ago(old, now), "Jul 9, 2025");
    }

    #[test]
    fn the_grid_fills_its_row_as_css_auto_fill_did() {
        // 1280 wide less 2 × 32: six 189 px tiles (minimum 168, gap 16) — the reference
        let (n, w) = columns(1216.0, 168.0, 16.0);
        assert_eq!(n, 6);
        assert!((w - 189.33).abs() < 0.01);
        // narrower than one tile: one, as wide as the window
        assert_eq!(columns(120.0, 168.0, 16.0), (1, 120.0));
    }
}
