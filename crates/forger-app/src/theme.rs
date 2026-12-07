//! Colours, fonts and widget styling for the dark application theme.
//!
//! Every text colour below keeps at least 4.5:1 contrast against the fill it is
//! drawn on (C07); the fills themselves stay darker than the text so white
//! labels keep working on the primary and danger buttons (C38).

use std::sync::Arc;

use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x0A, 0x0E, 0x17);
pub const PANEL: Color32 = Color32::from_rgb(0x11, 0x18, 0x27);
pub const INPUT: Color32 = Color32::from_rgb(0x18, 0x20, 0x32);
/// Outline of every input, checkbox and panel. At least 3:1 against [`PANEL`],
/// [`BACKGROUND`] and [`INPUT`] (A12); the previous value was 1.2:1.
pub const BORDER: Color32 = Color32::from_rgb(0x6B, 0x72, 0x80);
/// Alternating row fill for striped grids; close enough to [`PANEL`] to read as
/// one surface, far enough to separate two rows.
pub const STRIPE: Color32 = Color32::from_rgb(0x16, 0x1E, 0x2E);
pub const TEXT: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xF0);
pub const MUTED: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
pub const ACCENT: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
pub const SELECTION: Color32 = Color32::from_rgb(0x03, 0x69, 0xA1);
pub const WARNING: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const NOTICE_ERROR: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

/// Font family of the accent headers ("Segoe UI Semibold" in the original).
pub const SEMIBOLD: &str = "semibold";
pub const BOLD: &str = "bold";

// ---------- Embedded Inter (SIL OFL, see `assets/fonts/OFL.txt`) ----------
//
// The three static faces the prototype loads (Inter 400/500/600, L15; its CSS 700
// renders as 600) are subset to Basic Latin, Latin-1, Latin Extended-A/B, the
// combining diacritics, Latin Extended Additional, U+00B7, General Punctuation,
// the arrow block and U+2026, with every layout feature kept (kerning,
// `mark`/`mkmk`). ~210 KB each.

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

/// The embedded faces in `tokens::Weight` order: the family name each one
/// registers under (see `tokens::Weight::family`) and its data.
const INTER_FACES: [(&str, &[u8]); 3] = [
    ("inter-400", INTER_REGULAR),
    ("inter-500", INTER_MEDIUM),
    ("inter-600", INTER_SEMIBOLD),
];

const RADIUS: u8 = 4;
const BODY_SIZE: f32 = 13.0;
const MONO_SIZE: f32 = 12.0;
const SMALL_SIZE: f32 = 11.0;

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
    let mut fonts = FontDefinitions::empty();
    for (key, bytes) in INTER_FACES {
        fonts
            .font_data
            .insert(key.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let load = |fonts: &mut FontDefinitions, key: &str, file: &str| -> bool {
        match crate::platform::read_font_static(file) {
            Some(bytes) => {
                fonts
                    .font_data
                    .insert(key.to_owned(), Arc::new(FontData::from_static(bytes)));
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
    let cascadia = load(&mut fonts, "cascadia-mono", "CascadiaMono.ttf");
    // Behind Cascadia Mono, Consolas would never draw a glyph.
    let consolas = !cascadia && load(&mut fonts, "consolas", "consola.ttf");

    // What sits behind Inter: Segoe UI. Emoji, symbols and CJK/Hangul load from
    // Windows the first time a name needs them (`ensure_cjk`).
    let behind: Vec<String> = if ui {
        vec!["segoe-ui".to_owned()]
    } else {
        Vec::new()
    };

    // One family per weight: egui cannot synthesise weights, so the CSS weights
    // become families named exactly what `tokens::Weight::family` asks for.
    for (index, (key, _)) in INTER_FACES.iter().enumerate() {
        let mut chain = behind.clone();
        if index == 2 && semibold {
            chain.insert(0, "segoe-ui-semibold".to_owned());
        }
        chain.insert(0, (*key).to_owned());
        fonts
            .families
            .insert(FontFamily::Name((*key).into()), chain);
    }
    // The body face is Inter 400 (`--font-body` starts with "Inter").
    let regular = fonts.families[&FontFamily::Name(INTER_FACES[0].0.into())].clone();
    fonts.families.insert(FontFamily::Proportional, regular);
    // Legacy header families, kept for `theme::semibold` and `title_font`; `bold`
    // is Inter 600 like every CSS 700 in the prototype.
    for (weight, name) in [(2, SEMIBOLD), (2, BOLD)] {
        let chain = fonts.families[&FontFamily::Name(INTER_FACES[weight].0.into())].clone();
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }

    // `--font-mono: Cascadia Mono, Consolas, monospace`, then the body chain so
    // the family is never empty.
    let mut mono = Vec::new();
    if cascadia {
        mono.push("cascadia-mono".to_owned());
    } else if consolas {
        mono.push("consolas".to_owned());
    }
    mono.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(FontFamily::Monospace, mono);
    fonts
}

/// Scripts the bundled fonts cannot draw; their names must fall back to a
/// Windows font (C41).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Hangul,
    Cjk,
    /// Symbols and emoji, which egui's bundled emoji faces used to cover.
    Symbol,
}

/// The Windows font files that cover `script`, most preferred first.
fn fallback_files(script: Script) -> &'static [&'static str] {
    match script {
        Script::Hangul => &["malgunsl.ttf", "malgun.ttf"],
        Script::Cjk => &["msyhl.ttc", "msyh.ttc"],
        Script::Symbol => &["seguisym.ttf", "seguiemj.ttf"],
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
        // Misc technical, misc symbols, dingbats, misc symbols and arrows, and the
        // supplementary emoji/pictograph planes.
        0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x1F000..=0x1FAFF => {
            Some(Script::Symbol)
        }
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

/// Loads the CJK/Hangul/symbol fallbacks the first time a name that needs one is
/// about to be drawn (C41). Never runs at startup, and only once per script.
pub fn ensure_cjk(ctx: &egui::Context, text: &str) {
    if needed_script(text).is_none() {
        return;
    }
    let mut seen = [false; 3];
    for script in text.chars().filter_map(script_of) {
        if !std::mem::replace(&mut seen[script as usize], true) {
            ensure_script(ctx, script);
        }
    }
}

fn ensure_script(ctx: &egui::Context, script: Script) {
    let key = egui::Id::new(("cjk-fallback", script as u8));
    if ctx.data(|data| data.get_temp::<bool>(key)).unwrap_or(false) {
        return;
    }
    // Mark first: a missing font file must not retry every frame.
    ctx.data_mut(|data| data.insert_temp(key, true));

    let Some((file, bytes)) = fallback_files(script)
        .iter()
        .find_map(|file| crate::platform::read_font_static(file).map(|bytes| (*file, bytes)))
    else {
        log::warn!("No system fallback font for {script:?} found");
        return;
    };
    let name = format!("cjk-{file}");
    ctx.add_font(FontInsert::new(
        &name,
        FontData::from_static(bytes),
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
        for background in [PANEL, BACKGROUND, INPUT] {
            let ratio = contrast_ratio(BORDER, background);
            assert!(ratio >= 3.0, "outline on {background:?} is {ratio:.2}:1");
        }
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
        for ((key, bytes), weight) in INTER_FACES.iter().zip([400u16, 500, 600]) {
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
    fn bold_renders_as_semibold() {
        // The prototype loads Inter 400/500/600 only (L15), so its CSS 700 renders as 600.
        use crate::ui::tokens::Weight;
        assert_eq!(Weight::Bold.family(), Weight::SemiBold.family());
        assert!(
            !fonts().font_data.contains_key("inter-700"),
            "an Inter 700 face is still shipped"
        );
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
        // Inter is the last resort, so the family is never empty.
        assert!(mono.iter().any(|face| face == "inter-400"), "{mono:?}");
        let inter = position("inter-400").unwrap();
        for face in ["cascadia-mono", "consolas"] {
            assert!(position(face).is_none_or(|at| at < inter), "{mono:?}");
        }
    }

    #[test]
    fn consolas_loads_only_without_cascadia() {
        let fonts = fonts();
        assert!(
            !(fonts.font_data.contains_key("cascadia-mono")
                && fonts.font_data.contains_key("consolas")),
            "Consolas is unreachable behind Cascadia Mono"
        );
    }

    #[test]
    fn no_bundled_egui_faces() {
        let fonts = fonts();
        for bundled in [
            "Hack",
            "Ubuntu-Light",
            "NotoEmoji-Regular",
            "emoji-icon-font",
        ] {
            assert!(
                !fonts.font_data.contains_key(bundled),
                "{bundled} is embedded"
            );
        }
    }

    #[test]
    fn every_family_is_non_empty_and_resolvable() {
        let fonts = fonts();
        for (family, chain) in &fonts.families {
            assert!(!chain.is_empty(), "{family} has no fonts");
            for face in chain {
                assert!(fonts.font_data.contains_key(face), "{family}: {face}");
            }
        }
    }

    #[test]
    fn system_fonts_are_borrowed_not_copied() {
        // epaint copies owned font bytes; static ones are shared.
        let fonts = fonts();
        for key in ["segoe-ui", "segoe-ui-semibold", "cascadia-mono", "consolas"] {
            if let Some(data) = fonts.font_data.get(key) {
                assert!(
                    matches!(data.font, std::borrow::Cow::Borrowed(_)),
                    "{key} is an owned copy"
                );
            }
        }
    }

    #[test]
    fn symbol_and_emoji_names_get_a_windows_symbol_face() {
        assert_eq!(script_of('\u{2605}'), Some(Script::Symbol));
        assert_eq!(script_of('\u{2713}'), Some(Script::Symbol));
        assert_eq!(script_of('\u{1F3AE}'), Some(Script::Symbol));
        assert_eq!(script_of('\u{00E9}'), None);
        assert_eq!(
            fallback_files(Script::Symbol),
            ["seguisym.ttf", "seguiemj.ttf"]
        );
        let name = "Pok\u{00E9}mon \u{2605} \u{2713} \u{1F3AE}";
        if crate::platform::read_font("seguisym.ttf").is_none() {
            return;
        }
        let ctx = egui::Context::default();
        apply(&ctx);
        for _ in 0..3 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| ensure_cjk(ui.ctx(), name));
        }
        // `Fonts::has_glyphs` is no oracle here: it reports every glyph of the face
        // egui picked for its replacement box as missing. Check the face's cmap.
        let (chain, data) = ctx.fonts(|fonts| {
            let definitions = fonts.definitions();
            (
                definitions.families[&FontFamily::Proportional].clone(),
                definitions.font_data.get("cjk-seguisym.ttf").cloned(),
            )
        });
        assert!(
            chain.iter().any(|face| face == "cjk-seguisym.ttf"),
            "{chain:?}"
        );
        let data = data.expect("the symbol face is registered");
        for ch in ['\u{2605}', '\u{2713}', '\u{1F3AE}'] {
            assert!(
                has_codepoint(data.font.as_ref(), ch as u32),
                "U+{:04X} is not in Segoe UI Symbol",
                ch as u32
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
        assert!(widths[2] > widths[0], "{widths:?}");
        let families = resolved
            .iter()
            .map(|font| font.family.clone())
            .collect::<Vec<_>>();
        assert_eq!(families.len(), 4);
        // `Bold` is the prototype's CSS 700, which renders as Inter 600.
        assert_eq!(families[3], FontFamily::Name("inter-600".into()));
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
    }

    #[test]
    fn cjk_fallback_still_present() {
        // The lazy system CJK/Hangul/symbol face is appended to every text family.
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
        ] {
            assert!(
                families.contains(&expected),
                "{expected} is missing from the CJK fallback list"
            );
        }
    }
}
