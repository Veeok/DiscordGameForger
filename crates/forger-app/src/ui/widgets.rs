use super::tokens::{ON_PRIMARY, PRIMARY, PRIMARY_HOVER, Tokens};
use eframe::egui::{self, Align2, Color32, FontId, Response, Sense, Stroke, Ui, Vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Settings,
    Minimize,
    Maximize,
    Close,
    Running,
    Activity,
    Play,
    Stop,
    Goal,
}

pub fn icon(ui: &Ui, rect: egui::Rect, icon: Icon, color: Color32) {
    let p = ui.painter();
    let at = |x: f32, y: f32| rect.min + egui::vec2(x, y) * (rect.width() / 24.0);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], Stroke::new(1.7, color));
    };
    match icon {
        Icon::Goal => {
            let points: Vec<_> = (0..=32)
                .map(|i| {
                    let angle = -std::f32::consts::FRAC_PI_4
                        + (i as f32 / 32.0) * std::f32::consts::PI * 1.75;
                    at(12.0 + 8.0 * angle.cos(), 12.0 + 8.0 * angle.sin())
                })
                .collect();
            p.add(egui::Shape::line(points, Stroke::new(1.8, color)));
            for (a, b) in [
                ((20.0, 4.0), (20.0, 8.0)),
                ((20.0, 8.0), (16.0, 8.0)),
                ((12.0, 8.0), (12.0, 12.0)),
                ((12.0, 12.0), (14.5, 14.5)),
            ] {
                line(a, b);
            }
        }
        Icon::Close => {
            line((6.0, 6.0), (18.0, 18.0));
            line((18.0, 6.0), (6.0, 18.0));
        }
        Icon::Minimize => line((3.0, 12.0), (21.0, 12.0)),
        Icon::Maximize => {
            p.rect_stroke(
                egui::Rect::from_min_max(at(3.0, 3.0), at(21.0, 21.0)),
                0,
                Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
        }
        Icon::Settings => {
            for (a, b) in [
                ((3.0, 7.0), (10.0, 7.0)),
                ((15.0, 7.0), (21.0, 7.0)),
                ((3.0, 17.0), (6.0, 17.0)),
                ((11.0, 17.0), (21.0, 17.0)),
            ] {
                line(a, b);
            }
            for (x, y) in [(12.5, 7.0), (8.5, 17.0)] {
                p.circle_stroke(at(x, y), rect.width() * 2.5 / 24.0, Stroke::new(1.7, color));
            }
        }
        Icon::Running | Icon::Activity => {
            for (y, end) in [(5.0, 21.0), (11.0, 12.0), (17.0, 9.0)] {
                line((3.0, y), (end, y));
            }
            if matches!(icon, Icon::Running) {
                line((15.0, 10.0), (22.0, 15.0));
                line((22.0, 15.0), (15.0, 20.0));
                line((15.0, 20.0), (15.0, 10.0));
            }
        }
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![at(7.5, 4.5), at(7.5, 19.5), at(20.25, 12.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            p.rect_filled(
                egui::Rect::from_min_max(at(5.25, 5.25), at(18.75, 18.75)),
                2,
                color,
            );
        }
    }
}

pub fn icon_button(ui: &mut Ui, symbol: Icon, label: &str, size: Vec2, t: Tokens) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 4, t.muted);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(2.0),
            4,
            Stroke::new(1.0, t.fg),
            egui::StrokeKind::Inside,
        );
    }
    let glyph_size = if matches!(symbol, Icon::Goal) {
        18.0
    } else {
        16.0
    };
    icon(
        ui,
        egui::Rect::from_center_size(rect.center(), egui::vec2(glyph_size, glyph_size)),
        symbol,
        t.text,
    );
    response.on_hover_text(label)
}

pub fn play(ui: &mut Ui, running: bool, enabled: bool, t: Tokens) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, r) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                enabled,
                if running { "Stop" } else { "Play" },
            )
        });
        ui.painter().circle_filled(
            rect.center(),
            24.0,
            if !enabled {
                t.muted
            } else if r.hovered() {
                PRIMARY_HOVER
            } else {
                PRIMARY
            },
        );
        icon(
            ui,
            egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
            if running { Icon::Stop } else { Icon::Play },
            if enabled { ON_PRIMARY } else { t.text },
        );
        r
    })
    .inner
}

pub fn tile(ui: &Ui, rect: egui::Rect, name: &str, t: Tokens) {
    ui.painter().rect_filled(rect, 4, t.muted);
    let letter = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?');
    let mut buf = [0u8; 4];
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter.encode_utf8(&mut buf),
        FontId::proportional(rect.width() * 0.42),
        t.fg,
    );
}

/// Filled contours from game-spoofer.svg, recolored to the prototype's fg ink.
pub fn app_mark(ui: &Ui, rect: egui::Rect, t: Tokens) {
    let scale = rect.width() / 256.0;
    let at = |x: f32, y: f32| rect.min + egui::vec2(x, y) * scale;
    ui.painter().rect_filled(
        egui::Rect::from_min_max(at(8.0, 8.0), at(248.0, 248.0)),
        56.0 * scale,
        t.fg,
    );
    ui.painter().add(egui::Shape::convex_polygon(
        vec![at(92.0, 70.0), at(92.0, 186.0), at(186.0, 128.0)],
        t.surface,
        Stroke::NONE,
    ));
    ui.painter()
        .circle_filled(at(188.0, 188.0), 28.0 * scale, t.surface);
}

// The settings dialog owns its animated switch (hover shade, 150 ms slide);
// this plain one stays for any other surface that needs a switch.
#[allow(dead_code)]
pub fn switch(ui: &mut Ui, value: &mut bool, label: &str, t: Tokens) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(40.0, 24.0), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, label)
    });
    ui.painter()
        .rect_filled(rect, 12, if *value { PRIMARY } else { t.selected });
    ui.painter().circle_filled(
        egui::pos2(
            rect.left() + if *value { 28.0 } else { 12.0 },
            rect.center().y,
        ),
        8.0,
        if *value { ON_PRIMARY } else { t.text },
    );
    response.on_hover_text(label)
}
