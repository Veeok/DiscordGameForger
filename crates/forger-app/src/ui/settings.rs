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

use eframe::egui::epaint::text::LayoutJob;
use eframe::egui::epaint::Shadow;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, Label, Layout, Margin, Modal, Rect,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextWrapMode, Ui, UiBuilder, Vec2,
};

use super::caption;
use super::tokens::{self, Tokens, Weight, DUR, DUR_FAST, R, R_SM, S1, S2};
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

const GOAL_TITLE: &str = "Custom duration";
const GOAL_DESC: &str = "Set a local time goal for this game.";
const MINUTES_LABEL: &str = "Minutes";
const CANCEL: &str = "Cancel";
const SET_DURATION: &str = "Set duration";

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
const TITLE_LINE: f32 = 21.6; // 18 × 1.2
const LABEL_SIZE: f32 = 14.0;
const LABEL_LINE: f32 = 21.0; // 14 × 1.5
const DESC_SIZE: f32 = 12.0;
const DESC_LINE: f32 = 18.0; // 12 × 1.5
const SEGMENT_SIZE: f32 = 13.0;
const VERSION_SIZE: f32 = 13.0;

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
    /// `#settingsDialog` in the portrait layout: 352 × 560 at most, 16 px padding.
    fn settings(window: Vec2) -> Self {
        Self::new(window, MAX_WIDTH, MAX_HEIGHT, PORTRAIT_PAD)
    }

    /// `#customGoal`: `.dialog` at 400 px, `calc(100% - 32px)` at most, 24 px padding.
    fn goal(window: Vec2) -> Self {
        Self::new(window, 400.0, f32::INFINITY, WIDE_PAD)
    }

    fn new(window: Vec2, max_width: f32, max_height: f32, pad: f32) -> Self {
        // Width and height are border-box: the 1 px border and both paddings sit inside.
        let outer_width = (window.x - WINDOW_INSET).max(0.0).min(max_width);
        let max_height = (window.y - 80.0).max(0.0).min(max_height);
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
    if look.dark {
        look.t.surface
    } else {
        look.t.bg
    }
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

/// The prototype's caption shows on hover, and on keyboard focus only when the
/// ring came from the keyboard (`:focus-visible`). An autofocused control shows
/// the ring but no caption, so keyboard focus is tracked per control.
fn attach_caption(ui: &Ui, response: &egui::Response, key: &str, text: &str) {
    let id = Id::new(key);
    if ui.input(|input| input.key_pressed(egui::Key::Tab)) {
        ui.ctx().data_mut(|data| data.insert_temp(id, true));
    }
    let keyboard = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    if response.hovered() || (response.has_focus() && keyboard) {
        caption::attach(response, text);
    }
}

/// The switch thumb's animation time: `--dur-fast` (150 ms) unless motion is reduced.
fn switch_seconds(reduce_motion: bool) -> f32 {
    if reduce_motion {
        0.0
    } else {
        DUR_FAST
    }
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

fn key_activated(ui: &Ui, response: &egui::Response) -> bool {
    response.has_focus()
        && ui.input(|input| {
            input.key_pressed(egui::Key::Space) || input.key_pressed(egui::Key::Enter)
        })
}

/// A child `Ui` over an exact rect: it paints and registers accessibility nodes,
/// but never moves the parent's cursor, so the hand layout above stays exact.
fn text_child(
    ui: &mut Ui,
    rect: Rect,
    salt: &str,
    layout: Layout,
    add: impl FnOnce(&mut Ui),
) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt(salt)
            .layout(layout),
    );
    child.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
    add(&mut child);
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
fn wrapped_height(ctx: &egui::Context, text: &str, size: f32, letter_spacing: f32, wrap: f32) -> f32 {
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
fn body_height(ctx: &egui::Context, width: f32) -> f32 {
    let description = |text: &str, wrap: f32| wrapped_height(ctx, text, DESC_SIZE, 0.01, wrap);
    let theme = 1.0
        + ROW_PAD
        + LABEL_LINE
        + 2.0
        + description(APPEARANCE_DESC, width)
        + S1
        + SEGMENT_HEIGHT
        + 2.0 * SEGMENT_PAD
        + 2.0
        + ROW_PAD;
    let mut total = HEAD_HEIGHT - HEAD_LIFT + theme;
    let switch_width = width - SWITCH_SIZE.x - ROW_GAP;
    for (text, pad_bottom) in [
        (AUTO_RUNNING_DESC, ROW_PAD),
        (AUTO_UPDATE_DESC, ROW_PAD),
        (REDUCE_MOTION_DESC, 0.0),
    ] {
        let text_height = (LABEL_LINE + 2.0 + description(text, switch_width)).max(SWITCH_SIZE.y);
        total += 1.0 + ROW_PAD + text_height + pad_bottom;
    }
    total + 1.0 + ROW_PAD + LABEL_LINE + 2.0 + DESC_LINE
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
        + S2
        + CONTROL_HEIGHT
}

// ---------- The settings dialog ----------

pub fn show(ctx: &egui::Context, state: &mut AppState, t: Tokens, dark: bool, os_motion: bool) {
    if take_deferred_close(ctx, CLOSE_NEXT) {
        state.settings_open = false;
        finish(ctx, OPEN_AT, OPENER);
        return;
    }
    let look = Look {
        t,
        dark,
        reduce_motion: state.prefs.reduce_motion || os_motion,
    };
    let (progress, first) = begin(ctx, OPEN_AT, look.reduce_motion);
    if first {
        remember_opener(ctx, OPENER);
        // A fresh dialog starts without keyboard-driven captions.
        ctx.data_mut(|data| data.remove_temp::<bool>(Id::new("settings-close-caption")));
    }
    let geometry = Geometry::settings(ctx.content_rect().size());
    let view_height = body_height(ctx, geometry.content_width).min(geometry.max_content_height);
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
                .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, geometry.rise(progress)))
                .default_size(geometry.outer_size(view_height)),
        )
        .backdrop_color(t.scrim.gamma_multiply(progress))
        .frame(geometry.frame(look, progress))
        .show(ctx, |ui| {
            ui.set_width(geometry.content_width);
            ui.set_height(view_height);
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
                    let mut panel = Panel::new(ui, overlay, look, geometry.content_width);
                    close = panel.head();
                    panel.theme_row(&mut state.prefs.theme);
                    panel.switch_row(
                        "auto-running",
                        AUTO_RUNNING,
                        AUTO_RUNNING_DESC,
                        &mut state.prefs.auto_open_running,
                        ROW_PAD,
                    );
                    panel.switch_row(
                        "auto-update",
                        AUTO_UPDATE,
                        AUTO_UPDATE_DESC,
                        &mut state.prefs.auto_update_check,
                        ROW_PAD,
                    );
                    panel.switch_row(
                        "reduce-motion",
                        REDUCE_MOTION,
                        REDUCE_MOTION_DESC,
                        &mut state.prefs.reduce_motion,
                        0.0,
                    );
                    panel.version_row();
                });
        });
    if close || response.should_close() {
        defer_close(ctx, CLOSE_NEXT);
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
    left: f32,
    width: f32,
    y: f32,
}

impl<'a> Panel<'a> {
    fn new(ui: &'a mut Ui, overlay: egui::Painter, look: Look, width: f32) -> Self {
        let cursor = ui.cursor();
        Self {
            ui,
            overlay,
            look,
            left: cursor.left(),
            width,
            y: cursor.top(),
        }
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
        self.ui.ctx().fonts_mut(|fonts| fonts.layout_job(job).size().y)
    }

    /// `.settings-head`: title 18/700, close 44 × 44, pulled up and out by 8 px.
    fn head(&mut self) -> bool {
        let look = self.look;
        let top = self.y - HEAD_LIFT;
        let title_rect = Rect::from_min_max(
            egui::pos2(self.left, top),
            egui::pos2(self.right(), top + HEAD_HEIGHT),
        );
        let job = line_job(
            self.ui.ctx(),
            TITLE,
            TITLE_SIZE,
            Weight::Bold,
            look.t.fg,
            -0.01,
            TITLE_LINE,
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
            egui::pos2(self.right() + HEAD_LIFT - HEAD_HEIGHT, top),
            Vec2::splat(HEAD_HEIGHT),
        );
        let response = close_button(self.ui, &self.overlay, close_rect, look);
        attach_caption(self.ui, &response, "settings-close-caption", CLOSE_CAPTION);
        let closed = response.clicked() || key_activated(self.ui, &response);
        self.advance(Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, HEAD_HEIGHT - HEAD_LIFT),
        ));
        closed
    }

    /// `.theme-row`: label and description stacked over a full-width segmented control.
    fn theme_row(&mut self, theme: &mut Appearance) {
        let look = self.look;
        let t = look.t;
        self.border();
        let top = self.y + 1.0 + ROW_PAD;
        let label_job = line_job(
            self.ui.ctx(),
            APPEARANCE,
            LABEL_SIZE,
            Weight::Bold,
            t.fg,
            0.0,
            LABEL_LINE,
        );
        let desc_job = line_job(
            self.ui.ctx(),
            APPEARANCE_DESC,
            DESC_SIZE,
            Weight::Regular,
            t.text,
            0.01,
            DESC_LINE,
        );
        let text_h = LABEL_LINE + 2.0 + self.measure(&desc_job, self.width);
        text_child(
            self.ui,
            Rect::from_min_size(egui::pos2(self.left, top), Vec2::new(self.width, text_h)),
            "theme-text",
            Layout::top_down(Align::Min),
            |ui| {
                ui.add(Label::new(label_job).selectable(false));
                ui.add(
                    Label::new(desc_job)
                        .wrap_mode(TextWrapMode::Wrap)
                        .selectable(false),
                );
            },
        );
        let segment_height = SEGMENT_HEIGHT + 2.0 * SEGMENT_PAD + 2.0;
        let segmented_rect = Rect::from_min_size(
            egui::pos2(self.left, top + text_h + S1),
            Vec2::new(self.width, segment_height),
        );
        segmented(self.ui, &self.overlay, segmented_rect, theme, look);
        self.advance(Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(
                self.width,
                1.0 + ROW_PAD + text_h + S1 + segment_height + ROW_PAD,
            ),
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
        let look = self.look;
        let t = look.t;
        self.border();
        let text_w = self.width - SWITCH_SIZE.x - ROW_GAP;
        let label_job = line_job(
            self.ui.ctx(),
            label,
            LABEL_SIZE,
            Weight::Bold,
            t.fg,
            0.0,
            LABEL_LINE,
        );
        let desc_job = line_job(
            self.ui.ctx(),
            description,
            DESC_SIZE,
            Weight::Regular,
            t.text,
            0.01,
            DESC_LINE,
        );
        let desc_h = self.measure(&desc_job, text_w);
        let text_h = LABEL_LINE + 2.0 + desc_h;
        let content_h = text_h.max(SWITCH_SIZE.y);
        let top = self.y + 1.0 + ROW_PAD;
        // The label is painted, not a node of its own: the switch already carries
        // it as its accessible name (the prototype's `<label>` wraps the input).
        let label_galley = galley(self.ui, label_job);
        self.ui
            .painter()
            .galley(egui::pos2(self.left, top), label_galley, t.fg);
        text_child(
            self.ui,
            Rect::from_min_size(
                egui::pos2(self.left, top + LABEL_LINE + 2.0),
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
        let row_rect = Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, 1.0 + ROW_PAD + content_h + pad_bottom),
        );
        // Registered after the switch so the whole `label` row toggles, as in the prototype.
        let row = self
            .ui
            .interact(row_rect, Id::new(("row", salt)), Sense::CLICK);
        let toggled = row.clicked() || key_activated(self.ui, &switch);
        if toggled {
            *value = !*value;
        }
        let progress = self
            .ui
            .ctx()
            .animate_bool_with_time(Id::new(("switch-slide", salt)), *value, switch_seconds(look.reduce_motion));
        paint_switch(
            self.ui,
            switch_rect,
            *value,
            row.hovered() || switch.hovered(),
            t,
            progress,
        );
        if switch.has_focus() {
            ring(&self.overlay, switch_rect, 14, RING_OFFSET, t);
        }
        self.advance(row_rect);
    }

    /// `.about-row`: name over the app, version right-aligned in mono.
    fn version_row(&mut self) {
        let t = self.look.t;
        self.border();
        let top = self.y + 1.0 + ROW_PAD;
        let label_job = line_job(
            self.ui.ctx(),
            VERSION_LABEL,
            LABEL_SIZE,
            Weight::Bold,
            t.fg,
            0.0,
            LABEL_LINE,
        );
        let small_job = line_job(
            self.ui.ctx(),
            APP_NAME,
            DESC_SIZE,
            Weight::Regular,
            t.text,
            0.01,
            DESC_LINE,
        );
        let text_h = LABEL_LINE + 2.0 + DESC_LINE;
        let text_rect = Rect::from_min_size(egui::pos2(self.left, top), Vec2::new(self.width, text_h));
        text_child(
            self.ui,
            text_rect,
            "version-text",
            Layout::top_down(Align::Min),
            |ui| {
                ui.add(Label::new(label_job).selectable(false));
                ui.add(Label::new(small_job).selectable(false));
            },
        );
        let version = format!("v{}", forger_core::config::VERSION);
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
        self.advance(Rect::from_min_size(
            egui::pos2(self.left, self.y),
            Vec2::new(self.width, 1.0 + ROW_PAD + text_h),
        ));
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
    ui.painter().rect_filled(rect, R, fill);
    let color = if response.hovered() { t.fg } else { t.text };
    widgets::icon(
        ui,
        Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
        Icon::Close,
        color,
    );
    if response.has_focus() {
        ring(overlay, rect, R_SM, RING_OFFSET, t);
    }
    response
}

/// `.segmented`: muted track, three equal segments, the selected one raised.
fn segmented(
    ui: &mut Ui,
    overlay: &egui::Painter,
    rect: Rect,
    theme: &mut Appearance,
    look: Look,
) -> bool {
    let t = look.t;
    let painter = ui.painter();
    painter.rect_filled(rect, R, t.muted);
    painter.rect_stroke(
        rect,
        R,
        Stroke::new(1.0, t.border),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(SEGMENT_PAD + 1.0);
    let width = (inner.width() - 2.0 * SEGMENT_PAD) / 3.0;
    let mut changed = false;
    for (index, (value, label)) in THEMES.iter().enumerate() {
        let segment = Rect::from_min_size(
            egui::pos2(
                inner.left() + index as f32 * (width + SEGMENT_PAD),
                inner.top(),
            ),
            Vec2::new(width, SEGMENT_HEIGHT),
        );
        let response = ui.interact(
            segment,
            Id::new(("theme-option", index)),
            Sense::click(),
        );
        let selected = *theme == *value;
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::RadioButton,
                ui.is_enabled(),
                selected,
                *label,
            )
        });
        if response.clicked() || key_activated(ui, &response) {
            *theme = *value;
            // The reveal grows out of the control that asked for the change.
            super::motion::set_theme_origin(ui.ctx(), segment.center());
            changed = true;
        }
        if response.has_focus() {
            let step = ui.input(|input| {
                if input.key_pressed(egui::Key::ArrowRight) {
                    1
                } else if input.key_pressed(egui::Key::ArrowLeft) {
                    -1
                } else {
                    0
                }
            });
            if step != 0 {
                let next = (index as i32 + step).clamp(0, 2) as usize;
                *theme = THEMES[next].0;
                ui.memory_mut(|memory| memory.request_focus(Id::new(("theme-option", next))));
                changed = true;
            }
        }
        if *theme == *value {
            // The shadow band sits outside the segment, so the translucent
            // `selected` fill in dark is not darkened by it.
            ui.painter().rect_filled(segment_shadow(segment), 0, t.shadow);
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
        if response.has_focus() {
            ring(overlay, segment, R_SM, 1.0, t);
        }
    }
    changed
}

fn paint_switch(ui: &Ui, rect: Rect, value: bool, hovered: bool, t: Tokens, progress: f32) {
    let fill = if value {
        tokens::PRIMARY
    } else if hovered {
        t.muted
    } else {
        t.selected
    };
    ui.painter().rect_filled(rect, 12, fill);
    if !value {
        // `box-shadow: inset 0 0 0 1px var(--border)` on the off track.
        ui.painter().rect_stroke(
            rect,
            12,
            Stroke::new(1.0, t.border),
            StrokeKind::Inside,
        );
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
    let (progress, first) = begin(ctx, GOAL_OPEN_AT, reduce_motion);
    let input_id = Id::new(GOAL_INPUT_ID);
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
        ctx.data_mut(|data| data.insert_temp(Id::new(GOAL_SELECT), true));
    }
    // The field's state only exists once it has been laid out, so the selection
    // is applied on the first frame that can load it.
    if ctx.data(|data| {
        data.get_temp::<bool>(Id::new(GOAL_SELECT))
            .unwrap_or(false)
    }) && select_all(ctx, input_id, &text)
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
                .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, geometry.rise(progress)))
                .default_size(geometry.outer_size(view_height)),
        )
        .backdrop_color(t.scrim.gamma_multiply(progress))
        .frame(geometry.frame(look, progress))
        .show(ctx, |ui| {
            ui.set_width(geometry.content_width);
            ui.set_height(view_height);
            ui.set_opacity(progress);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let mut panel = GoalPanel::new(ui, look, geometry.content_width);
            let entered = panel.body(&mut text);
            let (cancel_clicked, submitted) = panel.buttons();
            cancel = cancel_clicked;
            submit = entered || submitted;
        });
    ctx.data_mut(|data| data.insert_temp(Id::new(GOAL_TEXT), text.clone()));
    if submit {
        match parse_minutes(&text) {
            Some(minutes) => {
                state.set_selected_goal(Some(minutes));
                defer_close(ctx, GOAL_CLOSE_NEXT);
            }
            // The prototype blocks the submit with the browser's validation bubble;
            // an invalid value keeps the dialog open with the field focused.
            None => ctx.memory_mut(|memory| memory.request_focus(input_id)),
        }
    } else if cancel || response.should_close() {
        defer_close(ctx, GOAL_CLOSE_NEXT);
    } else if first {
        take_focus(ctx, input_id);
        ctx.data_mut(|data| data.insert_temp(Id::new(GOAL_SELECT), true));
    }
}

/// Select the whole field, once the text editor has stored its state.
fn select_all(ctx: &egui::Context, id: Id, text: &str) -> bool {
    let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, id) else {
        return false;
    };
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
        egui::text::CCursor::new(0),
        egui::text::CCursor::new(text.chars().count()),
    )));
    state.store(ctx, id);
    true
}

/// `1..=10080` whole minutes, as the number input's `min`/`max`/`step` demand.
fn parse_minutes(text: &str) -> Option<u16> {
    let minutes: u32 = text.trim().parse().ok()?;
    (1..=10080).contains(&minutes).then_some(minutes as u16)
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
        let rect = Rect::from_min_size(egui::pos2(self.left, self.y), Vec2::new(self.width, height));
        self.ui.advance_cursor_after_rect(rect);
        self.y = rect.bottom();
    }

    /// Title, description, the minutes field. Returns whether Enter submitted.
    fn body(&mut self, text: &mut String) -> bool {
        let look = self.look;
        let t = look.t;
        let title_job = line_job(
            self.ui.ctx(),
            GOAL_TITLE,
            TITLE_SIZE,
            Weight::SemiBold,
            t.fg,
            -0.01,
            TITLE_SIZE * 1.3,
        );
        let title_h = TITLE_SIZE * 1.3;
        text_child(
            self.ui,
            Rect::from_min_size(egui::pos2(self.left, self.y), Vec2::new(self.width, title_h)),
            "goal-title",
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(title_job).selectable(false));
            },
        );
        self.advance(title_h + S1); // `.dialog h2 { margin-bottom: var(--s1) }`

        let desc_job = line_job(
            self.ui.ctx(),
            GOAL_DESC,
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
        text_child(
            self.ui,
            inner,
            "goal-minutes-field",
            Layout::left_to_right(Align::Center),
            |ui| {
                let response = ui.add(edit);
                entered = response.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
            },
        );
        // `#customGoal input { margin: 8px 0 16px }`
        self.advance(CONTROL_HEIGHT + S2);
        entered
    }

    /// `.dialog .btns`: right-aligned Cancel / Set duration, 8 px apart.
    /// Returns `(cancelled, submitted)`.
    fn buttons(&mut self) -> (bool, bool) {
        let look = self.look;
        let gap = S1;
        let height = CONTROL_HEIGHT;
        let cancel_width = button_width(self.ui, CANCEL, look);
        let submit_width = button_width(self.ui, SET_DURATION, look);
        let submit_rect = Rect::from_min_size(
            egui::pos2(self.left + self.width - submit_width, self.y),
            Vec2::new(submit_width, height),
        );
        let cancel_rect = Rect::from_min_size(
            egui::pos2(submit_rect.left() - gap - cancel_width, self.y),
            Vec2::new(cancel_width, height),
        );
        let cancel = button(self.ui, cancel_rect, CANCEL, look);
        let submit = button(self.ui, submit_rect, SET_DURATION, look);
        self.advance(height);
        (
            cancel.clicked() || key_activated(self.ui, &cancel),
            submit.clicked() || key_activated(self.ui, &submit),
        )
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

/// `.btn`: 40 px tall, 8 px radius, surface fill, 1 px border.
fn button(ui: &mut Ui, rect: Rect, text: &str, look: Look) -> egui::Response {
    let t = look.t;
    let response = ui.interact(rect, Id::new(("goal-button", text)), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text)
    });
    let hovered = response.hovered();
    ui.painter()
        .rect_filled(rect, R, if hovered { t.muted } else { t.surface });
    ui.painter().rect_stroke(
        rect,
        R,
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
    if response.has_focus() {
        ring(ui.painter(), rect, R_SM, RING_OFFSET, t);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::accesskit::Role;
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const PORTRAIT: Vec2 = Vec2::new(400.0, 640.0);

    fn dialog_harness(size: Vec2, dark: bool, os_motion: bool) -> Harness<'static, AppState> {
        let mut state = crate::ui::test_support::catalog_state();
        state.settings_open = true;
        let mut harness = Harness::builder().with_size(size).build_ui_state(
            move |ui: &mut Ui, state: &mut AppState| {
                show(ui.ctx(), state, Tokens::new(dark), dark, os_motion);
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
            assert!(harness.query_by_label(text).is_some(), "missing {text:?}");
        }

        let goal = goal_harness(PORTRAIT, None);
        for text in [GOAL_TITLE, GOAL_DESC, MINUTES_LABEL, CANCEL, SET_DURATION] {
            assert!(goal.query_by_label(text).is_some(), "missing {text:?}");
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
            brightness([u16::from(light.bg.r()), u16::from(light.bg.g()), u16::from(light.bg.b())])
                > brightness([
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
        let version = format!("v{}", forger_core::config::VERSION);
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
        assert!(
            harness.query_by_label(CLOSE_CAPTION).is_none(),
            "the autofocused close button shows its ring, not its caption"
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
        let geometry = Geometry::settings(PORTRAIT);
        assert_eq!(geometry.pad, PORTRAIT_PAD);
        // 352 px border-box: 1 px border and 16 px padding on each side.
        assert!((geometry.content_width - 318.0).abs() < 0.5);
        assert!((geometry.max_content_height - (560.0 - 34.0)).abs() < 0.5);
        let narrow = Geometry::settings(Vec2::new(360.0, 480.0));
        assert!((narrow.content_width - (328.0 - 34.0)).abs() < 0.5);
        assert!((narrow.max_content_height - (400.0 - 34.0)).abs() < 0.5);

        let harness = dialog_harness(PORTRAIT, true, false);
        let title = harness.get_by_label(TITLE).rect();
        assert!(
            (title.height() - TITLE_LINE).abs() < 0.6,
            "the title is 18 px on a 21.6 px line: {title:?}"
        );
        let appearance = harness.get_by_label(APPEARANCE).rect();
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
        let version = harness.get_by_label(VERSION_LABEL).rect();
        assert!(
            (version.top() - reduce.bottom() - 13.0).abs() < 1.0,
            "the last switch row has no bottom padding"
        );

        // The dialog is content sized and, with Inter's line breaking, exactly the
        // 480 px p2 measures (three two-line descriptions).
        let name = harness.get_by_label(APP_NAME).rect();
        let height = (name.bottom() + PORTRAIT_PAD + 1.0) - dialog_top;
        assert!(
            (height - 480.0).abs() < 1.0,
            "the dialog is 480 px tall at 400 × 640, as in p2: {height}"
        );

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
        harness.get_by_role_and_label(Role::Button, "Settings").focus();
        harness.run_steps(1);
        harness.get_by_role_and_label(Role::Button, "Settings").click();
        harness.run_steps(3);
        assert!(harness.state().state.settings_open);

        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().state.settings_open);
        assert!(
            harness.get_by_role_and_label(Role::Button, "Settings").is_focused(),
            "escape returns focus to the opener"
        );

        harness.get_by_role_and_label(Role::Button, "Settings").click();
        harness.run_steps(3);
        harness.get_by_label(CLOSE_LABEL).click();
        harness.run_steps(3);
        assert!(!harness.state().state.settings_open);
        assert!(
            harness.get_by_role_and_label(Role::Button, "Settings").is_focused(),
            "the X returns focus to the opener"
        );
    }
}
