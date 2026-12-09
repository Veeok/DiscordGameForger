//! Wide three-pane layout matching the prototype without `.portrait` overrides.

use std::time::Instant;

use crate::state::{AppState, Level, Notice};
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Align2, Frame, Id, Key, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind, Vec2,
    WidgetInfo, WidgetType,
};

use super::caption;
use super::motion::Leg;
use super::tokens::{self, Tokens, Weight};
use super::{game_art, island, list, widgets};

pub(crate) const BREAKPOINT: f32 = 880.0;
const MIN_PANE: f32 = 240.0;
const MAX_PANE: f32 = 440.0;
const COLLAPSE_AT: f32 = 120.0;
const KEYBOARD_STEP: f32 = 16.0;
const DEFAULT_WIDTHS: [f32; 2] = [300.0, 256.0];
const RAIL_WIDTH: f32 = 48.0;
const GUTTER_WIDTH: f32 = 9.0;
/// `.pane-toggle { min-width: 44px }`.
const TOGGLE_WIDTH: f32 = 44.0;

pub(crate) fn is_wide(width: f32) -> bool {
    width >= BREAKPOINT
}

/// `narrow = main.clientWidth < 880`: the window's content less its 1 px border on
/// each side.
pub(crate) fn is_wide_content(width: f32) -> bool {
    is_wide(width - 2.0)
}

/// One side pane's transition: `--lib-cur`/`--run-cur` over `--dur-slow`, the
/// `.pane-body` opacity over `--dur-fast`, and the rail's opacity.
#[derive(Clone, Copy, Debug)]
struct PaneTrack {
    open: bool,
    target: f32,
    width: Leg,
    body: Leg,
    /// When the pane last opened or collapsed, and the rail's opacity then.
    changed_at: f64,
    rail_from: f32,
}

/// What a pane shows this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PaneMotion {
    width: f32,
    body: f32,
    rail: f32,
}

/// `.pane.collapsed .rail { transition: opacity var(--dur) var(--ease-out) 80ms }`.
fn rail_fade(elapsed: f64) -> f32 {
    tokens::ease_out((((elapsed - 0.08) as f32) / tokens::DUR).clamp(0.0, 1.0))
}

impl PaneTrack {
    fn new(open: bool, width: f32) -> Self {
        Self {
            open,
            target: width,
            width: Leg::still(width),
            body: Leg::still(f32::from(u8::from(open))),
            changed_at: f64::NEG_INFINITY,
            rail_from: f32::from(u8::from(!open)),
        }
    }

    fn rail(&self, now: f64) -> f32 {
        if self.open {
            // The rail leaves with the body's `--dur-fast`.
            let k = tokens::ease_out(
                (((now - self.changed_at) as f32) / tokens::DUR_FAST).clamp(0.0, 1.0),
            );
            self.rail_from * (1.0 - k)
        } else {
            self.rail_from + (1.0 - self.rail_from) * rail_fade(now - self.changed_at)
        }
    }

    /// Point the pane at `open` and `target`; `instant` while dragging or without motion.
    fn to(&mut self, open: bool, target: f32, now: f64, instant: bool, animate: bool) {
        if !animate {
            *self = Self::new(open, target);
            return;
        }
        if open != self.open {
            let rail = self.rail(now);
            self.open = open;
            self.changed_at = now;
            self.rail_from = rail;
            let body = f32::from(u8::from(open));
            self.body = Leg::start(
                self.body.value(now),
                body,
                tokens::DUR_FAST,
                tokens::ease_out,
                now,
            );
        }
        if instant || (target - self.target).abs() > f32::EPSILON {
            self.target = target;
            self.width = if !instant {
                Leg::start(
                    self.width.value(now),
                    target,
                    tokens::DUR_SLOW,
                    tokens::ease_out,
                    now,
                )
            } else {
                Leg::still(target)
            };
        }
    }

    fn motion(&self, now: f64) -> PaneMotion {
        PaneMotion {
            width: self.width.value(now),
            body: self.body.value(now),
            rail: self.rail(now),
        }
    }

    fn running(&self, now: f64) -> bool {
        self.width.running(now)
            || self.body.running(now)
            || (now - self.changed_at) < f64::from(tokens::DUR) + 0.08
    }
}

fn pane_track_id(panel: Panel) -> Id {
    Id::new(("wide-pane-track", panel as u8))
}

/// A pane's displayed width and opacities now.
#[cfg(test)]
fn pane_motion(ctx: &egui::Context, panel: Panel) -> PaneMotion {
    let now = ctx.input(|input| input.time);
    ctx.data(|data| data.get_temp::<PaneTrack>(pane_track_id(panel)))
        .map_or(
            PaneMotion {
                width: RAIL_WIDTH,
                body: 0.0,
                rail: 1.0,
            },
            |track| track.motion(now),
        )
}

/// Moves a pane towards `open` at `target` and returns what to paint this frame.
fn animate_pane(
    ctx: &egui::Context,
    panel: Panel,
    open: bool,
    target: f32,
    dragging: bool,
) -> PaneMotion {
    let now = ctx.input(|input| input.time);
    let animate = ctx.global_style().animation_time > 0.0;
    let (motion, running) = ctx.data_mut(|data| {
        let track =
            data.get_temp_mut_or_insert_with(pane_track_id(panel), || PaneTrack::new(open, target));
        track.to(open, target, now, dragging, animate);
        (track.motion(now), animate && track.running(now))
    });
    if running {
        ctx.request_repaint();
    }
    motion
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Library,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Resize {
    Collapsed,
    Open(f32),
}

/// Where a pane toggle sends the keyboard once its target is on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FocusTarget {
    LibraryRail,
    LibraryToggle,
    RunningRail,
    RunningToggle,
}

#[derive(Clone, Copy, Debug)]
struct Panels {
    library_open: bool,
    running_open: bool,
    had_running: bool,
    focus_search: bool,
    /// `.focus()` after a `[data-panel]` click: the rail button of a pane just
    /// collapsed, or the toggle of a pane just expanded.
    focus_next: Option<FocusTarget>,
    /// The last frame the wide layout ran, to notice the window crossing 880 px.
    seen_frame: u64,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            library_open: true,
            running_open: false,
            had_running: false,
            focus_search: false,
            focus_next: None,
            seen_frame: u64::MAX,
        }
    }
}

impl Panels {
    fn open(&mut self, panel: Panel, open: bool) {
        match panel {
            Panel::Library => {
                self.library_open = open;
                if !open {
                    self.focus_search = false;
                }
            }
            Panel::Running => self.running_open = open,
        }
    }

    fn is_open(self, panel: Panel) -> bool {
        match panel {
            Panel::Library => self.library_open,
            Panel::Running => self.running_open,
        }
    }
}

/// `bar.onkeydown`: 16 px from the saved width, clamped like a drag to the cap
/// `layout()` allows; a collapsed pane opens at 240 px.
fn keyboard_resize(width: f32, cap: f32, open: bool, panel: Panel, key: Key) -> Option<Resize> {
    let direction = match key {
        Key::ArrowLeft => -1.0,
        Key::ArrowRight => 1.0,
        _ => return None,
    };
    if !open {
        return Some(Resize::Open(MIN_PANE));
    }
    let sign = match panel {
        Panel::Library => 1.0,
        Panel::Running => -1.0,
    };
    Some(dragged_width(width, cap, sign * direction * KEYBOARD_STEP))
}

fn reset_widths(state: &mut AppState) {
    state.prefs.panel_widths = DEFAULT_WIDTHS;
    state.notice = Some(Notice {
        level: Level::Info,
        text: "Panel widths reset".to_owned(),
        at: Instant::now(),
    });
}

fn displayed_widths(
    total: f32,
    saved: [f32; 2],
    library_open: bool,
    running_open: bool,
) -> [f32; 2] {
    let other_library = if running_open { saved[1] } else { RAIL_WIDTH };
    let other_running = if library_open { saved[0] } else { RAIL_WIDTH };
    let cap_library = pane_cap(total, other_library);
    let cap_running = pane_cap(total, other_running);
    [
        if library_open {
            saved[0].min(cap_library)
        } else {
            RAIL_WIDTH
        },
        if running_open {
            saved[1].min(cap_running)
        } else {
            RAIL_WIDTH
        },
    ]
}

/// `layout()` in the script: a pane never takes more than the window minus the
/// 320 px the detail area needs and the other pane's current width.
fn pane_cap(total: f32, other: f32) -> f32 {
    (total - 320.0 - other).clamp(150.0, MAX_PANE)
}

/// `.player { width: min(400px, 100% - 48px); bottom: var(--s3) }`. The island
/// insets itself by `--s2` from the rect it is given, so the rect ends 16 px
/// above the detail bottom to land the island 24 px above it.
fn wide_island_bounds(center: Rect) -> Rect {
    let width = 400.0_f32.min((center.width() - 48.0).max(0.0));
    Rect::from_min_max(
        egui::pos2(center.center().x - width / 2.0, center.top()),
        // `.player { bottom: var(--s3) }`; the island adds its own `--s2` inset.
        egui::pos2(
            center.center().x + width / 2.0,
            center.bottom() - (tokens::S3 - tokens::S2),
        ),
    )
}

/// `.search { display:grid; grid-template-columns: minmax(0,1fr) auto; gap: 8px;
/// padding: 16px 16px 8px }` with a `.pane-toggle { min-width: 44px; height: 44px }`.
/// The row is the toggle's 44 px, so the 40 px field sits 2 px down in it.
fn library_control_rects(pane: Rect) -> (Rect, Rect) {
    let toggle = Rect::from_min_size(
        egui::pos2(pane.right() - 16.0 - TOGGLE_WIDTH, pane.top() + 16.0),
        egui::vec2(TOGGLE_WIDTH, 44.0),
    );
    let field = Rect::from_min_max(
        egui::pos2(pane.left() + 16.0, pane.top() + 18.0),
        egui::pos2(toggle.left() - 8.0, pane.top() + 58.0),
    );
    (field, toggle)
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    state: &mut AppState,
    scroll_to: Option<usize>,
    focus_search: bool,
    t: Tokens,
) {
    let id = Id::new("wide-panel-state");
    let frame = ui.ctx().cumulative_frame_nr();
    let mut panels = ui
        .ctx()
        .data(|data| data.get_temp::<Panels>(id))
        .unwrap_or_default();
    let has_running = state.has_running();
    if panels.seen_frame != frame && panels.seen_frame.checked_add(1) != Some(frame) {
        // Crossing into the wide layout (or its first frame) re-runs `layout()`'s rules;
        // the portrait drawer does not carry over.
        panels.library_open = true;
        panels.running_open = has_running && state.prefs.auto_open_running;
        panels.had_running = has_running;
        panels.focus_search = false;
        state.running_open = false;
        ui.ctx().data_mut(|data| {
            data.remove::<PaneTrack>(pane_track_id(Panel::Library));
            data.remove::<PaneTrack>(pane_track_id(Panel::Running));
        });
    }
    panels.seen_frame = frame;
    if focus_search {
        panels.library_open = true;
        panels.focus_search = true;
    }
    let emptied = super::drawer::running_emptied(ui.ctx(), state);
    if has_running != panels.had_running {
        panels.had_running = has_running;
        panels.running_open = has_running && state.prefs.auto_open_running;
    }
    if emptied {
        if panels.library_open {
            panels.focus_search = true;
        } else {
            ui.ctx().memory_mut(|memory| {
                memory.request_focus(Id::new(("wide-rail", Panel::Library as u8)));
            });
        }
    }
    take_running_request(state, &mut panels);
    // Last frame's drag; this frame's gutters set it again while they are held.
    let dragging = ui.ctx().data_mut(|data| {
        let held = data.get_temp::<bool>(dragging_id()).unwrap_or(false);
        data.insert_temp(dragging_id(), false);
        held
    });

    egui::CentralPanel::default()
        .frame(Frame::new().fill(t.bg))
        .show(ui, |ui| {
            let body = ui.max_rect();
            let [library_target, running_target] = displayed_widths(
                body.width(),
                state.prefs.panel_widths,
                panels.library_open,
                panels.running_open,
            );
            let ctx = ui.ctx().clone();
            let lib = animate_pane(
                &ctx,
                Panel::Library,
                panels.library_open,
                library_target,
                dragging,
            );
            let run = animate_pane(
                &ctx,
                Panel::Running,
                panels.running_open,
                running_target,
                dragging,
            );
            let library =
                Rect::from_min_max(body.min, egui::pos2(body.left() + lib.width, body.bottom()));
            let running =
                Rect::from_min_max(egui::pos2(body.right() - run.width, body.top()), body.max);
            let center = Rect::from_min_max(
                egui::pos2(library.right(), body.top()),
                egui::pos2(running.left(), body.bottom()),
            );

            pane_background(ui, library, t, true);
            pane_background(ui, running, t, false);
            ui.painter().rect_filled(center, 0, t.bg);

            // While a pane moves its body fades out (or in) over the rail.
            if lib.rail > 0.0 {
                panel_rail(ui, library, Panel::Library, state, t, &mut panels, lib.rail);
            }
            if run.body > 0.0 {
                running_pane(ui, running, state, t, &mut panels, run.body);
            }
            if run.rail > 0.0 {
                running_rail(ui, running, state, t, &mut panels, run.rail);
            }
            if lib.body > 0.0 {
                // AccessKit requires the requested focus target to be present this pass.
                if panels.library_open
                    && lib.width >= MIN_PANE
                    && std::mem::take(&mut panels.focus_search)
                {
                    crate::app::focus_search(&ctx, state);
                }
                let follow = super::drawer::take_follow(&ctx)
                    .then(|| {
                        state.filtered.iter().position(|&index| {
                            state.game_id(index) == state.selected_game.as_deref()
                        })
                    })
                    .flatten();
                library_pane(
                    ui,
                    library,
                    state,
                    scroll_to.or(follow),
                    t,
                    &mut panels,
                    lib.body,
                );
            }

            // The target exists once its layer draws; egui drops focus given to a
            // widget that is not there.
            let drawn = match panels.focus_next {
                Some(FocusTarget::LibraryRail) => lib.rail > 0.0,
                Some(FocusTarget::LibraryToggle) => lib.body > 0.0,
                Some(FocusTarget::RunningRail) => run.rail > 0.0,
                Some(FocusTarget::RunningToggle) => run.body > 0.0,
                None => false,
            };
            if drawn && let Some(target) = panels.focus_next.take() {
                let id = match target {
                    FocusTarget::LibraryRail => Id::new(("wide-rail", Panel::Library as u8)),
                    FocusTarget::LibraryToggle => pane_button_id(LIBRARY_TOGGLE),
                    FocusTarget::RunningRail => super::drawer::rail_button_id(),
                    FocusTarget::RunningToggle => super::drawer::collapse_button_id(),
                };
                ctx.memory_mut(|memory| memory.request_focus(id));
            }

            detail_pane(ui, center, state, t);
            // Also without a selection, so the island plays its exit transition.
            island::show(ui, state, wide_island_bounds(center), t);

            gutter(
                ui,
                Gutter {
                    body,
                    x: library.right() - 5.0,
                    panel: Panel::Library,
                    exposed: GutterValue {
                        now: lib.width,
                        max: pane_cap(
                            body.width(),
                            if panels.running_open {
                                state.prefs.panel_widths[1]
                            } else {
                                RAIL_WIDTH
                            },
                        ),
                    },
                },
                &mut panels,
                state,
                t,
            );
            gutter(
                ui,
                Gutter {
                    body,
                    // `#gRun { right: calc(var(--run-cur) - 4px) }`, 9 px wide.
                    x: running.left() - 5.0,
                    panel: Panel::Running,
                    exposed: GutterValue {
                        now: run.width,
                        max: pane_cap(
                            body.width(),
                            if panels.library_open {
                                state.prefs.panel_widths[0]
                            } else {
                                RAIL_WIDTH
                            },
                        ),
                    },
                },
                &mut panels,
                state,
                t,
            );
        });

    // The island's "N running" click in this frame.
    take_running_request(state, &mut panels);
    ui.ctx().data_mut(|data| data.insert_temp(id, panels));
}

/// `$('islandCount').onclick = () => openPanel('run', true)`: in the wide layout the
/// island's request opens the Running pane; the portrait drawer flag is cleared so
/// the keyboard is not held for a drawer that is not there.
fn take_running_request(state: &mut AppState, panels: &mut Panels) {
    if std::mem::take(&mut state.running_open) {
        panels.open(Panel::Running, true);
    }
}

fn dragging_id() -> Id {
    Id::new("wide-dragging")
}

fn pane_background(ui: &egui::Ui, rect: Rect, t: Tokens, right_border: bool) {
    ui.painter().rect_filled(rect, 0, t.surface);
    let x = if right_border {
        rect.right()
    } else {
        rect.left()
    };
    ui.painter().line_segment(
        [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
        Stroke::new(1.0, t.border),
    );
}

/// `.pane-body { position: absolute; width: max(100%, 240px) }`, anchored to the
/// pane's outer edge and clipped by the pane while its column is narrower.
fn pane_body_rect(pane: Rect, panel: Panel) -> Rect {
    let width = pane.width().max(MIN_PANE);
    match panel {
        Panel::Library => Rect::from_min_size(pane.min, egui::vec2(width, pane.height())),
        Panel::Running => {
            Rect::from_min_max(egui::pos2(pane.right() - width, pane.top()), pane.max)
        }
    }
}

/// A child `Ui` for a pane's body or rail: clipped to the pane, at `opacity`, and
/// inert while it is not the side being shown (`pointer-events: none`).
fn pane_layer(
    ui: &mut egui::Ui,
    pane: Rect,
    rect: Rect,
    salt: &str,
    opacity: f32,
    live: bool,
) -> egui::Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(salt)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(pane.intersect(ui.clip_rect()));
    child.set_opacity(opacity);
    if !live {
        child.disable();
    }
    child
}

fn library_pane(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut AppState,
    scroll_to: Option<usize>,
    t: Tokens,
    panels: &mut Panels,
    opacity: f32,
) {
    let body = pane_body_rect(rect, Panel::Library);
    let mut layer = pane_layer(
        ui,
        rect,
        body,
        "wide-library-body",
        opacity,
        panels.library_open,
    );
    let (field_rect, toggle_rect) = library_control_rects(body);
    let content = Rect::from_min_max(
        egui::pos2(body.left() + 16.0, body.top() + 16.0),
        egui::pos2(body.right() - 16.0, body.bottom()),
    );
    let mut child = layer.new_child(
        egui::UiBuilder::new()
            .max_rect(content)
            .id_salt("wide-library")
            .layout(Layout::top_down(Align::Min)),
    );
    list::show_with_field_width(&mut child, state, t, scroll_to, field_rect.width(), true);
    if pane_button(&mut layer, toggle_rect, LIBRARY_TOGGLE, "‹", t).clicked() {
        panels.open(Panel::Library, false);
        panels.focus_next = Some(FocusTarget::LibraryRail);
    }
}

const LIBRARY_TOGGLE: &str = "Collapse games";

/// The library's collapsed `.rail`: one button that expands the pane.
fn panel_rail(
    ui: &mut egui::Ui,
    rect: Rect,
    panel: Panel,
    _state: &mut AppState,
    t: Tokens,
    panels: &mut Panels,
    opacity: f32,
) {
    let layer = pane_layer(
        ui,
        rect,
        rect,
        "wide-library-rail",
        opacity,
        !panels.is_open(panel),
    );
    let ui = &layer;
    // `.rail { padding: 12px 0 }`, the 44 px button centred in the pane.
    let button_rect = Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 34.0),
        egui::vec2(44.0, 44.0),
    );
    let response = ui.interact(
        button_rect,
        Id::new(("wide-rail", panel as u8)),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Expand games"));
    let ink = toggle_chrome(ui, &response, t);
    paint_library_icon(ui, button_rect.shrink(13.0), ink);
    caption::attach(&response, "Games");
    if response.clicked() {
        panels.open(panel, true);
        panels.focus_next = Some(FocusTarget::LibraryToggle);
    }
}

/// The Running pane's collapsed `.rail`: the same strip the portrait window shows.
fn running_rail(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut AppState,
    t: Tokens,
    panels: &mut Panels,
    opacity: f32,
) {
    // `.rail { inset: 0; align-items: center }`: the 48 px strip centred in the pane.
    let strip = Rect::from_center_size(rect.center(), egui::vec2(RAIL_WIDTH, rect.height()));
    let mut layer = pane_layer(
        ui,
        rect,
        strip,
        "wide-running-rail",
        opacity,
        !panels.running_open,
    );
    if super::drawer::rail_strip(&mut layer, strip, state, t) {
        panels.open(Panel::Running, true);
        panels.focus_next = Some(FocusTarget::RunningToggle);
    }
}

/// `.rail button, .pane-toggle`: a `--muted` chip with `--r` corners under the
/// pointer and a ring for keyboard focus; returns the `--text` / `--hover-fg` ink.
fn toggle_chrome(ui: &egui::Ui, response: &egui::Response, t: Tokens) -> egui::Color32 {
    if response.hovered() {
        ui.painter().rect_filled(response.rect, tokens::R, t.muted);
        // `.rail button, .pane-toggle { cursor: pointer }`.
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            tokens::R + 2,
            Stroke::new(2.0, t.fg),
            StrokeKind::Outside,
        );
    }
    if response.hovered() { t.fg } else { t.text }
}

fn pane_button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &'static str,
    glyph: &'static str,
    t: Tokens,
) -> egui::Response {
    let response = ui.interact(rect, pane_button_id(label), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let ink = toggle_chrome(ui, &response, t);
    // `.pane-toggle { font-size: 18px }`.
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        tokens::font(ui.ctx(), 18.0, Weight::Regular),
        ink,
    );
    response
}

fn pane_button_id(label: &str) -> Id {
    Id::new(("wide-pane-button", label))
}

/// The open Running pane: the drawer's `#runBody`, at its 240 px minimum and clipped.
fn running_pane(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut AppState,
    t: Tokens,
    panels: &mut Panels,
    opacity: f32,
) {
    let body = pane_body_rect(rect, Panel::Running);
    let mut layer = pane_layer(
        ui,
        rect,
        body,
        "wide-running-body",
        opacity,
        panels.running_open,
    );
    if super::drawer::running_body(&mut layer, body, 0.0, false, state, t) {
        panels.open(Panel::Running, false);
        panels.focus_next = Some(FocusTarget::RunningRail);
    }
}

/// What the separator exposes: the width it shows (`48` while collapsed) and
/// the cap `layout()` allows, so the prototype's `aria-valuemin/max/now` match.
#[derive(Clone, Copy, Debug)]
struct GutterValue {
    now: f32,
    max: f32,
}

/// What a gutter drag needs to know: where it is, which pane it sizes and what
/// the separator exposes to assistive technology.
#[derive(Clone, Copy, Debug)]
struct Gutter {
    body: Rect,
    x: f32,
    panel: Panel,
    exposed: GutterValue,
}

fn gutter(ui: &mut egui::Ui, gutter: Gutter, panels: &mut Panels, state: &mut AppState, t: Tokens) {
    let Gutter {
        body,
        x,
        panel,
        exposed,
    } = gutter;
    let rect = Rect::from_min_size(
        egui::pos2(x, body.top()),
        egui::vec2(GUTTER_WIDTH, body.height()),
    );
    let response = ui.interact(rect, Id::new(("wide-gutter", panel as u8)), Sense::drag());
    let label = match panel {
        Panel::Library => "Games panel width",
        Panel::Running => "Running panel width",
    };
    let index = panel as usize;
    response.widget_info(|| WidgetInfo::labeled(WidgetType::ResizeHandle, true, label));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_numeric_value(f64::from(exposed.now));
        node.set_min_numeric_value(f64::from(RAIL_WIDTH));
        node.set_max_numeric_value(f64::from(exposed.max));
        node.set_numeric_value_step(f64::from(KEYBOARD_STEP));
        node.set_orientation(egui::accesskit::Orientation::Vertical);
    });
    // The drag starts from the width on screen (`aria-valuenow`), not the saved one.
    if response.drag_started() {
        ui.ctx()
            .data_mut(|data| data.insert_temp(response.id.with("base"), exposed.now));
    }
    if response.dragged() {
        let base = ui
            .ctx()
            .data(|data| data.get_temp::<f32>(response.id.with("base")))
            .unwrap_or(exposed.now);
        let sign = if panel == Panel::Library { 1.0 } else { -1.0 };
        apply_resize(
            panel,
            dragged_width(
                base,
                exposed.max,
                sign * response.total_drag_delta().unwrap_or_default().x,
            ),
            panels,
            state,
        );
        // `.main.dragging { transition: none }`.
        ui.ctx()
            .data_mut(|data| data.insert_temp(dragging_id(), true));
    }
    if response.has_focus() {
        if ui.input(|input| input.key_pressed(Key::Enter)) {
            panels.open(panel, !panels.is_open(panel));
        }
        for key in [Key::ArrowLeft, Key::ArrowRight] {
            if ui.input(|input| input.key_pressed(key))
                && let Some(resize) = keyboard_resize(
                    state.prefs.panel_widths[index],
                    exposed.max,
                    panels.is_open(panel),
                    panel,
                    key,
                )
            {
                apply_resize(panel, resize, panels, state);
            }
        }
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let now = ui.input(|input| input.time);
    let active = response.dragged() || (response.has_focus() && widgets::focus_visible(ui.ctx()));
    let animate = ui.style().animation_time > 0.0;
    let line_key = response.id.with("line");
    let mut line: GutterLine = ui
        .ctx()
        .data(|data| data.get_temp(line_key))
        .unwrap_or_default();
    line.retarget(GutterLine::target(response.hovered(), active), now, animate);
    ui.ctx().data_mut(|data| data.insert_temp(line_key, line));
    let ((opacity, width), animating) = line.value(now);
    if animating {
        ui.ctx().request_repaint();
    }
    if opacity > 0.0 {
        // `.gutter::after { left: 4px; width: 1px }`, `scaleX(2)` about its centre.
        ui.painter().rect_filled(
            Rect::from_center_size(
                egui::pos2(rect.left() + 4.5, rect.center().y),
                egui::vec2(width, rect.height()),
            ),
            0,
            t.fg.gamma_multiply(opacity),
        );
    }
}

/// A drag `delta` from the width shown when it started, clamped to the cap
/// `layout()` allows (`aria-valuemax`); dragged under 120 px the pane collapses.
fn dragged_width(base: f32, cap: f32, delta: f32) -> Resize {
    let requested = base + delta;
    if requested < COLLAPSE_AT {
        Resize::Collapsed
    } else {
        Resize::Open(requested.clamp(MIN_PANE.min(cap), cap))
    }
}

/// `.gutter::after`'s (opacity, width), easing toward the current state's values
/// over `--dur-fast` in both directions: 1 and 2 px while dragged or keyboard
/// focused, .5 after a 120 ms delay under the pointer, 0 otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GutterLine {
    from: (f32, f32),
    to: (f32, f32),
    at: f64,
    delay: f64,
}

impl Default for GutterLine {
    fn default() -> Self {
        Self {
            from: (0.0, 1.0),
            to: (0.0, 1.0),
            at: 0.0,
            delay: 0.0,
        }
    }
}

impl GutterLine {
    const HOVER: (f32, f32) = (0.5, 1.0);

    fn target(hovered: bool, active: bool) -> (f32, f32) {
        if active {
            (1.0, 2.0)
        } else if hovered {
            Self::HOVER
        } else {
            (0.0, 1.0)
        }
    }

    /// Heads for `to` from wherever the line is now; reduced motion jumps there.
    fn retarget(&mut self, to: (f32, f32), now: f64, animate: bool) {
        if to == self.to {
            return;
        }
        self.from = if animate { self.value(now).0 } else { to };
        self.to = to;
        self.at = now;
        // `.gutter:hover::after { transition-delay: 120ms }`.
        self.delay = if to == Self::HOVER { 0.12 } else { 0.0 };
    }

    /// The line at `now`, and whether it is still moving.
    fn value(&self, now: f64) -> ((f32, f32), bool) {
        let k = (((now - self.at - self.delay) as f32) / tokens::DUR_FAST).clamp(0.0, 1.0);
        if k >= 1.0 || self.from == self.to {
            return (self.to, false);
        }
        let e = tokens::ease_out(k);
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        (
            (lerp(self.from.0, self.to.0), lerp(self.from.1, self.to.1)),
            true,
        )
    }
}

fn apply_resize(panel: Panel, resize: Resize, panels: &mut Panels, state: &mut AppState) {
    match resize {
        Resize::Collapsed => panels.open(panel, false),
        Resize::Open(width) => {
            state.prefs.panel_widths[panel as usize] = width;
            panels.open(panel, true);
        }
    }
}

/// `#resetWidths`, in the slot the wide status bar gives it.
pub(super) fn reset_button(ui: &mut egui::Ui, state: &mut AppState, rect: Rect, t: Tokens) {
    let response = ui.interact(rect, Id::new("reset-panel-widths"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Reset panel widths"));
    if response.hovered() {
        ui.painter().rect_filled(rect, tokens::R_SM, t.muted);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        focus_ring(ui, rect, t);
    }
    // `.icon-btn svg { width: 16px; height: 16px }`.
    widgets::icon(
        ui,
        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        widgets::Icon::Columns,
        t.text,
    );
    caption::attach(&response, "Reset panel widths");
    if response.clicked() {
        reset_widths(state);
    }
}

fn focus_ring(ui: &egui::Ui, rect: Rect, t: Tokens) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        tokens::R_SM,
        Stroke::new(2.0, t.fg),
        StrokeKind::Outside,
    );
}

fn paint_library_icon(ui: &egui::Ui, rect: Rect, color: egui::Color32) {
    let unit = rect.width() / 24.0;
    for row in 0..2 {
        for column in 0..2 {
            let tile = Rect::from_min_size(
                rect.min + egui::vec2(3.5 + column as f32 * 10.0, 3.5 + row as f32 * 10.0) * unit,
                Vec2::splat(7.0 * unit),
            );
            ui.painter().rect_stroke(
                tile,
                1.5 * unit,
                Stroke::new(1.7 * unit, color),
                StrokeKind::Middle,
            );
        }
    }
}

fn detail_pane(ui: &mut egui::Ui, rect: Rect, state: &mut AppState, t: Tokens) {
    // `.detail { padding: 32px 40px }`; `.center .detail { padding-bottom: 120px }` is
    // scroll space, so the content itself runs to the pane's bottom edge.
    let inner = Rect::from_min_max(
        rect.min + egui::vec2(40.0, 32.0),
        egui::pos2(rect.right() - 40.0, rect.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .id_salt("wide-detail-body")
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect);
    child.spacing_mut().item_spacing = Vec2::ZERO;
    let elapsed = detail_entrance(ui.ctx(), state.selected_game.as_deref());
    if state.loading && state.catalog.is_none() && state.selected_game.is_some() {
        // The selection is known before the list that describes it.
        detail_skeleton(&mut child, t);
        return;
    }
    let Some(index) = state.selected_index() else {
        blank_detail(&mut child, rect, state.loading, t);
        return;
    };
    let Some(game) = state
        .catalog
        .as_ref()
        .and_then(|catalog| catalog.get(index))
    else {
        return;
    };
    let game_id = game.id.clone();
    let game_name = game.name.clone();
    let themes = game.themes.clone();
    let executables: Vec<_> = game
        .win32_executables()
        .map(|executable| executable.name.clone())
        .collect();
    let running = state.is_running(&game_id);

    let bar = list::AutoScrollbar::begin(&mut child, t, Id::new("wide-detail-scrollbar"));
    let scroll = ScrollArea::vertical()
        .id_salt("wide-detail")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_width(ui.available_width());
            let ctx = ui.ctx().clone();
            let width = ui.available_width();
            let head = HeadLayout::new(&ctx, &game_name, &themes, width, t);
            let (header, _) =
                ui.allocate_exact_size(egui::vec2(width, head.height), Sense::hover());
            let (alpha, rise) = detail_enter(elapsed, 0);
            let mut head_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(header.translate(egui::vec2(0.0, rise)))
                    .id_salt(("wide-detail-head", &game_id)),
            );
            head_ui.set_opacity(alpha);
            head.paint(&mut head_ui, state, &game_id, &game_name, running, t);

            // `.section { margin-top: var(--s4) }`.
            ui.add_space(32.0);
            let details = state.details.clone();
            let rows = file_rows(&ctx, &executables, &details, width, t);
            let height = SECTION_HEAD
                + rows.iter().map(|row| row.height).sum::<f32>()
                + (rows.len().max(1) - 1) as f32
                + 2.0;
            let (section, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
            let (alpha, rise) = detail_enter(elapsed, 1);
            let mut section_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(section.translate(egui::vec2(0.0, rise)))
                    .id_salt(("wide-detail-files", &game_id)),
            );
            section_ui.set_opacity(alpha);
            paint_files(
                &mut section_ui,
                section.translate(egui::vec2(0.0, rise)),
                &rows,
                t,
            );
            ui.add_space(120.0);
        });
    bar.end(
        &child,
        scroll.state.offset.y,
        inner,
        scroll.content_size.y > scroll.inner_rect.height(),
    );
}

/// `.detail.enter > *`: child `index`, `elapsed` seconds after a new selection, as
/// (opacity, rise): 200 ms `--ease-out` from `translateY(6px)`, 30 ms apart.
fn detail_enter(elapsed: f64, index: usize) -> (f32, f32) {
    let k =
        tokens::ease_out((((elapsed - 0.03 * index as f64) as f32) / tokens::DUR).clamp(0.0, 1.0));
    (k, 6.0 * (1.0 - k))
}

/// Seconds since the selection the detail shows last changed (`replay(detail,
/// 'enter')`); a long time when motion is off or nothing changed.
fn detail_entrance(ctx: &egui::Context, selected: Option<&str>) -> f64 {
    let key = Id::new("wide-detail-enter");
    let now = ctx.input(|input| input.time);
    let animate = ctx.global_style().animation_time > 0.0;
    let at = ctx.data_mut(|data| {
        let entry = data
            .get_temp_mut_or_insert_with(key, || (selected.map(str::to_owned), f64::NEG_INFINITY));
        if entry.0.as_deref() != selected {
            *entry = (
                selected.map(str::to_owned),
                if animate { now } else { f64::NEG_INFINITY },
            );
        }
        entry.1
    });
    let elapsed = now - at;
    if elapsed < f64::from(tokens::DUR) + 0.03 {
        ctx.request_repaint();
    }
    elapsed
}

/// `.detail h2 { font: 600 28px/1.15; letter-spacing: -0.015em }`.
const NAME_LINE: f32 = 28.0 * 1.15;
/// `.tags { margin-top: 6px }`, kept when a game has no tags.
const TAGS_MARGIN: f32 = 6.0;
/// `.d-status { margin-top: var(--s1); font-size: 13px }` on the 1.5 line height.
const STATUS_MARGIN: f32 = 8.0;
const STATUS_LINE: f32 = 13.0 * 1.5;
/// `.section h3 { font: 600 11px/1; margin-bottom: 12px }`.
const SECTION_HEAD: f32 = 11.0 + 12.0;

fn name_job(ctx: &egui::Context, name: &str, t: Tokens) -> LayoutJob {
    let mut job = tokens::text(ctx, name, 28.0, Weight::SemiBold, t.fg, -0.015);
    job.sections[0].format.line_height = Some(NAME_LINE);
    job
}

/// `.detail .d-status { font-size: 13px; letter-spacing: 0.01em }`.
fn status_job(ctx: &egui::Context, text: &str, t: Tokens) -> LayoutJob {
    let mut job = tokens::text(ctx, text, 13.0, Weight::Regular, t.text, 0.01);
    job.sections[0].format.line_height = Some(STATUS_LINE);
    job
}

/// `.file .badge { font-size: 12px; letter-spacing: 0.02em }`, `.use` in 600 `--fg`.
fn badge_job(ctx: &egui::Context, text: &str, chosen: bool, t: Tokens) -> LayoutJob {
    let (weight, color) = if chosen {
        (Weight::SemiBold, t.fg)
    } else {
        (Weight::Regular, t.text)
    };
    tokens::text(ctx, text, 12.0, weight, color, 0.02)
}

/// `.detail-head`: the 64 px art and the text column (`grid-template-columns: 64px
/// 1fr; gap: 16px; align-items: center`), measured before it is placed.
struct HeadLayout {
    name: std::sync::Arc<egui::Galley>,
    tags: Tags,
    text_h: f32,
    height: f32,
}

impl HeadLayout {
    fn new(ctx: &egui::Context, name: &str, themes: &[String], width: f32, t: Tokens) -> Self {
        let text_w = (width - 64.0 - 16.0).max(1.0);
        let mut job = name_job(ctx, name, t);
        // The name wraps in its column; it is never cut short.
        job.wrap.max_width = text_w;
        let name = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let tags = tag_layout(ctx, themes, text_w);
        let text_h = name.size().y + TAGS_MARGIN + tags.height + STATUS_MARGIN + STATUS_LINE;
        Self {
            name,
            tags,
            text_h,
            height: text_h.max(64.0),
        }
    }

    fn paint(
        &self,
        ui: &mut egui::Ui,
        state: &AppState,
        game_id: &str,
        game_name: &str,
        running: bool,
        t: Tokens,
    ) {
        let header = ui.max_rect();
        let art = Rect::from_min_size(
            egui::pos2(header.left(), header.top() + (self.height - 64.0) / 2.0),
            egui::vec2(64.0, 64.0),
        );
        game_art(ui, state, art, game_id, game_name, t);
        ui.painter().rect_stroke(
            art,
            tokens::R,
            Stroke::new(1.0, t.border),
            StrokeKind::Inside,
        );
        // `<img alt="{name} icon">`.
        let art_node = ui.interact(art, Id::new(("wide-detail-art", game_id)), Sense::hover());
        art_node.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Image, true, format!("{game_name} icon"))
        });

        let left = art.right() + 16.0;
        let top = header.top() + (self.height - self.text_h) / 2.0;
        let name_rect = Rect::from_min_size(
            egui::pos2(left, top),
            egui::vec2(header.right() - left, self.name.size().y),
        );
        let mut name_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(name_rect)
                .id_salt(("wide-detail-name", game_id))
                .layout(Layout::left_to_right(Align::Min)),
        );
        name_ui.add(
            egui::Label::new(self.name.job.as_ref().clone())
                .wrap()
                .selectable(false),
        );
        let tags_top = top + self.name.size().y + TAGS_MARGIN;
        self.tags.paint(ui, egui::pos2(left, tags_top), t);

        // `<p class="d-status status-dot">`: the 6 px dot, a 6 px gap, then the text.
        let status_top = tags_top + self.tags.height + STATUS_MARGIN;
        ui.painter().circle_filled(
            egui::pos2(left + 3.0, status_top + STATUS_LINE / 2.0),
            3.0,
            if running { t.fg } else { t.text },
        );
        let status = if running {
            "Showing on your Discord profile"
        } else {
            "Not on your Discord profile yet"
        };
        let mut status_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    egui::pos2(left + 12.0, status_top),
                    egui::pos2(header.right(), status_top + STATUS_LINE),
                ))
                .id_salt(("wide-detail-status", game_id))
                .layout(Layout::left_to_right(Align::Center)),
        );
        status_ui.add(
            egui::Label::new(status_job(ui.ctx(), status, t))
                .truncate()
                .selectable(false),
        );
    }
}

/// One `.file` row, measured: the code wrapped beside its badge.
struct FileRow {
    code: std::sync::Arc<egui::Galley>,
    badge: Option<(String, std::sync::Arc<egui::Galley>)>,
    height: f32,
}

/// `.file { padding: 10px var(--s2); gap: var(--s2) }` with `code { 13px/1.4;
/// overflow-wrap: anywhere }` and a `flex: none` badge at its own width.
fn file_rows(
    ctx: &egui::Context,
    executables: &[String],
    details: &str,
    width: f32,
    t: Tokens,
) -> Vec<FileRow> {
    let launching = executables
        .iter()
        .any(|name| file_flag(details, name, "(launching)"));
    let pick = executables.iter().find(|name| !unsafe_name(name));
    executables
        .iter()
        .map(|executable| {
            // `.file.skipped` marks the prototype's `unsafe()` names; the core's own
            // rejection wins, and the file it actually starts always reads "Will use".
            let rejected = file_flag(details, executable, "(rejected:");
            let chosen = file_flag(details, executable, "(launching)")
                || (!launching && pick == Some(executable));
            let unsafe_name = unsafe_name(executable);
            let skipped = !chosen && (rejected || unsafe_name);
            let badge = if chosen {
                Some("Will use")
            } else if unsafe_name {
                Some("Skipped — unsafe name")
            } else if rejected {
                Some("Skipped — unavailable")
            } else {
                None
            }
            .map(|text| {
                let job = badge_job(ctx, text, chosen, t);
                (
                    text.to_owned(),
                    ctx.fonts_mut(|fonts| fonts.layout_job(job)),
                )
            });
            let badge_w = badge
                .as_ref()
                .map_or(0.0, |(_, galley)| galley.size().x + 16.0);
            let code_w = (width - 2.0 - 32.0 - badge_w).max(1.0);
            let mut job = LayoutJob::single_section(
                executable.clone(),
                egui::TextFormat {
                    font_id: tokens::mono(13.0),
                    color: if skipped { t.text } else { t.fg },
                    line_height: Some(13.0 * 1.4),
                    strikethrough: if skipped {
                        Stroke::new(1.0, t.text)
                    } else {
                        Stroke::NONE
                    },
                    ..Default::default()
                },
            );
            job.wrap.max_width = code_w;
            job.wrap.break_anywhere = true;
            let code = ctx.fonts_mut(|fonts| fonts.layout_job(job));
            let height = code.size().y + 20.0;
            FileRow {
                code,
                badge,
                height,
            }
        })
        .collect()
}

/// `.section`: the h3 on its 11 px line, then `.files` with a rule between rows.
fn paint_files(ui: &mut egui::Ui, section: Rect, rows: &[FileRow], t: Tokens) {
    let heading = tokens::text(
        ui.ctx(),
        "FILES DISCORD LOOKS FOR",
        11.0,
        Weight::SemiBold,
        t.text,
        0.08,
    );
    let heading = ui.painter().layout_job(heading);
    let line = Rect::from_min_size(section.min, egui::vec2(heading.size().x, 11.0));
    ui.painter().galley(
        egui::pos2(line.left(), line.center().y - heading.size().y / 2.0),
        heading,
        t.text,
    );
    // The spoken label keeps natural case; the uppercase is CSS.
    let node = ui.interact(line, Id::new("wide-files-heading-a11y"), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, "Files Discord looks for"));

    let files = Rect::from_min_max(
        egui::pos2(section.left(), section.top() + SECTION_HEAD),
        section.max,
    );
    ui.painter().rect(
        files,
        tokens::R,
        t.surface,
        Stroke::new(1.0, t.border),
        StrokeKind::Inside,
    );
    let mut y = files.top() + 1.0;
    for (position, row) in rows.iter().enumerate() {
        if position > 0 {
            ui.painter().hline(
                files.left() + 1.0..=files.right() - 1.0,
                y + 0.5,
                Stroke::new(1.0, t.border),
            );
            y += 1.0;
        }
        let code_rect = Rect::from_min_size(
            egui::pos2(files.left() + 1.0 + 16.0, y + 10.0),
            row.code.size(),
        );
        let mut code_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(code_rect)
                .id_salt(("wide-file-code", position)),
        );
        code_ui.add(egui::Label::new(row.code.job.as_ref().clone()).selectable(false));
        if let Some((text, galley)) = &row.badge {
            let at = egui::pos2(
                files.right() - 1.0 - 16.0 - galley.size().x,
                y + row.height / 2.0 - galley.size().y / 2.0,
            );
            ui.painter().galley(at, galley.clone(), t.text);
            let badge = ui.interact(
                Rect::from_min_size(at, galley.size()),
                Id::new(("wide-file-badge", position)),
                Sense::hover(),
            );
            badge.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
        }
        y += row.height;
    }
}

/// The detail in its final geometry while the list it describes is on its way: the
/// art slot, a title bar, two tags and two file rows, pulsing like the list's.
fn detail_skeleton(ui: &mut egui::Ui, t: Tokens) {
    let width = ui.available_width();
    let fill = t.muted.gamma_multiply(super::motion::pulse(ui));
    // A game with one row of tags.
    let height = NAME_LINE + TAGS_MARGIN + TAG_HEIGHT + STATUS_MARGIN + STATUS_LINE;
    let (header, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let art = Rect::from_min_size(
        egui::pos2(header.left(), header.top() + (height - 64.0) / 2.0),
        egui::vec2(64.0, 64.0),
    );
    let left = art.right() + 16.0;
    // `.bar { height: .75em; vertical-align: middle }` inside each line box.
    let mut bars = vec![Rect::from_min_size(
        egui::pos2(left, header.top() + (NAME_LINE - 21.0) / 2.0),
        egui::vec2(220.0_f32.min(width - 80.0), 21.0),
    )];
    let tags_top = header.top() + NAME_LINE + TAGS_MARGIN;
    bars.push(Rect::from_min_size(
        egui::pos2(left, tags_top),
        egui::vec2(64.0, TAG_HEIGHT),
    ));
    bars.push(Rect::from_min_size(
        egui::pos2(left + 64.0 + TAG_GAP, tags_top),
        egui::vec2(80.0, TAG_HEIGHT),
    ));
    let painter = ui.painter().clone();
    painter.rect_filled(art, tokens::R, fill);

    ui.add_space(32.0);
    let row_h = 13.0 * 1.4 + 20.0;
    let (section, _) = ui.allocate_exact_size(
        egui::vec2(width, SECTION_HEAD + 2.0 * row_h + 3.0),
        Sense::hover(),
    );
    let files = Rect::from_min_max(
        egui::pos2(section.left(), section.top() + SECTION_HEAD),
        section.max,
    );
    painter.rect(
        files,
        tokens::R,
        t.surface,
        Stroke::new(1.0, t.border),
        StrokeKind::Inside,
    );
    for (index, bar_w) in [160.0, 120.0].into_iter().enumerate() {
        let top = files.top() + 1.0 + index as f32 * (row_h + 1.0);
        if index > 0 {
            painter.hline(
                files.left() + 1.0..=files.right() - 1.0,
                top - 0.5,
                Stroke::new(1.0, t.border),
            );
        }
        bars.push(Rect::from_center_size(
            egui::pos2(files.left() + 17.0 + bar_w / 2.0, top + row_h / 2.0),
            egui::vec2(bar_w, 13.0 * 0.75),
        ));
    }
    for bar in &bars {
        painter.rect_filled(*bar, tokens::R_SM, fill);
    }
    #[cfg(test)]
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            Id::new("wide-detail-skeleton"),
            SkeletonRects {
                art,
                bars: bars.len(),
            },
        )
    });
}

/// Where the last skeleton put its art and how many bars it drew.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct SkeletonRects {
    art: Rect,
    bars: usize,
}

#[cfg(test)]
fn detail_skeleton_rects(ctx: &egui::Context) -> SkeletonRects {
    ctx.data(|data| data.get_temp::<SkeletonRects>(Id::new("wide-detail-skeleton")))
        .expect("a skeleton was painted")
}

/// `.blank { display: grid; place-items: center; text-align: center }`: the title,
/// the copy and the `.steps` list as one block, as wide as its widest child and
/// centred in the pane; the steps stay left-aligned inside it.
fn blank_detail(ui: &mut egui::Ui, rect: Rect, loading: bool, t: Tokens) {
    let ctx = ui.ctx().clone();
    let title = if loading {
        "Getting Discord’s game list"
    } else {
        "Pick the game from your quest"
    };
    let description = if loading {
        "This only takes a moment."
    } else {
        "Discord will think it’s running."
    };
    // `.blank h2 { font-size: 20px; letter-spacing: -0.01em; margin-bottom: 4px }`
    // inside `.detail h2 { font: 600 …/1.15 }`.
    let mut title_job = tokens::text(&ctx, title, 20.0, Weight::SemiBold, t.fg, -0.01);
    title_job.sections[0].format.line_height = Some(20.0 * 1.15);
    let mut copy_job = tokens::text(&ctx, description, 14.0, Weight::Regular, t.text, 0.0);
    copy_job.sections[0].format.line_height = Some(21.0);
    let steps: [LayoutJob; 3] = [
        step_job(
            &ctx,
            &[("Search for the game your quest asks for", false)],
            t,
        ),
        step_job(
            &ctx,
            &[("Press ", false), ("Play", true), (" below", false)],
            t,
        ),
        step_job(
            &ctx,
            &[("Leave it running until the quest is done", false)],
            t,
        ),
    ];
    let measure = |job: &LayoutJob| {
        ctx.fonts_mut(|fonts| fonts.layout_job(job.clone()))
            .size()
            .x
    };
    let steps_w = steps.iter().map(measure).fold(0.0_f32, f32::max) + 36.0;
    let block_w = measure(&title_job).max(measure(&copy_job)).max(steps_w);
    // h2, 4, p, `.steps { margin-top: 24px }`, three 24 px rows 12 px apart.
    let block_h = 20.0 * 1.15 + 4.0 + 21.0 + 24.0 + 3.0 * 24.0 + 2.0 * 12.0;
    let left = rect.center().x - block_w / 2.0;
    // `.blank { height: 100% }` fills `.detail`'s content box, inside its 32 px top
    // and the centre pane's 120 px bottom padding.
    let content_middle = (rect.top() + 32.0 + rect.bottom() - 120.0) / 2.0;
    let mut y = content_middle - block_h / 2.0;

    let mut line = |ui: &mut egui::Ui, job: LayoutJob, height: f32, salt: &str| {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    egui::pos2(left, y),
                    egui::vec2(block_w, height),
                ))
                .id_salt(salt)
                .layout(Layout::top_down(Align::Center)),
        );
        child.add(egui::Label::new(job).selectable(false));
        y += height;
    };
    line(ui, title_job, 20.0 * 1.15 + 4.0, "blank-title");
    line(ui, copy_job, 21.0 + 24.0, "blank-copy");
    for (number, job) in steps.into_iter().enumerate() {
        let circle = Rect::from_min_size(egui::pos2(left, y), egui::vec2(24.0, 24.0));
        ui.painter()
            .circle(circle.center(), 11.5, t.surface, Stroke::new(1.0, t.border));
        ui.painter().text(
            circle.center(),
            Align2::CENTER_CENTER,
            (number + 1).to_string(),
            tokens::font(&ctx, 12.0, Weight::SemiBold),
            t.fg,
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    egui::pos2(left + 36.0, y),
                    egui::pos2(left + block_w, y + 24.0),
                ))
                .id_salt(("blank-step", number))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.add(egui::Label::new(job).selectable(false));
        y += 24.0 + 12.0;
    }
}

/// A `.steps li` line: 14 px `--text`, with `<strong>` runs in 600 `--fg`.
fn step_job(ctx: &egui::Context, runs: &[(&str, bool)], t: Tokens) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (text, strong) in runs {
        let (weight, color) = if *strong {
            (Weight::SemiBold, t.fg)
        } else {
            (Weight::Regular, t.text)
        };
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: tokens::font(ctx, 14.0, weight),
                color,
                line_height: Some(21.0),
                ..Default::default()
            },
        );
    }
    job
}

/// `.tag { font-size: 12px; letter-spacing: 0.02em; padding: 2px 8px; border: 1px;
/// border-radius: var(--r-sm); background: var(--muted) }` on the body's 1.5 line:
/// 18 + 4 + 2 = 24 px.
const TAG_HEIGHT: f32 = 18.0 + TAG_PAD_Y * 2.0 + 2.0;
const TAG_GAP: f32 = 6.0;
const TAG_PAD_X: f32 = 8.0;
const TAG_PAD_Y: f32 = 2.0;

/// The pills of `.tags`, wrapped at `TAG_GAP`, measured before the header is
/// allocated so a second line pushes the status down instead of overlapping it.
struct Tags {
    pills: Vec<(Rect, std::sync::Arc<egui::Galley>)>,
    height: f32,
}

impl Tags {
    fn paint(&self, ui: &egui::Ui, origin: egui::Pos2, t: Tokens) {
        let painter = ui.painter();
        for (index, (pill, galley)) in self.pills.iter().enumerate() {
            let pill = pill.translate(origin.to_vec2());
            painter.rect(
                pill,
                tokens::R_SM,
                t.muted,
                Stroke::new(1.0, t.border),
                StrokeKind::Inside,
            );
            painter.galley(
                egui::pos2(
                    pill.left() + 1.0 + TAG_PAD_X,
                    pill.center().y - galley.size().y / 2.0,
                ),
                galley.clone(),
                t.text,
            );
            // `<span class="tag">`: each tag is read out.
            let node = ui.interact(pill, Id::new(("wide-detail-tag", index)), Sense::hover());
            let text = galley.job.text.clone();
            node.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &text));
        }
    }
}

fn tag_layout(ctx: &egui::Context, themes: &[String], width: f32) -> Tags {
    let mut pills = Vec::with_capacity(themes.len());
    let (mut x, mut y) = (0.0_f32, 0.0_f32);
    for theme in themes {
        // Build the job before locking the fonts: `tokens::text` lays out too.
        let job = tokens::text(
            ctx,
            theme,
            12.0,
            Weight::Regular,
            egui::Color32::PLACEHOLDER,
            0.02,
        );
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let pill_width = galley.size().x + TAG_PAD_X * 2.0 + 2.0;
        if x > 0.0 && x + pill_width > width {
            x = 0.0;
            y += TAG_HEIGHT + TAG_GAP;
        }
        pills.push((
            Rect::from_min_size(egui::pos2(x, y), egui::vec2(pill_width, TAG_HEIGHT)),
            galley,
        ));
        x += pill_width + TAG_GAP;
    }
    Tags {
        height: if pills.is_empty() {
            0.0
        } else {
            y + TAG_HEIGHT
        },
        pills,
    }
}

/// The prototype's `unsafe()`: `/[<>"\\|*?~]/` or a `..` step in the path.
fn unsafe_name(name: &str) -> bool {
    name.chars()
        .any(|ch| matches!(ch, '<' | '>' | '"' | '\\' | '|' | '*' | '?' | '~'))
        || name.contains("..")
}

/// Whether the core's detail text marks `name` with `flag` (`(launching)` or
/// `(rejected:`).
fn file_flag(details: &str, name: &str, flag: &str) -> bool {
    details
        .lines()
        .filter_map(|line| {
            line.strip_prefix(" - ")?
                .strip_prefix(name)?
                .strip_prefix("  ")
        })
        .any(|note| note.starts_with(flag))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;
    use crate::state::{AppDirs, AppState};
    use crate::ui::test_support;
    use eframe::egui::{Key, accesskit::Role};
    use egui_kittest::kittest::{NodeT, Queryable};

    const WIDE: eframe::egui::Vec2 = eframe::egui::vec2(1280.0, 800.0);

    /// The whole app at 60 fps with motion on.
    fn motion_harness(
        state: AppState,
        size: eframe::egui::Vec2,
    ) -> egui_kittest::Harness<'static, test_support::App> {
        let harness = egui_kittest::Harness::builder()
            .with_size(size)
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, app: &mut test_support::App| {
                    crate::app::draw(ui, &mut app.state, &mut app.logs)
                },
                test_support::App::new(state),
            );
        crate::theme::apply(&harness.ctx);
        harness
    }

    fn running_row(state: &AppState, index: usize) -> forger_core::supervisor::Row {
        forger_core::supervisor::Row {
            game_id: state.game_id(index).unwrap().to_owned(),
            name: state.game_name(index).to_owned(),
            pid: 0,
            elapsed: std::time::Duration::from_secs(5),
        }
    }

    fn index_of(state: &AppState, name: &str) -> usize {
        (0..state.catalog.as_ref().unwrap().len())
            .find(|&index| state.game_name(index) == name)
            .unwrap()
    }

    fn tf2_state() -> AppState {
        let mut state = test_support::catalog_state();
        let index = index_of(&state, "Team Fortress 2");
        state.select_game(index);
        state
    }

    fn panels_of(harness: &egui_kittest::Harness<'static, test_support::App>) -> Panels {
        harness
            .ctx
            .data(|data| data.get_temp::<Panels>(Id::new("wide-panel-state")))
            .expect("the wide layout ran")
    }

    /// The detail pane's `h2`, not the list row of the same name.
    fn detail_name(
        harness: &egui_kittest::Harness<'static, test_support::App>,
        name: &str,
    ) -> eframe::egui::Rect {
        harness
            .query_all_by_role_and_label(Role::Label, name)
            .max_by(|a, b| a.rect().height().total_cmp(&b.rect().height()))
            .expect("the detail heading")
            .rect()
    }

    // ---------- Audit 18 and 20: the wide layout and its motion ----------

    #[test]
    fn wide_running_count_opens_pane_and_keys_still_work() {
        let mut state = tf2_state();
        state.rows.push(running_row(&state, 0));
        state.rows.push(running_row(&state, 1));
        state.prefs.auto_open_running = false;
        let mut harness = test_support::harness_for(state, WIDE);
        harness.run_steps(3);
        assert!(!panels_of(&harness).running_open);
        harness.get_by_label("2 running").click();
        harness.run_steps(2);
        assert!(panels_of(&harness).running_open, "the count opens the pane");
        assert!(
            !harness.state().state.running_open,
            "the portrait flag is consumed"
        );
        harness.key_press(Key::Slash);
        harness.run_steps(2);
        assert!(
            harness
                .query_all_by_role(Role::TextInput)
                .next()
                .unwrap()
                .is_focused(),
            "`/` still reaches the search"
        );
    }

    #[test]
    fn wide_search_shortcuts_reopen_games_and_focus_the_field() {
        for (modifiers, key) in [
            (egui::Modifiers::NONE, Key::Slash),
            (egui::Modifiers::CTRL, Key::K),
            (egui::Modifiers::COMMAND, Key::F),
        ] {
            let mut state = tf2_state();
            state.rows.push(running_row(&state, 0));
            state.rows.push(running_row(&state, 1));
            state.prefs.auto_open_running = false;
            let mut harness = test_support::harness_for(state, WIDE);
            harness.run_steps(3);
            harness.get_by_label("Collapse games").click();
            harness.run_steps(4);
            assert!(!panels_of(&harness).library_open);
            harness.get_by_label("2 running").click();
            harness.run_steps(4);
            assert!(panels_of(&harness).running_open);

            harness.key_press_modifiers(modifiers, key);
            harness.run_steps(4);
            assert!(panels_of(&harness).library_open, "{key:?} must open Games");
            let search = harness.query_all_by_role(Role::TextInput).next().unwrap();
            assert!(search.is_focused(), "{key:?} must focus search");
            search.type_text("rounds");
            harness.run_steps(2);
            assert_eq!(harness.state().state.query, "rounds");
        }
    }

    #[test]
    fn wide_pane_closes_when_last_game_stops() {
        for collapse_games in [false, true] {
            let mut state = tf2_state();
            state.rows.push(running_row(&state, 0));
            let mut harness = test_support::harness_for(state, WIDE);
            harness.run_steps(3);
            assert!(panels_of(&harness).running_open, "autoRunning opens it");
            if collapse_games {
                harness.get_by_label("Collapse games").click();
                harness.run_steps(4);
            }
            harness.state_mut().state.rows.clear();
            harness.run_steps(4);
            assert!(!panels_of(&harness).running_open);
            if collapse_games {
                assert!(harness.get_by_label("Expand games").is_focused());
            } else {
                assert!(
                    harness
                        .query_all_by_role(Role::TextInput)
                        .next()
                        .unwrap()
                        .is_focused()
                );
            }
            harness.key_press_modifiers(egui::Modifiers::CTRL, Key::K);
            harness.run_steps(4);
            let search = harness.query_all_by_role(Role::TextInput).next().unwrap();
            assert!(search.is_focused());
            search.type_text("rounds");
            harness.run_steps(2);
            assert_eq!(harness.state().state.query, "rounds");
        }
    }

    #[test]
    fn pane_width_animates_240ms_body_150ms_rail_80ms_delay() {
        // `--lib-cur` over `--dur-slow`, `.pane-body` opacity over `--dur-fast`, the rail
        // over `--dur` after 80 ms; `.main.dragging { transition: none }`.
        let mut harness = motion_harness(tf2_state(), WIDE);
        harness.run_steps(20);
        let open = pane_motion(&harness.ctx, Panel::Library);
        assert_eq!((open.width, open.body, open.rail), (300.0, 1.0, 0.0));
        harness.get_by_label("Collapse games").click();
        harness.run_steps(7); // ~117 ms
        let mid = pane_motion(&harness.ctx, Panel::Library);
        assert!(mid.width > RAIL_WIDTH && mid.width < 300.0, "{mid:?}");
        assert!(mid.body > 0.0 && mid.body < 1.0, "body fading: {mid:?}");
        assert!(
            mid.rail > 0.0 && mid.rail < 0.5,
            "rail after its 80 ms delay: {mid:?}"
        );
        harness.run_steps(6); // ~217 ms
        let late = pane_motion(&harness.ctx, Panel::Library);
        assert_eq!(late.body, 0.0, "body gone after 150 ms");
        assert!(late.width > RAIL_WIDTH, "width still easing: {late:?}");
        harness.run_steps(10);
        let shut = pane_motion(&harness.ctx, Panel::Library);
        assert_eq!((shut.width, shut.body, shut.rail), (RAIL_WIDTH, 0.0, 1.0));

        assert_eq!(rail_fade(0.05), 0.0, "the rail waits 80 ms");
        assert!(rail_fade(0.08 + 0.1) > 0.0 && rail_fade(0.08 + 0.1) < 1.0);
        assert_eq!(rail_fade(0.08 + 0.2), 1.0);
    }

    #[test]
    fn reset_button_and_gutter_positions() {
        let mut state = tf2_state();
        state.rows.push(running_row(&state, 0));
        let mut harness = test_support::harness_for(state, WIDE);
        harness.run_steps(3);
        let reset = harness.get_by_label("Reset panel widths").rect();
        let screen = harness.ctx.content_rect().shrink(8.0);
        assert!(
            (reset.left() - (screen.right() - 80.0)).abs() < 0.5,
            "{reset:?}"
        );
        assert!(
            (reset.top() - (screen.bottom() - 28.0)).abs() < 0.5,
            "{reset:?}"
        );
        let gutter = harness
            .get_by_role_and_label(Role::Splitter, "Running panel width")
            .rect();
        let collapse = harness.get_by_label("Collapse running games").rect();
        // `#gRun { right: calc(var(--run-cur) - 4px) }`: 5 px left of the pane edge.
        let pane_left = collapse.right() + 12.0 - 256.0;
        assert!(
            (gutter.left() - (pane_left - 5.0)).abs() < 0.5,
            "{gutter:?}"
        );
        assert_eq!(
            harness
                .get_by_role_and_label(Role::Splitter, "Running panel width")
                .accesskit_node()
                .orientation(),
            Some(eframe::egui::accesskit::Orientation::Vertical)
        );
    }

    #[test]
    fn gutter_drag_indicator_and_clamp() {
        // `.gutter.active::after { opacity: 1; scaleX(2) }`, `:hover::after { opacity: .5;
        // transition-delay: 120ms }`; the drag starts from and clamps to what is shown.
        let mut line = GutterLine::default();
        assert_eq!(line.value(0.0).0, (0.0, 1.0));
        line.retarget(GutterLine::target(true, false), 0.0, true);
        assert_eq!(line.value(0.1).0, (0.0, 1.0), "hover waits 120 ms");
        let ((hover, width), _) = line.value(0.12 + 0.15);
        assert!((hover - 0.5).abs() < 1e-4 && width == 1.0);
        line.retarget(GutterLine::target(true, true), 1.0, true);
        assert_eq!(line.value(1.0 + 0.15).0, (1.0, 2.0), "active: no delay");
        assert_eq!(dragged_width(150.0, 150.0, 80.0), Resize::Open(150.0));
        assert_eq!(dragged_width(150.0, 150.0, -100.0), Resize::Collapsed);
        assert_eq!(dragged_width(300.0, 324.0, 10.0), Resize::Open(310.0));
    }

    #[test]
    fn gutter_drag_accumulates_across_frames() {
        let mut harness = test_support::harness_for(tf2_state(), WIDE);
        harness.run_steps(3);
        let start = harness.get_by_label("Games panel width").rect().center();
        harness.hover_at(start);
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        for dx in [15.0, 35.0, 60.0] {
            harness.hover_at(start + egui::vec2(dx, 0.0));
            harness.step();
        }
        assert_eq!(harness.state().state.prefs.panel_widths[0], 360.0);
    }

    #[test]
    fn collapsed_running_rail_parity() {
        let mut state = tf2_state();
        for index in 0..10 {
            state.rows.push(running_row(&state, index));
        }
        state.prefs.auto_open_running = false;
        let mut harness = test_support::harness_for(state, WIDE);
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, "Expand running games, 10 running");
        let names: Vec<String> = harness
            .state()
            .state
            .rows
            .iter()
            .map(|row| row.name.clone())
            .collect();
        let first = harness
            .get_by_role_and_label(Role::Button, &format!("Show {}", names[0]))
            .rect();
        let second = harness
            .get_by_role_and_label(Role::Button, &format!("Show {}", names[1]))
            .rect();
        assert_eq!(first.size(), eframe::egui::vec2(44.0, 44.0));
        assert_eq!(
            second.top() - first.top(),
            48.0,
            "44 px buttons on a 48 px pitch"
        );
        harness
            .get_by_role_and_label(Role::Button, &format!("Show {}", names[9]))
            .click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().state.selected_game.as_deref(),
            Some(harness.state().state.rows[9].game_id.as_str()),
            "click selects"
        );
    }

    #[test]
    fn breakpoint_crossing_reapplies_panel_rules() {
        // `layout()` on a threshold crossing: `lib.open = true`, `run.open = wide &&
        // running && autoRunning`; `narrow = main.clientWidth < 880` without the borders.
        assert!(!is_wide_content(881.0));
        assert!(is_wide_content(882.0));
        let mut state = tf2_state();
        state.rows.push(running_row(&state, 0));
        let mut harness = test_support::harness_for(state, WIDE);
        harness.run_steps(3);
        harness.get_by_label("Collapse games").click();
        harness.get_by_label("Collapse running games").click();
        harness.run_steps(2);
        assert!(!panels_of(&harness).library_open && !panels_of(&harness).running_open);
        harness.set_size(eframe::egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness.set_size(WIDE);
        harness.run_steps(3);
        let panels = panels_of(&harness);
        assert!(panels.library_open, "the library opens again");
        assert!(
            panels.running_open,
            "and Running, with a game running and auto-open on"
        );
    }

    #[test]
    fn pane_body_keeps_240px_min() {
        // `.pane-body { width: max(100%, 240px) }`, clipped by the narrower pane.
        let mut state = tf2_state();
        state.prefs.panel_widths = [440.0, 440.0];
        state.rows.push(running_row(&state, 0));
        let mut harness = test_support::harness_for(state, eframe::egui::vec2(902.0, 700.0));
        harness.run_steps(3);
        let field = harness
            .query_all_by_role(Role::TextInput)
            .next()
            .expect("the search field")
            .rect();
        assert!(field.width() > 150.0, "laid out at 240, not 150: {field:?}");
    }

    #[test]
    fn wide_stop_button_and_running_header() {
        // The pane is the drawer's `#runBody`: header tracking, chevron, Stop at its width.
        let mut state = tf2_state();
        state.rows.push(running_row(&state, 0));
        let name = state.rows[0].name.clone();
        let mut harness = test_support::harness_for(state, WIDE);
        harness.run_steps(3);
        let stop = harness
            .get_by_role_and_label(Role::Button, &format!("Stop {name}"))
            .rect();
        assert!(stop.width() > 48.0 && stop.width() < 56.0, "{stop:?}");
        harness.get_by_role_and_label(Role::Label, "RUNNING");
        harness.get_by_role_and_label(Role::Label, "1");
    }

    #[test]
    fn wide_running_rows_animate() {
        // A stopped row leaves as a ghost in the wide pane as in the drawer.
        let mut state = tf2_state();
        state.rows.push(running_row(&state, 0));
        state.rows.push(running_row(&state, 1));
        let mut harness = motion_harness(state, WIDE);
        harness.run_steps(30);
        harness.state_mut().state.rows.remove(0);
        harness.step();
        assert!(super::super::drawer::leaving_count(&harness.ctx) == 1);
    }

    // ---------- Audit 19 and A03: the detail pane ----------

    #[test]
    fn detail_enters_with_stagger() {
        // `.detail.enter > * { animation: enter 200ms ease-out }`, the second child 30 ms
        // later, from `translateY(6px)` and transparent.
        assert_eq!(detail_enter(0.0, 0), (0.0, 6.0));
        assert_eq!(detail_enter(0.02, 1), (0.0, 6.0), "the section waits 30 ms");
        let (alpha, rise) = detail_enter(0.1, 0);
        assert!(alpha > 0.0 && alpha < 1.0 && rise > 0.0 && rise < 6.0);
        assert_eq!(detail_enter(0.23, 1), (1.0, 0.0));

        let mut harness = motion_harness(test_support::catalog_state(), WIDE);
        harness.run_steps(10);
        let index = index_of(&harness.state().state, "Team Fortress 2");
        harness.state_mut().state.select_game(index);
        harness.step();
        let first = detail_name(&harness, "Team Fortress 2").top();
        harness.run_steps(20);
        let settled = detail_name(&harness, "Team Fortress 2").top();
        assert!((first - settled - 6.0).abs() < 0.6, "{first} vs {settled}");
    }

    #[test]
    fn detail_typography() {
        // `h2 { 600 28px/1.15; letter-spacing: -0.015em }`, `.d-status { 0.01em }`,
        // `.file .badge { 0.02em }`, `.tag` 24 px border-box.
        let mut harness = test_support::harness_for(tf2_state(), WIDE);
        harness.run_steps(3);
        let ctx = harness.ctx.clone();
        let t = Tokens::new(ctx.global_style().visuals.dark_mode);
        let name = name_job(&ctx, "Team Fortress 2", t);
        assert!((name.sections[0].format.extra_letter_spacing + 0.42).abs() < 1e-3);
        assert_eq!(name.sections[0].format.line_height, Some(28.0 * 1.15));
        assert!(
            (status_job(&ctx, "x", t).sections[0]
                .format
                .extra_letter_spacing
                - 0.13)
                .abs()
                < 1e-3
        );
        assert!(
            (badge_job(&ctx, "Will use", true, t).sections[0]
                .format
                .extra_letter_spacing
                - 0.24)
                .abs()
                < 1e-3
        );
        assert_eq!(TAG_HEIGHT, 24.0);
        let head = detail_name(&harness, "Team Fortress 2");
        assert!((head.height() - 32.2).abs() < 1.0, "{head:?}");
        // Tags are announced like the prototype's `<span class="tag">`.
        let game = harness.state().state.selected_index().unwrap();
        let theme = harness
            .state()
            .state
            .catalog
            .as_ref()
            .unwrap()
            .get(game)
            .unwrap()
            .themes[0]
            .clone();
        harness.get_by_label(&theme);
    }

    #[test]
    fn detail_shows_skeleton_while_catalog_loads() {
        let ready = tf2_state();
        let id = ready.selected_game.clone();
        let mut loading = AppState::new(AppDirs::default(), None, None);
        loading.selected_game = id;
        let mut harness = test_support::harness_for(loading, WIDE);
        harness.run_steps(3);
        assert!(
            harness
                .query_by_label("Getting Discord’s game list")
                .is_none()
        );
        let skeleton = detail_skeleton_rects(&harness.ctx);
        assert!((skeleton.art.size() - Vec2::splat(64.0)).length() < 0.01);
        assert_eq!(skeleton.bars, 5, "title, two tags, two file rows");

        let mut loaded = test_support::harness_for(ready, WIDE);
        loaded.run_steps(3);
        let art = loaded
            .query_all_by_role(Role::Image)
            .map(|node| node.rect())
            .find(|rect| (rect.width() - 64.0).abs() < 0.01)
            .expect("the 64 px art");
        assert!(
            (art.min - skeleton.art.min).length() < 0.5,
            "no layout shift: {art:?} vs {:?}",
            skeleton.art
        );
    }

    #[test]
    fn files_section_starts_at_css_offset() {
        // head (89.7 px) + `.section { margin-top: 32px }`, the 11 px h3 line box and
        // its 12 px margin, then the box's 1 px border and the first 38.2 px row.
        let mut harness = test_support::harness_for(tf2_state(), WIDE);
        harness.run_steps(3);
        let head = detail_name(&harness, "Team Fortress 2");
        let heading = harness.get_by_label("Files Discord looks for").rect();
        assert!(
            (heading.top() - (head.top() + 89.7 + 32.0)).abs() < 1.0,
            "{heading:?} {head:?}"
        );
        assert!((heading.height() - 11.0).abs() < 0.5, "{heading:?}");
        let code = harness.get_by_label(">hl2.exe").rect();
        assert!(
            (code.center().y - (heading.top() + 11.0 + 12.0 + 1.0 + 19.1)).abs() < 1.0,
            "{code:?}"
        );
    }

    #[test]
    fn file_rows_are_css_height() {
        // `.file { padding: 10px 16px; border-top: 1px }` round a 13/1.4 line: 38.2 px.
        let mut harness = test_support::harness_for(tf2_state(), WIDE);
        harness.run_steps(3);
        let first = harness.get_by_label(">hl2.exe").rect();
        let second = harness.get_by_label("hl2tf.exe").rect();
        assert!(
            (second.center().y - first.center().y - 39.2).abs() < 1.0,
            "{first:?} {second:?}"
        );
        assert!(
            (first.left()
                - harness
                    .get_by_label("Files Discord looks for")
                    .rect()
                    .left()
                - 17.0)
                .abs()
                < 1.0
        );
    }

    #[test]
    fn a_rejected_safe_filename_is_not_labelled_unsafe() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rows = file_rows(
                ui.ctx(),
                &["missing.exe".to_owned(), "actual.exe".to_owned()],
                " - missing.exe  (rejected: file missing)\n - actual.exe  (launching)\n",
                400.0,
                Tokens::new(true),
            );
            assert_eq!(
                rows[0].badge.as_ref().map(|(s, _)| s.as_str()),
                Some("Skipped — unavailable")
            );
            assert_eq!(
                rows[1].badge.as_ref().map(|(s, _)| s.as_str()),
                Some("Will use")
            );
        });
    }

    #[test]
    fn blank_state_steps_on_36px_pitch() {
        // `.steps { gap: 12px }` of 24 px rows; `.blank { place-items: center }`.
        let mut harness = test_support::harness_with_catalog(WIDE);
        harness.run_steps(3);
        harness.get_by_label("Pick the game from your quest");
        let one = harness
            .get_by_label("Search for the game your quest asks for")
            .rect();
        let two = harness.get_by_label("Press Play below").rect();
        let three = harness
            .get_by_label("Leave it running until the quest is done")
            .rect();
        assert!((two.center().y - one.center().y - 36.0).abs() < 0.6);
        assert!((three.center().y - two.center().y - 36.0).abs() < 0.6);
        assert_eq!(one.left(), two.left(), "one left edge for the step texts");
        let title = harness.get_by_label("Pick the game from your quest").rect();
        let block_left = one.left() - 36.0;
        let block_right = one.right().max(three.right());
        assert!(
            ((block_left + block_right) / 2.0 - title.center().x).abs() < 1.0,
            "the steps are one centred block"
        );
    }

    #[test]
    fn layout_breakpoint_is_880_pixels() {
        assert!(!is_wide(879.99));
        assert!(is_wide(880.0));
    }

    #[test]
    fn open_panel_changes_only_the_requested_pane() {
        let mut panels = Panels::default();
        panels.open(Panel::Running, true);
        assert!(panels.library_open);
        assert!(panels.running_open);
        panels.open(Panel::Library, false);
        assert!(!panels.library_open);
        assert!(panels.running_open);
    }

    #[test]
    fn layout_caps_open_panes_to_keep_the_detail_area_usable() {
        assert_eq!(
            displayed_widths(900.0, [440.0, 440.0], true, true),
            [150.0, 150.0]
        );
        assert_eq!(
            displayed_widths(1280.0, [300.0, 256.0], true, true),
            [300.0, 256.0]
        );
    }

    #[test]
    fn wide_player_is_400_wide_and_24_pixels_above_detail_bottom() {
        let center = eframe::egui::Rect::from_min_size(
            eframe::egui::pos2(300.0, 45.0),
            eframe::egui::vec2(700.0, 711.0),
        );
        let bounds = wide_island_bounds(center);
        assert_eq!(bounds.width(), 400.0);
        // The island insets itself by `--s2`, so the rect leaves 8 px: 24 in all.
        assert_eq!(bounds.bottom(), center.bottom() - 8.0);
    }

    #[test]
    fn library_search_and_collapse_button_keep_the_prototype_gap() {
        let pane = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(300.0, 700.0),
        );
        let (field, toggle) = library_control_rects(pane);
        assert_eq!(field.left(), 16.0);
        assert_eq!(toggle.width(), 44.0);
        assert_eq!(field.right() + 8.0, toggle.left());
        assert_eq!(toggle.right(), pane.right() - 16.0);
        // `minmax(0, 1fr)`: the field takes what the toggle and the 16 px
        // padding leave, so neither edge is clipped.
        assert_eq!(field.width(), 300.0 - 16.0 - 8.0 - TOGGLE_WIDTH - 16.0);
    }

    #[test]
    fn search_field_and_collapse_button_are_both_fully_painted() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        let field = harness
            .query_all_by_role(Role::TextInput)
            .next()
            .expect("the search field")
            .rect();
        let toggle = harness.get_by_label("Collapse games").rect();
        assert!(
            field.right() <= toggle.left() - 8.0 + 0.5,
            "the field {field:?} runs under the collapse button {toggle:?}"
        );
        assert!(field.left() >= 16.0, "{field:?}");
    }

    #[test]
    fn tags_use_the_css_pill_metrics() {
        let themes = vec!["Action".to_owned(), "Comedy".to_owned()];
        let ctx = eframe::egui::Context::default();
        let mut laid_out = None;
        let _ = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
            laid_out = Some((
                tag_layout(ui.ctx(), &themes, 400.0),
                tag_layout(ui.ctx(), &themes, 40.0),
            ));
        });
        let (wide, wrapped) = laid_out.expect("a layout pass");
        assert_eq!(wide.pills.len(), 2);
        assert_eq!(wide.height, TAG_HEIGHT, "one 24 px pill row");
        for (pill, galley) in &wide.pills {
            // `font-size: 12px; line-height: 1.5; padding: 2px 8px`.
            assert_eq!(pill.height(), 24.0);
            assert_eq!(pill.width(), galley.size().x + 18.0);
        }
        assert_eq!(wide.pills[1].0.left(), wide.pills[0].0.right() + TAG_GAP);
        // A column too narrow for both pills wraps instead of overlapping.
        assert_eq!(wrapped.height, TAG_HEIGHT * 2.0 + TAG_GAP);
        assert_eq!(wrapped.pills[1].0.left(), 0.0);
        assert_eq!(wrapped.pills[1].0.top(), TAG_HEIGHT + TAG_GAP);
    }

    #[test]
    fn the_launcher_marker_is_shown_and_marked_skipped() {
        assert!(unsafe_name(">hl2.exe"));
        assert!(!unsafe_name("hl2tf.exe"));
        assert!(unsafe_name("..\\escape.exe"));
        let mut state = test_support::catalog_state();
        let index = (0..state.catalog.as_ref().unwrap().len())
            .find(|&index| state.game_name(index) == "Team Fortress 2")
            .unwrap();
        state.select_game(index);
        let mut harness = test_support::harness_for(state, eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        // The prototype renders `esc(e)` verbatim and strikes the unsafe entry.
        harness.get_by_label(">hl2.exe");
        harness.get_by_label("Skipped — unsafe name");
        harness.get_by_label("Will use");
    }

    #[test]
    fn gutter_drag_clamps_saved_width_to_240_through_440() {
        assert_eq!(dragged_width(300.0, MAX_PANE, -200.0), Resize::Collapsed);
        assert_eq!(dragged_width(300.0, MAX_PANE, -70.0), Resize::Open(240.0));
        assert_eq!(dragged_width(300.0, MAX_PANE, 200.0), Resize::Open(440.0));
    }

    #[test]
    fn keyboard_resize_uses_sixteen_pixel_steps_and_panel_direction() {
        assert_eq!(
            keyboard_resize(300.0, 440.0, true, Panel::Library, Key::ArrowRight),
            Some(Resize::Open(316.0))
        );
        assert_eq!(
            keyboard_resize(300.0, 440.0, true, Panel::Running, Key::ArrowRight),
            Some(Resize::Open(284.0))
        );
        assert_eq!(
            keyboard_resize(300.0, 440.0, false, Panel::Running, Key::ArrowLeft),
            Some(Resize::Open(240.0))
        );
    }

    #[test]
    fn keyboard_resize_respects_the_cap() {
        // `size(n)`: `Math.max(240, Math.min(aria-valuemax, n))`.
        assert_eq!(
            keyboard_resize(430.0, 300.0, true, Panel::Library, Key::ArrowRight),
            Some(Resize::Open(300.0))
        );
        assert_eq!(
            keyboard_resize(430.0, 300.0, true, Panel::Library, Key::ArrowLeft),
            Some(Resize::Open(300.0)),
            "a saved width over the cap clamps to it"
        );
    }

    // ---------- Flash sweep: wide layout parity ----------

    #[test]
    fn gutter_line_fades_out() {
        // `.gutter::after { transition: opacity, transform var(--dur-fast) var(--ease-out) }`
        // runs both ways; only the hover leg waits 120 ms.
        let mut line = GutterLine::default();
        line.retarget(GutterLine::target(true, false), 0.0, true);
        line.retarget(GutterLine::target(false, false), 1.0, true);
        let ((mid, _), animating) = line.value(1.075);
        assert!(mid > 0.0 && mid < 0.5 && animating, "{mid}");
        assert_eq!(line.value(1.15), ((0.0, 1.0), false));

        line.retarget(GutterLine::target(false, true), 2.0, true);
        line.retarget(GutterLine::target(false, false), 3.0, true);
        let ((_, width), _) = line.value(3.075);
        assert!(width > 1.0 && width < 2.0, "the 2 px line narrows: {width}");
    }

    #[test]
    fn gutter_hover_respects_reduce_motion() {
        let mut line = GutterLine::default();
        line.retarget(GutterLine::target(true, false), 0.0, false);
        assert_eq!(line.value(0.0), ((0.5, 1.0), false), "at once, no frames");

        let mut state = test_support::catalog_state();
        state.prefs.reduce_motion = true;
        let mut harness = motion_harness(state, WIDE);
        harness.run_steps(3);
        let gutter = harness
            .get_by_role_and_label(Role::Splitter, "Games panel width")
            .rect();
        harness.hover_at(gutter.center());
        harness.run_steps(2);
        let half = Tokens::new(true).fg.gamma_multiply(0.5);
        let dark = Tokens::new(false).fg.gamma_multiply(0.5);
        assert!(
            painted_rects(&harness)
                .iter()
                .any(|shape| (shape.fill == half || shape.fill == dark)
                    && (shape.rect.center().x - (gutter.left() + 4.5)).abs() < 0.5
                    && (shape.rect.width() - 1.0).abs() < 0.01),
            "the hover line is at half strength at once"
        );
    }

    fn painted_rects(
        harness: &egui_kittest::Harness<'static, test_support::App>,
    ) -> Vec<eframe::egui::epaint::RectShape> {
        fn walk(shape: &egui::Shape, out: &mut Vec<eframe::egui::epaint::RectShape>) {
            match shape {
                egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, out)),
                egui::Shape::Rect(rect) => out.push(rect.clone()),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &harness.output().shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn blank_state_centres_in_the_content_box() {
        // `.blank { height: 100%; place-items: center }` inside `.detail`'s
        // 32 px top and 120 px bottom padding.
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let mut harness = test_support::harness_ui(egui::vec2(800.0, 600.0), move |ui| {
            blank_detail(ui, rect, false, Tokens::new(true));
        });
        harness.run_steps(2);
        let title = harness.get_by_label("Pick the game from your quest").rect();
        let last = harness
            .get_by_label("Leave it running until the quest is done")
            .rect();
        let middle = (title.top() + last.center().y + 12.0) / 2.0;
        assert!(
            (middle - (32.0 + 600.0 - 120.0) / 2.0).abs() < 1.0,
            "the block is centred at {middle}"
        );
    }

    #[test]
    fn search_row_matches_the_prototype() {
        // `.search { display: grid; align-items: center; padding: 16px 16px 8px }`: the
        // 44 px toggle sets the row, and the 40 px field sits 2 px down in it.
        let mut harness = test_support::harness_for(test_support::catalog_state(), WIDE);
        harness.run_steps(3);
        let pane_top = harness
            .get_by_role_and_label(Role::Splitter, "Games panel width")
            .rect()
            .top();
        let toggle = harness.get_by_label("Collapse games").rect();
        let field = harness.get_by_role(Role::TextInput).rect();
        assert!((toggle.top() - pane_top - 16.0).abs() < 0.5, "{toggle:?}");
        assert!((field.top() - pane_top - 18.0).abs() < 0.5, "{field:?}");
        assert!((field.height() - 40.0).abs() < 0.5, "{field:?}");
    }

    #[test]
    fn collapsing_and_expanding_the_games_pane_moves_focus() {
        // The `[data-panel]` handler focuses the rail button or the pane toggle.
        let mut harness = motion_harness(test_support::catalog_state(), WIDE);
        harness.run_steps(3);
        // A keyboard-like activation also shows the focused button's caption, so
        // the buttons are found by role.
        harness
            .get_by_role_and_label(Role::Button, "Collapse games")
            .click();
        harness.run_steps(30);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Expand games")
                .is_focused()
        );
        harness
            .get_by_role_and_label(Role::Button, "Expand games")
            .click();
        harness.run_steps(30);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Collapse games")
                .is_focused()
        );
    }

    #[test]
    fn collapsing_and_expanding_the_running_pane_moves_focus() {
        let mut state = test_support::catalog_state();
        state.rows.push(running_row(&state, 0));
        let mut harness = motion_harness(state, WIDE);
        harness.run_steps(30);
        assert!(panels_of(&harness).running_open);
        let rail = "Expand running games, 1 running";
        harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .click();
        harness.run_steps(30);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, rail)
                .is_focused()
        );
        harness.get_by_role_and_label(Role::Button, rail).click();
        harness.run_steps(30);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Collapse running games")
                .is_focused()
        );
    }

    #[test]
    fn opening_the_running_pane_shows_settled_rows() {
        // The rows exist (and rose) when their games started; opening the pane
        // later only fades the pane in.
        let mut state = test_support::catalog_state();
        state.prefs.auto_open_running = false;
        state.rows.push(running_row(&state, 0));
        let name = state.rows[0].name.clone();
        let mut harness = motion_harness(state, WIDE);
        harness.run_steps(30);
        assert!(!panels_of(&harness).running_open);
        harness
            .get_by_label("Expand running games, 1 running")
            .click();
        // The body appears on the second frame; the pane slides, the row must not rise.
        harness.run_steps(4);
        let row_top = |harness: &egui_kittest::Harness<'static, test_support::App>| {
            // The Running pane is the rightmost button carrying the game's name.
            harness
                .query_all_by_role_and_label(Role::Button, &name)
                .map(|node| node.rect())
                .filter(|rect| rect.left() > WIDE.x - 300.0)
                .map(|rect| rect.top())
                .next()
                .expect("the row is in the Running pane")
        };
        let first = row_top(&harness);
        harness.run_steps(30);
        assert!(
            (row_top(&harness) - first).abs() < 0.01,
            "the row did not rise"
        );
    }

    #[test]
    fn pane_widths_persist_through_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let mut prefs = Prefs {
            panel_widths: [344.0, 272.0],
            ..Prefs::default()
        };
        prefs.save(&path).unwrap();
        prefs = Prefs::load(&path);
        assert_eq!(prefs.panel_widths, [344.0, 272.0]);
    }

    #[test]
    fn reset_restores_default_widths_and_shows_the_prototype_toast() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.prefs.panel_widths = [440.0, 240.0];
        reset_widths(&mut state);
        assert_eq!(state.prefs.panel_widths, [300.0, 256.0]);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("Panel widths reset")
        );
    }

    #[test]
    fn wide_surface_exposes_two_keyboard_operable_gutters() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        let splitters: Vec<_> = harness.query_all_by_role(Role::Splitter).collect();
        assert_eq!(splitters.len(), 2);
        harness.get_by_role_and_label(Role::Splitter, "Games panel width");
        harness.get_by_role_and_label(Role::Splitter, "Running panel width");
    }

    #[test]
    fn gutters_expose_the_rail_and_the_detail_area_cap() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        {
            let library = harness
                .get_by_role_and_label(Role::Splitter, "Games panel width")
                .accesskit_node();
            // The prototype: `valuemin` is the 48 px rail, `valuenow` the pane width.
            assert_eq!(library.numeric_value(), Some(300.0));
            assert_eq!(library.min_numeric_value(), Some(f64::from(RAIL_WIDTH)));
            assert_eq!(
                library.max_numeric_value(),
                Some(f64::from(pane_cap(1280.0, RAIL_WIDTH)))
            );
        }
        {
            let running = harness
                .get_by_role_and_label(Role::Splitter, "Running panel width")
                .accesskit_node();
            assert_eq!(running.numeric_value(), Some(f64::from(RAIL_WIDTH)));
            assert_eq!(running.max_numeric_value(), Some(f64::from(MAX_PANE)));
        }
    }

    #[test]
    fn wide_library_collapses_to_an_expandable_rail() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.state_mut().state.prefs.reduce_motion = true;
        harness.run_steps(3);
        harness.get_by_label("Collapse games").click();
        harness.run_steps(2);
        harness.get_by_label("Expand games");
        assert!(harness.query_by_label("Search games").is_none());
    }

    #[test]
    fn blank_detail_uses_the_prototype_onboarding_copy() {
        let mut harness = test_support::harness_with_catalog(eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        harness.get_by_label("Pick the game from your quest");
        harness.get_by_label("Discord will think it’s running.");
        harness.get_by_label("Search for the game your quest asks for");
        harness.get_by_label("Press Play below");
        harness.get_by_label("Leave it running until the quest is done");
    }

    #[test]
    fn selected_detail_renders_tags_status_and_executable_rows() {
        let mut state = test_support::catalog_state();
        let index = (0..state.catalog.as_ref().unwrap().len())
            .find(|&index| state.game_name(index) == "Team Fortress 2")
            .unwrap();
        state.select_game(index);
        let mut harness = test_support::harness_for(state, eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        assert!(harness.query_all_by_label("Team Fortress 2").count() >= 2);
        harness.get_by_label("Not on your Discord profile yet");
        harness.get_by_label("Files Discord looks for");
        harness.get_by_label("hl2tf.exe");
        harness.get_by_label(">hl2.exe");
        harness.get_by_label("Will use");
    }

    #[test]
    fn opening_running_pane_keeps_selected_detail_visible() {
        let mut state = test_support::catalog_state();
        let index = (0..state.catalog.as_ref().unwrap().len())
            .find(|&index| state.game_name(index) == "Team Fortress 2")
            .unwrap();
        state.select_game(index);
        state.rows.push(forger_core::supervisor::Row {
            game_id: state.game_id(index).unwrap().to_owned(),
            name: state.game_name(index).to_owned(),
            pid: 0,
            elapsed: std::time::Duration::from_secs(2),
        });
        let mut harness = test_support::harness_for(state, eframe::egui::vec2(1280.0, 800.0));
        harness.run_steps(3);
        let files = harness.get_by_label("hl2tf.exe");
        assert!(files.rect().top() > 100.0, "{:?}", files.rect());
        assert!(files.rect().bottom() < 400.0, "{:?}", files.rect());
    }
}
