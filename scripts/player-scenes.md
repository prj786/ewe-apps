# ewe Player scenes (screenshots)

`scripts/player-shots.sh <binary> <out-dir> [scene…]` shoots these, dark and light, each
with a fresh copy of the fixture home (`scripts/player-fixture.sh`), in headless cage
(1280 × 720) with every audio sink ranked out. Both ewe Player 0.8.1 (Tauri, the
reference: `--scene=`) and the libewe port (`ewe-player-next`: `--scene=` or `--shot=`)
take the same flags; `--shot-width=W` narrows the root inside the 1280 px output.
`<name>-<theme>.png` in the out dir; the reference set of 2026-12-13 is in the port's
scratchpad (`player-port/ref/`, 44 shots).

| scene | what it shows | arguments (in the fixture home) |
| --- | --- | --- |
| `start` | the start screen: Open buttons, recent videos and songs with resume marks | — |
| `controls` | a video playing, the bar kept up (no auto-hide) | `Videos/Sunrise Timelapse.mp4 --scene=controls` |
| `paused` (port only) | the same, paused: the big play button | `… --scene=paused` |
| `subs` | the first `.srt` sidecar on (the cue over the bar) | `… --scene=subs` |
| `subs-menu` | the Subtitles menu (Off, the tracks, Preferred language, Load…, encoding, size, position) | `… --scene=subs-menu` |
| `subs-encoding` | the `.srt` on and the Subtitle encoding menu | `… --scene=subs-encoding` |
| `audio-menu` | the Audio track menu of a file with two (English, Русский · Commentary) | `Videos/Two Languages.mkv --scene=audio-menu` |
| `playlist` | the playlist panel beside the video (queue + "In this folder"); 0.8.1 draws it only after ~5 s (wait 7) | `… --scene=playlist` |
| `playlist-w500` | under 530 the panel is a page over the video | `… --scene=playlist --shot-width=500` |
| `mini` | the mini player (cage cannot shrink the window: the mini layout in a big one) | `… --scene=mini` |
| `m3u` | an `.m3u` opened: the queue of two, "1 of 2" | `Videos/Evening.m3u --scene=controls` |
| `error` | a file that is not a video: "Cannot play Broken.mp4" | `Videos/Broken.mp4` |
| `music-albums` | Music → Albums (the scan done) | `--scene=music-albums` |
| `music-album` | the first album open | `--scene=music-album` |
| `music-songs` | Music → Songs | `--scene=music-songs` |
| `music-now` | Now playing (the first song queued, paused) | `--scene=music-now` |
| `music-playing` | the first song playing, the bar at the bottom | `--scene=music-playing` |
| `music-w720` / `music-w520` | the nav as an icon rail / a segmented control over the list | `--scene=music-albums --shot-width=720` / `520` |
| `music-w420` | the bar as the transport alone, rows without the album | `--scene=music-playing --shot-width=420` |
| `bar-w560` | the narrow video bar: time, speed, picture and audio buttons in ⋯ | `… --scene=controls --shot-width=560` |
| `bar-w470` / `bar-w370` / `bar-w300` | the volume as its button only / ±10 s gone / previous and next gone | `… --shot-width=470` / `370` / `300` |

The port's own scenes (0.8.1 has no flag for them): `url` (the Open URL dialog), `app-menu`
(the header's ⋯), `more` (the bar's ⋯), `fill` / `zoom` / `rotate` (the picture), `paused`,
`drop` ("Drop to play" over the start screen).

The start screen with resume marks needs positions keyed by absolute path, so it is shot in a
home at a FIXED path (not `player-shots.sh`'s per-shot copies): a copy of the fixture with
0.8.1's localStorage seeded (`ItemTable`, `ewe.player.state` in UTF-16LE) — 0.8.1 reads it, the
port imports it at its first start; both show "Continue at 0:30" and the bar.

Not reachable by a flag in 0.8.1 (look at them by hand in a nested Hyprland, or through the
port's extra scenes): the Open URL dialog (Ctrl+L), the app menu (⋯), the More menu, the
drop hint, "Getting the video…", the resume notice, toasts. Phase 2 adds `getting`,
`error-link`, `drop`.
