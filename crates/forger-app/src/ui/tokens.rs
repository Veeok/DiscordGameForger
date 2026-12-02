//! CSS relative OKLCH values converted through OKLab to sRGB, rounded to 8 bits.
//! Alpha tokens retain their alpha (they must be composited over the actual layer).
use eframe::egui::epaint::text::LayoutJob;
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const PRIMARY: Color32 = Color32::from_rgb(36, 84, 214);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(30, 70, 181);
pub const ON_PRIMARY: Color32 = Color32::from_rgb(237, 242, 255);
/// `color-mix(in oklch, #2454d6 35%, transparent)`.
pub const PRIMARY_SHADOW: Color32 = Color32::from_rgba_unmultiplied_const(36, 84, 214, 89);
/// `color-mix(in oklch, #2454d6 45%, transparent)`.
pub const PRIMARY_SHADOW_HOVER: Color32 = Color32::from_rgba_unmultiplied_const(36, 84, 214, 115);

// ---------- Geometry (CSS `:root` L41–43) ----------

/// `--r`: corner radius of cards, island, dialogs and the search field.
pub const R: u8 = 8;
/// `--r-sm`: corner radius of chips, tiles and the caption.
pub const R_SM: u8 = 4;

/// `--s1`: the base spacing step. `--s2`…`--s5` follow the same 8 px scale.
pub const S1: f32 = 8.0;
pub const S2: f32 = 16.0;
pub const S3: f32 = 24.0;
pub const S4: f32 = 32.0;
pub const S5: f32 = 40.0;

// ---------- Motion (CSS `:root` L46–50) ----------
//
// Seconds, the unit egui uses for `Style::animation_time` and for every
// ease t in 0..=1 that a task drives from `ctx.input(|i| i.stable_dt)`.

/// `--dur-fast`: 150 ms.
pub const DUR_FAST: f32 = 0.15;
/// `--dur`: 200 ms.
pub const DUR: f32 = 0.2;
/// `--dur-slow`: 240 ms.
pub const DUR_SLOW: f32 = 0.24;

/// `--ease-out: cubic-bezier(.2, .8, .2, 1)`: decelerating, no overshoot.
pub fn ease_out(t: f32) -> f32 {
    cubic_bezier(0.2, 0.8, 0.2, 1.0, t)
}

/// CSS `ease`, the default timing function: `cubic-bezier(.25, .1, .25, 1)`.
pub fn ease(t: f32) -> f32 {
    cubic_bezier(0.25, 0.1, 0.25, 1.0, t)
}

/// `--ease-spring: cubic-bezier(.34, 1.32, .64, 1)`: overshoots, then settles.
pub fn spring(t: f32) -> f32 {
    cubic_bezier(0.34, 1.32, 0.64, 1.0, t)
}

/// A CSS `cubic-bezier(x1, y1, x2, y2)` timing function: solve the curve's x for
/// `t`, then return its y. Control points with x in `0..=1` make x monotonic, so
/// a bisection is exact enough and cannot divide by zero.
fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // One coordinate of the cubic Bézier through (0,0) and (1,1).
    let at = |a: f32, b: f32, u: f32| {
        let v = 1.0 - u;
        3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
    };
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        if at(x1, x2, mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    at(y1, y2, (low + high) * 0.5)
}

// ---------- Type ----------

/// The four Inter weights the prototype uses. egui cannot synthesise weights, so
/// each one is its own font family, registered by `theme::apply`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

impl Weight {
    /// The family `theme::apply` registers for this weight. The prototype loads
    /// Inter 400/500/600 only (L15), so its CSS 700 renders as 600, and so does `Bold`.
    pub fn family(self) -> FontFamily {
        let name = match self {
            Self::Regular => "inter-400",
            Self::Medium => "inter-500",
            Self::SemiBold | Self::Bold => "inter-600",
        };
        FontFamily::Name(name.into())
    }
}

/// A font of the requested weight. Falls back to the proportional family until
/// the weight families exist (before `theme::apply`, or in a bare `Context`).
pub fn font(ctx: &egui::Context, size: f32, weight: Weight) -> FontId {
    let family = weight.family();
    if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

/// Monospace text: Cascadia Mono → Consolas → egui's bundled mono.
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// A one-line run of text with the CSS letter-spacing applied. `letter_spacing_em`
/// is the CSS value (`0.02em` → `0.02`); egui wants points, so it is scaled by
/// the font size.
pub fn text(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    weight: Weight,
    color: Color32,
    letter_spacing_em: f32,
) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font(ctx, size, weight), color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = letter_spacing_em * size;
    }
    job
}

#[derive(Clone, Copy)]
pub struct Tokens {
    pub bg: Color32,
    pub surface: Color32,
    pub muted: Color32,
    pub selected: Color32,
    pub border: Color32,
    pub fg: Color32,
    pub text: Color32,
    pub scrim: Color32,
    /// Hover fill of a transparent control (`--hover`, an alias of `--muted`).
    pub hover: Color32,
    /// Ambient shadow of floating layers (`--shadow`).
    pub shadow: Color32,
    /// Ink on the primary fill (`--on-accent`).
    pub on_accent: Color32,
}

impl Tokens {
    pub fn new(dark: bool) -> Self {
        if dark {
            let muted = Color32::from_rgb(33, 35, 38);
            Self {
                bg: Color32::from_rgb(18, 20, 23),
                surface: Color32::from_rgb(24, 26, 28),
                muted,
                selected: Color32::from_rgba_unmultiplied(236, 238, 245, 20),
                border: Color32::from_rgba_unmultiplied(236, 238, 245, 26),
                fg: Color32::from_rgb(233, 235, 241),
                text: Color32::from_rgb(172, 177, 185),
                scrim: Color32::from_rgba_unmultiplied(1, 2, 2, 153),
                hover: muted,
                shadow: Color32::from_rgba_unmultiplied(1, 2, 2, 128),
                on_accent: ON_PRIMARY,
            }
        } else {
            let muted = Color32::from_rgb(216, 221, 229);
            Self {
                bg: ON_PRIMARY,
                surface: Color32::from_rgb(230, 234, 239),
                muted,
                selected: Color32::from_rgb(205, 211, 219),
                border: Color32::from_rgb(220, 226, 234),
                fg: Color32::from_rgb(27, 39, 57),
                text: Color32::from_rgb(71, 85, 105),
                scrim: Color32::from_rgba_unmultiplied(71, 85, 105, 97),
                hover: muted,
                shadow: Color32::from_rgba_unmultiplied(71, 85, 105, 36),
                on_accent: ON_PRIMARY,
            }
        }
    }

    pub fn style(self, style: &mut egui::Style, dark: bool, duration: f32) {
        style.animation_time = duration;
        style.interaction.tooltip_delay = 0.4;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.interact_size.y = 40.0;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(13.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.0));
        let v = &mut style.visuals;
        v.dark_mode = dark;
        v.override_text_color = Some(self.fg);
        v.text_cursor.blink = false;
        v.panel_fill = self.bg;
        v.window_fill = self.surface;
        v.extreme_bg_color = self.surface;
        v.text_edit_bg_color = Some(self.surface);
        v.selection.bg_fill = self.selected;
        v.selection.stroke = Stroke::new(1.0, self.fg);
        v.hyperlink_color = self.fg;
        v.warn_fg_color = self.fg;
        v.error_fg_color = self.fg;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = CornerRadius::same(R);
        v.menu_corner_radius = CornerRadius::same(R);
        for widget in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
            &mut v.widgets.noninteractive,
        ] {
            widget.bg_fill = self.surface;
            widget.weak_bg_fill = Color32::TRANSPARENT;
            widget.bg_stroke = Stroke::new(1.0, self.border);
            widget.fg_stroke = Stroke::new(1.0, self.fg);
            widget.corner_radius = CornerRadius::same(R);
        }
        v.widgets.hovered.weak_bg_fill = self.muted;
        v.widgets.active.weak_bg_fill = self.selected;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_themes_keep_generic_controls_and_links_neutral() {
        for dark in [false, true] {
            let t = Tokens::new(dark);
            let mut style = egui::Style::default();
            t.style(&mut style, dark, 0.2);
            assert_eq!(style.visuals.selection.bg_fill, t.selected);
            assert_eq!(style.visuals.selection.stroke.color, t.fg);
            assert_eq!(style.visuals.hyperlink_color, t.fg);
            assert_eq!(style.visuals.warn_fg_color, t.fg);
            assert_eq!(style.visuals.error_fg_color, t.fg);
            assert_ne!(t.selected, PRIMARY);
        }
    }

    #[test]
    fn ease_out_endpoints() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        // Ease-out front-loads: it is past the diagonal before the midpoint and
        // strictly increasing at the sampled quarter points.
        assert!(ease_out(0.25) > 0.25, "{}", ease_out(0.25));
        let mut previous = ease_out(0.25);
        for t in [0.5, 0.75] {
            let value = ease_out(t);
            assert!(value > previous, "ease_out({t}) = {value} <= {previous}");
            previous = value;
        }
        assert!(previous < 1.0);
    }

    #[test]
    fn letter_spacing_is_scaled_from_em_to_points() {
        let ctx = egui::Context::default();
        let mut job = None;
        // Fonts exist from the first pass on; the app paints inside one.
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            job = Some(text(
                ui.ctx(),
                "RUNNING",
                11.0,
                Weight::SemiBold,
                Color32::WHITE,
                0.08,
            ));
        });
        let job = job.expect("one pass ran");
        assert_eq!(job.sections.len(), 1);
        assert!((job.sections[0].format.extra_letter_spacing - 0.88).abs() < 1e-6);
        assert_eq!(job.sections[0].format.font_id.size, 11.0);
    }
}
