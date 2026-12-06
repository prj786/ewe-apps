//! What the computer has, asked once (`tools` in the old core): the menus and
//! dialogs offer only what can run — Set as wallpaper (ewe-conf), Get apps… and
//! Install with Komble (komble), `.7z` (7z), Make an app (eep ≥ 0.6), the ewe
//! Sync items — and the New file templates.

use std::path::Path;

use ewe_files_core::{apps, misc, places};

/// The tools the menus and dialogs look for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tools {
    pub seven_zip: bool,
    pub komble: bool,
    pub eep: bool,
    /// eep makes an app of an archive (eep 0.6): "Make an app".
    pub eep_archives: bool,
    pub ewe_sync: bool,
    pub ewe_conf: bool,
}

/// Look for them (a few `stat`s and `eep --version`): call it off the UI thread.
pub fn probe() -> Tools {
    let eep = places::tool_path("eep");
    Tools {
        seven_zip: misc::on_path("7z").is_some() || misc::on_path("7za").is_some(),
        komble: misc::on_path("komble").is_some(),
        eep_archives: eep.as_deref().is_some_and(apps::takes_archives),
        eep: eep.is_some(),
        ewe_sync: misc::ewe_sync_available(),
        ewe_conf: places::tool_path("ewe-conf").is_some(),
    }
}

/// A template for New file: its path and the name the menu shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub path: std::path::PathBuf,
    pub name: String,
}

/// The files of the Templates folder (`fs::templates`): off the UI thread.
pub fn templates(home: &Path) -> Vec<Template> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    ewe_files_core::fs::templates(home, &config)
        .into_iter()
        .map(|e| Template {
            path: e.path.into(),
            name: e.name,
        })
        .collect()
}
