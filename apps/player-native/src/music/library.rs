//! The music library as the views see it: `ewe_player_core::library`'s tracks (the
//! index first, then the scan, both on a worker) sorted, grouped into albums and
//! artists and made searchable — once per change, on the worker that read them, never
//! per frame. The rules are `@ewe/shared` `music.ts` (`compareTracks`, `groupAlbums`,
//! `groupArtists`, `searchTracks`, `shuffled`, `formatDuration`) and `MusicView.tsx`'s
//! helpers (`hue`, `plural`, `joinParts`).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ewe_player_core::library::{self, Track};
use ewe_player_core::media::natural_compare;

/// One album: its songs (indices into [`Catalog::tracks`]) in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    /// `albumArtist || artist` and the album, lower-cased, joined by a NUL
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub tracks: Vec<usize>,
    /// the first song with a picture
    pub cover: Option<usize>,
    /// seconds, every song's length added
    pub total: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Artist {
    pub name: String,
    /// indices into [`Catalog::albums`]
    pub albums: Vec<usize>,
    pub tracks: usize,
}

/// The library, sorted and grouped (built on a worker).
#[derive(Default)]
pub struct Catalog {
    pub roots: Vec<String>,
    /// every song, in `compareTracks` order
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    /// `.m3u` / `.m3u8` files under the roots
    pub playlists: Vec<String>,
    /// the index was read (or the scan ended): the views may say "No music yet"
    pub loaded: bool,
    /// a scan is running
    pub scanning: bool,
    /// the scan read something again (or found songs come or gone)
    pub changed: bool,
    /// what a search looks through, per song, lower-cased
    hay: Vec<String>,
    by_path: HashMap<String, usize>,
    album_of: Vec<usize>,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Catalog")
            .field("tracks", &self.tracks.len())
            .field("albums", &self.albums.len())
            .field("playlists", &self.playlists.len())
            .field("loaded", &self.loaded)
            .field("scanning", &self.scanning)
            .finish()
    }
}

/// `Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })`.
pub fn collate(a: &str, b: &str) -> Ordering {
    natural_compare(a, b)
}

fn by_artist(t: &Track) -> &str {
    if t.album_artist.is_empty() {
        &t.artist
    } else {
        &t.album_artist
    }
}

/// `compareTracks`: album artist (or artist), album, disc, track, title.
pub fn compare_tracks(a: &Track, b: &Track) -> Ordering {
    collate(by_artist(a), by_artist(b))
        .then_with(|| collate(&a.album, &b.album))
        .then_with(|| a.disc.unwrap_or(1).cmp(&b.disc.unwrap_or(1)))
        .then_with(|| a.track.unwrap_or(9999).cmp(&b.track.unwrap_or(9999)))
        .then_with(|| collate(&a.title, &b.title))
}

/// The album a song belongs to (`groupAlbums`' key; also App.tsx's `albumTracksOf`).
pub fn album_key(t: &Track) -> String {
    format!(
        "{}\u{0}{}",
        by_artist(t).to_lowercase(),
        t.album.to_lowercase()
    )
}

impl Catalog {
    /// Sort, group and index `tracks` (the worker's half of a library change).
    pub fn build(
        roots: Vec<String>,
        mut tracks: Vec<Track>,
        playlists: Vec<String>,
        scanning: bool,
    ) -> Catalog {
        tracks.sort_by(compare_tracks);
        let mut albums: Vec<Album> = Vec::new();
        let mut album_at: HashMap<String, usize> = HashMap::new();
        let mut album_of = Vec::with_capacity(tracks.len());
        for (i, t) in tracks.iter().enumerate() {
            let key = album_key(t);
            let a = *album_at.entry(key.clone()).or_insert_with(|| {
                albums.push(Album {
                    key,
                    title: t.album.clone(),
                    artist: by_artist(t).to_string(),
                    year: t.year,
                    tracks: Vec::new(),
                    cover: None,
                    total: 0.0,
                });
                albums.len() - 1
            });
            let album = &mut albums[a];
            album.tracks.push(i);
            album.total += t.duration.unwrap_or(0.0);
            if album.cover.is_none() && t.cover {
                album.cover = Some(i);
            }
            if album.year.is_none() && t.year.is_some() {
                album.year = t.year;
            }
            album_of.push(a);
        }
        // albums by artist, then title; the songs' album indices follow
        let mut order: Vec<usize> = (0..albums.len()).collect();
        order.sort_by(|&x, &y| {
            collate(&albums[x].artist, &albums[y].artist)
                .then_with(|| collate(&albums[x].title, &albums[y].title))
        });
        let mut moved = vec![0; albums.len()];
        for (new, &old) in order.iter().enumerate() {
            moved[old] = new;
        }
        let mut slots: Vec<Option<Album>> = albums.into_iter().map(Some).collect();
        let albums: Vec<Album> = order.iter().map(|&o| slots[o].take().unwrap()).collect();
        let album_of: Vec<usize> = album_of.into_iter().map(|a| moved[a]).collect();

        let mut artists: Vec<Artist> = Vec::new();
        let mut artist_at: HashMap<String, usize> = HashMap::new();
        for (i, a) in albums.iter().enumerate() {
            let k = *artist_at.entry(a.artist.to_lowercase()).or_insert_with(|| {
                artists.push(Artist {
                    name: a.artist.clone(),
                    albums: Vec::new(),
                    tracks: 0,
                });
                artists.len() - 1
            });
            artists[k].albums.push(i);
            artists[k].tracks += a.tracks.len();
        }
        artists.sort_by(|x, y| collate(&x.name, &y.name));

        let hay = tracks
            .iter()
            .map(|t| {
                format!(
                    "{} {} {} {} {}",
                    t.title, t.artist, t.album, t.album_artist, t.genre
                )
                .to_lowercase()
            })
            .collect();
        let by_path = tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.path.clone(), i))
            .collect();
        Catalog {
            roots,
            tracks,
            albums,
            artists,
            playlists,
            loaded: true,
            scanning,
            changed: true,
            hay,
            by_path,
            album_of,
        }
    }

    /// The song at `path`, when the library has it.
    pub fn find(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// The album song `i` is on.
    pub fn album_of(&self, i: usize) -> Option<usize> {
        self.album_of.get(i).copied()
    }

    pub fn album(&self, key: &str) -> Option<usize> {
        self.albums.iter().position(|a| a.key == key)
    }

    pub fn artist(&self, name: &str) -> Option<usize> {
        self.artists.iter().position(|a| a.name == name)
    }

    /// `searchTracks`: every word of the query somewhere in the title, artist, album,
    /// album artist or genre; an empty query is every song.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return (0..self.tracks.len()).collect();
        }
        self.hay
            .iter()
            .enumerate()
            .filter(|(_, h)| words.iter().all(|w| h.contains(w.as_str())))
            .map(|(i, _)| i)
            .collect()
    }

    /// The music folder for words: `~/Music` for `/home/<someone>/Music`.
    pub fn root_label(&self) -> String {
        self.roots.first().map(|r| tilde(r)).unwrap_or_default()
    }
}

/// `path.replace(/^\/home\/[^/]+/, '~')`.
pub fn tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("/home/") {
        match rest.find('/') {
            Some(i) => format!("~{}", &rest[i..]),
            None => "~".to_string(),
        }
    } else {
        path.to_string()
    }
}

/// What a worker reads: the index (fast), then — when asked — the scan.
pub fn read_index(roots: &[PathBuf]) -> Catalog {
    let (tracks, playlists) = library::load_index(&library::index_path());
    Catalog::build(strings(roots), tracks, playlists, true)
}

/// Walk the roots, reuse what did not change (mtime + size), write the index
/// (`$XDG_CACHE_HOME/ewe-player/music-index.json`, the shape Shaun reads) and build the
/// catalog — all on the worker.
pub fn scan(roots: &[PathBuf], known: &[Track]) -> Catalog {
    let (tracks, playlists) = library::scan(roots, known);
    let index = library::index_path();
    if let Err(e) = library::save_index(&index, &tracks, &playlists) {
        eprintln!("ewe-player: could not write {}: {e}", index.display());
    }
    let mut was: Vec<&Track> = known.iter().collect();
    was.sort_by(|a, b| a.path.cmp(&b.path));
    let changed = was.len() != tracks.len() || was.iter().zip(&tracks).any(|(a, b)| *a != b);
    let mut c = Catalog::build(strings(roots), tracks, playlists, false);
    c.changed = changed;
    c
}

fn strings(roots: &[PathBuf]) -> Vec<String> {
    roots
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// A shared, read-only catalog (messages carry it).
pub type Shared = Arc<Catalog>;

/// `formatDuration`: `m:ss`, `h:mm:ss`; nothing for an unknown length.
pub fn format_duration(seconds: Option<f64>) -> String {
    let Some(sec) = seconds.filter(|s| s.is_finite() && *s >= 0.0) else {
        return String::new();
    };
    let s = sec.round() as u64;
    let (h, m, rest) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{rest:02}")
    } else {
        format!("{m}:{rest:02}")
    }
}

/// `plural`: "1 song", "2 songs".
pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// `joinParts`: the non-empty parts joined by " · ".
pub fn join_parts(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// `hue`: a stable hue for a cover without a picture.
pub fn hue(text: &str) -> u32 {
    let mut h: u32 = 0;
    for c in text.chars() {
        h = (h * 31 + c as u32) % 360;
    }
    h
}

/// A small random source (xorshift; no crate needed for a shuffle).
#[derive(Debug, Clone)]
pub struct Random(u64);

impl Random {
    pub fn seeded(seed: u64) -> Random {
        Random(seed.max(1))
    }

    pub fn from_time() -> Random {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        Random::seeded(t ^ 0x9e37_79b9_7f4a_7c15)
    }

    /// 0 ≤ x < 1.
    pub fn unit(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `shuffled`: Fisher–Yates over everything but `first`, which leads.
pub fn shuffled<T: Clone + PartialEq>(
    items: &[T],
    first: Option<&T>,
    random: &mut Random,
) -> Vec<T> {
    let mut rest: Vec<T> = items
        .iter()
        .filter(|x| first != Some(*x))
        .cloned()
        .collect();
    for i in (1..rest.len()).rev() {
        let j = (random.unit() * (i + 1) as f64).floor() as usize;
        rest.swap(i, j.min(i));
    }
    match first {
        Some(f) => std::iter::once(f.clone()).chain(rest).collect(),
        None => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn track(path: &str, artist: &str, album: &str, n: Option<u32>, title: &str) -> Track {
        Track {
            path: path.into(),
            mtime: 0.0,
            size: 0,
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            album_artist: String::new(),
            track: n,
            disc: None,
            year: None,
            duration: Some(30.0),
            genre: String::new(),
            cover: false,
        }
    }

    #[test]
    fn durations_hues_and_words() {
        assert_eq!(format_duration(Some(30.4)), "0:30");
        assert_eq!(format_duration(Some(3725.0)), "1:02:05");
        assert_eq!(format_duration(None), "");
        assert_eq!(plural(1, "song"), "1 song");
        assert_eq!(plural(0, "album"), "0 albums");
        assert_eq!(join_parts(&["A", "", "2023"]), "A · 2023");
        // the hue of JS: (h * 31 + codePoint) % 360 over code points
        assert_eq!(hue("ab"), (97 * 31 + 98) % 360);
        assert_eq!(tilde("/home/x/Music"), "~/Music");
        assert_eq!(tilde("/srv/music"), "/srv/music");
    }

    #[test]
    fn albums_and_artists_group_and_sort_as_music_ts() {
        let mut a2 = track("/m/b2.mp3", "Band", "Beta", Some(2), "Two");
        a2.album_artist = "Band".into();
        let tracks = vec![
            track("/m/z.mp3", "Zed", "Zulu", Some(1), "Z"),
            a2,
            track("/m/b1.mp3", "band", "beta", Some(1), "One"),
            track("/m/a10.mp3", "Band", "Alpha", Some(10), "Ten"),
            track("/m/a2.mp3", "Band", "Alpha", Some(2), "Two"),
        ];
        let c = Catalog::build(vec!["/m".into()], tracks, Vec::new(), false);
        let titles: Vec<&str> = c.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Two", "Ten", "One", "Two", "Z"]);
        let albums: Vec<&str> = c.albums.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(
            albums,
            ["Alpha", "beta", "Zulu"],
            "case folds into one album"
        );
        assert_eq!(c.albums[1].tracks.len(), 2);
        assert_eq!(c.artists.len(), 2);
        assert_eq!(c.artists[0].tracks, 4);
        assert_eq!(c.album_of(c.find("/m/z.mp3").unwrap()), Some(2));
        assert_eq!(c.search("band two").len(), 2);
        assert_eq!(c.search("  ").len(), 5);
        assert!(c.search("nothing").is_empty());
    }

    #[test]
    fn shuffled_keeps_the_first_first_and_everything_once() {
        let items: Vec<u32> = (0..50).collect();
        let mut r = Random::seeded(7);
        let s = shuffled(&items, Some(&10), &mut r);
        assert_eq!(s[0], 10);
        let mut sorted = s.clone();
        sorted.sort();
        assert_eq!(sorted, items);
        assert_ne!(
            s[1..],
            items
                .iter()
                .filter(|x| **x != 10)
                .cloned()
                .collect::<Vec<_>>()[..]
        );
        assert_eq!(shuffled::<u32>(&[], None, &mut r), Vec::<u32>::new());
    }
}
