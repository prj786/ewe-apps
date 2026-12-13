# ewe Viewer on libewe — the port (2026-12-13)

Owner, 2026-12-13: "start viewer, mail and player ports too"; engines: "use poppler + Blitz". The
seventh libewe port (RFC-014 §6: Files/Viewer, then Mail and Player). ewe Viewer (`ewe-viewer`,
ewe-apps 0.8.1, Tauri + Solid + pdf.js/foliate-js/docx-preview/SheetJS) becomes a native app on
libewe beside ewe Files in this repo. The spike: branch `spike/viewer-docs` (`docs/SPIKE-VIEWER.md`,
read the owner's decision at its top; prototype `spikes/viewer-pdf/`, worktree `.wt/spike-viewer`).

## The rules of every libewe port (read `ewe-settings/docs/SETTINGS-LIBEWE.md` first — the newest finished port: phases, shared parts, the review's lessons; and `ewe-apps/docs/FILES-LIBEWE.md`)

1. **The design does not change.** Same views, sizes, spacing, colours (tokens), words, icons, states, keys and behaviour as the released app; the old page is the spec; English verbatim; reference shots of the old app (dark + light, every view and state, narrow widths) beside the new app's `--shot=` scenes before a view is done; tokens only (house rule 8, `cargo ewe lint`).
2. **Faster and sturdier, measured** against the installed build (first frame, PSS, the heavy cases below). Nothing blocks the UI thread; every async answer carries a sequence/target check so a late one never lands on something shown again; busy guards; re-picking a select's shown value does nothing.
3. **Same contracts.** Binary, app id = `StartupWMClass`, desktop entry + MimeType list, single instance with argument hand-over, every launch flag (`--key=value`), `--version` JSON exit 0, the files on disk. Until the switch the new binary/app id is `<name>-next`. Nothing in ewe or other apps changes.
4. Safety: never the owner's files, `~/.config`, ewe.conf, the live Hyprland/Quickshell (headless cage or the nested harness with a sandboxed HOME — `driver.sh spawn` does NOT sandbox HOME: pass `env HOME=…`); never install packages; libewe pinned at main `0fa4886` (+ `[patch.crates-io] iced_tiny_skia` at the same rev, tiny-skia opt-level 3); missing libewe pieces are built app-side and listed as libewe asks.

## Decisions (lead, 2026-12-13)

| question | decision |
|---|---|
| PDF | **poppler-glib** through the same `dlopen` path ewe Files' `services/pdf.rs` uses (move what both need into a shared crate, e.g. `crates/pdf`), pages rendered on workers at the device scale into a byte-bounded tile cache, virtual page strip; selection + search from poppler's text layout; links, outline, forms (fill + "Save a copy"), passwords, rotate, modes, night mode, presentation; print = the PDF itself through the print portal |
| books, DOCX, Markdown | **Blitz** (`=0.3.0-beta.7`, the HTML engine of ewe Mail's spike, `ewe-mail` branch `spike/html-body` `docs/SPIKE-HTML.md` + `spikes/html-body/src/engine.rs`): EPUB/FB2 chapters (XHTML + CSS from the zip, network refused by the gate) laid out into pages by the port; MOBI/AZW3 — convert or list as a known gap; DOCX → HTML in Rust (find a crate; no JS) → Blitz; Markdown through libewe's markdown or Blitz, whichever matches 0.8.1 |
| comics, sheets, CSV, text/code, images | comics.rs (as is); `calamine` → libewe virtual table; the `csv` crate; text in any encoding through `ewe-app-core::text` + syntax colours (match highlight.js' look); images as ewe Files' quick look (EXIF, HEIC via the core) |
| layout | `apps/viewer-native` (package + binary `ewe-viewer-next` until the switch), the back end it needs from `apps/viewer/src-tauri` moved Tauri-free into a crate; the Tauri Viewer keeps building until the switch |
| Send to phone | include the "Send to phone" item from `feat/send-to-phone` (`f979da3`, `ewe-mobile --send`) as the spec |

## Phases

| phase | what |
|---|---|
| 0 | contract inventory (callers, flags — the long `--page/--find/…` list in AGENTS.md, MimeTypes, files), reference shots of 0.8.1 via `scripts/shot.sh` (every kind, every flag state, both themes, narrow tiers) → `scripts/viewer-scenes.md` |
| 1 | foundation: window, tabs, start screen (recent documents), drag and drop, single instance → tabs, app menu, **images**, **text/code**, **PDF on poppler** (pages, zoom, scroll, find, selection, links, outline) |
| 2 | slices: books (Blitz EPUB/FB2 + pagination), office (DOCX via Blitz, sheets, CSV), PDF extras (forms, save a copy, password, presentation, night, print), comics |
| 3 | merge, parity, measure (a 300-page PDF, a scanned PDF, a book), Fable review |
| 4 | switch + release — only when the owner says |

## The contract inventory

What ewe Viewer 0.8.1 promises to the rest of the desktop (phase 0, 2026-12-13; read from
`apps/viewer/` at `5971cb2`, ewe `main`, ewe-companion, ewe-plugin-companion, libewe, the
Send-to-phone branch). The port keeps every line of it; until the switch the new binary and app
id are `ewe-viewer-next`.

**Who starts it**

| caller | how | what it relies on |
|---|---|---|
| every file open in ewe Files, the file picker's "Open", xdg-open | GIO default app: `mimeapps.list` → `ewe-viewer.desktop`, `Exec=ewe-viewer %U` | `%U` = `file://` URIs (spaces as `%20`) or paths; several at once → several tabs |
| ewe `packaging/ewe-setup`, `phases/60-userconfig.sh` | `_mime ewe-viewer.desktop` (PDF, EPUB, comics, DOCX, XLSX, ODS, CSV, PNG/JPEG/GIF/WebP/BMP/TIFF/AVIF/SVG) and `_mime_take` from `imv.desktop` / `org.pwmt.zathura.desktop` (0.44 stamp) | the desktop file's **name** `ewe-viewer.desktop` |
| ewe `phases/90-postcheck.sh` | `command -v ewe-viewer` | the binary on PATH |
| ewe `dotfiles/hypr/scripts/warmup.sh` | reads `/usr/bin/ewe-viewer` into the page cache on AC | the path |
| Shaun (ewe-companion `media.rs` `APPS`, `context.rs`) via the island (`ewe.companion` `Service.qml` `do app`, also ewe-plugin-companion) | `ewe-viewer <args…>` as argv, only the bin names ewe-player / ewe-files-app / ewe-viewer | the binary name; a file path as argument |
| libewe `ewe-desktop::mime` tests | `ewe-viewer.desktop` as a default for `image/png`, `application/pdf` | the desktop id |
| a second launch | single instance: argv (paths + flags) handed to the running window → more tabs, the window raised | tabs, not windows |

**The desktop entry** (`packaging/ewe-viewer.desktop`, unchanged by the port): `Name=ewe Viewer`,
`GenericName=Document Viewer`, `Exec=ewe-viewer %U`, `TryExec=ewe-viewer`, `Icon=ewe-viewer`,
`StartupWMClass=ewe-viewer`, `StartupNotify=true`, Categories Office;Viewer;Graphics;2DGraphics;RasterGraphics;GTK;
(GTK goes at the switch), MimeType = 58 types: PDF (`application/pdf`, `application/x-pdf`), EPUB,
comic zip/rar (`application/vnd.comicbook+zip|rar`, `application/x-cbz|cbr`), pictures (png, jpeg,
gif, webp, avif, bmp, svg+xml(-compressed), tiff, x-icon, vnd.microsoft.icon, heif, heic, jxl,
x-tga, x-portable-pixmap, x-xpixmap, qoi), text (markdown, plain, x-log, csv, tab-separated-values,
x-python, x-shellscript, x-csrc, x-c++src, x-rust, x-go, json, x-yaml, toml, html), office (docx,
msword, odt, rtf, xlsx, ms-excel, ods, pptx, ms-powerpoint, odp — the last ones land on the
"cannot show this" page with Open with).

**Launch flags** (`--key=value`, a value is never a separate token; they apply to the paths on the
same command line, a second launch included): `--page=N`, `--find=text`, `--sidebar=pages|contents`
(also `thumbs|outline`), `--mode=continuous|single|two`, `--zoom=page-width|page-fit|auto|page-actual|<factor>`,
`--night`, `--present`, `--fill=field=value` (repeatable) — PDF; `--toc`, `--flow=paged|scrolled`,
`--theme=auto|light|sepia|dark` — books; `--spread`, `--page=N` — comics; `--source` — Markdown;
`--sheet=N` (1-based) — spreadsheets; `--info`, `--slideshow`, `--zoom=<percent>` — pictures;
`--encoding=<WHATWG label>|auto` (not remembered), `--encoding-menu` — text; `--open-with` (the
Open with card for the current file, 600 ms after start); `--shot-width=` / `--shot-height=`
(the kit's `applyShotSize`: the root narrowed inside cage's 1280×720). `--version` →
`{"ok":true,"name":"ewe-viewer","product":"ewe Viewer","version":"0.8.1-beta"}`, exit 0.
Unknown flags are ignored. Non-`file://` URIs are dropped; relative paths join the launch's cwd.

**Tabs and single instance**: a path already open selects its tab (the picture a tab steps to
counts); a new path opens a tab at once, `stat`ed behind it (missing → toast "<name> is not there",
tab closed). Keys: Ctrl+O / Ctrl+T open (portal file picker, filters "Everything ewe Viewer opens",
PDF, Books and comics, Pictures, Office documents, Text and code), Ctrl+W close (no tab: the
window), Ctrl+Q quit, Ctrl+Tab / Ctrl+Shift+Tab / Ctrl+PageDown / Ctrl+PageUp cycle, Ctrl+1–8 the
nth tab, Ctrl+9 the last. Drops (files from any app) open tabs ("Drop to open"). Window title
"<tab title> — ewe Viewer" or "ewe Viewer"; a PDF's metadata Title and a book's title retitle the tab.

**Files on disk**

| file | who | what |
|---|---|---|
| `$XDG_DATA_HOME/ewe-viewer/positions.json` | read once, written 800 ms after the last change and on close (temp + rename, 0600) | `{"version":1,"files":{"<path>":{page, zoom ("page-width"/"page-fit"/"auto"/"page-actual"/"<0.1–10>"), mode, rotation, cfi, scroll (0–1), encoding ("auto" or a WHATWG name), at (ms)}}}`, at most 500 files, oldest dropped. **The port reads and writes the same file** (not `ewe-viewer-next`: the positions follow the person across the switch) |
| WebKit localStorage `ewe-viewer-settings` | small UI settings | `pdfSide`, `pdfNight`, `imageInfo`, `slideSeconds`, `imageChecker`, `mdMode`, `textWrap`, `textFont`, `bookFlow`, `bookTheme`, `bookFont`, `bookToc`, `comicSpread`, `comicCoverAlone`, `comicRtl`, `comicFit`, `sheetHeader`, `docxZoom`. The port keeps them in app state (`$XDG_STATE_HOME/<app id>/settings.json`): WebKit's store is not ours to read, so they start at their defaults once (known difference) |
| `$XDG_DATA_HOME/recently-used.xbel` | `add_recent` on every open (`exec="'ewe-viewer %u'"`, mime), 30-day prune; the start screen lists the newest 24 that exist and the Viewer can show | the core's `recent` |
| `$XDG_CACHE_HOME/thumbnails/{normal,large}` | the start screen's picture tiles (read + written, freedesktop) | the core's `thumbs` |
| `$XDG_CACHE_HOME/ewe-apps/pictures/<md5>-<size>-<mtime>.jpg` | HEIC/HEIF viewable copies (heif-dec) | the core's `picture` |
| `$TMPDIR/ewe-viewer-<pid>-<n>` | CBR/CB7 pages unpacked (bsdtar/7z/unar) | `comics.rs` |

**What it runs and calls** (all through the core or `commands.rs`; the port keeps each one):
GIO — `mime_of`, `apps_for {contentType, all}`, `set_default_app`, `launch_with {desktopId|null,
paths}` (Open with, "Show in folder" = the folder with the default file manager, "Open with the
default app"), `trash_file` (`g_file_trash`), `open_external` (http/https/mailto only:
`g_app_info_launch_default_for_uri`); `ewe-conf set desktop.wallpapers.default "<json path>"` then
`$XDG_CONFIG_HOME/hypr/scripts/wallpaper.sh --reapply` (Set as wallpaper — ewe-conf stays the only
writer); `wl-copy --type <mime>` < the file (Copy picture); `heif-dec` (HEIC); `bsdtar` → `7z` →
`lsar`/`unar` (CBR/CB7); the portal file chooser (Open…, Save a copy); print = WebKit's
`window.print()` (pdf.js renders every page at 150 dpi first; a DOCX prints itself).
**Send to phone** (branch `feat/send-to-phone` `f979da3`, unmerged in the Tauri app, the spec for
the port; ewe Files 0.8 already has it natively in `services/phone.rs`): `ewe-mobile --status`
(cached) → "Send to <phone>" items in the app menu, a tab's menu, the picture's ⋯ and the PDF's ⋯;
`ewe-mobile --send <path>` with a timeout and toasts.

**Words and looks that other places quote**: About = "ewe Viewer", "Version x · the document and
picture viewer of the ewe desktop.", engine rows (PDF pdf.js, Books foliate-js, Word docx-preview,
Spreadsheets SheetJS, Code highlight.js/marked/DOMPurify — the port lists its own engines:
poppler, Blitz, calamine, …).


## Architecture (phase 1, 2026-12-13)

```
crates/poppler       ewe-poppler: poppler-glib + cairo through dlopen (ewe Files' path, its own copy
                     until Files switches), a `Document` per thread (not Send): open with a password,
                     page sizes, render at a scale and a turn, text + one rectangle per character,
                     links (pages, URIs; areas flipped to top-left points), the outline, metadata;
                     `find`, `run_rects` (one band per line), `char_at`
crates/viewer-core   ewe-viewer-core: the Tauri Viewer's back end without Tauri — kinds (DocKind,
                     icons, labels, the open dialog's filters), flags (`--key=value`, `--fill=`),
                     memory (positions.json: the same file, merged, 500 kept), files (stat, folder
                     pictures, image info, Trash, web links, wallpaper, wl-copy, recents), comics
                     (moved); apps/viewer/src-tauri's commands are thin wrappers over it
crates/look          ewe-look: Files' highlight, code view (+ a text size), Markdown, picture
                     decoding — lifted as they were (Files keeps its copies until it switches)
apps/viewer-native   ewe-viewer-next (package, binary, App::ID); libewe 0fa4886
  src/app.rs         Viewer: tabs (one View each), open (portal picker, drops, a second launch),
                     the memory (debounced 800 ms, flushed on close/quit) and settings (app state),
                     keys (raw key events: the Latin letter on the key, as `comboKey`), Out = what a
                     view asks of the app (open, retitle, a path, close, toast, remember, settings,
                     recent, open with)
  src/view/mod.rs    the window: header (name ≥ 900 px, tab chips, +, ⋯), body, drag_area, tab
                     menu (menu_at), About, toasts; `Press`
  src/view/start.rs  the start screen; view/other.rs: the "cannot show this" page and the stand-in
                     for the phase-2 kinds; view/toolbar.rs: `.view-toolbar`; view/format.rs
  src/view/image.rs  pictures: a canvas stage (draw_image with rotation, pan, wheel zoom at the
                     pointer, click = fit/100 %), decode at the stage's device size then full size
                     when a zoom needs it, flips on pixels, info panel + EXIF, slideshow, Trash
  src/view/text.rs   text/code/Markdown: the core's `text` (any encoding), ewe-look's code view
                     (no wrap, gutter) or wrapped rich text (≤ 4000 lines), Markdown preview,
                     encoding menu (menu_at under its button), size steps
  src/view/pdf/      engine.rs: one engine per tab — a text worker (facts, text, links, find, copy)
                     and two draw workers, newest-first, forgetting what left the view; mod.rs: the
                     virtual strip (rows in view ± a screen between spacers in a scrollable), cache
                     bounded by bytes (96 MB pages, 24 MB thumbnails), zoom/fits (pdf.js' 40/10 px
                     paddings), modes, find, selection + copy, links, sidebar, night (pixels
                     inverted + hue-turned on the worker), presentation, Save a copy, properties
```

## Phase 2: the split

Each slice works in its own module, behind its kind in `app::make_view` (today `view::other`'s
stand-in), with `Out` for anything the app does; shared files are touched additively only
(`make_view`'s arm, `View`/`TabMsg` variants, a `Settings` field). Each slice brings its scenes'
shots beside `ref/` (scripts/viewer-shots.sh with `NEW=1`) and its tests.

| slice | owns | does | notes |
|---|---|---|---|
| **books** | `view/book/` | EPUB/FB2 through Blitz (`=0.3.0-beta.7`, the mail spike's `engine.rs` network gate): chapters from the zip, laid out into pages (paged) or one column (scrolled), contents (`--toc`), font size, auto/light/sepia/dark (`--theme=`, `--flow=`), the place remembered (`cfi` in positions.json: a chapter + fraction is fine, 0.8.1's CFI strings are read as "chapter start"), links between chapters, pictures from the archive; MOBI/AZW3: convert (ebook-convert when present) or "Open with" | settings `bookFlow/bookTheme/bookFont/bookToc` |
| **office** | `view/office/` | DOCX → HTML in Rust (docx-rs or a small reader: paragraphs, runs, headings, tables, pictures) → Blitz pages with zoom; sheets through `calamine` (xlsx/xlsm/xls/ods: one tab per sheet, `--sheet=N`, column letters, a frozen header row, first 5000 rows) into libewe's `table`; CSV/TSV with `csv` + the core's text decoding | settings `sheetHeader`, `docxZoom` |
| **PDF extras** | `view/pdf/{forms,password,print}.rs` | forms (poppler's form fields: fill, `--fill=`, Save a copy with the fields — `poppler_document_save`), the password dialog (ewe-poppler already says NeedsPassword/WrongPassword), print = the PDF itself through the print portal (`org.freedesktop.portal.Print`, no rasterising), the Print… item | the engine re-opens with the password |
| **comics** | `view/comic.rs` | `ewe_viewer_core::comics` (list + page bytes) decoded on a worker at the screen's size, ±6 cached, one page or a spread (`--spread`, cover alone, right-to-left), fit page/width, `--page=` | settings `comicSpread/CoverAlone/Rtl/Fit` |

## Shots (the recipe)

```sh
python3 scripts/viewer-fixtures.py .fixtures --big          # the fixture home (git-ignored)
S=<scratch>; for v in dark light; do mkdir -p $S/theme-$v/quickshell
  ../ewe/bin/ewe-theme build --conf /nonexistent --scheme ewe-$v --json $S/theme-$v/quickshell/theme-tokens.json --css /dev/null; done
scripts/viewer-shots.sh <0.8.1 ewe-viewer> $PWD/.fixtures/home $S $S/ref            # 48 scenes × 2 themes
NEW=1 scripts/viewer-shots.sh target/release/ewe-viewer-next $PWD/.fixtures/home $S $S/new
```

The reference shots (phase 0) were made with the Tauri Viewer built from `5971cb2`
(`tauri build --no-bundle`): 96 shots, `$S/ref/<scene>-<theme>.png` (+ `.mem`: RSS/PSS).

## Measured (phase 1, 2026-12-13 — release, headless cage, fixture home, medians of 5, back to back with the installed 0.8.1; load ~8 on 8 cores)

| | port (libewe, tiny-skia, poppler) | 0.8.1 (Tauri, WebKit, pdf.js) |
|---|---|---|
| launch → first page of `text300.pdf` (300 pages) | **235 ms** | 713 ms |
| launch → first page of `scanned.pdf` (2480×3508 JPEG pages) | **269 ms** | 1015 ms |
| launch → a 4000×3000 JPEG on screen | **214 ms** | 528 ms |
| PSS, `text300.pdf` open | **63 MB** (one process) | 379 MB (app + WebKit's processes) |
| PSS, `scanned.pdf` open | **52 MB** | 470 MB |
| PSS, a PDF in the shots (12 pages) / a picture with the info panel | 57 / 32 MB | 268 / 353 MB |

The port's `ready` mark is "the first page's pixels are in" (one frame before they are painted);
0.8.1's `page:ready` is pdf.js' `pagerendered`. The port's window is up at 6 ms; the rest is
the window's first frame, poppler's `dlopen`, the open and the draw (≈10 ms a text page).

## Known differences from 0.8.1 (phase 1)

- **Open with** goes to ewe's own chooser through the portal (`ewe::desktop::open_with`), not
  the in-window card (0.8.1's kit `OpenWith`; ewe Files draws it natively) — libewe ask 2.
- The "cannot show this" page lists the apps without their icons and the "Default" mark.
- Markdown: pictures are not drawn (their alt text shows) and `#heading` links do nothing.
- Menus put the check on the right (libewe's menu), the kit drew a dot or a check on the left.
- No "Drop to open" hint while a file is dragged over the window (the drop itself works).
- The start screen's tiles show the kind's glyph, not thumbnails (0.8.1 showed the core's
  picture thumbnails and pdf.js' first page; in the cage the refs show glyphs too).
- Text: a size step resets the code view's scroll; the code view's place is not remembered
  (Markdown's and wrapped text's are); wrapped text is laid out line by line up to 4000 lines,
  longer files scroll their lines.
- PDF: single-page mode turns pages with the keys and the arrows, not the wheel; selection
  snaps to the nearest character (no double-click word); no pinch zoom (iced has no gestures).
- The small settings live in app state; 0.8.1's (WebKit localStorage) start at their defaults once.

## libewe asks (phase 1)

1. `drag_area`: a hover state for system drags (the "Drop to open" hint).
2. An **Open with** card component (the design system's, as ewe Files draws it) for every app.
3. `markdown`: pictures (relative paths resolved by the app) and heading anchors.
4. A **page strip**: a virtual column with per-row heights that keeps its anchor through zoom
   and resize, and a `scroll_to` that reports back through `on_scroll` (the spike's gotcha).
5. `menu`: the check or dot on the left, as the kit drew it (Settings asks the same).
6. Touchpad pinch / gesture events (zoom in pictures and PDFs).
7. A text view with wrapping and a reported scroll offset (ewe-look's code view has neither).

## Phase 2: office (2026-12-14, branch `viewer/office`)

```
crates/html          ewe-html: the mail spike's Blitz engine (=0.3.0-beta.7, `floats`) grown into ONE worker
                     thread for every document (a Blitz document is not Send; the font collection stays
                     warm): `Engine::open(make)` builds the HTML on the worker and lays it out once at
                     scale 1 → `Layout` (boxes of `tag.class`, links, `id` anchors, what the gate refused);
                     `paint(key)` tiles (CSS rect + scale × 100) newest-first, a tile no longer `want`ed is
                     answered None; `paint_now` (print); `render_once` (tests). The gate answers `data:`
                     and nothing else. `add_faces(ewe::font::FILES)`: the system's Geist is a variable
                     WOFF2 fontique cannot read — without it Blitz fell back to another sans
crates/office        ewe-office: docx.rs (DOCX → HTML: a `<section class="docx">` per page at w:pgSz /
                     w:pgMar, pages at section breaks, `w:br type=page` and pageBreakBefore — not at
                     lastRenderedPageBreak, as docx-preview; paragraph props on `<p>`, run props on spans
                     (so a 28 pt title keeps the page's 18 px strut, as WebKit laid it out), styles through
                     basedOn + docDefaults + theme fonts, numbering counters, tables (grid, tcW, gridSpan,
                     vMerge → rowspan, borders incl. insideH/V, shading, cell margins), pictures as data:
                     URLs, hyperlinks + bookmarks, footnotes at the foot of the page that cites them,
                     endnotes after the last page, headers/footers, fields as their results, deletions
                     hidden); sheet.rs (xlsx/xlsm: workbook + rels + shared strings + styles, worksheets
                     read in bounded memory by xml.rs; ods: content.xml with repeats, text:s; xls: BIFF8 /
                     BIFF5 from the compound file via cfb — SST across CONTINUE, RK/MULRK, FORMULA+STRING,
                     BOOLERR, FORMAT/XF; csv/tsv in any encoding through the core's text); numfmt.rs
                     (SheetJS SSF: General exactly, sections, colours/conditions dropped, [$€-407], 0 # ?
                     , % E+ fractions, dates/times/[h], 1900 leap bug, date1904); csv.rs (csv.ts + its
                     vitest cases)
view/office/         docx.rs (DocxView), sheet.rs (SheetView: workers read + measure), grid.rs (the grid
                     widget), print.rs (DOCX print)
```

- **DOCX** — the page as docx-preview drew it: pages on `surface-sunken`, `space-md` around and
  between (the gap scales with the zoom, the padding not: CSS `zoom` on `.dx-host`), paper with the
  `slight` radius (Blitz paints it) and `shadow-sm`; zoom 50–200 % in docx-preview's steps
  (Ctrl + / − / 0, `docxZoom` in settings); tiles of 512 CSS px painted at zoom × the screen's scale,
  in view ± a screen, 96 MB cache, a zoom shows the old tiles stretched; the place (`scroll`) in
  positions.json; links (`http(s)`/`mailto:` outside, `#bookmark` scrolls). **Print** (Ctrl+P,
  the printer button): every page painted at 150 dpi (a page taller than its paper cut into
  sheets), a small Flate PDF in `$XDG_RUNTIME_DIR`, then `org.freedesktop.portal.Print`
  (PreparePrint → Print with the fd), the file unlinked after. Built and unit-tested (the PDF);
  **not run against a real portal** (none in the headless cage).
- **Spreadsheets / CSV** — the toolbar (name, "2.7 KB · 25 rows × 5 columns", "First row is the
  header" / "Plain rows" = `sheetHeader`, "Cells: one line"/"wrapped"), the kit's Tabs for the
  sheets (`--sheet=N`, Tab / Shift+Tab), "Reading the table", "Could not read this table",
  "This sheet is empty", "Showing the first 5,000 rows.". The grid is an app-side widget: only the
  cells in view are laid out (a paragraph per visible cell, kept near the view), frozen letters /
  header / row numbers, column widths measured on the worker (only the cells that could be the
  widest are measured: a glyph is never wider than an em), `max-width: 14 × space-md` with an
  ellipsis (0.8.1 kept it: probe shot 2026-12-13), newlines folded in one-line mode, wrapped rows'
  heights measured on a worker. A CSV keeps the first 5001 rows' text and counts the rest
  (60 000 rows: 33 MB PSS).
- **No crate was downloaded** (offline): calamine, csv and docx-rs are not in the local registry,
  so the readers are ewe-office's own on crates already in the lock (zip, roxmltree, cfb,
  encoding_rs, base64; flate2, zbus, futures-lite for print). The csv crate would also differ from
  0.8.1 (it skips blank lines; a quote mid-field is text) — csv.ts is the spec and is ported as is.

Shots (fast build, `NEW=1 scripts/viewer-shots.sh … docx sheet sheet-2 sheet-ods csv`, both themes,
side by side with `ref/`): **docx, sheet, sheet-2, csv at parity** (the same column widths, row
pitch 21 px, tab pills, header/row-number styles; the DOCX text lines up glyph for glyph once Geist
is registered); **sheet-ods**: the reference caught 0.8.1 still loading SheetJS (only the bar),
the port shows the table. PSS in the shots (fast build, indicative): DOCX 52 MB (0.8.1: 223 MB),
a sheet 32 MB (226 MB), CSV 32 MB (212 MB).

Known differences (office):

- Figures in the grid are proportional: iced 0.14 text has no OpenType features
  (`font-variant-numeric: tabular-nums`), so "7.75" is a hair narrower than 0.8.1's.
- No selection or copy in the grid or in a Word document (0.8.1: `user-select: text`), no find in
  a Word document (the Blitz document lives on the worker; selection is the spike's open item).
- DOCX: a tab is a fixed 36 pt (docx-preview measured tab stops after layout); a floating picture
  sits on its own line; EMF/WMF pictures, charts and SmartArt are blank (as in docx-preview);
  conditional table formatting (first row, banding) is not applied.
- DOCX print is a 150 dpi picture per sheet (0.8.1: WebKit printed text as text).
- Number formats: conditions (`[>100]`) choose by sign only, fractions are the closest with the
  code's denominator digits, English month/day names only (SSF's defaults); `.xlsb` is not read
  (0.8.1 neither listed it).
- The header row, scrolled, sits right under the letters (0.8.1's sticky `top` was 2 px short).

libewe asks (office): 8. text **font features** (`tnum`) for tables and counters; 9. a **virtual
grid** (frozen rows and columns, both-way scroll, per-column widths, ellipsis, measured row
heights — `table` lays out every row, `virtual_list` is one column; `view/office/grid.rs` is the
app-side one); 10. a **print** call in `ewe::desktop` (the portal's PreparePrint + Print with an
fd; the PDF-extras slice needs the same).

Merge notes: `crates/html` exists here because DOCX needed it before the books slice — books should
build on it (the gate will need a resolver for zip-served chapters/pictures; `add_faces` too).
Shared files touched additively: the root `Cargo.toml` (members, workspace deps), `Cargo.lock`,
`apps/viewer-native/Cargo.toml`, `app.rs` (`View::{Docx,Sheet}`, `TabMsg::{Docx,Sheet}`,
`make_view` arms, update/key arms, Resized → `Docx`), `view/mod.rs` (`mod office`, view arms,
two About rows), `settings.rs` (`sheet_header`, `docx_zoom`). Print's portal code duplicates what
the PDF-extras slice writes — keep one.

## Status

- 2026-12-13: plan written; worktree `.wt/viewer-libewe` (`feat/viewer-libewe` from main `5971cb2`).
- 2026-12-13: **phase 0 + phase 1 built** on `feat/viewer-libewe`: the contract inventory,
  the fixtures and 48 scenes (96 reference shots of 0.8.1), `ewe-poppler`, `ewe-viewer-core`,
  `ewe-look`, libewe 0fa4886 for every app, and `ewe-viewer-next` (tabs, start, drops, single
  instance, menus, pictures, text/code/Markdown, PDF on poppler); 3× faster to the first page,
  a sixth to a ninth of the memory (above). Next: the phase-2 slices (above), then phase 3.
- 2026-12-14: **phase 2, office** on `viewer/office`: ewe-html (Blitz worker), ewe-office (DOCX → HTML,
  xlsx/ods/xls/csv, SSF formats), DocxView + print, SheetView + grid; 5 scenes shot, 4 at parity, the
  fifth better than its reference ("Phase 2: office").
