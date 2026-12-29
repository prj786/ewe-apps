# ewe apps — map for agents

Three first-party apps of the ewe desktop in one repo and one Arch package: **ewe Files**
(`ewe-files-app`), **ewe Player** (`ewe-player`), **ewe Viewer** (`ewe-viewer`). All three are
native Rust apps on **libewe** (ewe's iced toolkit): ewe Files since 0.8.0
(`docs/FILES-LIBEWE.md`), ewe Viewer and ewe Player since 0.9.0 (`docs/VIEWER-LIBEWE.md`,
`docs/PLAYER-LIBEWE.md`: the ports, their architecture, known differences and measurements).
The Tauri 2 + WebKitGTK versions they replaced (Solid + TypeScript pages, the `@ewe/ui` kit,
the loopback media server) are at the tag **`tauri-final`** — the reference the ports were
shot against. `docs/PLAN.md` is the plan and the status list; this file is how the repo works.
The workspace rules in `../AGENTS.md` apply (no raw colours/sizes/durations in Rust views
outside tokens — `cargo ewe lint`; never edit `~/.config` or anything deployed; Arch only).

## Layout

```
Cargo.toml                          cargo workspace (resolver 3): crates/*, apps/{files,viewer-native,
                                    player-native}; one target/ for all. libewe comes from git, pinned
                                    by `rev` in every crate that uses it (apps/files, apps/viewer-native,
                                    apps/player-native, crates/look — main and dev lines), and the
                                    root `[patch.crates-io]` takes libewe's patched iced_tiny_skia,
                                    softbuffer (ARGB8888: ewe Player's see-through window) and
                                    clipboard_wayland (one data device per app) at the SAME rev
crates/core      ewe-app-core       what the apps share without a UI toolkit: theme (read + notify
                                    watch), thumbs (freedesktop cache), text (any encoding → UTF-8: BOM,
                                    UTF-8, chardetng + encoding_rs), picture (HEIC → cached JPEG;
                                    HEIC/AVIF/JXL decoded for thumbnails), cover (lofty + sidecar),
                                    recent (recently-used.xbel), mime (GIO), exif (kamadak-exif →
                                    ExifInfo), eep (eep app cards: name + embedded icon, cached per
                                    path+mtime), launch (argv), xdg, crash (a panic → one line in the
                                    journal), trace (start-up marks)
crates/files-core                   ewe-files-core: ewe Files' back end, no UI toolkit (fs, ops, trash,
                                    archive, search, places, props, watch, apps, misc, devices, phones,
                                    dbus; events through an `Emit` callback)
apps/files                          ewe Files (package + binary `ewe-files-app`): src/ (app, model,
                                    view, services), i18n/{en,ka}, tests/; see "ewe Files" below and
                                    docs/FILES-LIBEWE.md (architecture, module map, how to add a call /
                                    dialog / menu, shots, measurements)
crates/{poppler,viewer-core,look}   ewe-poppler (poppler-glib + cairo by dlopen, a document per thread),
                                    ewe-viewer-core (the Viewer's back end: kinds, flags, positions.json,
                                    files, comics), ewe-look (highlight, code view, Markdown, pictures —
                                    ewe Files re-exports them)
crates/{html,book,office}           ewe-html (the ONE Blitz engine, pinned there only: a gate answering
                                    `data:` + the caller's scheme, refusing deep markup; one font set with
                                    libewe's Geist; doc::load/paint; the Word worker), ewe-book (EPUB/FB2,
                                    CFIs, pages cut between lines, on its own thread), ewe-office (DOCX →
                                    HTML pages; xlsx/xlsm through calamine, .ods/.xls/csv by our readers;
                                    SheetJS's number formats). Nothing parses past 512 nested elements
apps/viewer-native                  ewe Viewer (package + binary + app id `ewe-viewer`, lib `ewe_viewer`):
                                    see "ewe Viewer" below and docs/VIEWER-LIBEWE.md. `src/work.rs`: every
                                    reader job off the UI thread with its panic caught; `src/print.rs`: the
                                    one way to the print portal; `src/view/layer.rs`: a child clipped in a
                                    renderer layer (canvas images ignore a container's clip)
crates/player-core                  ewe-player-core: ewe Player's back end, no UI toolkit (library, subs,
                                    playlist, folder, probe, shots, recents, userdirs, support, links,
                                    inhibit, MPRIS with a callback, proc) + the page's rules ported from
                                    0.8.1's TypeScript (media, languages, failure, encodings)
apps/player-native                  ewe Player (package + binary + app id `ewe-player`, lib
                                    `ewe_player_native`): see "ewe Player" below and docs/PLAYER-LIBEWE.md;
                                    scripts/player-{fixture,shots,side,measure}.sh + player-scenes.md,
                                    scripts/test-player-mpris.sh (MPRIS on a private bus)
packaging/                          *.desktop (MimeType lists, StartupWMClass = binary), icons/*.svg
                                    + hicolor PNGs (scripts/gen-icons.sh), Geist-OFL.txt
PKGBUILD, .github/workflows/{ci,release}.yml, VERSION, LICENSE (GPL-3.0-only)
scripts/shot.sh                     headless launch + screenshot + memory (see Verify)
scripts/perf.sh                     headless launches with EWE_APPS_TRACE=1: every start-up mark in ms
                                    since the launch, several runs and the median (see "Start-up")
scripts/viewer-{fixtures.py,scenes.md,shots.sh}, scripts/player-*   the ports' fixtures and scenes
```

## Commands

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked          # run it with a scratch HOME (and no WAYLAND_DISPLAY): the core,
                                         # files-core, player-core, the viewer's crates and the three apps'
                                         # windows under ewe::test
cargo ewe lint apps/files/src            # libewe's token lint (cargo-ewe from libewe at the pinned rev),
cargo ewe lint apps/viewer-native/src    # for each app: no raw colours, sizes or durations
cargo ewe lint apps/player-native/src
scripts/test-phones.sh                   # ewe Files' paired phones against a stand-in kdeconnectd, on a private bus
scripts/test-fm1.sh                      # ewe Files' org.freedesktop.FileManager1, on a private bus
scripts/test-player-mpris.sh             # ewe Player's MPRIS server, on a private bus
cargo build --release -p ewe-files-app -p ewe-player -p ewe-viewer   # → target/release/<binary>
cargo build --profile fast -p ewe-viewer # optimised, quick to link: shots and feel, never numbers
target/release/ewe-viewer --version      # {"name":"ewe-viewer","ok":true,"product":"ewe Viewer","toolkit":"libewe 0.1.0-alpha.1","version":"0.10.0-beta"}
```

The package (PKGBUILD) is plain cargo for all three, `--locked`. Measure start-up and memory
with `--release`, never `fast` or debug.

**libewe changes for an app here** (a fix, a widget): pin the new libewe commit by its full `rev`
everywhere at once — `apps/files`, `apps/viewer-native`, `apps/player-native`, `crates/look`
(both lines each) and the root `[patch.crates-io]` `iced_tiny_skia`, `softbuffer` and
`clipboard_wayland`; the next cargo command rewrites `Cargo.lock` (commit it: CI and the package
build use `--locked`). Two revs of libewe in one workspace do not build. While libewe itself is
being changed, a local `.cargo/config.toml` (ignored by git, never committed) may patch it to a
checkout: `[patch."https://github.com/prj786/libewe"] libewe = { path = "…/libewe/crates/libewe" }`
(and `ewe-desktop`, `ewe-tokens`; the three `[patch.crates-io]` crates likewise). Delete it before
a release and prove the build with the network-fetched libewe.

## How the pieces talk

Every app runs on libewe's runtime (`ewe::app::run`; ewe Player on an app-side copy of it,
`apps/player-native/src/runtime.rs`, for its transparent window) and gets the same contracts:

- **`--version`** prints JSON and exits 0 (rule 5): `{"name","ok","product","toolkit","version"}`.
- **One instance**: a second launch hands its argv and cwd to the first over the session bus
  (`org.ewe.<id with _>`, `org.ewe.App1.Activate` at `/org/ewe/App`) and exits; without a bus
  the app runs on its own.
- **App id = binary = `StartupWMClass`** (the Wayland app id, the journal tag, the state folder
  `$XDG_STATE_HOME/<id>/`). A panic is one line in the journal (`journalctl -t ewe-viewer -p crit`).
- **A window has no minimum size**: Hyprland gives a tiled window its tile whatever it asks
  for; every view takes any size (each app's narrow tiers are in its section / doc).
- **The live theme** from `$XDG_CONFIG_HOME/quickshell/theme-tokens.json` (v3, watched;
  `LIBEWE_SCHEME` pins a built-in for tests and shots).
- **Drops and the clipboard** go through libewe's transfer worker — the app's ONE
  `wl_data_device`, which also serves iced's text clipboard (the patched `clipboard_wayland`):
  Hyprland offers a drag and the selection to a client's FIRST data device only. Never make a
  data device of an app's own. A runtime of an app's own calls
  `ewe::transfer::serve_text_clipboard()` before iced starts and `transfer::attach` / `detach`
  per window (ewe Player's does). A `text/uri-list` without files (a link out of a browser)
  arrives as its links in `Payload.text`.
- **The release profile unwinds** (`panic = "unwind"`, since the Viewer port's security review):
  a panic on a worker that catches its jobs (ewe Viewer's `work.rs`, its workers, ewe-look's
  decoder) costs that job; on the UI thread it still ends the app.

From the core (`crates/core`), used by all three:

- **Launch args** (`launch.rs`): tokens starting with `--` are flags (`--key=value`; a flag's
  value is never a separate token), everything else is a path (`file://` URLs decoded, relative
  paths joined to `cwd`, other URLs dropped — ewe Player keeps `http(s)` links).
- **Text in any encoding** (`text.rs`): a BOM (UTF-8/16) wins, then valid UTF-8, then BOM-less
  UTF-16 (NULs in every other byte), else Firefox's `chardetng` guesses with a hint — the
  language tag in the file name (`Movie.ru.srt` → `ru`) or the system locale
  (`LC_ALL`/`LC_CTYPE`/`LANG`) — and `encoding_rs` decodes; a prefix read drops a character cut
  in half. Used by the Viewer's text/Markdown/CSV, Files' quick look and preview, the Player's
  subtitles and `.m3u` titles. The fixtures (`crates/core/tests/fixtures/text/`, written by
  Python's codecs with `make_text_fixtures.py`) are one subtitle in cp1251/1253/1254/1255/1256,
  GBK, GB18030, Big5, Shift_JIS, EUC-KR, Latin-1, UTF-16 with and without a BOM and UTF-8.
- **Phone pictures** (`picture.rs`): `.heic/.heif/.hif` go through `heif-dec -q 92` into
  `$XDG_CACHE_HOME/ewe-apps/pictures/<md5 uri>-<size>-<mtime>.jpg` (a changed file gets a new
  copy and the old one goes; least recently used pruned at 512 MB; two conversions at once; 30 s
  limit per decoder); thumbnails of HEIC/AVIF/JXL decode into a temp PNG (`heif-dec`, `djxl`,
  `avifdec`, then `magick`). EXIF is read from the original (kamadak-exif reads HEIF).
- **Recent files** (`recent.rs`): parses `$XDG_DATA_HOME/recently-used.xbel`, bumps or adds the
  entry with this app in `bookmark:applications` (`exec="'ewe-viewer %u'"`), prunes entries older
  than 30 days (GTK's default), writes atomically 0600. GTK dialogs read it (the retired ewe Browser's Home did).
- **Mime + apps** (`mime.rs`): GIO on the caller's thread (GIO objects are not Send — each app
  keeps one GLib thread for them); `content_type` reads a file's first bytes only for a regular
  file (opening a FIFO never returns).
- **Open with**: ewe Files draws the design system's card itself (`view/dialogs/open_with.rs`,
  "File picker → Open with", the same card as the shell's `AppChooser.qml`), also for
  `ewe-files-app --open-with=<path>`, which ewe Player's "Open with another app" runs; ewe
  Viewer asks ewe's chooser through libewe (`ewe::desktop::open_with`).
- **Shortcut keys** compare the key's Latin letter (the letter printed on the key), never the
  layout's character: under Caps Lock or on the Georgian layout Ctrl+C must still be Ctrl+C.
- **User text direction**: names, titles and tags in an RTL script read right to left with
  their ellipsis at their own end but line up with the left-to-right chrome (never mirrored).

## Start-up (measure, do not guess)

`scripts/perf.sh <binary> <theme-dir|-> [args…]` launches the app in headless cage with
`EWE_APPS_TRACE=1` and prints the marks as ms since the launch (`PERF_RUNS`, default 5, then the
median): `main`, `window`, then the app's own — ewe Files `listed` and `painted` (the first
folder is in, and drawn), ewe Viewer `ready` (the first page's, picture's or grid's pixels are
in), ewe Player `first-frame` (`PERF_MARK=first-frame`). Without the variable a mark costs
nothing. Run it with `HOME=<fixture>`; compare builds on the same box, back to back.

Measured against the Tauri builds they replaced (release, headless cage, fixture home, back to
back; the full tables are in each app's doc):

- ewe Files 0.8 (2026-12-06): a painted folder in **250 ms** (0.7.0: 872 ms), 28 MB PSS (0.7.0:
  316 MB).
- ewe Viewer (2026-12-14): the first page of a 300-page PDF in **248 ms** (0.8.1: 814 ms), a
  scanned PDF 319 ms (1455), a 4000×3000 JPEG 216 ms (487); 36–70 MB PSS in one process where
  0.8.1 took 303–863 MB with WebKit's processes.
- ewe Player (2026-12-14): 1080p60 H.264 at ~5 % of a core and 81 MB PSS (0.8.1: ~21 %, 326 MB),
  4K HEVC ~4 % / 79 MB (0.8.1: ~10 %, 335 MB), the music library idle at 0 % and 38 MB (0.8.1:
  267 MB); first frame of a 720p clip 455 ms.

## ewe Viewer (`apps/viewer-native`, binary `ewe-viewer`)

Zathura's and imv's replacement, and the reader for books, Word documents and spreadsheets.
Since 0.9.0 on libewe: no web view, every reader off the UI thread. **`docs/VIEWER-LIBEWE.md`
is the architecture** (the crates, the module map, how the slices' doubles became one, the
security review, the known differences from 0.8.1, the libewe asks); the same contracts as
0.8.1 (its "contract inventory").

```
src/app.rs          Viewer: tabs (one View each: Pdf, Image, Text, Book, Docx, Sheet, Comic, Other),
                    open (portal picker, drops, a second launch → more tabs), memory (positions.json,
                    debounced, flushed on close) and settings ($XDG_STATE_HOME/ewe-viewer/settings.json),
                    keys, phones, `Out` = what a view asks of the app
src/view/           mod.rs (header, tab chips, body, drag_area, menus), toolbar.rs, start.rs, other.rs
                    (the "cannot show this" page with Open with), image.rs, text.rs, pdf/ (engine,
                    the virtual strip, forms, password), book/, office/ (docx, print, sheet, grid),
                    comic.rs, layer.rs
src/print.rs        the print portal (PreparePrint, Print by fd; `refuse_all` in tests and scenes)
src/phone.rs        Send to phone (`ewe-mobile --status` / `--send`)
src/work.rs         reader jobs on workers, their panics caught
tests/              flows.rs, books.rs, office.rs, pdfx.rs, comics.rs (the window under ewe::test)
```

- **positions.json** (`$XDG_DATA_HOME/ewe-viewer/positions.json`, version 1, the same keys
  0.8.1 wrote: pages, zooms, book CFIs; merged, 500 kept) carries over from 0.8.1. 0.8.1's small
  settings (its WebKit localStorage) are not imported: they start at the defaults once.
- **Kindle books** (MOBI, AZW3, KF8) open the "cannot show this" page with Open with — a known
  regression from 0.8.1 (foliate's mobi.js has no Rust port yet).
- **Launch flags** (all `--key=value`, for the paths on the same command line): `--page=N`,
  `--find=text`, `--sidebar=pages|contents`, `--mode=continuous|single|two`,
  `--zoom=page-width|page-fit|1.5`, `--night`, `--present`, `--fill=field=value` (PDF); `--toc`,
  `--flow=paged|scrolled`, `--theme=auto|light|sepia|dark` (books); `--spread` (comics);
  `--source` (Markdown); `--sheet=N` (spreadsheets); `--info`, `--slideshow`, `--zoom=200`
  (pictures); `--encoding=windows-1251` (text), `--encoding-menu`; `--open-with` (the Open with
  card for the first file); `--shot=<scene>` for `scripts/viewer-shots.sh`
  (`scripts/viewer-scenes.md`).
- PDFs through poppler-glib + cairo by dlopen (`crates/poppler`); without poppler-glib a PDF says
  it cannot be shown. Comics: zip in-process, CBR/CB7 via bsdtar → 7z → unar (a private folder,
  stopped past a limit and 30 s); a comic page over 64 MB is "too large to show".

## ewe Files (`apps/files`, binary `ewe-files-app`)

Nemo and Engrampa's replacement. Since 0.8.0 a native Rust app on libewe (iced 0.14, drawn by the
tiny-skia software renderer unless `ICED_BACKEND` says otherwise): no web view, no IPC, and
nothing on the UI thread touches the disk. The window, words, keys and contracts are 0.7.0's —
the Tauri + Solid page it replaced was the spec. **`docs/FILES-LIBEWE.md` is the architecture**:
the module map, the Message tree, how to add a back-end call / an event / a dialog / a menu / an
operation / words / a look, the shots recipe, the renderer, the measurements, the gotchas and
what still differs from 0.7.0.

```
apps/files/src/         main.rs (tiny-skia unless ICED_BACKEND is set), lib.rs (the catalogues),
                        app.rs (the App: windows, tabs, split, routing, shortcuts, --shot= scenes),
                        model/ (kinds, rows, format, prefs, pane), view/ (places, tabbar,
                        pane/{toolbar,list,grid,status}, menus, dialogs/, ops/, devices/ (mounts,
                        apps, install), look/ (search, quick look, preview), dnd), services/ (the
                        GLib thread, events, watch, thumbs, pdf, media, clipboard, devices
                        (FileManager1), phone, tools, launch), style.rs
apps/files/i18n/        {en,ka}/ewe-files-app.ftl — `cargo test -p ewe-files-app georgian` fails
                        when ka lacks an id
apps/files/tests/       the window under ewe::test: ui, ops, menus_dialogs, devices(_ka), look,
                        fm1 (FileManager1 on a private bus: scripts/test-fm1.sh)
crates/files-core/src/  the back end, no UI toolkit; events leave through an `Emit` callback and
                        come back to the app as messages:
  fs.rs                 list (lstat per row, writable, free), expand (~), unique_path "a (1).tar.gz",
                        mkdir, create_file (+ template copy), rename, create_link, templates, error words
  ops.rs                the queue: one thread per job, Progress (bytes, items, speed, eta, state
                        queued|running|paused|waiting|done|failed|cancelled) emitted as `op-progress`
                        (120 ms throttle); pause/resume/cancel through a Condvar; name clashes ask
                        (`conflict` in the progress) and wait for a resolve (replace / skip /
                        keep-both / cancel, once or for all); folder-over-folder replace = merge;
                        cross-device move = copy + remove; the undo journal (Move, Rename, RemoveTree
                        for copies, RemoveEmpty for new folders/files, Restore for trashed items),
                        50 deep, shared with the instant actions
  trash.rs              freedesktop Trash 1.0: home trash, `$top/.Trash/$uid` (sticky) or
                        `$top/.Trash-$uid` on other devices with relative Path=, .trashinfo created
                        O_EXCL (name, name.2, …), list across every trash, restore (unique name when
                        taken), delete forever, empty
  archive.rs            bsdtar -tvf / -xf / -a -cf; `lsar -j` + `unar` for RAR and what bsdtar
                        rejects; `7z a` for .7z; extract here = the archive's single top folder, or
                        a "<base>" folder, or "<root> (1)" through a temp dir when the folder exists
  search.rs             walkdir from the folder, filters (name/glob, kind, days, size, hidden),
                        batches of 40 as `search-results`, 5000 max; a new search stops the last;
                        `plocate -i -l 500` for "everywhere"
  places.rs             XDG dirs, Applications, ewe-files/ewe-drive status, sync-folders.json, GTK
                        bookmarks, /run/media, GVFS, rclone, File system, Trash = `trash://`;
                        tool_path ($EWE_BIN, ~/.local/share/ewe/bin, PATH)
  devices.rs            gio::VolumeMonitor (on the app's GLib thread: GIO objects are not Send):
                        volumes + volume-less mounts as Device rows, `devices-changed`,
                        mount/unmount/eject + "Connect to server…" through a MountOperation whose
                        ask-password / ask-question come back as `mount-ask` / `mount-question`;
                        results as `device-result {id, action, ok, path, error}`
  phones.rs             paired phones as Device rows (see "Phones" below)
  dbus.rs               zbus: org.freedesktop.FileManager1 (ShowFolders / ShowItems /
                        ShowItemProperties → `fm1` events → a window, items selected, Properties);
                        the name is simply not claimed while another file manager holds it
  props.rs              stat (owner/group names, mount, free/total), chmod, folder size streamed as
                        `size-progress`
  watch.rs              notify per pane, 200 ms debounce, at least once a second during a long
                        burst (a download being written), `fs-changed`
  apps.rs               eep's side: follows eep's activity file (`eep-activity`), `eep card`, `eep
                        add` detached (`eep-add`; an archive too: Make an app), `eep remove <id>…`,
                        `takes_archives` (`eep --version` ≥ 0.6)
  misc.rs               terminal (ewe-terminal-here, $TERMINAL, kitty…), set_wallpaper (`ewe-conf
                        set desktop.wallpapers.default "<json>"` + hypr/scripts/wallpaper.sh
                        --reapply), run_executable (setsid), komble, `eep open`, ewe-sync
  rt.rs                 a tokio runtime for phones and D-Bus
```

- **Launch** (`services/launch.rs`, the desktop entry's `Exec=ewe-files-app %U`): folders become
  tabs; a file opens its folder with the file selected and is then opened as a click would (an
  archive → its card, an `.eep` → the Install view, anything else → the default app);
  `--select=<path>` only selects, `--open-with=<path>` / `--properties` open their dialog over the
  window, `--tab` (a second launch) opens tabs in the focused window, `--install=<card>` (eep's
  card handler, `eep open --ask`) opens the small Install window. `file://` URIs are decoded,
  relative paths join the launch's directory, other schemes (`trash:///`, `sftp://`) are not
  paths: Home. A second launch reaches the running process over the session bus; FileManager1
  calls land in the same process. `--shot=<scene>`, `--shot-width=` / `--shot-height=` are for
  `scripts/shot.sh` (the scenes: FILES-LIBEWE.md).
- **Nothing blocks the UI thread**: file-system work is a `Task` (`ewe::desktop::blocking`), GIO
  runs on one GLib thread with its own main loop (`services/glib.rs`), long work streams back as
  messages. Lists and grids are virtual (only the rows in view are built). Thumbnails
  (`services/thumbs.rs`): pictures through libewe's `Images` (the freedesktop cache first), video,
  audio covers and HEIC through the core's `thumbs::generate` (ffmpegthumbnailer, heif-dec), all
  decoded on workers into a cache bounded by bytes that never lets go of what the latest frame
  drew. A PDF's tile in the grid (not the list's row, as 0.7.0) shows its first page on paper
  white: the freedesktop cache first, else drawn by the PDF worker after the look's pages (the
  newest asked first, the file closed right after) and stored in the cache (core
  `thumbs::store`); without poppler-glib the glyph, asked once.
- **Quick look and the preview pane** (`view/look/`): pictures, text in any encoding with syntax
  colours, Markdown, PDF pages through poppler-glib + cairo (`services/pdf.rs`, opened with
  `dlopen` the first time a PDF is looked at; one worker owns the documents and lets them go when
  the look closes or a drive is about to be ejected), video and audio through GStreamer
  (`services/media.rs`: playbin → appsink frames; state changes and seeks on its own thread).
  Without poppler-glib a PDF says "This file cannot be shown here."
- **Folders and files wear the icon theme** (`services/icons.rs`; on ewe Papirus in the scheme's
  colours, `ewe-icons`): looked up and drawn on a worker, never in `view`; `FileKind::theme_icon`
  names it, the line glyph (`FileKind`'s icon) stands in and stays where the theme has none. A new
  file type is a row in that table. Unit tests draw glyphs, whatever theme the computer has.
- **Drag and drop and the clipboard** (`view/dnd.rs`, `services/clipboard.rs`, libewe's Wayland
  data device): rows and tiles drag their selection; folders, crumbs, places (the Trash = move to
  Trash), mounted devices, tab chips and the pane itself take drops, from this window or any app.
  Ctrl copies; a card dragged out of Applications is copied; the rest moves. Cut / Copy / Paste
  speak `x-special/gnome-copied-files` + `text/uri-list` + text, so Nautilus, Nemo and
  `wl-paste` read what Files copies.
- **The pane, small print**: search results are not a folder — a reload leaves them, rows that
  were trashed are dropped, and Rename / New folder are off there. Shift+arrows extend from the
  anchor. New folder / New file start the rename when the listing is in. Moving to the Trash
  shows ONE toast with Undo.
- Files open with the GIO default, archives in the archive card, programs and AppImages through
  the Run dialog (Komble install offered); when the default app fails, Open with.
- **eep cards** (`<Name>.eep`, `../eep/docs/CARD.md`): the card in Applications IS the app
  (`eep watch` installs a card that arrives; since eep 0.2 every app on the computer has one — a
  found app's card, `source = "system"`, hides or shows its app instead of uninstalling it, and
  reads the same here). `fs::entry_for` reads any `.eep` through the core's `eep::card` (TOML;
  `id` + `name` required, else it is a plain file; cached per path + size + mtime + inode) into
  `Entry.app` {name, id, version, kind, icon, system, from, ready, bundle} — also on Trash rows and
  search hits (found by the app's name too). Files shows the card's `name` (no `.eep`) everywhere,
  sorts and filters by it, kind "App", the card's own icon.
- **An installed app is a FOLDER** (0.6, eep 0.5): `/Applications/GIMP.eep/` with `card.toml` and
  the app's own files, root's. `eep::card_file` takes it for its card only when the folder and its
  `card.toml` (a regular file, never a link) are root's — two `lstat`s, the folder is never walked;
  a `.eep` folder of anybody else's is a plain folder and nothing is ever started from it
  (`misc::eep_open` checks too). Such a folder is listed AS ITS CARD (`dir: false`, size, mode and
  date of `card.toml`, `app.bundle`): one tile, opened with `eep open <folder>`, never entered,
  never walked by search, counted as its card by Properties and the folder size, and `ops` refuses
  to copy, move, trash or delete it ("Apps stay in Applications"). **Delete / Move to Trash on it
  is `eep remove <id>`** (app folders through ONE `eep remove id…`, everything else as before — a
  found app's card keeps its Trash); eep asks for the password; a closed password dialog
  (`declined`, eep's words "the password dialog was closed") says nothing. Tests make no folder of
  root's: `card_in`, `fs::entry_owned` take the owner.
- **Applications is not a folder like the others** (`view/devices/apps.rs`, `install.rs`). A card
  there is an app:
  - **Ready or not.** `AppCard.ready` (the core's `eep::fetched`, asked on every listing — never
    cached): an app's folder is ready; an eep app's card file is ready when
    `$XDG_STATE_HOME/eep/roots/<id>` links to the card's `out` (an AppImage card's `out` is
    relative, so the link's target ENDS with it, whole path components); a found app always is.
    How far an install is comes from eep's activity file (`$XDG_RUNTIME_DIR/eep/activity.json`,
    followed by `apps.rs`: notify plus a re-read every 3 s while something is in flight; entries of
    a dead pid are not read). `devices::standing` → ready | updating | waiting | installing |
    finishing | failed; a tile that is not ready dims its icon behind a ring and says "Installing
    43%" under its name, the list's Type column says the same, the Applications place shows the
    percentage, the status line counts "N installing". A card or an `.AppImage` dropped or pasted
    into Applications is a plain copy/move (1777, sticky) and eep installs it; a click on an
    AppImage there asks eep again (`eep add`), it is never run from there.
  - **A click**: ready → `eep open <card>` (eep's first line of output replaces the "Opening…"
    toast). Still installing → a toast says how far. Waiting with no eep at it, or failed →
    Install now.
  - **Menus**: Open (or Install now / Try again) · Remove app (a found app: Hide app; one still
    installing: Cancel install — the card goes to the Trash, with Undo, and eep drops the
    download) · Properties. No Open with, Cut, Rename, Compress, links. The background: Get apps…
    (Komble), Paste, Select all, Grid/List, Refresh; no New folder. Ctrl+X refuses ("Apps stay in
    Applications"); a card dragged OUT is copied, never moved; cards copied or moved IN say
    "Installing…" (with Show) instead of the operations panel.
  - **A card anywhere else** is an app to install: the Install view (the app's icon and name over
    **Install**, "Version x · N MB to download" from `eep card`) → `eep add <card>` (the card MOVES
    into Applications) → the bar and "Installing… 43% · 114 MB of 264 MB" → **Open** / Done, or
    the error and Try again. Hide lets it go on; Cancel trashes the card. The same view is the whole
    of a small window for a card clicked outside Files: eep's handler runs `eep open --ask`, which
    execs `ewe-files-app --install=<card>` → a window titled `INSTALL_TITLE` ("Install an app",
    then "Install <name>") at `INSTALL_SIZE` (400 × 380); ewe's Hyprland rule `eep-install`
    matches that title to float it, centred, at that size — change one, change both. An app that
    lives in `/Applications` says that installing asks for an administrator's password, and
    "Finishing…" says it while eep's helper waits for it.
  - **Make an app** (eep 0.6): the menu of ONE archive eep takes (tar.gz, tgz, tar.xz, txz,
    tar.zst, tzst, tar.bz2, tbz2, zip) has it when `apps::takes_archives` (`eep --version` ≥
    0.6.0, a `-beta` counts as its release; asked once per eep binary). It is
    `eep add <archive> [--program <path>]` through a detached `sh` (`"$@"`: every argument its own
    argv; a program starting with `-` is refused): a "Making <name> an app…" toast until eep answers, then
    "<name> is in Applications" with Open; `choose` → "Which one starts <name>?" (the programs as
    rows), "Make the app" runs it again with `--program`; any other no is eep's `error` as it is;
    a closed password dialog says nothing.
  - Without eep a card is never handed to the GIO default: Files says "update ewe: it brings eep".
    An empty Applications says where apps come from. The place "Applications"
    (`places::apps_dir`: `$EEP_APPS_DIR`, else `/Applications` when it is a folder, else
    `~/Applications`) sits right under Home even before the folder exists; listing makes
    `~/Applications` on first open, never `/Applications`.
  - **The Trash across file systems**: a found app's card in `/Applications` and the home trash are
    often on two file systems and no `/.Trash-$uid` can be made, so `trash::move_across` copies a
    file (or link) into the home trash and removes it, and back on restore (a folder across file
    systems stays an error).
- **The grid has ONE tile height** (`view/pane/grid.rs`: a virtual grid with stretched cells; two
  lines for a name whether it fills them or not). Never make a tile's height depend on its
  content: a virtual grid that measures what it built to decide what to build never settles
  (0.3.1's Applications froze at 100 % CPU that way).
- **Window tiers** (`app.rs`, the window's width, or the `--shot-width` root): wide ≥ 1100 as
  designed; medium 760–1100 = places column 168px without its state chips, preview at most 38 %;
  compact < 760 = places hidden, the places button opens them as a drawer over the pane (closes on
  a place, Esc or a click outside), F9 opens the preview as an overlay with a close button — both
  session-only — and Split, Preview, Operations, New window fold into a ⋯ menu; tiny < 480 = the
  tab strip scrolls. F3 refuses ("Not enough room for two panes") when the panes would be under
  2 × 300px.
- **Narrow panes** (split view, the preview pane): the list drops Type (< 760px), then Modified
  (< 560px), then Size (< 400px) and the name ellipsizes, never vanishes. The toolbar condenses by
  pane width (wide ≥ 860, medium, narrow < 560): the filter becomes a button that expands in place
  of the crumbs, hidden/sort/view move into a ⋯ menu, and below 560 the crumbs collapse to "… ›
  folder" and New folder joins the menu. The Operations panel is a popover under its toolbar
  button.
- Measured (0.8, release, headless cage, warm disk): a painted folder in 250 ms where 0.7.0 took
  872 ms (back to back, 2026-12-06), 28–29 MB PSS in the fixture home (0.7.0: 316 MB), 31 MB with
  3200 entries, 38 MB with 10 000; scrolling 10 000 entries at 60 fps on about a third of a core
  (FILES-LIBEWE.md "Measured").

### Phones (0.5.0)

A phone paired over KDE Connect (ewe Mobile, the Phone plugin) is a row under Devices:
`Connect` while it is in reach, dimmed with no chip while it is away (a click says so), an eject
button while its storage is mounted. Inside it the crumbs and the tab read "Pixel › DCIM", not
`/run/user/1000/<id>/storage/emulated/0/DCIM` — every mounted device is a crumb root
(`path_crumbs` in `model/format.rs`), drives too. Disconnecting a device sends the panes that were
inside it Home.

- `crates/files-core/src/phones.rs` is the only file that knows KDE Connect: it asks kdeconnectd
  on the session bus (zbus) who is paired, in reach and mounted; Connect = its `mountAndWait`
  (sshfs under $XDG_RUNTIME_DIR, where GIO does not look), Disconnect = `unmount`; a watcher keeps
  the rows (signals only mean "look again") and emits `devices-changed`. NEVER starts the daemon:
  every call goes to its unique bus address. Verified against kdeconnect 26.08.3 and a Pixel
  (2026-11-26): `devices(false, true)`, the device's `supportedPlugins` / `isReachable` /
  `loadedPlugins`, `…/sftp`: `isMounted`, `mountPoint`, `mountAndWait` → `b`, `getDirectories` →
  `a{sv}` (folder → its name: `/run/user/1000/<id>/storage/emulated/0` → "Internal shared
  storage"), `unmount`. The sftp object only exists while the phone is in reach.
- **A method call to the name `org.kde.kdeconnect` starts the daemon** (D-Bus activation), and a
  daemon that was not running becomes a new device on the network. `owner()` asks the bus who
  holds the name (that starts nothing) and every call is addressed to that unique address;
  nobody home = no phones. `scripts/test-phones.sh` proves it on a private bus, then runs a
  stand-in daemon through list → Connect → Disconnect.
- The phone names its folders, and KDE Connect glues them onto its mount point: a folder is only
  taken when it is inside that mount with no `..` (`dir_ok`); names are one short line (`tidy`).
- What a phone shows is Android's doing: shared storage, never `Android/data`. The mount drops
  when the phone sleeps or leaves the Wi-Fi; the row then reads Connect again.
- `cargo test -p ewe-files-core live_phones -- --ignored --nocapture` reads the real daemon
  (states only, mounts nothing); `live_mount` connects and disconnects the phone in reach and
  prints counts (2026-11-26, a Pixel: one folder, 15 entries, unmounted clean).

## ewe Player (`apps/player-native`, binary `ewe-player`)

mpv's replacement as the video app, and the music app. Since 0.9.0 on libewe: the video is
GStreamer's (playbin3 → waylandsink on a sub-surface below a transparent window: the frames go
to the compositor, never through the UI's renderer), music is gapless GStreamer.
**`docs/PLAYER-LIBEWE.md` is the architecture** (the module map, the Message tree, the shared
parts, how to…, the video in a real compositor, the known differences from 0.8.1, the libewe
asks); the same contracts as 0.8.1 (its "contract inventory").

- **argv**: files, folders, `.m3u`, `http(s)://` page or media links; `--enqueue` appends to the
  running instance instead of replacing; `--scene=<name>` / `--shot=<name>` /
  `--shot-width=` are the screenshot hooks (`scripts/player-scenes.md`). `ewe-player <page-url>`
  is the public way to play a web page (Shaun; the retired Electron ewe Browser's "Play in ewe Player"); a second
  launch forwards it to the running window. `$EWE_MUSIC_DIR` overrides the music root.
- **State**: `$XDG_STATE_HOME/ewe-player/state.json` (0.8.1's `ewe.player.state` shape: mode,
  video prefs, music prefs, positions). At the first start 0.8.1's prefs and resume positions are
  read once from its WebKit localStorage (`src/import.rs`, read-only rusqlite; `imported.json`
  marks it done; the app's own file wins). The music index (`$XDG_CACHE_HOME/ewe-player/
  music-index.json`, Shaun reads it) and the art cache keep their paths and shape.
- **Links** (`ewe-player-core` `links.rs`, `src/video/links.rs`): a link whose path names media
  or that answers a media / HLS / DASH type plays as it is; anything else goes to
  `yt-dlp -J --no-playlist --flat-playlist --ignore-config` (60 s cap) and `pick()` chooses (HLS
  master, one progressive file, a muxed HLS variant, DASH); the site's `User-Agent` / `Referer`
  ride on the HTTP source; a playlist page becomes queue entries; resolved when current
  ("Getting the video…"), cached an hour, asked again once when a stream fails; a start that
  loads nothing in 20 s is asked for again once. `EWE_PLAYER_YTDLP=<path>` runs another yt-dlp.
- **Errors** (`failure.rs`): a page with no video, "needs yt-dlp", DRM, yt-dlp's own sentence,
  gst-libav only when it is missing (`EWE_PLAYER_LIBAV=0|1` forces the answer), else the codec
  in words. Actions: Open with another app (`ewe-files-app --open-with`), Open in ewe Web (`ewe-web`,
  then xdg-open; 0.9.1), Open in mpv (only when mpv is on PATH), Try again, Next.
- **Languages**: track menus say "English", "Русский · Commentary", "ქართული"; preferred audio
  and subtitle languages in the state; subtitles come on by themselves only when the sound is in
  another language (or unknown).
- **MPRIS**: `org.mpris.MediaPlayer2.ewe-player`, DesktopEntry `ewe-player` (Shaun's
  `playerctl -p ewe-player`, the shell's media card); music speaks to it only while the music
  view shows. Test it on a private bus only (`scripts/test-player-mpris.sh`, the music test's
  ignored one under `dbus-run-session`).
- **Idle**: one ordered `org.freedesktop.ScreenSaver.Inhibit` while a video plays (hypridle
  honours it), released on pause and before the window goes.
- **Drops** from other apps (files, folders, lists, a browser's link) through libewe's transfer
  worker (`src/playlist/drop.rs` maps `ewe::transfer::drops()`; the runtime serves the text
  clipboard and attaches the window). Prove them in a nested Hyprland, not only in cage.
- **Codecs**: H.264 / HEVC through the VA decoders (`gst-plugin-va`), everything else once
  gst-libav is in. Headless cage has no audio server: rank every audio sink out
  (`EWE_PLAYER_AUDIO=fake`, the scripts do) — never play sound out loud in a test.
- A window that is not a Wayland surface (X11) plays the sound only and says so.

## Verify (do this before reporting)

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
   `cargo test --workspace --locked` (scratch HOME), `cargo ewe lint` for each app you touched.
2. `cargo build --release -p <the app>` (the core changed: all three).
3. Launch headless and LOOK at the screenshot, dark and light:
   ```
   S=$(mktemp -d); for v in dark light; do mkdir -p $S/$v/quickshell;
     ../ewe/bin/ewe-theme build --conf /nonexistent --scheme ewe-$v --json $S/$v/quickshell/theme-tokens.json --css /dev/null; done
   HOME=<fixture> scripts/shot.sh target/release/ewe-files-app $S/dark /tmp/files.png --shot=list
   scripts/viewer-shots.sh target/release/ewe-viewer <fixture-home> <theme-root> <out> [scene…]
   PLAYER_SHOTS=<dir> scripts/player-shots.sh target/release/ewe-player <out> [scene…]
   ```
   `shot.sh` runs the binary inside `cage` (headless wlroots, pixman) under `dbus-run-session`,
   so nothing appears on the owner's screen and single-instance never reaches the live desktop;
   it prints the RSS/PSS of the app. The scenes and the comparisons with the Tauri builds are in
   each app's doc. Drops, the video's sub-surface and anything Hyprland-specific: a nested
   Hyprland with a sandboxed HOME, never the live desktop.

## Gotchas already hit

- **Hyprland offers a drag and the selection to a client's FIRST `wl_data_device` only**
  (`dataDeviceForClient`; wlroots offers them to every device, so cage hides it). An app has
  exactly one — libewe's transfer worker's, which serves iced's text clipboard too. A second
  device (smithay-clipboard's, or an app-side one like the Player's drop code before 0.9.0)
  silently takes every drag. And the worker refuses a drag over a window it was not attached
  to: an app-side runtime must call `transfer::attach` per window.
- **A canvas image is not clipped by `container(..).clip(true)`** (libewe's software renderer,
  iced 0.14): the container only narrows its child's viewport, a canvas draws without a layer,
  and the renderer clips images to their layer — ewe Viewer's picture at 200 % covered the header
  and toolbar. Wrap the canvas in a layer (`apps/viewer-native/src/view/layer.rs`).
- **Parsers recurse on what nests**: Blitz's parse and resolve, usvg's converter, our own
  converters. A few KB of zip hold 20 000 nested elements. Read the depth off the markup first
  (`ewe_html::doc::markup_depth`, `ewe_look::picture::xml_depth`, the readers' `xml::parse`) and
  run such work on a thread with a big stack (`ewe_html::doc::STACK`).
- **waylandsink's area position is the host surface's pending state**: commit the host after
  every render rectangle (ewe Player's letterbox sat 40 px high until it did). Hyprland rounds
  every surface of a window, the video's sub-surface too — the host is as big as the window.

ewe Files' own (libewe, iced) are in docs/FILES-LIBEWE.md ("Gotchas met in phase 1", "… in the
review fixes"); the ports' in VIEWER-LIBEWE.md and PLAYER-LIBEWE.md. The Tauri / WebKit ones
(CORS on the media server, WebKit's media buffer, foliate, pdf.js, Solid's `<For>`) live with
the code at the tag `tauri-final`.

- **Every notify watcher must drop `EventKind::Access(_)`** — its inotify mask includes OPEN and
  CLOSE_NOWRITE, so the watcher's own read of the file is an event: one read of
  theme-tokens.json started a loop (0.4.0 and before). A folder watch fires on our own
  `read_dir` the same way; `watch.rs` drops them.
- **Locks in ops.rs: never a job's `progress` while `state` is held** (`list()` clones the jobs
  out first). A job that finished while the window asked for the list deadlocked the app.
- **A copy onto itself** (paste into the same folder) gets a new name without a question;
  `place()` never removes the file it is about to copy, and a folder is never copied into
  itself. A merge moves child by child (what was skipped stays in the source). A stopped copy
  removes its half file.
- **bsdtar takes a member name as a pattern**: `[Group] Title/001.jpg` matched nothing.
  `glob_escape` in the comics reader.
- GIO types are not `Send`: keep mime/app calls on one GLib thread.
- lofty 0.22: `Tag::get_string(&ItemKey::X)` takes a reference; lofty reads no ASF/WMA tags
  (WMA shows up as "Unknown album" with the file name as title).
- Headless cage has no audio server: GStreamer falls back to a fake sink, audio files still
  play and advance but nothing is audible. VA-API decoding works there
  (`GST_DEBUG=GST_ELEMENT_FACTORY:4` shows `vah264dec` / `vah265dec` being created).
- ffmpeg's `gradients` filter writes semi-transparent RGBA PNGs; a test cover that "does not
  show" may just be 35 % opaque — generate covers with `-pix_fmt rgb24`.
- `heif-dec` writes `out-1.jpg`, `out-2.jpg` … instead of `out.jpg` when a file holds several
  top-level pictures (bursts): `picture::settle` keeps the first. It decodes AVIF too (dav1d).
- `chardetng` 1.0 has no confidence score: `confident` = the guess is the same with and without
  the language hint and decoding had no errors. Give it whole files when you can (`complete`):
  a prefix must be fed with `last = false` or a cut character counts against the guess.
- `scripts/shot.sh` uses the real `$HOME` unless you export another one: the apps then write
  the owner's `recently-used.xbel` and `~/.local/share/<app>/`. Run it with
  `HOME=<tmp> scripts/shot.sh …` for fixtures. Its cleanup `fusermount3 -uz`'s the document
  portal and gvfs fuse dirs inside the session runtime dir before `rm -rf`.
- The agents' scratchpad is shared between parallel app agents: write into a per-app
  subfolder (`scratchpad/viewer/…`) or the other agent's screenshots get overwritten.
