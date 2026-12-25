//! The machinery of the landmark levels: how it looks, moves and answers to a tap.

use crate::audio::{PlayAt, Sfx};
use crate::fx::{Fx, Particles, Puff, Tile};
use crate::game::{Game, Kit, LevelEntity, MainCam, Play};
use crate::pen::{on_lane, tube};
use crate::settings::Settings;
use crate::terrain::MeshBuf;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use plumlings_core::{Event, Fate, Gizmo, Kind, Prop, EVENTS, HISS, SWING, TOPPLE};

pub struct LandmarkPlugin;

impl Plugin for LandmarkPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<Tap>().add_systems(Update, (tap, build, run, breeze, steam).chain().after(Play));
    }
}

/// A click or tap that hit no plumling, in pixels of the 3D view.
#[derive(Event)]
pub struct Tap(pub Vec2);

/// The moving part of gizmo `.0`.
#[derive(Component)]
struct Moving(usize);

/// Points out that gizmo `.0` can be tapped.
#[derive(Component)]
struct Marker(usize);

const IRON: [f32; 4] = [0.36, 0.17, 0.08, 1.0];
pub(crate) const GOLD: [f32; 4] = [0.95, 0.60, 0.12, 1.0];
pub(crate) const BLACK: [f32; 4] = [0.05, 0.05, 0.08, 1.0];
pub(crate) const WHITE: [f32; 4] = [0.92, 0.90, 0.85, 1.0];
pub(crate) const RED: [f32; 4] = [0.78, 0.07, 0.06, 1.0];
pub(crate) const BLUE: [f32; 4] = [0.05, 0.18, 0.60, 1.0];
const GLASS: [f32; 4] = [0.12, 0.30, 0.42, 1.0];
const STONE: [f32; 4] = [0.80, 0.68, 0.48, 1.0];
const OAK: [f32; 4] = [0.50, 0.30, 0.13, 1.0];
const MOSS: [f32; 4] = [0.16, 0.36, 0.12, 1.0];
const SHELL: [f32; 4] = [0.38, 0.24, 0.08, 1.0];
pub(crate) const ROSE: [f32; 4] = [0.95, 0.38, 0.52, 1.0];

pub(crate) fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Where the middle of a gizmo is, for markers, taps and sound.
fn middle(g: &Gizmo) -> Vec3 {
    let (x, y) = (g.x as f32, g.y as f32);
    match &g.kind {
        Kind::Ride { .. } => v(x + g.w as f32 * 0.5, y + 1.0, 0.0),
        Kind::Hand { arms, len, at, .. } => {
            let k = *len as f32 * 0.55;
            v(x + 0.5 + arms[*at].0 as f32 * k, y + 0.8 + arms[*at].1 as f32 * k, 0.0)
        }
        Kind::Ball { .. } => v(x + 1.0, y + 1.0, 0.0),
        Kind::Lever { .. } => v(x + 0.5, y + 1.0, 0.0),
        Kind::Plate { .. } => v(x + 0.5, y + 0.2, 0.0),
        Kind::Column { h, .. } | Kind::Sluice { h, .. } | Kind::Door { h, .. } => v(x + 0.5, y + *h as f32 * 0.5, 0.0),
        Kind::Wind { h, .. } | Kind::Jet { h, .. } => v(x + g.w as f32 * 0.5, y + *h as f32 * 0.5, 0.0),
    }
}

fn tap(mut taps: EventReader<Tap>, mut game: ResMut<Game>, cam: Query<(&Camera, &GlobalTransform), With<MainCam>>) {
    for t in taps.read() {
        let Ok((c, at)) = cam.single() else { continue };
        let Some(p) = on_lane(c, at, t.0) else { continue };
        // Large enough to hit with a thumb.
        let near = game
            .sim
            .gizmos
            .iter()
            .enumerate()
            .filter(|(_, g)| g.ready())
            .map(|(i, g)| {
                let m = middle(g).truncate();
                let reach = match &g.kind {
                    Kind::Ride { .. } => Vec2::new(g.w as f32 * 0.5 + 0.8, 3.6),
                    Kind::Hand { len, .. } => Vec2::splat(*len as f32 * 0.5 + 0.8),
                    Kind::Ball { .. } => Vec2::splat(1.8),
                    _ => Vec2::new(1.6, 3.0),
                };
                (i, ((p - m) / reach).abs().max_element())
            })
            .filter(|(_, d)| *d < 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = near {
            game.sim.tap(i);
        }
    }
}

pub(crate) fn beam(b: &mut MeshBuf, p: Vec3, q: Vec3, r: f32, c: [f32; 4]) {
    tube(b, &[p, q], |_| Vec2::splat(r), c);
}

/// A shape turned around the y axis: (radius, height) from bottom to top.
pub(crate) fn lathe(b: &mut MeshBuf, at: Vec3, profile: &[(f32, f32)], c: [f32; 4]) {
    const N: u32 = 28;
    let base = b.pos.len() as u32;
    for (i, p) in profile.iter().enumerate() {
        let (a, z) = (profile[i.saturating_sub(1)], profile[(i + 1).min(profile.len() - 1)]);
        let slope = Vec2::new(z.1 - a.1, a.0 - z.0).normalize_or(Vec2::X);
        for k in 0..N {
            let (s, co) = (k as f32 / N as f32 * TAU).sin_cos();
            b.vert(at + v(co * p.0, p.1, s * p.0), v(co * slope.x, slope.y, s * slope.x), c, 0.0);
        }
    }
    for i in 0..profile.len() as u32 - 1 {
        for k in 0..N {
            let (a, d) = (base + i * N + k, base + i * N + (k + 1) % N);
            b.idx.extend([a, a + N, d, d, a + N, d + N]);
        }
    }
}

/// An ellipsoid.
pub(crate) fn blob(b: &mut MeshBuf, at: Vec3, r: Vec3, c: [f32; 4]) {
    const N: usize = 14;
    let base = b.pos.len() as u32;
    for i in 0..=N {
        for k in 0..N * 2 {
            let (sa, ca) = (i as f32 / N as f32 * PI).sin_cos();
            let (sb, cb) = (k as f32 / N as f32 * PI).sin_cos();
            let n = v(sa * cb, ca, sa * sb);
            b.vert(at + n * r, (n / r).normalize_or(Vec3::Y), c, 0.0);
        }
    }
    let w = N as u32 * 2;
    for i in 0..N as u32 {
        for k in 0..w {
            let (a, d) = (base + i * w + k, base + i * w + (k + 1) % w);
            b.idx.extend([a, d, a + w, d, d + w, a + w]);
        }
    }
}

pub(crate) fn slab(b: &mut MeshBuf, a: Vec3, z: Vec3, c: [f32; 4]) {
    b.slab(a, z, 0.05, c);
}

/// A fat arrow pointing down at the origin, facing the camera.
fn arrow(b: &mut MeshBuf) {
    let rim = [(0.0, 0.0), (0.52, 0.58), (0.22, 0.58), (0.22, 1.15), (-0.22, 1.15), (-0.22, 0.58), (-0.52, 0.58)];
    let z = 0.14;
    let front = rim.map(|(x, y)| b.vert(v(x, y, z), Vec3::Z, GOLD, 0.0));
    b.idx.extend([front[0], front[1], front[6], front[2], front[3], front[4], front[2], front[4], front[5]]);
    for i in 0..rim.len() {
        let (p, q) = (rim[i], rim[(i + 1) % rim.len()]);
        let n = v(q.1 - p.1, p.0 - q.0, 0.0).normalize();
        b.quad([v(p.0, p.1, -z), v(q.0, q.1, -z), v(q.0, q.1, z), v(p.0, p.1, z)], n, [0.62, 0.30, 0.05, 1.0]);
    }
}

/// A lattice girder between two points, `w` wide.
fn girder(b: &mut MeshBuf, p: Vec3, q: Vec3, w: f32, c: [f32; 4]) {
    let n = (p.distance(q) / w).round().max(1.0) as i32;
    let side = (q - p).normalize().cross(Vec3::Z).normalize_or(Vec3::X) * w * 0.5;
    beam(b, p - side, q - side, 0.07, c);
    beam(b, p + side, q + side, 0.07, c);
    for i in 0..n {
        let (a, z) = (p.lerp(q, i as f32 / n as f32), p.lerp(q, (i + 1) as f32 / n as f32));
        beam(b, a - side, z + side, 0.035, c);
        beam(b, a + side, z - side, 0.035, c);
        beam(b, z - side, z + side, 0.045, c);
    }
}

/// Doors and their levers share a colour.
fn paint(door: usize) -> [f32; 4] {
    [RED, BLUE, GOLD][door / 2 % 3]
}

/// A spoked wheel, facing the camera.
fn wheel(b: &mut MeshBuf, at: Vec3, r: f32) {
    let rim: Vec<Vec3> = (0..=24)
        .map(|k| {
            let (s, c) = (k as f32 / 24.0 * TAU).sin_cos();
            at + v(c * r, s * r, 0.0)
        })
        .collect();
    tube(b, &rim, |_| Vec2::splat(0.075), BLACK);
    for k in 0..4 {
        let (s, c) = (k as f32 / 4.0 * PI).sin_cos();
        let d = v(c * r, s * r, 0.0);
        beam(b, at - d, at + d, 0.045, GOLD);
    }
    blob(b, at, v(0.13, 0.13, 0.12), GOLD);
}

/// The part that moves of gizmo `i`, around the origin; see `pose` for where that goes.
fn moving(i: usize, g: &Gizmo) -> MeshBuf {
    let mut m = MeshBuf::default();
    let b = &mut m;
    let w = g.w as f32;
    // What a plate works wears the colour of that plate.
    let flag = if g.wired { paint(i) } else { BLUE };
    match g.prop {
        Prop::Lift => {
            slab(b, v(0.0, 0.72, -1.1), v(w, 1.0, 1.1), IRON);
            slab(b, v(-0.06, 0.62, 1.0), v(w + 0.06, 0.92, 1.16), GOLD);
            for (x, z) in [(0.08, -1.0), (w - 0.08, -1.0), (0.08, 1.0), (w - 0.08, 1.0)] {
                beam(b, v(x, 1.0, z), v(x, 4.0, z), 0.07, IRON);
            }
            slab(b, v(-0.12, 3.95, -1.15), v(w + 0.12, 4.15, 1.15), IRON);
            lathe(b, v(w * 0.5, 4.15, 0.0), &[(1.1, 0.0), (0.8, 0.22), (0.12, 0.38), (0.10, 0.75), (0.0, 0.8)], GOLD);
            // Art nouveau railing at the back.
            for i in 0..7 {
                let x = w * (i as f32 + 0.5) / 7.0;
                beam(b, v(x, 1.0, -1.0), v(x, 1.8, -1.0), 0.03, GOLD);
            }
            beam(b, v(0.0, 1.8, -1.0), v(w, 1.8, -1.0), 0.05, GOLD);
        }
        Prop::ClockHand => {
            let Kind::Hand { len, .. } = g.kind else { return m };
            let l = len as f32 + 0.5;
            // Top edge level with y = 0.15: the floor, when it points sideways.
            slab(b, v(0.2, -0.13, -0.75), v(l * 0.72, 0.15, 0.75), BLACK);
            slab(b, v(l * 0.72, -0.10, -0.55), v(l, 0.15, 0.55), BLACK);
            slab(b, v(0.6, -0.17, 0.73), v(l * 0.7, 0.0, 0.80), GOLD);
            blob(b, v(l * 0.72, 0.0, 0.62), v(0.42, 0.42, 0.14), GOLD);
            blob(b, v(l, 0.0, 0.0), v(0.34, 0.2, 0.55), GOLD);
            blob(b, v(0.0, 0.0, 0.55), v(0.55, 0.55, 0.4), GOLD);
        }
        Prop::Bascule => {
            let Kind::Hand { len, .. } = g.kind else { return m };
            let l = len as f32 + 0.5;
            slab(b, v(0.3, -0.12, -1.15), v(l, 0.15, 1.15), [0.35, 0.40, 0.45, 1.0]);
            for i in 0..=7 {
                let x = 0.5 + (l - 0.6) * i as f32 / 7.0;
                beam(b, v(x, 0.1, -1.1), v(x, 0.95, -1.1), 0.05, RED);
                slab(b, v(x - 0.1, 0.13, -1.05), v(x + 0.1, 0.165, 1.05), WHITE);
            }
            beam(b, v(0.3, 0.95, -1.1), v(l, 0.95, -1.1), 0.07, RED);
            slab(b, v(0.3, -0.42, 0.95), v(l, -0.10, 1.12), RED);
            slab(b, v(l - 0.5, -0.36, 1.0), v(l - 0.1, -0.14, 1.2), GOLD);
        }
        Prop::Column => {
            let Kind::Column { h, .. } = g.kind else { return m };
            let h = h as f32;
            slab(b, v(-0.5, 0.0, -0.75), v(0.5, 0.55, 0.75), STONE);
            lathe(b, v(0.0, 0.5, 0.0), &[(0.62, 0.0), (0.62, 0.2), (0.48, 0.32), (0.44, h * 0.5), (0.40, h - 1.6), (0.55, h - 1.4), (0.62, h - 1.2)], STONE);
            slab(b, v(-0.5, h - 0.72, -0.62), v(0.5, h - 0.45, 0.62), STONE);
            // The carved band that winds up the shaft.
            let n = 150;
            let band: Vec<Vec3> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let (s, c) = (t * TAU * 5.0).sin_cos();
                    v(c * 0.46, 0.95 + t * (h - 2.4), s * 0.46)
                })
                .collect();
            tube(b, &band, |_| Vec2::splat(0.05), [0.55, 0.40, 0.24, 1.0]);
            blob(b, v(0.0, h - 0.2, 0.0), v(0.28, 0.3, 0.28), GOLD);
        }
        Prop::Train => {
            // Everybody rides on the roof.
            let n = 24;
            let line: Vec<Vec3> = (0..=n).map(|i| v(-1.5 + (w + 3.0) * i as f32 / n as f32, 0.25, 0.0)).collect();
            let nose = move |t: f32| {
                let e = ((w + 3.0) * 0.5 - (t - 0.5).abs() * (w + 3.0)) / 2.0;
                e.clamp(0.0, 1.0).powf(0.55)
            };
            tube(b, &line, |t| Vec2::new(0.75, 1.1) * nose(t).max(0.05), WHITE);
            tube(b, &line[3..n - 2].iter().map(|p| *p + v(0.0, -0.22, 0.12)).collect::<Vec<_>>(), |_| Vec2::new(0.12, 1.02), BLUE);
            for i in 0..5 {
                let x = 0.35 + i as f32 * (w - 0.4) / 5.0;
                slab(b, v(x, 0.28, 1.04), v(x + 0.55, 0.68, 1.14), GLASS);
            }
            for x in [-0.6, w + 0.1] {
                slab(b, v(x, 0.35, 0.80), v(x + 0.5, 0.65, 0.98), GLASS);
            }
        }
        Prop::Gondola => {
            slab(b, v(0.0, 0.72, -1.05), v(w, 1.0, 1.05), RED);
            slab(b, v(0.0, 0.40, -1.0), v(w, 0.74, 1.0), WHITE);
            slab(b, v(0.0, 1.0, -1.05), v(w, 1.7, -0.92), RED);
            for (x, z) in [(0.08, -1.0), (w - 0.08, -1.0), (0.08, 1.0), (w - 0.08, 1.0)] {
                beam(b, v(x, 1.0, z), v(x, 3.8, z), 0.06, WHITE);
            }
            slab(b, v(-0.1, 3.75, -1.15), v(w + 0.1, 4.0, 1.15), RED);
            beam(b, v(w * 0.5, 4.0, 0.0), v(w * 0.5, 5.6, 0.0), 0.10, BLACK);
            for s in [-0.4, 0.4] {
                blob(b, v(w * 0.5 + s, 5.6, 0.0), v(0.24, 0.24, 0.12), BLACK);
            }
        }
        Prop::Pearl => {
            blob(b, Vec3::ZERO, v(1.0, 1.0, 1.0), ROSE);
            for k in 0..3 {
                let a = k as f32 * TAU / 3.0;
                let ring: Vec<Vec3> = (0..=30).map(|i| {
                    let t = i as f32 / 30.0 * TAU;
                    Quat::from_rotation_z(a) * v(t.cos() * 0.985, 0.42, t.sin() * 0.985) * v(1.0, 1.0, 1.0).normalize() * 1.70
                }).map(|p| p.normalize() * 1.0).collect();
                tube(b, &ring, |_| Vec2::splat(0.035), GOLD);
            }
        }
        Prop::Sluice => {
            let Kind::Sluice { h, .. } = g.kind else { return m };
            let h = h as f32;
            for i in 0..h as i32 * 2 {
                let y = i as f32 * 0.5;
                slab(b, v(0.12, y + 0.02, -1.25), v(0.88, y + 0.48, 1.25), if i % 2 == 0 { RED } else { [0.62, 0.05, 0.05, 1.0] });
            }
            beam(b, v(0.5, h, 0.0), v(0.5, h + 1.0, 0.0), 0.09, GOLD);
            blob(b, v(0.5, h + 1.1, 0.0), v(0.35, 0.35, 0.35), GOLD);
        }
        Prop::Turtle => {
            let mid = w * 0.5;
            blob(b, v(mid, 0.18, 0.0), v(w * 0.56, 0.82, 1.35), SHELL);
            blob(b, v(mid, -0.12, 0.0), v(w * 0.60, 0.42, 1.45), MOSS);
            // Plates.
            for i in 0..3 {
                for s in [-1.0f32, 1.0] {
                    let x = mid + (i as f32 - 1.0) * 1.05;
                    blob(b, v(x, 0.52, s * 0.62), v(0.46, 0.34, 0.50), [0.55, 0.36, 0.12, 1.0]);
                }
            }
            blob(b, v(w + 0.95, 0.35, 0.0), v(0.58, 0.46, 0.46), MOSS);
            beam(b, v(w - 0.3, -0.1, 0.0), v(w + 0.8, 0.25, 0.0), 0.30, MOSS);
            for s in [-0.36f32, 0.36] {
                blob(b, v(w + 1.15, 0.52, s), v(0.15, 0.15, 0.10), WHITE);
                blob(b, v(w + 1.22, 0.52, s * 1.2), v(0.08, 0.09, 0.06), BLACK);
            }
            for (x, s) in [(0.4, 1.0f32), (w - 0.7, 1.0), (0.4, -1.0), (w - 0.7, -1.0)] {
                blob(b, v(x, -0.25, s * 1.55), v(0.60, 0.14, 0.42), MOSS);
            }
        }
        Prop::Door => {
            let Kind::Door { h, .. } = g.kind else { return m };
            let h = h as f32;
            for k in 0..5 {
                let z = -1.1 + k as f32 * 0.55;
                beam(b, v(0.5, 0.0, z), v(0.5, h, z), 0.10, BLACK);
            }
            for y in [0.5, h * 0.5, h - 0.35] {
                slab(b, v(0.36, y - 0.10, -1.25), v(0.64, y + 0.10, 1.25), IRON);
            }
            // A shield in the colour of its lever, facing the player.
            slab(b, v(0.02, h * 0.5 - 0.62, 1.22), v(0.98, h * 0.5 + 0.62, 1.44), paint(i));
            blob(b, v(0.5, h * 0.5, 1.46), v(0.24, 0.24, 0.10), WHITE);
        }
        Prop::Lever => {
            let Kind::Lever { target, .. } = g.kind else { return m };
            beam(b, Vec3::ZERO, v(0.0, 1.9, 0.0), 0.09, BLACK);
            blob(b, v(0.0, 2.05, 0.0), Vec3::splat(0.32), paint(target));
        }
        Prop::Plate => {
            let Kind::Plate { target, .. } = g.kind else { return m };
            slab(b, v(0.06, 0.02, -1.0), v(0.94, 0.20, 1.25), paint(target));
            for x in [0.28, 0.72] {
                slab(b, v(x - 0.07, 0.17, -0.8), v(x + 0.07, 0.23, 1.05), WHITE);
            }
        }
        Prop::Boat => {
            // A broad wooden ferry with a flat deck.
            for (k, (y0, d)) in [(-0.85f32, 0.75f32), (-0.40, 0.35), (0.05, 0.10), (0.50, 0.0)].into_iter().enumerate() {
                let c = if k % 2 == 0 { OAK } else { [0.42, 0.24, 0.10, 1.0] };
                slab(b, v(d - 0.1, y0, -1.35 + d * 0.4), v(w - d + 0.1, y0 + 0.47, 1.35 - d * 0.4), c);
            }
            slab(b, v(-0.14, 0.72, 1.24), v(w + 0.14, 0.98, 1.46), flag);
            slab(b, v(-0.14, 0.72, -1.46), v(w + 0.14, 1.45, -1.24), flag);
            for s in [0.25, w - 0.25] {
                beam(b, v(s, 0.9, -1.35), v(s, 2.0, -1.35), 0.07, BLACK);
            }
            // Mast and furled sail at the back, out of the way.
            beam(b, v(w * 0.5, 0.8, -1.6), v(w * 0.5, 6.2, -1.6), 0.11, OAK);
            beam(b, v(w * 0.5 - 1.7, 5.2, -1.6), v(w * 0.5 + 1.7, 5.2, -1.6), 0.08, OAK);
            slab(b, v(w * 0.5 - 1.5, 2.9, -1.68), v(w * 0.5 + 1.5, 5.15, -1.56), WHITE);
            slab(b, v(w * 0.5 - 1.5, 3.7, -1.70), v(w * 0.5 + 1.5, 4.35, -1.54), flag);
            blob(b, v(w + 0.05, 1.55, -1.35), v(0.18, 0.24, 0.18), GOLD);
        }
        Prop::Carriage => {
            // An open coach for half of the way, and a strong horse for the rest.
            let c = w * 0.5;
            slab(b, v(-0.1, 0.62, -1.15), v(c, 1.0, 1.15), RED);
            slab(b, v(-0.1, 0.94, 1.02), v(c, 1.05, 1.20), GOLD);
            slab(b, v(-0.1, 1.0, -1.2), v(c, 2.0, -1.06), RED);
            slab(b, v(-0.14, 1.95, -1.24), v(c + 0.04, 2.08, -1.02), GOLD);
            for x in [0.55, c - 0.6] {
                for z in [-1.28f32, 1.28] {
                    wheel(b, v(x, -0.05, z), 0.72);
                }
                beam(b, v(x, -0.05, -1.28), v(x, -0.05, 1.28), 0.07, BLACK);
            }
            for z in [-0.62f32, 0.62] {
                beam(b, v(c - 0.2, 0.45, z), v(w - 0.5, 0.40, z), 0.05, OAK);
            }
            let (coat, mane) = ([0.36, 0.17, 0.07, 1.0], [0.08, 0.05, 0.04, 1.0]);
            blob(b, v(c + 1.65, 0.45, 0.0), v(1.32, 0.56, 0.55), coat);
            slab(b, v(c + 0.75, 0.80, -0.62), v(c + 2.2, 1.0, 0.62), flag);
            // Neck, head and ears reach out in front of the riders.
            tube(b, &[v(w - 0.45, 0.55, 0.0), v(w + 0.15, 1.35, 0.0), v(w + 0.42, 2.10, 0.0)], |t| Vec2::new(0.42 - 0.14 * t, 0.34 - 0.10 * t), coat);
            tube(b, &[v(w + 0.28, 2.18, 0.0), v(w + 0.75, 1.95, 0.0), v(w + 1.10, 1.62, 0.0)], |t| Vec2::splat(0.29 - 0.10 * t), coat);
            blob(b, v(w + 1.12, 1.62, 0.0), v(0.20, 0.17, 0.18), [0.75, 0.58, 0.48, 1.0]);
            tube(b, &[v(w - 0.55, 1.05, 0.0), v(w - 0.12, 1.70, 0.0), v(w + 0.18, 2.42, 0.0)], |_| Vec2::new(0.14, 0.12), mane);
            for z in [-0.16f32, 0.16] {
                blob(b, v(w + 0.28, 2.50, z), v(0.08, 0.22, 0.07), coat);
                blob(b, v(w + 0.66, 2.12, z * 1.55), v(0.07, 0.08, 0.05), BLACK);
            }
            for (x, lean) in [(c + 0.75, -0.12f32), (c + 1.05, 0.10), (w - 0.75, 0.14), (w - 0.45, -0.05)] {
                let z = if lean > 0.0 { 0.30 } else { -0.30 };
                beam(b, v(x, 0.35, z), v(x + lean, -0.45, z), 0.15, coat);
                beam(b, v(x + lean, -0.45, z), v(x + lean, -1.15, z), 0.10, mane);
            }
            tube(b, &[v(c + 0.40, 0.65, 0.0), v(c + 0.12, 0.35, 0.0), v(c + 0.10, -0.35, 0.0)], |t| Vec2::splat(0.12 + 0.05 * t), mane);
        }
        Prop::MineCart => {
            slab(b, v(0.0, 0.30, -1.0), v(w, 1.0, 1.0), [0.30, 0.32, 0.38, 1.0]);
            for y in [0.34, 0.86] {
                slab(b, v(-0.05, y, 0.96), v(w + 0.05, y + 0.12, 1.10), IRON);
            }
            for k in 0..=4 {
                let x = w * k as f32 / 4.0;
                slab(b, v(x - 0.07, 0.30, 0.97), v(x + 0.07, 1.0, 1.12), IRON);
            }
            slab(b, v(0.0, 1.0, -1.08), v(w, 1.7, -0.95), [0.30, 0.32, 0.38, 1.0]);
            for x in [0.7, w - 0.7] {
                for z in [-0.85f32, 0.85] {
                    wheel(b, v(x, 0.14, z), 0.36);
                }
            }
            blob(b, v(w + 0.08, 0.72, 0.55), v(0.12, 0.20, 0.20), GOLD);
        }
        Prop::Wind | Prop::Vent => {}
        _ => crate::party::moving(b, g),
    }
    m
}

/// What stands still around it, in level coordinates.
fn still(g: &Gizmo) -> MeshBuf {
    let mut m = MeshBuf::default();
    let b = &mut m;
    let (x, y, w) = (g.x as f32, g.y as f32, g.w as f32);
    match (g.prop, &g.kind) {
        (Prop::Lift, Kind::Ride { stops, .. }) => {
            // The tower's leg, with the shaft inside.
            let top = stops[1].1 as f32 + 9.0;
            let mid = x + w * 0.5;
            for s in [-1.0f32, 1.0] {
                girder(b, v(mid + s * 4.2, y - 1.0, -2.3), v(mid + s * 2.4, y + 7.0, -2.0), 0.9, IRON);
                girder(b, v(mid + s * 2.4, y + 7.0, -2.0), v(mid + s * 1.3, top, -1.8), 0.7, IRON);
                beam(b, v(mid + s * (w * 0.5 - 0.1), y - 1.0, -1.5), v(mid + s * (w * 0.5 - 0.1), top - 2.0, -1.5), 0.06, BLACK);
            }
            for (yy, r) in [(y + 7.0, 3.3), (top, 2.2)] {
                slab(b, v(mid - r, yy, -2.5), v(mid + r, yy + 0.35, -1.45), IRON);
                slab(b, v(mid - r - 0.1, yy + 0.3, -2.5), v(mid + r + 0.1, yy + 0.42, -1.4), GOLD);
            }
            let arch: Vec<Vec3> = (0..=16).map(|i| {
                let a = i as f32 / 16.0 * PI;
                v(mid + a.cos() * 3.2, y + 3.2 + a.sin() * 3.2, -1.75)
            }).collect();
            tube(b, &arch, |_| Vec2::splat(0.10), IRON);
            lathe(b, v(mid, top + 0.4, -1.9), &[(1.1, 0.0), (0.55, 2.2), (0.18, 5.0), (0.05, 7.0), (0.0, 7.1)], IRON);
        }
        (Prop::ClockHand, Kind::Hand { arms, .. }) if arms[0].0 >= 0 && arms[0] == (0, 1) => {
            // One tower and face for both hands.
            let (cx, cy) = (x + 1.0, y + 0.85);
            slab(b, v(cx - 3.6, 0.0, -4.2), v(cx + 3.6, cy + 6.2, -2.0), STONE);
            for i in 0..5 {
                let px = cx - 3.5 + i as f32 * 1.75;
                slab(b, v(px - 0.18, 0.0, -2.05), v(px + 0.18, cy + 6.4, -1.86), [0.66, 0.54, 0.36, 1.0]);
            }
            slab(b, v(cx - 4.0, cy + 6.0, -4.5), v(cx + 4.0, cy + 6.6, -1.7), GOLD);
            lathe(b, v(cx, cy + 6.6, -3.1), &[(3.4, 0.0), (2.0, 2.4), (1.5, 2.6), (1.5, 3.6), (0.9, 4.2), (0.12, 7.5), (0.0, 7.6)], [0.14, 0.24, 0.22, 1.0]);
            let disc = |b: &mut MeshBuf, r: f32, z: f32, c: [f32; 4]| blob(b, v(cx, cy, z), v(r, r, 0.12), c);
            disc(b, 4.7, -1.80, GOLD);
            disc(b, 4.4, -1.66, WHITE);
            for i in 0..12 {
                let (s, c) = (i as f32 / 12.0 * TAU).sin_cos();
                let l = if i % 3 == 0 { 0.9 } else { 0.5 };
                beam(b, v(cx + s * 3.9, cy + c * 3.9, -1.50), v(cx + s * (3.9 - l), cy + c * (3.9 - l), -1.50), 0.08, BLACK);
            }
        }
        (Prop::Bascule, Kind::Hand { .. }) => {
            // The bridge keeper's tower, on the quay behind the road.
            let (tx, z) = (x - 2.4, -2.6);
            lathe(b, v(tx, y + 0.6, z), &[(1.15, 0.0), (1.05, 0.4), (0.95, 3.6), (1.25, 4.0), (1.25, 4.3)], [0.58, 0.20, 0.13, 1.0]);
            lathe(b, v(tx, y + 4.9, z), &[(1.05, 0.0), (1.05, 1.3)], GLASS);
            for i in 0..8 {
                let (s, c) = (i as f32 / 8.0 * TAU).sin_cos();
                beam(b, v(tx + c * 1.08, y + 4.8, z + s * 1.08), v(tx + c * 1.08, y + 6.3, z + s * 1.08), 0.07, WHITE);
            }
            lathe(b, v(tx, y + 6.2, z), &[(1.45, 0.0), (1.40, 0.15), (0.9, 0.9), (0.25, 1.6), (0.10, 2.8), (0.0, 2.9)], [0.10, 0.38, 0.30, 1.0]);
        }
        (Prop::Train, Kind::Ride { stops, .. }) => {
            let end = stops[1].0 as f32 + w;
            slab(b, v(x - 0.5, y - 1.0, -0.7), v(end + 0.5, y - 0.62, 0.7), [0.62, 0.62, 0.66, 1.0]);
            for z in [-0.45, 0.45] {
                slab(b, v(x - 0.5, y - 0.64, z - 0.06), v(end + 0.5, y - 0.52, z + 0.06), BLACK);
            }
            let n = ((end - x) / 5.5) as i32;
            for i in 0..=n {
                let px = x + 0.6 + (end - x - 1.2) * i as f32 / n as f32;
                slab(b, v(px - 0.35, -3.0, -0.5), v(px + 0.35, y - 1.0, 0.5), [0.55, 0.55, 0.60, 1.0]);
            }
        }
        (Prop::Gondola, Kind::Ride { stops, .. }) => {
            let at = |s: (i32, i32)| v(s.0 as f32 + w * 0.5, s.1 as f32 + 5.75, 0.0);
            let (p, q) = (at(stops[0]), at(stops[1]));
            let d = (q - p).normalize();
            beam(b, p - d * 3.4, q + d * 3.4, 0.045, BLACK);
            for (e, foot) in [(p - d * 3.2, y + 1.0), (q + d * 3.2, stops[1].1 as f32 + 1.0)] {
                let back = v(e.x, e.y, -1.9);
                girder(b, v(e.x, foot - 1.0, -1.9), back + Vec3::Y * 0.5, 0.8, RED);
                beam(b, back, e, 0.12, RED);
                blob(b, e, v(0.5, 0.5, 0.16), GOLD);
            }
        }
        (Prop::Plate, Kind::Plate { .. }) => {
            slab(b, v(x - 0.10, y - 0.12, -1.15), v(x + 1.10, y + 0.05, 1.42), IRON);
        }
        (Prop::Boat, Kind::Ride { stops, .. }) => {
            // A post with a ring at either quay.
            for px in [stops[0].0 as f32 - 0.5, stops[1].0 as f32 + w + 0.5] {
                beam(b, v(px, y, 1.15), v(px, y + 1.9, 1.15), 0.16, OAK);
                blob(b, v(px, y + 1.95, 1.15), v(0.24, 0.16, 0.24), WHITE);
            }
        }
        (Prop::MineCart, Kind::Ride { stops, .. }) => {
            // Rails on a wooden trestle.
            let (p, q) = (x, stops[1].0 as f32 + w);
            for z in [-0.85f32, 0.85] {
                slab(b, v(p, y - 0.30, z - 0.10), v(q, y - 0.20, z + 0.10), IRON);
                let mut px = p + 1.0;
                while px < q {
                    beam(b, v(px, -2.0, z * 1.25), v(px, y - 0.35, z), 0.14, OAK);
                    beam(b, v(px, y - 0.6, z * 1.02), v((px + 3.0).min(q), y - 3.2, z * 1.1), 0.08, OAK);
                    px += 3.0;
                }
            }
            for k in 0..(q - p) as i32 {
                slab(b, v(p + k as f32 + 0.35, y - 0.44, -1.15), v(p + k as f32 + 0.65, y - 0.30, 1.15), OAK);
            }
        }
        (Prop::Pearl, _) => {
            slab(b, v(x - 0.3, y - 0.02, -1.2), v(x + 2.3, y + 0.12, 1.2), GOLD);
            // The tower it fell from.
            for (r, yy) in [(1.5, 7.0), (0.9, 12.0)] {
                blob(b, v(x + 0.5, y + yy, -3.4), Vec3::splat(r), ROSE);
            }
            lathe(b, v(x + 0.5, y - 4.0, -3.4), &[(0.5, 0.0), (0.45, 16.0), (0.10, 19.0), (0.0, 21.0)], WHITE);
            for s in [-1.0f32, 1.0] {
                beam(b, v(x + 0.5 + s * 2.6, y - 2.0, -3.4), v(x + 0.5, y + 7.0, -3.4), 0.22, WHITE);
            }
        }
        (Prop::Sluice, Kind::Sluice { h, .. }) => {
            let t = y + *h as f32 * 2.0 + 0.6;
            for z in [-1.45f32, 1.45] {
                beam(b, v(x + 0.5, y - 1.0, z), v(x + 0.5, t, z), 0.18, RED);
            }
            slab(b, v(x - 0.4, t, -2.0), v(x + 1.4, t + 0.25, 2.0), RED);
            slab(b, v(x - 0.7, t + 0.25, -2.3), v(x + 1.7, t + 0.45, 2.3), [0.08, 0.22, 0.12, 1.0]);
        }
        (Prop::Lever, Kind::Lever { target, .. }) => {
            slab(b, v(x - 0.05, y - 0.05, -1.35), v(x + 1.05, y + 0.38, -0.55), IRON);
            slab(b, v(x + 0.05, y + 0.36, -1.25), v(x + 0.95, y + 0.46, -0.65), paint(*target));
        }
        (Prop::Door, Kind::Door { h, .. }) => {
            // The back wall of the gatehouse, and the posts its roof rests on.
            let h = *h as f32;
            slab(b, v(x + 0.05, y - 0.2, -1.95), v(x + 3.95, y + h + 0.1, -1.45), [0.30, 0.31, 0.42, 1.0]);
            for px in [x + 0.05, x + 3.45] {
                slab(b, v(px, y - 0.2, -1.55), v(px + 0.5, y + h + 0.1, -1.15), STONE);
            }
        }
        (Prop::Vent, _) => {
            // A stone lip around a grate.
            slab(b, v(x - 0.12, y - 0.10, -1.25), v(x + w + 0.12, y + 0.07, 1.42), STONE);
            slab(b, v(x + 0.10, y - 0.05, -1.05), v(x + w - 0.10, y + 0.10, 1.22), BLACK);
            for k in 0..(g.w * 3) {
                let px = x + 0.25 + k as f32 * (w - 0.5) / (g.w * 3 - 1) as f32;
                beam(b, v(px, y + 0.10, -1.05), v(px, y + 0.10, 1.22), 0.05, IRON);
            }
            for px in [x - 0.12, x + w - 0.13] {
                slab(b, v(px, y - 0.75, 1.30), v(px + 0.25, y - 0.10, 1.46), RED);
            }
        }
        (Prop::Wind, Kind::Wind { push, .. }) if push.1 == 0 => {
            // Windsock on a pole.
            let p = v(x - 1.0, y - 1.0, -1.5);
            beam(b, p, p + Vec3::Y * 9.0, 0.08, WHITE);
            for i in 0..4 {
                let a = p + v(i as f32 * 0.6, 8.6 - i as f32 * 0.06, 0.0);
                tube(b, &[a, a + v(0.62, -0.05, 0.0)], |t| Vec2::splat(0.42 - 0.07 * (i as f32 + t)), if i % 2 == 0 { RED } else { WHITE });
            }
        }
        _ => crate::party::still(b, g),
    }
    m
}

/// Clothes for the plain steel in some levels, by world and level. The city events bring their own.
fn dressing(here: (usize, usize)) -> MeshBuf {
    let mut m = MeshBuf::default();
    let b = &mut m;
    match here {
        // Tokyo: the snow lies in a shrine gate.
        (1, 11) => {
            for x in [41.0f32, 47.0] {
                slab(b, v(x - 0.18, 8.0, -1.95), v(x + 1.18, 14.05, 1.42), RED);
                slab(b, v(x - 0.26, 8.0, -2.0), v(x + 1.26, 8.7, 1.50), BLACK);
                beam(b, v(x + 0.5, 0.5, -2.3), v(x + 0.5, 14.0, -2.3), 0.38, RED);
            }
            slab(b, v(39.6, 14.9, -2.0), v(49.4, 15.5, -0.6), RED);
            slab(b, v(39.0, 15.5, -2.2), v(50.0, 15.95, -0.4), BLACK);
            slab(b, v(40.3, 12.6, -2.2), v(48.7, 13.1, -1.7), RED);
            slab(b, v(44.0, 13.1, -2.1), v(45.0, 14.9, -1.8), GOLD);
            for x in [41.5f32, 47.5] {
                slab(b, v(x - 0.4, 14.0, -1.7), v(x + 0.4, 15.0, -0.9), RED);
            }
        }
        // Istanbul: the steel is a minaret.
        (2, 10) => {
            slab(b, v(21.80, 1.0, -1.95), v(24.20, 18.98, 1.42), STONE);
            for (y, h, c) in [(4.0, 0.3, BLUE), (9.0, 0.3, BLUE), (13.0, 0.45, WHITE), (18.2, 0.35, BLUE)] {
                slab(b, v(21.72, y, -2.02), v(24.28, y + h, 1.50), c);
            }
            for y in [5.4f32, 10.2, 14.6] {
                slab(b, v(22.62, y, 1.3), v(23.38, y + 1.5, 1.48), BLACK);
                blob(b, v(23.0, y + 1.5, 1.40), v(0.38, 0.5, 0.08), BLACK);
            }
            // The spire stands behind, so the roof stays free to land on.
            lathe(b, v(23.0, 14.0, -3.2), &[(0.85, 0.0), (0.80, 7.0), (1.25, 7.5), (1.25, 7.9), (0.70, 8.0), (0.66, 11.0), (0.95, 11.2), (0.10, 15.0), (0.0, 15.2)], STONE);
            blob(b, v(23.0, 29.3, -3.2), v(0.22, 0.22, 0.22), GOLD);
        }
        _ => {}
    }
    m
}

/// Spawns the machinery with its level.
fn build(mut commands: Commands, game: Res<Game>, kit: Res<Kit>, mut meshes: ResMut<Assets<Mesh>>, old: Query<(), With<Moving>>, mut last: Local<(usize, usize)>) {
    let here = (game.world, game.index);
    if game.sim.gizmos.is_empty() || (*last == here && !old.is_empty()) {
        *last = here;
        return;
    }
    *last = here;
    commands.spawn((LevelEntity, Mesh3d(meshes.add(dressing(here).into_mesh())), MeshMaterial3d(kit.shell.clone()), Transform::default()));
    for (i, g) in game.sim.gizmos.iter().enumerate() {
        let mat = MeshMaterial3d(kit.shell.clone());
        commands.spawn((LevelEntity, Moving(i), Mesh3d(meshes.add(moving(i, g).into_mesh())), mat.clone(), Transform::default()));
        // A windsock needs ground to stand on.
        let still = if g.prop == Prop::Wind && !game.sim.solid(g.x - 1, g.y - 1) { MeshBuf::default() } else { still(g) };
        commands.spawn((LevelEntity, Mesh3d(meshes.add(still.into_mesh())), mat.clone(), Transform::default()));
        let mut b = MeshBuf::default();
        arrow(&mut b);
        commands.spawn((LevelEntity, Marker(i), Mesh3d(meshes.add(b.into_mesh())), mat, Transform::default(), Visibility::Hidden, NotShadowCaster));
    }
}

/// Position and turn of a moving part.
fn pose(g: &Gizmo, alpha: f32, t: f32) -> Transform {
    let (px, py) = g.place(alpha);
    match &g.kind {
        Kind::Ride { .. } => {
            let rolling = g.vehicle() && g.wait > 0;
            let bob = match g.prop {
                Prop::Turtle | Prop::Boat | Prop::DragonBoat | Prop::Moon | Prop::Balloon => (t * 1.3).sin() * 0.05,
                Prop::Carriage if rolling => (px * 2.4).sin().abs() * 0.07,
                _ => 0.0,
            };
            Transform::from_xyz(px, py + bob, 0.0)
        }
        Kind::Hand { arms, at, swing, .. } => {
            let angle = |k: usize| (arms[k].1 as f32).atan2(arms[k].0 as f32);
            let to = angle(*at);
            let from = angle((*at + arms.len() - 1) % arms.len());
            let p = 1.0 - ((*swing as f32 - alpha) / SWING as f32).clamp(0.0, 1.0);
            // Overshoots a little and settles.
            let e = if *swing == 0 { 1.0 } else { p * p * (3.0 - 2.0 * p) + (p * PI).sin() * 0.04 };
            let d = (to - from + PI).rem_euclid(TAU) - PI;
            let a = from + d * e;
            // Diagonal arms are stairs; sideways ones a floor.
            Transform::from_xyz(px + 0.5, py + 0.85, 0.0)
                .with_rotation(Quat::from_rotation_z(a) * Quat::from_rotation_x(if a.cos() < -0.01 { PI } else { 0.0 }))
                .with_scale(v(if arms[*at].0 != 0 && arms[*at].1 != 0 { 1.38 } else { 1.0 }, 1.0, 1.0))
        }
        Kind::Ball { .. } => Transform::from_xyz(px + 1.0, py + 1.0, 0.0).with_rotation(Quat::from_rotation_z(-px)),
        Kind::Column { dir, fate, clock, .. } => {
            let p = match fate {
                Fate::Ready => 0.0,
                Fate::Going => ((*clock as f32 + alpha) / TOPPLE as f32).min(1.0).powf(2.4),
                Fate::Done => 1.0,
            };
            let d = *dir as f32;
            // Tips over the edge of its foot.
            let hinge = v(px + 0.5 + d * 0.5, py, 0.0);
            let q = Quat::from_rotation_z(-d * p * FRAC_PI_2);
            Transform::from_translation(hinge + q * v(-d * 0.5, 0.0, 0.0)).with_rotation(q)
        }
        Kind::Lever { .. } => Transform::from_xyz(px + 0.5, py + 0.35, -0.95),
        Kind::Sluice { .. } | Kind::Wind { .. } | Kind::Door { .. } | Kind::Jet { .. } | Kind::Plate { .. } => Transform::from_xyz(px, py, 0.0),
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run(
    game: Res<Game>,
    time: Res<Time>,
    mut parts: Query<(&Moving, &mut Transform), Without<Marker>>,
    mut marks: Query<(&Marker, &mut Transform, &mut Visibility), Without<Moving>>,
    mut at: EventWriter<PlayAt>,
    mut fx: EventWriter<Fx>,
    (mut eased, mut last): (Local<Vec<f32>>, Local<(usize, usize, bool, u32)>),
) {
    // Another level, another try or a cut in a comic: everything is where it belongs at once.
    let now = (game.world, game.index, game.demo, game.sim.tick);
    let cut = (now.0, now.1, now.2) != (last.0, last.1, last.2) || now.3.abs_diff(last.3) > 40;
    *last = now;
    let t = time.elapsed_secs();
    let alpha = game.acc.clamp(0.0, 1.0);
    let quiet = if game.demo { 0.3 } else { 1.0 };
    for (m, mut tf) in parts.iter_mut() {
        let Some(g) = game.sim.gizmos.get(m.0) else { continue };
        *tf = pose(g, alpha, t);
        if eased.len() <= m.0 {
            eased.resize(m.0 + 1, 0.0);
        }
        let ease = &mut eased[m.0];
        let mut follow = |goal: f32, pace: f32| {
            *ease = if cut { goal } else { *ease + (goal - *ease) * (1.0 - (-time.delta_secs() * pace).exp()) };
            *ease
        };
        match g.kind {
            // Gates are hauled up into their frames.
            Kind::Sluice { h, open } => tf.translation.y += follow(if open { h as f32 } else { 0.0 }, 3.0),
            Kind::Door { h, open, .. } => tf.translation.y += follow(if open { h as f32 - 0.1 } else { 0.0 }, 7.0),
            Kind::Plate { down, .. } => tf.translation.y -= follow(if down { 0.13 } else { 0.0 }, 14.0),
            Kind::Lever { pulled, .. } => tf.rotation = Quat::from_rotation_z(follow(if pulled { -0.65 } else { 0.65 }, 9.0)),
            _ => {}
        }
        if let Kind::Ball { fate: Fate::Going, .. } = g.kind {
            if game.ticking && (t * 14.0).fract() < time.delta_secs() * 14.0 {
                fx.write(Fx::Land(tf.translation - Vec3::Y, 0.5));
            }
        }
    }
    for (m, mut tf, mut vis) in marks.iter_mut() {
        let Some(g) = game.sim.gizmos.get(m.0) else { continue };
        // Things that run by themselves need no pointing out.
        let own = match &g.kind {
            Kind::Ride { dwell, at, .. } => dwell[*at] > 0,
            Kind::Hand { every, .. } => *every > 0,
            _ => false,
        };
        let show = g.ready() && !own && !game.demo && !game.sim.finished;
        vis.set_if_neq(if show { Visibility::Visible } else { Visibility::Hidden });
        let up = match &g.kind {
            Kind::Ride { .. } => 4.3,
            Kind::Sluice { h, .. } => *h as f32 * 0.5 + 2.6,
            Kind::Ball { .. } => 1.3,
            _ => 0.6,
        };
        tf.translation = middle(g) + v(0.0, up + (t * 3.6).sin().abs() * 0.35, 1.0);
        tf.rotation = Quat::from_rotation_y((t * 1.8).sin() * 0.45);
    }
    for e in &game.news {
        let (i, s, vol) = match e {
            Event::Tapped(i) => (*i, Sfx::Machine, 1.0),
            Event::Arrived(i) => (*i, Sfx::Land, 0.8),
            _ => continue,
        };
        if let Some(g) = game.sim.gizmos.get(i) {
            at.write(PlayAt(s, middle(g), vol * quiet));
        }
    }
}

/// Streaks of air in the wind.
fn breeze(game: Res<Game>, settings: Res<Settings>, time: Res<Time>, mut ps: ResMut<Particles>, mut owed: Local<f32>) {
    if !game.ticking || settings.particles == 0 {
        return;
    }
    *owed += time.delta_secs().min(0.1) * 26.0;
    let mut r = ps.rng();
    while *owed > 1.0 {
        *owed -= 1.0;
        for g in &game.sim.gizmos {
            let Kind::Wind { h, push } = g.kind else { continue };
            let (w, h) = (g.w as f32, h as f32);
            if r.f() > w * h / 110.0 {
                continue;
            }
            let dir = v(push.0 as f32, push.1 as f32, 0.0);
            ps.add(Puff {
                pos: v(g.x as f32 + r.f() * w, g.y as f32 + r.f() * h, r.r(-1.2, 1.2)),
                vel: dir * r.r(5.0, 8.0) + Vec3::Y * r.r(-0.2, 0.2),
                life: r.r(0.5, 0.9),
                size: (0.05, 0.03),
                from: Vec4::new(1.0, 0.98, 0.94, 0.75),
                to: Vec4::new(1.0, 0.98, 0.94, 0.0),
                tile: Tile::Streak,
                stretch: 0.22,
                ..default()
            });
        }
    }
}

/// Vents hiss, then blow.
fn steam(game: Res<Game>, settings: Res<Settings>, time: Res<Time>, mut ps: ResMut<Particles>, mut at: EventWriter<PlayAt>, mut owed: Local<f32>, mut was: Local<Vec<bool>>) {
    if !game.ticking {
        return;
    }
    *owed += time.delta_secs().min(0.1) * 130.0;
    let n = owed.floor();
    *owed -= n;
    let fire = game.land() == 2;
    // On Bastille Day they are fountains of sparks.
    let sparks = game.world == EVENTS && game.city == 0;
    let mut r = ps.rng();
    was.resize(game.sim.gizmos.len(), false);
    for (g, was) in game.sim.gizmos.iter().zip(was.iter_mut()) {
        let Kind::Jet { h, off, clock, .. } = g.kind else { continue };
        let (on, soon) = (g.blowing(), clock + HISS >= off);
        if on && !*was {
            at.write(PlayAt(if fire || sparks { Sfx::Sizzle } else { Sfx::Splash }, middle(g), if game.demo { 0.2 } else { 0.7 }));
        }
        *was = on;
        // Without particles a blowing vent still has to be seen.
        if (!on && !soon) || (settings.particles == 0 && !on) {
            continue;
        }
        let (w, h) = (g.w as f32, h as f32);
        for _ in 0..if on { n as i32 } else { (n * 0.3) as i32 + (r.f() < 0.3) as i32 } {
            let life = if on { r.r(0.45, 0.65) } else { r.r(0.3, 0.6) };
            let up = if on { h / 0.55 * r.r(0.75, 1.1) } else { r.r(0.8, 1.8) };
            if sparks {
                ps.add(Puff {
                    pos: v(g.x as f32 + r.r(0.3, 0.7) * w, g.y as f32 + 0.15, r.r(-0.3, 0.5)),
                    vel: v(r.r(-1.8, 1.8), up * 1.5, r.r(-0.6, 0.6)),
                    life: life * 1.5,
                    size: (0.28, 0.06),
                    from: Vec4::new(1.0, 0.62, 0.04, 1.0),
                    to: Vec4::new(0.95, 0.16, 0.02, 1.0),
                    tile: Tile::Drop,
                    gravity: 11.0,
                    stretch: 0.04,
                    ..default()
                });
                continue;
            }
            let (from, to) = if fire {
                (Vec4::new(1.0, 0.72, 0.18, 0.95), Vec4::new(0.85, 0.12, 0.02, 0.0))
            } else {
                (Vec4::new(0.95, 0.99, 1.0, 0.85), Vec4::new(0.70, 0.86, 0.96, 0.0))
            };
            ps.add(Puff {
                pos: v(g.x as f32 + r.r(0.15, 0.85) * w, g.y as f32 + 0.1, r.r(-0.8, 1.0)),
                vel: v(r.r(-0.5, 0.5), up, 0.0),
                life,
                size: if on { (0.42, r.r(0.8, 1.3)) } else { (0.12, 0.35) },
                from,
                to,
                light: if fire { 0.8 } else { 0.0 },
                tile: Tile::Smoke,
                spin: r.r(-2.0, 2.0),
                ..default()
            });
        }
    }
}
