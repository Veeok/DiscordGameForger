//! The running-games rail (CSS `.rail`, L166–173) and the drawer it opens
//! (`.running-head`/`.run`, L309–335).

use eframe::egui::epaint::Shadow;
use eframe::egui::{self, Align, Align2, Frame, Id, Label, Layout, ScrollArea, Sense, Stroke};

use super::caption;
use super::game_art;
use super::tokens::{self, DUR, DUR_SLOW, R, R_SM, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::state::AppState;

const TITLEBAR_HEIGHT: f32 = 45.0;
const STATUSBAR_HEIGHT: f32 = 44.0;
const RAIL_WIDTH: f32 = 48.0;
const DRAWER_MAX_WIDTH: f32 = 296.0;
const DRAWER_GUTTER: f32 = 56.0;
const HEADER_HEIGHT: f32 = 56.0;
const ROW_HEIGHT: f32 = 64.0;

fn rail_button_id() -> Id {
    Id::new("running-rail-button")
}

fn collapse_button_id() -> Id {
    Id::new("running-drawer-collapse")
}

/// The icon rail on the right edge, shown while anything runs.
pub fn rail(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    egui::Panel::right("native-running-rail")
        .exact_size(RAIL_WIDTH)
        .frame(Frame::new().fill(t.surface))
        .show(ui, |ui| {
            let panel = ui.max_rect();
            ui.painter().line_segment(
                [panel.left_top(), panel.left_bottom()],
                Stroke::new(1.0, t.border),
            );

            let button_rect = egui::Rect::from_min_size(
                egui::pos2(panel.left() + 2.0, panel.top() + 12.0),
                egui::vec2(44.0, 44.0),
            );
            let caption_text = format!("Running games · {}", state.rows.len());
            let button = ui.interact(button_rect, rail_button_id(), Sense::click());
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Running games")
            });
            paint_icon_button(ui, button_rect, &button, Icon::Running, t);
            caption::attach(&button, &caption_text);
            if button.clicked() {
                state.running_open = true;
            }

            let divider_y = button_rect.bottom() + 8.0;
            ui.painter().line_segment(
                [
                    egui::pos2(panel.left() + 8.0, divider_y),
                    egui::pos2(panel.right() - 8.0, divider_y),
                ],
                Stroke::new(1.0, t.border),
            );

            let mut select = None;
            let scroll_rect = egui::Rect::from_min_max(
                egui::pos2(panel.left(), divider_y + 1.0),
                panel.right_bottom(),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(scroll_rect)
                    .layout(Layout::top_down(Align::Center)),
            );
            ScrollArea::vertical()
                .id_salt("rail-icons")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for row in &state.rows {
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::click());
                        let art =
                            egui::Rect::from_center_size(rect.center(), egui::vec2(28.0, 28.0));
                        let selected = state.selected_game.as_deref() == Some(&row.game_id);
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Button,
                                true,
                                selected,
                                format!("Show {}", row.name),
                            )
                        });
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_selected(selected);
                        });
                        if response.hovered() {
                            ui.painter().rect_filled(rect, R_SM, t.hover);
                        }
                        if response.has_focus() {
                            paint_focus_ring(ui, rect, R_SM, t);
                        }
                        if selected {
                            ui.painter().rect_filled(art.expand(4.0), R, t.fg);
                            ui.painter()
                                .rect_filled(art.expand(2.0), R_SM + 2, t.surface);
                        }
                        game_art(ui, state, art, &row.game_id, &row.name, t);
                        if response.clicked() {
                            select = Some(row.game_id.clone());
                        }
                        if response.hovered() {
                            caption::attach(&response, &row.name);
                        }
                        if selected {
                            ui.painter().rect_stroke(
                                art,
                                4,
                                Stroke::new(1.0, t.border),
                                egui::StrokeKind::Inside,
                            );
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
    let window = ctx.content_rect();
    let main = egui::Rect::from_min_max(
        egui::pos2(window.left(), window.top() + TITLEBAR_HEIGHT),
        egui::pos2(window.right(), window.bottom() - STATUSBAR_HEIGHT),
    );
    let width = DRAWER_MAX_WIDTH.min((main.width() - DRAWER_GUTTER).max(0.0));
    let openness = drawer_openness(ctx, state);
    if !state.running_open {
        return;
    }

    let scrim = egui::Area::new(Id::new("running-drawer-scrim"))
        .fixed_pos(main.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_min_size(main.size());
            let rect = egui::Rect::from_min_size(ui.min_rect().min, main.size());
            let response = ui.interact(rect, Id::new("running-drawer-scrim-hit"), Sense::click());
            ui.painter()
                .rect_filled(rect, 0, t.scrim.gamma_multiply(openness));
            response
        })
        .inner;

    if scrim.clicked() {
        begin_close(ctx, state.has_running());
    }
    if !state.settings_open
        && !state.custom_goal_open
        && ctx.input(|input| input.key_pressed(egui::Key::Escape))
    {
        begin_close(ctx, state.has_running());
    }

    let x = main.right() - width + (width + 32.0) * (1.0 - openness);
    egui::Area::new(Id::new("running-drawer"))
        .fixed_pos(egui::pos2(x, main.top()))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_min_size(egui::vec2(width, main.height()));
            let drawer =
                egui::Rect::from_min_size(ui.min_rect().min, egui::vec2(width, main.height()));
            ui.painter().add(
                Shadow {
                    offset: [-12, 0],
                    blur: 32,
                    spread: 0,
                    color: t.shadow,
                }
                .as_shape(drawer, 0),
            );
            ui.painter().rect_filled(drawer, 0, t.surface);
            ui.painter().line_segment(
                [drawer.left_top(), drawer.left_bottom()],
                Stroke::new(1.0, t.border),
            );
            drawer_contents(ui, drawer, state, t);
        });
}

fn drawer_contents(ui: &mut egui::Ui, drawer: egui::Rect, state: &mut AppState, t: Tokens) {
    let header = egui::Rect::from_min_size(drawer.min, egui::vec2(drawer.width(), HEADER_HEIGHT));
    ui.painter().line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, t.border),
    );

    let collapse_rect = egui::Rect::from_center_size(
        egui::pos2(header.right() - 12.0 - 22.0, header.center().y),
        egui::vec2(44.0, 44.0),
    );
    let collapse = ui.interact(collapse_rect, collapse_button_id(), Sense::click());
    collapse.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Collapse running games")
    });
    let focus_on_open = ui.ctx().data_mut(|data| {
        let id = Id::new("running-drawer-focus-on-open");
        let focus = data.get_temp::<bool>(id).unwrap_or(false);
        data.remove::<bool>(id);
        focus
    });
    if focus_on_open {
        collapse.request_focus();
    }
    if collapse.hovered() {
        ui.painter().rect_filled(collapse_rect, R_SM, t.hover);
    }
    if collapse.has_focus() {
        paint_focus_ring(ui, collapse_rect, R_SM, t);
    }
    ui.painter().text(
        collapse_rect.center(),
        Align2::CENTER_CENTER,
        "›",
        tokens::font(ui.ctx(), 24.0, Weight::Regular),
        t.text,
    );
    caption::attach(&collapse, "Collapse running games");
    if collapse.clicked() {
        begin_close(ui.ctx(), state.has_running());
    }

    let count_rect = egui::Rect::from_min_size(
        egui::pos2(collapse_rect.left() - 32.0, header.top()),
        egui::vec2(24.0, HEADER_HEIGHT),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(count_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.add(
                Label::new(
                    egui::RichText::new(state.rows.len().to_string())
                        .font(tokens::mono(12.0))
                        .color(t.fg),
                )
                .selectable(false),
            );
        },
    );
    let title_rect = egui::Rect::from_min_max(
        egui::pos2(header.left() + 16.0, header.top()),
        egui::pos2(count_rect.left() - 8.0, header.bottom()),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(title_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.add(
                Label::new(tokens::text(
                    ui.ctx(),
                    "RUNNING",
                    11.0,
                    Weight::SemiBold,
                    t.text,
                    0.08,
                ))
                .selectable(false),
            );
        },
    );

    let list_rect = egui::Rect::from_min_max(
        egui::pos2(drawer.left() + 8.0, header.bottom() + 8.0),
        egui::pos2(drawer.right() - 8.0, drawer.bottom() - 8.0),
    );
    let mut list_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    if state.rows.is_empty() {
        empty_state(&mut list_ui, t);
        return;
    }

    let mut select = None;
    let mut stop = None;
    ScrollArea::vertical()
        .id_salt("running-list")
        .auto_shrink([false, false])
        .show(&mut list_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for row in &state.rows {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), ROW_HEIGHT),
                    Sense::click(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        true,
                        state.selected_game.as_deref() == Some(&row.game_id),
                        &row.name,
                    )
                });
                ui.painter().rect_filled(rect, R, t.bg);
                ui.painter().rect_stroke(
                    rect,
                    R,
                    Stroke::new(1.0, if response.hovered() { t.text } else { t.border }),
                    egui::StrokeKind::Inside,
                );
                if response.has_focus() {
                    paint_focus_ring(ui, rect.shrink(3.0), R_SM, t);
                }

                let art = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 28.0, rect.center().y),
                    egui::vec2(32.0, 32.0),
                );
                game_art(ui, state, art, &row.game_id, &row.name, t);
                let art_response =
                    ui.interact(art, Id::new(("running-art", &row.game_id)), Sense::hover());
                art_response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Image,
                        true,
                        format!("Running game art: {}", row.name),
                    )
                });

                let stop_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.right() - 40.0, rect.center().y),
                    egui::vec2(56.0, 32.0),
                );
                let stop_button = ui.interact(
                    stop_rect,
                    Id::new(("running-stop", &row.game_id)),
                    Sense::click(),
                );
                stop_button.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("Stop {}", row.name),
                    )
                });
                ui.painter().rect_filled(
                    stop_rect,
                    R,
                    if stop_button.hovered() {
                        t.muted
                    } else {
                        t.surface
                    },
                );
                ui.painter().rect_stroke(
                    stop_rect,
                    R,
                    Stroke::new(
                        1.0,
                        if stop_button.hovered() {
                            t.text
                        } else {
                            t.border
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                if stop_button.has_focus() {
                    paint_focus_ring(ui, stop_rect, R, t);
                }
                ui.painter().text(
                    stop_rect.center(),
                    Align2::CENTER_CENTER,
                    "Stop",
                    tokens::font(ui.ctx(), 13.0, Weight::SemiBold),
                    t.fg,
                );

                let text_left = art.right() + 12.0;
                let text_right = stop_rect.left() - 8.0;
                let name_rect = egui::Rect::from_min_max(
                    egui::pos2(text_left, rect.top() + 10.0),
                    egui::pos2(text_right, rect.top() + 32.0),
                );
                place_left_label(
                    ui,
                    name_rect,
                    Label::new(
                        egui::RichText::new(&row.name)
                            .font(tokens::font(ui.ctx(), 14.0, Weight::Medium))
                            .color(t.fg),
                    )
                    .truncate()
                    .selectable(false),
                );

                let pulse = if ui.style().animation_time == 0.0 {
                    1.0
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(16));
                    ui.input(|input| {
                        0.65 + 0.35 * (input.time * std::f64::consts::TAU / 1.6).cos() as f32
                    })
                };
                let timer_rect = egui::Rect::from_min_max(
                    egui::pos2(text_left + 12.0, rect.top() + 34.0),
                    egui::pos2(text_right, rect.bottom() - 8.0),
                );
                let timer_response = place_left_label(
                    ui,
                    timer_rect,
                    Label::new(
                        egui::RichText::new(forger_core::supervisor::format_elapsed(row.elapsed))
                            .font(tokens::mono(13.0))
                            .color(t.text),
                    )
                    .truncate()
                    .selectable(false),
                );
                let dot_center = egui::pos2(text_left + 3.0, timer_response.rect.center().y);
                let dot_rect = egui::Rect::from_center_size(dot_center, egui::vec2(6.0, 6.0));
                let dot_response = ui.interact(
                    dot_rect,
                    Id::new(("running-timer-dot", &row.game_id)),
                    Sense::hover(),
                );
                dot_response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Other,
                        true,
                        format!("Running timer dot: {}", row.name),
                    )
                });
                ui.painter()
                    .circle_filled(dot_center, 3.0, t.fg.gamma_multiply(pulse));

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
}

fn place_left_label(ui: &mut egui::Ui, rect: egui::Rect, label: Label) -> egui::Response {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| ui.add(label),
    )
    .inner
}

fn empty_state(ui: &mut egui::Ui, t: Tokens) {
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add(
            Label::new(
                egui::RichText::new("Nothing running")
                    .font(tokens::font(ui.ctx(), 14.0, Weight::Medium))
                    .color(t.fg),
            )
            .selectable(false),
        );
        ui.add(
            Label::new(
                egui::RichText::new("Games you start appear here with a timer.")
                    .font(tokens::font(ui.ctx(), 13.0, Weight::Regular))
                    .color(t.text),
            )
            .selectable(false),
        );
    });
}

fn paint_icon_button(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    icon: Icon,
    t: Tokens,
) {
    if response.hovered() {
        ui.painter().rect_filled(rect, R_SM, t.hover);
    }
    if response.has_focus() {
        paint_focus_ring(ui, rect, R_SM, t);
    }
    widgets::icon(
        ui,
        egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
        icon,
        t.text,
    );
}

fn paint_focus_ring(ui: &egui::Ui, rect: egui::Rect, radius: u8, t: Tokens) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        radius.saturating_add(2),
        Stroke::new(2.0, t.fg),
        egui::StrokeKind::Inside,
    );
}

fn begin_close(ctx: &egui::Context, has_running: bool) {
    let now = ctx.input(|input| input.time);
    ctx.data_mut(|data| data.insert_temp(Id::new("running-drawer-close-at"), now));
    ctx.memory_mut(|memory| {
        if has_running {
            memory.request_focus(rail_button_id());
        } else if let Some(focused) = memory.focused() {
            memory.surrender_focus(focused);
        }
    });
    ctx.request_repaint();
}

fn drawer_openness(ctx: &egui::Context, state: &mut AppState) -> f32 {
    let now = ctx.input(|input| input.time);
    let reduced = ctx.global_style().animation_time == 0.0;
    let visible_id = Id::new("running-drawer-visible");
    let open_at_id = Id::new("running-drawer-open-at");
    let close_at_id = Id::new("running-drawer-close-at");

    if let Some(close_at) = ctx.data(|data| data.get_temp::<f64>(close_at_id)) {
        if reduced || now - close_at >= f64::from(DUR) {
            state.running_open = false;
            ctx.data_mut(|data| {
                data.remove::<f64>(close_at_id);
                data.remove::<bool>(visible_id);
                data.remove::<f64>(open_at_id);
            });
            return 0.0;
        }
        ctx.request_repaint();
        return 1.0 - tokens::ease_out(((now - close_at) as f32 / DUR).clamp(0.0, 1.0));
    }

    let was_visible = ctx.data(|data| data.get_temp::<bool>(visible_id).unwrap_or(false));
    if !was_visible {
        ctx.data_mut(|data| {
            data.insert_temp(visible_id, true);
            data.insert_temp(open_at_id, now);
            data.insert_temp(Id::new("running-drawer-focus-on-open"), true);
        });
    }
    if reduced {
        return 1.0;
    }
    let open_at = ctx
        .data(|data| data.get_temp::<f64>(open_at_id))
        .unwrap_or(now);
    let progress = ((now - open_at) as f32 / DUR_SLOW).clamp(0.0, 1.0);
    if progress < 1.0 {
        ctx.request_repaint();
    }
    tokens::ease_out(progress)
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use eframe::egui::accesskit::Role;
    use eframe::egui::{self, Key};
    use egui_kittest::kittest::{NodeT, Queryable};
    use forger_core::supervisor::Row;

    use super::super::test_support::{self, App};

    fn state_with_rows(count: usize) -> crate::state::AppState {
        let mut state = test_support::catalog_state();
        for index in 0..count {
            state.rows.push(Row {
                game_id: state.game_id(index).expect("sample id").to_owned(),
                name: state.game_name(index).to_owned(),
                pid: 0,
                elapsed: Duration::from_secs(5),
            });
        }
        if count > 0 {
            state.selected_game = Some(state.rows[0].game_id.clone());
        }
        state
    }

    fn open_harness(count: usize) -> egui_kittest::Harness<'static, App> {
        let mut state = state_with_rows(count);
        state.running_open = true;
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness
    }

    #[test]
    fn header_is_small_caps_running_count_and_chevron() {
        let harness = open_harness(1);
        let heading = harness.get_by_role_and_label(Role::Label, "RUNNING");
        let count = harness.get_by_role_and_label(Role::Label, "1");
        let collapse = harness.get_by_role_and_label(Role::Button, "Collapse running games");

        assert!(heading.rect().left() < count.rect().left());
        assert!(count.rect().right() <= collapse.rect().left());
        assert_eq!(collapse.rect().size(), egui::vec2(44.0, 44.0));
    }

    #[test]
    fn rows_are_left_aligned_with_dot_timer_and_stop() {
        let harness = open_harness(1);
        let name = harness.state().state.rows[0].name.clone();
        let stop_label = format!("Stop {name}");
        let stop = harness.get_by_role_and_label(Role::Button, &stop_label);
        let row = harness
            .query_all_by_role_and_label(Role::Button, &name)
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("whole running row is selectable");
        let name_label = harness
            .query_all_by_role_and_label(Role::Label, &name)
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("drawer name is inside the selectable row");
        let art_label = format!("Running game art: {name}");
        let art = harness.get_by_role_and_label(Role::Image, &art_label);
        let timer = harness
            .query_all_by_role_and_label(Role::Label, "00:00:05")
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("drawer timer is inside the selectable row");
        let dot_label = format!("Running timer dot: {name}");
        let dot = harness.get_by_label(&dot_label);

        assert_eq!(name_label.rect().left(), art.rect().right() + 12.0);
        assert_eq!(timer.rect().left(), dot.rect().right() + 6.0);
        assert_eq!(dot.rect().center().y, timer.rect().center().y);
        assert!(timer.rect().right() <= stop.rect().left());
        assert_eq!(stop.rect().height(), 32.0);
        assert!(stop.rect().center().y >= row.rect().top());
        assert!(stop.rect().center().y <= row.rect().bottom());
    }

    #[test]
    fn scrim_click_and_escape_close() {
        let mut harness = open_harness(1);
        harness.input_mut().events.extend([
            egui::Event::PointerMoved(egui::pos2(20.0, 100.0)),
            egui::Event::PointerButton {
                pos: egui::pos2(20.0, 100.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: egui::pos2(20.0, 100.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        harness.run_steps(3);
        assert!(!harness.state().state.running_open);

        harness.state_mut().state.running_open = true;
        harness.run_steps(3);
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().state.running_open);
    }

    #[test]
    fn opening_from_rail_focuses_collapse_button() {
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.get_by_label("Running games").click();
        harness.run_steps(3);

        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Collapse running games")
                .is_focused()
        );
    }

    #[test]
    fn escape_returns_focus_to_rail_button() {
        let mut harness = open_harness(1);
        harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .focus();
        harness.run_steps(2);
        harness.key_press(Key::Escape);
        harness.run_steps(3);

        assert!(harness.get_by_label("Running games").is_focused());
    }

    #[test]
    fn scrim_close_returns_focus_to_rail_button() {
        let mut harness = open_harness(1);
        harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .focus();
        harness.run_steps(2);
        harness.input_mut().events.extend([
            egui::Event::PointerMoved(egui::pos2(20.0, 100.0)),
            egui::Event::PointerButton {
                pos: egui::pos2(20.0, 100.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: egui::pos2(20.0, 100.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        harness.run_steps(3);

        assert!(harness.get_by_label("Running games").is_focused());
    }

    #[test]
    fn rail_hidden_without_running_games() {
        let mut empty = test_support::harness_for(state_with_rows(0), egui::vec2(400.0, 640.0));
        empty.run_steps(3);
        assert!(empty.query_by_label("Running games").is_none());

        let mut running = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        running.run_steps(3);
        running.get_by_role_and_label(Role::Button, "Running games");
    }

    #[test]
    fn rail_selected_icon_has_ring() {
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let name = harness.state().state.rows[0].name.clone();
        let icon_label = format!("Show {name}");
        let icon = harness.get_by_role_and_label(Role::Button, &icon_label);
        assert!(
            icon.accesskit_node().is_selected() == Some(true),
            "aria-current equivalent marks the icon whose game is selected"
        );
        assert_eq!(icon.rect().size(), egui::vec2(44.0, 44.0));
    }

    #[test]
    fn empty_state_copy() {
        let harness = open_harness(0);
        harness.get_by_role_and_label(Role::Label, "Nothing running");
        harness.get_by_role_and_label(Role::Label, "Games you start appear here with a timer.");
    }
}
