//! One dance for each city. A dance is a pose for every moment, counted in beats.

use crate::figure::Pose;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

pub struct Step {
    pub pose: Pose,
    /// How far off the ground, in cells.
    pub hop: f32,
    pub spin: f32,
}

/// Turns once around during the last `len` of every `every` beats.
fn twirl(b: f32, every: f32, len: f32) -> f32 {
    let u = ((b.rem_euclid(every) - (every - len)) / len).max(0.0);
    TAU * u * u * (3.0 - 2.0 * u)
}

pub fn dance(which: usize, b: f32) -> Step {
    let mut p = Pose::REST;
    let u = b.rem_euclid(1.0);
    // Up and down once a beat; which foot, changing every beat; a slow swing over two beats.
    let up = (u * PI).sin();
    let foot = (b.rem_euclid(2.0) >= 1.0) as usize;
    let s = foot as f32 * 2.0 - 1.0;
    let swing = (b * PI).sin();
    let slow = (b * PI * 0.5).sin();
    let mut hop = 0.0;
    let mut spin = 0.0;
    let on_hips = [Vec3::new(-0.092, 0.262, 0.004), Vec3::new(0.092, 0.262, 0.004)];
    match which {
        // Can-can: hands at the skirt, and a high kick on every beat.
        0 => {
            hop = 0.10 * up;
            p.feet[foot] = Vec3::new(s * 0.040, 0.235 * up, 0.165 * up);
            p.toe[foot] = -0.5 * up;
            p.hip = Vec3::new(-s * 0.012, 0.232, -0.012 * up);
            p.lean = Vec3::new(-0.12 * up, -s * 0.18 * up, s * 0.05);
            p.head = Vec3::new(0.02, 0.0, s * 0.14 * up);
            p.hands = [Vec3::new(-0.125, 0.300 + 0.03 * up, 0.055), Vec3::new(0.125, 0.300 + 0.03 * up, 0.055)];
        }
        // Knees-up: knees high, elbows out, thumbs in the braces.
        1 => {
            hop = 0.06 * up;
            p.feet[foot] = Vec3::new(s * 0.045, 0.110 * up, 0.050 * up);
            p.toe[foot] = 0.4 * up;
            p.hip.y = 0.224 + 0.010 * up;
            p.lean = Vec3::new(0.04, s * 0.10, -s * 0.13 * up);
            p.head = Vec3::new(-0.04, 0.0, s * 0.16 * up);
            p.hands = [Vec3::new(-0.052, 0.362, 0.066), Vec3::new(0.052, 0.362, 0.066)];
        }
        // Tarantella: quick hops, a tambourine shaken overhead, a twirl.
        2 => {
            hop = 0.09 * (b * TAU).sin().abs();
            p.feet[foot] = Vec3::new(s * 0.050, 0.060 * up, -0.050 * up);
            p.toe[foot] = 0.6 * up;
            p.lean = Vec3::new(-0.05, swing * 0.25, -slow * 0.12);
            p.head = Vec3::new(-0.12, 0.0, slow * 0.18);
            p.hands = on_hips;
            p.hands[1] = Vec3::new(0.085 + 0.014 * (b * TAU * 3.0).sin(), 0.530, 0.030);
            spin = twirl(b, 8.0, 2.0);
        }
        // Harbour reel: arms folded, heel and toe from side to side.
        3 => {
            hop = 0.08 * up;
            p.hip = Vec3::new(swing * 0.022, 0.226, 0.0);
            p.feet[foot] = Vec3::new(s * (0.045 + 0.065 * up), 0.018 * up, 0.060 * up);
            p.toe[foot] = -0.55 * up;
            p.lean = Vec3::new(-0.04, 0.0, -s * 0.07 * up);
            p.head = Vec3::new(-0.03, s * 0.25 * up, 0.0);
            p.hands = [Vec3::new(0.040, 0.352, 0.088), Vec3::new(-0.040, 0.338, 0.080)];
        }
        // Bon dance: slow steps, both hands sweep up to one side, then a clap.
        4 => {
            let v = b.rem_euclid(4.0);
            let side = if v < 2.0 { -1.0 } else { 1.0 };
            let w = ((v % 2.0) / 1.4).min(1.0);
            let e = (w * PI).sin();
            p.feet[foot] += Vec3::new(0.0, 0.022 * up, 0.030 * up);
            p.hip = Vec3::new(side * 0.014 * e, 0.226, 0.0);
            p.lean = Vec3::new(0.05, side * 0.38 * e, -side * 0.06 * e);
            p.head = Vec3::new(-0.06 * e, side * 0.25 * e, -side * 0.10 * e);
            let clap = Vec3::new(0.0, 0.345, 0.105);
            p.hands = [clap.lerp(Vec3::new(-0.110 + side * 0.05, 0.475 - side * 0.05, 0.060), e), clap.lerp(Vec3::new(0.110 + side * 0.05, 0.475 + side * 0.05, 0.060), e)];
            p.hands[0].x -= 0.010;
            p.hands[1].x += 0.010;
        }
        // Fan dance: wide wings that rise and sink like petals, turning from side to side.
        5 => {
            let wave = |o: f32| (b * PI * 0.5 + o).sin();
            p.hip = Vec3::new(slow * 0.012, 0.228 + 0.006 * wave(1.0), 0.0);
            p.feet[foot].y = 0.016 * up;
            p.lean = Vec3::new(-0.03, slow * 0.20, -slow * 0.13);
            p.head = Vec3::new(-0.05, 0.0, slow * 0.15);
            p.hands = [Vec3::new(-0.175, 0.425 + 0.085 * wave(0.0), 0.030), Vec3::new(0.175, 0.425 - 0.085 * wave(0.0), 0.030)];
            spin = 0.75 * (b * PI / 8.0).sin();
        }
        // Halay: shoulders shake, step and kick, a handkerchief whirls overhead.
        6 => {
            hop = 0.05 * up;
            let shake = (b * TAU * 2.0).sin();
            p.hip = Vec3::new(swing * 0.018, 0.224 + 0.008 * up, 0.0);
            p.feet[foot] = Vec3::new(-s * 0.012, 0.050 * up, 0.095 * up);
            p.toe[foot] = -0.4 * up;
            p.lean = Vec3::new(0.0, shake * 0.10, shake * 0.05);
            p.head = Vec3::new(-0.08, 0.0, swing * 0.10);
            p.hands = [Vec3::new(-0.185, 0.395, 0.010), Vec3::new(0.090 + 0.035 * (b * TAU).cos(), 0.525, 0.020 + 0.035 * (b * TAU).sin())];
        }
        // Ribbon dance: one arm draws great circles, the body follows.
        7 => {
            let a = b * PI * 0.5;
            p.hip = Vec3::new(0.018 * a.cos(), 0.220 + 0.010 * a.sin(), 0.0);
            p.feet = [Vec3::new(-0.060, 0.0, -0.010), Vec3::new(0.060, 0.022 * up * foot as f32, 0.018)];
            p.lean = Vec3::new(0.05 - 0.10 * a.sin(), 0.35 * a.cos(), -0.17 * a.cos());
            p.head = Vec3::new(-0.10 * a.sin(), 0.30 * a.cos(), 0.0);
            p.hands = [Vec3::new(-0.150, 0.330 - 0.05 * a.sin(), -0.020), Vec3::new(0.055 + 0.125 * a.cos(), 0.405 + 0.125 * a.sin(), 0.060)];
            spin = twirl(b, 12.0, 2.5);
        }
        // Bamboo dance: in and out between the poles, hands up like lanterns.
        _ => {
            hop = 0.15 * up;
            let open = b.rem_euclid(3.0) >= 2.0;
            let wide = if open { 0.090 } else { 0.026 };
            p.feet = [Vec3::new(-wide, 0.012 * up, 0.0), Vec3::new(wide, 0.012 * up, 0.0)];
            p.toe = [0.35 * up; 2];
            p.hip.y = 0.226 + 0.008 * up;
            p.lean = Vec3::new(0.02, slow * 0.18, -slow * 0.06);
            p.head = Vec3::new(-0.08, 0.0, slow * 0.14);
            let lift = if open { 0.540 } else { 0.470 };
            p.hands = [Vec3::new(-0.105, lift, 0.045), Vec3::new(0.105, lift, 0.045)];
        }
    }
    Step { pose: p, hop, spin }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dances_stay_within_reach_and_on_the_beat() {
        for k in 0..9 {
            for i in 0..960 {
                let (a, b) = (dance(k, i as f32 * 0.05), dance(k, i as f32 * 0.05 + 0.001));
                for (h, g) in a.pose.hands.iter().zip(&b.pose.hands) {
                    assert!(h.is_finite() && h.y > 0.1 && h.y < 0.6 && h.length() < 0.65, "dance {k}");
                    let jump = h.distance(*g);
                    assert!(jump < 0.09, "dance {k}: a hand jumps {jump}");
                }
                assert!(a.pose.feet.iter().all(|f| f.y >= -0.001) && (0.0..0.3).contains(&a.hop));
            }
        }
    }
}
