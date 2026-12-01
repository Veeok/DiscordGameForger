# Parity Audit Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close every verified gap the 20-agent parity audit found between the egui app and `game-spoofer-desktop.html`, add skeleton loading to all predictable incoming content, and meet the DESIGN.md behaviour rules.

**Architecture:** One task per file group. Ownership is disjoint, so Tasks 1–8 run in parallel worktrees (`.worktrees/fx-<n>`, branch `fx/<n>`) from `feature/native-ui` @ `fd0dce0`. Task 9 integrates. Cross-file contracts are listed in each task's Interfaces block.

**Tech Stack:** Rust 1.93.1, egui/eframe =0.35.0 (glow), egui_kittest. No new crates.

**Spec:**
- Prototype: `C:\Users\user\AppData\Roaming\Open Design\namespaces\release-stable-win\data\projects\3d30b0c4-017d-48b4-9b32-bead2cc52851\game-spoofer-desktop.html`
- Audit reports: `.superpowers/sdd/native-ui-parity/audit/NN-*.md`. Each item below cites `A<report>#<row>`; read that row for the measurements.
- DESIGN.md: `…\Open Design\…\data\brands\intentional-ui-ux-design-system-74bec3\context\input-DESIGN.md` §8, §10, §19, §21.

## Global Constraints

- The prototype is the source of exact values (colours, Inter, radii 8/4, durations 150/200/240 ms, easings). DESIGN.md governs behaviour: every interactive state (hover, focus-visible, active, selected, disabled, loading, empty, error), 2 px focus ring only for keyboard focus, contrast 4.5:1 text / 3:1 controls, 44 px targets, no layout shift between loading and loaded, reduced motion respected.
- Skeletons (DESIGN.md §10): use one for every predictable incoming content, matching the final geometry. Never use one for a button action, and never use a spinner.
- The prototype loads Inter 400/500/600 only (L15), so every CSS `700` renders as 600.
- Colours only from `ui/tokens.rs` (`node tools/parity-check.mjs palette`).
- Every motion is driven from a `ctx.input(|i| i.time)` stamp through `motion::Leg`. It jumps to its end state with no repaint when `animation_time == 0`. Loops run only while `motion::ambient(ui)`.
- Copy is verbatim from the prototype, including the characters `…` U+2026, `·` U+00B7 and `—` U+2014.
- Keep accesskit labels. Existing tests may change only where the prototype changes the asserted value; say so in the commit message.
- Never run `cargo fmt` on the workspace; only rustfmt the files you own. Never touch `master`.
- Gate for every task: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `node tools/parity-check.mjs palette`.
- Git for everything (owner, 2026-12-01). Every task works on `feature/native-ui` in `.worktrees/native-ui`.
  - Commit each RED→GREEN step group with a conventional message; commit before any risky edit.
  - Stage files by name, never `git add -A` on `crates`.
  - Never rewrite history; never touch `master`.
  - The ledger records the commit range per task.
- Context7 for library help (owner, 2026-12-01). The MCP server is connected globally (`context7`, https://mcp.context7.com/mcp):
  - Call `tools.context7["query-docs"]({ libraryId: "/emilk/egui", query, language: "Rust", version: "0.35.0" })`. Other IDs: `/websites/rs_eframe_eframe`, `/websites/rs_egui_kittest_0_33_1`; find more with `resolve-library-id`.
  - Context7 has no 0.35 index and serves 0.36, so confirm every API against the pinned source in `%USERPROFILE%\.cargo\registry\src\*\egui-0.35.0` before using it.

## Review Focus

1. **Global keys deadlock** after the island's "N running" click in the wide window (A18#1, A20). Expected: the Running pane opens and keys keep working. Test owned by Task 8.
2. **Theme flip mid-animation** (drawer closing, goal menu fading, toast fading). Expected: no stale-theme ghost and no stuck repaint. Each motion test also runs with the theme toggled mid-leg.
3. **Last running game stops while the drawer or Running pane is open.** Expected: the panel closes, focus goes to a visible control, and keys are not dead. Tasks 4 and 8.
4. **Catalog load fails, or icons fail offline.** Expected: no endless skeleton pulse, letter tiles, honest list copy, Retry works. Tasks 2 and 1.
5. **Very long names or durations** (`10080 min`, 120-character game names) in the picker, drawer, wide rows and detail. Expected: grow or ellipsize, never overlap. Tasks 3, 4, 8.

---

### Task 1: Typography, tile and icon glyphs

**Files:** `crates/forger-app/src/theme.rs`, `src/ui/tokens.rs`, `src/ui/widgets.rs`, `src/ui/titlebar.rs`, `assets/fonts/Inter-Bold.ttf` (delete), `tools/parity-check.mjs` (foundation list).

Audit 04 (title bar, landed: 1 visible, 5 minor) is folded into this task. Its tests:
- `window_glyphs_fill_the_10px_box_at_1px`: minimize line 10 px, maximize square 10 px, close X 10 px, all 1 px strokes, not the 24-unit grid with 1.7 px strokes (A04#1).
- `settings_gear_stroke_is_1_13px_round_caps`: 1.7 × 16/24 with round caps (L629, A04#2).
- `titlebar_buttons_fade_hover_150ms`: background and ink over DUR_FAST ease-out (L136, A04#3).
- Then the rest of A04's verified rows.

**Interfaces:** Produces `tokens::Weight::Bold` that resolves to the `inter-600` face (the variant stays, so callers compile unchanged). `widgets::tile` and `Icon::{Activity, Goal}` keep their signatures.

- [ ] Tests first, in theme.rs and widgets.rs tests:
  - `bold_renders_as_semibold`: `Weight::Bold.family()` lays out with the same glyph advance as `SemiBold`.
  - `tile_is_uppercase_600_with_border`: "fortnite" paints "F", uses `font(ctx, 13.0, SemiBold)` (`round(32*.42)`), with a 1 px `t.border` stroke and radius 4 (L231–234, JS L757).
  - `activity_icon_matches_prototype_path`: segments `M4 7h16 M4 12h10 M4 17h13` (L734, A06#4).
  - `goal_icon_arc_runs_0_to_315`: the arc ends at (20,12) (A13#7).
- [ ] Implement:
  - Map Bold to `inter-600` and delete `Inter-Bold.ttf`, saving about 213 KB (A01#1, A03#13).
  - Update `parity-check.mjs` foundation to require Regular/Medium/SemiBold only.
  - Uppercase and SemiBold tile glyph with border; Activity path; clock arc.
- [ ] Rejected, don't do: mono order (Chromium on Windows has no `ui-monospace`, so Cascadia Mono is right, A01#2); mono weights 500/600 (no static faces; keep regular and document).
- [ ] Gate, then commit `fix(ui): CSS 700 renders as Inter 600; prototype tile and icon glyphs`.

### Task 2: Search, list, icon art, skeletons, list keys

**Files:** `src/ui/list.rs`, `src/ui/thumbnails.rs`, `src/ui/mod.rs` (`art` fn only), `src/app.rs` (`handle_keys` search keys only).

**Interfaces:**
- Consumes `motion::pulse(ui) -> f32` and `motion::Leg`.
- Produces `list::show_with_field_width(ui, state, t, scroll_to, field_width, wide: bool)`, where `wide` selects the field fill. Task 8 passes `true`.

- [ ] Tests first:
  - `loading_count_uses_ellipsis`: "Loading games…" (L658, A08#2).
  - `list_hint_is_portrait_only` (L562–563, A08#1).
  - `wide_search_field_fill_is_bg`: portrait surface, wide bg (L190, A08#3).
  - `kbd_bottom_border_is_2px_exact` (A08#11).
  - `row_fill_fades_150ms` (L220, A09#4).
  - `live_dot_has_running_tooltip` (JS L865, A09#5).
  - `row_content_is_inset_by_border_box`: art at row.left+9, dot centre at row.right−13 (A09#7).
  - `row_text_uses_css_leading`: name 21 px, sub 15.6 px (A09#8).
  - `failed_load_count_is_empty`: no "0 games" (A08#10).
  - `retry_is_btn_sm`: 13 px, SemiBold, 0.02em (A03#12).
  - `icon_fades_in_180ms`: `fadein .18s`, L229/L798 (A09#2).
  - `slash_and_ctrl_k_wait_for_catalog` (L1322, A08#6).
  - `escape_clears_search_and_keeps_caret` (L1333, A08#8).
- [ ] Audit 10 (landed). A10 visible #1 (art slot) was already done by `fb62190`. Tests:
  - `loading_skeleton_uses_the_bled_row_geometry`: art at x 16 like real rows; bar 70 % of the bled text column, 227 px at 400 px (A10#2).
  - `auto_hiding_scrollbar_helper_is_shared`: produces `pub(crate) fn auto_scrollbar(ui: &mut Ui, area_rect: Rect, t: Tokens, id: Id) -> ScrollStyle` with the 14/45/100 % states, a reserved track and 150/250 ms fades. Tasks 4, 6 and 8 apply it to the run list, log and detail (A10#3).
- [ ] Owner request 2026-12-01, mirroring the prototype change `renderRows`/`skelRow`/`revealVisible`. Tests:
  - `rows_are_skeletons_until_scroll_pauses`: a row that comes into view while scrolling paints the art slot plus two pulsing bars inside the 21 px name and 15.6 px genre line boxes. 90 ms after the scroll stops, only on-screen rows get title, genres and icon, with a 180 ms fade-in. `show_rows` overscan rows stay skeletons.
  - `search_results_are_skeletons_until_typing_pauses`: 180 ms; the count updates at once; the selected game's row is never a skeleton.
  - `skeleton_row_keeps_accessible_name_and_busy`: label = game name, busy = true.
  - `placeholders_step_to_selected_on_hover`: bars and art slot use `t.selected` while the row is hovered, because hover = muted in light.
  - `revealed_rows_stay_loaded_until_the_search_changes`: scrolling back to a loaded row shows it at once; a new term clears the loaded set (prototype `shownRows`).
  - `reveal_deadline_only_moves_later`: a scroll event (90 ms) during a pending search reveal (180 ms) doesn't shorten it (prototype `scheduleIcons`/`revealDue`).
  - `reduced_motion_placeholders_are_static`: no pulse, no fade-in; rows still fill in after the pause.
  - `skeleton_bar_widths_vary_by_game`: name bar 45 % + (id mod 40), genre bar 28 % + (id mod 24), from the last three digits of the id (prototype `skelRow`).
- [ ] Implement each item. Magnifier handle gets round caps (A08#12). Ctrl+F stays: the C# app has it and `ui_tests` asserts it. Record that as a deliberate divergence in the commit.
- [ ] Rejected: skeleton "darkens toward black" (A09#3). `gamma_multiply` scales premultiplied alpha, so it already fades toward the canvas.
- [ ] Gate, then commit `fix(ui): list, search and icon-slot parity from the audit`.

### Task 3: Island, play, goal picker and goal menu

**Files:** `src/ui/island.rs`.

**Interfaces:** Unchanged. Clicking "N running" still sets `state.running_open = true`; Task 8 consumes it in the wide layout.

- [ ] Tests first:
  - `countdown_is_always_hh_mm_ss`: "00:14:58 left" (A12#1).
  - `running_count_is_a_chip`: surface fill, padding 0 8, r 8, hover muted/hover-fg, caption "Show running games", pop on change (A12#2).
  - `reduced_motion_eq_bars_are_all_10px` (A12#3).
  - `quest_track_is_a_progressbar`: label "Local quest time goal", values "N% of M minutes" / "No local time goal set" (L677, L1011, A12#4).
  - `quest_fill_eases_200ms` (A12#6).
  - `goal_menu_rows_are_flush_40px`: menu 299 px tall, item spacing 0 (A13#1).
  - `focus_ring_only_for_keyboard_focus`: menu rows, picker and play (A13#2).
  - `goal_picker_is_54px_idle`: padding 0 8 0 12, gap 4 (L482, A13#3).
  - `duration_label_uses_text_colour` (A13#4).
  - `picker_icons_hover_and_open_colours` (L481, A13#5).
  - `menu_row_fill_fades_150ms` (A13#6).
  - `long_duration_grows_the_picker`: "10080 min" never under the chevron (A13#8).
  - `state_line_and_picker_letter_spacing`: 0.01 and 0.02em (A03#7, #11).
- [ ] Audit 11 (landed). Tests:
  - `play_stop_glyphs_use_the_16_viewbox_paths`: triangle ≈ 9.56 × 11.25, square ≈ 10.13 at 18 px; paint via the `widgets.rs` path (L935–936, A11#1).
  - `now_stack_is_centred_in_a_40px_box`: name cap-top ≈ 19 px below the island top border (L351–352, A11#2).
  - `island_is_66px_border_box`: 8 + 48 + 8 padding plus two 1 px borders. This corrects the earlier 64 px ruling (A11).
  - `portrait_island_gap_is_4px`: `@media (max-width: 650px)`, L526 (A11).
  - `count_chip_sizes_to_its_text`: no hard-coded 64 px (A11).
  - `play_focus_ring_offset_3px` (A11).
  - `disabled_play_keeps_border` (A11).
  - The wide island height is already fixed by `c41a458`; the audit measured a stale capture.
- [ ] Implement.
- [ ] Gate, then commit `fix(ui): island and goal menu parity from the audit`.

### Task 4: Portrait Running drawer and rail

**Files:** `src/ui/drawer.rs`.

**Interfaces:** Produces `drawer::running_emptied(ctx) -> bool`, true on the frame the last row disappears. Task 8 uses it to close the wide Running pane.

- [ ] Tests first:
  - `drawer_closes_when_last_game_stops`, with focus going to the search box (L1271, A15#1).
  - `chevron_is_18px_with_hover_fg_and_r8_chip` (L478–481, A15#3/#10, A03#1).
  - `pulse_dot_uses_shared_pulse`: 0.5–1.0 via `motion::pulse` (A15#4).
  - `count_sits_8px_before_collapse`: padding 0 12 0 16, gap 8 (A15#5).
  - `empty_state_starts_40px_below_header` (A15#6).
  - `scrim_fades_on_its_own_200ms_leg` (A15#7).
  - `row_geometry_matches_css`: 62 px row, name centre 22.5, timer 41.5, text–Stop gap 12, Stop ≈ 54 px (A15#8).
  - `stop_has_letter_spacing_and_press_offset` (A15#11, A03#6).
  - `rows_ring_only_on_keyboard_focus` (A15#12).
  - `escape_during_close_is_ignored` (A15#13).
- [ ] Rejected: no caption on `›` (A15#2). `button[aria-label]` gets a caption (L1366, L684).
- [ ] Audit 16 (landed, 0 visible / 10 minor). Tests:
  - `rail_divider_spans_44px`: 2 px inset, L556 (A16#1).
  - `selected_rail_icon_has_only_the_box_shadow_ring`: 2 px surface plus 2 px fg, no extra 1 px border frame (L561, A16#2).
  - `rail_button_hover_is_r8_with_hover_fg_icon` (L478/481, A16#3).
  - Then the rest of A16's verified rows (#4–#10).
- [ ] Gate, then commit `fix(ui): running drawer parity from the audit`.

### Task 5: Settings and custom duration dialog

**Files:** `src/ui/settings.rs`.

**Interfaces:** Produces `settings::show(…, wide: bool)`, selecting the portrait or wide typesetting. Task 8 passes the flag from `ui::draw`.

- [ ] Tests first:
  - `custom_goal_opens_without_animation` (L588–607, A14#1).
  - `custom_goal_ignores_scrim_click` (A14#2).
  - `minutes_field_shows_focus_ring` (L91, A14#3).
  - `invalid_minutes_show_message_below_field`. Copy follows the browser's validation text: "Please fill out this field.", "Value must be greater than or equal to 1.", "Value must be less than or equal to 10080.". Below the field, with an icon, no layout jump (DESIGN.md §8, A14#4).
  - `custom_goal_is_a_named_dialog_with_labelled_input`: "Custom duration", "Minutes" (A14#6).
  - `buttons_ease_fill_and_press_1px` (L266–270, A14#7).
  - `wide_settings_typesetting`: title 24 px/1.2, no tracking; descriptions 13 px, margin-top 4 (L609, L613, A03#2).
- [ ] Rejected: number-field stepper (A14#5). A browser artefact with no prototype design.
- [ ] Audit 17 (landed: 2 visible, 6 minor). Tests:
  - `setting_row_titles_inherit_text_colour`: `#settingsDialog { color: var(--text) }` (L585), and `.setting-row strong` has no colour (L618). Dark 172,177,185; light 71,85,105. The p2 reference PNG predates this CSS (A17#1).
  - `wide_settings_dialog_geometry`: 440 px wide, 24 px padding, 16 px rows, segmented picker beside its label, title 24 px; the `.portrait` overrides apply only below 880 px (L119–126, L585–626, A17#2). This merges with `wide_settings_typesetting`.
  - `close_button_ring_and_caption_only_on_keyboard_focus`: a dialog opened with the mouse shows neither; Tab shows both (A17#3).
  - Then the rest of A17's verified rows.
- [ ] Gate, then commit `fix(ui): settings and custom duration parity from the audit`.

### Task 6: Status bar, activity log, update card, toast lifecycle

**Files:** `src/ui/statusbar.rs`, `src/state.rs` (`NOTICE_TTL` and toast expiry only).

**Interfaces:** Produces `statusbar::show(ui, state, t, wide: bool)` for the 32 px bar and 168 px log in wide mode.

- [ ] Tests first:
  - `wide_status_bar_is_32px_portrait_44` (L103, L570, A18#3).
  - `wide_activity_log_is_168px` (A06#3).
  - `activity_opens_and_closes_200ms_ease`: CSS `ease`, (.25,.1,.25,1) (L385, A06#5/#9).
  - `wide_update_notice_follows_status_text`: order conn, update, spacer, reset, activity (A06#6).
  - `update_card_has_two_shadows` (L440, A06#7).
  - `update_card_moves_and_returns_focus` (L1420–1423, A06#8).
  - `toast_lines_are_21px` (A07#2).
  - `info_toast_fades_out_before_it_is_cleared`: state keeps the notice for 2.2 + 0.18 s (A07#3).
- [ ] Owner decision, default kept: the update card's downloading/ready states (A06#1/#2). The prototype simulates a download. The app has no updater, so Install opens the releases page. DESIGN.md forbids showing a success that didn't happen. Don't implement fake progress.
- [ ] Audit 05 (landed: 4 visible, 4 minor). Tests follow the script's `setListStatus` states verbatim, and `state.rs` may expose the list-status enum it needs:
  - `startup_reads_connecting_with_text_dot`: "Connecting to Discord…" with a static `--text` dot, not "Checking Discord for new games…" pulsing (A05#1).
  - `saved_list_state_is_reachable`: "Saved game list · Check for new games" until the first successful check, with the prototype's dot colour (A05#2).
  - `wide_label_shows_checked_ago`: "· checked {ago}" in wide; portrait moves it into the caption (L568, A05#3).
  - `new_games_state_renders`: "N new games added" (A05#3).
  - Then the rest of A05's verified rows.
- [ ] Gate, then commit `fix(ui): status bar, activity and toast parity from the audit`.

### Task 7: Captions

**Files:** `src/ui/caption.rs`.

**Interfaces:** Unchanged.

- [ ] Test first: `caption_stays_above_and_clamps_x`. Keep it above unless there's no room above; only clamp x inside the window. Example: "Collapse running games" sits at about y 19–42 in a 400×640 window (script `showCaption` L1368–1376, A07#1).
- [ ] Implement with a custom `Area` instead of `Tooltip`'s best-align. Append the rest of A07's verified caption rows.
- [ ] Gate, then commit `fix(ui): captions keep the prototype placement`.

### Task 8: Wide layout, detail pane, wide motion, wide skeleton

**Files:** `src/ui/wide.rs`, `src/ui/mod.rs` (dispatch and the `wide` flags to Tasks 2, 5, 6), `src/app.rs` (`handle_keys` dialog gate only).

**Interfaces:**
- Consumes `state.running_open` (Task 3), `drawer::running_emptied` (Task 4), and the `wide` parameters from Tasks 2, 5 and 6.
- Merge order puts Task 8 last, so it compiles against those signatures.

- [ ] Tests first:
  - `wide_running_count_opens_pane_and_keys_still_work`: the flag is consumed and cleared; `/` focuses search afterwards (A18#1, A20).
  - `wide_pane_closes_when_last_game_stops` (L1271).
  - `pane_width_animates_240ms_body_150ms_rail_80ms_delay`: no transition while dragging (L151–171, A18#2).
  - `reset_button_and_gutter_positions`: reset at [right−80, right−52] × [bottom−28, bottom−4]; gutter x = running.left−5 (A18#6/#8).
  - `gutter_drag_indicator_and_clamp`: opacity 1 and 2 px while dragging, 120 ms hover delay; clamp to the displayed cap starting from the displayed value (A18#5/#7).
  - `collapsed_running_rail_parity`: 44 px buttons on a 48 px pitch, border-top, hover fill, aria-current ring, all games, click selects; aria "Expand running games, N running", caption "Running games · N"; gutters orientation vertical (A18#4/#10/#14).
  - `breakpoint_crossing_reapplies_panel_rules`: library opens; Running opens if games are running and auto-open is on; width measured as `available_width() − 2` (A18#11/#12).
  - `pane_body_keeps_240px_min` (A18#15).
  - `wide_stop_button_and_running_header`: hover stroke `t.text`, ≈ 52 px; "RUNNING" 0.08em; chevrons 18 px with hover-fg (A18#9/#13/#16, A03#3).
  - `wide_running_rows_animate`: rise, leave, FLIP and bump as in the drawer (A20).
  - `detail_enters_with_stagger`: 200 ms fade and 6 px rise, children delayed 30/60 ms (L252–255, A20).
  - `detail_typography`: name 28 px/1.15 −0.015em; status 0.01em; badges 0.02em (A03#8–#10).
  - `detail_shows_skeleton_while_catalog_loads`: a selected or remembered game while `catalog` is loading renders a 64 px art slot, a 28 px title bar, two tag bars and two file-row bars in the final geometry, with no layout shift on arrival (DESIGN.md §10).
- [ ] Audit 19 (landed). Tests, all with egui `item_spacing`/`interact_size` zeroed inside the detail pane:
  - `files_section_starts_at_css_offset`: h3 line box 11 px, no extra 8 px gaps; heading ink ≈ y 201, box top ≈ 221.7 at 1280×800 (A19#1).
  - `file_rows_are_css_height`: rows ≈ 39.7 px; box ≈ 79.4 px for two rows; separator 19/20 px around the text (A19#2).
  - `blank_state_steps_on_36px_pitch`: block ≈ 175 px (A19#3).
  - Then the rest of A19's verified rows (#4–#16).
- [ ] Gate, then commit `fix(ui): wide layout, detail and wide motion parity from the audit`.

### Task 9: Integrate, verify and report

**Files:** `docs/native-ui/results.md`, `docs/native-ui/GATES.md`, `docs/native-ui/parity/after-audit/**`.

- [ ] Merge `fx/1` through `fx/8` into `feature/native-ui` in order: 1, 2, 7, 3, 4, 5, 6, 8. Resolve conflicts by hand; never with a whole-file `--theirs`.
- [ ] Run the gate plus `node tools/parity-check.mjs foundation` (with Task 1's list) and `node tools/parity-check.mjs artifacts`.
- [ ] Run the release build, `tools/capture.ps1 -Parity` and `-NativeUI` 3×, and `tools/compare.ps1`. The controller checks p1–p6 dark and light, the wide shots, and the loading shots (list skeleton, icon slots, detail skeleton).
- [ ] Recheck by eye every row marked visible in the 20 reports.
- [ ] Update `results.md`: exe size should drop by about 213 KB without Inter-Bold. Update the G1–G7 evidence.
- [ ] Commit `docs(native-ui): parity audit fixes, captures and metrics`.

---

## Pending audits (fold in when they land, before dispatching the owning task)

| Audit | Owning task |
|---|---|
| 04 title bar | Task 1 (folded in; Task 1 now owns `titlebar.rs`) |
| 05 status bar | Task 6 (folded in) |
| 10 list states | Task 2 (folded in; scrollbar helper used by Tasks 4, 6, 8) |
| 11 island layout | Task 3 (folded in) |
| 16 running rail | Task 4 (folded in; the wide rail stays in Task 8) |
| 17 settings | Task 5 (folded in) |
| 19 wide detail | Task 8 (folded in) |

## Already done (for the record)

- The icon `.art-slot` skeleton (`fb62190`, merged as `fd0dce0`).
- The list skeleton (Task B).
- Ambient loops at 20 fps, only while focused (`dd89bd3`).
