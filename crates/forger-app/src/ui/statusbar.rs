//! The bottom status bar (CSS `.statusbar`, L392–411), its activity panel
//! (`.activity`/`.log`, L385–389), the update card (`#updateMenu`, L437–459)
//! and the toast (`.toast`, L462–467).

use std::time::Duration;

use eframe::egui::epaint::Shadow;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Color32, Frame, Id, Key, Layout, Margin, Modifiers, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType,
};

use super::caption;
use super::tokens::{self, DUR_FAST, R, R_SM, S1, S2, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::app::LogView;
use crate::state::{AppState, Level};

/// `.portrait .statusbar { min-height: 44px }` with its 1px top border inside.
const BAR: f32 = 44.0;
/// `.link-btn { height: 24px }`.
const CONTROL: f32 = 24.0;
/// `.icon-btn { width: 28px }`.
const ACTIVITY_W: f32 = 28.0;
/// `.status-dot::before { width: 6px }` and its 6px gap to the label.
const DOT: f32 = 6.0;
const DOT_GAP: f32 = 6.0;
/// `.link-btn { padding: 0 var(--s1) }`.
const PAD_X: f32 = 8.0;
/// `.toast`: 2.2 s life, `.18s` fade-rise, 136 px above the window bottom.
const TOAST_LIFE: f32 = 2.2;
const TOAST_FADE: f32 = 0.18;
const TOAST_BOTTOM: f32 = 136.0;
/// `.update-menu { width: 296px }`.
const CARD_WIDTH: f32 = 296.0;
const UPDATE_BODY: &str =
    "A newer version of Game Spoofer is ready. This one keeps working until you update.";

pub fn show(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    if !state.activity_open {
        // The panel is gone from the tree, so the next open starts from zero.
        ui.ctx().data_mut(|d| d.insert_temp(log_progress_id(), 0.0));
    }
    egui::Panel::bottom("native-status")
        .exact_size(BAR)
        .show_separator_line(false)
        .frame(Frame::new().fill(t.surface).inner_margin(Margin {
            left: 16,
            right: 8,
            top: 0,
            bottom: 0,
        }))
        .show(ui, |ui| {
            let row = ui.max_rect();
            let screen = ui.ctx().content_rect();
            // The 1px rule above the bar (CSS `border-top`).
            ui.painter().rect_filled(
                Rect::from_min_max(
                    egui::pos2(screen.left(), row.top()),
                    egui::pos2(screen.right(), row.top() + 1.0),
                ),
                0.0,
                t.border,
            );
            let centre = row.center().y;
            let top = centre - CONTROL / 2.0;

            let activity = Rect::from_min_size(
                egui::pos2(row.right() - ACTIVITY_W, top),
                egui::vec2(ACTIVITY_W, CONTROL),
            );
            let update = state.update_available.as_ref().map(|_| {
                let label = measure(ui, "Update available", 12.0, Weight::Medium, 0.01);
                let width = PAD_X + DOT + DOT_GAP + label + PAD_X;
                Rect::from_min_size(
                    egui::pos2(activity.left() - S1 - width, top),
                    egui::vec2(width, CONTROL),
                )
            });
            // `#conn { margin-left: -8px; flex: 1 1 auto }`: the status takes the free space.
            let conn_left = row.left() - PAD_X;
            let conn_right = update.map_or(activity.left(), |r| r.left()) - S1;
            let conn = Rect::from_min_max(
                egui::pos2(conn_left, top),
                egui::pos2(conn_right.max(conn_left + 2.0 * PAD_X), top + CONTROL),
            );

            status(ui, state, conn, centre, t);
            if let Some(rect) = update {
                update_notice(ui, rect, centre, t);
            }
            activity_toggle(ui, state, activity, t);
        });

    let trigger = ui.ctx().data(|d| d.get_temp::<Rect>(update_id()));
    if let Some(trigger) = trigger
        && let Some(openness) = card_openness(ui.ctx())
    {
        update_card(ui, state, trigger, t, openness);
    }
}

// ---------- Status: the dot and its state ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ListStatus {
    /// `#conn.busy`: the dot pulses while the list is downloaded.
    Checking,
    /// `#conn.error`: an unfilled ring, so a failure reads without colour.
    Error,
    /// `#conn.ok`: filled in the foreground ink.
    Ok,
    /// No list has ever been loaded: filled in the secondary ink.
    Saved,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dot {
    Ink,
    Text,
    Ring,
}

impl ListStatus {
    fn of(state: &AppState) -> Self {
        if state.loading {
            Self::Checking
        } else if state.catalog_error.is_some() {
            Self::Error
        } else if state.catalog.is_some() {
            Self::Ok
        } else {
            Self::Saved
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking Discord for new games…",
            Self::Error => "Couldn’t reach Discord · Try again",
            Self::Ok => "Game list up to date",
            Self::Saved => "Saved game list · Check for new games",
        }
    }

    fn dot(self) -> Dot {
        match self {
            Self::Checking | Self::Ok => Dot::Ink,
            Self::Saved => Dot::Text,
            Self::Error => Dot::Ring,
        }
    }

    fn caption(self, state: &AppState) -> String {
        if self == Self::Checking {
            return "Checking for new games".to_owned();
        }
        match state.source_age {
            Some(age) => format!("Check Discord for new games · last checked {}", ago(age)),
            None => "Check Discord for new games".to_owned(),
        }
    }
}

fn ago(age: Duration) -> String {
    let seconds = age.as_secs();
    if seconds < 60 {
        "just now".to_owned()
    } else if seconds < 3600 {
        format!("{} min ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{} h ago", seconds / 3600)
    } else {
        format!("{} d ago", seconds / 86_400)
    }
}

fn status(ui: &mut egui::Ui, state: &mut AppState, rect: Rect, centre: f32, t: Tokens) {
    let status = ListStatus::of(state);
    let enabled = status != ListStatus::Checking;
    let response = ui.interact(
        rect,
        Id::new("status-list"),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, status.label()));
    // `#conn:disabled` keeps the bar transparent: a download has nothing to press.
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, R_SM, t.muted);
    }
    if response.has_focus() {
        focus_ring(ui, rect, t);
    }
    let ink = if enabled && response.hovered() {
        t.fg
    } else {
        t.text
    };

    let dot_x = rect.left() + PAD_X + DOT / 2.0;
    let dot_centre = egui::pos2(dot_x, centre);
    let pulse = if status == ListStatus::Checking {
        dot_pulse(ui)
    } else {
        1.0
    };
    match status.dot() {
        Dot::Ink => ui
            .painter()
            .circle_filled(dot_centre, DOT / 2.0, t.fg.gamma_multiply(pulse)),
        Dot::Text => ui.painter().circle_filled(dot_centre, DOT / 2.0, t.text),
        Dot::Ring => ui.painter().circle_stroke(
            dot_centre,
            DOT / 2.0 - 0.75,
            Stroke::new(1.5, t.fg.gamma_multiply(pulse)),
        ),
    };

    let left = rect.left() + PAD_X + DOT + DOT_GAP;
    let width = rect.right() - PAD_X - left;
    if width > 4.0 {
        let job = truncated(
            ui.ctx(),
            status.label(),
            12.0,
            Weight::Regular,
            ink,
            0.01,
            width,
        );
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            egui::pos2(left, centre - galley.size().y / 2.0),
            galley,
            ink,
        );
    }

    caption::attach(&response, &status.caption(state));
    if response.clicked() {
        state.retry_catalog();
    }
}

/// `@keyframes pulse`: opacity 1 → .5 → 1 over one second; reduce motion holds it steady.
fn dot_pulse(ui: &egui::Ui) -> f32 {
    if ui.style().animation_time == 0.0 {
        return 1.0;
    }
    ui.ctx().request_repaint();
    let time = ui.input(|i| i.time);
    let phase = (time as f32 * std::f32::consts::TAU).cos();
    0.75 + 0.25 * phase
}

// ---------- Update notice and its card ----------

fn update_notice(ui: &mut egui::Ui, rect: Rect, centre: f32, t: Tokens) {
    let open = card_open(ui.ctx());
    let response = ui.interact(rect, Id::new("status-update"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Update available"));
    if open || response.hovered() {
        ui.painter().rect_filled(rect, R_SM, t.muted);
    }
    if response.has_focus() {
        focus_ring(ui, rect, t);
    }
    // `.update-trigger` stays on the foreground ink; only the dot and the label.
    ui.painter().circle_filled(
        egui::pos2(rect.left() + PAD_X + DOT / 2.0, centre),
        DOT / 2.0,
        t.fg,
    );
    let left = rect.left() + PAD_X + DOT + DOT_GAP;
    let galley = ui.painter().layout_job(tokens::text(
        ui.ctx(),
        "Update available",
        12.0,
        Weight::Medium,
        t.fg,
        0.01,
    ));
    ui.painter().galley(
        egui::pos2(left, centre - galley.size().y / 2.0),
        galley,
        t.fg,
    );
    caption::attach(&response, "View update details");
    if response.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(update_id(), rect));
        set_card_open(ui.ctx(), !open);
    } else if open {
        // Keep the trigger rect fresh for the card placed above it.
        ui.ctx().data_mut(|d| d.insert_temp(update_id(), rect));
    }
}

fn update_card(ui: &mut egui::Ui, state: &mut AppState, trigger: Rect, t: Tokens, openness: f32) {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        set_card_open(&ctx, false);
        return;
    }
    // Light dismiss: a click anywhere outside the card and its trigger closes it.
    let backdrop = egui::Area::new(Id::new("native-update-backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .constrain(false)
        .show(&ctx, |ui| {
            ui.allocate_exact_size(screen.size(), Sense::click()).1
        });
    if backdrop.inner.clicked() {
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        if pointer.is_none_or(|p| !trigger.contains(p)) {
            set_card_open(&ctx, false);
            return;
        }
    }

    // `.update-menu`: 296 wide, 8 px above the trigger, pushed inside the window.
    let left = trigger
        .left()
        .min(screen.right() - CARD_WIDTH - 8.0)
        .max(8.0);
    let bottom = trigger.top() - 8.0;
    let fill = if ui.visuals().dark_mode {
        t.muted
    } else {
        t.bg
    };
    let mut install = false;
    let mut later = false;
    // `.update-menu`: opacity 0, `translateY(4px) scale(.98)` from the bottom-left
    // corner, easing to none over `--dur-fast`.
    let (alpha, rise, scale) = card_transform(openness);
    let corner = egui::pos2(left, bottom).to_vec2();
    let transform = egui::emath::TSTransform::new(
        corner * (1.0 - scale) + egui::vec2(0.0, rise),
        scale,
    );
    egui::Area::new(Id::new("native-update-card"))
        .order(egui::Order::Foreground)
        .anchor(
            Align2::RIGHT_BOTTOM,
            egui::vec2(left + CARD_WIDTH - screen.right(), bottom - screen.bottom()),
        )
        .constrain(false)
        .show(&ctx, |ui| {
            ui.multiply_opacity(alpha);
            // Visual only: the card's buttons keep their resting hit boxes.
            ui.with_visual_transform(transform, |ui| {
                Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, t.border))
                    .corner_radius(R)
                    .inner_margin(Margin::same(16))
                    .shadow(Shadow {
                        offset: [0, 12],
                        blur: 32,
                        spread: 0,
                        color: t.shadow,
                    })
                    .show(ui, |ui| {
                        ui.set_width(CARD_WIDTH - 32.0 - 2.0);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        ui.add(egui::Label::new(card_text(
                            &ctx,
                            "Update available",
                            14.0,
                            Weight::SemiBold,
                            t.fg,
                            18.2,
                        )));
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(card_text(
                            &ctx,
                            UPDATE_BODY,
                            13.0,
                            Weight::Regular,
                            t.text,
                            19.5,
                        )));
                        if !state.rows.is_empty() {
                            ui.add_space(S1);
                            // The card says what a restart costs before you install.
                            let count = state.rows.len();
                            let warn = if count == 1 {
                                "1 running game will stop when the app restarts.".to_owned()
                            } else {
                                format!("{count} running games will stop when the app restarts.")
                            };
                            ui.add(egui::Label::new(card_text(
                                &ctx,
                                &warn,
                                13.0,
                                Weight::Regular,
                                t.fg,
                                19.5,
                            )));
                        }
                        ui.add_space(S2);
                        ui.spacing_mut().item_spacing.x = S1;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            install = card_button(ui, "Install update", true, t).clicked();
                            later = card_button(ui, "Later", false, t).clicked();
                        });
                    });
            });
        });
    if install {
        ctx.open_url(egui::OpenUrl::new_tab(forger_core::config::RELEASES_URL));
        log::info!("Opened the release page for the update.");
        set_card_open(&ctx, false);
    }
    if later {
        // `dismissUpdate`: Later hides the notice until the next launch.
        state.update_available = None;
        log::info!("Update postponed until next launch.");
        set_card_open(&ctx, false);
    }
}

/// A card paragraph: the CSS line-heights are 1.3 for the title and 1.5 for the body.
fn card_text(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    weight: Weight,
    color: Color32,
    line_height: f32,
) -> LayoutJob {
    let mut job = tokens::text(ctx, text, size, weight, color, 0.0);
    for section in &mut job.sections {
        section.format.line_height = Some(line_height);
    }
    job
}

fn card_button(ui: &mut egui::Ui, label: &str, primary: bool, t: Tokens) -> Response {
    let width = measure(ui, label, 13.0, Weight::SemiBold, 0.02) + 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let hovered = response.hovered();
    let (fill, ink, stroke) = if primary {
        (
            if hovered {
                tokens::PRIMARY_HOVER
            } else {
                tokens::PRIMARY
            },
            tokens::ON_PRIMARY,
            Stroke::NONE,
        )
    } else {
        (
            if hovered { t.muted } else { t.surface },
            t.fg,
            Stroke::new(1.0, if hovered { t.text } else { t.border }),
        )
    };
    ui.painter().rect_filled(rect, R, fill);
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, R, stroke, StrokeKind::Inside);
    }
    let galley = ui.painter().layout_job(tokens::text(
        ui.ctx(),
        label,
        13.0,
        Weight::SemiBold,
        ink,
        0.02,
    ));
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        ink,
    );
    if response.has_focus() {
        focus_ring(ui, rect, t);
    }
    response
}

fn update_id() -> Id {
    Id::new("native-update-trigger")
}

fn card_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new("native-update-open")))
        .unwrap_or(false)
}

fn card_open_at_id() -> Id {
    Id::new("native-update-open-at")
}

fn card_close_at_id() -> Id {
    Id::new("native-update-close-at")
}

fn set_card_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::new("native-update-open"), open);
        if open {
            // A fresh open plays from the CSS start state, even mid-close.
            d.remove::<f64>(card_open_at_id());
            d.remove::<f64>(card_close_at_id());
        }
    });
    ctx.request_repaint();
}

/// How far the card is through its `--dur-fast` open (or reverse close), `0.0`
/// being the CSS start state and `1.0` the resting card. `None` when it is not
/// on screen at all, so the card only pays for a frame while it moves.
fn card_openness(ctx: &egui::Context) -> Option<f32> {
    let now = ctx.input(|input| input.time);
    let reduced = ctx.global_style().animation_time == 0.0;

    if card_open(ctx) {
        // The click is handled after the card was laid out, so the first frame it
        // is drawn on is the start state rather than one frame into the fade.
        let Some(start) = ctx.data(|d| d.get_temp::<f64>(card_open_at_id())) else {
            ctx.data_mut(|d| d.insert_temp(card_open_at_id(), now));
            if !reduced {
                ctx.request_repaint();
            }
            return Some(if reduced { 1.0 } else { 0.0 });
        };
        if reduced {
            return Some(1.0);
        }
        let t = ((now - start) as f32 / DUR_FAST).clamp(0.0, 1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        return Some(tokens::ease_out(t));
    }

    // Closed, and it was never opened: nothing to animate away.
    ctx.data(|d| d.get_temp::<f64>(card_open_at_id()))?;
    let Some(close_at) = ctx.data(|d| d.get_temp::<f64>(card_close_at_id())) else {
        ctx.data_mut(|d| d.insert_temp(card_close_at_id(), now));
        ctx.request_repaint();
        return Some(1.0);
    };
    let t = if reduced {
        1.0
    } else {
        ((now - close_at) as f32 / DUR_FAST).clamp(0.0, 1.0)
    };
    if t >= 1.0 {
        ctx.data_mut(|d| {
            d.remove::<f64>(card_close_at_id());
            d.remove::<f64>(card_open_at_id());
        });
        return None;
    }
    ctx.request_repaint();
    Some(1.0 - tokens::ease_out(t))
}

/// `.update-menu`: `opacity: 0; transform: translateY(4px) scale(.98)` at rest-less
/// start, `opacity: 1; transform: none` when open. Returns alpha, rise, scale.
fn card_transform(openness: f32) -> (f32, f32, f32) {
    let k = openness.clamp(0.0, 1.0);
    (k, 4.0 * (1.0 - k), 1.0 - 0.02 * (1.0 - k))
}

// ---------- Activity toggle ----------

fn activity_toggle(ui: &mut egui::Ui, state: &mut AppState, rect: Rect, t: Tokens) {
    let open = state.activity_open;
    let response = ui.interact(rect, Id::new("status-activity"), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, open, "Activity"));
    // `.icon-btn[aria-expanded="true"]`: the pressed button keeps the muted fill.
    if open || response.hovered() {
        ui.painter().rect_filled(rect, R_SM, t.muted);
    }
    if response.has_focus() {
        focus_ring(ui, rect, t);
    }
    let ink = if open || response.hovered() {
        t.fg
    } else {
        t.text
    };
    widgets::icon(
        ui,
        Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)),
        Icon::Activity,
        ink,
    );
    caption::attach(
        &response,
        if open {
            "Hide activity"
        } else {
            "Show activity"
        },
    );
    if response.clicked() {
        state.activity_open = !open;
    }
}

// ---------- Activity log ----------

fn log_progress_id() -> Id {
    Id::new("native-log-progress")
}

/// `.portrait .activity.open { height: min(100px, 15dvh) }`, grown over `--dur`.
pub fn activity(ui: &mut egui::Ui, logs: &mut LogView, t: Tokens) {
    let full = (ui.ctx().content_rect().height() * 0.15).min(100.0);
    let height = full * log_progress(ui);
    if height < 1.0 {
        return;
    }
    egui::Panel::bottom("native-log")
        .exact_size(height)
        .show_separator_line(false)
        .frame(Frame::new().fill(t.surface).inner_margin(Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 12,
        }))
        .show(ui, |ui| {
            let row = ui.max_rect();
            let screen = ui.ctx().content_rect();
            // `.activity { border-top: 1px }` sits on the panel's outer edge.
            ui.painter().rect_filled(
                Rect::from_min_max(
                    egui::pos2(screen.left(), row.top() - 12.0),
                    egui::pos2(screen.right(), row.top() - 11.0),
                ),
                0.0,
                t.border,
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let width = ui.available_width();
                    for line in logs.text().lines() {
                        let (time, message) = split_line(line);
                        let response = ui.add(egui::Label::new(line_job(time, message, t, width)));
                        if let Some(time) = time {
                            // The gap is spacing, not ink: the label reads as time + message.
                            let label = format!("{time} {message}");
                            ui.ctx()
                                .accesskit_node_builder(response.id, |node| node.set_label(label));
                        }
                    }
                });
        });
}

fn log_progress(ui: &egui::Ui) -> f32 {
    if ui.style().animation_time == 0.0 {
        ui.ctx().data_mut(|d| d.insert_temp(log_progress_id(), 1.0));
        return 1.0;
    }
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let before: f32 = ui
        .ctx()
        .data(|d| d.get_temp(log_progress_id()))
        .unwrap_or(0.0);
    let after = (before + dt / tokens::DUR).min(1.0);
    if after > before {
        ui.ctx()
            .data_mut(|d| d.insert_temp(log_progress_id(), after));
        ui.ctx().request_repaint();
    }
    tokens::ease_out(after)
}

/// `[HH:mm:ss] message` from the log ring; anything else is a continuation line.
fn split_line(line: &str) -> (Option<&str>, &str) {
    let Some(rest) = line.strip_prefix('[') else {
        return (None, line);
    };
    let Some((time, message)) = rest.split_once("] ") else {
        return (None, line);
    };
    let bytes = time.as_bytes();
    let stamped = bytes.len() == 8
        && bytes[2] == b':'
        && bytes[5] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 2 || i == 5 || b.is_ascii_digit());
    if stamped {
        (Some(time), message)
    } else {
        (None, line)
    }
}

/// `.log time { color: var(--fg); margin-right: 8px }` then the message in `--text`.
fn line_job(time: Option<&str>, message: &str, t: Tokens, width: f32) -> LayoutJob {
    let mut job = LayoutJob {
        wrap: TextWrapping {
            max_width: width,
            max_rows: usize::MAX,
            break_anywhere: false,
            overflow_character: Some('…'),
        },
        ..LayoutJob::default()
    };
    let format = TextFormat {
        line_height: Some(20.4),
        ..TextFormat::default()
    };
    let time_format = TextFormat {
        font_id: tokens::mono(12.0),
        color: t.fg,
        ..format.clone()
    };
    let message_format = TextFormat {
        font_id: tokens::mono(12.0),
        color: t.text,
        ..format
    };
    match time {
        Some(time) => {
            job.append(time, 0.0, time_format);
            job.append(message, S1, message_format);
        }
        None => job.append(message, 0.0, message_format),
    }
    job
}

// ---------- Toast ----------

pub fn toast(ctx: &egui::Context, state: &AppState, t: Tokens) {
    let Some(notice) = state.notice.as_ref() else {
        return;
    };
    // Only Info notices are transient; a warning or error stays until it is replaced,
    // so a failure is never visible for just the 2.2 s toast life.
    let elapsed = if notice.level == Level::Info {
        notice.at.elapsed().as_secs_f32()
    } else {
        notice.at.elapsed().as_secs_f32().min(TOAST_FADE + 0.001)
    };
    if elapsed > TOAST_LIFE + TOAST_FADE {
        return;
    }
    let animate = ctx.global_style().animation_time > 0.0;
    let (alpha, rise) = if !animate {
        (1.0, 0.0)
    } else if elapsed < TOAST_FADE {
        let k = tokens::ease_out(elapsed / TOAST_FADE);
        (k, 8.0 * (1.0 - k))
    } else if elapsed > TOAST_LIFE {
        (
            ((TOAST_LIFE + TOAST_FADE - elapsed) / TOAST_FADE).clamp(0.0, 1.0),
            0.0,
        )
    } else {
        (1.0, 0.0)
    };
    if animate {
        if elapsed > TOAST_LIFE {
            // The fade-out is running: keep painting until it ends.
            ctx.request_repaint();
        } else if elapsed < TOAST_FADE {
            ctx.request_repaint();
        } else if notice.level == Level::Info {
            // Nothing moves until the life is up.
            ctx.request_repaint_after(Duration::from_secs_f32(TOAST_LIFE - elapsed + 0.001));
        }
    }
    let width = (ctx.content_rect().width() / 2.0 - 32.0).max(80.0);
    egui::Area::new(Id::new("native-toast"))
        .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -TOAST_BOTTOM + rise))
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            toast_frame(t).show(ui, |ui| {
                // `Label` re-wraps the job at the available width, so cap it here.
                ui.set_max_width(width);
                ui.add(egui::Label::new(toast_text(ctx, &notice.text, t, width)));
            });
        });
}

fn toast_frame(t: Tokens) -> Frame {
    Frame::new()
        .fill(t.fg)
        .corner_radius(R)
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 10,
            bottom: 10,
        })
        .shadow(Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: t.shadow,
        })
}

/// Inverted ink on the foreground fill, 14 px at weight 500 (the body size the
/// toast inherits), wrapping inside half the window like the CSS shrink-to-fit box.
fn toast_text(ctx: &egui::Context, text: &str, t: Tokens, width: f32) -> LayoutJob {
    let mut job = tokens::text(ctx, text, 14.0, Weight::Medium, t.bg, 0.0);
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: usize::MAX,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    job
}

// ---------- Shared painting ----------

/// `:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px }`.
fn focus_ring(ui: &Ui, rect: Rect, t: Tokens) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        R_SM,
        Stroke::new(2.0, t.fg),
        StrokeKind::Outside,
    );
}

fn measure(ui: &Ui, text: &str, size: f32, weight: Weight, spacing: f32) -> f32 {
    let job = tokens::text(ui.ctx(), text, size, weight, Color32::PLACEHOLDER, spacing);
    ui.painter().layout_job(job).size().x
}

/// One line of text that ends in an ellipsis instead of running under its neighbour.
fn truncated(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    weight: Weight,
    color: Color32,
    spacing: f32,
    width: f32,
) -> LayoutJob {
    let mut job = tokens::text(ctx, text, size, weight, color, spacing);
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use eframe::egui::accesskit::{Role, Toggled};
    use eframe::egui::{self, CornerRadius, vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;
    use crate::app::LogView;
    use crate::state::{AppState, Level, Notice};
    use crate::ui::test_support;

    struct Screen {
        state: AppState,
        logs: LogView,
    }

    fn harness(state: AppState, dark: bool) -> Harness<'static, Screen> {
        harness_at(state, dark, None)
    }

    /// The same surface, at 60 fps and with transitions on, for motion tests.
    fn harness_at(
        state: AppState,
        dark: bool,
        step: Option<f32>,
    ) -> Harness<'static, Screen> {
        let mut builder = Harness::builder().with_size(vec2(400.0, 640.0));
        if let Some(step) = step {
            builder = builder.with_step_dt(step);
        }
        let harness = builder.build_ui_state(
            move |ui, screen: &mut Screen| {
                let t = Tokens::new(dark);
                show(ui, &mut screen.state, t);
                if screen.state.activity_open {
                    activity(ui, &mut screen.logs, t);
                }
                toast(ui.ctx(), &screen.state, t);
            },
            Screen {
                state,
                logs: LogView::new(forger_core::logging::init()),
            },
        );
        crate::theme::apply(&harness.ctx);
        harness
    }

    #[test]
    fn list_status_reads_up_to_date_with_dot() {
        assert_eq!(ListStatus::Ok.label(), "Game list up to date");
        assert_eq!(ListStatus::Ok.dot(), Dot::Ink);
        assert_eq!(ListStatus::Checking.dot(), Dot::Ink);
        assert_eq!(ListStatus::Error.dot(), Dot::Ring);
        for dark in [false, true] {
            let mut h = harness(test_support::catalog_state(), dark);
            h.run_steps(2);
            h.get_by_role_and_label(Role::Button, "Game list up to date");
        }
        let mut checking = test_support::catalog_state();
        checking.loading = true;
        let mut h = harness(checking, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Checking Discord for new games…");
        let mut failed = test_support::catalog_state();
        failed.catalog_error = Some("Discord answered 500".into());
        let mut h = harness(failed, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Couldn’t reach Discord · Try again");
    }

    #[test]
    fn update_notice_is_a_dot_button() {
        let mut state = test_support::catalog_state();
        state.update_available = Some("0.2.0".into());
        let mut h = harness(state, true);
        h.run_steps(2);
        let trigger = h
            .get_by_role_and_label(Role::Button, "Update available")
            .rect();
        assert!((trigger.height() - 24.0).abs() < 0.01, "{trigger:?}");
        h.get_by_role_and_label(Role::Button, "Update available")
            .focus();
        h.run_steps(2);
        let captions: Vec<egui::Rect> = h
            .query_all_by_label("View update details")
            .map(|node| node.rect())
            .collect();
        assert_eq!(captions.len(), 1, "the caption names the update card");
        assert!(
            captions[0].bottom() <= trigger.top(),
            "the caption {} is not above the control {trigger:?}",
            captions[0]
        );
        h.get_by_role_and_label(Role::Button, "Update available")
            .click();
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, "Later");
        let install = h
            .get_by_role_and_label(Role::Button, "Install update")
            .rect();
        // The card is a real layer, not a picture: its buttons take the click.
        assert!(
            install.width() < 296.0,
            "the card's action row is inside the card: {install:?}"
        );
        h.get_by_role_and_label(Role::Button, "Later").click();
        h.run_steps(3);
        assert!(
            h.state().state.update_available.is_none(),
            "Later postpones the notice"
        );
        assert!(
            h.query_by_role_and_label(Role::Button, "Install update")
                .is_none(),
            "the card closes with it"
        );
    }

    #[test]
    fn activity_toggle_is_pressed_while_open() {
        let mut h = harness(test_support::catalog_state(), true);
        h.run_steps(2);
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Activity")
                .accesskit_node()
                .toggled(),
            Some(Toggled::False)
        );
        h.get_by_role_and_label(Role::Button, "Activity").click();
        h.run_steps(2);
        assert!(h.state().state.activity_open);
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Activity")
                .accesskit_node()
                .toggled(),
            Some(Toggled::True)
        );
        // The click hid the caption (`pointerdown` → `hideCaption`); it comes back
        // once the pointer leaves and hovers the button again for 400 ms.
        let button = h.get_by_role_and_label(Role::Button, "Activity").rect();
        h.hover_at(egui::pos2(button.left() - 120.0, button.top() - 200.0));
        h.run_steps(1);
        h.hover_at(button.center());
        h.run_steps(4);
        h.get_by_label("Hide activity");
    }

    #[test]
    fn log_lines_are_time_then_message() {
        let t = Tokens::new(true);
        assert_eq!(
            split_line("[09:17:54] Loaded 10,469 games from Discord"),
            (Some("09:17:54"), "Loaded 10,469 games from Discord")
        );
        // A wrapped continuation of a multi-line log entry keeps its own text.
        let path = "C:\\Program Files\\Game\\game.exe";
        assert_eq!(split_line(path), (None, path));
        assert_eq!(
            split_line("[oops] not a stamp"),
            (None, "[oops] not a stamp")
        );

        let job = line_job(Some("09:17:54"), "Loaded 10,469 games", t, 240.0);
        assert_eq!(job.sections.len(), 2);
        assert_eq!(job.sections[0].format.color, t.fg);
        assert_eq!(job.sections[0].format.font_id, tokens::mono(12.0));
        assert_eq!(job.sections[0].format.line_height, Some(20.4));
        assert_eq!(job.sections[0].leading_space, 0.0);
        assert_eq!(job.sections[1].leading_space, 8.0);
        assert_eq!(job.sections[1].format.color, t.text);
        assert_eq!(job.sections[1].format.font_id, tokens::mono(12.0));
        assert!(!job.wrap.break_anywhere, "words stay whole when they wrap");

        // The panel shows the ring's newest entry as one row.
        forger_core::logging::init();
        log::info!("Selected 100 Asian Cats");
        let mut state = test_support::catalog_state();
        state.activity_open = true;
        let mut h = harness(state, true);
        h.run_steps(3);
        h.query_by_label_contains("Selected 100 Asian Cats")
            .expect("the log line is one row");
    }

    #[test]
    fn warnings_stay_visible_after_the_info_toast_life() {
        for (level, visible) in [(Level::Info, false), (Level::Warn, true), (Level::Error, true)] {
            let mut state = test_support::catalog_state();
            state.notice = Some(Notice {
                level,
                text: "Could not start the game.".into(),
                at: Instant::now() - Duration::from_secs(5),
            });
            let mut h = harness(state, true);
            h.run_steps(2);
            assert_eq!(
                h.query_by_label("Could not start the game.").is_some(),
                visible,
                "{level:?} notice after 5 s"
            );
        }
    }

    #[test]
    fn long_toast_wraps_inside_half_the_window() {
        let text = "10 Minutes Till Dawn is now showing on Discord";
        let mut state = test_support::catalog_state();
        state.notice = Some(Notice {
            level: Level::Info,
            text: text.into(),
            at: Instant::now() - Duration::from_millis(400),
        });
        let mut h = harness(state, true);
        h.run_steps(2);
        let rect = h.get_by_label(text).rect();
        assert!(rect.width() <= 168.5, "toast text {rect:?}");
        assert!(rect.height() > 30.0, "two lines, got {rect:?}");
        assert!((rect.center().x - 200.0).abs() < 1.0, "centred, got {rect:?}");
    }

    #[test]
    fn toast_uses_inverted_colours() {
        let t = Tokens::new(true);
        let frame = toast_frame(t);
        assert_eq!(frame.fill, t.fg);
        assert_eq!(
            frame.inner_margin,
            Margin {
                left: 16,
                right: 16,
                top: 10,
                bottom: 10
            }
        );
        assert_eq!(frame.corner_radius, CornerRadius::same(R));

        let mut state = test_support::catalog_state();
        state.notice = Some(Notice {
            level: Level::Info,
            text: "Spoofing 100 Asian Cats.".into(),
            at: Instant::now() - Duration::from_millis(400),
        });
        let mut h = harness(state, true);
        h.run_steps(2);
        let job = toast_text(&h.ctx, "Spoofing 100 Asian Cats.", t, 168.0);
        assert_eq!(job.sections[0].format.color, t.bg);
        assert_eq!(job.sections[0].format.font_id.size, 14.0);
        assert_eq!(job.wrap.max_width, 168.0);

        let rect = h.get_by_label("Spoofing 100 Asian Cats.").rect();
        let expected = 640.0 - TOAST_BOTTOM - 10.0;
        assert!(
            (rect.bottom() - expected).abs() <= 1.0,
            "the toast bottom {} is not {expected}",
            rect.bottom()
        );
    }

    /// `.update-menu`: `opacity: 0; transform: translateY(4px) scale(.98)` at the
    /// start of the entrance, nothing at the end.
    #[test]
    fn update_menu_starts_low_and_small_below_full_opacity() {
        assert_eq!(card_transform(0.0), (0.0, 4.0, 0.98));
        assert_eq!(card_transform(1.0), (1.0, 0.0, 1.0));
        // Halfway through, every part of the transform is between the two.
        let (alpha, rise, scale) = card_transform(0.5);
        assert!(alpha > 0.0 && alpha < 1.0);
        assert!(rise > 0.0 && rise < 4.0);
        assert!(scale > 0.98 && scale < 1.0);
    }

    #[test]
    fn update_menu_opens_and_closes_over_dur_fast() {
        let mut state = test_support::catalog_state();
        state.update_available = Some("0.2.0".into());
        let mut h = harness_at(state, true, Some(1.0 / 60.0));
        h.ctx.all_styles_mut(|style| style.animation_time = 0.2);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Update available")
            .click();
        h.step();
        assert_eq!(
            card_openness(&h.ctx),
            Some(0.0),
            "the first frame the card is drawn on is the CSS start state"
        );
        h.run_steps(3);
        let mid = card_openness(&h.ctx).expect("still opening");
        assert!(mid > 0.0 && mid < 1.0, "opacity {mid} is mid-entrance");
        h.run_steps(6);
        assert_eq!(
            card_openness(&h.ctx),
            Some(1.0),
            "it settles on the resting card"
        );

        // Closing runs the same 150 ms backwards, so the card is still there mid-way.
        h.get_by_role_and_label(Role::Button, "Later").click();
        h.step();
        assert_eq!(
            card_openness(&h.ctx),
            Some(1.0),
            "the reverse starts from the resting card"
        );
        h.run_steps(3);
        let closing = card_openness(&h.ctx).expect("still closing");
        assert!(closing < 1.0, "the card is fading out: {closing}");
        h.run_steps(6);
        assert_eq!(card_openness(&h.ctx), None, "the card is gone");
        assert!(
            h.query_by_role_and_label(Role::Button, "Install update")
                .is_none(),
            "and it left the layer tree with the animation"
        );
    }

    #[test]
    fn update_menu_skips_the_transition_with_reduce_motion() {
        let mut state = test_support::catalog_state();
        state.update_available = Some("0.2.0".into());
        let mut h = harness_at(state, true, Some(1.0 / 60.0));
        // The harness default, `animation_time == 0`, is the Reduce motion path.
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Update available")
            .click();
        h.step();
        assert_eq!(
            card_openness(&h.ctx),
            Some(1.0),
            "no entrance is played"
        );
        h.step();
        assert_eq!(
            card_openness(&h.ctx),
            Some(1.0),
            "the card stays put with no curve to play"
        );
    }
}
