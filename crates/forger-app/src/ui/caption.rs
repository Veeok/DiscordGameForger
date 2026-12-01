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

/// What arms a caption (script `pointerover`/`focusin` and the two `hideCaption`
/// listeners), kept per control in `ctx` temp data.
#[derive(Clone, Copy, Debug, Default)]
struct Trigger {
    /// When the pointer came onto the control.
    hover_since: Option<f64>,
    /// A press or Escape hid it; it stays hidden until pointer and focus both leave.
    dismissed: bool,
    /// The focus came with a pointer press: not `:focus-visible`.
    mouse_focus: bool,
}

/// Whether the caption should be up this frame, from hover, keyboard focus and the
/// dismissals. Hover waits a flat [`CAPTION_DELAY`], moving or not.
fn wanted(resp: &Response) -> bool {
    let ctx = &resp.ctx;
    let id = resp.id.with("caption-trigger");
    let now = ctx.input(|input| input.time);
    let (pressed, pointer_used, escape) = ctx.input(|input| {
        (
            input.pointer.any_pressed(),
            input.pointer.any_pressed() || input.pointer.any_down() || input.pointer.any_released(),
            input.key_pressed(egui::Key::Escape),
        )
    });
    let mut trigger: Trigger = ctx.data(|data| data.get_temp(id)).unwrap_or_default();
    let hovered = resp.hovered();
    trigger.hover_since = hovered.then(|| trigger.hover_since.unwrap_or(now));
    if resp.gained_focus() {
        trigger.mouse_focus = pointer_used;
    }
    if !resp.has_focus() {
        trigger.mouse_focus = false;
    }
    if pressed || escape {
        trigger.dismissed = true;
    }
    if !hovered && !resp.has_focus() {
        trigger.dismissed = false;
    }
    ctx.data_mut(|data| data.insert_temp(id, trigger));

    let hover_ready = trigger.hover_since.is_some_and(|since| {
        let waited = now - since;
        if waited < CAPTION_DELAY {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(CAPTION_DELAY - waited));
        }
        waited >= CAPTION_DELAY
    });
    let keyboard_focus = resp.has_focus() && !trigger.mouse_focus;
    !trigger.dismissed && (hover_ready || keyboard_focus)
}

/// Where the pill goes (`showCaption`): 8 px above the control when it fits under
/// the window top, else 8 px below; centred on the control, clamped 8 px inside the
/// window. The second value says whether it went above.
fn placement(control: Rect, pill: Vec2, window: Rect) -> (egui::Pos2, bool) {
    let above = control.top() - pill.y - tokens::S1 >= window.top();
    let top = if above {
        control.top() - pill.y - tokens::S1
    } else {
        control.bottom() + tokens::S1
    };
    let left = (control.center().x - pill.x / 2.0)
        .min(window.right() - pill.x - tokens::S1)
        .max(window.left() + tokens::S1);
    (egui::pos2(left, top), above)
}

/// Show `text` as the caption of `resp`.
///
/// Hover waits a flat 400 ms; keyboard focus shows it at once, mouse focus never
/// does; a press anywhere or Escape hides it. It is drawn on the tooltip layer at
/// the prototype's own position, so it never re-picks a side the way egui's
/// tooltip placement does.
pub fn attach(resp: &Response, text: &str) {
    if text.is_empty() {
        return;
    }
    let ctx = &resp.ctx;
    let animate = ctx.global_style().animation_time > 0.0;
    let visible = wanted(resp);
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
    // `font: 500 12px/1.4`, and `max-width: 240px` less the 8 px side padding.
    let mut job = tokens::text(ctx, text, 12.0, Weight::Medium, t.bg, 0.02);
    for section in &mut job.sections {
        section.format.line_height = Some(12.0 * 1.4);
    }
    job.wrap.max_width = CAPTION_MAX_WIDTH - 2.0 * PILL_PAD_X;
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job.clone()));
    let size = galley.size();
    let pill_size = Vec2::new(size.x + 2.0 * PILL_PAD_X, size.y + 2.0 * PILL_PAD_Y);
    let (pos, above) = placement(resp.rect, pill_size, ctx.content_rect());
    // `--caption-shift`: 2 px towards the control while hidden.
    let shift = if above { CAPTION_SHIFT } else { -CAPTION_SHIFT };
    let dy = shift * (1.0 - progress);

    egui::Area::new(resp.id.with("caption-area"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        // The pill's own size from the first frame: the default sizing-pass rect
        // would cover the control and steal its hover on the next frame.
        .default_size(pill_size)
        .constrain(false)
        .interactable(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(progress);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (area, _) = ui.allocate_exact_size(pill_size, Sense::hover());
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
                    .wrap_mode(TextWrapMode::Wrap)
                    .selectable(false),
            );
        });
}

/// `setTimeout(() => showCaption(el), 400)`.
const CAPTION_DELAY: f64 = 0.4;
/// `.caption { max-width: 240px }`.
const CAPTION_MAX_WIDTH: f32 = 240.0;

/// `padding: 4px var(--s1)`.
const PILL_PAD_X: f32 = tokens::S1;
const PILL_PAD_Y: f32 = 4.0;

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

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

    /// A 44 px square button at `at`, captioned `text`.
    fn captioned(ui: &mut egui::Ui, at: egui::Pos2, label: &str, text: &str) {
        let rect = Rect::from_min_size(at, vec2(44.0, 44.0));
        let button = ui.put(rect, egui::Button::new(label));
        attach(&button, text);
    }

    #[test]
    fn caption_stays_above_and_clamps_x() {
        // `showCaption`: above when `r.top - height - 8 >= 0`, else below; left clamped
        // to `[8, innerWidth - width - 8]` around the control's centre.
        let mut harness = test_support::harness_ui(vec2(400.0, 300.0), |ui| {
            captioned(
                ui,
                egui::pos2(352.0, 120.0),
                "edge",
                "Collapse running games",
            );
            captioned(ui, egui::pos2(100.0, 2.0), "top", "Close");
        });
        harness.run_steps(2);
        harness.get_by_label("edge").focus();
        harness.run_steps(2);
        let edge = harness.get_by_label("edge").rect();
        let caption = harness.get_by_label("Collapse running games").rect();
        assert!(
            (edge.top() - tokens::S1 - PILL_PAD_Y - caption.bottom()).abs() < 0.75,
            "above the control even at the right edge: {caption:?} over {edge:?}"
        );
        assert!(
            (caption.right() - (400.0 - tokens::S1 - PILL_PAD_X)).abs() < 0.75,
            "clamped 8 px inside the window: {caption:?}"
        );

        harness.get_by_label("top").focus();
        harness.run_steps(2);
        let top = harness.get_by_label("top").rect();
        let caption = harness.get_by_label("Close").rect();
        assert!(
            (caption.top() - (top.bottom() + tokens::S1 + PILL_PAD_Y)).abs() < 0.75,
            "no room above, so 8 px below: {caption:?} under {top:?}"
        );
    }

    #[test]
    fn caption_line_box_is_16_8px_and_wraps_inside_240() {
        // `font: 500 12px/1.4`, `max-width: 240px` with 8 px side padding.
        let long = "Set a time goal; the game stops when it's reached, and more";
        let mut harness = test_support::harness_ui(vec2(400.0, 300.0), move |ui| {
            captioned(ui, egui::pos2(100.0, 120.0), "short", "Close");
            captioned(ui, egui::pos2(200.0, 200.0), "long", long);
        });
        harness.run_steps(2);
        harness.get_by_label("short").focus();
        harness.run_steps(2);
        let short = harness.get_by_label("Close").rect();
        // The 16.8 px line box, snapped to whole pixels by egui.
        assert!((short.height() - 16.8).abs() < 0.5, "{short:?}");
        harness.get_by_label("long").focus();
        harness.run_steps(2);
        let wrapped = harness.get_by_label(long).rect();
        assert!(wrapped.width() <= 224.5, "{wrapped:?}");
        assert!(
            (wrapped.height() - 33.6).abs() < 0.5,
            "two lines: {wrapped:?}"
        );
    }

    #[test]
    fn hover_shows_after_a_flat_400ms_even_while_moving() {
        // `setTimeout(() => showCaption(el), 400)` from `pointerover`, movement or not.
        let mut harness = Harness::builder()
            .with_size(vec2(400.0, 300.0))
            .with_step_dt(0.1)
            .build_ui(|ui| captioned(ui, egui::pos2(100.0, 120.0), "target", "Close"));
        crate::theme::apply(&harness.ctx);
        for step in 0..3 {
            harness.hover_at(egui::pos2(110.0 + step as f32 * 5.0, 140.0));
            harness.step();
        }
        assert!(
            harness.query_by_label("Close").is_none(),
            "still inside the 400 ms"
        );
        for step in 0..3 {
            harness.hover_at(egui::pos2(130.0 + step as f32 * 5.0, 140.0));
            harness.step();
        }
        assert!(
            harness.query_by_label("Close").is_some(),
            "shown while the pointer moves"
        );
    }

    #[test]
    fn pointer_down_and_escape_dismiss_and_mouse_focus_shows_none() {
        // `pointerdown` and Escape run `hideCaption`; `focusin` shows only for
        // `:focus-visible`, so a clicked button gets no caption.
        let mut harness = Harness::builder()
            .with_size(vec2(400.0, 300.0))
            .with_step_dt(0.1)
            .build_ui(|ui| captioned(ui, egui::pos2(100.0, 120.0), "target", "Close"));
        crate::theme::apply(&harness.ctx);
        let at = egui::pos2(120.0, 140.0);
        for _ in 0..6 {
            harness.hover_at(at);
            harness.step();
        }
        assert!(harness.query_by_label("Close").is_some(), "hover shows it");
        harness.get_by_label("target").click();
        for _ in 0..6 {
            harness.hover_at(at);
            harness.step();
        }
        assert!(
            harness.query_by_label("Close").is_none(),
            "a click hides it, and the focus it left behind is not keyboard focus"
        );

        // Leaving re-arms the hover; Escape dismisses it again.
        harness.hover_at(egui::pos2(300.0, 280.0));
        harness.run_steps(2);
        for _ in 0..6 {
            harness.hover_at(at);
            harness.step();
        }
        assert!(
            harness.query_by_label("Close").is_some(),
            "re-armed after leaving"
        );
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.query_by_label("Close").is_none(), "Escape hides it");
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
