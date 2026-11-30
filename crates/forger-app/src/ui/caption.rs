//! The shared caption for icon-only controls (CSS `.caption`, L413–429).
//!
//! The prototype keeps one popover label for the whole window so no panel can
//! clip it; this module does the same with an egui tooltip area: inverted ink on
//! the foreground colour, 12 px at weight 500 with 0.02 em tracking, 4 px radius,
//! 4 px × 8 px padding, and a soft drop shadow.

use eframe::egui::epaint::Shadow;
use eframe::egui::{self, Frame, Label, Margin, Response, TextWrapMode, Vec2};

use super::tokens::{self, R_SM, Tokens, Weight};

/// Show `text` as the caption of `resp`.
///
/// Hover waits for `Style::interaction.tooltip_delay` (400 ms, set by
/// `Tokens::style`) so passing the pointer over a toolbar does not flash labels;
/// keyboard focus shows it at once. It sits 8 px above the control, and drops
/// below it when there is no room — the popup skips any placement that would
/// leave the window.
// Icon-only controls adopt this as they are rewritten; the foundation has no
// caller yet.
#[allow(dead_code)]
pub fn attach(resp: &Response, text: &str) {
    if text.is_empty() || !(resp.has_focus() || egui::Tooltip::should_show_tooltip(resp, false)) {
        return;
    }
    let ctx = &resp.ctx;
    let t = Tokens::new(ctx.global_style().visuals.dark_mode);
    let mut tip = egui::Tooltip::for_widget(resp);
    tip.popup = tip
        .popup
        .align(egui::emath::RectAlign::TOP)
        .gap(tokens::S1)
        .frame(
            Frame::new()
                .fill(t.fg)
                .corner_radius(R_SM)
                .inner_margin(Margin::symmetric(8, 4))
                .shadow(Shadow {
                    offset: [0, 4],
                    blur: 12,
                    spread: 0,
                    color: t.shadow,
                }),
        );
    tip.show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add(
            Label::new(tokens::text(ctx, text, 12.0, Weight::Medium, t.bg, 0.02))
                .wrap_mode(TextWrapMode::Extend),
        );
    });
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::ui::test_support;

    #[test]
    fn keyboard_focus_shows_the_caption_above_the_control() {
        let mut harness = test_support::harness_ui(vec2(400.0, 300.0), |ui| {
            // Room above the control, so the caption has somewhere to go.
            ui.add_space(120.0);
            let button = ui.add(egui::Button::new("target"));
            attach(&button, "Close");
        });
        harness.run_steps(2);
        assert!(
            harness.query_by_label("Close").is_none(),
            "a caption waits for hover or keyboard focus"
        );

        harness.get_by_label("target").focus();
        harness.run_steps(2);
        let caption = harness.get_by_label("Close");
        let control = harness.get_by_label("target").rect();
        assert!(
            caption.rect().bottom() <= control.top(),
            "the caption {} is not above the control {control:?}",
            caption.rect()
        );
        assert!(
            caption.rect().width() < 120.0,
            "the pill hugs its text, not the tooltip width: {}",
            caption.rect()
        );
    }
}
