//! Persisted native UI preferences. Invalid data must never prevent startup.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Appearance,
    pub reduce_motion: bool,
    pub auto_open_running: bool,
    pub auto_update_check: bool,
    /// Ask before closing while a game is still showing on Discord.
    pub confirm_close: bool,
    pub panel_widths: [f32; 2],
    pub window_size: [f32; 2],
    pub goals: BTreeMap<String, u16>,
    /// The file exists but could not be read at startup (an AV scan, a lock):
    /// this session runs on defaults and never writes over it.
    #[serde(skip)]
    pub keep_file: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Appearance::System,
            reduce_motion: false,
            auto_open_running: true,
            auto_update_check: true,
            confirm_close: true,
            panel_widths: [300.0, 256.0],
            window_size: [400.0, 640.0],
            goals: BTreeMap::new(),
            keep_file: false,
        }
    }
}

impl Prefs {
    pub fn load(path: &Path) -> Self {
        let mut prefs: Self = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                // Defaults are saved over the file at exit; keep the unreadable copy
                // (and its per-game goals) beside it instead of losing it.
                log::warn!(
                    "Settings in {} are unreadable ({error}); kept as .bak",
                    path.display()
                );
                let _ = fs::rename(path, path.with_extension("json.bak"));
                Self::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                log::warn!(
                    "Cannot read the settings in {} ({error}); using defaults and leaving the file as it is",
                    path.display()
                );
                Self {
                    keep_file: true,
                    ..Self::default()
                }
            }
        };
        prefs.normalize();
        prefs
    }

    fn normalize(&mut self) {
        for width in &mut self.panel_widths {
            *width = if width.is_finite() {
                width.clamp(240.0, 440.0)
            } else {
                300.0
            };
        }
        for (size, (min, max)) in self
            .window_size
            .iter_mut()
            .zip([(320.0, 3840.0), (420.0, 2160.0)])
        {
            *size = if size.is_finite() {
                size.clamp(min, max)
            } else {
                min
            };
        }
        self.goals
            .retain(|_, minutes| (1..=10080).contains(minutes));
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.keep_file {
            return Err(io::Error::other(
                "the settings file could not be read at startup, so it is left as it is",
            ));
        }
        let mut normalized = self.clone();
        normalized.normalize();
        let bytes = serde_json::to_vec_pretty(&normalized).map_err(io::Error::other)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        let temp = std::path::PathBuf::from(temp);
        if let Err(error) = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path)) {
            let _ = fs::remove_file(temp);
            return Err(error);
        }
        Ok(())
    }

    pub fn motion_seconds(&self, duration: f32, system_reduced: bool) -> f32 {
        if self.reduce_motion || system_reduced {
            0.0
        } else {
            duration
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_corrupt_files_use_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        assert_eq!(Prefs::load(&path), Prefs::default());
        std::fs::write(&path, b"{broken").unwrap();
        assert_eq!(Prefs::load(&path), Prefs::default());
    }

    #[test]
    fn confirm_before_closing_defaults_on() {
        assert!(Prefs::default().confirm_close);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        fs::write(&path, br#"{"theme":"dark"}"#).unwrap();
        assert!(
            Prefs::load(&path).confirm_close,
            "older files keep the default"
        );
        fs::write(&path, br#"{"confirm_close":false}"#).unwrap();
        assert!(!Prefs::load(&path).confirm_close);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_overwritten() {
        // An AV scan holding preferences.json at startup must not cost the user
        // their settings: the session runs on defaults and leaves the file alone.
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let original = br#"{"theme":"dark","goals":{"1":30}}"#;
        fs::write(&path, original).unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let prefs = Prefs::load(&path);
        drop(lock);

        assert_eq!(prefs.theme, Appearance::System, "defaults for this session");
        assert!(
            prefs.save(&path).is_err(),
            "the save reports that it was skipped"
        );
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn a_corrupt_file_is_kept_as_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        fs::write(&path, br#"{"theme":"oled"}"#).unwrap();

        assert_eq!(Prefs::load(&path), Prefs::default());
        assert_eq!(
            fs::read(dir.path().join("preferences.json.bak")).unwrap(),
            br#"{"theme":"oled"}"#,
            "per-game goals in an unreadable file must not be lost"
        );
    }

    #[test]
    fn a_missing_file_makes_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");

        assert_eq!(Prefs::load(&path), Prefs::default());
        assert!(!dir.path().join("preferences.json.bak").exists());
    }

    #[test]
    fn switches_theme_goals_and_sizes_round_trip_and_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/preferences.json");
        let mut prefs = Prefs::default();
        prefs.save(&path).unwrap();
        prefs.theme = Appearance::Dark;
        prefs.reduce_motion = true;
        prefs.auto_open_running = false;
        prefs.auto_update_check = false;
        prefs.panel_widths = [340.0, 280.0];
        prefs.window_size = [420.0, 680.0];
        prefs.goals.insert("123".into(), 17);
        prefs.save(&path).unwrap();
        assert_eq!(Prefs::load(&path), prefs);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn partial_preferences_keep_defaults_and_invalid_ranges_are_normalized() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, br#"{"panel_widths":[0,9999],"window_size":[1,999999],"goals":{"a":0,"b":10081,"c":10080}}"#).unwrap();
        let prefs = Prefs::load(&path);
        assert_eq!(prefs.panel_widths, [240.0, 440.0]);
        assert_eq!(prefs.window_size, [320.0, 2160.0]);
        assert_eq!(prefs.goals.len(), 1);
        assert_eq!(prefs.goals["c"], 10080);
        assert!(prefs.auto_update_check);
    }

    #[test]
    fn reduced_motion_always_wins_over_requested_duration() {
        let mut prefs = Prefs::default();
        assert_eq!(prefs.motion_seconds(0.24, false), 0.24);
        assert_eq!(prefs.motion_seconds(0.24, true), 0.0);
        prefs.reduce_motion = true;
        assert_eq!(prefs.motion_seconds(0.24, false), 0.0);
    }
}
