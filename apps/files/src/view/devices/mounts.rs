//! Drives, phones and servers (`App.tsx` `deviceAction`, the `device-result`,
//! `mount-ask` and `mount-question` listeners; `dialogs.tsx` ConnectDialog,
//! CredentialsDialog, QuestionDialog; the device rows of `places.tsx`).
//!
//! GIO's volume monitor and every mount operation live on the GLib thread
//! (`services::glib`): a call there starts the operation and returns at once, the
//! answer comes back as `device-result`. A server that wants a password asks
//! through the operation's `ask-password` (`mount-ask`), answered with
//! `devices::mount_reply` on the same thread. A paired phone's id starts with
//! `kdc:`: those go to `ewe-files-core::phones` (KDE Connect's daemon, never started).

use std::path::PathBuf;

use ewe::iced::widget::button as iced_button;
use ewe::iced::{Task, window};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{Segment, container, ellipsis, row, segmented, switch, text, text_field, toast};
use ewe_files_core::devices::{Device, Reply};

use super::{DevicesDialog, Msg};
use crate::app::{Files, Message, PlacesMsg};
use crate::model::pane::Msg as PaneMsg;
use crate::services::{events, glib};
use crate::style;
use crate::view::dialogs::Dialog;

/// The kinds of server the Connect dialog offers (`SCHEMES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scheme {
    #[default]
    Smb,
    Sftp,
    Ftp,
    Davs,
}

impl Scheme {
    pub const ALL: [Scheme; 4] = [Scheme::Smb, Scheme::Sftp, Scheme::Ftp, Scheme::Davs];

    pub fn prefix(self) -> &'static str {
        match self {
            Scheme::Smb => "smb",
            Scheme::Sftp => "sftp",
            Scheme::Ftp => "ftp",
            Scheme::Davs => "davs",
        }
    }
    fn label_id(self) -> &'static str {
        match self {
            Scheme::Smb => "files-scheme-smb",
            Scheme::Sftp => "files-scheme-sftp",
            Scheme::Ftp => "files-scheme-ftp",
            Scheme::Davs => "files-scheme-davs",
        }
    }
    /// The address it looks like (the field's placeholder, "For example …").
    pub fn hint(self) -> &'static str {
        match self {
            Scheme::Smb => "smb://server/share",
            Scheme::Sftp => "sftp://user@host/folder",
            Scheme::Ftp => "ftp://host",
            Scheme::Davs => "davs://host/remote.php/webdav",
        }
    }
}

/// The Connect dialog's form (kept while it is open).
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectForm {
    pub scheme: Scheme,
    pub uri: String,
}

impl Default for ConnectForm {
    fn default() -> Self {
        ConnectForm {
            scheme: Scheme::Smb,
            uri: "smb://".into(),
        }
    }
}

impl ConnectForm {
    /// Another kind of server: the address keeps what follows its scheme.
    pub fn with_scheme(&self, scheme: Scheme) -> ConnectForm {
        let rest = match self.uri.split_once("://") {
            Some((s, rest)) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase()) => rest,
            _ => self.uri.as_str(),
        };
        ConnectForm {
            scheme,
            uri: format!("{}://{rest}", scheme.prefix()),
        }
    }

    /// The address to mount, when it is one (`scheme://something`).
    pub fn address(&self) -> Option<String> {
        let u = self.uri.trim();
        (u.contains("://") && !u.ends_with("://")).then(|| u.to_string())
    }
}

/// What the server asked (`mount-ask`), and what is typed so far.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Credentials {
    pub ask: u64,
    pub message: String,
    pub needs_user: bool,
    pub needs_domain: bool,
    pub needs_password: bool,
    pub anonymous_ok: bool,
    pub can_remember: bool,
    pub user: String,
    pub domain: String,
    pub password: String,
    pub anonymous: bool,
    pub remember: bool,
}

impl Credentials {
    pub fn from_payload(v: &serde_json::Value) -> Option<Credentials> {
        let flag = |k: &str| v[k].as_bool().unwrap_or(false);
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Some(Credentials {
            ask: v["id"].as_u64()?,
            message: text("message"),
            needs_user: flag("needsUsername"),
            needs_domain: flag("needsDomain"),
            needs_password: flag("needsPassword"),
            anonymous_ok: flag("anonymousOk"),
            can_remember: flag("canRemember"),
            user: text("defaultUser"),
            domain: text("defaultDomain"),
            ..Credentials::default()
        })
    }
}

/// A question from the server (`mount-question`): the message and the choices.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub ask: u64,
    pub message: String,
    pub choices: Vec<String>,
}

impl Question {
    pub fn from_payload(v: &serde_json::Value) -> Option<Question> {
        Some(Question {
            ask: v["id"].as_u64()?,
            message: v["message"].as_str().unwrap_or("").to_string(),
            choices: v["choices"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|c| c.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

/// The form fields of the Credentials dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    User(String),
    Domain(String),
    Password(String),
    Anonymous(bool),
    Remember(bool),
}

fn device(files: &Files, id: &str) -> Option<Device> {
    files.devices.iter().find(|d| d.id == id).cloned()
}

/// Run a mount / unmount / eject: GIO's on the GLib thread, a phone's through
/// KDE Connect's daemon. The answer comes as `device-result`.
fn act(id: String, action: &'static str) -> Task<Message> {
    if id.starts_with(ewe_files_core::phones::PREFIX) {
        return ewe::desktop::blocking(move || {
            ewe_files_core::phones::act(&id, action, events::emitter())
        })
        .map(|r| Message::Devices(Msg::Started(r)));
    }
    glib::try_call(move || {
        crate::services::devices::monitor();
        ewe_files_core::devices::act(&id, action, events::emitter())
    })
    .map(|r| Message::Devices(Msg::Started(r)))
}

/// Connect (mount) a device row; a paired phone that is away says so.
pub fn mount(files: &mut Files, id: String) -> Task<Message> {
    let Some(d) = device(files, &id) else {
        return Task::none();
    };
    if d.away {
        files
            .toasts
            .push(toast(tr!("files-not-in-reach", name = d.label)));
        return Task::none();
    }
    files
        .toasts
        .push(toast(tr!("files-connecting", name = d.label)));
    act(id, "mount")
}

/// Disconnect (unmount) or eject. The panes inside go Home once it is gone.
pub fn unmount(files: &mut Files, id: String, eject: bool) -> Task<Message> {
    let Some(d) = device(files, &id) else {
        return Task::none();
    };
    if let Some(p) = &d.path {
        files
            .devices_state
            .leaving
            .insert(id.clone(), PathBuf::from(p));
        // a PDF looked at on the device is an open file: closed before GIO asks
        // the kernel, or the unmount says "busy"
        crate::services::pdf::release(Some(PathBuf::from(p)));
    }
    let words = if eject {
        tr!("files-ejecting", name = d.label)
    } else {
        tr!("files-disconnecting", name = d.label)
    };
    files.toasts.push(toast(words));
    act(id, if eject { "eject" } else { "unmount" })
}

/// A place that is offline with a mount of its own (Nextcloud, Google Drive)
/// connects in ewe Sync; one without opens like any place.
pub fn connect_place(files: &mut Files, id: String) -> Task<Message> {
    let Some(place) = files.places.iter().find(|p| p.id == id).cloned() else {
        return Task::none();
    };
    if place.mount.is_some() {
        files
            .toasts
            .push(toast(tr!("files-connect-in-sync", name = place.label)));
        return Task::none();
    }
    match super::focused_pane(files) {
        Some(pane) => Task::done(Message::Pane(pane, PaneMsg::Go(PathBuf::from(place.path)))),
        None => Task::none(),
    }
}

/// `device-result`: mounted (go there), unmounted or ejected (the panes that
/// were inside go Home), or why not — a cancelled password dialog says nothing.
pub fn on_result(files: &mut Files, v: &serde_json::Value) -> Task<Message> {
    let id = v["id"].as_str().unwrap_or("").to_string();
    let action = v["action"].as_str().unwrap_or("");
    let mut tasks = Vec::new();
    if v["ok"] == true {
        if matches!(action, "mount" | "connect") {
            files.toasts.push(toast(tr!("files-connected")).success());
            if let Some(path) = v["path"].as_str()
                && let Some(pane) = super::focused_pane(files)
            {
                tasks.push(Task::done(Message::Pane(
                    pane,
                    PaneMsg::Go(PathBuf::from(path)),
                )));
            }
        } else {
            let words = if action == "eject" {
                tr!("files-safe-to-remove")
            } else {
                tr!("files-disconnected")
            };
            files.toasts.push(toast(words).success());
            if let Some(was) = files.devices_state.leaving.get(&id).cloned() {
                tasks.push(super::apps::panes_home(files, &was));
            }
        }
        tasks.push(super::changed());
    } else if v["cancelled"] != true {
        let e = v["error"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| tr!("files-could-not"));
        files.toasts.push(toast(e).danger());
    }
    if let Some(was) = files.devices_state.leaving.remove(&id) {
        // PDF thumbnails of its files waited, unopened, for the unmount: let go
        // when it went, drawn when it stayed
        let gone = v["ok"] == true && !matches!(action, "mount" | "connect");
        crate::services::pdf::unhold(&was, gone);
    }
    Task::batch(tasks)
}

/// Connect to a server: mount the address the dialog has.
pub fn connect_submit(files: &mut Files) -> Task<Message> {
    let form = files.devices_state.connect.clone().unwrap_or_default();
    let Some(uri) = form.address() else {
        return Task::none();
    };
    files.devices_state.connect = None;
    files.dialog = None;
    files
        .toasts
        .push(toast(tr!("files-connecting-to", uri = uri.clone())));
    glib::try_call(move || {
        crate::services::devices::monitor();
        ewe_files_core::devices::connect(&uri, events::emitter())
    })
    .map(|r| Message::Devices(Msg::Started(r)))
}

/// Hand the server what was typed (or Cancel).
pub fn reply_credentials(files: &mut Files, cancel: bool) -> Task<Message> {
    let Some(Dialog::Devices(DevicesDialog::Credentials(c))) = files.dialog.take() else {
        return Task::none();
    };
    let reply = Reply {
        cancel,
        username: Some(c.user),
        password: Some(c.password),
        domain: Some(c.domain),
        anonymous: c.anonymous,
        remember: c.remember,
        choice: None,
    };
    glib::call(move || ewe_files_core::devices::mount_reply(c.ask, reply))
        .map(|_| Message::Devices(Msg::Replied))
}

/// Answer the server's question (`None`: Cancel).
pub fn answer(files: &mut Files, choice: Option<i32>) -> Task<Message> {
    let Some(Dialog::Devices(DevicesDialog::Question(q))) = files.dialog.take() else {
        return Task::none();
    };
    let reply = Reply {
        cancel: choice.is_none(),
        username: None,
        password: None,
        domain: None,
        anonymous: false,
        remember: false,
        choice: Some(choice.unwrap_or(0)),
    };
    glib::call(move || ewe_files_core::devices::mount_reply(q.ask, reply))
        .map(|_| Message::Devices(Msg::Replied))
}

pub fn edit_credentials(files: &mut Files, field: Field) {
    if let Some(Dialog::Devices(DevicesDialog::Credentials(c))) = files.dialog.as_mut() {
        match field {
            Field::User(v) => c.user = v,
            Field::Domain(v) => c.domain = v,
            Field::Password(v) => c.password = v,
            Field::Anonymous(v) => c.anonymous = v,
            Field::Remember(v) => c.remember = v,
        }
    }
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

/// "Connect to a server" (`ConnectDialog`).
pub fn connect_dialog(files: &Files) -> ewe::widget::Dialog<'_, Message> {
    let s = &ewe::theme::tokens().size;
    let form = files.devices_state.connect.clone().unwrap_or_default();
    let scheme = form.scheme;
    let kinds = segmented(
        Scheme::ALL
            .iter()
            .map(|k| Segment::new(*k, tr!(k.label_id())))
            .collect::<Vec<_>>(),
        scheme,
    )
    .on_change(|k| Message::Devices(Msg::ConnectScheme(k)));
    ewe::widget::dialog(tr!("files-connect-title"))
        .description(tr!("files-connect-desc"))
        .push(kinds)
        .push(
            text_field(scheme.hint(), form.uri.clone())
                .label(tr!("files-address"))
                .mono(true)
                .on_input(|u| Message::Devices(Msg::ConnectUri(u)))
                .on_submit(Message::Devices(Msg::ConnectSubmit)),
        )
        .push(
            text(tr!("files-for-example", hint = scheme.hint()))
                .size(s.font_md)
                .class(ewe::theme::Text::Muted),
        )
        .secondary_action(tr!("files-cancel"), Message::Devices(Msg::ConnectCancel))
        .primary_action(tr!("files-connect"), Message::Devices(Msg::ConnectSubmit))
        .on_close(Message::Devices(Msg::ConnectCancel))
}

/// The Sign in dialog's first field (the keyboard starts there, as `autofocus`
/// had it).
pub fn user_field_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("devices-sign-in-user")
}

/// "Sign in" (`CredentialsDialog`).
pub fn credentials_dialog(c: &Credentials) -> ewe::widget::Dialog<'_, Message> {
    let field = |f: fn(String) -> Field| move |v: String| Message::Devices(Msg::Credential(f(v)));
    let mut d = ewe::widget::dialog(tr!("files-sign-in")).description(c.message.clone());
    if c.anonymous_ok {
        d = d.push(switch_line(c.anonymous, tr!("files-guest"), |on| {
            Message::Devices(Msg::Credential(Field::Anonymous(on)))
        }));
    }
    if !c.anonymous {
        if c.needs_user {
            d = d.push(
                text_field(tr!("files-user-name"), c.user.clone())
                    .label(tr!("files-user-name"))
                    .id(user_field_id())
                    .on_input(field(Field::User))
                    .on_submit(Message::Devices(Msg::CredentialsReply(false))),
            );
        }
        if c.needs_domain {
            d = d.push(
                text_field(tr!("files-domain"), c.domain.clone())
                    .label(tr!("files-domain"))
                    .on_input(field(Field::Domain))
                    .on_submit(Message::Devices(Msg::CredentialsReply(false))),
            );
        }
        if c.needs_password {
            d = d.push(
                text_field(tr!("files-password"), c.password.clone())
                    .icon("lock")
                    .secure(true)
                    .on_input(field(Field::Password))
                    .on_submit(Message::Devices(Msg::CredentialsReply(false))),
            );
        }
        if c.can_remember {
            d = d.push(switch_line(
                c.remember,
                tr!("files-remember-password"),
                |on| Message::Devices(Msg::Credential(Field::Remember(on))),
            ));
        }
    }
    d.secondary_action(
        tr!("files-cancel"),
        Message::Devices(Msg::CredentialsReply(true)),
    )
    .primary_action(
        tr!("files-connect"),
        Message::Devices(Msg::CredentialsReply(false)),
    )
    .on_close(Message::Devices(Msg::CredentialsReply(true)))
}

/// `.row-switch`: a switch with its words beside it.
fn switch_line<'a>(
    on: bool,
    words: String,
    f: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    // the switch draws its words beside itself
    switch(on).label(words).on_toggle(f).into()
}

/// "A question from the server" (`QuestionDialog`): the choices are the buttons,
/// the last one primary.
pub fn question_dialog(q: &Question) -> ewe::widget::Dialog<'_, Message> {
    let mut d = ewe::widget::dialog(tr!("files-server-question"))
        .description(q.message.clone())
        .on_close(Message::Devices(Msg::Answer(None)));
    let n = q.choices.len();
    if n > 2 {
        let s = &ewe::theme::tokens().size;
        let mut extra = row![].spacing(s.space_s);
        for (i, c) in q.choices.iter().enumerate().take(n - 2) {
            extra = extra.push(
                ewe::widget::button(c.clone())
                    .on_press(Message::Devices(Msg::Answer(Some(i as i32)))),
            );
        }
        d = d.extra_action(extra);
    }
    if n >= 2 {
        d = d.secondary_action(
            q.choices[n - 2].clone(),
            Message::Devices(Msg::Answer(Some(n as i32 - 2))),
        );
    }
    if n >= 1 {
        d = d.primary_action(
            q.choices[n - 1].clone(),
            Message::Devices(Msg::Answer(Some(n as i32 - 1))),
        );
    }
    d
}

// ---------------------------------------------------------------------------
// The device rows of the places panel
// ---------------------------------------------------------------------------

/// One device row (`.fm-place.fm-device`): its glyph and name, "Connect" while it
/// can be connected, dimmed with no chip while it is away (a paired phone), and
/// an eject button while it is mounted and can be unmounted or ejected.
pub fn device_row<'a>(
    d: &'a Device,
    win: window::Id,
    active: bool,
    chips: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let tone = if active {
        ewe::theme::Text::Accent
    } else {
        ewe::theme::Text::Muted
    };
    let mut inner = row![icon(d.icon).size(IconSize::Md).class(tone)]
        .spacing(s.space_s + s.space_xxs)
        .height(Length::Fill)
        .align_y(Alignment::Center);
    let mut name = ellipsis(d.label.as_str())
        .style(Type::Body)
        .width(Length::Fill);
    if active {
        name = name.font(ewe::font::sans(ewe::iced::font::Weight::Medium));
    }
    inner = inner.push(name);
    if chips && !d.mounted && !d.away {
        inner = inner.push(
            container(text(tr!("files-connect")).size(s.font_xs).line_height(
                ewe::iced::widget::text::LineHeight::Absolute(s.line_xs.into()),
            ))
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: s.space_xs,
                right: s.space_xs,
            })
            .class(style::chip(true)),
        );
    }
    if d.mounted && (d.can_eject || d.can_unmount) {
        let (msg, words) = if d.can_eject {
            (Msg::Eject(d.id.clone()), tr!("files-eject-button"))
        } else {
            (Msg::Unmount(d.id.clone()), tr!("files-unmount"))
        };
        // the kit's `eject` glyph is Lucide's arrow-up-from-line, 12px
        let eject = iced_button(icon("arrow-up-from-line").size(IconSize::Xs))
            .padding(s.space_xxs)
            .class(style::eject(active))
            .on_press(Message::Devices(msg));
        inner = inner.push(ewe::widget::tooltip(eject, words));
    }
    iced_button(inner)
        .class(style::place(active, !d.mounted))
        .height(s.control_lg)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: s.space_s,
            right: s.space_s,
        })
        .width(Length::Fill)
        .on_press(Message::Places(win, PlacesMsg::Device(d.id.clone())))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_of_server_keeps_the_rest_of_the_address() {
        let f = ConnectForm::default();
        assert_eq!(f.address(), None);
        let f = ConnectForm {
            uri: "smb://nas/share".into(),
            ..f
        };
        assert_eq!(f.address().as_deref(), Some("smb://nas/share"));
        let g = f.with_scheme(Scheme::Sftp);
        assert_eq!(g.uri, "sftp://nas/share");
        assert_eq!(g.scheme, Scheme::Sftp);
        let typed = ConnectForm {
            uri: "nas/share".into(),
            ..ConnectForm::default()
        };
        assert_eq!(typed.with_scheme(Scheme::Davs).uri, "davs://nas/share");
    }

    #[test]
    fn a_mount_ask_reads_its_flags() {
        let c = Credentials::from_payload(&serde_json::json!({
            "id": 7, "message": "Password for nas", "defaultUser": "me", "defaultDomain": "WORK",
            "needsPassword": true, "needsUsername": true, "needsDomain": false,
            "anonymousOk": true, "canRemember": true,
        }))
        .unwrap();
        assert_eq!(c.ask, 7);
        assert_eq!(c.user, "me");
        assert!(c.needs_password && c.needs_user && !c.needs_domain && c.anonymous_ok);
        let q = Question::from_payload(&serde_json::json!({
            "id": 3, "message": "Trust it?", "choices": ["Log in anyway", "Cancel"],
        }))
        .unwrap();
        assert_eq!(q.choices.len(), 2);
    }
}
