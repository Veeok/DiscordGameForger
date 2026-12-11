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
            let status = contained(|| {
                let fetcher = HttpFetcher::new();
                update::check(&fetcher, config::VERSION_CHECK_URL, config::VERSION)
                    .map_err(|e| e.to_string())
            });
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
fn spawn_catalog(
    ctx: egui::Context,
    tx: Sender<StartupMsg>,
    cache_dir: std::path::PathBuf,
    refresh: bool,
) {
    let thread_tx = tx.clone();
    let thread_ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("catalog-load".into())
        .spawn(move || {
            info!("Loading Discord detectable games...");
            let loaded = contained(|| {
                let fetcher = HttpFetcher::new();
                let url = config::DISCORD_DETECTABLE_URL;
                if refresh {
                    cache::refresh_catalog(&fetcher, url, &cache_dir)
                } else {
                    cache::load_catalog(&fetcher, url, &cache_dir)
                }
                .map_err(|e| e.to_string())
            });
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

/// Installs the spoof stub (a 200 KB compare, sometimes a write and a virus scan)
/// on its own thread, so it never delays the first frame. Start installs it
/// itself if it is pressed first.
/// A worker's result, with a panic turned into an error: the list only leaves
/// "Checking" on a message, so a worker that panics must still send one.
fn contained<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let text = panic
            .downcast_ref::<&str>()
            .map(|text| (*text).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_owned());
        Err(format!("the worker stopped unexpectedly: {text}"))
    })
}

/// The window size to remember: not while maximized or minimized (a minimized
/// window reports no usable size).
fn remembered_size(viewport: &egui::ViewportInfo, size: Vec2) -> Option<[f32; 2]> {
    let normal = !viewport.maximized.unwrap_or(false) && !viewport.minimized.unwrap_or(false);
    (normal && size.x >= 1.0 && size.y >= 1.0).then_some([size.x, size.y])
}

fn spawn_stub_install(ctx: egui::Context, bin: std::path::PathBuf, tx: Sender<StartupMsg>) {
    let thread_tx = tx.clone();
    let spawned = std::thread::Builder::new()
        .name("stub-install".into())
        .spawn(move || {
            let result = contained(|| {
                forger_core::stub::ensure_stub(&bin, STUB_BYTES)
                    .map_err(|e| format!("{}: {e}", bin.display()))
            });
            let _ = thread_tx.send(StartupMsg::Stub(result));
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        let _ = tx.send(StartupMsg::Stub(Err(spawn_failure("stub install", &e))));
    }
}

impl ForgerApp {
    pub fn new(ctx: &egui::Context, state: AppState, logs: LogHandle) -> Self {
        crate::ui::thumbnails::install(ctx, state.cache_dir().join("icons"));
        let (tx, rx) = mpsc::channel();
        if let Some(bin) = state.stub_to_install() {
            spawn_stub_install(ctx.clone(), bin, tx.clone());
        }
        if state.prefs.auto_update_check {
            spawn_version_check(ctx.clone(), tx.clone());
        }
        spawn_catalog(
            ctx.clone(),
            tx.clone(),
            state.cache_dir().to_path_buf(),
            false,
        );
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
                true,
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
                    self.state.settings_not_saved();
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
        let size = Vec2::new(ui.available_width(), ui.available_height());
        if let Some(size) = ui.ctx().input(|i| remembered_size(i.viewport(), size)) {
            self.state.prefs.window_size = size;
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
/// What a close request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    Quit,
    /// "Stop running games?" first: closing stops every game showing on Discord.
    Ask,
}

pub fn close_decision(confirm: bool, running: usize) -> CloseDecision {
    if confirm && running > 0 {
        CloseDecision::Ask
    } else {
        CloseDecision::Quit
    }
}

/// Holds a close request (title bar X, Alt+F4) for the confirmation while games run.
fn intercept_close(ctx: &egui::Context, state: &mut AppState) {
    if state.quitting || !ctx.input(|input| input.viewport().close_requested()) {
        return;
    }
    if close_decision(state.prefs.confirm_close, state.rows.len()) == CloseDecision::Ask {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        state.close_confirm_open = true;
    }
}

pub fn draw(ui: &mut egui::Ui, state: &mut AppState, logs: &mut LogView) {
    intercept_close(ui.ctx(), state);
    let wide = crate::ui::is_wide_content(ui.available_width());
    let keys = handle_keys(ui.ctx(), state, wide);
    if keys.focus_search && !wide {
        focus_search(ui.ctx(), state);
    }
    crate::ui::draw(ui, state, logs, keys.scroll_to, keys.focus_search);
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

fn handle_keys(ctx: &egui::Context, state: &mut AppState, wide: bool) -> Keys {
    let mut keys = Keys::default();
    // A dialog owns the keyboard: Esc closes it through
    // `ModalResponse::should_close` (C24), so nothing is consumed here.
    if state.no_valid_path_dialog
        || state.settings_open
        || (state.running_open && !wide)
        || state.custom_goal_open
        || state.close_confirm_open
        || crate::ui::update_card_open(ctx)
        || egui::Popup::is_any_open(ctx)
    {
        return keys;
    }

    // `(e.key === '/' || ctrl+k) && !typing && loaded`: the shortcuts wait for the list.
    let loaded = !state.loading && state.catalog.is_some();
    if loaded
        && ctx.input_mut(|input| {
            input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
                || input.consume_key(egui::Modifiers::CTRL, egui::Key::K)
        })
    {
        keys.focus_search = true;
    }
    if loaded && !ctx.egui_wants_keyboard_input() && consume_unmodified(ctx, egui::Key::Slash) {
        keys.focus_search = true;
    }

    // Esc clears a non-empty search and keeps the caret in the box
    // (`if (e.key === 'Escape' && typing) { q.value = ''; renderList(); }`).
    // egui drops focus on any Escape before the frame runs, so "typing" is the
    // box having focus now or on the last frame.
    let search = Id::new(SEARCH_ID);
    let typing =
        ctx.memory(|memory| memory.has_focus(search) || memory.had_focus_last_frame(search));
    if typing
        && !state.query.is_empty()
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        state.clear_query();
        ctx.memory_mut(|memory| memory.request_focus(search));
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
pub(crate) fn focus_search(ctx: &egui::Context, state: &AppState) {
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
    fn close_decision_asks_only_with_running_games() {
        assert_eq!(close_decision(true, 0), CloseDecision::Quit);
        assert_eq!(close_decision(true, 2), CloseDecision::Ask);
        assert_eq!(
            close_decision(false, 2),
            CloseDecision::Quit,
            "the setting is off"
        );
    }

    /// One frame with a close request (the title bar X or Alt+F4).
    fn request_close(harness: &mut egui_kittest::Harness<'static, crate::ui::test_support::App>) {
        harness
            .input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        harness.step();
    }

    fn cancelled(harness: &egui_kittest::Harness<'static, crate::ui::test_support::App>) -> bool {
        harness.output().viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::CancelClose)
    }

    #[test]
    fn closing_with_a_running_game_asks_first() {
        let mut state = crate::ui::test_support::catalog_state();
        state.rows.push(forger_core::supervisor::Row {
            game_id: state.game_id(0).unwrap().to_owned(),
            name: state.game_name(0).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(5),
        });
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);
        request_close(&mut harness);
        assert!(cancelled(&harness), "the window stays open");
        harness.run_steps(2);
        assert!(harness.state().state.close_confirm_open);

        // Once confirmed, the next request goes through.
        harness.state_mut().state.close_confirm_open = false;
        harness.state_mut().state.quitting = true;
        request_close(&mut harness);
        assert!(!cancelled(&harness), "a confirmed close is not cancelled");
    }

    #[test]
    fn a_panicking_worker_reports_an_error() {
        // The list only leaves "Checking" on a message, so a worker that panics
        // must still send one.
        let result: Result<(), String> = contained(|| panic!("boom"));
        let error = result.unwrap_err();
        assert!(error.contains("boom"), "{error}");
        assert_eq!(contained(|| Ok::<_, String>(7)), Ok(7));
    }

    #[test]
    fn the_stub_install_wakes_the_window() {
        let ctx = egui::Context::default();
        let (woke, wakes) = mpsc::channel();
        ctx.set_request_repaint_callback(move |_| {
            let _ = woke.send(());
        });
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        spawn_stub_install(ctx.clone(), dir.path().join("bin"), tx);
        let msg = rx
            .recv_timeout(Duration::from_secs(20))
            .expect("the result");
        assert!(matches!(msg, StartupMsg::Stub(Ok(_))));
        assert!(
            wakes.recv_timeout(Duration::from_secs(5)).is_ok(),
            "an idle window must wake to read it"
        );
    }

    #[test]
    fn a_minimized_window_keeps_its_saved_size() {
        let mut viewport = egui::ViewportInfo::default();
        let size = Vec2::new(500.0, 700.0);
        assert_eq!(remembered_size(&viewport, size), Some([500.0, 700.0]));
        viewport.minimized = Some(true);
        assert_eq!(remembered_size(&viewport, size), None);
        viewport.minimized = Some(false);
        viewport.maximized = Some(true);
        assert_eq!(remembered_size(&viewport, size), None);
        assert_eq!(
            remembered_size(&egui::ViewportInfo::default(), Vec2::ZERO),
            None,
            "a zero-size frame is no size"
        );
    }

    #[test]
    fn closing_without_running_games_or_with_the_setting_off_quits() {
        let mut harness = crate::ui::test_support::harness_with_catalog(Vec2::new(400.0, 640.0));
        harness.run_steps(2);
        request_close(&mut harness);
        assert!(!cancelled(&harness));
        assert!(!harness.state().state.close_confirm_open);

        let mut state = crate::ui::test_support::catalog_state();
        state.prefs.confirm_close = false;
        state.rows.push(forger_core::supervisor::Row {
            game_id: state.game_id(0).unwrap().to_owned(),
            name: state.game_name(0).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(5),
        });
        let mut harness = crate::ui::test_support::harness_for(state, Vec2::new(400.0, 640.0));
        harness.run_steps(2);
        request_close(&mut harness);
        assert!(!cancelled(&harness));
        assert!(!harness.state().state.close_confirm_open);
    }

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
