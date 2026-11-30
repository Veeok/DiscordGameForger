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

// ---------- Embedded Inter (SIL OFL, see `assets/fonts/OFL.txt`) ----------
//
// The four static faces the prototype's CSS asks for are subset to Basic Latin,
// Latin-1, Latin Extended-A/B, the combining diacritics, Latin Extended
// Additional, U+00B7, General Punctuation, the arrow block and U+2026, with
// every layout feature kept (kerning, `mark`/`mkmk`). ~210 KB each.

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");

/// The embedded faces in `tokens::Weight` order: the family name each one
/// registers under (see `tokens::Weight::family`) and its data.
const INTER_FACES: [(&str, &[u8]); 4] = [
    ("inter-400", INTER_REGULAR),
    ("inter-500", INTER_MEDIUM),
    ("inter-600", INTER_SEMIBOLD),
    ("inter-700", INTER_BOLD),
];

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

/// Segoe UI for the glyphs the Latin subset lacks, then egui's bundled fonts
/// (which carry the emoji faces). Inter itself is embedded, see
/// [`INTER_FACES`].
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (key, bytes) in INTER_FACES {
        fonts
            .font_data
            .insert(key.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let load = |fonts: &mut FontDefinitions, key: &str, file: &str| -> bool {
        match crate::platform::read_font(file) {
            Some(bytes) => {
                fonts
                    .font_data
                    .insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            None => {
                log::debug!("Font {file} unavailable, using the embedded fallbacks");
                false
            }
        }
    };
    let ui = load(&mut fonts, "segoe-ui", "segoeui.ttf");
    let semibold = load(&mut fonts, "segoe-ui-semibold", "seguisb.ttf");
    let bold = load(&mut fonts, "segoe-bold", "segoeuib.ttf");
    let cascadia = load(&mut fonts, "cascadia-mono", "CascadiaMono.ttf");
    let consolas = load(&mut fonts, "consolas", "consola.ttf");

    // What sits behind Inter: Segoe UI, then the bundled proportional chain that
    // egui already registered (emoji and any glyph outside the Latin subset).
    let mut behind = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if ui {
        behind.insert(0, "segoe-ui".to_owned());
    }

    // One family per weight: egui cannot synthesise weights, so the CSS weights
    // become families named exactly what `tokens::Weight::family` asks for.
    for (index, (key, _)) in INTER_FACES.iter().enumerate() {
        let mut chain = behind.clone();
        match index {
            2 if semibold => chain.insert(0, "segoe-ui-semibold".to_owned()),
            3 if bold => chain.insert(0, "segoe-bold".to_owned()),
            _ => {}
        }
        chain.insert(0, (*key).to_owned());
        fonts
            .families
            .insert(FontFamily::Name((*key).into()), chain);
    }
    // The body face is Inter 400 (`--font-body` starts with "Inter").
    let regular = fonts.families[&FontFamily::Name(INTER_FACES[0].0.into())].clone();
    fonts.families.insert(FontFamily::Proportional, regular);
    // Legacy header families, kept for `theme::semibold` and `title_font`.
    for (weight, name) in [(2, SEMIBOLD), (3, BOLD)] {
        let chain = fonts.families[&FontFamily::Name(INTER_FACES[weight].0.into())].clone();
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }

    // `--font-mono: Cascadia Mono, Consolas, monospace`.
    let mut mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    if consolas {
        mono.insert(0, "consolas".to_owned());
    }
    if cascadia {
        mono.insert(0, "cascadia-mono".to_owned());
    }
    fonts.families.insert(FontFamily::Monospace, mono);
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

/// The families the lazily loaded CJK/Hangul face is appended to: every family
/// the app draws text with, so a Korean or Japanese name works at any weight.
fn cjk_families() -> Vec<InsertFontFamily> {
    let mut families = vec![
        FontFamily::Proportional,
        FontFamily::Monospace,
        FontFamily::Name(SEMIBOLD.into()),
        FontFamily::Name(BOLD.into()),
    ];
    families.extend(
        INTER_FACES
            .iter()
            .map(|(key, _)| FontFamily::Name((*key).into())),
    );
    families
        .into_iter()
        .map(|family| InsertFontFamily {
            family,
            priority: FontPriority::Lowest,
        })
        .collect()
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
    ctx.add_font(FontInsert::new(
        &name,
        FontData::from_owned(bytes),
        cjk_families(),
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

    // ---------- Embedded Inter ----------

    /// The licence shipped beside the faces; the OFL requires it to travel with
    /// the fonts (and `tools/parity-check.mjs foundation` looks for it).
    const OFL: &str = include_str!("../assets/fonts/OFL.txt");

    fn read_u16(font: &[u8], offset: usize) -> u16 {
        u16::from_be_bytes([font[offset], font[offset + 1]])
    }

    fn read_u32(font: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes([
            font[offset],
            font[offset + 1],
            font[offset + 2],
            font[offset + 3],
        ])
    }

    /// Offset of a table in a TrueType file's table directory.
    fn sfnt_table(font: &[u8], tag: &[u8; 4]) -> Option<usize> {
        let count = read_u16(font, 4) as usize;
        (0..count)
            .map(|index| 12 + index * 16)
            .find(|record| &font[*record..*record + 4] == tag)
            .map(|record| read_u32(font, record + 8) as usize)
    }

    /// `OS/2.usWeightClass`: 400 for Regular, 700 for Bold.
    fn weight_class(font: &[u8]) -> Option<u16> {
        sfnt_table(font, b"OS/2").map(|table| read_u16(font, table + 4))
    }

    /// A `name` table string for the Windows English record.
    fn win_name(font: &[u8], wanted: u16) -> Option<String> {
        let name = sfnt_table(font, b"name")?;
        let (count, strings) = (
            read_u16(font, name + 2) as usize,
            name + read_u16(font, name + 4) as usize,
        );
        (0..count).find_map(|index| {
            let record = name + 6 + index * 12;
            let (platform, encoding, language, id) = (
                read_u16(font, record),
                read_u16(font, record + 2),
                read_u16(font, record + 4),
                read_u16(font, record + 6),
            );
            if (platform, encoding, language, id) != (3, 1, 0x409, wanted) {
                return None;
            }
            let (length, offset) = (
                read_u16(font, record + 8) as usize,
                strings + read_u16(font, record + 10) as usize,
            );
            let units = font[offset..offset + length]
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>();
            Some(String::from_utf16_lossy(&units))
        })
    }

    /// The typographic family (name ID 16) when the face carries one; the static
    /// Inter weights name themselves "Inter Medium", "Inter SemiBold" in ID 1.
    fn family_name(font: &[u8]) -> Option<String> {
        win_name(font, 16).or_else(|| win_name(font, 1))
    }

    #[test]
    fn inter_weights_are_registered() {
        let fonts = fonts();
        for ((key, bytes), weight) in INTER_FACES.iter().zip([400u16, 500, 600, 700]) {
            let family = FontFamily::Name((*key).into());
            let chain = fonts
                .families
                .get(&family)
                .unwrap_or_else(|| panic!("no {key} family"));
            assert_eq!(chain.first().map(String::as_str), Some(*key), "{key}");
            let data = fonts
                .font_data
                .get(*key)
                .unwrap_or_else(|| panic!("no {key} font data"));
            assert_eq!(
                data.font.as_ref(),
                *bytes,
                "{key} is not its own embedded face"
            );
            assert_eq!(family_name(bytes).as_deref(), Some("Inter"), "{key}");
            assert_eq!(weight_class(bytes), Some(weight), "{key}");
        }
    }

    #[test]
    fn the_licence_ships_with_the_faces() {
        assert!(
            OFL.contains("SIL Open Font License"),
            "OFL.txt is not the OFL"
        );
        assert!(OFL.contains("The Inter Project Authors"));
    }

    #[test]
    fn proportional_starts_with_inter() {
        let fonts = fonts();
        let chain = fonts
            .families
            .get(&FontFamily::Proportional)
            .expect("proportional family");
        assert_eq!(chain.first().map(String::as_str), Some("inter-400"));
        assert_eq!(
            chain.iter().filter(|face| *face == "inter-400").count(),
            1,
            "inter-400 is listed twice"
        );
        // Everything after Inter resolves to a face that was registered too.
        for face in chain.iter().skip(1) {
            assert!(fonts.font_data.contains_key(face), "{face} is not loaded");
        }
    }

    #[test]
    fn mono_prefers_cascadia_over_consolas_and_the_bundled_face() {
        let fonts = fonts();
        let mono = fonts
            .families
            .get(&FontFamily::Monospace)
            .expect("monospace family");
        let position = |name: &str| mono.iter().position(|face| face == name);
        if let (Some(cascadia), Some(consolas)) = (position("cascadia-mono"), position("consolas"))
        {
            assert!(cascadia < consolas, "Consolas comes before Cascadia Mono");
        }
        if let Some(bundled) = position("Hack") {
            assert!(
                position("consolas").is_none_or(|consolas| consolas < bundled),
                "the bundled mono face must come last"
            );
        }
    }

    #[test]
    fn the_embedded_faces_measure_text() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut widths = Vec::new();
        let mut resolved = Vec::new();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx();
            for (key, _) in INTER_FACES {
                widths.push(ctx.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(
                            "Running 12:34".to_owned(),
                            FontId::new(13.0, FontFamily::Name(key.into())),
                            Color32::WHITE,
                        )
                        .size()
                        .x
                }));
            }
            // `tokens::font` finds the families `apply` registered, so every
            // weight the components ask for resolves to its own face.
            for weight in [
                crate::ui::tokens::Weight::Regular,
                crate::ui::tokens::Weight::Medium,
                crate::ui::tokens::Weight::SemiBold,
                crate::ui::tokens::Weight::Bold,
            ] {
                resolved.push(crate::ui::tokens::font(ctx, 13.0, weight));
            }
        });
        assert!(widths.iter().all(|width| *width > 20.0), "{widths:?}");
        // A heavier face is never narrower than a lighter one.
        assert!(
            widths.windows(2).all(|pair| pair[0] <= pair[1]),
            "{widths:?}"
        );
        assert!(widths[3] > widths[0], "{widths:?}");
        let families = resolved
            .iter()
            .map(|font| font.family.clone())
            .collect::<Vec<_>>();
        assert_eq!(families.len(), 4);
        for (font, (key, _)) in resolved.iter().zip(INTER_FACES) {
            assert_eq!(
                font.family,
                FontFamily::Name(key.into()),
                "tokens::font fell back to {}",
                key
            );
        }
    }

    /// Whether the face's `cmap` maps `c` (format 4 and format 12 subtables, the
    /// two Inter ships).
    fn has_codepoint(font: &[u8], c: u32) -> bool {
        let Some(cmap) = sfnt_table(font, b"cmap") else {
            return false;
        };
        let count = read_u16(font, cmap + 2) as usize;
        (0..count).any(|index| {
            let record = cmap + 4 + index * 8;
            let table = cmap + read_u32(font, record + 4) as usize;
            match read_u16(font, table) {
                4 => in_format_4(font, table, c),
                12 => in_format_12(font, table, c),
                _ => false,
            }
        })
    }

    /// `cmap` subtable format 4: segmented mapping of the BMP.
    fn in_format_4(font: &[u8], table: usize, c: u32) -> bool {
        let Ok(c) = u16::try_from(c) else {
            return false;
        };
        let segments = read_u16(font, table + 6) as usize / 2;
        let ends = table + 14;
        let starts = ends + segments * 2 + 2; // + reservedPad
        let deltas = starts + segments * 2;
        let ranges = deltas + segments * 2;
        (0..segments).any(|segment| {
            let (start, end) = (
                read_u16(font, starts + segment * 2),
                read_u16(font, ends + segment * 2),
            );
            if c < start || c > end {
                return false;
            }
            let delta = read_u16(font, deltas + segment * 2) as i32;
            let range = read_u16(font, ranges + segment * 2) as usize;
            let glyph = if range == 0 {
                (i32::from(c) + delta) as u16
            } else {
                let at = ranges + segment * 2 + range + (c - start) as usize * 2;
                let glyph = read_u16(font, at);
                if glyph == 0 {
                    0
                } else {
                    (i32::from(glyph) + delta) as u16
                }
            };
            glyph != 0
        })
    }

    /// `cmap` subtable format 12: sequential map groups over the whole repertoire.
    fn in_format_12(font: &[u8], table: usize, c: u32) -> bool {
        let groups = read_u32(font, table + 12) as usize;
        (0..groups).any(|group| {
            let at = table + 16 + group * 12;
            (read_u32(font, at)..=read_u32(font, at + 4)).contains(&c)
        })
    }

    /// Discord carries Polish, Czech, Turkish, Romanian and Vietnamese names; a
    /// glyph missing from Inter 400 would silently fall back to Segoe UI and look
    /// foreign mid-word, so the embedded face must cover Latin Extended-A/B,
    /// Latin Extended Additional and the combining diacritics.
    #[test]
    fn latin_extended_names_need_no_fallback() {
        for name in [
            "Łódź Ștefan Đức",
            "Žluťoučký kůň",
            "İstanbul Şişli Ğüşi",
            "Ploiești Țuț",
            "Nguyễn Thị Ánh Đặng",
            // Decomposed: base letters plus combining marks, not the precomposed
            // Latin Extended Additional forms.
            "Ło\u{0301}dz\u{0301} So\u{031B}fn",
        ] {
            for ch in name.chars().filter(|ch| !ch.is_whitespace()) {
                assert!(
                    has_codepoint(INTER_REGULAR, ch as u32),
                    "U+{:04X} of {name} is not in Inter 400",
                    ch as u32
                );
            }
        }
        // The whole family can shape the sample end to end.
        let ctx = egui::Context::default();
        apply(&ctx);
        let sample = FontId::new(13.0, FontFamily::Name("inter-400".into()));
        let mut drawn = false;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            drawn = ui
                .ctx()
                .fonts_mut(|fonts| fonts.has_glyphs(&sample, "Łódź Ștefan Đức"));
        });
        assert!(drawn, "inter-400 cannot draw Łódź Ștefan Đức");
    }

    #[test]
    fn cjk_fallback_still_present() {
        // The bundled proportional chain stays behind Inter, so emoji and any
        // glyph the Latin subset lacks still draw.
        let fonts = fonts();
        let chain = &fonts.families[&FontFamily::Proportional];
        assert!(chain.len() > 1, "Inter has nothing behind it");
        assert!(
            chain.iter().skip(1).any(|face| face == "NotoEmoji-Regular"),
            "the bundled emoji fallback was dropped"
        );
        // And the lazy system CJK/Hangul face is appended to every text family.
        let families = cjk_families()
            .into_iter()
            .map(|insert| insert.family)
            .collect::<Vec<_>>();
        for expected in [
            FontFamily::Proportional,
            FontFamily::Monospace,
            FontFamily::Name(SEMIBOLD.into()),
            FontFamily::Name(BOLD.into()),
            FontFamily::Name("inter-400".into()),
            FontFamily::Name("inter-500".into()),
            FontFamily::Name("inter-600".into()),
            FontFamily::Name("inter-700".into()),
        ] {
            assert!(
                families.contains(&expected),
                "{expected} is missing from the CJK fallback list"
            );
        }
    }
}
