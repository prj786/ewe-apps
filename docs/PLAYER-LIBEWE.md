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

## Architecture (phase 1, 2026-12-13)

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
                     TEXT_ENCODINGS), phone.rs (Send to phone, a copy of Files' services/phone.rs).
                     The Tauri Player re-exports the moved modules (apps/player/src-tauri/src/lib.rs)
                     and keeps its commands; its mpris.rs is an adapter.
apps/player-native   ewe-player-next (package + binary), App::ID "ewe-player-next" until the switch.
                     libewe from git at main 0fa4886; the workspace's [patch.crates-io]
                     iced_tiny_skia stays at Files' 9fc1fe4 (one patch per workspace: bumping it
                     changes Files' renderer — the lead's call at the merge), softbuffer is
                     patched to libewe 0fa4886's ARGB8888 copy (harmless for opaque windows).
```

### The module map (`apps/player-native/src`)

```
main.rs          tiny-skia unless ICED_BACKEND is set; runtime::run::<Player>()
runtime.rs       libewe's app runtime, app-side, with a TRANSPARENT main window and a clear
                 background (libewe has no Settings::transparent: ask 1/2). --version JSON, one
                 instance (org.ewe.<id>, org.ewe.App1.Activate — libewe's own protocol), the live
                 theme, the shortcut map, a focus scope, window.json remembered. Missing because
                 libewe keeps them crate-private: drops from other apps (transfer::attach), the
                 "a key that closed a menu reaches no shortcut" flag (the player's keys check
                 its menus and dialog instead)
app.rs           Player (ewe::app::App): header (name, Video | Music, Open files, ⋯), the app
                 menu (Open files/folder/URL/playlist, Send to phone, Rescan, About), the URL
                 dialog, opening targets (expand(): folders, M3U, links — on a worker; all audio →
                 the music view), --enqueue, MPRIS commands, fullscreen (window mode), the mini
                 window (480×300, hyprctl float like 0.8.1), prefs saved 400 ms after a change,
                 toasts, shortcuts, --scene= / --shot= / --shot-width= / --shot-height=
state.rs         PlayerState = 0.8.1's ewe.player.state JSON, in $XDG_STATE_HOME/<id>/state.json
video/mod.rs     the video player's state and rules (VideoPlayer.tsx): load_current (a fresh
                 start per item, resume mark, sidecars read on a worker, recent files), the
                 session's events, auto-hide (2.5 s), OSD, the language rules (autoSubs /
                 autoAudio → playbin3 select-streams), the error page (ffprobe + failure words),
                 the "no picture" check (the sink rendered nothing 1.5 s into playing),
                 screenshots (ffmpeg, as 0.8.1), geometry() (Fit / Fill / Zoom 1.5× / quarter
                 turns → the sink's rectangle + videocrop)
video/links.rs   web links (phase 2): resolved when current (the hour's cache, a media link as
                 it is, else the core's resolve on a worker: "Getting the video…"), every ask
                 numbered (Try again / the fresh ask drop the one they replace), playlist pages →
                 queue entries, title / thumbnail / length → queue + MPRIS, the one fresh ask of
                 a failed stream, the stall watchdog (20 s), a link whose source gave up before
                 anything loaded = the broken connection, Open in ewe Browser (ewe-web →
                 ewe-browser → xdg-open) / mpv; the "Getting the video…" block and its ring
video/session.rs playbin3 → waylandsink (the app's wl_display via GstContext, the host as its
                 window handle), audio to the default sink or a fakesink (EWE_PLAYER_AUDIO=fake),
                 scaletempo, videocrop (crop meta: dmabufs stay dmabufs), the text appsink, a
                 control thread (state changes, seeks collapsed, rate, volume, select-streams),
                 a bus thread (position 4×/s while the bar shows, 1×/s otherwise, never while
                 paused); events tagged with the session id through one subscription
video/host.rs    the wl_subsurface below the window (desync, empty input region, a black pixel
                 stretched with wp_viewporter) — the WHOLE window, the picture placed in the
                 stage's box inside it (Hyprland rounds every surface of a window)
video/view.rs    the stage (widget/area.rs: a hole that reports its box), cue, spinner / big
                 play / "Getting the video…", OSD, resume + no-picture pills, the error page, the
                 top shade, the bar (seek + transport + time + volume + speed + subtitles + audio
                 + picture + playlist + ⋯ + fullscreen; tiers 560/470/370/300; the mini layout)
video/menus.rs   Speed, Subtitles (+ Preferred language, Load subtitles…, Subtitle encoding,
                 Size, Position), Encoding, Audio track (+ Preferred language), Fit/zoom/rotate,
                 ⋯ More — word for word
video/cues.rs    WebVTT → cues, Pango/VTT/ASS markup → text (+ italics), the cue at a position,
                 the next edge (the app wakes there, no clock)
widget/          area.rs (the hole), track.rs (seek bar with buffered ranges + hover time;
                 the volume slider, warning past 100 %), glyph.rs (filled play / pause)
style.rs         the looks no card has, from tokens (color-mix → scale_alpha)
services/mpris.rs  the MPRIS server's commands as a subscription
music/            the music view (phase 2, below: "The music slice")
playlist/        the panel slice: mod.rs (Msg, the queue's rules: play / remove / reorder / In this
                 folder / Add files… appends; `beside()` = the column, or the page under 530),
                 view.rs (the `.pl-*` look, the drop hint), row.rs (`.pl-row`: hover / focus fill,
                 the × shown only then, Enter / Delete / double click), drop.rs (drops from other
                 apps: an app-side wl_data_device on the app's connection — libewe ask 7)
start.rs         the start screen: hero, Recent videos (thumbnail, resume bar, "Continue at" /
                 timeAgo), Recent songs (8); recents read on a worker each time it shows
pictures.rs      thumbnails (freedesktop cache, else ffmpegthumbnailer) and link pictures (curl) on
                 one worker, cut to cover and rounded in their own pixels (tiny-skia rounds no image)
import.rs        0.8.1's `ewe.player.state` from WebKit's localStorage, once, read-only (rusqlite)
widget/shrink.rs the header's name gives way first (`flex: 0 1 auto`: an ellipsis, then the mark)
tests/ui.rs      the window under ewe::test (12 tests); unit tests in state, cues, geometry
tests/panel.rs   the panel slice (12): the panel, play/remove/reorder, Enter/Delete, the page under
                 530, recents + resume marks, the drop hint, the import from a 0.8.1 fixture
                 (`tests/fixtures/ewe-player-0.8.1.localstorage`, written by a real 0.8.1 run)
```

### The Message tree

```rust
Message::Started(state, places)   // init's worker read the prefs file → the launch applies
Message::Handles(display, surface) // window_opened asked winit: the session can start
Message::Launch | Opened(Opened)  // argv / a second launch → expand() on a worker → the queue
Message::Mode | OpenFiles | OpenFolder | OpenPlaylist | Picked | FolderPicked
Message::UrlDialog | UrlText | UrlOpen | AppMenu | Rescan | About | Fullscreen | Mini
Message::Video(video::Msg)        // everything of the video view (session events included)
Message::Key(Key)                 // the video keys (ignored while a menu or the dialog is open)
Message::Mpris(MprisCommand) | Support | Toast | ToastDanger | OpenPath | SaveTick
Message::Phones | SendTo | Sent | Resized | Quit | Nothing
Message::Panel(playlist::Msg)     // Play | Remove | Reorder | AddSibling | AddFolder | AddFiles |
                                  // FilesPicked | Added | Close
Message::Start(start::Msg)        // Recents (read on a worker) | Open(path)
Message::Drop(playlist::drop::Event) // Hover(bool) | Dropped { paths, urls }
Message::Picture(key, Option<Handle>) // a thumbnail / link picture made on the worker
```

### How to…

- **Never block the UI thread**: files, ffprobe, ffmpeg, yt-dlp, the prefs file →
  `ewe::desktop::blocking(..)`; GStreamer → the session's control thread; the bus → the core's
  runtime. A late answer carries what it was for (session id, item path, a timer's seq).
- **A timer** is one `Task` at its end (`video::after`), never a clock subscription.
- **A scene** (`scripts/player-scenes.md`): app-level in `Player::app_scene`, video ones in
  `Player::video_scene` (run when the first frame is in) / `scene_subs`.
- **A look**: a token class in style.rs; `cargo-ewe ewe lint apps/player-native/src` clean.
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

## libewe asks (from this port)

1. **A transparent window**: `Settings::transparent` / `WindowSpec::transparent(true)` →
   `window::Settings.transparent` and the window's background left to the app (the runtime's
   `.style()` paints `surface-base` under every window today). `runtime.rs` is a copy of
   `app/mod.rs` only for this; with it the Player runs on `ewe::app::run` and gets drops
   (`transfer::attach`) and the spent-key rule back.
2. **The softbuffer ARGB patch as a libewe dependency** (not a `[patch]` every app repeats),
   Argb only for a window that asks to be transparent.
3. **`ewe::video` — a video area**: what `widget/area.rs` + `video/host.rs` do — a widget that
   reserves a box and keeps a host sub-surface (below the window, desync, no input) at it,
   handing `{ display, surface }` to GStreamer; the host as big as the window (Hyprland rounds
   every surface); behind a `video` feature.
4. A **"committed" hook** per window (after iced's commit) so the host can go sync around a
   resize — and the window's opaque region (the window minus the stage).
5. **Shortcut letters by the key, not the layout**: libewe matches `Key::Character`, so on a
   Georgian layout F, M, J, L … do nothing (0.8.1's `comboKey` used the key's Latin letter).
6. `Text` classes take a `Role(Rgba)` but no per-theme closure; a `Text::custom(Fn(&Theme))`
   would let a faded token follow a theme switch without a rebuilt view (views are rebuilt
   anyway; minor).
7. **Drops from other apps never reach a libewe window on Hyprland** (the panel slice,
   2026-12-14; ewe Files too). Hyprland 0.57.2 offers a drag to ONE `wl_data_device` per
   client — evidently the first one, which is iced's text clipboard's (smithay-clipboard,
   connected when the window opens); libewe's transfer worker (and the Player's app-side copy,
   `playlist/drop.rs`) create theirs after it and never see an enter. Proof, nested Hyprland
   with a virtual-pointer drag source (`text/uri-list`; the port's scratchpad
   `player-port/panel/dnd-source`): kitty takes the drop; `ewe-files-app` 0.8.1 and
   `ewe-player-next` get nothing (no `enter`, the source sees no target). The same drag in
   headless cage (wlroots offers a drag to every device of the client) reaches the player: "Drop
   to play", the uri-list read, the file plays. What is needed: one data device per client —
   libewe serving iced's text clipboard from the transfer worker (window_clipboard /
   smithay-clipboard patched out on Wayland, as iced_tiny_skia is patched), or the worker's
   device created before the window's clipboard connects; or Hyprland offering a drag to every
   device of the client (wlroots' behaviour; an upstream fix or ewe's patched Hyprland). With
   ask 1 the Player drops its copy and takes `transfer::drops()`.
8. **Images are not rounded by tiny-skia** (`Image::border_radius` is ignored): the start
   screen's thumbnails are cut and rounded in their own pixels on the worker
   (`pictures::cover`, as libewe's `ImageSource::cover` does). A libewe `ImageSource` for
   "these bytes, cut to cover W×H, rounded R" (not only files) would serve thumbnails made
   elsewhere (the freedesktop cache written by ffmpegthumbnailer, a link's picture).

## Known differences from 0.8.1 (phase 1)

- The header's segmented control and the menus are libewe's (the newer design-system cards:
  a narrower Video | Music, key caps for "Ctrl+O", a check for the chosen item) — as in ewe
  Files' port.
- The controls and the title appear and hide at once (0.8.1 faded and slid them, 200 ms).
- "Open with another app" opens ewe Files' Open with card (0.8.1 launched the type's default
  app, usually ewe Player itself). "About ewe Player" says "GStreamer, on libewe".
- Drop to play (files and links dropped on the window): app-side since the panel slice
  (`playlist/drop.rs`) — it works on wlroots compositors; on Hyprland no libewe window gets a
  drag yet (libewe ask 7).
- Subtitles: one cue box per line on `black 60%` like `::cue`; WebKit's VTT positioning
  (`line:` settings) is not read — bottom / raised / top come from the prefs.
- The mini window: Hyprland floats it (as 0.8.1); `set_level(AlwaysOnTop)` is not asked (it
  means nothing on Wayland).
- In the mini layout the cue sits a little higher than 0.8.1's (the lift is the bar's height
  plus `space-md` in both layouts; WebKit's was lower there).

**Links** (phase 2, `video/links.rs`; `tests/links.rs`: `links.test.ts` and the failure cases of
`player.test.ts` ported, the flows with a fake yt-dlp on a loopback server):

- "Getting the video…" belongs to the current link only (0.8.1 left the last link's up while
  a cached or a media link played, until that ask came back).
- The answers live with the window, not the video view: Music and back plays a link from the
  cache (0.8.1's view remounted and asked yt-dlp again). A link asked about while its ask is out
  (it came back, the window's handles came late) waits for that answer: one yt-dlp, not two.
- GStreamer's HTTP source gives up by itself after 15 s (WebKit's loader never did, so 0.8.1's
  20 s watchdog spoke): a link whose source failed before anything loaded counts as the broken
  connection — a server that never answers ends on "The connection broke while it was
  loading." with Try again after two asks, ~35 s (0.8.1 ~40 s). The watchdog stays for a
  start that stalls without an error.
- One error explains a failure: the source's error and its typefind's after it no longer run
  ffprobe twice.
- "Open in ewe Browser" runs `ewe-web` first (decision 88), then `ewe-browser`, then
  `xdg-open` (0.8.1 and the core's `links::open_in_browser`: `ewe-browser`, then `xdg-open`).
- yt-dlp's `http_headers` (User-Agent, Referer) do not reach souphttpsrc (WebKit sent its own
  browser UA): untested against real sites here (no network) — if a CDN refuses GStreamer's
  UA, a `source-setup` hook in `session.rs` sets them.
- Loopback, headless cage, Intel VA (2026-12-13): an HLS master (`hlsdemux2`) and a DASH
  `.mpd` (`dashdemux2`) play on the sub-surface (`vah264dec` + `avdec_aac`, first frame
  ~1.2 s), a page through a fake yt-dlp plays with the site's title, an expired stream (404)
  is asked for again once and plays, a server that never answers ends on the page above.
  Shots: the port's scratchpad `player-port/links/` (`new/`, `ref-links/` = 0.8.1, `side/`,
  `e2e/`).

## Known differences from 0.8.1 (phase 2, the panel slice)

- **"Add files…" in the playlist adds** the picked files at the end of the queue ("Added 2
  items"); 0.8.1's called Open files, which replaced the queue — the words say add. One line to
  revert (`playlist::Msg::Added` → `play_videos(…, false, …)`).
- Reordering is libewe's `reorderable`: the row lifts and the others make room (0.8.1: the row
  at 40 % and an accent line where it lands); Alt+Up / Alt+Down move the focused row too.
- The × of a row is no Tab stop (0.8.1's showed on `:focus-within`); Delete on the focused row
  removes it, Enter plays it. A press on a row focuses it without a ring, as 0.8.1's `li`.
- The head's × is drawn in `accent-text`, as 0.8.1's (the head's `.icon` rule reached the
  button's icon); every icon of a row is `icon-md` (0.8.1 asked for 12 / 14 px but the kit's
  `.icon` rule drew them at `icon-md`) — both kept on purpose.
- The resume bar under a thumbnail has square ends (2 px radius); 0.8.1's was clipped by the
  thumbnail's rounded corners (iced clips to rectangles).
- The drop hint's edge is solid (iced has no dashed border); drops from other apps work on
  wlroots compositors but not on Hyprland yet (libewe ask 7).
- Thumbnails are made by the app (freedesktop cache, else ffmpegthumbnailer), not a media
  server; a link's picture in the queue is fetched with curl (0.8.1: the page's `<img>`).
- With the panel open the picture sits 40 px (the header's height) too high in its letterbox:
  the stage (0, 40, 983 × 680) and the render rectangle (y 103) the app hands waylandsink are
  right, the picture lands at y 64 (phase 1's placement — the same offset hides under the
  opaque header when the picture fills the stage's height). For the lead (video/session.rs,
  host.rs).

## Open questions (for the lead / the owner)

1. **One `iced_tiny_skia` per workspace.** The root patch stays at Files' `9fc1fe4`, so the
   port's libewe `0fa4886` draws with the older renderer (it builds and runs; `0fa4886`'s
   renderer adds "an unchanged frame is not presented"). Bump the root patch (and ewe Files
   to `0fa4886`) at the merge, or keep it — the Viewer port will meet the same line.
2. ~~Prefs at the switch~~ — decided (lead, 2026-12-13): imported once (`src/import.rs`): at the
   first start with no state file of its own the port reads 0.8.1's `ewe.player.state` from
   `$XDG_DATA_HOME/ewe-player/localstorage/tauri_localhost_0.localstorage` (WebKitGTK 4.1:
   `ItemTable`, the value UTF-16LE; newer WebKits' `storage/…/LocalStorage/localstorage.sqlite3`
   is looked at too), opened read-only (`SQLITE_OPEN_READ_ONLY`: never written, no journal),
   writes it as `state.json` and `imported.json` (found or not). A locked store is tried again
   next start. The port's own state file wins (no import over it). Needs `sqlite` (libsqlite3,
   rusqlite without `bundled`) — every Arch install has it; add it to the package's depends at
   the switch.
3. **"Open with another app"** now opens ewe Files' Open with card (0.8.1 launched the default
   app, usually ewe Player again): keep?
4. **Hyprland rounds the letterboxed picture's corners** (every surface of a window gets the
   window's radius): accept, or ask Hyprland/ewe for a per-surface rule.
5. The MPRIS name and the desktop entry are `ewe-player-next` until the switch (both apps
   can run at once); the music index and the art cache stay `ewe-player` (Shaun reads them).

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

**Known differences (music)**:

- The nav's music folder ends in "…" (0.8.1 cut it at the column's edge: its `text-overflow` sat
  on a flex box).
- The search field is libewe's borderless Search field: its words start 6 px further left and a
  ✕ clears them (0.8.1: an `<input>` 8 px after the glyph).
- The tabs below 520 are libewe's segmented control (narrower items), the hints libewe's
  tooltips, the scrollbars libewe's (a 4 px thumb; WebKit's thin one in 0.8.1).
- Song rows are not Tab stops (0.8.1's had `tabindex=0` and Enter): a focused row would take
  Space, which plays and pauses. A double click or the row's play button plays it; Enter in the
  search plays the results.
- Non-Latin titles (Georgian "მთები") draw in fontconfig's face, not WebKit's Noto pick.
- Gapless is gapless (above). ReplayGain is not applied, as in 0.8.1 (WebKit's `<audio>`
  ignored it): the same loudness as before.
- The volume's range is as wide as WebKit drew it (129 px), not the 120 px its CSS asked for —
  the shots set the width (`range_width()`); the transport below 520 likewise.
- A song goes to Recent files when it starts (0.8.1 also on every resume after a pause).
- Music speaks to MPRIS only while the music view shows (0.8.1's view was unmounted in the
  video view: the same), and the art URL stays with the song across updates (0.8.1 published
  the metadata without it first, then with it).

**libewe asks (music)**: 7. an image's corner radius on tiny-skia (covers are rounded in their
pixels app-side, per size); 8. a virtual list with a header that scrolls with it (the album page
and Now playing window their rows by hand from `on_scroll`); 9. a row whose look follows the
pointer (number → play, a ✕ that shows) — `rows::Swap` builds both states.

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
