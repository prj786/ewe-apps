//! ewe Player, the app: `App.tsx` (0.8.1) as libewe's `App` — the header with the
//! Video / Music switch, opening files / folders / playlists / links (argv, a second
//! launch, Ctrl+O, Ctrl+L, MPRIS `OpenUri`), the window (fullscreen, the mini window),
//! MPRIS and the idle inhibit, the prefs file, the toasts, the `--scene=` states.

use std::path::PathBuf;
use std::time::Duration;

use ewe::app::{App, Args, Core, Window};
use ewe::iced::widget::{Space, column, container, row};
use ewe::iced::{Alignment, Length, Size, Subscription, Task, window};
use ewe::icon::icon;
use ewe::shortcuts::{Shortcut, Shortcuts};
use ewe::widget::{
    MenuAt, Placement, Segment, ToastEvent, Toasts, dialog, icon_button, menu, menu_at, menu_item,
    modal, segmented, text_field, toast, toaster,
};
use ewe::{Element, focus};
use ewe_app_core::launch::Launch;
use ewe_player_core::inhibit::Inhibitor;
use ewe_player_core::media::{self, MediaItem, is_remote_url};
use ewe_player_core::mpris::{Mpris, MprisCommand};
use ewe_player_core::phone::{Phone, SendOutcome};
use ewe_player_core::support::MediaSupport;

use crate::state::{Mode, PlayerState};
use crate::video::{self, Msg as V, Video};
use crate::{music, start, style};

/// The app id until the switch (`ewe-player` then): binary, Wayland app id, MPRIS name.
pub const ID: &str = "ewe-player-next";
/// What `recently-used.xbel` says runs our entries (`'<binary> %u'`).
pub const RECENT_EXEC: &str = ID;
/// The mini player's size (`MINI_SIZE`, 480 × 300).
const MINI: Size = Size::new(480.0, 300.0); // ewe-lint: allow
const URL_FIELD: &str = "player-url";
const MENU_BUTTON: &str = "player-menu";

/// Which page the body shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Start,
    Video,
    Music,
}

/// Where the dialogs start.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places {
    pub music: PathBuf,
    pub videos: PathBuf,
    pub playlists: PathBuf,
}

/// What a set of targets turned out to be (expanded on a worker).
#[derive(Debug, Clone)]
pub struct Opened {
    pub items: Vec<MediaItem>,
    pub append: bool,
    /// one file asked for: its folder's other media ("In this folder")
    pub folder: Vec<MediaItem>,
    /// nothing was asked / nothing playable / a playlist could not be read
    pub problems: Vec<String>,
    pub asked: usize,
}

/// The video keys (VideoPlayer's `onKey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Toggle,
    Back5,
    Forward5,
    Back10,
    Forward10,
    Louder,
    Softer,
    Mute,
    Fullscreen,
    Subtitles,
    Slower,
    Faster,
    Next,
    Previous,
    FrameBack,
    FrameForward,
    Screenshot,
    Rotate,
    Home,
    End,
    Escape,
    Tenth(u8),
}

#[derive(Debug, Clone)]
pub enum Message {
    Started(Box<PlayerState>, Places),
    Handles(usize, usize),
    /// the window is not a Wayland surface: no host for a picture
    NoSurface,
    Launch(Launch),
    Opened(Box<Opened>),
    Mode(Mode),
    OpenFiles,
    OpenFolder,
    OpenPlaylist,
    Picked(Option<Vec<PathBuf>>),
    FolderPicked(Option<PathBuf>),
    UrlDialog(bool),
    UrlText(String),
    UrlOpen,
    AppMenu(bool),
    Rescan,
    About,
    Fullscreen(bool),
    Mini(bool),
    Video(V),
    /// everything of the music view (the library, the engine's events included)
    Music(music::Msg),
    Key(Key),
    Mpris(MprisCommand),
    Support(MediaSupport),
    Toast(ToastEvent),
    ToastDanger(String),
    OpenPath(String),
    SaveTick(u64),
    Phones(Vec<Phone>),
    SendTo(Phone),
    Sent(Phone, SendOutcome, usize),
    Resized(Size),
    Quit,
    Nothing,
    /// the playlist panel (`playlist::Msg`)
    Panel(crate::playlist::Msg),
    /// the start screen (`start::Msg`)
    Start(crate::start::Msg),
    /// a drag from another app over the window, or its drop (`playlist::drop`)
    Drop(crate::playlist::drop::Event),
    /// a picture made on the worker (`pictures`): a recent video's, a link's
    Picture(String, Option<ewe::iced::widget::image::Handle>),
}

pub struct Player {
    pub state: PlayerState,
    loaded: bool,
    save_seq: u64,
    pub scene: Option<String>,
    shot: Option<(Option<f32>, Option<f32>)>,
    pub handles: Option<(usize, usize)>,
    /// the window has no Wayland surface (X11): videos play their sound only, and say so
    pub no_surface: bool,
    /// the key press during which a bar menu closed (`runtime::presses`)
    pub menu_closed_on: Option<u64>,
    pub window: Option<window::Id>,
    pub window_size: Size,
    pub fullscreen: bool,
    pub mini: bool,
    normal: Option<Size>,
    pub url: Option<String>,
    pub app_menu: bool,
    pub toasts: Toasts<Message>,
    pub video: Video,
    pub support: Option<MediaSupport>,
    pub system_language: String,
    pub mpris: Option<Mpris>,
    inhibitor: Inhibitor,
    inhibited: bool,
    pub phones: Vec<Phone>,
    pending: Vec<Launch>,
    pub places: Places,
    pub music: music::Music,
    /// thumbnails and link pictures, made off the UI thread
    pub pictures: crate::pictures::Pictures,
    /// the start screen's recents
    pub start: start::Start,
    /// a drag from another app is over the window ("Drop to play")
    pub dropping: bool,
}

impl Player {
    /// A player with nothing read and nothing started (tests, shots).
    pub fn new(state: PlayerState, size: Size) -> Player {
        Player {
            state,
            loaded: true,
            save_seq: 0,
            scene: None,
            shot: None,
            handles: None,
            no_surface: false,
            menu_closed_on: None,
            window: None,
            window_size: size,
            fullscreen: false,
            mini: false,
            normal: None,
            url: None,
            app_menu: false,
            toasts: Toasts::new(),
            video: Video::new(),
            support: None,
            system_language: ewe_player_core::languages::system_language(
                &ewe_player_core::languages::env_languages(),
            ),
            mpris: None,
            inhibitor: Inhibitor::default(),
            inhibited: false,
            phones: Vec::new(),
            pending: Vec::new(),
            places: Places::default(),
            music: music::Music::default(),
            pictures: crate::pictures::Pictures::default(),
            start: start::Start::default(),
            dropping: false,
        }
    }

    pub fn page(&self) -> Page {
        match self.state.mode {
            Mode::Music => Page::Music,
            Mode::Video if self.video.queue.is_empty() => Page::Start,
            Mode::Video => Page::Video,
        }
    }

    /// The root's size: the window, or `--shot-width` / `--shot-height` inside it.
    pub fn root_size(&self) -> Size {
        let (w, h) = self.shot.unwrap_or((None, None));
        Size::new(
            w.unwrap_or(self.window_size.width),
            h.unwrap_or(self.window_size.height),
        )
    }

    pub fn toast(&mut self, words: String) {
        self.toasts.push(toast(words));
    }

    pub fn toast_danger(&mut self, words: String) {
        self.toasts.push(toast(words).danger());
    }

    pub fn toast_saved(&mut self, name: String, path: String) {
        self.toasts.push(
            toast(format!("Saved {name}"))
                .success()
                .action("Open", Message::OpenPath(path)),
        );
    }

    /// Write the prefs a moment after the last change (one write for a burst).
    pub fn save_state(&mut self) -> Task<Message> {
        self.save_seq += 1;
        let seq = self.save_seq;
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(400)).await }, // ewe-lint: allow
            move |_| Message::SaveTick(seq),
        ) // ewe-lint: allow
    }

    /// Keep the screen awake while a video plays (hypridle honours the inhibit).
    pub fn inhibit(&mut self, on: bool) {
        if self.inhibited == on {
            return;
        }
        self.inhibited = on;
        // one connection, the requests in order (an off right after an on stays off)
        self.inhibitor.request(on);
    }

    pub fn refresh_phones(&self) -> Task<Message> {
        ewe::desktop::blocking(ewe_player_core::phone::status).map(Message::Phones)
    }

    fn handle_launch(&mut self, l: Launch) -> Task<Message> {
        if !self.loaded {
            self.pending.push(l);
            return Task::none();
        }
        let append = l
            .flags
            .iter()
            .any(|f| f == "--enqueue" || f.starts_with("--enqueue="));
        if l.paths.is_empty() && l.urls.is_empty() {
            return Task::none();
        }
        open_targets(l.paths, l.urls, append)
    }

    fn opened(&mut self, o: Opened) -> Task<Message> {
        for p in &o.problems {
            self.toast_danger(p.clone());
        }
        if o.items.is_empty() {
            if o.problems.is_empty() {
                let words = if o.asked == 0 {
                    "Nothing to open"
                } else {
                    "Nothing playable there"
                };
                self.toasts.push(toast(words).icon("triangle-alert"));
            }
            return Task::none();
        }
        let all_audio = o
            .items
            .iter()
            .all(|i| i.kind == media::Kind::Audio && !i.remote);
        if all_audio {
            // the music view: the library's album, or the now-playing page
            self.close_video();
            let enter = if self.state.mode == Mode::Music {
                Task::none()
            } else {
                self.state.mode = Mode::Music;
                self.music_enter()
            };
            let t = self.music.request(o.items, o.append);
            return Task::batch([enter, t, self.save_state()]);
        }
        if self.state.mode != Mode::Video {
            self.music_leave();
            self.state.mode = Mode::Video;
        }
        Task::batch([
            self.play_videos(o.items, o.append, o.folder),
            self.save_state(),
        ])
    }

    fn set_fullscreen(&mut self, on: bool) -> Task<Message> {
        self.fullscreen = on;
        self.publish(ewe_player_core::mpris::MprisUpdate {
            fullscreen: Some(on),
            ..Default::default()
        });
        let Some(id) = self.window else {
            return Task::none();
        };
        window::set_mode(
            id,
            if on {
                window::Mode::Fullscreen
            } else {
                window::Mode::Windowed
            },
        )
    }

    fn set_mini(&mut self, on: bool) -> Task<Message> {
        if self.mini == on {
            return Task::none();
        }
        self.mini = on;
        self.video.menu = None;
        let Some(id) = self.window else {
            return Task::none();
        };
        if on {
            self.normal = Some(self.window_size);
            Task::batch([hypr_float(true), window::resize(id, MINI)])
        } else {
            let back = self.normal.take().unwrap_or(self.window_size);
            Task::batch([hypr_float(false), window::resize(id, back)])
        }
    }

    fn on_key(&mut self, k: Key) -> Task<Message> {
        if self.page() == Page::Music {
            return self.music_key(k);
        }
        if self.page() != Page::Video
            || self.video.menu.is_some()
            || self.url.is_some()
            || self.app_menu
        {
            return Task::none();
        }
        let poke = Task::done(Message::Video(V::Poke));
        let t = match k {
            Key::Toggle => Message::Video(V::Toggle),
            Key::Back5 => Message::Video(V::SeekBy(-5.0)),
            Key::Forward5 => Message::Video(V::SeekBy(5.0)),
            Key::Back10 => Message::Video(V::SeekBy(-10.0)),
            Key::Forward10 => Message::Video(V::SeekBy(10.0)),
            Key::Louder => Message::Video(V::VolumeBy(0.05)),
            Key::Softer => Message::Video(V::VolumeBy(-0.05)),
            Key::Mute => Message::Video(V::ToggleMute),
            Key::Fullscreen => Message::Fullscreen(!self.fullscreen),
            Key::Subtitles => Message::Video(V::CycleSubs),
            Key::Slower => Message::Video(V::SpeedStep(false)),
            Key::Faster => Message::Video(V::SpeedStep(true)),
            Key::Next => Message::Video(V::Next),
            Key::Previous => Message::Video(V::Previous),
            Key::FrameBack => Message::Video(V::FrameStep(false)),
            Key::FrameForward => Message::Video(V::FrameStep(true)),
            Key::Screenshot => Message::Video(V::Screenshot),
            Key::Rotate => Message::Video(V::Rotate),
            Key::Home => Message::Video(V::SeekHome),
            Key::End => Message::Video(V::SeekEnd),
            Key::Escape => {
                // the press that closed a bar menu (libewe's spent key, app-side)
                if self.menu_closed_on == Some(crate::runtime::presses()) {
                    return Task::none();
                }
                if self.fullscreen {
                    Message::Fullscreen(false)
                } else if self.mini {
                    Message::Mini(false)
                } else {
                    return Task::none();
                }
            }
            Key::Tenth(n) => Message::Video(V::SeekTenth(n)),
        };
        Task::batch([poke, Task::done(t)])
    }

    fn on_mpris(&mut self, c: MprisCommand) -> Task<Message> {
        if self.page() == Page::Music
            && !matches!(c.action, "fullscreen" | "open-uri" | "raise" | "quit")
        {
            return self.music_mpris(&c);
        }
        let num = c.value.as_ref().and_then(|v| v.as_f64());
        let video = self.page() == Page::Video;
        let to_video = |msg: V| {
            if video {
                Task::done(Message::Video(msg))
            } else {
                Task::none()
            }
        };
        match c.action {
            "play" => to_video(V::Play),
            "pause" => to_video(V::Pause),
            "play-pause" => to_video(V::Toggle),
            "stop" => to_video(V::Stop),
            "next" => to_video(V::Next),
            "previous" => to_video(V::Previous),
            "seek" => num
                .map(|d| to_video(V::SeekBy(d)))
                .unwrap_or_else(Task::none),
            "set-position" => num
                .map(|t| to_video(V::SeekTo(t)))
                .unwrap_or_else(Task::none),
            "volume" => num
                .map(|v| to_video(V::Volume(v)))
                .unwrap_or_else(Task::none),
            "rate" => num
                .map(|r| to_video(V::Speed(r)))
                .unwrap_or_else(Task::none),
            "fullscreen" => match c.value.as_ref().and_then(|v| v.as_bool()) {
                Some(on) => self.set_fullscreen(on),
                None => Task::none(),
            },
            "open-uri" => match c.value.as_ref().and_then(|v| v.as_str()) {
                Some(u) if u.starts_with("file://") => {
                    let path = percent_decode(&u[7..]);
                    open_targets(vec![path], Vec::new(), false)
                }
                Some(u) => open_targets(Vec::new(), vec![u.to_string()], false),
                None => Task::none(),
            },
            "raise" => self
                .window
                .map(window::gain_focus)
                .unwrap_or_else(Task::none),
            "quit" => ewe::app::exit(),
            _ => Task::none(),
        }
    }

    fn app_scene(&mut self, scene: &str) -> Task<Message> {
        match scene {
            "url" => Task::done(Message::UrlDialog(true)),
            "app-menu" => Task::done(Message::AppMenu(true)),
            "mini" => Task::done(Message::Mini(true)),
            "drop" => {
                self.dropping = true;
                Task::none()
            }
            s if s.starts_with("music") => {
                self.state.mode = Mode::Music;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    // --- the view -----------------------------------------------------------------------

    fn header(&self) -> Element<'_, Message> {
        let tk = ewe::theme::tokens();
        let s = &tk.size;
        let name = row![
            icon("play")
                .into_text()
                .class(style::ink(tk.color.accent_text)),
            // in a narrow window the name ends in an ellipsis, then only the mark is left
            ewe::widget::ellipsis::ellipsis("ewe Player")
                .size(s.font_md)
                .line_height(style::px(s.line_md))
                .font(style::weight(ewe::iced::font::Weight::Semibold)),
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
        let mode = segmented(
            [
                Segment::new(Mode::Video, "Video"),
                Segment::new(Mode::Music, "Music"),
            ],
            self.state.mode,
        )
        .size(ewe::widget::ControlSize::Sm)
        .on_change(Message::Mode);
        let open = icon_button("folder-open", "Open files (Ctrl+O)").on_press(Message::OpenFiles);
        let more =
            container(icon_button("ellipsis", "Menu").on_press(Message::AppMenu(!self.app_menu)))
                .id(MENU_BUTTON);
        // the name gives way first (`flex: 0 1 auto`); the switch, Open and ⋯ keep their room
        let lead = row![
            crate::widget::shrink::shrink(name),
            container(mode).padding(ewe::iced::Padding {
                left: s.space_s,
                ..Default::default()
            }),
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        let bar = row![lead, open, more]
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .height(Length::Fill);
        let bar = container(bar)
            .height(s.bar_height - tk.shape.border_1)
            .padding(ewe::iced::Padding {
                right: s.space_s,
                left: s.space_md,
                ..Default::default()
            })
            .class(style::header());
        column![
            bar,
            container(Space::new())
                .width(Length::Fill)
                .height(tk.shape.border_1)
                .class(style::rule())
        ]
        .into()
    }

    fn app_menu_card(&self) -> ewe::widget::Menu<'_, Message> {
        let mut m = menu()
            .item(
                menu_item("Open files…")
                    .icon("folder-open")
                    .shortcut(["Ctrl", "O"])
                    .on_press(Message::OpenFiles),
            )
            .item(
                menu_item("Open folder…")
                    .icon("folder")
                    .on_press(Message::OpenFolder),
            )
            .item(
                menu_item("Open URL…")
                    .icon("link")
                    .shortcut(["Ctrl", "L"])
                    .on_press(Message::UrlDialog(true)),
            )
            .item(
                menu_item("Open playlist…")
                    .icon("list-music")
                    .on_press(Message::OpenPlaylist),
            );
        // "Send to <phone>": the video on screen (a local file; not in the music view)
        let playing = (self.page() == Page::Video)
            .then(|| self.item())
            .flatten()
            .filter(|i| !i.remote && i.path.starts_with('/'));
        if playing.is_some() && !self.phones.is_empty() {
            if let [only] = self.phones.as_slice() {
                m = m.item(
                    menu_item(format!("Send to {}", only.name))
                        .icon("smartphone")
                        .on_press(Message::SendTo(only.clone())),
                );
            } else {
                m = m.item(
                    menu_item("Send to phone")
                        .icon("smartphone")
                        .submenu(menu().items(self.phones.iter().map(|p| {
                            menu_item(p.name.clone())
                                .icon("smartphone")
                                .on_press(Message::SendTo(p.clone()))
                        }))),
                );
            }
        }
        m.divider()
            .item(
                menu_item("Rescan music")
                    .icon("rotate-cw")
                    .on_press(Message::Rescan),
            )
            .item(
                menu_item("About ewe Player")
                    .icon("info")
                    .on_press(Message::About),
            )
    }

    fn url_dialog(&self) -> Option<ewe::widget::Dialog<'_, Message>> {
        let value = self.url.as_ref()?;
        let field = text_field("https://…", value.clone())
            .label("Address")
            .icon("link")
            .mono(true)
            .id(URL_FIELD)
            .on_input(Message::UrlText)
            .on_submit(Message::UrlOpen)
            .on_clear(Message::UrlText(String::new()))
            .on_escape(Message::UrlDialog(false));
        Some(
            dialog("Open a web address")
                .description(
                    "A page with a video on it (YouTube, Twitch, news sites…), or a link to a video, a song or a stream.",
                )
                .push(field)
                .secondary_action("Cancel", Message::UrlDialog(false))
                .primary_action("Open", Message::UrlOpen)
                .on_close(Message::UrlDialog(false)),
        )
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Files, folders (their media), `.m3u` lists and links → items, on a worker.
pub fn open_targets(paths: Vec<String>, urls: Vec<String>, append: bool) -> Task<Message> {
    ewe::desktop::blocking(move || expand(&paths, &urls, append))
        .map(|o| Message::Opened(Box::new(o)))
}

/// `openTargets`' rules (the blocking part): lists read, folders listed, links kept.
pub fn expand(paths: &[String], urls: &[String], append: bool) -> Opened {
    let is_list = |p: &str| {
        let l = p.to_lowercase();
        l.ends_with(".m3u") || l.ends_with(".m3u8")
    };
    let lists: Vec<&String> = paths.iter().filter(|p| is_list(p)).collect();
    let rest: Vec<String> = paths.iter().filter(|p| !is_list(p)).cloned().collect();
    let files = ewe_player_core::folder::expand(&rest);
    let mut items: Vec<MediaItem> = files
        .iter()
        .map(|f| {
            let name = media::base_name(&f.path).to_string();
            let kind = if f.kind == "audio" {
                media::Kind::Audio
            } else {
                media::Kind::Video
            };
            MediaItem {
                path: f.path.clone(),
                name,
                kind,
                remote: false,
                title: None,
                thumbnail: None,
                duration: None,
            }
        })
        .collect();
    let mut problems = Vec::new();
    for list in &lists {
        match ewe_player_core::playlist::load(std::path::Path::new(list)) {
            Ok(entries) => {
                for e in entries {
                    let Some(mut item) = media::to_media_item(&e.path) else {
                        continue;
                    };
                    // a link's #EXTINF title is all it has until it is opened
                    if item.remote {
                        item.title = e.title.filter(|t| !t.trim().is_empty());
                        item.duration = e.duration.filter(|d| *d > 0.0);
                    }
                    items.push(item);
                }
            }
            Err(_) => problems.push(format!("Could not read {}", media::base_name(list))),
        }
    }
    for u in urls {
        if let Some(item) = media::to_media_item(u) {
            items.push(item);
        }
    }
    let single = (rest.len() == 1 && lists.is_empty() && urls.is_empty() && files.len() == 1)
        .then(|| files[0].path.clone());
    let folder = match single {
        Some(p) if !append => {
            let mut sib: Vec<MediaItem> =
                ewe_player_core::folder::media_in(std::path::Path::new(media::dir_name(&p)))
                    .into_iter()
                    .map(|f| {
                        let name = media::base_name(&f.path).to_string();
                        let kind = if f.kind == "audio" {
                            media::Kind::Audio
                        } else {
                            media::Kind::Video
                        };
                        MediaItem {
                            path: f.path,
                            name,
                            kind,
                            remote: false,
                            title: None,
                            thumbnail: None,
                            duration: None,
                        }
                    })
                    .collect();
            media::sort_media(&mut sib);
            sib
        }
        _ => Vec::new(),
    };
    Opened {
        items,
        append,
        folder,
        problems,
        asked: paths.len() + urls.len(),
    }
}

/// The mini player floats on Hyprland (Super+V's dispatcher; read the state first, the
/// dispatcher only toggles) — only when this window is the active one.
fn hypr_float(on: bool) -> Task<Message> {
    ewe::desktop::blocking(move || {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
            return;
        }
        let Ok(out) = std::process::Command::new("hyprctl")
            .args(["-j", "activewindow"])
            .output()
        else {
            return;
        };
        let Ok(active) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
            return;
        };
        if active["pid"].as_u64() != Some(u64::from(std::process::id()))
            || active["floating"].as_bool() == Some(on)
        {
            return;
        }
        let _ = std::process::Command::new("hyprctl")
            .args(["dispatch", "hl.dsp.window.float({ action = \"toggle\" })"])
            .output();
    })
    .map(|()| Message::Nothing)
}

fn places() -> Places {
    let music = ewe_player_core::library::roots()
        .into_iter()
        .next()
        .unwrap_or_else(|| ewe_player_core::userdirs::user_dir("MUSIC", "Music"));
    Places {
        playlists: music.join("Playlists"),
        music,
        videos: ewe_player_core::userdirs::user_dir("VIDEOS", "Videos"),
    }
}

pub(crate) fn media_filter() -> ewe::dialog::FileFilter {
    let mut f = ewe::dialog::FileFilter::new("Video and music");
    for ext in [
        "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts",
        "ogv", "3gp", "mp3", "flac", "ogg", "oga", "opus", "wav", "m4a", "aac", "wma", "aiff",
        "mka", "m3u", "m3u8",
    ] {
        f = f.glob(format!("*.{ext}"));
    }
    f
}

impl App for Player {
    type Message = Message;
    const ID: &'static str = ID;
    const NAME: &'static str = "ewe Player";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn settings() -> ewe::app::Settings {
        ewe::app::Settings {
            size: Size::new(1000.0, 640.0),
            // no minimum: Hyprland gives a tiled window its tile whatever it asks
            min_size: None,
            ..Default::default()
        }
    }

    fn init(core: &Core) -> (Self, Task<Message>) {
        let mut p = Player::new(PlayerState::default(), core.window_size);
        p.loaded = false;
        p.window = core.window;
        let args = &core.args;
        let launch = Launch::parse(args.raw.iter(), &args.cwd);
        p.scene = launch
            .flags
            .iter()
            .find_map(|f| {
                f.strip_prefix("--scene=")
                    .or_else(|| f.strip_prefix("--shot="))
            })
            .map(str::to_string);
        let w = args
            .value("--shot-width")
            .and_then(|v| v.parse::<f32>().ok());
        let h = args
            .value("--shot-height")
            .and_then(|v| v.parse::<f32>().ok());
        if w.is_some() || h.is_some() {
            p.shot = Some((w, h));
        }
        p.pending.push(launch);
        // MPRIS: the name appears a moment later; method calls come back as messages
        p.mpris = Some(crate::services::mpris::start(ID, "ewe Player"));
        // the prefs file; 0.8.1's localStorage brought over once when there is none
        let read = ewe::desktop::blocking(|| (crate::import::load(ID), places()))
            .map(|(s, pl)| Message::Started(Box::new(s), pl));
        let support =
            ewe::desktop::blocking(ewe_player_core::support::cached).map(Message::Support);
        (p, Task::batch([read, support]))
    }

    fn update(&mut self, _core: &Core, message: Message) -> Task<Message> {
        match message {
            Message::Started(state, places) => {
                self.state = *state;
                self.places = places;
                self.loaded = true;
                let mut tasks = Vec::new();
                if let Some(scene) = self.scene.clone() {
                    tasks.push(self.app_scene(&scene));
                }
                for l in std::mem::take(&mut self.pending) {
                    tasks.push(self.handle_launch(l));
                }
                tasks.push(self.refresh_phones());
                // the music library: the index, then a scan (0.8.1 read it at start too)
                tasks.push(self.music.start());
                Task::batch(tasks)
            }
            Message::Handles(display, surface) => {
                video::session::DISPLAY.store(display as u64, std::sync::atomic::Ordering::Relaxed);
                self.handles = Some((display, surface));
                // drops from other apps, on the same connection (libewe ask 1)
                crate::playlist::drop::attach(display);
                // a video asked for before the window was up starts now
                if self.page() == Page::Video
                    && self.video.session.is_none()
                    && self.video.sid == 0
                    && self.item().is_some()
                {
                    return self.load_current();
                }
                Task::none()
            }
            Message::NoSurface => {
                self.no_surface = true;
                // a video asked for before the window was up plays its sound, and says why
                if self.page() == Page::Video
                    && self.video.session.is_none()
                    && self.video.sid == 0
                    && self.item().is_some()
                {
                    return self.load_current();
                }
                Task::none()
            }
            Message::Launch(l) => self.handle_launch(l),
            Message::Opened(o) => self.opened(*o),
            Message::Mode(mode) => {
                if mode == self.state.mode {
                    return Task::none();
                }
                let entered = if mode == Mode::Music {
                    self.close_video();
                    self.state.mode = mode;
                    self.music_enter()
                } else {
                    self.music_leave();
                    Task::none()
                };
                self.state.mode = mode;
                let t = if mode == Mode::Video && !self.video.queue.is_empty() {
                    self.load_current()
                } else {
                    Task::none()
                };
                Task::batch([entered, t, self.save_state()])
            }
            Message::OpenFiles => {
                self.app_menu = false;
                self.video.menu = None;
                let folder = if self.state.mode == Mode::Music {
                    &self.places.music
                } else {
                    &self.places.videos
                };
                let req = ewe::dialog::OpenRequest::new("Open")
                    .multiple(true)
                    .folder(folder.clone())
                    .filter(media_filter())
                    .filter(ewe::dialog::FileFilter::new("All files").glob("*"));
                ewe::dialog::open_file(req).map(Message::Picked)
            }
            Message::OpenFolder => {
                self.app_menu = false;
                self.video.menu = None;
                let req = ewe::dialog::OpenRequest::new("Open folder")
                    .directory(true)
                    .folder(self.places.videos.clone());
                ewe::dialog::open_folder(req).map(Message::FolderPicked)
            }
            Message::OpenPlaylist => {
                self.app_menu = false;
                let req = ewe::dialog::OpenRequest::new("Open playlist")
                    .folder(self.places.playlists.clone())
                    .filter(
                        ewe::dialog::FileFilter::new("Playlists")
                            .glob("*.m3u")
                            .glob("*.m3u8"),
                    );
                ewe::dialog::open_file(req).map(Message::Picked)
            }
            Message::Picked(Some(paths)) if !paths.is_empty() => open_targets(
                paths
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                Vec::new(),
                false,
            ),
            Message::Picked(_) => Task::none(),
            Message::FolderPicked(Some(p)) => {
                open_targets(vec![p.to_string_lossy().into_owned()], Vec::new(), false)
            }
            Message::FolderPicked(None) => Task::none(),
            Message::UrlDialog(open) => {
                self.app_menu = false;
                self.video.menu = None;
                if open {
                    self.url.get_or_insert_with(String::new);
                    return focus::to(URL_FIELD);
                }
                self.url = None;
                Task::none()
            }
            Message::UrlText(t) => {
                if let Some(u) = &mut self.url {
                    *u = t;
                }
                Task::none()
            }
            Message::UrlOpen => {
                let text = self.url.take().unwrap_or_default().trim().to_string();
                if !is_remote_url(&text) {
                    if !text.is_empty() {
                        self.toasts
                            .push(toast("That is not a web address").icon("triangle-alert"));
                    }
                    return Task::none();
                }
                open_targets(Vec::new(), vec![text], false)
            }
            Message::AppMenu(open) => {
                self.app_menu = open;
                if open {
                    return self.refresh_phones();
                }
                Task::none()
            }
            Message::Rescan => {
                self.app_menu = false;
                self.music.rescan()
            }
            Message::About => {
                self.app_menu = false;
                self.toast(format!(
                    "ewe Player {} — GStreamer, on libewe",
                    env!("CARGO_PKG_VERSION")
                ));
                Task::none()
            }
            Message::Fullscreen(on) => self.set_fullscreen(on),
            Message::Mini(on) => self.set_mini(on),
            Message::Video(v) => self.update_video(v),
            Message::Music(msg) => self.update_music(msg),
            Message::Key(k) => self.on_key(k),
            Message::Mpris(c) => self.on_mpris(c),
            Message::Support(s) => {
                self.support = Some(s);
                Task::none()
            }
            Message::Toast(e) => match self.toasts.update(e) {
                Some(m) => Task::done(m),
                None => Task::none(),
            },
            Message::ToastDanger(t) => {
                self.toast_danger(t);
                Task::none()
            }
            Message::OpenPath(p) => ewe::desktop::open(p).map(|_| Message::Nothing),
            Message::SaveTick(seq) => {
                if seq != self.save_seq {
                    return Task::none();
                }
                let state = self.state.clone();
                ewe::desktop::blocking(move || {
                    if let Err(e) = state.save(ID) {
                        eprintln!("ewe-player: could not save the prefs: {e}");
                    }
                })
                .map(|()| Message::Nothing)
            }
            Message::Phones(p) => {
                self.phones = p;
                Task::none()
            }
            Message::SendTo(phone) => {
                self.app_menu = false;
                let Some(it) = self.item().filter(|i| !i.remote).cloned() else {
                    return Task::none();
                };
                self.toasts
                    .push(toast(format!("Sending to {}…", phone.name)).busy());
                let paths = vec![PathBuf::from(&it.path)];
                let id = phone.id.clone();
                ewe::desktop::blocking(move || ewe_player_core::phone::send(&id, &paths))
                    .map(move |o| Message::Sent(phone.clone(), o, 1))
            }
            Message::Sent(phone, o, asked) => {
                let to = if o.name.is_empty() {
                    phone.name.clone()
                } else {
                    o.name.clone()
                };
                if !o.ok || o.sent == 0 {
                    self.toast_danger(if o.message.is_empty() {
                        format!("Could not send to {to}")
                    } else {
                        o.message.clone()
                    });
                } else if o.failed > 0 {
                    let sent = if o.sent == 1 {
                        "Sent to".to_string()
                    } else {
                        format!("Sent {} files to", o.sent)
                    };
                    self.toast(format!(
                        "{sent} {to}; {} of {asked} could not be sent",
                        o.failed
                    ));
                } else {
                    self.toasts.push(toast(format!("Sent to {to}")).success());
                }
                Task::none()
            }
            Message::Resized(size) => {
                self.window_size = size;
                Task::none()
            }
            Message::Quit => ewe::app::exit(),
            Message::Nothing => Task::none(),
            Message::Panel(m) => self.update_panel(m),
            Message::Start(m) => self.update_start(m),
            Message::Drop(crate::playlist::drop::Event::Hover(on)) => {
                self.dropping = on;
                Task::none()
            }
            Message::Drop(crate::playlist::drop::Event::Dropped { paths, urls }) => {
                self.dropping = false;
                open_targets(paths, urls, false)
            }
            Message::Picture(key, picture) => {
                self.pictures.insert(key, picture);
                Task::none()
            }
        }
    }

    fn view<'a>(&'a self, core: &'a Core) -> Element<'a, Message> {
        let _ = core;
        let body: Element<'_, Message> = match self.page() {
            Page::Start => start::view(self),
            Page::Video => self.video_view(),
            Page::Music => music::view(self),
        };
        // "Drop to play" over the page while a drag from another app is over the window
        let body: Element<'_, Message> = if self.dropping {
            ewe::iced::widget::stack![body, crate::playlist::drop_hint()].into()
        } else {
            body
        };
        let root: Element<'_, Message> = if self.fullscreen || self.mini {
            body
        } else {
            column![self.header(), body].into()
        };
        let open = self.app_menu.then(|| {
            (
                MenuAt::Widget(ewe::iced::widget::Id::new(MENU_BUTTON)),
                self.app_menu_card(),
            )
        });
        let root = menu_at(root, open)
            .placement(Placement::BelowEnd)
            .on_close(Message::AppMenu(false));
        let root = toaster(root, &self.toasts, Message::Toast);
        let root = modal(root, self.url_dialog());
        match self.shot {
            // a smaller root inside cage's fixed output (`--shot-width` / `--shot-height`)
            Some(_) => {
                // the rest of the output painted BESIDE and BELOW the root, never under it:
                // the stage is a hole the video's sub-surface shows through
                let size = self.root_size();
                let rest = || {
                    container(Space::new())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .class(style::fill(|c| c.surface_base))
                };
                column![
                    row![
                        container(root).width(size.width).height(size.height),
                        rest().height(size.height)
                    ],
                    rest()
                ]
                .into()
            }
            None => root,
        }
    }

    fn title(&self) -> String {
        if self.mini {
            "ewe Player — Mini".into()
        } else if let Some(t) = (self.page() == Page::Music)
            .then(|| self.music.current())
            .flatten()
        {
            // the music view's song (`document.title` in 0.8.1)
            if t.artist.is_empty() {
                t.title.clone()
            } else {
                format!("{} · {}", t.title, t.artist)
            }
        } else {
            "ewe Player".into()
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            video::session::subscription().map(|(id, e)| Message::Video(V::Event(id, e))),
            crate::services::mpris::subscription().map(Message::Mpris),
            self.toasts.subscription().map(Message::Toast),
            window::resize_events().map(|(_, s)| Message::Resized(s)),
            self.music.subscription(),
        ];
        // drops from other apps, the start screen's recents, pictures made on the worker
        subs.push(crate::playlist::drop::subscription().map(Message::Drop));
        subs.push(start::subscription(self));
        subs.push(crate::pictures::subscription(self));
        Subscription::batch(subs)
    }

    fn activate(&mut self, _core: &Core, args: Args) -> Task<Message> {
        let l = Launch::parse(args.raw.iter(), &args.cwd);
        self.handle_launch(l)
    }

    fn shortcuts(&self) -> Shortcuts<Message> {
        let k = |keys: &str, key: Key| Shortcut::new(keys, Message::Key(key));
        let mut list = vec![
            Shortcut::new("Ctrl+O", Message::OpenFiles),
            Shortcut::new("Ctrl+L", Message::UrlDialog(true)),
            Shortcut::new("Ctrl+1", Message::Mode(Mode::Video)),
            Shortcut::new("Ctrl+2", Message::Mode(Mode::Music)),
            Shortcut::new("Ctrl+Q", Message::Quit).global(),
            // the music view's search (a no-op elsewhere)
            Shortcut::new("Ctrl+F", Message::Music(music::Msg::FocusSearch)),
            Shortcut::new("/", Message::Music(music::Msg::FocusSearch)),
            k("Space", Key::Toggle),
            k("K", Key::Toggle),
            k("Left", Key::Back5),
            k("Right", Key::Forward5),
            k("J", Key::Back10),
            k("L", Key::Forward10),
            k("Up", Key::Louder),
            k("Down", Key::Softer),
            k("M", Key::Mute),
            k("F", Key::Fullscreen),
            k("C", Key::Subtitles),
            k("[", Key::Slower),
            k("]", Key::Faster),
            k("N", Key::Next),
            k("P", Key::Previous),
            k(",", Key::FrameBack),
            k(".", Key::FrameForward),
            k("S", Key::Screenshot),
            k("R", Key::Rotate),
            k("Home", Key::Home),
            k("End", Key::End),
            k("Esc", Key::Escape),
        ];
        for n in 0..=9u8 {
            list.push(k(&n.to_string(), Key::Tenth(n)));
        }
        Shortcuts::new(list)
    }

    fn window_opened(&mut self, _core: &Core, w: &Window) -> Task<Message> {
        self.window = Some(w.id);
        self.window_size = w.size;
        ewe_app_core::trace::mark("window");
        window::run(w.id, |win| {
            use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
            let d = match win.display_handle().map(|h| h.as_raw()) {
                Ok(RawDisplayHandle::Wayland(h)) => h.display.as_ptr() as usize,
                _ => 0,
            };
            let s = match win.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Wayland(h)) => h.surface.as_ptr() as usize,
                _ => 0,
            };
            (d, s)
        })
        .map(|(d, s)| {
            if d != 0 && s != 0 {
                Message::Handles(d, s)
            } else {
                Message::NoSurface
            }
        })
    }

    fn window_closed(&mut self, _core: &Core, _w: Window) -> Task<Message> {
        self.close_video();
        // hypridle keeps a cookie until UnInhibit, whoever dies: the release lands before
        // the process ends (a short wait: a bus that does not answer cannot hold the exit)
        self.inhibitor.release_blocking(Duration::from_millis(500)); // ewe-lint: allow
        let state = self.state.clone();
        let _ = state.save(ID);
        Task::none()
    }
}
