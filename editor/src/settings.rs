//! The editor's own settings in `%APPDATA%\VodkaEdit`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub mod_folder: Option<PathBuf>,
    /// The centre shows the 2D plan instead of the 3D view.
    #[serde(default)]
    pub plan_view: bool,
    /// Map tiles within this distance of the 3D camera are shown in full
    /// detail, metres (`None`: [`crate::mapscan::DEFAULT_RADIUS`]).
    #[serde(default)]
    pub map_detail_radius: Option<f64>,
}

/// The range the detail radius setting may take, metres.
pub const DETAIL_RADIUS_RANGE: std::ops::RangeInclusive<f64> = 100.0..=1500.0;

impl Settings {
    pub fn detail_radius(&self) -> f64 {
        match self.map_detail_radius {
            Some(r) if r.is_finite() => r.clamp(*DETAIL_RADIUS_RANGE.start(), *DETAIL_RADIUS_RANGE.end()),
            _ => crate::mapscan::DEFAULT_RADIUS,
        }
    }
}

/// `%APPDATA%\VodkaEdit` (or the platform's config folder elsewhere).
pub fn app_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("VODKAEDIT_CONFIG_DIR") {
        return Some(PathBuf::from(dir)).filter(|p| p.is_absolute());
    }
    dirs::config_dir().map(|d| d.join("VodkaEdit"))
}

pub fn settings_file() -> Option<PathBuf> {
    app_dir().map(|d| d.join("settings.json"))
}

pub fn user_library_file() -> Option<PathBuf> {
    app_dir().map(|d| d.join("props-user.json"))
}

impl Settings {
    pub fn load() -> Settings {
        settings_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = settings_file().ok_or("no settings folder on this system")?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())? + "\n";
        crate::model::write_atomic(&path, &text).map_err(|e| e.to_string())
    }
}
