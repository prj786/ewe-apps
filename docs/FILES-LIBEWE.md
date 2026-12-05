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

## Architecture (filled in by phase 1)

_The foundation agent writes here: the module map, the Message tree (how a sub-module's
messages route), how a dialog/menu is added, how a back-end call is made, how a subscription is
added, the shot scenes and how to compare them with 0.7.0._

## Status

- 2026-12-05: plan, reference shots of 0.7.0, worktree. Phase 1 + 1b started.
