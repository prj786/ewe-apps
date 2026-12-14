# ewe Player scenes (screenshots)

`scripts/player-shots.sh <binary> <out-dir> [scene…]` shoots these, dark and light, each
with a fresh copy of the fixture home (`scripts/player-fixture.sh`), in headless cage
(1280 × 720) with every audio sink ranked out. Both ewe Player 0.8.1 (Tauri, the
reference, built from the tag `tauri-final`: `--scene=`) and the libewe `ewe-player` (`--scene=` or `--shot=`)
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
| `getting` | a web page being asked about: "Getting the video…" and the site | `http://127.0.0.1:8765/watch?v=ewe` with `EWE_PLAYER_YTDLP=` a yt-dlp that takes 20 s |
| `error-link` | a web page without yt-dlp: "This is a web page, not a video file", Open in ewe Browser | the same page, `EWE_PLAYER_YTDLP=/nonexistent` |
| `error-link-private` (on demand) | yt-dlp's own words: "Could not get the video", Try again + Open in ewe Browser | the same page, a yt-dlp that says "Private video" |
| `error-link-mpv` (on demand) | split video + audio only: "Cannot play A talk", Open in mpv (mpv on PATH) + Open in ewe Browser | the same page, a yt-dlp with split pieces |

The link scenes need no flag in either build: `player-shots.sh` serves the page on loopback
(python3 `http.server`, `$PLAYER_LINK_PORT`, default 8765) and gives each scene its fake
yt-dlp (`$PLAYER_SHOTS/link-fixture/`) — nothing reaches the network.

The port's own scenes (0.8.1 has no flag for them): `url` (the Open URL dialog), `app-menu`
(the header's ⋯), `more` (the bar's ⋯), `fill` / `zoom` / `rotate` (the picture), `paused`,
`drop` ("Drop to play" over the start screen), and the music view's `music-artists`,
`music-artist`, `music-queue`, `music-playlists`, `music-search`, `music-menu`, `music-empty`
(an empty `EWE_MUSIC_DIR`). `zoom` is garbled in pixman cage only (no linux-dmabuf: VA frames
downloaded into shm with videocrop's crop meta) — shoot it on a GLES compositor to judge it.

The start screen with resume marks needs positions keyed by absolute path, so it is shot in a
home at a FIXED path (not `player-shots.sh`'s per-shot copies): a copy of the fixture with
0.8.1's localStorage seeded (`ItemTable`, `ewe.player.state` in UTF-16LE) — 0.8.1 reads it, the
port imports it at its first start; both show "Continue at 0:30" and the bar.

Not reachable by a flag in 0.8.1 (look at them by hand in a nested Hyprland, or through the
port's extra scenes): the Open URL dialog (Ctrl+L), the app menu (⋯), the More menu, the
drop hint, the resume notice, toasts. Phase 2 adds `getting`, `error-link` (above),
`drop`.
