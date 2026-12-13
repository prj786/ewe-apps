//! `org.mpris.MediaPlayer2.<name>` on the session bus (`ewe-player` for ewe Player). The
//! app owns playback; it pushes its state here ([`Mpris::update`]) and every method call
//! from the bus (the dock's now-playing, media keys, playerctl) goes back to it through
//! the `on_command` callback given to [`Mpris::start`] — `raise` and `quit` included.
//! The server runs on the crate's own runtime ([`crate::rt`]): no UI toolkit, no Tauri.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use mpris_server::zbus::{self, fdo};
use mpris_server::{
    LoopStatus, Metadata, PlaybackRate, PlaybackStatus, PlayerInterface, Property, RootInterface,
    Server, Signal, Time, TrackId, Volume,
};
use serde::{Deserialize, Serialize};

/// The bus name's last part for ewe Player: `org.mpris.MediaPlayer2.ewe-player`.
pub const BUS_SUFFIX: &str = "ewe-player";

/// What the app does with a method call from the bus.
pub type OnCommand = Arc<dyn Fn(MprisCommand) + Send + Sync>;

/// What the app tells us (all fields optional: only what changed).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MprisUpdate {
    /// "playing" | "paused" | "stopped"
    pub status: Option<String>,
    /// "off" | "all" | "one"
    pub repeat: Option<String>,
    pub shuffle: Option<bool>,
    pub rate: Option<f64>,
    pub volume: Option<f64>,
    /// seconds
    pub position: Option<f64>,
    /// a seek happened (emit Seeked)
    pub seeked: Option<bool>,
    pub can_next: Option<bool>,
    pub can_previous: Option<bool>,
    pub metadata: Option<TrackMeta>,
    pub fullscreen: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrackMeta {
    /// a stable id for the item (its index + path hash is fine)
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// seconds
    pub length: Option<f64>,
    /// file path or URL
    pub url: Option<String>,
    /// a `file://` URL to the art (the webview asks `cover_art_file` for it)
    pub art_url: Option<String>,
    pub track_number: Option<i32>,
}

/// What goes back to the app: `play`, `pause`, `play-pause`, `stop`, `next`, `previous`,
/// `seek` (seconds, relative), `set-position` (seconds), `volume`, `rate`, `repeat`
/// (`off` | `all` | `one`), `shuffle`, `fullscreen`, `open-uri`, `raise`, `quit`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MprisCommand {
    pub action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
}

struct Inner {
    status: PlaybackStatus,
    loop_status: LoopStatus,
    shuffle: bool,
    rate: f64,
    volume: f64,
    position: f64,
    position_at: Instant,
    can_next: bool,
    can_previous: bool,
    meta: TrackMeta,
    fullscreen: bool,
}

pub struct Player {
    on_command: OnCommand,
    identity: String,
    desktop_entry: String,
    inner: Mutex<Inner>,
}

impl Player {
    fn send(&self, action: &'static str, value: Option<serde_json::Value>) {
        (self.on_command)(MprisCommand { action, value });
    }

    fn position_now(&self) -> f64 {
        imp_position(&self.inner.lock().unwrap())
    }
}

fn track_id(id: &str) -> TrackId {
    // object paths allow [A-Za-z0-9_] only
    let safe: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let path = format!(
        "/org/ewe/player/track/{}",
        if safe.is_empty() { "none" } else { &safe }
    );
    TrackId::try_from(path).unwrap_or(TrackId::NO_TRACK)
}

fn metadata_of(meta: &TrackMeta) -> Metadata {
    if meta.id.is_empty() {
        return Metadata::new();
    }
    let mut b = Metadata::builder().trackid(track_id(&meta.id));
    if !meta.title.is_empty() {
        b = b.title(meta.title.clone());
    }
    if let Some(a) = &meta.artist
        && !a.is_empty()
    {
        b = b.artist([a.clone()]);
    }
    if let Some(a) = &meta.album
        && !a.is_empty()
    {
        b = b.album(a.clone());
    }
    if let Some(len) = meta.length.filter(|l| l.is_finite() && *l > 0.0) {
        b = b.length(Time::from_micros((len * 1_000_000.0) as i64));
    }
    if let Some(url) = &meta.url {
        let uri = if url.contains("://") {
            url.clone()
        } else {
            ewe_app_core::xdg::file_uri(std::path::Path::new(url))
        };
        b = b.url(uri);
    }
    if let Some(art) = &meta.art_url {
        b = b.art_url(art.clone());
    }
    if let Some(n) = meta.track_number {
        b = b.track_number(n);
    }
    b.build()
}

impl RootInterface for Player {
    async fn raise(&self) -> fdo::Result<()> {
        self.send("raise", None);
        Ok(())
    }
    async fn quit(&self) -> fdo::Result<()> {
        self.send("quit", None);
        Ok(())
    }
    async fn can_quit(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn fullscreen(&self) -> fdo::Result<bool> {
        Ok(self.inner.lock().unwrap().fullscreen)
    }
    async fn set_fullscreen(&self, fullscreen: bool) -> zbus::Result<()> {
        self.send("fullscreen", Some(fullscreen.into()));
        Ok(())
    }
    async fn can_set_fullscreen(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_raise(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn has_track_list(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn identity(&self) -> fdo::Result<String> {
        Ok(self.identity.clone())
    }
    async fn desktop_entry(&self) -> fdo::Result<String> {
        Ok(self.desktop_entry.clone())
    }
    async fn supported_uri_schemes(&self) -> fdo::Result<Vec<String>> {
        Ok(vec!["file".into(), "http".into(), "https".into()])
    }
    async fn supported_mime_types(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![
            "video/mp4".into(),
            "video/x-matroska".into(),
            "video/webm".into(),
            "video/quicktime".into(),
            "video/x-msvideo".into(),
            "audio/mpeg".into(),
            "audio/flac".into(),
            "audio/ogg".into(),
            "audio/mp4".into(),
            "audio/x-wav".into(),
            "audio/x-m3u".into(),
        ])
    }
}

impl PlayerInterface for Player {
    async fn next(&self) -> fdo::Result<()> {
        self.send("next", None);
        Ok(())
    }
    async fn previous(&self) -> fdo::Result<()> {
        self.send("previous", None);
        Ok(())
    }
    async fn pause(&self) -> fdo::Result<()> {
        self.send("pause", None);
        Ok(())
    }
    async fn play_pause(&self) -> fdo::Result<()> {
        self.send("play-pause", None);
        Ok(())
    }
    async fn stop(&self) -> fdo::Result<()> {
        self.send("stop", None);
        Ok(())
    }
    async fn play(&self) -> fdo::Result<()> {
        self.send("play", None);
        Ok(())
    }
    async fn seek(&self, offset: Time) -> fdo::Result<()> {
        self.send(
            "seek",
            Some((offset.as_micros() as f64 / 1_000_000.0).into()),
        );
        Ok(())
    }
    async fn set_position(&self, track: TrackId, position: Time) -> fdo::Result<()> {
        let current = track_id(&self.inner.lock().unwrap().meta.id);
        if track == current {
            self.send(
                "set-position",
                Some((position.as_micros() as f64 / 1_000_000.0).into()),
            );
        }
        Ok(())
    }
    async fn open_uri(&self, uri: String) -> fdo::Result<()> {
        self.send("open-uri", Some(uri.into()));
        Ok(())
    }
    async fn playback_status(&self) -> fdo::Result<PlaybackStatus> {
        Ok(self.inner.lock().unwrap().status)
    }
    async fn loop_status(&self) -> fdo::Result<LoopStatus> {
        Ok(self.inner.lock().unwrap().loop_status)
    }
    async fn set_loop_status(&self, loop_status: LoopStatus) -> zbus::Result<()> {
        let value = match loop_status {
            LoopStatus::None => "off",
            LoopStatus::Track => "one",
            LoopStatus::Playlist => "all",
        };
        self.send("repeat", Some(value.into()));
        Ok(())
    }
    async fn rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(self.inner.lock().unwrap().rate)
    }
    async fn set_rate(&self, rate: PlaybackRate) -> zbus::Result<()> {
        self.send("rate", Some(rate.into()));
        Ok(())
    }
    async fn shuffle(&self) -> fdo::Result<bool> {
        Ok(self.inner.lock().unwrap().shuffle)
    }
    async fn set_shuffle(&self, shuffle: bool) -> zbus::Result<()> {
        self.send("shuffle", Some(shuffle.into()));
        Ok(())
    }
    async fn metadata(&self) -> fdo::Result<Metadata> {
        Ok(metadata_of(&self.inner.lock().unwrap().meta))
    }
    async fn volume(&self) -> fdo::Result<Volume> {
        Ok(self.inner.lock().unwrap().volume)
    }
    async fn set_volume(&self, volume: Volume) -> zbus::Result<()> {
        self.send("volume", Some(volume.clamp(0.0, 1.5).into()));
        Ok(())
    }
    async fn position(&self) -> fdo::Result<Time> {
        Ok(Time::from_micros(
            (self.position_now().max(0.0) * 1_000_000.0) as i64,
        ))
    }
    async fn minimum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(0.25)
    }
    async fn maximum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(3.0)
    }
    async fn can_go_next(&self) -> fdo::Result<bool> {
        Ok(self.inner.lock().unwrap().can_next)
    }
    async fn can_go_previous(&self) -> fdo::Result<bool> {
        Ok(self.inner.lock().unwrap().can_previous)
    }
    async fn can_play(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_pause(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_seek(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_control(&self) -> fdo::Result<bool> {
        Ok(true)
    }
}

/// The running server, or `None` until the bus answered (or when there is no bus).
#[derive(Clone, Default)]
pub struct Mpris {
    server: Arc<OnceLock<Server<Player>>>,
    pending: Arc<Mutex<Vec<MprisUpdate>>>,
}

impl Mpris {
    /// Start on the crate's runtime; the name `org.mpris.MediaPlayer2.<bus_suffix>`
    /// appears on the bus a moment later. `identity` is what players show ("ewe
    /// Player"), `desktop_entry` the `.desktop` file's name without the suffix.
    pub fn start(
        bus_suffix: &str,
        identity: &str,
        desktop_entry: &str,
        on_command: OnCommand,
    ) -> Mpris {
        let mpris = Mpris::default();
        let slot = mpris.server.clone();
        let pending = mpris.pending.clone();
        let (bus_suffix, identity, desktop_entry) = (
            bus_suffix.to_string(),
            identity.to_string(),
            desktop_entry.to_string(),
        );
        crate::rt::spawn(async move {
            let player = Player {
                on_command,
                identity,
                desktop_entry,
                inner: Mutex::new(Inner {
                    status: PlaybackStatus::Stopped,
                    loop_status: LoopStatus::None,
                    shuffle: false,
                    rate: 1.0,
                    volume: 1.0,
                    position: 0.0,
                    position_at: Instant::now(),
                    can_next: false,
                    can_previous: false,
                    meta: TrackMeta::default(),
                    fullscreen: false,
                }),
            };
            match Server::new(&bus_suffix, player).await {
                Ok(server) => {
                    let _ = slot.set(server);
                    let queued: Vec<MprisUpdate> = std::mem::take(&mut *pending.lock().unwrap());
                    if let Some(server) = slot.get() {
                        for u in queued {
                            apply(server, u).await;
                        }
                    }
                }
                Err(e) => eprintln!("{bus_suffix}: no MPRIS (session bus): {e}"),
            }
        });
        mpris
    }

    pub fn update(&self, update: MprisUpdate) {
        if self.server.get().is_none() {
            self.pending.lock().unwrap().push(update);
            return;
        }
        let slot = self.server.clone();
        crate::rt::spawn(async move {
            if let Some(server) = slot.get() {
                apply(server, update).await;
            }
        });
    }

    /// Whether the name is on the bus yet (tests).
    pub fn is_up(&self) -> bool {
        self.server.get().is_some()
    }
}

async fn apply(server: &Server<Player>, u: MprisUpdate) {
    let mut changed: Vec<Property> = Vec::new();
    let mut seeked: Option<Time> = None;
    {
        let imp = server.imp();
        let mut i = imp.inner.lock().unwrap();
        if let Some(s) = &u.status {
            let status = match s.as_str() {
                "playing" => PlaybackStatus::Playing,
                "paused" => PlaybackStatus::Paused,
                _ => PlaybackStatus::Stopped,
            };
            if status != i.status {
                // freeze or restart the position clock
                let now = imp_position(&i);
                i.position = now;
                i.position_at = Instant::now();
                i.status = status;
                changed.push(Property::PlaybackStatus(status));
            }
        }
        if let Some(r) = &u.repeat {
            let ls = match r.as_str() {
                "one" => LoopStatus::Track,
                "all" => LoopStatus::Playlist,
                _ => LoopStatus::None,
            };
            if ls != i.loop_status {
                i.loop_status = ls;
                changed.push(Property::LoopStatus(ls));
            }
        }
        if let Some(s) = u.shuffle
            && s != i.shuffle
        {
            i.shuffle = s;
            changed.push(Property::Shuffle(s));
        }
        if let Some(r) = u.rate
            && (r - i.rate).abs() > 1e-6
        {
            i.position = imp_position(&i);
            i.position_at = Instant::now();
            i.rate = r;
            changed.push(Property::Rate(r));
        }
        if let Some(v) = u.volume
            && (v - i.volume).abs() > 1e-6
        {
            i.volume = v;
            changed.push(Property::Volume(v));
        }
        if let Some(p) = u.position {
            i.position = p;
            i.position_at = Instant::now();
            if u.seeked == Some(true) {
                seeked = Some(Time::from_micros((p * 1_000_000.0) as i64));
            }
        }
        if let Some(c) = u.can_next
            && c != i.can_next
        {
            i.can_next = c;
            changed.push(Property::CanGoNext(c));
        }
        if let Some(c) = u.can_previous
            && c != i.can_previous
        {
            i.can_previous = c;
            changed.push(Property::CanGoPrevious(c));
        }
        if let Some(m) = u.metadata
            && m != i.meta
        {
            i.meta = m;
            changed.push(Property::Metadata(metadata_of(&i.meta)));
        }
        if let Some(f) = u.fullscreen
            && f != i.fullscreen
        {
            i.fullscreen = f;
            changed.push(Property::Fullscreen(f));
        }
    }
    if !changed.is_empty() {
        let _ = server.properties_changed(changed).await;
    }
    if let Some(pos) = seeked {
        let _ = server.emit(Signal::Seeked { position: pos }).await;
    }
}

/// The app reports the position about once a second while playing; between reports
/// the clock runs on, but never further than [`MAX_EXTRAPOLATION`], so a stalled element
/// (no `timeupdate`) does not look like it is still advancing.
const MAX_EXTRAPOLATION: f64 = 1.5;

fn imp_position(i: &Inner) -> f64 {
    if i.status == PlaybackStatus::Playing {
        let elapsed = i.position_at.elapsed().as_secs_f64().min(MAX_EXTRAPOLATION);
        i.position + elapsed * i.rate
    } else {
        i.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_ids_are_object_paths_and_metadata_carries_the_essentials() {
        let id = track_id("3:/home/me/a b.flac");
        assert_eq!(id.as_str(), "/org/ewe/player/track/3__home_me_a_b_flac");
        assert_eq!(track_id("").as_str(), "/org/ewe/player/track/none");
        let meta = metadata_of(&TrackMeta {
            id: "x".into(),
            title: "Song".into(),
            artist: Some("Band".into()),
            album: Some("Album".into()),
            length: Some(12.5),
            url: Some("/m/song.flac".into()),
            art_url: Some("file:///c/art.jpg".into()),
            track_number: Some(2),
        });
        assert_eq!(meta.title(), Some("Song"));
        assert_eq!(meta.artist(), Some(vec!["Band".to_string()]));
        assert_eq!(meta.length(), Some(Time::from_micros(12_500_000)));
        assert_eq!(
            meta.url().map(|u| u.to_string()),
            Some("file:///m/song.flac".into())
        );
        assert_eq!(
            meta.art_url().map(|u| u.to_string()),
            Some("file:///c/art.jpg".into())
        );
        assert_eq!(meta.track_number(), Some(2));
        assert!(metadata_of(&TrackMeta::default()).title().is_none());
    }

    /// The server on a session bus, end to end: what the app pushes is what the bus
    /// reads (PlaybackStatus, Metadata with `xesam:url` as a `file://` URI, Volume,
    /// CanGoNext), and the bus' method calls come back as commands. Run on a PRIVATE bus
    /// only — `scripts/test-player-mpris.sh` (dbus-run-session) sets the variable this
    /// checks; it never touches the person's session.
    #[test]
    #[ignore = "needs a private session bus: scripts/test-player-mpris.sh"]
    fn mpris_on_a_private_bus() {
        assert!(
            std::env::var_os("EWE_TEST_PRIVATE_BUS").is_some(),
            "run through scripts/test-player-mpris.sh (a private bus), never on the person's session"
        );
        use std::sync::mpsc;
        use std::time::Duration;
        let (tx, rx) = mpsc::channel::<MprisCommand>();
        let tx = std::sync::Mutex::new(tx);
        let m = Mpris::start(
            "ewe-player-test",
            "ewe Player",
            "ewe-player-test",
            Arc::new(move |c| {
                let _ = tx.lock().unwrap().send(c);
            }),
        );
        for _ in 0..100 {
            if m.is_up() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(m.is_up(), "the name is on the bus");
        m.update(MprisUpdate {
            status: Some("playing".into()),
            volume: Some(1.2),
            can_next: Some(true),
            position: Some(12.0),
            metadata: Some(TrackMeta {
                id: "0:/v/A film.mkv".into(),
                title: "A film".into(),
                length: Some(75.0),
                url: Some("/v/A film.mkv".into()),
                ..Default::default()
            }),
            ..Default::default()
        });
        std::thread::sleep(Duration::from_millis(300));
        let name = "org.mpris.MediaPlayer2.ewe-player-test";
        let path = "/org/mpris/MediaPlayer2";
        let player = "org.mpris.MediaPlayer2.Player";
        // what the bus says, the way Shaun and the shell's scripts read it (playerctl, on
        // the same private bus)
        let ctl = |args: &[&str]| -> Option<String> {
            let out = std::process::Command::new("playerctl")
                .args(["-p", "ewe-player-test"])
                .args(args)
                .output()
                .ok()?;
            Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        match ctl(&["status"]) {
            Some(status) => {
                assert_eq!(status, "Playing");
                assert_eq!(ctl(&["metadata", "xesam:title"]).unwrap(), "A film");
                assert_eq!(
                    ctl(&["metadata", "xesam:url"]).unwrap(),
                    "file:///v/A%20film.mkv"
                );
                assert_eq!(ctl(&["metadata", "mpris:length"]).unwrap(), "75000000");
                assert_eq!(ctl(&["volume"]).unwrap(), "1.200000");
                let pos: f64 = ctl(&["position"]).unwrap().parse().unwrap();
                assert!((12.0..=13.6).contains(&pos), "extrapolated: {pos}");
            }
            None => eprintln!("no playerctl: the properties are not read back"),
        }
        // the bus's method calls come back as commands
        crate::rt::block_on(async {
            let conn = zbus::Connection::session().await.expect("the private bus");
            conn.call_method(Some(name), path, Some(player), "PlayPause", &())
                .await
                .unwrap();
            conn.call_method(Some(name), path, Some(player), "Seek", &(-10_000_000i64,))
                .await
                .unwrap();
            let track =
                zbus::ObjectPath::try_from("/org/ewe/player/track/0__v_A_film_mkv").unwrap();
            conn.call_method(
                Some(name),
                path,
                Some(player),
                "SetPosition",
                &(track, 30_000_000i64),
            )
            .await
            .unwrap();
            conn.call_method(
                Some(name),
                path,
                Some("org.mpris.MediaPlayer2"),
                "Raise",
                &(),
            )
            .await
            .unwrap();
        });
        let got: Vec<(String, Option<serde_json::Value>)> = (0..4)
            .map(|_| rx.recv_timeout(Duration::from_secs(2)).expect("a command"))
            .map(|c| (c.action.to_string(), c.value))
            .collect();
        assert_eq!(got[0], ("play-pause".into(), None));
        assert_eq!(got[1], ("seek".into(), Some(serde_json::json!(-10.0))));
        assert_eq!(
            got[2],
            ("set-position".into(), Some(serde_json::json!(30.0)))
        );
        assert_eq!(got[3], ("raise".into(), None));
    }
}
