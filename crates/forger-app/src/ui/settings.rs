//! The settings dialog and the custom-duration dialog.
//!
//! Ported from the prototype's portrait layout: `.dialog` (L472–476),
//! `#settingsDialog` / `.segmented` / `.setting-row` / `.switch` /
//! `.settings-action` (L579–626), the portrait compact overrides (L119–126)
//! and the markup of `#settingsDialog` / `#customGoal` (L692–711).
//!
//! The prototype's rhythm is pixel specific (12 px rows, a 21 px label line
//! box over an 18 px description line, a 44 px head pulled up and out by
//! 8 px), so each row is placed by hand from the CSS box model instead of
//! egui's default widget spacing.

use eframe::egui::epaint::Shadow;
use eframe::egui::epaint::text::LayoutJob;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, Label, Layout, Margin, Modal, Rect,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextWrapMode, Ui, UiBuilder, Vec2,
};

use super::caption;
use super::tokens::{self, DUR, DUR_FAST, R, R_SM, S1, S2, Tokens, Weight};
use super::widgets::{self, Icon};
use crate::prefs::Appearance;
use crate::state::AppState;

// ---------- Copy (markup L692–711, verbatim) ----------

const TITLE: &str = "Settings";
const APPEARANCE: &str = "Appearance";
const APPEARANCE_DESC: &str = "System follows your Windows setting.";
const THEMES: [(Appearance, &str); 3] = [
    (Appearance::System, "System"),
    (Appearance::Light, "Light"),
    (Appearance::Dark, "Dark"),
];
const AUTO_RUNNING: &str = "Open Running automatically";
const AUTO_RUNNING_DESC: &str = "Show the panel when the first game starts in a wide window.";
const AUTO_UPDATE: &str = "Check for updates automatically";
const AUTO_UPDATE_DESC: &str = "Look for a new version each time the app opens.";
const REDUCE_MOTION: &str = "Reduce motion";
const REDUCE_MOTION_DESC: &str =
    "Skip animations. Your system\u{2019}s reduced-motion setting always applies.";
const VERSION_LABEL: &str = "Version";
const APP_NAME: &str = "Game Spoofer";
const CLOSE_LABEL: &str = "Close settings";
const CLOSE_CAPTION: &str = "Close";
// The two settings this app adds, in the prototype's row styles.
const CONFIRM_CLOSE: &str = "Confirm before closing";
const CONFIRM_CLOSE_DESC: &str = "Ask first while a game is still showing on Discord.";
const DATA_FOLDER: &str = "Data folder";

const GOAL_TITLE: &str = "Custom duration";
const GOAL_DESC: &str = "Set a local time goal for this game.";
const MINUTES_LABEL: &str = "Minutes";
const CANCEL: &str = "Cancel";
const SET_DURATION: &str = "Set duration";

// The close confirmation, in the custom-duration dialog's style.
const CLOSE_CONFIRM_TITLE: &str = "Stop running games?";
const CLOSE_AND_STOP: &str = "Close and stop";

// ---------- Geometry (CSS L119, L472–476, L579–626) ----------

/// `#settingsDialog { width: min(352px, calc(100% - 32px)) }` in portrait.
const MAX_WIDTH: f32 = 352.0;
/// `max-height: min(560px, calc(100dvh - 80px))` in portrait.
const MAX_HEIGHT: f32 = 560.0;
/// Both dialogs keep `calc(100% - 32px)` at most.
const WINDOW_INSET: f32 = 32.0;
/// `.dialog { padding: var(--s3) }` before the portrait override to 16.
const WIDE_PAD: f32 = 24.0;
/// `--s2`: the portrait dialog padding.
const PORTRAIT_PAD: f32 = 16.0;
/// `.settings-action { min-height: 44px; min-width: 44px }`.
const HEAD_HEIGHT: f32 = 44.0;
/// `#customGoal input` and `#customGoal button` both set `min-height: 44px`.
const CONTROL_HEIGHT: f32 = 44.0;
/// `.portrait .settings-head { margin: -8px -8px 0 0 }`.
const HEAD_LIFT: f32 = 8.0;
/// `.portrait .setting-row { padding: 12px 0 }`.
const ROW_PAD: f32 = 12.0;
/// `.portrait .setting-row { gap: 12px }`.
const ROW_GAP: f32 = 12.0;
/// `.segmented label { min-height: 36px }`.
const SEGMENT_HEIGHT: f32 = 36.0;
/// `.segmented { padding: 2px; gap: 2px }`.
const SEGMENT_PAD: f32 = 2.0;
/// `.switch { width: 40px; height: 24px }`.
const SWITCH_SIZE: Vec2 = Vec2::new(40.0, 24.0);
/// The switch thumb is an 8 px radius circle sliding between two positions.
const THUMB_RADIUS: f32 = 8.0;
const THUMB_OFF_X: f32 = 12.0;
const THUMB_ON_X: f32 = 28.0;
/// The dialog fades in and rises 6 px over `--dur` (200 ms).
const RISE: f32 = 6.0;
/// `:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px }`.
const RING_WIDTH: f32 = 2.0;
const RING_OFFSET: f32 = 2.0;

// ---------- Type (CSS L119–126, L608–613, L128–129) ----------

const TITLE_SIZE: f32 = 18.0;
const LABEL_SIZE: f32 = 14.0;
const LABEL_LINE: f32 = 21.0; // 14 × 1.5
const DESC_SIZE: f32 = 12.0;
const SEGMENT_SIZE: f32 = 13.0;
const VERSION_SIZE: f32 = 13.0;

/// The rhythm and type of the settings dialog: the `.portrait` overrides (L119–126)
/// below 880 px, the base rules (L614–619) in a wide window.
#[derive(Clone, Copy)]
struct Metrics {
    /// `.portrait .settings-head { margin: -8px -8px 0 0 }`.
    lift: f32,
    /// `.setting-row { padding: 16px 0; gap: 16px }`.
    row_pad: f32,
    row_gap: f32,
    /// `.settings-head h2 { font: 700 24px/1.2 }`.
    title_size: f32,
    title_spacing: f32,
    /// `.setting-row small { margin-top: 4px; font-size: 13px }`.
    desc_size: f32,
    desc_spacing: f32,
    desc_gap: f32,
    /// `.portrait .theme-row { flex-direction: column }`: the picker under its label,
    /// in equal thirds; otherwise beside it at its own width.
    stacked: bool,
}

impl Metrics {
    fn title_line(&self) -> f32 {
        self.title_size * 1.2
    }

    fn desc_line(&self) -> f32 {
        self.desc_size * 1.5
    }
}

const PORTRAIT_METRICS: Metrics = Metrics {
    lift: HEAD_LIFT,
    row_pad: ROW_PAD,
    row_gap: ROW_GAP,
    title_size: TITLE_SIZE,
    title_spacing: -0.01,
    desc_size: DESC_SIZE,
    desc_spacing: 0.01,
    desc_gap: 2.0,
    stacked: true,
};

const WIDE_METRICS: Metrics = Metrics {
    lift: 0.0,
    row_pad: 16.0,
    row_gap: 16.0,
    title_size: 24.0,
    title_spacing: 0.0,
    desc_size: 13.0,
    desc_spacing: 0.0,
    desc_gap: 4.0,
    stacked: false,
};

/// `.segmented label { padding: 0 12px }` round its text, in the wide row.
fn segment_width(ctx: &egui::Context, label: &str) -> f32 {
    let job = line_job(
        ctx,
        label,
        SEGMENT_SIZE,
        Weight::Medium,
        Color32::PLACEHOLDER,
        0.02,
        SEGMENT_SIZE * 1.5,
    );
    ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().x + 24.0
}

/// The whole `.segmented` control's width beside its label: three segments, two
/// gaps, the padding and the border.
fn segmented_width(ctx: &egui::Context) -> f32 {
    THEMES
        .iter()
        .map(|(_, label)| segment_width(ctx, label))
        .sum::<f32>()
        + 4.0 * SEGMENT_PAD
        + 2.0
}

// ---------- State keys ----------

const OPEN_AT: &str = "settings-open-at";
const OPENER: &str = "settings-opener";
const CLOSE_ID: &str = "settings-close";
const CLOSE_NEXT: &str = "settings-close-next";
const GOAL_CLOSE_NEXT: &str = "custom-goal-close-next";
const GOAL_OPEN_AT: &str = "custom-goal-open-at";
const GOAL_OPENER: &str = "custom-goal-opener";
const GOAL_TEXT: &str = "custom-goal-text";
const GOAL_SELECT: &str = "custom-goal-select-all";
const GOAL_INPUT_ID: &str = "custom-goal-minutes";
const GOAL_ERROR: &str = "custom-goal-error";
/// When the settings close fade started, and the progress it started from.
const CLOSING_AT: &str = "settings-closing-at";
const QUIT_CLOSE_NEXT: &str = "close-confirm-close-next";
const QUIT_OPEN_AT: &str = "close-confirm-open-at";
const QUIT_OPENER: &str = "close-confirm-opener";

/// The tokens and policy a dialog paints with.
#[derive(Clone, Copy)]
struct Look {
    t: Tokens,
    dark: bool,
    reduce_motion: bool,
}

/// The two dialogs differ only in their width, padding and height cap.
#[derive(Clone, Copy)]
struct Geometry {
    content_width: f32,
    max_content_height: f32,
    pad: f32,
}

impl Geometry {
    /// `#settingsDialog`: in the portrait layout 352 × 560 at most with 16 px
    /// padding; in a wide window `min(440px, …)` wide, `90vh` tall, 24 px padding.
    fn settings(window: Vec2, wide: bool) -> Self {
        if wide {
            Self::new(window, 440.0, window.y * 0.9, WIDE_PAD)
        } else {
            Self::new(
                window,
                MAX_WIDTH,
                (window.y - 80.0).min(MAX_HEIGHT),
                PORTRAIT_PAD,
            )
        }
    }

    /// `#customGoal`: `.dialog` at 400 px, `calc(100% - 32px)` at most, 24 px padding.
    fn goal(window: Vec2) -> Self {
        Self::new(window, 400.0, f32::INFINITY, WIDE_PAD)
    }

    fn new(window: Vec2, max_width: f32, max_height: f32, pad: f32) -> Self {
        // Width and height are border-box: the 1 px border and both paddings sit inside.
        let outer_width = (window.x - WINDOW_INSET).max(0.0).min(max_width);
        let max_height = max_height.max(0.0);
        Self {
            content_width: (outer_width - 2.0 * pad - 2.0).max(0.0),
            max_content_height: (max_height - 2.0 * pad - 2.0).max(0.0),
            pad,
        }
    }

    fn rise(&self, progress: f32) -> f32 {
        RISE * (1.0 - progress)
    }

    /// The dialog's border-box size for a body of `body` height.
    fn outer_size(&self, body: f32) -> Vec2 {
        Vec2::new(
            self.content_width + 2.0 * self.pad + 2.0,
            body + 2.0 * self.pad + 2.0,
        )
    }

    fn frame(&self, look: Look, progress: f32) -> Frame {
        let t = look.t;
        Frame::new()
            .fill(dialog_fill(look).gamma_multiply(progress))
            .stroke(Stroke::new(1.0, t.border.gamma_multiply(progress)))
            .corner_radius(R)
            .inner_margin(self.pad)
            .shadow(Shadow {
                offset: [0, 16],
                blur: 40,
                spread: 0,
                color: t.shadow.gamma_multiply(progress),
            })
    }
}

/// `.dialog { background: var(--bg) }`, `html.dark .dialog { background: var(--surface) }`.
fn dialog_fill(look: Look) -> Color32 {
    if look.dark { look.t.surface } else { look.t.bg }
}

/// `.segmented label:has(input:checked) { background: var(--bg) }`, and in the
/// dark theme `background: var(--selected)`.
fn segment_fill(selected: bool, dark: bool, t: Tokens) -> Color32 {
    if !selected {
        Color32::TRANSPARENT
    } else if dark {
        t.selected
    } else {
        t.bg
    }
}

/// `box-shadow: 0 1px 2px var(--shadow)`: only the 1 px band just below the
/// segment shows. Painting a shadow *under* the fill would darken the
/// translucent `selected` fill instead of lifting the segment off the track.
fn segment_shadow(segment: Rect) -> Rect {
    let inset = f32::from(R_SM);
    Rect::from_min_max(
        egui::pos2(segment.left() + inset, segment.bottom()),
        egui::pos2(segment.right() - inset, segment.bottom() + 1.0),
    )
}

/// The `:focus-visible` ring: a 2 px stroke at `offset` outside `rect`.
fn ring_rect(rect: Rect, offset: f32) -> Rect {
    rect.expand(offset)
}

/// Rings are painted on the dialog's own painter (clipped to its padding box,
/// like CSS `overflow` on a padded box), never on the scroll content: the head
/// hangs 8 px above the scroll viewport and the last segment sits on its right
/// edge, so the content's clip would cut their rings.
fn ring(painter: &egui::Painter, rect: Rect, radius: u8, offset: f32, t: Tokens) {
    painter.rect_stroke(
        ring_rect(rect, offset),
        CornerRadius::same(radius),
        Stroke::new(RING_WIDTH, t.fg),
        StrokeKind::Outside,
    );
}

/// Whether `response` shows its ring: focused, and `:focus-visible`.
fn keyboard_focus(ui: &Ui, response: &egui::Response) -> bool {
    response.has_focus() && widgets::focus_visible(ui.ctx())
}

/// The prototype's caption shows on hover, and on focus only when it is
/// `:focus-visible`: a dialog opened with the mouse autofocuses its close button
/// without a caption, one opened from the keyboard shows it.
fn attach_caption(ui: &Ui, response: &egui::Response, text: &str) {
    if response.hovered() || keyboard_focus(ui, response) {
        caption::attach(response, text);
    }
}

/// The switch thumb's animation time: `--dur-fast` (150 ms) unless motion is reduced.
fn switch_seconds(reduce_motion: bool) -> f32 {
    if reduce_motion { 0.0 } else { DUR_FAST }
}

/// The thumb centre for an animation progress in `0..=1` (4 px from each end).
fn thumb_x(track: Rect, progress: f32) -> f32 {
    track.left() + THUMB_OFF_X + (THUMB_ON_X - THUMB_OFF_X) * progress
}

/// The dialog's open progress: a 200 ms eased fade-rise, or a snap when the
/// user asked for reduced motion. Also reports the first frame after opening.
fn begin(ctx: &egui::Context, key: &str, reduce_motion: bool) -> (f32, bool) {
    let id = Id::new(key);
    let now = ctx.input(|input| input.time);
    let first = ctx.data(|data| data.get_temp::<f64>(id).is_none());
    let start = ctx.data_mut(|data| *data.get_temp_mut_or_insert_with(id, || now));
    if reduce_motion {
        return (1.0, first);
    }
    let t = ((now - start) as f32 / DUR).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    (tokens::ease_out(t), first)
}

/// Remember what had focus before the dialog opened, so it can be returned.
fn remember_opener(ctx: &egui::Context, key: &str) {
    let previous = ctx.memory(|memory| memory.focused());
    ctx.data_mut(|data| data.insert_temp(Id::new(key), previous));
}

/// Move focus into the dialog *after* its widgets exist: a focus request made
/// before them is surrendered by the click that opened the dialog.
fn take_focus(ctx: &egui::Context, target: Id) {
    ctx.memory_mut(|memory| memory.request_focus(target));
}

/// The modal layer a dialog sets stays in force for one more frame, which would
/// surrender focus given back to a control underneath it. Closing is therefore
/// deferred by one frame: that frame draws nothing, so the focus lands cleanly.
fn take_deferred_close(ctx: &egui::Context, key: &str) -> bool {
    let id = Id::new(key);
    if !ctx.data(|data| data.get_temp::<bool>(id).unwrap_or(false)) {
        return false;
    }
    ctx.data_mut(|data| data.insert_temp(id, false));
    true
}

fn defer_close(ctx: &egui::Context, key: &str) {
    ctx.data_mut(|data| data.insert_temp(Id::new(key), true));
    ctx.request_repaint();
}

/// Drop the open stamp and give focus back to the control that opened the dialog.
fn finish(ctx: &egui::Context, open_key: &str, opener_key: &str) {
    ctx.data_mut(|data| data.remove_temp::<f64>(Id::new(open_key)));
    let opener = ctx
        .data_mut(|data| data.remove_temp::<Option<Id>>(Id::new(opener_key)))
        .flatten();
    if let Some(opener) = opener {
        ctx.memory_mut(|memory| memory.request_focus(opener));
    }
}

/// A child `Ui` over an exact rect: it paints and registers accessibility nodes,
/// but never moves the parent's cursor, so the hand layout above stays exact.
fn text_child(ui: &mut Ui, rect: Rect, salt: &str, layout: Layout, add: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(salt).layout(layout));
    child.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
    add(&mut child);
}

/// `<dialog aria-labelledby>`: the dialog's content `Ui` becomes a dialog node named
/// by its heading, so every control inside is announced within it.
fn dialog_node(ui: &Ui, name: &str) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_role(egui::accesskit::Role::Dialog);
        node.set_label(name);
    });
}

/// A line of text with the CSS line box height applied.
fn line_job(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    weight: Weight,
    color: Color32,
    letter_spacing_em: f32,
    line_height: f32,
) -> LayoutJob {
    let mut job = tokens::text(ctx, text, size, weight, color, letter_spacing_em);
    for section in &mut job.sections {
        section.format.line_height = Some(line_height);
    }
    job
}

fn mono_job(text: &str, size: f32, color: Color32, line_height: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), tokens::mono(size), color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = 0.02 * size;
        section.format.line_height = Some(line_height);
    }
    job
}

fn galley(ui: &Ui, mut job: LayoutJob) -> std::sync::Arc<egui::Galley> {
    job.wrap.max_width = f32::INFINITY;
    ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
}

/// The height of `text` at `size` wrapped to `wrap`, on the CSS line box.
fn wrapped_height(
    ctx: &egui::Context,
    text: &str,
    size: f32,
    letter_spacing: f32,
    wrap: f32,
) -> f32 {
    let mut job = tokens::text(
        ctx,
        text,
        size,
        Weight::Regular,
        Color32::PLACEHOLDER,
        letter_spacing,
    );
    for section in &mut job.sections {
        section.format.line_height = Some(size * 1.5);
    }
    job.wrap.max_width = wrap;
    ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().y
}

/// The height the settings rows will draw, measured from the same box model, so
/// the dialog can be given its exact size on the first frame: an anchored `Area`
/// lays its content out inside the rect it remembered, so it cannot grow into a
/// scroll area on its own.
fn body_height(ctx: &egui::Context, width: f32, m: Metrics) -> f32 {
    let description =
        |text: &str, wrap: f32| wrapped_height(ctx, text, m.desc_size, m.desc_spacing, wrap);
    let theme = 1.0 + m.row_pad + theme_layout(ctx, width, m).content_h + m.row_pad;
    let mut total = HEAD_HEIGHT - m.lift + theme;
    let switch_width = width - SWITCH_SIZE.x - m.row_gap;
    // `.setting-row:last-of-type { padding-bottom: 0 }`: the last `label` row and
    // the last `div` row (Data folder).
    for (text, pad_bottom) in [
        (AUTO_RUNNING_DESC, m.row_pad),
        (AUTO_UPDATE_DESC, m.row_pad),
        (REDUCE_MOTION_DESC, m.row_pad),
        (CONFIRM_CLOSE_DESC, 0.0),
    ] {
        let text_height =
            (LABEL_LINE + m.desc_gap + description(text, switch_width)).max(SWITCH_SIZE.y);
        total += 1.0 + m.row_pad + text_height + pad_bottom;
    }
    total += 1.0 + m.row_pad + LABEL_LINE + m.desc_gap + m.desc_line() + m.row_pad;
    total + 1.0 + m.row_pad + LABEL_LINE
}

/// `.segmented` with its padding and border.
const SEGMENTED_HEIGHT: f32 = SEGMENT_HEIGHT + 2.0 * SEGMENT_PAD + 2.0;

/// Where the theme row puts its text and its picker.
struct ThemeLayout {
    /// Width of the label and description column.
    text_w: f32,
    text_h: f32,
    /// The row's content height: stacked, text then picker; side by side, the taller.
    content_h: f32,
}

fn theme_layout(ctx: &egui::Context, width: f32, m: Metrics) -> ThemeLayout {
    let text_w = if m.stacked {
        width
    } else {
        width - segmented_width(ctx) - m.row_gap
    };
    let desc = wrapped_height(ctx, APPEARANCE_DESC, m.desc_size, m.desc_spacing, text_w);
    let text_h = LABEL_LINE + m.desc_gap + desc;
    let content_h = if m.stacked {
        text_h + S1 + SEGMENTED_HEIGHT
    } else {
        text_h.max(SEGMENTED_HEIGHT)
    };
    ThemeLayout {
        text_w,
        text_h,
        content_h,
    }
}

/// Height of the custom-duration body: no wrapping text, so it is its constants.
fn goal_body_height() -> f32 {
    let title = TITLE_SIZE * 1.3;
    title
        + S1
        + LABEL_LINE
        + WIDE_PAD
        + LABEL_LINE
        + S1
        + CONTROL_HEIGHT
        + MESSAGE_GAP
        + MESSAGE_LINE
        + S2
        + CONTROL_HEIGHT
}

/// The minutes message: 4 px under the field, one 12 px / 1.4 line.
const MESSAGE_GAP: f32 = 4.0;
const MESSAGE_LINE: f32 = 16.8;
/// The alert circle in front of the message.
const ALERT_SIZE: f32 = 14.0;

/// An alert: a circle with an exclamation mark, in the message's ink.
fn paint_alert_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    painter.circle_stroke(center, ALERT_SIZE / 2.0 - 0.75, stroke);
    painter.line_segment(
        [
            center + Vec2::new(0.0, -3.25),
            center + Vec2::new(0.0, 0.75),
        ],
        stroke,
    );
    painter.circle_filled(center + Vec2::new(0.0, 3.0), 0.9, color);
}

// ---------- The settings dialog ----------

/// The settings dialog, typeset for a `wide` window or for the portrait layout.
pub fn show(
    ctx: &egui::Context,
    state: &mut AppState,
    t: Tokens,
    dark: bool,
    os_motion: bool,
    wide: bool,
) {
    if take_deferred_close(ctx, CLOSE_NEXT) {
        state.settings_open = false;
        ctx.data_mut(|data| data.remove_temp::<(f64, f32)>(Id::new(CLOSING_AT)));
        finish(ctx, OPEN_AT, OPENER);
        return;
    }
    let look = Look {
        t,
        dark,
        reduce_motion: state.prefs.reduce_motion || os_motion,
    };
    let metrics = if wide { WIDE_METRICS } else { PORTRAIT_METRICS };
    let (opening, first) = begin(ctx, OPEN_AT, look.reduce_motion);
    // Closing runs the same transition back to `opacity: 0; translateY(6px)`,
    // from wherever the open got to; the dialog is inert meanwhile.
    let closing = ctx.data(|data| data.get_temp::<(f64, f32)>(Id::new(CLOSING_AT)));
    let progress = match closing {
        Some((at, from)) => {
            let k = ((ctx.input(|input| input.time) - at) as f32 / DUR).clamp(0.0, 1.0);
            if k >= 1.0 {
                defer_close(ctx, CLOSE_NEXT);
                return;
            }
            ctx.request_repaint();
            from * (1.0 - tokens::ease_out(k))
        }
        None => opening,
    };
    if first {
        remember_opener(ctx, OPENER);
    }
    let geometry = Geometry::settings(ctx.content_rect().size(), wide);
    let view_height =
        body_height(ctx, geometry.content_width, metrics).min(geometry.max_content_height);
    // The dialog's padding box, known before it draws: rings are clipped to it.
    let dialog_rect = Rect::from_center_size(
        ctx.content_rect().center() + Vec2::new(0.0, geometry.rise(progress)),
        geometry.outer_size(view_height),
    );
    let mut close = false;
    let modal_id = Id::new("settings-dialog");
    let response = Modal::new(modal_id)
        .area(
            Modal::default_area(modal_id)
                // The dialog runs its own fade; egui's would compound it.
                .fade_in(false)
                .anchor(
                    Align2::CENTER_CENTER,
                    Vec2::new(0.0, geometry.rise(progress)),
                )
                .default_size(geometry.outer_size(view_height)),
        )
        .backdrop_color(t.scrim.gamma_multiply(progress))
        .frame(geometry.frame(look, progress))
        .show(ctx, |ui| {
            dialog_node(ui, TITLE);
            ui.set_width(geometry.content_width);
            ui.set_height(view_height);
            if closing.is_some() {
                ui.disable();
            }
            // Replaces the disabled dimming: the fade is the only change.
            ui.set_opacity(progress);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let overlay = ui.painter().with_clip_rect(dialog_rect.shrink(1.0));
            ScrollArea::vertical()
                .id_salt("settings-body")
                .max_height(view_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(geometry.content_width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let mut panel = Panel::new(ui, overlay, look, geometry.content_width, metrics);
                    close = panel.head();
                    panel.theme_row(&mut state.prefs.theme);
                    panel.switch_row(
                        "auto-running",
                        AUTO_RUNNING,
                        AUTO_RUNNING_DESC,
                        &mut state.prefs.auto_open_running,
                        metrics.row_pad,
                    );
                    panel.switch_row(
                        "auto-update",
                        AUTO_UPDATE,
                        AUTO_UPDATE_DESC,
                        &mut state.prefs.auto_update_check,
                        metrics.row_pad,
                    );
                    panel.switch_row(
                        "reduce-motion",
                        REDUCE_MOTION,
                        REDUCE_MOTION_DESC,
                        &mut state.prefs.reduce_motion,
                        metrics.row_pad,
                    );
                    panel.switch_row(
                        "confirm-close",
                        CONFIRM_CLOSE,
                        CONFIRM_CLOSE_DESC,
                        &mut state.prefs.confirm_close,
                        0.0,
                    );
                    panel.version_row();
                    panel.data_row(state.data_root());
                });
        });
    // `showModal()` ignores clicks on the backdrop; Escape and the X close it.
    let escaped = response.should_close() && !response.backdrop_response.clicked();
    if closing.is_some() {
        // Already on its way out.
    } else if close || escaped {
        if look.reduce_motion {
            defer_close(ctx, CLOSE_NEXT);
        } else {
            let now = ctx.input(|input| input.time);
            ctx.data_mut(|data| data.insert_temp(Id::new(CLOSING_AT), (now, progress)));
            ctx.request_repaint();
        }
    } else if first {
        take_focus(ctx, Id::new(CLOSE_ID));
    }
}

/// Manual top-down layout inside a dialog, in CSS box-model terms.
struct Panel<'a> {
    ui: &'a mut Ui,
    /// The dialog's painter, clipped to its padding box (see [`ring`]).
    overlay: egui::Painter,
    look: Look,
    m: Metrics,
    left: f32,
    width: f32,
    y: f32,
}

impl<'a> Panel<'a> {
    fn new(ui: &'a mut Ui, overlay: egui::Painter, look: Look, width: f32, m: Metrics) -> Self {
        let cursor = ui.cursor();
        Self {
            ui,
            overlay,
            look,
            m,
            left: cursor.left(),
            width,
            y: cursor.top(),
        }
    }

    /// `.setting-row strong`: no colour of its own, so `#settingsDialog`'s `--text`.
    fn label_job(&self, text: &str) -> LayoutJob {
        let t = self.look.t;
        line_job(
            self.ui.ctx(),
            text,
            LABEL_SIZE,
            Weight::Bold,
            t.text,
            0.0,
            LABEL_LINE,
        )
    }

    /// `.setting-row small`.
    fn desc_job(&self, text: &str) -> LayoutJob {
        let (t, m) = (self.look.t, self.m);
        line_job(
            self.ui.ctx(),
            text,
            m.desc_size,
            Weight::Regular,
            t.text,
            m.desc_spacing,
            m.desc_line(),
        )
    }

    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn advance(&mut self, rect: Rect) {
        self.ui.advance_cursor_after_rect(rect);
        self.y = rect.bottom();
    }

    /// `.setting-row { border-top: 1px solid var(--border) }`.
    fn border(&self) {
        self.ui.painter().hline(
            self.left..=self.right(),
            self.y,
            Stroke::new(1.0, self.look.t.border),
        );
    }

    fn measure(&self, job: &LayoutJob, wrap: f32) -> f32 {
        let mut job = job.clone();
        job.wrap.max_width = wrap;
        self.ui
            .ctx()
            .fonts_mut(|fonts| fonts.layout_job(job).size().y)
    }

    /// `.settings-head`: the title, and the 44 × 44 close button; in portrait the
    /// title is 18 px and the head is pulled up and out by 8 px.
    fn head(&mut self) -> bool {
        let (look, m) = (self.look, self.m);
        let top = self.y - m.lift;
        let title_rect = Rect::from_min_max(
            egui::pos2(self.left, top),
            egui::pos2(self.right(), top + HEAD_HEIGHT),
        );
        let job = line_job(
            self.ui.ctx(),
            TITLE,
            m.title_size,
            Weight::Bold,
            look.t.fg,
            m.title_spacing,
            m.title_line(),
        );
        text_child(
            self.ui,
            title_rect,
            "settings-title",
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(job).selectable(false));
            },
        );
        let close_rect = Rect::from_min_size(
            egui::pos2(self.right() + m.lift - HEAD_HEIGHT, top),
            Vec2::splat(HEAD_HEIGHT),
        );
        let response = close_button(self.ui, &self.overlay, close_rect, look);
        attach_caption(self.ui, &response, CLOSE_CAPTION);
        let closed = response.clicked();
        self.advance(Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, HEAD_HEIGHT - m.lift),
        ));
        closed
    }

    /// `.theme-row`: label and description, then the segmented control: under them
    /// at full width in portrait, beside them at its own width in a wide window.
    fn theme_row(&mut self, theme: &mut Appearance) {
        let (look, m) = (self.look, self.m);
        self.border();
        let top = self.y + 1.0 + m.row_pad;
        let layout = theme_layout(self.ui.ctx(), self.width, m);
        let label_job = self.label_job(APPEARANCE);
        let desc_job = self.desc_job(APPEARANCE_DESC);
        let text_top = if m.stacked {
            top
        } else {
            top + (layout.content_h - layout.text_h) / 2.0
        };
        text_child(
            self.ui,
            Rect::from_min_size(
                egui::pos2(self.left, text_top),
                Vec2::new(layout.text_w, layout.text_h),
            ),
            "theme-text",
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = m.desc_gap;
                ui.add(Label::new(label_job).selectable(false));
                ui.add(
                    Label::new(desc_job)
                        .wrap_mode(TextWrapMode::Wrap)
                        .selectable(false),
                );
            },
        );
        let segmented_rect = if m.stacked {
            Rect::from_min_size(
                egui::pos2(self.left, top + layout.text_h + S1),
                Vec2::new(self.width, SEGMENTED_HEIGHT),
            )
        } else {
            let width = segmented_width(self.ui.ctx());
            Rect::from_min_size(
                egui::pos2(
                    self.right() - width,
                    top + (layout.content_h - SEGMENTED_HEIGHT) / 2.0,
                ),
                Vec2::new(width, SEGMENTED_HEIGHT),
            )
        };
        segmented(
            self.ui,
            &self.overlay,
            segmented_rect,
            theme,
            look,
            m.stacked,
        );
        self.advance(Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, 1.0 + m.row_pad + layout.content_h + m.row_pad),
        ));
    }

    /// `.setting-row` with a switch: label over a wrapping description, switch at the right.
    fn switch_row(
        &mut self,
        salt: &str,
        label: &str,
        description: &str,
        value: &mut bool,
        pad_bottom: f32,
    ) {
        let (look, m) = (self.look, self.m);
        let t = look.t;
        self.border();
        let text_w = self.width - SWITCH_SIZE.x - m.row_gap;
        let label_job = self.label_job(label);
        let desc_job = self.desc_job(description);
        let desc_h = self.measure(&desc_job, text_w);
        let text_h = LABEL_LINE + m.desc_gap + desc_h;
        let content_h = text_h.max(SWITCH_SIZE.y);
        let top = self.y + 1.0 + m.row_pad;
        // The label is painted, not a node of its own: the switch already carries
        // it as its accessible name (the prototype's `<label>` wraps the input).
        let label_galley = galley(self.ui, label_job);
        self.ui
            .painter()
            .galley(egui::pos2(self.left, top), label_galley, t.text);
        text_child(
            self.ui,
            Rect::from_min_size(
                egui::pos2(self.left, top + LABEL_LINE + m.desc_gap),
                Vec2::new(text_w, desc_h),
            ),
            salt,
            Layout::top_down(Align::Min),
            |ui| {
                ui.add(
                    Label::new(desc_job)
                        .wrap_mode(TextWrapMode::Wrap)
                        .selectable(false),
                );
            },
        );
        let switch_rect = Rect::from_min_size(
            egui::pos2(
                self.right() - SWITCH_SIZE.x,
                top + (content_h - SWITCH_SIZE.y) * 0.5,
            ),
            SWITCH_SIZE,
        );
        let switch = self
            .ui
            .interact(switch_rect, Id::new(("switch", salt)), Sense::click());
        switch.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, label)
        });
        // `<input type="checkbox" role="switch">`.
        self.ui.ctx().accesskit_node_builder(switch.id, |node| {
            node.set_role(egui::accesskit::Role::Switch);
        });
        let row_rect = Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, 1.0 + m.row_pad + content_h + pad_bottom),
        );
        // Registered after the switch so the whole `label` row toggles, as in the prototype.
        let row = self
            .ui
            .interact(row_rect, Id::new(("row", salt)), Sense::CLICK);
        // Enter and Space reach the focused switch as a click.
        if row.clicked() || switch.clicked() {
            *value = !*value;
        }
        let hovered = row.hovered() || switch.hovered();
        if hovered {
            self.ui
                .ctx()
                .set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let progress = self.ui.ctx().animate_bool_with_time_and_easing(
            Id::new(("switch-slide", salt)),
            *value,
            switch_seconds(look.reduce_motion),
            tokens::ease_out,
        );
        paint_switch(self.ui, switch_rect, *value, hovered, t, progress);
        if keyboard_focus(self.ui, &switch) {
            ring(&self.overlay, switch_rect, 14, RING_OFFSET, t);
        }
        self.advance(row_rect);
    }

    /// `.about-row`: name over the app, version right-aligned in mono.
    fn version_row(&mut self) {
        let (t, m) = (self.look.t, self.m);
        self.border();
        let top = self.y + 1.0 + m.row_pad;
        let label_job = self.label_job(VERSION_LABEL);
        let small_job = self.desc_job(APP_NAME);
        let text_h = LABEL_LINE + m.desc_gap + m.desc_line();
        let text_rect =
            Rect::from_min_size(egui::pos2(self.left, top), Vec2::new(self.width, text_h));
        text_child(
            self.ui,
            text_rect,
            "version-text",
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = m.desc_gap;
                ui.add(Label::new(label_job).selectable(false));
                ui.add(Label::new(small_job).selectable(false));
            },
        );
        let version = format!(
            "v{}",
            forger_core::config::display_version(forger_core::config::VERSION)
        );
        let job = mono_job(&version, VERSION_SIZE, t.text, VERSION_SIZE);
        text_child(
            self.ui,
            text_rect,
            "version-value",
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.add(Label::new(job).selectable(false));
            },
        );
        // Data folder follows, so this `div` is no longer `:last-of-type`.
        let row = Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, 1.0 + m.row_pad + text_h + m.row_pad),
        );
        self.pointer_over(row, "version-row");
        self.advance(row);
    }

    /// The about row for where the app keeps its data: the label, and the folder
    /// right aligned in mono, ellipsised to the room the label leaves.
    fn data_row(&mut self, root: &std::path::Path) {
        let (t, m) = (self.look.t, self.m);
        self.border();
        let top = self.y + 1.0 + m.row_pad;
        let label_job = self.label_job(DATA_FOLDER);
        let label_w = galley(self.ui, label_job.clone()).size().x;
        text_child(
            self.ui,
            Rect::from_min_size(egui::pos2(self.left, top), Vec2::new(label_w, LABEL_LINE)),
            "data-folder-label",
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(label_job).selectable(false));
            },
        );
        let path = root.display().to_string();
        let job = mono_job(&path, VERSION_SIZE, t.text, VERSION_SIZE);
        let value_left = self.left + label_w + m.row_gap;
        text_child(
            self.ui,
            Rect::from_min_max(
                egui::pos2(value_left, top),
                egui::pos2(self.right(), top + LABEL_LINE),
            ),
            "data-folder-value",
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.add(Label::new(job).truncate().selectable(false));
            },
        );
        // `.setting-row:last-of-type { padding-bottom: 0 }`.
        let row = Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, 1.0 + m.row_pad + LABEL_LINE),
        );
        self.pointer_over(row, "data-folder-row");
        self.advance(row);
    }

    /// `.setting-row { cursor: pointer }` also covers the about rows.
    fn pointer_over(&mut self, row: Rect, salt: &str) {
        if self
            .ui
            .interact(row, Id::new(salt), Sense::hover())
            .hovered()
        {
            self.ui
                .ctx()
                .set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

/// `.settings-action` close button: 44 × 44, 8 px radius, X at 18 px.
fn close_button(ui: &mut Ui, overlay: &egui::Painter, rect: Rect, look: Look) -> egui::Response {
    let t = look.t;
    let response = ui.interact(rect, Id::new(CLOSE_ID), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), CLOSE_LABEL)
    });
    let fill = if response.hovered() {
        t.muted
    } else {
        t.surface
    };
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(rect, R, fill);
    let color = if response.hovered() { t.fg } else { t.text };
    widgets::icon(
        ui,
        Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
        Icon::CloseDialog,
        color,
    );
    // `.settings-action { border-radius: var(--r) }`, the outline 2 px out of it.
    if keyboard_focus(ui, &response) {
        ring(overlay, rect, R + 2, RING_OFFSET, t);
    }
    response
}

/// `.segmented`: muted track, the selected segment raised. Equal thirds of the row
/// when `stacked` (`.portrait .theme-row .segmented { grid: repeat(3, 1fr) }`),
/// otherwise each segment as wide as its label. A `radiogroup` named "Appearance".
fn segmented(
    ui: &mut Ui,
    overlay: &egui::Painter,
    rect: Rect,
    theme: &mut Appearance,
    look: Look,
    stacked: bool,
) -> bool {
    let t = look.t;
    let mut group = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("theme-picker"));
    let ui = &mut group;
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_role(egui::accesskit::Role::RadioGroup);
        node.set_label(APPEARANCE);
    });
    let painter = ui.painter();
    painter.rect_filled(rect, R, t.muted);
    painter.rect_stroke(rect, R, Stroke::new(1.0, t.border), StrokeKind::Inside);
    let inner = rect.shrink(SEGMENT_PAD + 1.0);
    let third = (inner.width() - 2.0 * SEGMENT_PAD) / 3.0;
    let mut left = inner.left();
    let segments = THEMES.map(|(_, label)| {
        let width = if stacked {
            third
        } else {
            segment_width(ui.ctx(), label)
        };
        let segment = Rect::from_min_size(
            egui::pos2(left, inner.top()),
            Vec2::new(width, SEGMENT_HEIGHT),
        );
        left += width + SEGMENT_PAD;
        segment
    });
    let mut changed = false;
    for (index, (value, label)) in THEMES.iter().enumerate() {
        let segment = segments[index];
        let response = ui.interact(segment, Id::new(("theme-option", index)), Sense::click());
        let selected = *theme == *value;
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::RadioButton,
                ui.is_enabled(),
                selected,
                *label,
            )
        });
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            *theme = *value;
            // The reveal grows out of the control that asked for the change.
            super::motion::set_theme_origin(ui.ctx(), segment.center());
            changed = true;
        }
        if response.has_focus() {
            // Consumed, so the segment that takes focus does not step again.
            let step = ui.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    1
                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    -1
                } else {
                    0
                }
            });
            if step != 0 {
                let next = (index as i32 + step).clamp(0, 2) as usize;
                *theme = THEMES[next].0;
                // The newly checked radio's label is the control that asked.
                super::motion::set_theme_origin(ui.ctx(), segments[next].center());
                ui.memory_mut(|memory| memory.request_focus(Id::new(("theme-option", next))));
                changed = true;
            }
        }
        if *theme == *value {
            // The shadow band sits outside the segment, so the translucent
            // `selected` fill in dark is not darkened by it.
            ui.painter()
                .rect_filled(segment_shadow(segment), 0, t.shadow);
            ui.painter()
                .rect_filled(segment, R_SM, segment_fill(true, look.dark, t));
        }
        let color = if selected || response.hovered() {
            t.fg
        } else {
            t.text
        };
        let job = line_job(
            ui.ctx(),
            label,
            SEGMENT_SIZE,
            Weight::Medium,
            color,
            0.02,
            SEGMENT_SIZE * 1.5,
        );
        let galley = galley(ui, job);
        ui.painter()
            .galley(segment.center() - galley.size() * 0.5, galley, color);
        // `label:has(input:focus-visible) { outline-offset: 1px }`; the outline's
        // corners grow with the offset to stay parallel to the border.
        if keyboard_focus(ui, &response) {
            ring(overlay, segment, R_SM + 1, 1.0, t);
        }
    }
    changed
}

/// `.switch` track: `--selected`, `--muted` under the row's hover; checked it is the
/// accent, darkened to `--accent-hover` under the hover.
fn switch_fill(value: bool, hovered: bool, t: Tokens) -> Color32 {
    match (value, hovered) {
        (true, false) => tokens::PRIMARY,
        (true, true) => tokens::PRIMARY_HOVER,
        (false, true) => t.muted,
        (false, false) => t.selected,
    }
}

/// The track `progress` of the way from off to on: `transition: background-color
/// var(--dur-fast) var(--ease-out)` alongside the thumb.
fn switch_track(progress: f32, hovered: bool, t: Tokens) -> Color32 {
    if progress <= 0.0 {
        return switch_fill(false, hovered, t);
    }
    if progress >= 1.0 {
        return switch_fill(true, hovered, t);
    }
    switch_fill(false, hovered, t).lerp_to_gamma(switch_fill(true, hovered, t), progress)
}

fn paint_switch(ui: &Ui, rect: Rect, value: bool, hovered: bool, t: Tokens, progress: f32) {
    ui.painter()
        .rect_filled(rect, 12, switch_track(progress, hovered, t));
    if !value {
        // `box-shadow: inset 0 0 0 1px var(--border)` on the off track.
        ui.painter()
            .rect_stroke(rect, 12, Stroke::new(1.0, t.border), StrokeKind::Inside);
    }
    ui.painter().circle_filled(
        egui::pos2(thumb_x(rect, progress), rect.center().y),
        THUMB_RADIUS,
        if value { t.on_accent } else { t.text },
    );
}

// ---------- The custom-duration dialog ----------

pub fn custom_goal(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
    if take_deferred_close(ctx, GOAL_CLOSE_NEXT) {
        state.custom_goal_open = false;
        finish(ctx, GOAL_OPEN_AT, GOAL_OPENER);
        return;
    }
    let dark = ctx.global_style().visuals.dark_mode;
    let reduce_motion = state.prefs.reduce_motion || os_reduced_motion(ctx);
    let look = Look {
        t,
        dark,
        reduce_motion,
    };
    // `#customGoal` pops in: the fade-rise (L596–611) belongs to `#settingsDialog`.
    let (_, first) = begin(ctx, GOAL_OPEN_AT, true);
    let input_id = Id::new(GOAL_INPUT_ID);
    let error_id = Id::new(GOAL_ERROR);
    let mut text = ctx
        .data(|data| data.get_temp::<String>(Id::new(GOAL_TEXT)))
        .unwrap_or_default();
    if first {
        // The goal menu opens the dialog with the game's current goal in the field,
        // selected so typing replaces it (`$('minutes').select()`).
        text = state
            .selected_goal()
            .map(|minutes| minutes.to_string())
            .unwrap_or_default();
        remember_opener(ctx, GOAL_OPENER);
        ctx.data_mut(|data| {
            data.insert_temp(Id::new(GOAL_SELECT), true);
            data.remove_temp::<String>(error_id);
        });
    }
    let before = text.clone();
    let error = ctx.data(|data| data.get_temp::<String>(error_id));
    // The field's state only exists once it has been laid out, so the selection
    // is applied on the first frame that can load it.
    if ctx.data(|data| data.get_temp::<bool>(Id::new(GOAL_SELECT)).unwrap_or(false))
        && select_all(ctx, input_id, &text)
    {
        ctx.data_mut(|data| data.insert_temp(Id::new(GOAL_SELECT), false));
    }
    let geometry = Geometry::goal(ctx.content_rect().size());
    let view_height = goal_body_height();
    let mut cancel = false;
    let mut submit = false;
    let modal_id = Id::new("custom-goal-dialog");
    let response = Modal::new(modal_id)
        .area(
            Modal::default_area(modal_id)
                .fade_in(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_size(geometry.outer_size(view_height)),
        )
        .backdrop_color(t.scrim)
        .frame(geometry.frame(look, 1.0))
        .show(ctx, |ui| {
            dialog_node(ui, GOAL_TITLE);
            ui.set_width(geometry.content_width);
            ui.set_height(view_height);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let mut panel = GoalPanel::new(ui, look, geometry.content_width);
            let entered = panel.body(&mut text, error.as_deref());
            let (cancel_clicked, submitted) = panel.buttons(SET_DURATION);
            cancel = cancel_clicked;
            submit = entered || submitted;
        });
    ctx.data_mut(|data| data.insert_temp(Id::new(GOAL_TEXT), text.clone()));
    if text != before {
        // Validation waits for the next submit rather than interrupting typing.
        ctx.data_mut(|data| data.remove_temp::<String>(error_id));
    }
    // `showModal()` ignores clicks on the backdrop; Escape and the buttons close it.
    let escaped = response.should_close() && !response.backdrop_response.clicked();
    if submit {
        match parse_minutes(&text) {
            Some(minutes) => {
                state.set_selected_goal(Some(minutes));
                defer_close(ctx, GOAL_CLOSE_NEXT);
            }
            // `reportValidity()`: the browser's message, under the field; the value
            // and the focus stay in the field.
            None => {
                let message = validation_message(&text).unwrap_or_default();
                ctx.data_mut(|data| data.insert_temp(error_id, message));
                ctx.memory_mut(|memory| memory.request_focus(input_id));
            }
        }
    } else if cancel || escaped {
        defer_close(ctx, GOAL_CLOSE_NEXT);
    } else if first {
        take_focus(ctx, input_id);
        ctx.data_mut(|data| data.insert_temp(Id::new(GOAL_SELECT), true));
    }
}

// ---------- The close confirmation ----------

/// What closing the window would end.
fn close_confirm_text(running: usize) -> String {
    let games = if running == 1 { "game" } else { "games" };
    format!("Closing stops {running} {games} showing on Discord.")
}

/// Asked when the window is closed while games run and "Confirm before closing"
/// is on. Cancel (focused first) and Escape keep the window; "Close and stop"
/// closes it, which stops the games.
pub fn close_confirm(ctx: &egui::Context, state: &mut AppState, t: Tokens) {
    if take_deferred_close(ctx, QUIT_CLOSE_NEXT) {
        state.close_confirm_open = false;
        finish(ctx, QUIT_OPEN_AT, QUIT_OPENER);
        return;
    }
    let look = Look {
        t,
        dark: ctx.global_style().visuals.dark_mode,
        reduce_motion: state.prefs.reduce_motion || os_reduced_motion(ctx),
    };
    let (_, first) = begin(ctx, QUIT_OPEN_AT, true);
    if first {
        remember_opener(ctx, QUIT_OPENER);
    }
    let geometry = Geometry::goal(ctx.content_rect().size());
    let view_height = TITLE_SIZE * 1.3 + S1 + LABEL_LINE + WIDE_PAD + CONTROL_HEIGHT;
    let text = close_confirm_text(state.rows.len());
    let mut cancel = false;
    let mut quit = false;
    let modal_id = Id::new("close-confirm-dialog");
    let response = Modal::new(modal_id)
        .area(
            Modal::default_area(modal_id)
                .fade_in(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_size(geometry.outer_size(view_height)),
        )
        .backdrop_color(t.scrim)
        .frame(geometry.frame(look, 1.0))
        .show(ctx, |ui| {
            dialog_node(ui, CLOSE_CONFIRM_TITLE);
            ui.set_width(geometry.content_width);
            ui.set_height(view_height);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let mut panel = GoalPanel::new(ui, look, geometry.content_width);
            panel.heading(CLOSE_CONFIRM_TITLE, &text);
            (cancel, quit) = panel.buttons(CLOSE_AND_STOP);
        });
    let escaped = response.should_close() && !response.backdrop_response.clicked();
    if quit {
        state.quitting = true;
        state.close_confirm_open = false;
        finish(ctx, QUIT_OPEN_AT, QUIT_OPENER);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if cancel || escaped {
        defer_close(ctx, QUIT_CLOSE_NEXT);
    } else if first {
        take_focus(ctx, Id::new(("goal-button", CANCEL)));
    }
}

/// Select the whole field, once the text editor has stored its state.
fn select_all(ctx: &egui::Context, id: Id, text: &str) -> bool {
    let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, id) else {
        return false;
    };
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(text.chars().count()),
        )));
    state.store(ctx, id);
    true
}

/// `1..=10080` whole minutes, as the number input's `min`/`max`/`step` demand.
fn parse_minutes(text: &str) -> Option<u16> {
    if validation_message(text).is_some() {
        return None;
    }
    text.trim()
        .parse::<f64>()
        .ok()
        .map(|minutes| minutes as u16)
}

/// The browser's `reportValidity()` text for `<input type=number min=1 max=10080
/// step=1 required>`, or `None` when the value is valid.
fn validation_message(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some("Please fill out this field.".to_owned());
    }
    let value = match text.parse::<f64>() {
        Ok(value) if value.is_finite() => value,
        _ => return Some("Please enter a number.".to_owned()),
    };
    if value < 1.0 {
        Some("Value must be greater than or equal to 1.".to_owned())
    } else if value > 10080.0 {
        Some("Value must be less than or equal to 10080.".to_owned())
    } else if value.fract() != 0.0 {
        let low = value.floor();
        Some(format!(
            "Please enter a whole number, like {low} or {}.",
            low + 1.0
        ))
    } else {
        None
    }
}

/// `os_motion` for the goal dialog, which the caller does not pass: the app
/// caches the OS setting in the context each frame.
fn os_reduced_motion(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<bool>(Id::new("system-reduced-motion"))
            .unwrap_or(false)
    })
}

struct GoalPanel<'a> {
    ui: &'a mut Ui,
    look: Look,
    left: f32,
    width: f32,
    y: f32,
}

impl<'a> GoalPanel<'a> {
    fn new(ui: &'a mut Ui, look: Look, width: f32) -> Self {
        let cursor = ui.cursor();
        Self {
            ui,
            look,
            left: cursor.left(),
            width,
            y: cursor.top(),
        }
    }

    fn advance(&mut self, height: f32) {
        let rect =
            Rect::from_min_size(egui::pos2(self.left, self.y), Vec2::new(self.width, height));
        self.ui.advance_cursor_after_rect(rect);
        self.y = rect.bottom();
    }

    /// `.dialog h2` and `.dialog p`.
    fn heading(&mut self, title: &str, description: &str) {
        let t = self.look.t;
        let title_job = line_job(
            self.ui.ctx(),
            title,
            TITLE_SIZE,
            Weight::SemiBold,
            t.fg,
            -0.01,
            TITLE_SIZE * 1.3,
        );
        let title_h = TITLE_SIZE * 1.3;
        text_child(
            self.ui,
            Rect::from_min_size(
                egui::pos2(self.left, self.y),
                Vec2::new(self.width, title_h),
            ),
            "goal-title",
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(title_job).selectable(false));
            },
        );
        self.advance(title_h + S1); // `.dialog h2 { margin-bottom: var(--s1) }`

        let desc_job = line_job(
            self.ui.ctx(),
            description,
            LABEL_SIZE,
            Weight::Regular,
            t.text,
            0.0,
            LABEL_LINE,
        );
        text_child(
            self.ui,
            Rect::from_min_size(
                egui::pos2(self.left, self.y),
                Vec2::new(self.width, LABEL_LINE),
            ),
            "goal-desc",
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(desc_job).selectable(false));
            },
        );
        self.advance(LABEL_LINE + WIDE_PAD); // `.dialog p { margin-bottom: var(--s3) }`
    }

    /// Title, description, the minutes field and its message slot. Returns whether
    /// Enter submitted.
    fn body(&mut self, text: &mut String, error: Option<&str>) -> bool {
        let look = self.look;
        let t = look.t;
        self.heading(GOAL_TITLE, GOAL_DESC);

        let label_job = line_job(
            self.ui.ctx(),
            MINUTES_LABEL,
            LABEL_SIZE,
            Weight::Regular,
            t.text,
            0.0,
            LABEL_LINE,
        );
        text_child(
            self.ui,
            Rect::from_min_size(
                egui::pos2(self.left, self.y),
                Vec2::new(self.width, LABEL_LINE),
            ),
            "goal-minutes-label",
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(label_job).selectable(false));
            },
        );
        self.advance(LABEL_LINE + S1); // `#customGoal input { margin: 8px 0 16px }`

        let field = Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, CONTROL_HEIGHT),
        );
        let painter = self.ui.painter();
        painter.rect_filled(field, R, t.surface);
        painter.rect_stroke(field, R, Stroke::new(1.0, t.text), StrokeKind::Inside);
        let inner = Rect::from_min_max(
            egui::pos2(field.left() + 12.0, field.top() + 1.0),
            egui::pos2(field.right() - 12.0, field.bottom() - 1.0),
        );
        let edit = TextEdit::singleline(text)
            .id(Id::new(GOAL_INPUT_ID))
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .text_color(t.text)
            .font(tokens::font(self.ui.ctx(), LABEL_SIZE, Weight::Regular))
            .desired_width(f32::INFINITY);
        let mut entered = false;
        let mut focused = false;
        text_child(
            self.ui,
            inner,
            "goal-minutes-field",
            Layout::left_to_right(Align::Center),
            |ui| {
                let response = ui.add(edit);
                // `<label>Minutes<input></label>`: the label names the field.
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_label(MINUTES_LABEL);
                });
                focused = response.has_focus();
                entered =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            },
        );
        // A text field matches `:focus-visible` whenever it has focus. The input's
        // `border-radius: var(--r)` beats the `--r-sm` of `:focus-visible`.
        if focused {
            ring(self.ui.painter(), field, R + 2, RING_OFFSET, t);
        }
        self.advance(CONTROL_HEIGHT);

        // The validation message sits in a slot reserved under the field, so it
        // appears without moving the buttons.
        if let Some(message) = error {
            let slot = Rect::from_min_size(
                egui::pos2(self.left, self.y + MESSAGE_GAP),
                Vec2::new(self.width, MESSAGE_LINE),
            );
            paint_alert_icon(
                self.ui.painter(),
                egui::pos2(slot.left() + ALERT_SIZE / 2.0, slot.center().y),
                t.fg,
            );
            let job = line_job(
                self.ui.ctx(),
                message,
                12.0,
                Weight::Regular,
                t.fg,
                0.0,
                MESSAGE_LINE,
            );
            text_child(
                self.ui,
                Rect::from_min_max(
                    egui::pos2(slot.left() + ALERT_SIZE + 6.0, slot.top()),
                    slot.max,
                ),
                "goal-minutes-error",
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(Label::new(job).truncate().selectable(false));
                },
            );
        }
        // `#customGoal input { margin: 8px 0 16px }`, after the message slot.
        self.advance(MESSAGE_GAP + MESSAGE_LINE + S2);
        entered
    }

    /// `.dialog .btns`: right-aligned Cancel and `primary`, 8 px apart.
    /// Returns `(cancelled, submitted)`.
    fn buttons(&mut self, primary: &str) -> (bool, bool) {
        let look = self.look;
        let gap = S1;
        let height = CONTROL_HEIGHT;
        let cancel_width = button_width(self.ui, CANCEL, look);
        let submit_width = button_width(self.ui, primary, look);
        let submit_rect = Rect::from_min_size(
            egui::pos2(self.left + self.width - submit_width, self.y),
            Vec2::new(submit_width, height),
        );
        let cancel_rect = Rect::from_min_size(
            egui::pos2(submit_rect.left() - gap - cancel_width, self.y),
            Vec2::new(cancel_width, height),
        );
        let cancel = button(self.ui, cancel_rect, CANCEL, look);
        let submit = button(self.ui, submit_rect, primary, look);
        self.advance(height);
        (cancel.clicked(), submit.clicked())
    }
}

fn button_width(ui: &Ui, text: &str, look: Look) -> f32 {
    let job = line_job(
        ui.ctx(),
        text,
        LABEL_SIZE,
        Weight::SemiBold,
        look.t.fg,
        0.02,
        LABEL_LINE,
    );
    galley(ui, job).size().x + 2.0 * 16.0 + 2.0
}

/// `.btn`: 8 px radius, surface fill, 1 px border; `transition: background .12s,
/// transform .08s` and `:active { transform: translateY(1px) }`.
fn button(ui: &mut Ui, rect: Rect, text: &str, look: Look) -> egui::Response {
    let t = look.t;
    let id = Id::new(("goal-button", text));
    let response = ui.interact(rect, id, Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let hovered = response.hovered();
    let (fade, press) = if look.reduce_motion {
        (0.0, 0.0)
    } else {
        (0.12, 0.08)
    };
    let lit = ui
        .ctx()
        .animate_bool_with_time(id.with("fill"), hovered, fade);
    let down = ui.ctx().animate_bool_with_time(
        id.with("press"),
        response.is_pointer_button_down_on(),
        press,
    );
    let rect = rect.translate(Vec2::new(0.0, down));
    ui.painter().rect(
        rect,
        R,
        t.surface.lerp_to_gamma(t.muted, lit),
        Stroke::new(1.0, if hovered { t.text } else { t.border }),
        StrokeKind::Inside,
    );
    let job = line_job(
        ui.ctx(),
        text,
        LABEL_SIZE,
        Weight::SemiBold,
        t.fg,
        0.02,
        LABEL_LINE,
    );
    let galley = galley(ui, job);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, t.fg);
    if keyboard_focus(ui, &response) {
        ring(ui.painter(), rect, R + 2, RING_OFFSET, t);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Key;
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const PORTRAIT: Vec2 = Vec2::new(400.0, 640.0);

    fn dialog_harness(size: Vec2, dark: bool, os_motion: bool) -> Harness<'static, AppState> {
        let mut state = crate::ui::test_support::catalog_state();
        state.settings_open = true;
        let mut harness = Harness::builder().with_size(size).build_ui_state(
            move |ui: &mut Ui, state: &mut AppState| {
                show(ui.ctx(), state, Tokens::new(dark), dark, os_motion, false);
            },
            state,
        );
        crate::theme::apply(&harness.ctx);
        // The builder's first frame ran before the fonts were registered; re-run so
        // the tree the assertions read is laid out with Inter.
        harness.run_steps(2);
        harness
    }

    fn goal_harness(size: Vec2, goal: Option<u16>) -> Harness<'static, AppState> {
        let mut state = crate::ui::test_support::catalog_state();
        if let Some(game) = state
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.games().first())
        {
            state.selected_game = Some(game.id.clone());
        }
        if let Some(minutes) = goal {
            state.set_selected_goal(Some(minutes));
        }
        state.custom_goal_open = true;
        let mut harness = Harness::builder().with_size(size).build_ui_state(
            |ui: &mut Ui, state: &mut AppState| {
                custom_goal(ui.ctx(), state, Tokens::new(true));
            },
            state,
        );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(2);
        harness
    }

    const WIDE: Vec2 = Vec2::new(1280.0, 800.0);

    /// The settings dialog in the wide typesetting.
    fn wide_harness(dark: bool) -> Harness<'static, AppState> {
        let mut state = crate::ui::test_support::catalog_state();
        state.settings_open = true;
        let mut harness = Harness::builder().with_size(WIDE).build_ui_state(
            move |ui: &mut Ui, state: &mut AppState| {
                show(ui.ctx(), state, Tokens::new(dark), dark, false, true);
            },
            state,
        );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(2);
        harness
    }

    fn flat_shapes<S>(harness: &Harness<'static, S>) -> Vec<egui::Shape> {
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

    fn rect_shapes<S>(harness: &Harness<'static, S>) -> Vec<egui::epaint::RectShape> {
        flat_shapes(harness)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Rect(rect) => Some(rect),
                _ => None,
            })
            .collect()
    }

    /// The colour of the painted text `text`.
    fn text_colour<S>(harness: &Harness<'static, S>, text: &str) -> Color32 {
        flat_shapes(harness)
            .into_iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    Some(shape.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text:?} is painted"))
    }

    /// A `:focus-visible` ring: 2 px of `fg` outside `rect` grown by `offset`.
    fn ringed<S>(harness: &Harness<'static, S>, rect: Rect, offset: f32, fg: Color32) -> bool {
        rect_shapes(harness).iter().any(|shape| {
            shape.stroke.width == RING_WIDTH
                && shape.stroke.color == fg
                && shape.stroke_kind == StrokeKind::Outside
                && (shape.rect.min - rect.expand(offset).min).length() < 0.5
                && (shape.rect.max - rect.expand(offset).max).length() < 0.5
        })
    }

    /// The minutes field's 44 px border box, centred on the text editor inside its
    /// 12 px side padding.
    fn minutes_field(harness: &Harness<'static, AppState>) -> Rect {
        let inner = harness.get_by_role(Role::TextInput).rect();
        Rect::from_center_size(
            inner.center(),
            Vec2::new(inner.width() + 24.0, CONTROL_HEIGHT),
        )
    }

    fn press_at<S>(harness: &mut Harness<'static, S>, pos: egui::Pos2, pressed: bool) {
        harness.event(egui::Event::PointerMoved(pos));
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }

    // ---------- Audit 14: the custom-duration dialog ----------

    #[test]
    fn custom_goal_opens_without_animation() {
        // The fade-rise CSS (L596-611) targets `#settingsDialog` only.
        let mut state = crate::ui::test_support::catalog_state();
        state.select_game(0);
        let mut harness = Harness::builder().with_size(PORTRAIT).build_ui_state(
            |ui: &mut Ui, state: &mut AppState| {
                if state.custom_goal_open {
                    custom_goal(ui.ctx(), state, Tokens::new(true));
                }
            },
            state,
        );
        crate::theme::apply(&harness.ctx);
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.2);
        harness.run_steps(2);
        harness.state_mut().custom_goal_open = true;
        // A new egui `Area` spends one invisible frame measuring itself.
        harness.run_steps(2);
        let first = harness
            .get_by_role_and_label(Role::Label, GOAL_TITLE)
            .rect();
        let scrim = Tokens::new(true).scrim;
        assert!(
            rect_shapes(&harness)
                .iter()
                .any(|shape| shape.fill == scrim),
            "the backdrop is at full strength on the first painted frame"
        );
        harness.run_steps(20);
        assert_eq!(
            harness
                .get_by_role_and_label(Role::Label, GOAL_TITLE)
                .rect(),
            first,
            "no rise"
        );
    }

    #[test]
    fn custom_goal_ignores_scrim_click() {
        // `showModal()` ignores the backdrop; Escape and the buttons close it.
        let mut harness = goal_harness(PORTRAIT, None);
        press_at(&mut harness, egui::pos2(6.0, 6.0), true);
        press_at(&mut harness, egui::pos2(6.0, 6.0), false);
        harness.run_steps(3);
        assert!(
            harness.state().custom_goal_open,
            "a backdrop click is ignored"
        );
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().custom_goal_open);
    }

    #[test]
    fn minutes_field_shows_focus_ring() {
        // A text field always matches `:focus-visible` while focused: 2 px, offset 2.
        let harness = goal_harness(PORTRAIT, None);
        assert!(harness.get_by_role(Role::TextInput).is_focused());
        let field = minutes_field(&harness);
        assert!(ringed(&harness, field, RING_OFFSET, Tokens::new(true).fg));
    }

    #[test]
    fn invalid_minutes_show_message_below_field() {
        for (text, message) in [
            ("", Some("Please fill out this field.")),
            ("0", Some("Value must be greater than or equal to 1.")),
            ("-5", Some("Value must be greater than or equal to 1.")),
            ("10081", Some("Value must be less than or equal to 10080.")),
            ("12.5", Some("Please enter a whole number, like 12 or 13.")),
            ("abc", Some("Please enter a number.")),
            ("45", None),
        ] {
            assert_eq!(validation_message(text).as_deref(), message, "{text:?}");
            assert_eq!(parse_minutes(text).is_some(), message.is_none(), "{text:?}");
        }

        let mut harness = goal_harness(PORTRAIT, None);
        let button = harness.get_by_label(SET_DURATION).rect();
        harness.get_by_label(SET_DURATION).click();
        harness.run_steps(2);
        let field = minutes_field(&harness);
        let message = harness.get_by_label("Please fill out this field.").rect();
        assert!(
            (message.top() - (field.bottom() + 4.0)).abs() < 1.0,
            "{message:?}"
        );
        assert!(
            message.left() > field.left() + 12.0,
            "after its icon: {message:?}"
        );
        assert_eq!(
            harness.get_by_label(SET_DURATION).rect(),
            button,
            "no layout jump"
        );
        assert!(harness.state().custom_goal_open);

        // Typing again clears it; the value is kept after a failed submit.
        harness.get_by_role(Role::TextInput).type_text("0");
        harness.run_steps(2);
        assert!(
            harness
                .query_by_label("Please fill out this field.")
                .is_none()
        );
        harness.get_by_label(SET_DURATION).click();
        harness.run_steps(2);
        harness.get_by_label("Value must be greater than or equal to 1.");
        assert_eq!(
            harness.get_by_role(Role::TextInput).value().as_deref(),
            Some("0")
        );
    }

    #[test]
    fn custom_goal_is_a_named_dialog_with_labelled_input() {
        let harness = goal_harness(PORTRAIT, None);
        harness.get_by_role_and_label(Role::Dialog, GOAL_TITLE);
        harness.get_by_role_and_label(Role::TextInput, MINUTES_LABEL);
    }

    #[test]
    fn buttons_ease_fill_and_press_1px() {
        // `.btn { transition: background .12s }`, `:active { translateY(1px) }`.
        let mut state = crate::ui::test_support::catalog_state();
        state.select_game(0);
        state.custom_goal_open = true;
        let mut harness = Harness::builder()
            .with_size(PORTRAIT)
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui: &mut Ui, state: &mut AppState| {
                    custom_goal(ui.ctx(), state, Tokens::new(true));
                },
                state,
            );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(2);
        let t = Tokens::new(true);
        let cancel = harness.get_by_label(CANCEL).rect();
        let fill_of = |harness: &Harness<'static, AppState>, rect: Rect| {
            rect_shapes(harness)
                .into_iter()
                .find(|shape| shape.rect == rect && shape.stroke.width == 1.0)
                .map(|shape| shape.fill)
        };
        harness.hover_at(cancel.center());
        harness.step();
        let early = fill_of(&harness, cancel).expect("the Cancel button");
        assert!(
            early != t.surface && early != t.muted,
            "mid-fade: {early:?}"
        );
        harness.run_steps(12);
        assert_eq!(fill_of(&harness, cancel), Some(t.muted));

        press_at(&mut harness, cancel.center(), true);
        harness.run_steps(12);
        assert!(
            fill_of(&harness, cancel.translate(Vec2::new(0.0, 1.0))).is_some(),
            "pressed 1 px down"
        );
    }

    // ---------- Audit 17 and A03#2: the settings dialog ----------

    #[test]
    fn setting_row_titles_inherit_text_colour() {
        // `#settingsDialog { color: var(--text) }`; `.setting-row strong` sets none.
        for (dark, rgb) in [(true, [172, 177, 185]), (false, [71, 85, 105])] {
            let harness = dialog_harness(PORTRAIT, dark, false);
            let t = Tokens::new(dark);
            assert_eq!([t.text.r(), t.text.g(), t.text.b()], rgb);
            for title in [
                APPEARANCE,
                AUTO_RUNNING,
                AUTO_UPDATE,
                REDUCE_MOTION,
                VERSION_LABEL,
            ] {
                assert_eq!(text_colour(&harness, title), t.text, "{title}");
            }
            assert_eq!(text_colour(&harness, TITLE), t.fg, "the h2 keeps --fg");
        }
    }

    #[test]
    fn wide_settings_dialog_geometry() {
        // Without `.portrait`: 440 px, 24 px padding, 16 px rows, 24/1.2 title with no
        // tracking, 13 px descriptions 4 px under their label, the picker beside its label.
        let harness = wide_harness(true);
        let geometry = Geometry::settings(WIDE, true);
        assert_eq!(geometry.pad, WIDE_PAD);
        assert!((geometry.content_width - (440.0 - 50.0)).abs() < 0.01);

        let title = harness.get_by_role_and_label(Role::Label, TITLE).rect();
        assert!((title.height() - 28.8).abs() < 0.6, "{title:?}");
        let close = harness.get_by_label(CLOSE_LABEL).rect();
        let content_left = (WIDE.x - 440.0) / 2.0 + 25.0;
        let content_right = content_left + 390.0;
        assert!(
            (close.right() - content_right).abs() < 1.0,
            "no pull-out: {close:?}"
        );
        assert!((title.left() - content_left).abs() < 1.0, "{title:?}");

        let appearance = harness
            .get_by_role_and_label(Role::Label, APPEARANCE)
            .rect();
        let desc = harness.get_by_label(APPEARANCE_DESC).rect();
        assert!((desc.top() - appearance.bottom() - 4.0).abs() < 0.6);
        let format = flat_shapes(&harness)
            .into_iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(shape) if shape.galley.job.text == APPEARANCE_DESC => {
                    Some(shape.galley.job.sections[0].format.clone())
                }
                _ => None,
            })
            .expect("the description");
        assert_eq!(format.font_id.size, 13.0);
        assert_eq!(format.extra_letter_spacing, 0.0, "no tracking");
        // The picker is `flex: none`, so the description wraps beside it, as in CSS.
        // Each 19.5 px row is snapped to whole pixels.
        assert!(
            (desc.height() - 2.0 * 19.5).abs() <= 1.0,
            "two 19.5 px lines: {desc:?}"
        );

        let dark = harness.get_by_label("Dark").rect();
        let system = harness.get_by_label("System").rect();
        assert!(
            (dark.right() + 3.0 - content_right).abs() < 1.0,
            "picker at the right"
        );
        assert!(
            system.left() > desc.right() + 15.0,
            "picker beside the text"
        );
        assert!(
            (system.center().y - (appearance.top() + desc.bottom()) / 2.0).abs() < 2.0,
            "centred on the row"
        );

        // 16 px rows: description, 16, border, 16, label, 4, next description.
        let auto = harness.get_by_label(AUTO_RUNNING_DESC).rect();
        let updates = harness.get_by_label(AUTO_UPDATE_DESC).rect();
        let gap = updates.top() - auto.bottom();
        assert!(
            (gap - (16.0 + 1.0 + 16.0 + LABEL_LINE + 4.0)).abs() < 1.0,
            "{gap}"
        );
    }

    #[test]
    fn close_button_ring_and_caption_only_on_keyboard_focus() {
        let mut harness = crate::ui::test_support::harness_with_catalog(PORTRAIT);
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::Button, "Settings")
            .click();
        harness.run_steps(4);
        let close = harness.get_by_label(CLOSE_LABEL).rect();
        let any_ring = |harness: &Harness<'static, crate::ui::test_support::App>| {
            rect_shapes(harness).iter().any(|shape| {
                shape.stroke.width == RING_WIDTH
                    && close.expand(RING_OFFSET).contains_rect(shape.rect)
                    && shape.rect.contains_rect(close)
            })
        };
        assert!(harness.get_by_label(CLOSE_LABEL).is_focused());
        assert!(!any_ring(&harness), "a mouse-opened dialog shows no ring");
        assert!(
            harness
                .query_by_role_and_label(Role::Label, CLOSE_CAPTION)
                .is_none(),
            "nor a caption"
        );

        harness.key_press(Key::Escape);
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Button, "Settings")
            .focus();
        harness.key_press(Key::Enter);
        harness.run_steps(4);
        assert!(harness.state().state.settings_open);
        assert!(
            any_ring(&harness),
            "a keyboard-opened dialog rings the close button"
        );
        harness.get_by_role_and_label(Role::Label, CLOSE_CAPTION);
    }

    #[test]
    fn checked_switch_darkens_on_row_hover() {
        // `.setting-row:hover .switch:checked { background-color: var(--accent-hover) }`.
        let t = Tokens::new(true);
        assert_eq!(switch_fill(true, false, t), tokens::PRIMARY);
        assert_eq!(switch_fill(true, true, t), tokens::PRIMARY_HOVER);
        assert_eq!(switch_fill(false, true, t), t.muted);
        assert_eq!(switch_fill(false, false, t), t.selected);
    }

    #[test]
    fn settings_dialog_radiogroup_and_switch_roles() {
        let harness = dialog_harness(PORTRAIT, true, false);
        harness.get_by_role_and_label(Role::Dialog, TITLE);
        let group = harness.get_by_role_and_label(Role::RadioGroup, APPEARANCE);
        assert!(
            group.query_by_label("Dark").is_some(),
            "the three options sit inside the group"
        );
        for label in [AUTO_RUNNING, AUTO_UPDATE, REDUCE_MOTION] {
            harness.get_by_role_and_label(Role::Switch, label);
        }
    }

    #[test]
    fn copy_matches_prototype() {
        // Every string is pinned to the markup (L692–711) as well as rendered.
        for (found, expected) in [
            (TITLE, "Settings"),
            (APPEARANCE, "Appearance"),
            (APPEARANCE_DESC, "System follows your Windows setting."),
            (
                AUTO_RUNNING_DESC,
                "Show the panel when the first game starts in a wide window.",
            ),
            (
                AUTO_UPDATE_DESC,
                "Look for a new version each time the app opens.",
            ),
            (
                REDUCE_MOTION_DESC,
                "Skip animations. Your system\u{2019}s reduced-motion setting always applies.",
            ),
            (GOAL_TITLE, "Custom duration"),
            (GOAL_DESC, "Set a local time goal for this game."),
            (SET_DURATION, "Set duration"),
        ] {
            assert_eq!(found, expected);
        }

        let harness = dialog_harness(PORTRAIT, true, false);
        for text in [
            TITLE,
            APPEARANCE,
            APPEARANCE_DESC,
            "System",
            "Light",
            "Dark",
            AUTO_RUNNING,
            AUTO_RUNNING_DESC,
            AUTO_UPDATE,
            AUTO_UPDATE_DESC,
            REDUCE_MOTION,
            REDUCE_MOTION_DESC,
            VERSION_LABEL,
            APP_NAME,
        ] {
            assert!(
                harness.query_all_by_label(text).next().is_some(),
                "missing {text:?}"
            );
        }

        let goal = goal_harness(PORTRAIT, None);
        for text in [GOAL_TITLE, GOAL_DESC, MINUTES_LABEL, CANCEL, SET_DURATION] {
            assert!(
                goal.query_all_by_label(text).next().is_some(),
                "missing {text:?}"
            );
        }
    }

    #[test]
    fn segmented_control_fills_width_with_selected_segment() {
        let harness = dialog_harness(PORTRAIT, true, false);
        let system = harness.get_by_label("System").rect();
        let light = harness.get_by_label("Light").rect();
        let dark = harness.get_by_label("Dark").rect();
        assert!(
            (system.width() - light.width()).abs() < 0.5
                && (light.width() - dark.width()).abs() < 0.5,
            "segments are equal thirds: {system:?} {light:?} {dark:?}"
        );
        assert!((system.height() - SEGMENT_HEIGHT).abs() < 0.5);
        let inner = (dark.right() - system.left()).abs();
        assert!(
            (inner - 312.0).abs() < 1.0,
            "the track spans the content width: {inner}"
        );
        assert!((light.left() - system.right() - SEGMENT_PAD).abs() < 0.5);

        // `box-shadow: 0 1px 2px` shows as a 1 px band just under the segment,
        // inside its rounded corners and outside its fill.
        let shadow = segment_shadow(system);
        assert_eq!(shadow.height(), 1.0);
        assert!((shadow.top() - system.bottom()).abs() < f32::EPSILON);
        assert!(shadow.left() > system.left() && shadow.right() < system.right());

        // The control is wired to the preference.
        assert_eq!(harness.state().prefs.theme, Appearance::System);
    }

    /// `html.dark .segmented label:has(input:checked) { background: var(--selected) }`
    /// lifts the selected segment above the muted track; light uses the opaque
    /// `bg`. p2 shows "Dark" lighter than its track (60,62,66 over 48,50,53).
    #[test]
    fn selected_segment_is_lighter_than_the_track_in_both_themes() {
        let brightness = |channels: [u16; 3]| channels.iter().sum::<u16>();

        let light = Tokens::new(false);
        assert_eq!(segment_fill(true, false, light), light.bg);
        assert!(
            brightness([
                u16::from(light.bg.r()),
                u16::from(light.bg.g()),
                u16::from(light.bg.b())
            ]) > brightness([
                u16::from(light.muted.r()),
                u16::from(light.muted.g()),
                u16::from(light.muted.b()),
            ]),
            "the selected segment is lighter than the track in light"
        );

        let dark = Tokens::new(true);
        assert_eq!(segment_fill(true, true, dark), dark.selected);
        // The dark fill is the translucent `selected` token, composited over the
        // track (that is what the prototype paints). `Color32` stores translucent
        // colours premultiplied, which is exactly what the renderer adds.
        let alpha = f32::from(dark.selected.a()) / 255.0;
        let over = |top: u8, bottom: u8| {
            (f32::from(top) + f32::from(bottom) * (1.0 - alpha)).round() as u16
        };
        let painted = [
            over(dark.selected.r(), dark.muted.r()),
            over(dark.selected.g(), dark.muted.g()),
            over(dark.selected.b(), dark.muted.b()),
        ];
        let track = [
            u16::from(dark.muted.r()),
            u16::from(dark.muted.g()),
            u16::from(dark.muted.b()),
        ];
        assert!(
            brightness(painted) > brightness(track),
            "the selected segment is lighter than the track in dark: {painted:?} over {track:?}"
        );
        assert_eq!(
            segment_fill(false, true, dark),
            Color32::TRANSPARENT,
            "an unselected segment shows the muted track"
        );
    }

    #[test]
    fn version_row_layout() {
        let harness = dialog_harness(PORTRAIT, true, false);
        let version = format!(
            "v{}",
            forger_core::config::display_version(forger_core::config::VERSION)
        );
        let value = harness.get_by_label(&version).rect();
        let label = harness.get_by_label(VERSION_LABEL).rect();
        let name = harness.get_by_label(APP_NAME).rect();
        assert!(
            label.bottom() <= name.top(),
            "Version sits over the app name: {label:?} {name:?}"
        );
        let content_right = harness.get_by_label("Dark").rect().right() + 3.0;
        assert!(
            (value.right() - content_right).abs() < 1.0,
            "the version is right aligned: {} vs {content_right}",
            value.right()
        );
        assert!(
            value.center().y > label.top() && value.center().y < name.bottom(),
            "the version is centred on the row"
        );
        assert!(version.starts_with('v'));
    }

    #[test]
    fn switch_size_and_motion() {
        let mut harness = dialog_harness(PORTRAIT, true, false);
        let reduce = harness.get_by_label(REDUCE_MOTION).rect();
        assert!((reduce.width() - SWITCH_SIZE.x).abs() < 0.5);
        assert!((reduce.height() - SWITCH_SIZE.y).abs() < 0.5);

        assert_eq!(switch_seconds(true), 0.0);
        assert_eq!(switch_seconds(false), tokens::DUR_FAST);
        let track = Rect::from_min_size(egui::Pos2::ZERO, SWITCH_SIZE);
        assert!((thumb_x(track, 0.0) - THUMB_OFF_X).abs() < 1e-6);
        assert!((thumb_x(track, 1.0) - THUMB_ON_X).abs() < 1e-6);
        assert!((thumb_x(track, 0.5) - (THUMB_OFF_X + THUMB_ON_X) / 2.0).abs() < 1e-6);

        harness.get_by_label(REDUCE_MOTION).click();
        harness.run_steps(2);
        assert!(harness.state().prefs.reduce_motion);

        // With the OS reduction in force the thumb snaps: no frame is requested.
        let mut still = dialog_harness(PORTRAIT, true, true);
        still.get_by_label(AUTO_RUNNING).click();
        still.run_steps(3);
        assert!(!still.state().prefs.auto_open_running);
        assert!(
            !still.ctx.has_requested_repaint(),
            "reduce motion must not animate the switch"
        );
    }

    #[test]
    fn close_has_caption_and_focus_ring() {
        let mut harness = dialog_harness(PORTRAIT, true, false);
        let close = harness.get_by_label(CLOSE_LABEL).rect();
        assert!((close.width() - HEAD_HEIGHT).abs() < 0.5);
        assert!((close.height() - HEAD_HEIGHT).abs() < 0.5);
        let content_right = harness.get_by_label("Dark").rect().right() + 3.0;
        assert!(
            (close.right() - content_right - HEAD_LIFT).abs() < 1.0,
            "the close button hangs 8 px past the content box: {}",
            close.right()
        );
        // Reach it with the keyboard: Tab away, Shift+Tab back.
        harness.key_press(Key::Tab);
        harness.run_steps(1);
        harness.key_press_modifiers(eframe::egui::Modifiers::SHIFT, Key::Tab);
        harness.run_steps(3);
        let caption = harness.get_by_label(CLOSE_CAPTION).rect();
        assert!(
            caption.bottom() <= close.top(),
            "the caption {caption:?} sits above the close button {close:?}"
        );

        let ring = ring_rect(close, RING_OFFSET);
        assert_eq!(ring, close.expand(2.0));
        assert!((RING_WIDTH - 2.0).abs() < f32::EPSILON);
        assert!(ring.expand(RING_WIDTH).right() < PORTRAIT.x);
        // The head hangs 8 px above the scroll viewport, so the ring crosses that
        // edge and must be painted on the dialog's painter (clipped to its padding
        // box) — otherwise its top 4 px are cut, which is what p2 does not show.
        let dialog_top = close.top() - HEAD_LIFT - 1.0;
        let content_top = close.top() + HEAD_LIFT;
        assert!(
            ring.expand(RING_WIDTH).top() < content_top,
            "the ring crosses the scroll viewport's top edge"
        );
        assert!(
            ring.expand(RING_WIDTH).top() > dialog_top + 1.0,
            "the ring stays inside the dialog's border"
        );
    }

    #[test]
    fn portrait_dialog_is_compact() {
        let geometry = Geometry::settings(PORTRAIT, false);
        assert_eq!(geometry.pad, PORTRAIT_PAD);
        // 352 px border-box: 1 px border and 16 px padding on each side.
        assert!((geometry.content_width - 318.0).abs() < 0.5);
        assert!((geometry.max_content_height - (560.0 - 34.0)).abs() < 0.5);
        let narrow = Geometry::settings(Vec2::new(360.0, 480.0), false);
        assert!((narrow.content_width - (328.0 - 34.0)).abs() < 0.5);
        assert!((narrow.max_content_height - (400.0 - 34.0)).abs() < 0.5);

        let harness = dialog_harness(PORTRAIT, true, false);
        let title = harness.get_by_role_and_label(Role::Label, TITLE).rect();
        assert!(
            (title.height() - PORTRAIT_METRICS.title_line()).abs() < 0.6,
            "the title is 18 px on a 21.6 px line: {title:?}"
        );
        let appearance = harness
            .get_by_role_and_label(Role::Label, APPEARANCE)
            .rect();
        assert!(
            (appearance.left() - 41.0).abs() < 1.0,
            "1 border + 16 padding inside a 352 px dialog centred in 400: {}",
            appearance.left()
        );
        let close = harness.get_by_label(CLOSE_LABEL).rect();
        let dialog_top = close.top() - HEAD_LIFT - 1.0;
        let dialog_right = harness.get_by_label("Dark").rect().right() + 3.0 + PORTRAIT_PAD + 1.0;
        assert!(
            (dialog_right - 24.0 - 352.0).abs() < 1.0,
            "the dialog is 352 px wide, centred in 400: {dialog_right}"
        );

        // 12 px rows, 1 px separators, 2 px between a label and its description,
        // 8 px before the appearance picker.
        let theme_desc = harness.get_by_label(APPEARANCE_DESC).rect();
        let picker = harness.get_by_label("Dark").rect();
        assert!((theme_desc.top() - appearance.bottom() - 2.0).abs() < 0.5);
        assert!(
            (picker.top() - SEGMENT_PAD - 1.0 - theme_desc.bottom() - S1).abs() < 1.0,
            "8 px between the description and the segmented control"
        );
        let auto = harness.get_by_label(AUTO_RUNNING_DESC).rect();
        let updates = harness.get_by_label(AUTO_UPDATE_DESC).rect();
        let reduce = harness.get_by_label(REDUCE_MOTION_DESC).rect();
        // description → 12 padding → border → 12 padding → label → 2 → next description
        for (previous, next) in [(auto, updates), (updates, reduce)] {
            let gap = next.top() - previous.bottom();
            assert!(
                (gap - (12.0 + 1.0 + 12.0 + LABEL_LINE + 2.0)).abs() < 1.0,
                "rows keep their 12 / 1 / 12 rhythm: {gap}"
            );
        }
        let confirm = harness.get_by_label(CONFIRM_CLOSE_DESC).rect();
        let version = harness.get_by_label(VERSION_LABEL).rect();
        assert!(
            (confirm.top() - reduce.bottom() - (12.0 + 1.0 + 12.0 + LABEL_LINE + 2.0)).abs() < 1.0,
            "Reduce motion is no longer the last switch row"
        );
        assert!(
            (version.top() - confirm.bottom() - 13.0).abs() < 1.0,
            "the last switch row has no bottom padding"
        );

        // p2 measured 480 px without the two added rows; with them the body
        // reaches the 560 px cap and scrolls.
        let body = body_height(&harness.ctx, geometry.content_width, PORTRAIT_METRICS);
        assert!(body > geometry.max_content_height, "{body}");
        let _ = dialog_top;

        // At 360 × 480 the cap is 400 px, so the body scrolls internally.
        let short = dialog_harness(Vec2::new(360.0, 480.0), true, false);
        let short_close = short.get_by_label(CLOSE_LABEL).rect();
        let short_top = short_close.top() - HEAD_LIFT - 1.0;
        let short_name = short.get_by_label(APP_NAME).rect();
        assert!(
            short_name.bottom() > short_top + 400.0 - PORTRAIT_PAD - 1.0,
            "the last row sits inside the scroll area, not the visible frame"
        );
    }

    #[test]
    fn custom_goal_rejects_out_of_range() {
        for (text, expected) in [
            ("", None),
            ("0", None),
            ("10081", None),
            ("-5", None),
            ("abc", None),
            ("12.5", None),
            ("1", Some(1)),
            ("10080", Some(10080)),
            (" 20 ", Some(20)),
        ] {
            assert_eq!(parse_minutes(text), expected, "parse_minutes({text:?})");
        }

        let mut harness = goal_harness(PORTRAIT, None);
        harness.get_by_role(Role::TextInput).focus();
        harness.run_steps(2);
        harness.get_by_role(Role::TextInput).type_text("0");
        harness.run_steps(1);
        harness.get_by_label(SET_DURATION).click();
        harness.run_steps(2);
        assert!(
            harness.state().custom_goal_open,
            "0 minutes must not close the dialog"
        );
        assert_eq!(harness.state().selected_goal(), None);

        // The same path accepts a value in range.
        harness.get_by_role(Role::TextInput).focus();
        harness.run_steps(1);
        harness.get_by_role(Role::TextInput).type_text("45");
        harness.run_steps(1);
        harness.get_by_label(SET_DURATION).click();
        harness.run_steps(2);
        assert!(!harness.state().custom_goal_open);
        assert_eq!(harness.state().selected_goal(), Some(45));
    }

    #[test]
    fn escape_and_close_restore_focus_to_the_opener() {
        let mut harness = crate::ui::test_support::harness_with_catalog(PORTRAIT);
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::Button, "Settings")
            .focus();
        harness.run_steps(1);
        harness
            .get_by_role_and_label(Role::Button, "Settings")
            .click();
        harness.run_steps(3);
        assert!(harness.state().state.settings_open);

        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().state.settings_open);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Settings")
                .is_focused(),
            "escape returns focus to the opener"
        );

        harness
            .get_by_role_and_label(Role::Button, "Settings")
            .click();
        harness.run_steps(3);
        harness.get_by_label(CLOSE_LABEL).click();
        harness.run_steps(3);
        assert!(!harness.state().state.settings_open);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Settings")
                .is_focused(),
            "the X returns focus to the opener"
        );
    }

    // ---------- Flash sweep: dialog parity and the two new settings ----------

    #[test]
    fn mouse_opened_settings_returns_focus_to_its_button() {
        // `onclose = () => $('openSettings').focus()`, however the dialog was opened.
        let mut harness = crate::ui::test_support::harness_with_catalog(PORTRAIT);
        harness.run_steps(2);
        let button = harness
            .get_by_role_and_label(Role::Button, "Settings")
            .rect();
        press_at(&mut harness, button.center(), true);
        press_at(&mut harness, button.center(), false);
        harness.run_steps(3);
        assert!(harness.state().state.settings_open);
        harness.key_press(Key::Escape);
        harness.run_steps(4);
        assert!(!harness.state().state.settings_open);
        assert!(
            harness
                .get_by_role_and_label(Role::Button, "Settings")
                .is_focused()
        );
    }

    #[test]
    fn dialog_close_paints_the_24_grid_x() {
        let harness = dialog_harness(PORTRAIT, true, false);
        let close = harness.get_by_label(CLOSE_LABEL).rect();
        let width = 1.7 * 18.0 / 24.0;
        let strokes: Vec<_> = flat_shapes(&harness)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::LineSegment { points, stroke } if close.contains(points[0]) => {
                    Some(stroke.width)
                }
                _ => None,
            })
            .collect();
        assert_eq!(strokes.len(), 2, "{strokes:?}");
        assert!(
            strokes.iter().all(|w| (w - width).abs() < 0.01),
            "{strokes:?}"
        );
    }

    #[test]
    fn settings_ignores_scrim_click() {
        // `showModal()`: a click on the backdrop does nothing.
        let mut harness = dialog_harness(PORTRAIT, true, false);
        press_at(&mut harness, egui::pos2(6.0, 6.0), true);
        press_at(&mut harness, egui::pos2(6.0, 6.0), false);
        harness.run_steps(3);
        assert!(harness.state().settings_open, "a backdrop click is ignored");
    }

    /// The backdrop's opacity: the window-sized rect the modal paints under the dialog.
    fn scrim_alpha(harness: &Harness<'static, AppState>) -> Option<u8> {
        rect_shapes(harness)
            .iter()
            .filter(|shape| (shape.rect.size() - PORTRAIT).length() < 0.5)
            .map(|shape| shape.fill.a())
            .max()
    }

    #[test]
    fn settings_fades_out_over_200ms() {
        // `transition: opacity var(--dur)` on the dialog and its backdrop runs both ways.
        let mut state = crate::ui::test_support::catalog_state();
        state.settings_open = true;
        let mut harness = Harness::builder()
            .with_size(PORTRAIT)
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui: &mut Ui, state: &mut AppState| {
                    if state.settings_open {
                        show(ui.ctx(), state, Tokens::new(true), true, false, false);
                    }
                },
                state,
            );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(20);
        let full = scrim_alpha(&harness).expect("the backdrop is painted");
        assert_eq!(full, Tokens::new(true).scrim.a());

        harness.key_press(Key::Escape);
        let mut last = full;
        let mut frames = 0;
        while harness.state().settings_open && frames < 30 {
            harness.step();
            frames += 1;
            if let Some(alpha) = scrim_alpha(&harness) {
                assert!(alpha <= last, "frame {frames}: {alpha} after {last}");
                last = alpha;
            }
        }
        assert!(!harness.state().settings_open);
        assert!((11..=15).contains(&frames), "closed after {frames} frames");

        // Reduce motion closes at once.
        let mut still = dialog_harness(PORTRAIT, true, true);
        still.key_press(Key::Escape);
        still.run_steps(2);
        assert!(!still.state().settings_open);
    }

    #[test]
    fn arrow_keys_reveal_from_the_new_segment() {
        let mut harness = dialog_harness(PORTRAIT, true, false);
        harness.get_by_label("System").focus();
        harness.run_steps(1);
        harness.key_press(Key::ArrowRight);
        harness.run_steps(1);
        assert_eq!(harness.state().prefs.theme, Appearance::Light);
        let light = harness.get_by_label("Light").rect();
        let origin = harness
            .ctx
            .data(|d| d.get_temp::<(egui::Pos2, f64)>(Id::new("native-theme-origin")))
            .expect("the reveal has an origin")
            .0;
        assert!(light.contains(origin), "{origin:?} is not on {light:?}");
    }

    #[test]
    fn switch_track_fades_with_ease_out() {
        // `transition: background-position, background-color var(--dur-fast) var(--ease-out)`.
        let t = Tokens::new(true);
        assert_eq!(switch_track(0.0, false, t), switch_fill(false, false, t));
        assert_eq!(switch_track(1.0, false, t), switch_fill(true, false, t));
        let mid = switch_track(0.5, false, t);
        assert!(mid != switch_fill(false, false, t) && mid != switch_fill(true, false, t));

        let mut state = crate::ui::test_support::catalog_state();
        state.settings_open = true;
        let mut harness = Harness::builder()
            .with_size(PORTRAIT)
            .with_step_dt(DUR_FAST / 2.0)
            .build_ui_state(
                |ui: &mut Ui, state: &mut AppState| {
                    show(ui.ctx(), state, Tokens::new(true), true, false, false);
                },
                state,
            );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(4);
        let track = harness.get_by_label(REDUCE_MOTION).rect();
        harness.get_by_label(REDUCE_MOTION).click();
        harness.step();
        harness.step();
        let thumb = flat_shapes(&harness)
            .into_iter()
            .find_map(|shape| match shape {
                egui::Shape::Circle(c) if c.radius == THUMB_RADIUS && track.contains(c.center) => {
                    Some(c.center.x)
                }
                _ => None,
            })
            .expect("the thumb");
        let middle = (thumb_x(track, 0.0) + thumb_x(track, 1.0)) / 2.0;
        assert!(
            thumb > middle + 1.0,
            "eased out past the middle at half time: {thumb}"
        );
    }

    #[test]
    fn segment_ring_grows_with_its_offset() {
        // An outline's corners stay parallel to the border: radius + offset.
        let mut harness = dialog_harness(PORTRAIT, true, false);
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        harness.get_by_label("Light").focus();
        harness.run_steps(2);
        let light = harness.get_by_label("Light").rect();
        let ring = rect_shapes(&harness)
            .into_iter()
            .find(|shape| shape.stroke.width == RING_WIDTH && shape.rect.contains_rect(light))
            .expect("the segment ring");
        assert_eq!(ring.corner_radius, CornerRadius::same(R_SM + 1));
    }

    #[test]
    fn settings_controls_show_a_pointer() {
        // `cursor: pointer` on `.settings-action`, `.segmented label`, `.setting-row` and `.switch`.
        let mut harness = dialog_harness(PORTRAIT, true, false);
        for label in [CLOSE_LABEL, "Light", REDUCE_MOTION, AUTO_UPDATE_DESC] {
            harness.get_by_label(label).hover();
            harness.run_steps(1);
            assert_eq!(
                harness.output().platform_output.cursor_icon,
                egui::CursorIcon::PointingHand,
                "{label}"
            );
        }
    }

    #[test]
    fn confirm_close_switch_round_trips() {
        assert_eq!(CONFIRM_CLOSE, "Confirm before closing");
        assert_eq!(
            CONFIRM_CLOSE_DESC,
            "Ask first while a game is still showing on Discord."
        );
        let mut harness = dialog_harness(Vec2::new(400.0, 900.0), true, false);
        assert!(harness.state().prefs.confirm_close);
        harness
            .get_by_role_and_label(Role::Switch, CONFIRM_CLOSE)
            .click();
        harness.run_steps(2);
        assert!(!harness.state().prefs.confirm_close);
    }

    #[test]
    fn data_folder_row_shows_the_root() {
        let mut harness = dialog_harness(PORTRAIT, true, false);
        let root = harness.state().data_root().display().to_string();
        assert!(!root.is_empty());
        harness.get_by_label(DATA_FOLDER);
        // The row is the last one, under the body's fold at 400 x 640.
        harness.event(egui::Event::PointerMoved(egui::pos2(200.0, 320.0)));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -2000.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(6);
        let value = flat_shapes(&harness)
            .into_iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(text) if text.galley.job.text == root => Some(text),
                _ => None,
            })
            .expect("the path is painted");
        assert_eq!(
            value.galley.job.sections[0].format.font_id.size,
            VERSION_SIZE
        );
        let content_right = harness.get_by_label("Dark").rect().right() + 3.0;
        let label = harness.get_by_label(DATA_FOLDER).rect();
        let bounds = value.visual_bounding_rect();
        assert!(
            (bounds.right() - content_right).abs() < 1.0 && bounds.left() > label.right(),
            "the path is right aligned beside the label: {bounds:?}, {label:?}, {content_right}"
        );
        assert!(value.galley.elided, "a long path is ellipsised in portrait");
    }

    fn close_harness() -> Harness<'static, AppState> {
        let mut state = crate::ui::test_support::catalog_state();
        state.rows.push(forger_core::supervisor::Row {
            game_id: state.game_id(0).unwrap().to_owned(),
            name: state.game_name(0).to_owned(),
            pid: 0,
            elapsed: std::time::Duration::from_secs(5),
        });
        state.close_confirm_open = true;
        let mut harness = Harness::builder().with_size(PORTRAIT).build_ui_state(
            |ui: &mut Ui, state: &mut AppState| {
                if state.close_confirm_open {
                    close_confirm(ui.ctx(), state, Tokens::new(true));
                }
            },
            state,
        );
        crate::theme::apply(&harness.ctx);
        harness.run_steps(2);
        harness
    }

    #[test]
    fn close_confirm_names_what_closing_stops() {
        let harness = close_harness();
        harness.get_by_role_and_label(Role::Dialog, CLOSE_CONFIRM_TITLE);
        harness.get_by_label("Closing stops 1 game showing on Discord.");
        harness.get_by_label(CANCEL);
        harness.get_by_label(CLOSE_AND_STOP);
        assert_eq!(
            close_confirm_text(3),
            "Closing stops 3 games showing on Discord."
        );
    }

    #[test]
    fn quit_in_the_confirm_closes() {
        let mut harness = close_harness();
        harness.get_by_label(CLOSE_AND_STOP).click();
        harness.run_steps(2);
        assert!(harness.state().quitting);
        assert!(!harness.state().close_confirm_open);
    }

    #[test]
    fn cancel_and_escape_keep_the_window() {
        let mut harness = close_harness();
        press_at(&mut harness, egui::pos2(6.0, 6.0), true);
        press_at(&mut harness, egui::pos2(6.0, 6.0), false);
        harness.run_steps(3);
        assert!(
            harness.state().close_confirm_open,
            "a backdrop click is ignored"
        );
        harness.get_by_label(CANCEL).click();
        harness.run_steps(3);
        assert!(!harness.state().close_confirm_open);
        assert!(!harness.state().quitting);

        harness.state_mut().close_confirm_open = true;
        harness.run_steps(2);
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().close_confirm_open);
        assert!(!harness.state().quitting);
    }
}
