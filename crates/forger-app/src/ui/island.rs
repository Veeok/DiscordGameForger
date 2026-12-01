//! Selected-game island floating over the list (prototype `.player`).

use std::time::Duration;

use eframe::egui::{self, Align, FontId, Key, Label, Layout, RichText, Sense, Stroke, Vec2};

use super::caption;
use super::tokens::{self, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::app::STUB_BYTES;
use crate::state::AppState;

const ISLAND_HEIGHT: f32 = 64.0;
const GOAL_MENU_WIDTH: f32 = 176.0;
const GOAL_PRESETS: [u16; 5] = [5, 10, 15, 30, 60];

#[derive(Clone, Copy, Debug)]
struct IslandLayout {
    rect: egui::Rect,
    game_image: Option<egui::Rect>,
}

fn island_layout(list_rect: egui::Rect) -> IslandLayout {
    let rect = egui::Rect::from_min_max(
        egui::pos2(
            list_rect.left(),
            list_rect.bottom() - tokens::S2 - ISLAND_HEIGHT,
        ),
        egui::pos2(list_rect.right(), list_rect.bottom() - tokens::S2),
    );
    IslandLayout {
        rect,
        game_image: None,
    }
}

#[derive(Clone, Debug)]
struct StatusPresentation {
    text: String,
    font: FontId,
    color_is_fg: bool,
    show_eq: bool,
}

fn status_presentation(
    running: bool,
    goal_minutes: Option<u16>,
    elapsed: Option<Duration>,
    safe: bool,
) -> StatusPresentation {
    let elapsed = elapsed.unwrap_or_default();
    if running {
        if let Some(minutes) = goal_minutes {
            let goal = Duration::from_secs(u64::from(minutes) * 60);
            let left = goal.saturating_sub(elapsed);
            return StatusPresentation {
                text: if left.is_zero() {
                    "Goal reached".to_owned()
                } else {
                    format!("{} left", format_countdown(left))
                },
                font: tokens::mono(12.0),
                color_is_fg: true,
                show_eq: true,
            };
        }
        return StatusPresentation {
            text: forger_core::supervisor::format_elapsed(elapsed),
            font: tokens::mono(12.0),
            color_is_fg: true,
            show_eq: true,
        };
    }

    if let Some(minutes) = goal_minutes.filter(|_| safe) {
        return StatusPresentation {
            text: format!(
                "{} left",
                format_countdown(Duration::from_secs(u64::from(minutes) * 60))
            ),
            font: FontId::proportional(12.0),
            color_is_fg: false,
            show_eq: false,
        };
    }

    StatusPresentation {
        text: if safe {
            "Ready to play"
        } else {
            "Can’t run — no safe file"
        }
        .to_owned(),
        font: FontId::proportional(12.0),
        color_is_fg: false,
        show_eq: false,
    }
}

fn format_countdown(value: Duration) -> String {
    let seconds = value.as_secs();
    if seconds >= 3600 {
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn eq_bar_scales(seconds: f64) -> [f32; 3] {
    std::array::from_fn(|index| {
        let phase = ((seconds + f64::from(index as u32) * 0.3) % 0.9) / 0.9;
        let wave = (phase * std::f64::consts::TAU).cos() as f32;
        0.65 - 0.35 * wave
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GoalItemKind {
    Option,
    Separator,
}

#[derive(Clone, Debug)]
struct GoalItem {
    value: Option<u16>,
    label: String,
    selected: bool,
    kind: GoalItemKind,
    custom_action: bool,
}

fn goal_items(minutes: Option<u16>) -> Vec<GoalItem> {
    let custom = minutes.filter(|value| !GOAL_PRESETS.contains(value));
    let mut items = Vec::with_capacity(9);
    items.push(GoalItem {
        value: None,
        label: "No goal".to_owned(),
        selected: minutes.is_none(),
        kind: GoalItemKind::Option,
        custom_action: false,
    });
    items.extend(GOAL_PRESETS.map(|value| GoalItem {
        value: Some(value),
        label: format!("{value} min"),
        selected: minutes == Some(value),
        kind: GoalItemKind::Option,
        custom_action: false,
    }));
    if let Some(value) = custom {
        items.push(GoalItem {
            value: Some(value),
            label: format!("{value} min"),
            selected: true,
            kind: GoalItemKind::Option,
            custom_action: false,
        });
    }
    items.push(GoalItem {
        value: None,
        label: String::new(),
        selected: false,
        kind: GoalItemKind::Separator,
        custom_action: false,
    });
    items.push(GoalItem {
        value: custom,
        label: if custom.is_some() {
            "Edit duration…"
        } else {
            "Custom…"
        }
        .to_owned(),
        selected: false,
        kind: GoalItemKind::Option,
        custom_action: true,
    });
    items
}

#[cfg(test)]
fn goal_menu_rect(trigger: egui::Rect, size: Vec2) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(
            trigger.right() - size.x,
            trigger.top() - tokens::S1 - size.y,
        ),
        size,
    )
}

fn move_goal_focus(current: usize, key: Key, len: usize) -> usize {
    match key {
        Key::ArrowDown => (current + 1).min(len.saturating_sub(1)),
        Key::ArrowUp => current.saturating_sub(1),
        Key::Home => 0,
        Key::End => len.saturating_sub(1),
        _ => current,
    }
}

#[derive(Clone, Copy)]
struct FocusRing {
    radius: f32,
    stroke: Stroke,
}

fn play_focus_ring(rect: egui::Rect, focused: bool) -> Option<FocusRing> {
    focused.then_some(FocusRing {
        radius: rect.width() * 0.5 + 3.0,
        stroke: Stroke::new(2.0, tokens::PRIMARY),
    })
}

fn island_fill(t: Tokens) -> egui::Color32 {
    if t.bg == tokens::ON_PRIMARY {
        t.bg
    } else {
        t.surface
    }
}

fn goal_picker_idle_fill(t: Tokens) -> egui::Color32 {
    t.surface
}

fn goal_menu_fill(t: Tokens) -> egui::Color32 {
    if t.bg == tokens::ON_PRIMARY {
        t.bg
    } else {
        t.muted
    }
}

fn play_shadow(hovered: bool) -> egui::epaint::Shadow {
    if hovered {
        egui::epaint::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: tokens::PRIMARY_SHADOW_HOVER,
        }
    } else {
        egui::epaint::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: tokens::PRIMARY_SHADOW,
        }
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState, list_rect: egui::Rect, t: Tokens) {
    let Some(index) = state.selected_index() else {
        return;
    };
    let layout = island_layout(list_rect);
    debug_assert!(layout.game_image.is_none());
    let rect = layout.rect;
    let id = state.game_id(index).unwrap_or_default().to_owned();
    let name = state.game_name(index).to_owned();
    let running = state.is_running(&id);
    let minutes = state.selected_goal();
    let elapsed = state
        .rows
        .iter()
        .find(|row| row.game_id == id)
        .map(|row| row.elapsed);
    let safe = state.details.contains("Will launch:");
    let status = status_presentation(running, minutes, elapsed, safe);
    let island_response = ui.interact(rect, ui.id().with("selected-game-island"), Sense::hover());
    island_response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Player"));

    paint_shadows(ui, rect, t);
    ui.painter().rect(
        rect,
        tokens::R,
        island_fill(t),
        Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );

    let fraction = minutes.zip(elapsed).map_or(0.0, |(goal, elapsed)| {
        (elapsed.as_secs_f32() / (f32::from(goal) * 60.0)).min(1.0)
    });
    // `.quest-track { inset: auto 0 0; height: 3px }` inside `.player` whose
    // `overflow: hidden` clips it to the 8 px border radius: the track sits in
    // the padding box, so it never covers the island's own border.
    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 1.0, rect.bottom() - 4.0),
        egui::pos2(rect.right() - 1.0, rect.bottom() - 1.0),
    );
    let track_radius = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: tokens::R,
        se: tokens::R,
    };
    ui.painter().rect_filled(track, track_radius, t.border);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(track.min, egui::vec2(track.width() * fraction, 3.0)),
        track_radius,
        tokens::PRIMARY,
    );

    let content = egui::Rect::from_min_max(
        rect.min + egui::vec2(tokens::S2, tokens::S1),
        rect.max - egui::vec2(tokens::S1, tokens::S1),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(content)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_width(content.width());
            ui.spacing_mut().item_spacing.x = 12.0;
            let count_width = if state.rows.len() >= 2 { 64.0 } else { 0.0 };
            let goal_width = if minutes.is_some() { 64.0 } else { 44.0 };
            let visible_controls = if state.rows.len() >= 2 { 3.0 } else { 2.0 };
            let name_width =
                (content.width() - count_width - goal_width - 48.0 - 12.0 * visible_controls)
                    .max(32.0);

            show_now(ui, name_width, &name, &status, t);

            if state.rows.len() >= 2 {
                let count = ui.add_sized(
                    [count_width, 44.0],
                    egui::Button::new(
                        RichText::new(format!("{} running", state.rows.len()))
                            .font(tokens::font(ui.ctx(), 12.0, Weight::Regular))
                            .color(t.text),
                    )
                    .frame(false),
                );
                if count.clicked() {
                    state.running_open = true;
                }
                if count.has_focus() {
                    ui.painter().rect_stroke(
                        count.rect.expand(2.0),
                        tokens::R,
                        Stroke::new(2.0, t.fg),
                        egui::StrokeKind::Outside,
                    );
                }
            }

            let goal = goal_button(ui, minutes, goal_width, t);
            show_goal_menu(ui, state, &goal, minutes, t);

            let enabled = running || (safe && state.can_start());
            if play_button(ui, running, enabled, t).clicked() {
                if running {
                    state.stop_running(&id);
                } else {
                    state.start_selected(STUB_BYTES);
                }
            }
        },
    );
}

fn paint_shadows(ui: &egui::Ui, rect: egui::Rect, t: Tokens) {
    let painter = ui.painter();
    painter.add(
        egui::epaint::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: t.shadow,
        }
        .as_shape(rect, tokens::R),
    );
    painter.add(
        egui::epaint::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: t.shadow,
        }
        .as_shape(rect, tokens::R),
    );
}

fn show_now(ui: &mut egui::Ui, width: f32, name: &str, status: &StatusPresentation, t: Tokens) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 48.0),
        Layout::top_down(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 0.0;
            ui.set_width(width);
            ui.add(
                Label::new(
                    RichText::new(name)
                        .font(tokens::font(ui.ctx(), 14.0, Weight::SemiBold))
                        .color(t.fg),
                )
                .truncate()
                .selectable(false),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if status.show_eq {
                    paint_eq(ui, t);
                }
                ui.add(
                    Label::new(
                        RichText::new(&status.text)
                            .font(if status.show_eq {
                                status.font.clone()
                            } else {
                                tokens::font(ui.ctx(), 12.0, Weight::Regular)
                            })
                            .color(if status.color_is_fg { t.fg } else { t.text }),
                    )
                    .truncate()
                    .selectable(false),
                );
            });
        },
    );
}

fn paint_eq(ui: &mut egui::Ui, t: Tokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
    let animate = ui.style().animation_time > 0.0;
    let seconds = if animate {
        ui.ctx().request_repaint_after(Duration::from_millis(16));
        ui.input(|input| input.time)
    } else {
        0.45
    };
    for (index, scale) in eq_bar_scales(seconds).into_iter().enumerate() {
        let height = 10.0 * scale;
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + index as f32 * 4.0, rect.bottom() - height),
            egui::vec2(2.0, height),
        );
        ui.painter().rect_filled(bar, 1, t.fg);
    }
}

fn goal_button(ui: &mut egui::Ui, minutes: Option<u16>, width: f32, t: Tokens) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 44.0), Sense::click());
    let popup_id = egui::Popup::default_response_id(&response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            if let Some(value) = minutes {
                format!("Session goal: {value} minutes")
            } else {
                "Set session goal".to_owned()
            },
        )
    });

    let fill = if open || response.hovered() || response.has_focus() {
        t.muted
    } else {
        goal_picker_idle_fill(t)
    };
    ui.painter().rect_filled(rect, tokens::R, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            tokens::R,
            Stroke::new(2.0, t.fg),
            egui::StrokeKind::Outside,
        );
    }

    let chevron_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::vec2(12.0, 12.0),
    );
    let chevron_turn = if ui.style().animation_time > 0.0 {
        ui.ctx().animate_bool_with_time_and_easing(
            response.id.with("chevron"),
            open,
            tokens::DUR_FAST,
            tokens::ease_out,
        )
    } else if open {
        1.0
    } else {
        0.0
    };
    paint_chevron(ui, chevron_rect, chevron_turn, t.text);
    let label_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, rect.top()),
        egui::pos2(chevron_rect.left() - 4.0, rect.bottom()),
    );
    if let Some(value) = minutes {
        ui.painter().text(
            label_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{value} min"),
            tokens::font(ui.ctx(), 12.0, Weight::Medium),
            t.fg,
        );
    } else {
        widgets::icon(
            ui,
            egui::Rect::from_center_size(label_rect.center(), egui::vec2(18.0, 18.0)),
            Icon::Goal,
            t.text,
        );
    }
    caption::attach(
        &response,
        "Set a time goal; the game stops when it's reached",
    );
    response
}

fn paint_chevron(ui: &egui::Ui, rect: egui::Rect, turn: f32, color: egui::Color32) {
    let center = rect.center();
    let angle = std::f32::consts::PI * turn;
    let points = [
        egui::vec2(-3.0, 1.5),
        egui::vec2(0.0, -1.5),
        egui::vec2(3.0, 1.5),
    ]
    .map(|point| center + rotate(point, angle));
    ui.painter()
        .add(egui::Shape::line(points.to_vec(), Stroke::new(1.6, color)));
}

fn show_goal_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    trigger: &egui::Response,
    minutes: Option<u16>,
    t: Tokens,
) {
    let popup_id = egui::Popup::default_response_id(trigger);
    let was_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let arrow = trigger.has_focus()
        && ui.input(|input| input.key_pressed(Key::ArrowDown) || input.key_pressed(Key::ArrowUp));
    if arrow {
        egui::Popup::open_id(ui.ctx(), popup_id);
    }
    if was_open && ui.input(|input| input.key_pressed(Key::Tab)) {
        egui::Popup::close_id(ui.ctx(), popup_id);
        trigger.request_focus();
        return;
    }

    let open = was_open || arrow;
    let motion = ui.style().animation_time > 0.0;
    let open_progress = if motion {
        ui.ctx().animate_bool_with_time_and_easing(
            popup_id.with("fade"),
            open,
            tokens::DUR_FAST,
            tokens::ease_out,
        )
    } else if open {
        1.0
    } else {
        0.0
    };
    let menu_fill = goal_menu_fill(t);
    let frame = egui::Frame::new()
        .fill(menu_fill.linear_multiply(open_progress.max(0.01)))
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(tokens::R)
        .inner_margin(egui::Margin::same(4))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: t.shadow,
        });
    let gap = if motion {
        4.0 + 4.0 * open_progress
    } else {
        8.0
    };

    egui::Popup::menu(trigger)
        .id(popup_id)
        .align(egui::emath::RectAlign::TOP_END)
        .align_alternatives(&[])
        .gap(gap)
        .width(GOAL_MENU_WIDTH)
        .frame(frame)
        .show(|ui| {
            ui.multiply_opacity(open_progress.max(0.01));
            ui.set_min_width(GOAL_MENU_WIDTH - 8.0);
            let items = goal_items(minutes);
            let option_count = items
                .iter()
                .filter(|item| item.kind == GoalItemKind::Option)
                .count();
            let mut option_index = 0;
            let mut option_ids = Vec::with_capacity(option_count);
            for item in &items {
                if item.kind == GoalItemKind::Separator {
                    let (separator, _) = ui
                        .allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
                    let line = egui::Rect::from_min_max(
                        egui::pos2(separator.left() + 8.0, separator.center().y),
                        egui::pos2(separator.right() - 8.0, separator.center().y + 1.0),
                    );
                    ui.painter().rect_filled(line, 0, t.border);
                    continue;
                }

                let id = ui.make_persistent_id(("goal-option", option_index));
                option_ids.push(id);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::click());
                let response = ui.interact(rect, id, Sense::click());
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        egui::EventFilter {
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    );
                });
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        true,
                        item.selected,
                        &item.label,
                    )
                });
                if response.hovered() && !response.has_focus() {
                    response.request_focus();
                }
                if response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(rect, tokens::R_SM, t.selected);
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        tokens::R_SM,
                        Stroke::new(2.0, t.fg),
                        egui::StrokeKind::Inside,
                    );
                }
                ui.painter().text(
                    egui::pos2(rect.left() + 12.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &item.label,
                    tokens::font(
                        ui.ctx(),
                        13.0,
                        if item.selected {
                            Weight::SemiBold
                        } else {
                            Weight::Regular
                        },
                    ),
                    t.fg,
                );
                if item.selected {
                    paint_check(
                        ui,
                        egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 16.0, rect.center().y),
                            egui::vec2(16.0, 16.0),
                        ),
                        t.fg,
                    );
                }
                if response.clicked() {
                    if item.custom_action {
                        state.custom_minutes = minutes.unwrap_or(15);
                        state.custom_goal_open = true;
                    } else {
                        state.set_selected_goal(item.value);
                    }
                    ui.close();
                    trigger.request_focus();
                }
                option_index += 1;
            }

            if arrow || !was_open {
                let target = if arrow && ui.input(|input| input.key_pressed(Key::ArrowUp)) {
                    option_ids.len().saturating_sub(1)
                } else {
                    items
                        .iter()
                        .filter(|item| item.kind == GoalItemKind::Option)
                        .position(|item| item.selected)
                        .unwrap_or(0)
                };
                if let Some(id) = option_ids.get(target) {
                    ui.memory_mut(|memory| memory.request_focus(*id));
                }
            } else if let Some(current) = option_ids
                .iter()
                .position(|id| ui.memory(|memory| memory.has_focus(*id)))
            {
                for key in [Key::ArrowDown, Key::ArrowUp, Key::Home, Key::End] {
                    if ui.input(|input| input.key_pressed(key)) {
                        let target = move_goal_focus(current, key, option_ids.len());
                        ui.memory_mut(|memory| memory.request_focus(option_ids[target]));
                        break;
                    }
                }
            }
        });

    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    if was_open && !is_open {
        trigger.request_focus();
    }
}

fn paint_check(ui: &egui::Ui, rect: egui::Rect, color: egui::Color32) {
    let at = |x: f32, y: f32| rect.min + egui::vec2(x, y);
    ui.painter().add(egui::Shape::line(
        vec![at(3.5, 8.5), at(6.5, 11.5), at(12.5, 4.5)],
        Stroke::new(1.7, color),
    ));
}

fn play_button(ui: &mut egui::Ui, running: bool, enabled: bool, t: Tokens) -> egui::Response {
    let response = widgets::play(ui, running, enabled, t);
    let rect = response.rect;

    let motion = ui.style().animation_time > 0.0;
    let hover = if motion {
        ui.ctx().animate_bool_with_time_and_easing(
            response.id.with("hover"),
            enabled && response.hovered(),
            tokens::DUR_FAST,
            tokens::spring,
        )
    } else if enabled && response.hovered() {
        1.0
    } else {
        0.0
    };
    let state_mix = if motion {
        ui.ctx().animate_bool_with_time_and_easing(
            response.id.with("state"),
            running,
            tokens::DUR,
            tokens::spring,
        )
    } else if running {
        1.0
    } else {
        0.0
    };
    let scale = if response.is_pointer_button_down_on() {
        0.94
    } else {
        1.0 + 0.04 * hover
    };
    let radius = 24.0 * scale;
    if enabled {
        let caster =
            egui::Rect::from_center_size(rect.center(), egui::vec2(radius * 2.0, radius * 2.0));
        ui.painter()
            .add(play_shadow(response.hovered()).as_shape(caster, 24));
    }
    ui.painter().circle_filled(
        rect.center(),
        radius,
        if !enabled {
            tokens::PRIMARY.linear_multiply(0.45)
        } else if response.hovered() {
            tokens::PRIMARY_HOVER
        } else {
            tokens::PRIMARY
        },
    );
    if let Some(ring) = play_focus_ring(rect, response.has_focus()) {
        ui.painter()
            .circle_stroke(rect.center(), ring.radius, ring.stroke);
    }

    let glyph_color = tokens::ON_PRIMARY.linear_multiply(if enabled { 1.0 } else { 0.45 });
    paint_play_triangle(ui, rect.center(), state_mix, glyph_color);
    paint_stop_square(ui, rect.center(), state_mix, glyph_color);
    caption::attach(&response, if running { "Stop" } else { "Play" });
    response
}

fn paint_play_triangle(ui: &egui::Ui, center: egui::Pos2, state_mix: f32, color: egui::Color32) {
    let opacity = 1.0 - state_mix.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    let scale = 1.0 - 0.5 * state_mix;
    let angle = std::f32::consts::FRAC_PI_2 * state_mix;
    let points = [
        egui::vec2(-4.5, -7.5),
        egui::vec2(-4.5, 7.5),
        egui::vec2(8.25, 0.0),
    ]
    .map(|point| center + rotate(point * scale, angle));
    ui.painter().add(egui::Shape::convex_polygon(
        points.to_vec(),
        color.linear_multiply(opacity),
        Stroke::NONE,
    ));
}

fn paint_stop_square(ui: &egui::Ui, center: egui::Pos2, state_mix: f32, color: egui::Color32) {
    let opacity = state_mix.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    if state_mix >= 0.999 {
        ui.painter().rect_filled(
            egui::Rect::from_center_size(center, egui::vec2(13.5, 13.5)),
            2,
            color,
        );
        return;
    }
    let scale = 0.5 + 0.5 * state_mix;
    let angle = -std::f32::consts::FRAC_PI_2 * (1.0 - state_mix);
    let points = [
        egui::vec2(-6.75, -6.75),
        egui::vec2(6.75, -6.75),
        egui::vec2(6.75, 6.75),
        egui::vec2(-6.75, 6.75),
    ]
    .map(|point| center + rotate(point * scale, angle));
    ui.painter().add(egui::Shape::convex_polygon(
        points.to_vec(),
        color.linear_multiply(opacity),
        Stroke::NONE,
    ));
}

fn rotate(point: Vec2, angle: f32) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    egui::vec2(point.x * cos - point.y * sin, point.x * sin + point.y * cos)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use eframe::egui::{self, FontFamily, Key};
    use egui_kittest::kittest::Queryable;
    use forger_core::supervisor::Row;

    use super::*;
    use crate::ui::test_support;

    fn selected_state() -> AppState {
        let mut state = test_support::catalog_state();
        state.select_game(0);
        state
    }

    #[test]
    fn island_has_no_game_image() {
        let list = egui::Rect::from_min_max(egui::pos2(16.0, 100.0), egui::pos2(384.0, 584.0));
        let layout = island_layout(list);
        assert_eq!(layout.rect.width(), list.width());
        assert_eq!(layout.rect.bottom(), list.bottom() - 16.0);
        assert!(layout.game_image.is_none());
    }

    #[test]
    fn island_edges_match_search_with_and_without_running_rail() {
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let search = harness.get_by_label("Search games").rect();
        let island = harness.get_by_label("Player").rect();
        let play = harness.get_by_label("Play").rect();
        assert!((island.left() - search.left()).abs() < 0.5);
        assert!((island.right() - search.right()).abs() < 0.5);
        assert!(
            (play.right() - (island.right() - 8.0)).abs() < 0.5,
            "play {play:?}, island {island:?}, search {search:?}"
        );

        let state = &harness.state().state;
        let running = Row {
            game_id: state.game_id(0).unwrap().to_owned(),
            name: state.game_name(0).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(1),
        };
        harness.state_mut().state.rows.push(running);
        harness.run_steps(3);
        let search = harness.get_by_label("Search games").rect();
        let island = harness.get_by_label("Player").rect();
        let stop = harness.get_by_label("Stop").rect();
        assert!((island.left() - search.left()).abs() < 0.5);
        assert!((island.right() - search.right()).abs() < 0.5);
        assert!(
            (stop.right() - (island.right() - 8.0)).abs() < 0.5,
            "stop {stop:?}, island {island:?}, search {search:?}"
        );
    }

    #[test]
    fn island_text_stack_is_tight_and_height_is_64() {
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let island = harness.get_by_label("Player").rect();
        let state = harness.get_by_label("Ready to play").rect();
        let name = harness
            .query_all_by_label("AdVenture Communist")
            .find(|node| island.contains(node.rect().center()))
            .expect("selected game name inside the island")
            .rect();

        assert!(
            (name.bottom() - state.top()).abs() <= 1.0,
            "name {name:?} and state {state:?} must be contiguous"
        );
        assert!(
            (island.height() - 64.0).abs() <= 1.0,
            "island is {:?}",
            island.size()
        );
    }

    #[test]
    fn island_goal_and_menu_fills_follow_theme_tokens() {
        let dark = Tokens::new(true);
        assert_eq!(island_fill(dark), dark.surface);
        assert_eq!(goal_picker_idle_fill(dark), dark.surface);
        assert_eq!(goal_menu_fill(dark), dark.muted);
        assert_eq!(island_fill(dark), goal_picker_idle_fill(dark));

        let light = Tokens::new(false);
        assert_eq!(island_fill(light), light.bg);
        assert_eq!(goal_picker_idle_fill(light), light.surface);
        assert_eq!(goal_menu_fill(light), light.bg);
    }

    #[test]
    fn play_shadow_uses_primary_blue_alpha_tokens() {
        let idle = play_shadow(false);
        assert_eq!(idle.offset, [0, 2]);
        assert_eq!(idle.blur, 8);
        assert_eq!(idle.color, tokens::PRIMARY_SHADOW);

        let hovered = play_shadow(true);
        assert_eq!(hovered.offset, [0, 4]);
        assert_eq!(hovered.blur, 14);
        assert_eq!(hovered.color, tokens::PRIMARY_SHADOW_HOVER);
    }

    #[test]
    fn playing_state_shows_eq_and_mono_timer() {
        let presentation = status_presentation(true, None, Some(Duration::from_secs(19)), true);
        assert!(presentation.show_eq);
        assert_eq!(presentation.text, "00:00:19");
        assert_eq!(presentation.font.family, FontFamily::Monospace);
        assert_eq!(eq_bar_scales(0.0).len(), 3);
    }

    #[test]
    fn goal_button_shows_clock_then_duration() {
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.get_by_label("Set session goal");

        harness.state_mut().state.set_selected_goal(Some(15));
        harness.run_steps(3);
        harness.get_by_label("Session goal: 15 minutes");
    }

    #[test]
    fn goal_menu_anchors_above_trigger_right_aligned() {
        let trigger = egui::Rect::from_min_max(egui::pos2(200.0, 300.0), egui::pos2(264.0, 344.0));
        let menu = goal_menu_rect(trigger, egui::vec2(176.0, 292.0));
        assert_eq!(menu.right(), trigger.right());
        assert_eq!(menu.bottom(), trigger.top() - 8.0);
    }

    #[test]
    fn goal_menu_marks_current_and_has_separator_before_custom() {
        let items = goal_items(Some(17));
        let current = items
            .iter()
            .find(|item| item.selected)
            .expect("saved custom duration is selected");
        assert_eq!(current.label, "17 min");
        let separator = items
            .iter()
            .position(|item| item.kind == GoalItemKind::Separator)
            .expect("separator exists");
        assert_eq!(items[separator + 1].label, "Edit duration…");
    }

    #[test]
    fn goal_menu_keyboard_navigation() {
        let len = goal_items(None)
            .iter()
            .filter(|item| item.kind == GoalItemKind::Option)
            .count();
        assert_eq!(move_goal_focus(0, Key::ArrowUp, len), 0);
        assert_eq!(move_goal_focus(0, Key::ArrowDown, len), 1);
        assert_eq!(move_goal_focus(3, Key::Home, len), 0);
        assert_eq!(move_goal_focus(0, Key::End, len), len - 1);

        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.get_by_label("Set session goal").focus();
        harness.run_steps(2);
        harness.key_press(Key::ArrowDown);
        harness.run_steps(2);
        assert!(harness.get_by_label("No goal").is_focused());
        harness.key_press(Key::End);
        harness.run_steps(2);
        assert!(harness.get_by_label("Custom…").is_focused());
        harness.key_press(Key::Home);
        harness.run_steps(2);
        assert!(harness.get_by_label("No goal").is_focused());
        for _ in 0..3 {
            harness.key_press(Key::ArrowDown);
            harness.run_steps(2);
        }
        assert!(harness.get_by_label("15 min").is_focused());
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        assert_eq!(harness.state().state.selected_goal(), Some(15));
        assert!(
            harness
                .get_by_label("Session goal: 15 minutes")
                .is_focused()
        );

        harness.get_by_label("Session goal: 15 minutes").click();
        harness.run_steps(2);
        assert!(harness.get_by_label("15 min").is_focused());
        harness.key_press(Key::Escape);
        harness.run_steps(2);
        assert!(harness.query_by_label("No goal").is_none());
        assert!(
            harness
                .get_by_label("Session goal: 15 minutes")
                .is_focused()
        );
    }

    #[test]
    fn play_focus_ring_when_focused() {
        let ring = play_focus_ring(
            egui::Rect::from_center_size(egui::pos2(100.0, 100.0), egui::vec2(48.0, 48.0)),
            true,
        )
        .expect("focused play has a ring");
        assert_eq!(ring.radius, 27.0);
        assert_eq!(ring.stroke.width, 2.0);
        assert_eq!(ring.stroke.color, tokens::PRIMARY);
    }

    #[test]
    fn play_icon_control_has_a_keyboard_caption() {
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.get_by_label("Play").focus();
        harness.run_steps(2);
        assert!(
            harness.query_all_by_label("Play").count() >= 2,
            "focused icon button and its caption are both exposed"
        );
    }

    #[test]
    fn count_only_with_two_running() {
        let mut state = selected_state();
        let row = |state: &AppState, index: usize| Row {
            game_id: state.game_id(index).unwrap().to_owned(),
            name: state.game_name(index).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(1),
        };
        state.rows.push(row(&state, 0));
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        assert!(harness.query_by_label("1 running").is_none());

        let second = row(&harness.state().state, 1);
        harness.state_mut().state.rows.push(second);
        harness.run_steps(3);
        harness.get_by_label("2 running");
    }
}
