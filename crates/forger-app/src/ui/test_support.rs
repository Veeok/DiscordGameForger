//! Shared fixtures and harnesses for the component tests.
//!
//! Every `ui` file's `#[cfg(test)] mod tests` drives a real egui pass through
//! `egui_kittest`; these helpers keep the sample catalog, the application state
//! and the harness construction in one place.

use eframe::egui;
use egui_kittest::Harness;
use forger_core::catalog::Catalog;
use forger_core::logging;

use crate::app::{self, LogView};
use crate::state::{AppDirs, AppState};

const SAMPLE: &[u8] = include_bytes!("../../../../tests/fixtures/detectable_sample.json");

/// The state a harness owns: the application state plus the log tail it mirrors.
pub(crate) struct App {
    pub state: AppState,
    pub logs: LogView,
}

impl App {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            logs: LogView::new(logging::init()),
        }
    }
}

/// The sample Discord catalog (real entries) every UI test searches.
pub(crate) fn sample_games() -> Catalog {
    Catalog::from_json(SAMPLE).expect("sample catalog parses")
}

/// An application state with [`sample_games`] loaded, absolute data folders and
/// no process supervisor.
pub(crate) fn catalog_state() -> AppState {
    let base = std::env::temp_dir().join(format!("dgf-ui-support-{}", std::process::id()));
    let mut state = AppState::new(
        AppDirs::new(base.join("games"), base.join("bin"), base.join("cache")),
        None,
        None,
    );
    state.set_catalog(sample_games());
    state
}

/// A harness of the whole native surface at `size`, with the sample catalog.
pub(crate) fn harness_with_catalog(size: egui::Vec2) -> Harness<'static, App> {
    harness_for(catalog_state(), size)
}

/// A harness of the whole native surface at `size`, driving `state`.
pub(crate) fn harness_for(state: AppState, size: egui::Vec2) -> Harness<'static, App> {
    let harness = Harness::builder().with_size(size).build_ui_state(
        |ui, app: &mut App| app::draw(ui, &mut app.state, &mut app.logs),
        App::new(state),
    );
    // The builder already ran one frame; the real theme applies from the next one.
    crate::theme::apply(&harness.ctx);
    harness
}

/// The island's Play/Stop button: `aria-label` is `Play {game}` or `Stop {game}`.
pub(crate) fn player_button(verb: &str) -> egui_kittest::kittest::By<'_> {
    egui_kittest::kittest::by()
        .role(egui::accesskit::Role::Button)
        .predicate(move |node| {
            node.label()
                .and_then(|label| label.strip_prefix(verb).map(|rest| rest.starts_with(' ')))
                .unwrap_or(false)
        })
}

/// A harness running a bare closure, for a test of one widget in isolation.
pub(crate) fn harness_ui(
    size: egui::Vec2,
    draw: impl FnMut(&mut egui::Ui) + 'static,
) -> Harness<'static> {
    let harness = Harness::builder().with_size(size).build_ui(draw);
    crate::theme::apply(&harness.ctx);
    harness
}
