//! The running-games rail (CSS `.rail`, L166–173) and the drawer it opens
//! (`.running-head`/`.run`, L309–335).

use eframe::egui::{
    self, Align, Align2, Button, Frame, Id, Label, Layout, Margin, Modal, RichText, ScrollArea,
    Sense, Stroke,
};

use super::game_art;
use super::tokens::Tokens;
use super::widgets::{Icon, icon_button};
use crate::state::AppState;

/// The icon rail on the right edge, shown while anything runs.
pub fn rail(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    egui::Panel::right("native-running-rail")
        .exact_size(48.0)
        .frame(
            Frame::new()
                .fill(t.surface)
                .inner_margin(Margin::symmetric(2, 12)),
        )
        .show(ui, |ui| {
            if icon_button(
                ui,
                Icon::Running,
                "Running games",
                egui::vec2(44.0, 44.0),
                t,
            )
            .clicked()
            {
                state.running_open = true;
            }
            let mut select = None;
            ScrollArea::vertical()
                .id_salt("rail-icons")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for row in &state.rows {
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::click());
                        let art =
                            egui::Rect::from_center_size(rect.center(), egui::vec2(28.0, 28.0));
                        game_art(ui, state, art, &row.game_id, &row.name, t);
                        if state.selected_game.as_deref() == Some(&row.game_id) {
                            ui.painter().rect_stroke(
                                art.expand(3.0),
                                4,
                                Stroke::new(2.0, t.fg),
                                egui::StrokeKind::Outside,
                            );
                        }
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                format!("Show {}", row.name),
                            )
                        });
                        if r.on_hover_text(&row.name).clicked() {
                            select = Some(row.game_id.clone());
                        }
                    }
                });
            if let Some(id) = select {
                select_id(state, &id);
            }
        });
}

/// The drawer listing every running game, opened from the rail.
pub fn show(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
    let size = ctx.content_rect().size();
    let response = Modal::new(Id::new("running-drawer"))
        .backdrop_color(t.scrim)
        .area(
            egui::Area::new(Id::new("running-drawer"))
                .anchor(Align2::RIGHT_TOP, [0.0, 45.0])
                .order(egui::Order::Foreground),
        )
        .frame(Frame::new().fill(t.surface).inner_margin(16))
        .show(ctx, |ui| {
            let (dark, duration) = (ui.visuals().dark_mode, ui.style().animation_time);
            t.style(ui.style_mut(), dark, duration);
            ui.set_width((size.x - 88.0).min(264.0));
            ui.set_min_height((size.y - 121.0).max(100.0));
            ui.horizontal(|ui| {
                ui.heading("Running");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        Icon::Close,
                        "Close running games",
                        egui::vec2(32.0, 32.0),
                        t,
                    )
                    .clicked()
                    {
                        state.running_open = false;
                    }
                });
            });
            if state.rows.is_empty() {
                ui.label("Nothing running");
            }
            let mut stop = None;
            let mut select = None;
            ScrollArea::vertical().show(ui, |ui| {
                for row in &state.rows {
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 64.0),
                        Sense::click(),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            state.selected_game.as_deref() == Some(&row.game_id),
                            &row.name,
                        )
                    });
                    ui.painter().rect_filled(rect, 8, t.bg);
                    ui.painter().rect_stroke(
                        rect,
                        8,
                        Stroke::new(1.0, if response.hovered() { t.text } else { t.border }),
                        egui::StrokeKind::Inside,
                    );
                    let art = egui::Rect::from_min_size(
                        rect.min + egui::vec2(12.0, 16.0),
                        egui::vec2(32.0, 32.0),
                    );
                    game_art(ui, state, art, &row.game_id, &row.name, t);
                    let stop_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.right() - 60.0, rect.top() + 16.0),
                        egui::vec2(48.0, 32.0),
                    );
                    let stop_button = ui.put(
                        stop_rect,
                        Button::new(RichText::new("Stop").size(13.0))
                            .fill(egui::Color32::TRANSPARENT)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(8),
                    );
                    ui.ctx().accesskit_node_builder(stop_button.id, |node| {
                        node.set_label(format!("Stop {}", row.name))
                    });
                    let name_rect = egui::Rect::from_min_max(
                        rect.min + egui::vec2(56.0, 10.0),
                        egui::pos2(stop_rect.left() - 8.0, rect.top() + 31.0),
                    );
                    ui.put(
                        name_rect,
                        Label::new(RichText::new(&row.name).size(14.0).color(t.fg))
                            .truncate()
                            .selectable(false),
                    );
                    let pulse = if ui.style().animation_time == 0.0 {
                        1.0
                    } else {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(16));
                        ui.input(|i| 0.65 + 0.35 * (i.time * std::f64::consts::TAU / 1.6).cos())
                            as f32
                    };
                    ui.painter().circle_filled(
                        rect.min + egui::vec2(59.0, 44.0),
                        3.0,
                        t.fg.gamma_multiply(pulse),
                    );
                    let timer = egui::Rect::from_min_max(
                        rect.min + egui::vec2(68.0, 34.0),
                        egui::pos2(stop_rect.left() - 4.0, rect.bottom() - 8.0),
                    );
                    ui.put(
                        timer,
                        Label::new(
                            RichText::new(forger_core::supervisor::format_elapsed(row.elapsed))
                                .monospace()
                                .size(13.0)
                                .color(t.text),
                        )
                        .truncate()
                        .selectable(false),
                    );
                    if stop_button.clicked() {
                        stop = Some(row.game_id.clone());
                    } else if response.clicked() {
                        select = Some(row.game_id.clone());
                    }
                }
            });
            if let Some(id) = select {
                select_id(state, &id);
            }
            if let Some(id) = stop {
                state.stop_running(&id);
            }
        });
    if response.should_close() {
        state.running_open = false;
    }
}

fn select_id(state: &mut AppState, id: &str) {
    if let Some(index) = state
        .catalog
        .as_ref()
        .and_then(|c| (0..c.len()).find(|&i| state.game_id(i) == Some(id)))
    {
        state.select_game(index);
    }
}
