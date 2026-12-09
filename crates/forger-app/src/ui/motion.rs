//! The theme change, which the prototype plays as a circle growing out of the
//! control that asked for it (script `applyTheme`, L951-967; CSS L75-76).
//!
//! The old theme has to stay still while the new one is revealed, so the flip is
//! driven by a real snapshot: the frame before the change is captured with
//! `ViewportCommand::Screenshot`, and for the length of the animation that image
//! covers everything outside a growing circle on the top layer.
//!
//! This module also hosts [`Leg`], the shared CSS-transition leg the island, the
//! caption and the running drawer drive their animations with.

use std::sync::Arc;

use eframe::egui::epaint::Vertex;
use eframe::egui::{
    self, Color32, ColorImage, Id, LayerId, Mesh, Order, Pos2, Rect, TextureHandle, TextureOptions,
    Vec2, ViewportCommand,
};

/// `document.documentElement.animate(…, { duration: 420, easing: cubic-bezier(.2, .8, .2, 1) })`.
const REVEAL: f32 = 0.42;
/// A screenshot that never arrives must not leave the old theme on screen.
const SHOT_TIMEOUT: f64 = 0.3;
/// Angular resolution of the ring; the circle stays round at any radius.
const SEGMENTS: usize = 96;
/// How long a recorded origin stays usable: the flip is noticed on the next frame.
const ORIGIN_TTL: f64 = 0.5;

/// Repaint interval of the looping ambient animations (the island's eq bars, the
/// running timer's pulsing dot). They run for as long as a game plays and move
/// under a pixel per frame at 20 fps, so 60 fps would only burn CPU.
pub(super) const AMBIENT_FRAME: std::time::Duration = std::time::Duration::from_millis(50);

/// Whether a looping ambient animation runs this frame: motion is allowed and the
/// window is in front. Behind Discord or the game nobody watches the loop, so it
/// rests and the app goes back to one frame a second; focus returning repaints.
pub(super) fn ambient(ui: &egui::Ui) -> bool {
    ui.style().animation_time > 0.0 && ui.input(|input| input.viewport().focused.unwrap_or(true))
}

/// `@keyframes pulse { 50% { opacity: .5 } }` over 1.2 s (CSS L245), shared by the
/// list skeleton and the icon `.art-slot`: a fill multiplier from 1 to 0.5 and back.
/// Rests at 1 when the loop can't run (reduced motion, window behind).
pub(super) fn pulse(ui: &egui::Ui) -> f32 {
    pulse_over(ui, 1.2)
}

/// [`pulse`] on a loop of `period` seconds (the running timer dot uses 1.6 s).
pub(super) fn pulse_over(ui: &egui::Ui, period: f64) -> f32 {
    if !ambient(ui) {
        return 1.0;
    }
    ui.ctx().request_repaint_after(AMBIENT_FRAME);
    pulse_at(ui.input(|input| input.time), period)
}

/// The pulse multiplier `time` seconds into a `period`-second loop: 1 → 0.5 → 1.
pub(super) fn pulse_at(time: f64, period: f64) -> f32 {
    0.75 + 0.25 * (std::f64::consts::TAU * time / period).cos() as f32
}

// ---------- CSS transitions ----------
//
// One leg of a `transition` or an `@keyframes` run, kept in `ctx` temp data
// between frames: where the value came from, where it is going, and the
// `ctx.input(|i| i.time)` stamp it started at. The island, the caption, the
// running drawer and its rail all animate this way, so the timing-function
// arithmetic lives here once.

/// One leg of a CSS transition: the value travels `from → to` over `seconds`, eased by
/// `ease`, starting at the `ctx.input(|i| i.time)` stamp the target changed. An interrupted
/// transition restarts from the value on screen, the way CSS re-runs the timing function.
#[derive(Clone, Copy, Debug)]
pub(super) struct Leg {
    from: f32,
    to: f32,
    started: f64,
    seconds: f32,
    ease: fn(f32) -> f32,
}

impl Leg {
    /// A leg that has already arrived: `seconds` 0 never runs.
    pub(super) fn still(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started: 0.0,
            seconds: 0.0,
            ease: crate::ui::tokens::ease_out,
        }
    }

    /// A leg used as a curve rather than as a clock: `at` evaluates it for any
    /// progress, which is how the drawer's `@keyframes` helpers share the timing.
    pub(super) fn curve(from: f32, to: f32, ease: fn(f32) -> f32) -> Self {
        Self {
            from,
            to,
            started: 0.0,
            seconds: 0.0,
            ease,
        }
    }

    pub(super) fn start(from: f32, to: f32, seconds: f32, ease: fn(f32) -> f32, now: f64) -> Self {
        Self {
            from,
            to,
            started: now,
            seconds,
            ease,
        }
    }

    /// The eased value at `now`; exactly `to` from the moment the leg ends.
    pub(super) fn value(&self, now: f64) -> f32 {
        if self.seconds <= 0.0 {
            return self.to;
        }
        let t = (((now - self.started) as f32) / self.seconds).clamp(0.0, 1.0);
        if t >= 1.0 {
            return self.to;
        }
        self.at(t)
    }

    /// The eased value `fraction` of the way through the leg (0..=1).
    pub(super) fn at(&self, fraction: f32) -> f32 {
        self.from + (self.to - self.from) * (self.ease)(fraction.clamp(0.0, 1.0))
    }

    pub(super) fn running(&self, now: f64) -> bool {
        self.seconds > 0.0 && ((now - self.started) as f32) < self.seconds
    }
}

/// What the reveal machinery remembers between frames.
#[derive(Clone)]
struct Reveal {
    /// The theme on screen now: the one a flip has to replace.
    painted: bool,
    phase: Phase,
}

#[derive(Clone)]
enum Phase {
    Idle,
    /// The old theme is still painted; a screenshot was requested at `at`.
    Waiting {
        at: f64,
        want: bool,
        origin: Pos2,
    },
    /// The new theme is painted; `old` covers it outside the circle.
    Hole {
        at: f64,
        origin: Pos2,
        old: TextureHandle,
    },
}

/// The theme to paint this frame.
///
/// A change is held back for exactly one frame so the outgoing theme can be
/// captured, then the new theme is painted under a growing hole.
pub(super) fn theme(ctx: &egui::Context, dark_wanted: bool) -> bool {
    let now = now(ctx);
    // First frame (or a cleared context): start on the wanted theme, no circle.
    let Some(mut state) = load(ctx) else {
        store(
            ctx,
            &Reveal {
                painted: dark_wanted,
                phase: Phase::Idle,
            },
        );
        return dark_wanted;
    };

    // Reduce motion (`html.less-motion`): no reveal, and no waiting for pixels
    // either, so a flip in flight snaps to its end state and frees its snapshot.
    if ctx.global_style().animation_time == 0.0
        && (!matches!(state.phase, Phase::Idle) || state.painted != dark_wanted)
    {
        state.painted = dark_wanted;
        state.phase = Phase::Idle;
        store(ctx, &state);
        return dark_wanted;
    }

    match state.phase.clone() {
        Phase::Waiting { at, want, origin } => {
            if want != dark_wanted {
                // A second flip overtook the first: start over, still on the old theme,
                // from the control that asked for this one (or the window centre).
                state.phase = Phase::Waiting {
                    at: now,
                    want: dark_wanted,
                    origin: flip_origin(ctx, now),
                };
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                ctx.request_repaint();
                store(ctx, &state);
                return state.painted;
            }
            if let Some(image) = take_screenshot(ctx) {
                state.painted = want;
                state.phase = Phase::Hole {
                    at: now,
                    origin,
                    old: ctx.load_texture(
                        "native-theme-reveal",
                        (*image).clone(),
                        TextureOptions::LINEAR,
                    ),
                };
                store(ctx, &state);
                ctx.request_repaint();
                return want;
            }
            if now - at >= SHOT_TIMEOUT {
                // No pixels to reveal from: the change still has to happen.
                log::debug!(
                    "No theme screenshot within {SHOT_TIMEOUT} s; switching without the circle."
                );
                state.painted = want;
                state.phase = Phase::Idle;
                store(ctx, &state);
                return want;
            }
            ctx.request_repaint();
            store(ctx, &state);
            return state.painted;
        }
        Phase::Hole { .. } => {}
        Phase::Idle => {}
    }

    if state.painted == dark_wanted {
        return state.painted;
    }

    // Keep painting the old theme for one more frame and ask for its pixels.
    state.phase = Phase::Waiting {
        at: now,
        want: dark_wanted,
        origin: flip_origin(ctx, now),
    };
    store(ctx, &state);
    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
    ctx.request_repaint();
    state.painted
}

/// Paint the snapshot of the old theme over the new one, outside the circle.
/// Call once per frame, after every other layer.
pub(super) fn paint_theme_reveal(ctx: &egui::Context) {
    let now = now(ctx);
    let Some(mut state) = load(ctx) else {
        return;
    };
    let Phase::Hole { at, origin, old } = state.phase.clone() else {
        return;
    };
    let screen = ctx.viewport_rect();
    let progress = ((now - at) as f32 / REVEAL).clamp(0.0, 1.0);
    if progress >= 1.0 || screen.width() <= 0.0 || screen.height() <= 0.0 {
        // The new theme is fully revealed; dropping `old` frees the texture.
        state.phase = Phase::Idle;
        store(ctx, &state);
        return;
    }
    let radius = reveal_radius(progress, end_radius(screen, origin));
    let mut mesh = ring_mesh(screen, origin, radius, SEGMENTS);
    mesh.texture_id = old.id();
    ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("native-theme-reveal")))
        .add(egui::Shape::mesh(mesh));
    // One more frame of the reveal.
    ctx.request_repaint();
}

/// The point the circle grows from: the control that changed the theme, or the
/// window centre when the change came from the system (script `applyTheme`).
pub(super) fn set_theme_origin(ctx: &egui::Context, pos: Pos2) {
    let at = now(ctx);
    ctx.data_mut(|data| data.insert_temp(origin_id(), (pos, at)));
}

/// `const end = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y))`:
/// the distance to the farthest corner, so the circle always covers the window.
fn end_radius(screen: Rect, origin: Pos2) -> f32 {
    let x = origin.x - screen.left();
    let y = origin.y - screen.top();
    let far_x = x.max(screen.width() - x);
    let far_y = y.max(screen.height() - y);
    far_x.hypot(far_y)
}

/// `circle(0px …)` → `circle(end px …)` on the CSS ease-out.
fn reveal_radius(progress: f32, end: f32) -> f32 {
    end * crate::ui::tokens::ease_out(progress.clamp(0.0, 1.0))
}

/// A ring of quads between the circle and the window edge: every inner point sits
/// on the circle, every outer point on the nearest edge, so the ring is exactly
/// the part of the window the old theme still covers. The inner radius is clamped
/// per angle to the edge, so the quads never invert once the circle outgrows the
/// window.
fn ring_mesh(screen: Rect, origin: Pos2, radius: f32, segments: usize) -> Mesh {
    let steps = segments.clamp(3, 256);
    let mut mesh = Mesh::default();
    let uv = |point: Pos2| {
        Pos2::new(
            (point.x - screen.left()) / screen.width(),
            (point.y - screen.top()) / screen.height(),
        )
    };
    for step in 0..=steps {
        let angle = std::f32::consts::TAU * step as f32 / steps as f32;
        let dir = Vec2::angled(angle);
        let edge = origin + dir * edge_distance(screen, origin, dir);
        let hole = origin + dir * radius.clamp(0.0, (edge - origin).length());
        mesh.vertices.push(Vertex {
            pos: hole,
            color: Color32::WHITE,
            uv: uv(hole),
        });
        mesh.vertices.push(Vertex {
            pos: edge,
            color: Color32::WHITE,
            uv: uv(edge),
        });
    }
    for step in 0..steps {
        let inner = 2 * step as u32;
        let next = inner + 2;
        mesh.indices
            .extend_from_slice(&[inner, inner + 1, next + 1, inner, next + 1, next]);
    }
    mesh
}

/// How far the unit vector `dir` travels from `origin` before it leaves `screen`.
fn edge_distance(screen: Rect, origin: Pos2, dir: Vec2) -> f32 {
    let mut distance = f32::INFINITY;
    if dir.x > f32::EPSILON {
        distance = distance.min((screen.right() - origin.x) / dir.x);
    }
    if dir.x < -f32::EPSILON {
        distance = distance.min((screen.left() - origin.x) / dir.x);
    }
    if dir.y > f32::EPSILON {
        distance = distance.min((screen.bottom() - origin.y) / dir.y);
    }
    if dir.y < -f32::EPSILON {
        distance = distance.min((screen.top() - origin.y) / dir.y);
    }
    if distance.is_finite() {
        distance.max(0.0)
    } else {
        0.0
    }
}

fn flip_origin(ctx: &egui::Context, now: f64) -> Pos2 {
    let centre = ctx.viewport_rect().center();
    ctx.data_mut(|data| match data.get_temp::<(Pos2, f64)>(origin_id()) {
        // Consumed once: an OS theme flip must not inherit a stale click point.
        Some((pos, at)) => {
            data.remove::<(Pos2, f64)>(origin_id());
            if now - at <= ORIGIN_TTL { pos } else { centre }
        }
        None => centre,
    })
}

/// The screenshot event of this frame, taken out of the event list so a stalled
/// flip cannot pick the same image up twice.
fn take_screenshot(ctx: &egui::Context) -> Option<Arc<ColorImage>> {
    let mut shot = None;
    ctx.input_mut(|input| {
        input.events.retain(|event| match event {
            egui::Event::Screenshot { image, .. } if shot.is_none() => {
                shot = Some(Arc::clone(image));
                false
            }
            _ => true,
        });
    });
    shot
}

fn now(ctx: &egui::Context) -> f64 {
    ctx.input(|input| input.time)
}

fn reveal_id() -> Id {
    Id::new("native-theme-reveal-state")
}

fn origin_id() -> Id {
    Id::new("native-theme-origin")
}

/// The stored state, `None` before the first frame (or after the memory is cleared).
fn load(ctx: &egui::Context) -> Option<Reveal> {
    ctx.data(|data| data.get_temp::<Reveal>(reveal_id()))
}

fn store(ctx: &egui::Context, state: &Reveal) {
    ctx.data_mut(|data| data.insert_temp(reveal_id(), state.clone()));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eframe::egui::{self, Color32, ColorImage, Event, Pos2, Rect, Vec2, ViewportId};
    use egui_kittest::Harness;

    use super::*;

    /// A harness that only drives the theme reveal, at 60 fps so the curve is visible.
    struct Probe {
        wanted: bool,
        painted: bool,
    }

    fn probe(wanted: bool, animate: bool) -> Harness<'static, Probe> {
        let harness = Harness::builder()
            .with_size(egui::vec2(400.0, 640.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, probe: &mut Probe| {
                    probe.painted = theme(ui.ctx(), probe.wanted);
                    paint_theme_reveal(ui.ctx());
                },
                Probe {
                    wanted,
                    painted: wanted,
                },
            );
        if animate {
            harness
                .ctx
                .all_styles_mut(|style| style.animation_time = 0.2);
        }
        harness
    }

    fn deliver_screenshot(harness: &mut Harness<'static, Probe>) {
        harness.input_mut().events.push(Event::Screenshot {
            viewport_id: ViewportId::ROOT,
            user_data: Default::default(),
            image: Arc::new(ColorImage::filled([400, 640], Color32::WHITE)),
        });
        harness.step();
    }

    fn requested_screenshot(harness: &Harness<'static, Probe>) -> bool {
        harness
            .output()
            .viewport_output
            .get(&ViewportId::ROOT)
            .is_some_and(|viewport| {
                viewport
                    .commands
                    .iter()
                    .any(|command| matches!(command, ViewportCommand::Screenshot(_)))
            })
    }

    fn phase(ctx: &egui::Context) -> Option<Phase> {
        load(ctx).map(|state| state.phase)
    }

    /// The mesh the reveal painted this frame, if any.
    fn painted_mesh(harness: &Harness<'static, Probe>) -> Option<Mesh> {
        harness
            .output()
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) => Some((**mesh).clone()),
                _ => None,
            })
    }

    #[test]
    fn a_flip_keeps_the_old_theme_and_asks_for_its_pixels() {
        let mut harness = probe(false, true);
        harness.state_mut().wanted = true;
        harness.step();
        assert!(!harness.state().painted, "the old theme stays on screen");
        assert!(requested_screenshot(&harness), "the frame is captured");
    }

    #[test]
    fn the_screenshot_starts_the_circle_on_the_new_theme() {
        let mut harness = probe(false, true);
        harness.state_mut().wanted = true;
        harness.step();
        deliver_screenshot(&mut harness);
        assert!(harness.state().painted, "the new theme is painted");
        let Phase::Hole { origin, .. } = phase(&harness.ctx).expect("a reveal is running") else {
            panic!("the reveal did not start");
        };
        // No origin was recorded, so the circle grows from the window centre.
        assert_eq!(origin, harness.ctx.viewport_rect().center());
        let mesh = painted_mesh(&harness).expect("the old frame covers the window");
        assert_eq!(
            mesh.indices.len(),
            SEGMENTS * 6,
            "the ring is triangulated in {SEGMENTS} segments"
        );
        // On the first frame the hole is zero wide, so the old frame covers it all.
        for vertex in mesh.vertices.iter().step_by(2) {
            assert!(vertex.pos.distance(origin) < 1.0, "{:?}", vertex.pos);
        }
    }

    #[test]
    fn the_circle_grows_from_zero_to_the_farthest_corner() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 640.0));
        let origin = Pos2::new(100.0, 100.0);
        let end = end_radius(screen, origin);
        assert!((end - (300.0_f32 * 300.0 + 540.0 * 540.0).sqrt()).abs() < 0.01);
        assert_eq!(reveal_radius(0.0, end), 0.0);
        assert_eq!(reveal_radius(1.0, end), end);
        let mid = reveal_radius(0.5, end);
        assert!(mid > end * 0.5 && mid < end, "ease-out front-loads: {mid}");
        let mut previous = 0.0;
        for step in 0..=20 {
            let radius = reveal_radius(step as f32 / 20.0, end);
            assert!(radius >= previous, "the radius only grows");
            previous = radius;
        }
    }

    #[test]
    fn the_ring_ends_on_the_window_edge_and_maps_the_old_frame() {
        let screen = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(400.0, 640.0));
        let origin = Pos2::new(120.0, 240.0);
        let mesh = ring_mesh(screen, origin, 80.0, 64);
        assert_eq!(mesh.vertices.len(), 2 * 65);
        for pair in mesh.vertices.chunks_exact(2) {
            let (hole, edge) = (pair[0], pair[1]);
            assert!((hole.pos.distance(origin) - 80.0).abs() < 0.01);
            assert!(
                (edge.pos.x - screen.left()).abs() < 0.01
                    || (edge.pos.x - screen.right()).abs() < 0.01
                    || (edge.pos.y - screen.top()).abs() < 0.01
                    || (edge.pos.y - screen.bottom()).abs() < 0.01,
                "the outer point {:?} is not on the window edge",
                edge.pos
            );
            let uv = Pos2::new(
                screen.left() + edge.uv.x * screen.width(),
                screen.top() + edge.uv.y * screen.height(),
            );
            assert!(uv.distance(edge.pos) < 0.01, "uv {uv} vs {}", edge.pos);
        }
    }

    #[test]
    fn a_circle_larger_than_the_window_never_inverts_the_ring() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 640.0));
        let origin = Pos2::new(380.0, 600.0);
        let mesh = ring_mesh(screen, origin, end_radius(screen, origin) * 2.0, 96);
        for pair in mesh.vertices.chunks_exact(2) {
            assert!(
                screen.expand(0.01).contains(pair[0].pos),
                "the clamped inner point {:?} left the window",
                pair[0].pos
            );
            assert!(
                screen.expand(0.01).contains(pair[1].pos),
                "the outer point {:?} left the window",
                pair[1].pos
            );
            // The quad still has area: the hole never passes the edge along its ray.
            assert!(
                pair[0].pos.distance(origin) <= pair[1].pos.distance(origin) + 1e-3,
                "inner {:?} at {} is past the edge {:?} at {}",
                pair[0].pos,
                pair[0].pos.distance(origin),
                pair[1].pos,
                pair[1].pos.distance(origin)
            );
        }
    }

    #[test]
    fn a_missing_screenshot_flips_after_three_hundred_ms() {
        let mut harness = probe(false, true);
        harness.state_mut().wanted = true;
        harness.step();
        // 15 frames ≈ 0.25 s: still the old theme.
        harness.run_steps(15);
        assert!(!harness.state().painted, "the old theme holds until 300 ms");
        assert!(matches!(phase(&harness.ctx), Some(Phase::Waiting { .. })));
        harness.run_steps(5);
        assert!(harness.state().painted, "the fallback flips on its own");
        assert!(matches!(phase(&harness.ctx), Some(Phase::Idle)));
    }

    #[test]
    fn reduced_motion_flips_at_once_without_a_screenshot() {
        let mut harness = probe(false, false);
        harness.state_mut().wanted = true;
        harness.step();
        assert!(harness.state().painted);
        assert!(!requested_screenshot(&harness), "no capture is taken");
        assert!(matches!(phase(&harness.ctx), Some(Phase::Idle)));
        assert!(
            !harness.ctx.requested_repaint_last_pass(),
            "nothing is animating"
        );
    }

    #[test]
    fn the_reveal_ends_on_the_new_theme_and_frees_the_old_frame() {
        let mut harness = probe(false, true);
        harness.state_mut().wanted = true;
        harness.step();
        deliver_screenshot(&mut harness);
        let texture = painted_mesh(&harness).expect("covered").texture_id;
        assert!(harness.ctx.tex_manager().read().meta(texture).is_some());

        // 26 frames ≈ 0.43 s: past the 420 ms end state.
        harness.run_steps(26);
        assert!(matches!(phase(&harness.ctx), Some(Phase::Idle)));
        assert!(harness.state().painted, "the new theme is the end state");
        assert!(
            painted_mesh(&harness).is_none(),
            "the old frame is gone once the circle covers the window"
        );
        assert!(
            harness.ctx.tex_manager().read().meta(texture).is_none(),
            "the snapshot texture is freed"
        );
    }

    #[test]
    fn turning_reduce_motion_on_mid_reveal_snaps_to_the_end_state() {
        let mut harness = probe(false, true);
        harness.state_mut().wanted = true;
        harness.step();
        deliver_screenshot(&mut harness);
        let texture = painted_mesh(&harness).expect("covered").texture_id;
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.0);
        harness.step();
        assert!(matches!(phase(&harness.ctx), Some(Phase::Idle)));
        assert!(
            painted_mesh(&harness).is_none(),
            "the half-revealed frame is gone"
        );
        assert!(
            harness.ctx.tex_manager().read().meta(texture).is_none(),
            "and its texture is freed"
        );
    }

    #[test]
    fn the_circle_starts_at_the_control_that_changed_the_theme() {
        let mut harness = probe(false, true);
        let clicked = Pos2::new(120.0, 300.0);
        set_theme_origin(&harness.ctx, clicked);
        harness.state_mut().wanted = true;
        harness.step();
        deliver_screenshot(&mut harness);
        let Phase::Hole { origin, .. } = phase(&harness.ctx).expect("a reveal is running") else {
            panic!("the reveal did not start");
        };
        assert_eq!(origin, clicked);

        // The origin is spent: a later flip falls back to the window centre.
        harness.run_steps(26);
        harness.state_mut().wanted = false;
        harness.step();
        deliver_screenshot(&mut harness);
        let Phase::Hole { origin, .. } = phase(&harness.ctx).expect("a reveal is running") else {
            panic!("the second reveal did not start");
        };
        assert_eq!(origin, harness.ctx.viewport_rect().center());
    }

    #[test]
    fn a_second_flip_uses_the_new_origin() {
        // Each `applyTheme` grows its circle from the control that asked for it, so
        // a flip that overtakes a pending one starts where the second click was.
        let mut harness = probe(false, true);
        set_theme_origin(&harness.ctx, Pos2::new(120.0, 300.0));
        harness.state_mut().wanted = true;
        harness.step();
        let second = Pos2::new(300.0, 80.0);
        set_theme_origin(&harness.ctx, second);
        harness.state_mut().wanted = false;
        harness.step();
        deliver_screenshot(&mut harness);
        let Phase::Hole { origin, .. } = phase(&harness.ctx).expect("a reveal is running") else {
            panic!("the reveal did not start");
        };
        assert_eq!(origin, second);
    }

    #[test]
    fn a_stale_origin_does_not_move_the_next_circle() {
        let mut harness = probe(false, true);
        set_theme_origin(&harness.ctx, Pos2::new(10.0, 10.0));
        harness.run_steps(40);
        harness.state_mut().wanted = true;
        harness.step();
        deliver_screenshot(&mut harness);
        let Phase::Hole { origin, .. } = phase(&harness.ctx).expect("a reveal is running") else {
            panic!("the reveal did not start");
        };
        assert_eq!(origin, harness.ctx.viewport_rect().center());
    }

    #[test]
    fn a_fresh_context_starts_on_the_requested_theme() {
        let ctx = egui::Context::default();
        assert!(load(&ctx).is_none(), "nothing is painted yet");
    }
}
