//! A page for what the Viewer does not show itself (`OtherView.tsx`: ODT, PPTX,
//! DOC…): the type, the size, the apps GIO knows for it and Open. It is also
//! the stand-in for the kinds the phase-2 slices bring (books, Word documents,
//! spreadsheets, comics): until a slice lands, its kind opens here with the
//! same words and the person's apps — nothing is lost, the file opens elsewhere.

use std::path::PathBuf;

use ewe::iced::Task;
use ewe::prelude::*;
use ewe::widget::{button, column, container, empty_state, list, list_row, text};
use ewe_app_core::mime::{AppInfo, MimeInfo};
use ewe_viewer_core::kinds::DocKind;

use crate::app::{Ctx, Out};

#[derive(Debug)]
pub struct OtherView {
    pub path: PathBuf,
    pub kind: DocKind,
    info: Option<(MimeInfo, u64, Vec<AppInfo>)>,
    chosen: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Info(Box<(MimeInfo, u64, Vec<AppInfo>)>),
    Choose(String),
    Open,
    Launched(Result<String, String>),
}

impl OtherView {
    pub fn new(path: PathBuf, kind: DocKind) -> (OtherView, Task<Msg>) {
        let p = path.clone();
        // GIO (the type, the apps) on the GLib thread: AppInfo is not Send
        let task = crate::glib::call_or_default(move || {
            let mime = ewe_app_core::mime::content_type(&p);
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let apps = ewe_app_core::mime::apps_for(&mime.content_type);
            Some(Box::new((mime, size, apps)))
        })
        .and_then(|i| Task::done(Msg::Info(i)));
        (
            OtherView {
                path,
                kind,
                info: None,
                chosen: None,
            },
            task,
        )
    }

    pub fn update(&mut self, msg: Msg, _ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        match msg {
            Msg::Info(i) => {
                self.info = Some(*i);
                Task::none()
            }
            Msg::Choose(id) => {
                self.chosen = Some(id);
                Task::none()
            }
            Msg::Open => {
                let Some((_, _, apps)) = &self.info else {
                    return Task::none();
                };
                let app = self
                    .chosen
                    .as_ref()
                    .and_then(|c| apps.iter().find(|a| &a.id == c))
                    .or(apps.first())
                    .cloned();
                let paths = vec![self.path.to_string_lossy().into_owned()];
                crate::glib::call(move || {
                    let name = app
                        .as_ref()
                        .map_or("the default app".to_string(), |a| a.name.clone());
                    ewe_app_core::mime::launch(app.as_ref().map(|a| a.id.as_str()), &paths)
                        .map(|_| name)
                })
                .map(|r| Msg::Launched(r.and_then(|x| x)))
            }
            Msg::Launched(Ok(name)) => {
                out.push(Out::Toast(format!("Opening in {name}"), false));
                Task::none()
            }
            Msg::Launched(Err(e)) => {
                out.push(Out::Toast(e, true));
                Task::none()
            }
        }
    }

    pub fn view(&self, _ctx: Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some((mime, size, apps)) = &self.info else {
            return container(empty_state("file-question-mark", name).compact())
                .center(Length::Fill)
                .into();
        };
        let mut col = column![empty_state("file-question-mark", name).description(format!(
            "{} · {}. ewe Viewer cannot show this kind of file itself.",
            mime.description,
            super::format::bytes(*size)
        ))]
        .spacing(s.space_md)
        .align_x(Alignment::Center);
        if apps.is_empty() {
            col = col.push(
                text("No installed app opens this type. LibreOffice from Komble opens Office documents.")
                    .class(ewe::theme::Text::Muted),
            );
        } else {
            let chosen = self
                .chosen
                .clone()
                .or_else(|| apps.first().map(|a| a.id.clone()));
            let rows = apps.iter().map(|a| {
                list_row(a.name.clone())
                    .selected(chosen.as_deref() == Some(a.id.as_str()))
                    .on_press(Msg::Choose(a.id.clone()))
                    .into()
            });
            col = col.push(
                column![
                    container(
                        text("Open with")
                            .size(s.font_s)
                            .class(ewe::theme::Text::Muted)
                    )
                    .center_x(Length::Fill),
                    list(rows.collect::<Vec<Element<'_, Msg>>>()),
                    button("Open")
                        .primary()
                        .icon("external-link")
                        .on_press(Msg::Open)
                        .block(),
                ]
                .spacing(s.space_s)
                .width(s.panel_sm),
            );
        }
        container(col)
            .padding(s.space_lg)
            .center(Length::Fill)
            .into()
    }
}
