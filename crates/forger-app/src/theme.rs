//! Colors, fonts and visuals matching the original WinForms dark theme.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};

pub const BACKGROUND: Color32 = Color32::from_rgb(10, 14, 23);
pub const PANEL: Color32 = Color32::from_rgb(17, 24, 39);
pub const INPUT: Color32 = Color32::from_rgb(24, 32, 50);
pub const TEXT: Color32 = Color32::from_rgb(226, 232, 240);
pub const ACCENT: Color32 = Color32::from_rgb(56, 189, 248);
pub const START: Color32 = Color32::from_rgb(14, 165, 233);
pub const STOP: Color32 = Color32::from_rgb(244, 63, 94);
pub const TOGGLE_LOG: Color32 = Color32::from_rgb(0, 192, 0);
pub const UPDATE: Color32 = Color32::from_rgb(251, 191, 36);

/// Font family for the accent labels ("Segoe UI Semibold" in the original).
pub const SEMIBOLD: &str = "semibold";

/// The accent-label font; falls back to the default family until [`apply`]'s fonts
/// are active (egui panics on an unbound family).
pub fn semibold(ctx: &egui::Context) -> FontId {
    let family = FontFamily::Name(SEMIBOLD.into());
    if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
        FontId::new(BODY_SIZE, family)
    } else {
        FontId::proportional(BODY_SIZE)
    }
}

/// WinForms 9 pt at 96 DPI.
const BODY_SIZE: f32 = 12.0;

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(BODY_SIZE));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(BODY_SIZE));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(BODY_SIZE));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(10.0));

        let visuals = &mut style.visuals;
        visuals.dark_mode = true;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = INPUT;
        visuals.faint_bg_color = PANEL;
        visuals.selection.bg_fill = START;
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.inactive.weak_bg_fill = PANEL;
        visuals.widgets.inactive.bg_fill = PANEL;
        visuals.widgets.hovered.weak_bg_fill = INPUT;
        visuals.widgets.hovered.bg_fill = INPUT;
    });
}

/// Segoe UI / Segoe UI Semibold / Consolas from the Windows font folder, falling back
/// to egui's bundled fonts when a file is missing.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");

    let mut load = |key: &str, file: &str| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts
                    .font_data
                    .insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            Err(e) => {
                log::warn!("Font {file} unavailable, using the bundled font: {e}");
                false
            }
        }
    };
    let ui = load("segoe-ui", "segoeui.ttf");
    let semibold = load("segoe-ui-semibold", "seguisb.ttf");
    let mono = load("consolas", "consola.ttf");

    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    if ui {
        proportional.insert(0, "segoe-ui".to_owned());
    }
    let mut semibold_family = proportional.clone();
    if semibold {
        semibold_family.insert(0, "segoe-ui-semibold".to_owned());
    }
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold_family);
    if mono {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consolas".to_owned());
    }
    fonts
}
