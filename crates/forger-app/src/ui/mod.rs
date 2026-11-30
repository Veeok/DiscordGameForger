//! Native portrait surface; all game actions still go through AppState.
pub mod thumbnails;
pub mod tokens;
mod widgets;

use crate::{
    app::{LogView, SEARCH_ID, SEARCH_LABEL, STUB_BYTES},
    prefs::Appearance,
    state::AppState,
};
use eframe::egui::{
    self, Align, Align2, Button, Frame, Id, Label, Layout, Margin, Modal, RichText, ScrollArea,
    Sense, Stroke, TextEdit,
};
use tokens::Tokens;
use widgets::{Icon, icon_button};

pub fn draw(ui: &mut egui::Ui, state: &mut AppState, logs: &mut LogView, scroll_to: Option<usize>) {
    thumbnails::begin_frame(ui.ctx());
    resize_edges(ui.ctx());
    let dark = match state.prefs.theme {
        Appearance::System => ui
            .ctx()
            .input(|i| i.raw.system_theme == Some(egui::Theme::Dark)),
        Appearance::Dark => true,
        Appearance::Light => false,
    };
    let t = Tokens::new(dark);
    // Cache the OS setting, rather than entering Win32 for every painted row.
    let os_motion = ui.ctx().data_mut(|d| {
        *d.get_temp_mut_or_insert_with(
            Id::new("system-reduced-motion"),
            crate::platform::reduced_motion,
        )
    });
    t.style(
        ui.style_mut(),
        dark,
        state.prefs.motion_seconds(0.2, os_motion),
    );
    let theme_key = Id::new("native-applied-theme");
    let mode = (dark, state.prefs.reduce_motion || os_motion);
    if ui.ctx().data(|d| d.get_temp::<(bool, bool)>(theme_key)) != Some(mode) {
        ui.ctx()
            .all_styles_mut(|style| t.style(style, dark, if mode.1 { 0.0 } else { 0.2 }));
        ui.ctx().data_mut(|d| d.insert_temp(theme_key, mode));
    }
    titlebar(ui, state, t);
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
    if state.activity_open {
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
    if state.has_running() {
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
                ScrollArea::vertical().id_salt("rail-icons")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false,false]).show(ui,|ui| {
                ui.spacing_mut().item_spacing.y=4.0;
                for row in &state.rows {
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::click());
                    let art = egui::Rect::from_center_size(rect.center(), egui::vec2(28.0, 28.0));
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
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Show {}",row.name))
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
    egui::CentralPanel::default()
        .frame(Frame::new().fill(t.bg).inner_margin(16))
        .show(ui, |ui| {
            let search = ui.add_sized(
                [ui.available_width(), 40.0],
                TextEdit::singleline(&mut state.query)
                    .id(Id::new(SEARCH_ID))
                    .hint_text("Search games   /")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(12, 8)),
            );
            ui.ctx()
                .accesskit_node_builder(search.id, |node| node.set_label(SEARCH_LABEL));
            if search.changed() {
                state.apply_query();
            }
            ui.label(
                RichText::new(format!("{} games", state.count_text()))
                    .size(12.0)
                    .color(t.text),
            );
            let bounds = ui.max_rect();
            let selected = state.selected_game.is_some();
            let height = (ui.available_height() - if selected { 88.0 } else { 0.0 }).max(48.0);
            if !state.loading && !state.filtered.is_empty() {
                let list = ScrollArea::vertical()
                    .id_salt("native-games")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show_rows(ui, 48.0, state.filtered.len(), |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let mut clicked = None;
                        for position in range {
                            let index = state.filtered[position];
                            let name = state.game_name(index);
                            crate::theme::ensure_cjk(ui.ctx(), name);
                            let selected = state.selected_game.as_deref() == state.game_id(index);
                            let (rect, r) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 48.0),
                                Sense::click(),
                            );
                            r.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    true,
                                    selected,
                                    name,
                                )
                            });
                            if selected || r.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    8,
                                    if selected { t.selected } else { t.muted },
                                );
                            }
                            let art = egui::Rect::from_min_size(
                                rect.min + egui::vec2(8.0, 8.0),
                                egui::vec2(32.0, 32.0),
                            );
                            let game = state.catalog.as_ref().and_then(|c| c.get(index));
                            if !game.is_some_and(|g| {
                                thumbnails::paint(ui, art, &g.id, g.icon_hash.as_deref())
                            }) {
                                widgets::tile(
                                    ui,
                                    egui::Rect::from_min_size(
                                        rect.min + egui::vec2(8.0, 8.0),
                                        egui::vec2(32.0, 32.0),
                                    ),
                                    name,
                                    t,
                                );
                            }
                            let text_rect = egui::Rect::from_min_max(
                                rect.min + egui::vec2(52.0, 4.0),
                                rect.max - egui::vec2(16.0, 0.0),
                            );
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(text_rect)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            child.spacing_mut().item_spacing.y = 0.0;
                            child.add(
                                Label::new(RichText::new(name).size(14.0).color(t.fg))
                                    .truncate()
                                    .selectable(false),
                            );
                            child.label(RichText::new("Game").size(12.0).color(t.text));
                            if state.game_id(index).is_some_and(|id| state.is_running(id)) {
                                ui.painter().circle_filled(
                                    egui::pos2(rect.right() - 8.0, rect.center().y),
                                    4.0,
                                    t.fg,
                                );
                            }
                            if scroll_to == Some(position) {
                                r.scroll_to_me(Some(Align::Center));
                            }
                            if r.on_hover_text(name).clicked() {
                                clicked = Some(index);
                            }
                        }
                        if let Some(index) = clicked {
                            state.select_game(index);
                        }
                    });
                thumbnails::note_scroll(ui.ctx(), list.state.offset.y);
            }
            if state.loading {
                ui.label(crate::state::LOADING_TEXT);
                for _ in 0..7 {
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 48.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            r.min + egui::vec2(8.0, 8.0),
                            egui::vec2(32.0, 32.0),
                        ),
                        4,
                        t.muted,
                    );
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            r.min + egui::vec2(52.0, 18.0),
                            egui::vec2(r.width() * 0.6, 12.0),
                        ),
                        4,
                        t.muted,
                    );
                }
            } else if state.filtered.is_empty() {
                ui.label(format!("No games match “{}”", state.query.trim()));
                ui.label("Try the name shown in your Discord quest.");
                if state.can_retry() && ui.button("Retry").clicked() {
                    state.retry_catalog();
                }
            }
            if selected {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(bounds.left(), bounds.bottom() - 66.0),
                    egui::vec2(bounds.width(), 66.0),
                );
                island(ui, state, rect, t);
            }
        });
    if let Some(notice) = &state.notice {
        egui::Area::new(Id::new("native-toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -136.0])
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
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
    if state.running_open {
        drawer(ui.ctx(), state, t);
    }
    if state.settings_open {
        settings(ui.ctx(), state, t, dark, os_motion);
    }
    if state.custom_goal_open {
        custom_goal(ui.ctx(), state, t);
    }
}

fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let rect = ctx.content_rect();
    let (position, pressed, maximized) = ctx.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.primary_pressed(),
            i.viewport().maximized.unwrap_or(false),
        )
    });
    if maximized {
        return;
    }
    let Some(p) = position else { return };
    let edge = (
        p.x < rect.left() + 4.0,
        p.x > rect.right() - 4.0,
        p.y < rect.top() + 4.0,
        p.y > rect.bottom() - 4.0,
    );
    let direction = match edge {
        (true, _, true, _) => Some((D::NorthWest, C::ResizeNwSe)),
        (_, true, true, _) => Some((D::NorthEast, C::ResizeNeSw)),
        (true, _, _, true) => Some((D::SouthWest, C::ResizeNeSw)),
        (_, true, _, true) => Some((D::SouthEast, C::ResizeNwSe)),
        (true, _, _, _) => Some((D::West, C::ResizeHorizontal)),
        (_, true, _, _) => Some((D::East, C::ResizeHorizontal)),
        (_, _, true, _) => Some((D::North, C::ResizeVertical)),
        (_, _, _, true) => Some((D::South, C::ResizeVertical)),
        _ => None,
    };
    if let Some((direction, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

fn titlebar(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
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

fn island(ui: &mut egui::Ui, state: &mut AppState, rect: egui::Rect, t: Tokens) {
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
    Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(8, 8))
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

fn select_id(state: &mut AppState, id: &str) {
    if let Some(index) = state
        .catalog
        .as_ref()
        .and_then(|c| (0..c.len()).find(|&i| state.game_id(i) == Some(id)))
    {
        state.select_game(index);
    }
}

fn game_art(ui: &egui::Ui, state: &AppState, rect: egui::Rect, id: &str, name: &str, t: Tokens) {
    let hash = state
        .catalog
        .as_ref()
        .and_then(|c| c.games().iter().find(|g| g.id == id))
        .and_then(|g| g.icon_hash.as_deref());
    if !thumbnails::paint(ui, rect, id, hash) {
        widgets::tile(ui, rect, name, t);
    }
}

fn drawer(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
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

fn settings(ctx: &egui::Context, state: &mut AppState, t: Tokens, dark: bool, os_motion: bool) {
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

fn custom_goal(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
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
