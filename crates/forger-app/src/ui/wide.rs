//! Wide three-pane layout matching the prototype without `.portrait` overrides.

use std::time::Instant;

use crate::state::{AppState, Level, Notice};
use eframe::egui::Key;

pub(crate) const BREAKPOINT: f32 = 880.0;
const MIN_PANE: f32 = 240.0;
const MAX_PANE: f32 = 440.0;
const COLLAPSE_AT: f32 = 120.0;
const KEYBOARD_STEP: f32 = 16.0;
const DEFAULT_WIDTHS: [f32; 2] = [300.0, 256.0];

pub(crate) fn is_wide(width: f32) -> bool {
    width >= BREAKPOINT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Library,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Resize {
    Collapsed,
    Open(f32),
}

#[derive(Clone, Copy, Debug)]
struct Panels {
    library_open: bool,
    running_open: bool,
    had_running: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            library_open: true,
            running_open: false,
            had_running: false,
        }
    }
}

impl Panels {
    fn open(&mut self, panel: Panel, open: bool) {
        match panel {
            Panel::Library => self.library_open = open,
            Panel::Running => self.running_open = open,
        }
    }

    fn is_open(self, panel: Panel) -> bool {
        match panel {
            Panel::Library => self.library_open,
            Panel::Running => self.running_open,
        }
    }
}

fn resized_width(base: f32, delta: f32) -> Resize {
    let requested = base + delta;
    if requested < COLLAPSE_AT {
        Resize::Collapsed
    } else {
        Resize::Open(requested.clamp(MIN_PANE, MAX_PANE))
    }
}

fn keyboard_resize(width: f32, open: bool, panel: Panel, key: Key) -> Option<Resize> {
    let direction = match key {
        Key::ArrowLeft => -1.0,
        Key::ArrowRight => 1.0,
        _ => return None,
    };
    if !open {
        return Some(Resize::Open(MIN_PANE));
    }
    let sign = match panel {
        Panel::Library => 1.0,
        Panel::Running => -1.0,
    };
    Some(resized_width(width, sign * direction * KEYBOARD_STEP))
}

fn reset_widths(state: &mut AppState) {
    state.prefs.panel_widths = DEFAULT_WIDTHS;
    state.notice = Some(Notice {
        level: Level::Info,
        text: "Panel widths reset".to_owned(),
        at: Instant::now(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;
    use crate::state::{AppDirs, AppState};
    use eframe::egui::Key;

    #[test]
    fn layout_breakpoint_is_880_pixels() {
        assert!(!is_wide(879.99));
        assert!(is_wide(880.0));
    }

    #[test]
    fn open_panel_changes_only_the_requested_pane() {
        let mut panels = Panels::default();
        panels.open(Panel::Running, true);
        assert!(panels.library_open);
        assert!(panels.running_open);
        panels.open(Panel::Library, false);
        assert!(!panels.library_open);
        assert!(panels.running_open);
    }

    #[test]
    fn gutter_drag_clamps_saved_width_to_240_through_440() {
        assert_eq!(resized_width(300.0, -200.0), Resize::Collapsed);
        assert_eq!(resized_width(300.0, -70.0), Resize::Open(240.0));
        assert_eq!(resized_width(300.0, 200.0), Resize::Open(440.0));
    }

    #[test]
    fn keyboard_resize_uses_sixteen_pixel_steps_and_panel_direction() {
        assert_eq!(
            keyboard_resize(300.0, true, Panel::Library, Key::ArrowRight),
            Some(Resize::Open(316.0))
        );
        assert_eq!(
            keyboard_resize(300.0, true, Panel::Running, Key::ArrowRight),
            Some(Resize::Open(284.0))
        );
        assert_eq!(
            keyboard_resize(300.0, false, Panel::Running, Key::ArrowLeft),
            Some(Resize::Open(240.0))
        );
    }

    #[test]
    fn pane_widths_persist_through_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let mut prefs = Prefs {
            panel_widths: [344.0, 272.0],
            ..Prefs::default()
        };
        prefs.save(&path).unwrap();
        prefs = Prefs::load(&path);
        assert_eq!(prefs.panel_widths, [344.0, 272.0]);
    }

    #[test]
    fn reset_restores_default_widths_and_shows_the_prototype_toast() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.prefs.panel_widths = [440.0, 240.0];
        reset_widths(&mut state);
        assert_eq!(state.prefs.panel_widths, [300.0, 256.0]);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("Panel widths reset")
        );
    }
}
