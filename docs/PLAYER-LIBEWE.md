# ewe Player on libewe — the port (2026-12-13)

> **Switched in ewe-apps 0.9.0-beta (2026-12-14)**: the port is `ewe-player` (package, binary,
> app id, MPRIS `org.mpris.MediaPlayer2.ewe-player`, state in `$XDG_STATE_HOME/ewe-player/`), the
> Tauri Player is gone (its last commit is the tag `tauri-final`), and drops from other apps work
> on Hyprland: libewe main + #12 (one data device per app) + #13 (`transfer::attach` / `detach`
> public for this app-side runtime; a browser's link out of a `text/uri-list`). `ewe-player-next`
> below is the port's name before the switch. Phase 4: see "Status".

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
| 3 | merge, parity, measure (1080p60, 4K, a long music library), Fable review — done 2026-12-14 |
| 4 | switch + release — only when the owner says |

## The contract inventory

Checked 2026-12-13 (phase 0) with `git grep` on the HEADs of ewe (`92ffdeb`), ewe-browser
(`4c92978`), ewe-web (`5e76b38`), ewe-browser-next, ewe-companion (`c13e451`), ewe-mobile
(`2789734`), ewe-os, ewe-repo, ewe-settings, ewe-sync, komble-arch, eep, ewe-cast, ewe-safe,
ewe-mail, libewe (`0fa4886`), every `ewe-plugin-*` and the site (`271d711`), and against
ewe Player 0.8.1 (`apps/player`, main `5971cb2`). **Nothing of this changes**; the port keeps
every item (the `-next` names only until the switch).

**Who starts `ewe-player`, and how** (always argv, never a shell; one instance takes the rest):

| caller | what it runs | file |
| --- | --- | --- |
| ewe Browser (Electron) | `$EWE_PLAYER_BIN` or `ewe-player <path>` for a download or a video Chromium cannot decode, mpv when that fails; "Play in ewe Player" on a video link / page = `ewe-player <url>` | `apps/browser/src/main/files/service.ts:204`, `page-menu.ts:48`; e2e fakes it (`spelling.spec.ts:18`) |
| ewe Web (the Firefox fork, decision 88) | nothing yet (no `ewe-player` in its tree) | — |
| Shaun (ewe-companion daemon) | `ewe-player <file>`, `ewe-player <up to 200 song paths>` ("play jazz from my music"), `ewe-player <url>` ("play this link"); started through the shell's `app` action | `crates/daemon/src/media.rs:277/311/381` |
| the shell (ewe.companion plugin, ewe-plugin-companion) | `app` action: only `ewe-player`, `ewe-files-app`, `ewe-viewer`, as argv | `plugins/ewe.companion/Service.qml:268` |
| ewe Files | Open / Open with → the GIO default, `ewe-player.desktop` (`Exec=ewe-player %U`) | mimeapps |
| ewe-setup, the installer | `ewe-player.desktop` the default for video/mp4 video/x-matroska video/webm video/quicktime video/x-msvideo video/mpeg video/ogg video/x-flv video/3gpp video/x-ms-wmv audio/mpeg audio/flac audio/ogg audio/x-vorbis+ogg audio/opus audio/x-opus+ogg audio/wav audio/x-wav audio/mp4 audio/x-m4a audio/aac audio/x-ms-wma audio/x-ape audio/webm; taken over from `mpv.desktop` once | `ewe/packaging/ewe-setup:236/260`, `phases/60-userconfig.sh:89/116` |
| ewe's post-check, warm-up | `command -v ewe-player`; `/usr/bin/ewe-player` read at login | `phases/90-postcheck.sh:30`, `dotfiles/hypr/scripts/warmup.sh:42` |
| the site | docs only (keys, links, Shaun) | `src/routes/docs/apps/files-player-viewer`, `…/shaun` |

**The desktop entry** (`packaging/ewe-player.desktop`): `Exec=ewe-player %U`, `TryExec`,
`Icon=ewe-player`, `StartupWMClass=ewe-player`, `Categories=AudioVideo;Audio;Video;Player;GTK;`,
MimeType: video/mp4 video/x-matroska video/webm video/quicktime video/x-msvideo video/x-ms-wmv
video/x-flv video/mpeg video/mp2t video/3gpp video/ogg video/x-m4v video/vnd.avi
application/x-matroska audio/mpeg audio/mp4 audio/x-m4a audio/flac audio/x-flac audio/ogg
audio/x-vorbis+ogg audio/x-opus+ogg audio/opus audio/aac audio/x-aac audio/x-wav audio/wav
audio/x-ms-wma audio/x-aiff audio/x-matroska audio/webm audio/x-mpegurl audio/mpegurl
application/vnd.apple.mpegurl application/x-mpegurl audio/x-scpls.

**argv** (`ewe_app_core::launch`, the same parser in the port): tokens starting with `--` are
flags (`--key=value`; a value is never a separate token), `--` ends them; `file://` URIs are
decoded, relative paths joined to the cwd, `http(s)://` / `rtsp://` / `rtmp://` are `urls`
(other schemes dropped). Paths: files, folders (their media, natural order), `.m3u` / `.m3u8`
(entries: paths relative to the list, `file://`, links with `#EXTINF` titles and lengths).
All audio and local → the music view (one song of the library = its album from there), else
the video queue (+ "In this folder" when it is one file). Flags: `--enqueue` (a second launch
appends instead of replacing: "Added …"), `--scene=<name>` (screenshots,
`scripts/player-scenes.md`), `--shot-width=` / `--shot-height=`, `--version` (JSON, exit 0:
`{"ok":true,"name","product","version"}` — the port adds `"toolkit"`). A second launch hands
its argv to the running window (Tauri single-instance; the port: `org.ewe.<id>` →
`org.ewe.App1.Activate(argv, cwd)`, libewe's protocol) and exits 0.

**MPRIS** (`org.mpris.MediaPlayer2.ewe-player`, mpris-server; `crates/player-core/src/mpris.rs`):
Identity "ewe Player", DesktopEntry "ewe-player", CanQuit/CanRaise/CanSetFullscreen, no
track list, URI schemes file/http/https, eleven MIME types; Player: Play/Pause/PlayPause/
Stop/Next/Previous/Seek/SetPosition (current track id only)/OpenUri, LoopStatus, Rate
(0.25–3), Shuffle, Volume (0–1.5), Metadata (`mpris:trackid` = `/org/ewe/player/track/<index:path
sanitised>`, title, artist, album, length, `xesam:url` as `file://…` or the link,
`mpris:artUrl` = `file://$XDG_CACHE_HOME/ewe-player/art/<md5 of path>.<ext>` or a link's
thumbnail, track number), Position extrapolated at most 1.5 s past the last report, Seeked
on seeks. Shaun reads `playerctl -p ewe-player metadata xesam:url`; the shell's media card
(`ewe.media/MprisPick.qml`) lists every player and ranks WebKit's own
`org.mpris.MediaPlayer2.org.webkit.*` duplicate (0.8.1 has two players for one playback)
below the app's — the port has no WebKit, so only ours is there. **Until the switch the
port's name is `org.mpris.MediaPlayer2.ewe-player-next`** (DesktopEntry `ewe-player-next`):
both apps can run side by side and the bus never sees two owners of one name.

**Idle inhibit**: `org.freedesktop.ScreenSaver.Inhibit("ewe Player", "Playing a video")` on
the session bus while a video plays (hypridle honours it: `ignore_dbus_inhibit = false`),
`UnInhibit` on pause and on exit.

**Files on disk**:

| what | where | port |
| --- | --- | --- |
| prefs + resume positions | WebKit localStorage `ewe.player.state` (`~/.local/share/ewe-player/localstorage/…`: `{mode, video:{volume, muted, fit, subSize, subPosition, panel, remainingTime, audioLanguage, subtitleLanguage}, music:{volume, repeat, shuffle, queue, index, view}, positions:{path:{position, duration, at}}}`) | the same JSON in `$XDG_STATE_HOME/<app id>/state.json` (libewe's app state; `ewe-player-next` until the switch); 0.8.1's store is imported ONCE at the first start with no state file (`src/import.rs`, below) |
| the music index | `$XDG_CACHE_HOME/ewe-player/music-index.json` (`{version: 1, tracks, playlists}`) — **Shaun reads it** | the same file, the same shape (not per app id) |
| album art for MPRIS | `$XDG_CACHE_HOME/ewe-player/art/<md5>.<ext>` | the same |
| recent media | `$XDG_DATA_HOME/recently-used.xbel`, application "ewe Player", exec `'ewe-player %u'`; the start screen lists our own entries (40, newest first, existing files) | the same entries |
| frames | `XDG_PICTURES_DIR/Screenshots/<stem> h-mm-ss.mmm.png` (ffmpeg) | the same |
| playlists | `.m3u` under `<music>/Playlists` | the same |
| window size | Tauri's (none remembered) | libewe's `window.json` in the state folder |

**Environment**: `EWE_MUSIC_DIR` (the music root), `EWE_PLAYER_YTDLP` (another yt-dlp; a
missing path = not installed), `EWE_PLAYER_LIBAV=0|1` (answer "is gst-libav there"), the
GStreamer plugin path variables (honoured by the gst-libav check), `EWE_APPS_TRACE=1` (start-up
marks). 0.8.1 also sets WebKit's media variables (`WPE_SHELL_MEDIA_DISK_CACHE_SIZE_*`,
`WEBKIT_GST_ENABLE_HLS/DASH_SUPPORT`) — the port has no WebKit. The port adds
`EWE_PLAYER_AUDIO=fake` (tests, shots, measurements: no sound) and `ICED_BACKEND`.

**Send to phone** (`feat/send-to-phone`, `f979da3`, unmerged in Tauri; ewe Files on libewe
has it): the app menu's "Send to <phone>" (one phone) or "Send to phone ›" (several) for the
video on screen (a local file; not a link, not in the music view), and the music queue
menu's for the song playing; `ewe-mobile --status` when a menu opens (cached), `ewe-mobile
--send <paths> --device <id>` off the UI thread; toasts "Sending to <name>…", "Sent to
<name>", "Could not send to <name>" (`crates/player-core/src/phone.rs`, a copy of Files').

**Other apps the player starts**: the error page's "Open with another app" (0.8.1:
`launch_with(null)` = the type's default app, which is usually ewe Player itself — the port
opens ewe Files' Open with card, `ewe-files-app --open-with=<path>`), "Open in ewe Browser"
(`ewe-browser <url>`, else `xdg-open`), "Open in mpv" (`mpv` on PATH only), "Save this
frame" → its toast's Open (the default app for the PNG), `yt-dlp -J` (links), `ffprobe`
(errors), `ffmpeg` (frames), `hyprctl` (the mini window floats: `hl.dsp.window.float`).

## Architecture (phase 3: one app, 2026-12-14)

Phase 3 (`int/player-phase2`) merged the three slices (`player/links` 0d84224, `player/panel`
0bb2bbd, `player/music` 0e422e8) into phase 1, put every libewe app of the workspace on one
libewe, moved the parts two slices had copied into one place each, and fixed what the review of
the merge found (below: "Phase 3: the review's fixes").

### The crates

```
crates/player-core   ewe-player-core: the Tauri Player's src-tauri back end moved as it was
                     (library, subs, playlist, folder, probe, shots, recents, userdirs, support,
                     links, inhibit), MPRIS without Tauri (mpris.rs: a callback for the bus's
                     calls, its own tokio runtime rt.rs), and the page's pure rules ported from
                     @ewe/shared: media.rs (player.ts: items, speeds, clock, next/previous,
                     natural order, sidecar names, saved positions), languages.rs (languages.ts;
                     an English-name table replaces Intl.DisplayNames), failure.rs (codecWords,
                     decodeFailureMessage, the "No picture" line), encodings.rs (text.ts'
                     TEXT_ENCODINGS), phone.rs (Send to phone, a copy of Files' services/phone.rs),
                     proc.rs (phase 3: spawn_detached — a thread reaps the child — and
                     run_with_timeout in a process group of its own, the group killed at the
                     limit). The Tauri Player re-exports the moved modules
                     (apps/player/src-tauri/src/lib.rs) and keeps its commands; its mpris.rs is
                     an adapter. Phase 3 changed the core for both builds: inhibit.rs is one
                     ordered task with one connection; links::open_in_browser runs ewe-web
                     first; yt-dlp runs with --ignore-config and its http_headers travel in
                     ResolvedLink.headers (not serialised); subs/playlist read at most 8 MB of a
                     regular file; folder::playable_file keeps FIFOs out of the queue.
apps/player-native   ewe-player-next (package + binary), App::ID "ewe-player-next" until the switch.
                     libewe from git at main 0fa4886 — since phase 3 the whole workspace's
                     (ewe Files too: the Viewer port's edit 460632b made identically) with the
                     root [patch.crates-io] iced_tiny_skia at the same rev; softbuffer patched to
                     libewe 0fa4886's ARGB8888 copy (harmless for opaque windows).
```

### The module map (`apps/player-native/src`)

```
main.rs          tiny-skia unless ICED_BACKEND is set; runtime::run::<Player>()
runtime.rs       libewe's app runtime, app-side, with a TRANSPARENT main window and a clear
                 background (libewe has no Settings::transparent: ask 1/2); since 0.9.0 it serves
                 iced's text clipboard from libewe's transfer worker and attaches / detaches the
                 window to it (drops, as ewe::app::run does). --version JSON, one
                 instance (org.ewe.<id>, org.ewe.App1.Activate — libewe's own protocol), the live
                 theme, the shortcut map, a focus scope, window.json remembered, and a count of
                 the key presses the window heard (presses(): libewe's take_spent is
                 crate-private — a bar menu closed by Esc notes the press, and the Esc shortcut
                 of the same press does nothing)
app.rs           Player (ewe::app::App): header (name — widget/shrink.rs gives way first —
                 Video | Music, Open files, ⋯), the app menu (Open files/folder/URL/playlist,
                 Send to phone, Rescan, About), the URL dialog, opening targets (expand():
                 folders, M3U, links — on a worker; all audio → the music view), --enqueue,
                 MPRIS commands (to the music view while it shows), fullscreen, the mini
                 window (480×300, hyprctl float like 0.8.1), prefs saved 400 ms after a
                 change, the idle inhibit (one ordered request each; window_closed waits up to
                 500 ms for the release), toasts, shortcuts, title() (the song in the music
                 view), --scene= / --shot= / --shot-width= / --shot-height=
state.rs         PlayerState = 0.8.1's ewe.player.state JSON, in $XDG_STATE_HOME/<id>/state.json
import.rs        0.8.1's `ewe.player.state` from WebKit's localStorage, once, read-only (rusqlite)
video/mod.rs     the video player's state and rules (VideoPlayer.tsx): load_current (a fresh
                 start per item, resume mark, sidecars read on a worker, recent files), the
                 session's events, auto-hide (2.5 s), OSD, the language rules (autoSubs /
                 autoAudio → playbin3 select-streams), the error page (ffprobe + failure words),
                 the "no picture" check (the sink rendered nothing 1.5 s into playing; a session
                 without a host says NO_HOST / NOT_WAYLAND instead), screenshots (ffmpeg, as
                 0.8.1), geometry() (Fit / Fill / Zoom 1.5× / quarter turns → the sink's
                 rectangle + videocrop)
video/links.rs   web links: resolved when current (the hour's cache, a media link as it is,
                 else the core's resolve on a worker: "Getting the video…"), every ask numbered
                 (Try again / the fresh ask drop the one they replace), playlist pages → queue
                 entries, title / thumbnail / length → queue + MPRIS, the one fresh ask of a
                 failed stream, the stall watchdog (20 s), a link whose source gave up before
                 anything loaded = the broken connection, Open in ewe Browser (the core's:
                 ewe-web → ewe-browser → xdg-open) / mpv; the "Getting the video…" block
video/session.rs playbin3 → waylandsink (the app's wl_display via GstContext, the host as its
                 window handle), audio to the default sink or a fakesink (EWE_PLAYER_AUDIO=fake),
                 scaletempo, videocrop (crop meta: dmabufs stay dmabufs), the text appsink, a
                 link's site headers on the HTTP source (source-setup: user-agent +
                 extra-headers; hlsdemux2/dashdemux2 take them from its http-headers event), a
                 control thread (state changes, seeks collapsed, rate, volume, select-streams;
                 at Stop the pipeline to NULL and only THEN the host goes), a bus thread
                 (position 4×/s while the bar shows, 1×/s otherwise, never while paused);
                 place() commits the host after every render rectangle (waylandsink's area
                 position is the host's pending state); events tagged with the session id
                 through one subscription; a FIFO / device is refused before filesrc sees it
video/host.rs    the wl_subsurface below the window (desync, empty input region, a black pixel
                 stretched with wp_viewporter) — the WHOLE window, the picture placed in the
                 stage's box inside it (Hyprland rounds every surface of a window)
video/view.rs    the stage (widget/area.rs: a hole that reports its box; transparent only over a
                 session WITH a host), cue, the ring / big play / "Getting the video…", OSD,
                 resume + no-picture pills, the error page, the top shade, the bar (seek +
                 transport + time + volume + speed + subtitles + audio + picture + playlist + ⋯
                 + fullscreen; tiers 560/470/370/300; the mini layout)
video/menus.rs   Speed, Subtitles (+ Preferred language, Load subtitles…, Subtitle encoding,
                 Size, Position), Encoding, Audio track (+ Preferred language), Fit/zoom/rotate,
                 ⋯ More — word for word
video/cues.rs    WebVTT → cues, Pango/VTT/ASS markup → text (+ italics), the cue at a position,
                 the next edge (the app wakes there, no clock)
music/           the music view (the music slice, below): mod (Music, Msg, update_music, the
                 gapless plan, MPRIS for music, keys, scenes), library (Catalog), engine
                 (playbin3, sound only, gapless with tokens), art (covers on workers, the MPRIS
                 art file), views (nav, head, grids, Songs, empty states), rows (virtual song
                 rows, Swap), now (album page, Now playing), bar (+ its range), queue,
                 playlists
playlist/        mod.rs (Msg, the queue's rules: play / remove / reorder / In this folder / Add
                 files… appends; `beside()` = the column, or the page under 530), view.rs (the
                 `.pl-*` look, the drop hint), row.rs (`.pl-row`: hover / focus fill, the × shown
                 only then, Enter / Delete / double click), drop.rs (drops from other apps:
                 `ewe::transfer::drops()` mapped to the hint and what to play — since 0.9.0; never
                 a data device of the app's own)
start.rs         the start screen: hero, Recent videos (thumbnail, resume bar, "Continue at" /
                 timeAgo), Recent songs (8); recents read on a worker each time it shows
pictures.rs      thumbnails (freedesktop cache, else ffmpegthumbnailer) and link pictures (curl) on
                 one worker, cut to cover (rounded by pixels.rs)
pixels.rs        round_corners: pictures cut round in their own pixels (tiny-skia ignores an
                 image's radius — ask 8): the start screen's thumbnails, link pictures, covers
widget/          area.rs (the hole), track.rs (seek bar with buffered ranges + hover time; the
                 volume slider, warning past 100 %; ratio_at shared with music's range),
                 glyph.rs (filled play / pause), ring.rs (0.8.1's one spinner: .vp-spinner =
                 .vp-getting-spin), grid.rs (auto-fill columns: the start screen, the music
                 grids), shrink.rs (the header's name gives way first)
style.rs         the looks no card has, from tokens (color-mix → scale_alpha); px() / weight()
services/mpris.rs  the MPRIS server's commands as a subscription
tests/           ui.rs (the window under ewe::test, 14), links.rs (27: links.test.ts + the
                 failure cases of player.test.ts, flows with a fake yt-dlp on loopback),
                 panel.rs (12: the panel, the start screen, drops, the 0.8.1 import), music.rs
                 (15, one ignored: MPRIS on a private bus); unit tests in state, cues, geometry,
                 session (the host outlives the pipeline; a FIFO refused), links, pictures, art
```

### The Message tree

```rust
Message::Started(state, places)   // init's worker read the prefs file (or imported 0.8.1's)
Message::Handles(display, surface) // window_opened asked winit: the session can start
Message::NoSurface                // the window is not Wayland's: sessions without a host
Message::Launch | Opened(Opened)  // argv / a second launch → expand() on a worker → the queue
Message::Mode | OpenFiles | OpenFolder | OpenPlaylist | Picked | FolderPicked
Message::UrlDialog | UrlText | UrlOpen | AppMenu | Rescan | About | Fullscreen | Mini
Message::Video(video::Msg)        // everything of the video view (session events, links)
Message::Music(music::Msg)        // everything of the music view (the engine's events too)
Message::Key(Key)                 // the video keys (ignored while a menu or the dialog is open)
Message::Mpris(MprisCommand) | Support | Toast | ToastDanger | OpenPath | SaveTick
Message::Phones | SendTo | Sent | Resized | Quit | Nothing
Message::Panel(playlist::Msg)     // Play | Remove | Reorder | AddSibling | AddFolder | AddFiles |
                                  // FilesPicked | Added | Close
Message::Start(start::Msg)        // Recents (read on a worker) | Open(path)
Message::Drop(playlist::drop::Event) // Hover(bool) | Dropped { paths, urls }
Message::Picture(key, Option<Handle>) // a thumbnail / link picture made on the worker
```

### Shared parts (phase 3, one copy each)

| part | what | used by |
| --- | --- | --- |
| `widget::ring::ring()` | 0.8.1's one spinner (`.vp-spinner` and `.vp-getting-spin` are the same ring: `control-xl`, `neutral-0` 25 % track, an `accent` quarter, a turn per 4 × `dur-slow`) | the stage while waiting / explaining (was libewe's xxl spinner), "Getting the video…" |
| `style::px`, `style::weight` | a line height in px; the sans face at a weight | every view (were `video::view`'s) |
| `pixels::round_corners` | a picture's corners cut round, smoothed | `pictures` (thumbnails, link pictures), `music::art` (covers) — two copies before |
| `widget::grid::columns` | `repeat(auto-fill, minmax(min(<min>, 100%), 1fr))` | the start screen, Albums / Artists / Playlists — two copies before |
| `widget::track::ratio_at` | where x falls along a bar | the seek bar, the volume slider, the music bar's range |
| `ewe_player_core::proc` | `spawn_detached` (reaped), `run_with_timeout` (process group) | yt-dlp, curl, ffmpeg frames, Open in ewe Browser / mpv, Open with |

Single-use, left where they are: `music::rows::Swap`, `music::bar::Range` (the music bar's own
look), `widget::shrink`, `playlist::row`.

### How to…

- **Never block the UI thread**: files, ffprobe, ffmpeg, yt-dlp, the prefs file →
  `ewe::desktop::blocking(..)`; GStreamer → the session's (or the music engine's) control
  thread; the bus → the core's runtime. A late answer carries what it was for (session id, item
  path, a timer's seq, a link ask's number, a song's token).
- **A timer** is one `Task` at its end (`video::after`), never a clock subscription.
- **A scene** (`scripts/player-scenes.md`): app-level in `Player::app_scene`, video ones in
  `Player::video_scene` (run when the first frame is in) / `scene_subs`, music ones in
  `Player::music_scene`.
- **A look**: a token class in style.rs; `cargo-ewe ewe lint apps/player-native/src` clean.
- **A program the player starts**: `ewe_player_core::proc` (never a bare `spawn()` — a zombie
  per click — nor an unlimited `output()` on a worker).
- **Measure**: `scripts/player-measure.sh <binary> <file>` (below).

## The video in a real compositor (nested Hyprland, 2026-12-13)

The run-ewe harness (`HS_HEADLESS=1 HS_PRIVATE_BUS=1`, `HS_EXTRA_LUA` = ewe's look from
`dotfiles/hypr/hyprland.lua`: rounding 10, rounding_power 2, border 2, gaps 4/8, shadow), the
app spawned with a sandboxed HOME on its own bus (`env -u DBUS_SESSION_BUS_ADDRESS HOME=…
dbus-run-session -- ewe-player-next …`, no sound), Hyprland 0.57.2 on the Intel GPU
(linux-dmabuf: VA frames to the compositor, `vah264dec`, first frame 400 ms warm):

| case | result |
| --- | --- |
| ewe's default look (tiled, rounding 10, border 2) | **works**: the picture under the transparent window, libewe's bar, title and cue over it |
| rounded corners | Hyprland rounds **every surface** of the window with the window's radius: a host the size of the stage had round corners under the header (the desktop showed through them) → the host now covers the whole window (fixed, `place_session`). waylandsink's own picture surface is rounded too where it is letterboxed (its corners inside the window get a 10 px radius) — cosmetic, Hyprland's doing; a `rounding = 0` rule would square the whole window, so left as it is (for the owner) |
| App blur (`blur` on, `active/inactive_opacity 0.85`, ewe-conf's `BLUR_ON_LUA`) | **works**: Hyprland draws the blur behind the whole window, not over the sub-surface; the picture at 85 % like every window. **No `no_blur` rule needed** |
| fullscreen — Hyprland's (Super+F) and the app's (F: header hidden) | **works** (no rounding in fullscreen) |
| floating, resized in steps (`hl.dsp.window.resize`) | **works**: the host and the picture follow; no lag seen in the shots (the host is desync; an atomic resize needs libewe's "committed" hook — ask 4) |
| output scale 1.5 | **works**: the UI drawn at 1.5×, the picture scaled by the compositor |
| Fill / Zoom 1.5× | **works** with VA: videocrop's crop meta, waylandsink crops with wp_viewport (no copy) |

Shots: the port's scratchpad `player-port/nest1/n1…n10`. Recipe: `driver.sh up` as above,
`driver.sh spawn "<wrapper> ewe-player-next <file> --scene=controls"`, `driver.sh shot`,
`driver.sh hc eval 'hl.config({ decoration = { blur = { enabled = true … } } })'`,
`hc dispatch 'hl.dsp.window.fullscreen({ mode = 0 })'`, `hc eval 'hl.monitor({ output =
"SHOT", …, scale = 1.5 })'`, `WAYLAND_DISPLAY=<nest> wtype f` for the app's keys.

**Phase 3 re-check** (2026-12-14, the merged release build, the same harness and look; shots in
the port's scratchpad `player-port/int/nest/`):

| case | result |
| --- | --- |
| the panel open (`--scene=playlist`), tiled 1900 × 1140 | **works**: the picture letterboxed in the middle of the stage (top and bottom bars equal give or take a pixel — phase 2's "40 px too high" is gone), the panel beside it, the cue over the bar |
| App blur (85 % opacity, blur on) | **works** as in phase 1 |
| Hyprland's fullscreen, then the app's (F) | **works**: the stage the whole output, the picture letterboxed, the header hidden in the app's |
| floating, resized to 900 × 560 | **works**: the host, the stage and the picture follow |
| output scale 1.5 | **works**: the UI at 1.5×, the picture placed in the scaled stage |
| Next / Previous six times in a row during the preroll (an `.m3u` of two) | **works**: 13 sessions, only the last came Ready, no protocol error, the app alive (review 1: the host now outlives its pipeline) |

Colours: the fixture's clips are BT.601 without colour tags; Hyprland (VA dmabufs) and
GStreamer's software path read untagged HD as BT.709 (green 211 where WebKit drew 255) — see
Known differences.

## libewe asks (deduplicated, phase 3)

The slices numbered theirs independently (the panel's 7–8 and the music slice's 7–9 collided);
one list:

1. **A transparent window**: `Settings::transparent` / `WindowSpec::transparent(true)` →
   `window::Settings.transparent` and the window's background left to the app (the runtime's
   `.style()` paints `surface-base` under every window today). `runtime.rs` is a copy of
   `app/mod.rs` only for this; with it the Player runs on `ewe::app::run` and gets drops
   (`transfer::attach`) and the spent-key rule back (ask 11).
2. **The softbuffer ARGB patch as a libewe dependency** (not a `[patch]` every app repeats),
   Argb only for a window that asks to be transparent.
3. **`ewe::video` — a video area**: what `widget/area.rs` + `video/host.rs` do — a widget that
   reserves a box and keeps a host sub-surface (below the window, desync, no input) at it,
   handing `{ display, surface }` to GStreamer; the host as big as the window (Hyprland rounds
   every surface); the host committed after the sink moves inside it (waylandsink's area
   position is the host's pending state — phase 3's letterbox bug); behind a `video` feature.
4. A **"committed" hook** per window (after iced's commit) so the host can go sync around a
   resize — and the window's opaque region (the window minus the stage).
5. **Shortcut letters by the key, not the layout**: libewe matches `Key::Character`, so on a
   Georgian layout F, M, J, L … do nothing (0.8.1's `comboKey` used the key's Latin letter).
6. `Text` classes take a `Role(Rgba)` but no per-theme closure; a `Text::custom(Fn(&Theme))`
   would let a faded token follow a theme switch without a rebuilt view (minor).
7. **Done in 0.9.0 (libewe #12, #13).** **Drops from other apps never reached a libewe window on Hyprland** (the panel slice; ewe
   Files too): Hyprland 0.57.2 offers a drag (and the selection) to the client's FIRST
   `wl_data_device` — iced's text clipboard's (smithay-clipboard) — so libewe's transfer
   worker and the Player's app-side copy (`playlist/drop.rs`) never see an enter. Proof:
   nested Hyprland with a virtual-pointer drag source (`player-port/panel/dnd-source`): kitty
   takes the drop, `ewe-files-app` 0.8.1 and `ewe-player-next` get nothing; the same drag in
   cage (wlroots offers it to every device) plays the file. **Being fixed in libewe**: branch
   `fix/hyprland-drops` (cff7f1f, not merged) serves iced's text clipboard from the transfer
   worker (a patched `third_party/clipboard_wayland`) and settles drops with no action — the
   Player's side of it is in the Phase 4 checklist.
8. **Images are not rounded by tiny-skia** (`Image::border_radius` is ignored): the start
   screen's thumbnails, link pictures and music covers are cut round in their own pixels on
   the worker (`pixels::round_corners`). A libewe `ImageSource` for "these bytes, cut to cover
   W×H, rounded R" (not only files) would serve thumbnails made elsewhere (the freedesktop
   cache, a link's picture, an embedded cover).
9. **A virtual list with a header that scrolls with it** (the album page and Now playing window
   their rows by hand from `on_scroll`).
10. **A row whose look follows the pointer** (number → play, a ✕ that shows): `music::rows::Swap`
    builds both states.
11. **`shortcuts::take_spent` public** (or ask 1): an app-side runtime cannot honour "the press
    that closed an overlay reaches no shortcut"; the Player counts key presses in its runtime
    and its bar menus note the press that closed them (phase 3's Esc-in-fullscreen fix).

## Known differences from 0.8.1 (final, phase 3)

Every slice's list and phase 1's, deduplicated; what phase 3 closed is gone from here
(the letterboxed picture 40 px high, the cue 16 px high in every layout, "the mini cue a
little higher", "the core's http_headers do not reach souphttpsrc").

**The look** (libewe's components and iced, accepted as in ewe Files' and Settings' ports):

- The header's segmented control, the menus, the tooltips, the scrollbars (a 4 px thumb), the
  search field (borderless; its words 6 px further left, a ✕ clears them) and the tabs below
  520 are libewe's — the newer design-system cards (key caps for "Ctrl+O", a check for the
  chosen item, narrower Video | Music).
- The controls and the title appear and hide at once (0.8.1 faded and slid them, 200 ms).
- Hyprland rounds the letterboxed picture's corners (every surface of a window gets the
  window's radius) — accepted (lead, phase 3); a `rounding = 0` rule would square the window.
- The resume bar under a thumbnail has square ends (iced clips to rectangles); the drop
  hint's edge is solid (iced has no dashed border).
- Reordering the queue is libewe's `reorderable` (the row lifts, the others make room; 0.8.1:
  the row at 40 % and an accent line); Alt+Up / Alt+Down move the focused row too.
- The playlist head's × is `accent-text` and every row icon `icon-md` (0.8.1's kit drew them
  so, whatever the CSS asked) — kept on purpose.
- The music nav's folder ends in "…" (0.8.1 cut it at the column's edge); the volume range is
  as wide as WebKit drew it (129 px, not the CSS's 120).
- Non-Latin titles (Georgian "მთები") draw in fontconfig's face, not WebKit's Noto pick.
- Subtitles: one cue box per line on `black 60%` like `::cue`; WebKit's VTT positioning
  (`line:` settings) is not read — bottom / raised / top come from the prefs. In a window
  under ~400 px a long cue wraps at the stage's width (WebKit wrapped it shorter).
- Untagged HD video (the test clips: BT.601 without colour tags) shows as BT.709 in the port —
  Hyprland reads the VA dmabufs that way and GStreamer's software path too (as mpv does);
  WebKit's GL path drew them as BT.601 (green 211 where 0.8.1 drew 255). Real HD video is
  BT.709 or says what it is.

**Behaviour — intended changes**:

- **"Add files…" in the playlist adds** the picked files at the end of the queue ("Added 2
  items"); 0.8.1's called Open files, which replaced the queue — the words say add (accepted,
  lead). One line to revert (`playlist::Msg::Added` → `play_videos(…, false, …)`).
- "Open with another app" opens ewe Files' Open with card (`ewe-files-app --open-with`;
  0.8.1 launched the type's default app — usually ewe Player itself). "About ewe Player" says
  "GStreamer, on libewe".
- "Open in ewe Browser" runs `ewe-web` first (decision 88), then `ewe-browser`, then
  `xdg-open` — in the core, so the Tauri Player does the same from its next build.
- A link plays with the site's `User-Agent` / `Referer` from yt-dlp (WebKit sent its own
  browser UA); yt-dlp runs with `--ignore-config` (both builds).
- "Getting the video…" belongs to the current link only; a link's answer lives with the window
  (Music and back plays it from the cache, one yt-dlp per link even when asked twice); one
  error explains a failure (no second ffprobe); GStreamer's HTTP source gives up after 15 s, so
  a server that never answers ends on "The connection broke while it was loading." in ~35 s
  (0.8.1 ~40 s; the 20 s watchdog stays for a start that stalls without an error).
- Music is gapless (0 ns between songs at the sink; 0.8.1 switched `<audio>` elements on
  `ended`). ReplayGain is not applied, as in 0.8.1.
- Song rows are not Tab stops (a focused row would take Space); a double click or the row's
  play button plays it, Enter in the search plays the results. The playlist row's × is no Tab
  stop either; Delete removes the focused row, Enter plays it.
- A song goes to Recent files when it starts (0.8.1 also on every resume after a pause).
  Music speaks to MPRIS only while the music view shows (0.8.1's view was unmounted in the
  video view: the same), and the art URL stays with the song across updates.
- Thumbnails are made by the app (the freedesktop cache, else ffmpegthumbnailer); a link's
  picture in the queue is fetched with curl (0.8.1: the page's `<img>`).
- Drops from other apps work on Hyprland and wlroots since 0.9.0 (libewe #12 and #13); a
  link dragged out of a browser plays as in 0.8.1.
- The mini window: Hyprland floats it (as 0.8.1); `set_level(AlwaysOnTop)` is not asked (it
  means nothing on Wayland).
- A window that is not a Wayland surface (X11) plays the sound with "No picture: ewe Player
  shows videos in a Wayland session only. Playing the sound only." (0.8.1 drew the video
  through WebKit anywhere). ewe is Wayland-only.
- A FIFO, socket or device named like media is not media (0.8.1's media server would have
  read it); a subtitle or playlist file is read up to 8 MB; `</c>` in a cue is kept (0.8.1
  escaped it) — core changes, both builds.
- The idle inhibit is one ordered connection, released before the window goes and on SIGTERM /
  SIGINT / SIGHUP (hypridle keeps a cookie until UnInhibit, whoever dies — review 2).
- GStreamer's error words (whole URIs, a link's tokens) reach the journal only with
  `EWE_PLAYER_DEBUG=1`.

## Open questions (for the lead / the owner)

1. ~~One `iced_tiny_skia` per workspace~~ — done in phase 3: the whole workspace on libewe
   `0fa4886` (ewe Files and the root patch moved; the Viewer port made the identical edit,
   `460632b`, so the two merge cleanly). ewe Files' tests pass on the newer renderer.
2. ~~Prefs at the switch~~ — decided (lead, 2026-12-13): imported once (`src/import.rs`): at the
   first start with no state file of its own the port reads 0.8.1's `ewe.player.state` from
   `$XDG_DATA_HOME/ewe-player/localstorage/tauri_localhost_0.localstorage` (WebKitGTK 4.1:
   `ItemTable`, the value UTF-16LE; newer WebKits' `storage/…/LocalStorage/localstorage.sqlite3`
   is looked at too), opened read-only (`SQLITE_OPEN_READ_ONLY`: never written, no journal),
   writes it as `state.json` and `imported.json` (found or not). A locked store is tried again
   next start. The port's own state file wins. Needs `sqlite` in the package's depends.
3. **"Open with another app"** opens ewe Files' Open with card (0.8.1 launched the default
   app, usually ewe Player again): keep? (the port's recommendation: keep)
4. ~~Hyprland rounds the letterboxed picture's corners~~ — accepted (lead, phase 3).
5. The core's phase-3 changes reach the **Tauri Player** too if it is released before the
   switch (ewe-web first, `--ignore-config`, the ordered inhibitor with its SIGTERM release,
   the 8 MB / regular-file reads, `</c>` kept, `thumbs::video_frame`'s time limit for ewe
   Files as well): all for the better; say so if a 0.8.x Tauri release must not carry them.
6. The inhibitor's signal handler ends the process with 128 + the signal after the release
   (SIGTERM / SIGINT / SIGHUP), installed only once a cookie was held: fine for a desktop app?

## Measured (phase 1, 2026-12-13)

`scripts/player-measure.sh <binary> <file> [secs] [warm-up]`: headless cage on the Intel GPU
(wlroots gles2, linux-dmabuf), a private runtime dir and bus, every audio sink ranked out,
HOME = the fixture; 4 s of warm-up (the bar has hidden), then 6 s: the process tree's CPU,
the UI (main) thread's, PSS at the end, cage's CPU, and the port's frames from its video
sink (`EWE_PLAYER_BENCH=1`). Release builds, back to back with the installed 0.8.1
(`/usr/bin/ewe-player`, ewe-player + WebKitWebProcess + WebKitNetworkProcess), the box at
load 5–10 (other agents building). Clips from `scripts/player-fixture.sh` (`bench/`, VA-encoded
testsrc2 + a tone).

| clip | build | CPU (one core) | UI thread | PSS | frames / dropped (6 s) |
| --- | --- | --- | --- | --- | --- |
| H.264 1080p60 | **port** | **4.0 / 4.7 %** | **0.5 / 0.3 %** | **77 MB** | 320, 360 / 0 |
| H.264 1080p60 | port, the bar up (clock 4×/s) | 4.8 % | 1.0 % | 77 MB | 361 / 0 |
| H.264 1080p60 | 0.8.1 (Tauri) | 16.2 / 13.9 % | 5.6 % | 307 / 318 MB | not readable |
| HEVC 2160p30 | **port** | **2.2 / 2.3 %** | **0.2 %** | **80 MB** | 183 / 0 |
| HEVC 2160p30 | port, the bar up | 3.0 % | 0.8 % | 80 MB | 180 / 0 |
| HEVC 2160p30 | 0.8.1 (Tauri) | 9.8 / 9.0 % | 2.8 % | 313 / 318 MB | not readable |

Decoders: `vah264dec` / `vah265dec` (VA), `avdec_aac`; the frames go to the compositor as
dmabufs (no copy). Start-up (`scripts/perf.sh`, pixman cage, PERF_MARK=first-frame, 5 runs):
`window` 126 ms, **first frame 446 ms** median (the first run, a cold GStreamer registry in a
fresh HOME: 1163 ms); 0.8.1 has no such mark (WebKit's page plays it).

Other checks: `scripts/test-player-mpris.sh` — MPRIS on a private bus: PlaybackStatus,
Metadata (`xesam:url` = `file:///v/A%20film.mkv`), length, Volume 1.2, the position
extrapolated, through playerctl; PlayPause / Seek / SetPosition / Raise come back as
commands (pass). One instance + `--enqueue` in cage on one bus: a second launch with
`--enqueue` adds "Ocean Waves.webm" ("Added Ocean Waves.webm", the first keeps playing),
`playerctl next` goes to it ("2 of 2"), a plain third launch replaces the queue.

Shots (`scripts/player-shots.sh`, `scripts/player-side.sh`): 21 scenes × 2 themes of the port
(`player-port/new/`), 30 side-by-side pairs with 0.8.1 (`player-port/side/`). Match (give or
take a pixel): controls, paused, subs (the Windows-1251 sidecar read right), subs-encoding,
m3u ("1 of 2"), error (title, words, button, the bar), mini, the bar tiers 560 / 470 / 370 /
300. The menus' scenes (subs-menu, audio-menu) show no menu in 0.8.1's shots (its menu closed
before the shot); the port's show them. start / playlist / music-* are phase 2 (placeholders).

## Measured (phase 3, 2026-12-14)

The merged release build (`7c8350e`, 18 473 320 bytes) back to back with the installed 0.8.1
(`/usr/bin/ewe-player`: ewe-player + WebKitWebProcess + WebKitNetworkProcess), each inside
its own headless cage (gles2, linux-dmabuf) with a fixture HOME and a private bus, every audio
sink ranked out (`scripts/player-measure.sh <binary> <file|--scene=…> 6 4`: 4 s warm-up, 6 s
measured). The box at load 10.4 → 7.6 (other agents building): numbers to compare with each
other, not with phase 1's quieter run.

| case | build | CPU (one core) | UI thread | PSS | frames / dropped (6 s) |
| --- | --- | --- | --- | --- | --- |
| H.264 1080p60 | **port** | **5.6 / 4.8 %** | **0.5 %** | **81 / 80 MB** | 317 / 17, 360 / 0 |
| H.264 1080p60 | port, the bar up | 6.8 % | 1.7 % | 75 MB | 358 / 4 |
| H.264 1080p60 | 0.8.1 | 21.6 / 20.0 % | 6.7 / 7.3 % | 326 / 325 MB | not readable |
| HEVC 2160p30 | **port** | **3.7 / 3.7 %** | **0.3 %** | **79 MB** | 183 / 0, 153 / 0 |
| HEVC 2160p30 | port, the bar up | 4.8 % | 1.5 % | 79 MB | 180 / 0 |
| HEVC 2160p30 | 0.8.1 | 10.5 / 9.9 % | 3.1 / 3.5 % | 335 / 335 MB | not readable |
| a song playing (`music-playing`) | **port** | **2.0 / 2.0 %** | 1.2 % | **43 / 46 MB** | — |
| a song playing | 0.8.1 | 5.5 / 4.3 % | 0.5 % | 288 / 286 MB | — |
| the library idle (`music-albums`) | **port** | **0.0 %** | 0.0 % | **38 / 35 MB** | — |
| the library idle | 0.8.1 | 0.2 / 1.2 % | 0.0 % | 267 / 270 MB | — |

The 1080p60 run with 17 late frames (and the 4K run with 153 frames in 6 s) fell in the
heaviest load of the evening; the second runs are clean. The music UI thread's 1.2 % is the bar's
clock and seek line (4× a second); 0.8.1's is in its WebProcess.

**First frame** (a silent copy of `scripts/perf.sh` — the script now passes
`EWE_PLAYER_AUDIO` / `GST_PLUGIN_FEATURE_RANK` through, it used to let the player find a real
sound card — pixman cage, fixture HOME, `PERF_MARK=first-frame`): `window` 153 ms, **first
frame 455 ms** median of 7 (the cold first run 617 ms) for the 720p clip, 504 ms for the
1080p60 clip; 0.8.1 has no such mark (WebKit's page plays it).

**Size**: the release binary 17.6 MiB (stripped, LTO, opt-level s with tiny-skia at 3; GStreamer
and libsqlite3 are the system's); 0.8.1's binary is 8.6 MiB plus WebKitGTK (libwebkit2gtk-4.1
91 MiB + libjavascriptcoregtk 38 MiB), which leaves the box once the Viewer leaves Tauri too.

**Parity** (`scripts/player-shots.sh` + the comparison in the port's scratchpad
`player-port/int/`: `report.md`, `side/`, `side-prev/`, `sheets/`): 23 reference scenes of
0.8.1, the 4 link scenes and the seeded start screen, both themes, each pair LOOKED at — all at
parity; the 14 port-only scenes (url, app-menu, more, fill, zoom, paused, drop, the 7 music
extras) unchanged against the slices that made them. Two regressions found and fixed in this
pass (the cue 16 px high in every layout; the narrow `--shot-width` scenes without a picture);
the zoom scene is garbled in pixman cage only (no linux-dmabuf), as it was in phase 1 — fine on
gles2 cage with VA and with software decoding, and in Hyprland.

Checks: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D
warnings`, `cargo test --workspace --locked` (the player: lib 26, links 27, music 14 + 1
ignored, panel 12, ui 14; the core 55 + the new inhibitor / proc / subs tests), `cargo-ewe ewe
lint apps/player-native/src` (40 files, no findings); the Tauri Player (`ewe-player`) builds on
the changed core.

## Phase 2: the split

Base: `feat/player-libewe` (the phase-1 commits). Each slice branches off it
(`player/<slice>`, its own worktree `.wt/player-<slice>`), touches only the files named, and
commits locally; the shared API (`Player`'s pub fns, `video::Msg`, `Message`, `style.rs`,
`state.rs`) changes only additively, anything else goes to the lead's merge.

| slice | files | what (0.8.1's spec) | scenes |
| --- | --- | --- | --- |
| **music** | `music.rs` → `music/` (mod, library, views, now, bar, queue, playlists), `state.rs` (MusicPrefs only), new tests `tests/music.rs` | `MusicView.tsx` + `music.css` + `audio.ts`: the library from `ewe_player_core::library` (index first, scan on a worker, `music-changed` → a subscription), Albums / Artists / Songs / Playlists / Queue, an album's page, Now playing, search, the bar (shuffle, repeat, volume), GStreamer playbin3 with no video sink, gapless (`about-to-finish`), ReplayGain (`rgvolume`), MPRIS for music (repeat/shuffle), the song's art through `cover_art_file`, the queue menu with Send to phone, playlists open/save (`.m3u` under `<music>/Playlists`), Rescan; the nav rail < 720, segmented < 520, the bar's transport alone < 420 | `music-albums`, `music-album`, `music-songs`, `music-now`, `music-playing`, `music-w720/520/420` |
| **links** | `video/links.rs` (new; `Player::use_link` moves there), `video/view.rs` (the "Getting the video…" block only), tests `tests/links.rs` | `VideoPlayer.tsx` links + errors: the hour-long cache (`LINK_TTL`), one fresh ask when a stream fails (googlevideo expiry), the stall watchdog (`STALL_MS` 20 s → "The connection broke"), playlist pages → queue entries, a link's title / thumbnail / length into the queue and MPRIS, `media_support` (gst-libav / yt-dlp / mpv) in every failure, "Open in mpv" / "Open in ewe Browser"; split video + audio URLs through two `urisourcebin`s is a later improvement | `getting` (new), `error-link` (new, `EWE_PLAYER_YTDLP=/nonexistent`) |
| **panel** | `playlist.rs` → `playlist/` (panel, rows, drag), `start.rs`, tests `tests/panel.rs` | `Playlist.tsx` (queue: libewe `reorderable` drag + Delete, "In this folder", Add folder / Add files, the page over the video < 530 px), `StartScreen.tsx` (Recent videos: freedesktop thumbnails + resume marks, Recent songs), the drop hint (with libewe ask 1), the header's ellipsis tiers | `playlist`, `start`, `drop` (new) |

Every slice: its scenes in both themes beside the references (`scripts/player-shots.sh`),
`cargo fmt`, `clippy -D warnings`, `cargo test --workspace`, `cargo-ewe ewe lint
apps/player-native/src`, and its rows of "Known differences" written down.

### The links slice (`player/links`, 2026-12-13)

`video/links.rs` (the module map above) and `tests/links.rs` (27: `links.test.ts` and the
failure cases of `player.test.ts` ported; the flows with a fake yt-dlp on a loopback server:
the hour's cache, one ask per link, the fresh ask of a failed stream, the stall watchdog, Try
again dropping the ask it replaces, playlist pages → queue entries, the error pages and their
buttons, mpv). Loopback, headless cage, Intel VA: an HLS master (`hlsdemux2`) and a DASH
`.mpd` (`dashdemux2`) play on the sub-surface (`vah264dec` + `avdec_aac`, first frame ~1.2 s),
a page through a fake yt-dlp plays with the site's title, an expired stream (404) is asked for
again once and plays, a server that never answers ends on "The connection broke…". Shots:
`player-port/links/` (`new/`, `ref-links/` = 0.8.1, `side/`, `e2e/`). Phase 3 added the site's
headers (`358b9f0`; on loopback every HLS request carried them).

### The panel slice (`player/panel`, 2026-12-14)

`playlist/`, `start.rs`, `pictures.rs`, `import.rs`, `widget/shrink.rs` (the module map above);
`tests/panel.rs` (12: the panel, play / remove / reorder, Enter / Delete, the page under 530,
recents + resume marks, the drop hint, the import from a fixture written by a real 0.8.1 run).
The start screen with resume marks is shot in a home at a FIXED path (positions are keyed by
absolute path): `player-port/panel/shoot-seeded.sh` (0.8.1's localStorage seeded, imported by
the port at its first start). Drops proven in cage, not on Hyprland (ask 7). Shots:
`player-port/panel/`.

### The music slice (`player/music`, 2026-12-14)

```
music/mod.rs       Music (the state) and Msg; Player::update_music: the library in (the index,
                   then the scan), requests (argv, Open files…, a second launch, a .m3u: a song
                   of the library = its album from there, others = Now playing, --enqueue
                   appends; they wait for the index), playList / toggle / next / previous /
                   seek / volume / shuffle / repeat / remove / clear, the gapless plan, the
                   engine's events, MPRIS for music (only while the music view shows), keys,
                   the music-* scenes, music_enter / music_leave (the Video | Music switch)
music/library.rs   Catalog: compareTracks order, albums, artists, the search's haystack, built on
                   the worker that read the index or ran the scan (the index file unchanged:
                   $XDG_CACHE_HOME/ewe-player/music-index.json, Shaun reads it); music.ts'
                   rules (formatDuration, plural, joinParts, hue, shuffled)
music/engine.rs    playbin3, sound only (flags audio+soft-volume), the default sink or a
                   fakesink (EWE_PLAYER_AUDIO=fake); a control thread (state, seeks collapsed,
                   volume, rate) and a bus thread (the position 4×/s while playing); gapless:
                   the app plans the next two songs with stable tokens, about-to-finish hands
                   playbin3 the first at once, each STREAM_START comes back in order as
                   Started(token); a token handed over is never handed over twice
music/art.rs       covers: the embedded picture or a cover.jpg beside the song, decoded on
                   workers at twice the size drawn and cut round in their own pixels (tiny-skia
                   ignores an image's radius); asked for by the views through a channel and a
                   subscription (Files' thumbnails' way), kept by what was drawn last, 48 MB
                   beyond that; the gradient in the album's hue without one; the MPRIS art file
                   ($XDG_CACHE_HOME/ewe-player/art/<md5 of the path>.<ext>, cover_art_file's)
music/views.rs     the page: nav (column 216 / rail 56 / tabs), head (back, title, search, ⋯),
                   Albums and Artists as grids, Songs and search results, the empty states
music/rows.rs      song rows (built only where they are in view: the offset from the
                   scrollable's on_scroll) and Swap, the row that shows its hover state
                   (number → play, the queue's ✕) and plays on a double click
music/now.rs       an album's page, Now playing (the hero over the songs)
music/bar.rs       the bar (the song, the transport, the volume) and its range
music/queue.rs     the Queue page and the ⋯ menu (with Send to phone)
music/playlists.rs the Playlists page; saving the queue (the portal's save dialog)
```

**The seams it uses in `app.rs`** (the one registration): `Message::Music(music::Msg)` and its
update arm; `opened` → `music.request(..)` is a task now, `music_enter` / `music_leave` around
the mode change (also in `Message::Mode`); `Started` → `music.start()` (the index, then the
scan, as 0.8.1 read the library at start); `on_key` → `music_key` on the music page; `on_mpris`
→ `music_mpris` (repeat and shuffle too); `subscription` always has `music.subscription()`
(engine events + cover wants); two shortcuts, `Ctrl+F` and `/` (the search); `title()` = the
song (`document.title` in 0.8.1). `tests/ui.rs`: the phase-1 test that read `music.queue` right
after `Opened` now reads `music.waiting()` (a request waits for the library). `Cargo.toml`:
`image` (already built for the core and libewe) and, for the tests, `lofty`.

**Scenes** (`scripts/player-shots.sh`, both themes, beside 0.8.1's in the port's scratchpad
`player-port/music/side/`): `music-albums`, `music-album`, `music-songs`, `music-now`,
`music-playing`, `music-w720`, `music-w520`, `music-w420` — match (give or take a pixel; the
times differ by the second the shot fell on). The port's own: `music-artists`, `music-artist`,
`music-queue`, `music-playlists`, `music-search`, `music-menu` (`player-port/music/extra/`).

**Gapless**, measured (`tests/music.rs`, fake sink, three WAVs of 2 + 1.5 + 1.2 s): the three play
in 4.7 s from the first start to the last end, no Ended between them, each song's clock its own,
and the largest hole between two buffers at the sink is **0 ns** (running time). 0.8.1 switched
`<audio>` elements on `ended` (a gap of a few tens of ms).

**Tests** (`tests/music.rs`, 15): the engine (gapless; pause, seek, a broken file's error), the
scan of a generated library (ID3 tags, a `cover.png` beside the songs and a picture inside one,
the index's shape, the incremental rescan, covers decoded and rounded, the art file written
once), the pages (words, counts, the album's line, Artists' lines, Queue / Playlists empties,
the empty library), search (every word; Enter plays the results; Esc), the narrow tiers, the
plan (next two, tokens kept, late events dropped, repeat off / all / one), next / previous /
shuffle / remove, requests (album, Now playing, --enqueue, waiting for the library), the queue
restored paused + keys + MPRIS commands, a playlist saved and read back, a failed song (the
bar's line, the toast), 50 000 songs (only the rows and tiles in view are built), and MPRIS on a
private bus (`dbus-run-session -- env EWE_TEST_PRIVATE_BUS=1 cargo test -p ewe-player-next
--test music -- --ignored`: title, artist, album, url, artUrl, length, loop, shuffle, volume).

**Measured** (`scripts/player-measure.sh <binary> --scene=<scene> 6 4`, release, headless cage,
back to back with the Tauri 0.8.1 build, the box at load ~9): a song playing (`music-playing`)
**51 MB PSS, 3.2–3.3 % of a core** (the UI thread 2.2 %: the bar's clock and seek line 4× a
second) vs 0.8.1's 283 MB, 4.6–5.0 %; the library idle (`music-albums`) **40 MB, 0 %** vs 262 MB,
0.2 %. 50 000 songs (`tests/music.rs`, debug): the catalog built in 210 ms on a worker, a search
12 ms, the album grid's view 14 ms (only the rows in view are built).

The music slice's known differences and libewe asks are in the final lists above (asks 8–10).

## Phase 3: the merge, the shared parts, the review's fixes (2026-12-14)

Branch `int/player-phase2` (worktree `.wt/player-int`), from phase 1 (`51c9aea`):

| commit | what |
| --- | --- |
| `4794e2e`, `a34fba9`, `08bd8af` | the three slices merged (`--no-ff`); conflicts kept every slice: the music engine's subscription always on beside drops / recents / pictures, one `image` dependency, the module map, the shots script's scenes |
| `ab9877f` | the whole workspace on libewe `0fa4886` (ewe Files + the `iced_tiny_skia` patch) — the Viewer port's edit (`460632b`) made identically |
| `a0c12ae` | the letterboxed picture where the render rectangle says (panel open: 40 px high) — the host committed after every render rectangle (review 3 found the same) |
| `358b9f0` | a link's site headers (yt-dlp's `http_headers`: User-Agent, Referer) on playbin3's HTTP source in `source-setup` — on loopback the HLS master, variant and every segment carried them; `links::open_in_browser` in the core: ewe-web → ewe-browser → xdg-open (both builds) |
| `be4ba8b` | the shared parts (Architecture, above) |
| `1d73372` | review 1: the host sub-surface outlives the pipeline (handed to the control thread with `Stop`, dropped after `set_state(Null)`) |
| `4e34814` | review 2: one ordered inhibitor with one connection; the close waits for the release; SIGTERM / SIGINT / SIGHUP release it; tests over a zbus socket pair |
| `fd82c13` | review 4: a session without a host paints the stage black; a window that is not Wayland's plays the sound and says so |
| `76821d9` | reviews 5 + 6: linear cue escaping, 8 MB regular-file reads for subtitles and playlists, FIFOs / devices kept from filesrc |
| `c56aa46` | review 7: `proc.rs` (reaped children, process-group time limits: yt-dlp's deno dies with it), `--ignore-config`, ffmpeg frames limited, `thumbs::video_frame` limited (ewe Files too), GStreamer's words in the journal only with `EWE_PLAYER_DEBUG`, the Esc that closed a bar menu no longer leaves fullscreen |
| `7c8350e` | parity: the cue where 0.8.1's sits (16 px high in every layout before); `--shot-width` keeps the stage a hole (the narrow scenes showed no picture) |

## Phase 4: the switch — checklist

The merged app is `ewe-player-next` beside the Tauri `ewe-player` in the same package. The
switch makes it `ewe-player` with the same contracts (the inventory above) — only when the
owner says. Settings' "Phase 4" (`ewe-settings/docs/SETTINGS-LIBEWE.md`) and Komble's are the
model. In order:

**Before**

1. The owner's go. Tag the last Tauri commit of the Player **`player-tauri-final`** (the 0.8.1
   references and `scripts/player-shots.sh`' reference runs are regenerated from it).
2. **libewe with the Hyprland drops fix** (ask 7; branch `fix/hyprland-drops`, cff7f1f, once
   merged): move the workspace's libewe rev to it (`apps/player-native`, `apps/files` — both
   lines each — the root `[patch.crates-io] iced_tiny_skia`, `softbuffer`), and add
   `[patch.crates-io] clipboard_wayland = { git = "https://github.com/prj786/libewe", rev =
   "<rev>" }`; in the Player: the copied `runtime.rs` calls `ewe::transfer::serve_text_clipboard()`
   first thing, and `playlist/drop.rs`'s own `wl_data_device` goes — `ewe::transfer::drops()`
   instead (else Hyprland gives the drags to libewe's device and the Player's sees nothing,
   the same way). Prove a drop from ewe Files and from kitty in the nested Hyprland.
3. A real pass on a throwaway VM (`ewe-os/run-iso.sh`), never the dev box: a 1080p and a 4K
   file on the VM's GPU (or software), subtitles, audio tracks, links through the real yt-dlp
   (YouTube, Twitch, a news page), the music library of a real folder, MPRIS from the shell's
   media card and `playerctl`, the idle inhibit against hypridle (the screen must not dim while
   a video plays, and must again after a quit), the callers below. Fix on `player/vm-fixes`.
4. The owner's calls still open (above): Open with another app.

**The names**

- `apps/player-native/Cargo.toml`: package and `[[bin]]` `ewe-player-next` → `ewe-player` (the
  lib stays `ewe_player_native`); `app.rs` `ID` `"ewe-player-next"` → `"ewe-player"` — the
  Wayland app id = `StartupWMClass=ewe-player`, the single-instance bus name
  (`org.ewe.ewe_player`, `runtime::bus_name`), the journal tag, the state folder.
- **MPRIS**: the bus name back to `org.mpris.MediaPlayer2.ewe-player` and `DesktopEntry`
  `ewe-player` (the `-next` names were only so both apps could run at once); Shaun's
  `playerctl -p ewe-player` and the shell's media card (`ewe.media/MprisPick.qml`) find it
  again. The `org.webkit.*` duplicate is gone with WebKit: MprisPick's skip rule may stay.
- **The state file**: `$XDG_STATE_HOME/ewe-player-next/state.json` (dev boxes only) →
  `$XDG_STATE_HOME/ewe-player/state.json`; users have none yet — at the first start the import
  reads 0.8.1's localStorage (`$XDG_DATA_HOME/ewe-player/localstorage/…`, read-only) and writes
  `state.json` + `imported.json` there. The music index (`$XDG_CACHE_HOME/ewe-player/
  music-index.json`, **Shaun reads it**) and the art cache never moved: same paths, same shape.
- `scripts/player-*.sh` usage lines, `scripts/player-scenes.md`, this file's recipes:
  `ewe-player-next` → `ewe-player`; `scripts/test-player-mpris.sh` reads the real name.

**The package** (`PKGBUILD`)

- `build()`: `cargo build --release --locked -p ewe-files-app -p ewe-player` — no Tauri CLI for
  the Player (the Viewer keeps it until its own switch: then `npx … install` and the Tauri loop
  go entirely).
- `package()`: `target/release/ewe-player` as before (the loop installs it with its desktop
  entry and icons — unchanged files).
- `depends`: add **`sqlite`** (rusqlite links the system libsqlite3: the one-time import) and
  **`gst-plugins-bad-libs`** (on Arch it holds **waylandsink** and `libgstwayland-1.0`, which
  the Player links for waylandsink's display context — today it only comes in through
  `gst-plugins-bad`); keep `gstreamer`, `gst-plugins-base-libs` (playbin3, appsink),
  `gst-plugins-base`, `gst-plugins-good` (souphttpsrc, hlsdemux2/dashdemux2 = adaptivedemux2,
  videocrop, scaletempo = audiofx), `gst-plugins-bad`, `gst-plugins-ugly`, `gst-libav`,
  `gst-plugin-va` (the VA decoders), `wayland`, `libxkbcommon`, `yt-dlp`, `ffmpegthumbnailer`;
  `ffmpeg` (frames, ffprobe) comes with them, `curl` (link pictures, the content-type probe)
  with base. **`webkit2gtk-4.1` and `gtk3` stay until the Viewer also leaves Tauri** (then
  drop both).
- `makedepends`: unchanged while the Viewer builds through pnpm; then `rust cargo git` only.
- The release workflow: the Arch container's `pacman -S` list gains `sqlite` if it is not there
  (`gst-plugins-bad-libs` comes with `gst-plugins-bad`); the asset name stays.

**CI** (`.github/workflows/ci.yml`): the apt list gains `libgstreamer-plugins-bad1.0-dev`
(libgstwayland for the link) and `libsqlite3-dev`; the player's tests need GStreamer's
`videotestsrc`/`fakesink` (`gstreamer1.0-plugins-base`) and use no display, no bus (the
inhibitor's tests run over a zbus socket pair); `scripts/test-player-mpris.sh` like
`test-phones.sh`. The token lint (`cargo ewe lint apps/player-native/src`).

**What goes, what stays**

- Goes: `apps/player/` (the Tauri app, its `src-tauri` and the Solid page) and its member line
  in the root `Cargo.toml`, the pnpm workspace entry, `packages/shared`/`packages/ui` code only
  the Player used (the Viewer still uses most of it); the WebKit media variables
  (`webkit_media_env`).
- Stays: `crates/player-core` (the back end; the Tauri re-exports go with `apps/player`),
  `apps/player-native` (or renamed `apps/player` once the Tauri folder is gone — the owner's
  taste; ewe Files kept `apps/files`),
  `scripts/player-*`, `packaging/ewe-player.desktop` (unchanged: `Exec=ewe-player %U`,
  `StartupWMClass=ewe-player`, the MimeType list).

**The callers: nothing changes for them** — same `/usr/bin/ewe-player`, desktop entry, app id,
argv (files, folders, `.m3u`, URLs, `--enqueue`), one instance with argument hand-over, the
music index, the recent-files entries (`'ewe-player %u'`). Check each on the VM:
- ewe Browser (Electron) "Play in ewe Player" and downloads (`$EWE_PLAYER_BIN` / `ewe-player
  <url>`); ewe Web has no such item yet (decision 88: when it gets one, `ewe-player <url>`).
- Shaun: `ewe-player <file>`, `<up to 200 songs>`, `<url>` through the shell's `app` action
  (`plugins/ewe.companion/Service.qml:268`), `playerctl -p ewe-player metadata xesam:url`, the
  music index.
- ewe Files: Open / Open with → `ewe-player.desktop`; the Player's "Open with another app" →
  `ewe-files-app --open-with=<path>`.
- ewe-setup / the installer's MIME defaults, ewe's post-check (`command -v ewe-player`), the
  warm-up (`/usr/bin/ewe-player`).

**Vault** (same change): `03-Components` (ewe Player: native on libewe, the numbers above),
`01-Overview/Roadmap and Status.md` + `Version Ledger.md` (ewe-apps' version), the Decision
Index for the intended changes under Known differences (Add files… appends, Open with →
ewe Files' card, ewe-web first, the site headers, gapless), `Troubleshooting Knowledge.md`
(waylandsink's area needs the host's commit; Hyprland rounds every surface; one data device
per client on Hyprland), `ewe-facts.json` (ewe-player's toolkit); `vault-check.sh` green.

## Status

- 2026-12-13: plan written; worktree `.wt/player-libewe` (`feat/player-libewe` from main `5971cb2`).
- 2026-12-13: **phase 0** — the contract inventory (above); reference shots of 0.8.1 (the Tauri
  build of this tree, `tauri build --no-bundle`): 22 scenes × 2 themes = 44 shots in the port's
  scratchpad `player-port/ref/` (`scripts/player-shots.sh`, `scripts/player-scenes.md`, the
  fixture home from `scripts/player-fixture.sh`); the back end moved to `ewe-player-core`, the
  Tauri Player builds on it.
- 2026-12-13: **phase 1** — `apps/player-native` (`ewe-player-next`): the window, Video | Music,
  the video player on a sub-surface (controls, seek with buffered ranges + hover time, ±10 s,
  frame step, speed, volume 0–150 %, subtitles from sidecars in any encoding and from the
  file, audio tracks by language, Fit / Fill / Zoom / rotate, fullscreen, mini, screenshot,
  resume, the failure page), opening files / folders / M3U / links, one instance +
  `--enqueue`, MPRIS, the idle inhibit, `--version`, the scenes; proven in a nested Hyprland
  with ewe's look (above). The music view, the playlist panel, the start screen's recents and
  the links' caching are phase 2.
- 2026-12-14: **phase 2, the panel slice** (`player/panel`): the playlist panel (queue with drag
  to reorder, play, remove, Add files… / Add the whole folder, In this folder, the page under
  530), the start screen's recents with thumbnails and resume marks, the header's ellipsis, drops
  from other apps (works on wlroots; Hyprland: libewe ask 7), 0.8.1's prefs imported once. Shots
  beside 0.8.1 (both themes): `playlist`, `playlist-w500`, the start screen with a resume mark
  imported from a seeded 0.8.1 localStorage — at parity give or take a pixel (the port's
  scratchpad `player-port/panel/`); differences above.
- 2026-12-14: **phase 2, the links and music slices** (`player/links`, `player/music`): web links
  end to end (cache, fresh ask, watchdog, playlist pages, errors), the music view (library,
  five pages, Now playing, the bar, gapless GStreamer, MPRIS for music).
- 2026-12-14: **phase 3** (`int/player-phase2`, `.wt/player-int`): the slices merged
  (`08bd8af`), one libewe (`0fa4886`) for the workspace, the letterbox placement fixed, the
  shared parts, the site's headers on the HTTP source, ewe-web first, the review's seven fixes
  (`1d73372` … `c56aa46`), the cue at 0.8.1's height; every scene at parity in both themes
  (`player-port/int/report.md`), measured (above), re-checked in a nested Hyprland. Next: the
  owner's go for phase 4 (the checklist above).
