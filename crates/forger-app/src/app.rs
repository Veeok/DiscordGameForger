//! eframe application: background startup work and the window layout.
//!
//! Control positions come from the original `Form1.Designer.cs`, which was laid out
//! at 200% scaling; every coordinate here is the designer value halved.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Button, Color32, Frame, Id, Layout, Modal, OpenUrl, Pos2, Rect, RichText,
    ScrollArea, TextEdit, TextWrapMode, UiBuilder, Vec2,
};
use forger_core::catalog::Catalog;
use forger_core::config::{self, PRODUCT_NAME};
use forger_core::logging::{LogHandle, RING_CAPACITY};
use forger_core::net::{Fetcher, HttpFetcher};
use forger_core::supervisor::format_elapsed;
use forger_core::update;
use log::info;

use crate::state::{self, AppState, Dialog, StartupMsg};
use crate::theme;

pub const WINDOW_SIZE: Vec2 = Vec2::new(743.0, 480.0);
const ROW_HEIGHT: f32 = 16.0;

fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
}

/// Runs the version check and catalog download off the UI thread.
pub fn spawn_startup(ctx: egui::Context, tx: Sender<StartupMsg>) {
    let spawned = std::thread::Builder::new()
        .name("startup".into())
        .spawn(move || {
            let fetcher = HttpFetcher::new();
            info!("Checking version.");
            let version = update::check(&fetcher, config::VERSION_CHECK_URL, config::VERSION)
                .map_err(|e| e.to_string());
            let _ = tx.send(StartupMsg::Version(version));
            ctx.request_repaint();

            info!("Loading Discord detectable games...");
            let catalog = fetcher
                .get(config::DISCORD_DETECTABLE_URL)
                .map_err(|e| e.to_string())
                .and_then(|bytes| Catalog::from_json(&bytes).map_err(|e| e.to_string()));
            let _ = tx.send(StartupMsg::Catalog(catalog));
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        log::error!("Failed to start the loader thread: {e}");
    }
}

/// Log lines mirrored from the core ring buffer for the log panel.
pub struct LogView {
    handle: LogHandle,
    seq: u64,
    lines: VecDeque<String>,
}

impl LogView {
    pub fn new(handle: LogHandle) -> Self {
        Self {
            handle,
            seq: 0,
            lines: VecDeque::new(),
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
}

pub struct ForgerApp {
    state: AppState,
    logs: LogView,
    rx: Receiver<StartupMsg>,
}

impl ForgerApp {
    pub fn new(ctx: &egui::Context, state: AppState, logs: LogHandle) -> Self {
        let (tx, rx) = mpsc::channel();
        spawn_startup(ctx.clone(), tx);
        Self {
            state,
            logs: LogView::new(logs),
            rx,
        }
    }
}

impl eframe::App for ForgerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.state.handle(msg);
        }
        self.state.tick(Instant::now());
        if self.state.has_running() {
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

/// Draws the whole window. Separate from `ForgerApp` so UI tests can drive it.
pub fn draw(ui: &mut egui::Ui, state: &mut AppState, logs: &mut LogView) {
    logs.refresh();
    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::BACKGROUND))
        .show(ui, |ui| {
            top_bar(ui, state);
            games_list(ui, state);
            running_list(ui, state);
            accent_label(ui, at(174.5, 249.5, 100.0, 16.0), "Details");
            if state.log_shown {
                log_box(ui, logs);
            } else {
                details_box(ui, state);
            }
        });
    dialog(ui.ctx(), state);
}

fn accent_label(ui: &mut egui::Ui, rect: Rect, text: &str) {
    let text = RichText::new(text)
        .font(theme::semibold(ui.ctx()))
        .color(theme::ACCENT);
    label_at(ui, rect, egui::Label::new(text));
}

/// Places a label at the rect's top-left corner (`Ui::put` would center it).
fn label_at(ui: &mut egui::Ui, rect: Rect, label: egui::Label) -> egui::Response {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| ui.add(label))
        .inner
}

fn colored_button(ui: &mut egui::Ui, rect: Rect, text: &str, fill: Color32, enabled: bool) -> bool {
    let button = Button::new(RichText::new(text).color(Color32::WHITE))
        .fill(fill)
        .corner_radius(0);
    ui.add_enabled_ui(enabled, |ui| ui.put(rect, button))
        .inner
        .clicked()
}

fn top_bar(ui: &mut egui::Ui, state: &mut AppState) {
    let search = TextEdit::singleline(&mut state.query)
        .hint_text("Search...")
        .background_color(theme::INPUT);
    if ui.put(at(11.0, 13.0, 157.0, 20.0), search).changed() {
        state.apply_query();
    }

    accent_label(ui, at(174.5, 16.0, 120.0, 16.0), "Running Games");

    let mut auto_stop = state.auto_stop;
    if ui
        .put(
            at(307.5, 13.0, 155.5, 24.5),
            egui::Checkbox::new(&mut auto_stop, "Auto Stop after 20min"),
        )
        .changed()
    {
        state.set_auto_stop(auto_stop);
    }

    let version = format!("v{}", config::VERSION);
    match &state.update_available {
        Some(latest) => {
            let text = RichText::new(format!("{version} (update)"))
                .font(theme::semibold(ui.ctx()))
                .color(theme::UPDATE);
            label_at(ui, at(469.0, 17.0, 42.0, 16.0), egui::Label::new(text))
                .on_hover_text(format!("{PRODUCT_NAME} {latest} is available."));
        }
        None => accent_label(ui, at(469.0, 17.0, 42.0, 16.0), &version),
    }

    if colored_button(
        ui,
        at(511.5, 13.0, 69.5, 24.5),
        "Toggle Log",
        theme::TOGGLE_LOG,
        true,
    ) {
        state.log_shown = !state.log_shown;
    }
    if colored_button(
        ui,
        at(587.0, 13.0, 69.5, 24.5),
        "Start",
        theme::START,
        state.can_start(),
    ) {
        state.start_selected();
    }
    if colored_button(ui, at(662.0, 13.0, 69.5, 24.5), "Stop", theme::STOP, true) {
        state.stop_selected();
    }
}

fn panel(ui: &mut egui::Ui, rect: Rect, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.painter().rect_filled(rect, 0.0, theme::PANEL);
    // Small inset like the original list and rich-text boxes.
    let inner = rect.shrink2(Vec2::new(3.0, 2.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.set_clip_rect(inner);
        add_contents(ui);
    });
}

fn games_list(ui: &mut egui::Ui, state: &mut AppState) {
    panel(ui, at(11.0, 47.0, 158.0, 417.0), |ui| {
        if state.loading {
            for line in state::LOADING_LINES {
                ui.label(line);
            }
            return;
        }
        let mut clicked = None;
        ScrollArea::vertical()
            .id_salt("games")
            .auto_shrink(false)
            .show_rows(ui, ROW_HEIGHT, state.filtered.len(), |ui, range| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    for row in range {
                        let index = state.filtered[row];
                        let selected = state.selected_game == Some(index);
                        let button = Button::selectable(selected, state.game_name(index))
                            .min_size(Vec2::new(0.0, ROW_HEIGHT));
                        if ui.add(button).clicked() {
                            clicked = Some(index);
                        }
                    }
                });
            });
        if let Some(index) = clicked {
            state.select_game(index);
        }
    });
}

fn running_list(ui: &mut egui::Ui, state: &mut AppState) {
    let mut clicked = None;
    for (column, rect) in [
        (0, at(174.5, 47.0, 482.0, 192.0)),
        (1, at(662.0, 47.0, 69.5, 192.0)),
    ] {
        panel(ui, rect, |ui| {
            ScrollArea::vertical()
                .id_salt(("running", column))
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                        for (i, row) in state.rows.iter().enumerate() {
                            let text = if column == 0 {
                                row.name.clone()
                            } else {
                                format_elapsed(row.elapsed)
                            };
                            let button = Button::selectable(state.selected_row == Some(i), text)
                                .min_size(Vec2::new(0.0, ROW_HEIGHT));
                            if ui.add(button).clicked() {
                                clicked = Some(i);
                            }
                        }
                    });
                });
        });
    }
    if clicked.is_some() {
        state.selected_row = clicked;
    }
}

fn details_box(ui: &mut egui::Ui, state: &AppState) {
    panel(ui, at(174.5, 277.5, 557.0, 186.5), |ui| {
        ScrollArea::vertical()
            .id_salt("details")
            .auto_shrink(false)
            .show(ui, |ui| {
                let mut text = state.details.as_str();
                ui.add(
                    TextEdit::multiline(&mut text)
                        .font(egui::TextStyle::Monospace)
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY),
                );
            });
    });
}

fn log_box(ui: &mut egui::Ui, logs: &LogView) {
    panel(ui, at(174.5, 277.5, 557.0, 186.5), |ui| {
        ScrollArea::vertical()
            .id_salt("log")
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, ROW_HEIGHT, logs.lines.len(), |ui, range| {
                for i in range {
                    ui.label(RichText::new(&logs.lines[i]).monospace());
                }
            });
    });
}

fn dialog(ctx: &egui::Context, state: &mut AppState) {
    let Some(dialog) = state.dialog.clone() else {
        return;
    };
    Modal::new(Id::new("dialog")).show(ctx, |ui| {
        ui.set_max_width(320.0);
        match dialog {
            Dialog::Message(text) => {
                ui.label(text);
                ui.add_space(8.0);
                if ui.button("OK").clicked() {
                    state.dialog = None;
                }
            }
            Dialog::NoValidPath => {
                ui.label(RichText::new(state::NO_VALID_PATH_TITLE).strong());
                ui.label(state::NO_VALID_PATH_TEXT);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Yes").clicked() {
                        ctx.open_url(OpenUrl::new_tab(AppState::issues_url()));
                        state.dialog = None;
                    }
                    if ui.button("No").clicked() {
                        state.dialog = None;
                    }
                });
            }
        }
    });
}
