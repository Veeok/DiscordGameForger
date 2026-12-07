//! Native portrait surface; all game actions still go through AppState.
pub mod caption;
mod drawer;
mod island;
mod list;
mod motion;
mod settings;
mod statusbar;
#[cfg(test)]
pub(crate) mod test_support;
pub mod thumbnails;
mod titlebar;
// The foundation publishes the whole token table; the component tasks consume it.
#[allow(dead_code)]
pub mod tokens;
mod wide;
mod widgets;

pub(crate) use statusbar::card_open as update_card_open;
pub(crate) use wide::is_wide_content;

use crate::{app::LogView, prefs::Appearance, state::AppState};
use eframe::egui::{self, Frame, Id};
use tokens::Tokens;

pub fn draw(
    ui: &mut egui::Ui,
    state: &mut AppState,
    logs: &mut LogView,
    scroll_to: Option<usize>,
    focus_search: bool,
) {
    thumbnails::begin_frame(ui.ctx());
    // `:focus-visible` follows every key and pointer press, including the ones on
    // frames where no ring is painted (the click that opens a dialog).
    widgets::focus_visible(ui.ctx());
    resize_edges(ui.ctx());
    let wanted = match state.prefs.theme {
        Appearance::System => ui
            .ctx()
            .input(|i| i.raw.system_theme == Some(egui::Theme::Dark)),
        Appearance::Dark => true,
        Appearance::Light => false,
    };
    // The prototype reveals a theme change with a circle growing out of the
    // control that asked for it, so the flip waits a frame for the old pixels.
    let dark = motion::theme(ui.ctx(), wanted);
    let t = Tokens::new(dark);
    // Cache the OS setting, rather than entering Win32 for every painted row.
    let os_motion = ui.ctx().data_mut(|d| {
        *d.get_temp_mut_or_insert_with(
            Id::new("system-reduced-motion"),
            crate::platform::reduced_motion,
        )
    });
    t.style(
        ui.style_mut(),
        dark,
        state.prefs.motion_seconds(0.2, os_motion),
    );
    let theme_key = Id::new("native-applied-theme");
    let mode = (dark, state.prefs.reduce_motion || os_motion);
    if ui.ctx().data(|d| d.get_temp::<(bool, bool)>(theme_key)) != Some(mode) {
        ui.ctx()
            .all_styles_mut(|style| t.style(style, dark, if mode.1 { 0.0 } else { 0.2 }));
        ui.ctx().data_mut(|d| d.insert_temp(theme_key, mode));
    }
    titlebar::show(ui, state, t);
    let wide = is_wide_content(ui.available_width());
    statusbar::show(ui, state, t, wide);
    // Called every frame: the panel collapses over 200 ms after it is closed.
    statusbar::activity(ui, state.activity_open, logs, t, wide);
    if wide {
        wide::show(ui, state, scroll_to, focus_search, t);
    } else {
        // The rail owns its column, so it also paints the strip out when the last
        // game stops; called every frame, it reserves nothing once it is gone.
        drawer::rail(ui, state, t);
        // A rail icon or drawer row brings its game's row into view, even when the
        // selection did not change (`select(g, true)`).
        let follow = if drawer::take_follow(ui.ctx()) {
            state
                .filtered
                .iter()
                .position(|&index| state.game_id(index) == state.selected_game.as_deref())
        } else {
            None
        };
        let scroll_to = scroll_to.or(follow);
        egui::CentralPanel::default()
            // The list runs down to the status bar, under the island (`.list` has no
            // bottom inset; the island sits `bottom: var(--s2)` above the pane edge).
            .frame(Frame::new().fill(t.bg).inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 16,
                bottom: 0,
            }))
            .show(ui, |ui| {
                // Called without a selection too, so the island can play its exit; the
                // fading ghost keeps the rectangle it last had.
                let rect = list::show(ui, state, t, scroll_to).unwrap_or(egui::Rect::ZERO);
                island::show(ui, state, rect, t);
            });
    }
    statusbar::toast(ui.ctx(), state, t);
    // The wide layout has its own Running pane; the drawer is portrait only.
    if state.running_open && !wide {
        drawer::show(ui.ctx(), state, t);
    }
    if state.settings_open {
        settings::show(ui.ctx(), state, t, dark, os_motion, wide);
    }
    if state.custom_goal_open {
        settings::custom_goal(ui.ctx(), state, t);
    }
    if state.close_confirm_open {
        settings::close_confirm(ui.ctx(), state, t);
    }
    // Above every other layer, the outgoing theme covers the window outside the circle.
    motion::paint_theme_reveal(ui.ctx());
}

fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let rect = ctx.content_rect();
    let (position, pressed, maximized) = ctx.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.primary_pressed(),
            i.viewport().maximized.unwrap_or(false),
        )
    });
    if maximized {
        return;
    }
    let Some(p) = position else { return };
    let edge = (
        p.x < rect.left() + 4.0,
        p.x > rect.right() - 4.0,
        p.y < rect.top() + 4.0,
        p.y > rect.bottom() - 4.0,
    );
    let direction = match edge {
        (true, _, true, _) => Some((D::NorthWest, C::ResizeNwSe)),
        (_, true, true, _) => Some((D::NorthEast, C::ResizeNeSw)),
        (true, _, _, true) => Some((D::SouthWest, C::ResizeNeSw)),
        (_, true, _, true) => Some((D::SouthEast, C::ResizeNwSe)),
        (true, _, _, _) => Some((D::West, C::ResizeHorizontal)),
        (_, true, _, _) => Some((D::East, C::ResizeHorizontal)),
        (_, _, true, _) => Some((D::North, C::ResizeVertical)),
        (_, _, _, true) => Some((D::South, C::ResizeVertical)),
        _ => None,
    };
    if let Some((direction, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

/// Game art for `id`, looked up in the catalog (see [`art`]).
fn game_art(ui: &egui::Ui, state: &AppState, rect: egui::Rect, id: &str, name: &str, t: Tokens) {
    let hash = state
        .catalog
        .as_ref()
        .and_then(|c| c.games().iter().find(|g| g.id == id))
        .and_then(|g| g.icon_hash.as_deref());
    art(ui, rect, id, hash, name, t);
}

/// Game art: the cached Discord icon, the pulsing `.art-slot` skeleton while it
/// loads, or the letter tile when there is none (prototype `artHTML`, L759–768).
fn art(ui: &egui::Ui, rect: egui::Rect, id: &str, hash: Option<&str>, name: &str, t: Tokens) {
    art_in(ui, rect, id, hash, name, t, t.muted);
}

/// [`art`] with the slot's resting colour: `--muted`, or `--selected` on a hovered
/// row, whose `--hover` fill would otherwise hide a muted slot in light.
fn art_in(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: &str,
    hash: Option<&str>,
    name: &str,
    t: Tokens,
    slot: egui::Color32,
) {
    match thumbnails::paint(ui, rect, id, hash, t.muted) {
        thumbnails::Art::Painted => {}
        // An off-screen slot is not painted, so its pulse never keeps the app awake.
        thumbnails::Art::Loading if ui.is_rect_visible(rect) => {
            let fill = slot.gamma_multiply(motion::pulse(ui));
            ui.painter().rect_filled(rect, tokens::R_SM, fill);
        }
        thumbnails::Art::Loading => {}
        thumbnails::Art::Missing => widgets::tile(ui, rect, name, t),
    }
}
