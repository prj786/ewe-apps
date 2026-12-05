# ewe Files on libewe — the port (2026-12-05)

Owner, 2026-12-05: "now try to use libewe for creating ewe-files … i want better performance
and reliability, design must keep as it is now".

ewe Files (`ewe-files-app`) leaves Tauri + WebKit + Solid and becomes a native Rust app on
**libewe** (ewe's iced 0.14 toolkit, `github.com/prj786/libewe`, RFC-014). The Rust back end
stays; the page (`apps/files/src/*.tsx`, `files.css`) becomes `view` + `update`.

## The three rules of this port

1. **The design does not change.** Same layout, sizes, spacing, colours (tokens), words, icons,
   states, keys and behaviour as ewe Files 0.7.0. The old page is the spec: `apps/files/src/`
   (`App.tsx`, `pane.tsx`, `places.tsx`, `dialogs.tsx`, `ops-panel.tsx`, `viewer.tsx`,
   `preview.tsx`, `search.tsx`, `install.tsx`, `files.css`) and the kit (`packages/ui`). English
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
crates/files-core    ewe-files-core: the Tauri-free back end moved out of apps/files/src-tauri/src
                     (fs, ops, trash, archive, search, places, props, watch, apps, misc, devices,
                     phones, dbus); events go through a callback (`Emit`), never a Tauri handle.
                     The Tauri app re-exports it until the switch.
apps/files-native    the new app (package `ewe-files-native` while both exist; binary
                     `ewe-files-app` at the switch, `ewe-files-next` until then; App::ID is
                     already "ewe-files-app"). src/: main.rs, lib.rs (i18n), app.rs (App impl:
                     windows, tabs, split, routing, shortcuts), model/ (entry, tab, pane, prefs),
                     view/ (places, pane/{toolbar,crumbs,list,grid,status}, tabs, ops, preview,
                     quicklook, menus, dialogs/*, search, install), services/ (glib thread, watch,
                     ops, devices, thumbnails, eep), i18n/{en,ka}/ewe-files-app.ftl,
                     examples/shots.rs, tests/
```

libewe comes from git, pinned by `rev`. While libewe changes for this port (Wayland drag and
drop, clipboard of files, any fix), a local `.cargo/config.toml` (not committed) patches it to
the local checkout: `[patch."https://github.com/prj786/libewe"] libewe = { path = … }`.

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

| phase | what | who |
|---|---|---|
| 0 | this plan, reference shots, worktree `.wt/files-libewe` (`feat/files-libewe`) | lead |
| 1 | foundation: files-core split, core feature gate, app skeleton = window + tabs + places + pane (list, grid, toolbar, crumbs, status) + navigation + selection + keys + prefs + watcher + thumbnails + open; shots harness; ARCHITECTURE section below filled in | agent (Fable) |
| 1b | libewe: Wayland drag and drop + files clipboard (`feat/wayland-dnd` in libewe) | agent (Fable), in parallel with 1 |
| 2 | in parallel on branches off phase 1: **ops** (queue, panel, conflicts, undo, clipboard, trash view, new/rename/rename many, delete); **menus + dialogs** (every menu, properties + permissions + live size, open with, compress, archive, run, path, confirm); **devices** (volumes, mounts, connect + credentials, phones, FileManager1, Applications + Install view + `--install=` window, eep activity); **look** (search, quick look, preview pane) | agents (Opus) |
| 3 | merge, drag and drop wired in, review (Fable, read-only), parity shots in both themes, perf + memory measured against 0.7.0, PKGBUILD (cargo build for Files; `poppler-glib`), docs, vault | lead |
| 4 | the switch: `apps/files` (Tauri) removed, `apps/files-native` → `apps/files`, release — only when the owner says | lead |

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
                     The Tauri app re-exports every module, so `crate::fs::…` still resolves there;
                     clip.rs (GTK clipboard) stays with Tauri.
apps/files-native    ewe-files-native, binary `ewe-files-next` (`ewe-files-app` at the switch),
                     App::ID = "ewe-files-app". libewe from git, pinned by rev; the local
                     `.cargo/config.toml` (not committed, in .gitignore) patches libewe, ewe-desktop
                     and ewe-tokens to ../libewe while the toolkit changes for this port.
```

### The module map (`apps/files-native/src`)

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
                     --shot-width/height, toaster, modal(dialogs::view)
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
  watch.rs           folder watches keyed by PaneId ("pane/<n>"), through files-core::watch
  thumbs.rs          want(path, kind, px) from row builders → subscription() batches → the app
                     loads: pictures through libewe Images, video/audio/HEIC through
                     ewe-app-core::thumbs::generate on a worker (MediaThumbs, ≤ 512 handles)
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
```

Panes are global (`files.panes: HashMap<PaneId, Pane>`), a window's tabs name them
(`Win { tabs: Vec<Tab { panes: Vec<PaneId>, active }> , active: TabId }`). A pane id is unique
in the process; the watch key and the list's widget id derive from it. `files.focused` is the
window with the keyboard; `Files::act(action)` turns a shortcut into a `Win`/`Pane` message for it.
A dialog or a menu being open (`files.dialog`, `files.menu`) makes `act` ignore the shortcut map,
as the old `onKey` did.

### How to…

- **Add a back-end call.** Make it a `Task`: `ewe::desktop::blocking(move || fs::list(&p, hidden))
  .map(|r| Message::Pane(id, pane::Msg::Listed(seq, r)))` for plain file-system work, or
  `services::glib::call(move || gio_work())` for anything GIO (launching, volumes, mounts: GIO
  objects are not Send and need a running main context — the GLib thread has one). Never call
  `std::fs` or GIO from `update` or `view` (listing is the one exception in `init`: `is_dir` on the
  launch paths, like the old core did before the page).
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
  `dialogs::Msg` + `dialogs::update`. Open it with `Message::Dialog(dialogs::Msg::Open(Dialog::X))`.
  `view/mod.rs` already wraps the window in `modal(base, dialogs::view(files))`. Words in the
  catalogue, copied verbatim from `dialogs.tsx`.
- **Add a menu.** A variant in `view::menus::MenuKind`, its arm in `menus::build` (libewe
  `menu().item(menu_item(..).icon(..).shortcut(..).on_press(..))`). Toolbar menus open with
  `menu_button(trigger, menus::build(files, kind))`. Right-click menus are app state
  (`files.menu: Option<menus::Open { kind, window, at, keyboard }>`), drawn by ONE libewe
  `menu_at` layer over each window (`menus::layer` in `view/mod.rs`): a row, the pane's
  background, a place, a device or a tab chip is a `mouse_area(..).on_right_press(
  Message::Menu(menus::Msg::{RowPress, BackgroundPress, PlacePress, DevicePress, TabPress}))`,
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
- **Add words.** `tr!("files-…")` with the id in both catalogues; `cargo test -p
  ewe-files-native georgian` fails when `ka` lacks one. Georgian lines carry `# TODO: native review`.
- **Add a look.** A token or a component first; a Files-only look (the stylesheet had it, no
  card has it) is a `Button::custom` / `Container::custom` in `style.rs`, built from
  `t.tokens().color` / `.shape` / `.shadow`. A stated pixel constant of files.css (a column
  width, a breakpoint) is a `const` with `// ewe-lint: allow` and the CSS rule it comes from.
- **Test it.** `tests/ui.rs`: `Files::new(prefs, home).with_window(core.window, Pane::demo(..),
  size).with_places(..)` builds the window with rows already in (no task runs);
  `pin.app(&app, &core)` for clicks and `has_text`; `app.shortcuts().dispatch(&key, mods,
  false)` then `app.update(&core, msg)` for the keyboard paths. `cargo test -p
  ewe-files-native`, `cargo clippy -p ewe-files-native --all-targets -- -D warnings`, and the
  token lint: `cd ../libewe && cargo run -q -p cargo-ewe -- ewe lint <this repo>/apps/files-native/src`.

### Shots and the comparison recipe

```sh
cargo build --release -p ewe-files-native
F=/tmp/claude-1000/-home-scubba-Projects-ewe/c3f0038f-4411-4f61-a362-cbd1c312f8e3/scratchpad/files-port   # the fixture home, theme-dark, theme-light, ref/
for v in dark light; do for scene in default list grid split split-list tabs preview grid-preview; do
  HOME=$F/home scripts/shot.sh target/release/ewe-files-next $F/theme-$v $F/new/$scene-$v.png --shot=$scene $F/home
done; done
HOME=$F/home scripts/shot.sh target/release/ewe-files-next $F/theme-dark $F/new/narrow-dark.png --shot=list --shot-width=700 $F/home
```

`--shot=` scenes phase 1 answers: `default`, `list`, `grid`, `split`, `split-list`, `tabs`, `places`
(the drawer, in a compact root), `preview`, `grid-preview`, `more` (the compact header's ⋯). The
scene is applied 600 ms after the first listing (`Message::Shot(ShotStep::Begin)`), a split's
other pane goes to Documents 400 ms later — the old `runShot`'s timings. Compare
`$F/new/<scene>-<v>.png` with `$F/ref/<scene>-<v>.png` side by side (the 0.7.0 shots were made with
`scripts/shot.sh /usr/bin/ewe-files-app …` from the same fixture); put new scenes under
`$F/new/`, other agents share the scratchpad. `scripts/perf.sh target/release/ewe-files-next
$F/theme-dark` prints the start-up marks (`main`, `window`, `listed`, `painted`) with
`EWE_APPS_TRACE=1`, `HOME=$F/home`.

### Renderer (measured 2026-12-05, release, headless cage, warm disk, dev box with an Intel LNL GPU)

| | start-up to `painted` (median of 7) | PSS, fixture home | PSS, 3200-entry folder |
|---|---|---|---|
| 0.7.0 (Tauri + WebKit) | ~405 ms | ~213–230 MB | 229–238 MB |
| libewe, wgpu (Vulkan, Intel Mesa) | **390 ms** (`listed` at 354) | 190 MB | 175 MB |
| libewe, tiny-skia | **130–139 ms** (`listed` at 111–118; two runs of 7) | 25 MB | 27 MB (33 MB with 10 000 entries) |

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
- **`virtual_grid` centres its block of columns** (`x0`); CSS `repeat(auto-fill, minmax(..,
  1fr))` stretches the cells to the full width instead. `grid::columns()` computes the exact cell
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

### Known differences from 0.7.0 after phase 1 (to settle in phase 3)

- Folder glyphs: Lucide as a font has one stroke (2) and no fill; the old tile drew the folder at
  stroke 1.5 with a 22 % accent fill. The list's 16px glyphs match.
- The filter field (`search_field`) has libewe's `border-strong` outline; the old one was
  borderless on `surface-sunken`. No borderless text-field class is public in libewe.
- The first tab says "Home" (the old app said `home`, the folder's basename, and never retitled it).
- An inactive pane's toolbar at 0.7 opacity (split view) is not drawn; its status line is muted.
- Place rows and tab chips are iced `button`s, not libewe focusables: Tab does not reach them yet.
- ~~`--shot=more` cannot open the ⋯ menu~~: libewe's `menu_at` (phase 2b) opens it under the
  ⋯ (`MenuAt::Widget(menus::more_id(win))`).
- Hover on rows is `surface-hover` (the virtual list's); the stylesheet used `glass-hover`.

### Phase 2b: menus and dialogs (2026-12-05, `files/dialogs`)

- `view/menus.rs`: every menu of App.tsx (entry: file / folder / several / Trash row / app in
  Applications by `devices::standing`; background: folder / Trash / Applications; place;
  device; tab; sort; the ⋯ menus), "Send to <phone>" (`services/phone.rs`, `ewe-mobile
  --status/--send`, from the unmerged `feat/send-to-phone` f979da3), what the computer has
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

## Status

- 2026-12-05: plan, reference shots of 0.7.0, worktree. Phase 1 + 1b started.
- 2026-12-05: **phase 1 built** on `feat/files-libewe`: `ewe-files-core`, the core's `tauri`
  feature, `apps/files-native` (window, tabs, places, panes with virtual list / grid, navigation,
  selection, keys, prefs, watcher, thumbnails, open, multi-window, `--shot=`), 34 tests, shots in
  both themes beside 0.7.0's, start-up 130–139 ms / 25 MB PSS on tiny-skia (390 ms / 190 MB on wgpu).
  The phase-2 seams are in (`Message::{Ops, Dialog, Menu, Look, Devices}`); phase 1b (libewe
  Wayland drag and drop) is on its own worktree.
