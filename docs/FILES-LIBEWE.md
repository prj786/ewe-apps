# ewe Files on libewe — the port (2026-12-05)

Owner, 2026-12-05: "now try to use libewe for creating ewe-files … i want better performance
and reliability, design must keep as it is now".

ewe Files (`ewe-files-app`) leaves Tauri + WebKit + Solid and becomes a native Rust app on
**libewe** (ewe's iced 0.14 toolkit, `github.com/prj786/libewe`, RFC-014). The Rust back end
stays; the page (`apps/files/src/*.tsx`, `files.css`) becomes `view` + `update`.

## The three rules of this port

1. **The design does not change.** Same layout, sizes, spacing, colours (tokens), words, icons,
   states, keys and behaviour as ewe Files 0.7.0. The old page is the spec: `apps/files/src/` at
   `v0.7.0-beta` (`git show v0.7.0-beta:apps/files/src/App.tsx`; `pane.tsx`, `places.tsx`,
   `dialogs.tsx`, `ops-panel.tsx`, `viewer.tsx`, `preview.tsx`, `search.tsx`, `install.tsx`,
   `files.css`) and the kit (`packages/ui`). English
   strings are copied verbatim. Reference screenshots of 0.7.0 (dark + light, 1280×720, every
   `--shot=` scene) are made with `scripts/shot.sh /usr/bin/ewe-files-app …`; compare the new
   app's shot of the same scene side by side before calling a part done.
2. **Faster and sturdier, measured.** No web view, no IPC, no JS. Nothing blocks the UI thread:
   every file-system call runs in a `Task` (`ewe::desktop::blocking`) or a worker; long work
   streams through a `Subscription`. Lists and grids are virtual (libewe `virtual_list` /
   icon grid: only the rows in view are built). Thumbnails decode on worker threads into a
   bounded cache. Targets (headless cage, release, warm disk): a painted folder in **< 200 ms**
   (0.7.0: ~405 ms), idle **< 90 MB PSS** with a 3200-entry folder (0.7.0: ~230 MB),
   scrolling a 10 000-entry folder at 60 fps.
3. **Same contracts.** Binary `ewe-files-app`, app id / `StartupWMClass` `ewe-files-app`, the
   same desktop entry, the same launch flags (`--select=`, `--open-with=`, `--properties`,
   `--tab`, `--folders`, `--install=`, `--version` → JSON, `--shot=<scene>`, `--shot-width=`,
   `--shot-height=`), `org.freedesktop.FileManager1` on the bus, the same files on disk
   (Trash 1.0, `recently-used.xbel`, the thumbnail cache, `sync-folders.json`, GTK bookmarks,
   eep cards and activity). Nothing in ewe, the shell or other apps changes.

## Layout

```
crates/core          ewe-app-core: feature `tauri` (default) = app/commands/server/pointer + gtk;
                     the iced app uses it with default-features = false (eep, thumbs, text, picture,
                     cover, recent, exif, mime, launch, xdg, crash, trace)
crates/files-core    ewe-files-core: the Tauri-free back end moved out of the old app's src-tauri
                     (fs, ops, trash, archive, search, places, props, watch, apps, misc, devices,
                     phones, dbus); events go through a callback (`Emit`), never a Tauri handle.
apps/files           the app: package and binary `ewe-files-app`, App::ID "ewe-files-app"
                     (until the switch it lived beside the Tauri app under another name).
                     src/: main.rs, lib.rs (i18n), app.rs (App impl:
                     windows, tabs, split, routing, shortcuts), model/ (entry, tab, pane, prefs),
                     view/ (places, pane/{toolbar,crumbs,list,grid,status}, tabs, ops, preview,
                     quicklook, menus, dialogs/*, search, install), services/ (glib thread, watch,
                     ops, devices, thumbnails, eep), i18n/{en,ka}/ewe-files-app.ftl,
                     examples/shots.rs, tests/
```

libewe comes from git, pinned by `rev` (`apps/files/Cargo.toml`, both lines), and the workspace's
`[patch.crates-io] iced_tiny_skia` takes the patched renderer libewe carries in
`third_party/iced_tiny_skia` at the same rev — 0.8.1-beta pins libewe main `9fc1fe4` (with
`int/files-port` merged). While libewe changes for this app, a local `.cargo/config.toml` (not
committed, in .gitignore) may patch it to a checkout:
`[patch."https://github.com/prj786/libewe"] libewe = { path = … }`; it goes before a release
(AGENTS.md, "Commands").

## What is new underneath (not in the old app)

- **GLib thread.** GIO objects (VolumeMonitor, MountOperation, AppInfo) need a running main
  context. The app runs one dedicated thread with its own `MainContext` + `MainLoop`; every GIO
  call is a closure sent to it; signals come back as messages through a channel subscription.
- **No GTK.** No gtk/gdk link: the icon theme lookup and the clipboard move to libewe
  (`ewe-desktop` icon lookup; files clipboard over Wayland), so start-up loads no GTK.
- **Wayland drag and drop** (libewe, new): winit 0.30 has none on Wayland. libewe gets a
  data-device worker on its own event queue of the app's `wl_display` (the way smithay-clipboard
  shares it): drops IN with their position (`text/uri-list`, `x-special/gnome-copied-files`),
  drags OUT to other apps (uri-list + GNOME list + text), with the press serial from its own
  `wl_pointer`. Inside the window libewe's `drag_area` keeps the lifted-chip look; a drag that
  leaves the window becomes a system drag.
- **Quick look natively:** images (libewe `image`), text in any encoding (core `text.rs`) with
  syntax colours, Markdown (libewe `markdown`), PDF pages through poppler-glib (cairo → RGBA),
  video and audio through GStreamer (playbin → appsink frames). `poppler-glib` joins the
  package's depends.

## Phases

| phase | what                                                                                                                                                                                                                                                                                                                                                                                                                                                    | who                                |
| ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| 0     | this plan, reference shots, worktree `.wt/files-libewe` (`feat/files-libewe`)                                                                                                                                                                                                                                                                                                                                                                           | lead                               |
| 1     | foundation: files-core split, core feature gate, app skeleton = window + tabs + places + pane (list, grid, toolbar, crumbs, status) + navigation + selection + keys + prefs + watcher + thumbnails + open; shots harness; ARCHITECTURE section below filled in                                                                                                                                                                                          | agent (Fable)                      |
| 1b    | libewe: Wayland drag and drop + files clipboard (`feat/wayland-dnd` in libewe)                                                                                                                                                                                                                                                                                                                                                                          | agent (Fable), in parallel with 1  |
| 2     | in parallel on branches off phase 1: **ops** (queue, panel, conflicts, undo, clipboard, trash view, new/rename/rename many, delete); **menus + dialogs** (every menu, properties + permissions + live size, open with, compress, archive, run, path, confirm); **devices** (volumes, mounts, connect + credentials, phones, FileManager1, Applications + Install view + `--install=` window, eep activity); **look** (search, quick look, preview pane) | agents (Opus)                      |
| 3     | merge, drag and drop wired in, review (Fable, read-only), parity shots in both themes, perf + memory measured against 0.7.0, PKGBUILD (cargo build for Files; `poppler-glib`), docs, vault                                                                                                                                                                                                                                                              | lead                               |
| 4     | the switch: the Tauri `apps/files` removed, the libewe app in its place as `ewe-files-app`, release — only when the owner says                                                                                                                                                                                                                                                                                                                          | lead (done 2026-12-06, 0.8.0-beta) |

## Architecture (phase 1, 2026-12-05)

### The crates

```
crates/core          ewe-app-core: feature `tauri` (default) = app, commands, server, pointer, the
                     handler! macro, tauri + gtk + axum. `default-features = false` (the native app):
                     thumbs, text, picture, cover, recent, exif, mime (GIO, no icon-theme lookup),
                     eep, launch, xdg, crash, trace — and no GTK is linked.
crates/files-core    ewe-files-core: fs, ops, trash, archive, search, places, props, watch, apps,
                     misc, devices, phones, dbus, moved as they were (tests with them) + rt.rs (a
                     tokio runtime for phones and dbus: `rt::spawn`). Events are an `Emit` callback.
                     (Until the switch the Tauri app re-exported every module; its clip.rs, the
                     GTK clipboard, went with it.)
apps/files           ewe-files-app (package and binary), App::ID = "ewe-files-app". libewe from
                     git, pinned by rev (see "Layout").
```

### The module map (`apps/files/src`)

```
main.rs              trace mark "main", i18n(), ewe::app::run::<Files>()
lib.rs               the catalogues (i18n/{en,ka}/ewe-files-app.ftl), the Georgian-has-every-id test
app.rs               Files (the App): windows, tabs, panes, prefs, places + devices lists, the image
                     caches, toasts; Message + the routing; shortcuts(); subscription(); activate();
                     window_opened/closed; the --shot= scenes (ShotStep)
model/
  kind.rs            FileKind (the extension table of files.ts), its icon / label id / sort name;
                     Sort, View (serde as prefs.ts wrote them)
  entry.rs           Row (fs::Entry + kind + display name), natural_cmp, sort_rows, filter_rows
  format.rs          format_bytes, format_date ("Today 6:44 PM" / "Nov 30, 2026"), base_name,
                     tilde_path, path_crumbs (Home / a device root / "/"), plural
  prefs.rs           Prefs (view/sort/desc/hidden/zoom + per-folder, places, preview) in app state
                     `$XDG_STATE_HOME/ewe-files-app/prefs.json`; view_for, set(PrefPatch)
  pane.rs            Pane: path, rows (filtered + sorted), Selection (libewe), history, filter,
                     the path field, loading/error; pane::Msg and Pane::update(msg, &mut prefs,
                     home) -> (Task, prefs_changed); status(); go/reload/open_row
view/
  mod.rs             Layout::of(files, win) — the tiers and column widths — and window(files,
                     core, id): top bar | places | panes | preview, the drawer and overlay layers,
                     --shot-width/height, toaster (the window with the keyboard only),
                     modal(dialogs::view(files, id)) (the dialog's own window only)
  tabbar.rs          the top bar: places button, tab chips + "+", search, split, preview, [ops],
                     new window (one ⋯ in a compact window)
  places.rs          the places panel: groups, rows, chips, the active row, devices, the plug
  pane/mod.rs        one pane: toolbar | content (list / grid / empty / error) | status; PaneTier
                     (wide ≥ 860, medium ≥ 560, narrow); thumb_state() = what a row draws and asks
  pane/toolbar.rs    back/forward/up, crumbs (a path field while editing), filter, new folder,
                     hidden, sort (menu_button), the grid/list switch, ⋯ (menu_button)
  pane/list.rs       header row + virtual_list; Columns::for_width drops Type/Modified/Size
  pane/grid.rs       responsive → virtual_grid with stretched cells (columns()), one tile height
  pane/status.rs     the status line + spinner
  preview.rs         F9: the empty state (phase 2d fills the content)
  ops.rs, dialogs.rs, menus.rs, look.rs, devices.rs   the phase-2 seams (below)
services/
  glib.rs            the GLib thread: MainContext + MainLoop; call(f) -> Task<T>, spawn(f)
  events.rs          the event bus: emitter() (an Emit for the back end), emit(), subscription()
  icons.rs           the icon theme's pictures of folders and files: picture(names, side, scale) for
                     a view (asks a worker for what is missing, another size or the line glyph
                     meanwhile), warm(rows) with every listing, forget() on a new icon theme;
                     app_file(card): the painted icon of an app
  watch.rs           folder watches keyed by PaneId ("pane/<n>"), through files-core::watch
  thumbs.rs          Thumbs::show(Want) from row builders (device px, the row's mtime+size) →
                     want() → subscription() batches → Thumbs::wanted/loaded: pictures decoded
                     by libewe Images (no budget of its own), video/audio/HEIC through
                     ewe-app-core::thumbs::generate + a PNG decode on a worker, a PDF's first
                     page (grid tiles only) from the cache or drawn by pdf::thumbnail and stored
                     with ewe-app-core::thumbs::store; bounded by bytes (64 / 32 MB) by when
                     each was last DRAWN, never what the latest pass drew
  pdf.rs             poppler-glib + cairo through dlopen on ONE thread: the look's pages first
                     (in order), then thumbnails newest first (512 waiting at most, the oldest
                     let go as Skipped); a thumbnail or the preview's page keeps no document
                     open; release(root) before an unmount closes documents and holds that
                     device's thumbnails unopened until unhold (the device-result)
  launch.rs          Args → Launch { opens: [Open { folder, select }], tab, shot, shot_size, … }
style.rs             the looks files.css had and no card has: place rows, tab chips, crumbs, the
                     view switch, column headers, the sunken wells, chips, the selected fill, the
                     thumbnail ring, kind_tone() — Button::custom / Container::custom from tokens
tests/ui.rs          the window under ewe::test: clicks, keys, tabs, split, preview, tiers, i18n
```

### The Message tree

```rust
Message::Win(window::Id, WinMsg)      // tab strip, places/preview/split toggles, new window, ActivatePane
Message::Pane(PaneId, pane::Msg)      // everything inside one pane (navigation, picks, filter, path, view prefs, Listed)
Message::Places(window::Id, PlacesMsg) // Open(index) | Device(id) | Connect
Message::Key(Action)                  // the shortcut map; resolved against the focused window's active pane
Message::TypeAhead(window::Id, String) // a printable key no widget took → the filter
Message::WindowFocus(id, bool)        // which window has the keyboard (iced window events)
Message::Event(events::Event)         // the back end spoke: {name, payload}; routed by name in Files::on_event
Message::PlacesLoaded / DevicesLoaded / Listed / Painted / ThumbsWanted / Image / Media / OpenFile / Opened / PrefsSaved / Toast / Shot
// ---- phase-2 seams: one arm each, one module each, nothing else in app.rs ----
Message::Ops(view::ops::Msg)          // (a) queue, panel, conflicts, undo, clipboard, trash view, new/rename/delete
Message::Dialog(view::dialogs::Msg)   // (b) dialogs::Dialog enum: one variant per dialog; drawn with modal()
Message::Menu(view::menus::Msg)       // (b) menus::MenuKind: one variant per menu; built as libewe Menu data
Message::Look(view::look::Msg)        // (d) search panel + results, quick look, preview content
Message::Devices(view::devices::Msg)  // (c) volumes, mounts, connect, phones, FileManager1, Applications/eep
Message::Dnd(view::dnd::Msg)          // (3) a drop landed: paths, the target folder (or the Trash), copy
Message::WindowResized(id, Size)      // (3) Win.size follows the compositor (tiers, --shot-width)
```

Panes are global (`files.panes: HashMap<PaneId, Pane>`), a window's tabs name them
(`Win { tabs: Vec<Tab { panes: Vec<PaneId>, active }> , active: TabId }`). A pane id is unique
in the process; the watch key and the list's widget id derive from it. `files.focused` is the
window with the keyboard; `Files::act(action)` turns a shortcut into a `Win`/`Pane` message for it.
A dialog or a menu over the window with the keyboard (`files.dialog_over(win)`,
`files.menu_over(win)`) makes `act` ignore the shortcut map, as the old `onKey` did; the app's
other windows keep theirs. What is over one window belongs to that window only (0.9.2): the one
dialog slot is drawn over `files.dialog_at` — the window it was opened in (a menu's item: the
menu's window; Alt+Enter: the pane's; else the window with the keyboard,
`Files::key_window`) — and the Install card with it; toasts show in the window with the
keyboard; an inline rename holds the keys of its own window. A dialog opened in another window
takes the slot there. Its window closing takes it along, except the devices' dialogs someone
waits on (a server's password or question, an install, Make an app's program), which move to
the window with the keyboard. 0.9.1 and before drew a dialog, the Install card and toasts in
every window at once.

### How to…

- **Add a back-end call.** Make it a `Task`:
  `ewe::desktop::blocking(move || fs::list(&p, hidden)).map(|r| Message::Pane(id, pane::Msg::Listed(seq, r)))`
  for plain file-system work, or
  `services::glib::call(move || gio_work())` for anything GIO (launching, volumes, mounts: GIO
  objects are not Send and need a running main context — the GLib thread has one). Never call
  `std::fs` or GIO from `update`, `view` or `init` — not even the prefs file or `is_dir` on the
  launch paths (`init` reads both on a worker; `Message::Started` makes the first window) — nor
  a GStreamer state change or seek (`media::Session` sends them to its control thread).
- **Receive an event from the back end.** Hand the back end `services::events::emitter()` as its
  `Emit`; its events arrive as `Message::Event { name, payload }`. Match the names your area
  owns in your module's `on_event(files, &event)` — `Files::on_event` already calls
  `ops::on_event`, `look::on_event`, `devices::on_event` for anything that is not `fs-changed` /
  `devices-changed`. No new subscription is needed for a new event.
- **Add a subscription** (something that is not an `Emit` event): a function returning
  `Subscription<Message>` in `services/`, pushed in `Files::subscription`. Use
  `iced::stream::channel` over a channel a worker feeds (see `events.rs`, `thumbs.rs`); a timer
  is one tick at its end, never a clock.
- **Add a dialog.** A variant in `view::dialogs::Dialog` (carry its state in the variant), its
  arm in `dialogs::view` (a libewe `dialog()` / `alert_dialog()`), its messages in
  `dialogs::Msg` + `dialogs::update`. Open it with `Message::Dialog(dialogs::Msg::Open(Dialog::X))`,
  or from an area's own code with `files.show_dialog(d, Some(win))` — never by setting
  `files.dialog` alone (it would not know its window). `view/mod.rs` already wraps each window
  in `modal(base, dialogs::view(files, id))`, which is `None` in every window but the dialog's. Words in the
  catalogue, copied verbatim from `dialogs.tsx`.
- **Add a menu.** A variant in `view::menus::MenuKind`, its arm in `menus::build` (libewe
  `menu().item(menu_item(..).icon(..).shortcut(..).on_press(..))`). Toolbar menus open with
  `menu_button(trigger, menus::build(files, kind))`. Right-click menus are app state
  (`files.menu: Option<menus::Open { kind, window, at, keyboard }>`), drawn by ONE libewe
  `menu_at` layer over each window (`menus::layer` in `view/mod.rs`): a row, the pane's
  background, a place, a device or a tab chip is a
  `mouse_area(..).on_right_press(Message::Menu(menus::Msg::{RowPress, BackgroundPress, PlacePress, DevicePress, TabPress}))`,
  and the menu opens at the pointer (`MenuAt::Pointer`: libewe remembers where the right press
  landed). The Menu key and Shift+F10 open the selection's menu under its row
  (`MenuAt::Widget(menus::cursor_id(pane))`: the cursor row's container carries that id), else
  the background's. Every way a `menu_at` closes — Esc, a press outside, an item (after the
  item's message) — sends `Menu(Close)`. Items that need a dialog send `Message::Dialog(..)`;
  items that act on files send `Message::Ops(..)`.
- **The Esc that closes a menu or a dialog** reaches the shortcut map too (Esc is `.global()`):
  `menus::State::swallows_escape` spends it, or it would clear the selection as well.
- **Add an operation.** `ops::State` keeps the queue as the back end last reported it
  (`op-progress` events); `ops::panel()` returns the popover under the toolbar button and
  `ops::button()` the button (both `None` while the queue is empty — `tabbar.rs` and
  `view/mod.rs` already place them). Start a job in a `blocking` task with the files-core
  `Ops` (make it once, in `ops::State`, with `events::emitter()`).
- **Add words.** `tr!("files-…")` with the id in both catalogues;
  `cargo test -p ewe-files-app georgian` fails when `ka` lacks one. Georgian lines carry `# TODO: native review`.
- **Add a look.** A token or a component first; a Files-only look (the stylesheet had it, no
  card has it) is a `Button::custom` / `Container::custom` in `style.rs`, built from
  `t.tokens().color` / `.shape` / `.shadow`. A stated pixel constant of files.css (a column
  width, a breakpoint) is a `const` with `// ewe-lint: allow` and the CSS rule it comes from.
- **Test it.** `tests/ui.rs`:
  `Files::new(prefs, home).with_window(core.window, Pane::demo(..), size).with_places(..)` builds
  the window with rows already in (no task runs); `pin.app(&app, &core)` for clicks and
  `has_text`; `app.shortcuts().dispatch(&key, mods, false)` then `app.update(&core, msg)` for the
  keyboard paths. `cargo test -p ewe-files-app`,
  `cargo clippy -p ewe-files-app --all-targets -- -D warnings`, and the token lint:
  `cd ../libewe && cargo run -q -p cargo-ewe -- ewe lint <this repo>/apps/files/src`.

### Shots and the comparison recipe

```sh
cargo build --release -p ewe-files-app
F=<a scratch folder>   # holds home/ (a fixture home), theme-dark/, theme-light/ and ref/ (0.7.0 shots)
for v in dark light; do for scene in default list grid split split-list tabs preview grid-preview; do
  HOME=$F/home scripts/shot.sh target/release/ewe-files-app $F/theme-$v $F/new/$scene-$v.png --shot=$scene $F/home
done; done
HOME=$F/home scripts/shot.sh target/release/ewe-files-app $F/theme-dark $F/new/narrow-dark.png --shot=list --shot-width=700 $F/home
```

`--shot=` scenes phase 1 answers: `default`, `list`, `grid`, `split`, `split-list`, `tabs`, `places`
(the drawer, in a compact root), `preview`, `grid-preview`, `more` (the compact header's ⋯). The
scene is applied 600 ms after the first listing (`Message::Shot(ShotStep::Begin)`), a split's
other pane goes to Documents 400 ms later — the old `runShot`'s timings. Compare
`$F/new/<scene>-<v>.png` with `$F/ref/<scene>-<v>.png` side by side (the 0.7.0 shots were made with
`scripts/shot.sh /usr/bin/ewe-files-app …` from the same fixture, while 0.7.0 was the installed
ewe Files); put new scenes under
`$F/new/`, other agents share the scratchpad. `scripts/perf.sh target/release/ewe-files-app
$F/theme-dark` prints the start-up marks (`main`, `window`, `listed`, `painted`) with
`EWE_APPS_TRACE=1`, `HOME=$F/home`.

### Renderer (measured 2026-12-05, release, headless cage, warm disk, dev box with an Intel LNL GPU)

> Phase 3 found that under `scripts/shot.sh`'s cage (`WLR_RENDERER=pixman`) wgpu lands on
> **llvmpipe**, not the Intel GPU: Mesa's Intel Vulkan WSI needs `linux-dmabuf`, which the
> pixman compositor does not offer (`vulkaninfo` in the same session lists both devices). The
> wgpu row below is software Vulkan; the real-GPU numbers are in "Measured (phase 3)".

|                                   | start-up to `painted` (median of 7)                 | PSS, fixture home | PSS, 3200-entry folder            |
| --------------------------------- | --------------------------------------------------- | ----------------- | --------------------------------- |
| 0.7.0 (Tauri + WebKit)            | ~405 ms                                             | ~213–230 MB       | 229–238 MB                        |
| libewe, wgpu (Vulkan, Intel Mesa) | **390 ms** (`listed` at 354)                        | 190 MB            | 175 MB                            |
| libewe, tiny-skia                 | **130–139 ms** (`listed` at 111–118; two runs of 7) | 25 MB             | 27 MB (33 MB with 10 000 entries) |

wgpu's adapter and device set-up on this box takes ~250 ms on the way to the first frame and
maps ~150 MB (the Vulkan driver and its shader caches: `WGPU_BACKEND=gl` is 169 MB, not better);
tiny-skia draws the same pixels for a window of text, glyphs and small thumbnails (compare
`new/r-tinyskia.png` with `new/list-dark.png`). So `main.rs` sets `ICED_BACKEND=tiny-skia` when
the environment did not choose — a provisional choice for the lead/owner to confirm; `ICED_BACKEND=wgpu`
turns the GPU back on, and a view that needs it (video frames, big pictures, smooth zoom) can argue
for it in phase 2/3. `scripts/shot.sh` runs the app with `env -i`, so a renderer is chosen through
a wrapper script that exports the variable and execs the binary (`new/run-tinyskia.sh`).

### Gotchas met in phase 1

- **iced buttons top-align their content.** A `button(row![..]).height(h)` draws the row at the
  top of the button; give the content `.height(Length::Fill)` (or `container(..).center_y(Fill)`)
  so `align_y(Center)` means something — place rows, tab chips, crumbs and column headers were all
  5px high before that.
- **iced has no min-width.** A tab chip's `min-width: 96px` is a width estimated from its label
  (`tabbar.rs`); a `Stack` takes its first child's size and clips the others, so it is no strut.
- **`virtual_grid` centres its block of columns** (`x0`); CSS
  `repeat(auto-fill, minmax(.., 1fr))` stretches the cells to the full width instead. `grid::columns()` computes the exact cell
  width so the block fills the width and `x0` is 0.
- **A widget operation is a `Task`**: `ewe::focus::to(id)` focuses a field; cursor and scroll
  operations go through `iced::advanced::widget::operate(operation::text_input::move_cursor_to_end(id))`
  / `operation::scrollable::snap_to(id, RelativeOffset { x: Some(1.0), y: None })`.
- **`Images::get` says `Loading` for a picture nobody asked for** — draw the kind's glyph until
  `Ready`, not a skeleton, or every row flashes grey on the first frame.
- **The shortcut map and the virtual list share the arrows**: the list handles them when it has
  focus (captured), the map's `Down`/`Up`/`Home`/`End` shortcuts fire when it does not, so the
  keys work from anywhere, once each.
- **Window tiers under `--shot-width`**: anything that branches on the window's width must read
  `Layout::of(files, win).tier`, which honours the shot root, not `win.size` (the real 1280px window).
- **Prefs leak between shots** the way the old app's localStorage did: `shoot.sh` removes
  `$HOME/.local/state/ewe-files-app/prefs.json` before each scene. The 0.7.0 references leaked
  too: `default-light`, `grid-light`, `preview-light` and `tabs-*` show the preview and the list
  from earlier scenes, and their first tab reads `home` (the old `openTab` title, never
  retitled) — compare grid against `default-dark`, list against `list-*`.
- Shots and tests: `ewe::test` needs `Files::with_window(core.window, Pane::demo(..), size)`; a
  `Pane::demo` is "listed" with no task, `Files::new` reads nothing.

### Gotchas met in the review fixes (2026-12-06)

- **A cache that evicts by load time thrashes when the screen holds more than it does.** libewe's
  `Images` trims by when a picture was loaded; with more tiles on screen than 64 MB (~1000: a
  4K window at a small zoom, two windows, HiDPI's 256px thumbnails sooner) each answer evicted a
  tile still on screen, its row asked again, for ever (a 4 MB budget with 72 tiles in cage:
  290 % of a core, idle; now 0). `Thumbs` stamps what each pass draws (a `Cell` tick in `show`)
  and never evicts what the latest pass drew.
- **iced's `svg` widget reads and parses the file in layout** (`Handle::from_path`), and the first
  SVG of the process scans every system font — on the UI thread. Draw SVG into pixels on a worker
  (`picture::svg`); libewe's `app_icon(..).file(..)` does the same (a libewe matter for every app).
- **A PNG `image::Handle::from_bytes` is decoded by tiny-skia while drawing**, on the UI thread, and
  again whenever its raster cache let it go (a row scrolled back): decode to RGBA on the worker.
- **The main window's `Opened` can come before `Started`**: `window_opened` must not make the
  main window (it would open Home and then be made again).

### Known differences from 0.7.0 (phase 3, 2026-12-05)

Settled in phase 3 (the app's doing, fixed): folder tiles at stroke 1.5 with the 22 % accent
fill (`vector_icon`); the filter and the path field borderless on `surface-sunken`
(`.borderless(true)`); tab chips bounded (`bounded(..).min_width(96).max_width(panel-sm)`)
instead of a width guessed from the label; Videos = `film`; the ops panel, the compact preview
card and the quick look's text sheet carry `shadow-float` again (the patched software renderer
clips a quad's shadow to the damage); the clash dialog uses libewe's switch; the places column
scrolls without a visible bar (a bar drawn over the rows sat on the chips); `--shot=more` opens
the ⋯ menu.

Still different, the app's doing, left on purpose:

- The first tab says "Home" (0.7.0 said `home`, the folder's basename, and never retitled it).
- An inactive pane's toolbar at 0.7 opacity (split view) is not drawn; its status line is muted.
- Place rows and tab chips are iced `button`s, not libewe focusables: Tab does not reach them.
- Hover on rows is `surface-hover` (the virtual list's); the stylesheet used `glass-hover`.

Different because libewe's components follow the newer design-system cards (not changed here;
for the owner to decide — the old page or the cards):

- **Menu shortcuts are key caps** (`Ctrl` + `X` as `kbd`), where 0.7.0 wrote `Ctrl+X` in muted
  mono text (every context menu, the ⋯ menu, `--shot=menu`, `app-menu`, `more`).
- **The switch's knob**: libewe's off state shows a small ✕ mark on the knob and the on state a
  check; 0.7.0's knob was plain (Open with "Always use this app", the clash's "Do this for
  every clash").
- **Dialog title and surface**: libewe's dialog title is one step larger (`title-md`) and its
  card a touch lighter/rounder than `.dialog` was (Properties, Compress, the archive card,
  Rename many, "Which one starts…").
- **Toasts** carry a timer line under the text and an icon for the kind; 0.7.0's were a flat
  pill (`--shot=open`'s "Opening…", the Trash's "Moved … to Trash").
- **The Operations panel's close and the job rows** use libewe's icon buttons (`control-sm`),
  a size up from the old `.iconbtn--xs`.

### Phase 2b: menus and dialogs (2026-12-05, `files/dialogs`)

- `view/menus.rs`: every menu of App.tsx (entry: file / folder / several / Trash row / app in
  Applications by `devices::standing`; background: folder / Trash / Applications; place;
  device; tab; sort; the ⋯ menus), "Send to <phone>" (`services/phone.rs`,
  `ewe-mobile --status/--send`, from the unmerged `feat/send-to-phone` f979da3), what the computer has
  (`services/tools.rs`: 7z, komble, eep ≥ 0.6, ewe-sync, ewe-conf; the Templates folder).
- `view/dialogs.rs` + `dialogs/{props,open_with,forms,grid}.rs`: Properties (About with the
  live size from `size-progress`, Permissions with `props::chmod`, Open with as app rows),
  Open with (GIO on the GLib thread; icon files looked up there by libewe's `app_icon`),
  Compress, the archive's card, Extract to (`Dialog::Path`), Run. `dialogs::open_file` routes
  `Message::OpenFile`: archives → their card, programs / AppImages → Run, cards → devices,
  the rest → the default app (and Open with when that fails). `--open-with=` / `--properties`
  open their dialog over the launched window (`dialogs::launch`).
- `.props-grid`'s `max-content 1fr` is `dialogs/grid.rs` (`key_grid`): iced has no such grid.
- libewe (`feat/menu-at`): `menu_at(base, Some((MenuAt, menu))).on_close(..).from_keyboard(..)`
  and `Dialog::action(label, msg)` (Run and the archive card have more than two answers).

### Phase 3: integration (2026-12-05, `feat/files-libewe`)

- **Merged**: `files/look` (search, quick look, preview) on top of ops, menus/dialogs and
  devices; catalogues deduplicated (`files-detail-version` is the preview's "Version" label).
- **Drag and drop** (`view/dnd.rs`): rows and tiles are `drag_source(..).files(selection)`;
  folders, crumbs, places (the Trash = move to Trash), mounted devices, tab chips and the
  pane's own folder are `drop_target`s; one `drag_area(..).window(id)` per window turns in-app
  and system drops alike into `ops::Msg::Transfer` with `dropOn`'s rules (Ctrl = copy, a card
  out of Applications = copy, else move). Proven in headless cage with libewe's `transfer-peer`
  (`scratchpad/files-port/new-int/dnd/`): a drop from a peer source onto the Documents row (a),
  a drag out onto a peer sink as `x-special/gnome-copied-files` (b), Ctrl+C / Ctrl+X / Ctrl+V
  against `wl-paste` / `wl-copy` (c), an in-window move onto a folder row and a Ctrl drag onto a
  place that copies (d, f2). A held Ctrl must be a modifier state (`wtype -M ctrl`): a virtual
  keyboard that exits releases its keys.
- **Clipboard** (`services/clipboard.rs`): `ewe::transfer::{copy_files, paste_files}`; the
  in-process store only answers when the selection could not be taken.
- **libewe, on `int/files-port`** (each its own commit): `shortcuts::spend()` — a key press an
  overlay closed on (Esc on a menu, a dialog, a popover, a drag) reaches no shortcut, global or
  not (the app's 150 ms Esc guard is gone); the runtime routes `view()`/`title()` by the main
  window's **id**, not its kind — a second window of the main kind (Ctrl+N, a second launch,
  FileManager1) drew the first window's folder, which looked like "the new window never came to
  the front" (it was mapped and focused all along: `dnd/e3`'s `WAYLAND_DEBUG` trace shows the
  compositor's `wl_keyboard.enter` on the new surface).
- **Bugs**: `Win.size` follows `window::Event::Resized`; `title()` names the first window;
  a bare `.eep` argument opens the Install view, a bare archive its card, any other bare file
  its default app (`Launch::bare`, as `applyLaunch` did); Hide app / Cancel install trash the
  card through the operations' journal (`ops::trash_in`: Undo, the one toast) when a pane
  shows it; the thumbnail loop (a row asked again on every redraw while a picture was loading
  or failed, ~110 % of a core in a folder with one undecodable picture) is closed: `Images::state`
  and a `MediaThumbs::get` that says `Loading` while the worker has the file; `live_phones`
  lives in `ewe-files-core`.
- **Looks**: the libewe adoptions (stretched `virtual_grid`, `bounded` tab chips, borderless
  filter/path fields, `vector_icon` tiles with the folder fill, `film`), and the shadow
  workarounds removed (the patched `iced_tiny_skia`: `new-int/dnd/g` toast 1 s vs 5 s differs
  only in its timer line; `h` a dialog typed into differs only in its field).
- **Parity** (`new-int/side-<scene>-<theme>.png`, 0.7.0 left, the port right, both themes;
  the look scenes from `home-look`). "match" = the same layout, words, sizes and tokens, give
  or take a pixel; the 0.7.0 references leaked prefs between scenes (a list or a preview where
  the port starts fresh), which is not a difference. Every remaining difference is listed under
  "Known differences" above.

  | scene                                                                                    | verdict                                                                                                                                               |
  | ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
  | default, list, grid, split, split-list, tabs, narrow, preview, grid-preview              | match (grid tiles: app fixed — stroke 1.5 + folder fill; tab chips: app fixed — bounded)                                                              |
  | places (compact drawer)                                                                  | app fixed — the places column scrolls without a bar over its chips                                                                                    |
  | more, menu, app-menu                                                                     | match; libewe look — shortcuts as key caps                                                                                                            |
  | properties, compress, archive, openwith, rename, make-app, open, install, install-window | match; libewe look — dialog title one size up; openwith: switch knob                                                                                  |
  | copy, ops-preview, conflict                                                              | match; conflict: libewe look — the switch's knob; the panel's shadow is back                                                                          |
  | trash (empty), trash-items                                                               | match; libewe look — the empty state draws its glyph in a disc and a bolder title                                                                     |
  | applications, applications-list                                                          | match (the port's column scrolls without a bar now)                                                                                                   |
  | search                                                                                   | match                                                                                                                                                 |
  | quicklook: image, code, pdf, audio                                                       | match (the code and audio references show other fixture files)                                                                                        |
  | quicklook: video                                                                         | the look area hides the media bar while the video plays and the pointer rests; 0.7.0 showed WebKit's controls — for the look agent / owner to confirm |
  | preview per kind, compact preview                                                        | no 0.7.0 reference for these states; the compact card carries its shadow again                                                                        |

- **Bench scenes**: `--shot=scroll-list` / `scroll-grid` scroll the pane 20 rows per frame for
  240 frames and print `scroll frames=.. interval_ms median/p95/max cpu_ms_per_frame` to stderr
  (`Bench` in app.rs; CPU = the process's utime+stime over the run ÷ frames, so GStreamer or
  thumbnail workers would count too — in `big/10000` there are none).

### Measured (phase 3, 2026-12-05 — release build, headless cage, warm disk, Intel LNL box)

Harness: `scripts/perf.sh` (7 runs, `PERF_MARK=painted`), `scripts/shot.sh`'s PSS line, and
the `--shot=scroll-list` / `scroll-grid` bench (240 frames of 20 rows in `big/10000`; the
interval is frame to frame as `window::frames()` sees it, capped by cage's 60 Hz output; the
CPU is the process's utime+stime ÷ frames). "2560×1440" = the root laid out at that size with
`--shot-width/height` inside cage's 1280×720 output (the window itself cannot be larger: the
headless output is fixed and nested Hyprland does not start under cage), so layout runs at the
big size and drawing is clipped to 1280×720 — the numbers barely move, which says the cost is
per frame, not per pixel. wgpu was measured with cage on `WLR_RENDERER=gles2`
(`new-int/measure-wgpu.sh`), the only way the Intel GPU presents; `new-int/measure.log`,
`measure-wgpu.log`, `measure-final.log` hold the raw runs.

|                                              | tiny-skia (release)              | wgpu, Intel LNL (release) | 0.7.0 (Tauri + WebKit) |
| -------------------------------------------- | -------------------------------- | ------------------------- | ---------------------- |
| start-up to `painted`, median of 7           | **134 ms** (`listed` 115)        | 332 ms (`listed` 326)     | ~405 ms                |
| PSS, fixture home                            | **29 MB**                        | 69 MB                     | ~213–230 MB            |
| PSS, 3200 entries (list)                     | **31 MB**                        | 72 MB                     | 229–238 MB             |
| PSS, 10 000 entries (list / grid)            | **38 / 38 MB**                   | 79 / 79 MB                | —                      |
| scroll 10 000, list, 1280×720                | 60 fps, **13.0 ms CPU/frame**    | 60 fps, 4.0 ms            | —                      |
| scroll 10 000, grid, 1280×720                | 60 fps, **9.3 ms**               | 60 fps, 4.8 ms            | —                      |
| scroll, list / grid, root at 2560×1440       | 60 fps, 13.0 / 9.0 ms            | 60 fps, 3.9 / 4.4 ms      | —                      |
| quick look, 1080p video playing, main thread | 54 % of a core (+15 % GStreamer) | 12–15 % (+24 % GStreamer) | —                      |

What the scrolling numbers took (all found with `perf record -e cpu-clock:u` on a `fast` build
with symbols — no call graphs: `perf_event_paranoid = 2` refuses them — and the renderer's
`EWE_TS_TRACE=1` frame lines):

1. **`opt-level = "s"`** on the whole workspace: tiny-skia's pixel pipelines (`lowp::uniform_color`,
   `mask_u8`) were 77 % of a frame; the list cost 21.9 ms/frame (47 fps). At opt-level 3 the same
   list is 9.6 ms. The release profile now gives `tiny-skia`, `tiny-skia-path` and `iced_tiny_skia`
   opt-level 3 (`Cargo.toml`); under fat LTO that lands at 13.0 ms (the whole app at 3: 9.6 ms —
   the owner's call whether the size is worth it; the release binary is 18.8 MB).
2. **The clip mask** (libewe `third_party/iced_tiny_skia`, commit "fill the clip mask once per
   clip"): every primitive not wholly inside its layer cleared and refilled a window-sized mask.
3. **Damage regions** (same commit): a scrolling grid damaged 47–89 tile rectangles a frame and
   iced_tiny_skia walks every layer once per region — 40 ms/frame (24 fps) for the grid with the
   list at 9. More than 8 regions now become their bounding rectangle: the grid is 9 ms at 60 fps.
   The gallery's 34 goldens are pixel-identical after both changes.

**Video in the quick look** (1080p clip, frames scaled by GStreamer to the stage): at
opt-level "s" the UI thread was 101 % of a core (GStreamer's `vqueue:src` 10 %); after the
renderer work it is 54 %. The frame trace says the damage is right (2 regions = the frame's
746 kpx a frame, nothing else), so what remains is drawing a 1152×648 RGBA frame 30 times a
second through tiny-skia's `highp` pipeline (`gather` + `transform` + `source_over_rgba`: a
scaled, bilinear blit — `fit()` in `look/viewer.rs` scales the frame to the stage, and the
rounded corners mask it) plus the compositor's copy. Options, cheapest first, none built now:
(a) ask the appsink for the stage's exact size once it is known (a 1:1 blit takes tiny-skia's
`lowp` memcpy-like path; the frame already arrives at most the stage's size) and drop the
corner radius while playing — perhaps a third off; (b) `ICED_BACKEND=wgpu` for the quick look's
window only (not possible: one renderer per process) or for the app when a video is opened
(the Intel GPU draws it at 12–15 %, but every window then pays wgpu's 330 ms start and 70 MB);
(c) a GStreamer `waylandsink` on a `wl_subsurface` of the window's `wl_surface` (libewe's
transfer worker already shares the `wl_display`; the sink would scan out dmabuf frames with
no copy and the UI thread would draw nothing per frame — the right answer for a Player, a
day or two of libewe work for a viewer that shows a video for seconds).

**Renderer: keep tiny-skia** (what `main.rs` picks when the environment does not). It starts
2.5× faster than wgpu on the same GPU (134 vs 332 ms; 0.7.0: 405), uses 29 MB where wgpu
uses 69 (and 0.7.0 230), and after the two renderer fixes scrolls a 10 000-entry list and grid
at 60 fps on a third of a core. wgpu wins only while a video plays (12 % vs 54 %), which is
the one case to solve on its own (above). `ICED_BACKEND=wgpu` stays available.

## Status

- 2026-12-05: plan, reference shots of 0.7.0, worktree. Phase 1 + 1b started.
- 2026-12-05: **phase 1 built** on `feat/files-libewe`: `ewe-files-core`, the core's `tauri`
  feature, the libewe app (window, tabs, places, panes with virtual list / grid, navigation,
  selection, keys, prefs, watcher, thumbnails, open, multi-window, `--shot=`), 34 tests, shots in
  both themes beside 0.7.0's, start-up 130–139 ms / 25 MB PSS on tiny-skia (390 ms / 190 MB on wgpu).
  The phase-2 seams are in (`Message::{Ops, Dialog, Menu, Look, Devices}`); phase 1b (libewe
  Wayland drag and drop) is on its own worktree.
- 2026-12-05: **phase 3 integrated** on `feat/files-libewe`: look merged, drag and drop (proven
  with transfer-peer in cage), clipboard over `ewe::transfer`, the libewe adoptions, the shadow
  workarounds removed, the Esc / second-window / resize / bare-`.eep` / Hide-Cancel / thumbnail-loop
  bugs fixed (two of them in libewe `int/files-port`), parity shots of every scene in both themes
  beside 0.7.0, start-up 134 ms / 29 MB PSS / 60 fps scrolling on tiny-skia with the renderer
  fixes (see "Measured"). Open: the quick look's video cost (options above), the look area's
  hidden media bar while a video plays (0.7.0 showed controls), the libewe-look differences for
  the owner, phase 4 (the switch, PKGBUILD with `poppler-glib`).
- 2026-12-06: **review fixes** (Fable's read-only review): Trash drops, inline rename keys,
  pruning, Undo per toast, pasted cuts, places by id, PDFs closed, GIO panics, watch / second
  launch / init / Markdown / SVG / media PNGs / GStreamer commands off the UI thread, one
  full-size quick-look decode, thumbnails that stay on screen (no eviction loop) at the window's
  scale, media thumbnails per stamp, card icons per stamp (no decode loop).
- 2026-12-06: libewe `int/files-port` review fixes (offers finished only with a settled copy/move
  action, clip-mask cache per mask, drag-out slot freed when the compositor ignores a drag, the
  in-app drag kept until the handover is confirmed, pipe deadlines + a read cap, icon size math,
  window scales kept, the worker bound before the window maps, drops never taken by another
  window). The first window no longer waits a turn of the event loop for its prefs (`START_WAIT`).
  Measured back to back on a loaded box (release, headless cage, medians of 7): **painted
  255 ms vs 0.7.0's 851 ms, 29 MB PSS vs 315 MB**. Workspace: 323 tests green, clippy, fmt.
  **Next (owner)**: the decisions in "Known differences" + renderer + video; then phase 4 — push
  libewe `int/files-port` to libewe main and pin it, the switch (the Tauri `apps/files` removed,
  the libewe app as `ewe-files-app`), PKGBUILD (`poppler-glib`, GStreamer), vault, release.
- 2026-12-06: **phase 4, the switch** — what is in **0.8.0-beta**: libewe from git at libewe main
  `eeac7a1` (`int/files-port` merged) with the patched `iced_tiny_skia` from the same rev, no local
  `.cargo/config.toml`; the Tauri `apps/files` removed (`packages/ui` and `packages/shared` stay
  for Player and Viewer, the core keeps its `tauri` feature for them); the libewe app is
  `apps/files`, package and binary `ewe-files-app`. PKGBUILD: Files by
  `cargo build --release --locked -p ewe-files-app`; depends gain `gstreamer`,
  `gst-plugins-base-libs`, `glib2` (linked), `wayland`, `libxkbcommon`, `poppler-glib`, `cairo`
  (opened with dlopen). CI installs GStreamer's -dev packages and runs clippy/test `--locked`;
  release.yml installs `gstreamer gst-plugins-base-libs` before `makepkg -d`. Proven: workspace
  fmt / clippy / 323 tests, the pnpm checks, `tauri build` of Player and Viewer, FileManager1
  and phones on private buses; the package built as release.yml builds it in
  `archlinux:base-devel` (34 min, Files 6 min), installed there (every depend from the Arch
  repos, `ewe-files-app --version` JSON exit 0, namcap: warnings only), the installed app shot
  in cage in that container (a folder; a PDF in the quick look through the real poppler-glib);
  the packaged binary shot on the dev box beside 0.7.0 (default, list, quick look of a PDF, both
  themes: match, 28 MB PSS) and launched as the desktop entry and eep do (`%U` URI with a space,
  `--select=`, `--install=`). Back to back with the installed 0.7.0 (medians of 7, idle box):
  **painted 250 ms vs 872 ms, 28 MB PSS vs 316 MB** — the phase-3 134 ms is not reproduced today
  (`listed` ~210 ms after `window`); worth a look before quoting it again. Open: the start-up
  gap above, the owner's real-device check, the vault.
- 2026-12-06: **PDF thumbnails in the grid** (before the 0.8.0-beta release): a PDF's tile
  shows its first page on paper white again, as 0.7.0's `fm-thumb--pdf` did (the page whole,
  `neutral-0` behind it, the ring kept whole: the page sits inside it); the list's rows and
  Properties keep the glyph, as in 0.7.0. The freedesktop cache first (`normal` / `large` by
  the tile's device pixels, Nemo's and Nautilus' count too); else poppler draws it on the PDF
  thread after anything the look waits for, the newest asked first, at most 512 waiting (the
  oldest answered Skipped: asked again when its tile is drawn again), the document opened for
  that page and closed right after (or the look's own, left open); the PNG is stored with
  `ewe-app-core::thumbs::store` off that thread. A failure (no poppler-glib, a broken file) is
  asked once. While a device is being unmounted its thumbnails wait unopened (`release(root)`
  … `unhold`). Measured (release, headless cage): a folder of 200 PDFs in the grid — 48 tiles
  drawn and cached, then **0 ticks of CPU in 10 s** (warm cache: 1 tick, 0.1 %; the PDF thread
  is not even started), no PDF left open; shots of a fixture folder beside 0.7.0 in both themes
  match (the second launch, from the cache, is the same picture).
- 2026-12-06: **0.8.1-beta** — the owner's report on 0.8.0 ("some icons aint really on place …
  this look ugly also"): (1) every menu's icon, label and key caps sat 4px high — libewe's
  `MenuRow` laid its content row out under the fixed 28px height, iced resolved the row to 28px
  but centred its items only inside the tallest of them; fixed in libewe (content laid out loose,
  centred in the row; prj786/libewe#1); (2) Properties and Compress wrapped libewe's segmented
  control in a second full-width well (two outlines, the choices ending half way): they are
  `segmented(..).block(true)` now, split equally, and `wide()` / `style::segmented_well` are
  gone; (3) Properties of an app's card shows the app as its tile does — its own icon
  (`devices::tile_icon`) and its name ("GIMP", not "GIMP.eep") — test
  `an_apps_properties_are_the_apps_not_its_card_files`.
- 2026-12-29: **folders and files wear the icon theme** (0.10.0-beta, with ewe 0.58; decision 107):
  the grid, the list, the preview and Properties show the theme's own icon — on ewe Papirus
  painted in the scheme's colours by `ewe-icons` — instead of a line glyph. `FileKind::theme_icon`
  names it (a table by extension: `text-x-rust`, `application-pdf`, …, then the kind's own), the
  person's folders come from `user-dirs.dirs`, an app's card takes what the dock shows for that app
  (`~/.config/quickshell/icon-theme.json`). `view` never looks a file up: `services/icons.rs` does
  on a worker, and a listing brings its pictures along, so the first frame has them. A new scheme
  or accent (libewe's `App::icons_changed`) repaints a running window. No such icon, or no icon
  theme: the line glyph, as before. Places, tabs, crumbs, menus and buttons keep their glyphs.
  Thumbnails still win. Start-up (30 files, medians of 9, back to back with 0.9.2): painted 134
  and 125 ms vs 133 and 127. Needs a libewe with `icons_changed` and the `raster.rs` fix (a
  picture drawn bigger than it is left stray pixels beside its tile).
