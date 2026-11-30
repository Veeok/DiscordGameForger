//! The selected-game island floating over the list (CSS `.player`, L336–384).

use eframe::egui::{self, Align, Button, Label, Layout, RichText, Sense, Stroke};

use super::game_art;
use super::tokens::{self, Tokens};
use super::widgets::{self, Icon, icon_button};
use crate::app::STUB_BYTES;
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, rect: egui::Rect, t: Tokens) {
    let Some(index) = state.selected_index() else {
        return;
    };
    let id = state.game_id(index).unwrap_or_default().to_owned();
    let running = state.is_running(&id);
    let minutes = state.selected_goal();
    let elapsed = state
        .rows
        .iter()
        .find(|r| r.game_id == id)
        .map(|r| r.elapsed);
    let safe = state.details.contains("Will launch:");
    let status = if !safe && !running {
        "Can’t run — no safe file".into()
    } else if let Some(minutes) = minutes {
        let left = std::time::Duration::from_secs(u64::from(minutes) * 60)
            .saturating_sub(elapsed.unwrap_or_default());
        format!("{:02}:{:02} left", left.as_secs() / 60, left.as_secs() % 60)
    } else if let Some(elapsed) = elapsed {
        forger_core::supervisor::format_elapsed(elapsed)
    } else if safe {
        "Ready to play".into()
    } else {
        "Can’t run — no safe file".into()
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    egui::Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 8))
        .show(&mut child, |ui| {
            ui.set_min_width(rect.width() - 18.0);
            ui.horizontal(|ui| {
                let (art, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::hover());
                game_art(ui, state, art, &id, state.game_name(index), t);
                ui.spacing_mut().item_spacing.x = 4.0;
                let count_width = if state.rows.len() >= 2 { 60.0 } else { 0.0 };
                let goal_width = if minutes.is_some() { 60.0 } else { 44.0 };
                let name_width =
                    (ui.available_width() - 48.0 - goal_width - count_width - 16.0).max(8.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(name_width, 48.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.add(
                            Label::new(RichText::new(state.game_name(index)).strong()).truncate(),
                        );
                        ui.add(
                            Label::new(RichText::new(status).size(12.0).color(t.text)).truncate(),
                        );
                    },
                );
                if state.rows.len() >= 2
                    && ui
                        .add_sized(
                            [count_width, 44.0],
                            Button::new(
                                RichText::new(format!("{} running", state.rows.len())).size(12.0),
                            )
                            .frame(false),
                        )
                        .clicked()
                {
                    state.running_open = true;
                }
                let goal = if let Some(minutes) = minutes {
                    ui.add_sized(
                        [goal_width, 44.0],
                        Button::new(RichText::new(format!("{minutes} min")).size(12.0))
                            .frame(false),
                    )
                } else {
                    icon_button(
                        ui,
                        Icon::Goal,
                        "Set session goal",
                        egui::vec2(goal_width, 44.0),
                        t,
                    )
                };
                ui.ctx()
                    .accesskit_node_builder(goal.id, |node| node.set_label("Set session goal"));
                egui::Popup::menu(&goal)
                    .align(egui::emath::RectAlign::TOP_END)
                    .show(|ui| {
                        ui.set_min_width(168.0);
                        if ui.selectable_label(minutes.is_none(), "No goal").clicked() {
                            state.set_selected_goal(None);
                            ui.close();
                        }
                        for m in [5, 10, 15, 30, 60] {
                            if ui
                                .selectable_label(minutes == Some(m), format!("{m} min"))
                                .clicked()
                            {
                                state.set_selected_goal(Some(m));
                                ui.close();
                            }
                        }
                        if let Some(m) = minutes.filter(|m| ![5, 10, 15, 30, 60].contains(m))
                            && ui.selectable_label(true, format!("{m} min")).clicked()
                        {
                            state.set_selected_goal(Some(m));
                            ui.close();
                        }
                        let custom = minutes.is_some_and(|m| ![5, 10, 15, 30, 60].contains(&m));
                        if ui
                            .button(if custom {
                                "Edit duration…"
                            } else {
                                "Custom…"
                            })
                            .clicked()
                        {
                            state.custom_minutes = minutes.unwrap_or(15);
                            state.custom_goal_open = true;
                            ui.close();
                        }
                    });
                let enabled = running || (safe && state.can_start());
                if widgets::play(ui, running, enabled, t).clicked() {
                    if running {
                        state.stop_running(&id);
                    } else {
                        state.start_selected(STUB_BYTES);
                    }
                }
            });
        });
    {
        let fraction = minutes.zip(elapsed).map_or(0.0, |(m, elapsed)| {
            (elapsed.as_secs_f32() / (f32::from(m) * 60.0)).min(1.0)
        });
        let track =
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.max);
        ui.painter().rect_filled(track, 0, t.border);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(track.min, egui::vec2(track.width() * fraction, 3.0)),
            0,
            tokens::PRIMARY,
        );
    }
}
