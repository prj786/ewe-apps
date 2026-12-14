# ewe apps — map for agents

Three first-party apps of the ewe desktop in one repo and one Arch package: **ewe Files**
(`ewe-files-app`), **ewe Player** (`ewe-player`), **ewe Viewer** (`ewe-viewer`). ewe Files is a
native Rust app on **libewe** (ewe's iced toolkit, since 0.8.0; `docs/FILES-LIBEWE.md`). ewe Player
and ewe Viewer are Tauri 2 on the system WebKitGTK, Solid + TypeScript + Vite in the window, Rust
underneath, the UI ported from ewe Browser. `docs/PLAN.md` is the plan and the status list; this
file is how the repo works. The workspace rules in `../AGENTS.md` apply (no raw colours/sizes/
durations in CSS outside `tokens.css` fallbacks, nor in Rust views outside tokens; never edit
`~/.config` or anything deployed; Arch only).

## Layout

```
package.json, pnpm-workspace.yaml   pnpm workspace: packages/*, apps/player, apps/viewer  (run pnpm as
                                    npx -y pnpm@11.13.0; apps/files has no package.json)
Cargo.toml                          cargo workspace: crates/core, crates/files-core, apps/files,
                                    apps/{player,viewer}/src-tauri; one target/ for all. libewe comes
                                    from git, pinned by `rev` (apps/files/Cargo.toml), and
                                    `[patch.crates-io] iced_tiny_skia` takes libewe's patched copy of
                                    iced's software renderer at the same rev
packages/shared  @ewe/shared        pure TS, tested with vitest: models (Point/Rect/Size/ThemeTokens),
                                    menu placement, files.ts (FsEntry, places, kinds, sort/filter,
                                    gvfsLabel, sync helpers), music.ts (albums/artists/search/shuffle),
                                    media.ts (rawUrl/thumbUrl/coverUrl/pictureUrl), text.ts (textUrl,
                                    readText, TEXT_ENCODINGS + their words), format.ts, requests.ts (the
                                    shapes the core returns: Launch, AppInfo, MimeInfo, …)
packages/ui      @ewe/ui            Solid kit: Icon (Lucide paths inline), Menu (+submenus, swatches),
                                    Switch, Segmented, EmptyState, Dialog, Toast(s), Tooltip, Slider,
                                    ProgressBar, Tabs, Toolbar/IconButton/Button, Field, OpenWith +
                                    AppRows (the design system's "Open with" card); styles/
                                    (tokens.css, base.css, components.css, fonts.css + Geist woff2);
                                    theme/ (parseEweTokens, applyTheme, followTheme); app/bridge.ts
                                    (boot, getLaunch, onLaunch, getMediaServer, getAppVersion, addRecent,
                                    trace), app/fonts.ts (fontsReady)
crates/core      ewe-app-core       theme (read + notify watch), server (axum loopback media server),
                                    thumbs (freedesktop cache), text (any encoding → UTF-8: BOM, UTF-8,
                                    chardetng + encoding_rs), picture (HEIC → cached JPEG; HEIC/AVIF/
                                    JXL decoded for thumbnails), cover (lofty + sidecar), recent
                                    (recently-used.xbel), mime (GIO), exif (kamadak-exif → ExifInfo),
                                    eep (eep app cards: name + embedded icon, cached per path+mtime),
                                    launch (argv), app (the Tauri builder; `run_with` takes a builder
                                    hook for app plugins), commands (the Tauri commands), xdg,
                                    crash (a panic → one line in the journal), pointer (hover ends
                                    when the pointer leaves the window)
apps/{player,viewer}                index.html, vite.config.ts (ports 5182/5183), src/{index.tsx,
                                    App.tsx, app.css}; src-tauri/{Cargo.toml, tauri.conf.json,
                                    capabilities/default.json, icons/, src/lib.rs (SPEC + run)}
apps/files                          ewe Files on libewe (package + binary `ewe-files-app`): src/ (app,
                                    model, view, services), i18n/{en,ka}, tests/; see "ewe Files"
                                    below and docs/FILES-LIBEWE.md (architecture, module map, how to
                                    add a call / dialog / menu, shots, measurements). It builds the
                                    core with `default-features = false` (no Tauri, no GTK)
crates/files-core                   ewe-files-core: ewe Files' back end, no UI toolkit (fs, ops, trash,
                                    archive, search, places, props, watch, apps, misc, devices, phones,
                                    dbus; events through an `Emit` callback)
apps/viewer-native                  ewe Viewer on libewe, being ported (package + binary + app id
                                    `ewe-viewer-next` until the switch): docs/VIEWER-LIBEWE.md (the plan,
                                    the contract inventory, architecture, scenes, measurements, the
                                    security review, the Phase 4 checklist). `src/work.rs`: every reader
                                    job off the UI thread with its panic caught; `src/print.rs`: the one
                                    way to the print portal; `src/view/layer.rs`: a child clipped in a
                                    renderer layer (canvas images ignore a container's clip)
crates/{poppler,viewer-core,look}   ewe-poppler (poppler-glib + cairo by dlopen, a document per thread),
                                    ewe-viewer-core (the Viewer's back end without Tauri), ewe-look
                                    (highlight, code view, Markdown, pictures — ewe Files re-exports them)
crates/{html,book,office}           ewe-html (the ONE Blitz engine, pinned there only: a gate answering
                                    `data:` + the caller's scheme, refusing deep markup; one font set with
                                    libewe's Geist; doc::load/paint; the Word worker), ewe-book (EPUB/FB2,
                                    CFIs, pages cut between lines, on its own thread), ewe-office (DOCX →
                                    HTML pages; xlsx/xlsm through calamine, .ods/.xls/csv by our readers;
                                    SheetJS's number formats). Nothing parses past 512 nested elements
crates/player-core                  ewe-player-core: ewe Player's back end, no UI toolkit (library, subs,
                                    playlist, folder, probe, shots, recents, userdirs, support, links,
                                    inhibit, MPRIS with a callback) + the page's rules ported from
                                    @ewe/shared (media, languages, failure, encodings); the Tauri Player
                                    re-exports it
apps/player-native                  ewe Player on libewe, the port in progress (package + binary
                                    `ewe-player-next` until the switch): docs/PLAYER-LIBEWE.md (the
                                    plan, the contract inventory, the merged architecture, the known
                                    differences, the measurements, the phase-4 switch checklist);
                                    scripts/player-{fixture,shots,side,measure}.sh + player-scenes.md,
                                    scripts/test-player-mpris.sh (MPRIS on a private bus)
packaging/                          *.desktop (MimeType lists, StartupWMClass = binary), icons/*.svg
                                    + hicolor PNGs (scripts/gen-icons.sh)
PKGBUILD, .github/workflows/{ci,release}.yml, VERSION, LICENSE (GPL-3.0-only)
scripts/shot.sh                     headless launch + screenshot + memory (see Verify)
scripts/perf.sh                     headless launches with EWE_APPS_TRACE=1: every start-up mark in ms
                                    since the launch, several runs and the median (see "Start-up")
```

## Commands

```
npx -y pnpm@11.13.0 install
npx -y pnpm@11.13.0 typecheck            # tsc in every package
npx -y pnpm@11.13.0 lint                 # eslint flat config: typescript-eslint strict + eslint-plugin-solid
npx -y pnpm@11.13.0 format               # prettier (format:check in CI)
npx -y pnpm@11.13.0 test                 # vitest: packages/shared, packages/ui
npx -y pnpm@11.13.0 test                 # also apps/viewer: memory, csv, exif, flags
cargo test --workspace                   # the core's unit tests (Range, token, thumbnails, xbel, launch, mime, theme watch, exif, text encodings, HEIC, eep cards + /app-icon) + ewe-files-core + ewe Files (the window under ewe::test, launch, i18n) + the viewer's comics + the player's subtitles in every encoding
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check
scripts/test-phones.sh                   # ewe Files' paired phones against a stand-in kdeconnectd, on a private bus
scripts/test-fm1.sh                      # ewe Files' org.freedesktop.FileManager1, on a private bus
cargo build --release -p ewe-files-app   # → target/release/ewe-files-app (plain cargo: no Tauri in it)
cargo build --profile fast -p ewe-files-app   # optimised, quick to link: shots and feel, never numbers
cd apps/viewer && npx -y pnpm@11.13.0 tauri dev                 # dev with HMR (same for player)
cd apps/viewer && npx -y pnpm@11.13.0 tauri build --no-bundle   # → target/release/ewe-viewer
target/release/ewe-viewer --version      # {"ok":true,"name":"ewe-viewer","product":"ewe Viewer","version":"0.8.1-beta"}
target/release/ewe-files-app --version   # {"name":"ewe-files-app","ok":true,"product":"ewe Files","toolkit":"libewe 0.1.0-alpha.1","version":"0.8.1-beta"}
```

Build ewe Player and ewe Viewer through the Tauri CLI, never bare `cargo build`, for anything you
run: tauri-build decides dev-vs-production at compile time and a plain cargo build bakes the Vite
devUrl into the binary (`cargo test` / `clippy` are fine). ewe Files is plain cargo. All three
apps share `target/`.

**libewe changes for an app here** (a fix, a widget): pin the new libewe commit by its full `rev`
in `apps/files/Cargo.toml` (both lines) and in the root `[patch.crates-io] iced_tiny_skia`; the
next cargo command rewrites `Cargo.lock` (commit it: CI and the package build use `--locked`). While libewe itself is being changed, a local `.cargo/config.toml`
(ignored by git, never committed) may patch it to a checkout:
`[patch."https://github.com/prj786/libewe"] libewe = { path = "…/libewe/crates/libewe" }` (and
`ewe-desktop`, `ewe-tokens`; `iced_tiny_skia` under `[patch.crates-io]`). Delete it before a
release and prove the build with the network-fetched libewe.

## How the pieces talk

This section is the Tauri side (`ewe-app-core` with its `tauri` feature): ewe Player and ewe
Viewer. ewe Files gets the same contracts from libewe's runtime instead — `--version` as JSON,
one instance (a second launch hands its argv to the first over the session bus,
`org.ewe.ewe-files-app`), app id = binary = `StartupWMClass`, no minimum window size, the live
theme from `theme-tokens.json`, a panic as one line in the journal — and uses the core's
non-Tauri modules (thumbs, text, picture, mime, eep, launch, xdg, trace) directly, with no
media server: see "ewe Files".

- **Start-up** (`crates/core/src/app.rs`, `ewe_app_core::run(SPEC, generate_context!(),
handler![…])`): `--version` prints JSON and exits 0 (rule 5); `glib::set_prgname(id)` before GTK
  starts so the Wayland app_id = binary name = `StartupWMClass`; `tauri-plugin-single-instance` —
  a second launch focuses the window and emits the `launch` event with its parsed argv; the media
  server and the theme watcher start; one window `main` (undecorated, Hyprland tiles) opens
  `index.html`; when it closes Tauri exits (nothing resident). Add app commands with
  `ewe_app_core::handler![my_cmd]` — it already lists the core's. Every window goes through
  `window_builder` in app.rs: built hidden and then shown, with the theme's variant and page
  colour, and with the **boot script** (`window.__ewe = { theme, server, app, launch, dirs }`,
  `boot()` in the kit) — see "Start-up".
- **A window has no minimum size** (0.5.1; `AppSpec` is `width` × `height` only). Hyprland gives
  a tiled window the size of its tile whatever it asks for; a window that insists on more is
  drawn squeezed into the tile on a scaled screen (cropped at scale 1) while the pointer is not,
  so every hover, click and drop lands beside what is drawn. The page takes any size: see
  "Small windows". Only a `WindowShape` with `resizable: false` keeps a fixed size.
- **Every window passes through `finish()`** (app.rs), which also connects `pointer.rs`: on
  Wayland a pointer leave carries no position, GDK fills in the last one (inside the window) and
  WebKit kept `:hover` on the element there — a place or a tile stayed lit while the pointer was
  in the next window. The leave event's point is moved outside the view before WebKit reads it.
- **A panic is said in the journal** (`crash.rs`, installed first thing in `run_with`): a
  desktop app's stderr goes nowhere, so a panic was "the window vanished". The release profile
  unwinds (since the Viewer port's security review): a panic on a worker that catches its jobs
  (ewe Viewer's `work.rs`, its workers, ewe-look's decoder) costs that job; on the UI thread it
  still ends the app. `journalctl -t ewe-files-app -p crit` (the binary's name) has the sentence.
- **Launch args** (`launch.rs`, `getLaunch()` / `onLaunch()`): tokens starting with `--` are
  `flags` (use `--key=value`; a flag's value is never a separate token), everything else is a
  path (`file://` URLs decoded, relative paths joined to `cwd`, other URLs dropped). `--demo`
  opens the kit gallery in the placeholder apps.
- **Theme** (`theme.rs`, `packages/ui/src/theme/`): the core reads
  `$XDG_CONFIG_HOME/quickshell/theme-tokens.json` (v3) and watches the directory (ewe-theme
  renames a temp file into place), emitting `theme-changed` with the raw JSON. The webview maps it
  with `parseEweTokens` exactly like ewe Browser's `ewe-theme.ts`: colours (`#AARRGGBB` → rgba)
  and shadows into `vars`, shape/size (× `accessibility.text_scale`)/fonts/weights/motion
  (`÷ speed`, reduce motion → 1ms) into `base`; `applyTheme` sets them on `:root` and
  `data-theme` = the scheme variant. `followTheme()` in `index.tsx` does it before the first
  render. `tokens.css` holds the Ewe Dark/Light fallbacks (light-dark()) for when there is no file.
- **Media** (`server.rs`, `@ewe/shared` media.ts): `getMediaServer()` → `{port, token}`;
  `rawUrl(server, path)` = `http://127.0.0.1:<port>/raw/<name>?path=…&t=…` (single-range 206,
  `Accept-Ranges`, ETag/304, content types incl. mkv/opus/flac fixes), `thumbUrl(server, path,
128|256|512)` (freedesktop cache read/write, `image` crate with EXIF orientation,
  `ffmpegthumbnailer` for video, embedded cover for audio, HEIC/AVIF/JPEG XL through
  `heif-dec`/`djxl`, 3 generations at once), `coverUrl`.
  `appIconUrl(server, path, mtime)` = `/app-icon?path=&m=&t=`: the icon an eep card embeds
  (PNG or SVG as it is, `nosniff` + a sandbox CSP, ETag = size + mtime → 304s).
  Only regular files under absolute paths; 403 without the token; the CSP allows
  `http://127.0.0.1:*` for img/media/connect only. `EWE_APPS_MEDIA_SERVER_FILE=<path>` makes the
  app write `{port, token}` there (tests, curl).
- **Text in any encoding** (`text.rs`, `/text/<name>?path=&t=[&enc=][&max=]`, `readText()` in
  @ewe/shared): a BOM (UTF-8/16) wins, then valid UTF-8, then BOM-less UTF-16 (NULs in every
  other byte), else Firefox's `chardetng` guesses with a hint — the language tag in the file
  name (`Movie.ru.srt` → `ru`) or the system locale (`LC_ALL`/`LC_CTYPE`/`LANG`) mapped to the
  TLD chardetng weighs — and `encoding_rs` decodes. The route answers UTF-8 with
  `X-Ewe-Encoding` (WHATWG name), `X-Ewe-Encoding-Confident` (0 = the hint swayed the guess)
  and `X-Ewe-Truncated`, all three exposed through CORS; `enc=` forces any WHATWG label, `max=`
  reads a prefix (default 2 MB, at most 32 MB; a character cut in half is dropped). Used by the
  Viewer's text view / Markdown / CSV, Files' quick look and preview (the core's `text` directly,
  no route), the Player's subtitles
  (`subtitle_vtt {path, encoding?}` → `{vtt, encoding, confident}`) and `.m3u` titles. The
  fixtures (`crates/core/tests/fixtures/text/`, written by Python's codecs with
  `make_text_fixtures.py`) are one subtitle in cp1251/1253/1254/1255/1256, GBK, GB18030, Big5,
  Shift_JIS, EUC-KR, Latin-1, UTF-16 with and without a BOM and UTF-8.
- **Phone pictures** (`picture.rs`, `/picture/<name>?path=&t=`, `pictureUrl()`): WebKitGTK 2.54
  shows AVIF and JPEG XL itself (libavif, libjxl) but has no HEIF decoder, so `.heic/.heif/.hif`
  go through `heif-dec -q 92` into `$XDG_CACHE_HOME/ewe-apps/pictures/<md5 uri>-<size>-<mtime>.jpg`
  (a changed file gets a new copy and the old one goes; least recently used pruned at 512 MB;
  two conversions at once; 30 s limit per decoder). heif-dec applies the HEIF rotation and
  writes EXIF orientation 1, so the JPEG is upright and WebKit does not turn it again; the info
  panel reads EXIF from the original (kamadak-exif reads HEIF). Thumbnails of HEIC/AVIF/JXL
  decode into a temp PNG (`heif-dec`, `djxl`, `avifdec`, then `magick`), or reuse the viewable
  copy when the Viewer already made one. `libheif` is a dependency of the package.
- **User text direction** (L4): every element that shows a name, title or tag (file rows,
  grid, crumbs, places, tabs, menus, song lists, Now playing, Viewer tabs/toolbars/start
  screen) carries `dir="auto"`; the kit's base.css gives `:where([dir='auto'])`
  `text-align: match-parent`, so an Arabic or Hebrew name reads right to left with its ellipsis
  at its own end but lines up with the left-to-right chrome (never mirrored). Text views use
  `unicode-bidi: plaintext` per paragraph/line. The font stacks get Noto faces for Arabic,
  Hebrew, Georgian, Armenian, the Indic scripts, Thai, Lao, Khmer, Myanmar and Ethiopic before
  `system-ui` (`SCRIPT_FONTS` / `withScriptFonts` in the kit's theme/parse.ts, mirrored in
  tokens.css); CJK is left to fontconfig (Source Han Sans by language).
- **Recent files** (`recent.rs`, `addRecent(path, mime?)`): parses `$XDG_DATA_HOME/
recently-used.xbel`, bumps or adds the entry with this app in `bookmark:applications`
  (`exec="'ewe-viewer %u'"`), prunes entries older than 30 days (GTK's default), writes atomically 0600. ewe Browser's Home and GTK dialogs read it.
- **Mime + apps** (`mime.rs`, commands `mime_of`, `apps_for {contentType, all?}`, `default_app`,
  `set_default_app {desktopId, contentType}`, `launch_with {desktopId|null, paths}`): GIO, on the
  main thread (GIO objects are not Send; these commands are sync) — except `mime_of`, which reads
  the file's first bytes and runs off it (only for a regular file: opening a FIFO never returns).
  An `AppInfo` carries `iconPath`, the icon's file from the GTK icon theme (`icon_file`, main
  thread): the page shows it with `rawUrl()`.
- **Open with** (`OpenWith` + `AppRows` in the kit, design system "File picker → Open with", the
  same card as the shell's `AppChooser.qml`): a 400px dialog, "Choose an app for “name”.", rows
  `control-2xl` tall with the app's own icon, the default first and chosen (`accent-subtle` + a
  check), six rows then it scrolls, "Other apps…" (every app + a search field), "Always use this
  app for <type> files", and in the footer "Find an app in Komble…" on the left, Cancel and Open.
  ↑ ↓ move, Enter or a double click opens. ewe Viewer (the app menu, the picture's ⋯, the "cannot
  show this" page); ewe Files draws the same card natively (`view/dialogs/open_with.rs`, also what
  `ewe-files-app --open-with=<path>` and the Player's "Open with another app" show).
- **Shortcut keys** (`comboKey(e)` in `@ewe/shared`): the Latin letter of a key in lower case —
  `e.key` when it is one, else the letter printed on the key (`e.code`). Compare shortcuts with
  it, never with `e.key`: under Caps Lock `e.key` is "C", on the Georgian layout "ც", and Ctrl+C
  and friends were dead in both.
- **Kit conventions** (from ewe Browser): every on/off is a `Switch`, 2–5 choices a `Segmented`,
  menus are data (`MenuEntry[]`) rendered by `Menu` at a `Point`, `EmptyState` for empty pages,
  `toast()` for short confirmations, `Dialog` for anything modal. `.page` is `surface-raised`,
  headers `.app-header`, `.toolbar` rows with `.toolbar-spacer`. No `text-transform: uppercase`.
  Icons: add Lucide paths to `Icon.tsx` (`ICONS`), stroke 2, 24-box.
- **Hints** (`data-tooltip`, the `Tooltip` wrapper, every `IconButton`) are ONE bubble for the
  window (`installTooltips()` in the kit, called in each `index.tsx`; `placeTooltip` in
  @ewe/shared, tested): placed by measuring, so it is inside the window at every edge and
  nothing that scrolls can cut it. The side is CSS — `--tip-side: above | below | left | right`
  on the element (bars: below; the Player's rail: right) — and it takes
  the opposite side when there is no room. It has no box while hidden (`display: none`). A
  `title=` attribute is NOT this: WebKitGTK hands it to GTK, which draws its own tooltip window
  around the pointer, in the GTK theme, free to hang out of the window over a neighbour.
- **Small windows** (0.5.1, the kit's part): a `Segmented` wider than what holds it scrolls
  inside itself and brings the chosen item into view; a `Dialog` in a window under 420 px high
  scrolls as a whole card (its body used to shrink to nothing and the buttons hung out), and its
  actions wrap; a tab strip keeps its + pinned at the end, brings the open tab into view when
  the strip is resized too, and under 480 px (`@container app`) gives every other tab a short
  label. Look at a change in a 240 × 200 window before calling it done, in a real window: a nested
  Hyprland with a headless output (`hyprctl output create headless`, any mode and scale) tiles
  or floats it at any size; `--shot-width` only narrows the root inside a 1280 px viewport.

## Start-up (measure, do not guess)

`scripts/perf.sh <binary> <theme-dir|-> [args…]` launches the app in headless cage with
`EWE_APPS_TRACE=1` and prints the marks as ms since the launch (`PERF_RUNS`, default 5, then the
median): `main`, `setup`, `services`, `window`, `setup-done` from Rust (`crate::trace::mark`),
`page:script`, `page:fonts`, then `page:ready` (Viewer: the picture or the first PDF page is
drawn; `page:pdf-worker` says pdf.js parses in a worker) from the page (`trace(label)` in the
kit, once per label). ewe Files (libewe) marks `main`, `window`, `listed` and `painted` (the
first folder is in, and drawn) from Rust. Without the variable a mark costs nothing. Run it
with `HOME=<fixture>`.

ewe Files 0.8 (libewe, tiny-skia, release, headless cage, warm disk, medians of 7), measured back
to back with the installed 0.7.0 on 2026-12-06: a painted folder in **250 ms** (0.7.0 on Tauri:
872 ms), 28 MB PSS (0.7.0: 316 MB). Phase 3 measured 134 vs ~405 ms on a quieter day
(docs/FILES-LIBEWE.md "Measured"); compare builds on the same box, back to back. The rest of this
section is the Tauri apps.

Measured 2026-11-23 (release, headless cage, warm disk, medians of 5–7 runs, ±30 ms between
runs): ewe Files (then Tauri) to a painted folder **568 → about 405 ms**, ewe Viewer to a
4000×3000 JPEG **597 → 470–500 ms**, to a PDF's first page **686 → about 560 ms**. What the
difference was, each found with strace (`pacman -Sp strace`, unpacked into a temp dir — nothing
installed):

- **A window is built hidden and then shown** (`window_builder` / `finish`). tao shows a window
  BEFORE it turns the decorations off; on Wayland GTK then builds its own title bar for that
  moment and loads three symbolic icons, and since gdk-pixbuf 2.44 every image is decoded by a
  sandboxed glycin loader that has to be spawned (bwrap) — ~40 ms of every launch (125 ms under
  strace) for a title bar nobody sees. Never load a pixbuf on the start-up path.
- **The page does not ask for what the core can hand it.** The first IPC answers come back ~45 ms
  after the first call, whatever is asked. The boot script puts the theme tokens, the media
  server, the app's identity, this window's launch and "which of its paths are folders" on
  `window.__ewe` before any script: `followTheme()` applies the theme in the same task (the first
  paint wears it), `getLaunch()` / `getMediaServer()` / `getAppVersion()` resolve at once. The
  Viewer opens a tab at once and checks the file behind it. A window whose launch the core does not know gets `launch: null` and asks as before.
- **Render after the fonts** (`fontsReady()`, and the `<link rel="preload">`s in index.html). The
  faces are web fonts; text laid out before they arrive is measured with fallbacks, and WebKit
  finds a fallback by trying every family of the stack in turn, opening each font file — eighteen
  Noto script faces, none with a Latin letter, once per weight and size: 190 files, 150–250 ms.
- **The Latin face second** (`LATIN_FALLBACK` in theme/parse.ts, mirrored in tokens.css): "Noto
  Sans" / "Noto Sans Mono" right after Geist, before the script faces. A character Geist lacks —
  the narrow no-break space ICU writes in "5:45 PM" — walked the whole stack the same way, in
  every list of dates.
- tao asks the portal for the colour scheme unless the builder gets a theme: it gets the tokens'
  variant.

What is left is GTK's own start (~105 ms to `setup`) and WebKit's (~165 ms from the window to
the page's script).

## ewe Viewer (`apps/viewer`)

```
src/App.tsx                 tabs (Ctrl+T/O open, Ctrl+W close, Ctrl+Tab, Ctrl+1–9), start screen when none,
                            drag-and-drop (webview drag-drop event), single-instance `launch` → more tabs,
                            app menu (Open…, Open with…, Show in folder, About); every tab's view stays
                            mounted (hidden) so it keeps its place
src/views/PdfView.tsx       pdf.js viewer components (PDFViewer + EventBus + PDFLinkService +
                            PDFFindController, pdf_viewer.css imported and recoloured in app.css):
                            continuous / single / two pages, fit width / page / actual / zoom menu,
                            Ctrl+wheel + pinch, own thumbnails (lazy canvases) + outline sidebar, find bar
                            with highlights, forms (ENABLE_FORMS) + "Save a copy" (saveDocument → GTK save
                            dialog → save_bytes), rotate, presentation (window fullscreen, one page,
                            Esc), print (lib/print.ts renders every page to an image at 150 dpi into
                            #print-pages, then window.print()), password dialog (onPassword), night mode
                            (CSS invert), properties dialog, page + zoom + mode + rotation remembered
src/views/EpubView.tsx      <foliate-view> from src/vendor/foliate-js (MIT, see VENDORED.md): paged /
                            scrolled, contents, font size, auto / light / sepia / dark page colours
                            (renderer.setStyles), CFI remembered; keys inside the book iframe are re-sent
                            to the window
src/views/ComicView.tsx     pages from the core (comic_list / comic_page → blob URLs, ±6 cached), one page
                            or a spread (cover alone, right-to-left), fit page / width
src/views/TextView.tsx      ewe Browser's textview: highlight.js core + 24 languages, marked + DOMPurify,
                            relative images → raw URLs, first 2 MB, Source / Preview, wrap, text size;
                            text from the core's /text in any encoding, the toolbar's encoding button
                            opens Automatic + TEXT_ENCODINGS (the choice remembered per file)
src/views/DocxView.tsx      docx-preview (pages, zoom, Ctrl+P prints the document itself)
src/views/SheetView.tsx     SheetJS for xlsx/xlsm/xls/ods (dense sheets), lib/csv.ts for csv/tsv; column
                            letters, frozen header row, one tab per sheet, first 5000 rows
src/views/ImageView.tsx     fit / actual / zoom at the cursor / drag, pinch (gesture events), rotate,
                            flip, slideshow, ←/→ through the folder (folder_images), info panel (stat +
                            EXIF rows from lib/exif.ts), copy (wl-copy), set as wallpaper (ewe-conf),
                            move to Trash (GIO), Open with…; HEIC/HEIF through the core's /picture.
                            `current` is the picture asked for, `shown` the one on the stage: the next
                            one is decoded off the page and swapped in with its size (no flash at 100 %,
                            no easing on a swap or while the window resizes); the tab, the title and
                            the app menu follow it (`onPath`). A wheel notch is a zoom step, a touchpad
                            swipe zooms as far as it travels (lib/wheel.ts)
src/views/OtherView.tsx     ODT / PPTX / DOC…: type, size, GIO apps, "Open with the default app"
src/views/Start.tsx         recent documents from recently-used.xbel (recent_documents), thumbnails from
                            the core's cache for pictures and pdf.js' first page for PDFs
src/lib/{kinds,memory,csv,exif,flags,wheel}.ts   pure, unit-tested (vitest in apps/viewer);
                            wheel.ts: `isNotch`, `wheelStepper` (one step per notch or per stretch of
                            a swipe; `once` = one page per swipe), `smoothZoomFactor`
src/lib/store.ts            positions.json under $XDG_DATA_HOME/ewe-viewer (store_read/store_write, debounced,
                            flushed on pagehide); small UI settings in localStorage
src/lib/pdfjs.ts            loads pdf.js once: worker bundled by Vite (?url), standard_fonts / cmaps / wasm /
                            iccs copied to dist/pdfjs by the plugin in vite.config.ts (dev middleware too)
src/lib/debug.ts            window errors, rejections, console.error/warn → `debug_log` → stderr
src-tauri/src/commands.rs   store_read/write, file_stat, folder_images, image_info (core exif), trash_file
                            (GIO), open_external (GIO, http/https/mailto only), set_wallpaper (what
                            nemo-actions' ewe-set-wallpaper.sh does), copy_image (wl-copy), save_bytes
                            (raw IPC body + `path` header), comic_list / comic_page (raw IPC response),
                            recent_documents, debug_log
src-tauri/src/comics.rs     natural order (tested), page filter, zip in-process; CBR/CB7 via bsdtar → 7z →
                            lsar/unar
```

The PDF toolbar condenses by its width: icon-only below 760 (the page modes become one button
with a menu, the zoom shows only its percent, "Save a copy" an icon), and below 560 Find and the
page modes move into ⋯; below 440 the zoom steps and "of N" go and night mode joins ⋯, below
310 the page arrows too (`tightBar` / `tinyBar`: ⋯ itself used to leave the window). The text
bar loses its size steps and the file's name under 300. Every `.view-toolbar` scrolls sideways
as a last resort. The picture toolbar: below 640 Previous/Next (the arrows over the
picture and ← → stay), Fit, Rotate and Slideshow leave it (the last three join ⋯) and the zoom
shows only its percent; below 430 the − / + buttons and the meta line go too. The image info
panel takes at most half the window, the PDF/book sidebar at most 45 %.

Launch flags (all `--key=value`, for the paths on the same command line): `--page=N`, `--find=text`,
`--sidebar=pages|contents`, `--mode=continuous|single|two`, `--zoom=page-width|page-fit|1.5`,
`--night`, `--present`, `--fill=field=value` (PDF); `--toc`, `--flow=paged|scrolled`,
`--theme=auto|light|sepia|dark` (books); `--spread` (comics); `--source` (Markdown); `--sheet=N`
(spreadsheets); `--info`, `--slideshow`, `--zoom=200` (pictures); `--encoding=windows-1251` (text:
read as that, not remembered), `--encoding-menu` (opens the encoding menu); `--open-with` (the
Open with card for the first file). They are also how `scripts/shot.sh` reaches every state
headless.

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

## ewe Player (`apps/player`)

```
src/App.tsx            mode (Video | Music, a Segmented in the header), opening paths/URLs/M3Us
                       (listMedia expands folders; all-audio → the music view, else the video queue
                       + folder siblings), dialogs (plugin-dialog), fullscreen + mini window ops,
                       MPRIS command routing to the active view's Transport, drag and drop, Ctrl+O/L
src/video/VideoPlayer.tsx  <video> (crossorigin for local files only) + the auto-hiding control bar (seek with buffered
                       ranges + hover time, ±10 s, frame step , . , speed [ ], volume 0–150 % via a
                       Web Audio gain above 100 %, subtitles: in-file textTracks + sidecars by name
                       as blob <track>s from `subtitle_vtt`, audioTracks picker, fit/fill/zoom/rotate,
                       F fullscreen, mini, S screenshot via ffmpeg, resume, codec errors in words)
src/video/Playlist.tsx queue (HTML5 drag to reorder, Delete) + "In this folder"
src/music/MusicView.tsx  ewe Browser's music page + Playlists (.m3u under the music root, open/save),
                       Queue view, Now playing page; AudioEngine (audio.ts) preloads the next track
src/start/StartScreen.tsx  recents (recent_media → our own recently-used.xbel entries) with resume marks
src/bridge.ts          the player's invoke wrappers + Transport; src/mpris.ts coalesces state pushes;
src/store.ts           localStorage `ewe.player.state` (mode, video prefs, music prefs, positions)
src-tauri/src/         library.rs (lofty scan, index JSON, incremental by mtime+size), subs.rs
                       (sidecars, SRT/ASS/SSA → VTT), playlist.rs (M3U), folder.rs, mpris.rs
                       (mpris-server, bus name org.mpris.MediaPlayer2.ewe-player), inhibit.rs
                       (org.freedesktop.ScreenSaver, hypridle honours it), probe.rs (ffprobe; 5 s
                       for a link), shots.rs (ffmpeg frame → ~/Pictures/Screenshots), recents.rs,
                       userdirs.rs, support.rs (`media_support`: gst-libav / yt-dlp / mpv, once),
                       links.rs (`resolve_link`: what a web link plays as; `open_in_browser`,
                       `open_in_mpv`)
packages/shared        player.ts (MediaItem with a link's title/thumbnail/duration, itemTitle,
                       decodeFailureMessage → PlayFailure {kind, actions}), links.ts (ResolvedLink,
                       MediaSupport, isDirectMediaUrl), languages.ts (ISO 639-1/2 → native names,
                       trackLabel, preferred-language rules)
```

- **argv**: files, folders, `.m3u`, `http(s)://` URLs (`Launch.urls`); `--enqueue` appends to the
  running instance instead of replacing; `--scene=<name>` is the screenshot hook (`controls`,
  `subs` (the first .srt sidecar on), `subs-menu`, `subs-encoding` (that one on + the Subtitle
  encoding menu), `audio-menu`, `playlist`, `mini`, `music-albums`, `music-album`, `music-songs`,
  `music-now`, `music-playing`), `--shot-width=` as in Files. `ewe-player <page-url>` is the
  public way to play a web page (ewe Browser's "Play in ewe Player" and Shaun call it); a second
  launch forwards it to the running window. `$EWE_MUSIC_DIR` overrides the
  music root. Music scenes need `SHOT_WAIT=6` on a fresh home (the first scan).
- **Links** (`links.rs`, spike 2026-11-21 in the wave scratchpad `player/SPIKE.md`): a link
  whose path names media (`.mp4`, `.m3u8`, `.mpd`…) or that answers `video/*`, `audio/*`, an HLS
  or DASH type (curl, 6 s) plays as it is. Anything else goes to `yt-dlp -J --no-playlist
--flat-playlist` (60 s cap) and `pick()` chooses, in order: the **HLS master** `manifest_url`
  holding video + audio (YouTube's `hls_variant` with separate audio renditions plays through
  WebKit's legacy `hlsdemux`, seeks), one **progressive** file with both (Twitch clips, YouTube
  `18`; ≤ 1080 lines, mp4/H.264 first), a muxed HLS variant, a **DASH** `.mpd` (`dashdemux`; the
  BBC). Split https video + audio only → `unplayable` (the page offers mpv); `has_drm` → `drm`
  (Vimeo's anonymous player API serves FairPlay `SAMPLE-AES`; vimeo.com wants a login, other ids a
  TLS fingerprint python-curl_cffi would fake). A playlist page becomes queue entries. The webview
  resolves a link only when it becomes current ("Getting the video…"), caches it an hour, asks
  again once when a stream fails (googlevideo URLs expire after ~6 h). `EWE_PLAYER_YTDLP=<path>`
  runs another yt-dlp (one unpacked from the package for tests); a missing path = not installed.
  The Arch `yt-dlp` pulls `yt-dlp-ejs` + `deno` (YouTube's n-challenge); no remux route yet.
- **Errors** (`decodeFailureMessage` in `@ewe/shared`, pure + tested): a web page with no video,
  "needs yt-dlp", DRM, yt-dlp's own sentence ("Private video."), gst-libav _only when_
  `media_support` says it is missing (`EWE_PLAYER_LIBAV=0|1` forces the answer; hiding the
  plugin with `GST_PLUGIN_SYSTEM_PATH` makes it honest), else the codec in words and "refused".
  Actions: Open with another app (files), Open in ewe Browser (`ewe-browser <url>`, else
  xdg-open), Open in mpv (only when mpv is on PATH), Try again, Next.
- **Languages**: track menus say "English", "Русский · Commentary", "ქართული" (`trackLabel`; the
  title is dropped when it only repeats the language). `VideoPrefs.audioLanguage` (`auto` = the
  system's) and `subtitleLanguage` (`auto` / `off` / a code) live in `ewe.player.state`; the
  "Preferred language" submenus of the audio and subtitle menus set them. A file with several
  audio tracks gets the preferred one; subtitles come on by themselves only when the sound is in
  another language (or unknown), in the preferred language, else an untagged sidecar
  (`Movie.srt`). The system language is `navigator.language`, which WebKit takes from the
  _installed_ locale (`setlocale`): `LANG=de_DE.UTF-8` on a box without that locale reads as
  en-US — build one with `localedef -i de_DE -f UTF-8 <dir>/de_DE.UTF-8` and pass `LOCPATH=<dir>`
  (shot.sh passes it).
- **Narrow windows**: the music nav is a labelled column, an icon rail below 720 (labels as
  tooltips) and a segmented control over the list below 520 (Rescan moves into the ⋯ menu, the
  bar keeps the mute button only; an album's cover stands over its words). Below 420 the bar is
  the transport alone (the cover and the name are in Now playing) and a song row drops its
  album; in a window under 320 high the page scrolls as a whole. The video bar below 560
  (`narrowBar`, the stage's width, not in the mini window) hides the time, speed, picture and
  audio buttons; Speed and "Fit, zoom, rotate" join ⋯ as submenus. Narrower still (`barTier`)
  the volume is its button only (< 470), the ±10 s buttons go (< 370), then previous/next
  (< 300): Subtitles, Playlist, ⋯ and Fullscreen never leave the window. Under 530 the playlist
  is a page over the video, not a column. The header's name ends in an ellipsis, then only the
  mark is left.
- **MPRIS**: the webview is the source of truth; it pushes `mpris_update` (status, position every
  second, metadata with a `file://` art URL from `cover_art_file`, volume, loop, shuffle, rate) and
  the Rust `Player` answers the bus; method calls come back as the `mpris-command` event. Test
  against a private bus: `scripts/shot.sh` runs under `dbus-run-session`, so `playerctl -p
ewe-player status/position/metadata` inside it never touches the owner's session.
- **Idle**: `inhibit_idle(true)` while a video plays (D-Bus `org.freedesktop.ScreenSaver.Inhibit`,
  which hypridle serves because `ignore_dbus_inhibit = false`); released on pause and on exit.
- **Codecs** (matrix 2026-11-19, headless, `tools` in the session scratchpad; MPRIS position
  advancing 3 s per 3 s): without `gst-libav` the box plays H.264 (`vah264dec`), HEVC
  (`vah265dec`), VP9, AAC (faad), MP3, Opus, Vorbis, FLAC; MPEG-4 Part 2 (AVI) plays sound only
  (the player says so); WMV/WMA and ALAC fail with the plain-words page. With the extracted
  gst-libav all 26 rows play (`avdec_aac`, `avdec_wmv2`, `avdec_alac`…; VA decoders still win for
  H.264/HEVC). ewe 0.44 ships gst-libav.
- **Links** (2026-11-21, release build, headless, yt-dlp 2026.10.26 unpacked, MPRIS position read
  twice 3 s apart, then `playerctl position T`): YouTube `watch?v=` (HLS master, `avdec_aac` +
  `vah264dec`, 300 → 301.5), Twitch VOD (3000 → 3001.5) and clip, BBC News page (HLS), a direct
  CDN `.mp4` without CORS, an M3U of two page links, `ewe-player <url>` forwarded by a second
  launch — all advance. One YouTube start in nine stalled with no error (fragments never came):
  a link that has loaded nothing after 20 s is asked for again once, then gets the
  "connection broke" page (`STALL_MS`). Vimeo: no anonymous route (DRM / login).

## Verify (do this before reporting)

1. `typecheck`, `lint`, `format:check`, `test`, `cargo test --workspace`, `cargo clippy …`.
2. `tauri build --no-bundle` for the Tauri app you touched (both when the core or the kit
   changed); `cargo build --release -p ewe-files-app` for ewe Files (the core changed: all three).
3. Launch headless and LOOK at the screenshot, dark and light:
   ```
   S=$(mktemp -d); for v in dark light; do mkdir -p $S/$v/quickshell;
     ../ewe/bin/ewe-theme build --conf /nonexistent --scheme ewe-$v --json $S/$v/quickshell/theme-tokens.json --css /dev/null; done
   scripts/shot.sh target/release/ewe-viewer $S/dark  /tmp/viewer-dark.png  --demo ~/some.pdf
   scripts/shot.sh target/release/ewe-viewer $S/light /tmp/viewer-light.png --demo
   ```
   ewe Files the same way, with a fixture home and a scene:
   `HOME=<fixture> scripts/shot.sh target/release/ewe-files-app $S/dark /tmp/files.png --shot=list`
   (the scenes and the comparison with 0.7.0's shots: docs/FILES-LIBEWE.md).
   `shot.sh` runs the binary inside `cage` (headless wlroots, pixman) under `dbus-run-session`,
   so nothing appears on the owner's screen and single-instance never reaches the live desktop;
   it prints the RSS/PSS of the app and its WebKit helpers. `SHOT_KEEP=1` keeps the app alive
   until `<out>.done` exists (curl the media server meanwhile, with
   `EWE_APPS_MEDIA_SERVER_FILE`).
4. Media server smoke: with the app kept alive, `curl -sI "http://127.0.0.1:$port/raw/x.mp4?path=$enc&t=$token" -H 'Range: bytes=0-99'` is `206` with `content-range`; without `t` it is `403`.

Measured 2026-11-19 (release build, placeholder page, headless cage): ewe Files (then Tauri) = app
238 MB RSS / 112 MB PSS + WebKitWebProcess 230 / 81 + WebKitNetworkProcess 52 / 13 + bwrap/glycin
≈ 20 / 7 — **about 540 MB RSS, 213 MB PSS in total** (RSS counts the shared GTK/WebKit libraries
once per process; PSS is the honest number); on libewe since 0.8: 29 MB PSS, one process. ewe Player placeholder: 516 MB RSS / 189 MB PSS; the real
player (2026-11-19): 1080p H.264 playing with controls ≈ 600 MB RSS / 284 MB PSS (app 107 +
WebProcess 150 + network 21 + glycin 7), music library idle ≈ 545 MB RSS / 234 MB PSS, music
playing ≈ 266 MB PSS.

## Gotchas already hit

- **A canvas image is not clipped by `container(..).clip(true)`** (libewe's software renderer,
  iced 0.14): the container only narrows its child's viewport, a canvas draws without a layer,
  and the renderer clips images to their layer — ewe Viewer's picture at 200 % covered the header
  and toolbar. Wrap the canvas in a layer (`apps/viewer-native/src/view/layer.rs`).
- **Parsers recurse on what nests**: Blitz's parse and resolve, usvg's converter, our own
  converters. A few KB of zip hold 20 000 nested elements. Read the depth off the markup first
  (`ewe_html::doc::markup_depth`, `ewe_look::picture::xml_depth`, the readers' `xml::parse`) and
  run such work on a thread with a big stack (`ewe_html::doc::STACK`).

ewe Files' own (libewe, iced) are in docs/FILES-LIBEWE.md ("Gotchas met in phase 1", "… in the
review fixes"); what follows is mostly the Tauri / WebKit side.

- **Every notify watcher must drop `EventKind::Access(_)`** — its inotify mask includes OPEN and
  CLOSE_NOWRITE, so the watcher's own read of the file is an event. `theme.rs` did not: one read
  of theme-tokens.json started a loop, `theme-changed` five times a second for as long as any of
  the three apps ran, and the page re-set every CSS variable on `:root` each time (0.4.0 and
  before). `followTheme` also ignores tokens equal to the last ones.
- **`on(() => props.x.y, fn)` runs `fn` on every re-evaluation, not only when the value changes.**
  Wrap the source in `createMemo` when the callback must follow the VALUE: the pane's
  "hidden toggled" effect listed every folder twice (and every pane on a zoom step), and a tile's
  thumbnail state reset to "loading" on each reload while its `<img>` (same src) never fired
  `load` again.
- **A ResizeObserver callback that changes layout in the same frame** logs "ResizeObserver loop
  completed with undelivered notifications" (an `error` event). Set the state in the next
  animation frame. A hidden tab (`display: none`) is 0 × 0: ignore that size, it is not a resize
  (pdf.js computed a negative scale and threw every page away; a picture was "Fit · 0%").
- **Locks in ops.rs: never a job's `progress` while `state` is held** (`list()` clones the jobs
  out first). A job that finished while the page asked for the list deadlocked the app.
- **A copy onto itself** (paste into the same folder) gets a new name without a question;
  `place()` never removes the file it is about to copy, and a folder is never copied into
  itself. A merge moves child by child (what was skipped stays in the source). A stopped copy
  removes its half file.
- **`<For>` keys by identity**: a list fed fresh objects many times a second (operations) rebuilds
  its rows, and a button pressed between two updates is gone before the click. `<Index>` there.
- **A `Dialog` keeps its keys** (`stopPropagation`): window-level shortcuts are not for a covered
  page. `Menu` closes on a press outside any `.menu` (capture phase) and scrolls when taller than
  the window. A clicked tab does not take the keyboard (`mousedown` prevented), so ← → and Delete
  stay with the document. A `Field` with `autofocus` keeps the focus (the dialog used to move it
  to the primary button a microtask later).
- **bsdtar takes a member name as a pattern**: `[Group] Title/001.jpg` matched nothing.
  `glob_escape` in comics.rs.

- **The picture that follows the pointer in a drag is twice too large at scale 2** (seen
  2026-11-27, WebKitGTK 2.54, not fixed here). WebKit snapshots the dragged element in device
  pixels and gives GTK the bitmap without a device scale; `gtk_drag_set_icon_surface` sizes its
  popup by the bitmap's pixels (measured: a 120 px tile → a 242 × 242 request). The hot spot is
  right. The bitmap sits in a cairo pattern inside GTK's own draw handler: any fix from here
  reaches into GTK's drag-icon widgets or shrinks the element by 1/scale in the page, and
  either one halves the picture the day WebKit says the scale itself.
- **A fixed layer left where it last was counts as content.** The hint bubble kept its last
  place while hidden; in a window that had since shrunk it lay outside, and the page could be
  scrolled sideways. It has no box while hidden now. Same family: a grid track with a fixed
  minimum (`minmax(360px, 1fr)`) is wider than a narrow window — write `minmax(min(360px, 100%),
1fr)`.

- `tauri build` refuses an npm `@tauri-apps/api` whose major.minor differs from the `tauri`
  crate. The crate is `tauri = "2"` (resolves 2.12.x today) and every package.json pins
  `@tauri-apps/api ~2.12.5` / `@tauri-apps/cli ~2.12.6`; bump them together. Pinning `tauri =
"~2.11"` alone does NOT work: tauri-runtime floats to 2.12 and tauri 2.11 fails to compile
  against it.
- `#[tauri::command]` functions in the core are re-exported at the crate root (`pub use
commands::*` in lib.rs) because the macro it generates is `#[macro_export]`ed there;
  `generate_handler![ewe_app_core::commands::x]` would not resolve. Use `handler![…]`.
- GIO types are not `Send`: keep mime/app commands synchronous (they run on the main thread).
- Rust raw strings with `"#` inside need `r##"…"##` (a JSON colour literal bit us).
- vite `build.target` is `safari18`; WebKitGTK 2.54 is current Safari-class WebKit, no polyfills.
- The CSP has no `'unsafe-inline'` for scripts; Tauri adds hashes for its own. Styles allow
  `'unsafe-inline'` because Solid sets `style=` attributes.
- In cage the window is the whole 1280×720 output; the page must look right stretched.
- `shot.sh` cleanup: the document portal and gvfs mount fuse dirs inside the session runtime
  dir; it `fusermount3 -uz`'s them before `rm -rf`.
- eslint `projectService` needs every TS file in some tsconfig `include` (vite/vitest configs
  are listed explicitly).
- pnpm: `pnpm-workspace.yaml` `allowBuilds` whitelists esbuild and the Tauri CLI; a new
  dependency with a postinstall script needs adding there.
- **`fetch()` from the page needs CORS**: the webview is `tauri://localhost`, the media server
  `http://127.0.0.1`. `<img>`/`<video>` never cared, `fetch()` (text, PDFs, books, sheets)
  failed with a bare "Load failed" until `server.rs` reflected the app origins and answered the
  `Range` preflight. Vite dev origins (`http://localhost:518x`) are allowed too.
- **pdf.js viewer components read `globalThis.pdfjsLib` at import time** — import
  `pdfjs-dist` first, then `pdfjs-dist/web/pdf_viewer.mjs` (`lib/pdfjs.ts` does; in parallel
  it dies with "Cannot destructure property 'AbortException'"). The viewer `container` must be
  `position: absolute` (pdf.js throws otherwise). `pdf_viewer.css` defines `.dialog` and
  `.page`, the same names as the kit: it is imported before `app.css` and `.pdfViewer .page`
  gets `display: block` back.
- **Never replace a tab's object to change its label**: `<For>` keys by identity, the view
  remounts, and a view that reports its title (PDF metadata, a book's title) remounts forever
  (RAM climbs, pdf.js logs "Transport destroyed"). Titles live in a separate signal map.
- `foliate-view`'s `renderer` exists only after `open()`; theme changes before that must not
  touch it. Keys typed inside the book iframe never reach the window: the `load` event's
  `doc` gets a keydown relay.
- Tauri IPC returns raw bytes with `tauri::ipc::Response::new(bytes)` (comic pages) and takes
  them with `tauri::ipc::Request` + `InvokeBody::Raw` (save_bytes, path in a header).
- The agents' scratchpad is shared between the parallel app agents: write into a per-app
  subfolder (`scratchpad/viewer/…`) or the other agent's screenshots get overwritten.
- `scripts/shot.sh` uses the real `$HOME` unless you export another one: the apps then write
  the owner's `recently-used.xbel` and `~/.local/share/<app>/`. Run it with
  `HOME=<tmp> scripts/shot.sh …` for fixtures.

- notify's inotify mask includes `OPEN`: a folder watch fires on our own `read_dir`, and a
  reload-on-change loop follows. `watch.rs` drops `EventKind::Access(_)`.
- `<For each={tabs()}>` with a signal of fresh objects rebuilt every pane on a title change
  (which reloaded, which set the title…). Tabs are a Solid store; only the changed field moves.
- The media server's CORS layer (`cors` in server.rs) reflects the apps' own origins only
  (`tauri://localhost`, `http://tauri.localhost`, the Vite dev ports) with Range allowed and
  Content-Range exposed, OPTIONS answered; no `*` anywhere (a `<video crossorigin>` sends the
  page's origin too). `fetch()`, pdf.js and Web Audio need it; `<img>` never did.
- `run_with(RunHooks)` / `open_window` in the core are additive; `run()` is unchanged. A second
  window needs its label in the capability's `windows` (`win-*`).

- ewe Player: WebKitGTK publishes its **own** MPRIS player for any page that plays media
  (`org.mpris.MediaPlayer2.org.webkit.app-<hash>.Sandboxed.instance-N`, owned by the
  WebKitWebProcess). The `MediaSession` / `MediaSessionManagerInUIProcess` runtime features do
  not stop it and only the owner can release a bus name, so it stays; the shell's now-playing
  has to skip `org.webkit.*` players (ewe repo), ours is `org.mpris.MediaPlayer2.ewe-player`.
- A Tauri event emitted before the webview called `listen()` is lost: a fast library scan
  finished before the music page subscribed and the page said "Scanning…" forever. Subscribe
  first (`await listen(...)`), then invoke the command that starts the work.
- `tauri::Builder::setup` replaces the previous hook, and the core registers its own — an
  app's start-up goes in a plugin (`tauri::plugin::Builder::new("…").setup(…)`) handed to
  `ewe_app_core::run_with`.
- `HTMLMediaElement.audioTracks` is a WebKit extra: not in lib.dom (declare a small
  interface) and not iterable (index loop, eslint `prefer-for-of` disabled on that line).
- `@tauri-apps/plugin-dialog` option objects do not accept `defaultPath: undefined` under
  `exactOptionalPropertyTypes`; spread `{ defaultPath }` only when known.
- lofty 0.22: `Tag::get_string(&ItemKey::X)` takes a reference; lofty reads no ASF/WMA tags
  (WMA shows up as "Unknown album" with the file name as title).
- **WebKit's media download buffer** (`GST_PLAY_FLAG_DOWNLOAD` → GStreamer `downloadbuffer`,
  100 KB / 5 s by default) estimates buffered time from the download rate; fed from the
  loopback server at ~100 MB/s it reports "5 % buffered" and WebKit parks the pipeline in
  PAUSED — 5–20 MB videos with audio never started, audio-only and sub-MB files did. ewe Player
  sets `WPE_SHELL_MEDIA_DISK_CACHE_SIZE_BYTES=512 MiB` / `_NSEC=600 s` in its own environment
  before WebKit starts (`webkit_media_env()` in lib.rs); any app that plays long media through
  the server needs the same. `WEBKIT_GST_ENABLE_HLS_SUPPORT=1` is needed for `.m3u8` URLs.
  `GST_DEBUG=webkitmediaplayer:6,downloadbuffer:5` is how to see it.
- **A `crossorigin` `<video>` cannot play links**: the CDNs (googlevideo, Twitch, BBC…) send no
  `Access-Control-Allow-Origin`, so every remote load failed as "format not supported" — the
  owner's "Cannot play watch" page. Only the loopback server's files get `crossorigin`; links stay
  at ≤ 100 % volume (Web Audio plays a cross-origin source as silence), and a link that follows a
  boosted file gets a fresh `<video>` (once captured by `createMediaElementSource` an element
  only plays through the graph).
- **WebKit's automatic caption selection** flips a track we set to `showing` back off when more
  tracks arrive (in-band tracks after the sidecars): auto-picked subtitles never drew. The
  textTracks `change` event re-applies our choice (`applySubs` writes only real changes).
- Subtitles at the bottom sat under the control bar: `video::-webkit-media-text-track-container`
  takes a `transform` in WebKitGTK and inherits custom properties from `.vp`, so
  `--vp-cue-lift` (bar height + a margin, 0 when `controls-hidden`) slides the cue line up and
  down with a transition. `cue.line` would jump and re-lay every cue.
- A server that answers headers and then never sends a byte froze the whole WebProcess (no
  paint, no JS) in a test; one that never answers at all is caught by the stall watchdog.
- Headless cage has no audio server: GStreamer falls back to a fake sink, audio files still
  play and advance (good for the matrix) but nothing is audible. VA-API decoding works there
  (`GST_DEBUG=GST_ELEMENT_FACTORY:4` shows `vah264dec` / `vah265dec` being created).
- ffmpeg's `gradients` filter writes semi-transparent RGBA PNGs; a test cover that "does not
  show" may just be 35 % opaque — generate covers with `-pix_fmt rgb24`.
- **`system-ui` is not a fontconfig family on Arch**: WebKitGTK resolves it to whatever
  fontconfig matches first for the character, and with GNU FreeFont installed (the `ttf-font`
  provider) that is FreeMono for Arabic — letters unjoined, typewriter-spaced — and FreeSans
  for Hebrew. Named Noto faces before `system-ui` fix it (`withScriptFonts`); ewe's own
  fonts.conf only names Georgian and CJK.
- `text-overflow: ellipsis` follows the direction of the element that clips: `dir="auto"` must
  sit on that element (wrap a label in its own span when the clipping element is a button or
  a flex container with an icon — `.fm-crumb-label`), not on an inner span.
- `heif-dec` writes `out-1.jpg`, `out-2.jpg` … instead of `out.jpg` when a file holds several
  top-level pictures (bursts): `picture::settle` keeps the first. It decodes AVIF too (dav1d).
- `chardetng` 1.0 has no confidence score: `confident` = the guess is the same with and without
  the language hint and decoding had no errors. Give it whole files when you can (`complete`):
  a prefix must be fed with `last = false` or a cut character counts against the guess.
