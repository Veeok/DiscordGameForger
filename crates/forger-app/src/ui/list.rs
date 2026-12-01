//! The search field, the games list, its loading skeleton, its empty state and
//! the auto-hiding scrollbar (CSS `.search`…`.skel` L186–245, the `--sb`
//! registration L206–215 and the `Auto-hiding scrollbars` script).

use std::sync::Arc;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Id, Pos2, Rangef, Rect, Sense, Stroke, StrokeKind,
    TextEdit, Ui, Vec2,
};
use eframe::egui::epaint::text::LayoutJob;

use super::thumbnails;
use super::tokens::{self, Tokens, Weight, DUR_FAST, DUR_SLOW, R, R_SM};
use crate::app::{SEARCH_ID, SEARCH_LABEL};
use crate::state::AppState;

/// The input placeholder (markup L653).
pub(crate) const PLACEHOLDER: &str = "Search games";
/// The keyboard hint in its chip (markup L654).
pub(crate) const KBD_HINT: &str = "/";
/// `.row` height and the virtualisation step.
const ROW_H: f32 = 48.0;
/// `.row img, .ph-icon` size.
const ART: f32 = 32.0;
/// `.row` `gap`.
const GAP: f32 = 12.0;
/// `.row` `padding: 0 var(--s1)`, and `.list` `padding: 0 var(--s1) var(--s1)`.
const PAD: f32 = 8.0;
/// `.row .live-dot`.
const DOT: f32 = 8.0;
/// `.search-field` height.
const FIELD_H: f32 = 40.0;
/// `.search-field` `padding: 0 8px 0 12px`.
const FIELD_PAD_LEFT: f32 = 12.0;
const FIELD_PAD_RIGHT: f32 = 8.0;
/// `.search-field svg { width: 16px; height: 16px }`.
const MAGNIFIER: f32 = 16.0;
/// `kbd` box: 11 px line, 4 px padding top and bottom, 1 px border and a 2 px
/// bottom border.
const KBD_H: f32 = 22.0;
/// `renderSkeleton` draws nine rows.
const SKELETONS: usize = 9;
/// `.main:has(.player.visible) :is(.list, .run-list) {padding-bottom:96px}`.
const ISLAND_CLEARANCE: f32 = 96.0;
/// The prototype's `.list` spans the window with 8 px side padding, while this
/// component lives in a panel that is already inset by 16; the list bleeds that
/// inset back out so its rows start where the reference has them.
const LIST_BLEED: f32 = 16.0;
/// `.list`'s own `padding-bottom`.
const LIST_PAD_BOTTOM: f32 = 8.0;
/// `EDGE = 16` in the scrollbar script.
const EDGE: f32 = 16.0;
/// The scrollbar script hides the thumb 900 ms after scrolling stops.
const SCROLL_IDLE: f32 = 0.9;
/// `.skel`/`@keyframes pulse` duration.
const PULSE: f64 = 1.2;

/// Draws the search field and list. Returns the visible list-column bounds for
/// positioning the selected-game island: the search field's left and right
/// edges over the full height of the pane.
pub fn show(
    ui: &mut egui::Ui,
    state: &mut AppState,
    t: Tokens,
    scroll_to: Option<usize>,
) -> Option<Rect> {
    let component = ui.max_rect();
    let field = ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let field = search_field(ui, state, t);
        // `.search { padding: … var(--s1) }`
        ui.add_space(8.0);
        list_meta(ui, state, t);
        // `.list-meta { padding: 0 12px var(--s1) 16px }`
        ui.add_space(8.0);
        games_list(ui, state, t, scroll_to);
        field
    })
    .inner;
    state.selected_game.as_ref().map(|_| {
        Rect::from_min_max(
            Pos2::new(field.left(), component.top()),
            Pos2::new(field.right(), component.bottom()),
        )
    })
}

// ---------- Search field ----------

/// Where the pieces of the 40 px field sit. `kbd_width` comes from the glyphs,
/// so the tests can pass a fixed width.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SearchLayout {
    pub field: Rect,
    pub icon: Rect,
    pub input: Rect,
    pub kbd: Rect,
}

/// The field is a flex row: 12 px padding, a 16 px magnifier, an 8 px gap, a
/// flexible input, an 8 px gap and the `/` chip flush with the 8 px right pad.
pub(crate) fn search_layout(field: Rect, kbd_width: f32) -> SearchLayout {
    let icon = Rect::from_center_size(
        Pos2::new(field.left() + FIELD_PAD_LEFT + MAGNIFIER / 2.0, field.center().y),
        Vec2::splat(MAGNIFIER),
    );
    let kbd = Rect::from_min_size(
        Pos2::new(
            field.right() - FIELD_PAD_RIGHT - kbd_width,
            field.center().y - KBD_H / 2.0,
        ),
        Vec2::new(kbd_width, KBD_H),
    );
    let input = Rect::from_min_max(
        Pos2::new(icon.right() + 8.0, field.top() + 1.0),
        Pos2::new(kbd.left() - 8.0, field.bottom() - 1.0),
    );
    SearchLayout {
        field,
        icon,
        input,
        kbd,
    }
}

fn search_field(ui: &mut Ui, state: &mut AppState, t: Tokens) -> Rect {
    let (field, frame) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FIELD_H),
        Sense::click(),
    );
    let kbd_job = mono_text(KBD_HINT, 11.0, t.text, 0.02);
    let kbd_width = ui.ctx().fonts_mut(|f| f.layout_job(kbd_job.clone())).size().x + 14.0;
    let layout = search_layout(field, kbd_width);

    let focused = ui.memory(|m| m.has_focus(Id::new(SEARCH_ID)));
    ui.painter().rect(
        layout.field,
        R,
        t.surface,
        Stroke::new(1.0, if focused { t.fg } else { t.border }),
        StrokeKind::Inside,
    );
    magnifier(ui, layout.icon, t.text);

    // The input is one text row tall, centred in the 40 px field.
    let font = tokens::font(ui.ctx(), 14.0, Weight::Regular);
    let row = ui.fonts_mut(|fonts| fonts.row_height(&font)).ceil();
    let band = Rect::from_center_size(
        layout.input.center(),
        Vec2::new(layout.input.width(), row),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(band)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    // `input::placeholder { color: var(--text) }`: egui tints the hint with
    // `weak_text_color`, so the alpha is opened up and the base is `--text`.
    child.style_mut().visuals.weak_text_alpha = 1.0;
    child.style_mut().visuals.override_text_color = Some(t.text);
    let edit = TextEdit::singleline(&mut state.query)
        .id(Id::new(SEARCH_ID))
        .hint_text(PLACEHOLDER)
        .font(font.clone())
        .text_color(t.fg)
        .background_color(Color32::TRANSPARENT)
        .frame(egui::Frame::new().inner_margin(egui::Margin::ZERO))
        .desired_width(f32::INFINITY);
    let input = child.add_sized(band.size(), edit);
    // The node outlines the whole visible field, not just the text band inside it.
    ui.ctx().accesskit_node_builder(input.id, |node| {
        node.set_label(SEARCH_LABEL);
        node.set_bounds(egui::accesskit::Rect {
            x0: layout.field.min.x.into(),
            y0: layout.field.min.y.into(),
            x1: layout.field.max.x.into(),
            y1: layout.field.max.y.into(),
        });
    });

    // The chip is painted last so its surface hides any text that runs under it.
    let painter = ui.painter();
    painter.rect(
        layout.kbd,
        R_SM,
        t.surface,
        Stroke::new(1.0, t.border),
        StrokeKind::Inside,
    );
    // `border-bottom-width: 2px`
    painter.hline(
        Rangef::new(layout.kbd.left() + 1.0, layout.kbd.right() - 1.0),
        layout.kbd.bottom() - 2.0,
        Stroke::new(1.0, t.border),
    );
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(kbd_job));
    painter.galley(
        layout.kbd.center() - galley.size() / 2.0,
        galley,
        t.text,
    );

    if frame.clicked() {
        // The markup wraps the whole field in a `<label>`: pressing anywhere on
        // it focuses the input.
        ui.memory_mut(|m| m.request_focus(Id::new(SEARCH_ID)));
    }
    if input.changed() {
        state.apply_query();
    }
    layout.field
}

/// The 16 px magnifier: `circle cx=7 cy=7 r=5` and the 1.6 px handle.
fn magnifier(ui: &Ui, rect: Rect, color: Color32) {
    let scale = rect.width() / MAGNIFIER;
    let at = |x: f32, y: f32| rect.min + Vec2::new(x, y) * scale;
    let painter = ui.painter();
    painter.circle_stroke(at(7.0, 7.0), 5.0 * scale, Stroke::new(1.6 * scale, color));
    painter.line_segment(
        [at(11.0, 11.0), at(14.5, 14.5)],
        Stroke::new(1.6 * scale, color),
    );
}

fn mono_text(text: &str, size: f32, color: Color32, letter_spacing_em: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), tokens::mono(size), color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = letter_spacing_em * size;
    }
    job
}

// ---------- List header ----------

fn list_meta(ui: &mut Ui, state: &AppState, t: Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let ctx = ui.ctx().clone();
    let count = count_label(state);
    let job = tokens::text(&ctx, &count, 12.0, Weight::Regular, t.text, 0.02);
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let painter = ui.painter();
    painter.galley(
        Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        t.text,
    );
    // `.portrait #listHint {display:inline}` with "Pick the game from your quest"
    // once the list is loaded and nothing is selected.
    if !state.loading && state.selected_game.is_none() {
        let job = tokens::text(
            &ctx,
            "Pick the game from your quest",
            12.0,
            Weight::Regular,
            t.text,
            0.02,
        );
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        painter.galley(
            Pos2::new(
                rect.right() - 12.0 - galley.size().x,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            t.text,
        );
    }
}

/// `renderList`: `${filtered.length} match(es)` while filtering, else
/// `${games.length} games`; `Loading games.` until the catalog arrives.
fn count_label(state: &AppState) -> String {
    if state.loading {
        return String::from("Loading games.");
    }
    let total = state.catalog.as_ref().map_or(0, |catalog| catalog.len());
    if state.query.trim().is_empty() {
        format!("{} games", group_digits(total))
    } else {
        let matches = state.filtered.len();
        format!(
            "{} match{}",
            group_digits(matches),
            if matches == 1 { "" } else { "es" }
        )
    }
}

/// `10469` → `10,469` (the same grouping as `AppState::count_text`).
fn group_digits(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

// ---------- Rows ----------

/// What the list showed last frame. A change means the rows moved under the
/// user (a new query, or Esc back to the full catalog), so the selection has to
/// be brought back into view — the same moment the prototype reads
/// `list.scrollTop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    len: usize,
    first: Option<usize>,
    selected: Option<usize>,
}

const SHOWN_KEY: &str = "native-list-shown";

fn games_list(ui: &mut Ui, state: &mut AppState, t: Tokens, scroll_to: Option<usize>) {
    if state.loading {
        skeleton(ui, t);
        return;
    }
    if state.filtered.is_empty() {
        empty_state(ui, state, t);
        return;
    }

    // `.list { padding: 0 8px 8px }`, bled out to the window edge (see LIST_BLEED).
    let area = ui.available_rect_before_wrap().expand2(Vec2::new(LIST_BLEED, 0.0));
    let list = Rect::from_min_max(
        Pos2::new(area.left() + PAD, area.top()),
        Pos2::new(area.right() - PAD, area.bottom()),
    );
    let island = state.selected_game.is_some();
    let clearance = if island {
        ISLAND_CLEARANCE
    } else {
        LIST_PAD_BOTTOM
    };
    let content_h = state.filtered.len() as f32 * ROW_H + clearance;
    let key = Id::new("native-list-scrollbar");
    let animate = ui.style().animation_time > 0.0;
    let mut bar: Scrollbar = ui.ctx().data(|d| d.get_temp(key)).unwrap_or_default();
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    bar.step(dt, animate);

    // `select(g, scroll)` in the prototype scrolls the least amount that shows
    // the row. With the island floating over the bottom of the list, its
    // `padding-bottom` band is not visible either, so a row there has to be
    // lifted above it.
    let selected_row = state
        .filtered
        .iter()
        .position(|&index| state.game_id(index) == state.selected_game.as_deref());
    let shown = Shown {
        len: state.filtered.len(),
        first: state.filtered.first().copied(),
        selected: selected_row,
    };
    let shown_key = Id::new(SHOWN_KEY);
    let list_changed = ui.ctx().data(|d| d.get_temp::<Shown>(shown_key)) != Some(shown);
    ui.ctx().data_mut(|d| d.insert_temp(shown_key, shown));
    let follow = scroll_to.or(if list_changed { selected_row } else { None });
    let visible_h =
        (list.height() - if island { ISLAND_CLEARANCE } else { 0.0 }).max(ROW_H);
    let forced = follow.and_then(|position| {
        let top = position as f32 * ROW_H;
        let bottom = top + ROW_H;
        let offset = bar.offset;
        let target = if top < offset {
            top
        } else if bottom > offset + visible_h {
            bottom - visible_h
        } else {
            // Already fully in view: leave the scroll position alone.
            return None;
        };
        let max = (content_h - list.height()).max(0.0);
        let target = target.clamp(0.0, max);
        ((target - offset).abs() > 0.5).then_some(target)
    });

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing = Vec2::ZERO;
    style_scrollbar(&mut child, t, bar.alpha);

    let mut area = egui::ScrollArea::vertical()
        .id_salt("native-games")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
    if let Some(offset) = forced {
        area = area.vertical_scroll_offset(offset);
    }
    let click = {
        let out = area.show_viewport(&mut child, |ui, viewport| {
            let width = ui.available_width();
            let (content, _) =
                ui.allocate_exact_size(Vec2::new(width, content_h), Sense::hover());
            let first =
                ((viewport.min.y / ROW_H).floor().max(0.0) as usize).min(state.filtered.len());
            let last =
                (((viewport.max.y / ROW_H).ceil() as usize) + 1).min(state.filtered.len());
            let mut clicked = None;
            for position in first..last {
                let top = content.top() + position as f32 * ROW_H;
                let row = Rect::from_min_max(
                    Pos2::new(content.left(), top),
                    Pos2::new(content.right(), top + ROW_H),
                );
                if draw_row(ui, state, row, position, t) {
                    clicked = Some(position);
                }
            }
            clicked
        });
        thumbnails::note_scroll(ui.ctx(), out.state.offset.y);
        out
    };

    // `is-scrolling` for 900 ms after the offset moves; `at-edge` while the
    // pointer is in the 16 px band at the right edge and the list overflows.
    let offset = click.state.offset.y;
    if (offset - bar.offset).abs() > 0.5 {
        bar.offset = offset;
        bar.idle = 0.0;
    } else {
        bar.idle = (bar.idle + dt).min(SCROLL_IDLE);
    }
    let overflow = content_h > list.height();
    let at_edge = overflow && pointer_at_edge(ui, list);
    bar.animate_to(Scrollbar::target(bar.idle < SCROLL_IDLE, at_edge), animate);
    if bar.animating() {
        ui.ctx().request_repaint();
    } else if bar.idle < SCROLL_IDLE {
        // Wake up again when the thumb is due to fade back.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(
                SCROLL_IDLE - bar.idle,
            ));
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, bar));

    let index = click.inner;
    if let Some(position) = index
        && let Some(index) = state.filtered.get(position).copied()
    {
        state.select_game(index);
    }
}

fn draw_row(
    ui: &mut Ui,
    state: &AppState,
    row: Rect,
    position: usize,
    t: Tokens,
) -> bool {
    let Some(index) = state.filtered.get(position).copied() else {
        return false;
    };
    let name = state.game_name(index).to_owned();
    let subtitle = state.row_subtitle(index);
    let id = state.game_id(index).map(str::to_owned).unwrap_or_default();
    let selected = state.selected_game.as_deref() == Some(id.as_str());
    let running = state.is_running(&id);
    crate::theme::ensure_cjk(ui.ctx(), &name);
    crate::theme::ensure_cjk(ui.ctx(), &subtitle);

    let response = ui.interact(row, Id::new(("game-row", id.as_str())), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, name.clone())
    });
    let painter = ui.painter();
    if selected {
        painter.rect_filled(row, R, t.selected);
    } else if response.hovered() {
        painter.rect_filled(row, R, t.hover);
    }

    let art = Rect::from_min_size(
        Pos2::new(row.left() + PAD, row.center().y - ART / 2.0),
        Vec2::splat(ART),
    );
    let game = state.catalog.as_ref().and_then(|c| c.get(index));
    if !game.is_some_and(|game| {
        thumbnails::paint(ui, art, &game.id, game.icon_hash.as_deref())
    }) {
        super::widgets::tile(ui, art, &name, t);
    }

    // `grid-template-columns: 32px 1fr auto; gap: 12px`: the name column stops
    // one gap short of the live dot, or of the 8 px right padding.
    let text_left = row.left() + PAD + ART + GAP;
    let text_right =
        row.right() - PAD - GAP - if running { DOT } else { 0.0 };
    let max_width = (text_right - text_left).max(1.0);
    let name_galley = truncated(ui.ctx(), &name, 14.0, Weight::Medium, t.fg, 0.0, max_width);
    let sub_galley = truncated(ui.ctx(), &subtitle, 12.0, Weight::Regular, t.text, 0.01, max_width);
    let name_h = name_galley.size().y;
    let height = name_h + sub_galley.size().y;
    let top = row.center().y - height / 2.0;
    let painter = ui.painter();
    painter.galley(Pos2::new(text_left, top), name_galley, t.fg);
    painter.galley(Pos2::new(text_left, top + name_h), sub_galley, t.text);

    if running {
        ui.painter().circle_filled(
            Pos2::new(row.right() - PAD - DOT / 2.0, row.center().y),
            DOT / 2.0,
            t.fg,
        );
    }

    if response.has_focus() {
        // `:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px }`
        ui.painter().rect_stroke(
            row.expand(2.0),
            R_SM,
            Stroke::new(2.0, t.fg),
            StrokeKind::Middle,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

/// One line, elided with `…` when it does not fit (`.name { text-overflow:
/// ellipsis }`). The result never exceeds `max_width`.
fn truncated(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    weight: Weight,
    color: Color32,
    letter_spacing_em: f32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = tokens::text(ctx, text, size, weight, color, letter_spacing_em);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

// ---------- Loading and empty states ----------

fn skeleton(ui: &mut Ui, t: Tokens) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), SKELETONS as f32 * ROW_H),
        Sense::hover(),
    );
    // Only the visible state is announced; the pulse is decoration.
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Label,
            true,
            crate::state::LOADING_TEXT,
        )
    });
    let animate = ui.style().animation_time > 0.0;
    let time = ui.input(|i| i.time);
    let pulse = if animate {
        0.75 + 0.25 * (std::f64::consts::TAU * time / PULSE).cos() as f32
    } else {
        1.0
    };
    let fill = t.muted.gamma_multiply(pulse);
    let painter = ui.painter();
    for n in 0..SKELETONS {
        let top = rect.top() + n as f32 * ROW_H;
        let art = Rect::from_min_size(
            Pos2::new(rect.left() + PAD, top + (ROW_H - ART) / 2.0),
            Vec2::splat(ART),
        );
        painter.rect_filled(art, R_SM, fill);
        let text_left = rect.left() + PAD + ART + GAP;
        let text_right = rect.right() - PAD - GAP;
        let bar = Rect::from_min_size(
            Pos2::new(text_left, top + (ROW_H - 12.0) / 2.0),
            Vec2::new((text_right - text_left) * 0.7, 12.0),
        );
        painter.rect_filled(bar, R_SM, fill);
    }
    if animate {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
}

fn empty_state(ui: &mut Ui, state: &mut AppState, t: Tokens) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(
            ui.available_width(),
            ui.available_height().clamp(0.0, 240.0),
        ),
        Sense::hover(),
    );
    let ctx = ui.ctx().clone();
    // `.empty-list { padding: 32px 16px; text-align: center }`
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + 16.0, rect.top() + 32.0),
        Pos2::new(rect.right() - 16.0, rect.bottom()),
    );
    let retry = state.can_retry() && state.catalog.is_none();
    let (strong, body) = match (&state.catalog_error, retry) {
        (Some(error), true) => (String::from("Couldn’t load the game list"), error.clone()),
        _ => (
            format!("No games match “{}”", state.query.trim()),
            String::from("Try the name shown in your Discord quest."),
        ),
    };
    let strong_galley = centred(&ctx, &strong, 14.0, Weight::Medium, t.fg, inner.width());
    let body_galley = centred(&ctx, &body, 14.0, Weight::Regular, t.text, inner.width());
    {
        let painter = ui.painter();
        let top = inner.top();
        painter.galley(Pos2::new(inner.center().x, top), strong_galley.clone(), t.fg);
        let body_top = top + strong_galley.size().y + 4.0;
        painter.galley(
            Pos2::new(inner.center().x, body_top),
            body_galley.clone(),
            t.text,
        );
        if retry {
            let button = Rect::from_min_size(
                Pos2::new(inner.center().x - 40.0, body_top + body_galley.size().y + 16.0),
                Vec2::new(80.0, 32.0),
            );
            if ui.put(button, retry_button(ui.ctx(), t)).clicked() {
                state.retry_catalog();
            }
        }
    }
}

/// A wrapped, centred line for the empty state.
fn centred(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    weight: Weight,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = tokens::text(ctx, text, size, weight, color, 0.0);
    job.wrap.max_width = max_width;
    job.halign = Align::Center;
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

// ---------- Scrollbar ----------

/// The scrollbar's strength over time. `--sb` is 14 % at rest, 45 % while
/// scrolling and 100 % at the right edge; it fades in over 150 ms and back over
/// 250 ms (CSS L206–215 and the `Auto-hiding scrollbars` script).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scrollbar {
    /// Painted strength, 0.0–1.0.
    pub alpha: f32,
    /// Seconds since the list last scrolled.
    pub idle: f32,
    /// Last content offset, to notice scrolling without an event stream.
    pub offset: f32,
    from: f32,
    to: f32,
    progress: f32,
    duration: f32,
}

impl Default for Scrollbar {
    fn default() -> Self {
        Self {
            alpha: Self::REST,
            idle: f32::MAX / 2.0,
            offset: 0.0,
            from: Self::REST,
            to: Self::REST,
            progress: 1.0,
            duration: DUR_FAST,
        }
    }
}

impl Scrollbar {
    /// `--sb` initial value.
    pub(crate) const REST: f32 = 0.14;
    /// `--sb` while `.is-scrolling`.
    pub(crate) const SCROLLING: f32 = 0.45;
    /// `--sb` at the edge.
    pub(crate) const EDGE: f32 = 1.0;

    /// The strength the current interaction calls for. A list that does not
    /// overflow has no thumb at all.
    pub(crate) fn target(scrolling: bool, at_edge: bool) -> f32 {
        if at_edge {
            Self::EDGE
        } else if scrolling {
            Self::SCROLLING
        } else {
            Self::REST
        }
    }

    /// Starts a transition unless the target is already the current one.
    /// `animate == false` (Reduce motion) jumps straight there.
    pub(crate) fn animate_to(&mut self, target: f32, animate: bool) {
        if (target - self.to).abs() < f32::EPSILON {
            return;
        }
        self.from = self.alpha;
        self.to = target;
        self.progress = 0.0;
        self.duration = if target > self.from {
            DUR_FAST
        } else {
            DUR_SLOW
        };
        if !animate {
            self.alpha = target;
            self.progress = 1.0;
        }
    }

    /// Advances the fade by one frame.
    pub(crate) fn step(&mut self, dt: f32, animate: bool) {
        if !animate {
            self.alpha = self.to;
            self.progress = 1.0;
            return;
        }
        if self.progress < 1.0 {
            self.progress = (self.progress + dt / self.duration).min(1.0);
            self.alpha = self.from + (self.to - self.from) * tokens::ease_out(self.progress);
        }
    }

    /// True while a frame is still needed to finish the fade.
    pub(crate) fn animating(&self) -> bool {
        self.progress < 1.0 || (self.alpha - self.to).abs() > f32::EPSILON
    }
}

/// Non-floating (`scrollbar-width: thin` keeps its space) with a transparent
/// track and a thumb in the text colour at `alpha`.
fn style_scrollbar(ui: &mut Ui, t: Tokens, alpha: f32) {
    let mut scroll = egui::style::ScrollStyle::solid();
    scroll.floating = false;
    // The thin track is 11 px wide: 5 px gap, the 6 px thumb, flush right.
    scroll.bar_width = 6.0;
    scroll.bar_inner_margin = 5.0;
    scroll.bar_outer_margin = 0.0;
    scroll.handle_min_length = 24.0;
    scroll.foreground_color = false;
    scroll.fade.strength = 0.0;
    ui.spacing_mut().scroll = scroll;
    let thumb = t.text.gamma_multiply(alpha);
    let visuals = &mut ui.style_mut().visuals;
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.bg_fill = thumb;
        widget.corner_radius = CornerRadius::same(3);
    }
    visuals.extreme_bg_color = Color32::TRANSPARENT;
}

fn pointer_at_edge(ui: &Ui, list: Rect) -> bool {
    ui.input(|i| i.pointer.hover_pos()).is_some_and(|pointer| {
        pointer.y >= list.top()
            && pointer.y <= list.bottom()
            && pointer.x <= list.right()
            && pointer.x >= list.right() - EDGE
    })
}

// ---------- Retry ----------

/// The prototype has no failure state; the app keeps its own retry so a failed
/// load stays recoverable. It is drawn in the prototype's control language.
fn retry_button(ctx: &egui::Context, t: Tokens) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new("Retry").font(tokens::font(ctx, 14.0, Weight::Regular)))
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(R)
        .min_size(Vec2::new(80.0, 32.0))
}

/// The wide layout shares the search row with the pane's `‹` toggle: `.search`
/// is a grid of `minmax(0, 1fr) auto`, so the field takes `field_width` and the
/// list below keeps the full pane width. Appended for `wide.rs` (task G).
pub(crate) fn show_with_field_width(
    ui: &mut Ui,
    state: &mut AppState,
    t: Tokens,
    scroll_to: Option<usize>,
    field_width: f32,
) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (row, _) = ui.allocate_exact_size(Vec2::new(field_width, FIELD_H), Sense::hover());
    let mut field_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    search_field(&mut field_ui, state, t);
    // `.search { padding: 16px 16px 8px }`
    ui.add_space(8.0);
    list_meta(ui, state, t);
    // `.list-meta { padding: 0 12px 8px 16px }`
    ui.add_space(8.0);
    games_list(ui, state, t, scroll_to);
}

#[cfg(test)]
mod tests {
    use super::*;
    use forger_core::catalog::Catalog;
    use forger_core::model::{Executable, Game, WIN32};
    use egui_kittest::kittest::{NodeT, Queryable};
    use forger_core::supervisor::Row;
    use std::time::Duration;

    /// One line of painted text: where it starts, how big it is and whether the
    /// layout elided it.
    #[derive(Debug)]
    struct Line {
        pos: Pos2,
        size: Vec2,
        elided: bool,
        font_size: f32,
        text: String,
    }

    #[derive(Default)]
    struct Painted {
        lines: Vec<Line>,
        circles: Vec<(Pos2, f32)>,
    }

    impl Painted {
        fn line(&self, text: &str) -> Option<&Line> {
            self.lines.iter().find(|line| line.text == text)
        }

        fn has(&self, text: &str) -> bool {
            self.line(text).is_some()
        }
    }

    fn collect(shape: &egui::Shape, out: &mut Painted) {
        match shape {
            egui::Shape::Text(text) => out.lines.push(Line {
                pos: text.pos,
                size: text.galley.size(),
                elided: text.galley.elided,
                font_size: text.galley.job.sections[0].format.font_id.size,
                text: text.galley.job.text.clone(),
            }),
            egui::Shape::Circle(circle) => out.circles.push((circle.center, circle.radius)),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }

    /// One real egui pass of the component, at the portrait width.
    fn painted(state: &mut AppState) -> Painted {
        let ctx = egui::Context::default();
        let t = Tokens::new(true);
        let size = Vec2::new(400.0, 640.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(t.bg).inner_margin(16))
                .show(ui, |ui| {
                    show(ui, state, t, None);
                });
        });
        let mut out = Painted::default();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    fn exe() -> Executable {
        Executable {
            name: "game.exe".to_owned(),
            os: WIN32.to_owned(),
            is_launcher: false,
            arguments: None,
        }
    }

    fn one_game(name: &str, themes: &[&str]) -> Catalog {
        Catalog::from_games(vec![Game {
            id: "1".to_owned(),
            name: name.to_owned(),
            executables: vec![exe()],
            aliases: Vec::new(),
            icon_hash: None,
            themes: themes.iter().map(|theme| (*theme).to_owned()).collect(),
        }])
    }

    #[test]
    fn search_shows_icon_and_kbd_hint() {
        let mut state = super::tests::catalog_state();
        let count = format!(
            "{} games",
            group_digits(state.catalog.as_ref().unwrap().len())
        );
        let painted = painted(&mut state);

        let placeholder = painted
            .line(PLACEHOLDER)
            .expect("the empty field shows its placeholder");
        assert!(
            (placeholder.pos.y + placeholder.size.y / 2.0 - 36.0).abs() <= 1.5,
            "the input text is centred in the 40 px field: {:?}",
            placeholder.pos
        );
        assert!(painted.has(KBD_HINT), "the chip shows the shortcut");
        assert!(
            painted.has(&count),
            "the header counts the catalog: {:?}",
            painted.lines.iter().map(|line| &line.text).collect::<Vec<_>>()
        );
        // The 16 px magnifier is a 5 px ring (r = 5 in its 16 px viewBox).
        assert!(
            painted
                .circles
                .iter()
                .any(|(center, radius)| (*radius - 5.0).abs() < 0.01
                    && center.x < 60.0
                    && center.y < 80.0),
            "a magnifier in the field: {:?}",
            painted.circles
        );

        // `.search-field`: 40 px tall, 12 px left padding, 16 px icon, 8 px gaps,
        // the chip flush with the 8 px right padding and 22 px tall.
        let field = Rect::from_min_size(Pos2::new(16.0, 16.0), Vec2::new(368.0, 40.0));
        let layout = search_layout(field, 18.0);
        assert_eq!(layout.field.height(), 40.0);
        assert_eq!(layout.icon.left(), field.left() + 12.0);
        assert_eq!(layout.icon.size(), Vec2::splat(16.0));
        assert_eq!(layout.kbd.right(), field.right() - 8.0);
        assert_eq!(layout.kbd.height(), 22.0);
        assert_eq!(layout.input.left(), layout.icon.right() + 8.0);
        assert_eq!(layout.input.right(), layout.kbd.left() - 8.0);
    }

    fn catalog_state() -> AppState {
        crate::ui::test_support::catalog_state()
    }

    #[test]
    fn rows_show_genres_subtitle() {
        let mut state = catalog_state();
        state.query = "rounds".to_owned();
        state.apply_query();
        let painted = painted(&mut state);

        let matches = format!(
            "{} match{}",
            group_digits(state.filtered.len()),
            if state.filtered.len() == 1 { "" } else { "es" }
        );
        let name = painted.line("Rounds").expect("the row name");
        let subtitle = painted.line("Action · Comedy").expect("the genres line");
        assert!(
            painted.has(&matches),
            "the header counts the matches: {matches}"
        );
        assert_eq!(name.font_size, 14.0);
        assert_eq!(subtitle.font_size, 12.0);
        // `.row`: 8 px padding, 32 px art, 12 px gap — inside the 16 px inset.
        assert_eq!(name.pos.x, 8.0 + 8.0 + 32.0 + 12.0);
        assert_eq!(subtitle.pos.x, name.pos.x);
        assert!(subtitle.pos.y > name.pos.y, "the subtitle sits under the name");
        assert!(subtitle.pos.y < name.pos.y + 24.0);
    }

    #[test]
    fn row_name_truncates_without_overlapping_dot() {
        let mut state = AppState::new(
            crate::state::AppDirs::default(),
            None,
            None,
        );
        state.set_catalog(one_game(
            ".hack//G.U. Last Recode — 「長い名前」のゲーム・タイトル",
            &["Action", "Fantasy"],
        ));
        state.rows.push(Row {
            game_id: "1".to_owned(),
            name: ".hack//G.U. Last Recode".to_owned(),
            pid: 0,
            elapsed: Duration::ZERO,
        });
        let painted = painted(&mut state);

        let name = painted
            .lines
            .iter()
            .find(|line| line.text.starts_with(".hack"))
            .expect("the row name");
        assert!(name.elided, "a long name ends with an ellipsis");
        let (dot, radius) = painted
            .circles
            .iter()
            .find(|(_, radius)| (*radius - 4.0).abs() < 0.01)
            .copied()
            .expect("the 8 px live dot");
        assert_eq!(radius * 2.0, 8.0);
        let name_right = name.pos.x + name.size.x;
        assert!(
            name_right <= dot.x - radius - GAP,
            "the name ends at {name_right}, the dot starts at {}",
            dot.x - radius
        );
        assert!(name.size.x > 100.0, "the name still fills the column");
        // The row keeps its 8 px inset from the window edge.
        assert_eq!(dot.x, 400.0 - 8.0 - 8.0 - 4.0);
    }

    #[test]
    fn scrollbar_opacity_states() {
        // `--sb`: 14 % at rest, 45 % while scrolling, 100 % at the edge.
        assert_eq!(Scrollbar::target(false, false), 0.14);
        assert_eq!(Scrollbar::target(true, false), 0.45);
        assert_eq!(Scrollbar::target(true, true), 1.0);
        assert_eq!(Scrollbar::target(false, true), 1.0);

        let mut bar = Scrollbar::default();
        assert_eq!(bar.alpha, Scrollbar::REST);

        // Fade in: 150 ms.
        bar.animate_to(Scrollbar::SCROLLING, true);
        bar.step(0.075, true);
        assert!(
            bar.alpha > Scrollbar::REST && bar.alpha < Scrollbar::SCROLLING,
            "half way in: {}",
            bar.alpha
        );
        bar.step(0.075, true);
        assert!((bar.alpha - Scrollbar::SCROLLING).abs() < 1e-6);

        // Fade back: 250 ms, so 150 ms is not enough.
        bar.animate_to(Scrollbar::REST, true);
        bar.step(0.15, true);
        assert!(
            bar.alpha > Scrollbar::REST,
            "still fading after 150 ms: {}",
            bar.alpha
        );
        bar.step(0.10, true);
        assert!((bar.alpha - Scrollbar::REST).abs() < 1e-6);
        assert!(!bar.animating());

        // The edge wins over everything else.
        bar.animate_to(Scrollbar::EDGE, true);
        bar.step(0.15, true);
        assert!((bar.alpha - Scrollbar::EDGE).abs() < 1e-6);

        // Reduce motion jumps straight to the target.
        let mut bar = Scrollbar::default();
        bar.animate_to(Scrollbar::SCROLLING, false);
        assert_eq!(bar.alpha, Scrollbar::SCROLLING);
        assert!(!bar.animating());
    }

    #[test]
    fn keyboard_navigation_scrolls_the_row_into_view() {
        let mut state = catalog_state();
        state.apply_query();
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);
        assert!(
            harness.state().state.catalog.as_ref().unwrap().len() > 30,
            "the test needs more rows than fit on screen"
        );

        for _ in 0..30 {
            harness.key_press(egui::Key::ArrowDown);
            harness.run_steps(1);
        }
        let (position, name) = {
            let state = &harness.state().state;
            let position = state
                .filtered
                .iter()
                .position(|index| state.game_id(*index) == state.selected_game.as_deref())
                .expect("the arrows move the selection");
            assert!(position >= 25, "the arrows keep walking: {position}");
            (position, state.game_name(state.filtered[position]).to_owned())
        };
        assert!(position >= 25);
        // Only the painted rows are in the accessibility tree, so finding the
        // thirtieth row proves the list scrolled it into view.
        harness.run_steps(1);
        assert!(
            harness.query_all_by_label(&name).next().is_some(),
            "the selected row {name} is painted after the list scrolled"
        );
    }

    /// The screen rect of the selected row and of the island. The row is picked
    /// by its button role because the island shows the same game name.
    fn selected_row_and_island(
        harness: &egui_kittest::Harness<'static, crate::ui::test_support::App>,
    ) -> (egui::Rect, egui::Rect) {
        let name = {
            let state = &harness.state().state;
            let index = state.selected_index().expect("a selected game");
            state.game_name(index).to_owned()
        };
        let row = harness
            .query_all_by_role(egui::accesskit::Role::Button)
            .find(|node| node.accesskit_node().label().as_deref() == Some(name.as_str()))
            .map(|node| node.rect())
            .unwrap_or_else(|| panic!("the selected row {name} is painted"));
        let island = harness.get_by_label("Player").rect();
        (row, island)
    }

    fn assert_selected_row_above_island(
        harness: &egui_kittest::Harness<'static, crate::ui::test_support::App>,
    ) {
        let (row, island) = selected_row_and_island(harness);
        assert!(
            row.bottom() <= island.top(),
            "the selected row ends at {} but the island starts at {}: it is hidden behind it",
            row.bottom(),
            island.top()
        );
    }

    #[test]
    fn keyboard_selection_stays_above_the_island() {
        let mut state = catalog_state();
        state.apply_query();
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);

        // Walk past the fold: the last visible row sits in the band the island
        // floats over, so the list has to scroll it up while it follows.
        for _ in 0..14 {
            harness.key_press(egui::Key::ArrowDown);
            harness.run_steps(1);
        }
        harness.run_steps(1);
        assert!(harness.state().state.selected_index().is_some());
        assert_selected_row_above_island(&harness);
    }

    #[test]
    fn clearing_the_search_keeps_the_selection_above_the_island() {
        let mut state = catalog_state();
        state.query = "attack on titan".to_owned();
        state.apply_query();
        assert_eq!(state.filtered.len(), 1, "the sample has that one game");
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);

        harness.key_press(egui::Key::ArrowDown);
        harness.run_steps(2);
        assert!(harness.state().state.selected_index().is_some());

        // Esc clears the query: the row keeps its selection but the catalog
        // comes back. It sits eighth in the catalog, which at 400x640 is inside
        // the band the island floats over, so the list has to lift it out.
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        let position = {
            let state = &harness.state().state;
            assert_eq!(state.query, "");
            assert!(state.filtered.len() > 100, "the whole catalog is back");
            state
                .filtered
                .iter()
                .position(|index| state.game_id(*index) == state.selected_game.as_deref())
                .expect("the selection survives the cleared query")
        };
        assert!(
            position >= 7,
            "the row lands in the island's band: {position}"
        );
        assert_selected_row_above_island(&harness);
    }

    #[test]
    fn clicking_a_row_leaves_the_keyboard_on_the_list() {
        let mut state = catalog_state();
        state.query = "rounds".to_owned();
        state.apply_query();
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);

        harness.get_by_label("Rounds").click();
        harness.run_steps(2);
        assert!(
            harness.state().state.selected_game.is_some(),
            "the click selects the row"
        );
        // `app::handle_keys` walks the list while nothing has focus; a row must
        // never hold it, or Up/Down/Enter stop working after a click.
        assert_eq!(
            harness.ctx.memory(|memory| memory.focused()),
            None,
            "a row click must not take the keyboard"
        );
    }
}
