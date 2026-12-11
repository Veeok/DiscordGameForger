//! UI wiring tests: drive `app::draw` through egui_kittest without a window.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::accesskit::{Role, Toggled};
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use forger_core::cache::{CatalogSource, LoadedCatalog};
use forger_core::catalog::Catalog;
use forger_core::supervisor::Supervisor;

use crate::app;
use crate::state::{AppDirs, AppState, StartupMsg};
use crate::ui::test_support::{self, App as Ui};

#[test]
fn portrait_island_only_exists_after_selection() {
    let mut h = harness_sized(loaded_state(), egui::vec2(400.0, 640.0));
    h.run_steps(3);
    assert!(h.query(test_support::player_button("Play")).is_none());
    h.state_mut().state.select_game(0);
    h.run_steps(3);
    h.get(test_support::player_button("Play"));
    h.get_by_label("Ready to play");
}

#[test]
fn portrait_play_stop_controls_real_process_and_rail_visibility() {
    let dir = temp_dir("portrait-play");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Team Fortress 2"));
    let mut h = harness_sized(state, egui::vec2(400.0, 640.0));
    h.run_steps(3);
    assert!(h.query_by_label("Expand running games").is_none());
    h.get(test_support::player_button("Play")).click();
    h.run_steps(3);
    assert_eq!(h.state().state.rows.len(), 1);
    h.get_by_label("Expand running games, 1 running");
    h.get(test_support::player_button("Stop")).click();
    // The icon waits out the row's 180 ms leave, then the strip leaves over 200 ms.
    h.run_steps(6);
    assert!(h.state().state.rows.is_empty());
    assert!(h.query_by_label("Expand running games").is_none());
    h.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn portrait_settings_change_theme_and_persist_switches() {
    let mut h = harness_sized(loaded_state(), egui::vec2(400.0, 640.0));
    h.run_steps(3);
    h.get_by_label("Settings").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Switch, "Reduce motion")
        .click();
    h.get_by_label("Dark").click();
    h.run_steps(3);
    let prefs = &h.state().state.prefs;
    assert!(prefs.reduce_motion);
    assert_eq!(prefs.theme, crate::prefs::Appearance::Dark);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    prefs.save(&path).unwrap();
    assert_eq!(crate::prefs::Prefs::load(&path), *prefs);
    assert_eq!(prefs.motion_seconds(0.24, false), 0.0);
}

#[test]
fn portrait_goal_picker_sets_a_preset() {
    let mut state = loaded_state();
    state.select_game(0);
    let mut h = harness_sized(state, egui::vec2(400.0, 640.0));
    h.run_steps(3);
    h.get_by_label("Set session goal").click();
    h.run_steps(3);
    h.get_by_label("15 min").click();
    h.run_steps(3);
    assert_eq!(h.state().state.selected_goal(), Some(15));
    assert!(!egui::Popup::is_any_open(&h.ctx));
}

#[test]
fn portrait_island_count_opens_running_without_changing_selection() {
    let mut state = loaded_state();
    state.select_game(0);
    for index in 0..2 {
        state.rows.push(forger_core::supervisor::Row {
            game_id: state.game_id(index).unwrap().into(),
            name: state.game_name(index).into(),
            pid: 0,
            elapsed: Duration::from_secs(30),
        });
    }
    let selection = state.selected_game.clone();
    let second_id = state.rows[1].game_id.clone();
    let second_name = state.rows[1].name.clone();
    let mut h = harness_sized(state, egui::vec2(400.0, 640.0));
    h.run_steps(3);
    h.get_by_label(&format!("Show {second_name}")).click();
    h.run_steps(3);
    assert_eq!(
        h.state().state.selected_game.as_deref(),
        Some(second_id.as_str())
    );
    h.state_mut().state.selected_game = selection.clone();
    h.run_steps(2);
    h.get_by_label("2 running").click();
    h.run_steps(3);
    assert!(h.state().state.running_open);
    assert_eq!(h.state().state.selected_game, selection);
    let name = h.state().state.rows[0].name.clone();
    // The drawer row's Stop and the island's, both named for the game.
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, &format!("Stop {name}"))
            .count(),
        2
    );
    let row = h
        .query_all_by_role_and_label(Role::Button, &name)
        .find(|node| node.rect().height() == 64.0)
        .expect("the drawer has a full-height selectable row");
    assert!(
        row.rect().width() > 200.0,
        "the complete row, not a name pill, is selectable"
    );
}

#[test]
fn portrait_settings_and_running_drawer_close_with_escape() {
    let mut h = harness_sized(loaded_state(), egui::vec2(400.0, 640.0));
    h.run_steps(3);
    h.get_by_label("Settings").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Switch, "Reduce motion");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!h.state().state.settings_open);
    h.state_mut().state.running_open = true;
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!h.state().state.running_open);
}

#[test]
fn per_game_goal_stops_a_real_process_at_injected_time() {
    let dir = temp_dir("native-goal");
    let mut state = runnable_state(&dir);
    let index = index_of(&state, "Team Fortress 2");
    state.select_game(index);
    state.set_selected_goal(Some(1));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1);
    let now = Instant::now();
    state.tick(now + Duration::from_secs(59));
    assert_eq!(state.rows.len(), 1);
    state.tick(now + Duration::from_secs(61));
    assert!(state.rows.is_empty());
    assert!(
        state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("reached its goal and was stopped")
    );
    state.shutdown();
    remove_dir(&dir);
}

#[test]
fn goals_are_per_game_validated_and_removable() {
    let mut state = loaded_state();
    state.select_game(0);
    state.set_selected_goal(Some(10080));
    assert_eq!(state.selected_goal(), Some(10080));
    state.set_selected_goal(Some(10081));
    assert_eq!(state.selected_goal(), Some(10080));
    state.select_game(1);
    assert_eq!(state.selected_goal(), None);
    state.set_selected_goal(Some(15));
    state.set_selected_goal(None);
    assert_eq!(state.selected_goal(), None);
    state.select_game(0);
    assert_eq!(state.selected_goal(), Some(10080));
}

fn harness_sized(state: AppState, size: egui::Vec2) -> Harness<'static, Ui> {
    test_support::harness_for(state, size)
}

fn harness(state: AppState) -> Harness<'static, Ui> {
    harness_sized(state, app::WINDOW_SIZE)
}

/// The search box is the first text input; egui exposes hint text as a placeholder, not a label.
fn search_box<'a>(harness: &'a Harness<'_, Ui>) -> Node<'a> {
    harness
        .query_all_by_role(eframe::egui::accesskit::Role::TextInput)
        .next()
        .expect("search box")
}

fn catalog() -> Catalog {
    test_support::sample_games()
}

fn loaded_state() -> AppState {
    test_support::catalog_state()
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
    let base = std::env::temp_dir().join("dgf-ui-loading");
    let state = AppState::new(
        AppDirs::new(base.join("games"), base.join("bin"), base.join("cache")),
        None,
        None,
    );
    let mut harness = harness(state);
    harness.run_steps(3);
    assert!(
        harness.query(test_support::player_button("Play")).is_none(),
        "the prototype hides the player until a game is selected"
    );
    assert!(harness.state().state.loading);

    harness.state_mut().state.set_catalog(catalog());
    harness.run_steps(2);
    assert!(harness.query(test_support::player_button("Play")).is_none());
    let index = index_of(&harness.state().state, "Team Fortress 2");
    harness.state_mut().state.select_game(index);
    harness.run_steps(2);
    assert!(
        !harness
            .get(test_support::player_button("Play"))
            .accesskit_node()
            .is_disabled()
    );
    assert!(!harness.state().state.loading);
}

#[test]
fn typing_in_search_filters_the_games_list() {
    let mut harness = test_support::harness_with_catalog(app::WINDOW_SIZE);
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
    // The first match is selected, so its name shows in the row and the island.
    assert_eq!(state.selected_index(), Some(state.filtered[0]));
    assert!(harness.query_all_by_label("Team Fortress 2").count() >= 1);
}

#[test]
fn clicking_a_game_shows_its_details() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    harness.get_by_label("Pick the game from your quest");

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
    assert!(
        state.details.contains("Will launch: hl2tf.exe -game tf"),
        "{}",
        state.details
    );
    assert!(state.details.contains(" - hl2tf.exe  (launching)"));
    assert!(state.details.contains(" - >hl2.exe  (valid, not used)"));
    harness.get_by_label("Files Discord looks for");
}

#[test]
fn typing_a_search_selects_its_first_match() {
    let mut state = loaded_state();
    let index = index_of(&state, "Rounds");
    state.select_game(index);
    let mut harness = harness(state);
    harness.run_steps(2);

    search_box(&harness).focus();
    harness.run_steps(2);
    search_box(&harness).type_text("dokapon");
    harness.run_steps(2);

    // Prototype `q` input handler: a hidden selection moves to the first match.
    let state = &harness.state().state;
    assert!(!state.filtered.is_empty());
    assert_eq!(state.selected_index(), Some(state.filtered[0]));
    assert!(
        state
            .game_name(state.filtered[0])
            .to_lowercase()
            .contains("dokapon")
    );
}

#[test]
fn typing_then_enter_starts_the_first_match() {
    let dir = temp_dir("type-enter");
    let mut harness = harness(runnable_state(&dir));
    harness.run_steps(2);
    search_box(&harness).focus();
    harness.run_steps(2);
    search_box(&harness).type_text("eraser");
    harness.run_steps(2);

    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.rows.len(),
        1,
        "notice: {:?}",
        harness.state().state.notice
    );
    assert_eq!(harness.state().state.rows[0].name, "Eraser");
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn start_is_disabled_without_a_selection() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    assert!(harness.query(test_support::player_button("Play")).is_none());

    harness.state_mut().state.select_game(0);
    harness.run_steps(2);
    assert!(
        !harness
            .get(test_support::player_button("Play"))
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn the_empty_state_explains_the_missing_match() {
    let mut state = loaded_state();
    state.query = "zzzz-no-match".to_owned();
    state.apply_query();
    let mut harness = harness(state);
    harness.run_steps(2);

    assert!(harness.state().state.filtered.is_empty());
    assert_eq!(harness.state().state.query, "zzzz-no-match");
    search_box(&harness).focus();
    harness.run_steps(2);
    harness.key_press(Key::Escape);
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
    // The startup could not reach Discord, so the saved list is in use.
    harness
        .query_by_label_contains("Saved game list · Check for new games")
        .expect("the prototype status control still reports the loaded list");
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
    search_box(&harness).focus();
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
fn escape_outside_the_search_keeps_the_query() {
    // Prototype: `else if (e.key === 'Escape' && typing)` - only while typing.
    let mut state = loaded_state();
    state.query = "team".to_owned();
    state.apply_query();
    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get_by_label("Team Fortress 2").click();
    harness.run_steps(2);

    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().state.query, "team");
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
fn the_search_box_is_named_for_screen_readers() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);

    // A dedicated accessible label instead of the "Games" header (A10).
    assert_eq!(
        search_box(&harness).accesskit_node().label().as_deref(),
        Some(app::SEARCH_LABEL)
    );
}

#[test]
fn the_log_tab_shows_the_ring_buffer() {
    log::info!("ui-test log marker");
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    harness.get_by_label("Activity").click();
    harness.run_steps(2);
    assert!(harness.state().state.activity_open);
    let text = harness.state_mut().logs.text().to_owned();
    assert!(text.contains("ui-test log marker"), "{text}");

    harness.get_by_label("Activity").click();
    harness.run_steps(2);
    assert!(!harness.state().state.activity_open);
}

#[test]
fn the_open_running_switch_updates_state() {
    let mut harness = harness(loaded_state());
    harness.run_steps(2);
    harness.get_by_label("Settings").click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Switch, "Open Running automatically")
        .click();
    harness.run_steps(2);
    assert!(!harness.state().state.prefs.auto_open_running);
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
    harness.get(test_support::player_button("Play")).click();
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
    state.prefs.reduce_motion = true;

    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get(test_support::player_button("Play")).click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.rows.len(),
        1,
        "notice: {:?}",
        harness.state().state.notice
    );
    assert!(harness.query_all_by_label("00:00:00").count() >= 2);

    {
        // The Running pane's row, right of the island's Stop of the same name.
        let row_stop = harness
            .query_all_by_role_and_label(Role::Button, "Stop Team Fortress 2")
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .expect("the running row's Stop");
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
    // `stop()` only logs: a stop the user asked for raises no toast.
    assert!(
        !state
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
    harness.get_by_label("Activity").click();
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

#[test]
fn the_activity_panel_keeps_its_own_keys() {
    let dir = temp_dir("text-pane-keys");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Eraser"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1, "notice: {:?}", state.notice);
    state.selected_running = Some(state.rows[0].game_id.clone());
    state.select_game(index_of(&state, "Rounds"));
    let mut harness = harness(state);
    harness.run_steps(2);
    // The activity control keeps keyboard focus away from the lists while its
    // prototype log is open.
    let pane = harness.get_by_label("Activity");
    pane.focus();
    harness.run_steps(2);
    let focused = harness.ctx.memory(|memory| memory.focused());
    assert!(focused.is_some(), "the log pane must take focus");
    assert_ne!(
        focused,
        Some(egui::Id::new(app::SEARCH_ID)),
        "the search box is not what got focused"
    );

    let before = harness.state().state.selected_game.clone();
    harness.key_press(Key::Delete);
    harness.key_press(Key::Enter);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    let state = &harness.state().state;
    assert_eq!(state.rows.len(), 1, "Delete must not stop a spoof");
    assert_eq!(state.selected_game, before, "arrows must not move the list");
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn the_search_box_keeps_its_own_keys() {
    let dir = temp_dir("search-keys");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Rounds"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1, "notice: {:?}", state.notice);
    state.selected_running = Some(state.rows[0].game_id.clone());

    let mut harness = harness(state);
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(2);

    let before = harness.state().state.selected_game.clone();
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_ne!(
        harness.state().state.selected_game,
        before,
        "Up/Down still walk the list from the search box"
    );

    harness.key_press(Key::Delete);
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.rows.len(),
        1,
        "Delete edits the search text instead of stopping a spoof"
    );
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn a_running_row_is_one_highlight_with_a_time_label() {
    let dir = temp_dir("row-highlight");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Team Fortress 2"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1, "notice: {:?}", state.notice);

    let mut harness = harness(state);
    harness.run_steps(2);
    assert!(
        harness
            .query_all_by_label("00:00:00")
            .all(|node| node.accesskit_node().role() == Role::Label),
        "elapsed times are text, not buttons"
    );
    // The Running pane's row and the island both name the game they stop.
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Button, "Stop Team Fortress 2")
            .count(),
        2
    );
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn startup_without_a_stub_still_starts_games() {
    // The stub installs on a background thread; its message hands over the path,
    // and a Start before it arrives installs the stub itself.
    let dir = temp_dir("stub-late");
    let bin = dir.join("bin");
    let mut state = AppState::new(
        AppDirs::new(dir.join("games"), bin.clone(), dir.join("cache")),
        None,
        Some(Supervisor::new().unwrap()),
    );
    state.set_catalog(catalog());
    let stub = forger_core::stub::ensure_stub(&bin, app::STUB_BYTES).unwrap();
    state.handle(StartupMsg::Stub(Ok(stub.clone())));
    assert_eq!(state.stub_path(), Some(stub.as_path()));

    let mut early = AppState::new(
        AppDirs::new(dir.join("games"), bin.clone(), dir.join("cache")),
        None,
        Some(Supervisor::new().unwrap()),
    );
    early.set_catalog(catalog());
    early.handle(StartupMsg::Stub(Err("disk full".to_owned())));
    early.select_game(index_of(&early, "Eraser"));
    early.start_selected(app::STUB_BYTES);
    assert_eq!(early.rows.len(), 1, "notice: {:?}", early.notice);
    early.shutdown();
    state.shutdown();
    remove_dir(&dir);
}

#[test]
fn start_uses_an_installed_stub_it_cannot_replace() {
    // The stub on disk is an older build held open (a stub process from a
    // crashed session, an AV scan): Start uses it instead of failing.
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp_dir("stub-locked");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let stub = bin.join(forger_core::stub::STUB_FILE_NAME);
    let mut older = app::STUB_BYTES.to_vec();
    older.push(0);
    std::fs::write(&stub, &older).unwrap();
    let lock = std::fs::File::options()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ: readable, not replaceable
        .open(&stub)
        .unwrap();
    let mut state = AppState::new(
        AppDirs::new(dir.join("games"), bin, dir.join("cache")),
        None,
        Some(Supervisor::new().unwrap()),
    );
    state.set_catalog(catalog());
    state.select_game(index_of(&state, "Eraser"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1, "notice: {:?}", state.notice);
    state.shutdown();
    drop(lock);
    remove_dir(&dir);
}

#[test]
fn start_reinstalls_a_stub_that_disappeared() {
    let dir = temp_dir("stub-gone");
    let mut state = runnable_state(&dir);
    let bin = dir.join("bin");
    let stub = std::fs::read_dir(&bin)
        .unwrap()
        .next()
        .expect("the bin folder holds the stub")
        .unwrap()
        .path();
    std::fs::remove_file(&stub).expect("remove the stub");
    assert!(!stub.is_file());

    state.select_game(index_of(&state, "Rounds"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1, "notice: {:?}", state.notice);
    assert!(stub.is_file(), "the stub must be installed again (A3)");
    state.shutdown();
    remove_dir(&dir);
}

#[test]
fn a_successful_retry_hides_the_error_notice() {
    let mut state = AppState::new(AppDirs::default(), None, None);
    state.handle(StartupMsg::Catalog(Err(
        "could not download the game catalog: host not found".to_owned(),
    )));
    let mut harness = harness(state);
    harness.run_steps(2);
    harness
        .query_by_label_contains("Failed to load games")
        .expect("the failure is visible");

    harness.state_mut().state.set_catalog(catalog());
    harness.run_steps(2);
    assert!(
        harness
            .query_by_label_contains("Failed to load games")
            .is_none(),
        "a recovered catalog load clears the error notice (A2)"
    );
    assert!(harness.query_by_label("Retry").is_none());
}

#[test]
fn a_long_notice_leaves_the_source_label_visible() {
    let mut state = loaded_state();
    state.source = Some(CatalogSource::Fresh);
    state.source_age = Some(Duration::from_secs(90));
    state.notice = Some(crate::state::Notice {
        level: crate::state::Level::Error,
        text: "Failed to load games: the host could not be reached because the network is down"
            .repeat(4),
        at: Instant::now(),
    });
    let mut harness = harness(state);
    harness.run_steps(2);

    harness
        .query_by_label_contains("Game list up to date")
        .expect("the prototype status control stays visible");
    harness
        .query_by_label_contains("Failed to load games")
        .expect("the notice is still shown");
}

/// A status-bar notice longer than its allocation is elided on screen, but the
/// accesskit tree must still carry the full text (V2-F3). egui already does
/// this: a Label's widget info is the galley's *job* text, which stays whole
/// even when the galley is elided (epaint `Galley::text`).
#[test]
fn a_truncated_notice_exposes_its_full_text_to_screen_readers() {
    let mut state = loaded_state();
    state.source = Some(CatalogSource::Fresh);
    state.source_age = Some(Duration::from_secs(90));
    let detail = "the host could not be reached because the network connection was interrupted";
    let text = format!("Failed to load games: {detail}");
    let full = format!("{text} {text} — please check the connection (error 7)");
    state.notice = Some(crate::state::Notice {
        level: crate::state::Level::Error,
        text: full.clone(),
        at: Instant::now(),
    });
    let mut harness = harness(state);
    harness.run_steps(2);

    // The unique tail sits past where the label is cut on screen, so the
    // query only matches when the node's value is the whole notice.
    let notice = harness
        .query_by_label_contains("(error 7)")
        .expect("the full text must be in the accesskit tree, not only the hover tooltip");
    // The toast is the prototype's `role="status"` live region.
    assert_eq!(notice.accesskit_node().role(), Role::Status);
    assert_eq!(notice.value().as_deref(), Some(full.as_str()));
}

/// A running row used to be an unnamed `Role::Unknown` focus stop; screen
/// readers must hear the game name and the selection state (V3-F1).
#[test]
fn a_running_row_is_exposed_as_a_named_selectable_row() {
    let dir = temp_dir("row-a11y");
    let mut state = runnable_state(&dir);
    state.select_game(index_of(&state, "Team Fortress 2"));
    state.start_selected(app::STUB_BYTES);
    assert_eq!(state.rows.len(), 1, "notice: {:?}", state.notice);
    // Select the running row and give the games list a different selection, so
    // exactly one labelled button carries the running row's toggled state.
    state.select_game(index_of(&state, "Rounds"));

    let mut harness = harness(state);
    harness.run_steps(2);

    let name = "Team Fortress 2";
    let row = harness
        .query_all_by_role_and_label(Role::Button, name)
        .find(|node| node.accesskit_node().toggled() == Some(Toggled::True))
        .expect("the running row is a named, selectable button");
    assert_eq!(row.accesskit_node().label().as_deref(), Some(name));
    harness.state_mut().state.shutdown();
    remove_dir(&dir);
}

#[test]
fn the_top_bar_never_overlaps_at_the_minimum_window_size() {
    let mut harness = harness_sized(loaded_state(), egui::vec2(320.0, 420.0));
    harness.run_steps(4);

    let search = search_box(&harness).rect();
    let settings = harness.get_by_label("Settings").rect();
    assert!(
        search.top() >= settings.bottom(),
        "the search box {search:?} overlaps Settings {settings:?}"
    );
    let close = harness.get_by_label("Close").rect();
    assert!(close.right() <= 320.0);
}

#[cfg(feature = "parity-capture")]
#[test]
#[ignore = "offline parity capture"]
fn capture_parity_fixture() {
    use crate::prefs::Appearance;
    use crate::state::{Level, Notice};
    use forger_core::supervisor::Row;

    /// The whole window, as eframe gives it: kittest's `build_ui_state` adds an
    /// 8 px outer margin that the real window does not have.
    fn draw_full(ui: &mut egui::Ui, app: &mut Ui) {
        let rect = ui.ctx().content_rect();
        let mut root = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        root.set_clip_rect(rect);
        app::draw(&mut root, &mut app.state, &mut app.logs);
    }
    fn capture(harness: &mut Harness<'_, Ui>, out: &std::path::Path, file: &str) {
        harness.remove_cursor();
        harness.run_steps(15);
        let image = harness.render().unwrap();
        assert!(image.pixels().any(|pixel| pixel != image.get_pixel(0, 0)));
        image.save(out.join(file)).unwrap();
    }

    let out = PathBuf::from(std::env::var_os("DGF_PARITY_OUT").unwrap());
    for (name, theme) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        let out = out.join(name);
        std::fs::create_dir_all(&out).unwrap();
        let mut state = loaded_state();
        state.prefs.theme = theme;
        state.source = Some(CatalogSource::Downloaded);
        state.source_at = Some(Instant::now());
        state.query = "team fortress".into();
        state.apply_query();
        let index = index_of(&state, "Team Fortress 2");
        state.select_game(index);
        let row = Row {
            game_id: state.game_id(index).unwrap().to_owned(),
            name: state.game_name(index).to_owned(),
            pid: 0,
            elapsed: Duration::from_secs(37),
        };
        let mut portrait = Harness::builder()
            .with_size(egui::vec2(400.0, 640.0))
            .with_step_dt(1.0 / 30.0)
            .wgpu()
            .build_ui_state(draw_full, Ui::new(state));
        crate::theme::apply(&portrait.ctx);
        capture(&mut portrait, &out, "p1-portrait-selected.png");

        portrait
            .get_by_role_and_label(Role::Button, "Settings")
            .click();
        capture(&mut portrait, &out, "p2-settings.png");
        portrait.key_press(Key::Escape);
        portrait.run_steps(12);
        portrait.get_by_label("Set session goal").click();
        capture(&mut portrait, &out, "p6-goal-menu.png");
        portrait.key_press(Key::Escape);
        portrait.run_steps(12);

        let app = portrait.state_mut();
        app.state.rows.push(row);
        app.state.notice = Some(Notice {
            level: Level::Info,
            text: "Team Fortress 2 is now showing on Discord".into(),
            at: Instant::now(),
        });
        capture(&mut portrait, &out, "p3-playing-toast.png");
        let app = portrait.state_mut();
        app.state.notice = None;
        app.state.running_open = true;
        capture(&mut portrait, &out, "p4-running-drawer.png");
        let app = portrait.state_mut();
        app.state.running_open = false;
        app.state.activity_open = true;
        log::info!("Fixture: selected Team Fortress 2");
        log::info!("Fixture: running row for Team Fortress 2");
        capture(&mut portrait, &out, "p5-rail-and-activity.png");

        let mut state = std::mem::replace(
            &mut portrait.state_mut().state,
            AppState::new(AppDirs::default(), None, None),
        );
        // The prototype's run: the search still reads "team fortress" when the
        // wide window opens, then the box is cleared (`q.fill('')`).
        state.activity_open = false;
        let mut wide = Harness::builder()
            .with_size(egui::vec2(1152.0, 710.0))
            .with_step_dt(1.0 / 30.0)
            .wgpu()
            .build_ui_state(draw_full, Ui::new(state));
        crate::theme::apply(&wide.ctx);
        wide.run_steps(10);
        wide.state_mut().state.query.clear();
        wide.state_mut().state.apply_query_from_input();
        capture(&mut wide, &out, "wide-detail-running.png");
        let mut loading = AppState::new(AppDirs::default(), None, None);
        loading.prefs.theme = theme;

        let mut loading = Harness::builder()
            .with_size(egui::vec2(1152.0, 710.0))
            .with_step_dt(1.0 / 30.0)
            .wgpu()
            .build_ui_state(draw_full, Ui::new(loading));
        crate::theme::apply(&loading.ctx);
        capture(&mut loading, &out, "wide-list-detail-loading.png");
    }
}
