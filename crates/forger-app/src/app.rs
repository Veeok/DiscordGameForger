//! eframe application: background startup work and the window layout.
//!
//! The layout uses egui's panels instead of absolute rectangles, so the window
//! can be resized (C20). Panels are added before the central panel, which keeps
//! the games list on the left and the running table plus the details/log tabs
//! on the right.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Button, Color32, CursorIcon, Frame, Id, Label, Layout, Margin, Modal, OpenUrl,
    Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, TextStyle, UiBuilder, Vec2,
};
use forger_core::cache;
use forger_core::config;
use forger_core::logging::{LogHandle, RING_CAPACITY};
use forger_core::net::HttpFetcher;
use forger_core::supervisor::format_elapsed;
use forger_core::update;
use log::info;

use crate::state::{self, AppState, StartupMsg, Tab};
use crate::theme;

#[cfg(test)]
pub const WINDOW_SIZE: Vec2 = Vec2::new(900.0, 600.0);
pub const MIN_WINDOW_SIZE: Vec2 = Vec2::new(320.0, 420.0);
/// Id of the search box; the keyboard handler focuses it by name (C19).
pub const SEARCH_ID: &str = "search-games";
/// Accessible name of the search box (A10).
pub const SEARCH_LABEL: &str = "Search games";
const LEFT_PANEL_ID: &str = "games-panel";
const LEFT_PANEL_WIDTH: f32 = 260.0;
const LEFT_PANEL_MIN_WIDTH: f32 = 200.0;
const LEFT_PANEL_MAX_WIDTH: f32 = 420.0;
/// Space the top bar's right-hand controls need (Start, Stop, version, auto-stop)
/// at the smallest window size; the games panel keeps it free (A14).
const TOP_BAR_RIGHT_WIDTH: f32 = 390.0;
const TOP_BAR_HEIGHT: f32 = 36.0;
const STATUS_BAR_HEIGHT: f32 = 24.0;
const SEARCH_HEIGHT: f32 = 24.0;
const RUNNING_ROWS: f32 = 5.0;
const STOP_COLUMN: f32 = 64.0;
const TIME_COLUMN: f32 = 96.0;
const PANEL_MARGIN: i8 = 8;

/// The spoof stub built by `build.rs` from the `forger-stub` crate.
pub const STUB_BYTES: &[u8] = include_bytes!(env!("DGF_STUB_PATH"));

/// The message a startup thread that could not be spawned reports, so the UI
/// reaches the same failed state as a failed load (A5).
fn spawn_failure(work: &str, error: &std::io::Error) -> String {
    format!("failed to start the {work} thread: {error}")
}

/// Runs the version check and the catalog load on separate threads (C06).
pub fn spawn_version_check(ctx: egui::Context, tx: Sender<StartupMsg>) {
    let thread_tx = tx.clone();
    let thread_ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("version-check".into())
        .spawn(move || {
            info!("Checking version.");
            let fetcher = HttpFetcher::new();
            let status = update::check(&fetcher, config::VERSION_CHECK_URL, config::VERSION)
                .map_err(|e| e.to_string());
            let _ = thread_tx.send(StartupMsg::Version(status));
            thread_ctx.request_repaint();
        });
    if let Err(e) = spawned {
        let message = spawn_failure("version check", &e);
        log::error!("{message}");
        let _ = tx.send(StartupMsg::Version(Err(message)));
        ctx.request_repaint();
    }
}

/// Loads the catalog through the on-disk cache (C03).
pub fn spawn_catalog(ctx: egui::Context, tx: Sender<StartupMsg>, cache_dir: std::path::PathBuf) {
    let thread_tx = tx.clone();
    let thread_ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("catalog-load".into())
        .spawn(move || {
            info!("Loading Discord detectable games...");
            let loaded = cache::load_catalog(
                &HttpFetcher::new(),
                config::DISCORD_DETECTABLE_URL,
                &cache_dir,
            )
            .map_err(|e| e.to_string());
            let _ = thread_tx.send(StartupMsg::Catalog(loaded));
            thread_ctx.request_repaint();
        });
    if let Err(e) = spawned {
        let message = spawn_failure("game list download", &e);
        log::error!("{message}");
        // The spinner must turn into the retry state instead of spinning forever (A5).
        let _ = tx.send(StartupMsg::Catalog(Err(message)));
        ctx.request_repaint();
    }
}

/// Log lines mirrored from the core ring buffer for the log tab.
pub struct LogView {
    handle: LogHandle,
    seq: u64,
    lines: VecDeque<String>,
    text: String,
    joined_seq: u64,
}

impl LogView {
    pub fn new(handle: LogHandle) -> Self {
        Self {
            handle,
            seq: 0,
            lines: VecDeque::new(),
            text: String::new(),
            joined_seq: 0,
        }
    }

    fn refresh(&mut self) {
        let (new_lines, seq) = self.handle.lines_since(self.seq);
        self.seq = seq;
        for line in new_lines {
            if self.lines.len() == RING_CAPACITY {
                self.lines.pop_front();
            }
            self.lines.push_back(line);
        }
    }

    /// The whole log as one string; rebuilt only when new lines arrived (C11).
    pub fn text(&mut self) -> &str {
        self.refresh();
        if self.joined_seq != self.seq {
            self.joined_seq = self.seq;
            let size = self.lines.iter().map(|line| line.len() + 1).sum();
            self.text.clear();
            self.text.reserve(size);
            for line in &self.lines {
                self.text.push_str(line);
                self.text.push('\n');
            }
            if self.text.ends_with('\n') {
                self.text.pop();
            }
        }
        &self.text
    }
}

pub struct ForgerApp {
    icon_context: egui::Context,
    state: AppState,
    logs: LogView,
    rx: Receiver<StartupMsg>,
    tx: Sender<StartupMsg>,
    saved_prefs: crate::prefs::Prefs,
    wide_window: bool,
    prefs_changed_at: Option<Instant>,
}

impl ForgerApp {
    pub fn new(ctx: &egui::Context, state: AppState, logs: LogHandle) -> Self {
        crate::ui::thumbnails::install(ctx, state.cache_dir().join("icons"));
        let (tx, rx) = mpsc::channel();
        if state.prefs.auto_update_check {
            spawn_version_check(ctx.clone(), tx.clone());
        }
        spawn_catalog(ctx.clone(), tx.clone(), state.cache_dir().to_path_buf());
        Self {
            icon_context: ctx.clone(),
            prefs_changed_at: None,
            wide_window: state.prefs.window_size[0] >= 880.0,
            saved_prefs: state.prefs.clone(),
            state,
            logs: LogView::new(logs),
            rx,
            tx,
        }
    }
}

impl eframe::App for ForgerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.state.handle(msg);
        }
        if self.state.take_retry_request() {
            spawn_catalog(
                ctx.clone(),
                self.tx.clone(),
                self.state.cache_dir().to_path_buf(),
            );
        }
        self.state.tick(Instant::now());
        if self.state.prefs != self.saved_prefs {
            if self.state.prefs.auto_update_check && !self.saved_prefs.auto_update_check {
                spawn_version_check(ctx.clone(), self.tx.clone());
            }
            self.prefs_changed_at = Some(Instant::now());
            self.saved_prefs = self.state.prefs.clone();
        }
        if let Some(changed) = self.prefs_changed_at {
            let delay = Duration::from_millis(500).saturating_sub(changed.elapsed());
            if delay.is_zero() {
                if let Some(root) = self.state.cache_dir().parent()
                    && let Err(error) = self.state.prefs.save(&root.join("preferences.json"))
                {
                    log::warn!("Settings apply for this session only: {error}");
                }
                self.prefs_changed_at = None;
            } else {
                ctx.request_repaint_after(delay);
            }
        }
        // Timers and Info-notice expiry need periodic frames; a Warn/Error
        // notice is static text and must not keep the app repainting (A1).
        if self.state.needs_repaint() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let wide = ui.available_width() >= 880.0;
        if wide != self.wide_window {
            self.wide_window = wide;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Decorations(wide));
        }
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        if !maximized {
            self.state.prefs.window_size = [ui.available_width(), ui.available_height()];
        }
        draw(ui, &mut self.state, &mut self.logs);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::ui::thumbnails::shutdown(&self.icon_context);
        if let Some(root) = self.state.cache_dir().parent()
            && let Err(error) = self.state.prefs.save(&root.join("preferences.json"))
        {
            log::warn!("Could not save settings at exit: {error}");
        }
        self.state.shutdown();
    }
}

/// Keys handled before any widget sees them (C19).
#[derive(Default)]
struct Keys {
    focus_search: bool,
    /// Row position that must be scrolled into view.
    scroll_to: Option<usize>,
}

/// Draws the whole window. Separate from `ForgerApp` so UI tests can drive it.
pub fn draw(ui: &mut egui::Ui, state: &mut AppState, logs: &mut LogView) {
    let keys = handle_keys(ui.ctx(), state);
    if keys.focus_search {
        focus_search(ui.ctx(), state);
    }
    if ui.available_width() < 880.0 {
        crate::ui::draw(ui, state, logs, keys.scroll_to);
        dialog(ui.ctx(), state);
        return;
    }

    // The panel's width limit depends on the window width (A14).
    let window_width = ui.available_width();
    top_bar(ui, state);
    status_bar(ui, state);
    games_panel(ui, state, keys.scroll_to, window_width);
    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(theme::BACKGROUND)
                .inner_margin(Margin::symmetric(PANEL_MARGIN, 6)),
        )
        .show(ui, |ui| {
            running_section(ui, state);
            ui.add_space(8.0);
            lower_section(ui, state, logs);
        });
    dialog(ui.ctx(), state);
}

/// Consumes an unmodified key press. `consume_key` matches logically, so Shift
/// would be swallowed too and text selections would stop working (A6).
fn consume_unmodified(ctx: &egui::Context, key: egui::Key) -> bool {
    ctx.input_mut(|input| {
        if input.modifiers.shift {
            return false;
        }
        input.consume_key(egui::Modifiers::NONE, key)
    })
}

fn handle_keys(ctx: &egui::Context, state: &mut AppState) -> Keys {
    let mut keys = Keys::default();
    // A dialog owns the keyboard: Esc closes it through
    // `ModalResponse::should_close` (C24), so nothing is consumed here.
    if state.no_valid_path_dialog
        || state.settings_open
        || state.running_open
        || state.custom_goal_open
        || egui::Popup::is_any_open(ctx)
    {
        return keys;
    }

    if ctx.input_mut(|input| {
        input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
            || input.consume_key(egui::Modifiers::CTRL, egui::Key::K)
    }) {
        keys.focus_search = true;
    }
    if !ctx.egui_wants_keyboard_input() && consume_unmodified(ctx, egui::Key::Slash) {
        keys.focus_search = true;
    }

    // Esc clears a non-empty search; an empty one does nothing.
    if !state.query.is_empty()
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        state.clear_query();
        // Leave the search box so Up/Down/Delete act on the lists again.
        ctx.memory_mut(|memory| memory.surrender_focus(Id::new(SEARCH_ID)));
    }

    let focused = ctx.memory(|memory| memory.focused());
    let search_focused = focused == Some(Id::new(SEARCH_ID));
    // The lists own these keys only while nothing (or the search box) has
    // keyboard focus. The Details and Log text panes keep their caret,
    // selection and scroll keys, and Enter/Delete never start or stop a spoof
    // from a text pane (A6).
    let list_keys = focused.is_none() || search_focused;
    if list_keys {
        if consume_unmodified(ctx, egui::Key::ArrowDown) {
            keys.scroll_to = state.move_selection(1);
        } else if consume_unmodified(ctx, egui::Key::ArrowUp) {
            keys.scroll_to = state.move_selection(-1);
        }

        if state.can_start() && consume_unmodified(ctx, egui::Key::Enter) {
            state.start_selected(STUB_BYTES);
        }

        // Delete edits the search text, so it only stops a spoof when the search
        // box does not have focus.
        if !search_focused && consume_unmodified(ctx, egui::Key::Delete) {
            state.stop_selected();
        }
    }
    keys
}

/// Focuses the search box and selects its text (C19).
fn focus_search(ctx: &egui::Context, state: &AppState) {
    let id = Id::new(SEARCH_ID);
    ctx.memory_mut(|memory| memory.request_focus(id));
    if let Some(mut edit) = TextEdit::load_state(ctx, id) {
        let chars = state.query.chars().count();
        edit.cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(chars),
            )));
        edit.store(ctx, id);
    }
}

/// Width of the games panel from the previous frame, so the search box lines up.
fn games_panel_width(ctx: &egui::Context) -> f32 {
    egui::PanelState::load(ctx, Id::new(LEFT_PANEL_ID))
        .map_or(LEFT_PANEL_WIDTH, |state| state.size().x)
}

fn top_bar(ui: &mut egui::Ui, state: &mut AppState) {
    let search_width = (games_panel_width(ui.ctx()) - f32::from(2 * PANEL_MARGIN)).max(0.0);
    let can_start = state.can_start();
    let can_stop = state.can_stop();
    let start_tip = if can_start {
        "Start the selected game (Enter)".to_owned()
    } else {
        state.start_disabled_reason()
    };
    let stop_tip = if can_stop {
        "Stop the selected game (Delete)".to_owned()
    } else {
        state.stop_disabled_reason()
    };
    egui::Panel::top("top-bar")
        .exact_size(TOP_BAR_HEIGHT)
        .frame(
            Frame::new()
                .fill(theme::PANEL)
                .inner_margin(Margin::symmetric(PANEL_MARGIN, 6)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(search_width, SEARCH_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| search_box(ui, state),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::filled_button(ui, "Stop", theme::DANGER, can_stop, &stop_tip)
                        .clicked()
                    {
                        state.stop_selected();
                    }
                    if theme::filled_button(ui, "Start", theme::PRIMARY, can_start, &start_tip)
                        .clicked()
                    {
                        state.start_selected(STUB_BYTES);
                    }
                    ui.add(
                        Label::new(theme::muted(format!("v{}", config::VERSION))).selectable(false),
                    );
                    let mut auto_stop = state.auto_stop;
                    // A scope so only the checkbox itself gets the input fill: the
                    // unchecked box must not blend into the bar (A12).
                    let toggled = ui
                        .scope(|ui| {
                            let widgets = &mut ui.visuals_mut().widgets;
                            widgets.inactive.bg_fill = theme::INPUT;
                            ui.add(egui::Checkbox::new(
                                &mut auto_stop,
                                AppState::auto_stop_label(),
                            ))
                        })
                        .inner;
                    if toggled.changed() {
                        state.set_auto_stop(auto_stop);
                    }
                });
            });
        });
}

fn search_box(ui: &mut egui::Ui, state: &mut AppState) {
    let search = TextEdit::singleline(&mut state.query)
        .id(Id::new(SEARCH_ID))
        .hint_text(format!("{SEARCH_LABEL}  (Ctrl+F)"))
        .background_color(theme::INPUT)
        .margin(Margin::symmetric(8, 4))
        .desired_width(f32::INFINITY);
    let response = ui.add_sized(Vec2::new(ui.available_width(), SEARCH_HEIGHT), search);
    // `labelled_by` would name the field after the "Games" header; screen
    // readers need to hear what the field does (A10).
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(SEARCH_LABEL));
    if response.changed() {
        state.apply_query();
    }
}

/// Width of `text` in the small status-bar font, so the notice can take what is
/// left instead of pushing the source label and update link away (A7).
fn small_text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = TextStyle::Small.resolve(ui.style());
    ui.ctx().fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font, theme::TEXT)
            .size()
            .x
    })
}

fn status_bar(ui: &mut egui::Ui, state: &mut AppState) {
    let spacing = ui.spacing().item_spacing.x;
    let source = state.source_label();
    let right_width = source
        .as_deref()
        .map_or(0.0, |label| small_text_width(ui, label) + spacing)
        + state.update_available.as_deref().map_or(0.0, |latest| {
            small_text_width(ui, &format!("Update available: {latest}")) + spacing
        });
    egui::Panel::bottom("status-bar")
        .exact_size(STATUS_BAR_HEIGHT)
        .frame(
            Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .inner_margin(Margin::symmetric(PANEL_MARGIN, 3)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(notice) = &state.notice {
                    // The right-hand group keeps its space; the notice is
                    // truncated to the rest and shows the full text on hover (A7).
                    let available = (ui.available_width() - right_width).max(64.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(available, ui.available_height()),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let text = RichText::new(&notice.text)
                                .small()
                                .color(theme::level_color(notice.level));
                            ui.add(Label::new(text).truncate());
                        },
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(latest) = &state.update_available {
                        // A readable, clickable update marker (C13).
                        ui.hyperlink_to(
                            RichText::new(format!("Update available: {latest}"))
                                .small()
                                .color(theme::WARNING),
                            config::RELEASES_URL,
                        );
                    }
                    if let Some(source) = &source {
                        ui.add(Label::new(theme::muted(source.as_str()).small()).selectable(false));
                    }
                });
            });
        });
}

/// Width the games panel may take without the top bar's controls colliding with
/// the search box (A14).
fn games_panel_max_width(window_width: f32) -> f32 {
    (window_width - TOP_BAR_RIGHT_WIDTH - f32::from(2 * PANEL_MARGIN))
        .clamp(LEFT_PANEL_MIN_WIDTH, LEFT_PANEL_MAX_WIDTH)
}

fn games_panel(
    ui: &mut egui::Ui,
    state: &mut AppState,
    scroll_to: Option<usize>,
    window_width: f32,
) {
    egui::Panel::left(LEFT_PANEL_ID)
        .resizable(true)
        .default_size(LEFT_PANEL_WIDTH)
        .min_size(LEFT_PANEL_MIN_WIDTH)
        .max_size(games_panel_max_width(window_width))
        .frame(theme::panel_frame())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let ctx = ui.ctx().clone();
                ui.label(theme::header("Games", &ctx));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(Label::new(theme::muted(state.count_text()).small()).selectable(false));
                });
            });
            ui.add_space(6.0);
            games_list(ui, state, scroll_to);
        });
}

fn games_list(ui: &mut egui::Ui, state: &mut AppState, scroll_to: Option<usize>) {
    if state.loading {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(16.0).color(theme::ACCENT));
            ui.add(Label::new(theme::muted(state::LOADING_TEXT)).wrap());
        });
        return;
    }

    if state.can_retry() {
        ui.add_space(6.0);
        if let Some(error) = &state.catalog_error {
            ui.add(Label::new(RichText::new(error).small().color(theme::NOTICE_ERROR)).wrap());
        }
        ui.add_space(8.0);
        if ui.button("Retry").clicked() {
            state.retry_catalog();
        }
        return;
    }

    if state.filtered.is_empty() {
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            let text = format!("{} “{}”", state::NO_MATCH_PREFIX, state.query.trim());
            ui.add(Label::new(theme::muted(text)).wrap());
            ui.add_space(4.0);
            if !state.query.is_empty() && ui.small_button("Clear search").clicked() {
                state.clear_query();
            }
        });
        return;
    }

    let row_height = ui.spacing().interact_size.y;
    let mut clicked = None;
    ScrollArea::vertical()
        .id_salt("games")
        .auto_shrink([false, false])
        .show_rows(ui, row_height, state.filtered.len(), |ui, range| {
            for position in range {
                let index = state.filtered[position];
                let name = state.game_name(index);
                theme::ensure_cjk(ui.ctx(), name);
                let selected = state.selected_game.as_deref() == state.game_id(index);
                // `min_size` grows the frame but keeps the text left-aligned
                // (C11); the full name stays one hover away when truncated.
                let response = ui.add(
                    Button::selectable(selected, name)
                        .truncate()
                        .min_size(Vec2::new(ui.available_width(), row_height)),
                );
                let response = response.on_hover_text(name);
                if scroll_to == Some(position) {
                    response.scroll_to_me(Some(Align::Center));
                }
                if response.clicked() {
                    clicked = Some(index);
                }
            }
        });
    if let Some(index) = clicked {
        state.select_game(index);
    }
}

fn running_section(ui: &mut egui::Ui, state: &mut AppState) {
    let row_height = ui.spacing().interact_size.y;
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.label(theme::header("Running", &ctx));
        if !state.rows.is_empty() {
            ui.add(
                Label::new(
                    RichText::new(format!("{} active", state.rows.len()))
                        .small()
                        .color(theme::SUCCESS),
                )
                .selectable(false),
            );
        }
    });
    ui.add_space(4.0);

    let table_height = row_height * RUNNING_ROWS + 24.0;
    let rows = state.rows.clone();
    let mut clicked = None;
    let mut stop = None;

    theme::panel_frame().show(ui, |ui| {
        // The scroll area takes all available height, so the card is pinned to
        // the table height and the tabs below stay visible (C20).
        ui.set_height(table_height);
        ScrollArea::vertical()
            .id_salt("running")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.add_space(6.0);
                    ui.add(Label::new(theme::muted(state::NOTHING_RUNNING)).wrap());
                    return;
                }
                let full = ui.available_width();
                let spacing = ui.spacing().item_spacing.x;
                let name_width = (full - TIME_COLUMN - STOP_COLUMN - 2.0 * spacing).max(80.0);
                let columns = |rect: Rect| {
                    let name = Rect::from_min_size(rect.min, Vec2::new(name_width, rect.height()));
                    let time = Rect::from_min_size(
                        egui::pos2(name.right() + spacing, rect.top()),
                        Vec2::new(TIME_COLUMN, rect.height()),
                    );
                    let stop = Rect::from_min_size(
                        egui::pos2(rect.right() - STOP_COLUMN, rect.top()),
                        Vec2::new(STOP_COLUMN, rect.height()),
                    );
                    (name, time, stop)
                };

                let (head, _) = ui.allocate_exact_size(Vec2::new(full, row_height), Sense::hover());
                let (name, time, _) = columns(head);
                cell(ui, name, |ui| {
                    ui.add(Label::new(theme::muted("Game").small()).selectable(false));
                });
                cell(ui, time, |ui| {
                    ui.add(Label::new(theme::muted("Running for").small()).selectable(false));
                });

                for (position, row) in rows.iter().enumerate() {
                    theme::ensure_cjk(ui.ctx(), &row.name);
                    let selected = state.selected_running.as_deref() == Some(row.game_id.as_str());
                    let (rect, row_response) =
                        ui.allocate_exact_size(Vec2::new(full, row_height), Sense::click());
                    // One highlight for the whole row: name, time and Stop share
                    // the same background instead of two accent chips (A11).
                    let fill = if selected {
                        theme::SELECTION
                    } else if position % 2 == 1 {
                        theme::STRIPE
                    } else {
                        theme::PANEL
                    };
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(3), fill);
                    let row_response = row_response.on_hover_cursor(CursorIcon::PointingHand);
                    // The bare row rect would be an unnamed `Role::Unknown`
                    // focus stop; screen readers hear the game name and the
                    // selection state instead (C3).
                    row_response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            row.name.clone(),
                        )
                    });
                    if row_response.clicked() {
                        clicked = Some(row.game_id.clone());
                    }
                    let (name, time, stop_button) = columns(rect);
                    let name = cell(ui, name, |ui| {
                        ui.add(
                            Label::new(RichText::new(row.name.as_str()))
                                .truncate()
                                .sense(Sense::click()),
                        )
                    });
                    if name.clicked() {
                        clicked = Some(row.game_id.clone());
                    }
                    // The time is a label, not a second button.
                    cell(ui, time, |ui| {
                        ui.add(
                            Label::new(RichText::new(format_elapsed(row.elapsed)).monospace())
                                .selectable(false),
                        );
                    });
                    let stop_response = cell(ui, stop_button, |ui| {
                        // Transparent fill so the row highlight runs under the
                        // button too; on the selected row the ordinary outline
                        // colour drops to 1.23:1, so use one that holds 3:1
                        // against every row fill (C3).
                        let stroke = if selected {
                            Stroke::new(1.0, theme::SELECTION_BORDER)
                        } else {
                            Stroke::new(1.0, theme::BORDER)
                        };
                        ui.add_sized(
                            Vec2::new(STOP_COLUMN, row_height),
                            Button::new("Stop")
                                .small()
                                .fill(Color32::TRANSPARENT)
                                .stroke(stroke),
                        )
                    });
                    if stop_response.clicked() {
                        stop = Some(row.game_id.clone());
                    }
                }
            });
    });

    if let Some(id) = &stop {
        state.stop_running(id);
        // A Stop click must not leave the stopped row selected.
        if clicked.as_deref() == Some(id.as_str()) {
            clicked = None;
        }
    }
    if let Some(id) = clicked {
        state.selected_running = Some(id);
    }
}

/// Runs `add` in a child UI pinned to `rect`, so a row can place fixed columns
/// without a `Grid` drawing one frame per cell (A11).
fn cell<R>(ui: &mut egui::Ui, rect: Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    add(&mut child)
}

fn lower_section(ui: &mut egui::Ui, state: &mut AppState, logs: &mut LogView) {
    ui.horizontal(|ui| {
        // Tabs replace the old toggle button (C25).
        if ui
            .add(Button::selectable(state.tab == Tab::Details, "Details"))
            .clicked()
        {
            state.tab = Tab::Details;
        }
        if ui
            .add(Button::selectable(state.tab == Tab::Log, "Log"))
            .clicked()
        {
            state.tab = Tab::Log;
        }
    });
    ui.add_space(4.0);
    match state.tab {
        Tab::Details => theme::panel_frame().show(ui, |ui| details_tab(ui, state)),
        Tab::Log => theme::panel_frame().show(ui, |ui| log_tab(ui, logs)),
    };
}

fn details_tab(ui: &mut egui::Ui, state: &AppState) {
    ui.set_min_size(ui.available_size());
    ScrollArea::vertical()
        .id_salt("details")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Read-only through a `&str` buffer: selectable, never editable.
            let width = ui.available_width();
            let mut text = state.details.as_str();
            ui.add(
                TextEdit::multiline(&mut text)
                    .font(TextStyle::Monospace)
                    .text_color(theme::TEXT)
                    .frame(Frame::NONE)
                    .desired_width(width)
                    .desired_rows(1),
            );
        });
}

fn log_tab(ui: &mut egui::Ui, logs: &mut LogView) {
    ui.set_min_size(ui.available_size());
    let mut text = logs.text();
    ScrollArea::vertical()
        .id_salt("log")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.add(
                TextEdit::multiline(&mut text)
                    .font(TextStyle::Monospace)
                    .text_color(theme::TEXT)
                    .frame(Frame::NONE)
                    .desired_width(width)
                    .desired_rows(1),
            );
        });
}

fn dialog(ctx: &egui::Context, state: &mut AppState) {
    if !state.no_valid_path_dialog {
        return;
    }
    let mut close = false;
    let response = Modal::new(Id::new("no-valid-path"))
        .backdrop_color(Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(
                RichText::new(state::NO_VALID_PATH_TITLE)
                    .font(theme::semibold(ctx))
                    .color(theme::ACCENT),
            );
            ui.add_space(6.0);
            ui.add(Label::new(state::NO_VALID_PATH_TEXT).wrap());
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("No").clicked() {
                    close = true;
                }
                if ui.button("Yes").clicked() {
                    ctx.open_url(OpenUrl::new_tab(AppState::issues_url()));
                    close = true;
                }
            });
        });
    // Esc and a click on the backdrop close the dialog too (C24).
    if close || response.should_close() {
        state.no_valid_path_dialog = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppDirs, Level};

    #[test]
    fn a_thread_spawn_failure_becomes_a_retryable_error() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        assert!(state.loading, "startup begins with the spinner");

        let message = spawn_failure(
            "game list download",
            &std::io::Error::other("thread limit reached"),
        );
        state.handle(StartupMsg::Catalog(Err(message)));

        assert!(!state.loading, "the spinner must stop (A5)");
        assert!(state.can_retry(), "the list offers Retry instead");
        let notice = state.notice.as_ref().expect("a failure notice");
        assert_eq!(notice.level, Level::Error);
        assert!(
            notice.text.contains("thread limit reached"),
            "{}",
            notice.text
        );
        assert!(!state.needs_repaint(), "no repaint loop keeps it spinning");
    }
}
