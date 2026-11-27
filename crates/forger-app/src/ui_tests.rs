//! UI wiring tests: drive `app::draw` through egui_kittest without a window.

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use forger_core::catalog::Catalog;
use forger_core::logging;
use forger_core::supervisor::Supervisor;

use crate::app::{self, LogView};
use crate::state::{AppState, DETAILS_PLACEHOLDER, Dialog, LOADING_LINES};

const SAMPLE: &[u8] = include_bytes!("../../../tests/fixtures/detectable_sample.json");

struct Ui {
    state: AppState,
    logs: LogView,
}

fn harness(state: AppState) -> Harness<'static, Ui> {
    let ui = Ui {
        state,
        logs: LogView::new(logging::init()),
    };
    let harness = Harness::builder()
        .with_size(app::WINDOW_SIZE)
        .build_ui_state(
            |ui, s: &mut Ui| app::draw(ui, &mut s.state, &mut s.logs),
            ui,
        );
    // The builder already ran one frame; the real theme applies from the next one.
    crate::theme::apply(&harness.ctx);
    harness
}

/// The search box is the first text input; egui exposes hint text as a placeholder, not a label.
fn search_box<'a>(harness: &'a Harness<'_, Ui>) -> Node<'a> {
    harness
        .query_all_by_role(Role::TextInput)
        .next()
        .expect("search box")
}

fn loaded_state() -> AppState {
    let mut state = AppState::new(std::env::temp_dir(), None, None);
    state.set_catalog(Catalog::from_json(SAMPLE).expect("sample catalog parses"));
    state
}

#[test]
fn start_is_disabled_until_the_catalog_loads() {
    let mut harness = harness(AppState::new(std::env::temp_dir(), None, None));
    harness.run();
    assert!(harness.get_by_label("Start").accesskit_node().is_disabled());
    for line in LOADING_LINES {
        harness.get_by_label(line);
    }

    harness
        .state_mut()
        .state
        .set_catalog(Catalog::from_json(SAMPLE).unwrap());
    harness.run();
    assert!(!harness.get_by_label("Start").accesskit_node().is_disabled());
    assert!(harness.query_by_label(LOADING_LINES[0]).is_none());
}

#[test]
fn typing_in_search_filters_the_games_list() {
    let mut harness = harness(loaded_state());
    harness.run();
    let all = harness.state().state.filtered.len();
    assert!(all > 100);

    search_box(&harness).focus();
    harness.run();
    search_box(&harness).type_text("team fortress");
    harness.run();

    let state = &harness.state().state;
    assert_eq!(state.query, "team fortress");
    assert!(!state.filtered.is_empty() && state.filtered.len() < all);
    assert!(
        state
            .filtered
            .iter()
            .all(|&i| state.game_name(i).to_lowercase().contains("team fortress"))
    );
    harness.get_by_label("Team Fortress 2");
}

#[test]
fn clicking_a_game_shows_its_details() {
    let mut harness = harness(loaded_state());
    harness.run();
    assert!(
        harness
            .query_all_by_value(DETAILS_PLACEHOLDER)
            .next()
            .is_some()
    );

    search_box(&harness).focus();
    search_box(&harness).type_text("team fortress 2");
    harness.run();
    harness.get_by_label("Team Fortress 2").click();
    harness.run();

    let state = &harness.state().state;
    let selected = state.selected_game.expect("a game is selected");
    assert_eq!(state.game_name(selected), "Team Fortress 2");
    assert!(state.details.starts_with("Executable paths:\n"));
    assert!(state.details.contains(" - >hl2.exe\n"));
}

#[test]
fn toggle_log_swaps_details_for_the_log() {
    let mut harness = harness(loaded_state());
    harness.run();
    assert!(!harness.state().state.log_shown);
    log::info!("ui-test log marker");

    harness.get_by_label("Toggle Log").click();
    harness.run();
    assert!(harness.state().state.log_shown);
    assert!(harness.query_by_value(DETAILS_PLACEHOLDER).is_none());
    assert!(
        harness
            .query_by_label_contains("ui-test log marker")
            .is_some()
    );

    harness.get_by_label("Toggle Log").click();
    harness.run();
    assert!(!harness.state().state.log_shown);
}

#[test]
fn auto_stop_checkbox_updates_state() {
    let mut harness = harness(loaded_state());
    harness.run();
    harness.get_by_label("Auto Stop after 20min").click();
    harness.run();
    assert!(harness.state().state.auto_stop);
}

#[test]
fn start_without_a_stub_reports_an_error_instead_of_panicking() {
    let mut state = loaded_state();
    let index = (0..state.catalog.as_ref().unwrap().len())
        .find(|&i| state.game_name(i) == "Team Fortress 2")
        .unwrap();
    state.select_game(index);
    // No supervisor and no stub: Start must surface a dialog, not crash.
    let mut harness = harness(state);
    harness.run();
    harness.get_by_label("Start").click();
    harness.run();
    assert!(matches!(
        harness.state().state.dialog,
        Some(Dialog::Message(_))
    ));
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.state().state.dialog.is_none());
}

#[test]
fn start_and_stop_a_real_spoof() {
    let games = tempfile_dir();
    let bin = games.join("bin");
    let stub = forger_core::stub::ensure_stub(&bin, crate::STUB_BYTES).unwrap();
    let mut state = AppState::new(
        games.join("games"),
        Some(stub),
        Some(Supervisor::new().unwrap()),
    );
    state.set_catalog(Catalog::from_json(SAMPLE).unwrap());
    let index = (0..state.catalog.as_ref().unwrap().len())
        .find(|&i| state.game_name(i) == "Team Fortress 2")
        .unwrap();
    state.select_game(index);

    let mut harness = harness(state);
    harness.run();
    harness.get_by_label("Start").click();
    harness.run();
    assert_eq!(
        harness.state().state.rows.len(),
        1,
        "dialog: {:?}",
        harness.state().state.dialog
    );
    harness.get_by_label("00:00:00");

    harness.get_by_label("Stop").click();
    harness.run();
    assert!(harness.state().state.rows.is_empty());
    harness.state_mut().state.shutdown();
    // A just-killed stub's image can stay locked briefly (loader, antivirus scan).
    for _ in 0..20 {
        if std::fs::remove_dir_all(&games).is_ok() || !games.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!games.exists(), "temp dir left behind: {}", games.display());
}

fn tempfile_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dgf-ui-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
