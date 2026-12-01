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
    self, Align, Color32, Id, Label, Layout, Modal, OpenUrl, RichText, TextEdit, Vec2,
};
use forger_core::cache;
use forger_core::config;
use forger_core::logging::{LogHandle, RING_CAPACITY};
use forger_core::net::HttpFetcher;
use forger_core::update;
use log::info;

use crate::state::{self, AppState, StartupMsg};
use crate::theme;

// These remain public for callers and state tests even though the rejected wide
// toolbar no longer renders them. Keep their compatibility surface reachable
// without carrying the old widgets forward.
#[allow(dead_code)]
fn retain_legacy_wide_api(ui: &mut egui::Ui, state: &mut AppState) {
    let _ = (
        state::NO_MATCH_PREFIX,
        state::NOTHING_RUNNING,
        state.auto_stop,
        state.tab,
        state::Tab::Log,
        theme::PRIMARY,
        theme::DANGER,
        theme::SELECTION_BORDER,
        theme::SUCCESS,
        theme::level_color(state::Level::Info),
        theme::header("", ui.ctx()),
        theme::muted(""),
        theme::panel_frame(),
    );
    state.set_auto_stop(state.auto_stop);
    let _ = (
        state.count_text(),
        state.can_stop(),
        state.start_disabled_reason(),
        state.stop_disabled_reason(),
        AppState::auto_stop_label(),
        state.source_label(),
    );
    let _ = theme::filled_button(ui, "", theme::PRIMARY, false, "");
}

#[cfg(test)]
pub const WINDOW_SIZE: Vec2 = Vec2::new(900.0, 600.0);
pub const MIN_WINDOW_SIZE: Vec2 = Vec2::new(320.0, 420.0);
/// Id of the search box; the keyboard handler focuses it by name (C19).
pub const SEARCH_ID: &str = "search-games";
/// Accessible name of the search box (A10).
pub const SEARCH_LABEL: &str = "Search games";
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
    prefs_changed_at: Option<Instant>,
}

impl ForgerApp {
    pub fn new(ctx: &egui::Context, state: AppState, logs: LogHandle) -> Self {
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        crate::ui::thumbnails::install(ctx, state.cache_dir().join("icons"));
        let (tx, rx) = mpsc::channel();
        if state.prefs.auto_update_check {
            spawn_version_check(ctx.clone(), tx.clone());
        }
        spawn_catalog(ctx.clone(), tx.clone(), state.cache_dir().to_path_buf());
        Self {
            icon_context: ctx.clone(),
            prefs_changed_at: None,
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
    crate::ui::draw(ui, state, logs, keys.scroll_to);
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
