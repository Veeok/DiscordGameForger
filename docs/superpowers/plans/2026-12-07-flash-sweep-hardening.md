# Flash Sweep Hardening Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Discord Game Forger smaller, faster and more solid without changing its look or behaviour, except where it does not yet match the prototype, and add the two settings users need.

**Architecture:** Surgical fixes in the existing crates (`forger-core` logic, `forger-app` egui UI), each behind a failing test. Size and speed changes are measured before and after with one launch-only script, so every claimed gain has a number.

**Tech Stack:** Rust 1.93.1 (pinned), egui/eframe =0.35.0 (glow), egui_kittest, windows-sys 0.61, ureq 3.5.

**Spec:** `.superpowers/sdd/flash-sweep/review.md` (lead review of the 20 agent reports, KEEP items 1-29), the agent reports in `.superpowers/sdd/flash-sweep/reports/`, the prototype `game-spoofer-desktop.html` and DESIGN.md (paths in `.superpowers/sdd/flash-sweep/brief.md`).

## Global Constraints

- No new crates. New `windows-sys` features are allowed only where a task names them.
- Colours only from `ui/tokens.rs` (`node tools/parity-check.mjs palette`); copy verbatim from the prototype, including `…` U+2026, `·` U+00B7, `—` U+2014, `’` U+2019.
- Every motion runs through `motion::Leg`/`tokens` easings and jumps to its end with no repaint when `animation_time == 0`.
- Keyboard focus rings only when `widgets::focus_visible(ctx)`; 44 px targets; 8 px radius.
- rustfmt only files that were already rustfmt-clean (`rustfmt --check` before editing); `settings.rs` and `ui_tests.rs` are not — edit them by hand.
- Gate per task: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `node tools/parity-check.mjs palette`, `git diff --check`. Stage files by name; conventional commit messages; never touch `master` history.
- Versioning (owner rule, CHANGELOG header): the plan's final task sets `0.2.0` (two new settings = feature). Intermediate commits keep `0.1.0+1`.
- Context7 (`/emilk/egui`, version 0.35.0) for egui questions; confirm every API in `%USERPROFILE%\.cargo\registry\src\*\egui-0.35.0`.

## Review Focus

1. A game name with an emoji or symbol after the bundled fonts are gone: it must still draw a glyph, not a box (Task 6).
2. Typing a search then pressing Enter: starts the first visible match, never a hidden game; a search with no results leaves nothing selected and Enter does nothing (Task 7).
3. Confirm before closing: the window must always remain closable (Quit quits; Cancel and Escape keep it open; with nothing running, close is immediate) (Task 9).
4. A proxy that answers the catalog request with an HTML page: with a cache the list stays usable and says Offline; without a cache the list shows Retry, and Retry works (Task 2).
5. A corrupt `preferences.json` keeps a `.bak`, but a missing file or a read error never creates one (Task 3).

---

### Task 0: Baselines and the launch-only measurement

**Files:**
- Create: `tools/measure.ps1`
- Modify: `docs/native-ui/results.md` (new section "Flash sweep: before")

**Interfaces:**
- Produces: `pwsh tools/measure.ps1 -Exe <exe> -Runs 3` → prints one JSON line per run `{ "exe_bytes", "first_paint_ms", "idle_private_mb", "idle_cpu_ms_per_s" }` and the median line. Later tasks quote these numbers.

- [ ] **Step 1:** Write `tools/measure.ps1`: start the exe (never starts a game), poll `IsWindowVisible` on the process's window titled `Discord Game Forger` every 5 ms → `first_paint_ms`; wait for the log line `Loaded \d+ detectable games`, settle 10 s, sample private bytes and CPU over 10 s; post `WM_CLOSE`; kill on timeout. Keep the data next to the exe (same as `capture.ps1`) and keep the cache (`-PreserveData` semantics) so runs are warm.
- [ ] **Step 2:** Run it on the current release build. Expected: 3 runs, `first_paint_ms` larger than the old 297 ms `window_visible_ms`.
- [ ] **Step 3:** Record the medians in `docs/native-ui/results.md` under "Flash sweep: before" with the commit (`0f5a4f0`) and the exe size (9,972,224 B). Commit `tools/measure.ps1` and `results.md`: `chore(tools): launch-only first-paint and idle measurement`.

### Task 1: Update check and links point at this repository

**Files:** Modify `crates/forger-core/src/config.rs:10-16`, `crates/forger-core/src/update.rs:29-63` (+ tests).

**Interfaces:**
- Produces: `config::{VERSION_CHECK_URL, GITHUB_URL, GITHUB_ISSUES_URL, RELEASES_URL}` under `https://github.com/Veeok/DiscordGameForger` (API: `https://api.github.com/repos/Veeok/DiscordGameForger/releases/latest`).

- [ ] **Step 1: Failing tests** in `update.rs`: `is_newer("v0.1.0.1", "0.1.0+1") == false`; `is_newer("v0.1.0.2", "0.1.0+1") == true`; `is_newer("v0.2.0", "0.1.0+1") == true`; `is_newer("0.1.0", "0.1.0+1") == false`; `is_newer("0.0.1", "0.1.0+1") == false`; in `config.rs`: `links_point_at_the_fork` asserts all four URLs contain `Veeok/DiscordGameForger`.
- [ ] **Step 2:** `cargo test -p forger-core update:: config::` → FAIL (four-part tag reported newer; URLs upstream).
- [ ] **Step 3:** Change the four constants (drop the "until the fork has its own repository" comment). In `parse_version`, accept a four-part `a.b.c.n` (all numeric) as semver `a.b.c+n` and compare four-part values by `(major, minor, patch, n)` where `n` is the snapshot number (0 when absent); keep the string fallback only for unparsable tags.
- [ ] **Step 4:** Tests pass; full gate.
- [ ] **Step 5:** Commit `fix(update): check and link this repository; read snapshot tags`.

### Task 2: Catalog cache survives bad server answers

**Files:** Modify `crates/forger-core/src/cache.rs` (`load` 304 arm, error arm, 200 arm, `save`) + tests.

- [ ] **Step 1: Failing tests:**
  - `a_garbage_200_with_a_cache_serves_the_cache_offline`: stale good cache + `Fake::body(b"<html>proxy</html>", None)` → `Ok`, `source` is `Offline { .. }`, body file unchanged.
  - `a_garbage_200_without_a_cache_is_invalid`: no cache → `Err(LoadError::Invalid(_))`.
  - `a_stale_empty_cache_with_304_is_refetched`: cache `[]` + etag, age `MAX_AGE + 60 s`, responses `[NotModified, body(BODY)]` → `Downloaded`, second request sent with no etag.
  - `an_empty_cache_is_not_served_offline`: cache `[]`, stale, `Fake::offline()` → `Err`.
  - `an_etag_write_failure_leaves_no_stale_etag`: a directory at `detectable.etag.tmp` → old etag file gone, body updated.
  - Change `invalid_json_from_the_server_keeps_the_old_cache` to expect `Offline` (spec: "only a failure without a cache is an error", `cache.rs:11-12`).
- [ ] **Step 2:** Run → those FAIL.
- [ ] **Step 3:** Use the existing `usable_cached(&cached)` in the 200-invalid, 304 and error arms (empty → discard + `download` in the 304 arm; error/`LoadError::Empty` otherwise); in `save`, `discard_file(etag_path)` before writing the body.
- [ ] **Step 4:** Pass; gate. **Step 5:** Commit `fix(cache): keep the saved list when Discord answers with garbage or an empty 304`.

### Task 3: State bugs, preferences backup, dead state

**Files:** Modify `crates/forger-app/src/state.rs` (offline notice, `custom_minutes`, `AutoStopped` arm), `crates/forger-app/src/prefs.rs` (`load`), `crates/forger-app/src/ui/island.rs:1163` (write of `custom_minutes`), `crates/forger-core/src/config.rs:35-36` (`AUTO_STOP_AFTER`), `README.md` (auto-stop lines 51-53, 70, 141-142).

- [ ] **Step 1: Failing tests:**
  - `state.rs`: `a_successful_check_clears_the_offline_warning` — `handle(Ok(Offline))` (notice Warn) → `retry_catalog()` → `handle(Ok(Downloaded))` → `notice.is_none()`.
  - `prefs.rs`: `a_corrupt_file_is_kept_as_a_backup` — write `{"theme":"oled"}` → `Prefs::load` is default and `preferences.json.bak` holds the original bytes; `a_missing_file_makes_no_backup` → no `.bak`.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** After the offline `set_notice`, set `catalog_error_notice = true` (comment: the flag marks a load-failure *or offline* notice). In `Prefs::load`, when the bytes read but do not parse, `fs::rename(path, path.with_extension("json.bak"))` (ignore its error), then defaults. Delete `custom_minutes` (field, init, island write), the `Event::AutoStopped` arm's use of `AUTO_STOP_AFTER` (keep matching the event with a generic text "Auto-stopped {name}." so the enum stays exhaustive) and the constant; delete the README auto-stop lines.
- [ ] **Step 4:** Pass; gate. **Step 5:** Commit `fix(state): clear the offline warning after a good check; back up unreadable settings`.

### Task 4: Escape only clears a search that is being typed

**Files:** Modify `crates/forger-app/src/app.rs:303-313`; test in `crates/forger-app/src/ui_tests.rs`.

- [ ] **Step 1: Failing test** `escape_outside_the_search_keeps_the_query`: query "team", focus a game row (click it), press Escape → `state.query == "team"`. Existing `escape_clears_search_and_keeps_caret` stays green.
- [ ] **Step 2:** FAIL. **Step 3:** Gate the clear on `search_focused || had_focus_last_frame(search)` (prototype `e.key === 'Escape' && typing`). **Step 4:** pass; gate. **Step 5:** Commit `fix(keys): Escape clears the search only while typing in it`.

### Task 5: Stub temp sweep and an unused Windows feature

**Files:** Modify `crates/forger-core/src/stub.rs` (`ensure_stub`), `crates/forger-core/Cargo.toml` (drop `Win32_Security`).

- [ ] **Step 1: Failing test** `ensure_stub_removes_stale_temp_copies`: a `forger-stub.exe.123.0.tmp` with mtime 10 min old and one 1 s old in `bin\` → after `ensure_stub`, the old one is gone, the fresh one kept.
- [ ] **Step 2:** FAIL. **Step 3:** In `ensure_stub`, delete sibling `*.tmp` files older than 5 minutes (ignore errors). Remove the `Win32_Security` feature line; `cargo check` proves it unused. **Step 4/5:** gate; commit `fix(stub): sweep stale temporary copies`.

### Task 6: Drop egui's bundled fonts; load Windows fonts once

**Files:** Modify `Cargo.toml:15-19` (remove `"default_fonts"`), `crates/forger-app/src/theme.rs` (`fonts()`, `load`, `ensure_cjk`, fallback `Script`, tests), `crates/forger-app/src/platform.rs` (`read_font` → static bytes).

**Interfaces:**
- Produces: `platform::read_font_static(file: &str) -> Option<&'static [u8]>` (reads once per file name, `Box::leak`, cached in a `OnceLock<Mutex<HashMap<String, Option<&'static [u8]>>>>`); `theme::ensure_symbol(ctx: &egui::Context, text: &str)` loads `seguisym.ttf` on first use of a symbol/emoji codepoint, same pattern as `ensure_cjk`.

- [ ] **Step 1: Failing tests** (theme.rs):
  - `no_bundled_egui_faces`: `fonts().font_data` has none of `Hack`, `Ubuntu-Light`, `NotoEmoji-Regular`, `emoji-icon-font`.
  - `every_family_is_non_empty_and_resolvable`: every family list is non-empty and every name in it exists in `font_data`; Monospace ends with `inter-400`.
  - `system_fonts_are_borrowed_not_copied`: `font_data["segoe-ui"].font` is `Cow::Borrowed` (when the file exists).
  - `consolas_loads_only_without_cascadia`.
  - `a_symbol_name_gets_a_symbol_face`: after `ensure_symbol(ctx, "Game ★ 🎮")`, the Proportional chain contains the symbol face (skip if `seguisym.ttf` is absent).
  - Update `proportional_starts_with_inter`, `mono_prefers_cascadia_over_consolas_and_the_bundled_face`, `cjk_fallback_still_present` to the new chains (they asserted bundled faces).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Start from `FontDefinitions::empty()`; Proportional = `[inter-400, segoe-ui]`, each weight family = `[inter-N, segoe-ui(-semibold), ...]` as today minus bundled names; Monospace = `[cascadia-mono | consolas, inter-400]`; load via `read_font_static` + `FontData::from_static`; call `ensure_symbol` wherever `ensure_cjk` is called (`list.rs:632` and the other name paint sites that call it).
- [ ] **Step 4:** Tests pass; release build; `measure.ps1` → expect `exe_bytes` ≈ −1.41 MB and lower `idle_private_mb`. Render check: a kittest frame with "Pokémon ★ ✓" and a CJK name draws no replacement glyph (`'\u{FFFD}'` never chosen — assert via `fonts.has_glyphs`).
- [ ] **Step 5:** Commit `perf(fonts): drop egui's bundled fonts and load Windows fonts once` (message quotes the measured size).

### Task 7: Search speed, selection index cache and search parity

**Files:** Modify `crates/forger-app/src/state.rs` (`apply_query`, `select_game`, `clear_selection`, `set_catalog`, `selected_index`, `move_selection`), `crates/forger-core/src/search.rs` (`filter_within`), `crates/forger-app/src/ui/list.rs` (term change, search field).

**Interfaces:**
- Produces: `AppState::selected_index(&self) -> Option<usize>` now O(1) (cached field `selected_index: Option<usize>`); `search::filter_within(catalog: &Catalog, candidates: &[usize], query: &str) -> Vec<usize>`.

- [ ] **Step 1: Failing tests:**
  - `state.rs` `typing_selects_the_first_match` (prototype L1356): no selection, query "team", `apply_query_from_input()` → selected = `filtered[0]`; `a_query_with_no_results_selects_nothing`; `a_visible_selection_is_kept`; `a_hidden_selection_moves_to_the_first_match`.
  - `search.rs` proptest `filter_within_equals_filter`: for random prefix-extended queries, `filter_within(catalog, &filter(catalog, a), a+b) == filter(catalog, a+b)`.
  - `state.rs` `cached_selection_index_matches_a_scan` over select/type/move sequences.
  - `list.rs` `a_new_term_scrolls_to_the_top`: scroll the list down, type a char, list offset is 0.
  - `list.rs` `search_is_disabled_while_loading`: `state.loading = true` → the TextEdit node is disabled.
  - `ui_tests.rs` `typing_then_enter_starts_the_first_match` (Review Focus 2; uses `runnable_state`).
- [ ] **Step 2:** FAIL. **Step 3:** Add `AppState::apply_query_from_input()` (the search field calls it): filter (narrow `filtered` with `filter_within` when the new needle extends the previous needle, skip when the needle is unchanged), then if the selection is not in `filtered`, select `filtered[0]` (or clear when empty). `apply_query()` keeps the C02 clear for non-typing callers. Maintain `selected_index` in `select_game`/`clear_selection`/`set_catalog`. In `list.rs`, a term change forces the scroll offset to 0; gate the `TextEdit` with `add_enabled(!state.loading, …)`. Ruling note in the commit: prototype `input` handler supersedes C02 for typing.
- [ ] **Step 4:** Pass; add an `#[ignore]` timing test `filter_25k_keystrokes` printing ms per keystroke on the sample replicated to 25k; record before/after in results. Gate.
- [ ] **Step 5:** Commit `perf(search): narrow results while typing and cache the selection; select the first match like the prototype`.

### Task 8: List and icon parity details

**Files:** Modify `crates/forger-app/src/ui/list.rs` (hint x, island clearance by layout, scrollbar fade, art backdrop), `crates/forger-app/src/ui/thumbnails.rs:126`, `crates/forger-app/src/ui/mod.rs` (art backdrop if painted there).

- [ ] **Step 1: Failing tests:** `portrait_hint_ends_12px_from_the_pane_edge`; `wide_list_has_no_island_clearance` (content height = rows·48 + 8); `scrollbar_fades_in_150_and_back_250`; `scrolling_the_log_does_not_reset_icon_loading` (wheel over the activity log → icon epoch unchanged); `painted_icons_sit_on_a_muted_square`.
- [ ] **Step 2:** FAIL. **Step 3:** Hint at `rect.right() + 16.0 - 12.0 - width`; pass `island_clearance` from the layout (portrait `ISLAND_CLEARANCE`, wide 8); fade target `REST` → 0.25 s else `DUR_FAST`; delete the `smooth_scroll_delta` branch in `begin_frame`; paint `t.muted` behind a painted icon. **Step 4/5:** gate; commit `fix(list): prototype hint, clearance, scrollbar timing and icon backdrop; icons keep loading while other panes scroll`.

### Task 9: Settings dialog parity and the two new settings

**Files:** Modify `crates/forger-app/src/ui/settings.rs` (by hand, not rustfmt), `crates/forger-app/src/ui/widgets.rs` (`Icon::CloseDialog`, delete `switch`), `crates/forger-app/src/ui/titlebar.rs:204-208` (ring guard, focus on click), `crates/forger-app/src/prefs.rs` (`confirm_close: bool`, default `true`), `crates/forger-app/src/app.rs` (close request handling), `crates/forger-app/src/state.rs` (`data_root()` accessor if missing).

**Interfaces:**
- Produces: `Prefs::confirm_close: bool` (serde default true); `AppState::close_confirm_open: bool`; `app::close_decision(confirm: bool, running: usize) -> CloseDecision { Quit, Ask }`.

- [ ] **Step 1: Failing tests (settings.rs / app tests):**
  - `dialog_close_uses_the_24_grid_x`: the close icon paints two segments (6,6)-(18,18), (18,6)-(6,18) scaled to 18 px, width 1.7·18/24, round caps.
  - `settings_ignores_scrim_click` (press at (6,6) → still open).
  - `settings_fades_out_over_200ms`: after Escape, dialog alpha strictly decreases for ~12 frames, `settings_open` flips at the end; reduced motion → closes the same frame.
  - `arrow_keys_reveal_from_the_new_segment`; `switch_track_fades_with_ease_out` (mid-animation fill between `selected` and `accent`); `ring_radii_follow_the_controls` (close 8, switch 12); `settings_controls_show_a_pointer`.
  - `mouse_opened_settings_returns_focus_to_its_button` and `titlebar_ring_only_for_keyboard_focus`.
  - `data_folder_row_shows_the_root` (label "Data folder", value = root path, ellipsised in portrait).
  - `confirm_close_switch_round_trips` (label "Confirm before closing", help "Ask first while a game is still showing on Discord.").
  - `close_decision_asks_only_with_running_games`, `quit_in_the_confirm_closes`, `cancel_and_escape_keep_the_window` (Review Focus 3).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Add `Icon::CloseDialog`; guard the backdrop like `custom_goal`; run the open leg backwards over `DUR` before `settings_open = false` (focus hand-back after the fade); arrow branch calls `set_theme_origin`; track fill lerp + `animate_bool_with_time_and_easing(…, ease_out)`; rings `R` and 12; `PointingHand` on hover; title bar Settings requests focus on click, ring gated by `focus_visible`. New rows: "Confirm before closing" switch after "Reduce motion" (move the `last-of-type` zero padding to the new last switch); "Data folder" about-row after Version (mono 13 px, ellipsis). In `ForgerApp::logic`: on `close_requested()` with `confirm_close && has_running()` and not quitting → `CancelClose` and open a modal styled like Custom duration: title "Stop running games?", text "Closing stops {N} game(s) showing on Discord.", buttons "Cancel" / "Close and stop"; Close sets a `quitting` flag and re-sends `Close`. Delete `widgets::switch` and `key_activated` (egui already turns Enter/Space into `clicked()`).
- [ ] **Step 4:** Pass; gate; palette check. **Step 5:** Commit `feat(settings): confirm before closing, data folder row, dialog parity`.

### Task 10: Status bar and update card

**Files:** Modify `crates/forger-app/src/ui/statusbar.rs` (`update_card`, `status`, `card_button`, `card_text`), `crates/forger-app/src/ui/wide.rs` (`reset_button` glyph).

- [ ] **Step 1: Failing tests:** `clicking_the_update_trigger_again_closes_the_card`; `checking_shows_no_caption_while_disabled`; `card_buttons_press_1px_and_fade_120ms`; `card_text_has_statusbar_letter_spacing`; `reset_glyph_uses_the_24_grid` (rect 12×9.33 at (3,5)·⅔, verticals x 9/15, stroke 1.7·⅔, round caps).
- [ ] **Step 2:** FAIL. **Step 3:** In `update_card`, a backdrop click inside the trigger rect closes the card; `status()` attaches the caption only when enabled; reuse the settings `.btn` press/hover legs for card buttons; `card_text` letter-spacing 0.01; draw the reset glyph with `widgets::icon`-style 24-grid geometry. **Step 4/5:** gate; commit `fix(statusbar): update card toggles, disabled caption, prototype button motion and reset glyph`.

### Task 11: Wide layout parity

**Files:** Modify `crates/forger-app/src/ui/wide.rs`, `crates/forger-app/src/ui/drawer.rs` (settle hook for the wide pane).

- [ ] **Step 1: Failing tests:** `detail_keeps_120px_clear_of_the_island` (last file row bottom ≤ `center.bottom() − 120`); `blank_state_centres_in_the_content_box` (title centre = `center.y − 44`); `search_row_matches_the_prototype` (toggle top +16, field top +18); `gutter_line_fades_out` and `gutter_hover_respects_reduce_motion` (no repaint, alpha 0.5 at once); `file_badge_gap_is_8`; `keyboard_resize_respects_the_cap`; `collapsing_games_focuses_its_rail` / `expanding_focuses_the_toggle`; `opening_the_running_pane_shows_settled_rows`.
- [ ] **Step 2:** FAIL. **Step 3:** Detail viewport bottom `rect.bottom() − 120.0`, drop `add_space(120.0)`; blank centre `(rect.top() + 32 + rect.bottom() − 120)/2`; toggle `+16`, field `+18`; `gutter_line(hovered, active, hovered_for, since_unhover, animate)` with a fade-out leg and an `animate` flag; badge `+8.0`; `keyboard_resize` clamps to `pane_cap`; focus requests after `panels.open`; pass `settle = true` to `row_paints` on the first frame the wide Running pane body opens. **Step 4/5:** gate; commit `fix(wide): prototype detail inset, blank centring, gutter motion and focus`.

### Task 12: Drawer and rail parity, ambient cost

**Files:** Modify `crates/forger-app/src/ui/drawer.rs`.

- [ ] **Step 1: Failing tests:** `last_game_icon_flies_home` (drawer open, drop the only row → flights to the rail recorded); `rail_waits_for_the_leave_before_exiting` (strip column stays 1.0 for 180 ms; update `the_rail_exit_collapses_its_column` to the prototype timing); `count_does_not_pop_on_reopen`; `run_list_clears_the_island`; `row_border_and_stop_fade`; `ghosts_drop_after_their_150ms_fade`; `offscreen_rows_skip_the_pulse` (50 rows, scrolled; one 50 ms repaint request, no pulse work for hidden rows); `drawer_controls_show_a_pointer`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement as named (close flights from the last painted `track.art` rects in the `running_emptied` branch; hold `present`/icons while a leave hold is live; stamp `CountTrack` with its last painted frame; add the island clearance to `list_rect` while the island is visible; ease the row border and Stop hover/press; `retain` ghosts for `DUR_FAST`; compute the pulse only when the row timer rect is visible; `PointingHand` on hover). **Step 4/5:** gate; commit `fix(drawer): prototype stop sequence, clearance and motion; no pulse for hidden rows`.

### Task 13: Island and motion details

**Files:** Modify `crates/forger-app/src/ui/island.rs`, `crates/forger-app/src/ui/motion.rs`.

- [ ] **Step 1: Failing tests:** `picker_label_darkens_while_open`; `play_is_named_for_its_game` (`Role::Button` "Play Team Fortress 2", "Stop …" while running — update existing queries of plain "Play"/"Stop"); `goal_menu_is_a_named_listbox` ("Session goal"); `a_second_flip_uses_the_new_origin`.
- [ ] **Step 2:** FAIL. **Step 3:** `picker_ink` open branch → `(t.fg, t.fg)`; `WidgetInfo` label `format!("{label} {name}")`; accesskit node with role `ListBox` and label "Session goal" on the popup; `Waiting` branch takes `flip_origin(ctx, now)`. **Step 4/5:** gate; commit `fix(island): prototype picker ink, named Play and goal menu; theme flips use the latest origin`.

### Task 14: Startup path and link-time optimisation

**Files:** Modify `crates/forger-app/src/main.rs:120-129` (move `ensure_stub`), `crates/forger-app/src/app.rs` (`StartupMsg::Stub` or reuse of the catalog thread), `Cargo.toml` (`lto` experiment).

- [ ] **Step 1: Failing test** `startup_without_a_stub_still_starts_games` (state built with no stub path; after the stub message arrives `start_selected` works) — existing `start_reinstalls_a_stub_that_disappeared` covers the missing-file path.
- [ ] **Step 2:** FAIL. **Step 3:** Install the stub on a background thread spawned in `ForgerApp::new`, report through `StartupMsg::Stub(Result<PathBuf, String>)`; `Start` stays disabled until it arrives. Then build with `lto = "fat"` and run `measure.ps1`; keep it only if `exe_bytes` drops and `first_paint_ms` does not rise.
- [ ] **Step 4/5:** gate; commit `perf(startup): install the stub off the first-paint path` (+ `build: fat LTO` only if kept, with numbers).

### Task 15: Release 0.2.0, measurements and app check

**Files:** Modify `Cargo.toml` (`version = "0.2.0"`), `Cargo.lock`, `CHANGELOG.md` (`## [0.2.0] - <date>` with Added/Changed/Fixed from Tasks 1-14), `docs/native-ui/results.md` ("Flash sweep: after").

- [ ] **Step 1:** Full gate; release build; `measure.ps1 -Runs 3`; write before/after medians (exe bytes, first paint, idle private MB, idle CPU) and the search timing from Task 7.
- [ ] **Step 2:** Launch the app; ask the owner (question tool) to confirm: search selects the first match, Settings shows the two new rows and closes with a fade, closing with a running game asks first, Discord still shows a started game.
- [ ] **Step 3:** Commit `release: 0.2.0`, tag `v0.2.0`, push branch and tag.
