//! What the app remembers (`prefs.ts`): view, sort, hidden, zoom — per app, and
//! per folder when the folder was changed by hand — the places panel and the
//! preview pane. In the app's state folder (`$XDG_STATE_HOME/ewe-files-app/prefs.json`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::kind::{Sort, View};

/// The tile sizes Ctrl+= / Ctrl+- step through.
pub const ZOOMS: [u32; 6] = [64, 80, 96, 112, 136, 168];
/// The zoom Ctrl+0 returns to.
pub const DEFAULT_ZOOM: u32 = 96;
const MAX_FOLDERS: usize = 400;

/// How one folder is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewPrefs {
    pub view: View,
    pub sort: Sort,
    pub desc: bool,
    pub hidden: bool,
    pub zoom: u32,
}

/// A folder's own choices (only what was set there).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FolderPrefs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<Sort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u32>,
}

impl FolderPrefs {
    fn is_empty(&self) -> bool {
        self.view.is_none() && self.sort.is_none() && self.desc.is_none() && self.zoom.is_none()
    }
}

/// The app's preferences (`AppPrefs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub view: View,
    pub sort: Sort,
    pub desc: bool,
    pub hidden: bool,
    pub zoom: u32,
    pub places: bool,
    pub preview: bool,
    /// folders whose view was set by hand, by path
    pub folders: BTreeMap<String, FolderPrefs>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            view: View::Grid,
            sort: Sort::Name,
            desc: false,
            hidden: false,
            zoom: DEFAULT_ZOOM,
            places: true,
            preview: false,
            folders: BTreeMap::new(),
        }
    }
}

/// The state file's name.
pub const FILE: &str = "prefs";

impl Prefs {
    /// Read the saved prefs (defaults when there are none or they are broken).
    pub fn load(state: &ewe::desktop::AppState) -> Prefs {
        let mut p: Prefs = state.load_or_default(FILE);
        if !ZOOMS.contains(&p.zoom) {
            p.zoom = DEFAULT_ZOOM;
        }
        p.folders
            .retain(|_, f| !f.is_empty() && f.zoom.is_none_or(|z| ZOOMS.contains(&z)));
        p
    }

    /// Write them (the last `MAX_FOLDERS` folders only).
    pub fn save(&self, state: &ewe::desktop::AppState) -> std::io::Result<()> {
        let mut copy = self.clone();
        while copy.folders.len() > MAX_FOLDERS {
            let first = copy.folders.keys().next().cloned();
            match first {
                Some(k) => copy.folders.remove(&k),
                None => break,
            };
        }
        state.save(FILE, &copy)
    }

    /// `viewFor`: the folder's own choices over the app's.
    pub fn view_for(&self, path: &str) -> ViewPrefs {
        let own = self.folders.get(path).copied().unwrap_or_default();
        ViewPrefs {
            view: own.view.unwrap_or(self.view),
            sort: own.sort.unwrap_or(self.sort),
            desc: own.desc.unwrap_or(self.desc),
            hidden: self.hidden,
            zoom: own.zoom.unwrap_or(self.zoom),
        }
    }

    /// `setPref`: the app's default follows every change, and the folder keeps
    /// its own copy of view / sort / desc / zoom (hidden is global).
    pub fn set(&mut self, path: &str, patch: PrefPatch) {
        let folder = self.folders.entry(path.to_string()).or_default();
        if let Some(v) = patch.view {
            self.view = v;
            folder.view = Some(v);
        }
        if let Some(s) = patch.sort {
            self.sort = s;
            folder.sort = Some(s);
        }
        if let Some(d) = patch.desc {
            self.desc = d;
            folder.desc = Some(d);
        }
        if let Some(z) = patch.zoom {
            self.zoom = z;
            folder.zoom = Some(z);
        }
        if let Some(h) = patch.hidden {
            self.hidden = h;
        }
        if folder.is_empty() {
            self.folders.remove(path);
        }
    }
}

/// One change to a folder's view (`Partial<ViewPrefs>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrefPatch {
    pub view: Option<View>,
    pub sort: Option<Sort>,
    pub desc: Option<bool>,
    pub hidden: Option<bool>,
    pub zoom: Option<u32>,
}

impl PrefPatch {
    pub fn view(v: View) -> Self {
        PrefPatch {
            view: Some(v),
            ..Default::default()
        }
    }
    pub fn sort(s: Sort) -> Self {
        PrefPatch {
            sort: Some(s),
            ..Default::default()
        }
    }
    pub fn desc(d: bool) -> Self {
        PrefPatch {
            desc: Some(d),
            ..Default::default()
        }
    }
    pub fn hidden(h: bool) -> Self {
        PrefPatch {
            hidden: Some(h),
            ..Default::default()
        }
    }
    pub fn zoom(z: u32) -> Self {
        PrefPatch {
            zoom: Some(z),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_its_own_view_over_the_apps() {
        let mut p = Prefs::default();
        p.set("/home/me/Pictures", PrefPatch::view(View::List));
        assert_eq!(p.view, View::List, "the app default follows");
        assert_eq!(p.view_for("/home/me/Pictures").view, View::List);
        p.set("/home/me", PrefPatch::view(View::Grid));
        assert_eq!(
            p.view_for("/home/me/Pictures").view,
            View::List,
            "the folder remembers"
        );
        assert_eq!(p.view_for("/tmp").view, View::Grid);
        p.set("/tmp", PrefPatch::hidden(true));
        assert!(p.view_for("/home/me").hidden, "hidden is global");
        assert!(
            !p.folders.contains_key("/tmp"),
            "hidden alone makes no folder entry"
        );
    }

    #[test]
    fn prefs_round_trip_through_json_like_prefs_ts() {
        let mut p = Prefs::default();
        p.set(
            "/a",
            PrefPatch {
                sort: Some(Sort::Mtime),
                desc: Some(true),
                ..Default::default()
            },
        );
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains("\"sort\":\"mtime\""));
        assert!(json.contains("\"view\":\"grid\""));
        let back: Prefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p);
        let broken: Prefs =
            serde_json::from_str(r#"{"zoom": 999, "folders": {"/x": {"zoom": 5}}}"#).unwrap();
        assert_eq!(broken.zoom, 999);
        let dir = tempfile::tempdir().unwrap();
        let state = ewe::desktop::AppState::at(dir.path());
        broken.save(&state).unwrap();
        let loaded = Prefs::load(&state);
        assert_eq!(loaded.zoom, DEFAULT_ZOOM);
        assert!(loaded.folders.is_empty());
    }
}
