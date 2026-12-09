use super::tokens::{self, Tokens, Weight};
use eframe::egui::epaint::RectShape;
use eframe::egui::{self, Color32, Pos2, Shape, Stroke, Ui};

#[derive(Clone, Copy)]
pub enum Icon {
    Settings,
    Minimize,
    Maximize,
    Close,
    /// The dialog close X: `m6 6 12 12M18 6 6 18` on the 24 grid.
    CloseDialog,
    Running,
    Activity,
    /// `#resetWidths`: a frame split into three columns.
    Columns,
    Goal,
}

pub fn icon(ui: &Ui, rect: egui::Rect, icon: Icon, color: Color32) {
    ui.painter().extend(icon_shapes(rect, icon, color));
}

/// A stroke between two points of an icon's grid.
type Segment = ((f32, f32), (f32, f32));

/// One straight stroke. `round` is SVG `stroke-linecap: round`, which egui has no
/// option for, so each end gets a dot of half the stroke width.
fn stroke_line(out: &mut Vec<Shape>, a: Pos2, b: Pos2, width: f32, color: Color32, round: bool) {
    out.push(Shape::line_segment([a, b], Stroke::new(width, color)));
    if round {
        out.extend([a, b].map(|p| Shape::circle_filled(p, width / 2.0, color)));
    }
}

/// The shapes of `icon` in `rect`, from the prototype's inline SVGs. The window
/// controls use `viewBox 0 0 10 10` with the default 1-unit stroke; the rest use
/// a 24-unit grid. Stroke widths are in grid units, so they scale with the box.
pub fn icon_shapes(rect: egui::Rect, icon: Icon, color: Color32) -> Vec<Shape> {
    let grid = match icon {
        Icon::Minimize | Icon::Maximize | Icon::Close => 10.0,
        _ => 24.0,
    };
    let unit = rect.width() / grid;
    let at = |(x, y): (f32, f32)| rect.min + egui::vec2(x, y) * unit;
    let mut out = Vec::new();
    // Open strokes with round caps (and round joins, which the end dots also cover).
    let caps = |out: &mut Vec<Shape>, segments: &[Segment], width: f32| {
        for &(a, b) in segments {
            stroke_line(out, at(a), at(b), width * unit, color, true);
        }
    };
    match icon {
        Icon::Goal => {
            // `M20 12a8 8 0 1 1-2.34-5.66`: clockwise from 0° round to 315°.
            let points: Vec<_> = (0..=32)
                .map(|i| {
                    let angle = (i as f32 / 32.0) * std::f32::consts::PI * 1.75;
                    at((12.0 + 8.0 * angle.cos(), 12.0 + 8.0 * angle.sin()))
                })
                .collect();
            let (first, last) = (points[0], points[points.len() - 1]);
            out.push(Shape::line(points, Stroke::new(1.8 * unit, color)));
            out.extend([first, last].map(|p| Shape::circle_filled(p, 0.9 * unit, color)));
            // `M20 4v4h-4` and `M12 8v4l2.5 2.5`.
            caps(
                &mut out,
                &[
                    ((20.0, 4.0), (20.0, 8.0)),
                    ((20.0, 8.0), (16.0, 8.0)),
                    ((12.0, 8.0), (12.0, 12.0)),
                    ((12.0, 12.0), (14.5, 14.5)),
                ],
                1.8,
            );
        }
        Icon::Close => {
            for (a, b) in [((0.0, 0.0), (10.0, 10.0)), ((10.0, 0.0), (0.0, 10.0))] {
                stroke_line(&mut out, at(a), at(b), unit, color, false);
            }
        }
        Icon::CloseDialog => {
            caps(
                &mut out,
                &[((6.0, 6.0), (18.0, 18.0)), ((18.0, 6.0), (6.0, 18.0))],
                1.7,
            );
        }
        Icon::Columns => {
            // `<rect x="3" y="5" width="18" height="14" rx="2"/>`, stroked on its path.
            out.push(Shape::rect_stroke(
                egui::Rect::from_min_max(at((3.0, 5.0)), at((21.0, 19.0))),
                2.0 * unit,
                Stroke::new(1.7 * unit, color),
                egui::StrokeKind::Middle,
            ));
            caps(
                &mut out,
                &[((9.0, 5.0), (9.0, 19.0)), ((15.0, 5.0), (15.0, 19.0))],
                1.7,
            );
        }
        Icon::Minimize => stroke_line(
            &mut out,
            at((0.0, 5.0)),
            at((10.0, 5.0)),
            unit,
            color,
            false,
        ),
        Icon::Maximize => out.push(Shape::rect_stroke(
            egui::Rect::from_min_max(at((0.5, 0.5)), at((9.5, 9.5))),
            0,
            Stroke::new(unit, color),
            egui::StrokeKind::Middle,
        )),
        Icon::Settings => {
            // `M3 7h7m5 0h6M3 17h3m5 0h10` and two r=2.5 circles, stroke 1.7, round caps.
            caps(
                &mut out,
                &[
                    ((3.0, 7.0), (10.0, 7.0)),
                    ((15.0, 7.0), (21.0, 7.0)),
                    ((3.0, 17.0), (6.0, 17.0)),
                    ((11.0, 17.0), (21.0, 17.0)),
                ],
                1.7,
            );
            for c in [(12.5, 7.0), (8.5, 17.0)] {
                out.push(Shape::circle_stroke(
                    at(c),
                    2.5 * unit,
                    Stroke::new(1.7 * unit, color),
                ));
            }
        }
        Icon::Running => {
            // `M3 5h18M3 11h9M3 17h6m6-7 7 5-7 5z`.
            caps(
                &mut out,
                &[
                    ((3.0, 5.0), (21.0, 5.0)),
                    ((3.0, 11.0), (12.0, 11.0)),
                    ((3.0, 17.0), (9.0, 17.0)),
                    ((15.0, 10.0), (22.0, 15.0)),
                    ((22.0, 15.0), (15.0, 20.0)),
                    ((15.0, 20.0), (15.0, 10.0)),
                ],
                1.7,
            );
        }
        Icon::Activity => {
            // `M4 7h16M4 12h10M4 17h13` (the log toggle, not the running playlist).
            caps(
                &mut out,
                &[
                    ((4.0, 7.0), (20.0, 7.0)),
                    ((4.0, 12.0), (14.0, 12.0)),
                    ((4.0, 17.0), (17.0, 17.0)),
                ],
                1.7,
            );
        }
    }
    out
}

pub fn tile(ui: &Ui, rect: egui::Rect, name: &str, t: Tokens) {
    ui.painter().extend(tile_shapes(ui.ctx(), rect, name, t));
}

/// `.tile` (L231–234): muted fill, 1 px border, r-sm, and the name's first letter or
/// digit upper-cased in Inter 600 at `round(size × .42)` (script `tile()`).
pub fn tile_shapes(ctx: &egui::Context, rect: egui::Rect, name: &str, t: Tokens) -> Vec<Shape> {
    let letter: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .collect();
    let font = tokens::font(ctx, (rect.width() * 0.42).round(), Weight::SemiBold);
    let galley = ctx.fonts_mut(|fonts| fonts.layout_no_wrap(letter, font, t.fg));
    vec![
        Shape::Rect(RectShape::new(
            rect,
            tokens::R_SM,
            t.muted,
            Stroke::new(1.0, t.border),
            egui::StrokeKind::Inside,
        )),
        Shape::galley(rect.center() - galley.size() / 2.0, galley, t.fg),
    ]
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

/// `:focus-visible`, the way a browser decides it: a key press arms the focus rings,
/// a pointer press disarms them, and the last of the two is remembered.
pub fn focus_visible(ctx: &egui::Context) -> bool {
    let id = egui::Id::new("focus-visible");
    let latest = ctx.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            egui::Event::Key { pressed: true, .. } => Some(true),
            egui::Event::PointerButton { pressed: true, .. } => Some(false),
            _ => None,
        })
    });
    match latest {
        Some(visible) => {
            ctx.data_mut(|data| data.insert_temp(id, visible));
            visible
        }
        None => ctx.data(|data| data.get_temp(id)).unwrap_or(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, Rect, Shape, pos2, vec2};

    const INK: Color32 = Color32::WHITE;

    fn square(size: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(size, size))
    }

    /// Every straight stroke: its two ends and its width.
    fn segments(shapes: &[Shape]) -> Vec<([Pos2; 2], f32)> {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::LineSegment { points, stroke } => Some((*points, stroke.width)),
                _ => None,
            })
            .collect()
    }

    fn near(a: Pos2, b: Pos2) -> bool {
        a.distance(b) < 0.01
    }

    fn has_segment(shapes: &[Shape], a: Pos2, b: Pos2, width: f32) -> bool {
        segments(shapes).iter().any(|([p, q], w)| {
            ((near(*p, a) && near(*q, b)) || (near(*p, b) && near(*q, a)))
                && (w - width).abs() < 0.01
        })
    }

    /// A round line cap: a filled dot of half the stroke width on the end point.
    fn has_round_cap(shapes: &[Shape], at: Pos2, width: f32) -> bool {
        shapes.iter().any(|shape| match shape {
            Shape::Circle(c) => {
                near(c.center, at) && (c.radius - width / 2.0).abs() < 0.01 && c.fill == INK
            }
            _ => false,
        })
    }

    #[test]
    fn dialog_close_uses_the_24_grid_x() {
        // `.settings-action svg { 18px; stroke-width: 1.7; stroke-linecap: round }`
        // with `<path d="m6 6 12 12M18 6 6 18"/>` on a 24 grid.
        let r = square(18.0);
        let unit = 18.0 / 24.0;
        let close = icon_shapes(r, Icon::CloseDialog, INK);
        let at = |x: f32, y: f32| pos2(x * unit, y * unit);
        assert_eq!(segments(&close).len(), 2, "{close:?}");
        assert!(has_segment(
            &close,
            at(6.0, 6.0),
            at(18.0, 18.0),
            1.7 * unit
        ));
        assert!(has_segment(
            &close,
            at(18.0, 6.0),
            at(6.0, 18.0),
            1.7 * unit
        ));
        for end in [at(6.0, 6.0), at(18.0, 18.0), at(18.0, 6.0), at(6.0, 18.0)] {
            assert!(has_round_cap(&close, end, 1.7 * unit), "{end:?}");
        }
    }

    #[test]
    fn reset_glyph_uses_the_24_grid() {
        // `<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M9 5v14M15 5v14"/>`,
        // stroke 1.7 with round caps, in the 16 px `.icon-btn svg`.
        let unit = 16.0 / 24.0;
        let at = |x: f32, y: f32| pos2(x * unit, y * unit);
        let glyph = icon_shapes(square(16.0), Icon::Columns, INK);
        assert!(
            glyph.iter().any(|shape| matches!(shape, Shape::Rect(rect)
                if (rect.rect.min - at(3.0, 5.0)).length() < 0.01
                    && (rect.rect.max - at(21.0, 19.0)).length() < 0.01
                    && (rect.stroke.width - 1.7 * unit).abs() < 0.01
                    && rect.stroke_kind == egui::StrokeKind::Middle)),
            "{glyph:?}"
        );
        for x in [9.0, 15.0] {
            assert!(
                has_segment(&glyph, at(x, 5.0), at(x, 19.0), 1.7 * unit),
                "{glyph:?}"
            );
            assert!(has_round_cap(&glyph, at(x, 19.0), 1.7 * unit));
        }
    }

    #[test]
    fn window_glyphs_fill_the_10px_box_at_1px() {
        // `.win-btn svg { 10px }` with `viewBox 0 0 10 10` and the default 1-unit stroke.
        let r = square(10.0);
        let min = icon_shapes(r, Icon::Minimize, INK);
        assert!(
            has_segment(&min, pos2(0.0, 5.0), pos2(10.0, 5.0), 1.0),
            "{min:?}"
        );
        let close = icon_shapes(r, Icon::Close, INK);
        assert!(
            has_segment(&close, pos2(0.0, 0.0), pos2(10.0, 10.0), 1.0),
            "{close:?}"
        );
        assert!(
            has_segment(&close, pos2(10.0, 0.0), pos2(0.0, 10.0), 1.0),
            "{close:?}"
        );
        let max = icon_shapes(r, Icon::Maximize, INK);
        assert!(
            max.iter().any(|shape| matches!(shape, Shape::Rect(rect)
                if rect.rect == Rect::from_min_max(pos2(0.5, 0.5), pos2(9.5, 9.5))
                    && rect.stroke.width == 1.0
                    && rect.stroke_kind == egui::StrokeKind::Middle)),
            "{max:?}"
        );
    }

    #[test]
    fn settings_gear_stroke_is_1_13px_round_caps() {
        // `.titlebar .settings-action svg { 16px }`, viewBox 24, stroke-width 1.7, round caps.
        let shapes = icon_shapes(square(16.0), Icon::Settings, INK);
        let width = 1.7 * 16.0 / 24.0;
        let lines = segments(&shapes);
        assert_eq!(lines.len(), 4, "{shapes:?}");
        for ([a, b], w) in lines {
            assert!((w - width).abs() < 0.01, "stroke {w}");
            assert!(has_round_cap(&shapes, a, width) && has_round_cap(&shapes, b, width));
        }
    }

    #[test]
    fn activity_icon_matches_prototype_path() {
        // `M4 7h16M4 12h10M4 17h13`, viewBox 24, stroke-width 1.7.
        let shapes = icon_shapes(square(24.0), Icon::Activity, INK);
        for (y, end) in [(7.0, 20.0), (12.0, 14.0), (17.0, 17.0)] {
            assert!(
                has_segment(&shapes, pos2(4.0, y), pos2(end, y), 1.7),
                "{shapes:?}"
            );
        }
        assert_eq!(segments(&shapes).len(), 3);
    }

    #[test]
    fn goal_icon_arc_runs_0_to_315() {
        // `M20 12a8 8 0 1 1-2.34-5.66`: from (20,12) clockwise 315° to (17.66,6.34).
        let shapes = icon_shapes(square(24.0), Icon::Goal, INK);
        let arc = shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Path(path) if path.points.len() > 8 => Some(path.points.clone()),
                _ => None,
            })
            .expect("the clock arc");
        assert!(near(arc[0], pos2(20.0, 12.0)), "{:?}", arc[0]);
        let end = *arc.last().unwrap();
        assert!(end.distance(pos2(17.657, 6.343)) < 0.02, "{end:?}");
        // Clockwise on screen: a quarter of the way round it passes the bottom.
        assert!(arc.iter().any(|p| p.distance(pos2(12.0, 20.0)) < 0.3));
    }

    #[test]
    fn tile_is_uppercase_600_with_border() {
        // `.tile` (L231–234): muted fill, 1 px border, r-sm, Inter 600 at round(size × .42),
        // and the first letter upper-cased (`tile()` L757).
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let t = Tokens::new(true);
        let mut shapes = Vec::new();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            shapes = tile_shapes(ui.ctx(), square(32.0), "fortnite", t);
        });
        assert!(
            shapes.iter().any(|shape| matches!(shape, Shape::Rect(rect)
                if rect.fill == t.muted
                    && rect.stroke == Stroke::new(1.0, t.border)
                    && rect.corner_radius == egui::CornerRadius::same(4))),
            "{shapes:?}"
        );
        let text = shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Text(text) => Some(text.galley.clone()),
                _ => None,
            })
            .expect("the letter");
        assert_eq!(text.job.text, "F");
        let font = &text.job.sections[0].format.font_id;
        assert_eq!(font.size, 13.0);
        assert_eq!(font.family, super::super::tokens::Weight::SemiBold.family());
    }
}
