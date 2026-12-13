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

## Status

- 2026-12-13: plan written; worktree `.wt/viewer-libewe` (`feat/viewer-libewe` from main `5971cb2`).
