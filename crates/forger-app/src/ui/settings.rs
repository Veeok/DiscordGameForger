//! The settings dialog (CSS `#settingsDialog`, L579–626) and the custom-duration
//! dialog that the island's goal menu opens.

use eframe::egui::{self, Align, Frame, Id, Layout, Modal, RichText, Stroke};

use super::tokens::Tokens;
use super::widgets::{self, Icon, icon_button};
use crate::prefs::Appearance;
use crate::state::AppState;

pub fn show(ctx: &egui::Context, state: &mut AppState, t: Tokens, dark: bool, os_motion: bool) {
    let response = Modal::new(Id::new("settings"))
        .backdrop_color(t.scrim)
        .frame(
            Frame::new()
                .fill(t.surface)
                .stroke(Stroke::new(1.0, t.border))
                .corner_radius(8)
                .inner_margin(16),
        )
        .show(ctx, |ui| {
            t.style(
                ui.style_mut(),
                dark,
                state.prefs.motion_seconds(0.2, os_motion),
            );
            ui.set_width((ctx.content_rect().width() - 64.0).min(320.0));
            ui.horizontal(|ui| {
                ui.heading("Settings");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Close, "Close settings", egui::vec2(32.0, 32.0), t)
                        .clicked()
                    {
                        state.settings_open = false;
                    }
                });
            });
            ui.separator();
            ui.label("Appearance");
            ui.label(
                RichText::new("System follows Windows setting.")
                    .small()
                    .color(t.text),
            );
            ui.horizontal(|ui| {
                for (value, label) in [
                    (Appearance::System, "System"),
                    (Appearance::Light, "Light"),
                    (Appearance::Dark, "Dark"),
                ] {
                    ui.selectable_value(&mut state.prefs.theme, value, label);
                }
            });
            for (label, desc, value) in [
                (
                    "Open Running automatically",
                    "Show game starts in wide window.",
                    &mut state.prefs.auto_open_running,
                ),
                (
                    "Check updates automatically",
                    "Look for a new version when the app opens.",
                    &mut state.prefs.auto_update_check,
                ),
                (
                    "Reduce motion",
                    "The system’s reduced-motion setting always applies.",
                    &mut state.prefs.reduce_motion,
                ),
            ] {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width() - 48.0, 52.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.label(RichText::new(label).strong());
                            ui.label(RichText::new(desc).small().color(t.text));
                        },
                    );
                    widgets::switch(ui, value, label, t);
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Version");
                ui.monospace(format!("v{}", forger_core::config::VERSION));
            });
        });
    if response.should_close() {
        state.settings_open = false;
    }
}

pub fn custom_goal(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
    let response = Modal::new(Id::new("custom-goal"))
        .backdrop_color(t.scrim)
        .show(ctx, |ui| {
            ui.set_width(288.0);
            ui.heading("Custom duration");
            ui.label("Set a local time goal for this game.");
            ui.add(
                egui::DragValue::new(&mut state.custom_minutes)
                    .range(1..=10080)
                    .suffix(" minutes"),
            );
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    state.custom_goal_open = false;
                }
                if ui.button("Set duration").clicked() {
                    state.set_selected_goal(Some(state.custom_minutes));
                    state.custom_goal_open = false;
                }
            });
        });
    if response.should_close() {
        state.custom_goal_open = false;
    }
}
