//! The bottom status bar (CSS `.statusbar`, L392–411), its activity panel
//! (`.activity`/`.log`, L385–389), the update card (`#updateMenu`, L437–459)
//! and the toast (`.toast`, L462–467).

use std::time::{Duration, Instant};

use eframe::egui::epaint::Shadow;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Color32, Frame, Id, Key, Layout, Margin, Modifiers, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType,
};

use super::caption;
use super::motion::{self, Leg};
use super::tokens::{self, DUR_FAST, R, R_SM, S1, S2, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::app::LogView;
use crate::state::{AppState, Level, ListState, NOTICE_FADE, NOTICE_TTL};

/// `.portrait .statusbar { min-height: 44px }` with its 1px top border inside.
const BAR: f32 = 44.0;
/// `grid-template-rows: 44px 1fr auto 32px`: the wide window's status row.
const WIDE_BAR: f32 = 32.0;
/// `.link-btn { height: 24px }`.
const CONTROL: f32 = 24.0;
/// `.icon-btn { width: 28px }`.
const ACTIVITY_W: f32 = 28.0;
/// `.status-dot::before { width: 6px }` and its 6px gap to the label.
const DOT: f32 = 6.0;
const DOT_GAP: f32 = 6.0;
/// `.link-btn { padding: 0 var(--s1) }`.
const PAD_X: f32 = 8.0;
/// `.toast { bottom: 136px }`; its life and fade are the notice's own.
const TOAST_BOTTOM: f32 = 136.0;
/// `.update-menu { width: 296px }`.
const CARD_WIDTH: f32 = 296.0;
const UPDATE_BODY: &str =
    "A newer version of Game Spoofer is ready. This one keeps working until you update.";

/// The status bar: 44 px in portrait, the 32 px grid row in a `wide` window, where
/// the controls keep the prototype's order and the reset-widths button appears.
pub fn show(ui: &mut egui::Ui, state: &mut AppState, t: Tokens, wide: bool) {
    egui::Panel::bottom("native-status")
        .exact_size(if wide { WIDE_BAR } else { BAR })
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
            let slot = |left: f32, width: f32| {
                Rect::from_min_size(egui::pos2(left, top), egui::vec2(width, CONTROL))
            };
            // `.statusbar { gap: var(--s2) }`, `.portrait .statusbar { gap: var(--s1) }`.
            let gap = if wide { S2 } else { S1 };

            let activity = slot(row.right() - ACTIVITY_W, ACTIVITY_W);
            // `#resetWidths` is `display: none` in portrait.
            let reset = wide.then(|| slot(activity.left() - gap - ACTIVITY_W, ACTIVITY_W));
            let end = reset.unwrap_or(activity).left() - gap;
            let update_width = state.update_available.as_ref().map(|_| {
                let label = measure(ui, "Update available", 12.0, Weight::Medium, 0.01);
                PAD_X + DOT + DOT_GAP + label + PAD_X
            });
            // `#conn { margin-left: -8px }`.
            let conn_left = row.left() - PAD_X;
            let (conn, update) = if wide {
                // Each control at its own width; `.spacer { flex: 1 }` takes the rest.
                let room = end - update_width.map_or(0.0, |width| width + gap) - conn_left;
                let text = status_text(state, state.list_state(), true, Instant::now());
                let wanted =
                    PAD_X + DOT + DOT_GAP + measure(ui, &text, 12.0, Weight::Regular, 0.01) + PAD_X;
                let conn = slot(conn_left, wanted.min(room).max(2.0 * PAD_X));
                (
                    conn,
                    update_width.map(|width| slot(conn.right() + gap, width)),
                )
            } else {
                // `.portrait #conn { flex: 1 1 auto }`: the status takes the free space.
                let update = update_width.map(|width| slot(end - width, width));
                let right = update.map_or(end, |rect| rect.left() - gap);
                (
                    slot(conn_left, (right - conn_left).max(2.0 * PAD_X)),
                    update,
                )
            };

            status(ui, state, conn, centre, t, wide);
            if let Some(rect) = update {
                update_notice(ui, rect, centre, t);
            }
            if let Some(rect) = reset {
                super::wide::reset_button(ui, state, rect, t);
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

/// `#conn::before`: the dot in front of the list status.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dot {
    /// `.ok`: filled in the foreground ink.
    Ink,
    /// Un-classed: the secondary ink of the markup's own state.
    Text,
    /// `.busy`: the foreground ink, pulsing.
    Pulse,
    /// `.error`: an unfilled ring, so a failure reads without colour.
    Ring,
}

/// `setListStatus` copy, and the markup's own before it first runs.
fn status_label(list: ListState) -> &'static str {
    match list {
        ListState::Connecting => "Connecting to Discord…",
        ListState::Checking => "Checking Discord for new games…",
        ListState::Error => "Couldn’t reach Discord · Try again",
        ListState::Saved => "Saved game list · Check for new games",
        ListState::Ok => "Game list up to date",
    }
}

fn dot_of(list: ListState) -> Dot {
    match list {
        ListState::Connecting => Dot::Text,
        ListState::Checking => Dot::Pulse,
        ListState::Error => Dot::Ring,
        ListState::Saved | ListState::Ok => Dot::Ink,
    }
}

/// The control's text: `listNote` or the state's copy, then in a wide window the
/// `.when` suffix, which `.portrait #conn .when { display: none }` hides.
fn status_text(state: &AppState, list: ListState, wide: bool, now: Instant) -> String {
    let label = match (&state.list_note, list) {
        (Some(note), ListState::Ok) => note.clone(),
        _ => status_label(list).to_owned(),
    };
    match state.list_checked_age(now) {
        Some(age) if wide && list == ListState::Ok => format!("{label} · checked {}", ago(age)),
        _ => label,
    }
}

/// `data-caption`: none before the first `setListStatus`, then the check time,
/// which the portrait bar only shows here.
fn status_caption(state: &AppState, list: ListState, now: Instant) -> Option<String> {
    match list {
        ListState::Connecting => None,
        ListState::Checking => Some("Checking for new games".to_owned()),
        _ => Some(match state.list_checked_age(now) {
            Some(age) => format!("Check Discord for new games · last checked {}", ago(age)),
            None => "Check Discord for new games".to_owned(),
        }),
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

fn status(ui: &mut egui::Ui, state: &mut AppState, rect: Rect, centre: f32, t: Tokens, wide: bool) {
    let now = Instant::now();
    let list = state.list_state();
    // `#conn` is `disabled` in the markup and while a check runs.
    let enabled = !matches!(list, ListState::Connecting | ListState::Checking);
    let text = status_text(state, list, wide, now);
    let response = ui.interact(
        rect,
        Id::new("status-list"),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &text));
    // `#conn:disabled` keeps the bar transparent: a download has nothing to press.
    if enabled {
        link_hover(ui, &response, t);
    }
    ring_if_focused(ui, &response, t);
    // `#conn { color: var(--text) }` outranks `.link-btn:hover { color: var(--fg) }`.
    let ink = t.text;

    let dot_centre = egui::pos2(rect.left() + PAD_X + DOT / 2.0, centre);
    match dot_of(list) {
        Dot::Ink => ui.painter().circle_filled(dot_centre, DOT / 2.0, t.fg),
        Dot::Text => ui.painter().circle_filled(dot_centre, DOT / 2.0, t.text),
        Dot::Pulse => {
            let alpha = busy_alpha(ui, true);
            ui.painter()
                .circle_filled(dot_centre, DOT / 2.0, t.fg.gamma_multiply(alpha))
        }
        Dot::Ring => {
            ui.painter()
                .circle_stroke(dot_centre, DOT / 2.0 - 0.75, Stroke::new(1.5, t.fg))
        }
    };
    if list != ListState::Checking {
        busy_alpha(ui, false);
    }

    let left = rect.left() + PAD_X + DOT + DOT_GAP;
    let width = rect.right() - PAD_X - left;
    if width > 4.0 {
        let job = truncated(ui.ctx(), &text, 12.0, Weight::Regular, ink, 0.01, width);
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            egui::pos2(left, centre - galley.size().y / 2.0),
            galley,
            ink,
        );
    }

    // A disabled `<button>` takes no hover or focus, so it never shows its caption.
    if enabled && let Some(caption) = status_caption(state, list, now) {
        caption::attach(&response, &caption);
    }
    if list == ListState::Ok && wide {
        // `setInterval(… setListStatus('ok'), 30000)`: the "checked … ago" keeps up.
        ui.ctx().request_repaint_after(Duration::from_secs(30));
    }
    if response.clicked() {
        state.retry_catalog();
    }
}

/// `#conn.busy::before { animation: pulse 1s ease-in-out infinite }`: the dot's
/// opacity `seconds` after the check started (1 → .5 → 1).
fn busy_dot_alpha(seconds: f64) -> f32 {
    motion::pulse_at(seconds, 1.0)
}

/// The busy dot's opacity this frame, its loop restarted with each check; reduce
/// motion and a window in the background hold it steady.
fn busy_alpha(ui: &egui::Ui, busy: bool) -> f32 {
    let id = Id::new("status-busy-since");
    if !busy {
        ui.ctx().data_mut(|d| d.remove::<f64>(id));
        return 1.0;
    }
    let now = ui.input(|i| i.time);
    let since = ui
        .ctx()
        .data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    if !motion::ambient(ui) {
        return 1.0;
    }
    ui.ctx().request_repaint_after(motion::AMBIENT_FRAME);
    busy_dot_alpha(now - since)
}

// ---------- Update notice and its card ----------

fn update_notice(ui: &mut egui::Ui, rect: Rect, centre: f32, t: Tokens) {
    let open = card_open(ui.ctx());
    let response = ui.interact(rect, update_trigger_id(), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Update available"));
    // `.update-trigger[aria-expanded="true"] { background: var(--muted) }`.
    if open {
        ui.painter().rect_filled(rect, R_SM, t.muted);
    }
    link_hover(ui, &response, t);
    ring_if_focused(ui, &response, t);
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
        if open {
            close_card(ui.ctx());
        } else {
            set_card_open(ui.ctx(), true);
            // The `toggle` handler focuses Install once the card is up.
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new("native-update-focus"), true));
        }
    } else if open {
        // Keep the trigger rect fresh for the card placed above it.
        ui.ctx().data_mut(|d| d.insert_temp(update_id(), rect));
    }
}

fn update_card(ui: &mut egui::Ui, state: &mut AppState, trigger: Rect, t: Tokens, openness: f32) {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        close_card(&ctx);
        return;
    }
    // Light dismiss: a click anywhere outside the card closes it. The backdrop
    // covers the trigger too, so a click on it lands here and toggles the card
    // closed (`open ? hidePopover() : showPopover()`).
    let backdrop = egui::Area::new(Id::new("native-update-backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .constrain(false)
        .show(&ctx, |ui| {
            ui.allocate_exact_size(screen.size(), Sense::click()).1
        });
    if backdrop.inner.clicked() {
        close_card(&ctx);
        return;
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
    let transform =
        egui::emath::TSTransform::new(corner * (1.0 - scale) + egui::vec2(0.0, rise), scale);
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
                let [near, far] = card_shadows(t);
                // The near shadow goes under the frame, so its slot is taken first.
                let near_slot = ui.painter().add(egui::Shape::Noop);
                let card = Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, t.border))
                    .corner_radius(R)
                    .inner_margin(Margin::same(16))
                    .shadow(far)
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
                            install = card_button(ui, CARD_INSTALL, true, t).clicked();
                            later = card_button(ui, CARD_LATER, false, t).clicked();
                        });
                    });
                ui.painter()
                    .set(near_slot, near.as_shape(card.response.rect, R));
            });
        });
    let focus_install = ctx.data_mut(|d| d.remove_temp::<bool>(Id::new("native-update-focus")));
    if focus_install == Some(true) {
        ctx.memory_mut(|memory| memory.request_focus(card_button_id(CARD_INSTALL)));
    }
    if install {
        ctx.open_url(egui::OpenUrl::new_tab(forger_core::config::RELEASES_URL));
        log::info!("Opened the release page for the update.");
        close_card(&ctx);
    }
    if later {
        // `dismissUpdate`: Later hides the notice until the next launch.
        state.update_available = None;
        log::info!("Update postponed until next launch.");
        close_card(&ctx);
    }
}

const CARD_INSTALL: &str = "Install update";
const CARD_LATER: &str = "Later";

/// `box-shadow: 0 1px 2px var(--shadow), 0 12px 32px var(--shadow)`.
fn card_shadows(t: Tokens) -> [Shadow; 2] {
    let shadow = |y: i8, blur: u8| Shadow {
        offset: [0, y],
        blur,
        spread: 0,
        color: t.shadow,
    };
    [shadow(1, 2), shadow(12, 32)]
}

fn card_button_id(label: &str) -> Id {
    Id::new(("update-card", label))
}

fn update_trigger_id() -> Id {
    Id::new("status-update")
}

/// Closes the card; when the focus was in it (or nowhere), it goes back to the
/// trigger, as the `toggle` handler does.
fn close_card(ctx: &egui::Context) {
    let focused = ctx.memory(|memory| memory.focused());
    let inside = focused.is_none_or(|id| {
        [CARD_INSTALL, CARD_LATER]
            .iter()
            .any(|label| card_button_id(label) == id)
    });
    set_card_open(ctx, false);
    if inside {
        ctx.memory_mut(|memory| memory.request_focus(update_trigger_id()));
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
    // `.statusbar { letter-spacing: 0.01em }` is inherited by the card.
    let mut job = tokens::text(ctx, text, size, weight, color, 0.01);
    for section in &mut job.sections {
        section.format.line_height = Some(line_height);
    }
    job
}

fn card_button(ui: &mut egui::Ui, label: &str, primary: bool, t: Tokens) -> Response {
    let width = measure(ui, label, 13.0, Weight::SemiBold, 0.02) + 24.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::hover());
    let response = ui.interact(rect, card_button_id(label), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let hovered = response.hovered();
    // `.btn { transition: background .12s, transform .08s }` and
    // `:active { transform: translateY(1px) }`; the border colour snaps.
    let animate = ui.style().animation_time > 0.0;
    let id = card_button_id(label);
    let lit =
        ui.ctx()
            .animate_bool_with_time(id.with("fill"), hovered, if animate { 0.12 } else { 0.0 });
    let down = ui.ctx().animate_bool_with_time(
        id.with("press"),
        response.is_pointer_button_down_on(),
        if animate { 0.08 } else { 0.0 },
    );
    let rect = rect.translate(egui::vec2(0.0, down));
    let (rest, hover) = if primary {
        (tokens::PRIMARY, tokens::PRIMARY_HOVER)
    } else {
        (t.surface, t.muted)
    };
    let fill = if lit <= 0.0 {
        rest
    } else if lit >= 1.0 {
        hover
    } else {
        rest.lerp_to_gamma(hover, lit)
    };
    let (ink, stroke) = if primary {
        (tokens::ON_PRIMARY, Stroke::NONE)
    } else {
        (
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
    ring_if_focused(ui, &response, t);
    response
}

fn update_id() -> Id {
    Id::new("native-update-trigger")
}

pub(crate) fn card_open(ctx: &egui::Context) -> bool {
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
    if open {
        ui.painter().rect_filled(rect, R_SM, t.muted);
    }
    link_hover(ui, &response, t);
    ring_if_focused(ui, &response, t);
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

fn log_track_id() -> Id {
    Id::new("native-log-progress")
}

/// The panel's opening: whether it is meant to be open, and its height leg.
#[derive(Clone, Copy)]
struct LogTrack {
    open: bool,
    leg: Leg,
}

/// `.activity.open { height: 168px }`; `.portrait .activity.open { height:
/// min(100px, 15dvh) }`.
fn activity_height(window_height: f32, wide: bool) -> f32 {
    if wide {
        168.0
    } else {
        (window_height * 0.15).min(100.0)
    }
}

/// The activity panel: called every frame, it grows and collapses with `.activity {
/// transition: height .2s ease }` and is gone once closed.
pub fn activity(ui: &mut egui::Ui, open: bool, logs: &mut LogView, t: Tokens, wide: bool) {
    let full = activity_height(ui.ctx().content_rect().height(), wide);
    let height = full * log_progress(ui.ctx(), open);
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
            let bar = super::list::AutoScrollbar::begin(ui, t, Id::new("native-log-scrollbar"));
            let scroll = egui::ScrollArea::vertical()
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
            bar.end(
                ui,
                scroll.state.offset.y,
                row,
                scroll.content_size.y > scroll.inner_rect.height(),
            );
        });
}

/// The panel's eased height fraction this frame, retargeted when `open` changes; an
/// interrupted leg restarts from the height on screen.
fn log_progress(ctx: &egui::Context, open: bool) -> f32 {
    let now = ctx.input(|i| i.time);
    let animate = ctx.global_style().animation_time > 0.0;
    let target = f32::from(u8::from(open));
    let (value, running) = ctx.data_mut(|d| {
        let track = d.get_temp_mut_or_insert_with(log_track_id(), || LogTrack {
            open,
            leg: Leg::still(target),
        });
        if track.open != open {
            track.open = open;
            track.leg = if animate {
                Leg::start(track.leg.value(now), target, tokens::DUR, tokens::ease, now)
            } else {
                Leg::still(target)
            };
        }
        (track.leg.value(now), track.leg.running(now))
    });
    if running {
        ctx.request_repaint();
    }
    value
}

/// The activity panel's height fraction now, 0 closed to 1 open.
#[cfg(test)]
fn log_openness(ctx: &egui::Context) -> f32 {
    let now = ctx.input(|i| i.time);
    ctx.data(|d| d.get_temp::<LogTrack>(log_track_id()))
        .map_or(0.0, |track| track.leg.value(now))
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

/// The pill last drawn: the notice it showed, when it faded in, and whether it
/// stays until it is replaced (a warning or an error).
#[derive(Clone, Copy, Debug)]
struct ToastSeen {
    at: Instant,
    entered: Instant,
    sticky: bool,
}

/// When the pill on screen faded in. `toast()` only swaps the text of a pill that
/// is still up and re-arms its timer, so a replacement keeps that entrance.
fn entered_at(previous: Option<ToastSeen>, at: Instant, now: Instant) -> Instant {
    match previous {
        Some(seen) if seen.at == at || seen.sticky || now < seen.at + NOTICE_TTL + NOTICE_FADE => {
            seen.entered
        }
        _ => at,
    }
}

/// `.toast { transform: translate(-50%, 8px); opacity: 0; transition: .18s }`: the
/// opacity and the 8 px slide `entered` seconds after the pill appeared and `life`
/// seconds into its notice, on the CSS `ease` curve both ways.
fn toast_style(entered: f32, life: f32) -> (f32, f32) {
    let fade = NOTICE_FADE.as_secs_f32();
    let shown = tokens::ease((entered / fade).clamp(0.0, 1.0));
    let leaving = tokens::ease(((life - NOTICE_TTL.as_secs_f32()) / fade).clamp(0.0, 1.0));
    let k = shown.min(1.0 - leaving);
    (k, 8.0 * (1.0 - k))
}

pub fn toast(ctx: &egui::Context, state: &AppState, t: Tokens) {
    let seen_id = Id::new("native-toast-seen");
    let Some(notice) = state.notice.as_ref() else {
        ctx.data_mut(|d| d.remove::<ToastSeen>(seen_id));
        return;
    };
    let now = Instant::now();
    // Only Info notices are transient; a warning or error stays until it is replaced,
    // so a failure is never visible for just the 2.2 s toast life.
    let sticky = notice.level != Level::Info;
    let previous = ctx.data(|d| d.get_temp::<ToastSeen>(seen_id));
    let entered = entered_at(previous, notice.at, now);
    ctx.data_mut(|d| {
        d.insert_temp(
            seen_id,
            ToastSeen {
                at: notice.at,
                entered,
                sticky,
            },
        )
    });
    let ttl = NOTICE_TTL.as_secs_f32();
    let fade = NOTICE_FADE.as_secs_f32();
    let life = if sticky {
        0.0
    } else {
        now.saturating_duration_since(notice.at).as_secs_f32()
    };
    let shown = now.saturating_duration_since(entered).as_secs_f32();
    let animate = ctx.global_style().animation_time > 0.0;
    if life > ttl + fade || (!animate && life > ttl) {
        return;
    }
    let (alpha, rise) = if animate {
        toast_style(shown, life)
    } else {
        (1.0, 0.0)
    };
    if animate && (shown < fade || life > ttl) {
        ctx.request_repaint();
    } else if !sticky {
        // Nothing moves until the life is up.
        ctx.request_repaint_after(Duration::from_secs_f32(ttl - life + 0.001));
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
                let label = ui.add(egui::Label::new(toast_text(ctx, &notice.text, t, width)));
                // `#toast { role: status }`: a polite live region, named by its text.
                ctx.accesskit_node_builder(label.id, |node| {
                    node.set_role(egui::accesskit::Role::Status);
                    node.set_live(egui::accesskit::Live::Polite);
                    node.set_label(notice.text.clone());
                });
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
    // `body { line-height: 1.5 }`: 21 px lines.
    for section in &mut job.sections {
        section.format.line_height = Some(21.0);
    }
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: usize::MAX,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    job
}

// ---------- Shared painting ----------

/// `:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px }`, for
/// keyboard focus only.
fn ring_if_focused(ui: &Ui, response: &Response, t: Tokens) {
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            R_SM,
            Stroke::new(2.0, t.fg),
            StrokeKind::Outside,
        );
    }
}

/// `.link-btn:hover { background: var(--muted) }` and its `cursor: pointer`.
fn link_hover(ui: &Ui, response: &Response, t: Tokens) {
    if response.hovered() {
        ui.painter().rect_filled(response.rect, R_SM, t.muted);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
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
    use crate::state::{
        AppDirs, AppState, Level, ListState, NOTICE_FADE, NOTICE_TTL, Notice, StartupMsg,
    };
    use crate::ui::test_support;
    use forger_core::cache::{CatalogSource, LoadedCatalog};

    struct Screen {
        state: AppState,
        logs: LogView,
    }

    fn harness(state: AppState, dark: bool) -> Harness<'static, Screen> {
        harness_at(state, dark, None)
    }

    /// The same surface, at 60 fps and with transitions on, for motion tests.
    fn harness_at(state: AppState, dark: bool, step: Option<f32>) -> Harness<'static, Screen> {
        sized(state, dark, step, vec2(400.0, 640.0))
    }

    fn wide_harness(state: AppState) -> Harness<'static, Screen> {
        sized(state, true, None, vec2(1280.0, 800.0))
    }

    fn sized(
        state: AppState,
        dark: bool,
        step: Option<f32>,
        size: egui::Vec2,
    ) -> Harness<'static, Screen> {
        let mut builder = Harness::builder().with_size(size);
        if let Some(step) = step {
            builder = builder.with_step_dt(step);
        }
        let wide = crate::ui::wide::is_wide(size.x);
        let harness = builder.build_ui_state(
            move |ui, screen: &mut Screen| {
                let t = Tokens::new(dark);
                show(ui, &mut screen.state, t, wide);
                activity(ui, screen.state.activity_open, &mut screen.logs, t, wide);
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

    /// kittest's outer margin round the root `Ui`.
    const M: f32 = 8.0;

    /// A list checked against Discord `minutes` ago.
    fn checked(minutes: u64) -> AppState {
        let mut state = test_support::catalog_state();
        state.source = Some(CatalogSource::Downloaded);
        state.source_at = Some(Instant::now() - Duration::from_secs(minutes * 60));
        state
    }

    fn painted_colour(h: &Harness<'static, Screen>, text: &str) -> Color32 {
        h.output()
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    Some(shape.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text:?} is painted"))
    }

    // ---------- Audit 05: the game-list control ----------

    #[test]
    fn startup_reads_connecting_with_text_dot() {
        // The markup's own copy, un-classed (a `--text` dot) and disabled, until the
        // first `setListStatus`; only a check the user asked for pulses.
        let state = AppState::new(AppDirs::default(), None, None);
        assert_eq!(state.list_state(), ListState::Connecting);
        assert_eq!(
            status_label(ListState::Connecting),
            "Connecting to Discord…"
        );
        assert_eq!(dot_of(ListState::Connecting), Dot::Text);
        let mut h = harness(state, true);
        h.run_steps(2);
        let node = h.get_by_role_and_label(Role::Button, "Connecting to Discord…");
        assert!(node.accesskit_node().is_disabled());

        let mut manual = test_support::catalog_state();
        manual.retry_catalog();
        assert_eq!(manual.list_state(), ListState::Checking);
        assert_eq!(dot_of(ListState::Checking), Dot::Pulse);
        assert_eq!(
            status_label(ListState::Checking),
            "Checking Discord for new games…"
        );
    }

    #[test]
    fn saved_list_state_is_reachable() {
        // `!lastChecked`: the saved list, with the `ok` class's `--fg` dot.
        let state = test_support::catalog_state();
        assert_eq!(state.list_state(), ListState::Saved);
        assert_eq!(dot_of(ListState::Saved), Dot::Ink);
        let mut h = harness(state, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Saved game list · Check for new games");

        // A startup that could not reach Discord keeps the saved list the same way;
        // a check the user asked for that fails reads as the error.
        let offline = || {
            StartupMsg::Catalog(Ok(LoadedCatalog {
                catalog: test_support::sample_games(),
                source: CatalogSource::Offline {
                    error: "host not found".to_owned(),
                },
                cache_age: Some(Duration::from_secs(300)),
            }))
        };
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.handle(offline());
        assert_eq!(state.list_state(), ListState::Saved);
        state.retry_catalog();
        state.handle(offline());
        assert_eq!(state.list_state(), ListState::Error);
    }

    #[test]
    fn wide_label_shows_checked_ago() {
        // `<span class="when">· checked …</span>`, hidden by `.portrait #conn .when`.
        let mut h = wide_harness(checked(3));
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Game list up to date · checked 3 min ago");
        let mut p = harness(checked(3), true);
        p.run_steps(2);
        p.get_by_role_and_label(Role::Button, "Game list up to date")
            .focus();
        p.run_steps(2);
        p.get_by_label("Check Discord for new games · last checked 3 min ago");
    }

    #[test]
    fn new_games_state_renders() {
        let mut state = test_support::catalog_state();
        state.retry_catalog();
        let mut games = test_support::sample_games().games().to_vec();
        for n in 0..2 {
            let mut game = games[0].clone();
            game.id = format!("new-{n}");
            game.name = format!("New {n}");
            games.push(game);
        }
        state.handle(StartupMsg::Catalog(Ok(LoadedCatalog {
            catalog: forger_core::catalog::Catalog::from_games(games),
            source: CatalogSource::Downloaded,
            cache_age: None,
        })));
        assert_eq!(state.list_note.as_deref(), Some("2 new games added"));
        let mut h = harness(state, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "2 new games added");
    }

    #[test]
    fn status_hover_keeps_text_ink_and_shows_a_hand() {
        // `#conn { color: var(--text) }` outranks `.link-btn:hover`; `cursor: pointer`.
        let t = Tokens::new(true);
        let mut h = harness(checked(0), true);
        h.run_steps(2);
        let conn = h
            .get_by_role_and_label(Role::Button, "Game list up to date")
            .rect();
        h.hover_at(conn.center());
        h.run_steps(2);
        assert_eq!(painted_colour(&h, "Game list up to date"), t.text);
        assert_eq!(
            h.output().platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );
    }

    #[test]
    fn checking_dot_fades_by_opacity_from_its_start() {
        // `#conn.busy::before { animation: pulse 1s ease-in-out infinite }`.
        assert_eq!(busy_dot_alpha(0.0), 1.0);
        assert!((busy_dot_alpha(0.5) - 0.5).abs() < 1e-4);
        assert_eq!(busy_dot_alpha(1.0), 1.0);
    }

    // ---------- Audit 06 and A18#3: layout, activity and the update card ----------

    #[test]
    fn wide_status_bar_is_32px_portrait_44() {
        let mut wide = wide_harness(checked(3));
        wide.run_steps(2);
        let conn = wide
            .get_by_role_and_label(Role::Button, "Game list up to date · checked 3 min ago")
            .rect();
        // kittest insets the root `Ui` by 8 px on every side.
        assert!(
            (conn.center().y - (800.0 - M - 16.0)).abs() < 1.0,
            "{conn:?}"
        );
        let mut portrait = harness(checked(3), true);
        portrait.run_steps(2);
        let conn = portrait
            .get_by_role_and_label(Role::Button, "Game list up to date")
            .rect();
        assert!(
            (conn.center().y - (640.0 - M - 22.0)).abs() < 1.0,
            "{conn:?}"
        );
    }

    #[test]
    fn wide_activity_log_is_168px() {
        assert_eq!(activity_height(800.0, true), 168.0);
        assert_eq!(activity_height(640.0, false), 96.0);
        assert_eq!(activity_height(900.0, false), 100.0);
        let mut state = checked(0);
        state.activity_open = true;
        let mut h = wide_harness(state);
        h.run_steps(3);
        let t = Tokens::new(true);
        let top = 800.0 - M - 32.0 - 168.0;
        assert!(
            h.output().shapes.iter().any(|clipped| matches!(
                &clipped.shape,
                egui::Shape::Rect(rect) if rect.fill == t.border
                    && (rect.rect.top() - top).abs() < 0.5
                    && rect.rect.width() > 1000.0
            )),
            "the activity border sits 168 px above the 32 px bar"
        );
    }

    #[test]
    fn activity_opens_and_closes_200ms_ease() {
        // `.activity { transition: height .2s ease }`: CSS `ease`, both ways.
        assert!((tokens::ease(0.5) - 0.8024).abs() < 0.01);
        let mut h = harness_at(checked(0), true, Some(1.0 / 60.0));
        h.ctx.all_styles_mut(|style| style.animation_time = 0.2);
        h.run_steps(2);
        h.state_mut().state.activity_open = true;
        h.run_steps(6);
        let mid = log_openness(&h.ctx);
        assert!(mid > 0.0 && mid < 1.0, "opening: {mid}");
        h.run_steps(10);
        assert_eq!(log_openness(&h.ctx), 1.0);
        h.state_mut().state.activity_open = false;
        h.run_steps(6);
        let closing = log_openness(&h.ctx);
        assert!(
            closing > 0.0 && closing < 1.0,
            "collapses, no snap: {closing}"
        );
        h.run_steps(10);
        assert_eq!(log_openness(&h.ctx), 0.0);
    }

    #[test]
    fn wide_update_notice_follows_status_text() {
        // `#conn`, `.update`, `.spacer { flex: 1 }`, reset, activity; `gap: var(--s2)`.
        let mut state = checked(3);
        state.update_available = Some("0.2.0".into());
        let mut h = wide_harness(state);
        h.run_steps(2);
        let conn = h
            .get_by_role_and_label(Role::Button, "Game list up to date · checked 3 min ago")
            .rect();
        let update = h
            .get_by_role_and_label(Role::Button, "Update available")
            .rect();
        let reset = h
            .get_by_role_and_label(Role::Button, "Reset panel widths")
            .rect();
        let activity = h.get_by_role_and_label(Role::Button, "Activity").rect();
        assert!((conn.left() - (M + 16.0 - 8.0)).abs() < 0.5, "{conn:?}");
        assert!(
            (update.left() - (conn.right() + 16.0)).abs() < 0.5,
            "{update:?}"
        );
        assert!(
            (activity.right() - (1280.0 - M - 8.0)).abs() < 0.5,
            "{activity:?}"
        );
        assert!(
            (activity.left() - 16.0 - reset.right()).abs() < 0.5,
            "{reset:?}"
        );
        assert!(
            reset.left() > update.right() + 16.0,
            "the spacer takes the rest"
        );
    }

    #[test]
    fn update_card_has_two_shadows() {
        // `box-shadow: 0 1px 2px var(--shadow), 0 12px 32px var(--shadow)`.
        let t = Tokens::new(true);
        let [near, far] = card_shadows(t);
        assert_eq!((near.offset, near.blur), ([0, 1], 2));
        assert_eq!((far.offset, far.blur), ([0, 12], 32));
        assert_eq!((near.color, far.color), (t.shadow, t.shadow));
    }

    #[test]
    fn update_card_moves_and_returns_focus() {
        // The `toggle` handler: Install takes focus on open, the trigger gets it back.
        let mut state = checked(0);
        state.update_available = Some("0.2.0".into());
        let mut h = harness(state, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Update available")
            .click();
        h.run_steps(3);
        assert!(
            h.get_by_role_and_label(Role::Button, "Install update")
                .is_focused()
        );
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(
            h.get_by_role_and_label(Role::Button, "Update available")
                .is_focused()
        );
    }

    // ---------- Audit 07: the toast ----------

    #[test]
    fn toast_lines_are_21px() {
        // `.toast` inherits `body { font: 400 14px/1.5 }`.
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
        assert!(
            (rect.height() - 42.0).abs() <= 1.0,
            "two 21 px lines: {rect:?}"
        );
    }

    #[test]
    fn info_toast_fades_out_before_it_is_cleared() {
        let mut state = test_support::catalog_state();
        let at = Instant::now();
        state.notice = Some(Notice {
            level: Level::Info,
            text: "Panel widths reset".into(),
            at,
        });
        state.tick(at + NOTICE_TTL + Duration::from_millis(100));
        assert!(state.notice.is_some(), "kept for the 180 ms fade-out");
        state.tick(at + NOTICE_TTL + NOTICE_FADE + Duration::from_millis(1));
        assert!(state.notice.is_none());

        // `transition: .18s` (CSS `ease`) on opacity and the 8 px slide, both ways.
        assert_eq!(toast_style(0.0, 0.0), (0.0, 8.0));
        assert_eq!(toast_style(1.0, 1.0), (1.0, 0.0));
        let (alpha, rise) = toast_style(1.0, 2.2 + 0.09);
        assert!(
            alpha > 0.0 && alpha < 1.0 && rise > 0.0 && rise < 8.0,
            "{alpha} {rise}"
        );
    }

    #[test]
    fn a_replaced_toast_keeps_its_entrance() {
        // `toast()` swaps the text of a pill already up and re-arms its timer.
        let now = Instant::now();
        let first = ToastSeen {
            at: now - Duration::from_secs(1),
            entered: now - Duration::from_secs(1),
            sticky: false,
        };
        assert_eq!(entered_at(Some(first), now, now), first.entered);
        let gone = ToastSeen {
            at: now - Duration::from_secs(5),
            ..first
        };
        assert_eq!(entered_at(Some(gone), now, now), now, "a new pill enters");
        assert_eq!(entered_at(None, now, now), now);
    }

    #[test]
    fn toast_is_a_polite_status_region() {
        // `<div class="toast" id="toast" role="status">`.
        let mut state = test_support::catalog_state();
        state.notice = Some(Notice {
            level: Level::Info,
            text: "Panel widths reset".into(),
            at: Instant::now(),
        });
        let mut h = harness(state, true);
        h.run_steps(2);
        let node = h.get_by_label("Panel widths reset");
        assert_eq!(node.accesskit_node().role(), Role::Status);
        assert_eq!(
            node.accesskit_node().live(),
            eframe::egui::accesskit::Live::Polite
        );
    }

    #[test]
    fn list_status_reads_up_to_date_with_dot() {
        assert_eq!(status_label(ListState::Ok), "Game list up to date");
        assert_eq!(dot_of(ListState::Ok), Dot::Ink);
        assert_eq!(dot_of(ListState::Error), Dot::Ring);
        for dark in [false, true] {
            let mut h = harness(checked(0), dark);
            h.run_steps(2);
            h.get_by_role_and_label(Role::Button, "Game list up to date");
        }
        let mut checking = test_support::catalog_state();
        checking.retry_catalog();
        let mut h = harness(checking, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Checking Discord for new games…");
        let mut failed = test_support::catalog_state();
        failed.catalog_error = Some("Discord answered 500".into());
        let mut h = harness(failed, true);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Couldn’t reach Discord · Try again");
    }

    /// A real pointer press and release: the card's backdrop only sees those.
    fn mouse_click(h: &mut Harness<'static, Screen>, pos: egui::Pos2) {
        h.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.run_steps(3);
    }

    #[test]
    fn clicking_the_update_trigger_again_closes_the_card() {
        // `updTrigger.onclick = () => open ? hidePopover() : showPopover()`.
        let mut state = test_support::catalog_state();
        state.update_available = Some("0.2.0".into());
        let mut h = harness(state, true);
        h.run_steps(2);
        let trigger = h
            .get_by_role_and_label(Role::Button, "Update available")
            .rect();
        mouse_click(&mut h, trigger.center());
        assert!(card_open(&h.ctx), "the first click opens the card");
        mouse_click(&mut h, trigger.center());
        assert!(!card_open(&h.ctx), "the second click closes it");
    }

    #[test]
    fn checking_shows_no_caption_while_disabled() {
        // `#conn` is `disabled` while a check runs: no hover, so no caption.
        let mut state = checked(0);
        state.loading = true;
        state.manual_check = true;
        assert_eq!(state.list_state(), ListState::Checking);
        let mut h = harness(state, true);
        h.run_steps(2);
        let conn = h
            .get_by_role_and_label(Role::Button, status_label(ListState::Checking))
            .rect();
        h.hover_at(conn.center());
        h.run_steps(4);
        assert!(
            h.query_by_label("Checking for new games").is_none(),
            "a disabled control shows no caption"
        );
    }

    #[test]
    fn card_text_has_statusbar_letter_spacing() {
        // `.statusbar { letter-spacing: 0.01em }` reaches the card inside it.
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        let job = card_text(&ctx, "x", 13.0, Weight::Regular, Color32::WHITE, 19.5);
        assert!((job.sections[0].format.extra_letter_spacing - 0.13).abs() < 1e-4);
    }

    #[test]
    fn card_buttons_press_1px_and_fade_120ms() {
        // `.btn { transition: background .12s, transform .08s }`,
        // `:active { transform: translateY(1px) }`.
        let t = Tokens::new(false);
        let mut state = test_support::catalog_state();
        state.update_available = Some("0.2.0".into());
        let mut h = harness_at(state, false, Some(1.0 / 60.0));
        h.ctx.all_styles_mut(|style| style.animation_time = 0.2);
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "Update available")
            .click();
        h.run_steps(20);
        let later = h.get_by_role_and_label(Role::Button, "Later").rect();
        let fill_at = |h: &Harness<'static, Screen>, rect: egui::Rect| {
            painted_rects(h)
                .into_iter()
                .find(|shape| {
                    (shape.rect.min - rect.min).length() < 0.05 && shape.rect.size() == rect.size()
                })
                .map(|shape| shape.fill)
        };
        assert_eq!(fill_at(&h, later), Some(t.surface));

        h.hover_at(later.center());
        h.run_steps(2);
        let mid = fill_at(&h, later).expect("the button is painted");
        assert!(mid != t.surface && mid != t.muted, "fading: {mid:?}");
        h.run_steps(10);
        assert_eq!(fill_at(&h, later), Some(t.muted));

        h.event(egui::Event::PointerButton {
            pos: later.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(10);
        assert_eq!(
            fill_at(&h, later.translate(vec2(0.0, 1.0))),
            Some(t.muted),
            "pressed 1 px down"
        );
    }

    fn painted_rects(h: &Harness<'static, Screen>) -> Vec<egui::epaint::RectShape> {
        fn walk(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, out)),
                egui::Shape::Rect(rect) => out.push(rect.clone()),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &h.output().shapes {
            walk(&clipped.shape, &mut out);
        }
        out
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
        for (level, visible) in [
            (Level::Info, false),
            (Level::Warn, true),
            (Level::Error, true),
        ] {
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
        assert!(
            (rect.center().x - 200.0).abs() < 1.0,
            "centred, got {rect:?}"
        );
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
        assert_eq!(card_openness(&h.ctx), Some(1.0), "no entrance is played");
        h.step();
        assert_eq!(
            card_openness(&h.ctx),
            Some(1.0),
            "the card stays put with no curve to play"
        );
    }
}
