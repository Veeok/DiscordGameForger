//! CSS relative OKLCH values converted through OKLab to sRGB, rounded to 8 bits.
//! Alpha tokens retain their alpha (they must be composited over the actual layer).
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

pub const PRIMARY: Color32 = Color32::from_rgb(36, 84, 214);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(30, 70, 181);
pub const ON_PRIMARY: Color32 = Color32::from_rgb(237, 242, 255);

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
}

impl Tokens {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: Color32::from_rgb(18, 20, 23),
                surface: Color32::from_rgb(24, 26, 28),
                muted: Color32::from_rgb(33, 35, 38),
                selected: Color32::from_rgba_unmultiplied(236, 238, 245, 20),
                border: Color32::from_rgba_unmultiplied(236, 238, 245, 26),
                fg: Color32::from_rgb(233, 235, 241),
                text: Color32::from_rgb(172, 177, 185),
                scrim: Color32::from_rgba_unmultiplied(1, 2, 2, 153),
            }
        } else {
            Self {
                bg: ON_PRIMARY,
                surface: Color32::from_rgb(230, 234, 239),
                muted: Color32::from_rgb(216, 221, 229),
                selected: Color32::from_rgb(205, 211, 219),
                border: Color32::from_rgb(220, 226, 234),
                fg: Color32::from_rgb(27, 39, 57),
                text: Color32::from_rgb(71, 85, 105),
                scrim: Color32::from_rgba_unmultiplied(71, 85, 105, 97),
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
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(8);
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
            widget.corner_radius = CornerRadius::same(8);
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
}
