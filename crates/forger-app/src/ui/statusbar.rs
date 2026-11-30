//! The bottom status bar (CSS `.statusbar`, L392–411), its activity panel
//! (`.activity`/`.log`, L385–389) and the toast (`.toast`, L462–467).

use eframe::egui::{
    self, Align, Align2, Button, Frame, Id, Layout, Margin, RichText, ScrollArea, TextEdit,
};

use super::tokens::Tokens;
use super::widgets::{Icon, icon_button};
use crate::app::LogView;
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    egui::Panel::bottom("native-status")
        .exact_size(44.0)
        .frame(
            Frame::new()
                .fill(t.surface)
                .inner_margin(Margin::symmetric(16, 4)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let text = if state.loading {
                    "Checking Discord…"
                } else if state.catalog_error.is_some() {
                    "Couldn’t reach Discord · Try again"
                } else {
                    "Saved game list · Check"
                };
                if ui
                    .add_enabled(!state.loading, Button::new(text).frame(false))
                    .on_hover_text(
                        state
                            .source_label()
                            .unwrap_or_else(|| "Check Discord for new games".into()),
                    )
                    .clicked()
                {
                    state.retry_catalog();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Activity, "Activity", egui::vec2(28.0, 32.0), t)
                        .clicked()
                    {
                        state.activity_open = !state.activity_open;
                    }
                    if state.update_available.is_some() {
                        ui.hyperlink_to("Update available", forger_core::config::RELEASES_URL);
                    }
                });
            });
        });
}

/// The log panel above the status bar, shown while Activity is expanded.
pub fn activity(ui: &mut egui::Ui, logs: &mut LogView, t: Tokens) {
    egui::Panel::bottom("native-log")
        .exact_size(100.0)
        .frame(Frame::new().fill(t.surface).inner_margin(12))
        .show(ui, |ui| {
            ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                let mut text = logs.text();
                ui.add(
                    TextEdit::multiline(&mut text)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .frame(Frame::NONE),
                );
            });
        });
}

/// The status notice, centred 136 px above the window bottom.
pub fn toast(ctx: &egui::Context, state: &AppState, t: Tokens) {
    let Some(notice) = &state.notice else {
        return;
    };
    egui::Area::new(Id::new("native-toast"))
        .anchor(Align2::CENTER_BOTTOM, [0.0, -136.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(t.fg)
                .corner_radius(8)
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.set_max_width(320.0);
                    ui.label(RichText::new(&notice.text).color(t.bg));
                });
        });
}
