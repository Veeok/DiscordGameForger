//! The custom title bar (CSS `.titlebar`, L107–146) and its window buttons.

use eframe::egui::{
    self, Frame, Margin, Rect, Sense, Stroke, StrokeKind, WidgetInfo, WidgetType,
    text::TextWrapping,
};

use super::caption;
use super::tokens::{self, S1, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::state::AppState;

/// The window's first grid row: 44 px of bar plus its 1 px border (CSS L534).
const ROW: f32 = 45.0;
/// `.titlebar` content height, above the border.
const BAR: f32 = 44.0;
/// Every title-bar control is the same square, full-height target.
const BUTTON: f32 = 46.0;
/// `.app-mark { width: 16px }` and `.titlebar { padding-left: var(--s2) }`.
const MARK: f32 = 16.0;
const PADDING_LEFT: f32 = 16.0;
/// `.titlebar .app-mark + h1 { margin-left: var(--s1) }`.
const MARK_GAP: f32 = 8.0;
/// `.tb-sep`: a 1 px rule with 4 px on either side.
const SEP: f32 = 9.0;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    egui::Panel::top("native-titlebar")
        .exact_size(ROW)
        .show_separator_line(false)
        .frame(Frame::new().fill(t.surface).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let band = ui.max_rect();
            let screen = ui.ctx().content_rect();
            let bottom = band.top() + BAR;
            let centre = band.top() + BAR / 2.0;
            // `border-bottom: 1px solid var(--border)`.
            ui.painter().rect_filled(
                Rect::from_min_max(
                    egui::pos2(screen.left(), bottom),
                    egui::pos2(screen.right(), band.bottom()),
                ),
                0,
                t.border,
            );

            let mark = Rect::from_min_size(
                egui::pos2(band.left() + PADDING_LEFT, centre - MARK / 2.0),
                egui::vec2(MARK, MARK),
            );
            widgets::app_mark(ui, mark, t);

            // Right-hand groups, laid out from the window edge inwards.
            let close = control(band, 0);
            let maximise = control(band, 1);
            let minimise = control(band, 2);
            let sep_left = minimise.left() - SEP;
            let settings = Rect::from_min_size(
                egui::pos2(sep_left - BUTTON, band.top()),
                egui::vec2(BUTTON, BAR),
            );
            ui.painter().rect_filled(
                Rect::from_min_size(
                    egui::pos2(sep_left + 4.0, centre - 8.0),
                    egui::vec2(1.0, 16.0),
                ),
                0,
                t.border,
            );

            let title_left = mark.right() + MARK_GAP;
            let mut title = tokens::text(ui.ctx(), "Game Spoofer", 13.0, Weight::Bold, t.fg, 0.01);
            title.wrap = TextWrapping {
                max_width: (settings.left() - S1 - title_left).max(0.0),
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let galley = ui.painter().layout_job(title);
            ui.painter().galley(
                egui::pos2(title_left, centre - galley.size().y / 2.0),
                galley,
                t.fg,
            );

            // The bar drags the frameless window; the buttons are their own targets.
            // `Sense::CLICK | Sense::DRAG` without `FOCUSABLE`: the bar is a handle,
            // not a control, so it never takes a tab stop from the buttons.
            let drag = ui.interact(
                Rect::from_min_max(band.min, egui::pos2(settings.left(), bottom)),
                ui.id().with("titlebar-drag"),
                Sense::CLICK | Sense::DRAG,
            );
            if drag.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                maximize(ui.ctx());
            }

            // Minimize and Close carry `tabindex="-1"`: clickable, never a tab stop.
            if bar_button(
                ui,
                settings,
                Icon::Settings,
                "Settings",
                16.0,
                None,
                true,
                t,
            )
            .clicked()
            {
                state.settings_open = true;
            }
            if bar_button(
                ui,
                minimise,
                Icon::Minimize,
                "Minimize",
                10.0,
                None,
                false,
                t,
            )
            .clicked()
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            // The script relabels the button while the window is maximized.
            let label = if maximized {
                "Restore portrait window"
            } else {
                "Maximize"
            };
            if bar_button(
                ui,
                maximise,
                Icon::Maximize,
                label,
                10.0,
                Some(maximized),
                true,
                t,
            )
            .clicked()
            {
                maximize(ui.ctx());
            }
            if bar_button(ui, close, Icon::Close, "Close", 10.0, None, false, t).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
}

/// The `index`-th window button, counted inwards from the right edge.
fn control(band: Rect, index: i32) -> Rect {
    let right = band.right() - BUTTON * index as f32;
    Rect::from_min_size(
        egui::pos2(right - BUTTON, band.top()),
        egui::vec2(BUTTON, BAR),
    )
}

#[allow(clippy::too_many_arguments)]
fn bar_button(
    ui: &mut egui::Ui,
    rect: Rect,
    symbol: Icon,
    label: &str,
    glyph: f32,
    pressed: Option<bool>,
    tab_stop: bool,
    t: Tokens,
) -> egui::Response {
    // Keyed by position, so relabelling (Maximize ↔ Restore) keeps focus and hover state.
    let id = ui.id().with(("titlebar", rect.left().to_bits()));
    let sense = if tab_stop {
        Sense::click()
    } else {
        Sense::CLICK
    };
    let response = ui.interact(rect, id, sense);
    if tab_stop && response.clicked() {
        // A clicked `<button>` takes focus, so a dialog it opens can hand focus back.
        response.request_focus();
    }
    response.widget_info(|| match pressed {
        Some(pressed) => WidgetInfo::selected(WidgetType::Button, true, pressed, label),
        None => WidgetInfo::labeled(WidgetType::Button, true, label),
    });
    let k = ui.ctx().animate_bool_with_time_and_easing(
        id.with("hover"),
        response.hovered(),
        hover_seconds(ui.style().animation_time),
        tokens::ease_out,
    );
    let (fill, ink) = hover_colours(t, k);
    ui.painter().rect_filled(rect, 0, fill);
    widgets::icon(
        ui,
        Rect::from_center_size(rect.center(), egui::vec2(glyph, glyph)),
        symbol,
        ink,
    );
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        // `:focus-visible { outline: 2px solid var(--fg); outline-offset: -2px; border-radius: 0 }`.
        ui.painter()
            .rect_stroke(rect, 0, Stroke::new(2.0, t.fg), StrokeKind::Inside);
    }
    caption::attach(&response, label);
    response
}

/// `.settings-action, .win-btn` hover: `background: var(--muted); color: var(--fg)`,
/// eased in and out over `--dur-fast` (L136). `k` runs 0 → 1 as the hover arrives.
fn hover_colours(t: Tokens, k: f32) -> (egui::Color32, egui::Color32) {
    (
        egui::Color32::TRANSPARENT.lerp_to_gamma(t.muted, k),
        t.text.lerp_to_gamma(t.fg, k),
    )
}

/// The hover fade's length: `--dur-fast`, or no fade when motion is reduced.
fn hover_seconds(animation_time: f32) -> f32 {
    if animation_time > 0.0 {
        tokens::DUR_FAST
    } else {
        0.0
    }
}

fn maximize(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use eframe::egui::{self, vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;
    use crate::ui::test_support;

    fn harness(dark: bool) -> Harness<'static, AppState> {
        let harness = Harness::builder()
            .with_size(vec2(400.0, 640.0))
            .build_ui_state(
                move |ui, state: &mut AppState| show(ui, state, Tokens::new(dark)),
                test_support::catalog_state(),
            );
        crate::theme::apply(&harness.ctx);
        harness
    }

    #[test]
    fn titlebar_buttons_fade_hover_150ms() {
        // `transition: background var(--dur-fast) var(--ease-out), color …` (L136).
        let t = Tokens::new(true);
        assert_eq!(hover_colours(t, 0.0), (egui::Color32::TRANSPARENT, t.text));
        assert_eq!(hover_colours(t, 1.0), (t.muted, t.fg));
        let (fill, ink) = hover_colours(t, 0.5);
        assert!(
            fill != egui::Color32::TRANSPARENT && fill != t.muted,
            "{fill:?}"
        );
        assert!(ink != t.text && ink != t.fg, "{ink:?}");
        assert_eq!(hover_seconds(0.2), tokens::DUR_FAST);
        assert_eq!(hover_seconds(0.0), 0.0, "reduce motion swaps at once");
    }

    #[test]
    fn maximize_caption_says_restore_portrait_when_maximized() {
        let mut h = harness(true);
        h.input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .maximized = Some(true);
        h.run_steps(2);
        let restore = h.get_by_role_and_label(Role::Button, "Restore portrait window");
        // `aria-pressed="true"`: egui reports a selected button as toggled.
        assert_eq!(
            restore.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        assert!(h.query_by_label("Maximize").is_none());
    }

    /// A real pointer click: `:focus-visible` only stays off for a pointer press.
    fn mouse_click<S>(harness: &mut Harness<'static, S>, pos: egui::Pos2) {
        harness.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.run_steps(2);
    }

    fn ringed(harness: &Harness<'static, AppState>, rect: Rect) -> bool {
        harness.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(shape)
                if shape.rect == rect && shape.stroke.width == 2.0)
        })
    }

    #[test]
    fn titlebar_ring_only_for_keyboard_focus() {
        // A clicked button takes focus, as in the browser, but only the keyboard
        // shows its `:focus-visible` ring.
        // `ui::draw` records every key and pointer press for `:focus-visible`.
        let mut harness = Harness::builder()
            .with_size(vec2(400.0, 640.0))
            .build_ui_state(
                |ui, state: &mut AppState| {
                    widgets::focus_visible(ui.ctx());
                    show(ui, state, Tokens::new(true));
                },
                test_support::catalog_state(),
            );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(1);
        let settings = harness.get_by_label("Settings").rect();
        mouse_click(&mut harness, settings.center());
        assert!(harness.state().settings_open);
        assert!(harness.get_by_label("Settings").is_focused());
        assert!(!ringed(&harness, settings), "no ring after a click");

        harness.key_press(egui::Key::Tab);
        harness.run_steps(1);
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
        harness.run_steps(2);
        assert!(harness.get_by_label("Settings").is_focused());
        assert!(ringed(&harness, settings), "the keyboard shows the ring");
    }

    #[test]
    fn minimize_and_close_are_not_tab_stops() {
        // `tabindex="-1"` on both (markup): Tab goes Settings → Maximize → out of the bar.
        let mut h = harness(true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Settings").focus();
        h.run_steps(1);
        h.key_press(egui::Key::Tab);
        h.run_steps(1);
        assert!(
            h.get_by_role_and_label(Role::Button, "Maximize")
                .is_focused()
        );
        assert!(
            !h.get_by_role_and_label(Role::Button, "Minimize")
                .is_focused()
        );
        h.key_press(egui::Key::Tab);
        h.run_steps(1);
        assert!(!h.get_by_role_and_label(Role::Button, "Close").is_focused());
    }

    #[test]
    fn titlebar_buttons_have_captions() {
        for dark in [false, true] {
            let mut h = harness(dark);
            h.run_steps(2);
            assert_eq!(
                h.query_all_by_label("Maximize").count(),
                1,
                "a caption waits for hover or keyboard focus"
            );
            let settings = h.get_by_role_and_label(Role::Button, "Settings").rect();
            let minimise = h.get_by_role_and_label(Role::Button, "Minimize").rect();
            let maximise = h.get_by_role_and_label(Role::Button, "Maximize").rect();
            let close = h.get_by_role_and_label(Role::Button, "Close").rect();
            for rect in [settings, minimise, maximise, close] {
                assert!((rect.width() - BUTTON).abs() < 0.01, "{rect:?}");
                assert!((rect.height() - BAR).abs() < 0.01, "{rect:?}");
            }
            assert!(
                (maximise.right() - close.left()).abs() < 0.01
                    && (minimise.right() - maximise.left()).abs() < 0.01,
                "the window buttons share edges: {close:?} {maximise:?} {minimise:?}"
            );
            assert!(
                (minimise.left() - settings.right() - SEP).abs() < 0.01,
                "a 1px divider with 4px margins between Settings and the window buttons"
            );
            assert_eq!(settings.top(), minimise.top());

            h.get_by_role_and_label(Role::Button, "Settings").focus();
            h.run_steps(2);
            let nodes: Vec<egui::Rect> = h
                .query_all_by_label("Settings")
                .map(|node| node.rect())
                .collect();
            assert_eq!(nodes.len(), 2, "the control and its caption: {nodes:?}");
            let caption = nodes
                .iter()
                .find(|rect| **rect != settings)
                .copied()
                .expect("a caption node");
            assert!(
                caption.top() >= settings.bottom() || caption.bottom() <= settings.top(),
                "the caption {caption:?} overlaps the control {settings:?}"
            );
            // At the very top of the window the popup drops below the bar (the
            // prototype keeps it on screen rather than off it). The 8px gap plus
            // the caption's 4px inner padding puts the label 12px under the control.
            assert!(
                (caption.top() - settings.bottom() - 12.0).abs() < 1.0,
                "the caption {caption:?} sits 8px from the control {settings:?}"
            );
        }
    }
}
