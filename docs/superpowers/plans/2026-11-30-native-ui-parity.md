# Native UI 1:1 Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the egui app in `crates/forger-app` a 1:1 visual and interaction copy of the OpenDesign prototype, without touching working backend behaviour.

**Architecture:** Task 0 lays a foundation (bundled Inter faces, full token set, genres from the core, `ui/mod.rs` split into one file per component, a caption widget and shared test helpers). Tasks A–E then run in parallel, each in its own git worktree and owning a disjoint set of files; the controller merges them in order. Tasks F–H (motion, wide layout, validation) run after the merge, sequentially.

**Tech Stack:** Rust 1.93.1 (pinned), eframe/egui =0.35.0 with glow, egui_kittest 0.35, serde_json, image (png). No new GUI framework, no new crates except where a task says so.

**Spec:** `C:\Users\user\AppData\Roaming\Open Design\namespaces\release-stable-win\data\projects\3d30b0c4-017d-48b4-9b32-bead2cc52851\game-spoofer-desktop.html` (1,517 lines: tokens `:root` L19, dark `html.dark` L55, component CSS L93–626, markup L627–742, behaviour L744–1517). Reference renders of the prototype: `docs/native-ui/reference/prototype/p1…p5.png`. The current native output that failed review: `docs/native-ui/reference/native-before-parity/n1…n6.png`.

## Global Constraints

- The HTML file is the authority for every colour, size, radius, weight, spacing, duration, easing and string. When a task names a selector, copy its values; do not approximate. Exact copy strings come from the markup/script, not from memory.
- Colours: only the tokens derived in `ui/tokens.rs` (light and dark). No new `Color32::from_rgb`/`from_rgba_*` literals outside `ui/tokens.rs`.
- Primary blue (`PRIMARY`/`PRIMARY_HOVER`) only on: Play/Stop, the island progress fill, Settings switch "on" track, the update card's primary button.
- Font: Inter at weights 400/500/600/700 via `tokens::font(size, Weight)`; mono via `tokens::mono(size)` (Cascadia Mono → Consolas). Letter-spacing values from the CSS are applied with `egui::text::LayoutJob` `extra_letter_spacing` where the CSS sets them.
- Radii: 8 (`--r`), 4 (`--r-sm`); 1px borders; spacing 8/16/24/32/40.
- Motion: 150/200/240 ms, ease-out `cubic-bezier(.2,.8,.2,1)`, spring `cubic-bezier(.34,1.32,.64,1)`; every animation is skipped when Reduce motion (app pref or OS) is on.
- Repaint only while an animation, timer or pending load is active. Idle CPU must stay 0.
- Keep every existing accesskit label and test; a test may change only where the prototype changed the wording, and the commit message must say which.
- Windows-only calls stay in `platform.rs`.
- Never merge to `master`. Commit on your task branch only.

## Review Focus

1. Light theme: every task must look right in light as well as dark (the user mostly shows dark). Test both.
2. Long game names (e.g. ".hack//G.U. Last Recode", CJK names) must truncate with an ellipsis, never overlap the dot, the timer or the Stop button.
3. Keyboard: Tab order, `:focus-visible` rings (2px fg, 2px offset), Escape closes the top-most layer only.
4. Window resize between 360×480 and maximized must never clip the island, drawer or dialog.
5. Reduce motion on: no animation frames are requested at all (idle CPU 0 with a game running except the 1 s timer tick).

---

### Task 0: Foundation (sequential, one agent, branch `feature/native-ui`)

**Files:**
- Create: `crates/forger-app/assets/fonts/Inter-{Regular,Medium,SemiBold,Bold}.ttf` (+ `OFL.txt`), `crates/forger-app/src/ui/{titlebar,list,island,drawer,settings,statusbar,caption}.rs`, `crates/forger-app/src/ui/test_support.rs`
- Modify: `crates/forger-core/src/model.rs` (add `themes`), `crates/forger-app/src/ui/{mod,tokens,widgets}.rs`, `crates/forger-app/src/theme.rs` (font setup), `crates/forger-app/src/state.rs` (row subtitle only)

**Interfaces produced (later tasks rely on these exact names):**
- `tokens::Weight { Regular, Medium, SemiBold, Bold }`, `tokens::font(size: f32, w: Weight) -> FontId`, `tokens::mono(size: f32) -> FontId`, `tokens::text(job_text: &str, size, weight, color, letter_spacing_em: f32) -> LayoutJob`
- `tokens::{R, R_SM, S1, S2, S3, S4, S5, DUR_FAST, DUR, DUR_SLOW}` and `tokens::ease_out(t: f32) -> f32`, `tokens::spring(t: f32) -> f32` (cubic-bezier from the CSS).
- `Tokens` keeps its fields and gains `hover`, `shadow`, `on_accent` per CSS L19–92.
- `caption::attach(resp: &Response, text: &str)` — the shared caption (CSS `.caption` L413–429: inverted fg/bg, 12px/500/0.02em, 4px radius, 400 ms hover delay, instant on keyboard focus, above else below, clamped to window).
- `Game::themes: Vec<String>` (core, `#[serde(default, deserialize_with = "null_as_empty")]`); `AppState::row_subtitle(index) -> String` = first two themes joined with " · ", else "Game".
- `test_support::{harness_with_catalog, sample_games}` — `pub(crate)` helpers extracted from `ui_tests.rs` for component tests.
- One file per component with these entry points, moved verbatim from `ui/mod.rs` (no behaviour change in this task): `titlebar::show`, `list::show`, `island::show`, `drawer::{show, rail}`, `settings::{show, custom_goal}`, `statusbar::{show, toast, activity}`. `ui::draw` only composes them.

- [ ] **Step 1: Write the failing tests** — `model::tests::themes_parse_and_null_is_empty` (`"themes":["Action","Fantasy"]` → 2 entries; `"themes":null` → empty), `state::tests::row_subtitle_uses_two_themes_or_game` (["Action","Fantasy","RPG"] → "Action · Fantasy"; [] → "Game"), `tokens::tests::inter_weights_are_registered` (all four families present after `theme::apply`), `tokens::tests::ease_out_endpoints` (0→0, 1→1, monotonic at 0.25/0.5/0.75).
- [ ] **Step 2: Run** `cargo test --workspace` — the four new tests fail to compile/fail.
- [ ] **Step 3: Implement.** Fonts: download Inter 4.x static TTFs (OFL) from the official `rsms/inter` GitHub release; subset each to Basic Latin + Latin-1 + General Punctuation + `·…–—` with fonttools in a throwaway venv under `%TEMP%` (do not install anything globally); embed with `include_bytes!`. Keep the existing CJK fallback loading. Split `ui/mod.rs` by moving functions unchanged into the files above.
- [ ] **Step 4: Run** `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` — all pass.
- [ ] **Step 5: Commit** `feat(ui): foundation for prototype parity (Inter, tokens, genres, component files)`.

---

Tasks A–E run in parallel. Each runs in its own worktree `.worktrees/np-<x>` on branch `np/<x>` created from the Task 0 commit, owns ONLY the files listed, and may append (never rewrite) small additions to `state.rs` / `widgets.rs` if unavoidable — say so in the report. Each task's tests live in a `#[cfg(test)] mod tests` inside its own component file and use `test_support`. Each task ends with: tests green, clippy clean, a release build, and two screenshots (light + dark) of its states saved under `docs/native-ui/parity/<x>/` taken with `tools/capture.ps1` (extend it only by adding a new `-Only <x>` state block).

### Task A: Title bar, status bar, activity log, toast — owns `ui/titlebar.rs`, `ui/statusbar.rs`
Spec: `.titlebar` L107–146, `.statusbar`/`.status-dot`/`.link-btn`/`.icon-btn` L392–411, `.update*` L430–461, `.activity`/`.log` L385–389, `.toast` L462–467, status copy in `setListStatus` and `renderUpdate` (script).
- Tests: `statusbar::tests::list_status_reads_up_to_date_with_dot` (label "Game list up to date"), `…update_notice_is_a_dot_button` (label "Update available", caption "View update details"), `…activity_toggle_is_pressed_while_open` (`aria-expanded` → accesskit toggled), `…log_lines_are_time_then_message` (one line per entry, time in mono 12px fg, message text color, wraps without full-path line breaks mid-word).
- Done when the status bar matches p1/p3/p5 pixel layout (dots, weights 500, spacing) and the toast matches p3 (fg fill, bg text, 8px radius, 10/16 padding, 136 px above window bottom, 180 ms fade-rise).

### Task B: Search and game list — owns `ui/list.rs`
Spec: `.search` / `.search-field` / `kbd` L186–200, `.list-meta` L201, scrollbar `@property --sb` L206–215 + JS "Auto-hiding scrollbars", `.row` L216–226, `.art*`/`.tile` L227–237, `.empty-list` L238–241, `.skel` L242–245, live dot.
- Tests: `list::tests::search_shows_icon_and_kbd_hint`, `…rows_show_genres_subtitle` ("Action · Fantasy"), `…row_name_is_14px_500_and_truncates`, `…scrollbar_rests_faint_and_strengthens_at_edge` (thumb alpha 14% at rest, 45% while scrolling, 100% within 16 px of the right edge; 250 ms fade back, 150 ms in).
- Done when the list matches p1/p3/p5: magnifier 16 px, placeholder in text color, `/` in a bordered 2px-bottom kbd chip, rows 48 px with 32 px art and 12 px gaps, name 500 weight fg, subtitle 12px text color.

### Task C: Island and goal menu — owns `ui/island.rs`
Spec: `.player` L336–355, `.eq` L356–363, `.t-play` L364–384, `.goal-picker` L478–489, `.goal-menu` L490–517, `.quest-track` L518–519, `#islandCount` L520–521, portrait overrides L528–578, JS `renderPlayer`, `syncGoal`, `openGoalMenu`, goal menu keyboard handler, `stopFinishedGoals`.
- Tests: `island::tests::island_floats_over_list_without_icon` (no game image inside the island), `…state_shows_eq_bars_and_mono_timer_when_playing`, `…goal_button_has_clock_and_chevron`, `…goal_menu_anchors_above_trigger_right_aligned` (menu right edge == trigger right edge, bottom == trigger top − 8), `…goal_menu_marks_current_with_check_and_has_separator_before_custom`, `…goal_menu_keyboard_arrows_home_end_enter_escape`, `…play_has_focus_ring_when_focused`, `…count_only_with_two_running`.
- Done when it matches p1/p3/p5: island inset 16 px from list edges, bottom 16 px, 8 px radius, 1 px border, two-layer shadow, overlaps the list (list keeps 96 px bottom padding), name 600, Play 48 px circle.

### Task D: Running drawer and rail — owns `ui/drawer.rs`
Spec: `.running-head` L309–314, `.run` L315–335, `.rail*` L166–173 & L544–561, portrait drawer L541–551, JS `renderRunning`, `flyRunIcons` (flight belongs to Task F; leave a hook).
- Tests: `drawer::tests::header_is_small_caps_running_count_and_chevron` ("RUNNING" 11px 600 0.08em, count mono 12px, `›` collapse with caption "Collapse running games"), `…rows_are_left_aligned_with_dot_timer_and_bold_stop`, `…scrim_click_and_escape_close`, `…rail_hidden_with_no_running_and_shows_icons_otherwise`, `…rail_selected_icon_has_ring`.
- Done when it matches p4/p5: drawer from the right edge under the title bar, width min(296, w−56), surface fill, 1 px left border, shadow, slide 240 ms in / 200 ms out.

### Task E: Settings and custom-duration dialogs — owns `ui/settings.rs`
Spec: `.dialog` L472–476, `#settingsDialog` + `.segmented` + `.setting-row` + `.switch` + `.settings-action` L579–626, portrait compact rules (`.portrait #settingsDialog` …), `.about-row` L128–129, markup L645–663 (exact copy).
- Tests: `settings::tests::segmented_control_fills_width_with_selected_segment` (3 equal segments, selected has bg fill + 1px shadow), `…copy_matches_prototype` (all labels and descriptions verbatim from markup), `…version_row_shows_app_name_and_right_aligned_version`, `…switch_is_40x24_and_slides_150ms`, `…close_button_has_focus_ring_and_caption_close`, `…portrait_dialog_is_compact` (≤352×560, 16 px padding, 18 px title).
- Done when it matches p2 in dark and the light equivalent.

---

### Task F: Motion (after A–E merged) — owns new `ui/motion.rs`; may edit any ui file for hooks
Circle theme transition (420 ms from the clicked control; OS change from centre) via an off-screen snapshot of the old theme is not available in egui — implement as a clip-circle reveal: paint the new theme, then paint the old-theme background layer clipped to the *outside* of a growing circle for 420 ms. Island spring in (250 ms spring) / out; drawer row FLIP on removal (200 ms); icon flight rail↔drawer (240 ms, 30 ms stagger); Play/Stop glyph cross-fade with 90° turn (200 ms spring); toast fade-rise; caption fade-rise. Tests: each animation requests frames only while active and none with Reduce motion.

### Task G: Wide (maximized) layout — owns new `ui/wide.rs`
Prototype wide mode (`.main`, `.pane`, `.gutter`, `.detail*`, `.files`, `.tags`): Games | detail | Running, resizable 240–440, keyboard resize, persisted widths, reset button. Tests per behaviour in the script (`layout`, `openPanel`, gutter handlers).

### Task H: Validation and results
Release build, `tools/capture.ps1` full run, side-by-side contact sheet `docs/native-ui/parity/compare.png` (prototype vs native for p1–p5 states, light and dark), `docs/native-ui/results.md` with before/after metrics (exe, startup, idle CPU, idle private memory, threads, CPU with one game running).
