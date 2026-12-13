//! The music page (`.mu`): the nav — a labelled column (`--player-nav-width`), an
//! icon rail below 720 (labels as hints), a segmented control over the list below
//! 520 — beside the main column (head: back, title, search, ⋯; the content), and the
//! bar under both. The pages: Albums (a grid of tiles), Artists, Songs, Playlists,
//! Queue, an album's and an artist's page, Now playing, search results, the empty
//! library.

use ewe::Element;
use ewe::focus::focusable;
use ewe::iced::font::Weight;
use ewe::iced::widget::{Space, button, column, container, row, scrollable, text};
use ewe::iced::{Alignment, Length, Padding, Shadow};
use ewe::icon::icon;
use ewe::theme::{Theme, bg, color, rounded, shadow};
use ewe::widget::{
    ControlSize, MenuAt, Placement, Segment, TooltipPosition, ellipsis, icon_button, menu_at,
    search_field, segmented, tooltip, typeset,
};

use super::art::{self, Look};
use super::library::{join_parts, plural};
use super::rows::{self, Shape};
use super::{CONTENT, List, MENU_BUTTON, Msg, Nav, SEARCH, View};
use crate::app::{Message, Player};
use crate::state::MusicView;
use crate::style::ink;

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

/// The page's line height: every line of 0.8.1's page inherited the body's
/// `line-height: var(--line-height-md)`, whatever its size.
pub fn lh() -> ewe::iced::widget::text::LineHeight {
    crate::video::view::px(ewe::theme::tokens().size.line_md)
}

pub fn medium() -> ewe::iced::Font {
    ewe::font::sans(Weight::Medium)
}

pub fn semibold() -> ewe::iced::Font {
    ewe::font::sans(Weight::Semibold)
}

/// The five main pages: tab, words, glyph.
pub const NAV: [(MusicView, &str, &str); 5] = [
    (MusicView::Albums, "Albums", "disc"),
    (MusicView::Artists, "Artists", "users"),
    (MusicView::Songs, "Songs", "music"),
    (MusicView::Playlists, "Playlists", "list-music"),
    (MusicView::Queue, "Queue", "list"),
];

/// How wide the nav is (`--player-nav-width`, `--player-rail-width`) with its line.
pub fn nav_width(nav: Nav) -> f32 {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    match nav {
        Nav::Column => s.panel_sm * 0.6,
        Nav::Rail => s.control_xl + s.space_md,
        Nav::Top => 0.0,
    }
}

/// The content column's width (the page's grids are laid out for it).
pub fn content_width(p: &Player) -> f32 {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let w = p.root_size().width;
    let nav = super::nav_for(w);
    let pad = if pad_small(p) { s.space_s } else { s.space_md };
    (w - nav_width(nav) - 2.0 * pad).max(1.0)
}

/// Below 420 under a segmented nav the head and the content keep `space-s` sides.
fn pad_small(p: &Player) -> bool {
    p.root_size().width < super::TINY_BELOW
}

pub fn view(p: &Player) -> Element<'_, Message> {
    let size = p.root_size();
    let nav = super::nav_for(size.width);
    let main = main_column(p, nav);
    let top: Element<'_, Message> = match nav {
        Nav::Top => main,
        _ => row![nav_column(p, nav), main].height(Length::Fill).into(),
    };
    let page = column![
        container(top).height(Length::Fill).width(Length::Fill),
        super::bar::bar(p)
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    let open = p.music.menu.then(|| {
        (
            MenuAt::Widget(ewe::iced::widget::Id::new(MENU_BUTTON)),
            super::queue::queue_menu(p, nav),
        )
    });
    let page = menu_at(page, open)
        .placement(Placement::BelowEnd)
        .on_close(m(Msg::Menu(false)));
    container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(crate::style::fill(|c| c.surface_base))
        .into()
}

// ---------------------------------------------------------------------------
// The nav
// ---------------------------------------------------------------------------

/// `.mu-nav-item`: `control-lg` tall, `secondary` corners; at rest `text-secondary`,
/// under the pointer `surface-hover`, the page's own `surface-selected` with
/// `shadow-sm`, its glyph in `accent-text`, its words `medium`.
fn nav_style(active: bool) -> ewe::theme::Button<'static> {
    ewe::theme::Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let (fill, fg, shade) = if active {
            (
                Some(c.surface_selected),
                c.text_primary,
                shadow(tk.shadow.sm),
            )
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    (Some(c.surface_hover), c.text_primary, Shadow::default())
                }
                _ => (None, c.text_secondary, Shadow::default()),
            }
        };
        button::Style {
            background: fill.map(bg),
            text_color: color(fg),
            border: rounded(tk.shape.secondary),
            shadow: shade,
            snap: true,
        }
    })
}

fn nav_item<'a>(
    glyph: &'a str,
    label: &'a str,
    count: Option<usize>,
    active: bool,
    nav: Nav,
    msg: Message,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let glyph_el = icon(glyph).px(s.icon_md).into_text();
    let glyph_el = if active {
        glyph_el.class(ink(tk.color.accent_text))
    } else {
        glyph_el
    };
    let content: Element<'a, Message> = if nav == Nav::Rail {
        container(glyph_el).center(Length::Fill).into()
    } else {
        let mut r = row![
            glyph_el,
            text(label)
                .size(s.font_md)
                .line_height(crate::video::view::px(s.line_md))
                .font(if active { medium() } else { ewe::font::SANS })
                .width(Length::Fill)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(s.space_s + s.space_xxs)
        .align_y(Alignment::Center);
        if let Some(n) = count {
            r = r.push(
                typeset(n.to_string())
                    .size(s.font_xs)
                    .line_height(s.line_md)
                    .tabular()
                    .class(ink(tk.color.text_muted)),
            );
        }
        container(r)
            .center_y(Length::Fill)
            .padding([0.0, s.space_s])
            .into()
    };
    let width = if nav == Nav::Rail {
        Length::Fixed(s.control_xl)
    } else {
        Length::Fill
    };
    let b = button(content)
        .padding(0)
        .width(width)
        .height(s.control_lg)
        .on_press(msg.clone())
        .class(nav_style(active));
    let b = focusable(b).on_activate(msg).radius(tk.shape.secondary);
    if nav == Nav::Rail {
        tooltip(b, label).position(TooltipPosition::Right).into()
    } else {
        b.into()
    }
}

fn nav_column(p: &Player, nav: Nav) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let music = &p.music;
    let lib = &music.lib;
    let searching = !music.query.is_empty();
    let lit = music.nav_kind();
    let mut items =
        column![]
            .spacing(s.space_xxs)
            .width(Length::Fill)
            .align_x(if nav == Nav::Rail {
                Alignment::Center
            } else {
                Alignment::Start
            });
    for (kind, label, glyph) in NAV {
        let count = match kind {
            MusicView::Albums => lib.albums.len(),
            MusicView::Artists => lib.artists.len(),
            MusicView::Songs => lib.tracks.len(),
            MusicView::Playlists => lib.playlists.len(),
            MusicView::Queue => music.queue.len(),
        };
        items = items.push(nav_item(
            glyph,
            label,
            Some(count),
            lit == Some(kind) && !searching,
            nav,
            m(Msg::Nav(kind)),
        ));
    }
    if music.current().is_some() {
        items = items.push(nav_item(
            "audio-lines",
            "Now playing",
            None,
            music.view == View::Now && !searching,
            nav,
            m(Msg::ShowNow),
        ));
    }
    let scanning = music.scanning();
    let root = lib.root_label();
    let foot: Element<'_, Message> = if nav == Nav::Column {
        let place = row![
            icon("folder")
                .px(s.icon_md)
                .into_text()
                .class(ink(tk.color.text_muted)),
            ellipsis(root)
                .size(s.font_xs)
                .line_height(lh())
                .width(Length::Fill)
                .class(ink(tk.color.text_muted)),
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .padding([0.0, s.space_s]);
        let place = tooltip(place, lib.roots.join("\n"));
        column![
            place,
            small(
                "rotate-cw",
                if scanning { "Scanning…" } else { "Rescan" },
                ewe::theme::Button::Ghost,
                (!scanning).then(|| m(Msg::Rescan)),
                true,
            )
        ]
        .spacing(s.space_xxs)
        .width(Length::Fill)
        .into()
    } else {
        let label = if scanning {
            "Scanning…".to_string()
        } else if root.is_empty() {
            "Rescan the music folder".to_string()
        } else {
            format!("Rescan {root}")
        };
        icon_button("rotate-cw", label)
            .on_press_maybe((!scanning).then(|| m(Msg::Rescan)))
            .into()
    };
    let body = column![items, Space::new().height(Length::Fill), foot]
        .height(Length::Fill)
        .width(Length::Fill)
        .align_x(if nav == Nav::Rail {
            Alignment::Center
        } else {
            Alignment::Start
        });
    let pad = if nav == Nav::Rail {
        Padding::from([s.space_s, s.space_xs])
    } else {
        Padding::from(s.space_s)
    };
    row![
        container(body)
            .padding(pad)
            .width(nav_width(nav) - tk.shape.border_1)
            .height(Length::Fill)
            .class(crate::style::fill(|c| c.surface_raised)),
        container(Space::new())
            .width(tk.shape.border_1)
            .height(Length::Fill)
            .class(crate::style::rule()),
    ]
    .into()
}

/// The kit's `<Button small>` (`.btn--sm`: `control-sm` tall, `space-s` sides, 12px
/// words — and, as every glyph of 0.8.1's page, a 16px one); `stretch` fills the
/// width with the words at the start (`.mu-rescan`).
pub fn small<'a>(
    glyph: &'a str,
    label: impl Into<String>,
    class: ewe::theme::Button<'static>,
    msg: Option<Message>,
    stretch: bool,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let metrics = ControlSize::Sm.button();
    let label: String = label.into();
    let content = row![
        icon(glyph).px(tk.size.icon_md).into_text(),
        text(label)
            .size(metrics.font_size)
            .line_height(crate::video::view::px(metrics.line_height))
            .font(medium())
            .wrapping(text::Wrapping::None)
    ]
    .spacing(metrics.gap)
    .align_y(Alignment::Center);
    let b = button(container(content).center_y(Length::Fill))
        .padding([0.0, metrics.padding_x])
        .height(metrics.height)
        .width(if stretch {
            Length::Fill
        } else {
            Length::Shrink
        })
        .on_press_maybe(msg.clone())
        .class(class);
    focusable(b)
        .on_activate_maybe(msg)
        .radius(tk.shape.primary)
        .into()
}

// ---------------------------------------------------------------------------
// The main column
// ---------------------------------------------------------------------------

fn main_column(p: &Player, nav: Nav) -> Element<'_, Message> {
    let mut col = column![].width(Length::Fill).height(Length::Fill);
    if nav == Nav::Top {
        col = col.push(tabs(p));
    }
    col = col.push(head(p));
    col = col.push(content(p));
    let main: Element<'_, Message> = if short(p) {
        // too short for a list between the head and the bar: the page scrolls whole
        scrollable(col.height(Length::Shrink))
            .id(CONTENT)
            .on_scroll(|v| m(Msg::Scrolled(v)))
            .height(Length::Fill)
            .into()
    } else {
        col.into()
    };
    container(main)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(crate::style::fill(|c| c.surface_base))
        .into()
}

fn tabs(p: &Player) -> Element<'_, Message> {
    let s = &ewe::theme::tokens().size;
    let music = &p.music;
    let value = if music.query.is_empty() {
        music.nav_kind()
    } else {
        None
    };
    let seg = segmented(
        NAV.iter()
            .map(|(k, label, _)| Segment::new(Some(*k), *label))
            .collect::<Vec<_>>(),
        value,
    )
    .size(ControlSize::Sm)
    .on_change(|v: Option<MusicView>| match v {
        Some(k) => m(Msg::Nav(k)),
        None => Message::Nothing,
    });
    let side = if pad_small(p) { s.space_s } else { s.space_md };
    container(seg)
        .padding(Padding {
            top: s.space_s,
            right: side,
            bottom: 0.0,
            left: side,
        })
        .width(Length::Fill)
        .into()
}

/// The page's title (`heading`).
pub fn heading(p: &Player) -> String {
    let music = &p.music;
    let lib = &music.lib;
    if !music.query.is_empty() {
        return "Search".into();
    }
    match &music.view {
        View::Album(key) => lib
            .album(key)
            .map(|a| {
                if lib.albums[a].title.is_empty() {
                    "Album".to_string()
                } else {
                    lib.albums[a].title.clone()
                }
            })
            .unwrap_or_else(|| "Albums".into()),
        View::Artist(name) => {
            if name.is_empty() {
                "Unknown artist".into()
            } else {
                name.clone()
            }
        }
        View::Now => "Now playing".into(),
        View::Main(v) => NAV
            .iter()
            .find(|(k, _, _)| k == v)
            .map(|(_, l, _)| l.to_string())
            .unwrap_or_else(|| "Music".into()),
    }
}

fn head(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let music = &p.music;
    let pad = if pad_small(p) { s.space_s } else { s.space_md };
    let back = matches!(music.view, View::Album(_) | View::Artist(_));
    let mut r = row![].spacing(s.space_s).align_y(Alignment::Center);
    if back {
        r = r.push(icon_button("arrow-left", "Back").on_press(m(Msg::Back)));
    }
    r = r.push(
        ellipsis(heading(p))
            .size(s.font_xl)
            .line_height(lh())
            .font(semibold())
            .width(Length::Fill)
            .class(ink(tk.color.text_primary)),
    );
    // the search gives way in a narrow window; the ⋯ beside it stays inside
    let w = p.root_size().width - nav_width(super::nav_for(p.root_size().width));
    let others = 2.0 * pad
        + s.control_md
        + s.space_s * if back { 3.0 } else { 2.0 }
        + if back { s.control_md } else { 0.0 };
    let field = (w - others - s.control_2xl).clamp(s.control_2xl * 2.0, s.panel_sm * 0.75);
    r = r.push(
        search_field("Search songs, artists, albums", music.query.clone())
            .size(ControlSize::Lg)
            .borderless(true)
            .id(SEARCH)
            .on_input(|q| m(Msg::Query(q)))
            .on_submit(m(Msg::SearchSubmit))
            .on_clear(m(Msg::ClearQuery))
            .width(field),
    );
    r = r.push(
        container(
            icon_button("ellipsis", "Queue and playlists").on_press(m(Msg::Menu(!music.menu))),
        )
        .id(MENU_BUTTON),
    );
    container(r)
        .height(s.control_xl + s.space_md)
        .center_y(s.control_xl + s.space_md)
        .padding([0.0, pad])
        .width(Length::Fill)
        .into()
}

/// A window under 320 high (`@media (max-height: 320px)`).
pub fn short(p: &Player) -> bool {
    p.root_size().height < super::SHORT_BELOW
}

/// The scrolling content, `space-md` from the sides and the bottom (in a short window
/// the whole page scrolls instead).
pub fn scroller<'a>(p: &Player, inner: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let pad = if pad_small(p) { s.space_s } else { s.space_md };
    let inner = container(inner)
        .padding(Padding {
            top: 0.0,
            right: pad,
            bottom: pad,
            left: pad,
        })
        .width(Length::Fill);
    if short(p) {
        return inner.into();
    }
    scrollable(inner)
        .id(CONTENT)
        .on_scroll(|v| m(Msg::Scrolled(v)))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

/// The page's songs from `top` (where the first row starts in the content).
pub fn song_list<'a>(
    p: &'a Player,
    list: List,
    songs: Vec<&'a ewe_player_core::library::Track>,
    shape: Shape,
    top: f32,
) -> Element<'a, Message> {
    let window = rows::window(songs.len(), top, p.music.scroll, p.root_size().height);
    rows::rows(p, list, &songs, shape, window)
}

pub fn shape(p: &Player) -> Shape {
    Shape {
        album: true,
        numbers: false,
        removable: false,
        tiny: p.root_size().width < super::TINY_BELOW,
    }
}

fn content(p: &Player) -> Element<'_, Message> {
    let music = &p.music;
    let lib = &music.lib;
    if lib.tracks.is_empty() && music.queue.is_empty() {
        return scroller(p, empty_library(p));
    }
    if !music.query.is_empty() {
        if music.found.is_empty() {
            return scroller(
                p,
                empty_line(p, format!("Nothing matches “{}”", music.query)),
            );
        }
        let songs = music.found.iter().map(|&i| &lib.tracks[i]).collect();
        return scroller(p, song_list(p, List::Found, songs, shape(p), 0.0));
    }
    match &music.view {
        View::Album(key) => match lib.album(key) {
            Some(a) => super::now::album_page(p, a),
            None => albums(p, &(0..lib.albums.len()).collect::<Vec<_>>()),
        },
        View::Artist(name) => match lib.artist(name) {
            Some(a) => albums(p, &lib.artists[a].albums),
            None => artists(p),
        },
        View::Now => super::now::now_page(p),
        View::Main(MusicView::Queue) => super::queue::queue_page(p),
        View::Main(MusicView::Playlists) => super::playlists::playlists_page(p),
        View::Main(MusicView::Songs) => {
            let songs = lib.tracks.iter().collect();
            scroller(p, song_list(p, List::Songs, songs, shape(p), 0.0))
        }
        View::Main(MusicView::Albums) => albums(p, &(0..lib.albums.len()).collect::<Vec<_>>()),
        View::Main(MusicView::Artists) => artists(p),
    }
}

/// The height of the page's scrolling content (`.mu-content`'s box): the window less
/// the app's header, the music bar, the head (and the tabs) and the bottom padding.
pub fn content_height(p: &Player) -> f32 {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let root = p.root_size();
    let header = if p.fullscreen || p.mini {
        0.0
    } else {
        s.bar_height
    };
    let tabs = if super::nav_for(root.width) == Nav::Top {
        s.space_s + s.control_md
    } else {
        0.0
    };
    let pad = if pad_small(p) { s.space_s } else { s.space_md };
    (root.height - header - super::bar::height() - (s.control_xl + s.space_md) - tabs - pad)
        .max(0.0)
}

/// `.mu-empty`: at least 60 % of the content's height (`min-height: 60%`), the words
/// in its middle, `space-xl` above and under them.
fn empty_box<'a>(
    p: &Player,
    body: impl Into<Element<'a, Message>>,
    natural: f32,
) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let h = (content_height(p) * 0.6).max(natural + 2.0 * s.space_xl);
    let height = if short(p) {
        Length::Shrink
    } else {
        Length::Fixed(h)
    };
    container(body)
        .padding([s.space_xl, s.space_md])
        .center_x(Length::Fill)
        .center_y(height)
        .into()
}

/// `.mu-empty` with one line of words.
pub fn empty_line<'a>(p: &Player, words: String) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    empty_box(
        p,
        text(words)
            .size(s.font_md)
            .line_height(lh())
            .align_x(Alignment::Center)
            .class(ink(tk.color.text_muted)),
        s.line_md,
    )
}

/// The library is empty: "Looking for music…" while the first scan runs, else "No
/// music yet", where to put songs and three buttons.
fn empty_library(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let lib = &p.music.lib;
    let looking = !lib.loaded || (p.music.scanning() && lib.tracks.is_empty());
    let root = lib.root_label();
    let art = container(
        icon("music")
            .px(s.icon_md)
            .into_text()
            .class(ink(tk.color.accent_text)),
    )
    .center(s.control_2xl * 2.0)
    .class(ewe::theme::Container::custom(|t: &Theme| {
        let tk = t.tokens();
        ewe::iced::widget::container::Style {
            background: Some(bg(tk.color.accent_subtle)),
            border: rounded(tk.shape.rounded),
            ..Default::default()
        }
    }));
    let actions = row![
        small(
            "folder-open",
            "Open folder",
            ewe::theme::Button::Secondary,
            Some(m(Msg::OpenFolder)),
            false
        ),
        small(
            "rotate-cw",
            "Rescan",
            ewe::theme::Button::Ghost,
            Some(m(Msg::Rescan)),
            false
        ),
        small(
            "plus",
            "Play files…",
            ewe::theme::Button::Ghost,
            Some(m(Msg::AddFiles)),
            false
        ),
    ]
    .spacing(s.space_s);
    let body = column![
        container(art).padding(Padding {
            bottom: s.space_s,
            ..Default::default()
        }),
        text(if looking {
            "Looking for music…"
        } else {
            "No music yet"
        })
        .size(s.font_lg)
        .line_height(lh())
        .font(medium())
        .class(ink(tk.color.text_primary)),
        text(format!(
            "Put songs in {} and they show up here.",
            if root.is_empty() {
                "your Music folder"
            } else {
                root.as_str()
            }
        ))
        .size(s.font_md)
        .line_height(lh())
        .align_x(Alignment::Center)
        .class(ink(tk.color.text_muted)),
        container(actions).padding(Padding {
            top: s.space_xs,
            ..Default::default()
        }),
    ]
    .spacing(s.space_s)
    .align_x(Alignment::Center);
    // the art, its margin, the title, the words (one line), the buttons, the gaps
    let natural =
        2.0 * s.control_2xl + 5.0 * s.space_s + s.space_xs + 2.0 * s.line_md + s.control_sm;
    empty_box(p, body, natural)
}

// ---------------------------------------------------------------------------
// Grids: albums, artists
// ---------------------------------------------------------------------------

/// `repeat(auto-fill, minmax(min(<min>, 100%), 1fr))`: columns and their width.
pub fn grid_columns(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let min = min.min(width);
    let cols = (((width + gap) / (min + gap)).floor() as usize).max(1);
    let w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    (cols, w)
}

/// A grid's rows of `n` cells `cell_h` tall, only the rows in view built.
fn grid<'a>(
    p: &'a Player,
    n: usize,
    cols: usize,
    cell_w: f32,
    cell_h: f32,
    gap: f32,
    cell: impl Fn(usize) -> Element<'a, Message>,
) -> Element<'a, Message> {
    let rows_n = n.div_ceil(cols);
    let pitch = cell_h + gap;
    // the window may have grown since the last scroll said its height
    let viewport = p.music.scroll.1.max(p.root_size().height);
    let first = ((p.music.scroll.0 / pitch).floor() as isize - 2).max(0) as usize;
    let last = (((p.music.scroll.0 + viewport) / pitch).ceil() as usize + 2).min(rows_n);
    let first = first.min(last);
    let mut col = column![Space::new().height(first as f32 * pitch)];
    for r in first..last {
        let mut line = row![].spacing(gap);
        for c in 0..cols {
            let i = r * cols + c;
            if i < n {
                line = line.push(container(cell(i)).width(cell_w).height(cell_h));
            } else {
                line = line.push(Space::new().width(cell_w));
            }
        }
        col = col.push(line);
        if r + 1 < rows_n {
            col = col.push(Space::new().height(gap));
        }
    }
    let rest = rows_n.saturating_sub(last);
    col.push(Space::new().height(rest as f32 * pitch))
        .width(Length::Fill)
        .into()
}

/// `.mu-tile` / `.mu-artist`: transparent, `surface-hover` under the pointer.
pub fn tile_style(radius: f32) -> ewe::theme::Button<'static> {
    ewe::theme::Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            button::Status::Hovered | button::Status::Pressed => Some(bg(c.surface_hover)),
            _ => None,
        };
        button::Style {
            background: fill,
            text_color: color(c.text_primary),
            border: rounded(radius),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// The album grid (`AlbumGrid`) of `which` albums.
fn albums<'a>(p: &'a Player, which: &[usize]) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let lib = &p.music.lib;
    let gap = s.space_md;
    let (cols, w) = grid_columns(content_width(p), s.control_2xl * 3.5, gap);
    let cover = (w - 2.0 * s.space_s).max(1.0);
    // padding, the cover, its margin, the gap, a title line, the gap, a line
    let h = 2.0 * s.space_s + cover + 3.0 * s.space_xs + 2.0 * s.line_md;
    let n = which.len();
    let which: Vec<usize> = which.to_vec();
    let cell = move |i: usize| -> Element<'a, Message> {
        let tk = ewe::theme::tokens();
        let s = &tk.size;
        let a = which[i];
        let album = &lib.albums[a];
        let cover_path = album.cover.map(|k| lib.tracks[k].path.as_str());
        let label = if album.title.is_empty() {
            &album.artist
        } else {
            &album.title
        };
        let body = column![
            // the cover's own `space-xs` margin under it, then the gap
            container(art::cover(
                &p.music.covers,
                cover_path,
                label,
                Look {
                    side: cover,
                    radius: tk.shape.rounded,
                    shadow: Some(false),
                },
                "music",
            ))
            .padding(Padding {
                bottom: s.space_xs,
                ..Default::default()
            }),
            ellipsis(if album.title.is_empty() {
                "Unknown album".to_string()
            } else {
                album.title.clone()
            })
            .size(s.font_md)
            .line_height(lh())
            .font(medium())
            .width(Length::Fill),
            ellipsis(if album.artist.is_empty() {
                "Unknown artist".to_string()
            } else {
                album.artist.clone()
            })
            .size(s.font_s)
            .line_height(lh())
            .width(Length::Fill)
            .class(ink(tk.color.text_muted)),
        ]
        .spacing(s.space_xs);
        let msg = m(Msg::OpenAlbum(a));
        focusable(
            button(body)
                .padding(s.space_s)
                .width(Length::Fill)
                .height(Length::Fill)
                .on_press(msg.clone())
                .class(tile_style(tk.shape.rounded)),
        )
        .on_activate(msg)
        .radius(tk.shape.rounded)
        .into()
    };
    scroller(p, grid(p, n, cols, w, h, gap, cell))
}

/// `.mu-artists`: `minmax(panel-sm × 0.66, 1fr)`, `space-xs` apart; a row is a round
/// `control-2xl` cover beside the name and "N albums · M songs".
fn artists(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let lib = &p.music.lib;
    let gap = s.space_xs;
    let (cols, w) = grid_columns(content_width(p), s.panel_sm * 0.66, gap);
    let h = s.control_2xl + 2.0 * s.space_s;
    let cell = |i: usize| -> Element<'_, Message> {
        let a = &lib.artists[i];
        let first = a.albums.first().map(|&k| &lib.albums[k]);
        let cover_path = first
            .and_then(|al| al.cover)
            .map(|k| lib.tracks[k].path.as_str());
        let sub = join_parts(&[&plural(a.albums.len(), "album"), &plural(a.tracks, "song")]);
        person_row(
            p,
            art::cover(
                &p.music.covers,
                cover_path,
                &a.name,
                Look {
                    side: s.control_2xl,
                    radius: s.control_2xl / 2.0,
                    shadow: None,
                },
                "music",
            ),
            if a.name.is_empty() {
                "Unknown artist".to_string()
            } else {
                a.name.clone()
            },
            sub,
            m(Msg::OpenArtist(i)),
        )
    };
    scroller(p, grid(p, lib.artists.len(), cols, w, h, gap, cell))
}

/// `.mu-artist`: a cover beside two lines, a button (artists, playlists).
pub fn person_row<'a>(
    _p: &'a Player,
    cover: Element<'a, Message>,
    title: String,
    sub: String,
    msg: Message,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let words = column![
        ellipsis(title)
            .size(s.font_md)
            .line_height(lh())
            .font(medium())
            .width(Length::Fill),
        ellipsis(sub)
            .size(s.font_s)
            .line_height(lh())
            .width(Length::Fill)
            .class(ink(tk.color.text_muted)),
    ]
    .width(Length::Fill);
    let body = row![cover, words]
        .spacing(s.space_s + s.space_xs)
        .align_y(Alignment::Center);
    focusable(
        button(body)
            .padding(s.space_s)
            .width(Length::Fill)
            .height(Length::Fill)
            .on_press(msg.clone())
            .class(tile_style(tk.shape.primary)),
    )
    .on_activate(msg)
    .radius(tk.shape.primary)
    .into()
}

/// Kept for the look of a page's buttons row (`.mu-actions.mu-queue-actions`).
pub fn actions_row<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    container(row(items).spacing(s.space_s))
        .padding(Padding {
            top: s.space_xs,
            right: 0.0,
            bottom: s.space_s,
            left: 0.0,
        })
        .into()
}

/// The height of [`actions_row`] (rows below it start there).
pub fn actions_height() -> f32 {
    let s = &ewe::theme::tokens().size;
    s.space_xs + s.control_sm + s.space_s
}
