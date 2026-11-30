//! The search field, the games list, its loading skeleton and its empty state
//! (CSS `.search`…`.skel`, L186–245).

use eframe::egui::{self, Align, Id, Label, Layout, Margin, RichText, ScrollArea, Sense, TextEdit};

use super::tokens::Tokens;
use super::{thumbnails, widgets};
use crate::app::{SEARCH_ID, SEARCH_LABEL};
use crate::state::AppState;

/// Draws the search field and the list. Returns the rectangle the island may be
/// drawn over when a game is selected, so `ui::draw` can compose the two.
pub fn show(
    ui: &mut egui::Ui,
    state: &mut AppState,
    t: Tokens,
    scroll_to: Option<usize>,
) -> Option<egui::Rect> {
    let search = ui.add_sized(
        [ui.available_width(), 40.0],
        TextEdit::singleline(&mut state.query)
            .id(Id::new(SEARCH_ID))
            .hint_text("Search games   /")
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(12, 8)),
    );
    ui.ctx()
        .accesskit_node_builder(search.id, |node| node.set_label(SEARCH_LABEL));
    if search.changed() {
        state.apply_query();
    }
    ui.label(
        RichText::new(format!("{} games", state.count_text()))
            .size(12.0)
            .color(t.text),
    );
    let bounds = ui.max_rect();
    let selected = state.selected_game.is_some();
    let height = (ui.available_height() - if selected { 88.0 } else { 0.0 }).max(48.0);
    if !state.loading && !state.filtered.is_empty() {
        let list = ScrollArea::vertical()
            .id_salt("native-games")
            .max_height(height)
            .auto_shrink([false, false])
            .show_rows(ui, 48.0, state.filtered.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut clicked = None;
                for position in range {
                    let index = state.filtered[position];
                    let name = state.game_name(index);
                    crate::theme::ensure_cjk(ui.ctx(), name);
                    let selected = state.selected_game.as_deref() == state.game_id(index);
                    let (rect, r) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 48.0),
                        Sense::click(),
                    );
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            name,
                        )
                    });
                    if selected || r.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            8,
                            if selected { t.selected } else { t.muted },
                        );
                    }
                    let art = egui::Rect::from_min_size(
                        rect.min + egui::vec2(8.0, 8.0),
                        egui::vec2(32.0, 32.0),
                    );
                    let game = state.catalog.as_ref().and_then(|c| c.get(index));
                    if !game
                        .is_some_and(|g| thumbnails::paint(ui, art, &g.id, g.icon_hash.as_deref()))
                    {
                        widgets::tile(
                            ui,
                            egui::Rect::from_min_size(
                                rect.min + egui::vec2(8.0, 8.0),
                                egui::vec2(32.0, 32.0),
                            ),
                            name,
                            t,
                        );
                    }
                    let text_rect = egui::Rect::from_min_max(
                        rect.min + egui::vec2(52.0, 4.0),
                        rect.max - egui::vec2(16.0, 0.0),
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(text_rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    child.spacing_mut().item_spacing.y = 0.0;
                    child.add(
                        Label::new(RichText::new(name).size(14.0).color(t.fg))
                            .truncate()
                            .selectable(false),
                    );
                    child.label(RichText::new("Game").size(12.0).color(t.text));
                    if state.game_id(index).is_some_and(|id| state.is_running(id)) {
                        ui.painter().circle_filled(
                            egui::pos2(rect.right() - 8.0, rect.center().y),
                            4.0,
                            t.fg,
                        );
                    }
                    if scroll_to == Some(position) {
                        r.scroll_to_me(Some(Align::Center));
                    }
                    if r.on_hover_text(name).clicked() {
                        clicked = Some(index);
                    }
                }
                if let Some(index) = clicked {
                    state.select_game(index);
                }
            });
        thumbnails::note_scroll(ui.ctx(), list.state.offset.y);
    }
    if state.loading {
        ui.label(crate::state::LOADING_TEXT);
        for _ in 0..7 {
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 48.0), Sense::hover());
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.min + egui::vec2(8.0, 8.0), egui::vec2(32.0, 32.0)),
                4,
                t.muted,
            );
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    r.min + egui::vec2(52.0, 18.0),
                    egui::vec2(r.width() * 0.6, 12.0),
                ),
                4,
                t.muted,
            );
        }
    } else if state.filtered.is_empty() {
        ui.label(format!("No games match “{}”", state.query.trim()));
        ui.label("Try the name shown in your Discord quest.");
        if state.can_retry() && ui.button("Retry").clicked() {
            state.retry_catalog();
        }
    }
    selected.then(|| {
        egui::Rect::from_min_size(
            egui::pos2(bounds.left(), bounds.bottom() - 66.0),
            egui::vec2(bounds.width(), 66.0),
        )
    })
}
