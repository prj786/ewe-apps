//! Open with (the kit's `OpenWith` + `AppRows`, design system "File picker →
//! Open with", the shell's `AppChooser.qml`): a 400px dialog, "Choose an app for
//! “name”.", rows `control-2xl` tall with the app's own icon, the default first
//! and chosen (`accent-subtle` + a check), six rows then it scrolls, "Other
//! apps…" (every app + a search field), "Always use this app for <type> files",
//! and in the footer "Find an app in Komble…" on the left, Cancel and Open.
//! ↑ ↓ move, Enter or a double click opens.
//!
//! The apps come from GIO on the GLib thread, their icons' files from the
//! freedesktop icon theme (libewe's `app_icon` lookup) in the same call — the
//! view never touches the disk.

use std::path::PathBuf;

use ewe::iced::Task;
use ewe::iced::widget::{Id, mouse_area};
use ewe::prelude::*;
use ewe::selection::{Pick, Selection};
use ewe::tr;
use ewe::widget::{
    Dialog as DialogCard, Handle, button, column, container, dialog, ellipsis, empty_state, row,
    search_field, space, switch, text, virtual_list,
};

use super::{Mime, Msg as DialogMsg};
use crate::app::{Files, Message};
use crate::services::glib;
use crate::style;

/// One app of a list.
#[derive(Debug, Clone, PartialEq)]
pub struct AppRow {
    /// The desktop file id.
    pub id: String,
    pub name: String,
    /// The default for the type: it comes first, with "Default".
    pub default: bool,
    /// The icon from the icon theme, in pixels (`None`: the app glyph).
    pub icon: Option<Handle>,
}

/// GIO's apps as rows, their icons looked up (GLib thread) and drawn into
/// pixels for a screen of `scale` on a few threads beside it — iced's `svg`
/// widget read and parsed each file in layout, on the UI thread (and scanned
/// every system font the first time).
pub fn rows_of(apps: Vec<ewe_app_core::mime::AppInfo>, scale: f32) -> Vec<AppRow> {
    let px = ewe::theme::tokens().size.icon_xl;
    let files: Vec<Option<PathBuf>> = apps
        .iter()
        .map(|a| {
            let name = a.icon.clone().unwrap_or_else(|| a.id.clone());
            ewe::widget::app_icon::icon_file(&name, px)
        })
        .collect();
    let side = (px * scale.max(1.0)).round() as u32;
    let icons = draw_icons(&files, side);
    apps.into_iter()
        .zip(icons)
        .map(|(a, icon)| AppRow {
            icon,
            id: a.id,
            name: a.name,
            default: a.default,
        })
        .collect()
}

/// Every icon file drawn `side` pixels, on up to four threads (every app of
/// "Other apps…" is a few hundred).
fn draw_icons(files: &[Option<PathBuf>], side: u32) -> Vec<Option<Handle>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let chunk = files.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let parts: Vec<_> = files
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|f| {
                            f.as_deref()
                                .and_then(|f| crate::services::picture::svg::icon_file(f, side))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

/// The apps that open `content_type`, the default first (GLib thread), their
/// icons for a screen of `scale`.
pub fn apps_for(content_type: String, scale: f32) -> Task<Vec<AppRow>> {
    glib::call_or_default(move || rows_of(ewe_app_core::mime::apps_for(&content_type), scale))
}

/// Every app that shows in a menu, by name (GLib thread).
pub fn all_apps(scale: f32) -> Task<Vec<AppRow>> {
    glib::call_or_default(move || {
        let mut all = rows_of(ewe_app_core::mime::all_apps(), scale);
        all.sort_by_key(|a| a.name.to_lowercase());
        all
    })
}

/// The Open with card's state.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenWith {
    pub paths: Vec<PathBuf>,
    pub mime: Option<Mime>,
    /// The apps for the type; `None` while asked.
    pub apps: Option<Vec<AppRow>>,
    /// Every app, once "Other apps…" asked for them.
    pub all: Option<Vec<AppRow>>,
    pub showing_all: bool,
    pub filter: String,
    /// The chosen row of [`OpenWith::list`].
    pub selection: Selection,
    pub always: bool,
}

impl OpenWith {
    pub fn new(paths: Vec<PathBuf>) -> OpenWith {
        OpenWith {
            paths,
            mime: None,
            apps: None,
            all: None,
            showing_all: false,
            filter: String::new(),
            selection: Selection::single(),
            always: false,
        }
    }

    /// The rows shown: the type's apps, or every app matching the search.
    pub fn list(&self) -> Vec<&AppRow> {
        if !self.showing_all {
            return self.apps.iter().flatten().collect();
        }
        let q = self.filter.trim().to_lowercase();
        self.all
            .iter()
            .flatten()
            .filter(|a| q.is_empty() || a.name.to_lowercase().contains(&q))
            .collect()
    }

    /// The chosen app: the picked row, else the first (the default).
    pub fn chosen(&self) -> Option<&AppRow> {
        let list = self.list();
        let i = self
            .selection
            .only()
            .filter(|i| *i < list.len())
            .unwrap_or(0);
        list.get(i).copied()
    }

    fn loading(&self) -> bool {
        if self.showing_all {
            self.all.is_none()
        } else {
            self.apps.is_none()
        }
    }
}

/// What the Open with card does.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Mime(Mime),
    Apps(Vec<AppRow>),
    All(Vec<AppRow>),
    /// "Other apps…".
    ShowAll,
    Filter(String),
    Pick(Pick),
    /// A double click or Enter on a row.
    Take(usize),
    /// The Open button (and Enter).
    Open,
    Always(bool),
    /// "Find an app in Komble…".
    FindApp,
    Launched(Result<(), String>),
}

/// The list's id (focus goes to it as the card opens).
pub fn list_id() -> Id {
    Id::new("fm-open-with-apps")
}

fn find_id() -> Id {
    Id::new("fm-open-with-find")
}

/// Start asking: the type, then its apps.
pub fn start(paths: &[PathBuf]) -> Task<Message> {
    let Some(first) = paths.first().cloned() else {
        return Task::none();
    };
    glib::call(move || ewe_app_core::mime::content_type(&first)).map(|m| {
        Message::Dialog(DialogMsg::OpenWith(Msg::Mime(
            m.map(Mime::from).unwrap_or_default(),
        )))
    })
}

pub fn update(files: &mut Files, msg: Msg) -> Task<Message> {
    let komble = files.menu_state.tools.komble;
    let scale = files.thumb_scale();
    let Some(super::Dialog::OpenWith(ow)) = files.dialog.as_mut() else {
        return Task::none();
    };
    let to = |m: Msg| Message::Dialog(DialogMsg::OpenWith(m));
    match msg {
        Msg::Mime(m) => {
            let ct = m.content_type.clone();
            ow.mime = Some(m);
            apps_for(ct, scale).map(move |a| to(Msg::Apps(a)))
        }
        Msg::Apps(a) => {
            ow.apps = Some(a);
            if !ow.showing_all {
                ow.selection.select_only(0);
            }
            ewe::focus::to(list_id())
        }
        Msg::All(a) => {
            ow.all = Some(a);
            ow.selection.select_only(0);
            Task::none()
        }
        Msg::ShowAll => {
            ow.showing_all = true;
            ow.selection = Selection::single();
            let ask = if ow.all.is_none() {
                all_apps(scale).map(move |a| to(Msg::All(a)))
            } else {
                Task::none()
            };
            Task::batch([ask, ewe::focus::to(find_id())])
        }
        Msg::Filter(f) => {
            ow.filter = f;
            ow.selection.select_only(0);
            Task::none()
        }
        Msg::Pick(p) => {
            ow.selection.apply(p);
            Task::none()
        }
        Msg::Take(i) => {
            ow.selection.select_only(i);
            open(files)
        }
        Msg::Open => open(files),
        Msg::Always(on) => {
            ow.always = on;
            Task::none()
        }
        Msg::FindApp => {
            files.dialog = None;
            if !komble {
                return Task::none();
            }
            ewe::desktop::blocking(ewe_files_core::misc::open_komble)
                .map(|r| Message::Menu(crate::view::menus::Msg::Done(r.map(|()| None))))
        }
        Msg::Launched(Ok(())) => {
            files.dialog = None;
            Task::none()
        }
        Msg::Launched(Err(e)) => {
            files.toasts.push(ewe::widget::toast(e).danger());
            Task::none()
        }
    }
}

/// Open the paths with the chosen app (and make it the default first when asked).
fn open(files: &mut Files) -> Task<Message> {
    let Some(super::Dialog::OpenWith(ow)) = files.dialog.as_ref() else {
        return Task::none();
    };
    let Some(app) = ow.chosen() else {
        return Task::none();
    };
    let id = app.id.clone();
    let paths: Vec<String> = ow
        .paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let always = ow
        .always
        .then(|| ow.mime.as_ref().map(|m| m.content_type.clone()))
        .flatten();
    glib::try_call(move || {
        if let Some(ct) = always {
            ewe_app_core::mime::set_default(&id, &ct)?;
        }
        ewe_app_core::mime::launch(Some(&id), &paths)
    })
    .map(|r| Message::Dialog(DialogMsg::OpenWith(Msg::Launched(r))))
}

/// The rows of an app list (`AppRows`): six show, then it scrolls; ↑ ↓ move the
/// choice, Enter or a double click takes one.
pub fn app_rows<'a>(
    apps: Vec<&'a AppRow>,
    selection: &'a Selection,
    id: Id,
    on_pick: impl Fn(Pick) -> Message + 'a,
    on_take: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    // `.applist { gap: space-xxs; max-height: 6 rows + 5 gaps }`
    let pitch = s.control_2xl + s.space_xxs;
    let shown = apps.len().clamp(1, 6) as f32;
    // every row keeps its gap below it, the last one too: no scrollbar for six
    let height = shown * pitch;
    let chosen = selection.only().or(Some(0)).filter(|i| *i < apps.len());
    let n = apps.len();
    let gap = s.space_xxs;
    let take = std::rc::Rc::new(on_take);
    let take_row = take.clone();
    let list = virtual_list(n, move |i| {
        let Some(app) = apps.get(i) else {
            return space().into();
        };
        let selected = chosen == Some(i);
        let row_el = app_row(app, selected);
        let take = take_row.clone();
        container(mouse_area(row_el).on_double_click(take(i)))
            .padding(Padding {
                bottom: gap,
                ..Padding::ZERO
            })
            .into()
    })
    .row_height(pitch)
    .selection(selection)
    .on_select(on_pick)
    .on_activate(move |i| take(i))
    .id(id);
    container(list).height(height).width(Length::Fill).into()
}

/// One `.approw`: the icon, the name, "Default", the check.
fn app_row<'a>(app: &AppRow, selected: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let icon_el: Element<'a, Message> = match &app.icon {
        // what libewe's `app_icon(..).file(..)` drew, from pixels made off the UI thread
        Some(h) => ewe::iced::widget::image(h.clone())
            .width(s.icon_xl)
            .height(s.icon_xl)
            .content_fit(ewe::iced::ContentFit::Contain)
            .filter_method(ewe::iced::widget::image::FilterMethod::Linear)
            .into(),
        None => container(
            icon("app-window")
                .px(s.icon_lg)
                .class(ewe::theme::Text::Secondary),
        )
        .center(s.icon_xl)
        .into(),
    };
    let weight = if selected {
        ewe::iced::font::Weight::Medium
    } else {
        ewe::iced::font::Weight::Normal
    };
    let mut r = row![
        icon_el,
        ellipsis(app.name.clone())
            .style(Type::Body)
            .font(ewe::font::sans(weight))
            .class(ewe::theme::Text::Primary)
            .width(Length::Fill),
    ]
    .spacing(s.space_s + s.space_xs)
    .height(Length::Fill)
    .align_y(Alignment::Center);
    if app.default {
        r = r.push(caption(tr!("files-default")).class(ewe::theme::Text::Muted));
    }
    // `.approw-check { visibility: hidden }` keeps its place on every row
    r = r.push(if selected {
        Element::from(icon("check").px(s.icon_md).class(ewe::theme::Text::Accent))
    } else {
        space().width(s.icon_md).into()
    });
    let c = container(r)
        .height(s.control_2xl)
        .width(Length::Fill)
        .padding(Padding::from([0.0, s.space_s]));
    if selected {
        c.class(style::selected(t.shape.secondary)).into()
    } else {
        c.into()
    }
}

/// The card.
pub fn view<'a>(files: &'a Files, ow: &'a OpenWith) -> DialogCard<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let to = |m: Msg| Message::Dialog(DialogMsg::OpenWith(m));
    let subject = if ow.paths.len() == 1 {
        crate::model::format::base_name(&ow.paths[0])
    } else {
        tr!("files-n-files", count = ow.paths.len())
    };
    let komble = files.menu_state.tools.komble;
    let mut body = column![].spacing(s.space_s).width(Length::Fill);
    if ow.showing_all {
        body = body.push(
            search_field(tr!("files-find-app"), ow.filter.clone())
                .on_input(move |v| to(Msg::Filter(v)))
                .on_clear(to(Msg::Filter(String::new())))
                .on_submit(to(Msg::Open))
                .id(find_id()),
        );
    }
    let list = ow.list();
    if !list.is_empty() {
        body = body.push(app_rows(
            list,
            &ow.selection,
            list_id(),
            move |p| to(Msg::Pick(p)),
            move |i| to(Msg::Take(i)),
        ));
    } else if !ow.loading() {
        let mut e = empty_state(
            "app-window",
            if ow.showing_all {
                tr!("files-no-app-named")
            } else {
                tr!("files-no-app-yet")
            },
        )
        .compact();
        if !ow.showing_all && komble {
            e = e.description(tr!("files-komble-can-find"));
        }
        body = body.push(e);
    }
    if !ow.showing_all {
        // `.approw--more`
        let more = row![
            container(icon("ellipsis").px(s.icon_lg)).center(s.icon_xl),
            text(tr!("files-other-apps"))
                .size(s.font_md)
                .width(Length::Fill),
        ]
        .spacing(s.space_s + s.space_xs)
        .height(Length::Fill)
        .align_y(Alignment::Center);
        body = body.push(
            ewe::iced::widget::button(container(more).height(Length::Fill))
                .class(style::app_row_more())
                .height(s.control_2xl)
                .width(Length::Fill)
                .padding(Padding::from([0.0, s.space_s]))
                .on_press(to(Msg::ShowAll)),
        );
    }
    if let Some(m) = &ow.mime {
        let label = tr!("files-always-use", kind = m.description.clone());
        body = body.push(
            container(
                row![
                    switch(ow.always).on_toggle(move |on| to(Msg::Always(on))),
                    // `.openwith-always`: the words in `text-secondary`; they toggle too
                    ewe::iced::widget::mouse_area(
                        text(label)
                            .size(s.font_md)
                            .class(ewe::theme::Text::Secondary)
                    )
                    .on_press(to(Msg::Always(!ow.always))),
                ]
                .spacing(s.space_s)
                .align_y(Alignment::Center),
            )
            .height(s.control_md)
            .align_y(Alignment::Center)
            .padding(Padding::from([0.0, s.space_s])),
        );
    }
    let mut card = dialog(tr!("files-open-with-title"))
        .description(tr!("files-choose-app-for", name = subject))
        .push(body)
        .close_button(true)
        .on_close(Message::Dialog(DialogMsg::Close))
        .secondary_action(tr!("files-cancel"), Message::Dialog(DialogMsg::Close))
        .primary_action_maybe(tr!("files-open"), ow.chosen().map(|_| to(Msg::Open)));
    if komble {
        card = card.extra_action(
            button(tr!("files-find-in-komble"))
                .ghost()
                .on_press(to(Msg::FindApp)),
        );
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icons come back in the rows' order, drawn into pixels; a row with no
    /// file, or a file that cannot be read, gets the app glyph.
    #[test]
    fn icons_are_drawn_in_order_off_the_ui_thread() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("app.svg");
        std::fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><circle cx="12" cy="12" r="10"/></svg>"#,
        )
        .unwrap();
        let mut files = vec![Some(svg.clone()), None, Some(dir.path().join("gone.svg"))];
        files.extend((0..9).map(|_| Some(svg.clone())));
        let icons = draw_icons(&files, 64);
        assert_eq!(icons.len(), files.len());
        assert!(matches!(
            icons[0],
            Some(Handle::Rgba {
                width: 64,
                height: 64,
                ..
            })
        ));
        assert!(icons[1].is_none() && icons[2].is_none());
        assert!(icons[3..].iter().all(Option::is_some));
    }
}
