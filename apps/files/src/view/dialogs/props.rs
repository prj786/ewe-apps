//! Properties (`PropertiesDialog` in the old `dialogs.tsx`): About (the icon or
//! thumbnail, Size counted live through `props::folder_size` streaming
//! `size-progress`, Where, Type, Modified / Accessed / Changed, On), the
//! Permissions editor (`props::chmod`), and Open with (the type's apps as app
//! rows, "Always use this app"). Several paths: the combined form (the size).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ewe::iced::Task;
use ewe::iced::widget::Id;
use ewe::prelude::*;
use ewe::selection::{Pick, Selection};
use ewe::tr;
use ewe::widget::{
    Dialog as DialogCard, Segment, button, column, container, dialog, image, row, segmented, space,
    switch, text,
};
use ewe_files_core::props::Stat;

use super::grid::key_grid;
use super::open_with::{self, AppRow};
use super::{Mime, Msg as DialogMsg, Shared};
use crate::app::{Files, Message};
use crate::model::format::{base_name, format_bytes, format_date_time};
use crate::model::{FileKind, Row};
use crate::services::{events, glib};
use crate::style;

/// The card's sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    About,
    Permissions,
    OpenWith,
}

/// How far the size count is (`size-progress`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counted {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    pub done: bool,
}

/// The Properties card's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Props {
    pub paths: Vec<PathBuf>,
    pub section: Section,
    pub stat: Option<Result<Shared<Stat>, String>>,
    pub mime: Option<Mime>,
    pub apps: Option<Vec<AppRow>>,
    /// The row chosen in the Open with section (none: the default).
    pub chosen: Option<usize>,
    pub selection: Selection,
    pub counted: Option<Counted>,
    /// The size count's id (its `size-progress` events) and its stop flag.
    pub size_id: u64,
    pub stop: Shared<AtomicBool>,
}

static NEXT_SIZE: AtomicU64 = AtomicU64::new(1);

impl Props {
    pub fn new(paths: Vec<PathBuf>) -> Props {
        Props {
            paths,
            section: Section::About,
            stat: None,
            mime: None,
            apps: None,
            chosen: None,
            selection: Selection::single(),
            counted: None,
            size_id: NEXT_SIZE.fetch_add(1, Ordering::Relaxed),
            stop: Shared(Arc::new(AtomicBool::new(false))),
        }
    }

    fn many(&self) -> bool {
        self.paths.len() > 1
    }

    fn default_app(&self) -> Option<&AppRow> {
        self.apps.iter().flatten().find(|a| a.default)
    }
}

/// What the Properties card does.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Section(Section),
    Stat(Result<Shared<Stat>, String>),
    Mime(Mime),
    Apps(Vec<AppRow>),
    /// `size-progress` of this card's count.
    Counted(u64, Counted),
    /// One of the owner / group / others triplets changed (0, 1, 2).
    Triplet(usize, u32),
    Chmoded(Result<(), String>),
    Pick(Pick),
    /// A double click or Enter on an app row: it is the chosen one (the old
    /// rows took nothing here; "Always use this app" makes it the default).
    Choose(usize),
    /// "Always use this app".
    SetDefault,
    DefaultSet(Result<String, String>),
    /// The size count ended (the task, not the event).
    SizeDone,
}

fn to(m: Msg) -> Message {
    Message::Dialog(DialogMsg::Props(m))
}

/// Start the asking: stat, type (then apps), the size count.
pub fn start(p: &Props) -> Task<Message> {
    let mut tasks = Vec::new();
    if let Some(first) = p.paths.first().cloned() {
        let f = first.clone();
        tasks.push(stat_task(f));
        tasks.push(
            glib::call(move || ewe_app_core::mime::content_type(&first))
                .map(|m| to(Msg::Mime(m.map(Mime::from).unwrap_or_default()))),
        );
    }
    let (id, paths, stop) = (p.size_id, p.paths.clone(), p.stop.0.clone());
    tasks.push(
        ewe::desktop::blocking(move || {
            ewe_files_core::props::folder_size(id, paths, events::emitter(), stop)
        })
        .map(|()| to(Msg::SizeDone)),
    );
    Task::batch(tasks)
}

fn stat_task(path: PathBuf) -> Task<Message> {
    ewe::desktop::blocking(move || {
        ewe_files_core::props::stat(&path)
            .map(|s| Shared(Arc::new(s)))
            .map_err(|e| ewe_files_core::fs::error_message(&e))
    })
    .map(|r| to(Msg::Stat(r)))
}

/// A `size-progress` event: its id and counts.
pub fn counted(payload: &serde_json::Value) -> Option<(u64, Counted)> {
    let n = |k: &str| payload[k].as_u64().unwrap_or(0);
    Some((
        payload["id"].as_u64()?,
        Counted {
            bytes: n("bytes"),
            files: n("files"),
            dirs: n("dirs"),
            done: payload["done"].as_bool().unwrap_or(false),
        },
    ))
}

/// The triplet of `mode` for owner (0), group (1), others (2).
pub fn triplet(mode: u32, i: usize) -> u32 {
    (mode >> (6 - 3 * i)) & 7
}

/// `mode` with triplet `i` set to `v` (the special bits kept: `modeFromTriplets`).
pub fn with_triplet(mode: u32, i: usize, v: u32) -> u32 {
    let shift = 6 - 3 * i;
    (mode & 0o7777 & !(7 << shift)) | ((v & 7) << shift)
}

pub fn update(files: &mut Files, msg: Msg) -> Task<Message> {
    let scale = files.thumb_scale();
    let Some(super::Dialog::Properties(p)) = files.dialog.as_mut() else {
        return Task::none();
    };
    match msg {
        Msg::Section(s) => {
            p.section = s;
            if s == Section::OpenWith {
                p.selection.select_only(p.chosen.unwrap_or(0));
                return ewe::focus::to(apps_id());
            }
            Task::none()
        }
        Msg::Stat(r) => {
            p.stat = Some(r);
            Task::none()
        }
        Msg::Mime(m) => {
            let ct = m.content_type.clone();
            p.mime = Some(m);
            open_with::apps_for(ct, scale).map(|a| to(Msg::Apps(a)))
        }
        Msg::Apps(a) => {
            p.apps = Some(a);
            Task::none()
        }
        Msg::Counted(id, c) => {
            if id == p.size_id {
                p.counted = Some(c);
            }
            Task::none()
        }
        Msg::Triplet(i, v) => {
            let Some(Ok(s)) = &p.stat else {
                return Task::none();
            };
            let path = PathBuf::from(&s.0.path);
            let mode = with_triplet(s.0.mode, i, v);
            ewe::desktop::blocking(move || {
                ewe_files_core::props::chmod(&path, mode)
                    .map_err(|e| ewe_files_core::fs::error_message(&e))
            })
            .map(|r| to(Msg::Chmoded(r)))
        }
        Msg::Chmoded(r) => match (r, p.paths.first().cloned()) {
            (Ok(()), Some(first)) => stat_task(first),
            (Err(e), _) => {
                files.toasts.push(ewe::widget::toast(e).danger());
                Task::none()
            }
            _ => Task::none(),
        },
        Msg::Pick(pick) => {
            p.selection.apply(pick);
            p.chosen = p.selection.only();
            Task::none()
        }
        Msg::Choose(i) => {
            p.selection.select_only(i);
            p.chosen = Some(i);
            Task::none()
        }
        Msg::SetDefault => {
            let (Some(i), Some(m), Some(apps)) = (p.chosen, p.mime.clone(), p.apps.as_ref()) else {
                return Task::none();
            };
            let Some(app) = apps.get(i).cloned() else {
                return Task::none();
            };
            glib::try_call(move || {
                ewe_app_core::mime::set_default(&app.id, &m.content_type).map(|()| {
                    tr!(
                        "files-now-opens",
                        app = app.name.clone(),
                        kind = m.description.clone()
                    )
                })
            })
            .map(|r| to(Msg::DefaultSet(r)))
        }
        Msg::DefaultSet(r) => {
            let t = match r {
                Ok(text) => ewe::widget::toast(text).success(),
                Err(e) => ewe::widget::toast(e).danger(),
            };
            files.toasts.push(t);
            // the new default comes first next time it is asked
            match p.mime.as_ref().map(|m| m.content_type.clone()) {
                Some(ct) => open_with::apps_for(ct, scale).map(|a| to(Msg::Apps(a))),
                None => Task::none(),
            }
        }
        Msg::SizeDone => Task::none(),
    }
}

fn apps_id() -> Id {
    Id::new("fm-props-apps")
}

/// What the Size row says (`sizeText`).
fn size_text(p: &Props) -> String {
    if let Some(Ok(st)) = &p.stat
        && !st.0.dir
        && !p.many()
    {
        return format_bytes(st.0.size);
    }
    let Some(c) = p.counted else {
        return tr!("files-counting");
    };
    let mut parts = Vec::new();
    if c.files > 0 {
        parts.push(tr!("files-n-files", count = c.files));
    }
    if c.dirs > 0 {
        parts.push(tr!("files-n-folders", count = c.dirs));
    }
    let mut s = format_bytes(c.bytes);
    if !parts.is_empty() {
        s = format!("{s} ({})", parts.join(", "));
    }
    if !c.done {
        s.push('…');
    }
    s
}

/// A label of the grid (`dt`: `text-muted`, 12px).
fn dt<'a>(label: String) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    text(label)
        .size(s.font_s)
        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
            s.line_md.into(),
        ))
        .class(ewe::theme::Text::Muted)
        .into()
}

/// A value of the grid (`dd`: 12px, wraps anywhere).
fn dd<'a>(value: String) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    text(value)
        .size(s.font_s)
        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
            s.line_md.into(),
        ))
        .class(ewe::theme::Text::Primary)
        .width(Length::Fill)
        .into()
}

/// A mono value (`.mono`: 12px, wraps anywhere).
fn dd_mono<'a>(value: String) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    mono(value)
        .size(s.font_s)
        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
            s.line_md.into(),
        ))
        .class(ewe::theme::Text::Primary)
        // `overflow-wrap: anywhere`, after the breaks words offer (`-`, `/`)
        .wrapping(ewe::iced::widget::text::Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}

fn grid<'a>(pairs: Vec<(Element<'a, Message>, Element<'a, Message>)>) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    key_grid(pairs, s.space_md, s.space_xs).into()
}

/// The row a pane lists for `path` when it is an app's card: Properties shows
/// the app as the tile does (its name, its own icon), not the card file.
fn app_row<'a>(files: &'a Files, path: &std::path::Path) -> Option<&'a Row> {
    files
        .panes
        .values()
        .flat_map(|p| p.rows.iter())
        .find(|r| r.app.is_some() && r.path == path)
}

/// The hero: an app's icon, the thumbnail of a picture or a video, else the kind's glyph
/// (`.props-icon`: 96 × 80, `icon-3xl`).
fn hero<'a>(files: &'a Files, st: &Stat) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    // `.props-icon { width: 96px; height: 80px }`
    const W: f32 = 96.0; // ewe-lint: allow
    const H: f32 = 80.0; // ewe-lint: allow
    // an app's card: its own icon, as its tile shows it
    if let Some(app) = app_row(files, std::path::Path::new(&st.path))
        .and_then(|r| crate::view::devices::tile_icon(files, r, W, H, s.icon_3xl))
    {
        return container(container(app).width(W).height(H))
            .center_x(Length::Fill)
            .padding(Padding::from([s.space_s, 0.0]))
            .into();
    }
    let row = Row::demo(&st.path, st.dir, st.size, st.modified);
    let inner: Element<'a, Message> = match crate::view::pane::thumb_state(files, &row, W as u32) {
        Some(state) if matches!(row.kind, FileKind::Image | FileKind::Video) => container(
            image(state)
                .width(W)
                .height(H)
                .fit(ewe::widget::Fit::Cover)
                .corner(ewe::widget::Corner::Square),
        )
        .class(style::thumb_frame(t.shape.primary))
        .into(),
        _ => {
            let picture = crate::view::pane::theme_picture(files, &row, s.icon_4xl);
            let glyph = || {
                let glyph = if st.dir { "folder" } else { "file" };
                let tone = style::kind_tone(row.kind, row.is_executable());
                icon(glyph).px(s.icon_3xl).class(tone).into()
            };
            container(picture.unwrap_or_else(glyph))
                .center(Length::Fill)
                .into()
        }
    };
    container(container(inner).width(W).height(H))
        .center_x(Length::Fill)
        .padding(Padding::from([s.space_s, 0.0]))
        .into()
}

/// A Permissions row (`PermissionRow`): the label, None / Read / Read and
/// write, and Can open (a folder) / Can run (a file).
fn perm_row<'a>(
    label: String,
    value: u32,
    dir: bool,
    enabled: bool,
    i: usize,
) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    // `.perm-row { grid-template-columns: 56px 1fr auto }`
    const LABEL: f32 = 56.0; // ewe-lint: allow
    let rw = if value & 6 != 0 {
        if value & 2 != 0 { 6 } else { 4 }
    } else {
        0
    };
    let x = value & 1 != 0;
    let mut seg = segmented(
        [
            Segment::new(0u32, tr!("files-perm-none")),
            Segment::new(4u32, tr!("files-perm-read")),
            Segment::new(6u32, tr!("files-perm-read-write")),
        ],
        rw,
    )
    .size(ControlSize::Sm);
    if enabled {
        seg = seg.on_change(move |v| to(Msg::Triplet(i, v | u32::from(x))));
    }
    let x_label = if dir {
        tr!("files-can-open")
    } else {
        tr!("files-can-run")
    };
    let flip = enabled.then(|| to(Msg::Triplet(i, (value & 6) | u32::from(!x))));
    let mut sw = switch(x);
    if enabled {
        sw = sw.on_toggle(move |on| to(Msg::Triplet(i, (value & 6) | u32::from(on))));
    }
    // `.perm-x`: the words in `text-secondary`, and they toggle too
    let words = ewe::iced::widget::mouse_area(
        text(x_label)
            .size(s.font_s)
            .class(ewe::theme::Text::Secondary),
    );
    let words = match flip {
        Some(m) => words.on_press(m),
        None => words,
    };
    row![
        text(label)
            .size(s.font_s)
            .class(ewe::theme::Text::Secondary)
            .width(LABEL),
        container(seg).width(Length::Fill),
        row![sw, words]
            .spacing(s.space_xs)
            .align_y(Alignment::Center),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center)
    .into()
}

/// The card.
pub fn view<'a>(files: &'a Files, p: &'a Props) -> DialogCard<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let many = p.many();
    let first = p.paths.first().cloned().unwrap_or_default();
    let title = if many {
        tr!("files-n-items", count = p.paths.len())
    } else {
        match (app_row(files, &first), &p.stat) {
            (Some(r), _) => r.app.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            (None, Some(Ok(st))) => st.0.name.clone(),
            _ => base_name(&first),
        }
    };
    let mut body = column![].spacing(s.space_s).width(Length::Fill);
    let is_file = matches!(&p.stat, Some(Ok(st)) if !st.0.dir);
    if !many {
        let mut segs = vec![
            Segment::new(Section::About, tr!("files-about")),
            Segment::new(Section::Permissions, tr!("files-permissions")),
        ];
        if is_file {
            segs.push(Segment::new(Section::OpenWith, tr!("files-open-with-tab")));
        }
        // one well, split equally (the kit's segmented in its own full-width
        // well read as two outlines, the choices ending half way)
        body = body.push(
            segmented(segs, p.section)
                .on_change(|v| to(Msg::Section(v)))
                .block(true),
        );
    }
    match &p.stat {
        Some(Ok(st)) => {
            let st = &st.0;
            let section = if many { Section::About } else { p.section };
            match section {
                Section::About => {
                    let mut col = column![].spacing(s.space_s).width(Length::Fill);
                    if !many {
                        col = col.push(hero(files, st));
                    }
                    let mut pairs = vec![(dt(tr!("files-size")), dd(size_text(p)))];
                    if !many {
                        let where_ = std::path::Path::new(&st.path)
                            .parent()
                            .map(|d| d.to_string_lossy().into_owned())
                            .filter(|d| !d.is_empty())
                            .unwrap_or_else(|| "/".into());
                        pairs.push((dt(tr!("files-where")), dd_mono(where_)));
                        if let Some(l) = &st.link {
                            pairs.push((dt(tr!("files-link-to")), dd_mono(l.clone())));
                        }
                        let (desc, ct) = match &p.mime {
                            Some(m) => (m.description.clone(), m.content_type.clone()),
                            None => ("…".to_string(), String::new()),
                        };
                        pairs.push((
                            dt(tr!("files-type")),
                            row![
                                text(format!("{desc} "))
                                    .size(s.font_s)
                                    .class(ewe::theme::Text::Primary),
                                text(format!("({ct})"))
                                    .size(s.font_s)
                                    .class(ewe::theme::Text::Muted),
                            ]
                            .width(Length::Fill)
                            .into(),
                        ));
                        pairs.push((dt(tr!("files-modified")), dd(format_date_time(st.modified))));
                        pairs.push((dt(tr!("files-accessed")), dd(format_date_time(st.accessed))));
                        pairs.push((dt(tr!("files-changed")), dd(format_date_time(st.changed))));
                        let mut on = row![
                            mono(st.mount.clone())
                                .size(s.font_s)
                                .class(ewe::theme::Text::Primary)
                        ]
                        .align_y(Alignment::Center);
                        if let (Some(free), Some(total)) = (st.free, st.total) {
                            on = on.push(
                                text(tr!(
                                    "files-free-of",
                                    free = format_bytes(free),
                                    total = format_bytes(total)
                                ))
                                .size(s.font_s)
                                .class(ewe::theme::Text::Muted),
                            );
                        }
                        pairs.push((dt(tr!("files-on")), on.into()));
                    }
                    body = body.push(col.push(grid(pairs)));
                }
                Section::Permissions => {
                    let mode = format!(
                        "{} ({:03o})",
                        ewe_files_core::props::mode_text(st.mode),
                        st.mode & 0o7777
                    );
                    let mut col = column![grid(vec![
                        (dt(tr!("files-owner")), dd(st.owner.clone())),
                        (dt(tr!("files-group")), dd(st.group.clone())),
                        (dt(tr!("files-mode")), dd_mono(mode)),
                    ])]
                    .spacing(s.space_s)
                    .width(Length::Fill);
                    for (i, label) in [tr!("files-owner"), tr!("files-group"), tr!("files-others")]
                        .into_iter()
                        .enumerate()
                    {
                        col = col.push(perm_row(label, triplet(st.mode, i), st.dir, st.mine, i));
                    }
                    if !st.mine {
                        col = col.push(super::muted(tr!("files-only-owner")));
                    }
                    body = body.push(col);
                }
                Section::OpenWith => {
                    let desc = p
                        .mime
                        .as_ref()
                        .map(|m| m.description.clone())
                        .unwrap_or_default();
                    let lead = match p.default_app() {
                        Some(a) => tr!("files-type-opens-with", kind = desc, app = a.name.clone()),
                        None => tr!("files-type-opens-with-none", kind = desc),
                    };
                    let mut col = column![super::muted(lead)]
                        .spacing(s.space_s)
                        .width(Length::Fill);
                    let apps: Vec<&AppRow> = p.apps.iter().flatten().collect();
                    if apps.is_empty() {
                        if p.apps.is_some() {
                            col = col.push(super::muted(tr!("files-no-app-says")));
                        }
                    } else {
                        col = col.push(open_with::app_rows(
                            apps,
                            &p.selection,
                            apps_id(),
                            |pick| to(Msg::Pick(pick)),
                            |i| to(Msg::Choose(i)),
                        ));
                    }
                    let default_index = p.apps.iter().flatten().position(|a| a.default);
                    let can = p.chosen.is_some() && p.chosen != default_index;
                    col = col.push(
                        button(tr!("files-always-use-app"))
                            .on_press_maybe(can.then(|| to(Msg::SetDefault))),
                    );
                    body = body.push(col);
                }
            }
        }
        Some(Err(e)) => {
            body = body.push(super::muted(e.clone()));
        }
        None => {
            body = body.push(space().height(s.control_md));
        }
    }
    let mut card = dialog(title)
        .push(body)
        .close_button(true)
        .on_close(Message::Dialog(DialogMsg::Close))
        .primary_action(tr!("files-done"), Message::Dialog(DialogMsg::Close));
    if !many && let Some(m) = &p.mime {
        card = card.description(m.description.clone());
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triplets_read_and_write_like_the_old_helpers() {
        assert_eq!(triplet(0o754, 0), 7);
        assert_eq!(triplet(0o754, 1), 5);
        assert_eq!(triplet(0o754, 2), 4);
        assert_eq!(with_triplet(0o754, 2, 0), 0o750);
        assert_eq!(with_triplet(0o4755, 1, 7), 0o4775, "the setuid bit stays");
        assert_eq!(with_triplet(0o100644, 0, 7), 0o744, "the file type bits go");
    }

    #[test]
    fn size_progress_events_are_read() {
        let v = serde_json::json!({"id": 7, "bytes": 4096, "files": 2, "dirs": 1, "done": true});
        assert_eq!(
            counted(&v),
            Some((
                7,
                Counted {
                    bytes: 4096,
                    files: 2,
                    dirs: 1,
                    done: true
                }
            ))
        );
        assert_eq!(counted(&serde_json::json!({})), None);
    }
}
