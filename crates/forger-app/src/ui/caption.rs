//! The shared caption for icon-only controls (CSS `.caption`, L413–429).
//!
//! The prototype keeps one popover label for the whole window so no panel can
//! clip it; this module does the same with an egui tooltip area: inverted ink on
//! the foreground colour, 12 px at weight 500 with 0.02 em tracking, 4 px radius,
//! 4 px × 8 px padding, and a soft drop shadow.
//!
//! It fades in and out over `var(--dur-fast) var(--ease-out)` from
//! `translateY(var(--caption-shift))`, so a leave is animated too: the tooltip
//! keeps painting for the 150 ms of the exit transition even after hover or
//! focus has moved on.

use eframe::egui::epaint::Shadow;
use eframe::egui::{self, Label, Rect, Response, Sense, TextWrapMode, Vec2};

use super::motion::Leg;
use super::tokens::{self, R_SM, Tokens, Weight};

/// `--caption-shift`: how far the caption sits towards its control while hidden.
const CAPTION_SHIFT: f32 = 2.0;

/// The caption's fade, kept in `ctx` temp data between frames.
///
/// CSS transitions `opacity` and `transform` over `var(--dur-fast) var(--ease-out)`
/// in both directions; an interrupted fade restarts from the value on screen.
#[derive(Clone, Copy, Debug)]
struct CaptionFade {
    /// Whether the caption is the current target.
    visible: bool,
    /// `ctx.input(|i| i.time)` when `visible` last flipped.
    started: f64,
    /// The opacity on screen at that flip.
    from: f32,
}

impl CaptionFade {
    fn target(&self) -> f32 {
        f32::from(self.visible)
    }

    /// The transition the fade is on, so its timing lives in [`Leg`].
    fn leg(&self) -> Leg {
        Leg::start(
            self.from,
            self.target(),
            tokens::DUR_FAST,
            tokens::ease_out,
            self.started,
        )
    }

    /// The opacity at `now`; exactly the target from the moment the fade ends.
    fn progress(&self, now: f64, animate: bool) -> f32 {
        if !animate {
            return self.target();
        }
        self.leg().value(now)
    }

    fn running(&self, now: f64, animate: bool) -> bool {
        animate && self.from != self.target() && self.leg().running(now)
    }
}

fn caption_fade(ctx: &egui::Context, id: egui::Id, visible: bool, animate: bool) -> CaptionFade {
    let now = ctx.input(|input| input.time);
    // A caption always enters from the `@starting-style` state, so a fresh entry starts at 0.
    let mut fade = ctx
        .data(|data| data.get_temp::<CaptionFade>(id))
        .unwrap_or(CaptionFade {
            visible,
            started: now,
            from: 0.0,
        });
    if fade.visible != visible {
        fade = CaptionFade {
            visible,
            started: now,
            from: fade.progress(now, animate),
        };
    }
    if !animate {
        // Reduce motion: the end state, and no fade to repaint for.
        fade = CaptionFade {
            visible,
            started: now,
            from: f32::from(visible),
        };
    }
    ctx.data_mut(|data| data.insert_temp(id, fade));
    fade
}

/// Show `text` as the caption of `resp`.
///
/// Hover waits for `Style::interaction.tooltip_delay` (400 ms, set by
/// `Tokens::style`) so passing the pointer over a toolbar does not flash labels;
/// keyboard focus shows it at once. It sits 8 px above the control, and drops
/// below it when there is no room — the popup skips any placement that would
/// leave the window.
pub fn attach(resp: &Response, text: &str) {
    if text.is_empty() {
        return;
    }
    let ctx = &resp.ctx;
    let animate = ctx.global_style().animation_time > 0.0;
    let visible = resp.has_focus() || egui::Tooltip::should_show_tooltip(resp, false);
    let fade = caption_fade(ctx, resp.id.with("caption-fade"), visible, animate);
    let now = ctx.input(|input| input.time);
    let progress = fade.progress(now, animate);
    if progress <= 0.0 {
        return;
    }
    if fade.running(now, animate) {
        ctx.request_repaint();
    }

    let t = Tokens::new(ctx.global_style().visuals.dark_mode);
    let job = tokens::text(ctx, text, 12.0, Weight::Medium, t.bg, 0.02);
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job.clone()));
    let size = galley.size();
    // `--caption-shift`: 2 px towards the control while hidden. The prototype picks the
    // direction from the room above the control; egui then places the pill on that side.
    let pill_height = size.y + 2.0 * PILL_PAD_Y;
    let above = resp.rect.top() - pill_height - tokens::S1 >= ctx.content_rect().top();
    let shift = if above { CAPTION_SHIFT } else { -CAPTION_SHIFT };
    let dy = shift * (1.0 - progress);

    let mut tip = egui::Tooltip::for_widget(resp);
    tip.popup = tip
        .popup
        .align(egui::emath::RectAlign::TOP)
        // The pill hugs its text; the width also tells the popup where it fits on the very
        // first frame, before its size is known.
        .width(size.x + 2.0 * PILL_PAD_X)
        // The pill is painted here (so its shadow and fill fade and shift with the text)
        // rather than by the popup frame.
        .frame(egui::Frame::NONE)
        .gap(tokens::S1);
    tip.show(|ui| {
        ui.multiply_opacity(progress);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let (area, _) = ui.allocate_exact_size(
            Vec2::new(size.x + 2.0 * PILL_PAD_X, pill_height),
            Sense::hover(),
        );
        let pill = Rect::from_min_size(area.min + egui::vec2(0.0, dy), area.size());
        let painter = ui.painter();
        painter.add(
            Shadow {
                offset: [0, 4],
                blur: 12,
                spread: 0,
                color: t.shadow.linear_multiply(progress),
            }
            .as_shape(pill, R_SM),
        );
        painter.rect_filled(pill, R_SM, t.fg.linear_multiply(progress));
        let text_rect =
            Rect::from_min_size(pill.min + egui::vec2(PILL_PAD_X, PILL_PAD_Y), size);
        ui.put(
            text_rect,
            Label::new(job.clone())
                .wrap_mode(TextWrapMode::Extend)
                .selectable(false),
        );
    });
}

/// `padding: 4px var(--s1)`.
const PILL_PAD_X: f32 = tokens::S1;
const PILL_PAD_Y: f32 = 4.0;

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    use super::*;
    use crate::ui::test_support;

    /// A harness that advances the clock in 60 Hz steps and animates.
    fn animated_harness(draw: impl FnMut(&mut egui::Ui) + 'static) -> Harness<'static> {
        let harness = Harness::builder()
            .with_size(vec2(400.0, 300.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui(draw);
        crate::theme::apply(&harness.ctx);
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.2);
        harness
    }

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

    #[test]
    fn caption_fade_runs_both_ways_over_dur_fast_ease_out() {
        let entering = CaptionFade {
            visible: true,
            started: 10.0,
            from: 0.0,
        };
        let mid = entering.progress(10.0 + f64::from(tokens::DUR_FAST) * 0.5, true);
        assert!(mid > 0.0 && mid < 1.0, "mid-fade opacity {mid}");
        assert!(
            (mid - tokens::ease_out(0.5)).abs() < 1e-5,
            "the fade is `ease-out` over DUR_FAST: {mid}"
        );
        assert_eq!(entering.progress(11.0, true), 1.0, "ends fully opaque");
        assert!(entering.running(10.0, true));
        assert!(!entering.running(11.0, true));

        let leaving = CaptionFade {
            visible: false,
            started: 10.0,
            from: 1.0,
        };
        let mid = leaving.progress(10.0 + f64::from(tokens::DUR_FAST) * 0.5, true);
        assert!(mid > 0.0 && mid < 1.0, "mid-fade opacity {mid}");
        assert_eq!(leaving.progress(11.0, true), 0.0, "ends fully transparent");

        // Reduce motion snaps to the end state and never reports itself as running.
        assert_eq!(entering.progress(10.001, false), 1.0);
        assert_eq!(leaving.progress(10.001, false), 0.0);
        assert!(!leaving.running(10.001, false));
    }

    #[test]
    fn caption_fades_in_from_the_shifted_offset() {
        let mut harness = animated_harness(|ui| {
            ui.add_space(120.0);
            let button = ui.add(egui::Button::new("target"));
            attach(&button, "Close");
        });
        harness.run_steps(2);
        harness.get_by_label("target").focus();
        // The first frame of the fade is at `@starting-style`: opacity 0, nothing painted.
        harness.step();
        assert!(
            harness.query_by_label("Close").is_none(),
            "the caption is invisible on the first frame of its fade"
        );

        harness.run_steps(2);
        let early = harness.get_by_label("Close").rect();
        harness.run_steps(30);
        let settled = harness.get_by_label("Close").rect();
        let rise = early.top() - settled.top();
        assert!(
            rise > 0.5 && rise <= CAPTION_SHIFT + 0.25,
            "mid-fade the caption is {rise} px low, still rising into place"
        );
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "a settled caption must not request repaints"
        );
    }

    #[test]
    fn caption_fades_out_after_focus_leaves() {
        let mut harness = animated_harness(|ui| {
            ui.add_space(120.0);
            let first = ui.add(egui::Button::new("target"));
            attach(&first, "Close");
            ui.add_space(60.0);
            ui.add(egui::Button::new("other"));
        });
        harness.run_steps(2);
        harness.get_by_label("target").focus();
        harness.run_steps(30);
        let settled = harness.get_by_label("Close").rect();

        harness.get_by_label("other").focus();
        // The exit transition keeps painting the caption for another 150 ms, sliding the
        // last 2 px towards its control.
        harness.run_steps(3);
        let fading = harness.get_by_label("Close").rect();
        assert!(
            fading.top() > settled.top(),
            "the caption is already leaving: {fading:?} vs {settled:?}"
        );
        harness.run_steps(30);
        assert!(
            harness.query_by_label("Close").is_none(),
            "the caption is gone once the fade ends"
        );
        assert!(!harness.ctx.requested_repaint_last_pass());
    }

    #[test]
    fn reduce_motion_jumps_to_the_end_state_and_stops_repainting() {
        let mut harness = test_support::harness_ui(vec2(400.0, 300.0), |ui| {
            ui.add_space(120.0);
            let button = ui.add(egui::Button::new("target"));
            attach(&button, "Close");
            ui.add_space(60.0);
            ui.add(egui::Button::new("other"));
        });
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.0);
        harness.run_steps(2);
        harness.get_by_label("target").focus();
        harness.run_steps(2);
        let caption = harness.get_by_label("Close").rect();
        let control = harness.get_by_label("target").rect();
        let gap = control.top() - caption.bottom();
        assert!(
            (gap - (tokens::S1 + PILL_PAD_Y)).abs() < 0.75,
            "with reduce motion the caption is at its end position at once, gap {gap}"
        );

        harness.get_by_label("other").focus();
        harness.run_steps(5);
        assert!(
            harness.query_by_label("Close").is_none(),
            "with reduce motion the caption disappears at once"
        );
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "a hidden caption must not ask for repaints"
        );
    }
}
