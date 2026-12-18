//! Installing an app from its card (`install.tsx`, eep/docs/CARD.md): the app's
//! icon and name over the Install button. Install hands the card to eep (`eep
//! add`): it goes into Applications, an app that lives there (Arch's package, an
//! AppImage) asks for an administrator's password on the way, eep says how far it
//! is, and then the button opens it. One view, shown two ways: a card over a Files
//! window (a card opened outside Applications), and the whole of the small window
//! eep's card handler opens for a card clicked anywhere else (`--install=<card>`,
//! titled [`INSTALL_TITLE`], [`INSTALL_SIZE`] — ewe's Hyprland rule `eep-install`
//! matches that title; change one, change both).

use std::path::PathBuf;

use ewe::iced::widget::{image as iced_image, mouse_area, opaque, stack};
use ewe::iced::{ContentFit, Size, Task, window};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{button, column, container, ellipsis, icon_button, progress, text};
use ewe_app_core::eep::{Activity, AppCard};

use super::apps::{self, Added, IconPair};
use super::{DevicesDialog, Msg};
use crate::app::{Files, Message};
use crate::model::format::format_bytes;
use crate::view::dialogs::Dialog;

/// The small window's title until the app's name is known (ewe's Hyprland rule
/// `eep-install` floats and centres a window with this title).
pub const INSTALL_TITLE: &str = "Install an app";
/// The small window's size (the rule's `size` is the same numbers).
pub const INSTALL_SIZE: Size = Size::new(400.0, 380.0); // ewe-lint: allow (lib.rs INSTALL_SIZE)
/// The window kind of an Install window.
pub const KIND: &str = "install";

/// Where a view is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    /// Over a Files window (`files.dialog`).
    Dialog,
    /// The whole of an `--install=` window.
    Window(window::Id),
}

/// What eep's `eep card <file>` says about a card, and the app it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub path: PathBuf,
    pub app: AppCard,
    pub info: Option<serde_json::Value>,
    pub icon: Option<IconPair>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ask,
    Installing,
    Done,
    Failed,
}

/// One Install view.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// The card file.
    pub path: PathBuf,
    /// `None` while eep is asked.
    card: Option<Result<Box<Card>, String>>,
    /// Set once a button was pressed here.
    phase: Option<Phase>,
    error: Option<String>,
    /// The app's card in Applications, once eep said where it went.
    installed: Option<PathBuf>,
    /// Our `eep add`, while it runs.
    request: Option<u64>,
    cancelled: bool,
}

impl View {
    pub fn new(path: PathBuf) -> View {
        View {
            path,
            card: None,
            phase: None,
            error: None,
            installed: None,
            request: None,
            cancelled: false,
        }
    }

    fn loaded(&self) -> Option<&Card> {
        self.card.as_ref().and_then(|c| c.as_deref().ok())
    }

    /// The app's name, once known.
    pub fn name(&self) -> Option<&str> {
        self.loaded().map(|c| c.app.name.as_str())
    }

    fn info_flag(&self, key: &str) -> Option<bool> {
        self.loaded()?.info.as_ref()?.get(key)?.as_bool()
    }

    fn live<'a>(&self, activity: &'a [Activity]) -> Option<&'a Activity> {
        let id = &self.loaded()?.app.id;
        activity.iter().find(|a| a.id == *id)
    }

    fn state(&self, activity: &[Activity]) -> Phase {
        if let Some(p) = self.phase {
            return p;
        }
        if self.info_flag("ready") == Some(true) {
            return Phase::Done;
        }
        match self.live(activity) {
            Some(a) if a.state != "failed" => Phase::Installing,
            _ => Phase::Ask,
        }
    }

    /// The card in Applications (after Install the download is not where it was).
    fn there(&self, activity: &[Activity]) -> Option<PathBuf> {
        self.installed
            .clone()
            .or_else(|| {
                self.live(activity)
                    .and_then(|a| a.card.as_ref())
                    .map(PathBuf::from)
            })
            .or_else(|| {
                let installed = self.loaded()?.info.as_ref()?.get("installed")?;
                installed
                    .as_str()
                    .or_else(|| installed.get("card").and_then(|c| c.as_str()))
                    .map(PathBuf::from)
            })
    }

    /// The app lives in /Applications, every user's: eep asks for the password.
    fn password(&self) -> bool {
        let Some(c) = self.loaded() else { return false };
        !c.app.system
            && matches!(
                c.info
                    .as_ref()
                    .and_then(|i| i.get("source"))
                    .and_then(|s| s.as_str()),
                Some("arch" | "appimage")
            )
    }

    fn absent(&self) -> bool {
        self.loaded().is_some_and(|c| c.app.system) && self.info_flag("present") == Some(false)
    }
}

/// What a view does.
#[derive(Debug, Clone, PartialEq)]
pub enum ViewMsg {
    Loaded(Result<Box<Card>, String>),
    Install,
    /// Hide (an install that runs goes on), Not now, Close, Done, Esc, the ✕.
    Close,
    Cancel,
    Cancelled(Result<(), String>),
    Open,
    Opened(Result<(), String>),
}

/// Ask eep about the card (off the UI thread).
pub fn load(at: Where, path: PathBuf) -> Task<Message> {
    ewe::desktop::blocking(move || {
        let info = ewe_files_core::apps::card_info(&path)?;
        Ok(Box::new(Card {
            path: PathBuf::from(&info.path),
            icon: info.app.icon.then(|| apps::decode_icon(&path)).flatten(),
            app: info.app,
            info: info.info,
        }))
    })
    .map(move |r| Message::Devices(Msg::Install(at, ViewMsg::Loaded(r))))
}

/// The view at `at`.
pub fn view_mut(files: &mut Files, at: Where) -> Option<&mut View> {
    match at {
        Where::Dialog => match files.dialog.as_mut() {
            Some(Dialog::Devices(DevicesDialog::Install(v))) => Some(v),
            _ => None,
        },
        Where::Window(id) => files.devices_state.windows.get_mut(&id),
    }
}

fn view_ref(files: &Files, at: Where) -> Option<&View> {
    match at {
        Where::Dialog => match files.dialog.as_ref() {
            Some(Dialog::Devices(DevicesDialog::Install(v))) => Some(v),
            _ => None,
        },
        Where::Window(id) => files.devices_state.windows.get(&id),
    }
}

/// Every view and where it is.
fn all(files: &Files) -> Vec<Where> {
    let mut out: Vec<Where> = files
        .devices_state
        .windows
        .keys()
        .map(|id| Where::Window(*id))
        .collect();
    if view_ref(files, Where::Dialog).is_some() {
        out.push(Where::Dialog);
    }
    out
}

/// Open the Install view of a card over the focused window.
pub fn open_dialog(files: &mut Files, path: PathBuf) -> Task<Message> {
    leave(files);
    files.show_dialog(
        Dialog::Devices(DevicesDialog::Install(Box::new(View::new(path.clone())))),
        None,
    );
    load(Where::Dialog, path)
}

/// The dialog went away without being closed (another dialog took its place)
/// while its `eep add` ran: whoever stays tells how it ended.
pub fn leave(files: &mut Files) {
    if let Some(Dialog::Devices(DevicesDialog::Install(v))) = files.dialog.as_ref()
        && let Some(id) = v.request
    {
        let name = v
            .name()
            .map(str::to_string)
            .unwrap_or_else(|| tr!("files-the-app"));
        files.devices_state.apps.background.insert(id, name);
    }
}

pub fn update(files: &mut Files, core: &ewe::app::Core, at: Where, msg: ViewMsg) -> Task<Message> {
    let activity = files.devices_state.apps.activity.clone();
    let eep = files.devices_state.apps.tools.eep;
    let Some(v) = view_mut(files, at) else {
        return Task::none();
    };
    match msg {
        ViewMsg::Loaded(r) => {
            v.card = Some(r);
            Task::none()
        }
        ViewMsg::Install => {
            if !eep {
                return Task::none();
            }
            v.cancelled = false;
            v.error = None;
            v.phase = Some(Phase::Installing);
            let target = v.there(&activity).unwrap_or_else(|| v.path.clone());
            let id = files.devices_state.apps.next_id();
            if let Some(v) = view_mut(files, at) {
                v.request = Some(id);
            }
            apps::eep_add(id, target, None)
        }
        ViewMsg::Close => {
            // Hide: an install that runs goes on, and its end is told by a toast
            if let Some(id) = v.request {
                let name = v
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| tr!("files-the-app"));
                files.devices_state.apps.background.insert(id, name);
            }
            close(files, core, at)
        }
        ViewMsg::Cancel => {
            // the card leaves Applications (to the Trash) and eep drops the download
            let Some(path) = v.there(&activity) else {
                return Task::none();
            };
            v.cancelled = true;
            let request = v.request;
            // through the operations' journal (Undo, "Cancelled installing X")
            // when a pane shows the card; the small --install= window has none
            if let Some(pane) = apps::pane_showing(files, &path) {
                let trash = crate::view::ops::trash_in(files, pane, vec![path]);
                let closed = if request.is_none() {
                    close(files, core, at)
                } else {
                    Task::none()
                };
                return Task::batch([trash, closed]);
            }
            ewe::desktop::blocking(move || apps::trash_cards(&[path]))
                .map(move |r| Message::Devices(Msg::Install(at, ViewMsg::Cancelled(r))))
        }
        ViewMsg::Cancelled(Ok(())) => {
            if v.request.is_none() {
                return close(files, core, at);
            }
            Task::none()
        }
        ViewMsg::Cancelled(Err(e)) => {
            v.cancelled = false;
            v.error = Some(e);
            Task::none()
        }
        ViewMsg::Open => {
            let card = v.there(&activity).unwrap_or_else(|| v.path.clone());
            ewe::desktop::blocking(move || ewe_files_core::misc::eep_open(&card, |_| {}))
                .map(move |r| Message::Devices(Msg::Install(at, ViewMsg::Opened(r))))
        }
        ViewMsg::Opened(Ok(())) => close(files, core, at),
        ViewMsg::Opened(Err(e)) => {
            v.error = Some(e);
            Task::none()
        }
    }
}

fn close(files: &mut Files, core: &ewe::app::Core, at: Where) -> Task<Message> {
    match at {
        Where::Dialog => {
            files.dialog = None;
            Task::none()
        }
        // an install that runs goes on without the window (it is eep's own process)
        Where::Window(id) => core.close_window(id),
    }
}

/// `eep add` could not start for a view's own request.
pub fn add_failed(files: &mut Files, id: u64, e: String) -> Task<Message> {
    for at in all(files) {
        if let Some(v) = view_mut(files, at)
            && v.request == Some(id)
        {
            v.request = None;
            v.error = Some(e);
            v.phase = Some(Phase::Failed);
            break;
        }
    }
    Task::none()
}

/// `eep-add` for a view's own request.
pub fn on_added(files: &mut Files, r: Added) -> Task<Message> {
    for at in all(files) {
        let Some(v) = view_mut(files, at) else {
            continue;
        };
        if v.request != Some(r.id) {
            continue;
        }
        v.request = None;
        if v.cancelled {
            // its card is in the Trash: whatever eep answered, there is nothing to open
            return match at {
                Where::Dialog => {
                    files.dialog = None;
                    Task::none()
                }
                Where::Window(id) => window::close(id),
            };
        }
        if let Some(card) = r.card {
            v.installed = Some(card);
        }
        if r.ok {
            v.phase = Some(Phase::Done);
        } else {
            v.error = Some(apps::sentence(
                &r.error.unwrap_or_else(|| tr!("files-could-not-install")),
            ));
            v.phase = Some(Phase::Failed);
        }
        return Task::none();
    }
    Task::none()
}

/// eep's activity changed: an install somebody else started (the card was dropped
/// into Applications) ended — ask eep again whether the app is ready.
pub fn on_activity(files: &mut Files, before: &[Activity]) -> Task<Message> {
    let now = files.devices_state.apps.activity.clone();
    let mut tasks = Vec::new();
    for at in all(files) {
        let Some(v) = view_ref(files, at) else {
            continue;
        };
        if v.phase.is_none() && v.live(before).is_some() && v.live(&now).is_none() {
            tasks.push(load(at, v.path.clone()));
        }
    }
    Task::batch(tasks)
}

// ---------------------------------------------------------------------------
// The --install= window
// ---------------------------------------------------------------------------

/// The spec of an Install window (a second launch with `--install=`).
pub fn window_spec() -> ewe::app::WindowSpec {
    ewe::app::WindowSpec::new(KIND)
        .size(INSTALL_SIZE)
        .min_size(None)
        .remember(false)
}

/// A window became an Install view of `card`.
pub fn open_window(files: &mut Files, id: window::Id, card: PathBuf) -> Task<Message> {
    files
        .devices_state
        .windows
        .insert(id, View::new(card.clone()));
    load(Where::Window(id), card)
}

/// The title of an Install window: "Install Blender" once the name is known.
pub fn window_title(files: &Files, id: window::Id) -> Option<String> {
    let v = files.devices_state.windows.get(&id)?;
    Some(match v.name() {
        Some(n) => tr!("files-install-name", name = n.to_string()),
        None => INSTALL_TITLE.to_string(),
    })
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// The view itself: the icon, the name, the line, the note, the bar, the error,
/// the buttons (`.install`).
fn body<'a>(files: &'a Files, at: Where, v: &'a View) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let activity = &files.devices_state.apps.activity;
    let eep = files.devices_state.apps.tools.eep;
    let state = v.state(activity);
    let live = v.live(activity);
    let send = move |m: ViewMsg| Message::Devices(Msg::Install(at, m));
    let loading = v.card.is_none();

    // the icon: the card's own, else the app glyph; dimmed while it comes in
    let side = 2.0 * s.control_xl;
    let dim = state == Phase::Installing;
    let picture: Element<'a, Message> = match v.loaded().and_then(|c| c.icon.as_ref()) {
        Some(pair) => iced_image(pair.normal.clone())
            .width(side)
            .height(side)
            .content_fit(ContentFit::Contain)
            .opacity(if dim { DIM } else { 1.0 })
            .into(),
        None => container(icon("app-window").px(s.icon_3xl - s.space_s).class(if dim {
            ewe::theme::Text::Muted
        } else {
            ewe::theme::Text::Secondary
        }))
        .center(side)
        .into(),
    };
    let name = if loading {
        " ".to_string()
    } else {
        v.name()
            .map(str::to_string)
            .unwrap_or_else(|| tr!("files-not-an-app-title"))
    };
    let mut col = column![
        container(picture).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }),
        ellipsis(name)
            .size(s.font_xl)
            .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                s.line_xl.into()
            ))
            .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
            .class(ewe::theme::Text::Primary)
            .align_x(ewe::iced::alignment::Horizontal::Center),
        text(line(v, state, live, eep))
            .size(s.font_md)
            .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                s.line_md.into()
            ))
            .class(ewe::theme::Text::Secondary)
            .align_x(ewe::iced::alignment::Horizontal::Center)
            .width(Length::Fill),
    ]
    .spacing(s.space_s)
    .align_x(Alignment::Center)
    .width(Length::Fill);
    if state == Phase::Ask && eep && v.password() {
        col = col.push(
            container(
                text(tr!("files-install-note"))
                    .size(s.font_s)
                    .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                        s.line_s.into(),
                    ))
                    .class(ewe::theme::Text::Muted)
                    .align_x(ewe::iced::alignment::Horizontal::Center)
                    .width(Length::Fill),
            )
            .max_width(s.panel_sm),
        );
    }
    if state == Phase::Installing {
        let value = if live.is_some_and(|a| a.state == "finishing") {
            Some(1.0)
        } else {
            apps::fraction(live)
        };
        let bar = match value {
            Some(f) => progress(f * 100.0),
            None => ewe::widget::indeterminate(),
        };
        col = col.push(
            container(bar.width(Length::Fill))
                .max_width(s.panel_sm)
                .padding(Padding {
                    top: s.space_xs,
                    ..Padding::ZERO
                }),
        );
    }
    if let Some(e) = &v.error {
        col = col.push(
            container(
                text(e.clone())
                    .size(s.font_s)
                    .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                        s.line_s.into(),
                    ))
                    .class(ewe::theme::Text::Tone(Tone::Danger)),
            )
            .padding(s.space_s)
            .width(Length::Fill)
            .class(crate::style::install_error()),
        );
    }

    // the buttons: the one that matters first, full width, `control-xl` tall
    let (main, second) = buttons(v, state, eep, activity);
    let mut actions = column![big(main.0, main.1.map(send), main.2)]
        .spacing(s.space_xs)
        .width(Length::Fill);
    if let Some((label, m)) = second {
        actions = actions.push(button(label).ghost().width(Length::Fill).on_press(send(m)));
    }
    col = col.push(
        container(actions)
            .max_width(s.panel_sm - 2.0 * s.space_lg)
            .padding(Padding {
                top: s.space_md,
                ..Padding::ZERO
            }),
    );
    col.into()
}

/// `.install-icon.dim`.
const DIM: f32 = 0.6;

/// The view's buttons: the one that matters (label, what it does — `None` while
/// it cannot —, primary or not) and the ghost one under it.
type Buttons = ((String, Option<ViewMsg>, bool), Option<(String, ViewMsg)>);

fn buttons(v: &View, state: Phase, eep: bool, activity: &[Activity]) -> Buttons {
    let loading = v.card.is_none();
    if !loading && (v.loaded().is_none() || v.absent()) {
        return ((tr!("files-close"), Some(ViewMsg::Close), true), None);
    }
    match state {
        Phase::Ask => {
            let label = if v.loaded().is_some_and(|c| c.app.system) {
                tr!("files-add-to-applications")
            } else {
                tr!("files-install")
            };
            (
                (label, (eep && !loading).then_some(ViewMsg::Install), true),
                Some((tr!("files-not-now"), ViewMsg::Close)),
            )
        }
        Phase::Installing => (
            (tr!("files-hide"), Some(ViewMsg::Close), false),
            v.there(activity)
                .map(|_| (tr!("files-cancel"), ViewMsg::Cancel)),
        ),
        Phase::Done => (
            (tr!("files-open"), Some(ViewMsg::Open), true),
            Some((tr!("files-done"), ViewMsg::Close)),
        ),
        Phase::Failed => (
            (tr!("files-try-again"), Some(ViewMsg::Install), true),
            Some((tr!("files-close"), ViewMsg::Close)),
        ),
    }
}

/// Enter: the button that matters (`primary?.focus()` in install.tsx).
pub fn enter(files: &Files, at: Where) -> Option<ViewMsg> {
    let v = view_ref(files, at)?;
    let apps = &files.devices_state.apps;
    let state = v.state(&apps.activity);
    buttons(v, state, apps.tools.eep, &apps.activity).0.1
}

/// `.install-actions .btn--primary` / `--secondary`: `control-xl` tall, the
/// label at `font-size-md` (the kit's Xl button sets it larger), full width; a
/// Tab stop with the ring.
fn big<'a>(label: String, on_press: Option<Message>, primary: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let content = container(
        text(label)
            .size(s.font_md)
            .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                s.line_md.into(),
            ))
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .wrapping(ewe::iced::widget::text::Wrapping::None),
    )
    .center_x(Length::Fill)
    .center_y(Length::Fill);
    let b = ewe::iced::widget::button(content)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: s.space_md,
            right: s.space_md,
        })
        .height(s.control_xl)
        .width(Length::Fill)
        .on_press_maybe(on_press.clone())
        .class(if primary {
            ewe::theme::Button::Primary
        } else {
            ewe::theme::Button::Secondary
        });
    ewe::focus::focusable(b)
        .on_activate_maybe(on_press)
        .radius(t.shape.primary)
        .into()
}

/// The line under the name: what this is, or how far it is.
fn line(v: &View, state: Phase, live: Option<&Activity>, eep: bool) -> String {
    let Some(card) = v.loaded() else {
        return if v.card.is_some() {
            tr!("files-file-not-app")
        } else {
            String::new()
        };
    };
    let a = &card.app;
    let words = |parts: Vec<String>| {
        parts
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    match state {
        Phase::Ask => {
            if !eep {
                return tr!("files-install-needs-eep");
            }
            if a.system {
                return if v.info_flag("present") == Some(false) {
                    tr!("files-not-on-this-computer")
                } else {
                    words(vec![apps::origin(a), a.version.clone()])
                };
            }
            let size = card
                .info
                .as_ref()
                .and_then(|i| i.get("download"))
                .and_then(|d| d.as_u64())
                .unwrap_or(0);
            words(vec![
                if a.version.is_empty() {
                    String::new()
                } else {
                    tr!("files-version", version = a.version.clone())
                },
                if size == 0 {
                    String::new()
                } else {
                    tr!("files-to-download", size = format_bytes(size))
                },
            ])
        }
        Phase::Installing => match live {
            None => tr!("files-getting-ready"),
            Some(l) if l.state == "waiting" => tr!("files-getting-ready"),
            // the root step: eep's helper, behind the administrator's password
            Some(l) if l.state == "finishing" => {
                if v.password() {
                    tr!("files-finishing-password")
                } else {
                    tr!("files-finishing")
                }
            }
            Some(_) => words(vec![
                match apps::fraction(live) {
                    Some(f) => tr!("files-installing-at", percent = (f * 100.0).floor() as u32),
                    None => tr!("files-installing"),
                },
                match apps::activity_bytes(live) {
                    Some((done, total)) => tr!(
                        "files-bytes-of",
                        done = format_bytes(done),
                        total = format_bytes(total)
                    ),
                    None => String::new(),
                },
            ]),
        },
        Phase::Done => {
            if v.phase == Some(Phase::Done) {
                tr!("files-installed")
            } else {
                tr!("files-already-installed")
            }
        }
        Phase::Failed => tr!("files-could-not-install"),
    }
}

/// The Install view over a window (`.install-dialog`): a `surface-overlay` card
/// `panel-sm` wide, `space-lg` around (`space-md` below), the ✕ in its corner,
/// over the scrim; a click on the scrim hides it.
pub fn overlay<'a>(files: &'a Files) -> Option<Element<'a, Message>> {
    let v = view_ref(files, Where::Dialog)?;
    let t = ewe::theme::tokens();
    let s = &t.size;
    let close = Message::Devices(Msg::Install(Where::Dialog, ViewMsg::Close));
    let card = stack![
        container(body(files, Where::Dialog, v))
            .padding(Padding {
                top: s.space_lg,
                right: s.space_lg,
                bottom: s.space_md,
                left: s.space_lg,
            })
            .width(s.panel_sm)
            .class(crate::style::install_card()),
        container(
            icon_button("x", tr!("files-close"))
                .size(ControlSize::Sm)
                .on_press(close.clone())
        )
        .padding(s.space_s)
        .width(s.panel_sm)
        .align_x(Alignment::End),
    ];
    let scrim = mouse_area(
        container(opaque(ewe::focus::scope(card)))
            .center(Length::Fill)
            .padding(s.space_md)
            .class(ewe::theme::Container::Scrim),
    )
    .on_press(close);
    Some(opaque(scrim))
}

/// An Install window: the card is the window (`.install-window`), the ✕ in its corner.
pub fn window_view<'a>(files: &'a Files, id: window::Id) -> Option<Element<'a, Message>> {
    let v = files.devices_state.windows.get(&id)?;
    let t = ewe::theme::tokens();
    let s = &t.size;
    let at = Where::Window(id);
    let root = stack![
        container(body(files, at, v))
            .center(Length::Fill)
            .padding(s.space_lg),
        container(
            icon_button("x", tr!("files-close"))
                .size(ControlSize::Sm)
                .on_press(Message::Devices(Msg::Install(at, ViewMsg::Close)))
        )
        .padding(s.space_s)
        .width(Length::Fill)
        .align_x(Alignment::End),
    ];
    let page = container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(crate::style::raised());
    Some(ewe::widget::toaster(page, &files.toasts, Message::Toast))
}

/// The Install window or dialog that a key goes to: Esc closes it, nothing else
/// reaches the folder under it.
pub fn escape(files: &Files, focused: Option<window::Id>) -> Option<Where> {
    if let Some(id) = focused
        && files.devices_state.windows.contains_key(&id)
    {
        return Some(Where::Window(id));
    }
    // the dialog's view only from the window it is over
    view_ref(files, Where::Dialog)
        .filter(|_| files.key_window().is_some_and(|w| files.dialog_over(w)))
        .map(|_| Where::Dialog)
}
