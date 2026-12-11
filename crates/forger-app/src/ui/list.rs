//! The search field, the games list, its loading skeleton, its empty state and
//! the auto-hiding scrollbar (CSS `.search`…`.skel` L186–245, the `--sb`
//! registration L206–215 and the `Auto-hiding scrollbars` script).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use eframe::egui::epaint::text::LayoutJob;
use eframe::egui::{
    self, Align, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui,
    Vec2,
};

use super::thumbnails;
use super::tokens::{self, DUR_FAST, R, R_SM, Tokens, Weight};
use crate::app::{SEARCH_ID, SEARCH_LABEL};
use crate::state::AppState;
use forger_core::search;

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
/// `.pane-toggle { min-height: 44px }`, which sets the wide search row's height.
const TOGGLE_ROW_H: f32 = 44.0;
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
/// The prototype's reveal pauses (`REVEAL_IDLE_MS` after scrolling, `SEARCH_IDLE_MS`
/// after typing) and the `fadein .18s` of a row that has just loaded.
const REVEAL_IDLE: f64 = 0.09;
const SEARCH_IDLE: f64 = 0.18;
const FADE_IN: f64 = 0.18;
/// `.row` line boxes: the 21 px name (14/1.5) over the 15.6 px genre line (12/1.3).
const NAME_LINE: f32 = 21.0;
const SUB_LINE: f32 = 15.6;
const REVEAL_KEY: &str = "native-list-reveal";

/// Which rows have loaded (prototype `shownRows`, `freshRows` and `revealDue`).
#[derive(Clone, Default)]
struct Reveal {
    /// The search the loaded rows belong to; `None` before the list first shows.
    term: Option<String>,
    shown: HashSet<String>,
    /// When each just-loaded row started its fade-in.
    fresh: HashMap<String, f64>,
    /// When the on-screen rows load next.
    due: Option<f64>,
    /// The scroll offset last frame, to notice scrolling.
    offset: f32,
}

impl Reveal {
    /// A pending reveal only ever moves later, so the scroll reset of a new search
    /// can't cut its typing pause short.
    fn schedule(&mut self, now: f64, delay: f64) {
        let at = now + delay;
        self.due = Some(self.due.map_or(at, |due| due.max(at)));
    }
}

/// The skeleton's name and genre bar widths in percent of the text column
/// (prototype `skelRow`: `45 + n % 40` and `28 + n % 24`, `n` the id's last three
/// digits as `parseInt` reads them).
fn skeleton_bars(id: &str) -> (u32, u32) {
    let tail = &id[id.len().saturating_sub(3)..];
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    let n = digits.parse::<u32>().unwrap_or(0);
    (45 + n % 40, 28 + n % 24)
}

/// `.row` background: the hover fill, then the selected fill over it, each eased
/// in by its own 0–1 progress.
fn row_fill(t: Tokens, hover: f32, selected: f32) -> Color32 {
    Color32::TRANSPARENT
        .lerp_to_gamma(t.hover, hover)
        .lerp_to_gamma(t.selected, selected)
}

/// `transition: background var(--dur-fast)`, or no fade when motion is reduced.
fn fade_seconds(animation_time: f32) -> f32 {
    if animation_time > 0.0 { DUR_FAST } else { 0.0 }
}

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
    let field = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let field = search_field(ui, state, t, false);
            // `.search { padding: … var(--s1) }`
            ui.add_space(8.0);
            list_meta(ui, state, t, false);
            games_list(ui, state, t, scroll_to, false);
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
        Pos2::new(
            field.left() + FIELD_PAD_LEFT + MAGNIFIER / 2.0,
            field.center().y,
        ),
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

/// `wide` drops the portrait override: the field fills with `--bg`, not `--surface`.
fn search_field(ui: &mut Ui, state: &mut AppState, t: Tokens, wide: bool) -> Rect {
    let (field, frame) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), FIELD_H), Sense::click());
    let kbd_job = mono_text(KBD_HINT, 11.0, t.text, 0.02);
    let kbd_width = ui
        .ctx()
        .fonts_mut(|f| f.layout_job(kbd_job.clone()))
        .size()
        .x
        + 14.0;
    let layout = search_layout(field, kbd_width);

    let focused = ui.memory(|m| m.has_focus(Id::new(SEARCH_ID)));
    ui.painter().rect(
        layout.field,
        R,
        if wide { t.bg } else { t.surface },
        Stroke::new(1.0, if focused { t.fg } else { t.border }),
        StrokeKind::Inside,
    );
    magnifier(ui, layout.icon, t.text);

    // The input is one text row tall, centred in the 40 px field.
    let font = tokens::font(ui.ctx(), 14.0, Weight::Regular);
    let row = ui.fonts_mut(|fonts| fonts.row_height(&font)).ceil();
    let band = Rect::from_center_size(layout.input.center(), Vec2::new(layout.input.width(), row));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(band)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    // `input::placeholder { color: var(--text) }`: egui tints the hint with
    // `weak_text_color`, so the alpha is opened up and the base is `--text`.
    child.style_mut().visuals.weak_text_alpha = 1.0;
    child.style_mut().visuals.override_text_color = Some(t.text);
    // `<input id="q" . disabled>` until the list loads. The placeholder keeps its
    // explicit colour there, so the box is not dimmed.
    let loading = state.loading;
    if loading {
        let opacity = child.opacity();
        child.disable();
        child.set_opacity(opacity);
    }
    let edit = TextEdit::singleline(&mut state.query)
        .interactive(!loading)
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
    // `border-bottom-width: 2px`: the bottom edge is one 2 px band.
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(layout.kbd.left(), layout.kbd.bottom() - 2.0),
            layout.kbd.right_bottom(),
        ),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: R_SM,
            se: R_SM,
        },
        t.border,
    );
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(kbd_job));
    painter.galley(layout.kbd.center() - galley.size() / 2.0, galley, t.text);

    if frame.clicked() && !loading {
        // The markup wraps the whole field in a `<label>`: pressing anywhere on
        // it focuses the input.
        ui.memory_mut(|m| m.request_focus(Id::new(SEARCH_ID)));
    }
    if input.changed() {
        state.apply_query_from_input();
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
    // `stroke-linecap="round"` on the handle.
    for end in [at(11.0, 11.0), at(14.5, 14.5)] {
        painter.circle_filled(end, 0.8 * scale, color);
    }
}

fn mono_text(text: &str, size: f32, color: Color32, letter_spacing_em: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), tokens::mono(size), color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = letter_spacing_em * size;
    }
    job
}

// ---------- List header ----------

/// `.list-meta { min-height: 24px; padding: 0 12px var(--s1) 16px }` with
/// `box-sizing: border-box`: the 12 px / 1.5 line (18 px) and the 8 px bottom
/// padding make a 26 px box, and the text centres on its line, not the box.
fn list_meta(ui: &mut Ui, state: &AppState, t: Tokens, wide: bool) {
    const LINE: f32 = 18.0;
    let (box_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), LINE + 8.0), Sense::hover());
    let rect = Rect::from_min_size(box_rect.min, Vec2::new(box_rect.width(), LINE));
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
    // once the list is loaded and nothing is selected; hidden in the wide window.
    if !wide && !state.loading && state.selected_game.is_none() {
        let job = tokens::text(
            &ctx,
            "Pick the game from your quest",
            12.0,
            Weight::Regular,
            t.text,
            0.02,
        );
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        // `.list-meta`'s 12 px right padding is from the pane edge, which is 16 px
        // beyond this row (the search field's inset).
        painter.galley(
            Pos2::new(
                rect.right() + 16.0 - 12.0 - galley.size().x,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            t.text,
        );
    }
}

/// `renderList`: `${filtered.length} match(es)` while filtering, else
/// `${games.length} games`; `Loading games…` until the catalog arrives, and
/// nothing when it failed (the empty state explains and offers Retry).
fn count_label(state: &AppState) -> String {
    if state.loading {
        return String::from("Loading games\u{2026}");
    }
    let Some(total) = state.catalog.as_ref().map(|catalog| catalog.len()) else {
        return String::new();
    };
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

/// `10469` → `10,469`.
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

fn games_list(ui: &mut Ui, state: &mut AppState, t: Tokens, scroll_to: Option<usize>, wide: bool) {
    if state.loading {
        skeleton(ui, t);
        return;
    }
    if state.filtered.is_empty() {
        empty_state(ui, state, t);
        return;
    }

    // `.list { padding: 0 8px 8px }`, bled out to the window edge (see LIST_BLEED).
    let area = ui
        .available_rect_before_wrap()
        .expand2(Vec2::new(LIST_BLEED, 0.0));
    let list = Rect::from_min_max(
        Pos2::new(area.left() + PAD, area.top()),
        Pos2::new(area.right() - PAD, area.bottom()),
    );
    // Only the portrait island floats over the list (`.portrait .main:has(.player
    // .visible) .list { padding-bottom: 96px }`).
    let island = !wide && state.selected_game.is_some();
    let clearance = if island {
        ISLAND_CLEARANCE
    } else {
        LIST_PAD_BOTTOM
    };
    let content_h = state.filtered.len() as f32 * ROW_H + clearance;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing = Vec2::ZERO;
    let bar = AutoScrollbar::begin(&mut child, t, Id::new("native-list-scrollbar"));

    // Rows load once they are on screen and scrolling or typing has paused; a new
    // search starts over with skeletons (prototype `renderList`/`revealVisible`).
    let now = ui.input(|i| i.time);
    let animate = ui.style().animation_time > 0.0;
    let reveal_key = Id::new(REVEAL_KEY);
    let mut reveal: Reveal = ui
        .ctx()
        .data(|d| d.get_temp(reveal_key))
        .unwrap_or_default();
    let term = search::normalize_query(&state.query);
    // `if (lastTerm !== null) { list.scrollTop = 0; . }`
    let new_term = reveal.term.as_ref().is_some_and(|last| *last != term);
    if reveal.term.as_deref() != Some(term.as_str()) {
        let delay = if reveal.term.is_some() {
            SEARCH_IDLE
        } else {
            REVEAL_IDLE
        };
        reveal.shown.clear();
        reveal.fresh.clear();
        reveal.term = Some(term);
        reveal.schedule(now, delay);
    }
    // The chosen game is already known; its row never waits.
    if let Some(selected) = &state.selected_game {
        reveal.shown.insert(selected.clone());
    }

    // `select(g, scroll)` in the prototype scrolls the least amount that shows
    // the row. With the island floating over the bottom of the list, its
    // `padding-bottom` band is not visible either, so a row there has to be
    // lifted above it.
    let selected_row = state.selected_row();
    let shown = Shown {
        len: state.filtered.len(),
        first: state.filtered.first().copied(),
        selected: selected_row,
    };
    let shown_key = Id::new(SHOWN_KEY);
    let list_changed = ui.ctx().data(|d| d.get_temp::<Shown>(shown_key)) != Some(shown);
    ui.ctx().data_mut(|d| d.insert_temp(shown_key, shown));
    // After a new term the list is at the top; only a kept selection that would
    // show (under the island) is lifted, one further down stays below the fold.
    let follow = scroll_to.or(if list_changed {
        selected_row.filter(|&position| !new_term || (position as f32) * ROW_H < list.height())
    } else {
        None
    });
    let visible_h = (list.height() - if island { ISLAND_CLEARANCE } else { 0.0 }).max(ROW_H);
    // A new term starts at the top; a selection the results keep is then still
    // brought into view (the island would otherwise cover it).
    let offset = if new_term { 0.0 } else { bar.offset() };
    let followed = follow.and_then(|position| {
        let top = position as f32 * ROW_H;
        let bottom = top + ROW_H;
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
    let forced = followed.or((new_term && bar.offset() > 0.5).then_some(0.0));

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
            let (content, _) = ui.allocate_exact_size(Vec2::new(width, content_h), Sense::hover());
            let len = state.filtered.len();
            // Scrolling pushes the next reveal 90 ms past the last movement.
            if (viewport.min.y - reveal.offset).abs() > 0.5 {
                reveal.offset = viewport.min.y;
                reveal.schedule(now, REVEAL_IDLE);
            }
            // Rows on screen load when the pause is over; the overscan row below
            // the view (drawn so it slides in) stays a skeleton.
            if reveal.due.is_some_and(|due| now >= due) {
                let first = ((viewport.min.y / ROW_H).floor().max(0.0) as usize).min(len);
                let last = ((viewport.max.y / ROW_H).ceil() as usize).min(len);
                for position in first..last {
                    if let Some(id) = state.game_id(state.filtered[position])
                        && reveal.shown.insert(id.to_owned())
                    {
                        reveal.fresh.insert(id.to_owned(), now);
                    }
                }
                reveal.due = None;
            }
            let first = ((viewport.min.y / ROW_H).floor().max(0.0) as usize).min(len);
            let last = (((viewport.max.y / ROW_H).ceil() as usize) + 1).min(len);
            let mut clicked = None;
            for position in first..last {
                let top = content.top() + position as f32 * ROW_H;
                let row = Rect::from_min_max(
                    Pos2::new(content.left(), top),
                    Pos2::new(content.right(), top + ROW_H),
                );
                let id = state.game_id(state.filtered[position]).unwrap_or_default();
                let loaded = reveal.shown.contains(id);
                let fade = reveal
                    .fresh
                    .get(id)
                    .map_or(1.0, |at| thumbnails::fade_in(now - at, animate));
                if draw_row(ui, state, row, position, t, loaded, fade) {
                    clicked = Some(position);
                }
            }
            clicked
        });
        thumbnails::note_scroll(ui.ctx(), out.state.offset.y);
        out
    };
    bar.end(ui, click.state.offset.y, list, content_h > list.height());

    // Keep the frames coming for the fades and the pending reveal, then store.
    reveal.fresh.retain(|_, at| animate && now - *at < FADE_IN);
    if !reveal.fresh.is_empty() {
        ui.ctx().request_repaint();
    }
    if let Some(due) = reveal.due {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64((due - now).max(0.0)));
    }
    ui.ctx().data_mut(|d| d.insert_temp(reveal_key, reveal));

    let index = click.inner;
    if let Some(position) = index
        && let Some(index) = state.filtered.get(position).copied()
    {
        state.select_game(index);
    }
}

/// One row: the prototype's `.row` once it has loaded, its skeleton (`skelRow`)
/// until then. `fade` is the 0–1 fade-in of a row that has just loaded.
#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &mut Ui,
    state: &AppState,
    row: Rect,
    position: usize,
    t: Tokens,
    loaded: bool,
    fade: f32,
) -> bool {
    let Some(index) = state.filtered.get(position).copied() else {
        return false;
    };
    let name = state.game_name(index).to_owned();
    let id = state.game_id(index).map(str::to_owned).unwrap_or_default();
    let selected = state.selected_game.as_deref() == Some(id.as_str());
    let running = state.is_running(&id);

    // A skeleton keeps its game's name and says it is loading (`aria-busy`).
    let response = ui.interact(row, Id::new(("game-row", id.as_str())), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            selected,
            name.clone(),
        )
    });
    if !loaded {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_busy());
    }
    let seconds = fade_seconds(ui.style().animation_time);
    let hover = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("hover"),
        response.hovered(),
        seconds,
        tokens::ease_out,
    );
    let chosen = ui.ctx().animate_bool_with_time_and_easing(
        response.id.with("selected"),
        selected,
        seconds,
        tokens::ease_out,
    );
    let fill = row_fill(t, hover, chosen);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(row, R, fill);
    }

    // `border: 1px solid transparent` in border-box sizing puts the content 1 px in;
    // `grid-template-columns: 32px 1fr auto; gap: 12px` and `padding: 0 8px`.
    let inner = row.shrink(1.0);
    let art = Rect::from_min_size(
        Pos2::new(inner.left() + PAD, inner.center().y - ART / 2.0),
        Vec2::splat(ART),
    );
    let text_left = art.right() + GAP;
    let text_right = inner.right() - PAD - GAP - if running { DOT } else { 0.0 };
    let max_width = (text_right - text_left).max(1.0);
    // The name and genre line boxes, centred together.
    let block_top = inner.center().y - (NAME_LINE + SUB_LINE) / 2.0;
    // Hover fills with `--hover`, which is `--muted` in light: placeholders step on.
    let placeholder = if response.hovered() {
        t.selected
    } else {
        t.muted
    };

    if loaded {
        let subtitle = state.row_subtitle(index);
        crate::theme::ensure_cjk(ui.ctx(), &name);
        crate::theme::ensure_cjk(ui.ctx(), &subtitle);
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(row));
        content.multiply_opacity(fade);
        match state.catalog.as_ref().and_then(|c| c.get(index)) {
            Some(game) => super::art_in(
                &content,
                art,
                &game.id,
                game.icon_hash.as_deref(),
                &name,
                t,
                placeholder,
            ),
            None => super::widgets::tile(&content, art, &name, t),
        }
        let name_galley = truncated(
            content.ctx(),
            &name,
            14.0,
            Weight::Medium,
            t.fg,
            0.0,
            max_width,
        );
        let sub_galley = truncated(
            content.ctx(),
            &subtitle,
            12.0,
            Weight::Regular,
            t.text,
            0.01,
            max_width,
        );
        let name_top = block_top + (NAME_LINE - name_galley.size().y) / 2.0;
        let sub_top = block_top + NAME_LINE + (SUB_LINE - sub_galley.size().y) / 2.0;
        let painter = content.painter();
        painter.galley(Pos2::new(text_left, name_top), name_galley, t.fg);
        painter.galley(Pos2::new(text_left, sub_top), sub_galley, t.text);
        if running {
            let centre = Pos2::new(inner.right() - PAD - DOT / 2.0, inner.center().y);
            painter.circle_filled(centre, DOT / 2.0, t.fg);
            // `<span class="live-dot" title="Running">`.
            ui.interact(
                Rect::from_center_size(centre, Vec2::splat(DOT)),
                response.id.with("live-dot"),
                Sense::hover(),
            )
            .on_hover_text("Running");
        }
    } else if ui.is_rect_visible(row) {
        // The overscan row below the view is never seen; painting it would keep the
        // pulse requesting frames forever.
        // `.bar { height: .75em; vertical-align: middle }` inside each line box,
        // the widths varying by game (`skelRow`).
        let pulse = placeholder.gamma_multiply(super::motion::pulse(ui));
        let (name_pct, sub_pct) = skeleton_bars(&id);
        let (name_h, sub_h) = (14.0 * 0.75, 12.0 * 0.75);
        let painter = ui.painter();
        painter.rect_filled(art, R_SM, pulse);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(text_left, block_top + (NAME_LINE - name_h) / 2.0),
                Vec2::new(max_width * name_pct as f32 / 100.0, name_h),
            ),
            R_SM,
            pulse,
        );
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(text_left, block_top + NAME_LINE + (SUB_LINE - sub_h) / 2.0),
                Vec2::new(max_width * sub_pct as f32 / 100.0, sub_h),
            ),
            R_SM,
            pulse,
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
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, crate::state::LOADING_TEXT)
    });
    let fill = t.muted.gamma_multiply(super::motion::pulse(ui));
    // Where the rows will be: the list bled to the window edge with its 8 px
    // padding, then `.skel { padding: 0 8px; grid-template-columns: 32px 1fr; gap: 12px }`.
    let list = rect
        .expand2(Vec2::new(LIST_BLEED, 0.0))
        .shrink2(Vec2::new(PAD, 0.0));
    let painter = ui.painter();
    for n in 0..SKELETONS {
        let top = rect.top() + n as f32 * ROW_H;
        let art = Rect::from_min_size(
            Pos2::new(list.left() + PAD, top + (ROW_H - ART) / 2.0),
            Vec2::splat(ART),
        );
        painter.rect_filled(art, R_SM, fill);
        let text_left = list.left() + PAD + ART + GAP;
        let text_right = list.right() - PAD;
        let bar = Rect::from_min_size(
            Pos2::new(text_left, top + (ROW_H - 12.0) / 2.0),
            Vec2::new((text_right - text_left) * 0.7, 12.0),
        );
        painter.rect_filled(bar, R_SM, fill);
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
        painter.galley(
            Pos2::new(inner.center().x, top),
            strong_galley.clone(),
            t.fg,
        );
        let body_top = top + strong_galley.size().y + 4.0;
        painter.galley(
            Pos2::new(inner.center().x, body_top),
            body_galley.clone(),
            t.text,
        );
        if retry {
            let button = Rect::from_min_size(
                Pos2::new(
                    inner.center().x - 40.0,
                    body_top + body_galley.size().y + 16.0,
                ),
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
    /// `transition: --sb 250ms` back to rest.
    const FADE_BACK: f32 = 0.25;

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
        // A transition takes the duration of the state it enters: 250 ms back to
        // rest, 150 ms into `.is-scrolling` or `.at-edge`.
        self.duration = if target == Self::REST {
            Self::FADE_BACK
        } else {
            DUR_FAST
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

/// The prototype's auto-hiding scrollbar for any scroll area (`.list`, `.run-list`,
/// `.log`, `.detail`): `begin` before the `ScrollArea` advances the fade and styles
/// the `Ui` it will be shown in; `end` after it notices scrolling and the pointer
/// at the edge, and keeps the state under `id`.
pub(crate) struct AutoScrollbar {
    id: Id,
    bar: Scrollbar,
    animate: bool,
    dt: f32,
}

impl AutoScrollbar {
    pub(crate) fn begin(ui: &mut Ui, t: Tokens, id: Id) -> Self {
        let animate = ui.style().animation_time > 0.0;
        let mut bar: Scrollbar = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
        bar.step(dt, animate);
        style_scrollbar(ui, t, bar.alpha);
        Self {
            id,
            bar,
            animate,
            dt,
        }
    }

    /// The content offset last frame.
    pub(crate) fn offset(&self) -> f32 {
        self.bar.offset
    }

    /// `is-scrolling` for 900 ms after the offset moves; `at-edge` while the pointer
    /// is in the 16 px band at the right edge of `area` and the content overflows.
    pub(crate) fn end(mut self, ui: &Ui, offset: f32, area: Rect, overflow: bool) {
        let bar = &mut self.bar;
        if (offset - bar.offset).abs() > 0.5 {
            bar.offset = offset;
            bar.idle = 0.0;
        } else {
            bar.idle = (bar.idle + self.dt).min(SCROLL_IDLE);
        }
        let at_edge = overflow && pointer_at_edge(ui, area);
        bar.animate_to(
            Scrollbar::target(bar.idle < SCROLL_IDLE, at_edge),
            self.animate,
        );
        if bar.animating() {
            ui.ctx().request_repaint();
        } else if bar.idle < SCROLL_IDLE {
            // Wake up again when the thumb is due to fade back.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f32(SCROLL_IDLE - bar.idle));
        }
        let (id, bar) = (self.id, self.bar);
        ui.ctx().data_mut(|d| d.insert_temp(id, bar));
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
    // `.btn .btn-sm`: 13 px, weight 600, `letter-spacing: 0.02em`.
    egui::Button::new(tokens::text(
        ctx,
        "Retry",
        13.0,
        Weight::SemiBold,
        t.fg,
        0.02,
    ))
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
    wide: bool,
) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    // The grid row is as tall as the 44 px pane toggle beside the field, which
    // `align-items: center` places 2 px down in it.
    let (row, _) = ui.allocate_exact_size(Vec2::new(field_width, TOGGLE_ROW_H), Sense::hover());
    let field = Rect::from_center_size(row.center(), Vec2::new(field_width, FIELD_H));
    let mut field_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(field)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    search_field(&mut field_ui, state, t, wide);
    // `.search { padding: 16px 16px 8px }`
    ui.add_space(8.0);
    list_meta(ui, state, t, wide);
    games_list(ui, state, t, scroll_to, wide);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::{NodeT, Queryable};
    use forger_core::catalog::Catalog;
    use forger_core::model::{Executable, Game, WIN32};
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
        family: egui::FontFamily,
        spacing: f32,
        opacity: f32,
    }

    #[derive(Default)]
    struct Painted {
        lines: Vec<Line>,
        circles: Vec<(Pos2, f32)>,
        rects: Vec<(Rect, Color32, Stroke)>,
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
                family: text.galley.job.sections[0].format.font_id.family.clone(),
                spacing: text.galley.job.sections[0].format.extra_letter_spacing,
                // The painter applies `multiply_opacity` to the colour, not to
                // `opacity_factor`; every row ink is opaque at rest.
                opacity: text.fallback_color.a() as f32 / 255.0,
            }),
            egui::Shape::Circle(circle) => out.circles.push((circle.center, circle.radius)),
            egui::Shape::Rect(rect) => out.rects.push((rect.rect, rect.fill, rect.stroke)),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }

    /// Real egui passes of the component at the portrait width, long enough for
    /// the on-screen rows to load (the 90 ms pause) and fade in (180 ms); the
    /// last frame's shapes.
    fn painted(state: &mut AppState) -> Painted {
        let ctx = egui::Context::default();
        let t = Tokens::new(true);
        let size = Vec2::new(400.0, 640.0);
        let mut out = Painted::default();
        for frame in 0..12 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(frame as f64 * 0.05),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(t.bg).inner_margin(16))
                    .show(ui, |ui| {
                        show(ui, state, t, None);
                    });
            });
            out = Painted::default();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut out);
            }
        }
        out
    }

    // ---------- Harness helpers for the reveal, layout and key tests ----------

    type ListHarness = egui_kittest::Harness<'static, AppState>;

    /// The list alone at 400 × 640 with a 30 ms frame, short enough to see the
    /// 90 ms scroll pause, the 180 ms typing pause and the 180 ms fade.
    fn list_harness(state: AppState, wide: bool, dark: bool) -> ListHarness {
        // At most one settling frame at build, so the 90 ms reveal is still ahead.
        let harness = egui_kittest::Harness::builder()
            .with_size(Vec2::new(400.0, 640.0))
            .with_step_dt(0.03)
            .with_max_steps(1)
            .build_ui_state(
                move |ui, state: &mut AppState| {
                    let t = Tokens::new(dark);
                    // kittest already wraps the UI in an 8 px outer margin, so 8 more
                    // puts the content 16 px in, as in the app.
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(t.bg).inner_margin(8))
                        .show(ui, |ui| {
                            if wide {
                                show_with_field_width(ui, state, t, None, 300.0, true);
                            } else {
                                show(ui, state, t, None);
                            }
                        });
                },
                state,
            );
        crate::theme::apply(&harness.ctx);
        // kittest starts with motion off; these tests want it on (`reduce_motion`
        // turns it off again). A wheel step lands at once, so the frame after it
        // shows the new rows.
        harness.ctx.all_styles_mut(|style| {
            style.animation_time = 0.2;
            style.scroll_animation = egui::style::ScrollAnimation::none();
        });
        harness
    }

    fn painted_of(harness: &ListHarness) -> Painted {
        let mut out = Painted::default();
        for clipped in &harness.output().shapes {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    /// Whether the row named `name` is still a skeleton (`aria-busy`).
    fn busy(harness: &ListHarness, name: &str) -> bool {
        harness.get_by_label(name).accesskit_node().is_busy()
    }

    fn names(state: &AppState, count: usize) -> Vec<String> {
        state
            .filtered
            .iter()
            .take(count)
            .map(|index| state.game_name(*index).to_owned())
            .collect()
    }

    /// Scrolls the list by `dy` points (negative moves the content up) within one
    /// frame. egui spreads a large wheel step over ~100 ms, so this is a trackpad
    /// gesture: Start and Move land together, End follows on the next frame.
    fn wheel(harness: &mut ListHarness, dy: f32) {
        harness.hover_at(Pos2::new(200.0, 320.0));
        for (phase, delta) in [(egui::TouchPhase::Start, 0.0), (egui::TouchPhase::Move, dy)] {
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, delta),
                phase,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.step();
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::ZERO,
            phase: egui::TouchPhase::End,
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn reduce_motion(harness: &ListHarness) {
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.0);
    }

    /// A state whose first row runs, for the live-dot and inset tests.
    fn running_first_row() -> (AppState, String) {
        let mut state = catalog_state();
        let index = state.filtered[0];
        let name = state.game_name(index).to_owned();
        state.rows.push(Row {
            game_id: state.game_id(index).unwrap().to_owned(),
            name: name.clone(),
            pid: 0,
            elapsed: Duration::from_secs(1),
        });
        (state, name)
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
            painted
                .lines
                .iter()
                .map(|line| &line.text)
                .collect::<Vec<_>>()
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
        // `.row`: 1 px transparent border, 8 px padding, 32 px art, 12 px gap -
        // inside the 8 px list padding.
        assert_eq!(name.pos.x, 8.0 + 1.0 + 8.0 + 32.0 + 12.0);
        assert_eq!(subtitle.pos.x, name.pos.x);
        assert!(
            subtitle.pos.y > name.pos.y,
            "the subtitle sits under the name"
        );
        assert!(subtitle.pos.y < name.pos.y + 24.0);
    }

    #[test]
    fn row_name_truncates_without_overlapping_dot() {
        let mut state = AppState::new(crate::state::AppDirs::default(), None, None);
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
        // The row keeps its 8 px inset from the window edge, plus its 1 px border.
        assert_eq!(dot.x, 400.0 - 8.0 - 1.0 - 8.0 - 4.0);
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
    fn scrollbar_fades_in_150_and_back_250() {
        // `transition: --sb 250ms`, and 150 ms into `.is-scrolling`/`.at-edge`:
        // the duration belongs to the state being entered.
        let mut bar = Scrollbar::default();
        bar.animate_to(Scrollbar::SCROLLING, true);
        bar.step(0.15, true);
        assert!((bar.alpha - Scrollbar::SCROLLING).abs() < 1e-6);

        bar.animate_to(Scrollbar::REST, true);
        bar.step(0.24, true);
        assert!(bar.animating(), "still fading after 240 ms: {}", bar.alpha);
        bar.step(0.01, true);
        assert!((bar.alpha - Scrollbar::REST).abs() < 1e-6);

        // Leaving the edge for `.is-scrolling` still takes 150 ms.
        bar.animate_to(Scrollbar::EDGE, true);
        bar.step(0.15, true);
        bar.animate_to(Scrollbar::SCROLLING, true);
        bar.step(0.15, true);
        assert!(
            (bar.alpha - Scrollbar::SCROLLING).abs() < 1e-6,
            "{}",
            bar.alpha
        );
    }

    #[test]
    fn portrait_hint_ends_12px_from_the_pane_edge() {
        // `.list-meta { padding: 0 12px . 16px }` against the pane, whose content
        // starts 16 px in (kittest's 8 px plus the panel's 8 px here).
        let mut harness = list_harness(catalog_state(), false, true);
        harness.run_steps(2);
        let painted = painted_of(&harness);
        let hint = painted
            .lines
            .iter()
            .find(|line| line.text == "Pick the game from your quest")
            .expect("the hint");
        assert!(
            (hint.pos.x + hint.size.x - (400.0 - 12.0)).abs() < 0.5,
            "ends at {}",
            hint.pos.x + hint.size.x
        );
    }

    #[test]
    fn wide_list_has_no_island_clearance() {
        // `.portrait .main:has(.player.visible) .list { padding-bottom: 96px }`;
        // the wide list keeps `.list`'s 8 px.
        let bottom = |wide: bool| {
            let mut state = catalog_state();
            state.select_game(state.filtered[0]);
            let mut harness = list_harness(state, wide, true);
            harness.run_steps(2);
            wheel(&mut harness, -1.0e6);
            harness.run_steps(4);
            list_offset(&harness)
        };
        let (portrait, wide) = (bottom(false), bottom(true));
        // The wide search row is the 44 px toggle's height, 4 px more than the
        // portrait field, so its list shows 4 px less.
        let row = TOGGLE_ROW_H - FIELD_H;
        assert!(
            (portrait - wide - (ISLAND_CLEARANCE - LIST_PAD_BOTTOM - row)).abs() < 0.5,
            "portrait {portrait}, wide {wide}"
        );
    }

    // ---------- Count, hint, field, chip (audit 08) ----------

    #[test]
    fn loading_count_uses_ellipsis() {
        let mut state = catalog_state();
        state.loading = true;
        assert_eq!(count_label(&state), "Loading games\u{2026}");
    }

    #[test]
    fn failed_load_count_is_empty() {
        let mut state = catalog_state();
        state.loading = false;
        state.catalog = None;
        state.filtered.clear();
        assert_eq!(count_label(&state), "", "no list, so no '0 games'");
    }

    #[test]
    fn list_meta_is_one_padded_line_box() {
        // `.list-meta { min-height: 24px; padding-bottom: var(--s1) }` under
        // `* { box-sizing: border-box }`: the 12 px / 1.5 line (18 px) plus the 8 px
        // padding is 26 px, and the list starts right under it. The wide field sits
        // 2 px down in its 44 px toggle row, so `.search`'s padding starts 2 px later.
        for wide in [false, true] {
            let row_gap = if wide { 2.0 } else { 0.0 };
            let state = catalog_state();
            let first = names(&state, 1).remove(0);
            let mut harness = list_harness(state, wide, true);
            harness.run_steps(2);
            let field = harness
                .query_all_by_role(egui::accesskit::Role::TextInput)
                .next()
                .expect("search box")
                .rect();
            let row = harness.get_by_label(&first).rect();
            assert!(
                (row.top() - (field.bottom() + row_gap + 8.0 + 26.0)).abs() < 0.5,
                "wide {wide}: the list starts {} below the field",
                row.top() - field.bottom()
            );
            let painted = painted_of(&harness);
            let count = painted
                .lines
                .iter()
                .find(|line| {
                    line.text.ends_with(" games")
                        && line.text.starts_with(|c: char| c.is_ascii_digit())
                })
                .expect("the count");
            let centre = count.pos.y + count.size.y / 2.0;
            assert!(
                (centre - (field.bottom() + row_gap + 8.0 + 9.0)).abs() < 0.5,
                "wide {wide}: the count is centred on its 18 px line, not the box: {centre}"
            );
        }
    }

    #[test]
    fn list_hint_is_portrait_only() {
        // `#listHint { display: none }`, `.portrait #listHint { display: inline }`.
        for (wide, shown) in [(false, true), (true, false)] {
            let mut harness = list_harness(catalog_state(), wide, true);
            harness.run_steps(2);
            assert_eq!(
                painted_of(&harness).has("Pick the game from your quest"),
                shown,
                "wide {wide}"
            );
        }
    }

    #[test]
    fn wide_search_field_fill_is_bg() {
        // `.search-field { background: var(--bg) }`; only the portrait override uses surface.
        let t = Tokens::new(true);
        for (wide, fill) in [(false, t.surface), (true, t.bg)] {
            let mut harness = list_harness(catalog_state(), wide, true);
            harness.run_steps(2);
            let painted = painted_of(&harness);
            assert!(
                painted
                    .rects
                    .iter()
                    .any(|(rect, f, _)| (rect.height() - FIELD_H).abs() < 0.01 && *f == fill),
                "wide {wide}: no 40 px field filled {fill:?}"
            );
        }
    }

    #[test]
    fn kbd_bottom_border_is_2px_exact() {
        // `kbd { border: 1px solid var(--border); border-bottom-width: 2px }`.
        let t = Tokens::new(true);
        let mut harness = list_harness(catalog_state(), false, true);
        harness.run_steps(2);
        let painted = painted_of(&harness);
        let chip = painted
            .rects
            .iter()
            .find(|(rect, fill, stroke)| {
                (rect.height() - KBD_H).abs() < 0.01
                    && *fill == t.surface
                    && stroke.color == t.border
            })
            .expect("the kbd chip")
            .0;
        assert!(
            painted.rects.iter().any(|(rect, fill, _)| *fill == t.border
                && (rect.height() - 2.0).abs() < 0.01
                && (rect.bottom() - chip.bottom()).abs() < 0.01
                && rect.left() >= chip.left() - 0.01
                && rect.right() <= chip.right() + 0.01),
            "a 2 px band on the chip's bottom edge: {chip:?}"
        );
    }

    // ---------- Rows (audit 09) ----------

    #[test]
    fn row_fill_fades_150ms() {
        // `.row { transition: background var(--dur-fast) var(--ease-out) }`.
        let t = Tokens::new(false);
        assert_eq!(row_fill(t, 0.0, 0.0), Color32::TRANSPARENT);
        assert_eq!(row_fill(t, 1.0, 0.0), t.hover);
        assert_eq!(row_fill(t, 0.0, 1.0), t.selected);
        assert_eq!(row_fill(t, 1.0, 1.0), t.selected);
        let half = row_fill(t, 0.5, 0.0);
        assert!(half != Color32::TRANSPARENT && half != t.hover, "{half:?}");
        assert_eq!(fade_seconds(0.2), DUR_FAST);
        assert_eq!(fade_seconds(0.0), 0.0, "reduce motion swaps at once");
    }

    #[test]
    fn live_dot_has_running_tooltip() {
        // `<span class="live-dot" title="Running">`.
        let (state, name) = running_first_row();
        let mut harness = list_harness(state, false, true);
        harness.run_steps(8);
        let row = harness.get_by_label(&name).rect();
        harness.hover_at(Pos2::new(row.right() - 13.0, row.center().y));
        harness.run_steps(40);
        assert!(harness.query_by_label("Running").is_some());
    }

    #[test]
    fn row_content_is_inset_by_border_box() {
        // `.row { border: 1px solid transparent; padding: 0 8px }` in border-box sizing.
        let (state, name) = running_first_row();
        let mut harness = list_harness(state, false, true);
        harness.run_steps(8);
        let row = harness.get_by_label(&name).rect();
        let painted = painted_of(&harness);
        let line = painted.line(&name).expect("the loaded name");
        assert!(
            (line.pos.x - (row.left() + 53.0)).abs() < 0.5,
            "{line:?} in {row:?}"
        );
        assert!(
            painted
                .rects
                .iter()
                .any(|(rect, _, _)| rect.size() == Vec2::splat(ART)
                    && (rect.left() - (row.left() + 9.0)).abs() < 0.5
                    && row.contains(rect.center())),
            "art at row.left + 9"
        );
        assert!(
            painted
                .circles
                .iter()
                .any(
                    |(centre, radius)| (centre.x - (row.right() - 13.0)).abs() < 0.5
                        && (centre.y - row.center().y).abs() < 0.5
                        && (radius - 4.0).abs() < 0.01
                ),
            "dot centre at row.right - 13"
        );
    }

    #[test]
    fn row_text_uses_css_leading() {
        // A 21 px name line (14/1.5) over a 15.6 px genre line (12/1.3), centred as
        // one 36.6 px block in the 46 px content box.
        let (state, name) = running_first_row();
        let mut harness = list_harness(state, false, true);
        harness.run_steps(8);
        let row = harness.get_by_label(&name).rect();
        let painted = painted_of(&harness);
        let title = painted.line(&name).expect("the name");
        let centre = |line: &Line| line.pos.y + line.size.y / 2.0 - row.top();
        assert!(
            (centre(title) - 16.2).abs() < 0.6,
            "name centre {}",
            centre(title)
        );
        let genre = painted
            .lines
            .iter()
            .find(|line| line.font_size == 12.0 && row.contains(line.pos + line.size / 2.0))
            .expect("the genre line");
        assert!(
            (centre(genre) - 34.5).abs() < 0.6,
            "genre centre {}",
            centre(genre)
        );
    }

    #[test]
    fn retry_is_btn_sm() {
        // The app's own Retry speaks the prototype's `.btn .btn-sm` language.
        let mut state = catalog_state();
        state.catalog = None;
        state.filtered.clear();
        state.loading = false;
        state.catalog_error = Some(String::from("offline"));
        let mut harness = list_harness(state, false, true);
        harness.run_steps(2);
        let painted = painted_of(&harness);
        let retry = painted.line("Retry").expect("the Retry label");
        assert_eq!(retry.font_size, 13.0);
        assert_eq!(retry.family, Weight::SemiBold.family());
        assert!((retry.spacing - 0.26).abs() < 0.01, "{}", retry.spacing);
    }

    // ---------- Loading skeleton and scrollbar (audit 10) ----------

    #[test]
    fn loading_skeleton_uses_the_bled_row_geometry() {
        let t = Tokens::new(true);
        let mut state = catalog_state();
        state.loading = true;
        let mut harness = list_harness(state, false, true);
        reduce_motion(&harness);
        harness.run_steps(2);
        let painted = painted_of(&harness);
        let slots: Vec<Rect> = painted
            .rects
            .iter()
            .filter(|(rect, fill, _)| rect.size() == Vec2::splat(ART) && *fill == t.muted)
            .map(|(rect, _, _)| *rect)
            .collect();
        assert_eq!(slots.len(), SKELETONS, "{slots:?}");
        assert!(
            (slots[0].left() - 16.0).abs() < 0.5,
            "art at x 16: {:?}",
            slots[0]
        );
        let bar = painted
            .rects
            .iter()
            .find(|(rect, fill, _)| (rect.height() - 12.0).abs() < 0.01 && *fill == t.muted)
            .expect("a text bar")
            .0;
        assert!(
            (bar.width() - 226.8).abs() < 1.0,
            "70 % of the text column: {bar:?}"
        );
    }

    #[test]
    fn auto_hiding_scrollbar_helper_is_shared() {
        let ctx = egui::Context::default();
        let id = Id::new("probe-scrollbar");
        let t = Tokens::new(true);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let bar = AutoScrollbar::begin(ui, t, id);
            assert!(!ui.spacing().scroll.floating, "the track keeps its space");
            assert_eq!(ui.spacing().scroll.bar_width, 6.0);
            bar.end(
                ui,
                40.0,
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0)),
                true,
            );
        });
        let stored: Scrollbar = ctx.data(|d| d.get_temp(id)).expect("kept between frames");
        assert_eq!(stored.offset, 40.0);
        assert_eq!(stored.idle, 0.0, "an offset change counts as scrolling");
    }

    // ---------- Row skeletons (owner request, prototype renderRows/skelRow) ----------

    #[test]
    fn skeleton_bar_widths_vary_by_game() {
        // `parseInt(g.id.slice(-3), 10) || 0`, then `45 + n % 40` and `28 + n % 24` percent.
        assert_eq!(skeleton_bars("1205090671527071784"), (69, 44));
        assert_eq!(skeleton_bars("7"), (52, 35));
        assert_eq!(skeleton_bars("x"), (45, 28));
        assert_eq!(
            skeleton_bars("1x4"),
            (46, 29),
            "parseInt keeps the leading digits"
        );
    }

    #[test]
    fn rows_are_skeletons_until_scroll_pauses() {
        let state = catalog_state();
        let names = names(&state, 40);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(1);
        assert!(busy(&harness, &names[0]), "a row starts as a skeleton");
        harness.run_steps(4);
        assert!(
            !busy(&harness, &names[0]),
            "on-screen rows load once the list rests"
        );

        // Scroll ten rows: the rows that come into view arrive as skeletons…
        wheel(&mut harness, -480.0);
        harness.run_steps(1);
        let incoming = names
            .iter()
            .skip(12)
            .find(|name| harness.query_by_label(name).is_some())
            .expect("a row scrolled into view")
            .clone();
        assert!(
            busy(&harness, &incoming),
            "{incoming} loaded while scrolling"
        );
        // …and load 90 ms after the scroll stops.
        harness.run_steps(12);
        assert!(!busy(&harness, &incoming), "{incoming} never loaded");

        // The overscan row below the view stays a skeleton.
        let viewport_bottom = 640.0;
        let below = names.iter().find(|name| {
            harness
                .query_by_label(name)
                .is_some_and(|node| node.rect().top() >= viewport_bottom)
        });
        if let Some(below) = below {
            assert!(busy(&harness, below), "{below} below the view loaded");
        }
    }

    #[test]
    fn search_results_are_skeletons_until_typing_pauses() {
        let mut harness = list_harness(catalog_state(), false, true);
        harness.run_steps(6);
        harness.state_mut().query = String::from("rounds");
        harness.state_mut().apply_query();
        harness.run_steps(1);
        let matches = harness.state().filtered.len();
        let count = format!("{matches} match{}", if matches == 1 { "" } else { "es" });
        assert!(
            painted_of(&harness).has(&count),
            "the count updates at once: {count}"
        );
        assert!(busy(&harness, "Rounds"));
        harness.run_steps(3);
        assert!(
            busy(&harness, "Rounds"),
            "still inside the 180 ms typing pause"
        );
        harness.run_steps(4);
        assert!(!busy(&harness, "Rounds"));
    }

    #[test]
    fn selected_row_is_never_a_skeleton() {
        let mut state = catalog_state();
        let index = state.filtered[3];
        let name = state.game_name(index).to_owned();
        state.select_game(index);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(1);
        assert!(!busy(&harness, &name));
    }

    #[test]
    fn skeleton_row_keeps_accessible_name_and_busy() {
        let state = catalog_state();
        let name = names(&state, 1).remove(0);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(1);
        let node = harness.get_by_label(&name);
        assert_eq!(
            node.accesskit_node().label().as_deref(),
            Some(name.as_str())
        );
        assert!(node.accesskit_node().is_busy());
    }

    #[test]
    fn placeholders_step_to_selected_on_hover() {
        // Light: `--hover` equals `--muted`, so a hovered row's placeholders step to
        // `--selected` to stay visible.
        let t = Tokens::new(false);
        let state = catalog_state();
        let name = names(&state, 1).remove(0);
        let mut harness = list_harness(state, false, false);
        reduce_motion(&harness);
        let row = harness.get_by_label(&name).rect();
        harness.hover_at(row.center());
        harness.run_steps(1);
        assert!(busy(&harness, &name), "still inside the 90 ms pause");
        let painted = painted_of(&harness);
        let in_row = |rect: &Rect| row.contains(rect.center());
        assert!(
            painted.rects.iter().any(|(rect, fill, _)| in_row(rect)
                && rect.size() == Vec2::splat(ART)
                && *fill == t.selected),
            "the art slot"
        );
        assert!(
            painted.rects.iter().any(|(rect, fill, _)| in_row(rect)
                && (rect.height() - 10.5).abs() < 0.01
                && *fill == t.selected),
            "the name bar"
        );
    }

    #[test]
    fn revealed_rows_stay_loaded_until_the_search_changes() {
        let state = catalog_state();
        let first = names(&state, 1).remove(0);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(6);
        assert!(!busy(&harness, &first));
        wheel(&mut harness, -480.0);
        harness.run_steps(12);
        wheel(&mut harness, 480.0);
        harness.run_steps(1);
        assert!(
            !busy(&harness, &first),
            "scrolling back shows a loaded row at once"
        );

        harness.state_mut().query = String::from("r");
        harness.state_mut().apply_query();
        harness.run_steps(12);
        harness.state_mut().query.clear();
        harness.state_mut().apply_query();
        harness.run_steps(1);
        assert!(busy(&harness, &first), "a new term clears the loaded rows");
    }

    fn list_offset(harness: &ListHarness) -> f32 {
        harness
            .ctx
            .data(|d| d.get_temp::<Scrollbar>(Id::new("native-list-scrollbar")))
            .expect("the list has drawn")
            .offset
    }

    #[test]
    fn a_new_term_scrolls_to_the_top() {
        // `if (lastTerm !== null) { list.scrollTop = 0; . }`, even when the kept
        // selection is the second match and already fits on screen.
        let mut state = catalog_state();
        let (first, second) = (state.filtered[0], state.filtered[1]);
        let pair = |name: &str| name.to_lowercase();
        let (a, b) = (pair(state.game_name(first)), pair(state.game_name(second)));
        let letter = a
            .chars()
            .find(|c| c.is_alphanumeric() && b.contains(*c))
            .expect("the first two games share a letter");
        state.select_game(second);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(4);
        wheel(&mut harness, -2000.0);
        harness.run_steps(4);
        assert!(list_offset(&harness) > 1000.0, "the list scrolled down");

        harness.state_mut().query = letter.to_string();
        harness.state_mut().apply_query_from_input();
        harness.run_steps(4);
        assert_eq!(
            harness.state().selected_index(),
            Some(second),
            "the visible selection is kept"
        );
        assert!(list_offset(&harness) < 0.5, "{}", list_offset(&harness));
    }

    #[test]
    fn a_new_term_leaves_a_far_selection_below_the_fold() {
        // `renderList` only sets `scrollTop = 0` for a new term; a kept selection
        // far down the list stays out of view, as in the prototype.
        let mut state = catalog_state();
        state.query = "team fortress".to_owned();
        state.apply_query();
        let index = state.filtered[0];
        state.select_game(index);
        let mut harness = list_harness(state, true, true);
        harness.run_steps(4);
        harness.state_mut().query.clear();
        harness.state_mut().apply_query_from_input();
        harness.run_steps(4);
        let position = harness.state().selected_row().expect("still selected");
        assert!(position > 50, "the test needs a far row: {position}");
        assert!(list_offset(&harness) < 0.5, "{}", list_offset(&harness));
    }

    #[test]
    fn search_is_disabled_while_loading() {
        // `<input id="q" . disabled>` until the catalog arrives.
        let base = std::env::temp_dir().join("dgf-list-loading");
        let state = AppState::new(
            crate::state::AppDirs::new(base.join("games"), base.join("bin"), base.join("cache")),
            None,
            None,
        );
        assert!(state.loading);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(2);
        let search = harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("search box");
        assert!(search.accesskit_node().is_disabled());

        harness
            .state_mut()
            .set_catalog(crate::ui::test_support::sample_games());
        harness.run_steps(2);
        let search = harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("search box");
        assert!(!search.accesskit_node().is_disabled());
    }

    #[test]
    fn reveal_deadline_only_moves_later() {
        let mut reveal = Reveal::default();
        reveal.schedule(1.0, SEARCH_IDLE);
        reveal.schedule(1.01, REVEAL_IDLE);
        assert_eq!(
            reveal.due,
            Some(1.0 + SEARCH_IDLE),
            "a scroll can't cut the typing pause"
        );
        reveal.schedule(1.2, REVEAL_IDLE);
        assert_eq!(reveal.due, Some(1.2 + REVEAL_IDLE));
    }

    #[test]
    fn reduced_motion_placeholders_are_static() {
        let t = Tokens::new(true);
        let state = catalog_state();
        let name = names(&state, 1).remove(0);
        let mut harness = list_harness(state, false, true);
        reduce_motion(&harness);
        harness.run_steps(1);
        let row = harness.get_by_label(&name).rect();
        let slot = |harness: &ListHarness| {
            painted_of(harness)
                .rects
                .iter()
                .find(|(rect, _, _)| row.contains(rect.center()) && rect.size() == Vec2::splat(ART))
                .map(|(_, fill, _)| *fill)
        };
        assert_eq!(slot(&harness), Some(t.muted), "no pulse");
        harness.run_steps(1);
        assert_eq!(slot(&harness), Some(t.muted), "still no pulse");
        harness.run_steps(4);
        assert!(!busy(&harness, &name), "rows still fill in after the pause");
        let line = painted_of(&harness);
        let line = line.line(&name).expect("the loaded name");
        assert_eq!(line.opacity, 1.0, "no fade-in");
    }

    #[test]
    fn loaded_rows_fade_in_over_180ms() {
        let state = catalog_state();
        let name = names(&state, 1).remove(0);
        let mut harness = list_harness(state, false, true);
        harness.run_steps(4);
        let painted = painted_of(&harness);
        let line = painted.line(&name).expect("the row just loaded");
        assert!(line.opacity < 1.0, "fading in: {}", line.opacity);
        harness.run_steps(8);
        let painted = painted_of(&harness);
        assert_eq!(painted.line(&name).expect("loaded").opacity, 1.0);
    }

    // ---------- List keys (audit 08) ----------

    #[test]
    fn slash_and_ctrl_k_wait_for_catalog() {
        // `if ((e.key === '/' || ctrl+k) && !typing && loaded)`.
        let mut state = catalog_state();
        state.loading = true;
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);
        let focused = |harness: &egui_kittest::Harness<'static, crate::ui::test_support::App>| {
            harness.ctx.memory(|memory| memory.focused())
        };
        harness.key_press(egui::Key::Slash);
        harness.run_steps(1);
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::K);
        harness.run_steps(1);
        assert_ne!(
            focused(&harness),
            Some(Id::new(SEARCH_ID)),
            "focused while loading"
        );
        harness.state_mut().state.loading = false;
        harness.run_steps(1);
        harness.key_press(egui::Key::Slash);
        harness.run_steps(2);
        assert_eq!(focused(&harness), Some(Id::new(SEARCH_ID)));
    }

    #[test]
    fn escape_clears_search_and_keeps_caret() {
        // `else if (e.key === 'Escape' && typing) { q.value = ''; renderList(); }`.
        let mut state = catalog_state();
        state.query = String::from("dokapon");
        state.apply_query();
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::K);
        harness.run_steps(2);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().state.query.is_empty());
        assert_eq!(
            harness.ctx.memory(|memory| memory.focused()),
            Some(Id::new(SEARCH_ID)),
            "the caret stays in the search box"
        );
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
            (
                position,
                state.game_name(state.filtered[position]).to_owned(),
            )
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
        // the band the island floats over, so the list has to lift it out. Esc
        // only clears while typing in the box (`e.key === 'Escape' && typing`).
        harness
            .ctx
            .memory_mut(|memory| memory.request_focus(Id::new(SEARCH_ID)));
        harness.run_steps(2);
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
