//! The custom title bar (CSS `.titlebar`, L107–146) and its window buttons.

use eframe::egui::{self, Align2, Frame, Margin, Sense, Stroke};

use super::tokens::Tokens;
use super::widgets::{self, Icon, icon_button};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    egui::Panel::top("native-titlebar")
        .exact_size(45.0)
        .frame(Frame::new().fill(t.surface).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 188.0).max(80.0);
                let (rect, r) =
                    ui.allocate_exact_size(egui::vec2(w, 44.0), Sense::click_and_drag());
                widgets::app_mark(
                    ui,
                    egui::Rect::from_min_size(
                        rect.min + egui::vec2(16.0, 14.0),
                        egui::vec2(16.0, 16.0),
                    ),
                    t,
                );
                ui.painter().text(
                    rect.left_center() + egui::vec2(40.0, 0.0),
                    Align2::LEFT_CENTER,
                    "Game Spoofer",
                    crate::theme::title_font(ui.ctx()),
                    t.fg,
                );
                if r.drag_started() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if r.double_clicked() {
                    maximize(ui.ctx());
                }
                if icon_button(ui, Icon::Settings, "Settings", egui::vec2(46.0, 44.0), t).clicked()
                {
                    state.settings_open = true;
                }
                let (divider, _) = ui.allocate_exact_size(egui::vec2(4.0, 44.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        divider.center() - egui::vec2(0.0, 8.0),
                        divider.center() + egui::vec2(0.0, 8.0),
                    ],
                    Stroke::new(1.0, t.border),
                );
                if icon_button(ui, Icon::Minimize, "Minimize", egui::vec2(46.0, 44.0), t).clicked()
                {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if icon_button(ui, Icon::Maximize, "Maximize", egui::vec2(46.0, 44.0), t).clicked()
                {
                    maximize(ui.ctx());
                }
                if icon_button(ui, Icon::Close, "Close", egui::vec2(46.0, 44.0), t).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
}

fn maximize(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
}
