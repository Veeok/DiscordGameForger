//! Colours, fonts and widget styling for the dark application theme.
//!
//! Every text colour below keeps at least 4.5:1 contrast against the fill it is
//! drawn on (C07); the fills themselves stay darker than the text so white
//! labels keep working on the primary and danger buttons (C38).

use std::sync::Arc;

use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use eframe::egui::{
    self, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Response, RichText, Stroke, TextStyle, Ui,
};

use crate::state::Level;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x0A, 0x0E, 0x17);
pub const PANEL: Color32 = Color32::from_rgb(0x11, 0x18, 0x27);
pub const INPUT: Color32 = Color32::from_rgb(0x18, 0x20, 0x32);
/// Outline of every input, checkbox and panel. At least 3:1 against [`PANEL`],
/// [`BACKGROUND`], [`INPUT`] and [`DISABLED_FILL`] (A12); the previous value was
/// 1.2:1.
pub const BORDER: Color32 = Color32::from_rgb(0x6B, 0x72, 0x80);
/// Alternating row fill for striped grids; close enough to [`PANEL`] to read as
/// one surface, far enough to separate two rows.
pub const STRIPE: Color32 = Color32::from_rgb(0x16, 0x1E, 0x2E);
pub const TEXT: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xF0);
pub const MUTED: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
pub const ACCENT: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
/// Primary button fill; white text is 5.93:1 (C07).
pub const PRIMARY: Color32 = Color32::from_rgb(0x03, 0x69, 0xA1);
/// Danger button fill; white text is 6.0:1 (C07).
pub const DANGER: Color32 = Color32::from_rgb(0xBE, 0x12, 0x3C);
pub const SELECTION: Color32 = Color32::from_rgb(0x03, 0x69, 0xA1);
/// Outline of a control on the selected-row fill, where [`BORDER`] is only
/// 1.23:1 and disappears (C3).
pub const SELECTION_BORDER: Color32 = TEXT;
pub const WARNING: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const NOTICE_ERROR: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
/// Fill and text of a filled button that cannot be pressed (C38).
pub const DISABLED_FILL: Color32 = Color32::from_rgb(0x1E, 0x29, 0x3B);
/// 5.7:1 on [`DISABLED_FILL`]; egui must not fade it a second time (A13).
pub const DISABLED_TEXT: Color32 = MUTED;

/// Font family of the accent headers ("Segoe UI Semibold" in the original).
pub const SEMIBOLD: &str = "semibold";
pub const BOLD: &str = "bold";

#[allow(dead_code)] // The title bar now takes its 13px/700 face from `ui::tokens::font`.
pub fn title_font(ctx: &egui::Context) -> FontId {
    let family = FontFamily::Name(BOLD.into());
    if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
        FontId::new(13.0, family)
    } else {
        FontId::proportional(13.0)
    }
}

const RADIUS: u8 = 4;
const BODY_SIZE: f32 = 13.0;
const MONO_SIZE: f32 = 12.0;
const SMALL_SIZE: f32 = 11.0;
const BUTTON_SIZE: egui::Vec2 = egui::Vec2::new(76.0, 24.0);

/// Colour of a status-bar notice for its level.
pub fn level_color(level: Level) -> Color32 {
    match level {
        Level::Info => TEXT,
        Level::Warn => WARNING,
        Level::Error => NOTICE_ERROR,
    }
}

/// A header font; falls back to the default family until [`apply`] has run
/// (egui panics on a family that has no fonts).
pub fn semibold(ctx: &egui::Context) -> FontId {
    let family = FontFamily::Name(SEMIBOLD.into());
    if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
        FontId::new(BODY_SIZE, family)
    } else {
        FontId::proportional(BODY_SIZE)
    }
}

pub fn header(text: impl Into<String>, ctx: &egui::Context) -> RichText {
    RichText::new(text).font(semibold(ctx)).color(ACCENT)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(MUTED)
}

/// Frame shared by every inner panel: a bordered card on the window background.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(8))
}

/// A filled button that keeps a visible disabled state and a hover highlight.
/// `reason` is the tooltip: why it is disabled, or what pressing it does (A9).
pub fn filled_button(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    enabled: bool,
    reason: &str,
) -> Response {
    let (fill, text_color, stroke) = if enabled {
        (fill, Color32::WHITE, Stroke::new(1.0, fill))
    } else {
        (DISABLED_FILL, DISABLED_TEXT, Stroke::new(1.0, BORDER))
    };
    let button = Button::new(RichText::new(text).color(text_color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(RADIUS)
        .min_size(BUTTON_SIZE);
    let response = ui.add_enabled(enabled, button);
    let response = if enabled {
        response.on_hover_text(reason)
    } else {
        response.on_disabled_hover_text(reason)
    };
    if enabled && response.hovered() {
        ui.painter().rect_filled(
            response.rect,
            CornerRadius::same(RADIUS),
            Color32::from_white_alpha(18),
        );
    }
    response
}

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
            .insert(TextStyle::Monospace, FontId::monospace(MONO_SIZE));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(SMALL_SIZE));
        style.spacing.item_spacing = egui::Vec2::new(8.0, 6.0);
        style.spacing.interact_size.y = 22.0;
        style.spacing.button_padding = egui::Vec2::new(10.0, 4.0);

        let visuals = &mut style.visuals;
        visuals.dark_mode = true;
        // A blinking caret repaints the whole window several times a second while the
        // search box has focus (measured 20–31 ms CPU/s vs 0 without); keep it steady.
        visuals.text_cursor.blink = false;
        // Disabled colours are hand-picked and already muted; letting egui fade them
        // again halved their contrast (A13).
        visuals.disabled_alpha = 1.0;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = INPUT;
        visuals.text_edit_bg_color = Some(INPUT);
        visuals.code_bg_color = INPUT;
        visuals.faint_bg_color = STRIPE;
        visuals.hyperlink_color = ACCENT;
        visuals.warn_fg_color = WARNING;
        visuals.error_fg_color = NOTICE_ERROR;
        visuals.window_corner_radius = CornerRadius::same(RADIUS);
        visuals.menu_corner_radius = CornerRadius::same(RADIUS);
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        // The focused search box is framed with the accent, never with a white
        // stroke (R01-F13).
        visuals.selection.bg_fill = SELECTION;
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = PANEL;
        widgets.noninteractive.weak_bg_fill = PANEL;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.bg_fill = INPUT;
            widget.weak_bg_fill = INPUT;
            widget.bg_stroke = Stroke::new(1.0, BORDER);
            widget.fg_stroke = Stroke::new(1.0, TEXT);
            widget.corner_radius = CornerRadius::same(RADIUS);
        }
        widgets.inactive.weak_bg_fill = PANEL;
        widgets.inactive.bg_fill = PANEL;
        widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
        widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);

        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(RADIUS);
        }
    });
}

/// Segoe UI / Segoe UI Semibold / Consolas from the Windows font folder, falling
/// back to egui's bundled fonts when a file is missing.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let load = |fonts: &mut FontDefinitions, key: &str, file: &str| -> bool {
        match crate::platform::read_font(file) {
            Some(bytes) => {
                fonts
                    .font_data
                    .insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            None => {
                log::warn!("Font {file} unavailable, using the bundled font");
                false
            }
        }
    };
    let ui = load(&mut fonts, "segoe-ui", "segoeui.ttf");
    let semibold = load(&mut fonts, "segoe-ui-semibold", "seguisb.ttf");
    let mono = load(&mut fonts, "consolas", "consola.ttf");
    let inter =
        load(&mut fonts, "inter", "Inter-Regular.ttf") || load(&mut fonts, "inter", "Inter.ttf");
    let inter_bold = load(&mut fonts, "inter-bold", "Inter-Bold.ttf");
    let segoe_bold = load(&mut fonts, "segoe-bold", "segoeuib.ttf");

    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    if ui {
        proportional.insert(0, "segoe-ui".to_owned());
    }
    if inter {
        proportional.insert(0, "inter".to_owned());
    }
    let mut semibold_family = proportional.clone();
    let mut bold_family = proportional.clone();
    if segoe_bold {
        bold_family.insert(0, "segoe-bold".to_owned());
    }
    if inter_bold {
        bold_family.insert(0, "inter-bold".to_owned());
    }
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_family);
    if semibold {
        semibold_family.insert(0, "segoe-ui-semibold".to_owned());
    }
    if inter_bold {
        semibold_family.insert(0, "inter-bold".to_owned());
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

/// Scripts the bundled fonts cannot draw; their names must fall back to a
/// Windows font (C41).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Hangul,
    Cjk,
}

/// The Windows font files that cover `script`, most preferred first.
fn fallback_files(script: Script) -> &'static [&'static str] {
    match script {
        Script::Hangul => &["malgunsl.ttf", "malgun.ttf"],
        Script::Cjk => &["msyhl.ttc", "msyh.ttc"],
    }
}

fn script_of(ch: char) -> Option<Script> {
    match ch as u32 {
        // Hangul Jamo, compatibility Jamo, Jamo extended, syllables.
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7AF => {
            Some(Script::Hangul)
        }
        // Kana, CJK unified ideographs (+ extensions A), compatibility ideographs.
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF => Some(Script::Cjk),
        _ => None,
    }
}

/// The first non-latin script `text` needs, if any.
fn needed_script(text: &str) -> Option<Script> {
    text.chars().find_map(script_of)
}

/// Loads the CJK/Hangul fallback the first time a name that needs it is about
/// to be drawn (C41). Never runs at startup, and only once per script.
pub fn ensure_cjk(ctx: &egui::Context, text: &str) {
    let Some(script) = needed_script(text) else {
        return;
    };
    let key = egui::Id::new(("cjk-fallback", script as u8));
    if ctx.data(|data| data.get_temp::<bool>(key)).unwrap_or(false) {
        return;
    }
    // Mark first: a missing font file must not retry every frame.
    ctx.data_mut(|data| data.insert_temp(key, true));

    let Some((file, bytes)) = fallback_files(script)
        .iter()
        .find_map(|file| crate::platform::read_font(file).map(|bytes| (*file, bytes)))
    else {
        log::warn!("No system fallback font for {script:?} found");
        return;
    };
    let name = format!("cjk-{file}");
    let families = vec![
        InsertFontFamily {
            family: FontFamily::Name(SEMIBOLD.into()),
            priority: FontPriority::Lowest,
        },
        InsertFontFamily {
            family: FontFamily::Monospace,
            priority: FontPriority::Lowest,
        },
        InsertFontFamily {
            family: FontFamily::Proportional,
            priority: FontPriority::Lowest,
        },
    ];
    ctx.add_font(FontInsert::new(
        &name,
        FontData::from_owned(bytes),
        families,
    ));
    log::info!("Loaded the {file} fallback font for {script:?} game names.");
    // The font becomes active at the start of the next pass.
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.x relative-luminance contrast ratio.
    fn contrast_ratio(first: Color32, second: Color32) -> f32 {
        fn luminance(color: Color32) -> f32 {
            fn channel(value: u8) -> f32 {
                let value = f32::from(value) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            }
            0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
        }
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[test]
    fn outlines_are_at_least_three_to_one_against_their_backgrounds() {
        for background in [PANEL, BACKGROUND, INPUT, DISABLED_FILL] {
            let ratio = contrast_ratio(BORDER, background);
            assert!(ratio >= 3.0, "outline on {background:?} is {ratio:.2}:1");
        }
    }

    /// The per-row Stop button keeps its transparent fill, so its stroke is the
    /// only boundary; it must hold 3:1 against every row fill it sits on,
    /// including the selected row's [`SELECTION`] (C3).
    #[test]
    fn the_row_stop_outline_is_at_least_three_to_one_against_its_row_fill() {
        for (stroke, background) in [
            (BORDER, PANEL),
            (BORDER, STRIPE),
            (SELECTION_BORDER, SELECTION),
        ] {
            let ratio = contrast_ratio(stroke, background);
            assert!(
                ratio >= 3.0,
                "Stop outline on {background:?} is {ratio:.2}:1"
            );
        }
    }

    #[test]
    fn disabled_labels_stay_above_three_to_one() {
        let ratio = contrast_ratio(DISABLED_TEXT, DISABLED_FILL);
        assert!(ratio >= 3.0, "disabled label is {ratio:.2}:1");
    }

    #[test]
    fn egui_does_not_fade_disabled_widgets_a_second_time() {
        let ctx = egui::Context::default();
        apply(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            assert_eq!(ctx.style_of(theme).visuals.disabled_alpha, 1.0);
        }
    }

    #[test]
    fn latin_names_need_no_fallback_font() {
        for name in [
            "Team Fortress 2",
            "Sea of Stars",
            "Senran Kagura Bon Appétit!",
        ] {
            assert_eq!(needed_script(name), None, "{name}");
        }
    }

    #[test]
    fn hangul_and_cjk_names_are_detected() {
        assert_eq!(needed_script("리니지"), Some(Script::Hangul));
        assert_eq!(needed_script("한글"), Some(Script::Hangul));
        assert_eq!(needed_script("ブルーアーカイブ"), Some(Script::Cjk));
        assert_eq!(needed_script("蒼の彼方のフォーリズム"), Some(Script::Cjk));
        assert_eq!(needed_script("流亡黯道"), Some(Script::Cjk));
        // Latin text alone must not trigger a font load.
        assert_eq!(needed_script("Apex 리니지"), Some(Script::Hangul));
    }

    #[test]
    fn the_first_needed_script_wins() {
        assert_eq!(needed_script("abc蒼리"), Some(Script::Cjk));
    }

    #[test]
    fn fallback_files_are_ordered_by_preference() {
        assert_eq!(fallback_files(Script::Cjk), ["msyhl.ttc", "msyh.ttc"]);
        assert_eq!(
            fallback_files(Script::Hangul),
            ["malgunsl.ttf", "malgun.ttf"]
        );
    }
}
