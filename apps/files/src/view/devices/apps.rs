//! Applications and eep (`App.tsx` "apps", `@ewe/shared` files-app.ts). A card in
//! Applications IS the app: it starts on a click, taking it out removes the app,
//! and one that just arrived is still installing — eep's activity file says how
//! far. Here: where an app stands, its tile (the card's own icon, dimmed behind a
//! ring while it installs, "Installing 43%" under its name), the list's Type
//! column, the place's chip, the status line; and the actions — open, install now,
//! make an app of an archive, remove, Get apps.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::{Path, PathBuf};

use ewe::iced::Task;
use ewe::iced::widget::canvas::{LineCap, Path as CanvasPath, Stroke, path::Arc};
use ewe::iced::widget::{image as iced_image, stack};
use ewe::iced::{ContentFit, Radians};
use ewe::motion::{self, WhenReduced};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{Handle, ToastId, column, container, ellipsis, toast};
use ewe_app_core::eep::{Activity, AppCard};

use super::{DevicesDialog, Msg, Standing};
use crate::app::{Files, Message};
use crate::model::Row;
use crate::model::format::{base_name, format_bytes, plural};
use crate::model::pane::{Msg as PaneMsg, Pane};
use crate::services::events;
use crate::view::dialogs::{Dialog, Msg as DialogMsg};

/// The tools eep's side needs, looked up once at start-up (off the UI thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tools {
    /// `eep` is installed (else a card is never handed to the default app:
    /// "update ewe: it brings eep").
    pub eep: bool,
    /// This eep makes an app of an archive (`eep --version` ≥ 0.6): "Make an app".
    pub eep_archives: bool,
    /// Komble is installed: "Get apps…".
    pub komble: bool,
}

/// Look the tools up (a stat each, and `eep --version` once per eep binary).
pub fn probe_tools() -> Task<Message> {
    ewe::desktop::blocking(|| {
        let eep = ewe_files_core::places::tool_path("eep");
        Tools {
            eep_archives: eep
                .as_deref()
                .is_some_and(ewe_files_core::apps::takes_archives),
            eep: eep.is_some(),
            komble: ewe_files_core::misc::on_path("komble").is_some(),
        }
    })
    .map(|t| Message::Devices(Msg::Tools(t)))
}

/// What eep is installing now, read once at start-up (the file is followed after).
pub fn read_activity() -> Task<Message> {
    ewe::desktop::blocking(ewe_files_core::apps::activity).map(|list| {
        Message::Devices(Msg::Activity {
            list,
            initial: true,
        })
    })
}

/// An eep card's icon, decoded: the picture and its grey copy (an app that is
/// still installing shows it at 30 %, grey: `.fm-icon.pending`).
#[derive(Debug, Clone, PartialEq)]
pub struct IconPair {
    pub normal: Handle,
    pub gray: Handle,
}

/// What a card's icon is drawn with: a row's `mtime` and `bundle` tell a changed
/// card (a dropped card that became its app's folder) from the one decoded.
pub type IconStamp = (i64, bool);

/// The longest side an icon is decoded at: a tile's picture box at the largest
/// zoom (168 × 0.67 ≈ 113px) and the Install view's 80px fit in it.
const ICON_SIDE: u32 = 128;

/// The eep part of the area's state.
#[derive(Debug, Default)]
pub struct Apps {
    pub tools: Tools,
    /// What eep says now (`eep-activity`).
    pub activity: Vec<Activity>,
    /// What the tiles are drawn with: when the set of apps eep works on changes,
    /// the Applications panes are listed again first and the tiles follow once
    /// the folder is in (`tileActivity` in App.tsx).
    pub tiles: Vec<Activity>,
    live_key: String,
    heard: bool,
    /// Card icons by path and the stamp they were decoded for (two panes may
    /// show one card at two stamps for a moment: each gets its own).
    pub icons: HashMap<(PathBuf, IconStamp), Option<IconPair>>,
    next: u64,
    /// `eep open` requests → the "Opening…" toast their error replaces.
    opening: HashMap<u64, ToastId>,
    /// Installs started here that no view watches → the app's name.
    pub background: HashMap<u64, String>,
    /// Make an app: request → (archive, name, the toast that waits for eep).
    making: HashMap<u64, (PathBuf, String, ToastId)>,
    /// Apps being removed: the toast that waits for eep.
    removing: Option<ToastId>,
}

impl Apps {
    pub fn next_id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
}

// ---------------------------------------------------------------------------
// Where an app stands (`appStanding` and friends in @ewe/shared)
// ---------------------------------------------------------------------------

/// `appStanding`: ready (updating while eep fetches a newer one), else how eep's
/// entry says it is — waiting when there is none.
pub fn app_standing(ready: bool, live: Option<&Activity>) -> Standing {
    if ready {
        return match live {
            Some(a) if a.state != "failed" => Standing::Updating,
            _ => Standing::Ready,
        };
    }
    match live.map(|a| a.state.as_str()) {
        Some("failed") => Standing::Failed,
        Some("finishing") => Standing::Finishing,
        Some("downloading") => Standing::Installing,
        _ => Standing::Waiting,
    }
}

/// `activityFraction`: how far a fetch is, 0–1; `None` while the size is unknown.
pub fn fraction(a: Option<&Activity>) -> Option<f32> {
    let a = a?;
    if a.total == 0 || a.state == "waiting" {
        return None;
    }
    if a.state == "finishing" {
        return Some(1.0);
    }
    Some((a.done as f32 / a.total as f32).clamp(0.0, 1.0))
}

fn percent(f: f32) -> u32 {
    (f * 100.0).floor() as u32
}

/// `standingLabel`: the few words under an app that is not simply ready.
pub fn standing_label(standing: Standing, a: Option<&Activity>) -> String {
    match standing {
        Standing::Ready => String::new(),
        Standing::Updating => tr!("files-updating"),
        Standing::Waiting => tr!("files-waiting"),
        Standing::Finishing => tr!("files-finishing"),
        Standing::Failed => tr!("files-not-installed"),
        Standing::Installing => match fraction(a) {
            Some(f) => tr!("files-installing-percent", percent = percent(f)),
            None => tr!("files-installing"),
        },
    }
}

/// `activityBytes`: bytes downloaded and in all; `None` while unknown.
pub fn activity_bytes(a: Option<&Activity>) -> Option<(u64, u64)> {
    let f = fraction(a)?;
    let a = a?;
    (a.download > 0).then(|| ((a.download as f64 * f as f64).round() as u64, a.download))
}

/// `appOrigin`: where a found app came from, in words; empty for an eep app.
pub fn origin(app: &AppCard) -> String {
    if !app.system {
        return String::new();
    }
    tr!(match app.from.as_str() {
        "pacman" => "files-from-pacman",
        "appimage" => "files-from-appimage",
        "steam" => "files-from-steam",
        "flatpak" => "files-from-flatpak",
        "local" => "files-from-local",
        _ => "files-from-system",
    })
}

/// `eepSentence`: eep's words (written to follow an app's name) as a sentence.
pub fn sentence(error: &str) -> String {
    let t = error.trim();
    let mut c = t.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

const APP_ARCHIVES: [&str; 9] = [
    ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.zst", ".tzst", ".tar.bz2", ".tbz2", ".zip",
];

/// `appArchiveStem`: an archive eep makes an app of, without its extension
/// ("Antigravity.tar.gz" → "Antigravity"); `None` for any other name.
pub fn archive_stem(name: &str) -> Option<&str> {
    let lower = name.to_ascii_lowercase();
    APP_ARCHIVES.iter().find_map(|ext| {
        (lower.len() > ext.len() && lower.ends_with(ext)).then(|| &name[..name.len() - ext.len()])
    })
}

/// `isAppArchive`.
pub fn is_app_archive(name: &str) -> bool {
    archive_stem(name).is_some()
}

pub fn is_appimage(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".appimage")
}

/// The Applications folder (the place `applications`).
pub fn apps_dir(files: &Files) -> Option<&Path> {
    files
        .places
        .iter()
        .find(|p| p.id == "applications")
        .map(|p| Path::new(&p.path))
}

/// The path is a card (or an app's folder) right in Applications.
pub fn in_apps(files: &Files, path: &Path) -> bool {
    apps_dir(files).is_some_and(|dir| path.parent() == Some(dir))
}

/// How an app's card in Applications stands when it is not simply ready.
#[derive(Debug, Clone, PartialEq)]
pub struct AppState {
    pub standing: Standing,
    pub label: String,
    pub fraction: Option<f32>,
    /// why it failed, in eep's words
    pub error: Option<String>,
}

impl AppState {
    /// Not ready and not merely updating: the icon steps back behind a ring.
    pub fn pending(&self) -> bool {
        self.standing != Standing::Updating
    }
}

/// `appState`: `None` for a ready app and for any row that is not an app in
/// Applications.
pub fn app_state(files: &Files, row: &Row) -> Option<AppState> {
    let app = row.app.as_ref()?;
    if !in_apps(files, &row.path) {
        return None;
    }
    let live = files
        .devices_state
        .apps
        .tiles
        .iter()
        .find(|a| a.id == app.id);
    let standing = app_standing(app.ready, live);
    if standing == Standing::Ready {
        return None;
    }
    Some(AppState {
        standing,
        label: standing_label(standing, live),
        fraction: fraction(live),
        error: (standing == Standing::Failed)
            .then(|| live.and_then(|a| a.error.as_deref()).map(sentence))
            .flatten(),
    })
}

/// The row at `path` in any pane.
pub fn row_at<'a>(files: &'a Files, path: &Path) -> Option<&'a Row> {
    files
        .panes
        .values()
        .find_map(|p| p.rows.iter().find(|r| r.path == path))
}

/// What a card is called where people see it: its app's name.
pub fn name_of(files: &Files, path: &Path) -> String {
    row_at(files, path)
        .map(|r| r.display.clone())
        .unwrap_or_else(|| {
            let n = base_name(path);
            if ewe_app_core::eep::is_card_name(&n) {
                n[..n.len() - 4].to_string()
            } else {
                n
            }
        })
}

/// The Applications place's chip while apps install: "43%", "…", or how many.
pub fn place_chip(files: &Files) -> Option<String> {
    let busy: Vec<&Activity> = files
        .devices_state
        .apps
        .activity
        .iter()
        .filter(|a| a.state != "failed" && a.what == "install")
        .collect();
    let first = busy.first()?;
    Some(if busy.len() > 1 {
        busy.len().to_string()
    } else {
        match fraction(Some(first)) {
            Some(f) => format!("{}%", percent(f)),
            None => "…".to_string(),
        }
    })
}

/// The status line of a pane on Applications: a card is an app and is counted as
/// one; "3 installing", "1 not installed"; apps weigh nothing in the selection.
pub fn status(files: &Files, pane: &Pane) -> Option<String> {
    let dir = apps_dir(files)?;
    if pane.path != dir || !pane.listed {
        return None;
    }
    let shown = &pane.rows;
    let folders = shown.iter().filter(|r| r.dir).count();
    let apps = shown.iter().filter(|r| r.app.is_some()).count();
    let rest = shown.len() - folders - apps;
    let counts: Vec<String> = [
        (apps, "files-app-one"),
        (folders, "files-folder-one"),
        (rest, "files-file-one"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, id)| plural(n, &tr!(id)))
    .collect();
    let mut parts = vec![if counts.is_empty() {
        tr!("files-empty")
    } else {
        counts.join(", ")
    }];
    if apps > 0 {
        let standings: Vec<Standing> = shown
            .iter()
            .filter_map(|r| app_state(files, r))
            .map(|s| s.standing)
            .collect();
        let busy = standings
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    Standing::Waiting | Standing::Installing | Standing::Finishing
                )
            })
            .count();
        let failed = standings.iter().filter(|s| **s == Standing::Failed).count();
        if busy > 0 {
            parts.push(tr!("files-n-installing", count = busy));
        }
        if failed > 0 {
            parts.push(tr!("files-n-not-installed", count = failed));
        }
    }
    let sel = pane.selected();
    if !sel.is_empty() {
        let bytes: u64 = sel
            .iter()
            .filter(|r| !r.dir && r.app.is_none())
            .map(|r| r.size)
            .sum();
        let mut s = tr!("files-selected", count = sel.len());
        if bytes > 0 {
            s = format!("{s} ({})", format_bytes(bytes));
        }
        parts.push(s);
    }
    if let Some(free) = pane.free {
        parts.push(tr!("files-free", size = format_bytes(free)));
    }
    Some(parts.join(" · "))
}

// ---------------------------------------------------------------------------
// Icons
// ---------------------------------------------------------------------------

/// The app's icon at [`ICON_SIDE`] with its grey copy: the one painted in the
/// scheme's colours — the dock's and the launcher's — else the one its card
/// embeds; `None` for a card without one (or one that cannot be read). Off the
/// UI thread.
pub fn decode_icon(path: &Path) -> Option<IconPair> {
    let painted = crate::services::icons::app_file(path)
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|svg| rasterize_svg(&svg));
    let (w, h, rgba) = match painted {
        Some(pixels) => pixels,
        None => embedded_icon(path)?,
    };
    let gray = grayscale(&rgba);
    Some(IconPair {
        normal: Handle::from_rgba(w, h, rgba),
        gray: Handle::from_rgba(w, h, gray),
    })
}

/// The pixels of the icon a card embeds.
fn embedded_icon(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let icon = ewe_app_core::eep::read_icon(path)?;
    Some(if icon.mime == "image/svg+xml" {
        rasterize_svg(&icon.bytes)?
    } else {
        let img = image::load_from_memory_with_format(&icon.bytes, image::ImageFormat::Png).ok()?;
        let img = if img.width().max(img.height()) > ICON_SIDE {
            img.resize(ICON_SIDE, ICON_SIDE, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let rgba = img.to_rgba8();
        (rgba.width(), rgba.height(), rgba.into_raw())
    })
}

fn rasterize_svg(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = ICON_SIDE as f32 / size.width().max(size.height());
    let (w, h) = (
        (size.width() * scale).round().max(1.0) as u32,
        (size.height() * scale).round().max(1.0) as u32,
    );
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // tiny-skia keeps premultiplied pixels; an image handle takes straight ones
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some((w, h, out))
}

/// `filter: grayscale(1)`: the luminance of every pixel, alpha kept.
fn grayscale(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        let l =
            (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32).round() as u8;
        out.extend_from_slice(&[l, l, l, px[3]]);
    }
    out
}

/// The decoded icon of a row's card, asking for it when it is not there yet (or
/// the card changed since). `None` while loading and for an app without one (a
/// card that embeds none may still have a painted one).
fn icon_of<'a>(files: &'a Files, row: &Row) -> Option<&'a IconPair> {
    let app = row.app.as_ref()?;
    let stamp = (row.mtime, app.bundle);
    match files
        .devices_state
        .apps
        .icons
        .get(&(row.path.clone(), stamp))
    {
        Some(pair) => pair.as_ref(),
        None => {
            crate::services::devices::want_icon(&row.path, stamp);
            None
        }
    }
}

/// The icon theme changed: every app's icon is looked up again when it is next
/// drawn.
pub fn forget_icons(files: &mut Files) {
    files.devices_state.apps.icons.clear();
}

/// Icons kept before the ones no pane shows are let go.
const ICONS_KEPT: usize = 256;

/// A card's icon was decoded for `stamp`: keep it; past [`ICONS_KEPT`], drop
/// the icons of cards (or stamps) no pane shows any more.
pub fn icon_loaded(files: &mut Files, path: PathBuf, stamp: IconStamp, pair: Option<IconPair>) {
    crate::services::devices::answered_icon(&path, stamp);
    let icons = &mut files.devices_state.apps.icons;
    icons.insert((path, stamp), pair);
    if icons.len() > ICONS_KEPT {
        let shown: std::collections::HashSet<(&Path, IconStamp)> = files
            .panes
            .values()
            .flat_map(|p| p.rows.iter())
            .filter_map(|r| {
                r.app
                    .as_ref()
                    .map(|a| (r.path.as_path(), (r.mtime, a.bundle)))
            })
            .collect();
        files
            .devices_state
            .apps
            .icons
            .retain(|(p, s), _| shown.contains(&(p.as_path(), *s)));
    }
}

// ---------------------------------------------------------------------------
// Drawing: the tile's picture, the list's icon, the ring, the second line
// ---------------------------------------------------------------------------

/// `.fm-icon.pending`: an app that comes in shows at 30 %, grey.
const PENDING_OPACITY: f32 = 0.3;
/// `.fm-ring svg { width: 56% }` of the tile's picture box.
const RING_SHARE: f32 = 0.56;
/// The ring's circle in its 36-unit box: `r = 15`, `stroke-width: 4`.
const RING_RADIUS: f32 = 15.0 / 36.0;
const RING_STROKE: f32 = 4.0 / 36.0;
/// A ring that does not know the size turns with a quarter drawn
/// (`stroke-dasharray: 25 100`); a known one shows at least 2 %.
const RING_TURNING_ARC: f32 = 0.25;
const RING_MIN_ARC: f32 = 0.02;

fn gray_tone(c: ewe::tokens::Rgba, alpha: f32) -> ewe::tokens::Rgba {
    let l = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    ewe::tokens::Rgba {
        r: l,
        g: l,
        b: l,
        a: c.a * alpha,
    }
}

/// The ring over an app that comes in (`.fm-ring`): a `border-strong` track and
/// an `accent` arc from the top, clockwise, out of 100; turning while eep does not
/// know the size (the Spinner's turn, standing still under Reduce motion). A
/// failed install shows `circle-alert` in `danger` instead.
fn ring<'a>(state: &AppState, side: f32, alert: f32) -> Element<'a, Message> {
    if state.standing == Standing::Failed {
        return icon("circle-alert")
            .px(alert)
            .class(ewe::theme::Text::Tone(Tone::Danger))
            .into();
    }
    let draw = move |frame: &mut ewe::iced::widget::canvas::Frame,
                     th: &ewe::Theme,
                     start: f32,
                     arc: f32| {
        let c = th.colors();
        let center = frame.center();
        let radius = side * RING_RADIUS;
        let width = side * RING_STROKE;
        frame.stroke(
            &CanvasPath::circle(center, radius),
            Stroke::default()
                .with_width(width)
                .with_color(ewe::theme::color(c.border_strong)),
        );
        let from = -FRAC_PI_2 + start * TAU;
        frame.stroke(
            &CanvasPath::new(|b| {
                b.arc(Arc {
                    center,
                    radius,
                    start_angle: Radians(from),
                    end_angle: Radians(from + arc * TAU),
                })
            }),
            Stroke {
                line_cap: LineCap::Round,
                ..Stroke::default()
                    .with_width(width)
                    .with_color(ewe::theme::color(c.accent))
            },
        );
    };
    match state.fraction {
        Some(f) => motion::still(move |frame, th, _| draw(frame, th, 0.0, f.max(RING_MIN_ARC)))
            .square(side)
            .into(),
        None => motion::looping(
            motion::loop_period(motion::SPIN, WhenReduced::Still),
            move |frame, th, phase| draw(frame, th, phase, RING_TURNING_ARC),
        )
        .square(side)
        .into(),
    }
}

/// A grid tile's picture box (`w` × `h`) for an app: its card's own icon, the
/// `app-window` glyph without one; dimmed behind a ring while it comes in.
/// `None` for a row that is not an app (the pane draws it as usual).
pub fn tile_icon<'a>(
    files: &'a Files,
    row: &Row,
    w: f32,
    h: f32,
    glyph: f32,
) -> Option<Element<'a, Message>> {
    row.app.as_ref()?;
    let t = ewe::theme::tokens();
    let state = app_state(files, row).filter(AppState::pending);
    let dim = state.is_some();
    let picture: Element<'a, Message> = match icon_of(files, row) {
        Some(pair) => iced_image(if dim {
            pair.gray.clone()
        } else {
            pair.normal.clone()
        })
        .width(w)
        .height(h)
        .content_fit(ContentFit::Contain)
        .opacity(if dim { PENDING_OPACITY } else { 1.0 })
        .into(),
        None => {
            let glyph = icon("app-window").px(glyph);
            let glyph = if dim {
                glyph.class(ewe::theme::Text::Role(gray_tone(
                    t.color.accent_text,
                    PENDING_OPACITY,
                )))
            } else if row.hidden {
                glyph.class(ewe::theme::Text::Muted)
            } else {
                glyph.class(ewe::theme::Text::Accent)
            };
            container(glyph).center_x(w).center_y(h).into()
        }
    };
    Some(match state {
        Some(s) => {
            let side = RING_SHARE * w.min(h);
            stack![
                picture,
                container(ring(&s, side, t.size.icon_lg))
                    .center_x(w)
                    .center_y(h)
            ]
            .into()
        }
        None => picture,
    })
}

/// A list row's 16px icon for an app (`.fm-row .fm-icon`): the card's icon or
/// the glyph, the ring over it at the whole 16px.
pub fn row_icon<'a>(files: &'a Files, row: &Row) -> Option<Element<'a, Message>> {
    row.app.as_ref()?;
    let t = ewe::theme::tokens();
    let px = t.size.icon_md;
    let state = app_state(files, row).filter(AppState::pending);
    let dim = state.is_some();
    let picture: Element<'a, Message> = match icon_of(files, row) {
        Some(pair) => iced_image(if dim {
            pair.gray.clone()
        } else {
            pair.normal.clone()
        })
        .width(px)
        .height(px)
        .content_fit(ContentFit::Contain)
        .opacity(if dim { PENDING_OPACITY } else { 1.0 })
        .into(),
        None => {
            let glyph = icon("app-window").size(IconSize::Md);
            let glyph = if dim {
                glyph.class(ewe::theme::Text::Role(gray_tone(
                    t.color.accent_text,
                    PENDING_OPACITY,
                )))
            } else {
                glyph.class(ewe::theme::Text::Accent)
            };
            container(glyph).center(px).into()
        }
    };
    Some(match state {
        Some(s) => stack![picture, container(ring(&s, px, t.size.icon_xs)).center(px)].into(),
        None => picture,
    })
}

/// A tile's name for an app that is not ready: one line of name, the second
/// line says how it stands (`.fm-label`: `accent-text`, `danger` when it
/// failed). `None` for every other row.
pub fn tile_label<'a>(
    files: &'a Files,
    row: &Row,
    tone: ewe::theme::Text,
) -> Option<Element<'a, Message>> {
    let state = app_state(files, row)?;
    let s = &ewe::theme::tokens().size;
    let line = |text: String| {
        ellipsis(text)
            .size(s.font_s)
            .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                s.line_s.into(),
            ))
            .align_x(ewe::iced::alignment::Horizontal::Center)
            .width(Length::Fill)
    };
    let state_tone = if state.standing == Standing::Failed {
        ewe::theme::Text::Tone(Tone::Danger)
    } else {
        ewe::theme::Text::Accent
    };
    Some(
        column![
            line(row.display.clone()).class(tone),
            line(state.label).class(state_tone)
        ]
        .width(Length::Fill)
        .height(2.0 * s.line_s)
        .into(),
    )
}

/// What the list's Type column says for an app that is not ready ("Installing 43%").
pub fn kind_label(files: &Files, row: &Row) -> Option<String> {
    app_state(files, row).map(|s| s.label)
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn say(files: &mut Files, text: String) {
    files.toasts.push(toast(text));
}

fn say_danger(files: &mut Files, text: String) {
    files.toasts.push(toast(text).danger());
}

/// Without eep a card is only a small text file: handing it to the default app
/// opened an editor or a folder instead of the app. Say what is missing.
fn has_eep(files: &mut Files, name: &str) -> bool {
    if files.devices_state.apps.tools.eep {
        return true;
    }
    say_danger(files, tr!("files-update-ewe", name = name.to_string()));
    false
}

/// A click (Enter, a double click, Open) on an app's card or folder, or on an
/// AppImage. In Applications the card is the app: it starts — or says how far its
/// install is, or asks eep again. Anywhere else a card is an app to install.
pub fn open_app(files: &mut Files, path: PathBuf) -> Task<Message> {
    let row = row_at(files, &path).cloned();
    let name = name_of(files, &path);
    let is_card = row.as_ref().is_some_and(|r| r.app.is_some())
        || ewe_app_core::eep::is_card_name(&base_name(&path));
    if !is_card {
        // an AppImage: in Applications it asks eep for its app (never run from
        // there); anywhere else it is a program to run
        if is_appimage(&base_name(&path)) && in_apps(files, &path) {
            return if has_eep(files, &name) {
                install_now(files, path, name)
            } else {
                Task::none()
            };
        }
        return Task::done(Message::Dialog(DialogMsg::Open(Dialog::run(path))));
    }
    if !has_eep(files, &name) {
        return Task::none();
    }
    if !in_apps(files, &path) {
        return Task::done(Message::Devices(Msg::InstallApp(path)));
    }
    let state = row.as_ref().and_then(|r| app_state(files, r));
    let live = row
        .as_ref()
        .and_then(|r| r.app.as_ref())
        .is_some_and(|a| files.devices_state.apps.tiles.iter().any(|x| x.id == a.id));
    match state {
        None => start_app(files, path, name),
        Some(s) if s.standing == Standing::Updating => start_app(files, path, name),
        Some(s) if s.standing == Standing::Failed || !live => install_now(files, path, name),
        Some(s) => {
            let text = if s.standing == Standing::Waiting {
                tr!("files-waiting-other", name = name)
            } else {
                match s.fraction {
                    Some(f) => tr!(
                        "files-still-installing-at",
                        name = name,
                        percent = percent(f)
                    ),
                    None => tr!("files-still-installing", name = name),
                }
            };
            say(files, text);
            Task::none()
        }
    }
}

/// `eep open <card>`: eep starts the app (installing it first when it has to);
/// when eep gives up, its words replace the "Opening…" toast (`eep-open`).
pub fn start_app(files: &mut Files, path: PathBuf, name: String) -> Task<Message> {
    let id = files.devices_state.apps.next_id();
    let shown = files.toasts.push(toast(tr!("files-opening", name = name)));
    files.devices_state.apps.opening.insert(id, shown);
    ewe::desktop::blocking(move || {
        ewe_files_core::misc::eep_open(&path, move |error| {
            events::emit("eep-open", serde_json::json!({ "id": id, "error": error }));
        })
    })
    .map(move |r| Message::Devices(Msg::OpenStarted(id, r)))
}

/// `eep open` could not even start (no eep, the card is gone).
pub fn open_started(files: &mut Files, id: u64, r: Result<(), String>) -> Task<Message> {
    if let Err(e) = r {
        if let Some(t) = files.devices_state.apps.opening.remove(&id) {
            files.toasts.dismiss(t);
        }
        say_danger(files, e);
    }
    Task::none()
}

/// eep said the app could not start.
pub fn on_eep_open(files: &mut Files, payload: &serde_json::Value) -> Task<Message> {
    let Some(id) = payload["id"].as_u64() else {
        return Task::none();
    };
    let Some(shown) = files.devices_state.apps.opening.remove(&id) else {
        return Task::none();
    };
    files.toasts.dismiss(shown);
    if let Some(e) = payload["error"].as_str() {
        say_danger(files, e.to_string());
    }
    Task::none()
}

/// `eep add <file>` in the background; `eep-add {id, …}` says how it ended.
pub fn eep_add(id: u64, path: PathBuf, program: Option<String>) -> Task<Message> {
    ewe::desktop::blocking(move || {
        ewe_files_core::apps::add(&path, program.as_deref(), move |r| {
            events::emit(
                "eep-add",
                serde_json::json!({
                    "id": id, "ok": r.ok, "error": r.error, "card": r.card, "appId": r.app_id,
                    "name": r.name, "choose": r.choose, "packages": r.packages,
                    "trashed": r.trashed, "declined": r.declined,
                }),
            );
        })
    })
    .map(move |r| Message::Devices(Msg::AddStarted(id, r)))
}

/// Install now: a card in Applications that eep has not fetched (or could not),
/// an AppImage dropped there.
pub fn install_now(files: &mut Files, path: PathBuf, name: String) -> Task<Message> {
    let id = files.devices_state.apps.next_id();
    files.devices_state.apps.background.insert(id, name.clone());
    say(files, tr!("files-installing-name", name = name));
    eep_add(id, path, None)
}

/// What `eep-add` said, read from its event.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Added {
    pub id: u64,
    pub ok: bool,
    pub error: Option<String>,
    pub card: Option<PathBuf>,
    pub name: Option<String>,
    pub choose: Vec<String>,
    pub packages: Vec<String>,
    pub declined: bool,
}

impl Added {
    pub fn from_payload(v: &serde_json::Value) -> Option<Added> {
        let texts = |k: &str| -> Vec<String> {
            v[k].as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        Some(Added {
            id: v["id"].as_u64()?,
            ok: v["ok"] == true,
            error: v["error"].as_str().map(String::from),
            card: v["card"].as_str().map(PathBuf::from),
            name: v["name"].as_str().map(String::from),
            choose: texts("choose"),
            packages: texts("packages"),
            declined: v["declined"] == true,
        })
    }
}

/// `eep add` could not start: whoever waited for it hears why.
pub fn add_started(files: &mut Files, id: u64, r: Result<(), String>) -> Task<Message> {
    let Err(e) = r else {
        return Task::none();
    };
    let apps = &mut files.devices_state.apps;
    if apps.background.remove(&id).is_some() {
        say_danger(files, e);
        return Task::none();
    }
    if let Some((_, _, shown)) = apps.making.remove(&id) {
        files.toasts.dismiss(shown);
        say_danger(files, e);
        return Task::none();
    }
    super::install::add_failed(files, id, e)
}

/// `eep-add`: an install started here in the background ended, or Make an app.
/// (An Install view's own request is the view's: `install::on_added`.)
pub fn on_added(files: &mut Files, r: Added) -> Task<Message> {
    if let Some(name) = files.devices_state.apps.background.remove(&r.id) {
        if r.ok {
            let mut t = toast(tr!("files-installed-name", name = name.clone())).success();
            if let Some(card) = r.card {
                t = t.action(
                    tr!("files-open"),
                    Message::Devices(Msg::StartApp(card, name)),
                );
            }
            files.toasts.push(t);
        } else if let Some(e) = r.error.filter(|e| !e.starts_with("stopped")) {
            // a card that left Applications stopped its install: nothing went wrong
            say_danger(files, format!("{name}: {e}"));
        }
        return Task::none();
    }
    if let Some((archive, name, shown)) = files.devices_state.apps.making.remove(&r.id) {
        files.toasts.dismiss(shown);
        return made(files, archive, name, r);
    }
    super::install::on_added(files, r)
}

/// Make an app (eep 0.6): eep finds the app inside an archive and installs it —
/// an administrator's password on the way for most — and the archive goes to the
/// Trash. `program` is the one the person chose when eep found several.
pub fn make_app(
    files: &mut Files,
    path: PathBuf,
    program: Option<String>,
    known: Option<String>,
) -> Task<Message> {
    let name = known.unwrap_or_else(|| {
        let file = base_name(&path);
        archive_stem(&file).map(str::to_string).unwrap_or(file)
    });
    if files
        .devices_state
        .apps
        .making
        .values()
        .any(|(p, ..)| *p == path)
    {
        say(files, tr!("files-already-making", name = name));
        return Task::none();
    }
    let id = files.devices_state.apps.next_id();
    // until eep answers: the password dialog and a large archive both take a while
    let shown = files
        .toasts
        .push(toast(tr!("files-making", name = name.clone())).busy());
    files
        .devices_state
        .apps
        .making
        .insert(id, (path.clone(), name, shown));
    eep_add(id, path, program)
}

/// eep answered Make an app.
fn made(files: &mut Files, archive: PathBuf, known: String, r: Added) -> Task<Message> {
    let name = r.name.clone().unwrap_or(known);
    if r.ok {
        // the archive went to the Trash, the app is in Applications
        let mut t = toast(tr!("files-in-applications", name = name.clone())).success();
        if let Some(card) = r.card {
            t = t.action(
                tr!("files-open"),
                Message::Devices(Msg::StartApp(card, name)),
            );
        }
        files.toasts.push(t);
        return reload_all(files);
    }
    if !r.choose.is_empty() {
        let program = DevicesDialog::Program(Program {
            archive,
            name: name.clone(),
            programs: r.choose,
            chosen: 0,
        });
        // never over a dialog the person is busy in
        if files.dialog.is_none() {
            files.show_dialog(Dialog::Devices(program), None);
        } else {
            files
                .toasts
                .push(toast(tr!("files-more-programs", name = name)).action(
                    tr!("files-choose"),
                    Message::Dialog(DialogMsg::Open(Dialog::Devices(program))),
                ));
        }
        return Task::none();
    }
    // a closed password dialog: they said no, nothing went wrong
    if !r.declined {
        let mut t = toast(
            r.error
                .unwrap_or_else(|| tr!("files-not-an-app", name = name)),
        )
        .danger();
        if !r.packages.is_empty() {
            // packages to install first: a sentence to read and act on
            t = t.timeout(std::time::Duration::from_secs(12)); // ewe-lint: allow (App.tsx: duration 12000)
        }
        files.toasts.push(t);
    }
    Task::none()
}

/// Every pane lists its folder again (an app was made, apps were removed).
pub fn reload_all(files: &mut Files) -> Task<Message> {
    let Files {
        panes, prefs, home, ..
    } = files;
    Task::batch(panes.values_mut().map(|p| p.reload(prefs, home)))
}

/// The panes on Applications list it again.
fn reload_apps(files: &mut Files) -> Vec<Task<Message>> {
    let Some(dir) = apps_dir(files).map(Path::to_path_buf) else {
        return Vec::new();
    };
    let Files {
        panes, prefs, home, ..
    } = files;
    panes
        .values_mut()
        .filter(|p| p.path == dir)
        .map(|p| p.reload(prefs, home))
        .collect()
}

/// `eep-activity` (or the first read). When the set of apps eep works on changes,
/// the Applications panes are listed again before the tiles follow: a card that
/// became its app's folder must not show its last moment as a card ("Waiting…").
pub fn on_activity(files: &mut Files, list: Vec<Activity>, initial: bool) -> Task<Message> {
    let apps = &mut files.devices_state.apps;
    if initial && apps.heard {
        // an answer that comes after an event is older than the event
        return Task::none();
    }
    apps.heard |= !initial;
    let before = std::mem::replace(&mut apps.activity, list.clone());
    let follow = super::install::on_activity(files, &before);
    let mut key: Vec<String> = list
        .iter()
        .map(|a| format!("{}{}", a.id, if a.state == "failed" { "!" } else { "" }))
        .collect();
    key.sort();
    let key = key.join(" ");
    let apps = &mut files.devices_state.apps;
    if key == apps.live_key {
        apps.tiles = list;
        return follow;
    }
    apps.live_key = key;
    let reloads = reload_apps(files);
    if reloads.is_empty() {
        files.devices_state.apps.tiles = list;
        return follow;
    }
    Task::batch([
        follow,
        Task::batch(reloads).chain(Task::done(Message::Devices(Msg::TilesFollow))),
    ])
}

/// The Applications panes are listed again: the tiles take eep's activity now.
pub fn tiles_follow(files: &mut Files) {
    let apps = &mut files.devices_state.apps;
    apps.tiles = apps.activity.clone();
}

/// What taking apps out of Applications is called (`removal` in App.tsx): an app
/// still installing is cancelled, a found app is only hidden, an eep app removed.
fn removal_verb(files: &Files, rows: &[Row]) -> &'static str {
    let pending = rows
        .iter()
        .all(|r| app_state(files, r).is_some_and(|s| s.standing != Standing::Updating));
    if pending {
        "files-cancelled-installing"
    } else if rows
        .iter()
        .all(|r| r.app.as_ref().is_some_and(|a| a.system))
    {
        "files-hid"
    } else {
        "files-removed-verb"
    }
}

/// Remove app / Hide app / Cancel install, and Delete or Move to Trash on apps:
/// an installed app's folder is root's, `eep remove <id>…` takes the apps (eep
/// asks for the password; a closed password dialog says nothing); a card file
/// goes to the Trash (a found app's card hides its app, a pending one stops its
/// download).
pub fn remove_apps(files: &mut Files, paths: Vec<PathBuf>) -> Task<Message> {
    let rows: Vec<Row> = paths
        .iter()
        .filter_map(|p| row_at(files, p).cloned())
        .collect();
    let mut ids: Vec<String> = Vec::new();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut cards: Vec<Row> = Vec::new();
    for r in rows {
        match r.app.as_ref() {
            Some(a) if a.bundle => {
                if !ids.contains(&a.id) {
                    ids.push(a.id.clone());
                    names.insert(a.id.clone(), r.display.clone());
                }
            }
            _ => cards.push(r),
        }
    }
    let mut tasks = Vec::new();
    if !ids.is_empty() {
        let text = if ids.len() == 1 {
            tr!("files-removing-one", name = names[&ids[0]].clone())
        } else {
            tr!("files-removing-many", count = ids.len())
        };
        let shown = files.toasts.push(toast(text).busy());
        files.devices_state.apps.removing = Some(shown);
        let ask = ids.clone();
        tasks.push(
            ewe::desktop::blocking(move || ewe_files_core::apps::remove(&ask))
                .map(move |r| Message::Devices(Msg::Removed(names.clone(), r))),
        );
    }
    if !cards.is_empty() {
        let what: Vec<PathBuf> = cards.iter().map(|r| r.path.clone()).collect();
        // through the operations' journal (Undo, the one toast) when a pane
        // shows the cards; a card no pane shows goes straight
        match pane_showing(files, &what[0]) {
            Some(pane) => tasks.push(crate::view::ops::trash_in(files, pane, what)),
            None => {
                let verb = removal_verb(files, &cards);
                let first = cards[0].display.clone();
                let n = cards.len();
                tasks.push(
                    ewe::desktop::blocking(move || trash_cards(&what)).map(move |r| {
                        Message::Devices(Msg::CardsTrashed {
                            verb,
                            first: first.clone(),
                            n,
                            result: r,
                        })
                    }),
                );
            }
        }
    }
    Task::batch(tasks)
}

/// A pane that lists `path` (its row is there): the one its trash job forgets
/// the row from.
pub fn pane_showing(files: &Files, path: &Path) -> Option<crate::model::PaneId> {
    files
        .panes
        .iter()
        .find(|(_, p)| p.rows.iter().any(|r| r.path == path))
        .map(|(id, _)| *id)
}

/// Cards to the Trash (off the UI thread).
pub fn trash_cards(paths: &[PathBuf]) -> Result<(), String> {
    let env = ewe_files_core::trash::TrashEnv::system(&ewe_app_core::xdg::data_home());
    let now = chrono::Local::now().naive_local();
    for p in paths {
        ewe_files_core::trash::trash(&env, p, now)
            .map_err(|e| ewe_files_core::fs::error_message(&e))?;
    }
    Ok(())
}

/// `eep remove` answered.
pub fn removed(
    files: &mut Files,
    names: HashMap<String, String>,
    r: Result<ewe_files_core::apps::Removed, String>,
) -> Task<Message> {
    if let Some(shown) = files.devices_state.apps.removing.take() {
        files.toasts.dismiss(shown);
    }
    let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_string());
    match r {
        Err(e) => say_danger(files, e),
        Ok(r) if !r.ok => {
            if !r.declined {
                say_danger(
                    files,
                    sentence(&r.error.unwrap_or_else(|| tr!("files-app-not-removed"))),
                );
            }
        }
        Ok(r) => {
            for k in &r.kept {
                say_danger(
                    files,
                    tr!("files-not-removed", name = name(&k.id), why = k.why.clone()),
                );
            }
            match r.removed.len() {
                0 => {}
                1 => {
                    files.toasts.push(
                        toast(tr!("files-removed-one", name = name(&r.removed[0]))).success(),
                    );
                }
                n => {
                    files
                        .toasts
                        .push(toast(tr!("files-removed-many", count = n)).success());
                }
            }
        }
    }
    Task::batch(reload_apps(files))
}

/// Cards went to the Trash (Hide app, Cancel install, Remove app).
pub fn cards_trashed(
    files: &mut Files,
    verb: &'static str,
    first: String,
    n: usize,
    r: Result<(), String>,
) -> Task<Message> {
    match r {
        Err(e) => say_danger(files, e),
        Ok(()) => {
            let text = if n == 1 {
                tr!(verb, name = first)
            } else {
                tr!(&format!("{verb}-many"), count = n)
            };
            files.toasts.push(toast(text).success());
        }
    }
    Task::batch(reload_apps(files))
}

/// Get apps…: Komble, where apps come from.
pub fn get_apps() -> Task<Message> {
    ewe::desktop::blocking(ewe_files_core::misc::open_komble)
        .map(|r| Message::Devices(Msg::Komble(r)))
}

// ---------------------------------------------------------------------------
// The program dialog (Make an app: eep found several programs)
// ---------------------------------------------------------------------------

/// "Which one starts <name>?" (`ProgramDialog`): the programs eep found, as rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub archive: PathBuf,
    pub name: String,
    pub programs: Vec<String>,
    pub chosen: usize,
}

/// The program dialog's card: the design system's app rows (the `app-window`
/// glyph, the path, the chosen one `accent-subtle` with a check), ↑ ↓ choose,
/// Enter or a double click takes one.
pub fn program_dialog<'a>(p: &'a Program) -> ewe::widget::Dialog<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut rows = column![].spacing(s.space_xxs).width(Length::Fill);
    for (i, prog) in p.programs.iter().enumerate() {
        let on = i == p.chosen;
        let mut name = ellipsis(prog.clone())
            .style(Type::Body)
            .class(ewe::theme::Text::Primary)
            .width(Length::Fill);
        if on {
            name = name.font(ewe::font::sans(ewe::iced::font::Weight::Medium));
        }
        let mut line = ewe::widget::row![
            container(
                icon("app-window")
                    .size(IconSize::Lg)
                    .class(ewe::theme::Text::Secondary)
            )
            .center(s.icon_xl),
            name
        ]
        .spacing(s.space_s + s.space_xs)
        .height(Length::Fill)
        .align_y(Alignment::Center);
        if on {
            line = line.push(
                icon("check")
                    .size(IconSize::Md)
                    .class(ewe::theme::Text::Accent),
            );
        }
        let row = ewe::iced::widget::button(line)
            .class(crate::style::app_row(on))
            .height(s.control_2xl)
            .width(Length::Fill)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: s.space_s,
                right: s.space_s,
            })
            .on_press(Message::Devices(Msg::ProgramPick(i)));
        rows = rows.push(
            ewe::iced::widget::mouse_area(row)
                .on_double_click(Message::Devices(Msg::ProgramTakeAt(i))),
        );
    }
    ewe::widget::dialog(tr!("files-which-starts", name = p.name.clone()))
        .description(tr!(
            "files-more-than-one-program",
            archive = base_name(&p.archive)
        ))
        .push(rows)
        .secondary_action(tr!("files-cancel"), Message::Devices(Msg::ProgramClose))
        .primary_action_maybe(
            tr!("files-make-the-app"),
            p.programs
                .get(p.chosen)
                .map(|_| Message::Devices(Msg::ProgramTake)),
        )
        .close_button(true)
        .on_close(Message::Devices(Msg::ProgramClose))
}

/// The panes looking inside `dir` (a device that is going away).
pub fn panes_inside(files: &Files, dir: &Path) -> Vec<crate::model::PaneId> {
    let mut ids: Vec<_> = files
        .panes
        .values()
        .filter(|p| p.path.starts_with(dir))
        .map(|p| p.id)
        .collect();
    ids.sort();
    ids
}

/// Go Home in every pane inside `dir` (a device that went away).
pub fn panes_home(files: &mut Files, dir: &Path) -> Task<Message> {
    let home = files.home.clone();
    Task::batch(
        panes_inside(files, dir)
            .into_iter()
            .map(|id| Task::done(Message::Pane(id, PaneMsg::Go(home.clone())))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(state: &str, done: u64, total: u64) -> Activity {
        serde_json::from_value(serde_json::json!({
            "id": "x", "name": "X", "what": "install", "state": state,
            "done": done, "total": total, "download": 1000,
        }))
        .unwrap()
    }

    #[test]
    fn an_app_stands_as_eep_says() {
        assert_eq!(app_standing(true, None), Standing::Ready);
        assert_eq!(
            app_standing(true, Some(&act("downloading", 1, 2))),
            Standing::Updating
        );
        assert_eq!(
            app_standing(true, Some(&act("failed", 0, 0))),
            Standing::Ready
        );
        assert_eq!(app_standing(false, None), Standing::Waiting);
        assert_eq!(
            app_standing(false, Some(&act("downloading", 43, 100))),
            Standing::Installing
        );
        assert_eq!(
            app_standing(false, Some(&act("finishing", 0, 0))),
            Standing::Finishing
        );
        assert_eq!(
            app_standing(false, Some(&act("failed", 0, 0))),
            Standing::Failed
        );
    }

    #[test]
    fn how_far_and_in_words() {
        crate::i18n();
        assert_eq!(fraction(Some(&act("downloading", 43, 100))), Some(0.43));
        assert_eq!(fraction(Some(&act("downloading", 0, 0))), None);
        assert_eq!(fraction(Some(&act("waiting", 5, 10))), None);
        assert_eq!(fraction(Some(&act("finishing", 0, 0))), None);
        assert_eq!(fraction(Some(&act("finishing", 1, 10))), Some(1.0));
        let a = act("downloading", 43, 100);
        assert_eq!(
            standing_label(Standing::Installing, Some(&a)),
            "Installing 43%"
        );
        assert_eq!(standing_label(Standing::Installing, None), "Installing…");
        assert_eq!(standing_label(Standing::Failed, None), "Not installed");
        assert_eq!(activity_bytes(Some(&a)), Some((430, 1000)));
        assert_eq!(sentence("it was not installed"), "It was not installed");
    }

    #[test]
    fn app_archives_and_their_names() {
        assert_eq!(archive_stem("Antigravity.tar.gz"), Some("Antigravity"));
        assert_eq!(archive_stem("x.TGZ"), Some("x"));
        assert_eq!(archive_stem("tool.zip"), Some("tool"));
        assert_eq!(archive_stem("a.gz"), None);
        assert_eq!(archive_stem(".zip"), None);
        assert_eq!(archive_stem("a.7z"), None);
        assert!(is_appimage("Obsidian-1.8.AppImage"));
    }

    #[test]
    fn grey_keeps_alpha() {
        assert_eq!(grayscale(&[255, 0, 0, 128]), vec![54, 54, 54, 128]);
    }

    fn card_row(path: &str, mtime: i64) -> Row {
        let mut r = Row::demo(path, false, 10, mtime);
        r.app = Some(ewe_app_core::eep::AppCard {
            name: "GIMP".into(),
            id: "gimp".into(),
            version: String::new(),
            kind: String::new(),
            icon: true,
            system: false,
            from: String::new(),
            ready: true,
            bundle: false,
        });
        r
    }

    /// Two panes that disagree about a card's mtime (one listed before the card
    /// changed, one after) took the one icon slot from each other on every
    /// frame: forget, ask, decode, forever. Each stamp is asked for once and
    /// kept; once both are in, nothing is asked again.
    #[test]
    fn two_panes_at_two_stamps_of_a_card_ask_once_each() {
        use crate::model::{PaneId, Prefs};
        use crate::services::devices::icon_asked;
        let path = "/Applications/icon-stamp-test/GIMP.eep";
        let (old, new) = (card_row(path, 1_000), card_row(path, 2_000));
        let prefs = Prefs::default();
        let win = ewe::iced::window::Id::unique();
        let files = Files::new(prefs.clone(), PathBuf::from("/h"))
            .with_window(
                win,
                crate::model::Pane::demo(PaneId(1), "/Applications", vec![old.clone()], &prefs),
                ewe::iced::Size::new(1280.0, 720.0),
            )
            .with_split(
                win,
                crate::model::Pane::demo(PaneId(2), "/Applications", vec![new.clone()], &prefs),
            );
        let mut files = files;
        let (s_old, s_new) = ((1_000, false), (2_000, false));
        assert!(icon_of(&files, &old).is_none());
        assert!(icon_of(&files, &new).is_none());
        let p = PathBuf::from(path);
        assert!(
            icon_asked(&p, s_old) && icon_asked(&p, s_new),
            "one ask each"
        );
        // both answers land, in either order
        icon_loaded(&mut files, p.clone(), s_new, None);
        icon_loaded(&mut files, p.clone(), s_old, None);
        for _ in 0..3 {
            let _ = icon_of(&files, &old);
            let _ = icon_of(&files, &new);
        }
        assert!(
            !icon_asked(&p, s_old) && !icon_asked(&p, s_new),
            "asked again after both answered"
        );
        assert!(
            files
                .devices_state
                .apps
                .icons
                .contains_key(&(p.clone(), s_old))
        );
        assert!(files.devices_state.apps.icons.contains_key(&(p, s_new)));
    }
}
