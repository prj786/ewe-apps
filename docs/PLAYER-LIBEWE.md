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
| prefs + resume positions | WebKit localStorage `ewe.player.state` (`~/.local/share/ewe-player/localstorage/…`: `{mode, video:{volume, muted, fit, subSize, subPosition, panel, remainingTime, audioLanguage, subtitleLanguage}, music:{volume, repeat, shuffle, queue, index, view}, positions:{path:{position, duration, at}}}`) | the same JSON in `$XDG_STATE_HOME/<app id>/state.json` (libewe's app state; `ewe-player-next` until the switch); importing the old localStorage once at the switch is an open question |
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

## Status

- 2026-12-13: plan written; worktree `.wt/player-libewe` (`feat/player-libewe` from main `5971cb2`).
