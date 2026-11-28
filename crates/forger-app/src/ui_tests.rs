//! UI wiring tests: drive `app::draw` through egui_kittest without a window.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use forger_core::cache::{CatalogSource, LoadedCatalog};
use forger_core::catalog::Catalog;
use forger_core::logging;
use forger_core::supervisor::Supervisor;

use crate::app::{self, LogView};
use crate::state::{AppDirs, AppState, DETAILS_PLACEHOLDER, StartupMsg, Tab};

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
        .query_all_by_role(eframe::egui::accesskit::Role::TextInput)
        .next()
        .expect("search box")
}

fn catalog() -> Catalog {
    Catalog::from_json(SAMPLE).expect("sample catalog parses")
}

fn loaded_state() -> AppState {
    let mut state = AppState::new(AppDirs::default(), None, None);
    state.set_catalog(catalog());
    state
}

fn index_of(state: &AppState, name: &str) -> usize {
    (0..state.catalog.as_ref().unwrap().len())
        .find(|&i| state.game_name(i) == name)
        .unwrap_or_else(|| panic!("{name} is in the sample catalog"))
}

/// A state with a real supervisor and an installed stub inside `dir`.
fn runnable_state(dir: &std::path::Path) -> AppState {
    let bin = dir.join("bin");
    let stub = forger_core::stub::ensure_stub(&bin, app::STUB_BYTES).unwrap();
    let mut state = AppState::new(
        AppDirs::new(dir.join("games"), bin.clone(), dir.join("cache")),
        Some(stub),
        Some(Supervisor::new().unwrap()),
    );
    state.set_catalog(catalog());
    state
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dgf-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn remove_dir(dir: &std::path::Path) {
    // A just-killed stub's image can stay locked briefly (loader, antivirus scan).
    for _ in 0..40 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!dir.exists(), "temp dir left behind: {}", dir.display());
}

#[test]
fn the_loading_state_shows_a_spinner_and_disables_start() {
    let mut harness = harness(AppState::new(AppDirs::default(), None, None));
    harness.run_steps(3);
    assert!(harness.get_by_label("Start").accesskit_node().is_disabled());
    harness.get_by_label(crate::state::LOADING_TEXT);

    harness.state_mut().state.set_catalog(catalog());
    harness.run_steps(2);
    assert!(
        harness.get_by_label("Start").accesskit_node().is_disabled(),
        "no game is selected yet"
    );
    harness.state_mut().state.select_game(0);
    harness.run_steps(2);
    assert!(!harness.get_by_label("Start").accesskit_node().is_disabled());
    assert!(harness.query_by_label(crate::state::LOADING_TEXT).is_none());
}

#[test]
fn typing_in_search_filters_the_games_list() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    let all = harness.state().state.filtered.len();
    assert!(all > 100);

    search_box(&harness).focus();
    harness.run_steps(2);
    search_box(&harness).type_text("team fortress");
    harness.run_steps(2);

    let state = &harness.state().state;
    assert_eq!(state.query, "team fortress");
    assert!(!state.filtered.is_empty() && state.filtered.len() < all);
    harness.get_by_label("Team Fortress 2");
}

#[test]
fn clicking_a_game_shows_its_details() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    assert!(
        harness
            .query_all_by_value(DETAILS_PLACEHOLDER)
            .next()
            .is_some()
    );

    harness.state_mut().state.query = "team fortress 2".to_owned();
    harness.state_mut().state.apply_query();
    harness.run_steps(2);
    harness.get_by_label("Team Fortress 2").click();
    harness.run_steps(2);

    let state = &harness.state().state;
    assert_eq!(
        state.selected_game.as_deref(),
        state.game_id(index_of(state, "Team Fortress 2"))
    );
    assert!(state.details.starts_with("Executable paths:\n"));
    assert!(state.details.contains(" - >hl2.exe\n"));
    assert!(harness.query_by_value(DETAILS_PLACEHOLDER).is_none());
}

#[test]
fn a_hidden_selection_is_cleared_by_the_filter() {
    let mut state = loaded_state();
    let index = index_of(&state, "Rounds");
    state.select_game(index);
    let mut harness = harness(state);
    harness.run_steps(2);

    search_box(&harness).focus();
    harness.run_steps(2);
    search_box(&harness).type_text("dokapon");
    harness.run_steps(2);

    let state = &harness.state().state;
    assert_eq!(state.selected_game, None);
    assert_eq!(state.details, DETAILS_PLACEHOLDER);
}

#[test]
fn start_is_disabled_without_a_selection() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    assert!(harness.get_by_label("Start").accesskit_node().is_disabled());
    assert!(harness.get_by_label("Stop").accesskit_node().is_disabled());

    harness.state_mut().state.select_game(0);
    harness.run_steps(2);
    assert!(!harness.get_by_label("Start").accesskit_node().is_disabled());
}

#[test]
fn the_empty_state_explains_the_missing_match() {
    let mut state = loaded_state();
    state.query = "zzzz-no-match".to_owned();
    state.apply_query();
    let mut harness = harness(state);
    harness.run_steps(2);

    assert!(
        harness.query_by_label_contains("No games match").is_some(),
        "the empty state must name the query"
    );
    harness.get_by_label("Clear search").click();
    harness.run_steps(2);
    assert!(harness.state().state.query.is_empty());
    assert!(!harness.state().state.filtered.is_empty());
}

#[test]
fn a_failed_catalog_offers_a_retry_in_the_list() {
    let mut state = AppState::new(AppDirs::default(), None, None);
    state.handle(StartupMsg::Catalog(Err(
        "could not download the game catalog: could not fetch https://discord.com: HostNotFound"
            .to_owned(),
    )));
    let mut harness = harness(state);
    harness.run_steps(2);

    harness.get_by_label("Retry");
    assert!(
        harness
            .query_all_by_label_contains("could not download the game catalog")
            .next()
            .is_some(),
        "the reason is visible"
    );
    harness.get_by_label("Retry").click();
    harness.run_steps(2);
    assert!(harness.state().state.loading);
    assert!(harness.query_by_label("Retry").is_none());
}

#[test]
fn the_offline_source_is_reported_in_the_status_bar() {
    let mut state = AppState::new(AppDirs::default(), None, None);
    state.handle(StartupMsg::Catalog(Ok(LoadedCatalog {
        catalog: catalog(),
        source: CatalogSource::Offline {
            error: "host not found".to_owned(),
        },
        cache_age: Some(Duration::from_secs(5 * 60)),
    })));
    let mut harness = harness(state);
    harness.run_steps(2);

    harness
        .query_by_label_contains("Offline — showing the cached game list from 5 min ago")
        .expect("the offline notice needs a warning");
    harness
        .query_by_label_contains("Offline — using the cached list (5 min old)")
        .expect("the status bar names the cached list");
}

#[test]
fn escape_closes_the_no_valid_path_dialog() {
    let mut state = loaded_state();
    state.no_valid_path_dialog = true;
    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get_by_label(crate::state::NO_VALID_PATH_TITLE);

    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().state.no_valid_path_dialog);
}

#[test]
fn escape_clears_a_non_empty_search_before_closing_anything() {
    let mut state = loaded_state();
    state.query = "dokapon".to_owned();
    state.apply_query();
    let mut harness = harness(state);
    harness.run_steps(2);

    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(harness.state().state.query.is_empty());
    assert_eq!(
        harness.state().state.filtered.len(),
        harness.state().state.catalog.as_ref().unwrap().len()
    );
}

#[test]
fn ctrl_f_focuses_the_search_box() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(2);
    assert_eq!(
        harness.ctx.memory(|memory| memory.focused()),
        Some(egui::Id::new(app::SEARCH_ID))
    );
}

#[test]
fn the_search_box_is_labelled_by_the_games_header() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);

    // `Response::labelled_by` merges the header label into the text input's
    // accessible name (C42).
    assert_eq!(
        search_box(&harness).accesskit_node().label().as_deref(),
        Some("Games")
    );
}

#[test]
fn the_log_tab_shows_the_ring_buffer() {
    log::info!("ui-test log marker");
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    assert_eq!(harness.state().state.tab, Tab::Details);

    harness.get_by_label("Log").click();
    harness.run_steps(2);
    assert_eq!(harness.state().state.tab, Tab::Log);
    let text = harness.state_mut().logs.text().to_owned();
    assert!(text.contains("ui-test log marker"), "{text}");

    harness.get_by_label("Details").click();
    harness.run_steps(2);
    assert_eq!(harness.state().state.tab, Tab::Details);
}

#[test]
fn the_auto_stop_checkbox_updates_state() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    harness.get_by_label(&AppState::auto_stop_label()).click();
    harness.run_steps(2);
    assert!(harness.state().state.auto_stop);
}

#[test]
fn a_start_without_a_stub_reports_a_notice_instead_of_a_dialog() {
    // A bin folder that cannot be created: the retry inside Start must fail.
    let dir = temp_dir("no-stub");
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"not a folder").unwrap();
    let mut state = AppState::new(
        AppDirs::new(dir.join("games"), blocker.join("bin"), dir.join("cache")),
        None,
        Some(Supervisor::new().unwrap()),
    );
    state.set_catalog(catalog());
    state.select_game(index_of(&state, "Rounds"));

    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get_by_label("Start").click();
    harness.run_steps(2);

    let state = &harness.state().state;
    assert!(!state.no_valid_path_dialog, "no modal for a start failure");
    let notice = state.notice.as_ref().expect("a failure notice");
    assert_eq!(notice.level, crate::state::Level::Error);
    assert!(
        notice.text.contains("Cannot start Rounds"),
        "{}",
        notice.text
    );
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn start_and_stop_a_real_spoof() {
    let dir = temp_dir("start-stop");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Team Fortress 2"));

    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get_by_label("Start").click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.rows.len(),
        1,
        "notice: {:?}",
        harness.state().state.notice
    );
    harness.get_by_label("00:00:00");

    {
        // The toolbar and the row both offer Stop; the row one is last.
        let row_stop = harness
            .query_all_by_label("Stop")
            .last()
            .expect("a row stop button");
        row_stop.click();
    }
    harness.run_steps(2);
    assert!(harness.state().state.rows.is_empty());
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn the_selected_running_row_survives_an_earlier_exit() {
    let dir = temp_dir("row-selection");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Rounds"));
    state.start_selected(app::STUB_BYTES);
    state.select_game(index_of(&state, "Eraser"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 2, "notice: {:?}", state.notice);
    assert_eq!(state.rows[0].name, "Rounds");
    assert_eq!(state.rows[1].name, "Eraser");

    // Select the second row by its id, then kill the first stub externally.
    state.selected_running = Some(state.rows[1].game_id.clone());
    let first_pid = state.rows[0].pid.to_string();
    let killed = std::process::Command::new("taskkill")
        .args(["/PID", &first_pid, "/F"])
        .output()
        .expect("run taskkill");
    assert!(killed.status.success(), "{killed:?}");

    let deadline = Instant::now() + Duration::from_secs(10);
    while state.rows.len() > 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        state.tick(Instant::now() + Duration::from_secs(2));
    }
    assert_eq!(state.rows.len(), 1, "the killed stub must be reaped");
    assert_eq!(state.rows[0].name, "Eraser");
    assert_eq!(
        state.selected_running.as_deref(),
        Some(state.rows[0].game_id.as_str()),
        "the selection follows the id, not the row index"
    );

    // Stop must take the second, still-running spoof - not the exited first one.
    assert_ne!(
        state.rows[0].name, "Rounds",
        "the first spoof already exited"
    );
    assert_eq!(state.stop_selected().as_deref(), Some("Eraser"));
    assert!(state.rows.is_empty());
    assert!(
        state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("Stopped Eraser")),
        "notice: {:?}",
        state.notice
    );
    state.shutdown();
    remove_dir(&dir);
}

#[test]
fn down_and_enter_start_the_selected_game() {
    let dir = temp_dir("keyboard");
    let mut state = runnable_state(&dir);
    state.query = "eraser".to_owned();
    state.apply_query();
    assert_eq!(state.filtered.len(), 1);

    let mut harness = harness(state);
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert!(harness.state().state.selected_game.is_some());

    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.rows.len(),
        1,
        "notice: {:?}",
        harness.state().state.notice
    );
    assert_eq!(harness.state().state.rows[0].name, "Eraser");

    harness.key_press(Key::Delete);
    harness.run_steps(2);
    assert!(harness.state().state.rows.is_empty());
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}
