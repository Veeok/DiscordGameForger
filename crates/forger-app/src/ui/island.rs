//! Selected-game island floating over the list (prototype `.player`).

use std::time::Duration;

use eframe::egui::emath::TSTransform;
use eframe::egui::{self, Align, FontId, Id, Key, Label, Layout, Rect, Sense, Stroke, Vec2};

use super::caption;
use super::motion::Leg;
use super::tokens::{self, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::app::STUB_BYTES;
use crate::state::AppState;

/// `.player` border box: 1 + 8 + the 48 px Play button + 8 + 1.
const ISLAND_HEIGHT: f32 = 66.0;
/// The Play/Stop button: DESIGN.md's standard 44 px interactive size, 8 px corners.
const PLAY_SIZE: f32 = 44.0;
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

/// `fmt(Math.ceil(left / 1000) * 1000)`: always HH:MM:SS, the seconds rounded up.
fn format_countdown(value: Duration) -> String {
    let seconds = value.as_secs() + u64::from(value.subsec_nanos() > 0);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

/// The three eq bar heights: animated at `seconds`, or all at full height when the
/// loop rests (`animation: none` leaves `height: 100%`).
fn eq_scales(seconds: Option<f64>) -> [f32; 3] {
    seconds.map_or([1.0; 3], eq_bar_scales)
}

/// `#islandCount` fill and ink: surface and text, muted and hover-fg under the pointer.
fn count_chip_colours(t: Tokens, hovered: bool) -> (egui::Color32, egui::Color32) {
    if hovered {
        (t.muted, t.fg)
    } else {
        (t.surface, t.text)
    }
}

/// `.bump { animation: pop var(--dur) var(--ease-spring) }` with `@keyframes pop { from {
/// transform: scale(.6); opacity: 0 } }`: scale and opacity `elapsed` seconds in.
fn count_bump(elapsed: f64, animate: bool) -> (f32, f32) {
    if !animate {
        return (1.0, 1.0);
    }
    let k = tokens::spring((elapsed / f64::from(tokens::DUR)).clamp(0.0, 1.0) as f32);
    (0.6 + 0.4 * k, k.clamp(0.0, 1.0))
}

/// `.quest-fill { transition: transform 200ms ease-out }`. A running goal ticks the
/// fill by under a pixel each second; those ticks land at once so the track never
/// keeps the app repainting.
#[derive(Clone, Copy, Debug)]
struct QuestFill {
    leg: Leg,
    target: f32,
}

impl Default for QuestFill {
    fn default() -> Self {
        Self {
            leg: Leg::still(0.0),
            target: 0.0,
        }
    }
}

impl QuestFill {
    fn update(&mut self, target: f32, width: f32, now: f64, animate: bool) {
        if (target - self.target).abs() < f32::EPSILON {
            return;
        }
        let current = self.leg.value(now);
        self.target = target;
        self.leg = if animate && (target - current).abs() * width >= 1.0 {
            Leg::start(current, target, 0.2, tokens::ease_out, now)
        } else {
            Leg::still(target)
        };
    }

    fn value(&self, now: f64) -> f32 {
        self.leg.value(now)
    }
}

/// `.goal-picker` padding (`0 8px 0 12px`), clock or label, 4 px gap, 12 px chevron.
const PICKER_PAD_LEFT: f32 = 12.0;
const PICKER_PAD_RIGHT: f32 = 8.0;
const PICKER_GAP: f32 = 4.0;
const PICKER_CHEVRON: f32 = 12.0;
const PICKER_CLOCK: f32 = 18.0;

/// `font: 500 12px/1 var(--font-body); letter-spacing: 0.02em`.
fn picker_label(ctx: &egui::Context, minutes: u16, color: egui::Color32) -> egui::text::LayoutJob {
    tokens::text(
        ctx,
        &format!("{minutes} min"),
        12.0,
        Weight::Medium,
        color,
        0.02,
    )
}

/// The picker grows with its label (`white-space: nowrap; max-width: 100%`).
fn goal_picker_width(ctx: &egui::Context, minutes: Option<u16>) -> f32 {
    let content = minutes.map_or(PICKER_CLOCK, |value| {
        let job = picker_label(ctx, value, egui::Color32::PLACEHOLDER);
        ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().x
    });
    PICKER_PAD_LEFT + content + PICKER_GAP + PICKER_CHEVRON + PICKER_PAD_RIGHT
}

/// The picker's label and icon inks: `--text`, and `--fg` under the pointer or while
/// the menu is open (`.goal-picker[aria-expanded="true"] { color: var(--fg) }`).
fn picker_ink(t: Tokens, hovered: bool, open: bool) -> (egui::Color32, egui::Color32) {
    if hovered || open {
        (t.fg, t.fg)
    } else {
        (t.text, t.text)
    }
}

/// `.now .state { font-size: 12px; line-height: 1.4; letter-spacing: 0.01em }`, in
/// `500 12px var(--font-mono)` and `--fg` while playing.
fn state_job(ctx: &egui::Context, status: &StatusPresentation, t: Tokens) -> egui::text::LayoutJob {
    let color = if status.color_is_fg { t.fg } else { t.text };
    let mut job = if status.show_eq {
        let mut job = egui::text::LayoutJob::simple_singleline(
            status.text.clone(),
            status.font.clone(),
            color,
        );
        job.sections[0].format.extra_letter_spacing = 0.01 * 12.0;
        job
    } else {
        tokens::text(ctx, &status.text, 12.0, Weight::Regular, color, 0.01)
    };
    for section in &mut job.sections {
        section.format.line_height = Some(STATE_LINE);
    }
    job
}

/// `body { line-height: 1.5 }` at 14 px, and the 12/1.4 state line under it.
const NAME_LINE: f32 = 21.0;
const STATE_LINE: f32 = 16.8;

/// `@media (max-width: 650px) { .player { gap: 4px } }`; 12 px otherwise.
fn island_gap(window_width: f32) -> f32 {
    if window_width <= 650.0 { 4.0 } else { 12.0 }
}

/// `M5 3v10l8.5-5z` in a 16-unit box drawn at 18 px, about the box centre, at `turn`
/// of the `scale(.5) rotate(90deg)` exit.
fn play_triangle(turn: f32) -> [Vec2; 3] {
    let unit = 18.0 / 16.0;
    let scale = 1.0 - 0.5 * turn;
    let angle = std::f32::consts::FRAC_PI_2 * turn;
    [(5.0, 3.0), (5.0, 13.0), (13.5, 8.0)]
        .map(|(x, y)| rotate(egui::vec2(x - 8.0, y - 8.0) * unit * scale, angle))
}

/// `rect x=3.5 y=3.5 width=9 height=9 rx=1.5` at 18 px: half its side, and its radius.
const STOP_HALF: f32 = 4.5 * 18.0 / 16.0;
const STOP_RADIUS: f32 = 1.5 * 18.0 / 16.0;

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
    rect: egui::Rect,
    corner: f32,
    stroke: Stroke,
}

fn play_focus_ring(rect: egui::Rect, focused: bool) -> Option<FocusRing> {
    focused.then_some(FocusRing {
        // DESIGN.md: a 2 px ring about 2 px out, concentric with the button (outer
        // radius = inner radius + gap), so its centre line sits 3 px out.
        rect: rect.expand(2.0 + 1.0),
        corner: f32::from(tokens::R) + 3.0,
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
        None => ui
            .ctx()
            .data(|data| data.get_temp::<IslandModel>(IslandModel::key())),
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

    let fraction = model
        .minutes
        .zip(model.elapsed)
        .map_or(0.0, |(goal, elapsed)| {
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
    let now = ui.input(|input| input.time);
    let fill_key = Id::new("island-quest-fill");
    let mut fill: QuestFill = ui
        .ctx()
        .data(|data| data.get_temp(fill_key))
        .unwrap_or_default();
    fill.update(
        fraction,
        track.width(),
        now,
        ui.style().animation_time > 0.0,
    );
    if fill.leg.running(now) {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|data| data.insert_temp(fill_key, fill));
    ui.painter().rect_filled(track, track_radius, t.border);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(track.min, egui::vec2(track.width() * fill.value(now), 3.0)),
        track_radius,
        tokens::PRIMARY,
    );
    if !ghost {
        // `role="progressbar" aria-label="Local quest time goal"` and its value text.
        let bar = ui.interact(track, ui.id().with("quest-track"), Sense::hover());
        bar.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::ProgressIndicator,
                true,
                "Local quest time goal",
            )
        });
        let percent = (fraction * 100.0).round();
        let text = match model.minutes {
            Some(minutes) => format!("{percent}% of {minutes} minutes"),
            None => "No local time goal set".to_owned(),
        };
        ui.ctx().accesskit_node_builder(bar.id, |node| {
            node.set_numeric_value(f64::from(percent));
            node.set_value(text);
        });
    }

    // `.player { border: 1px; padding: var(--s1) var(--s1) var(--s1) var(--s2) }`.
    let content = egui::Rect::from_min_max(
        rect.min + egui::vec2(1.0 + tokens::S2, 1.0 + tokens::S1),
        rect.max - egui::vec2(1.0 + tokens::S1, 1.0 + tokens::S1),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(content)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_width(content.width());
            let gap = island_gap(ui.ctx().content_rect().width());
            ui.spacing_mut().item_spacing.x = gap;
            let count_text = format!("{} running", model.running_count);
            let count_job = tokens::text(ui.ctx(), &count_text, 12.0, Weight::Regular, t.text, 0.0);
            let count_width = if model.running_count >= 2 {
                ui.ctx()
                    .fonts_mut(|fonts| fonts.layout_job(count_job.clone()))
                    .size()
                    .x
                    + 16.0
            } else {
                0.0
            };
            let visible_controls = if model.running_count >= 2 { 3.0 } else { 2.0 };
            let available = content.width() - count_width - PLAY_SIZE - gap * visible_controls;
            let full_goal_width = goal_picker_width(ui.ctx(), model.minutes);
            // Preserve the Stop target and keep the goal in the label and caption.
            let compact_goal = available - full_goal_width < 32.0;
            let goal_width = if compact_goal { 44.0 } else { full_goal_width };
            let name_width = (available - goal_width).max(0.0);

            show_now(ui, name_width, &model.name, &status, t);

            if model.running_count >= 2 && count_chip(ui, &count_text, count_width, t, ghost) {
                state.running_open = true;
            }

            let goal = goal_button(ui, model.minutes, goal_width, compact_goal, t, ghost);
            if !ghost {
                show_goal_menu(ui, state, &goal, model.minutes, t);
            }

            let enabled = model.running || (model.safe && model.can_start);
            let play = play_button(ui, model.running, enabled, &model.name, ghost);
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

/// `.now`: the name over the state line, one block centred in the 48 px row.
fn show_now(ui: &mut egui::Ui, width: f32, name: &str, status: &StatusPresentation, t: Tokens) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(width, 48.0), Sense::hover());
    let top = area.center().y - (NAME_LINE + STATE_LINE) / 2.0;
    let line = |top: f32, height: f32| {
        Rect::from_min_size(egui::pos2(area.left(), top), egui::vec2(width, height))
    };
    let mut name_job = tokens::text(ui.ctx(), name, 14.0, Weight::SemiBold, t.fg, 0.0);
    name_job.sections[0].format.line_height = Some(NAME_LINE);
    let state = state_job(ui.ctx(), status, t);
    let mut name_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(line(top, NAME_LINE))
            .layout(Layout::left_to_right(Align::Center)),
    );
    name_ui.add(Label::new(name_job).truncate().selectable(false));
    let mut state_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(line(top + NAME_LINE, STATE_LINE))
            .layout(Layout::left_to_right(Align::Center)),
    );
    state_ui.spacing_mut().item_spacing.x = 6.0;
    if status.show_eq {
        paint_eq(&mut state_ui, t);
    }
    state_ui.add(Label::new(state).truncate().selectable(false));
}

fn paint_eq(ui: &mut egui::Ui, t: Tokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
    let seconds = super::motion::ambient(ui).then(|| {
        ui.ctx().request_repaint_after(super::motion::AMBIENT_FRAME);
        ui.input(|input| input.time)
    });
    for (index, scale) in eq_scales(seconds).into_iter().enumerate() {
        let height = 10.0 * scale;
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + index as f32 * 4.0, rect.bottom() - height),
            egui::vec2(2.0, height),
        );
        ui.painter().rect_filled(bar, 1, t.fg);
    }
}

/// `#islandCount`: a 44 px chip sized to its text that opens the running games, and
/// `bump`s whenever its number changes. True when clicked.
fn count_chip(ui: &mut egui::Ui, text: &str, width: f32, t: Tokens, ghost: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 44.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    let now = ui.input(|input| input.time);
    let key = Id::new("island-count-bump");
    let bump = match ui.ctx().data(|data| data.get_temp::<(String, f64)>(key)) {
        Some((shown, at)) if shown == text => at,
        _ => {
            ui.ctx()
                .data_mut(|data| data.insert_temp(key, (text.to_owned(), now)));
            now
        }
    };
    let animate = ui.style().animation_time > 0.0;
    let (scale, opacity) = count_bump(now - bump, animate);
    if animate && now - bump < f64::from(tokens::DUR) {
        ui.ctx().request_repaint();
    }
    let (fill, ink) = count_chip_colours(t, response.hovered());
    let chip = Rect::from_center_size(rect.center(), rect.size() * scale);
    let painter = ui.painter();
    painter.rect_filled(chip, tokens::R, fill.gamma_multiply(opacity));
    let job = tokens::text(ui.ctx(), text, 12.0 * scale, Weight::Regular, ink, 0.0);
    let galley = painter.layout_job(job);
    painter.galley(
        chip.center() - galley.size() / 2.0,
        galley.clone(),
        ink.gamma_multiply(opacity),
    );
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        painter.rect_stroke(
            rect.expand(2.0),
            tokens::R + 2,
            Stroke::new(2.0, t.fg),
            egui::StrokeKind::Outside,
        );
    }
    if ghost {
        return false;
    }
    caption::attach(&response, "Show running games");
    response.clicked()
}

fn goal_button(
    ui: &mut egui::Ui,
    minutes: Option<u16>,
    width: f32,
    compact: bool,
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

    let fill = if open || response.hovered() {
        t.muted
    } else {
        goal_picker_idle_fill(t)
    };
    ui.painter().rect_filled(rect, tokens::R, fill);
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            tokens::R + 2,
            Stroke::new(2.0, t.fg),
            egui::StrokeKind::Outside,
        );
    }
    let (label_ink, icon_ink) = picker_ink(t, response.hovered(), open);

    if compact {
        widgets::icon(
            ui,
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(PICKER_CLOCK)),
            Icon::Goal,
            icon_ink,
        );
        if !ghost {
            if let Some(value) = minutes {
                caption::attach(&response, &format!("Session goal: {value} min"));
            } else {
                caption::attach(
                    &response,
                    "Set a time goal; the game stops when it's reached",
                );
            }
        }
        return response;
    }

    let chevron_rect = egui::Rect::from_min_size(
        egui::pos2(
            rect.right() - PICKER_PAD_RIGHT - PICKER_CHEVRON,
            rect.center().y - PICKER_CHEVRON / 2.0,
        ),
        egui::vec2(PICKER_CHEVRON, PICKER_CHEVRON),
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
    paint_chevron(ui, chevron_rect, chevron_turn, icon_ink);
    let content_left = rect.left() + PICKER_PAD_LEFT;
    if let Some(value) = minutes {
        let galley = ui
            .painter()
            .layout_job(picker_label(ui.ctx(), value, label_ink));
        ui.painter().galley(
            egui::pos2(content_left, rect.center().y - galley.size().y / 2.0),
            galley,
            label_ink,
        );
    } else {
        widgets::icon(
            ui,
            Rect::from_min_size(
                egui::pos2(content_left, rect.center().y - PICKER_CLOCK / 2.0),
                egui::vec2(PICKER_CLOCK, PICKER_CLOCK),
            ),
            Icon::Goal,
            icon_ink,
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
            // `<ul id="goalMenu" role="listbox" aria-label="Session goal">`.
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(egui::accesskit::Role::ListBox);
                node.set_label("Session goal");
            });
            ui.multiply_opacity(open_progress);
            ui.set_min_width(GOAL_MENU_WIDTH - 8.0);
            // Options sit flush: 40 px rows and the 9 px separator, no gaps between.
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let keyboard = widgets::focus_visible(ui.ctx());
            let fade = if animate { tokens::DUR_FAST } else { 0.0 };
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
                // `:hover, :focus { background: var(--selected) }` over 150 ms ease-out;
                // `:focus-visible { box-shadow: inset 0 0 0 2px var(--fg) }`.
                let lit = ui.ctx().animate_bool_with_time_and_easing(
                    id.with("fill"),
                    response.hovered() || response.has_focus(),
                    fade,
                    tokens::ease_out,
                );
                if lit > 0.0 {
                    ui.painter()
                        .rect_filled(rect, tokens::R_SM, t.selected.gamma_multiply(lit));
                }
                if response.has_focus() && keyboard {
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
    name: &str,
    ghost: bool,
) -> egui::Response {
    let label = if running { "Stop" } else { "Play" };
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (_, response) =
                ui.allocate_exact_size(egui::vec2(PLAY_SIZE, PLAY_SIZE), Sense::click());
            // `aria-label`: `Play ${g.name}` / `Stop ${g.name}`.
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    enabled,
                    format!("{label} {name}"),
                )
            });
            response
        })
        .inner;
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
    // The app's main action: a rounded square in the same 8 px corners as every other control.
    let button = egui::Rect::from_center_size(rect.center(), rect.size() * scale);
    if enabled {
        ui.painter()
            .add(play_shadow_at(tint, press).as_shape(button, tokens::R));
    }
    ui.painter().rect_filled(
        button,
        tokens::R,
        if !enabled {
            tokens::PRIMARY.linear_multiply(0.45)
        } else {
            mix(tokens::PRIMARY, tokens::PRIMARY_HOVER, tint)
        },
    );
    if let Some(ring) = play_focus_ring(
        rect,
        response.has_focus() && widgets::focus_visible(ui.ctx()),
    ) {
        ui.painter().rect_stroke(
            ring.rect,
            ring.corner,
            ring.stroke,
            egui::StrokeKind::Middle,
        );
    }

    let glyph_color = tokens::ON_PRIMARY.linear_multiply(if enabled { 1.0 } else { 0.45 });
    paint_play_triangle(ui, rect.center(), turn, fade, glyph_color);
    paint_stop_square(ui, rect.center(), turn, fade, glyph_color);
    if !ghost {
        // The caption reads the `aria-label` the script sets: `Play {name}` / `Stop {name}`.
        caption::attach(&response, &format!("{label} {name}"));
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
    let points = play_triangle(turn).map(|point| center + point);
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
            egui::Rect::from_center_size(center, egui::vec2(STOP_HALF * 2.0, STOP_HALF * 2.0)),
            STOP_RADIUS,
            color,
        );
        return;
    }
    let scale = 0.5 + 0.5 * turn;
    let angle = -std::f32::consts::FRAC_PI_2 * (1.0 - turn);
    let h = STOP_HALF;
    let points = [
        egui::vec2(-h, -h),
        egui::vec2(h, -h),
        egui::vec2(h, h),
        egui::vec2(-h, h),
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

    use eframe::egui::accesskit::Role;
    use eframe::egui::{self, FontFamily, Key};
    use egui_kittest::kittest::{NodeT, Queryable};
    use forger_core::supervisor::Row;

    use super::*;
    use crate::ui::test_support;

    fn selected_state() -> AppState {
        let mut state = test_support::catalog_state();
        state.select_game(0);
        state
    }

    #[test]
    fn narrow_island_keeps_running_count_goal_and_stop_inside() {
        for width in [320.0, 360.0] {
            let mut state = selected_state();
            let data = serde_json::json!([
                {"id":"1", "name":"A".repeat(120), "executables":[{"name":"a.exe","os":"win32"}]},
                {"id":"2", "name":"Other", "executables":[{"name":"b.exe","os":"win32"}]}
            ]);
            state.set_catalog(
                forger_core::catalog::Catalog::from_json(data.to_string().as_bytes()).unwrap(),
            );
            state.select_game(0);
            let id = state.selected_game.clone().unwrap();
            state.prefs.goals.insert(id, 10080);
            state.rows.push(running(&state, 0, 37));
            state.rows.push(running(&state, 1, 18));
            let mut harness = test_support::harness_for(state, egui::vec2(width, 640.0));
            harness.run_steps(4);
            let island = harness
                .ctx
                .data(|data| data.get_temp::<IslandModel>(IslandModel::key()))
                .unwrap()
                .rect;
            let count = harness.get_by_label("2 running").rect();
            let goal = harness.get_by_label("Session goal: 10080 minutes").rect();
            let stop = harness.get(test_support::player_button("Stop")).rect();
            for control in [count, goal, stop] {
                assert!(
                    island.expand(0.5).contains_rect(control),
                    "{width}px: {control:?} outside {island:?}"
                );
            }
            assert!(count.right() < goal.left() && goal.right() < stop.left());
            assert_eq!(stop.size(), egui::vec2(44.0, 44.0));
        }
    }

    fn running(state: &AppState, index: usize, seconds: u64) -> Row {
        Row {
            game_id: state.game_id(index).unwrap().to_owned(),
            name: state.game_name(index).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(seconds),
        }
    }

    // ---------- Audit 12: states ----------

    #[test]
    fn countdown_is_always_hh_mm_ss() {
        // `fmt()` is always HH:MM:SS, and the time left rounds up (`Math.ceil`).
        let at = |elapsed: Duration| status_presentation(true, Some(15), Some(elapsed), true).text;
        assert_eq!(at(Duration::from_secs(62)), "00:13:58 left");
        assert_eq!(at(Duration::from_millis(61_400)), "00:13:59 left");
        assert_eq!(
            status_presentation(false, Some(15), None, true).text,
            "00:15:00 left"
        );
    }

    #[test]
    fn reduced_motion_eq_bars_are_all_10px() {
        // `animation: none` leaves each `height: 100%` bar at full height.
        assert_eq!(eq_scales(None), [1.0, 1.0, 1.0]);
        assert_eq!(eq_scales(Some(0.0)), eq_bar_scales(0.0));
    }

    #[test]
    fn running_count_is_a_chip() {
        // `#islandCount`: surface, `padding: 0 8px`, r 8, hover muted / hover-fg,
        // caption "Show running games", `bump` when the number changes.
        let t = Tokens::new(false);
        assert_eq!(count_chip_colours(t, false), (t.surface, t.text));
        assert_eq!(count_chip_colours(t, true), (t.muted, t.fg));
        assert_eq!(count_bump(0.0, true), (0.6, 0.0));
        let (scale, opacity) = count_bump(f64::from(tokens::DUR) / 2.0, true);
        assert!(
            scale > 0.6 && opacity > 0.0 && opacity < 1.0,
            "{scale} {opacity}"
        );
        assert_eq!(count_bump(1.0, true), (1.0, 1.0));
        assert_eq!(count_bump(0.0, false), (1.0, 1.0));

        let mut state = selected_state();
        state.rows.push(running(&state, 0, 1));
        state.rows.push(running(&state, 1, 1));
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let chip = harness.get_by_label("2 running");
        let width = chip.rect().width();
        let ctx = harness.ctx.clone();
        let font = tokens::font(&ctx, 12.0, Weight::Regular);
        let text = ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap("2 running".to_owned(), font, egui::Color32::WHITE)
                .size()
                .x
        });
        assert!(
            (width - (text + 16.0)).abs() < 1.0,
            "sized to its text: {width}"
        );
        harness.get_by_label("2 running").focus();
        harness.run_steps(2);
        harness.get_by_label("Show running games");
    }

    #[test]
    fn quest_track_is_a_progressbar() {
        let mut state = selected_state();
        state.set_selected_goal(Some(10));
        state.rows.push(running(&state, 0, 60));
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let track = harness.get_by_label("Local quest time goal");
        assert_eq!(
            track.accesskit_node().value().as_deref(),
            Some("10% of 10 minutes")
        );
        harness.state_mut().state.set_selected_goal(None);
        harness.run_steps(3);
        let track = harness.get_by_label("Local quest time goal");
        assert_eq!(
            track.accesskit_node().value().as_deref(),
            Some("No local time goal set")
        );
    }

    #[test]
    fn quest_fill_eases_200ms() {
        // `transition: transform 200ms ease-out`, but the once-a-second tick of a
        // running goal moves less than a pixel and lands at once (no repaint storm).
        let mut fill = QuestFill::default();
        fill.update(0.0, 300.0, 0.0, true);
        fill.update(0.5, 300.0, 1.0, true);
        let mid = fill.value(1.1);
        assert!(mid > 0.0 && mid < 0.5, "{mid}");
        assert_eq!(fill.value(1.2), 0.5);
        fill.update(0.501, 300.0, 2.0, true);
        assert_eq!(fill.value(2.0), 0.501, "a sub-pixel tick is not animated");
        fill.update(0.9, 300.0, 3.0, false);
        assert_eq!(fill.value(3.0), 0.9, "reduce motion");
    }

    // ---------- Audit 13: goal picker and menu ----------

    #[test]
    fn goal_picker_is_54px_idle_and_grows_for_long_durations() {
        // `padding: 0 8px 0 12px; gap: 4px`, 18 px clock, 12 px chevron.
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(goal_picker_width(ui.ctx(), None), 54.0);
            let label = picker_label(ui.ctx(), 10080, Tokens::new(true).text);
            let width = ui.ctx().fonts_mut(|f| f.layout_job(label)).size().x;
            assert!(
                (goal_picker_width(ui.ctx(), Some(10080)) - (12.0 + width + 4.0 + 12.0 + 8.0))
                    .abs()
                    < 0.01
            );
        });
    }

    #[test]
    fn duration_label_and_icons_follow_hover_and_open() {
        // `.goal-picker { color: var(--text) }`, `:hover { color: var(--hover-fg) }`, and
        // `[aria-expanded="true"] { color: var(--fg) }`.
        let t = Tokens::new(true);
        assert_eq!(picker_ink(t, false, false), (t.text, t.text));
        assert_eq!(picker_ink(t, true, false), (t.fg, t.fg));
        assert_eq!(picker_ink(t, false, true), (t.fg, t.fg));
    }

    #[test]
    fn state_line_and_picker_letter_spacing() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let t = Tokens::new(true);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx();
            let ready = status_presentation(false, None, None, true);
            let job = state_job(ctx, &ready, t);
            assert!((job.sections[0].format.extra_letter_spacing - 0.12).abs() < 1e-4);
            let playing = status_presentation(true, None, Some(Duration::from_secs(3)), true);
            let job = state_job(ctx, &playing, t);
            assert_eq!(job.sections[0].format.font_id.family, FontFamily::Monospace);
            assert!((job.sections[0].format.extra_letter_spacing - 0.12).abs() < 1e-4);
            let label = picker_label(ctx, 15, t.text);
            assert!((label.sections[0].format.extra_letter_spacing - 0.24).abs() < 1e-4);
        });
    }

    #[test]
    fn goal_menu_rows_are_flush_40px() {
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.get_by_label("Set session goal").focus();
        harness.run_steps(2);
        harness.key_press(Key::ArrowDown);
        harness.run_steps(2);
        let first = harness.get_by_label("No goal").rect();
        let second = harness.get_by_label("5 min").rect();
        let custom = harness.get_by_label("Custom…").rect();
        assert_eq!(second.top() - first.top(), 40.0, "{first:?} {second:?}");
        // Six presets, the 9 px separator, then Custom…: 299 px with padding and border.
        assert!(
            (custom.bottom() - first.top() - 289.0).abs() < 0.5,
            "{custom:?}"
        );
    }

    #[test]
    fn focus_ring_only_for_keyboard_focus() {
        // `:focus-visible`: a key press arms the rings, a pointer press disarms them.
        let ctx = egui::Context::default();
        let frame = |events: Vec<egui::Event>| {
            let mut visible = false;
            let _ = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| visible = widgets::focus_visible(ui.ctx()),
            );
            visible
        };
        assert!(
            frame(vec![]),
            "programmatic focus with no input counts as keyboard"
        );
        let press = egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(!frame(vec![press]));
        assert!(!frame(vec![]), "remembered until the next key");
        let key = egui::Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(frame(vec![key]));
    }

    // ---------- Audit 11: layout ----------

    #[test]
    fn play_stop_glyphs_use_the_16_viewbox_paths() {
        // `M5 3v10l8.5-5z` and `rect 3.5 3.5 9 9 rx 1.5`, drawn at 18 px.
        let [a, b, c] = play_triangle(0.0);
        assert!(((c.x - a.x) - 9.5625).abs() < 0.01);
        assert!(((b.y - a.y) - 11.25).abs() < 0.01);
        assert!((STOP_HALF * 2.0 - 10.125).abs() < 0.01);
    }

    #[test]
    fn now_stack_is_centred_in_a_40px_box() {
        // 21 px name line (14/1.5) over a 16.8 px state line (12/1.4), centred in the
        // 48 px content box of the 66 px island.
        let mut harness = test_support::harness_for(selected_state(), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let island = harness.get_by_label("Player").rect();
        let state = harness.get_by_label("Ready to play").rect();
        assert!((island.height() - 66.0).abs() < 0.5, "{island:?}");
        assert!((state.height() - 16.8).abs() < 0.6, "{state:?}");
        assert!(
            (state.bottom() - (island.top() + 1.0 + 8.0 + 5.1 + 37.8)).abs() < 1.0,
            "state {state:?} in {island:?}"
        );
    }

    #[test]
    fn portrait_island_gap_is_4px() {
        // `@media (max-width: 650px) { .player { gap: 4px } }`, else 12 px.
        assert_eq!(island_gap(400.0), 4.0);
        assert_eq!(island_gap(650.0), 4.0);
        assert_eq!(island_gap(1280.0), 12.0);
    }

    #[test]
    fn play_caption_names_the_game() {
        let state = selected_state();
        let name = state.game_name(state.selected_index().unwrap()).to_owned();
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.get(test_support::player_button("Play")).focus();
        harness.run_steps(2);
        // The caption, beside the button that carries the same name.
        harness.get_by_role_and_label(egui::accesskit::Role::Label, &format!("Play {name}"));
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
        assert!(
            !eq_requested(&harness),
            "{:?}",
            harness.ctx.repaint_causes()
        );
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
        let play = harness.get(test_support::player_button("Play")).rect();
        assert!((island.left() - search.left()).abs() < 0.5);
        assert!((island.right() - search.right()).abs() < 0.5);
        assert!(
            (play.right() - (island.right() - 9.0)).abs() < 0.5,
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
        let stop = harness.get(test_support::player_button("Stop")).rect();
        assert!((island.left() - search.left()).abs() < 0.5);
        assert!((island.right() - search.right()).abs() < 0.5);
        assert!(
            (stop.right() - (island.right() - 9.0)).abs() < 0.5,
            "stop {stop:?}, island {island:?}, search {search:?}"
        );
    }

    #[test]
    fn island_text_stack_is_tight_and_height_is_66() {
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
        // Border box: 1 + 8 + 48 + 8 + 1 (audit 11 corrects the earlier 64).
        assert!(
            (island.height() - 66.0).abs() <= 1.0,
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
            egui::Rect::from_center_size(egui::pos2(100.0, 100.0), egui::vec2(44.0, 44.0)),
            true,
        )
        .expect("focused play has a ring");
        // A 2 px ring 2 px out round the 44 px square: centred 3 px out, concentric.
        assert_eq!(ring.rect.size(), egui::vec2(50.0, 50.0));
        assert_eq!(ring.rect.center(), egui::pos2(100.0, 100.0));
        assert_eq!(ring.corner, f32::from(tokens::R) + 3.0);
        assert_eq!(ring.stroke.width, 2.0);
        assert_eq!(ring.stroke.color, tokens::PRIMARY);
    }

    #[test]
    fn play_is_a_rounded_square_like_the_other_controls() {
        fn flatten(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| flatten(s, out)),
                other => out.push(other.clone()),
            }
        }
        let mut harness = app_harness(selected_state());
        harness.run_steps(4);
        let play = harness.get(test_support::player_button("Play")).rect();
        let mut shapes = Vec::new();
        for clipped in &harness.output().shapes {
            flatten(&clipped.shape, &mut shapes);
        }
        let primary = |fill: egui::Color32| fill == tokens::PRIMARY;
        assert!(
            !shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Circle(c) if primary(c.fill))),
            "the Play button is no longer a circle"
        );
        let button = shapes
            .iter()
            .find_map(|s| match s {
                egui::Shape::Rect(r) if primary(r.fill) && r.rect.center() == play.center() => {
                    Some(r.clone())
                }
                _ => None,
            })
            .expect("a primary rounded square centred on Play");
        assert_eq!(button.rect.size(), egui::vec2(44.0, 44.0));
        assert_eq!(button.corner_radius, egui::CornerRadius::same(tokens::R));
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
    fn picker_label_darkens_while_open() {
        // `.goal-picker[aria-expanded="true"] { color: var(--fg) }`.
        let t = Tokens::new(true);
        assert_eq!(picker_ink(t, false, true), (t.fg, t.fg));
        assert_eq!(picker_ink(t, false, false), (t.text, t.text));
    }

    #[test]
    fn play_is_named_for_its_game() {
        // `b.setAttribute('aria-label', on ? `Stop ${g.name}` : `Play ${g.name}`)`.
        let state = selected_state();
        let name = state.game_name(state.selected_index().unwrap()).to_owned();
        let mut harness = app_harness(state);
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, &format!("Play {name}"));
        let id = harness.state().state.selected_game.clone().unwrap();
        harness.state_mut().state.rows.push(Row {
            game_id: id,
            name: name.clone(),
            pid: 0,
            elapsed: Duration::from_secs(5),
        });
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, &format!("Stop {name}"));
    }

    #[test]
    fn goal_menu_is_a_named_listbox() {
        // `<ul id="goalMenu" role="listbox" aria-label="Session goal">`.
        let mut harness = app_harness(selected_state());
        harness.run_steps(3);
        harness.get_by_label("Set session goal").focus();
        harness.run_steps(2);
        harness.key_press(Key::ArrowDown);
        harness.run_steps(2);
        let menu = harness.get_by_role_and_label(Role::ListBox, "Session goal");
        assert!(
            menu.query_by_label("No goal").is_some(),
            "the options sit inside it"
        );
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
