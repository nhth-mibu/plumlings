//! Drawing with living ink: the pen, its preview, and the strokes as solid things in the level.

use crate::audio::{PlayAt, PlaySfx, Sfx};
use crate::fx::{Particles, Puff, Tile};
use crate::game::{Game, Hand, Keep, Kit, LevelEntity, MainCam, Play, RenderView};
use crate::terrain::{liquid_key, liquid_mesh, MeshBuf};
use crate::ui::{Overlay, Screen, UiState};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::view::NoFrustumCulling;
use bevy::window::PrimaryWindow;
use std::f32::consts::TAU;
use plumlings_core::{Cell, Event, InkFail, InkKind, Stroke};

pub struct PenPlugin;

impl Plugin for PenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pen>().add_systems(Update, (use_pen.in_set(Hand), draw_works, settle_strokes).chain().after(Play));
    }
}

/// What the pen is doing.
#[derive(Resource, Default)]
pub struct Pen {
    /// Where the pen touches the picture, in pixels of the 3D view.
    at: Vec2,
    pts: Vec<(f32, f32)>,
    /// Cells the stroke being drawn would use.
    pub cost: u32,
    /// Why the last stroke came to nothing, and for how long to say so.
    pub complaint: Option<(InkFail, f32)>,
}

#[derive(Component)]
struct Preview;

#[derive(Component)]
struct StrokeVis {
    stroke: usize,
    drop: f32,
    t: f32,
}

/// Running water, with the `liquid_key` it was built from.
#[derive(Component)]
struct FloodSurface(u64);

/// Where a point on the screen meets the lane the plumlings walk in.
pub fn on_lane(cam: &Camera, at: &GlobalTransform, p: Vec2) -> Option<Vec2> {
    let ray = cam.viewport_to_world(at, p).ok()?;
    let d = ray.direction.z;
    (d.abs() > 1e-4).then(|| (ray.origin - ray.direction * (ray.origin.z / d)).truncate())
}

/// What is walked on is the top of a stroke, so that is what a level line traces: half a cell
/// above the middle of the cells it fills. Upright strokes fill the cells under the pen.
fn aimed(pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let span = |f: fn(&(f32, f32)) -> f32| {
        let (lo, hi) = pts.iter().map(f).fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        hi - lo
    };
    let down = if span(|p| p.0) > span(|p| p.1) { 0.5 } else { 0.0 };
    pts.iter().map(|p| (p.0, p.1 - down)).collect()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn use_pen(
    mut commands: Commands,
    mut pen: ResMut<Pen>,
    mut game: ResMut<Game>,
    ui: Res<UiState>,
    kit: Res<Kit>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    (view, time): (Res<RenderView>, Res<Time>),
    ui_hits: Query<&Interaction>,
    old: Query<Entity, With<Preview>>,
    mut meshes: ResMut<Assets<Mesh>>,
    (mut sfx, mut taps): (EventWriter<PlaySfx>, EventWriter<crate::landmarks::Tap>),
) {
    if let Some((_, left)) = &mut pen.complaint {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            pen.complaint = None;
        }
    }
    for e in old.iter() {
        commands.entity(e).despawn();
    }
    let playing = !game.demo && ui.screen == Screen::Play && ui.overlay == Overlay::None && !game.sim.finished && !game.winding;
    if playing && keys.just_pressed(KeyCode::KeyI) && game.level().ink > 0 {
        game.pen = !game.pen;
        sfx.write(PlaySfx(Sfx::Click));
    }
    let fingers: Vec<Vec2> = touches.iter().map(|t| t.position()).collect();
    let hold = mouse.pressed(MouseButton::Left) || fingers.len() == 1;
    let start = mouse.just_pressed(MouseButton::Left) || touches.any_just_pressed();
    let done = !pen.pts.is_empty() && !hold && fingers.is_empty();
    if !playing || !game.pen || fingers.len() > 1 || mouse.just_pressed(MouseButton::Right) {
        pen.pts.clear();
        pen.cost = 0;
        game.slow = false;
        return;
    }
    if done {
        let pts = std::mem::take(&mut pen.pts);
        pen.cost = 0;
        game.slow = false;
        // A click that barely moves is a tap, so machines work with the pen in hand.
        let from = Vec2::from(pts[0]);
        if pts.iter().all(|p| from.distance(Vec2::from(*p)) < 0.45) {
            taps.write(crate::landmarks::Tap(pen.at));
            return;
        }
        if let Err(why) = game.sim.draw(&aimed(&pts)) {
            pen.complaint = Some((why, 2.5));
            sfx.write(PlaySfx(Sfx::Denied));
        } else {
            game.works_dirty = true;
        }
        return;
    }
    let (Ok(window), Ok((camera, at))) = (windows.single(), cam.single()) else { return };
    if window.width() < 1.0 || window.height() < 1.0 {
        return;
    }
    if !hold {
        pen.pts.clear();
        pen.cost = 0;
        game.slow = false;
        // Pressed and let go within one frame.
        let finger = touches.iter_just_released().find(|t| touches.just_pressed(t.id())).map(|t| t.position());
        let at = finger.or(window.cursor_position().filter(|_| mouse.just_pressed(MouseButton::Left)));
        if let (true, Some(p)) = (ui_hits.iter().all(|i| *i == Interaction::None), at) {
            taps.write(crate::landmarks::Tap(p * Vec2::new(view.size.x as f32 / window.width(), view.size.y as f32 / window.height())));
        }
        return;
    }
    let Some(cursor) = fingers.first().copied().or(window.cursor_position()) else { return };
    if start {
        pen.pts.clear();
        if ui_hits.iter().any(|i| *i != Interaction::None) {
            return;
        }
    } else if pen.pts.is_empty() {
        return;
    }
    let scale = Vec2::new(view.size.x as f32 / window.width(), view.size.y as f32 / window.height());
    let Some(p) = on_lane(camera, at, cursor * scale) else { return };
    pen.at = cursor * scale;
    if pen.pts.last().is_none_or(|l| Vec2::new(l.0, l.1).distance(p) > 0.12) {
        pen.pts.push((p.x, p.y));
        if pen.pts.len() > 400 {
            // Somebody scribbles on and on: every other point will do.
            let mut i = 0;
            pen.pts.retain(|_| {
                i += 1;
                i % 2 == 1
            });
        }
    }
    game.slow = true;
    if pen.pts.len() < 2 {
        return;
    }
    // The raw line, and what it is going to be.
    let raw: Vec<Vec3> = pen.pts.iter().map(|p| Vec3::new(p.0, p.1, 1.35)).collect();
    let mut b = MeshBuf::default();
    let plan = game.sim.plan(&aimed(&pen.pts));
    let ok = plan.is_ok();
    tube(&mut b, &raw, |_| Vec2::splat(0.05), if ok { [0.05, 0.03, 0.12, 1.0] } else { [0.8, 0.05, 0.05, 1.0] });
    if let Ok(s) = &plan {
        stroke_mesh(&mut b, s, |_| true, [0.30, 0.30, 0.85, 1.0]);
    }
    pen.cost = plan.map_or(0, |s| s.cells.len() as u32);
    commands.spawn((
        Preview,
        LevelEntity,
        Mesh3d(meshes.add(b.into_mesh())),
        MeshMaterial3d(kit.shell.clone()),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// Rebuilds strokes and running water after a change.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_works(
    mut commands: Commands,
    mut game: ResMut<Game>,
    kit: Res<Kit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut strokes: Query<(Entity, &StrokeVis, &mut Mesh3d), Without<FloodSurface>>,
    mut flood: Query<(&mut Mesh3d, &mut Visibility, &mut FloodSurface)>,
    mut ps: ResMut<Particles>,
    mut at: EventWriter<PlayAt>,
) {
    if !game.works_dirty {
        return;
    }
    game.works_dirty = false;
    let sim = &game.sim;
    // Snow and machines change the level all the time; the water mesh only follows the water.
    let key = liquid_key(sim, Cell::Flood);
    if let Ok((mut m, mut vis, mut was)) = flood.single_mut() {
        if was.0 != key {
            was.0 = key;
            m.0 = meshes.add(liquid_mesh(sim, Cell::Flood));
            *vis = if key == 0 { Visibility::Hidden } else { Visibility::Inherited };
        }
    } else {
        commands.spawn((
            FloodSurface(key),
            (LevelEntity, Keep),
            Mesh3d(meshes.add(liquid_mesh(sim, Cell::Flood))),
            MeshMaterial3d(kit.water[0].clone()),
            Transform::default(),
            if key == 0 { Visibility::Hidden } else { Visibility::Inherited },
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
    let build = |s: &Stroke| {
        let mut b = MeshBuf::default();
        stroke_mesh(&mut b, s, |c| matches!(sim.get(c.0, c.1), Cell::Ink | Cell::Rope), [0.035, 0.022, 0.16, 1.0]);
        b.into_mesh()
    };
    let mut seen = vec![false; sim.strokes.len()];
    for (e, v, mut m) in strokes.iter_mut() {
        match sim.strokes.get(v.stroke) {
            Some(s) => {
                seen[v.stroke] = true;
                m.0 = meshes.add(build(s));
            }
            // Rewound past the moment it was drawn.
            None => commands.entity(e).despawn(),
        }
    }
    for (i, s) in sim.strokes.iter().enumerate().filter(|(i, _)| !seen[*i]) {
        commands.spawn((
            StrokeVis { stroke: i, drop: s.drop as f32, t: 0.0 },
            (LevelEntity, Keep),
            Mesh3d(meshes.add(build(s))),
            MeshMaterial3d(if s.kind == InkKind::Rope { kit.canvas.clone() } else { kit.shell.clone() }),
            Transform::from_xyz(0.0, s.drop as f32, 0.0),
            NoFrustumCulling,
        ));
        if !game.news.contains(&Event::Drawn(i)) && sim.tick > s.tick + 2 {
            continue;
        }
        let mid = s.cells[s.cells.len() / 2];
        at.write(PlayAt(Sfx::Pen, Vec3::new(mid.0 as f32, mid.1 as f32, 0.0), 1.0));
        let mut r = ps.rng();
        for (x, y) in &s.cells {
            for _ in 0..3 {
                ps.add(Puff {
                    pos: Vec3::new(*x as f32 + r.f(), *y as f32 + 0.9, r.r(-0.6, 0.9)),
                    vel: Vec3::new(r.r(-0.8, 0.8), r.r(0.4, 2.2), r.r(-0.3, 0.6)),
                    life: r.r(0.4, 0.9),
                    size: (r.r(0.03, 0.09), 0.02),
                    from: Vec4::new(0.03, 0.02, 0.14, 1.0),
                    to: Vec4::new(0.03, 0.02, 0.14, 0.6),
                    tile: Tile::Drop,
                    gravity: 9.0,
                    ..default()
                });
            }
        }
    }
}

/// Loose strokes fall into place.
fn settle_strokes(time: Res<Time>, mut q: Query<(&mut StrokeVis, &mut Transform)>) {
    for (mut s, mut tf) in q.iter_mut() {
        if s.drop > 0.0 {
            s.t += time.delta_secs();
            let y = (s.drop - s.t * s.t * 14.0).max(0.0);
            tf.translation.y = y;
            if y == 0.0 {
                s.drop = 0.0;
            }
        }
    }
}

/// The body of a stroke, for the cells that are still there.
fn stroke_mesh(b: &mut MeshBuf, s: &Stroke, there: impl Fn((i32, i32)) -> bool, color: [f32; 4]) {
    for run in s.cells.split(|c| !there(*c)).filter(|r| !r.is_empty()) {
        match s.kind {
            InkKind::Rope => {
                let (x, top, foot) = (run[0].0 as f32 + 0.5, run[0].1 as f32 + 0.4, run[run.len() - 1].1 as f32 + 0.1);
                let n = run.len() * 4;
                let pts: Vec<Vec3> = (0..=n).map(|i| {
                    let y = top + (foot - top) * i as f32 / n as f32;
                    Vec3::new(x + (y * 0.9).sin() * 0.05, y, 0.12)
                }).collect();
                // Knots for the hands.
                tube(b, &pts, |t| Vec2::splat(0.055 + 0.05 * ((t * n as f32 * 0.25).fract() < 0.18) as u8 as f32), [0.10, 0.07, 0.34, 1.0]);
            }
            InkKind::Wall => {
                let mut pts: Vec<Vec3> = run.iter().map(|c| Vec3::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5, 0.0)).collect();
                pts.sort_by(|a, b| a.y.total_cmp(&b.y));
                pts.insert(0, pts[0] - Vec3::Y * 0.5);
                pts.push(*pts.last().unwrap() + Vec3::Y * 0.45);
                tube(b, &smooth(&pts), |t| Vec2::new(0.30 + 0.05 * (t * 19.0).sin(), 0.95) * (1.0 - 0.5 * t.powi(6)), color);
            }
            InkKind::Path => {
                let mut pts: Vec<Vec3> = run.iter().map(|c| Vec3::new(c.0 as f32 + 0.5, c.1 as f32 + 0.86, 0.0)).collect();
                pts.sort_by(|a, b| a.x.total_cmp(&b.x));
                let (a, z) = (pts[0], pts[pts.len() - 1]);
                pts.insert(0, a - Vec3::X * 0.5);
                pts.push(z + Vec3::X * 0.5);
                let line = smooth(&pts);
                tube(b, &line, |t| Vec2::new(0.14 + 0.025 * (t * 31.0).sin(), 0.92 + 0.05 * (t * 17.0).cos()) * (1.0 - 0.45 * (2.0 * t - 1.0).abs().powi(12)), color);
                // Drips along the front edge.
                for (i, p) in line.iter().enumerate().skip(2).step_by(5) {
                    let len = 0.18 + 0.34 * ((i as f32 * 12.9 + p.x * 7.1).sin() * 43.7).fract().abs();
                    let at = *p + Vec3::Z * 0.84;
                    tube(b, &[at, at - Vec3::Y * len * 0.6, at - Vec3::Y * len], |t| Vec2::splat(0.045 + 0.03 * t), color);
                }
            }
        }
    }
}

/// Points along a soft curve through `p`.
fn smooth(p: &[Vec3]) -> Vec<Vec3> {
    let at = |i: i32| p[i.clamp(0, p.len() as i32 - 1) as usize];
    let mut out = Vec::new();
    for i in 0..p.len() as i32 - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..5 {
            let t = k as f32 / 5.0;
            out.push(0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t));
        }
    }
    out.push(at(p.len() as i32 - 1));
    out
}

/// A closed tube along `pts`; `r` gives its half height and half depth from 0 (start) to 1 (end).
pub fn tube(b: &mut MeshBuf, pts: &[Vec3], r: impl Fn(f32) -> Vec2, color: [f32; 4]) {
    const N: usize = 10;
    if pts.len() < 2 {
        return;
    }
    let base = b.pos.len() as u32;
    let last = pts.len() - 1;
    for (i, p) in pts.iter().enumerate() {
        let along = (pts[(i + 1).min(last)] - pts[i.saturating_sub(1)]).normalize_or(Vec3::X);
        // Depth stays along z unless the tube itself runs that way.
        let side = if along.z.abs() > 0.9 { Vec3::X } else { Vec3::Z };
        let up = side.cross(along).normalize_or(Vec3::Y);
        let side = along.cross(up);
        let h = r(i as f32 / last as f32);
        for k in 0..N {
            let (s, c) = (k as f32 / N as f32 * TAU).sin_cos();
            // A rounded box, so broad strokes are flat enough to walk on.
            let q = |v: f32| v.signum() * v.abs().powf(0.45);
            let n = (up * s / h.x.max(1e-3) + side * c / h.y.max(1e-3)).normalize_or(up);
            b.vert(*p + up * q(s) * h.x + side * q(c) * h.y, n, color, 0.0);
        }
    }
    let n = N as u32;
    for i in 0..last as u32 {
        for k in 0..n {
            let (a, c) = (base + i * n + k, base + i * n + (k + 1) % n);
            b.idx.extend([a, c, a + n, c, c + n, a + n]);
        }
    }
    for (row, flip) in [(0u32, false), (last as u32, true)] {
        for k in 1..n - 1 {
            let v = [base + row * n, base + row * n + k, base + row * n + k + 1];
            b.idx.extend(if flip { v } else { [v[0], v[2], v[1]] });
        }
    }
}
