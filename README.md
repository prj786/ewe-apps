# ewe apps

Three apps for the ewe desktop, in one repo and one Arch package (`ewe-apps`):

- **ewe Files** (`ewe-files-app`) — your files, folders, drives and archives.
- **ewe Player** (`ewe-player`) — videos and music.
- **ewe Viewer** (`ewe-viewer`) — PDFs, books, pictures, text, Word documents and spreadsheets.

They follow the ewe theme (scheme, accent, text size, reduce motion) live, and
nothing stays running when the window is closed. All three are native Rust apps
on [libewe](https://github.com/prj786/libewe), ewe's toolkit: ewe Files since
0.8.0, ewe Player and ewe Viewer since 0.9.0 (the Tauri versions they replaced
are at the tag `tauri-final`).

## Build

```
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p ewe-files-app -p ewe-player -p ewe-viewer   # → target/release/
```

`AGENTS.md` has the map of the repo, the verify loop and the gotchas;
`docs/FILES-LIBEWE.md`, `docs/VIEWER-LIBEWE.md` and `docs/PLAYER-LIBEWE.md` how
each app is built on libewe; `docs/PLAN.md` the plan and what each app does.

GPL-3.0-only. Geist and Geist Mono are OFL (`packaging/Geist-OFL.txt`; libewe
embeds the faces); the icons are Lucide (ISC).
