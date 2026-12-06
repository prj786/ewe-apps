//! The small dialogs of the old `dialogs.tsx`: Compress, the archive's own
//! card (listing, Extract here / Extract to…, Open with…), Extract to (the path
//! dialog), and Run (a program or an AppImage was opened).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ewe::iced::Task;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{
    Dialog as DialogCard, Segment, button, column, container, dialog, ellipsis, row, segmented,
    space, text, text_field,
};
use ewe_files_core::archive::ArchiveListing;

use super::{Dialog, Msg as DialogMsg, Shared};
use crate::app::{Files, Message};
use crate::model::PaneId;
use crate::model::format::{base_name, format_bytes, tilde_path};
use crate::style;

/// An archive format of Compress (`COMPRESS_FORMATS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarGz,
    TarZst,
    SevenZ,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Zip, Format::TarGz, Format::TarZst, Format::SevenZ];

    /// What `archive::compress` takes.
    pub fn id(self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::TarGz => "tar.gz",
            Format::TarZst => "tar.zst",
            Format::SevenZ => "7z",
        }
    }

    /// The hint under the choice.
    fn hint_id(self) -> &'static str {
        match self {
            Format::Zip => "files-zip-hint",
            Format::TarGz => "files-tar-gz-hint",
            Format::TarZst => "files-tar-zst-hint",
            Format::SevenZ => "files-7z-hint",
        }
    }
}

/// Compress's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Compress {
    pub paths: Vec<PathBuf>,
    pub pane: PaneId,
    pub name: String,
    pub format: Format,
}

impl Compress {
    pub fn new(paths: Vec<PathBuf>, pane: PaneId) -> Compress {
        let name = match paths.as_slice() {
            [one] => base_name(one),
            _ => tr!("files-archive-default"),
        };
        Compress {
            paths,
            pane,
            name,
            format: Format::Zip,
        }
    }
}

/// An archive's card.
#[derive(Debug, Clone, PartialEq)]
pub struct Archive {
    pub path: PathBuf,
    pub pane: PaneId,
    pub listing: Option<Result<Shared<ArchiveListing>, String>>,
    pub busy: bool,
}

/// Extract to: the folder to unpack into.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractTo {
    pub archive: PathBuf,
    pub pane: PaneId,
    pub value: String,
}

/// Run: a program or an AppImage was opened.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub path: PathBuf,
    /// The pane it was opened from ("Show the text" looks at it there).
    pub pane: Option<PaneId>,
}

/// What the small dialogs do.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Name(String),
    Format(Format),
    Create,
    Created(PaneId, Result<PathBuf, String>),
    Listed(PathBuf, Result<Shared<ArchiveListing>, String>),
    /// Extract here (the card's primary, a menu's item).
    ExtractHere(PathBuf, PaneId),
    /// Extract to… → the path dialog.
    ExtractToAsk,
    PathInput(String),
    PathSubmit,
    /// The unpacked folder (or the error); `chosen`: the place was typed.
    Extracted(PaneId, bool, Result<PathBuf, String>),
    /// The archive's "Open with…".
    ArchiveOpenWith,
    /// Run, or Run in a terminal.
    RunIt(bool),
    InstallWithKomble,
    ShowText,
    Ran(Result<Option<String>, String>),
}

fn to(m: Msg) -> Message {
    Message::Dialog(DialogMsg::Form(m))
}

/// A valid file name (`isFileName`).
pub fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.contains('/')
        && !name.contains('\0')
        && name != "."
        && name != ".."
}

/// List the archive (the answer fills its card).
pub fn list(path: PathBuf) -> Task<Message> {
    let p = path.clone();
    ewe::desktop::blocking(move || {
        ewe_files_core::archive::list(&p)
            .map(|l| Shared(Arc::new(l)))
            .map_err(|e| e.to_string())
    })
    .map(move |r| to(Msg::Listed(path.clone(), r)))
}

/// Unpack `archive` here (`dest` `None`) or into `dest`.
pub fn extract(
    files: &mut Files,
    archive: PathBuf,
    dest: Option<PathBuf>,
    pane: PaneId,
) -> Task<Message> {
    if let Some(Dialog::Archive(a)) = files.dialog.as_mut() {
        a.busy = true;
    }
    let chosen = dest.is_some();
    ewe::desktop::blocking(move || {
        match &dest {
            Some(d) => ewe_files_core::archive::extract_to(&archive, d),
            None => ewe_files_core::archive::extract_here(&archive),
        }
        .map_err(|e| e.to_string())
    })
    .map(move |r| to(Msg::Extracted(pane, chosen, r)))
}

pub fn update(files: &mut Files, core: &ewe::app::Core, msg: Msg) -> Task<Message> {
    use ewe::app::App as _;
    match msg {
        Msg::Name(n) => {
            if let Some(Dialog::Compress(c)) = files.dialog.as_mut() {
                c.name = n;
            }
            Task::none()
        }
        Msg::Format(f) => {
            if let Some(Dialog::Compress(c)) = files.dialog.as_mut() {
                c.format = f;
            }
            Task::none()
        }
        Msg::Create => {
            let Some(Dialog::Compress(c)) = files.dialog.as_ref() else {
                return Task::none();
            };
            let name = c.name.trim().to_string();
            if !is_file_name(&name) {
                return Task::none();
            }
            let (paths, format, pane) = (c.paths.clone(), c.format, c.pane);
            files.dialog = None;
            files
                .toasts
                .push(ewe::widget::toast(tr!("files-compressing")));
            ewe::desktop::blocking(move || {
                ewe_files_core::archive::compress(&paths, format.id(), Some(&name))
                    .map_err(|e| e.to_string())
            })
            .map(move |r| to(Msg::Created(pane, r)))
        }
        Msg::Created(pane, Ok(out)) => {
            files
                .toasts
                .push(ewe::widget::toast(tr!("files-created", name = base_name(&out))).success());
            reload_selecting(files, pane, out)
        }
        Msg::Created(_, Err(e)) | Msg::Extracted(_, _, Err(e)) | Msg::Ran(Err(e)) => {
            if let Some(Dialog::Archive(a)) = files.dialog.as_mut() {
                a.busy = false;
            }
            files.toasts.push(ewe::widget::toast(e).danger());
            Task::none()
        }
        Msg::Listed(path, r) => {
            if let Some(Dialog::Archive(a)) = files.dialog.as_mut()
                && a.path == path
            {
                a.listing = Some(r);
            }
            Task::none()
        }
        Msg::ExtractHere(path, pane) => extract(files, path, None, pane),
        Msg::ExtractToAsk => {
            let Some(Dialog::Archive(a)) = files.dialog.as_ref() else {
                return Task::none();
            };
            let d = Dialog::extract_to(files, a.path.clone(), a.pane);
            super::update(files, core, DialogMsg::Open(d))
        }
        Msg::PathInput(v) => {
            if let Some(Dialog::Path(p)) = files.dialog.as_mut() {
                p.value = v;
            }
            Task::none()
        }
        Msg::PathSubmit => {
            let Some(Dialog::Path(p)) = files.dialog.as_ref() else {
                return Task::none();
            };
            let v = p.value.trim();
            if v.is_empty() {
                return Task::none();
            }
            let dest = ewe_files_core::fs::expand(v, &files.home);
            let (archive, pane) = (p.archive.clone(), p.pane);
            extract(files, archive, Some(dest), pane)
        }
        Msg::Extracted(pane, chosen, Ok(out)) => {
            files.dialog = None;
            files
                .toasts
                .push(ewe::widget::toast(tr!("files-extracted", name = base_name(&out))).success());
            let Some(target) = files
                .panes
                .contains_key(&pane)
                .then_some(pane)
                .or_else(|| files.focused.and_then(|w| files.active_pane_of(w)))
            else {
                return Task::none();
            };
            let parent = out.parent().map(Path::to_path_buf);
            let here = files.panes.get(&target).map(|p| p.path.clone());
            if parent.is_some() && parent == here {
                reload_selecting(files, target, out)
            } else if chosen {
                let go = files.update(
                    core,
                    Message::Pane(
                        target,
                        crate::model::pane::Msg::Go(parent.unwrap_or_else(|| out.clone())),
                    ),
                );
                let select = files
                    .panes
                    .get_mut(&target)
                    .map(|p| p.select_paths(&[out]))
                    .unwrap_or_else(Task::none);
                Task::batch([go, select])
            } else {
                Task::none()
            }
        }
        Msg::ArchiveOpenWith => {
            let Some(Dialog::Archive(a)) = files.dialog.as_ref() else {
                return Task::none();
            };
            let d = Dialog::open_with(vec![a.path.clone()]);
            super::update(files, core, DialogMsg::Open(d))
        }
        Msg::RunIt(terminal) => {
            let Some(Dialog::Run(r)) = files.dialog.take() else {
                return Task::none();
            };
            ewe::desktop::blocking(move || {
                ewe_files_core::misc::run_executable(&r.path, terminal).map(|()| None)
            })
            .map(|r| to(Msg::Ran(r)))
        }
        Msg::InstallWithKomble => {
            let Some(Dialog::Run(r)) = files.dialog.take() else {
                return Task::none();
            };
            ewe::desktop::blocking(move || {
                ewe_files_core::misc::komble_install(&r.path)
                    .map(|()| Some(tr!("files-komble-opening")))
            })
            .map(|r| to(Msg::Ran(r)))
        }
        Msg::ShowText => {
            let Some(Dialog::Run(r)) = files.dialog.take() else {
                return Task::none();
            };
            match r.pane {
                Some(p) => Task::done(Message::Look(crate::view::look::Msg::QuickLook(p))),
                None => Task::none(),
            }
        }
        Msg::Ran(Ok(Some(text))) => {
            files.toasts.push(ewe::widget::toast(text));
            Task::none()
        }
        Msg::Ran(Ok(None)) => Task::none(),
    }
}

/// List the pane's folder again and select `path` once it is in.
fn reload_selecting(files: &mut Files, pane: PaneId, path: PathBuf) -> Task<Message> {
    let (prefs, home) = (&files.prefs, files.home.clone());
    match files.panes.get_mut(&pane) {
        Some(p) => p.reload_selecting(vec![path], prefs, &home),
        None => Task::none(),
    }
}

/// Compress (400px): "N items into one archive, next to them.", the name, the
/// format, its hint; Cancel, Create.
pub fn compress_view<'a>(files: &'a Files, c: &'a Compress) -> DialogCard<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let formats = Format::ALL
        .into_iter()
        .filter(|f| *f != Format::SevenZ || files.menu_state.tools.seven_zip)
        .map(|f| Segment::new(f, format!(".{}", f.id())));
    let ok = is_file_name(c.name.trim());
    dialog(tr!("files-compress-title"))
        .description(tr!("files-compress-desc", count = c.paths.len()))
        .push(
            column![
                text_field(tr!("files-archive-name"), c.name.clone())
                    .on_input(|v| to(Msg::Name(v)))
                    .on_submit(to(Msg::Create)),
                segmented(formats, c.format)
                    .on_change(|f| to(Msg::Format(f)))
                    .block(true),
                super::muted(tr!(c.format.hint_id())),
            ]
            .spacing(s.space_s),
        )
        .close_button(true)
        .on_close(Message::Dialog(DialogMsg::Close))
        .secondary_action(tr!("files-cancel"), Message::Dialog(DialogMsg::Close))
        .primary_action_maybe(tr!("files-create"), ok.then(|| to(Msg::Create)))
}

/// The archive's card (560px): its name, "N files · size unpacked", the listing
/// in a sunken well, the hint; Open with… on the left, Extract to…, Extract here.
pub fn archive_view<'a>(_files: &'a Files, a: &'a Archive) -> DialogCard<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let summary = match &a.listing {
        None => tr!("files-reading-archive"),
        Some(Err(e)) => e.clone(),
        Some(Ok(l)) => tr!(
            "files-archive-summary",
            count = l.0.count,
            size = format_bytes(l.0.size)
        ),
    };
    let mut list = column![].width(Length::Fill);
    if let Some(Ok(l)) = &a.listing {
        for item in &l.0.entries {
            let (parent, name) = match item.name.rfind('/') {
                Some(i) if i > 0 => (item.name[..=i].to_string(), item.name[i + 1..].to_string()),
                _ => (String::new(), item.name.clone()),
            };
            let glyph = icon(if item.dir { "folder" } else { "file" })
                .px(s.icon_sm)
                .class(if item.dir {
                    ewe::theme::Text::Accent
                } else {
                    ewe::theme::Text::Secondary
                });
            let mut path = row![].width(Length::Fill);
            if !parent.is_empty() {
                path = path.push(text(parent).size(s.font_md).class(ewe::theme::Text::Muted));
            }
            path = path.push(
                ellipsis(name)
                    .style(Type::Body)
                    .class(ewe::theme::Text::Secondary)
                    .width(Length::Fill),
            );
            let size = if item.dir {
                String::new()
            } else {
                format_bytes(item.size)
            };
            list = list.push(
                container(
                    row![
                        glyph,
                        path,
                        text(size).size(s.font_xs).class(ewe::theme::Text::Muted)
                    ]
                    .spacing(s.space_s)
                    .align_y(Alignment::Center),
                )
                .height(s.control_md)
                .align_y(Alignment::Center)
                .padding(Padding::from([0.0, s.space_s])),
            );
        }
        if l.0.truncated {
            list = list.push(
                container(
                    text(tr!("files-and-more"))
                        .size(s.font_xs)
                        .class(ewe::theme::Text::Muted),
                )
                .padding(Padding::from([s.space_xs, s.space_s])),
            );
        }
    }
    if let Some(Err(e)) = &a.listing {
        list = list.push(
            row![
                icon("circle-alert")
                    .px(s.icon_lg)
                    .class(ewe::theme::Text::Muted),
                text(e.clone())
                    .size(s.font_md)
                    .class(ewe::theme::Text::Secondary)
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center),
        );
    }
    // `.ad-list { max-height: 320px; padding: space-xs space-s }`
    const LIST_MAX: f32 = 320.0; // ewe-lint: allow
    let well = container(
        ewe::widget::scrollable(list.padding(Padding::from([s.space_xs, s.space_s])))
            .height(Length::Shrink)
            .width(Length::Fill),
    )
    .max_height(LIST_MAX)
    .width(Length::Fill)
    .class(style::well(false, false));
    let hint = match &a.listing {
        Some(Ok(l)) => match &l.0.root {
            None => tr!("files-extract-makes-folder"),
            Some(root) => tr!("files-extract-makes-root", root = root.clone()),
        },
        _ => String::new(),
    };
    let ready = matches!(a.listing, Some(Ok(_))) && !a.busy;
    let mut body = column![well].spacing(s.space_s).width(Length::Fill);
    if !hint.is_empty() {
        body = body.push(super::muted(hint));
    }
    dialog(base_name(&a.path))
        .size(ewe::widget::DialogSize::Lg)
        .description(summary)
        .push(body)
        .close_button(true)
        .on_close(Message::Dialog(DialogMsg::Close))
        .extra_action(
            button(tr!("files-open-with"))
                .ghost()
                .on_press(to(Msg::ArchiveOpenWith)),
        )
        .action_maybe(
            tr!("files-extract-to"),
            ready.then(|| to(Msg::ExtractToAsk)),
        )
        .primary_action_maybe(
            if a.busy {
                tr!("files-extracting")
            } else {
                tr!("files-extract-here")
            },
            ready.then(|| to(Msg::ExtractHere(a.path.clone(), a.pane))),
        )
}

/// Extract to (`PathDialog`): the folder, in mono, and where it is in words.
pub fn path_view<'a>(files: &'a Files, p: &'a ExtractTo) -> DialogCard<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let shown = tilde_path(Path::new(p.value.trim()), &files.home);
    dialog(tr!("files-extract-to-title", name = base_name(&p.archive)))
        .description(tr!("files-extract-to-desc"))
        .push(
            column![
                text_field(String::new(), p.value.clone())
                    .label(tr!("files-folder"))
                    .mono(true)
                    .on_input(|v| to(Msg::PathInput(v)))
                    .on_submit(to(Msg::PathSubmit)),
                super::muted(shown),
            ]
            .spacing(s.space_s),
        )
        .close_button(true)
        .on_close(Message::Dialog(DialogMsg::Close))
        .secondary_action(tr!("files-cancel"), Message::Dialog(DialogMsg::Close))
        .primary_action(tr!("files-extract"), to(Msg::PathSubmit))
}

/// Run (`RunDialog`): Cancel, Show the text, Run in a terminal, Run — or for an
/// AppImage, Install with Komble and Run.
pub fn run_view<'a>(files: &'a Files, r: &'a Run) -> DialogCard<'a, Message> {
    let name = base_name(&r.path);
    let app_image = crate::view::menus::is_app_image(&name);
    let mut d = dialog(tr!("files-is-a-program", name = name))
        .description(if app_image {
            tr!("files-appimage-desc")
        } else {
            tr!("files-program-desc")
        })
        .on_close(Message::Dialog(DialogMsg::Close))
        .secondary_action(tr!("files-cancel"), Message::Dialog(DialogMsg::Close));
    if !app_image {
        d = d
            .action(tr!("files-show-text"), to(Msg::ShowText))
            .action(tr!("files-run-terminal"), to(Msg::RunIt(true)));
    }
    if app_image && files.menu_state.tools.komble {
        d = d.action(tr!("files-install-komble"), to(Msg::InstallWithKomble));
    }
    let _ = space;
    d.primary_action(tr!("files-run-button"), to(Msg::RunIt(false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_as_the_old_check() {
        assert!(is_file_name("Reports"));
        assert!(!is_file_name(""));
        assert!(!is_file_name("a/b"));
        assert!(!is_file_name(".."));
        assert!(!is_file_name(&"x".repeat(256)));
    }
}
