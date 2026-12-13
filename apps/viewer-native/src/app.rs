//! The app: tabs (one document each), the start screen, opening (the portal's
//! picker, drops, a second launch), the app menu, keys, the page memory and the
//! small settings. Every tab owns a [`View`]; a view speaks [`TabMsg`] and asks
//! the app for what is not its own through [`Out`] (open another file, retitle
//! its tab, remember a position, a toast). Nothing here touches the disk: every
//! call is a `Task`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ewe::app::{App, Args, Core, Settings as WindowSettings};
use ewe::iced::keyboard::{self, Key, Modifiers, key::Named};
use ewe::iced::{Size, Subscription, Task, event, window};
use ewe::prelude::*;
use ewe::widget::{ToastEvent, ToastId, Toasts, toast};
use ewe_viewer_core::files::{self, RecentDoc};
use ewe_viewer_core::kinds::DocKind;
use ewe_viewer_core::memory::{self, Memory, Position};

use crate::phone::{self, Phone, SendOutcome};
use crate::settings::Settings;
use crate::view::{self, book, comic, image, office, other, pdf, text};

/// The window's first size (the old `SPEC`: 1000 × 700).
pub const WINDOW: Size = Size::new(1000.0, 700.0);

/// How long a position waits before it is written (`savePosition`'s 800 ms).
const SAVE_AFTER: Duration = Duration::from_millis(800); // ewe-lint: allow

pub type TabId = u64;

/// What a view asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Open another file in a tab (a link to a local file).
    Open(PathBuf),
    /// The tab's better title (a PDF's Title).
    Title(String),
    /// The tab now shows another file (the picture view stepping).
    Path(PathBuf),
    /// Close this tab (moved to the Trash, a password refused).
    Close,
    /// A short message; `true` = it went wrong.
    Toast(String, bool),
    /// Where the person is in this file.
    Remember(PathBuf, Position),
    /// The small settings changed.
    Settings(Settings),
    /// The file was read: Recent in the file picker.
    Recent(PathBuf, Option<String>),
    /// Ask which app should open this file.
    OpenWith(PathBuf),
    /// Send this file to that phone ("Send to <phone>").
    SendTo(Phone, PathBuf),
    /// A menu that offers phones is about to open: ask who is in reach.
    AskPhones,
}

/// What a view sees of the app while it builds or updates.
#[derive(Debug, Clone, Copy)]
pub struct Ctx<'a> {
    /// The room the view has (below the header), logical pixels.
    pub size: Size,
    /// The window's scale factor (device pixels per logical pixel).
    pub scale: f32,
    pub memory: &'a Memory,
    pub settings: &'a Settings,
    pub active: bool,
    /// The phones in reach, as last asked ("Send to <phone>").
    pub phones: &'a [Phone],
}

/// One tab's view.
#[derive(Debug)]
pub enum View {
    Pdf(Box<pdf::PdfView>),
    Image(Box<image::ImageView>),
    Text(Box<text::TextView>),
    Other(Box<other::OtherView>),
    Book(Box<book::BookView>),
    Docx(Box<office::docx::DocxView>),
    Sheet(Box<office::sheet::SheetView>),
    Comic(Box<comic::ComicView>),
}

/// A view's own messages.
#[derive(Debug, Clone)]
pub enum TabMsg {
    Pdf(pdf::Msg),
    Image(image::Msg),
    Text(text::Msg),
    Other(other::Msg),
    Book(book::Msg),
    Docx(office::docx::Msg),
    Sheet(office::sheet::Msg),
    Comic(comic::Msg),
}

/// One open document.
#[derive(Debug)]
pub struct Tab {
    pub id: TabId,
    /// The file it was opened with.
    pub path: PathBuf,
    /// The file it shows now (a picture view steps through its folder).
    pub shown: PathBuf,
    pub kind: DocKind,
    pub title: String,
    pub flags: Vec<String>,
    pub view: View,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(TabId, Box<TabMsg>),
    Select(TabId),
    Close(TabId),
    CloseOthers(TabId),
    CopyPath(TabId),
    /// A tab's right-click menu (`None` closes it).
    TabMenu(Option<TabId>),
    /// Open… (the portal's picker).
    Browse,
    Picked(Option<Vec<PathBuf>>),
    /// Paths and the flags that came with them.
    Open(Vec<PathBuf>, Vec<String>),
    /// A tab's file is not there: it closes with a toast.
    Missing(TabId),
    Recents(Vec<RecentDoc>),
    Loaded(Box<(Memory, Settings)>),
    SaveMemory(u64),
    About(bool),
    OpenWith,
    ShowInFolder,
    Dropped(Vec<PathBuf>),
    Toast(ToastEvent),
    Key(Key, Option<char>, Modifiers, bool),
    Resized(Size),
    Rescaled(f32),
    /// A warning toast.
    Notice(String),
    /// Ask `ewe-mobile` who is in reach (a menu that offers phones is near).
    AskPhones,
    Phones(Vec<Phone>),
    /// Send to <phone>, and how it went.
    SendTo(Phone, Vec<PathBuf>),
    Sent(Phone, usize, Option<ToastId>, SendOutcome),
    Done,
}

pub struct Viewer {
    pub tabs: Vec<Tab>,
    pub selected: Option<TabId>,
    next: TabId,
    pub toasts: Toasts<Message>,
    pub memory: Memory,
    pub settings: Settings,
    loaded: bool,
    /// Launches that came before the memory was read.
    waiting: Vec<(Vec<PathBuf>, Vec<String>)>,
    save_gen: u64,
    pub recents: Vec<RecentDoc>,
    pub about: bool,
    pub tab_menu: Option<TabId>,
    pub size: Size,
    pub scale: f32,
    /// `--shot-width` / `--shot-height`: the root laid out at this size.
    pub shot_size: (Option<f32>, Option<f32>),
    pub shot: Option<String>,
    open_with_flag: bool,
    /// The phones in reach, as last asked, and whether an ask is out.
    pub phones: Vec<Phone>,
    asking_phones: bool,
}

impl std::fmt::Debug for Viewer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Viewer")
            .field("tabs", &self.tabs.len())
            .finish()
    }
}

impl Viewer {
    /// An app with no tabs and nothing read (tests, screenshots).
    pub fn new(size: Size) -> Viewer {
        Viewer {
            tabs: Vec::new(),
            selected: None,
            next: 1,
            toasts: Toasts::new(),
            memory: Memory::new(),
            settings: Settings::default(),
            loaded: true,
            waiting: Vec::new(),
            save_gen: 0,
            recents: Vec::new(),
            about: false,
            tab_menu: None,
            size,
            scale: 1.0,
            shot_size: (None, None),
            shot: None,
            open_with_flag: false,
            phones: Vec::new(),
            asking_phones: false,
        }
    }

    /// The root's size (the window, or the `--shot-width` root).
    pub fn root(&self) -> Size {
        Size::new(
            self.shot_size.0.unwrap_or(self.size.width),
            self.shot_size.1.unwrap_or(self.size.height),
        )
    }

    /// The room under the header.
    pub fn body(&self) -> Size {
        let s = &ewe::theme::tokens().size;
        let r = self.root();
        Size::new(r.width, (r.height - s.bar_height).max(0.0))
    }

    pub fn ctx(&self, active: bool) -> Ctx<'_> {
        Ctx {
            size: self.body(),
            scale: self.scale,
            memory: &self.memory,
            settings: &self.settings,
            active,
            phones: &self.phones,
        }
    }

    pub fn current(&self) -> Option<&Tab> {
        self.selected
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
    }

    /// Open these paths in tabs: a path already open selects its tab.
    pub fn open(&mut self, paths: Vec<PathBuf>, flags: Vec<String>) -> Task<Message> {
        if !self.loaded {
            self.waiting.push((paths, flags));
            return Task::none();
        }
        let mut tasks = Vec::new();
        let mut target = None;
        for path in paths {
            if let Some(t) = self.tabs.iter().find(|t| t.shown == path || t.path == path) {
                target.get_or_insert(t.id);
                continue;
            }
            let id = self.next;
            self.next += 1;
            let kind = DocKind::of(&path);
            let title = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let ctx = self.ctx(true);
            let (view, task) = make_view(kind, &path, &flags, &ctx);
            tasks.push(task.map(move |m| Message::Tab(id, Box::new(m))));
            // the tab opens at once and the file is checked behind it
            let p = path.clone();
            tasks.push(
                ewe::desktop::blocking(move || files::stat(&p).exists).map(move |ok| {
                    if ok {
                        Message::Done
                    } else {
                        Message::Missing(id)
                    }
                }),
            );
            self.tabs.push(Tab {
                id,
                shown: path.clone(),
                path,
                kind,
                title,
                flags: flags.clone(),
                view,
            });
            target.get_or_insert(id);
        }
        if let Some(id) = target {
            self.selected = Some(id);
        }
        if self.open_with_flag
            && let Some(shown) = self.current().map(|t| t.shown.clone())
        {
            // `--open-with`: the Open with card for the first file (scenes)
            self.open_with_flag = false;
            tasks.push(open_with(shown));
        }
        Task::batch(tasks)
    }

    fn close(&mut self, id: TabId) -> Task<Message> {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return Task::none();
        };
        self.tabs.remove(i);
        if self.selected == Some(id) {
            self.selected = self
                .tabs
                .get(i.min(self.tabs.len().saturating_sub(1)))
                .map(|t| t.id);
        }
        Task::batch([self.flush(), self.load_recents()])
    }

    fn cycle(&mut self, delta: i64) {
        let n = self.tabs.len() as i64;
        if n < 2 {
            return;
        }
        let i = self
            .tabs
            .iter()
            .position(|t| Some(t.id) == self.selected)
            .unwrap_or(0) as i64;
        self.selected = Some(self.tabs[((i + delta).rem_euclid(n)) as usize].id);
    }

    fn load_recents(&self) -> Task<Message> {
        ewe::desktop::blocking(|| files::recent_documents(24)).map(Message::Recents)
    }

    /// Write the memory now (a tab closed, the app quits).
    fn flush(&mut self) -> Task<Message> {
        self.save_gen += 1;
        let m = self.memory.clone();
        ewe::desktop::blocking(move || {
            let _ = memory::save(&m);
        })
        .map(|_| Message::Done)
    }

    /// Carry out what a view asked for.
    fn outs(&mut self, id: TabId, outs: Vec<Out>) -> Task<Message> {
        let mut tasks = Vec::new();
        for out in outs {
            match out {
                Out::Open(p) => tasks.push(self.open(vec![p], Vec::new())),
                Out::Title(t) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.title = t;
                    }
                }
                Out::Path(p) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.shown = p;
                    }
                }
                Out::Close => tasks.push(self.close(id)),
                Out::Toast(words, bad) => {
                    let t = toast(words);
                    self.toasts.push(if bad { t.danger() } else { t });
                }
                Out::Remember(path, pos) => {
                    self.memory
                        .remember(&path, pos, chrono::Utc::now().timestamp_millis());
                    self.save_gen += 1;
                    let generation = self.save_gen;
                    tasks.push(Task::future(async move {
                        tokio::time::sleep(SAVE_AFTER).await;
                        Message::SaveMemory(generation)
                    }));
                }
                Out::Settings(s) => {
                    self.settings = s.clone();
                    tasks.push(
                        ewe::desktop::blocking(move || {
                            let _ = ewe::desktop::app_state().save(Settings::NAME, &s);
                        })
                        .map(|_| Message::Done),
                    );
                }
                Out::Recent(path, mime) => tasks.push(
                    ewe::desktop::blocking(move || {
                        let _ = ewe_app_core::recent::add(
                            &ewe_app_core::recent::xbel_path(),
                            &path,
                            mime.as_deref(),
                            "ewe Viewer",
                            "ewe-viewer",
                            chrono::Utc::now(),
                        );
                    })
                    .map(|_| Message::Done),
                ),
                Out::OpenWith(p) => tasks.push(open_with(p)),
                Out::SendTo(phone, path) => tasks.push(self.send_to(phone, vec![path])),
                Out::AskPhones => tasks.push(self.ask_phones()),
            }
        }
        Task::batch(tasks)
    }

    fn update_tab(&mut self, id: TabId, msg: TabMsg) -> Task<Message> {
        let active = self.selected == Some(id);
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return Task::none();
        };
        let mut outs = Vec::new();
        let ctx = Ctx {
            size: self.body(),
            scale: self.scale,
            memory: &self.memory,
            settings: &self.settings,
            active,
            phones: &self.phones,
        };
        let task = match (&mut self.tabs[i].view, msg) {
            (View::Pdf(v), TabMsg::Pdf(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Pdf),
            (View::Image(v), TabMsg::Image(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Image),
            (View::Text(v), TabMsg::Text(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Text),
            (View::Other(v), TabMsg::Other(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Other),
            (View::Book(v), TabMsg::Book(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Book),
            (View::Docx(v), TabMsg::Docx(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Docx),
            (View::Sheet(v), TabMsg::Sheet(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Sheet),
            (View::Comic(v), TabMsg::Comic(m)) => v.update(m, &ctx, &mut outs).map(TabMsg::Comic),
            _ => Task::none(),
        };
        let task = task.map(move |m| Message::Tab(id, Box::new(m)));
        Task::batch([task, self.outs(id, outs)])
    }

    /// A key no widget took (or one a field took that is still ours).
    fn key(
        &mut self,
        key: Key,
        latin: Option<char>,
        mods: Modifiers,
        captured: bool,
    ) -> Task<Message> {
        if self.about || self.tab_menu.is_some() {
            return Task::none();
        }
        let ctrl = mods.control() || mods.logo();
        let letter = latin.map(|c| c.to_ascii_lowercase());
        if ctrl && !mods.alt() {
            match (&key, letter) {
                (_, Some('o')) | (_, Some('t')) if !mods.shift() => return browse(self),
                (_, Some('w')) => {
                    return match self.selected {
                        Some(id) => self.close(id),
                        None => ewe::app::exit(),
                    };
                }
                (_, Some('q')) => {
                    return Task::batch([self.flush(), ewe::app::exit()]);
                }
                (Key::Named(Named::Tab), _) => {
                    self.cycle(if mods.shift() { -1 } else { 1 });
                    return Task::none();
                }
                (Key::Named(Named::PageDown), _) => {
                    self.cycle(1);
                    return Task::none();
                }
                (Key::Named(Named::PageUp), _) => {
                    self.cycle(-1);
                    return Task::none();
                }
                (Key::Character(c), _) if !mods.shift() && self.tabs.len() > 1 => {
                    if let Some(n) = c
                        .chars()
                        .next()
                        .and_then(|c| c.to_digit(10))
                        .filter(|n| *n >= 1)
                    {
                        let t = if n == 9 {
                            self.tabs.last()
                        } else {
                            self.tabs.get(n as usize - 1)
                        };
                        if let Some(t) = t {
                            self.selected = Some(t.id);
                            return Task::none();
                        }
                    }
                }
                _ => {}
            }
        }
        let Some(id) = self.selected else {
            return Task::none();
        };
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return Task::none();
        };
        let press = view::Press {
            key,
            letter,
            mods,
            captured,
        };
        let mut outs = Vec::new();
        let ctx = Ctx {
            size: self.body(),
            scale: self.scale,
            memory: &self.memory,
            settings: &self.settings,
            active: true,
            phones: &self.phones,
        };
        let task = match &mut self.tabs[i].view {
            View::Pdf(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Pdf)),
            View::Image(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Image)),
            View::Text(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Text)),
            View::Other(_) => None,
            View::Book(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Book)),
            View::Docx(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Docx)),
            View::Sheet(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Sheet)),
            View::Comic(v) => v.key(&press, &ctx, &mut outs).map(|t| t.map(TabMsg::Comic)),
        };
        let task = task
            .unwrap_or_else(Task::none)
            .map(move |m| Message::Tab(id, Box::new(m)));
        Task::batch([task, self.outs(id, outs)])
    }

    /// Ask `ewe-mobile --status` (off the UI thread; one ask at a time).
    fn ask_phones(&mut self) -> Task<Message> {
        if self.asking_phones {
            return Task::none();
        }
        self.asking_phones = true;
        ewe::desktop::blocking(phone::status).map(Message::Phones)
    }

    /// Send files to a phone: a busy toast until it answers, then how it went.
    fn send_to(&mut self, phone: Phone, paths: Vec<PathBuf>) -> Task<Message> {
        let wait = self
            .toasts
            .push(toast(format!("Sending to {}…", phone.name)).busy());
        let asked = paths.len();
        let id = phone.id.clone();
        ewe::desktop::blocking(move || phone::send(&id, &paths))
            .map(move |o| Message::Sent(phone.clone(), asked, Some(wait), o))
    }
}

/// The view a kind opens in. Books, office documents and comics are the
/// phase-2 slices (docs/VIEWER-LIBEWE.md "Phase 2: the split"): until they land
/// they get the placeholder in `view::other`.
fn make_view(kind: DocKind, path: &Path, flags: &[String], ctx: &Ctx) -> (View, Task<TabMsg>) {
    match kind {
        DocKind::Pdf => {
            let (v, t) = pdf::PdfView::new(path.to_path_buf(), flags.to_vec(), ctx);
            (View::Pdf(Box::new(v)), t.map(TabMsg::Pdf))
        }
        DocKind::Image => {
            let (v, t) = image::ImageView::new(path.to_path_buf(), flags.to_vec(), ctx);
            (View::Image(Box::new(v)), t.map(TabMsg::Image))
        }
        DocKind::Epub => {
            let (v, t) = book::BookView::new(path.to_path_buf(), flags.to_vec(), ctx);
            (View::Book(Box::new(v)), t.map(TabMsg::Book))
        }
        DocKind::Comic => {
            let (v, t) = comic::ComicView::new(path.to_path_buf(), flags.to_vec(), ctx);
            (View::Comic(Box::new(v)), t.map(TabMsg::Comic))
        }
        DocKind::Text | DocKind::Markdown => {
            let (v, t) = text::TextView::new(path.to_path_buf(), flags.to_vec(), ctx);
            (View::Text(Box::new(v)), t.map(TabMsg::Text))
        }
        DocKind::Docx => {
            let (v, t) = office::docx::DocxView::new(path.to_path_buf(), ctx);
            (View::Docx(Box::new(v)), t.map(TabMsg::Docx))
        }
        DocKind::Sheet | DocKind::Csv => {
            let (v, t) = office::sheet::SheetView::new(path.to_path_buf(), flags.to_vec(), ctx);
            (View::Sheet(Box::new(v)), t.map(TabMsg::Sheet))
        }
        _ => {
            let (v, t) = other::OtherView::new(path.to_path_buf(), kind);
            (View::Other(Box::new(v)), t.map(TabMsg::Other))
        }
    }
}

/// Open… : the portal's picker with 0.8.1's filters, in the shown file's folder.
fn browse(app: &Viewer) -> Task<Message> {
    let mut req = ewe::dialog::OpenRequest::new("Open").multiple(true);
    for (name, exts) in ewe_viewer_core::kinds::open_filters() {
        let mut f = ewe::dialog::FileFilter::new(name);
        for e in exts {
            f = f.glob(format!("*.{e}"));
        }
        req = req.filter(f);
    }
    req.current_folder = app
        .current()
        .and_then(|t| t.shown.parent().map(Path::to_path_buf));
    ewe::dialog::open_file(req).map(Message::Picked)
}

/// ewe's own Open with card for a file (the portal's chooser).
pub fn open_with(path: PathBuf) -> Task<Message> {
    ewe::desktop::open_with(path).map(|_| Message::Done)
}

/// A key press, the Latin letter on its key (Ctrl+O on a Georgian layout), and
/// whether a widget took it.
fn key_event(e: ewe::iced::Event, status: event::Status, _w: window::Id) -> Option<Message> {
    match e {
        ewe::iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        }) => {
            let latin = key.to_latin(physical_key);
            Some(Message::Key(
                key,
                latin,
                modifiers,
                status == event::Status::Captured,
            ))
        }
        _ => None,
    }
}

impl App for Viewer {
    type Message = Message;
    const ID: &'static str = "ewe-viewer-next";
    const NAME: &'static str = "ewe Viewer";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn settings() -> WindowSettings {
        // no minimum: Hyprland gives a tiled window its tile's size whatever it
        // asks for (AGENTS.md, "A window has no minimum size")
        WindowSettings {
            size: WINDOW,
            min_size: None,
            ..WindowSettings::default()
        }
    }

    fn init(core: &Core) -> (Self, Task<Message>) {
        crate::glib::start();
        // the HTML engine's documents (books, Word) get the app's own font, as the
        // kit's CSS gave foliate-js and docx-preview: libewe's embedded Geist
        ewe_html::add_faces(ewe::font::FILES);
        let mut app = Viewer::new(core.window_size);
        app.loaded = false;
        let args = &core.args;
        app.shot = args.value("--shot").map(str::to_string);
        if app.shot.is_some() {
            // a scene never prints
            pdf::print::refuse_all();
        }
        app.shot_size = (
            args.value("--shot-width").and_then(|v| v.parse().ok()),
            args.value("--shot-height").and_then(|v| v.parse().ok()),
        );
        app.open_with_flag = args.has("--open-with");
        app.waiting.push((args.paths(), args.flags.clone()));
        let load = ewe::desktop::blocking(|| {
            let settings: Settings = ewe::desktop::app_state().load_or_default(Settings::NAME);
            Box::new((memory::load(), settings))
        })
        .map(Message::Loaded);
        ewe_app_core::trace::mark("window");
        let recents = app.load_recents();
        (app, Task::batch([load, recents]))
    }

    fn update(&mut self, _core: &Core, message: Message) -> Task<Message> {
        match message {
            Message::Tab(id, m) => self.update_tab(id, *m),
            Message::Select(id) => {
                self.selected = Some(id);
                Task::none()
            }
            Message::Close(id) => self.close(id),
            Message::CloseOthers(id) => {
                self.tabs.retain(|t| t.id == id);
                self.selected = Some(id);
                self.tab_menu = None;
                Task::none()
            }
            Message::CopyPath(id) => {
                self.tab_menu = None;
                match self.tabs.iter().find(|t| t.id == id) {
                    Some(t) => {
                        self.toasts.push(toast("Path copied"));
                        ewe::iced::clipboard::write(t.shown.to_string_lossy().into_owned())
                    }
                    None => Task::none(),
                }
            }
            Message::TabMenu(m) => {
                self.tab_menu = m;
                if m.is_some() {
                    return self.ask_phones();
                }
                Task::none()
            }
            Message::Browse => browse(self),
            Message::Picked(Some(paths)) => self.open(paths, Vec::new()),
            Message::Picked(None) => Task::none(),
            Message::Open(paths, flags) => self.open(paths, flags),
            Message::Missing(id) => {
                if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                    let name = t.title.clone();
                    self.toasts.push(toast(format!("{name} is not there")));
                    return self.close(id);
                }
                Task::none()
            }
            Message::Recents(r) => {
                self.recents = r;
                Task::none()
            }
            Message::Loaded(loaded) => {
                let (memory, settings) = *loaded;
                self.memory = memory;
                self.settings = settings;
                self.loaded = true;
                let waiting = std::mem::take(&mut self.waiting);
                Task::batch(
                    waiting
                        .into_iter()
                        .map(|(p, f)| self.open(p, f))
                        .collect::<Vec<_>>(),
                )
            }
            Message::SaveMemory(generation) if generation == self.save_gen => self.flush(),
            Message::SaveMemory(_) => Task::none(),
            Message::About(on) => {
                self.about = on;
                Task::none()
            }
            Message::OpenWith => match self.current() {
                Some(t) => open_with(t.shown.clone()),
                None => Task::none(),
            },
            Message::ShowInFolder => match self.current() {
                Some(t) => ewe::desktop::show_in_folder(vec![t.shown.clone()]).map(|r| match r {
                    Ok(()) => Message::Done,
                    Err(_) => Message::Notice("No file manager answered".into()),
                }),
                None => Task::none(),
            },
            Message::Dropped(paths) => self.open(paths, Vec::new()),
            Message::Toast(e) => match self.toasts.update(e) {
                Some(m) => Task::done(m),
                None => Task::none(),
            },
            Message::Key(key, latin, mods, captured) => self.key(key, latin, mods, captured),
            Message::Resized(size) => {
                self.size = size;
                // views that lay out by size (the PDF strip) look again
                let tasks: Vec<_> = self
                    .tabs
                    .iter()
                    .filter_map(|t| match t.view {
                        View::Pdf(_) => Some((t.id, TabMsg::Pdf(pdf::Msg::Resized))),
                        View::Docx(_) => Some((t.id, TabMsg::Docx(office::docx::Msg::Resized))),
                        View::Comic(_) => Some((t.id, TabMsg::Comic(comic::Msg::Resized))),
                        _ => None,
                    })
                    .collect();
                Task::batch(
                    tasks
                        .into_iter()
                        .map(|(id, m)| self.update_tab(id, m))
                        .collect::<Vec<_>>(),
                )
            }
            Message::Rescaled(f) => {
                self.scale = f;
                Task::none()
            }
            Message::Notice(words) => {
                self.toasts.push(toast(words));
                Task::none()
            }
            Message::AskPhones => self.ask_phones(),
            Message::Phones(p) => {
                self.asking_phones = false;
                self.phones = p;
                Task::none()
            }
            Message::SendTo(phone, paths) => self.send_to(phone, paths),
            Message::Sent(phone, asked, wait, outcome) => {
                if let Some(w) = wait {
                    self.toasts.dismiss(w);
                }
                let name = if outcome.name.is_empty() {
                    phone.name.clone()
                } else {
                    outcome.name.clone()
                };
                let (words, bad) = phone::send_words(&outcome, &name, asked);
                let t = toast(words);
                self.toasts.push(match bad {
                    Some(true) => t.danger(),
                    Some(false) => t.success(),
                    None => t,
                });
                Task::none()
            }
            Message::Done => Task::none(),
        }
    }

    fn view<'a>(&'a self, core: &'a Core) -> Element<'a, Message> {
        view::window(self, core)
    }

    fn title(&self) -> String {
        match self.current() {
            Some(t) => format!("{} — {}", t.title, Self::NAME),
            None => Self::NAME.to_string(),
        }
    }

    fn theme_changed(&mut self, _core: &Core) -> Task<Message> {
        // a book on "Follow the desktop" takes the new page colours
        let books: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|t| matches!(t.view, View::Book(_)))
            .map(|t| t.id)
            .collect();
        Task::batch(
            books
                .into_iter()
                .map(|id| self.update_tab(id, TabMsg::Book(book::Msg::ThemeChanged)))
                .collect::<Vec<_>>(),
        )
    }

    fn activate(&mut self, _core: &Core, args: Args) -> Task<Message> {
        // a second launch: its files become tabs, with their flags
        self.open(args.paths(), args.flags)
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            self.toasts.subscription().map(Message::Toast),
            event::listen_with(key_event),
            window::events().filter_map(|(_, e)| match e {
                window::Event::Resized(size) => Some(Message::Resized(size)),
                window::Event::Rescaled(f) => Some(Message::Rescaled(f)),
                window::Event::Opened { size, .. } => Some(Message::Resized(size)),
                _ => None,
            }),
        ];
        for t in &self.tabs {
            let id = t.id;
            let active = Some(id) == self.selected;
            let sub = match &t.view {
                View::Image(v) => v.subscription(active).map(TabMsg::Image),
                View::Pdf(v) => v.subscription(active).map(TabMsg::Pdf),
                View::Book(v) => v.subscription(active).map(TabMsg::Book),
                _ => Subscription::none(),
            };
            subs.push(sub.with(id).map(|(id, m)| Message::Tab(id, Box::new(m))));
        }
        Subscription::batch(subs)
    }
}
