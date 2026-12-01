//! Selected-game island floating over the list (prototype `.player`).

use std::time::Duration;

use eframe::egui::emath::TSTransform;
use eframe::egui::{self, Align, FontId, Id, Key, Label, Layout, Rect, RichText, Sense, Stroke, Vec2};

use super::caption;
use super::motion::Leg;
use super::tokens::{self, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::app::STUB_BYTES;
use crate::state::AppState;

const ISLAND_HEIGHT: f32 = 64.0;
const GOAL_MENU_WIDTH: f32 = 176.0;
const GOAL_PRESETS: [u16; 5] = [5, 10, 15, 30, 60];

/// `.player` hidden: `transform: translate(-50%, 16px) scale(.98)`.
const ISLAND_RISE: f32 = 16.0;
const ISLAND_HIDDEN_SCALE: f32 = 0.98;
/// `.player.visible`: `transition: transform 250ms var(--ease-spring)`.
const ISLAND_SHOW_SECONDS: f32 = 0.25;
/// `.goal-menu` hidden: `transform: translateY(4px) scale(.98)`, origin bottom right.
const MENU_RISE: f32 = 4.0;
const MENU_HIDDEN_SCALE: f32 = 0.98;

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
    let now = ui.input(|input| input.time);
    let animate = ui.style().animation_time > 0.0;
    let layout = island_layout(list_rect);
    debug_assert!(layout.game_image.is_none());
    let rect = layout.rect;

    // The selection decides the target; without one the island keeps painting the game it
    // last showed until the exit transition ends (prototype `.player` without `.visible`).
    let selected = state.selected_index();
    let motion = island_motion(ui.ctx(), selected.is_some(), animate);
    if motion.animating(now) {
        ui.ctx().request_repaint();
    }
    let model = match selected {
        Some(index) => {
            let model = island_model(state, index, rect);
            ui.ctx()
                .data_mut(|data| data.insert_temp(IslandModel::key(), model.clone()));
            Some(model)
        }
        None => ui.ctx().data(|data| data.get_temp::<IslandModel>(IslandModel::key())),
    };
    let Some(model) = model else {
        return;
    };

    let opacity = motion.opacity.value(now);
    if opacity <= 0.0 {
        return;
    }

    let transform = island_transform(model.rect, motion.transform.value(now));
    // Nothing to transform once the transition has settled: skip the layer work so an idle
    // island costs no shape copies.
    let mut body = |ui: &mut egui::Ui| island_body(ui, state, &model, selected.is_none(), t);
    ui.multiply_opacity(opacity);
    if transform == TSTransform::IDENTITY {
        body(ui);
    } else {
        ui.with_visual_transform(transform, body);
    }
}

/// The island's show/hide transition, kept in `ctx` temp data between frames.
#[derive(Clone, Copy, Debug)]
struct IslandMotion {
    /// Whether the island is the current target: the last game's selection state.
    shown: bool,
    /// `.player` `transform`: 16 px rise and .98 scale → none.
    transform: Leg,
    /// `.player` `opacity`.
    opacity: Leg,
}

impl IslandMotion {
    fn animating(&self, now: f64) -> bool {
        self.transform.running(now) || self.opacity.running(now)
    }
}

fn island_motion(ctx: &egui::Context, shown: bool, animate: bool) -> IslandMotion {
    let now = ctx.input(|input| input.time);
    let id = Id::new("island-motion");
    let mut motion = ctx
        .data(|data| data.get_temp::<IslandMotion>(id))
        .unwrap_or(IslandMotion {
            shown,
            transform: Leg::still(f32::from(shown)),
            opacity: Leg::still(f32::from(shown)),
        });

    if motion.shown != shown {
        // `.player.visible` owns the show transition; the base `.player` rule the hide one.
        let (seconds, ease) = if shown {
            (ISLAND_SHOW_SECONDS, tokens::spring as fn(f32) -> f32)
        } else {
            (tokens::DUR, tokens::ease_out as fn(f32) -> f32)
        };
        let opacity_seconds = if shown { tokens::DUR } else { tokens::DUR_FAST };
        motion = IslandMotion {
            shown,
            transform: Leg::start(
                motion.transform.value(now),
                f32::from(shown),
                seconds,
                ease,
                now,
            ),
            opacity: Leg::start(
                motion.opacity.value(now),
                f32::from(shown),
                opacity_seconds,
                tokens::ease_out,
                now,
            ),
        };
    }

    if !animate {
        // Reduce motion: no transition at all, and nothing left to repaint for.
        motion = IslandMotion {
            shown,
            transform: Leg::still(f32::from(shown)),
            opacity: Leg::still(f32::from(shown)),
        };
    }
    ctx.data_mut(|data| data.insert_temp(id, motion));
    motion
}

/// The `.player` layer transform at `progress` (0 hidden, 1 shown), scaled about the
/// island's centre: `translateY(16px) scale(.98)` → none.
fn island_transform(rect: Rect, progress: f32) -> TSTransform {
    let scale = 1.0 - (1.0 - ISLAND_HIDDEN_SCALE) * (1.0 - progress);
    let rise = ISLAND_RISE * (1.0 - progress);
    let centre = rect.center();
    TSTransform::new(
        egui::vec2(centre.x * (1.0 - scale), centre.y * (1.0 - scale) + rise),
        scale,
    )
}

/// What the island shows. Captured every frame so the exit transition can keep painting the
/// last game after its selection is gone.
#[derive(Clone)]
struct IslandModel {
    id: String,
    name: String,
    rect: Rect,
    running: bool,
    minutes: Option<u16>,
    elapsed: Option<Duration>,
    safe: bool,
    running_count: usize,
    can_start: bool,
}

impl IslandModel {
    fn key() -> Id {
        Id::new("island-model")
    }
}

fn island_model(state: &AppState, index: usize, rect: Rect) -> IslandModel {
    let id = state.game_id(index).unwrap_or_default().to_owned();
    let elapsed = state
        .rows
        .iter()
        .find(|row| row.game_id == id)
        .map(|row| row.elapsed);
    IslandModel {
        running: state.is_running(&id),
        minutes: state.selected_goal(),
        elapsed,
        safe: state.details.contains("Will launch:"),
        running_count: state.rows.len(),
        can_start: state.can_start(),
        name: state.game_name(index).to_owned(),
        id,
        rect,
    }
}

fn island_body(
    ui: &mut egui::Ui,
    state: &mut AppState,
    model: &IslandModel,
    ghost: bool,
    t: Tokens,
) {
    let rect = model.rect;
    let status = status_presentation(model.running, model.minutes, model.elapsed, model.safe);
    let island_response = ui.interact(rect, ui.id().with("selected-game-island"), Sense::hover());
    if !ghost {
        island_response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Player"));
    }

    paint_shadows(ui, rect, t);
    ui.painter().rect(
        rect,
        tokens::R,
        island_fill(t),
        Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );

    let fraction = model.minutes.zip(model.elapsed).map_or(0.0, |(goal, elapsed)| {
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
            let count_width = if model.running_count >= 2 { 64.0 } else { 0.0 };
            let goal_width = if model.minutes.is_some() { 64.0 } else { 44.0 };
            let visible_controls = if model.running_count >= 2 { 3.0 } else { 2.0 };
            let name_width =
                (content.width() - count_width - goal_width - 48.0 - 12.0 * visible_controls)
                    .max(32.0);

            show_now(ui, name_width, &model.name, &status, t);

            if model.running_count >= 2 {
                let count = ui.add_sized(
                    [count_width, 44.0],
                    egui::Button::new(
                        RichText::new(format!("{} running", model.running_count))
                            .font(tokens::font(ui.ctx(), 12.0, Weight::Regular))
                            .color(t.text),
                    )
                    .frame(false),
                );
                if !ghost && count.clicked() {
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

            let goal = goal_button(ui, model.minutes, goal_width, t, ghost);
            if !ghost {
                show_goal_menu(ui, state, &goal, model.minutes, t);
            }

            let enabled = model.running || (model.safe && model.can_start);
            let play = play_button(ui, model.running, enabled, t, ghost);
            if !ghost && play.clicked() {
                if model.running {
                    state.stop_running(&model.id);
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
    let seconds = if super::motion::ambient(ui) {
        ui.ctx().request_repaint_after(super::motion::AMBIENT_FRAME);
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

fn goal_button(
    ui: &mut egui::Ui,
    minutes: Option<u16>,
    width: f32,
    t: Tokens,
    ghost: bool,
) -> egui::Response {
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
    if !ghost {
        caption::attach(
            &response,
            "Set a time goal; the game stops when it's reached",
        );
    }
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

/// One painted row of the goal menu, captured so the closed menu can be repainted for its
/// exit transition (CSS keeps `.goal-menu` on screen while `display`/`overlay` run).
#[derive(Clone)]
struct MenuRow {
    rect: Rect,
    label: String,
    selected: bool,
    separator: bool,
}

/// The goal menu's last geometry and its transition stamps, kept in `ctx` temp data.
#[derive(Clone)]
struct MenuMemory {
    frame: Rect,
    rows: Vec<MenuRow>,
    /// Whether the popover was painted on the previous frame.
    open: bool,
    /// When the popover opened; drives the 150 ms enter transition.
    opened_at: Option<f64>,
    /// When it closed; drives the 150 ms exit transition.
    closed_at: Option<f64>,
}

impl Default for MenuMemory {
    fn default() -> Self {
        Self {
            frame: Rect::ZERO,
            rows: Vec::new(),
            open: false,
            opened_at: None,
            closed_at: None,
        }
    }
}

impl MenuMemory {
    fn key() -> Id {
        Id::new("goal-menu-memory")
    }
}

/// `.goal-menu` `transform-origin: bottom right`, hidden as `translateY(4px) scale(.98)`.
fn menu_transform(rect: Rect, progress: f32) -> TSTransform {
    let scale = 1.0 - (1.0 - MENU_HIDDEN_SCALE) * (1.0 - progress);
    let rise = MENU_RISE * (1.0 - progress);
    let origin = rect.right_bottom();
    TSTransform::new(
        egui::vec2(origin.x * (1.0 - scale), origin.y * (1.0 - scale) + rise),
        scale,
    )
}

fn show_goal_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    trigger: &egui::Response,
    minutes: Option<u16>,
    t: Tokens,
) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let animate = ui.style().animation_time > 0.0;
    let popup_id = egui::Popup::default_response_id(trigger);
    let was_open = egui::Popup::is_id_open(&ctx, popup_id);
    let mut memory = ctx
        .data(|data| data.get_temp::<MenuMemory>(MenuMemory::key()))
        .unwrap_or_default();

    let (down, up) = ui.input(|input| {
        (
            input.key_pressed(Key::ArrowDown),
            input.key_pressed(Key::ArrowUp),
        )
    });
    let arrow = trigger.has_focus() && (down || up);
    if arrow {
        egui::Popup::open_id(&ctx, popup_id);
    }
    if was_open && ui.input(|input| input.key_pressed(Key::Tab)) {
        egui::Popup::close_id(&ctx, popup_id);
        trigger.request_focus();
        memory.open = false;
        memory.closed_at = Some(now);
        ctx.data_mut(|data| data.insert_temp(MenuMemory::key(), memory.clone()));
        paint_menu_exit(ui, &memory, now, animate, t);
        return;
    }

    let open_progress = if animate {
        // A menu that was just clicked open starts its enter transition on the frame after
        // the popup first paints (`opened_at` is recorded below, once it is on screen).
        let started = memory.opened_at.unwrap_or(now);
        Leg::start(0.0, 1.0, tokens::DUR_FAST, tokens::ease_out, started).value(now)
    } else {
        1.0
    };

    let frame = egui::Frame::new()
        .fill(goal_menu_fill(t).linear_multiply(open_progress))
        .stroke(Stroke::new(1.0, t.border.linear_multiply(open_progress)))
        .corner_radius(tokens::R)
        .inner_margin(egui::Margin::same(4))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: t.shadow.linear_multiply(open_progress),
        });

    let mut rows: Vec<MenuRow> = Vec::new();
    let mut layer = None;
    let shown = egui::Popup::menu(trigger)
        .id(popup_id)
        .align(egui::emath::RectAlign::TOP_END)
        .align_alternatives(&[])
        .gap(tokens::S1)
        .width(GOAL_MENU_WIDTH)
        .frame(frame)
        .show(|ui| {
            layer = Some(ui.layer_id());
            ui.multiply_opacity(open_progress);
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
                    let (rect, _) = ui
                        .allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
                    let row = MenuRow {
                        rect,
                        label: String::new(),
                        selected: false,
                        separator: true,
                    };
                    paint_menu_row(ui.painter(), ui.ctx(), &row, t);
                    rows.push(row);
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
                let row = MenuRow {
                    rect,
                    label: item.label.clone(),
                    selected: item.selected,
                    separator: false,
                };
                paint_menu_row(ui.painter(), ui.ctx(), &row, t);
                rows.push(row);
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

    let is_open = egui::Popup::is_id_open(&ctx, popup_id);
    if shown.is_some() {
        if !memory.open {
            // First frame on screen: run the enter transition from the hidden state.
            memory.opened_at = Some(now);
            memory.closed_at = None;
        }
        memory.frame = ctx
            .memory(|memory| memory.area_rect(popup_id))
            .filter(|rect| rect.is_positive())
            .unwrap_or_else(|| {
                rows.iter()
                    .fold(Rect::NOTHING, |union, row| union.union(row.rect))
                    .expand(4.0)
            });
        memory.rows = rows;
        memory.open = true;
        // `.goal-menu` transition: opacity and transform over var(--dur-fast) ease-out.
        if let Some(layer) = layer {
            ctx.transform_layer_shapes(layer, menu_transform(memory.frame, open_progress));
        }
        if animate && open_progress < 1.0 {
            ctx.request_repaint();
        }
    } else if memory.open {
        // The popover is gone from this frame on: keep its last frame on screen for the
        // exit transition, non-interactive (CSS `display`/`overlay` allow-discrete).
        memory.open = false;
        memory.closed_at = Some(now);
        trigger.request_focus();
    }

    ctx.data_mut(|data| data.insert_temp(MenuMemory::key(), memory.clone()));
    if !is_open {
        paint_menu_exit(ui, &memory, now, animate, t);
    }
}

/// The label, check mark or separator rule of one menu row.
fn paint_menu_row(painter: &egui::Painter, ctx: &egui::Context, row: &MenuRow, t: Tokens) {
    if row.separator {
        let line = egui::Rect::from_min_max(
            egui::pos2(row.rect.left() + 8.0, row.rect.center().y),
            egui::pos2(row.rect.right() - 8.0, row.rect.center().y + 1.0),
        );
        painter.rect_filled(line, 0, t.border);
        return;
    }
    painter.text(
        egui::pos2(row.rect.left() + 12.0, row.rect.center().y),
        egui::Align2::LEFT_CENTER,
        &row.label,
        tokens::font(
            ctx,
            13.0,
            if row.selected {
                Weight::SemiBold
            } else {
                Weight::Regular
            },
        ),
        t.fg,
    );
    if row.selected {
        paint_check(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(row.rect.right() - 16.0, row.rect.center().y),
                egui::vec2(16.0, 16.0),
            ),
            t.fg,
        );
    }
}

/// The exit transition's opacity, or `None` when nothing is left to paint: no close was
/// recorded, Reduce motion jumps straight to the end state, or the fade has finished.
fn menu_exit_progress(memory: &MenuMemory, now: f64, animate: bool) -> Option<f32> {
    let started = memory.closed_at.filter(|_| animate)?;
    let progress = Leg::start(1.0, 0.0, tokens::DUR_FAST, tokens::ease_out, started).value(now);
    (progress > 0.0 && !memory.rows.is_empty()).then_some(progress)
}

/// Keeps the menu painted, non-interactive, while it reverses out over `DUR_FAST`.
fn paint_menu_exit(ui: &mut egui::Ui, memory: &MenuMemory, now: f64, animate: bool, t: Tokens) {
    let Some(progress) = menu_exit_progress(memory, now, animate) else {
        return;
    };
    ui.ctx().request_repaint();
    let clip = ui.ctx().content_rect();
    ui.with_visual_transform(menu_transform(memory.frame, progress), |ui| {
        ui.multiply_opacity(progress);
        let painter = ui.painter().with_clip_rect(clip);
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 12],
                blur: 32,
                spread: 0,
                color: t.shadow,
            }
            .as_shape(memory.frame, tokens::R),
        );
        painter.rect(
            memory.frame,
            tokens::R,
            goal_menu_fill(t),
            Stroke::new(1.0, t.border),
            egui::StrokeKind::Inside,
        );
        for row in &memory.rows {
            paint_menu_row(&painter, ui.ctx(), row, t);
        }
    });
}

fn paint_check(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let at = |x: f32, y: f32| rect.min + egui::vec2(x, y);
    painter.add(egui::Shape::line(
        vec![at(3.5, 8.5), at(6.5, 11.5), at(12.5, 4.5)],
        Stroke::new(1.7, color),
    ));
}

fn play_button(
    ui: &mut egui::Ui,
    running: bool,
    enabled: bool,
    t: Tokens,
    ghost: bool,
) -> egui::Response {
    let response = widgets::play(ui, running, enabled, t);
    let rect = response.rect;

    // `.t-play` transition: background/border/box-shadow `var(--dur-fast) var(--ease-out)`,
    // transform `var(--dur-fast) var(--ease-spring)`, glyphs `transform var(--dur)
    // var(--ease-spring), opacity var(--dur-fast) var(--ease-out)`.
    let motion = ui.style().animation_time > 0.0;
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let animated = |id: egui::Id, value: bool, seconds: f32, ease: fn(f32) -> f32| {
        if motion {
            ui.ctx()
                .animate_bool_with_time_and_easing(id, value, seconds, ease)
        } else {
            f32::from(value)
        }
    };
    let hover = animated(
        response.id.with("hover-scale"),
        hovered,
        tokens::DUR_FAST,
        tokens::spring,
    );
    let tint = animated(
        response.id.with("hover-tint"),
        hovered,
        tokens::DUR_FAST,
        tokens::ease_out,
    );
    let press = animated(
        response.id.with("press"),
        pressed,
        tokens::DUR_FAST,
        tokens::spring,
    );
    let turn = animated(
        response.id.with("state-turn"),
        running,
        tokens::DUR,
        tokens::spring,
    );
    let fade = animated(
        response.id.with("state-fade"),
        running,
        tokens::DUR_FAST,
        tokens::ease_out,
    );

    // `:hover` scales to 1.04, `:active` down to .94 and wins when both apply.
    let scale = 1.0 + 0.04 * hover * (1.0 - press) - 0.06 * press;
    let radius = 24.0 * scale;
    if enabled {
        let caster =
            egui::Rect::from_center_size(rect.center(), egui::vec2(radius * 2.0, radius * 2.0));
        ui.painter()
            .add(play_shadow_at(tint, press).as_shape(caster, 24));
    }
    ui.painter().circle_filled(
        rect.center(),
        radius,
        if !enabled {
            tokens::PRIMARY.linear_multiply(0.45)
        } else {
            mix(tokens::PRIMARY, tokens::PRIMARY_HOVER, tint)
        },
    );
    if let Some(ring) = play_focus_ring(rect, response.has_focus()) {
        ui.painter()
            .circle_stroke(rect.center(), ring.radius, ring.stroke);
    }

    let glyph_color = tokens::ON_PRIMARY.linear_multiply(if enabled { 1.0 } else { 0.45 });
    paint_play_triangle(ui, rect.center(), turn, fade, glyph_color);
    paint_stop_square(ui, rect.center(), turn, fade, glyph_color);
    if !ghost {
        caption::attach(&response, if running { "Stop" } else { "Play" });
    }
    response
}

/// Linear interpolation between two token colours. `Rgba` is premultiplied linear-light, which
/// is closer to the prototype's `color-mix` than an sRGB lerp would be.
fn mix(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let (from, to) = (egui::Rgba::from(from), egui::Rgba::from(to));
    egui::Rgba::from_rgba_premultiplied(
        from[0] + (to[0] - from[0]) * t,
        from[1] + (to[1] - from[1]) * t,
        from[2] + (to[2] - from[2]) * t,
        from[3] + (to[3] - from[3]) * t,
    )
    .into()
}

/// The play button's shadow between its idle, hover and active shadows (`L370`, `L373`, `L374`).
fn play_shadow_at(hover: f32, press: f32) -> egui::epaint::Shadow {
    let idle = play_shadow(false);
    let hot = play_shadow(true);
    let active = egui::epaint::Shadow {
        offset: [0, 1],
        blur: 4,
        spread: 0,
        color: tokens::PRIMARY_SHADOW,
    };
    let between = |a: egui::epaint::Shadow, b: egui::epaint::Shadow, t: f32| egui::epaint::Shadow {
        offset: [
            a.offset[0] + ((f32::from(b.offset[0]) - f32::from(a.offset[0])) * t).round() as i8,
            a.offset[1] + ((f32::from(b.offset[1]) - f32::from(a.offset[1])) * t).round() as i8,
        ],
        blur: (f32::from(a.blur) + (f32::from(b.blur) - f32::from(a.blur)) * t).round() as u8,
        spread: 0,
        color: mix(a.color, b.color, t),
    };
    between(between(idle, hot, hover), active, press)
}

fn paint_play_triangle(
    ui: &egui::Ui,
    center: egui::Pos2,
    turn: f32,
    fade: f32,
    color: egui::Color32,
) {
    let opacity = 1.0 - fade.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    let scale = 1.0 - 0.5 * turn;
    let angle = std::f32::consts::FRAC_PI_2 * turn;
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

fn paint_stop_square(
    ui: &egui::Ui,
    center: egui::Pos2,
    turn: f32,
    fade: f32,
    color: egui::Color32,
) {
    let opacity = fade.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    if turn >= 0.999 {
        ui.painter().rect_filled(
            egui::Rect::from_center_size(center, egui::vec2(13.5, 13.5)),
            2,
            color,
        );
        return;
    }
    let scale = 0.5 + 0.5 * turn;
    let angle = -std::f32::consts::FRAC_PI_2 * (1.0 - turn);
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
    fn eq_bars_only_loop_while_the_window_is_in_front() {
        let mut state = selected_state();
        state.rows.push(Row {
            game_id: state.game_id(0).unwrap().to_owned(),
            name: state.game_name(0).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(5),
        });
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        let eq_requested = |harness: &egui_kittest::Harness<'_, test_support::App>| {
            harness
                .ctx
                .repaint_causes()
                .iter()
                .any(|cause| cause.to_string().contains("island.rs"))
        };
        let set_focus = |harness: &mut egui_kittest::Harness<'_, test_support::App>, on: bool| {
            harness
                .input_mut()
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .focused = Some(on);
        };

        set_focus(&mut harness, true);
        harness.run_steps(3);
        assert!(eq_requested(&harness), "{:?}", harness.ctx.repaint_causes());

        set_focus(&mut harness, false);
        harness.run_steps(3);
        assert!(!eq_requested(&harness), "{:?}", harness.ctx.repaint_causes());
    }

    #[test]
    fn the_whole_window_plays_the_island_exit_when_the_selection_clears() {
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run();
        harness.state_mut().state.clear_selection();
        // `ui::draw` must keep calling the island so its hide transition runs.
        let steps = harness.run();
        assert!(steps > 1, "exit settled after {steps} steps");
        assert!(harness.query_by_label("Player").is_none());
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

    /// The island alone, animated, so a test can clear the selection without the app
    /// no longer calling `show` (the app gates it on `list::show` returning a rect).
    fn island_harness(state: AppState) -> egui_kittest::Harness<'static, AppState> {
        let harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 640.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, state: &mut AppState| {
                    let list =
                        egui::Rect::from_min_max(egui::pos2(16.0, 100.0), egui::pos2(384.0, 584.0));
                    show(ui, state, list, Tokens::new(true));
                },
                state,
            );
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.2);
        harness
    }

    fn recorded_motion(ctx: &egui::Context) -> IslandMotion {
        ctx.data(|data| data.get_temp::<IslandMotion>(Id::new("island-motion")))
            .expect("the island records its transition")
    }

    fn island_rect() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(16.0, 100.0), egui::pos2(384.0, 584.0))
    }

    #[test]
    fn island_transition_follows_the_css_curves() {
        let show = Leg::start(0.0, 1.0, ISLAND_SHOW_SECONDS, tokens::spring, 10.0);
        let mid = show.value(10.0 + f64::from(ISLAND_SHOW_SECONDS) * 0.5);
        assert!(mid > 0.0 && mid < 1.2, "mid-rise {mid}");
        assert!(show.running(10.1));
        assert!(!show.running(10.25));
        assert_eq!(show.value(11.0), 1.0, "springs to the end state");
        let peak = (0..60)
            .map(|step| show.value(10.0 + f64::from(step) * 0.005))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0, "the spring overshoots: {peak}");

        let hide = Leg::start(1.0, 0.0, tokens::DUR, tokens::ease_out, 10.0);
        let mid = hide.value(10.0 + f64::from(tokens::DUR) * 0.5);
        assert!(
            (mid - (1.0 - tokens::ease_out(0.5))).abs() < 1e-5,
            "the exit runs `ease-out` over DUR: {mid}"
        );
        assert_eq!(hide.value(11.0), 0.0);

        // An interrupted leg restarts from the value on screen, like a CSS transition.
        let resumed = Leg::start(mid, 1.0, tokens::DUR, tokens::ease_out, 10.1);
        assert!((resumed.value(10.1) - mid).abs() < 1e-6);
    }

    #[test]
    fn island_transform_rises_sixteen_pixels_at_ninety_eight_percent() {
        let rect = island_rect();
        let hidden = island_transform(rect, 0.0);
        assert!((hidden.scaling - ISLAND_HIDDEN_SCALE).abs() < 1e-4);
        let centre = hidden * rect.center();
        assert!(
            (centre - (rect.center() + egui::vec2(0.0, ISLAND_RISE))).length() < 1e-3,
            "the island scales about its centre and sits 16 px lower: {centre:?}"
        );
        // The 2 % scale is about the centre, not the corner.
        let corner = hidden * rect.left_top();
        assert!((corner.x - (rect.left() + rect.width() * 0.01)).abs() < 0.1);
        assert_eq!(island_transform(rect, 1.0), TSTransform::IDENTITY);
    }

    #[test]
    fn island_slides_in_on_a_spring_and_settles() {
        let mut harness = island_harness(test_support::catalog_state());
        harness.run_steps(2);
        assert!(
            harness.query_by_label("Player").is_none(),
            "nothing selected"
        );

        harness.state_mut().select_game(0);
        harness.run_steps(2);
        let now = harness.ctx.input(|input| input.time);
        let motion = recorded_motion(&harness.ctx);
        let opacity = motion.opacity.value(now);
        assert!(opacity > 0.0 && opacity < 1.0, "fading in: {opacity}");
        let rise = motion.transform.value(now);
        assert!(rise > 0.0 && rise < 1.2, "rising: {rise}");
        assert_ne!(island_transform(island_rect(), rise), TSTransform::IDENTITY);

        harness.run_steps(25);
        let now = harness.ctx.input(|input| input.time);
        let motion = recorded_motion(&harness.ctx);
        assert_eq!(motion.opacity.value(now), 1.0);
        assert_eq!(motion.transform.value(now), 1.0);
        assert_eq!(
            island_transform(island_rect(), motion.transform.value(now)),
            TSTransform::IDENTITY
        );
        assert!(motion.shown);
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "a settled island must not request repaints"
        );
    }

    #[test]
    fn island_keeps_painting_while_it_fades_out() {
        let mut harness = island_harness(selected_state());
        harness.run_steps(25);
        harness.get_by_label("Player");

        harness.state_mut().clear_selection();
        harness.run_steps(3);
        let now = harness.ctx.input(|input| input.time);
        let motion = recorded_motion(&harness.ctx);
        let opacity = motion.opacity.value(now);
        assert!(opacity > 0.0 && opacity < 1.0, "fading out: {opacity}");
        assert!(
            harness.query_by_label("AdVenture Communist").is_some(),
            "the last game keeps painting until the fade ends"
        );
        assert!(
            harness.query_by_label("Player").is_none(),
            "the fading island is not interactive"
        );

        harness.run_steps(25);
        assert!(harness.query_by_label("AdVenture Communist").is_none());
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "the faded-out island must not request repaints"
        );
    }

    #[test]
    fn island_reduce_motion_switches_at_once_without_repainting() {
        let mut harness = island_harness(selected_state());
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.0);
        harness.run_steps(2);
        harness.get_by_label("Player");

        harness.state_mut().clear_selection();
        harness.step();
        assert!(
            harness.query_by_label("AdVenture Communist").is_none(),
            "with reduce motion the island is gone on the same frame"
        );
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "reduce motion must not animate or repaint"
        );

        harness.state_mut().select_game(0);
        harness.step();
        let now = harness.ctx.input(|input| input.time);
        assert_eq!(recorded_motion(&harness.ctx).opacity.value(now), 1.0);
        harness.get_by_label("Player");
        assert!(!harness.ctx.requested_repaint_last_pass());
    }

    /// The whole native surface, animated, for the goal menu's popup.
    fn app_harness(state: AppState) -> egui_kittest::Harness<'static, test_support::App> {
        let harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 640.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, app: &mut test_support::App| {
                    crate::app::draw(ui, &mut app.state, &mut app.logs)
                },
                test_support::App::new(state),
            );
        crate::theme::apply(&harness.ctx);
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.2);
        harness
    }

    fn recorded_menu(ctx: &egui::Context) -> MenuMemory {
        ctx.data(|data| data.get_temp::<MenuMemory>(MenuMemory::key()))
            .expect("the goal menu records its last frame")
    }

    #[test]
    fn goal_menu_keeps_painting_while_it_reverses_out() {
        let mut harness = app_harness(selected_state());
        harness.run_steps(3);
        harness.get_by_label("Set session goal").focus();
        harness.run_steps(2);
        harness.key_press(Key::ArrowDown);
        harness.run_steps(2);
        assert!(
            harness.query_by_label("No goal").is_some(),
            "the menu opened"
        );
        harness.run_steps(20);
        let memory = recorded_menu(&harness.ctx);
        assert!(memory.closed_at.is_none());
        assert!(
            !memory.rows.is_empty(),
            "the rows were captured for the exit"
        );
        let frame = memory.frame;
        assert!(
            frame.width() >= GOAL_MENU_WIDTH - 8.0,
            "menu frame {frame:?}"
        );

        harness.key_press(Key::Escape);
        harness.run_steps(2);
        let memory = recorded_menu(&harness.ctx);
        assert!(
            memory.closed_at.is_some(),
            "the close starts the exit transition"
        );
        assert!(
            harness.query_by_label("No goal").is_none(),
            "the closed menu takes no input"
        );
        let now = harness.ctx.input(|input| input.time);
        let progress = menu_exit_progress(&memory, now, true).expect("the exit transition paints");
        assert!(
            progress > 0.0 && progress < 1.0,
            "the menu is fading out: {progress}"
        );

        harness.run_steps(25);
        let now = harness.ctx.input(|input| input.time);
        assert_eq!(
            menu_exit_progress(&memory, now, true),
            None,
            "the exit ends at the hidden state"
        );
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "a closed menu must not request repaints"
        );
    }

    #[test]
    fn goal_menu_opens_from_a_click_and_fades_in() {
        let mut harness = app_harness(selected_state());
        harness.run_steps(3);
        harness.get_by_label("Set session goal").click();
        harness.run_steps(2);
        let memory = recorded_menu(&harness.ctx);
        assert!(memory.open, "the clicked menu is on screen");
        let started = memory
            .opened_at
            .expect("a click-opened menu starts its enter transition");
        let now = harness.ctx.input(|input| input.time);
        let mid = Leg::start(0.0, 1.0, tokens::DUR_FAST, tokens::ease_out, started).value(now);
        assert!(mid > 0.0 && mid < 1.0, "fading in: {mid}");
        assert!(harness.query_by_label("No goal").is_some());

        harness.run_steps(20);
        let now = harness.ctx.input(|input| input.time);
        let done = Leg::start(0.0, 1.0, tokens::DUR_FAST, tokens::ease_out, started).value(now);
        assert_eq!(done, 1.0, "the menu reaches full opacity");
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "an open, settled menu must not request repaints"
        );
    }

    #[test]
    fn goal_menu_reduce_motion_closes_at_once() {
        let mut harness = app_harness(selected_state());
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.0);
        harness.run_steps(3);
        harness.get_by_label("Set session goal").focus();
        harness.run_steps(2);
        harness.key_press(Key::ArrowDown);
        harness.run_steps(2);
        harness.get_by_label("No goal");

        harness.key_press(Key::Escape);
        harness.run_steps(2);
        assert!(harness.query_by_label("No goal").is_none());
        let memory = recorded_menu(&harness.ctx);
        let now = harness.ctx.input(|input| input.time);
        assert!(memory.closed_at.is_some(), "the close is recorded");
        assert_eq!(
            menu_exit_progress(&memory, now, false),
            None,
            "with reduce motion the exit transition is skipped, not animated"
        );
    }
}
