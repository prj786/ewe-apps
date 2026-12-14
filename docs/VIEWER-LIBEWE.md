# ewe Viewer on libewe — the port (2026-12-13)

> **Switched in ewe-apps 0.9.0-beta (2026-12-14)**: the port is `ewe-viewer` (package, binary,
> app id, lib `ewe_viewer`; settings in `$XDG_STATE_HOME/ewe-viewer/`), the Tauri Viewer is gone
> (its last commit is the tag `tauri-final`), and libewe is main + #12/#13 (drops on Hyprland).
> `ewe-viewer-next` below is the port's name before the switch. Phase 4: see "Status".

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


## Architecture (as merged, phase 3, 2026-12-14)

Branch `int/viewer-phase2`: phase 1 (`feat/viewer-libewe` 4f41463) + `viewer/books` (bd6dc5c) +
`viewer/office` (a326320) + `viewer/pdfx` (2b55415), then phase 3's integration. Nine crates
and the app; nothing of the Tauri Viewer's page is in it.

```
crates/poppler       ewe-poppler: poppler-glib + cairo through dlopen, a `Document` per thread (not
                     Send): open with a password (its bytes zeroed after), page sizes, render at a
                     scale and a turn (`render_view`: without the fillable widgets), text + one
                     rectangle per character, links, the outline, metadata; `find`, `run_rects`,
                     `char_at`; forms.rs: AcroForm fields (read, set, save via poppler_document_save,
                     the /DA size read from the file)
crates/viewer-core   ewe-viewer-core: the Tauri Viewer's back end without Tauri — kinds, flags
                     (`--key=value`, `--fill=`), memory (positions.json: the same file 0.8.1 writes,
                     merged, 500 kept; a missing file starts a version-1 memory), files (stat, folder
                     pictures, image info, Trash, web links, wallpaper, wl-copy, recents), comics
crates/look          ewe-look: highlight (highlight.js' colours), the code view (+ a text size),
                     Markdown, picture decoding — shared with ewe Files (Files re-exports them)
crates/html          ewe-html: the ONE HTML engine — Blitz =0.3.0-beta.7 (the only place it is
                     pinned; `blitz_dom`, `blitz_html`, `parley_web` re-exported for DOM walkers),
                     gate.rs (data: always, the caller's own scheme through a `Source` — a book's
                     book:// —, everything else refused and listed), fonts.rs (the system scanned
                     once per process + the app's faces: libewe's embedded Geist, added in
                     Viewer::init), doc.rs (`load` XHTML/HTML with WebKit's sans-serif default and
                     the resolve rounds, `paint` a rect at a scale into RGBA, ≤ 8192 px a side),
                     lib.rs (`Engine`: one worker thread for Word documents — laid out once at
                     scale 1, tiles painted newest-first and forgotten when out of view)
crates/book          ewe-book: EPUB 2/3 + FB2 (book.rs, epub.rs with IDPF/Adobe font
                     de-obfuscation, fb2.rs = foliate's converter), cfi.rs (EPUB CFIs: 0.8.1's
                     places read and written), frame.rs (foliate's paginator geometry), engine.rs
                     (`Reader`: a section through ewe_html::doc on the book's own thread, one tall
                     column cut into pages between lines, links, anchors, CFI ↔ y), gate.rs (the
                     book's Source for ewe-html's gate). Kindle books → OpenError::Kindle
crates/office        ewe-office: docx.rs (DOCX → HTML pages), sheet.rs (xlsx/xlsm through calamine
                     0.40 — streamed cells + style ids, formats by numfmt; .ods and .xls by our own
                     readers, see "Spreadsheets"), numfmt.rs (SheetJS's SSF), csv.rs (csv.ts),
                     xml.rs (bounded reads for .ods)
apps/viewer-native   ewe-viewer-next (package, binary, App::ID); libewe 0fa4886
  src/app.rs         Viewer: tabs (one View each: Pdf, Image, Text, Book, Docx, Sheet, Comic, Other),
                     open (portal picker, drops, a second launch), memory (debounced 800 ms,
                     flushed on close/quit) and settings (app state), keys, phones (asked when a
                     menu that offers them is near), `Out` = what a view asks of the app (open,
                     retitle, close, toast, remember, settings, recent, open with, send to, ask
                     phones); theme_changed → books on "auto" repaint
  src/print.rs       the ONE way to a printer: the print portal (PreparePrint, Print by fd), the
                     private 0600 copy removed when done, `refuse_all` for tests and --shot= scenes
  src/phone.rs       `ewe-mobile --status` / `--send` (feat/send-to-phone's spec), timeouts, words
  src/view/mod.rs    the window: header (40 px, name ≥ 900 px, tab chips, +, ⋯), body, drag_area,
                     tab menu, `send_items` (Send to <phone> for every menu), About, toasts
  src/view/toolbar.rs `.view-toolbar`: `bar` (with a title: 41 px with its line), `tools_bar` (the
                     PDF's: 40), `height(titled)` for the views' stage sizes
  src/view/{start,other,format,wheel}.rs  the start screen; the "cannot show this" page; words;
                     the wheel as steps (pages: one per notch or swipe; zoom: one per 50 px)
  src/view/image.rs  pictures (canvas stage, decode at the stage's size, info + EXIF, slideshow,
                     Trash, ⋯ with Send to <phone>)
  src/view/text.rs   text/code/Markdown (any encoding, ewe-look's code view, size steps)
  src/view/pdf/      engine.rs (a text worker + two draw workers per tab), mod.rs (the virtual
                     strip, zoom/fits, Ctrl+wheel, modes, find, selection, links, sidebar, night,
                     presentation, Save a copy, properties), forms.rs (fields over the page,
                     --fill=), password.rs (the locked-PDF dialog, `Secret`)
  src/view/book/     mod.rs (BookView: paged/scrolled, contents, text size, page colours, places as
                     CFIs, links, notes as a dialog), worker.rs (the tab's thread owning the Reader:
                     layouts first, drawings newest-first)
  src/view/office/   docx.rs (DocxView: pages, zoom, links, print), print.rs (a Word document's
                     pages painted at 150 dpi into a PDF for crate::print), sheet.rs + grid.rs
                     (SheetView and the virtual grid)
  src/view/comic.rs  CBZ/CBR/CB7/CBT: pages decoded at the stage's size, ±6 kept, spreads, RTL
  tests/             flows.rs (tabs, start, PDF, pictures, text, Ctrl+wheel), books.rs, office.rs,
                     pdfx.rs (forms, password, print refused, phones), comics.rs
```

How the slices' doubles became one (phase 3):

| what | before | now |
|---|---|---|
| Blitz engine + gate | ewe-book's own (blitz pins, gate.rs, a FontContext per thread, a renderer per paint) and ewe-html's (pins, data:-only gate, add_faces) | ewe-html only: one pin, one `Gate` with a `Source`, one font set per process (Geist for books too), `doc::load`/`doc::paint`. Books keep their own thread per tab (parallel layout); Word documents share ewe-html's worker. Sharing ewe-html with ewe Mail (its spike's engine) across repos is a later step |
| print | pdfx's portal module + office's copy of it (office's did not check `refuse_all`: a Word print in a scene reached for the session bus) | `crate::print`; office paints and hands it a private copy |
| spreadsheets | ewe-office's hand-written OOXML reader | calamine 0.40 for xlsx/xlsm (see "Spreadsheets") |
| ewe Files | its own code view, highlight, Markdown, picture decoding | re-exports ewe-look's. Its PDF service stays its own (bindings + its worker with eject holds and grid thumbnails): moving it onto ewe-poppler is a refactor of that worker — later |

### Spreadsheets (phase 3)

calamine 0.40 reads xlsx/xlsm: the workbook, shared strings and styles; each worksheet is streamed
(`worksheet_cells_reader` + `next_cell_with_style_id`) and left after the 5001 rows shown; numfmt
formats the values with SheetJS's built-in codes (calamine's table words some ids differently, e.g.
14), a 1904 workbook's dates as such. Measured on a 100 000 × 8 workbook (shared strings, four
formats): the same 5001-row grid as the hand-written reader, about the same time (~60 ms), half
the peak memory (12 vs 22.6 MB). **Kept as our own**, because calamine cannot: `.ods` (calamine
reads a cell's value, not the text LibreOffice wrote — SheetJS showed the text: "12.50 €", dates
as written) and `.xls` (calamine 0.40 reads styles for xlsx only, so "26%" would be 0.256); CSV/TSV
(csv.ts is the spec). cfb is calamine's 0.17 (0.14 stays only under Tauri).

### Kindle books (MOBI, AZW3, KF8) — phase 3

Tried the `mobi` crate (0.8.0, crates.io): it decodes PalmDoc/HUFF text records but reads
`extra_record_data_flags` without ever stripping the records' trailing entries (every
kindlegen/calibre book has them: stray bytes at every 4 KB record boundary), has no KF8 support
(no skeleton/fragment assembly, no FDST, no resources: AZW3 cannot be read) and resolves neither
`recindex` pictures nor `filepos` links. foliate-js' `mobi.js` (1238 lines) did all of that. With
no calibre/kindlegen here and no network for real books, nothing real-shaped could be checked,
so **Kindle books stay on the "cannot show this" page with Open with** (the books slice's
behaviour, tested) — a regression from 0.8.1, which read them. The owner decides: a Rust port of
foliate's mobi.js (verified on real books), or the gap.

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
(`tauri build --no-bundle`, kept as `.fixtures/bin/ewe-viewer-0.8.1`): 96 shots,
`$S/ref/<scene>-<theme>.png` (+ `.mem`: RSS/PSS). Phase 3 added the slices' five extra scenes
(the second table in `scripts/viewer-scenes.md`: a locked PDF, filled fields, the form at night
and narrow, a spread's second page) and shot their 0.8.1 references the same way
(`$S/int/ref-x/`, 5 s waits: 0.8.1 is slow to load on a busy box). Every port scene adds its
recent files to the fixture home's `recently-used.xbel`, so shoot `start` on a fresh copy of
`.fixtures/home`, or it shows more tiles than the reference. Phase 3's shots are the `fast`
profile (looks, never numbers); side by side with a pixel-difference score:
`$S/int-tools/side.py $S/int scripts/viewer-scenes.md` → `$S/int/side/` (two scenes a picture).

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

## Measured (phase 3, 2026-12-14 — release `ewe-viewer-next` of 7432f1f, headless cage, fixture home, back to back with the installed 0.8.1 inside the cage; the box shared with other builds, the second half at `nice -n 15` — compare within a row only)

| | port | 0.8.1 |
|---|---|---|
| launch → first page of `text300.pdf` (300 pages), marks | **248 ms** | 814 ms |
| launch → first page of `scanned.pdf` (20 scanned A4 pages), marks | **319 ms** | 1455 ms |
| launch → a 4000×3000 JPEG, marks | **216 ms** | 487 ms |
| launch → `flock.epub`'s first page laid out, mark (0.8.1 has none) | 197 ms | — |
| launch → `report.docx`'s first page, mark | 147 ms | — |
| launch → `big.xlsx` (100 000 × 8, 4.5 MB) grid, mark | 312 ms | — |
| settled frame of the document area (both measured the same way: frames grabbed in the cage every ~40 ms, the first that equals the last; medians of 3): text300 / scanned / EPUB / DOCX / big XLSX / picture | **249 / 296 / 184 / 184 / 367 / 326 ms** | 605 / 787 / 577 / 445 / 3858 / 752 ms |
| PSS (after 5–6 s): text300 / scanned / EPUB / DOCX / big XLSX / picture | **70 / 59 / 49 / 45 / 36 / 41 MB** (one process) | 407 / 455 / 311 / 303 / 863 / 343 MB (app + WebKit's processes) |
| release binary | 31.2 MB (stripped, LTO, opt-level s, panic = unwind; Blitz + Stylo, poppler by dlopen) | 11.2 MB (+ the system's WebKitGTK) |
| release build of `ewe-viewer-next` | 332 s (most dependencies rebuilt, 3 jobs, `nice -n 10`; not a clean build) | — |

Marks: the port's `ready` is "the first page's (picture's, grid's) pixels are in"; 0.8.1's
`page:ready` is pdf.js' `pagerendered` / the picture's load — 0.8.1 marks nothing for books, Word
or sheets, hence the settled-frame row for all six. The xlsx reader alone (calamine, 5001 rows
of the 100 000): ~60 ms and 12 MB peak (the hand-written reader: ~70 ms, 22.6 MB). Phase 1's
numbers (above) were 235 / 269 / 214 ms and 63 / 52 MB for the same PDFs and picture: phase 3's
are within the noise of a busier box, with books, office and the security limits added.

## Known differences from 0.8.1 (final, phase 3)

Deduplicated across phase 1, the three slices and phase 3; each was seen side by side
(`…/viewer-port/int/side/`, report `…/viewer-port/int/report.md`).

**The window and every view**

- **Open with** goes to ewe's own chooser through the portal (`ewe::desktop::open_with`), not
  the in-window card; the "cannot show this" page lists the apps without their icons and the
  "Default" mark (libewe ask 2).
- Menus put the check on the right (ask 5). No "Drop to open" hint while a file is dragged over
  the window (ask 1). Drops from other apps work on Hyprland since 0.9.0 (libewe #12: one data
  device per app).
- The start screen's tiles show the kind's glyph, not thumbnails (the cage's refs show glyphs too).
- The small settings live in app state; 0.8.1's (WebKit localStorage) start at their defaults
  once, unless the import below is done (Phase 4).
- No pinch zoom (iced has no gestures, ask 6); Ctrl+wheel zooms (pictures, PDFs) as 0.8.1's.
- The PDF bar: the page field's number sits left in a field with libewe's border (0.8.1: centred,
  `border-subtle`; ask 11); groups and segments are a little tighter and the zoom label is medium.
  The locked-PDF dialog sits ~16 px lower (libewe's dialog placement).
- Figures in grids and counters are proportional (no `tnum`, ask 8).

**PDF**

- Selection snaps to the nearest character (no double-click word).
- A box checked by `--fill` is drawn as pdf.js' thin cross on the field's tint (0.8.1 drew the
  PDF's own ✓); read-only fields look like pdf.js' `[disabled]`.
- **Print** sends the PDF itself through the print portal (0.8.1 drew every page at 150 dpi into
  the web page); a Word document prints as a 150 dpi picture per sheet (0.8.1: WebKit printed text
  as text). Neither has run against a real portal yet (none in the headless cage).
- The Pages sidebar's thumbnails are a few px narrower.

**Text, code, Markdown**

- Markdown: pictures are not drawn (their alt text shows), `#heading` links do nothing, links are
  not underlined (ask 3).
- A size step resets the code view's scroll; the code view's place is not remembered (Markdown's
  and wrapped text's are); wrapped text is laid out line by line up to 4000 lines.

**Books**

- **The book's own styles apply** (and FB2's converter style: centred titles, indented
  paragraphs): 0.8.1's foliate setup never applied a book's stylesheet — the fixture's
  `body{font-family:serif}` showed as sans there.
- Pages are cut from one tall column between lines (a heading kept with what follows), not by CSS
  columns; no drop caps, no hyphenation (Blitz has neither); notes open in a dialog.
- **Kindle books (MOBI, AZW3, KF8) open the "cannot show this" page with Open with — a regression
  from 0.8.1** ("Kindle books" above; the owner decides).

**Word documents and spreadsheets**

- No selection, copy or find in a Word document or the grid (0.8.1: `user-select: text`; the
  Blitz document lives on a worker — selection is the mail spike's open item).
- DOCX: a tab is a fixed 36 pt; a floating picture sits on its own line; EMF/WMF pictures, charts
  and SmartArt are blank (as in docx-preview); conditional table formatting is not applied.
- Number formats: conditions choose by sign only, fractions are the closest with the code's
  denominator digits, English month/day names only; `.xlsb` is not read (0.8.1 neither listed it).
- xlsx (calamine): a rich-text run with an edge space and no `xml:space="preserve"` is trimmed
  (XML's rule; Excel always writes preserve).
- The header row, scrolled, sits right under the letters (0.8.1's sticky `top` was 2 px short).

**On purpose (the security review, phase 3)** — what a crafted file gets instead of a crash:
a document, book part, SVG or office part nested deeper than 512 elements says "nested too
deeply to show"; a comic page over 64 MB is "too large to show"; a Word document's pictures stop
at 64 MB (the rest keep their place, blank); an xlsx whose shared strings, styles or workbook
state over 64 MB is "too large to show"; an SVG never loads a file (`data:` pictures only).
Markdown's relative links open local paths on a click, as 0.8.1's did (kept; INFO in the review).

## libewe asks (deduplicated, phase 3)

1. `drag_area`: a hover state for system drags (the "Drop to open" hint).
2. An **Open with** card component (the design system's, as ewe Files draws it) for every app.
3. `markdown`: pictures (relative paths resolved by the app), heading anchors, underlined links.
4. A **page strip**: a virtual column with per-row heights that keeps its anchor through zoom and
   resize, and a `scroll_to` that reports back through `on_scroll`.
5. `menu`: the check or dot on the left, as the kit drew it (Settings asks the same).
6. Touchpad pinch / gesture events (zoom in pictures and PDFs).
7. A text view with wrapping and a reported scroll offset (ewe-look's code view has neither).
8. Text **font features** (`tnum`) for tables and counters.
9. A **virtual grid** (frozen rows and columns, both-way scroll, per-column widths, ellipsis,
   measured row heights — `view/office/grid.rs` is the app-side one).
10. A **print** call in `ewe::desktop` (the portal's PreparePrint + Print with an fd; the app's
    `crate::print` is the model).
11. `text_field`: text alignment (the PDF page field is centred in the kit).
12. **The software renderer clips a canvas image to its layer only**, not to its frame's clip
    (`iced_tiny_skia::Engine::draw_image` ignores the image's `clip_bounds`), and iced 0.14's
    container clip starts no layer: a zoomed picture was painted over the window's chrome. The
    app wraps its canvas in `view::layer` (a layer at the child's bounds); libewe should clip.
13. `dialog`: the kit's vertical placement (higher than centred).
14. Selection, copy and find in Blitz documents (with ewe Mail's body).
15. ~~Drops from other apps on Hyprland~~ — done in libewe #12 (ewe-apps 0.9.0).

## Security (phase 3: the review of 2b55415)

The Fable review found nothing that writes outside the app, runs anything or reaches the network;
it found tiny crafted files that killed the whole app. Fixed on `int/viewer-phase2`, each with a
regression test made from the review's probe (`…/viewer-review/probe`, re-run against the branch:
every input answers; 50 000 BIFF and 50 000 /DA mutations, 0 panics):

| finding | fix | commit |
|---|---|---|
| deep nesting → stack overflow (EPUB 800 `<div>`s, DOCX 10 000 `<w:sdt>`) | markup depth read before any parser (Blitz's parse recurses too), the DOM again before styling, roxmltree parts in office and books refused past 512; 64 MiB stacks for the HTML, book and PDF workers | 23ec2f6 |
| `expect("the root count")` + `panic = abort`: a 1.1 KB xlsx killed the app | the counter survives stray end tags; xlsx is calamine now | 3c3a966 |
| reader panics abort every tab | release `panic = "unwind"`; `crate::work::blocking` and every worker job under `catch_unwind`, answered as the error the view shows; the HTML worker respawned; ewe-look's decoder caught | 7f73333 |
| quadratic rescan of cut markup (64 MB `<!--` = 190 s) | the scan resumes where it stopped (87 ms); kept text ≤ 32 MB; parts ≤ 64 MB | 3c3a966 |
| comic pages and tool output unbounded, no timeout | pages through `take(64 MB)`; tools streamed with a limit and stopped past 30 s; unar in a private 0700 tempdir | 2ce73de |
| spreadsheet/DOCX memory from small zips | stated part sizes checked before calamine; cells streamed (256 columns kept); DOCX parts ≤ 64 MB, inlined pictures ≤ 64 MB | db0bd21 |
| usvg's default resolver reads local files (`<image href>`) | ewe-look resolves nothing but `data:`; SVG depth checked before usvg (it recurses: 20 000 `<g>`s overflowed); the HTML gate refuses deep markup answers (books, Word) | 6eda927 |
| DOCX print spool | the one print path (0600 private copy, `XDG_RUNTIME_DIR` checked, refused in tests/scenes) | 7940d35 |
| one HTML worker for every DOCX tab | jobs caught; respawned if its thread ends | 7f73333 |

Follow-up (noted, not done): poppler's own C crashes are still in-process — a renderer subprocess
would isolate them.

## Slice notes (phase 2)

**books** (`viewer/books`, 6155e4d…51a9f57): EPUB 2/3 and FB2 (foliate's converter), Blitz
sections cut into pages, the place as an EPUB CFI (0.8.1 and the port read each other's places),
foliate's paginator geometry (`frame.rs`), the tab's worker (layouts first, drawings newest-first,
neighbours laid out when idle), contents, text size, page colours (auto follows the desktop),
Pages/Scroll, links, notes as a dialog. Its own Blitz engine and gate went into ewe-html in phase 3.

**PDF extras + comics** (`viewer/pdfx`, 360b2ad…1c1d7ca): forms over the page (text, choices,
check boxes, radios; `--fill=`; Save a copy with the fields via `poppler_document_save`), locked
PDFs (`Secret`, zeroed), Print through the portal, the wheel turning pages in single-page mode,
Send to phone; comics (CBZ/CBR/CB7/CBT) decoded at the stage's size, spreads, right to left.

**office** (`viewer/office`, d7ea5e6…f1edddc):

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
Shots (fast build, `NEW=1 scripts/viewer-shots.sh … docx sheet sheet-2 sheet-ods csv`, both themes,
side by side with `ref/`): **docx, sheet, sheet-2, csv at parity** (the same column widths, row
pitch 21 px, tab pills, header/row-number styles; the DOCX text lines up glyph for glyph once Geist
is registered); **sheet-ods**: the reference caught 0.8.1 still loading SheetJS (only the bar),
the port shows the table. PSS in the shots (fast build, indicative): DOCX 52 MB (0.8.1: 223 MB),
a sheet 32 MB (226 MB), CSV 32 MB (212 MB).

## Phase 4: the switch — checklist

The merged app is `ewe-viewer-next` beside the Tauri Viewer (ewe-apps 0.8.1). The switch makes
it `ewe-viewer` in the same package, with the same contracts (the inventory above), in the
release the owner names. In order (`ewe-settings/docs/SETTINGS-LIBEWE.md` "Phase 4" is the model):

**Before**

1. The owner's go. Tag the last commit with the Tauri Viewer **`viewer-tauri-final`** (the 0.8.1
   references are shot from it; `.fixtures/bin/ewe-viewer-0.8.1` is that build).
2. A real pass on a throwaway VM (`ewe-os/run-iso.sh`), never the dev box: every kind of file from
   ewe Files (single instance → tabs, `%U` with spaces), xdg-open, the file picker's Open, Shaun's
   `ewe-viewer <path>`; **Print** of a PDF, a filled form and a Word document through the real
   portal; Send to phone with a real `ewe-mobile`; Open with; drops from Files (Hyprland, after the
   libewe fix); a 0.8.1 `positions.json` read back (pages, zooms, book CFIs); Set as wallpaper
   (`ewe-conf`), Copy picture, Trash. Fix what it finds on `viewer/vm-fixes`.
3. **The owner's calls**: Kindle books (a Rust port of foliate's `mobi.js` verified on real books,
   or the regression stays); 0.8.1's small settings (import once — next item — or defaults once);
   the poppler renderer subprocess (now or later).

**The names**

- `apps/viewer-native/Cargo.toml`: package and `[[bin]]` `ewe-viewer-next` → **`ewe-viewer`**
  (the lib `ewe_viewer_next` → `ewe_viewer`). The Tauri crate `apps/viewer/src-tauri` is also a
  package named `ewe-viewer`: remove it in the same change (below). `app.rs` `App::ID` →
  `"ewe-viewer"` — the Wayland app id = `StartupWMClass=ewe-viewer`, the single-instance bus name,
  the journal tag (`journalctl -t ewe-viewer -p crit`) and the state folder. `App::NAME` stays
  `ewe Viewer`.
- **positions.json** is already the shared file (`$XDG_DATA_HOME/ewe-viewer/positions.json`,
  version 1, the same keys; the port merges and keeps 500): nothing to migrate. The Tauri app's
  WebKit files beside it (`localstorage/`, `CacheStorage/`, `hsts-storage.sqlite`, `mediakeys/`)
  are left alone.
- **The small settings** move with the id: `$XDG_STATE_HOME/ewe-viewer-next/settings.json` →
  `$XDG_STATE_HOME/ewe-viewer/settings.json` (only dev boxes have the `-next` one). 0.8.1's are the
  localStorage key `ewe-viewer-settings` (`pdfSide`, `pdfNight`, `imageInfo`, `slideSeconds`,
  `imageChecker`, `mdMode`, `textWrap`, `textFont`, `bookFlow`, `bookTheme`, `bookFont`, `bookToc`,
  `comicSpread`, `comicCoverAlone`, `comicRtl`, `comicFit`, `sheetHeader`, `docxZoom`) in
  `$XDG_DATA_HOME/ewe-viewer/localstorage/tauri_localhost_0.localstorage` (WebKitGTK 4.1:
  `ItemTable`, the value UTF-16LE). To import them once, do what ewe Player's port does
  (`int/player-phase2` `apps/player-native/src/import.rs`: read-only rusqlite, `imported.json`,
  the app's own file wins; `sqlite` in depends) — ideally one shared module for both apps.
- `packaging/ewe-viewer.desktop`: unchanged but `Categories` loses `GTK;`; the 58 MimeTypes stay.
- The scripts and this file's recipes: `target/*/ewe-viewer-next` → `ewe-viewer`.

**The package** (`PKGBUILD`)

- `build()`: `cargo build --release --locked -p ewe-files-app -p ewe-viewer` (plain cargo); the
  viewer leaves the Tauri loop (ewe Player stays in it until its own switch, then pnpm/npm go).
  Blitz + Stylo make the viewer the longest crate to build (release, LTO: see "Measured").
- `depends`: nothing new — poppler-glib + cairo (dlopen, already listed for ewe Files), wayland,
  libxkbcommon, libheif, libarchive (bsdtar) and 7zip (comics) are there; `sqlite` if the settings
  are imported. Blitz, calamine and the readers are pure Rust; fonts come from fontconfig's files
  plus libewe's embedded Geist. `webkit2gtk-4.1` and `gtk3` go when ewe Player has switched too.
- `makedepends`: unchanged (`rust cargo`; `nodejs npm` until ewe Player leaves).
- `release.yml`: nothing new in the container; `bash -n PKGBUILD`.

**CI** (`.github/workflows/ci.yml`): fmt, clippy and `cargo test --workspace --locked` already
cover the viewer (no display needed); add the token lint (`cargo ewe lint` in
`apps/viewer-native`, libewe's devkit); the pnpm typecheck/lint/vitest entries for `apps/viewer`
go with it (its `memory`, `csv`, `exif`, `flags` tests have Rust twins in ewe-viewer-core and
ewe-office).

**What goes, what stays**

- Goes (after the tag): `apps/viewer/` (the Solid page, `src-tauri/`, the vendored foliate-js,
  pdf.js' Vite plugin, `package.json`), its workspace members (`apps/viewer/src-tauri` in
  Cargo.toml, `apps/viewer` in pnpm-workspace.yaml), the viewer-only parts of `packages/` if no
  other app uses them (check `@ewe/shared` text.ts — ewe Player uses it).
- Stays: `crates/{poppler,viewer-core,look,html,book,office}`, `apps/viewer-native` (it may move
  to `apps/viewer` in the same change), `scripts/viewer-{fixtures.py,scenes.md,shots.sh}`.

**What ewe and other apps need: nothing.** The same `/usr/bin/ewe-viewer`, `ewe-viewer.desktop`,
app id, `--key=value` flags (the inventory), `--version` JSON, positions.json, recently-used.xbel
entries. Check each caller on the VM: GIO defaults (`mimeapps.list`), ewe's `_mime` /
`_mime_take` and `command -v ewe-viewer` (`phases/60`, `90`), `warmup.sh`, Shaun's `media.rs`
argv, libewe's `ewe-desktop::mime` tests, a second launch.

**Later**: ewe Files' PDF service onto ewe-poppler (a refactor of its worker), ewe-html shared
with ewe Mail (its spike's engine) across repos.

**Vault** (same change as the switch): `03-Components` (ewe Viewer native on libewe, numbers),
`01-Overview/Roadmap and Status.md` + `Version Ledger.md`, the Decision Index (Kindle books,
the settings import, `panic = "unwind"` for ewe-apps), `Troubleshooting Knowledge.md` +
`03-Components/libewe.md` Build guard (canvas images unclipped by container clip; Blitz's and
usvg's recursion on deep markup), `ewe-facts.json` (ewe-viewer's toolkit);
`project-map/.vault/vault-check.sh` green.

## Status

- 2026-12-13: plan written; worktree `.wt/viewer-libewe` (`feat/viewer-libewe` from main `5971cb2`).
- 2026-12-13: **phase 0 + phase 1 built** on `feat/viewer-libewe`: the contract inventory,
  the fixtures and 48 scenes (96 reference shots of 0.8.1), `ewe-poppler`, `ewe-viewer-core`,
  `ewe-look`, libewe 0fa4886 for every app, and `ewe-viewer-next` (tabs, start, drops, single
  instance, menus, pictures, text/code/Markdown, PDF on poppler); 3× faster to the first page,
  a sixth to a ninth of the memory.
- 2026-12-14: **phase 2** slices: books (`viewer/books`), office (`viewer/office`), PDF extras +
  comics (`viewer/pdfx`).
- 2026-12-14: **phase 3** on `int/viewer-phase2` (`.wt/viewer-int`): merged (2b55415); one HTML
  engine; xlsx on calamine; the memory fix; one print path; Send to phone in the picture's ⋯;
  Ctrl+wheel; ewe Files on ewe-look; the security review's findings fixed; parity fixes (the
  header and bars to the pixel, contents rows, find, page fit, page landings, presentation, a
  zoomed picture's clip, the start screen's button); 53 scenes × 2 themes looked at side by side;
  measured (2.3–10× faster to the first page, a sixth to a twenty-fourth of the memory). Next:
  the lead's review, the owner's calls (Kindle books, the settings import), then Phase 4.
