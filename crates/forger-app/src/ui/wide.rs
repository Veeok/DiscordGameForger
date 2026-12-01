//! Wide three-pane layout matching the prototype without `.portrait` overrides.

use std::time::Instant;

use crate::app::LogView;
use crate::state::{AppState, Level, Notice};
use eframe::egui::{
    self, Align, Align2, Frame, Id, Key, Layout, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, Vec2, WidgetInfo, WidgetType,
};

use super::caption;
use super::tokens::{self, Tokens, Weight};
use super::{game_art, island, list, widgets};

pub(crate) const BREAKPOINT: f32 = 880.0;
const MIN_PANE: f32 = 240.0;
const MAX_PANE: f32 = 440.0;
const COLLAPSE_AT: f32 = 120.0;
const KEYBOARD_STEP: f32 = 16.0;
const DEFAULT_WIDTHS: [f32; 2] = [300.0, 256.0];
const RAIL_WIDTH: f32 = 48.0;
const GUTTER_WIDTH: f32 = 9.0;
const HEADER_HEIGHT: f32 = 56.0;
const RUN_ROW_HEIGHT: f32 = 64.0;

pub(crate) fn is_wide(width: f32) -> bool {
    width >= BREAKPOINT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Library,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Resize {
    Collapsed,
    Open(f32),
}

#[derive(Clone, Copy, Debug)]
struct Panels {
    library_open: bool,
    running_open: bool,
    had_running: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            library_open: true,
            running_open: false,
            had_running: false,
        }
    }
}

impl Panels {
    fn open(&mut self, panel: Panel, open: bool) {
        match panel {
            Panel::Library => self.library_open = open,
            Panel::Running => self.running_open = open,
        }
    }

    fn is_open(self, panel: Panel) -> bool {
        match panel {
            Panel::Library => self.library_open,
            Panel::Running => self.running_open,
        }
    }
}

fn resized_width(base: f32, delta: f32) -> Resize {
    let requested = base + delta;
    if requested < COLLAPSE_AT {
        Resize::Collapsed
    } else {
        Resize::Open(requested.clamp(MIN_PANE, MAX_PANE))
    }
}

fn keyboard_resize(width: f32, open: bool, panel: Panel, key: Key) -> Option<Resize> {
    let direction = match key {
        Key::ArrowLeft => -1.0,
        Key::ArrowRight => 1.0,
        _ => return None,
    };
    if !open {
        return Some(Resize::Open(MIN_PANE));
    }
    let sign = match panel {
        Panel::Library => 1.0,
        Panel::Running => -1.0,
    };
    Some(resized_width(width, sign * direction * KEYBOARD_STEP))
}

fn reset_widths(state: &mut AppState) {
    state.prefs.panel_widths = DEFAULT_WIDTHS;
    state.notice = Some(Notice {
        level: Level::Info,
        text: "Panel widths reset".to_owned(),
        at: Instant::now(),
    });
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    state: &mut AppState,
    _logs: &mut LogView,
    scroll_to: Option<usize>,
    t: Tokens,
) {
    let id = Id::new("wide-panel-state");
    let mut panels = ui
        .ctx()
        .data(|data| data.get_temp::<Panels>(id))
        .unwrap_or_else(|| Panels {
            running_open: state.has_running() && state.prefs.auto_open_running,
            had_running: state.has_running(),
            ..Panels::default()
        });
    let has_running = state.has_running();
    if has_running != panels.had_running {
        panels.had_running = has_running;
        panels.running_open = has_running && state.prefs.auto_open_running;
    }

    egui::CentralPanel::default()
        .frame(Frame::new().fill(t.bg))
        .show(ui, |ui| {
            let body = ui.max_rect();
            let library_width = if panels.library_open {
                state.prefs.panel_widths[0].clamp(MIN_PANE, MAX_PANE)
            } else {
                RAIL_WIDTH
            };
            let running_width = if panels.running_open {
                state.prefs.panel_widths[1].clamp(MIN_PANE, MAX_PANE)
            } else {
                RAIL_WIDTH
            };
            let library = Rect::from_min_max(
                body.min,
                egui::pos2(body.left() + library_width, body.bottom()),
            );
            let running = Rect::from_min_max(
                egui::pos2(body.right() - running_width, body.top()),
                body.max,
            );
            let center = Rect::from_min_max(
                egui::pos2(library.right(), body.top()),
                egui::pos2(running.left(), body.bottom()),
            );

            pane_background(ui, library, t, true);
            pane_background(ui, running, t, false);
            ui.painter().rect_filled(center, 0, t.bg);

            if panels.library_open {
                library_pane(ui, library, state, scroll_to, t, &mut panels);
            } else {
                panel_rail(ui, library, Panel::Library, state, t, &mut panels);
            }
            if panels.running_open {
                running_pane(ui, running, state, t, &mut panels);
            } else {
                panel_rail(ui, running, Panel::Running, state, t, &mut panels);
            }

            detail_pane(ui, center, state, t);
            if state.selected_game.is_some() {
                let island_width = 400.0_f32.min((center.width() - 48.0).max(0.0));
                let island_bounds = Rect::from_min_max(
                    egui::pos2(center.center().x - island_width / 2.0, center.top()),
                    egui::pos2(center.center().x + island_width / 2.0, center.bottom() + 8.0),
                );
                island::show(ui, state, island_bounds, t);
            }

            gutter(
                ui,
                body,
                library.right() - 5.0,
                Panel::Library,
                &mut panels,
                state,
                t,
            );
            gutter(
                ui,
                body,
                running.left() - 4.0,
                Panel::Running,
                &mut panels,
                state,
                t,
            );
        });

    reset_button(ui, state, t);
    ui.ctx().data_mut(|data| data.insert_temp(id, panels));
}

fn pane_background(ui: &egui::Ui, rect: Rect, t: Tokens, right_border: bool) {
    ui.painter().rect_filled(rect, 0, t.surface);
    let x = if right_border { rect.right() } else { rect.left() };
    ui.painter().line_segment(
        [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
        Stroke::new(1.0, t.border),
    );
}

fn library_pane(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut AppState,
    scroll_to: Option<usize>,
    t: Tokens,
    panels: &mut Panels,
) {
    let content = Rect::from_min_max(
        rect.min + egui::vec2(16.0, 16.0),
        rect.max - egui::vec2(16.0, 0.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content)
            .layout(Layout::top_down(Align::Min)),
    );
    list::show(&mut child, state, t, scroll_to);

    let toggle_rect = Rect::from_min_size(
        egui::pos2(rect.right() - 56.0, rect.top() + 14.0),
        egui::vec2(44.0, 44.0),
    );
    if pane_button(ui, toggle_rect, "Collapse games", "‹", t).clicked() {
        panels.open(Panel::Library, false);
    }
}

fn panel_rail(
    ui: &mut egui::Ui,
    rect: Rect,
    panel: Panel,
    state: &mut AppState,
    t: Tokens,
    panels: &mut Panels,
) {
    let label = match panel {
        Panel::Library => "Expand games",
        Panel::Running => "Expand running games",
    };
    let button_rect = Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 34.0),
        egui::vec2(44.0, 44.0),
    );
    let response = ui.interact(button_rect, Id::new(("wide-rail", panel as u8)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    if response.hovered() {
        ui.painter().rect_filled(button_rect, tokens::R_SM, t.hover);
    }
    if response.has_focus() {
        focus_ring(ui, button_rect, t);
    }
    match panel {
        Panel::Library => paint_library_icon(ui, button_rect.shrink(13.0), t.text),
        Panel::Running => widgets::icon(
            ui,
            Rect::from_center_size(button_rect.center(), egui::vec2(18.0, 18.0)),
            widgets::Icon::Running,
            t.text,
        ),
    }
    caption::attach(
        &response,
        if panel == Panel::Library {
            "Games"
        } else {
            "Running games"
        },
    );
    if response.clicked() {
        panels.open(panel, true);
    }

    if panel == Panel::Running && state.has_running() {
        let mut y = button_rect.bottom() + 16.0;
        for row in state.rows.iter().take(8) {
            let art = Rect::from_center_size(
                egui::pos2(rect.center().x, y + 14.0),
                egui::vec2(28.0, 28.0),
            );
            game_art(ui, state, art, &row.game_id, &row.name, t);
            y += 36.0;
        }
    }
}

fn pane_button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &'static str,
    glyph: &'static str,
    t: Tokens,
) -> egui::Response {
    let response = ui.interact(rect, Id::new(("wide-pane-button", label)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    if response.hovered() {
        ui.painter().rect_filled(rect, tokens::R_SM, t.hover);
    }
    if response.has_focus() {
        focus_ring(ui, rect, t);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        tokens::font(ui.ctx(), 24.0, Weight::Regular),
        t.text,
    );
    response
}

fn running_pane(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut AppState,
    t: Tokens,
    panels: &mut Panels,
) {
    let header = Rect::from_min_size(rect.min, egui::vec2(rect.width(), HEADER_HEIGHT));
    ui.painter().line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, t.border),
    );
    let collapse = Rect::from_center_size(
        egui::pos2(header.right() - 34.0, header.center().y),
        egui::vec2(44.0, 44.0),
    );
    if pane_button(ui, collapse, "Collapse running games", "›", t).clicked() {
        panels.open(Panel::Running, false);
    }
    ui.painter().text(
        egui::pos2(header.left() + 16.0, header.center().y),
        Align2::LEFT_CENTER,
        "RUNNING",
        tokens::font(ui.ctx(), 11.0, Weight::SemiBold),
        t.text,
    );
    ui.painter().text(
        egui::pos2(collapse.left() - 8.0, header.center().y),
        Align2::RIGHT_CENTER,
        state.rows.len().to_string(),
        tokens::mono(12.0),
        t.fg,
    );

    let list_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, header.bottom() + 8.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 8.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    if state.rows.is_empty() {
        child.add_space(24.0);
        child.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new("Nothing running")
                    .font(tokens::font(ui.ctx(), 14.0, Weight::Medium))
                    .color(t.fg),
            );
            ui.label(
                egui::RichText::new("Games you start appear here with a timer.")
                    .font(tokens::font(ui.ctx(), 13.0, Weight::Regular))
                    .color(t.text),
            );
        });
        return;
    }

    let rows = state.rows.clone();
    let mut selected = None;
    let mut stop = None;
    ScrollArea::vertical()
        .id_salt("wide-running-list")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for row in &rows {
                let (row_rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), RUN_ROW_HEIGHT),
                    Sense::click(),
                );
                response.widget_info(|| {
                    WidgetInfo::selected(
                        WidgetType::Button,
                        true,
                        state.selected_game.as_deref() == Some(row.game_id.as_str()),
                        &row.name,
                    )
                });
                ui.painter().rect(
                    row_rect,
                    tokens::R,
                    t.bg,
                    Stroke::new(
                        1.0,
                        if response.hovered() { t.text } else { t.border },
                    ),
                    StrokeKind::Inside,
                );
                if response.has_focus() {
                    focus_ring(ui, row_rect.shrink(3.0), t);
                }
                let art = Rect::from_center_size(
                    egui::pos2(row_rect.left() + 28.0, row_rect.center().y),
                    egui::vec2(32.0, 32.0),
                );
                game_art(ui, state, art, &row.game_id, &row.name, t);
                let stop_rect = Rect::from_center_size(
                    egui::pos2(row_rect.right() - 40.0, row_rect.center().y),
                    egui::vec2(56.0, 32.0),
                );
                let stop_button = ui.interact(
                    stop_rect,
                    Id::new(("wide-running-stop", &row.game_id)),
                    Sense::click(),
                );
                stop_button.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        true,
                        format!("Stop {}", row.name),
                    )
                });
                ui.painter().rect(
                    stop_rect,
                    tokens::R,
                    if stop_button.hovered() { t.muted } else { t.surface },
                    Stroke::new(1.0, t.border),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    stop_rect.center(),
                    Align2::CENTER_CENTER,
                    "Stop",
                    tokens::font(ui.ctx(), 13.0, Weight::SemiBold),
                    t.fg,
                );
                if stop_button.has_focus() {
                    focus_ring(ui, stop_rect, t);
                }
                let text_left = art.right() + 12.0;
                let text_right = stop_rect.left() - 8.0;
                ui.painter().text(
                    egui::pos2(text_left, row_rect.top() + 21.0),
                    Align2::LEFT_CENTER,
                    &row.name,
                    tokens::font(ui.ctx(), 14.0, Weight::Medium),
                    t.fg,
                );
                ui.painter().circle_filled(
                    egui::pos2(text_left + 3.0, row_rect.top() + 44.0),
                    3.0,
                    t.fg,
                );
                let timer_rect = Rect::from_min_max(
                    egui::pos2(text_left + 12.0, row_rect.top() + 33.0),
                    egui::pos2(text_right, row_rect.bottom() - 5.0),
                );
                let mut timer_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(timer_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                timer_ui.add(
                    egui::Label::new(
                        egui::RichText::new(forger_core::supervisor::format_elapsed(row.elapsed))
                            .font(tokens::mono(13.0))
                            .color(t.text),
                    )
                    .truncate()
                    .selectable(false),
                );
                if stop_button.clicked() {
                    stop = Some(row.game_id.clone());
                } else if response.clicked() {
                    selected = Some(row.game_id.clone());
                }
            }
        });
    if let Some(id) = selected {
        state.selected_game = Some(id.clone());
        state.selected_running = Some(id);
    }
    if let Some(id) = stop {
        state.stop_running(&id);
    }
}

fn gutter(
    ui: &mut egui::Ui,
    body: Rect,
    x: f32,
    panel: Panel,
    panels: &mut Panels,
    state: &mut AppState,
    t: Tokens,
) {
    let rect = Rect::from_min_size(
        egui::pos2(x, body.top()),
        egui::vec2(GUTTER_WIDTH, body.height()),
    );
    let response = ui.interact(rect, Id::new(("wide-gutter", panel as u8)), Sense::drag());
    let label = match panel {
        Panel::Library => "Games panel width",
        Panel::Running => "Running panel width",
    };
    let index = panel as usize;
    let value = if panels.is_open(panel) {
        state.prefs.panel_widths[index]
    } else {
        RAIL_WIDTH
    };
    response.widget_info(|| WidgetInfo::labeled(WidgetType::ResizeHandle, true, label));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_numeric_value(f64::from(value));
        node.set_min_numeric_value(f64::from(MIN_PANE));
        node.set_max_numeric_value(f64::from(MAX_PANE));
        node.set_numeric_value_step(f64::from(KEYBOARD_STEP));
    });
    if response.drag_started() {
        ui.ctx()
            .data_mut(|data| data.insert_temp(response.id.with("base"), value));
    }
    if response.dragged() {
        let base = ui
            .ctx()
            .data(|data| data.get_temp::<f32>(response.id.with("base")))
            .unwrap_or(value);
        let sign = if panel == Panel::Library { 1.0 } else { -1.0 };
        apply_resize(panel, resized_width(base, sign * response.drag_delta().x), panels, state);
    }
    if response.has_focus() {
        if ui.input(|input| input.key_pressed(Key::Enter)) {
            panels.open(panel, !panels.is_open(panel));
        }
        for key in [Key::ArrowLeft, Key::ArrowRight] {
            if ui.input(|input| input.key_pressed(key))
                && let Some(resize) =
                    keyboard_resize(state.prefs.panel_widths[index], panels.is_open(panel), panel, key)
            {
                apply_resize(panel, resize, panels, state);
            }
        }
    }
    if response.hovered() || response.has_focus() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        ui.painter().rect_filled(
            Rect::from_center_size(rect.center(), egui::vec2(if response.has_focus() { 2.0 } else { 1.0 }, rect.height())),
            0,
            t.fg.gamma_multiply(if response.has_focus() { 1.0 } else { 0.5 }),
        );
    }
}

fn apply_resize(panel: Panel, resize: Resize, panels: &mut Panels, state: &mut AppState) {
    match resize {
        Resize::Collapsed => panels.open(panel, false),
        Resize::Open(width) => {
            state.prefs.panel_widths[panel as usize] = width;
            panels.open(panel, true);
        }
    }
}

fn reset_button(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    let screen = ui.ctx().content_rect();
    let rect = Rect::from_min_size(
        egui::pos2(screen.right() - 72.0, screen.bottom() - 34.0),
        egui::vec2(28.0, 24.0),
    );
    let response = ui.interact(rect, Id::new("reset-panel-widths"), Sense::click());
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, true, "Reset panel widths")
    });
    if response.hovered() {
        ui.painter().rect_filled(rect, tokens::R_SM, t.muted);
    }
    if response.has_focus() {
        focus_ring(ui, rect, t);
    }
    let icon = rect.shrink2(egui::vec2(6.0, 5.0));
    ui.painter().rect_stroke(
        icon,
        2,
        Stroke::new(1.4, t.text),
        StrokeKind::Inside,
    );
    for ratio in [1.0 / 3.0, 2.0 / 3.0] {
        let x = egui::lerp(icon.left()..=icon.right(), ratio);
        ui.painter().vline(x, icon.y_range(), Stroke::new(1.4, t.text));
    }
    caption::attach(&response, "Reset panel widths");
    if response.clicked() {
        reset_widths(state);
    }
}

fn focus_ring(ui: &egui::Ui, rect: Rect, t: Tokens) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        tokens::R_SM,
        Stroke::new(2.0, t.fg),
        StrokeKind::Outside,
    );
}

fn paint_library_icon(ui: &egui::Ui, rect: Rect, color: egui::Color32) {
    let size = (rect.width() - 2.0) / 2.0;
    for row in 0..2 {
        for column in 0..2 {
            let tile = Rect::from_min_size(
                rect.min + egui::vec2(column as f32 * (size + 2.0), row as f32 * (size + 2.0)),
                Vec2::splat(size),
            );
            ui.painter().rect_stroke(
                tile,
                1,
                Stroke::new(1.4, color),
                StrokeKind::Inside,
            );
        }
    }
}

fn detail_pane(ui: &mut egui::Ui, rect: Rect, state: &mut AppState, _t: Tokens) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(40.0, 32.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect);
    if state.selected_index().is_none() {
        child.with_layout(Layout::top_down_justified(Align::Center), |ui| {
            ui.add_space((rect.height() - 220.0).max(0.0) / 2.0);
            ui.heading("Pick a game from your quest");
            ui.label("Discord will think it’s running.");
        });
    } else {
        child.label("Game details");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;
    use crate::state::{AppDirs, AppState};
    use crate::ui::test_support;
    use eframe::egui::{accesskit::Role, Key};
    use egui_kittest::kittest::Queryable;

    #[test]
    fn layout_breakpoint_is_880_pixels() {
        assert!(!is_wide(879.99));
        assert!(is_wide(880.0));
    }

    #[test]
    fn open_panel_changes_only_the_requested_pane() {
        let mut panels = Panels::default();
        panels.open(Panel::Running, true);
        assert!(panels.library_open);
        assert!(panels.running_open);
        panels.open(Panel::Library, false);
        assert!(!panels.library_open);
        assert!(panels.running_open);
    }

    #[test]
    fn gutter_drag_clamps_saved_width_to_240_through_440() {
        assert_eq!(resized_width(300.0, -200.0), Resize::Collapsed);
        assert_eq!(resized_width(300.0, -70.0), Resize::Open(240.0));
        assert_eq!(resized_width(300.0, 200.0), Resize::Open(440.0));
    }

    #[test]
    fn keyboard_resize_uses_sixteen_pixel_steps_and_panel_direction() {
        assert_eq!(
            keyboard_resize(300.0, true, Panel::Library, Key::ArrowRight),
            Some(Resize::Open(316.0))
        );
        assert_eq!(
            keyboard_resize(300.0, true, Panel::Running, Key::ArrowRight),
            Some(Resize::Open(284.0))
        );
        assert_eq!(
            keyboard_resize(300.0, false, Panel::Running, Key::ArrowLeft),
            Some(Resize::Open(240.0))
        );
    }

    #[test]
    fn pane_widths_persist_through_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let mut prefs = Prefs {
            panel_widths: [344.0, 272.0],
            ..Prefs::default()
        };
        prefs.save(&path).unwrap();
        prefs = Prefs::load(&path);
        assert_eq!(prefs.panel_widths, [344.0, 272.0]);
    }

    #[test]
    fn reset_restores_default_widths_and_shows_the_prototype_toast() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.prefs.panel_widths = [440.0, 240.0];
        reset_widths(&mut state);
        assert_eq!(state.prefs.panel_widths, [300.0, 256.0]);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("Panel widths reset")
        );
    }

    #[test]
    fn wide_surface_exposes_two_keyboard_operable_gutters() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        let splitters: Vec<_> = harness.query_all_by_role(Role::Splitter).collect();
        assert_eq!(splitters.len(), 2);
        harness.get_by_role_and_label(Role::Splitter, "Games panel width");
        harness.get_by_role_and_label(Role::Splitter, "Running panel width");
    }

    #[test]
    fn wide_library_collapses_to_an_expandable_rail() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        harness.get_by_label("Collapse games").click();
        harness.run_steps(2);
        harness.get_by_label("Expand games");
        assert!(harness.query_by_label("Search games").is_none());
    }
}
