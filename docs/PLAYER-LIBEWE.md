# ewe Player on libewe — the port (2026-12-13)

Owner, 2026-12-13: "start viewer, mail and player ports too". The eighth libewe port (RFC-014 §6:
Mail and Player last). ewe Player (`ewe-player`, ewe-apps 0.8.1, Tauri + Solid, `<video>` in
WebKit over GStreamer, a music library) becomes a native app on libewe beside ewe Files. The spike:
branch `spike/player-video` (`docs/SPIKE-PLAYER.md`, prototype `spikes/player-video/`, worktree
`.wt/spike-player`).

## The rules of every libewe port (read `ewe-settings/docs/SETTINGS-LIBEWE.md` first — the newest finished port: phases, shared parts, the review's lessons; and `ewe-apps/docs/FILES-LIBEWE.md`)

1. **The design does not change.** Same views, sizes, spacing, colours (tokens), words, icons, states, keys and behaviour as the released app; the old page is the spec; English verbatim; reference shots of the old app (dark + light, every view and state, narrow widths) beside the new app's `--shot=` scenes before a view is done; tokens only (house rule 8, `cargo ewe lint`).
2. **Faster and sturdier, measured** against the installed build (first frame, PSS, the heavy cases below). Nothing blocks the UI thread; every async answer carries a sequence/target check so a late one never lands on something shown again; busy guards; re-picking a select's shown value does nothing.
3. **Same contracts.** Binary, app id = `StartupWMClass`, desktop entry + MimeType list, single instance with argument hand-over, every launch flag (`--key=value`), `--version` JSON exit 0, the files on disk. Until the switch the new binary/app id is `<name>-next`. Nothing in ewe or other apps changes.
4. Safety: never the owner's files, `~/.config`, ewe.conf, the live Hyprland/Quickshell (headless cage or the nested harness with a sandboxed HOME — `driver.sh spawn` does NOT sandbox HOME: pass `env HOME=…`); never install packages; libewe pinned at main `0fa4886` (+ `[patch.crates-io] iced_tiny_skia` at the same rev, tiny-skia opt-level 3); missing libewe pieces are built app-side and listed as libewe asks.

## Decisions (lead, 2026-12-13)

| question | decision |
|---|---|
| video | **GStreamer `playbin3` → `waylandsink` on a `wl_subsurface` placed BELOW a transparent libewe window**, the controls and subtitles drawn by libewe in the hole above it (the spike: 4.3 % CPU, 66 MB vs 18 % / 250 MB; VA-API decode, zero copy). Subtitles leave GStreamer as text (`text-sink`). Transparent windows on tiny-skia: libewe main already carries a softbuffer patched to ARGB8888 (`third_party/softbuffer`, for ewe-shell) — patch it in the same way (`[patch.crates-io] softbuffer` at the same rev) before reaching for the spike's copy. **First thing to prove in the real compositor**: Hyprland's blur, rounded corners, fullscreen, resize and fractional scale with the subsurface — in the nested harness with ewe's window rules (`HS_EXTRA_LUA` / `hc eval`); the fallback is a `noblur` rule |
| music | GStreamer too (gapless, ReplayGain), the existing library scan (lofty), playlists, MPRIS (`mpris-server`, bus name `org.mpris.MediaPlayer2.ewe-player`), idle inhibit — all from `apps/player/src-tauri` moved Tauri-free |
| links | the existing `links.rs` (yt-dlp, HLS/DASH via playbin) |
| layout | `apps/player-native` (package + binary `ewe-player-next` until the switch); the Tauri Player keeps building until the switch |
| Send to phone | include the item from `feat/send-to-phone` (`f979da3`) as the spec |

## Phases

| phase | what |
|---|---|
| 0 | contract inventory (argv: files, folders, `.m3u`, URLs, `--enqueue`, `--scene=`, MPRIS, idle inhibit, recent media), reference shots of 0.8.1 (`--scene=` states, music views, both themes, narrow tiers) → `scripts/player-scenes.md` |
| 1 | foundation: window, Video/Music switch, the **video player** (subsurface, controls, seek, volume, tracks, subtitles, fullscreen, mini) proven in a nested Hyprland, opening files/folders/M3U, single instance + `--enqueue`, MPRIS, idle inhibit |
| 2 | slices: music library + views + playlists + now playing; links (yt-dlp) + errors; playlist panel + start screen + recents + narrow tiers |
| 3 | merge, parity, measure (1080p60, 4K, a long music library), Fable review |
| 4 | switch + release — only when the owner says |

## The contract inventory

## Status

- 2026-12-13: plan written; worktree `.wt/player-libewe` (`feat/player-libewe` from main `5971cb2`).
