//! The running-games rail (CSS `.rail`, L166–173) and the drawer it opens
//! (`.running-head`/`.run`, L309–335).

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::emath::TSTransform;
use eframe::egui::epaint::Shadow;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Id, Label, LayerId, Layout, Order, Rect,
    ScrollArea, Sense, Stroke, UiBuilder,
};
use forger_core::supervisor::Row;

use super::caption;
use super::game_art;
use super::motion::Leg;
use super::tokens::{self, DUR, DUR_FAST, DUR_SLOW, R, R_SM, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::state::AppState;

const TITLEBAR_HEIGHT: f32 = 45.0;
const STATUSBAR_HEIGHT: f32 = 44.0;
const RAIL_WIDTH: f32 = 48.0;
const DRAWER_MAX_WIDTH: f32 = 296.0;
const DRAWER_GUTTER: f32 = 56.0;
const HEADER_HEIGHT: f32 = 56.0;
/// `.run`: 1 px border, 12 px padding, the 21 px name over the 16.9 px time, and
/// back: 63.9 px.
const ROW_HEIGHT: f32 = 64.0;
/// `.run` border plus padding, on every side.
const ROW_INSET: f32 = 13.0;
/// `body { line-height: 1.5 }` at 14 px, and `.run .time { font: 500 13px/1.3 }`.
const NAME_LINE: f32 = 21.0;
const TIME_LINE: f32 = 16.9;
/// `.run .time::before { animation: pulse 1.6s ease-in-out infinite }`.
const TIMER_PULSE: f64 = 1.6;
/// `.pane-toggle { font-size: 18px }`.
const CHEVRON_SIZE: f32 = 18.0;
/// `.rail { padding: 12px 0 }`.
const RAIL_PAD: f32 = 12.0;
/// `.portrait .main:has(.player.visible) .run-list { padding-bottom: 96px }`.
const ISLAND_CLEARANCE: f32 = 96.0;

// ---------- Motion ----------
//
// The prototype animates four things in this component: a new `.run` rises
// (`@keyframes rise`, L323), a stopped row leaves while the rows under it slide
// up (`.run.leaving` L328 and the FLIP at L1169–1173), a new `.rail-run` pops
// (`@keyframes pop`, L313), and icons fly between the rail and the drawer
// (`flyRunIcons`, L1177–1201). The strip itself enters with an opacity fade and
// a `translateX(100%)` slide (L548–549).

/// `@keyframes rise { from { opacity: 0; transform: translateY(6px) } }`.
const RISE_LIFT: f32 = 6.0;
/// `.run.leaving { opacity: 0; transform: translateX(8px) }`.
const LEAVE_SHIFT: f32 = 8.0;
/// `stop()` drops the leaving row after `setTimeout(done, 180)`, so the rows
/// under it hold their place until the ghost is gone.
const LEAVE_HOLD: f64 = 0.18;
/// `@keyframes pop { from { transform: scale(.6); opacity: 0 } }`.
const POP_SCALE: f32 = 0.6;
/// `flyRunIcons`: 240 ms per icon, each start delayed by `i * 30` ms.
const FLIGHT_DUR: f64 = 0.24;
const FLIGHT_STAGGER: f64 = 0.03;
/// One row plus `.run-list { gap: var(--s1) }`.
const ROW_STEP: f32 = ROW_HEIGHT + 8.0;

/// The reduce-motion switch: `ui::draw` sets it from the pref and the OS
/// setting (`html.less-motion * { animation: none; transition: none }`).
fn motion(ctx: &egui::Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

/// Per-row animation bookkeeping. Rows are identified by game id because the
/// supervisor drops and re-adds them; their index is what the FLIP needs.
#[derive(Clone)]
struct RowTrack {
    /// When the row was first painted (`rise`).
    rise_at: f64,
    /// Position on the last painted frame, for the FLIP of the rows below.
    index: usize,
    frame: u64,
    flip: Option<Flip>,
    /// Last painted content, so a stopped row can leave as a ghost.
    name: String,
    timer: String,
    rect: Rect,
    art: Rect,
}

#[derive(Clone, Copy)]
struct Flip {
    from: usize,
    at: f64,
}

#[derive(Clone)]
struct Leaving {
    game_id: String,
    name: String,
    timer: String,
    rect: Rect,
    at: f64,
}

#[derive(Clone)]
struct IconTrack {
    rise_at: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FlightTarget {
    Drawer,
    Rail,
}

#[derive(Clone)]
struct Flight {
    game_id: String,
    name: String,
    from: Rect,
    to: Rect,
    at: f64,
    delay: f64,
    target: FlightTarget,
}

/// Everything the drawer remembers between frames, in one temp value.
#[derive(Clone, Default)]
struct Store {
    rows: BTreeMap<String, RowTrack>,
    icons: BTreeMap<String, IconTrack>,
    leaving: Vec<Leaving>,
    flights: Vec<Flight>,
    /// Where each rail icon was last painted (28 px art), for `flyRunIcons`.
    rail_rects: BTreeMap<String, Rect>,
    /// `#railRuns` in order. A stopped game's icon stays for its row's 180 ms
    /// leave: `done()` is what runs `renderRunning` and removes the button.
    rail_list: Vec<RailEntry>,
    /// The strip's column, while it is or is still finishing being on screen.
    rail: Option<RailTrack>,
    /// The header's count readout.
    count: Option<CountTrack>,
    /// Set on the frame the drawer opens; the row loop turns it into flights.
    open_flight: Option<f64>,
    /// A rail icon or drawer row was clicked: `select(g, true)` scrolls the list
    /// to the game even when it was already selected.
    follow: bool,
}

#[derive(Clone)]
struct RailEntry {
    game_id: String,
    name: String,
    /// When the game stopped; the icon goes `LEAVE_HOLD` later.
    gone: Option<f64>,
}

#[derive(Clone, Copy)]
struct RowPaint {
    dy: f32,
    alpha: f32,
}

fn motion_id() -> Id {
    Id::new("running-drawer-motion")
}

fn store_mut<R>(ctx: &egui::Context, edit: impl FnOnce(&mut Store) -> R) -> R {
    ctx.data_mut(|data| edit(data.get_temp_mut_or_default::<Store>(motion_id())))
}

fn store<R>(ctx: &egui::Context, read: impl FnOnce(&Store) -> R) -> R {
    let snapshot = ctx.data(|data| data.get_temp::<Store>(motion_id()).unwrap_or_default());
    read(&snapshot)
}

/// `@keyframes rise`, `--ease-spring`: (translateY, opacity).
fn rise_style(progress: f32) -> (f32, f32) {
    if progress >= 1.0 {
        return (0.0, 1.0);
    }
    let eased = Leg::curve(0.0, 1.0, tokens::spring).at(progress);
    (RISE_LIFT * (1.0 - eased), eased.clamp(0.0, 1.0))
}

/// `.run.leaving`, `--dur-fast` `--ease-out`: (translateX, opacity).
fn leave_style(progress: f32) -> (f32, f32) {
    let eased = Leg::curve(0.0, 1.0, tokens::ease_out).at(progress);
    (LEAVE_SHIFT * eased, 1.0 - eased)
}

/// `@keyframes pop`, `--ease-spring`: (scale, opacity). The run count plays the
/// same animation as `.bump`.
fn pop_style(progress: f32) -> (f32, f32) {
    if progress >= 1.0 {
        return (1.0, 1.0);
    }
    let eased = Leg::curve(0.0, 1.0, tokens::spring).at(progress);
    (POP_SCALE + (1.0 - POP_SCALE) * eased, eased.clamp(0.0, 1.0))
}

/// `flyRunIcons` translates and scales the icon about its top-left corner, which
/// is the same as interpolating the rect.
fn flight_rect(from: Rect, to: Rect, progress: f32) -> Rect {
    let at = |a: f32, b: f32| a + (b - a) * progress;
    Rect::from_min_size(
        egui::pos2(at(from.min.x, to.min.x), at(from.min.y, to.min.y)),
        egui::vec2(at(from.width(), to.width()), at(from.height(), to.height())),
    )
}

/// The strip's enter and exit. The 48 px column is part of the layout, so it is
/// what makes the list widen smoothly (`.portrait .main { transition:
/// grid-template-columns var(--dur) var(--ease-out) }`, L546); the strip's own
/// `translateX(100%)` and opacity follow L548–549. Both are `Leg`s so an exit
/// that is interrupted by a new game restarts from the value on screen.
#[derive(Clone, Copy)]
struct RailTrack {
    /// Whether anything runs: the layout target.
    present: bool,
    /// 0 = column collapsed, 1 = the full 48 px.
    column: Leg,
    /// `.rail { opacity }`.
    fade: Leg,
}

impl RailTrack {
    /// A window with nothing running: collapsed, invisible.
    fn collapsed() -> Self {
        Self {
            present: false,
            column: Leg::still(0.0),
            fade: Leg::still(0.0),
        }
    }

    /// Point the strip at `present`, restarting from the value on screen.
    fn to(&mut self, present: bool, now: f64, animated: bool) {
        if self.present == present {
            return;
        }
        let to = f32::from(present);
        if animated {
            self.column = Leg::start(self.column.value(now), to, DUR, tokens::ease_out, now);
            self.fade = Leg::start(self.fade.value(now), to, DUR_FAST, tokens::ease_out, now);
        } else {
            self.column = Leg::still(to);
            self.fade = Leg::still(to);
        }
        self.present = present;
    }
}

/// The header's `#runCount`: the value it shows and the `bump` it is playing.
#[derive(Clone, Copy)]
struct CountTrack {
    value: usize,
    /// `replay(rc, 'bump')` → `@keyframes pop` over `--dur` on `--ease-spring`.
    bump: Leg,
    /// The last frame the readout was painted: a change while the drawer was
    /// closed already played its bump out of sight.
    frame: u64,
}

/// The row's parts, so the live row and its leaving ghost cannot drift apart.
struct RowGeom {
    art: Rect,
    name: Rect,
    timer: Rect,
    stop: Rect,
}

/// `grid-template-columns: 32px 1fr auto; gap: 12px; align-items: center`: the art,
/// the name over the time (one block, centred), and the Stop button at its own width.
fn row_geom(rect: Rect, stop_width: f32) -> RowGeom {
    let art = Rect::from_min_size(
        egui::pos2(rect.left() + ROW_INSET, rect.center().y - 16.0),
        egui::vec2(32.0, 32.0),
    );
    let stop = Rect::from_min_size(
        egui::pos2(
            rect.right() - ROW_INSET - stop_width,
            rect.center().y - 16.0,
        ),
        egui::vec2(stop_width, 32.0),
    );
    let text_left = art.right() + 12.0;
    let text_right = stop.left() - 12.0;
    let top = rect.center().y - (NAME_LINE + TIME_LINE) / 2.0;
    RowGeom {
        art,
        name: Rect::from_min_max(
            egui::pos2(text_left, top),
            egui::pos2(text_right, top + NAME_LINE),
        ),
        // `.time { display: flex; gap: 6px }` after the 6 px `::before` dot.
        timer: Rect::from_min_max(
            egui::pos2(text_left + 12.0, top + NAME_LINE),
            egui::pos2(text_right, top + NAME_LINE + TIME_LINE),
        ),
        stop,
    }
}

/// `.btn.btn-sm` label: `600 13px`, `letter-spacing: 0.02em`.
fn stop_job(ctx: &egui::Context, color: Color32) -> LayoutJob {
    tokens::text(ctx, "Stop", 13.0, Weight::SemiBold, color, 0.02)
}

/// The Stop button's `auto` column: its label, `padding: 0 12px` and the 1 px border.
fn stop_width(ctx: &egui::Context) -> f32 {
    let job = stop_job(ctx, Color32::PLACEHOLDER);
    ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().x + 26.0
}

/// The Stop button: `--surface` easing to `--muted` under the pointer (`lit`, over
/// `.btn`'s `background .12s`), a `--text` border that snaps, and `:active
/// { transform: translateY(1px) }` eased over `.08s` (`down`).
fn paint_stop(ui: &egui::Ui, rect: Rect, hovered: bool, lit: f32, down: f32, t: Tokens) {
    let rect = rect.translate(egui::vec2(0.0, down));
    let painter = ui.painter();
    painter.rect_filled(rect, R, fade(t.surface, t.muted, lit));
    painter.rect_stroke(
        rect,
        R,
        Stroke::new(1.0, if hovered { t.text } else { t.border }),
        egui::StrokeKind::Inside,
    );
    let galley = painter.layout_job(stop_job(ui.ctx(), t.fg));
    painter.galley(rect.center() - galley.size() / 2.0, galley, t.fg);
}

/// `from` eased `k` of the way to `to`, exact at both ends.
fn fade(from: Color32, to: Color32, k: f32) -> Color32 {
    if k <= 0.0 {
        from
    } else if k >= 1.0 {
        to
    } else {
        from.lerp_to_gamma(to, k)
    }
}

/// One line, elided with `…` (`.run .name { text-overflow: ellipsis }`).
fn truncated(
    ctx: &egui::Context,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The supervisor drops a stopped row at once, but the prototype keeps it for
/// 180 ms while it fades out to the right (`.run.leaving`); this paints that
/// ghost, non-interactively, from the last frame's content.
fn paint_leaving(
    ui: &mut egui::Ui,
    state: &AppState,
    leaving: &Leaving,
    dx: f32,
    alpha: f32,
    t: Tokens,
) {
    let rect = leaving.rect.translate(egui::vec2(dx, 0.0));
    let geom = row_geom(rect, stop_width(ui.ctx()));
    let mut ghost = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    ghost.set_clip_rect(ui.clip_rect());
    ghost.set_opacity(alpha);

    let painter = ghost.painter();
    painter.rect_filled(rect, R, t.bg);
    painter.rect_stroke(
        rect,
        R,
        Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );
    game_art(&ghost, state, geom.art, &leaving.game_id, &leaving.name, t);

    let name = truncated(
        ghost.ctx(),
        &leaving.name,
        tokens::font(ghost.ctx(), 14.0, Weight::Medium),
        t.fg,
        geom.name.width(),
    );
    painter.galley(
        egui::pos2(geom.name.left(), geom.name.center().y - name.size().y / 2.0),
        name,
        t.fg,
    );
    let timer = truncated(
        ghost.ctx(),
        &leaving.timer,
        tokens::mono(13.0),
        t.text,
        geom.timer.width(),
    );
    painter.galley(
        egui::pos2(
            geom.timer.left(),
            geom.timer.center().y - timer.size().y / 2.0,
        ),
        timer,
        t.text,
    );
    painter.circle_filled(
        egui::pos2(geom.timer.left() - 9.0, geom.timer.center().y),
        3.0,
        t.fg,
    );
    paint_stop(&ghost, geom.stop, false, 0.0, 0.0, t);
}

/// The ghosts of `flyRunIcons`, painted on the tooltip layer so they travel over
/// the drawer and the rail instead of being clipped by either.
fn paint_flights(ctx: &egui::Context, state: &AppState, t: Tokens) {
    let now = ctx.input(|input| input.time);
    let flights = store_mut(ctx, |store| {
        store
            .flights
            .retain(|flight| now < flight.at + flight.delay + FLIGHT_DUR);
        store.flights.clone()
    });
    if flights.is_empty() {
        return;
    }
    let mut ui = egui::Ui::new(
        ctx.clone(),
        Id::new("running-icon-flight"),
        UiBuilder::new()
            .max_rect(ctx.content_rect())
            .layer_id(LayerId::new(Order::Tooltip, Id::new("running-icon-flight"))),
    );
    ui.set_clip_rect(ctx.content_rect());
    for flight in flights.iter().filter(|flight| now >= flight.at) {
        let progress = ((now - flight.at - flight.delay) / FLIGHT_DUR).clamp(0.0, 1.0) as f32;
        let rect = flight_rect(flight.from, flight.to, tokens::ease_out(progress));
        game_art(&ui, state, rect, &flight.game_id, &flight.name, t);
    }
    ctx.request_repaint();
}

/// `flyRunIcons(false)`: every drawer icon flies back to its rail slot when the
/// drawer starts closing. The rail icon is hidden until its ghost lands.
fn start_close_flights(ctx: &egui::Context, state: &AppState, now: f64) {
    let frame = ctx.cumulative_frame_nr();
    let rail = store(ctx, |store| store.rail_rects.clone());
    let mut flights = Vec::new();
    for (index, row) in state.rows.iter().enumerate() {
        let Some(art) = store(ctx, |store| {
            store
                .rows
                .get(&row.game_id)
                // Painted on this frame (the collapse button) or the last (Escape, scrim).
                .filter(|track| track.frame + 1 >= frame)
                .map(|track| track.art)
        }) else {
            continue;
        };
        let Some(to) = rail.get(&row.game_id).copied() else {
            continue;
        };
        flights.push(Flight {
            game_id: row.game_id.clone(),
            name: row.name.clone(),
            from: art,
            to,
            at: now,
            delay: index as f64 * FLIGHT_STAGGER,
            target: FlightTarget::Rail,
        });
    }
    store_mut(ctx, |store| store.flights = flights);
}

/// `done()` closes the drawer after the last row's leave, and its
/// `flyRunIcons(false)` flies that row's icon (shifted by the leave) back to the
/// rail slot it still has. Read before the drawer body turns the row into a ghost.
fn start_last_flights(ctx: &egui::Context, now: f64) {
    let frame = ctx.cumulative_frame_nr();
    let flights: Vec<Flight> = store(ctx, |store| {
        store
            .rows
            .iter()
            .filter(|(_, track)| track.frame + 1 >= frame)
            .filter_map(|(id, track)| {
                let to = *store.rail_rects.get(id)?;
                Some(Flight {
                    game_id: id.clone(),
                    name: track.name.clone(),
                    from: track.art.translate(egui::vec2(LEAVE_SHIFT, 0.0)),
                    to,
                    at: now + LEAVE_HOLD,
                    delay: 0.0,
                    target: FlightTarget::Rail,
                })
            })
            .collect()
    });
    store_mut(ctx, |store| store.flights.extend(flights));
}

/// The rail's icons this frame: the running games, plus the ones that stopped
/// less than `LEAVE_HOLD` ago where they were. Idempotent within a frame.
fn rail_entries(ctx: &egui::Context, state: &AppState, now: f64, animated: bool) -> Vec<RailEntry> {
    let entries = store_mut(ctx, |store| {
        let list = &mut store.rail_list;
        for entry in list.iter_mut() {
            let live = state.rows.iter().any(|row| row.game_id == entry.game_id);
            entry.gone = if live { None } else { entry.gone.or(Some(now)) };
        }
        list.retain(|entry| {
            entry
                .gone
                .is_none_or(|gone| animated && now - gone < LEAVE_HOLD)
        });
        for row in &state.rows {
            if !list.iter().any(|entry| entry.game_id == row.game_id) {
                list.push(RailEntry {
                    game_id: row.game_id.clone(),
                    name: row.name.clone(),
                    gone: None,
                });
            }
        }
        list.clone()
    });
    // Wake up when the oldest leave is over, even with nothing else moving.
    if let Some(gone) = entries
        .iter()
        .filter_map(|entry| entry.gone)
        .reduce(f64::min)
    {
        let left = (gone + LEAVE_HOLD - now).max(0.0);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    entries
}

/// Per-row `rise` and FLIP offsets for this frame, plus whether anything moved.
///
/// The supervisor drops a stopped row immediately, so a row that vanishes while
/// the drawer is open leaves a ghost behind and the rows under it keep their old
/// place for as long as the ghost lives; only then do they slide up.
fn row_paints(
    ctx: &egui::Context,
    rows: &[Row],
    now: f64,
    frame: u64,
    animated: bool,
    settle: bool,
) -> (Vec<RowPaint>, bool) {
    store_mut(ctx, |store| {
        let live: Vec<&str> = rows.iter().map(|row| row.game_id.as_str()).collect();
        let dropped: Vec<String> = store
            .rows
            .keys()
            .filter(|id| !live.contains(&id.as_str()))
            .cloned()
            .collect();
        let mut hold_until = 0.0_f64;
        for id in dropped {
            let Some(track) = store.rows.remove(&id) else {
                continue;
            };
            if animated && track.frame + 1 == frame {
                hold_until = hold_until.max(now + LEAVE_HOLD);
                store.leaving.push(Leaving {
                    game_id: id,
                    name: track.name,
                    timer: track.timer,
                    rect: track.rect,
                    at: now,
                });
            }
        }

        let mut animating = false;
        let mut paints = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let track = store
                .rows
                .entry(row.game_id.clone())
                // `.run`'s `rise` plays when the game starts, whether or not the list
                // is on screen, so a row first drawn later has already risen.
                .or_insert_with(|| RowTrack {
                    rise_at: now - row.elapsed.as_secs_f64(),
                    index,
                    frame,
                    flip: None,
                    name: row.name.clone(),
                    timer: String::new(),
                    rect: Rect::NOTHING,
                    art: Rect::NOTHING,
                });
            if settle {
                // The row was already running while the drawer was closed, so it
                // must not `rise` again when the panel opens.
                track.rise_at = now - f64::from(DUR_SLOW);
            }
            if animated && index < track.index && track.frame + 1 == frame {
                track.flip = Some(Flip {
                    from: track.index,
                    at: hold_until.max(now),
                });
            }

            let progress = ((now - track.rise_at) / f64::from(DUR_SLOW)).clamp(0.0, 1.0) as f32;
            let (mut dy, alpha) = if animated {
                animating |= progress < 1.0;
                rise_style(progress)
            } else {
                (0.0, 1.0)
            };
            if let Some(flip) = track.flip {
                let span = flip.from.saturating_sub(index) as f32 * ROW_STEP;
                if now < flip.at {
                    dy += span;
                    animating |= animated;
                } else {
                    let slide = ((now - flip.at) / f64::from(DUR)).clamp(0.0, 1.0) as f32;
                    dy += span * (1.0 - tokens::ease_out(slide));
                    if slide >= 1.0 {
                        track.flip = None;
                    } else {
                        animating |= animated;
                    }
                }
            }
            track.index = index;
            track.frame = frame;
            track.name = row.name.clone();
            track.timer = forger_core::supervisor::format_elapsed(row.elapsed);
            paints.push(RowPaint { dy, alpha });
        }
        (paints, animating)
    })
}

/// The ghosts still on screen, and drops the ones that have finished leaving.
fn leaving_views(ctx: &egui::Context, now: f64) -> Vec<Leaving> {
    store_mut(ctx, |store| {
        store
            .leaving
            .retain(|leaving| now - leaving.at < LEAVE_HOLD);
        store.leaving.clone()
    })
}

#[cfg(test)]
pub(super) fn leaving_count(ctx: &egui::Context) -> usize {
    store(ctx, |store| store.leaving.len())
}

/// `@keyframes pop` for a rail icon: (scale, opacity).
fn icon_style(ctx: &egui::Context, id: &str, now: f64, animated: bool) -> (f32, f32) {
    store_mut(ctx, |store| {
        let track = store
            .icons
            .entry(id.to_owned())
            .or_insert(IconTrack { rise_at: now });
        if !animated {
            return (1.0, 1.0);
        }
        let progress = ((now - track.rise_at) / f64::from(DUR)).clamp(0.0, 1.0) as f32;
        pop_style(progress)
    })
}

pub(super) fn rail_button_id() -> Id {
    Id::new("running-rail-button")
}

pub(super) fn collapse_button_id() -> Id {
    Id::new("running-drawer-collapse")
}

/// The icon rail on the right edge, shown while anything runs.
///
/// It is called every frame: the 48 px column belongs to the layout, so the
/// strip has to keep painting while it leaves. With nothing running and the
/// exit finished it reserves no column and paints nothing.
pub fn rail(ui: &mut egui::Ui, state: &mut AppState, t: Tokens) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let animated = motion(&ctx);
    // The strip stays while a stopped game's icon waits for its row's leave.
    let present = !rail_entries(&ctx, state, now, animated).is_empty();
    if running_emptied(&ctx, state) && state.running_open {
        // `renderAll` closes the drawer from the last `done()`, after the stopped
        // row's 180 ms leave; without motion it closes at once.
        if animated {
            start_last_flights(&ctx, now);
        }
        begin_close(&ctx, state, if animated { LEAVE_HOLD } else { 0.0 });
    }
    if !state.running_open {
        // The drawer is gone; its flying icons still need painting, also after
        // the strip itself has left.
        paint_flights(&ctx, state, t);
    }
    let (column, alpha, animating) = store_mut(&ctx, |store| {
        let track = store.rail.get_or_insert_with(RailTrack::collapsed);
        track.to(present, now, animated);
        (
            track.column.value(now),
            track.fade.value(now),
            track.column.running(now) || track.fade.running(now),
        )
    });
    if animating {
        ctx.request_repaint();
    }
    let width = RAIL_WIDTH * column.clamp(0.0, 1.0);
    if !present && width <= 0.0 {
        return;
    }

    // Icons that left the rail keep their pop time no longer.
    store_mut(&ctx, |store| {
        let Store {
            icons, rail_list, ..
        } = store;
        icons.retain(|id, _| rail_list.iter().any(|entry| entry.game_id == *id));
    });

    egui::Panel::right("native-running-rail")
        // `.portrait .main` transitions the column from 48 px to 0, so the list
        // widens with the strip instead of jumping.
        .exact_size(width.max(1.0))
        .frame(Frame::new())
        .show(ui, |ui| {
            let panel = ui.max_rect();
            ui.set_clip_rect(panel);
            // The strip fades over the list canvas, as `.portrait .running`
            // (transparent) sits over `.library`; a panel has nothing behind it.
            ui.painter().rect_filled(panel, 0, t.bg);
            // The strip keeps its 48 px and its `translateX(100%)`: anchored to
            // the column's left edge, the shrinking column is that slide.
            let strip =
                egui::Rect::from_min_size(panel.min, egui::vec2(RAIL_WIDTH, panel.height()));
            let mut strip_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(strip)
                    .layout(Layout::top_down(Align::Min)),
            );
            strip_ui.set_clip_rect(panel);
            strip_ui.set_opacity(alpha);
            // `pointer-events: none` once the strip is on its way out
            // (`disabled_alpha` is 1.0, so this only stops the interaction).
            if !present {
                strip_ui.disable();
            }
            strip_ui.painter().rect_filled(strip, 0, t.surface);
            strip_ui.painter().line_segment(
                [strip.left_top(), strip.left_bottom()],
                Stroke::new(1.0, t.border),
            );
            if rail_strip(&mut strip_ui, strip, state, t) {
                state.running_open = true;
            }
        });
}

/// The strip's content: the expand button, the divider and the running games' icons.
/// Shared by the portrait rail and the wide Running pane while it is collapsed (both are
/// `.running .rail`). True when the expand button was clicked.
pub(super) fn rail_strip(
    strip_ui: &mut egui::Ui,
    strip: Rect,
    state: &mut AppState,
    t: Tokens,
) -> bool {
    let ctx = strip_ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let animated = motion(&ctx);

    let button_rect = egui::Rect::from_min_size(
        egui::pos2(strip.left() + 2.0, strip.top() + 12.0),
        egui::vec2(44.0, 44.0),
    );
    // `running.size` still counts a stopping game until its `done()`.
    let entries = rail_entries(&ctx, state, now, animated);
    let button = strip_ui.interact(button_rect, rail_button_id(), Sense::click());
    let label = rail_label(entries.len());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    paint_icon_button(strip_ui, button_rect, &button, Icon::Running, t);
    caption::attach(&button, &rail_caption(entries.len()));
    let expand = button.clicked();

    // `.rail-runs { border-top }` spans the 44 px icons; `:empty` hides it.
    let divider_y = button_rect.bottom() + 8.0;
    if !entries.is_empty() {
        strip_ui.painter().line_segment(
            [
                egui::pos2(button_rect.left(), divider_y),
                egui::pos2(button_rect.right(), divider_y),
            ],
            Stroke::new(1.0, t.border),
        );
    }

    let mut select = None;
    let mut rects = BTreeMap::new();
    // The icon flying back from the drawer is the one you follow; the
    // rail's own copy waits hidden until the ghost lands.
    let landing: Vec<String> = store(&ctx, |store| {
        store
            .flights
            .iter()
            .filter(|flight| flight.target == FlightTarget::Rail && now >= flight.at)
            .map(|flight| flight.game_id.clone())
            .collect()
    });
    let scroll_rect = rail_scroll_rect(strip, divider_y);
    let mut child = strip_ui.new_child(
        UiBuilder::new()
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
            for row in &entries {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::click());
                let (scale, icon_alpha) = icon_style(&ctx, &row.game_id, now, animated);
                let art =
                    egui::Rect::from_center_size(rect.center(), egui::vec2(28.0, 28.0) * scale);
                let mut icon_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                icon_ui.set_clip_rect(ui.clip_rect());
                icon_ui.set_opacity(icon_alpha);
                let selected = state.selected_game.as_deref() == Some(&row.game_id);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        true,
                        selected,
                        format!("Show {}", row.name),
                    )
                });
                ctx.accesskit_node_builder(response.id, |node| {
                    node.set_selected(selected);
                });
                // `.rail button { border-radius: var(--r); cursor: pointer }` reaches these too.
                if response.hovered() {
                    icon_ui.painter().rect_filled(rect, R, t.hover);
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if response.has_focus() && widgets::focus_visible(&ctx) {
                    paint_focus_ring(&icon_ui, rect, R, t);
                }
                if selected {
                    icon_ui.painter().rect_filled(art.expand(4.0), R, t.fg);
                    icon_ui
                        .painter()
                        .rect_filled(art.expand(2.0), R_SM + 2, t.surface);
                }
                if !landing.iter().any(|waiting| waiting == &row.game_id) {
                    game_art(&icon_ui, state, art, &row.game_id, &row.name, t);
                }
                if response.clicked() {
                    select = Some(row.game_id.clone());
                }
                caption::attach(&response, &row.name);
                if animated && scale < 1.0 {
                    ctx.request_repaint();
                }
                rects.insert(row.game_id.clone(), art);
            }
        });
    store_mut(&ctx, |store| store.rail_rects = rects);
    if let Some(id) = select {
        select_id(state, &id);
        store_mut(&ctx, |store| store.follow = true);
    }
    expand
}

/// The drawer listing every running game, opened from the rail.
pub fn show(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
    let window = ctx.content_rect();
    let main = egui::Rect::from_min_max(
        egui::pos2(window.left(), window.top() + TITLEBAR_HEIGHT),
        egui::pos2(window.right(), window.bottom() - STATUSBAR_HEIGHT),
    );
    let width = DRAWER_MAX_WIDTH.min((main.width() - DRAWER_GUTTER).max(0.0));
    let (openness, scrim_alpha) = drawer_openness(ctx, state);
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
                .rect_filled(rect, 0, t.scrim.gamma_multiply(scrim_alpha));
            response
        })
        .inner;

    if scrim.clicked() {
        begin_close(ctx, state, 0.0);
    }
    if !state.settings_open
        && !state.custom_goal_open
        && ctx.input(|input| input.key_pressed(egui::Key::Escape))
    {
        begin_close(ctx, state, 0.0);
    }

    let x = main.right() - width + (width + 32.0) * (1.0 - openness);
    // The drawer's resting place, where a flying icon has to land while the
    // panel is still sliding (the prototype measures it with the transform off).
    let rest_dx = (main.right() - width) - x;
    let collapsed = egui::Area::new(Id::new("running-drawer"))
        .fixed_pos(egui::pos2(x, main.top()))
        .order(egui::Order::Foreground)
        // The slide starts outside the window on purpose; egui's default
        // constraint would snap it back to the resting place every frame.
        .constrain(false)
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
            let island = state.selected_game.is_some();
            running_body(ui, drawer, rest_dx, island, state, t)
        })
        .inner;
    if collapsed {
        begin_close(ctx, state, 0.0);
    }
    paint_flights(ctx, state, t);
}

/// `#runBody`: the header, then the running games as rows (or the empty state).
/// Shared by the portrait drawer and the wide Running pane. True when the collapse
/// button was clicked. `island`: the portrait player is showing, so the list ends
/// with its clearance.
pub(super) fn running_body(
    ui: &mut egui::Ui,
    drawer: egui::Rect,
    rest_dx: f32,
    island: bool,
    state: &mut AppState,
    t: Tokens,
) -> bool {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let frame = ctx.cumulative_frame_nr();
    let animated = motion(&ctx);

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
    let ink = toggle_chrome(ui, collapse_rect, &collapse, t);
    ui.painter().text(
        collapse_rect.center(),
        Align2::CENTER_CENTER,
        "›",
        tokens::font(ui.ctx(), CHEVRON_SIZE, Weight::Regular),
        ink,
    );
    caption::attach(&collapse, "Collapse running games");
    let collapsed = collapse.clicked();

    // `.count` sits a `gap: var(--s1)` before the toggle, as wide as its digits.
    let count = state.rows.len();
    let count_job = LayoutJob::simple_singleline(count.to_string(), tokens::mono(12.0), t.fg);
    let count_width = ctx.fonts_mut(|fonts| fonts.layout_job(count_job)).size().x;
    let count_rect = egui::Rect::from_min_max(
        egui::pos2(collapse_rect.left() - 8.0 - count_width, header.top()),
        egui::pos2(collapse_rect.left() - 8.0, header.bottom()),
    );
    // `replay(rc, 'bump')`: the number pops every time the count changes.
    let (scale, alpha, bumping) = store_mut(&ctx, |store| {
        let track = store.count.get_or_insert(CountTrack {
            value: count,
            bump: Leg::still(1.0),
            frame,
        });
        if track.value != count {
            track.value = count;
            track.bump = if animated && track.frame + 1 >= frame {
                Leg::start(0.0, 1.0, DUR, tokens::spring, now)
            } else {
                Leg::still(1.0)
            };
        }
        track.frame = frame;
        let eased = track.bump.value(now);
        (
            POP_SCALE + (1.0 - POP_SCALE) * eased,
            eased.clamp(0.0, 1.0),
            track.bump.running(now),
        )
    });
    if bumping {
        ctx.request_repaint();
    }
    // `.bump { animation: pop var(--dur) var(--ease-spring) }` scales about the
    // text's own centre, so the number stays where the layout put it.
    let transform = TSTransform::new(count_rect.center().to_vec2() * (1.0 - scale), scale);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(count_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.with_visual_transform(transform, |ui| {
                ui.multiply_opacity(alpha);
                ui.add(
                    Label::new(
                        egui::RichText::new(count.to_string())
                            .font(tokens::mono(12.0))
                            .color(t.fg),
                    )
                    .selectable(false),
                );
            });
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

    let opening = store(&ctx, |store| store.open_flight);
    let (paints, animating) =
        row_paints(&ctx, &state.rows, now, frame, animated, opening.is_some());
    if animating {
        ctx.request_repaint();
    }

    let stop_w = stop_width(&ctx);
    let keyboard = widgets::focus_visible(&ctx);
    if state.rows.is_empty() {
        // The stopped row is still leaving; `renderRunning` shows the empty state
        // only once it is gone.
        if store(&ctx, |store| store.leaving.is_empty()) {
            empty_state(&mut list_ui, t);
        }
        store_mut(&ctx, |store| store.open_flight = None);
    } else {
        let flights = store(&ctx, |store| store.flights.clone());
        let rail_rects = store(&ctx, |store| store.rail_rects.clone());
        let mut started: Vec<Flight> = Vec::new();
        let mut painted: Vec<(String, Rect, Rect)> = Vec::new();
        let mut select = None;
        let mut stop = None;
        let bar =
            super::list::AutoScrollbar::begin(&mut list_ui, t, Id::new("running-list-scrollbar"));
        let scroll = ScrollArea::vertical()
            .id_salt("running-list")
            .auto_shrink([false, false])
            .show(&mut list_ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for (index, row) in state.rows.iter().enumerate() {
                    let (slot, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), ROW_HEIGHT),
                        Sense::hover(),
                    );
                    let style = paints.get(index).copied().unwrap_or(RowPaint {
                        dy: 0.0,
                        alpha: 1.0,
                    });
                    let rect = slot.translate(egui::vec2(0.0, style.dy));
                    let geom = row_geom(rect, stop_w);
                    let mut row_ui = ui.new_child(
                        UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    row_ui.set_clip_rect(ui.clip_rect());
                    row_ui.set_opacity(style.alpha);
                    // `<li class="run">` takes clicks but no tabindex: not a tab stop,
                    // so it never shows a focus ring.
                    let response =
                        row_ui.interact(rect, Id::new(("running-row", &row.game_id)), Sense::CLICK);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::Button,
                            true,
                            state
                                .selected_running
                                .as_ref()
                                .or(state.selected_game.as_ref())
                                == Some(&row.game_id),
                            &row.name,
                        )
                    });
                    // `.run:hover { border-color }` over `--dur-fast`; `cursor: pointer`.
                    let fades = if animated { 1.0 } else { 0.0 };
                    let border = ctx.animate_bool_with_time_and_easing(
                        response.id.with("border"),
                        response.hovered(),
                        DUR_FAST * fades,
                        tokens::ease_out,
                    );
                    row_ui.painter().rect_filled(rect, R, t.bg);
                    row_ui.painter().rect_stroke(
                        rect,
                        R,
                        Stroke::new(1.0, fade(t.border, t.text, border)),
                        egui::StrokeKind::Inside,
                    );

                    let art_response = row_ui.interact(
                        geom.art,
                        Id::new(("running-art", &row.game_id)),
                        Sense::hover(),
                    );
                    art_response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Image,
                            true,
                            format!("Running game art: {}", row.name),
                        )
                    });
                    // Opening: the icon flies over from its rail slot, so the
                    // row icon stays hidden until the ghost has landed.
                    if let Some((at, from)) = opening.zip(rail_rects.get(&row.game_id)) {
                        started.push(Flight {
                            game_id: row.game_id.clone(),
                            name: row.name.clone(),
                            from: *from,
                            to: geom.art.translate(egui::vec2(rest_dx, 0.0)),
                            at,
                            delay: index as f64 * FLIGHT_STAGGER,
                            target: FlightTarget::Drawer,
                        });
                    }
                    let landing = (opening.is_some() && rail_rects.contains_key(&row.game_id))
                        || flights.iter().any(|flight| {
                            flight.game_id == row.game_id && flight.target == FlightTarget::Drawer
                        });
                    if !landing {
                        game_art(&row_ui, state, geom.art, &row.game_id, &row.name, t);
                    }

                    let stop_button = row_ui.interact(
                        geom.stop,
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
                    let lit = ctx.animate_bool_with_time(
                        stop_button.id.with("fill"),
                        stop_button.hovered(),
                        0.12 * fades,
                    );
                    let down = ctx.animate_bool_with_time(
                        stop_button.id.with("press"),
                        stop_button.is_pointer_button_down_on(),
                        0.08 * fades,
                    );
                    paint_stop(&row_ui, geom.stop, stop_button.hovered(), lit, down, t);
                    if response.hovered() || stop_button.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if stop_button.has_focus() && keyboard {
                        paint_focus_ring(&row_ui, geom.stop, R, t);
                    }

                    place_left_label(
                        &mut row_ui,
                        geom.name,
                        Label::new(
                            egui::RichText::new(&row.name)
                                .font(tokens::font(&ctx, 14.0, Weight::Medium))
                                .color(t.fg),
                        )
                        .truncate()
                        .selectable(false),
                    );

                    // A row scrolled out of the list does no pulse work at all.
                    let on_screen = row_ui.is_rect_visible(rect);
                    let pulse = if on_screen {
                        super::motion::pulse_over(&row_ui, TIMER_PULSE)
                    } else {
                        1.0
                    };
                    let timer_response = place_left_label(
                        &mut row_ui,
                        geom.timer,
                        Label::new(
                            egui::RichText::new(forger_core::supervisor::format_elapsed(
                                row.elapsed,
                            ))
                            .font(tokens::mono(13.0))
                            .color(t.text),
                        )
                        .truncate()
                        .selectable(false),
                    );
                    let dot_center =
                        egui::pos2(geom.timer.left() - 9.0, timer_response.rect.center().y);
                    let dot_rect = egui::Rect::from_center_size(dot_center, egui::vec2(6.0, 6.0));
                    let dot_response = row_ui.interact(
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
                    if on_screen {
                        row_ui
                            .painter()
                            .circle_filled(dot_center, 3.0, t.fg.gamma_multiply(pulse));
                    }

                    painted.push((row.game_id.clone(), rect, geom.art));
                    if stop_button.clicked() {
                        stop = Some(row.game_id.clone());
                    } else if response.clicked() {
                        select = Some(row.game_id.clone());
                    }
                }
                if island {
                    // `.portrait .main:has(.player.visible) .run-list { padding-bottom:
                    // 96px }`: the list's own 8 px is outside the scroll area already,
                    // and egui keeps the 8 px row gap before this space.
                    ui.add_space(ISLAND_CLEARANCE - 16.0);
                }
            });
        bar.end(
            &list_ui,
            scroll.state.offset.y,
            list_rect,
            scroll.content_size.y > scroll.inner_rect.height(),
        );
        if !started.is_empty() {
            store_mut(&ctx, |store| store.flights.extend(started));
        }
        store_mut(&ctx, |store| store.open_flight = None);
        store_mut(&ctx, |store| {
            for (id, rect, art) in painted {
                if let Some(track) = store.rows.get_mut(&id) {
                    track.rect = rect;
                    track.art = art;
                }
            }
        });
        if let Some(id) = select {
            select_id(state, &id);
            state.selected_running = Some(id);
            store_mut(&ctx, |store| store.follow = true);
        }
        if let Some(id) = stop {
            state.stop_running(&id);
        }
    }

    // A stopped row leaves as a ghost from its last frame before the rows under
    // it slide up into the gap.
    let leaving = leaving_views(&ctx, now);
    if !leaving.is_empty() {
        ctx.request_repaint();
        for ghost in &leaving {
            let progress = ((now - ghost.at) / f64::from(DUR_FAST)) as f32;
            let (dx, alpha) = leave_style(progress);
            paint_leaving(&mut list_ui, state, ghost, dx, alpha, t);
        }
    }
    collapsed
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

/// `.run-empty { padding: var(--s4) var(--s2); font-size: 13px }` with its `strong`
/// title on a 21 px line and `margin-bottom: 4px`.
fn empty_state(ui: &mut egui::Ui, t: Tokens) {
    ui.add_space(32.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let ctx = ui.ctx().clone();
        let line = |text: &str, size: f32, weight: Weight, color: Color32| {
            let mut job = tokens::text(&ctx, text, size, weight, color, 0.0);
            job.sections[0].format.line_height = Some(size * 1.5);
            Label::new(job).selectable(false)
        };
        ui.add(line("Nothing running", 14.0, Weight::Medium, t.fg));
        ui.add(line(
            "Games you start appear here with a timer.",
            13.0,
            Weight::Regular,
            t.text,
        ));
    });
}

/// `.rail button, .pane-toggle`: a `--muted` chip with `--r` corners under the
/// pointer, and a ring for keyboard focus. Returns the ink: `--hover-fg` while
/// hovered, else `--text`.
fn toggle_chrome(ui: &egui::Ui, rect: Rect, response: &egui::Response, t: Tokens) -> Color32 {
    if response.hovered() {
        ui.painter().rect_filled(rect, R, t.muted);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.has_focus() && widgets::focus_visible(ui.ctx()) {
        paint_focus_ring(ui, rect, R, t);
    }
    if response.hovered() { t.fg } else { t.text }
}

fn paint_icon_button(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    icon: Icon,
    t: Tokens,
) {
    let ink = toggle_chrome(ui, rect, response, t);
    widgets::icon(
        ui,
        egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
        icon,
        ink,
    );
}

/// `:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px }`, following
/// the control's own `radius`.
fn paint_focus_ring(ui: &egui::Ui, rect: egui::Rect, radius: u8, t: Tokens) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        radius.saturating_add(2),
        Stroke::new(2.0, t.fg),
        egui::StrokeKind::Outside,
    );
}

/// Starts the drawer's close `delay` seconds from now. A close already under way is
/// left alone (`panels.run.open` is already false in the prototype).
fn begin_close(ctx: &egui::Context, state: &AppState, delay: f64) {
    let close_at_id = Id::new("running-drawer-close-at");
    if ctx.data(|data| data.get_temp::<f64>(close_at_id)).is_some() {
        return;
    }
    let now = ctx.input(|input| input.time);
    ctx.data_mut(|data| data.insert_temp(close_at_id, now + delay));
    if motion(ctx) && state.has_running() {
        // `flyRunIcons(false)` runs before the panel starts moving, so the
        // icons travel back to the rail while the drawer slides away.
        start_close_flights(ctx, state, now);
    }
    ctx.memory_mut(|memory| {
        if state.has_running() {
            memory.request_focus(rail_button_id());
        } else {
            // The rail button leaves with the last game; the search box takes focus.
            memory.request_focus(Id::new(crate::app::SEARCH_ID));
        }
    });
    ctx.request_repaint();
}

/// The opening drawer `elapsed` seconds in: the panel's slide over `--dur-slow` and
/// the scrim's own `--dur` fade, both `--ease-out`.
fn opening_curves(elapsed: f32) -> (f32, f32) {
    (
        tokens::ease_out((elapsed / DUR_SLOW).clamp(0.0, 1.0)),
        tokens::ease_out((elapsed / DUR).clamp(0.0, 1.0)),
    )
}

/// The panel's slide and the scrim's opacity this frame, 0 closed to 1 open.
fn drawer_openness(ctx: &egui::Context, state: &mut AppState) -> (f32, f32) {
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
            return (0.0, 0.0);
        }
        ctx.request_repaint();
        let open = 1.0 - tokens::ease_out(((now - close_at) as f32 / DUR).clamp(0.0, 1.0));
        return (open, open);
    }

    let was_visible = ctx.data(|data| data.get_temp::<bool>(visible_id).unwrap_or(false));
    if !was_visible {
        ctx.data_mut(|data| {
            data.insert_temp(visible_id, true);
            data.insert_temp(open_at_id, now);
            data.insert_temp(Id::new("running-drawer-focus-on-open"), true);
        });
        if motion(ctx) {
            // The rows are painted for the first time this frame; they turn this
            // into the rail → drawer icon flight.
            store_mut(ctx, |store| store.open_flight = Some(now));
        }
    }
    if reduced {
        return (1.0, 1.0);
    }
    let open_at = ctx
        .data(|data| data.get_temp::<f64>(open_at_id))
        .unwrap_or(now);
    let elapsed = (now - open_at) as f32;
    if elapsed < DUR_SLOW {
        ctx.request_repaint();
    }
    opening_curves(elapsed)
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

/// True on the frame the last running game disappears (`hadRuns` flipping off in
/// `renderAll`). Every caller in that frame gets the same answer.
pub fn running_emptied(ctx: &egui::Context, state: &AppState) -> bool {
    let id = Id::new("running-emptied");
    let frame = ctx.cumulative_frame_nr();
    let has = state.has_running();
    ctx.data_mut(|data| {
        let (seen, had, emptied) =
            data.get_temp::<(u64, bool, bool)>(id)
                .unwrap_or((u64::MAX, has, false));
        if seen == frame {
            return emptied;
        }
        let emptied = had && !has;
        data.insert_temp(id, (frame, has, emptied));
        emptied
    })
}

/// Whether a rail icon or drawer row asked the list to scroll to the selection
/// since the last call.
pub fn take_follow(ctx: &egui::Context) -> bool {
    store_mut(ctx, |store| std::mem::take(&mut store.follow))
}

/// The rail button's `aria-label`.
fn rail_label(running: usize) -> String {
    if running == 0 {
        "Expand running games".to_owned()
    } else {
        format!("Expand running games, {running} running")
    }
}

/// The rail button's `data-caption`.
fn rail_caption(running: usize) -> String {
    if running == 0 {
        "Running games".to_owned()
    } else {
        format!("Running games · {running}")
    }
}

/// The icon stack under the divider, ending at the rail's 12 px bottom padding.
fn rail_scroll_rect(strip: Rect, divider_y: f32) -> Rect {
    Rect::from_min_max(
        egui::pos2(strip.left(), divider_y + 1.0),
        egui::pos2(strip.right(), strip.bottom() - RAIL_PAD),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use eframe::egui::accesskit::Role;
    use eframe::egui::{self, Key};
    use egui_kittest::kittest::{NodeT, Queryable};
    use forger_core::supervisor::Row;

    use super::super::test_support::{self, App};
    use super::{
        FlightTarget, LEAVE_SHIFT, POP_SCALE, RISE_LIFT, ROW_HEIGHT, ROW_STEP, Tokens, flight_rect,
        leave_style, pop_style, rise_style,
    };
    use crate::ui::motion::Leg;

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

    /// A running row for catalog entry `index`, as the supervisor would add it.
    fn extra_row(state: &crate::state::AppState, index: usize) -> Row {
        Row {
            game_id: state.game_id(index).expect("sample id").to_owned(),
            name: state.game_name(index).to_owned(),
            pid: 0,
            // A game that just started.
            elapsed: Duration::ZERO,
        }
    }

    /// 60 fps steps, so a 150–240 ms animation spans several frames.
    fn motion_harness(state: crate::state::AppState) -> egui_kittest::Harness<'static, App> {
        let harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 640.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, app: &mut App| crate::app::draw(ui, &mut app.state, &mut app.logs),
                App::new(state),
            );
        crate::theme::apply(&harness.ctx);
        harness
    }

    fn open_harness(count: usize) -> egui_kittest::Harness<'static, App> {
        let mut state = state_with_rows(count);
        state.running_open = true;
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        harness
    }

    /// The drawer's row for `name` — the list behind it is a row too.
    fn drawer_row(harness: &egui_kittest::Harness<'static, App>, name: &str) -> egui::Rect {
        harness
            .query_all_by_role_and_label(Role::Button, name)
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("the drawer row")
            .rect()
    }

    /// The drawer row's Stop: the island's Stop for the selected game has the same name.
    fn drawer_stop<'h>(
        harness: &'h egui_kittest::Harness<'static, App>,
        name: &str,
    ) -> egui_kittest::Node<'h> {
        let label = format!("Stop {name}");
        harness
            .query_all_by(move |node| {
                node.role() == Role::Button && node.label().as_deref() == Some(label.as_str())
            })
            .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .expect("the drawer row's Stop")
    }

    /// The search field spans the list, which is what the rail's column narrows.
    fn search_box(harness: &egui_kittest::Harness<'static, App>) -> egui::Rect {
        harness
            .query_all_by_role(Role::TextInput)
            .next()
            .expect("the search box")
            .rect()
    }

    /// The strip's column: 0 collapsed, 1 the full 48 px.
    fn rail_column(harness: &egui_kittest::Harness<'static, App>) -> f32 {
        let now = harness.ctx.input(|input| input.time);
        super::store(&harness.ctx, |store| {
            store.rail.map_or(0.0, |rail| rail.column.value(now))
        })
    }

    /// The strip's opacity.
    fn rail_alpha(harness: &egui_kittest::Harness<'static, App>) -> f32 {
        let now = harness.ctx.input(|input| input.time);
        super::store(&harness.ctx, |store| {
            store.rail.map_or(0.0, |rail| rail.fade.value(now))
        })
    }

    /// The count's `bump`: 0 at `scale(.6)`, 1 at the settled readout.
    fn bump_progress(harness: &egui_kittest::Harness<'static, App>) -> f32 {
        let now = harness.ctx.input(|input| input.time);
        super::store(&harness.ctx, |store| {
            store.count.map_or(1.0, |count| count.bump.value(now))
        })
    }

    fn bump_running(harness: &egui_kittest::Harness<'static, App>) -> bool {
        let now = harness.ctx.input(|input| input.time);
        super::store(&harness.ctx, |store| {
            store.count.is_some_and(|count| count.bump.running(now))
        })
    }

    /// The last frame's shapes, flattened.
    fn shapes(harness: &egui_kittest::Harness<'static, App>) -> Vec<egui::Shape> {
        fn walk(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
            match shape {
                egui::Shape::Vec(list) => list.iter().for_each(|shape| walk(shape, out)),
                other => out.push(other.clone()),
            }
        }
        let mut out = Vec::new();
        for clipped in &harness.output().shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    /// Every painted text `text`: its galley's first section and where it was drawn.
    fn texts(
        harness: &egui_kittest::Harness<'static, App>,
        text: &str,
    ) -> Vec<(egui::TextFormat, egui::Rect)> {
        shapes(harness)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => Some((
                    shape.galley.job.sections[0].format.clone(),
                    egui::Rect::from_min_size(shape.pos, shape.galley.size()),
                )),
                _ => None,
            })
            .collect()
    }

    fn rects(harness: &egui_kittest::Harness<'static, App>) -> Vec<egui::epaint::RectShape> {
        shapes(harness)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Rect(rect) => Some(rect),
                _ => None,
            })
            .collect()
    }

    fn tokens_of(harness: &egui_kittest::Harness<'static, App>) -> Tokens {
        // The theme `ui::draw` applied: (dark, reduced motion).
        let mode = harness
            .ctx
            .data(|data| data.get_temp::<(bool, bool)>(egui::Id::new("native-applied-theme")));
        Tokens::new(mode.expect("the app applied a theme").0)
    }

    /// A `:focus-visible` ring: 2 px of `--fg`, 2 px outside `rect`, following its radius.
    fn has_ring(harness: &egui_kittest::Harness<'static, App>, rect: egui::Rect) -> bool {
        let fg = tokens_of(harness).fg;
        rects(harness).iter().any(|shape| {
            shape.stroke.width == 2.0
                && shape.stroke.color == fg
                && shape.stroke_kind == egui::StrokeKind::Outside
                && (shape.rect.min - rect.expand(2.0).min).length() < 0.5
                && (shape.rect.max - rect.expand(2.0).max).length() < 0.5
        })
    }

    fn rail_button(harness: &egui_kittest::Harness<'static, App>, running: usize) -> egui::Rect {
        harness
            .get_by_role_and_label(
                Role::Button,
                &format!("Expand running games, {running} running"),
            )
            .rect()
    }

    // ---------- Audit 15: the drawer ----------

    #[test]
    fn running_emptied_is_true_on_the_frame_the_last_row_goes() {
        let ctx = egui::Context::default();
        let mut state = state_with_rows(1);
        let frame = |state: &crate::state::AppState| {
            let mut twice = (false, false);
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                twice = (
                    super::running_emptied(ui.ctx(), state),
                    super::running_emptied(ui.ctx(), state),
                );
            });
            assert_eq!(twice.0, twice.1, "one answer per frame");
            twice.0
        };
        assert!(!frame(&state));
        state.rows.clear();
        assert!(frame(&state));
        assert!(!frame(&state));
    }

    #[test]
    fn drawer_closes_when_last_game_stops() {
        // `renderAll`: the last `done()` (after the 180 ms leave) runs
        // `openPanel('run', false)`; focus goes to the search box.
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        harness.state_mut().state.rows.clear();
        harness.step();
        assert!(harness.state().state.running_open, "the row leaves first");
        assert!(
            harness.query_by_label("Nothing running").is_none(),
            "no empty state under the leaving row"
        );
        harness.run_steps(30); // 0.5 s: past the 180 ms leave and the 200 ms slide
        assert!(!harness.state().state.running_open);
        assert!(
            harness
                .query_all_by_role(Role::TextInput)
                .next()
                .expect("the search box")
                .is_focused()
        );

        let mut still_state = state_with_rows(1);
        still_state.running_open = true;
        still_state.prefs.reduce_motion = true;
        let mut still = motion_harness(still_state);
        still.run_steps(4);
        still.state_mut().state.rows.clear();
        still.step();
        assert!(
            !still.state().state.running_open,
            "closed at once without motion"
        );
    }

    #[test]
    fn chevron_is_18px_with_hover_fg_and_r8_chip() {
        let mut harness = open_harness(1);
        let t = tokens_of(&harness);
        let collapse = harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();
        let (format, _) = texts(&harness, "›").pop().expect("the chevron");
        assert_eq!(format.font_id.size, 18.0);
        assert_eq!(format.color, t.text);

        harness.hover_at(collapse.center());
        harness.run_steps(2);
        let (format, _) = texts(&harness, "›").pop().expect("the chevron");
        assert_eq!(format.color, t.fg, "--hover-fg");
        assert!(
            rects(&harness).iter().any(|shape| shape.rect == collapse
                && shape.fill == t.muted
                && shape.corner_radius == egui::CornerRadius::same(super::R)),
            "a --muted chip with --r corners"
        );
    }

    #[test]
    fn pulse_dot_uses_shared_pulse() {
        // `.run .time::before { animation: pulse 1.6s }`, `pulse { 50% { opacity: .5 } }`.
        use crate::ui::motion::pulse_at;
        assert_eq!(pulse_at(0.0, super::TIMER_PULSE), 1.0);
        assert!((pulse_at(0.8, super::TIMER_PULSE) - 0.5).abs() < 1e-4);
        let low = (0..160)
            .map(|step| pulse_at(f64::from(step) * 0.01, super::TIMER_PULSE))
            .fold(1.0_f32, f32::min);
        assert!(low >= 0.5 - 1e-4, "{low}");
    }

    #[test]
    fn count_sits_8px_before_collapse() {
        // `.running-head { padding: 0 12px 0 16px; gap: 8px }`, the count before the toggle.
        let harness = open_harness(3);
        let count = harness.get_by_role_and_label(Role::Label, "3").rect();
        let collapse = harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();
        assert!(
            (count.right() - (collapse.left() - 8.0)).abs() < 0.5,
            "{count:?} before {collapse:?}"
        );
    }

    #[test]
    fn empty_state_starts_40px_below_header() {
        // `.run-list { padding: 8px }` + `.run-empty { padding-top: var(--s4) }`; the
        // `strong` is a 21 px line with 4 px under it.
        let harness = open_harness(0);
        let collapse = harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();
        let header_bottom = collapse.center().y + super::HEADER_HEIGHT / 2.0;
        let title = harness
            .get_by_role_and_label(Role::Label, "Nothing running")
            .rect();
        let body = harness
            .get_by_role_and_label(Role::Label, "Games you start appear here with a timer.")
            .rect();
        assert!(
            (title.top() - (header_bottom + 40.0)).abs() < 0.6,
            "{title:?}"
        );
        assert!((title.height() - 21.0).abs() < 0.6, "{title:?}");
        assert!(
            (body.top() - (title.bottom() + 4.0)).abs() < 0.6,
            "{body:?}"
        );
    }

    #[test]
    fn scrim_fades_on_its_own_200ms_leg() {
        // `::before { transition: opacity var(--dur) var(--ease-out) }`, apart from the
        // panel's slide.
        let (slide, scrim) = super::opening_curves(0.1);
        assert!(
            scrim > 0.0 && scrim < 1.0 && slide < scrim,
            "{slide} {scrim}"
        );
        let (slide, scrim) = super::opening_curves(super::DUR);
        assert_eq!(scrim, 1.0);
        assert!(slide < 1.0, "the slide runs on");
        assert_eq!(super::opening_curves(super::DUR_SLOW), (1.0, 1.0));
    }

    #[test]
    fn row_geometry_matches_css() {
        // `.run { grid: 32px 1fr auto; gap: 12px; padding: 12px; border: 1px }` with the
        // 21 px name over the 16.9 px time: 63.9 px tall.
        let harness = open_harness(1);
        let name = harness.state().state.rows[0].name.clone();
        let row = drawer_row(&harness, &name);
        let stop = drawer_stop(&harness, &name).rect();
        let label = harness
            .query_all_by_role_and_label(Role::Label, &name)
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("the drawer name")
            .rect();
        let timer = harness
            .query_all_by_role_and_label(Role::Label, "00:00:05")
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("the drawer timer")
            .rect();
        assert_eq!(row.height(), ROW_HEIGHT);
        assert!(
            (label.center().y - row.top() - 23.5).abs() < 0.3,
            "{label:?} in {row:?}"
        );
        assert!(
            (timer.center().y - row.top() - 42.45).abs() < 0.3,
            "{timer:?} in {row:?}"
        );
        assert!((stop.right() - (row.right() - 13.0)).abs() < 0.01);

        let ctx = harness.ctx.clone();
        let job = super::stop_job(&ctx, egui::Color32::WHITE);
        let text = ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().x;
        assert!(
            (stop.width() - (text + 26.0)).abs() < 0.01,
            "auto width: {stop:?}"
        );
        let geom = super::row_geom(row, stop.width());
        assert_eq!(geom.name.right(), stop.left() - 12.0, "the grid gap");
    }

    #[test]
    fn stop_has_letter_spacing_and_press_offset() {
        // `.btn { letter-spacing: 0.02em }`, `.btn:active { transform: translateY(1px) }`.
        let mut harness = open_harness(1);
        let name = harness.state().state.rows[0].name.clone();
        let stop = drawer_stop(&harness, &name).rect();
        let (format, rest) = texts(&harness, "Stop").pop().expect("the Stop label");
        assert!((format.extra_letter_spacing - 0.26).abs() < 1e-4);
        harness.hover_at(stop.center());
        harness.event(egui::Event::PointerButton {
            pos: stop.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
        let (_, pressed) = texts(&harness, "Stop").pop().expect("the Stop label");
        assert!(
            (pressed.top() - rest.top() - 1.0).abs() < 0.01,
            "{pressed:?} vs {rest:?}"
        );
    }

    #[test]
    fn rows_ring_only_on_keyboard_focus() {
        // `<li class="run">` has no tabindex: a click selects it, Tab passes it by, and it
        // never draws a ring. Its Stop button rings only for keyboard focus.
        let mut harness = open_harness(1);
        let name = harness.state().state.rows[0].name.clone();
        let row = drawer_row(&harness, &name);
        harness
            .query_all_by_role_and_label(Role::Button, &name)
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("the drawer row")
            .click();
        harness.run_steps(2);
        assert!(!has_ring(&harness, row) && !has_ring(&harness, row.shrink(3.0)));

        let stop = drawer_stop(&harness, &name).rect();
        drawer_stop(&harness, &name).click();
        harness.run_steps(2);
        assert!(!has_ring(&harness, stop), "a pointer press shows no ring");

        let mut harness = open_harness(1);
        harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .focus();
        harness.run_steps(2);
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert!(
            drawer_stop(&harness, &name).is_focused(),
            "Tab goes from the toggle straight to Stop"
        );
        assert!(has_ring(&harness, stop));
    }

    #[test]
    fn escape_during_close_is_ignored() {
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        let close_at = |harness: &egui_kittest::Harness<'static, App>| {
            harness
                .ctx
                .data(|data| data.get_temp::<f64>(egui::Id::new("running-drawer-close-at")))
        };
        harness.key_press(Key::Escape);
        harness.step();
        let first = close_at(&harness).expect("closing");
        harness.run_steps(4);
        harness.key_press(Key::Escape);
        harness.step();
        assert_eq!(
            close_at(&harness),
            Some(first),
            "the slide is not restarted"
        );
    }

    // ---------- Audit 16: the rail ----------

    #[test]
    fn rail_divider_spans_44px() {
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let button = rail_button(&harness, 1);
        let y = button.bottom() + 8.0;
        let divider = shapes(&harness).into_iter().find_map(|shape| match shape {
            egui::Shape::LineSegment { points, .. }
                if (points[0].y - y).abs() < 0.6 && (points[1].y - y).abs() < 0.6 =>
            {
                Some(points)
            }
            _ => None,
        });
        let [a, b] = divider.expect("the divider under the rail button");
        assert_eq!((a.x, b.x), (button.left(), button.right()));
    }

    #[test]
    fn selected_rail_icon_has_only_the_box_shadow_ring() {
        // `box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--fg)`, no border.
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let t = tokens_of(&harness);
        let id = harness.state().state.rows[0].game_id.clone();
        let art = super::store(&harness.ctx, |store| store.rail_rects.get(&id).copied())
            .expect("the rail icon");
        let rects = rects(&harness);
        assert!(
            rects
                .iter()
                .any(|s| s.rect == art.expand(4.0) && s.fill == t.fg)
        );
        assert!(
            rects
                .iter()
                .any(|s| s.rect == art.expand(2.0) && s.fill == t.surface)
        );
        // A letter tile has its own `.tile` border, painted with its fill; nothing
        // frames the art on top.
        assert!(
            !rects.iter().any(|s| s.rect == art
                && s.fill == egui::Color32::TRANSPARENT
                && s.stroke.width > 0.0),
            "no 1 px frame over the art"
        );
    }

    #[test]
    fn rail_button_hover_is_r8_with_hover_fg_icon() {
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let t = tokens_of(&harness);
        let button = rail_button(&harness, 1);
        harness.hover_at(button.center());
        harness.run_steps(2);
        assert!(rects(&harness).iter().any(|s| s.rect == button
            && s.fill == t.muted
            && s.corner_radius == egui::CornerRadius::same(super::R)));
        let fg_ink = shapes(&harness).iter().any(|shape| match shape {
            egui::Shape::LineSegment { points, stroke } => {
                stroke.color == t.fg && button.contains(points[0])
            }
            egui::Shape::Path(path) => {
                path.stroke.color == egui::epaint::ColorMode::Solid(t.fg)
                    && path.points.iter().all(|p| button.contains(*p))
            }
            _ => false,
        });
        assert!(fg_ink, "the icon brightens to --hover-fg");
    }

    #[test]
    fn rail_rings_sit_2px_out_for_keyboard_focus_only() {
        // `:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px }`.
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let button = rail_button(&harness, 1);
        harness
            .get_by_role_and_label(Role::Button, "Expand running games, 1 running")
            .focus();
        harness.run_steps(2);
        assert!(has_ring(&harness, button));

        let name = harness.state().state.rows[0].name.clone();
        let icon = harness
            .get_by_role_and_label(Role::Button, &format!("Show {name}"))
            .rect();
        harness
            .get_by_role_and_label(Role::Button, &format!("Show {name}"))
            .click();
        harness.run_steps(2);
        assert!(!has_ring(&harness, icon), "a click shows no ring");
    }

    #[test]
    fn rail_icon_stack_stops_12px_above_the_strip_bottom() {
        let strip = egui::Rect::from_min_size(egui::pos2(352.0, 45.0), egui::vec2(48.0, 551.0));
        let scroll = super::rail_scroll_rect(strip, 109.0);
        assert_eq!(scroll.bottom(), strip.bottom() - 12.0);
        assert_eq!(scroll.top(), 110.0);
    }

    #[test]
    fn rail_button_names_and_captions_the_count() {
        assert_eq!(super::rail_label(2), "Expand running games, 2 running");
        assert_eq!(super::rail_label(0), "Expand running games");
        assert_eq!(super::rail_caption(2), "Running games · 2");
        assert_eq!(super::rail_caption(0), "Running games");

        // While the strip leaves with nothing running (after the stopped row's
        // 180 ms leave), the divider is gone too.
        let mut harness = motion_harness(state_with_rows(1));
        harness.run_steps(30);
        harness.state_mut().state.rows.clear();
        harness.run_steps(12);
        assert!(rail_column(&harness) > 0.0, "the strip is still leaving");
        let button = harness
            .get_by_role_and_label(Role::Button, "Expand running games")
            .rect();
        let y = button.bottom() + 8.0;
        assert!(!shapes(&harness).iter().any(|shape| matches!(
            shape,
            egui::Shape::LineSegment { points, .. } if (points[0].y - y).abs() < 0.6
        )));
    }

    #[test]
    fn rail_icon_caption_shows_for_keyboard_focus() {
        let mut harness = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let name = harness.state().state.rows[0].name.clone();
        let before = harness.query_all_by_label(&name).count();
        harness
            .get_by_role_and_label(Role::Button, &format!("Show {name}"))
            .focus();
        harness.run_steps(3);
        assert_eq!(harness.query_all_by_label(&name).count(), before + 1);
    }

    #[test]
    fn clicking_the_selected_rail_icon_scrolls_its_row_into_view() {
        // `select(g, true)` scrolls even when the selection does not change.
        let mut state = state_with_rows(1);
        state.selected_game = Some(state.rows[0].game_id.clone());
        let name = state.rows[0].name.clone();
        let mut harness = motion_harness(state);
        harness.run_steps(10);
        let in_list = |harness: &egui_kittest::Harness<'static, App>| {
            harness
                .query_all_by_role_and_label(Role::Button, &name)
                .any(|node| node.rect().left() < 100.0)
        };
        assert!(in_list(&harness));
        harness.hover_at(egui::pos2(150.0, 320.0));
        for (phase, delta) in [
            (egui::TouchPhase::Start, 0.0),
            (egui::TouchPhase::Move, -3000.0),
        ] {
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                phase,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.run_steps(10);
        assert!(!in_list(&harness), "scrolled away from the selected row");
        harness
            .get_by_role_and_label(Role::Button, &format!("Show {name}"))
            .click();
        harness.run_steps(10);
        assert!(in_list(&harness), "the row is back in view");
    }

    #[test]
    fn motion_curves_and_rects_match_the_prototype() {
        // rise: translateY(6px) → 0, opacity 0 → 1, spring.
        assert_eq!(rise_style(0.0), (RISE_LIFT, 0.0));
        assert_eq!(rise_style(1.0), (0.0, 1.0));
        let (dy, alpha) = rise_style(0.5);
        assert!(dy > 0.0 && dy < RISE_LIFT, "dy = {dy}");
        assert!(alpha > 0.0 && alpha < 1.0, "alpha = {alpha}");
        assert!(
            rise_style(0.35).1 > 0.35,
            "--ease-spring overshoots the linear ramp"
        );

        // .run.leaving: translateX(8px), opacity 0, --dur-fast --ease-out.
        assert_eq!(leave_style(0.0), (0.0, 1.0));
        assert_eq!(leave_style(1.0), (LEAVE_SHIFT, 0.0));
        let (dx, fade) = leave_style(0.5);
        assert!(dx > 0.0 && dx < LEAVE_SHIFT, "dx = {dx}");
        assert!(fade > 0.0 && fade < 1.0, "fade = {fade}");

        // pop: scale(.6) → 1, opacity 0 → 1, spring.
        assert_eq!(pop_style(0.0), (POP_SCALE, 0.0));
        assert_eq!(pop_style(1.0), (1.0, 1.0));
        let (scale, opacity) = pop_style(0.5);
        assert!(scale > POP_SCALE && scale < 1.0, "scale = {scale}");
        assert!(opacity > 0.0 && opacity < 1.0, "opacity = {opacity}");

        // flyRunIcons interpolates the rect (translate + scale about top-left).
        let from = egui::Rect::from_min_size(egui::pos2(300.0, 100.0), egui::vec2(28.0, 28.0));
        let to = egui::Rect::from_min_size(egui::pos2(120.0, 130.0), egui::vec2(32.0, 32.0));
        assert_eq!(flight_rect(from, to, 0.0), from);
        assert_eq!(flight_rect(from, to, 1.0), to);
        let mid = flight_rect(from, to, 0.5);
        assert!(mid.left() < from.left() && mid.left() > to.left());
        assert!(mid.width() > 28.0 && mid.width() < 32.0);

        // The strip: opacity over --dur-fast, the column (and its translateX
        // slide) over --dur.
        let lit = Leg::start(0.0, 1.0, super::DUR_FAST, super::tokens::ease_out, 10.0);
        let opened = Leg::start(0.0, 1.0, super::DUR, super::tokens::ease_out, 10.0);
        assert_eq!((lit.value(10.0), opened.value(10.0)), (0.0, 0.0));
        assert_eq!(
            (lit.value(10.2), opened.value(10.2)),
            (1.0, 1.0),
            "both legs end at the CSS end state"
        );
        let mid = lit.value(10.0 + f64::from(super::DUR_FAST) / 2.0);
        assert!(mid > 0.0 && mid < 1.0, "opacity = {mid}");
        let column_after_fade = opened.value(10.0 + f64::from(super::DUR_FAST));
        assert!(
            column_after_fade > 0.0 && column_after_fade < 1.0,
            "the column runs for 200 ms, not 150"
        );
    }

    #[test]
    fn new_row_rises_from_six_pixels_then_settles() {
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);

        let row = extra_row(&harness.state().state, 1);
        let name = row.name.clone();
        harness.state_mut().state.rows.push(row);
        harness.run_steps(1);
        let first = drawer_row(&harness, &name).top();

        harness.run_steps(4);
        let mid = drawer_row(&harness, &name).top();

        harness.run_steps(30);
        let settled = drawer_row(&harness, &name).top();

        assert!(
            (first - settled - RISE_LIFT).abs() < 0.01,
            "the row starts at translateY(6px): {}",
            first - settled
        );
        assert!(
            mid < first && mid > settled,
            "mid-rise is between the start and the end: {mid} not in ({settled}, {first})"
        );
    }

    #[test]
    fn stopped_row_leaves_then_rows_below_slide_up() {
        let mut state = state_with_rows(3);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);

        let stopped = harness.state().state.rows[0].name.clone();
        let stopped_id = harness.state().state.rows[0].game_id.clone();
        let second = harness.state().state.rows[1].name.clone();
        let stopped_rect = drawer_row(&harness, &stopped);
        let before = drawer_row(&harness, &second);

        harness.state_mut().state.rows.remove(0);
        harness.run_steps(1);

        let ghosts = super::store(&harness.ctx, |store| store.leaving.clone());
        assert_eq!(ghosts.len(), 1, "the stopped row leaves a ghost");
        assert_eq!(ghosts[0].name, stopped);
        assert_eq!(ghosts[0].game_id, stopped_id, "the ghost keeps its icon");
        assert!((ghosts[0].rect.height() - ROW_HEIGHT).abs() < 0.5);
        assert!(
            (ghosts[0].rect.top() - stopped_rect.top()).abs() < 0.5,
            "the ghost keeps the slot it last occupied"
        );

        // The rows under it hold their place while the ghost is still there.
        let held = drawer_row(&harness, &second);
        assert!(
            (held.top() - before.top()).abs() < 0.5,
            "hold: {} vs {}",
            held.top(),
            before.top()
        );

        harness.run_steps(16); // 0.27 s: past the 180 ms hold, mid-slide
        let sliding = drawer_row(&harness, &second).top();
        assert!(
            sliding < held.top() && sliding > held.top() - ROW_STEP,
            "sliding between {held:?} and one row up: {sliding}"
        );

        harness.run_steps(20);
        let settled = drawer_row(&harness, &second).top();
        assert!(
            (settled - (before.top() - ROW_STEP)).abs() < 1.0,
            "one row up: {settled} vs {}",
            before.top() - ROW_STEP
        );
        assert!(super::store(&harness.ctx, |store| store.leaving.is_empty()));
    }

    #[test]
    fn rail_icon_pops_in_when_a_game_starts() {
        let mut harness = motion_harness(state_with_rows(0));
        harness.run_steps(12);
        assert!(harness.query_by_label("Expand running games").is_none());

        let row = extra_row(&harness.state().state, 0);
        let id = row.game_id.clone();
        harness.state_mut().state.rows.push(row);
        harness.run_steps(1);

        let first = super::store(&harness.ctx, |store| store.rail_rects.get(&id).copied())
            .expect("the rail paints its icon");
        assert!(
            (first.width() - 28.0 * POP_SCALE).abs() < 0.6,
            "starts at scale(.6): {}",
            first.width()
        );
        assert!(
            harness.ctx.has_requested_repaint(),
            "the pop keeps animating"
        );

        harness.run_steps(30);
        let landed = super::store(&harness.ctx, |store| store.rail_rects.get(&id).copied())
            .expect("the rail still paints its icon");
        assert!(
            (landed.width() - 28.0).abs() < 0.1,
            "ends at scale(1): {}",
            landed.width()
        );
    }

    #[test]
    fn rail_slides_in_with_the_first_game() {
        let mut harness = motion_harness(state_with_rows(0));
        harness.run_steps(12);
        let row = extra_row(&harness.state().state, 0);
        harness.state_mut().state.rows.push(row);
        harness.run_steps(1);
        let column = rail_column(&harness);
        assert!(harness.ctx.has_requested_repaint());
        assert!(column < 0.05, "the column starts collapsed: {column}");
        assert!(
            rail_alpha(&harness) < 0.05,
            "the strip starts faded: {}",
            rail_alpha(&harness)
        );

        harness.run_steps(20); // 0.33 s
        assert_eq!(rail_column(&harness), 1.0);
        assert_eq!(rail_alpha(&harness), 1.0);

        // Reduce motion: the strip is in place on the first frame, no frames asked for.
        let mut still_state = state_with_rows(0);
        still_state.prefs.reduce_motion = true;
        let mut still = motion_harness(still_state);
        still.run_steps(12);
        let row = extra_row(&still.state().state, 0);
        still.state_mut().state.rows.push(row);
        still.run_steps(1);
        assert_eq!(rail_column(&still), 1.0, "no slide without motion");
        assert_eq!(rail_alpha(&still), 1.0);
        assert!(!still.ctx.has_requested_repaint());
    }

    #[test]
    fn the_run_count_bumps_when_it_changes() {
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        assert_eq!(
            bump_progress(&harness),
            1.0,
            "opening the drawer does not play the bump"
        );

        let row = extra_row(&harness.state().state, 1);
        harness.state_mut().state.rows.push(row);
        harness.step();
        assert_eq!(
            bump_progress(&harness),
            0.0,
            "the readout starts at scale(.6)"
        );
        assert!(harness.ctx.has_requested_repaint());

        harness.run_steps(3); // 50 ms: mid-pop
        let mid = bump_progress(&harness);
        assert!(mid > 0.0 && mid < 1.0, "mid-bump {mid}");

        harness.run_steps(20); // 0.33 s: past the 200 ms pop
        assert_eq!(bump_progress(&harness), 1.0);
        assert!(
            !bump_running(&harness),
            "a settled count has no frame of its own to ask for"
        );

        // Reduce motion: the new value is at its end state at once.
        let mut still_state = state_with_rows(1);
        still_state.prefs.reduce_motion = true;
        still_state.running_open = true;
        let mut still = motion_harness(still_state);
        still.run_steps(20);
        let row = extra_row(&still.state().state, 1);
        still.state_mut().state.rows.push(row);
        still.step();
        assert_eq!(bump_progress(&still), 1.0, "no pop without motion");
        assert!(!bump_running(&still));
        assert!(!still.ctx.has_requested_repaint());
    }

    // ---------- Flash sweep: stop sequence, clearance and motion ----------

    #[test]
    fn rail_waits_for_the_leave_before_exiting() {
        // A game stopped with the drawer closed still leaves for 180 ms: its icon
        // and the count stay in the rail until `done()`.
        let mut state = state_with_rows(2);
        state.running_open = false;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        let id = harness.state().state.rows[1].game_id.clone();
        harness.state_mut().state.rows.remove(1);
        harness.run_steps(6); // 100 ms
        assert!(super::store(&harness.ctx, |store| store
            .rail_rects
            .contains_key(&id)));
        harness.get_by_role_and_label(Role::Button, "Expand running games, 2 running");
        harness.run_steps(10); // 270 ms
        assert!(!super::store(&harness.ctx, |store| store
            .rail_rects
            .contains_key(&id)));
        harness.get_by_role_and_label(Role::Button, "Expand running games, 1 running");
    }

    #[test]
    fn last_game_icon_flies_home() {
        // `done()` runs `openPanel('run', false)`, whose `flyRunIcons(false)` flies
        // the leaving row's icon back to its rail slot.
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        let id = harness.state().state.rows[0].game_id.clone();
        harness.state_mut().state.rows.clear();
        harness.run_steps(12); // 200 ms: the leave is over, the drawer closes
        let flights = super::store(&harness.ctx, |store| store.flights.clone());
        assert!(
            flights
                .iter()
                .any(|flight| flight.game_id == id && flight.target == FlightTarget::Rail),
            "the last icon flies to the rail"
        );
    }

    #[test]
    fn count_does_not_pop_on_reopen() {
        // `renderRunning` updates `#runCount` (and plays `bump`) while the drawer is
        // closed too, so reopening shows the settled number.
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        harness.state_mut().state.running_open = false;
        harness.run_steps(20);
        let row = extra_row(&harness.state().state, 1);
        harness.state_mut().state.rows.push(row);
        harness.run_steps(20);
        harness.state_mut().state.running_open = true;
        harness.step();
        assert_eq!(bump_progress(&harness), 1.0, "no pop on reopen");
    }

    #[test]
    fn run_list_clears_the_island() {
        // `.portrait .main:has(.player.visible) .run-list { padding-bottom: 96px }`.
        let mut harness = open_harness(10);
        let last = harness.state().state.rows[9].name.clone();
        harness.hover_at(egui::pos2(250.0, 300.0));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -5000.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(4);
        // The list ends 8 px above the drawer, which ends at the status bar.
        let list_bottom = 640.0 - super::STATUSBAR_HEIGHT - 8.0;
        let row = drawer_row(&harness, &last);
        assert!(
            (row.bottom() - (list_bottom - 88.0)).abs() < 0.5,
            "the last row stops 96 px (88 more) above the list end: {row:?}"
        );
    }

    #[test]
    fn row_border_and_stop_fade() {
        // `.run { transition: border-color var(--dur-fast) }`, `.btn { transition:
        // background .12s, transform .08s }`.
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        let t = tokens_of(&harness);
        let name = harness.state().state.rows[0].name.clone();
        let row = drawer_row(&harness, &name);
        let stroke_of = |harness: &egui_kittest::Harness<'static, App>, rect: egui::Rect| {
            shapes(harness).into_iter().find_map(|shape| match shape {
                egui::Shape::Rect(shape)
                    if (shape.rect.min - rect.min).length() < 0.05
                        && shape.rect.size() == rect.size()
                        && shape.stroke.width == 1.0 =>
                {
                    Some(shape.stroke.color)
                }
                _ => None,
            })
        };
        harness.hover_at(egui::pos2(row.left() + 60.0, row.center().y));
        harness.step();
        harness.step();
        let mid = stroke_of(&harness, row).expect("the row border");
        assert!(mid != t.border && mid != t.text, "fading: {mid:?}");
        harness.run_steps(15);
        assert_eq!(stroke_of(&harness, row), Some(t.text));

        let stop = drawer_stop(&harness, &name).rect();
        let fill_of = |harness: &egui_kittest::Harness<'static, App>| {
            shapes(harness).into_iter().find_map(|shape| match shape {
                egui::Shape::Rect(shape)
                    if (shape.rect.min - stop.min).length() < 0.05
                        && shape.rect.size() == stop.size()
                        && shape.fill != egui::Color32::TRANSPARENT =>
                {
                    Some(shape.fill)
                }
                _ => None,
            })
        };
        harness.hover_at(stop.center());
        harness.step();
        harness.step();
        let fill = fill_of(&harness).expect("the Stop fill");
        assert!(fill != t.surface && fill != t.muted, "fading: {fill:?}");
    }

    #[test]
    fn offscreen_rows_skip_the_pulse() {
        // Only the rows on screen pulse their timer dot; the rest do no work.
        let harness = open_harness(30);
        let drawer_left = 400.0 - super::DRAWER_MAX_WIDTH;
        let dots = shapes(&harness)
            .into_iter()
            .filter(|shape| {
                matches!(shape, egui::Shape::Circle(c)
                    if c.radius == 3.0
                        && c.center.x > drawer_left + 40.0
                        && c.center.x < drawer_left + 80.0)
            })
            .count();
        assert!(
            dots > 0 && dots < 12,
            "{dots} timer dots painted for 30 rows"
        );
    }

    #[test]
    fn drawer_controls_show_a_pointer() {
        // `cursor: pointer` on `.rail button`, `.run`, `.btn` and `.pane-toggle`.
        let pointer = |harness: &mut egui_kittest::Harness<'static, App>, at: egui::Pos2| {
            harness.hover_at(at);
            harness.run_steps(1);
            harness.output().platform_output.cursor_icon == egui::CursorIcon::PointingHand
        };
        let mut harness = open_harness(1);
        let name = harness.state().state.rows[0].name.clone();
        let collapse = harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();
        let stop = drawer_stop(&harness, &name).rect();
        let row = drawer_row(&harness, &name);
        assert!(pointer(&mut harness, collapse.center()), "collapse");
        assert!(pointer(&mut harness, stop.center()), "stop");
        assert!(
            pointer(&mut harness, egui::pos2(row.left() + 60.0, row.center().y)),
            "row"
        );

        let mut state = state_with_rows(1);
        state.running_open = false;
        let mut harness = test_support::harness_for(state, egui::vec2(400.0, 640.0));
        harness.run_steps(3);
        let button = harness
            .get_by_role_and_label(Role::Button, "Expand running games, 1 running")
            .rect();
        let icon = harness
            .get_by_role_and_label(Role::Button, &format!("Show {name}"))
            .rect();
        assert!(pointer(&mut harness, button.center()), "rail button");
        assert!(pointer(&mut harness, icon.center()), "rail icon");
    }

    #[test]
    fn the_rail_exit_collapses_its_column() {
        // A settled window with one game running: the rail takes 48 px.
        let mut state = state_with_rows(1);
        state.running_open = false;
        let mut harness = motion_harness(state);
        harness.run_steps(40);
        let narrow = search_box(&harness);
        assert!(
            narrow.right() < 360.0,
            "the strip owns its column: the list ends at {}",
            narrow.right()
        );

        // The last game stops: its row leaves for 180 ms (`setTimeout(done, 180)`),
        // and only `done()`'s `renderRunning` empties the rail, so the strip
        // holds its column until then.
        harness.state_mut().state.rows.clear();
        harness.run_steps(9); // 150 ms
        assert_eq!(rail_column(&harness), 1.0, "the strip waits for the leave");
        assert!(
            harness.ctx.has_requested_repaint(),
            "the leave keeps animating"
        );
        harness.run_steps(4); // just past 180 ms: the exit is under way
        let early = search_box(&harness);
        assert!(
            early.right() > narrow.right(),
            "the list starts widening at once: {} vs {}",
            early.right(),
            narrow.right()
        );
        let column = rail_column(&harness);
        assert!(
            (0.05..0.98).contains(&column),
            "the column is mid-collapse just after the leave: {column}"
        );

        harness.run_steps(20); // 0.33 s: past the 200 ms exit
        let wide = search_box(&harness);
        assert!(
            (wide.right() - (narrow.right() + super::RAIL_WIDTH)).abs() < 0.5,
            "the list gains the strip's 48 px: {} vs {}",
            wide.right(),
            narrow.right()
        );
        assert_eq!(rail_column(&harness), 0.0);
        assert!(
            harness.query_by_label("Expand running games").is_none(),
            "the strip reserves no column and paints nothing once it is gone"
        );
        assert!(!harness.ctx.has_requested_repaint());

        // Reduce motion: the column is gone on the first frame.
        let mut state = state_with_rows(1);
        state.prefs.reduce_motion = true;
        let mut still = motion_harness(state);
        still.run_steps(20);
        still.state_mut().state.rows.clear();
        still.step();
        assert_eq!(rail_column(&still), 0.0);
        assert!((search_box(&still).right() - wide.right()).abs() < 0.5);
        assert!(!still.ctx.has_requested_repaint());
    }

    #[test]
    fn icons_fly_between_the_rail_and_the_drawer() {
        let state = state_with_rows(1);
        let id = state.rows[0].game_id.clone();
        let mut harness = motion_harness(state);
        harness.run_steps(30);
        let rail = super::store(&harness.ctx, |store| store.rail_rects.get(&id).copied())
            .expect("the rail paints its icon");
        assert!((rail.width() - 28.0).abs() < 0.1);

        harness.state_mut().state.running_open = true;
        harness.run_steps(1);
        let flights = super::store(&harness.ctx, |store| store.flights.clone());
        assert_eq!(flights.len(), 1, "the icon flies in when the drawer opens");
        let flight = &flights[0];
        assert_eq!(flight.target, FlightTarget::Drawer);
        assert_eq!(flight.from, rail);
        assert!((flight.to.width() - 32.0).abs() < 0.01);
        assert!(flight.to.left() < rail.left() - 10.0, "lands on the row");

        harness.run_steps(25); // 0.42 s: landed
        assert!(
            super::store(&harness.ctx, |store| store.flights.is_empty()),
            "the ghost is gone once it has landed"
        );

        harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .click();
        harness.run_steps(1);
        let flights = super::store(&harness.ctx, |store| store.flights.clone());
        assert_eq!(flights.len(), 1, "the icon flies back on close");
        let flight = &flights[0];
        assert_eq!(flight.target, FlightTarget::Rail);
        assert!((flight.from.width() - 32.0).abs() < 0.01);
        assert!((flight.to.width() - 28.0).abs() < 0.01);
        assert_eq!(flight.to, rail);
    }

    #[test]
    fn reduce_motion_jumps_to_the_end_state() {
        let mut state = state_with_rows(2);
        state.prefs.reduce_motion = true;
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(4);

        assert!(
            super::store(&harness.ctx, |store| store.flights.is_empty()),
            "no flight without motion"
        );
        let id = harness.state().state.rows[0].game_id.clone();
        let art = super::store(&harness.ctx, |store| store.rail_rects.get(&id).copied())
            .expect("the rail paints its icon");
        assert!((art.width() - 28.0).abs() < 0.1, "no pop without motion");

        let row = extra_row(&harness.state().state, 2);
        let name = row.name.clone();
        harness.state_mut().state.rows.push(row);
        harness.run_steps(1);
        let first = drawer_row(&harness, &name);
        harness.run_steps(20);
        let settled = drawer_row(&harness, &name);
        assert!(
            (first.top() - settled.top()).abs() < 0.01,
            "the row is at its final place at once"
        );

        harness.state_mut().state.rows.remove(0);
        harness.run_steps(1);
        assert!(
            super::store(&harness.ctx, |store| store.leaving.is_empty()),
            "no ghost without motion"
        );
        assert!(
            !harness.ctx.has_requested_repaint(),
            "reduce motion must not ask for animation frames"
        );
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
        let stop = drawer_stop(&harness, &name);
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
        harness
            .get_by_label("Expand running games, 1 running")
            .click();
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

        assert!(
            harness
                .get_by_label("Expand running games, 1 running")
                .is_focused()
        );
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

        assert!(
            harness
                .get_by_label("Expand running games, 1 running")
                .is_focused()
        );
    }

    #[test]
    fn rail_hidden_without_running_games() {
        let mut empty = test_support::harness_for(state_with_rows(0), egui::vec2(400.0, 640.0));
        empty.run_steps(3);
        assert!(empty.query_by_label("Expand running games").is_none());

        let mut running = test_support::harness_for(state_with_rows(1), egui::vec2(400.0, 640.0));
        running.run_steps(3);
        running.get_by_role_and_label(Role::Button, "Expand running games, 1 running");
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

    #[test]
    fn drawer_slides_in_from_the_right_edge() {
        let mut state = state_with_rows(1);
        state.running_open = true;
        let mut harness = motion_harness(state);
        harness.run_steps(1);
        let early = harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();
        harness.run_steps(30);
        let rest = harness
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();

        assert!(
            early.left() > rest.left() + 1.0,
            "the drawer starts off the right edge: {early:?} vs {rest:?}"
        );
        assert!(
            (rest.right() + 12.0 - 400.0).abs() < 0.5,
            "it rests flush against the right edge: {rest:?}"
        );

        // Reduce motion: no slide, the drawer is in place on the first frame.
        let mut still_state = state_with_rows(1);
        still_state.running_open = true;
        still_state.prefs.reduce_motion = true;
        let mut still = motion_harness(still_state);
        still.run_steps(1);
        let first = still
            .get_by_role_and_label(Role::Button, "Collapse running games")
            .rect();
        assert!(
            (first.left() - rest.left()).abs() < 0.5,
            "no slide without motion: {first:?} vs {rest:?}"
        );
    }
}
