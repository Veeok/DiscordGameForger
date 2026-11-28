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
    self, Align, Button, Color32, Frame, Grid, Id, Label, Layout, Margin, Modal, OpenUrl, RichText,
    ScrollArea, Stroke, SystemTheme, TextEdit, TextStyle, Vec2, ViewportCommand,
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

pub const WINDOW_SIZE: Vec2 = Vec2::new(900.0, 600.0);
pub const MIN_WINDOW_SIZE: Vec2 = Vec2::new(743.0, 480.0);
/// Id of the search box; the keyboard handler focuses it by name (C19).
pub const SEARCH_ID: &str = "search-games";
/// Id of the "Games" header label; the search box is labelled by it (C42).
const HEADER_ID: &str = "games-header";
const LEFT_PANEL_ID: &str = "games-panel";
const LEFT_PANEL_WIDTH: f32 = 260.0;
const LEFT_PANEL_MIN_WIDTH: f32 = 200.0;
const LEFT_PANEL_MAX_WIDTH: f32 = 420.0;
const TOP_BAR_HEIGHT: f32 = 36.0;
const STATUS_BAR_HEIGHT: f32 = 24.0;
const SEARCH_HEIGHT: f32 = 24.0;
const RUNNING_ROWS: f32 = 5.0;
const STOP_COLUMN: f32 = 64.0;
const TIME_COLUMN: f32 = 96.0;
const PANEL_MARGIN: i8 = 8;

/// The spoof stub built by `build.rs` from the `forger-stub` crate.
pub const STUB_BYTES: &[u8] = include_bytes!(env!("DGF_STUB_PATH"));

/// Runs the version check and the catalog load on separate threads (C06).
pub fn spawn_version_check(ctx: egui::Context, tx: Sender<StartupMsg>) {
    let spawned = std::thread::Builder::new()
        .name("version-check".into())
        .spawn(move || {
            info!("Checking version.");
            let fetcher = HttpFetcher::new();
            let status = update::check(&fetcher, config::VERSION_CHECK_URL, config::VERSION)
                .map_err(|e| e.to_string());
            let _ = tx.send(StartupMsg::Version(status));
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        log::error!("Failed to start the version check thread: {e}");
    }
}

/// Loads the catalog through the on-disk cache (C03).
pub fn spawn_catalog(ctx: egui::Context, tx: Sender<StartupMsg>, cache_dir: std::path::PathBuf) {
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
            let _ = tx.send(StartupMsg::Catalog(loaded));
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        log::error!("Failed to start the catalog thread: {e}");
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
    state: AppState,
    logs: LogView,
    rx: Receiver<StartupMsg>,
    tx: Sender<StartupMsg>,
    themed: bool,
}

impl ForgerApp {
    pub fn new(ctx: &egui::Context, state: AppState, logs: LogHandle) -> Self {
        let (tx, rx) = mpsc::channel();
        spawn_version_check(ctx.clone(), tx.clone());
        spawn_catalog(ctx.clone(), tx.clone(), state.cache_dir().to_path_buf());
        Self {
            state,
            logs: LogView::new(logs),
            rx,
            tx,
            themed: false,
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
        if !self.themed {
            // Dark title bar and system dialogs (C52).
            ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::Dark));
            self.themed = true;
        }
        // Timers and notice expiry need periodic frames.
        if self.state.has_running() || self.state.notice.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        draw(ui, &mut self.state, &mut self.logs);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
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

    top_bar(ui, state);
    status_bar(ui, state);
    games_panel(ui, state, keys.scroll_to);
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

fn handle_keys(ctx: &egui::Context, state: &mut AppState) -> Keys {
    let mut keys = Keys::default();
    // A dialog owns the keyboard: Esc closes it through
    // `ModalResponse::should_close` (C24), so nothing is consumed here.
    if state.no_valid_path_dialog {
        return keys;
    }

    if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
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

    let search_focused = ctx.memory(|memory| memory.focused() == Some(Id::new(SEARCH_ID)));
    if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
        keys.scroll_to = state.move_selection(1);
    } else if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
        keys.scroll_to = state.move_selection(-1);
    }

    if state.can_start()
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        state.start_selected(STUB_BYTES);
    }

    // Delete edits the search text, so it only stops a spoof when the search
    // box does not have focus.
    if !search_focused
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
    {
        state.stop_selected();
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
    let search_width = games_panel_width(ui.ctx()) - f32::from(2 * PANEL_MARGIN);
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
                    if theme::filled_button(ui, "Stop", theme::DANGER, state.can_stop()).clicked() {
                        state.stop_selected();
                    }
                    if theme::filled_button(ui, "Start", theme::PRIMARY, state.can_start())
                        .clicked()
                    {
                        state.start_selected(STUB_BYTES);
                    }
                    ui.add(
                        Label::new(theme::muted(format!("v{}", config::VERSION))).selectable(false),
                    );
                    let mut auto_stop = state.auto_stop;
                    if ui
                        .add(egui::Checkbox::new(
                            &mut auto_stop,
                            AppState::auto_stop_label(),
                        ))
                        .changed()
                    {
                        state.set_auto_stop(auto_stop);
                    }
                });
            });
        });
}

fn search_box(ui: &mut egui::Ui, state: &mut AppState) {
    let search = TextEdit::singleline(&mut state.query)
        .id(Id::new(SEARCH_ID))
        .hint_text("Search games  (Ctrl+F)")
        .background_color(theme::INPUT)
        .margin(Margin::symmetric(8, 4))
        .desired_width(f32::INFINITY);
    let mut response = ui.add_sized(Vec2::new(ui.available_width(), SEARCH_HEIGHT), search);
    if let Some(header) = header_label_id(ui.ctx()) {
        response = response.labelled_by(header);
    }
    if response.changed() {
        state.apply_query();
    }
}

fn header_label_id(ctx: &egui::Context) -> Option<Id> {
    ctx.data_mut(|data| data.get_persisted::<Id>(Id::new(HEADER_ID)))
}

fn status_bar(ui: &mut egui::Ui, state: &mut AppState) {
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
                    let text = RichText::new(&notice.text)
                        .small()
                        .color(theme::level_color(notice.level));
                    ui.add(Label::new(text).truncate());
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
                    if let Some(source) = state.source_label() {
                        ui.add(Label::new(theme::muted(source).small()).selectable(false));
                    }
                });
            });
        });
}

fn games_panel(ui: &mut egui::Ui, state: &mut AppState, scroll_to: Option<usize>) {
    egui::Panel::left(LEFT_PANEL_ID)
        .resizable(true)
        .default_size(LEFT_PANEL_WIDTH)
        .min_size(LEFT_PANEL_MIN_WIDTH)
        .max_size(LEFT_PANEL_MAX_WIDTH)
        .frame(theme::panel_frame())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let ctx = ui.ctx().clone();
                let header = ui.label(theme::header("Games", &ctx));
                ctx.data_mut(|data| data.insert_persisted(Id::new(HEADER_ID), header.id));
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
                let name_width = (full - TIME_COLUMN - STOP_COLUMN - 24.0).max(80.0);
                Grid::new("running-grid")
                    .num_columns(3)
                    .striped(true)
                    .spacing(Vec2::new(8.0, 2.0))
                    .show(ui, |ui| {
                        ui.label(theme::muted("Game").small());
                        ui.label(theme::muted("Running for").small());
                        ui.allocate_space(Vec2::new(STOP_COLUMN, row_height));
                        ui.end_row();

                        for row in &rows {
                            theme::ensure_cjk(ui.ctx(), &row.name);
                            let selected =
                                state.selected_running.as_deref() == Some(row.game_id.as_str());
                            // A `top_down` cell keeps the grown button's text
                            // left-aligned; a `left_to_right` cell centers it.
                            let name = ui
                                .with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.add(
                                        Button::selectable(selected, row.name.as_str())
                                            .truncate()
                                            .min_size(Vec2::new(name_width, row_height)),
                                    )
                                })
                                .inner;
                            let name = name.on_hover_text(&row.name);
                            if name.clicked() {
                                clicked = Some(row.game_id.clone());
                            }
                            let time = ui
                                .with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.add(
                                        Button::selectable(
                                            selected,
                                            RichText::new(format_elapsed(row.elapsed)).monospace(),
                                        )
                                        .min_size(Vec2::new(TIME_COLUMN, row_height)),
                                    )
                                })
                                .inner;
                            if time.clicked() {
                                clicked = Some(row.game_id.clone());
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(STOP_COLUMN, row_height),
                                    Button::new("Stop").small(),
                                )
                                .clicked()
                            {
                                stop = Some(row.game_id.clone());
                            }
                            ui.end_row();
                        }
                    });
            });
    });

    if let Some(id) = clicked {
        state.selected_running = Some(id);
    }
    if let Some(id) = &stop {
        state.stop_running(id);
    }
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
