# Maintainer: scubba
#
# ewe-apps — ewe Files, ewe Player and ewe Viewer: the first-party apps of the
# ewe desktop (one repo, one package, three binaries). All three are native
# Rust apps on libewe (ewe's iced toolkit; Files since 0.8.0, Player and Viewer
# since 0.9.0), built with plain cargo. No privileged helper: everything the
# apps touch is the user's.

pkgname=ewe-apps
# The git TAG and the pacman pkgver are different strings and always
# will be: a tag may carry -beta, an Arch pkgver may not contain a
# hyphen. Of the legal spellings only 0.1.0beta sorts BELOW the
# eventual 0.1.0 under vercmp. The archive is addressed by the TAG and
# extracts to <repo>-<tag without the leading v>, so the source URL and
# the directory below follow _tag, never pkgver. The release workflow
# rewrites both.
_tag=v0.10.0-beta
pkgver=0.10.0beta
pkgrel=1
pkgdesc="ewe Files, ewe Player and ewe Viewer — files, video + music, documents + pictures on the ewe desktop"
arch=('x86_64' 'aarch64')
url="https://github.com/prj786/ewe-apps"
license=('GPL-3.0-only')

depends=(
  # the apps' window (libewe): Wayland and xkbcommon, opened with dlopen by winit;
  # fonts through fontconfig
  'wayland'
  'libxkbcommon'
  'fontconfig'
  # GIO for launching, content types, default apps, volumes and mounts
  'glib2'
  # PDF pages (ewe Viewer, ewe Files' quick look and preview) through poppler-glib +
  # cairo, opened with dlopen on first use
  'poppler-glib'
  'cairo'
  # video and sound through GStreamer: ewe Player (playbin3 → waylandsink on a
  # sub-surface) and ewe Files' quick look (playbin → appsink); every codec once
  # gst-libav is in, hardware decoding through VA-API
  'gstreamer'               # libgstreamer
  'gst-plugins-base-libs'   # libgstapp + libgstvideo; playbin3, appsink, videoconvertscale
  'gst-plugins-base'        # ogg, vorbis, opus, theora, alsa
  'gst-plugins-good'        # souphttpsrc, adaptivedemux2 (HLS, DASH), videocrop, audiofx
  'gst-plugins-bad-libs'    # waylandsink + libgstwayland (ewe Player links it)
  'gst-plugins-bad'
  'gst-plugins-ugly'
  'gst-libav'
  'gst-plugin-va'           # the VA decoders
  # ewe Player reads 0.8.1's prefs once from WebKit's localStorage (SQLite, read-only)
  'sqlite'
  # ewe Player plays the video on a web page (YouTube, Twitch, news sites…): yt-dlp
  # finds the stream (it pulls yt-dlp-ejs + deno, which YouTube's challenge needs);
  # ffmpeg (ffprobe, frames) comes with the GStreamer plugins, curl with base
  'yt-dlp'
  'ffmpegthumbnailer'       # video thumbnails into the freedesktop cache
  'libheif'                 # heif-dec: iPhone HEIC/HEIF pictures and AVIF thumbnails
  'libarchive'              # bsdtar: archives in ewe Files, comic books in ewe Viewer
  '7zip'                    # 7z archives and CB7 comics
)
optdepends=(
  'ewe: the desktop these are the apps of (theme-tokens.json, ewe-conf)'
  'mpv: "Open in mpv" when ewe Player cannot stream a site'
  'plocate: "Search everywhere" in ewe Files'
  'kdeconnect: a paired phone as a device in ewe Files (pair it in ewe Mobile)'
  'sshfs: KDE Connect mounts the phone with it'
  'unarchiver: RAR archives and CBR comics bsdtar cannot open (unar, lsar)'
)
makedepends=('rust' 'cargo' 'git')

# Arch's makepkg LTO breaks linking some crates' assembly (see Komble's
# PKGBUILD for the full story); Rust-level LTO stays on in Cargo.toml.
options=(!lto !debug)

source=("$pkgname-$pkgver.tar.gz::$url/archive/refs/tags/$_tag.tar.gz")
sha256sums=('SKIP')

build() {
  cd "$srcdir/$pkgname-${_tag#v}"
  # plain cargo for all three; libewe comes from git at the rev Cargo.lock pins,
  # and --locked keeps it there. ewe Viewer (Blitz + Stylo) is the longest crate.
  cargo build --release --locked -p ewe-files-app -p ewe-player -p ewe-viewer
}

package() {
  cd "$srcdir/$pkgname-${_tag#v}"

  for bin in ewe-files-app ewe-player ewe-viewer; do
    install -Dm755 "target/release/$bin" "$pkgdir/usr/bin/$bin"
    install -Dm644 "packaging/$bin.desktop" "$pkgdir/usr/share/applications/$bin.desktop"
    for s in 32 48 64 128 256 512; do
      install -Dm644 "packaging/icons/hicolor/${s}x${s}/apps/$bin.png" \
        "$pkgdir/usr/share/icons/hicolor/${s}x${s}/apps/$bin.png"
    done
    install -Dm644 "packaging/icons/$bin.svg" \
      "$pkgdir/usr/share/icons/hicolor/scalable/apps/$bin.svg"
  done

  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  # the faces libewe embeds in every app: Geist and Geist Mono are OFL
  install -Dm644 packaging/Geist-OFL.txt "$pkgdir/usr/share/licenses/$pkgname/GEIST-OFL.txt"
}
