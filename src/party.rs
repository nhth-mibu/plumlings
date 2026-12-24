//! What the city events are made of: their own machinery, and the decorations around a level.

use crate::landmarks::{beam, blob, lathe, slab, v, BLACK, BLUE, GOLD, RED, ROSE, WHITE};
use crate::pen::tube;
use crate::terrain::MeshBuf;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use plumlings_core::{Cell, Gizmo, Kind, Prop, Sim};

const LEAF: [f32; 4] = [0.10, 0.34, 0.12, 1.0];
const LIME: [f32; 4] = [0.38, 0.56, 0.14, 1.0];
const WOOD: [f32; 4] = [0.30, 0.15, 0.07, 1.0];
const BLOSSOM: [f32; 4] = [0.98, 0.62, 0.74, 1.0];
const PEACH: [f32; 4] = [0.96, 0.36, 0.50, 1.0];
const ORANGE: [f32; 4] = [0.95, 0.42, 0.04, 1.0];
const MOONLIGHT: [f32; 4] = [0.98, 0.88, 0.52, 1.0];
const CLOUD: [f32; 4] = [0.93, 0.94, 0.98, 1.0];

/// A small, light ellipsoid for things that come in dozens.
pub(crate) fn bead(b: &mut MeshBuf, at: Vec3, r: Vec3, c: [f32; 4]) {
    const N: u32 = 5;
    let base = b.pos.len() as u32;
    for i in 0..=N {
        for k in 0..N * 2 {
            let (sa, ca) = (i as f32 / N as f32 * PI).sin_cos();
            let (sb, cb) = (k as f32 / N as f32 * PI).sin_cos();
            let n = v(sa * cb, ca, sa * sb);
            b.vert(at + n * r, (n / r).normalize_or(Vec3::Y), c, 0.0);
        }
    }
    let w = N * 2;
    for i in 0..N {
        for k in 0..w {
            let (a, d) = (base + i * w + k, base + i * w + (k + 1) % w);
            b.idx.extend([a, d, a + w, d, d + w, a + w]);
        }
    }
}

/// Turns what was added since `from` about `at`.
fn turn(b: &mut MeshBuf, from: usize, at: Vec3, q: Quat) {
    for p in &mut b.pos[from..] {
        *p = (at + q * (Vec3::from(*p) - at)).to_array();
    }
    for n in &mut b.nor[from..] {
        *n = (q * Vec3::from(*n)).to_array();
    }
}

/// The moving part of an event's machinery, around the origin.
pub fn moving(b: &mut MeshBuf, g: &Gizmo) {
    let w = g.w as f32;
    let mid = w * 0.5;
    match g.prop {
        Prop::Balloon => {
            // A wicker basket under a striped envelope.
            slab(b, v(0.0, 0.62, -1.1), v(w, 1.0, 1.1), WOOD);
            for (y, c) in [(0.30, [0.62, 0.40, 0.18, 1.0]), (0.48, [0.74, 0.50, 0.24, 1.0])] {
                slab(b, v(0.12, y, -1.0), v(w - 0.12, y + 0.18, 1.0), c);
            }
            slab(b, v(0.0, 1.0, -1.1), v(w, 1.75, -0.95), [0.74, 0.50, 0.24, 1.0]);
            for x in [0.12, w - 0.12] {
                for z in [-1.0f32, 1.0] {
                    beam(b, v(x, 0.9, z), v(mid + (x - mid) * 0.55, 4.9, z * 0.55), 0.045, BLACK);
                }
            }
            let r = |t: f32| 2.9 * (t * 2.75).sin().abs().max(0.24);
            let bands = [BLUE, WHITE, RED, WHITE, BLUE, GOLD];
            for (i, c) in bands.into_iter().enumerate() {
                let ring: Vec<(f32, f32)> = (0..=4)
                    .map(|k| {
                        let t = 0.05 + (i as f32 + k as f32 / 4.0) / bands.len() as f32 * 1.09;
                        (r(t), 4.8 + t * 5.2)
                    })
                    .collect();
                lathe(b, v(mid, 0.0, -0.3), &ring, c);
            }
            blob(b, v(mid, 4.8 + 1.13 * 5.2, -0.3), v(0.75, 0.2, 0.75), GOLD);
        }
        Prop::Moon => {
            // The full moon behind, and a cloud to stand on.
            blob(b, v(mid, 3.0, -2.3), v(3.1, 3.1, 0.7), MOONLIGHT);
            // The rabbit with its mortar.
            let dark = [0.80, 0.62, 0.28, 1.0];
            for (x, y, rx, ry) in [(-0.9, 2.6, 0.55, 0.75), (-0.7, 3.6, 0.36, 0.34), (-0.95, 4.25, 0.12, 0.46), (-0.60, 4.25, 0.12, 0.46), (0.8, 2.3, 0.50, 0.42), (0.8, 2.75, 0.62, 0.14)] {
                bead(b, v(mid + x, y, -1.62), v(rx, ry, 0.10), dark);
            }
            beam(b, v(mid - 0.4, 3.0, -1.60), v(mid + 0.75, 3.9, -1.60), 0.07, dark);
            slab(b, v(0.05, 0.62, -1.1), v(w - 0.05, 0.99, 1.1), CLOUD);
            for i in 0..=6 {
                let x = w * i as f32 / 6.0;
                let r = 0.42 + 0.16 * (i as f32 * 2.1).sin();
                bead(b, v(x, 0.48, 0.95), v(r * 1.15, r, 0.45), CLOUD);
                bead(b, v(x + 0.2, 0.42, -0.9), v(r * 1.2, r, 0.5), [0.80, 0.84, 0.93, 1.0]);
            }
        }
        Prop::DragonBoat => {
            let n = 26;
            let keel: Vec<Vec3> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32 * 2.0 - 1.0;
                    v(mid + t * (w * 0.5 + 1.2), 0.42 + t.abs().powi(5) * 0.85, 0.0)
                })
                .collect();
            let hull = |t: f32| Vec2::new(0.48, 1.2) * (1.0 - (t * 2.0 - 1.0).abs().powi(4) * 0.72);
            tube(b, &keel, hull, RED);
            tube(b, &keel.iter().map(|p| *p + v(0.0, 0.30, 0.05)).collect::<Vec<_>>(), |t| hull(t) * Vec2::new(0.16, 1.04), GOLD);
            slab(b, v(0.0, 0.80, -1.0), v(w, 1.0, 1.0), [0.62, 0.40, 0.18, 1.0]);
            // Scales along the side.
            for i in 0..(w * 2.0) as i32 {
                bead(b, v(0.25 + i as f32 * 0.5, 0.40, 1.13), v(0.22, 0.20, 0.10), if i % 2 == 0 { LEAF } else { LIME });
            }
            // The dragon's head looks ahead.
            let neck = [v(w + 0.6, 0.8, 0.0), v(w + 1.2, 1.5, 0.0), v(w + 1.5, 2.2, 0.0)];
            tube(b, &neck, |t| Vec2::new(0.46 - 0.10 * t, 0.42), LEAF);
            blob(b, v(w + 1.85, 2.45, 0.0), v(0.72, 0.42, 0.46), LEAF);
            blob(b, v(w + 2.35, 2.25, 0.0), v(0.46, 0.20, 0.36), RED);
            for s in [-1.0f32, 1.0] {
                bead(b, v(w + 1.95, 2.78, s * 0.30), Vec3::splat(0.17), WHITE);
                bead(b, v(w + 2.05, 2.80, s * 0.40), Vec3::splat(0.09), BLACK);
                beam(b, v(w + 1.55, 2.75, s * 0.22), v(w + 0.85, 3.5, s * 0.42), 0.08, GOLD);
                beam(b, v(w + 2.50, 2.35, s * 0.22), v(w + 3.05, 2.75, s * 0.5), 0.035, GOLD);
            }
            for k in 0..4 {
                bead(b, v(w + 1.1 - k as f32 * 0.17, 2.55 - k as f32 * 0.42, 0.0), v(0.30, 0.26, 0.10), ORANGE);
            }
            // The tail, and oars.
            tube(b, &[v(-0.7, 0.9, 0.0), v(-1.4, 1.6, 0.0), v(-1.3, 2.5, 0.0), v(-1.9, 2.9, 0.0)], |t| Vec2::splat(0.32 * (1.0 - t * 0.75)), LEAF);
            for i in 0..4 {
                let x = 0.7 + i as f32 * (w - 1.4) / 3.0;
                beam(b, v(x, 0.85, 1.05), v(x - 0.5, -0.35, 1.75), 0.05, WOOD);
                bead(b, v(x - 0.56, -0.48, 1.82), v(0.14, 0.34, 0.06), GOLD);
            }
        }
        Prop::Melon => {
            blob(b, Vec3::ZERO, Vec3::splat(1.0), [0.22, 0.50, 0.13, 1.0]);
            for k in 0..9 {
                let q = Quat::from_rotation_z(k as f32 / 9.0 * TAU);
                let line: Vec<Vec3> = (0..=12)
                    .map(|i| {
                        let (s, c) = (0.18 + i as f32 / 12.0 * (PI - 0.36)).sin_cos();
                        let sway = (i as f32 * 2.2).sin() * 0.05;
                        (q * v(s, sway, c)).normalize() * 0.985
                    })
                    .collect();
                tube(b, &line, |t| Vec2::splat(0.05 + 0.06 * (t * PI).sin()), [0.05, 0.19, 0.06, 1.0]);
            }
            beam(b, v(0.0, 0.0, 0.95), v(0.14, 0.12, 1.22), 0.06, WOOD);
        }
        Prop::Drum => {
            let from = b.pos.len();
            lathe(b, v(0.0, -1.1, 0.0), &[(0.78, 0.0), (0.95, 0.5), (0.99, 1.1), (0.95, 1.7), (0.78, 2.2)], RED);
            for y in [-1.0f32, 0.86] {
                lathe(b, v(0.0, y, 0.0), &[(0.86, 0.0), (0.92, 0.07), (0.86, 0.14)], GOLD);
            }
            blob(b, v(0.0, 1.10, 0.0), v(0.78, 0.05, 0.78), [0.95, 0.84, 0.62, 1.0]);
            blob(b, v(0.0, -1.10, 0.0), v(0.78, 0.05, 0.78), [0.95, 0.84, 0.62, 1.0]);
            for i in 0..12 {
                let (s, c) = (i as f32 / 12.0 * TAU).sin_cos();
                bead(b, v(c * 0.90, 0.78, s * 0.90), Vec3::splat(0.07), GOLD);
            }
            turn(b, from, Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2));
            // A star on the skin shows that it turns.
            for i in 0..5 {
                let (s, c) = (i as f32 / 5.0 * TAU + FRAC_PI_2).sin_cos();
                beam(b, v(0.0, 0.0, 1.16), v(c * 0.42, s * 0.42, 1.16), 0.06, RED);
            }
        }
        Prop::Pole => {
            let Kind::Column { h, .. } = g.kind else { return };
            let h = h as f32;
            // A bamboo raft of three stems, broad enough to walk on once it lies down.
            for z in [-0.62f32, 0.0, 0.62] {
                tube(b, &[v(0.0, 0.0, z), v(0.0, h * 0.5, z), v(0.0, h - 0.3, z)], |t| Vec2::splat(0.42 - 0.08 * t), LIME);
                for i in 0..(h * 0.9) as i32 {
                    slab(b, v(-0.47, 0.5 + i as f32 * 1.1, z - 0.40), v(0.47, 0.62 + i as f32 * 1.1, z + 0.40), LEAF);
                }
            }
            for i in 0..3 {
                let y = 1.2 + i as f32 * (h - 2.4) / 2.0;
                slab(b, v(-0.52, y, -1.05), v(0.52, y + 0.24, 1.05), RED);
            }
            // Leaves at the top, a lantern and the ring of charms.
            for i in 0..9 {
                let a = i as f32 / 9.0 * TAU;
                bead(b, v(a.cos() * 0.36, h - 0.15, a.sin() * 0.95), v(0.24, 0.42, 0.18), LEAF);
            }
            beam(b, v(0.0, h - 0.9, 0.9), v(0.0, h - 1.0, 1.5), 0.05, WOOD);
            lantern(b, v(0.0, h - 1.7, 1.45), 0.42, RED);
        }
        _ => {}
    }
}

/// What stands still around it, in level coordinates.
pub fn still(b: &mut MeshBuf, g: &Gizmo) {
    let (x, y, w) = (g.x as f32, g.y as f32, g.w as f32);
    match g.prop {
        Prop::Bonfire => {
            let c = x + w * 0.5;
            for i in 0..10 {
                let a = i as f32 / 10.0 * TAU + 0.2;
                let foot = v(c + a.cos() * w * 0.46, y, a.sin() * 1.0);
                beam(b, foot, v(c - a.cos() * 0.25, y + 3.4 + (i % 3) as f32 * 0.5, -a.sin() * 0.2), 0.17, if i % 2 == 0 { WOOD } else { [0.20, 0.09, 0.05, 1.0] });
            }
            for i in 0..12 {
                let a = i as f32 / 12.0 * TAU;
                bead(b, v(c + a.cos() * (w * 0.5 + 0.15), y + 0.12, a.sin() * 1.25), v(0.30, 0.24, 0.26), [0.48, 0.46, 0.48, 1.0]);
            }
        }
        Prop::Drum => {
            for s in [0.2, 1.8] {
                slab(b, v(x + s - 0.12, y - 0.02, -0.9), v(x + s + 0.12, y + 0.35, 0.9), WOOD);
            }
        }
        Prop::Pole => bead(b, v(x + 0.5, y + 0.05, 0.0), v(0.75, 0.22, 1.15), [0.48, 0.46, 0.48, 1.0]),
        _ => {}
    }
}

fn lantern(b: &mut MeshBuf, at: Vec3, r: f32, c: [f32; 4]) {
    bead(b, at, v(r, r * 1.12, r), c);
    for s in [-1.0f32, 1.0] {
        slab(b, at + v(-r * 0.45, s * r * 1.05 - 0.05, -r * 0.45), at + v(r * 0.45, s * r * 1.05 + 0.05, r * 0.45), GOLD);
    }
    beam(b, at - Vec3::Y * r * 1.1, at - Vec3::Y * r * 2.0, 0.035, GOLD);
}

/// A round crown of leaves or flowers on a trunk that leans a little.
fn tree(b: &mut MeshBuf, at: Vec3, size: f32, crown: &[[f32; 4]], fruit: Option<[f32; 4]>) {
    let lean = if (at.x as i32) % 2 == 0 { 0.35 } else { -0.35 };
    let top = at + v(lean, 2.3, 0.0) * size;
    tube(b, &[at, at + v(lean * 0.1, 1.0, 0.0) * size, top], |t| Vec2::splat((0.24 - 0.10 * t) * size), WOOD);
    for (i, (x, y, r)) in [(-1.05, 2.7, 0.80), (0.95, 2.6, 0.78), (0.0, 3.35, 0.95), (-0.5, 2.35, 0.70), (0.55, 3.0, 0.80), (-0.75, 3.3, 0.62), (1.35, 3.1, 0.55)].into_iter().enumerate() {
        beam(b, top - Vec3::Y * 0.3 * size, at + v(x + lean, y, 0.0) * size, 0.07 * size, WOOD);
        let c = at + v(x + lean, y, (i % 3) as f32 * 0.22 - 0.25) * size;
        bead(b, c, v(r, r * 0.80, r * 0.7) * size, crown[i % crown.len()]);
        if let Some(f) = fruit {
            for k in 0..3 {
                let a = (i * 3 + k) as f32 * 2.4;
                bead(b, c + v(a.cos() * r * 0.7, a.sin() * r * 0.5, r * 0.62) * size, Vec3::splat(0.17 * size), f);
            }
        }
    }
}

/// What a city puts up on its streets.
fn stand(b: &mut MeshBuf, city: usize, at: Vec3, nth: usize) {
    match city {
        // Paris: a flag on a pole.
        0 => {
            beam(b, at, at + Vec3::Y * 5.0, 0.07, BLACK);
            bead(b, at + Vec3::Y * 5.1, Vec3::splat(0.16), GOLD);
            for (i, c) in [BLUE, WHITE, RED].into_iter().enumerate() {
                let x = 0.08 + i as f32 * 0.62;
                slab(b, at + v(x, 3.6 - i as f32 * 0.05, -0.04), at + v(x + 0.64, 4.9 - i as f32 * 0.05, 0.04), c);
            }
        }
        // London: barrels, or Guy Fawkes in straw.
        1 if nth.is_multiple_of(2) => {
            for (x, y) in [(-0.55, 0.0), (0.55, 0.0), (0.0, 1.15)] {
                lathe(b, at + v(x, y, 0.0), &[(0.38, 0.0), (0.52, 0.35), (0.52, 0.75), (0.38, 1.12), (0.0, 1.12)], WOOD);
                for r in [0.28, 0.78] {
                    lathe(b, at + v(x, y + r, 0.0), &[(0.51, 0.0), (0.55, 0.05), (0.51, 0.10)], BLACK);
                }
            }
        }
        1 => {
            let straw = [0.82, 0.62, 0.22, 1.0];
            beam(b, at, at + Vec3::Y * 2.0, 0.08, WOOD);
            beam(b, at + v(-0.8, 1.7, 0.0), at + v(0.8, 1.7, 0.0), 0.16, [0.24, 0.16, 0.34, 1.0]);
            bead(b, at + Vec3::Y * 1.35, v(0.42, 0.62, 0.32), [0.24, 0.16, 0.34, 1.0]);
            bead(b, at + Vec3::Y * 2.3, Vec3::splat(0.36), straw);
            lathe(b, at + Vec3::Y * 2.52, &[(0.72, 0.0), (0.70, 0.07), (0.34, 0.10), (0.26, 0.72), (0.0, 0.74)], BLACK);
            for s in [-0.9f32, 0.9] {
                bead(b, at + v(s, 1.7, 0.0), Vec3::splat(0.17), straw);
            }
        }
        // Rome: a parasol, and slices of melon.
        2 => {
            beam(b, at, at + Vec3::Y * 3.2, 0.07, WHITE);
            for i in 0..5 {
                let ring = |k: f32| (1.75 * (1.0 - k / 5.0).powf(0.7), 2.6 + k * 0.17);
                lathe(b, at, &[ring(i as f32), ring(i as f32 + 1.0)], if i % 2 == 0 { ORANGE } else { WHITE });
            }
            for s in [-1.0f32, 1.0] {
                let p = at + v(s * 0.9, 0.42, 0.25);
                bead(b, p, v(0.48, 0.42, 0.13), LEAF);
                bead(b, p + v(0.0, 0.07, 0.04), v(0.41, 0.36, 0.13), [0.90, 0.14, 0.14, 1.0]);
                for k in 0..4 {
                    bead(b, p + v(k as f32 * 0.16 - 0.24, 0.06 + (k % 2) as f32 * 0.12, 0.17), v(0.03, 0.05, 0.02), BLACK);
                }
            }
        }
        // Copenhagen: a tree with candles, hearts and a star.
        3 => {
            beam(b, at, at + Vec3::Y * 0.8, 0.16, WOOD);
            for (y, r) in [(0.6, 1.45), (1.6, 1.15), (2.5, 0.82), (3.3, 0.50)] {
                lathe(b, at + Vec3::Y * y, &[(0.0, 0.05), (r, 0.0), (r * 0.62, 0.55), (0.10, 1.35), (0.0, 1.4)], LEAF);
                let n = (r * 6.0) as i32;
                for i in 0..n {
                    let (s, c) = ((i as f32 + 0.5) / n as f32 * PI).sin_cos();
                    let p = at + v(c * r * 0.97, y + 0.02, s * r * 0.97);
                    if i % 2 == 0 {
                        slab(b, p + v(-0.04, 0.0, -0.04), p + v(0.04, 0.26, 0.04), WHITE);
                        bead(b, p + Vec3::Y * 0.36, v(0.06, 0.11, 0.06), GOLD);
                    } else {
                        for h in [-0.08f32, 0.08] {
                            bead(b, p + v(h, -0.10, 0.03), v(0.11, 0.13, 0.05), RED);
                        }
                        bead(b, p + v(0.0, -0.21, 0.03), v(0.10, 0.12, 0.05), RED);
                    }
                }
            }
            for i in 0..5 {
                let (s, c) = (i as f32 / 5.0 * TAU + FRAC_PI_2).sin_cos();
                beam(b, at + Vec3::Y * 4.85, at + v(c * 0.42, 4.85 + s * 0.42, 0.0), 0.08, GOLD);
            }
        }
        4 => tree(b, at, 1.25, &[BLOSSOM, [1.0, 0.76, 0.84, 1.0], [0.94, 0.50, 0.65, 1.0]], None),
        // Seoul: persimmon trees and stone lanterns.
        5 if nth.is_multiple_of(2) => tree(b, at, 1.1, &[[0.62, 0.30, 0.05, 1.0], [0.72, 0.18, 0.05, 1.0], [0.80, 0.46, 0.08, 1.0]], Some(ORANGE)),
        5 => {
            let stone = [0.56, 0.55, 0.58, 1.0];
            lathe(b, at, &[(0.55, 0.0), (0.50, 0.25), (0.20, 0.35), (0.18, 1.3), (0.50, 1.5), (0.50, 1.65)], stone);
            bead(b, at + Vec3::Y * 1.95, v(0.36, 0.32, 0.36), MOONLIGHT);
            lathe(b, at + Vec3::Y * 2.2, &[(0.80, 0.0), (0.72, 0.12), (0.22, 0.42), (0.10, 0.75), (0.0, 0.8)], stone);
        }
        // Istanbul: a bed of tulips.
        6 => {
            for i in 0..15 {
                let (col, row) = ((i % 5) as f32, (i / 5) as f32);
                let p = at + v(col * 0.52 - 1.04 + row * 0.17, 0.0, 0.45 - row * 0.40);
                let h = 0.80 + 0.18 * ((i * 7 % 5) as f32 / 4.0) + row * 0.22;
                beam(b, p, p + Vec3::Y * h, 0.035, LEAF);
                beam(b, p, p + v(0.20, h * 0.72, 0.04), 0.045, LIME);
                let c = [RED, GOLD, ROSE, WHITE, [0.45, 0.10, 0.45, 1.0]][(nth + i / 5) % 5];
                bead(b, p + Vec3::Y * (h + 0.12), v(0.15, 0.22, 0.15), c);
                for s in [-1.0f32, 1.0] {
                    bead(b, p + v(s * 0.09, h + 0.24, 0.02), v(0.07, 0.17, 0.09), c);
                }
            }
        }
        // Shanghai: a tall banner, with rice dumplings on a string.
        7 => {
            beam(b, at, at + Vec3::Y * 5.2, 0.08, WOOD);
            slab(b, at + v(0.1, 1.9, -0.04), at + v(0.95, 5.0, 0.04), [RED, GOLD, LEAF][nth % 3]);
            for i in 0..5 {
                bead(b, at + v(0.52, 2.3 + i as f32 * 0.55, 0.06), v(0.20, 0.16, 0.04), if nth % 3 == 1 { RED } else { GOLD });
            }
            beam(b, at + v(-0.75, 4.4, 0.0), at + v(0.0, 4.6, 0.0), 0.05, WOOD);
            for i in 0..3 {
                let p = at + v(-0.75, 3.7 - i as f32 * 0.62, 0.0);
                lathe(b, p, &[(0.30, 0.0), (0.28, 0.06), (0.0, 0.50)], LIME);
                beam(b, p + v(-0.22, 0.14, 0.12), p + v(0.22, 0.14, 0.12), 0.03, RED);
            }
            beam(b, at + v(-0.75, 2.5, 0.0), at + v(-0.75, 4.4, 0.0), 0.02, BLACK);
        }
        // Hanoi: peach blossom, and kumquats in a pot.
        8 if nth.is_multiple_of(2) => tree(b, at, 1.1, &[PEACH, BLOSSOM, [0.90, 0.24, 0.42, 1.0]], None),
        _ => {
            lathe(b, at, &[(0.42, 0.0), (0.60, 0.55), (0.66, 0.62), (0.60, 0.70), (0.0, 0.70)], BLUE);
            for (y, r) in [(1.1, 0.72), (1.7, 0.60), (2.2, 0.40)] {
                bead(b, at + Vec3::Y * y, v(r, 0.48, r), LEAF);
                for i in 0..6 {
                    let (s, c) = ((i as f32 + 0.3) / 6.0 * PI).sin_cos();
                    bead(b, at + v(c * r * 0.88, y + ((i * 5 % 3) as f32 - 1.0) * 0.18, s * r * 0.88), Vec3::splat(0.12), ORANGE);
                }
            }
        }
    }
}

/// A string between two stands, with what the city hangs on it.
fn string(b: &mut MeshBuf, city: usize, p: Vec3, q: Vec3) {
    let n = (p.distance(q) / 1.25).round().max(3.0) as usize;
    let sag = |t: f32| p.lerp(q, t) - Vec3::Y * (t * (1.0 - t) * 4.0 * 0.9);
    let line: Vec<Vec3> = (0..=n * 2).map(|i| sag(i as f32 / (n * 2) as f32)).collect();
    tube(b, &line, |_| Vec2::splat(0.035), BLACK);
    for i in 0..n {
        let at = sag((i as f32 + 0.5) / n as f32);
        match city {
            0 => {
                let c = [BLUE, WHITE, RED][i % 3];
                let tri = [at + v(-0.30, -0.02, 0.0), at + v(0.0, -0.75, 0.0), at + v(0.30, -0.02, 0.0)];
                for (z, n, order) in [(0.03, Vec3::Z, [0, 1, 2]), (-0.03, -Vec3::Z, [2, 1, 0])] {
                    let k = order.map(|j: usize| b.vert(tri[j] + Vec3::Z * z, n, c, 0.0));
                    b.idx.extend(k);
                }
            }
            4 => lantern(b, at - Vec3::Y * 0.55, 0.34, if i % 2 == 0 { WHITE } else { BLOSSOM }),
            5 => lantern(b, at - Vec3::Y * 0.55, 0.34, [RED, BLUE, MOONLIGHT][i % 3]),
            _ => lantern(b, at - Vec3::Y * 0.60, 0.38, if i % 3 == 2 { GOLD } else { RED }),
        }
    }
}

/// Everything a city puts up for its day, spread over the open ground of a level.
pub fn decorations(sim: &Sim, city: usize) -> MeshBuf {
    let mut m = MeshBuf::default();
    let b = &mut m;
    let lv = &sim.level;
    let mut spots: Vec<(i32, i32)> = Vec::new();
    for x in 2..sim.w - 2 {
        for y in 1..sim.h - 1 {
            let floor = |x: i32| matches!(sim.get(x, y - 1), Cell::Earth | Cell::Steel) && sim.get(x, y) == Cell::Air;
            if !(x - 1..=x + 1).all(floor) {
                continue;
            }
            let free = (0..7).all(|k| (x - 1..=x + 1).all(|x| y + k >= sim.h || sim.get(x, y + k) == Cell::Air));
            let busy = (x - lv.exit.0).abs() < 4 && (y - lv.exit.1).abs() < 5
                || (x - lv.entrance.0).abs() < 3
                || sim.gizmos.iter().any(|g| g.prop != Prop::Wind && (g.x - 3..g.x + g.w + 3).contains(&x) && (g.y - 4..g.y + 8).contains(&y));
            if free && !busy && spots.iter().all(|s| (s.0 - x).abs() >= 6 || (s.1 - y).abs() >= 7) {
                spots.push((x, y));
            }
        }
    }
    let foot = |s: &(i32, i32)| v(s.0 as f32 + 0.5, s.1 as f32 - 0.03, -1.25);
    for (i, s) in spots.iter().enumerate() {
        stand(b, city, foot(s), i);
    }
    // Strings only where they hang clear, between neighbours at about the same height.
    if matches!(city, 0 | 4 | 5 | 7 | 8) {
        for (i, p) in spots.iter().enumerate() {
            let Some(q) = spots[i + 1..].iter().find(|q| q.0 - p.0 >= 6 && (p.1 - q.1).abs() < 3) else { continue };
            let (p, q) = (*p, *q);
            let clear = (p.0..=q.0).all(|x| (3..6).all(|k| matches!(sim.get(x, p.1.max(q.1) + k), Cell::Air) || p.1.max(q.1) + k >= sim.h));
            if (6..15).contains(&(q.0 - p.0)) && (p.1 - q.1).abs() < 3 && clear {
                for s in [p, q] {
                    beam(b, foot(&s) - Vec3::Z * 0.3, foot(&s) + v(0.0, 5.0, -0.3), 0.06, WOOD);
                }
                string(b, city, foot(&p) + v(0.0, 4.95, -0.3), foot(&q) + v(0.0, 4.95, -0.3));
            }
        }
    }
    m
}
