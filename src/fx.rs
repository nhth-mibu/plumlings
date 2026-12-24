//! Effects: soft particles drawn as one mesh, tumbling debris with collisions, flashes and shake.

use crate::audio::{PlayAt, Sfx};
use crate::game::{CamRig, Game, Kit, LevelEntity, MainCam};
use crate::settings::Settings;
use crate::terrain::HALF;
use bevy::asset::RenderAssetUsages;
use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::NoFrustumCulling;
use std::f32::consts::TAU;

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<Fx>()
            .init_resource::<Particles>()
            .add_systems(Startup, setup);
    }
}

pub struct Rng(pub u32);
impl Rng {
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 % 100_000) as f32 / 100_000.0
    }
    /// Even spread between a and b.
    pub fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn dir(&mut self) -> Vec3 {
        let (z, a) = (self.r(-1.0, 1.0), self.f() * TAU);
        let s = (1.0 - z * z).sqrt();
        Vec3::new(s * a.cos(), s * a.sin(), z)
    }
}

/// Things that happen in the scene and deserve a show.
#[derive(Event, Clone, Copy, Debug)]
pub enum Fx {
    /// A pickaxe bites; the vector points back at the digger.
    Pick(Vec3, Vec3),
    /// The jackhammer chews; emitted continuously.
    Drill(Vec3),
    /// A cell gave way.
    Crumble(Vec3),
    /// Hammer on wood.
    Hammer(Vec3),
    Placed(Vec3),
    Boom(Vec3),
    Fuse(Vec3),
    Step(Vec3, f32),
    Land(Vec3, f32),
    AxeBite(Vec3, Vec3),
    ChuteOpen(Vec3),
    Splash(Vec3),
    Splat(Vec3),
    Home(Vec3),
    Drop(Vec3),
    /// Water meets lava.
    Steam(Vec3),
    /// Something huge comes down.
    Quake(Vec3),
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Tile {
    Smoke = 0,
    Glow = 4,
    Streak = 5,
    Ring = 6,
    Flake = 7,
    Chip = 8,
    Drop = 9,
}

#[derive(Clone, Copy)]
pub struct Puff {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub size: (f32, f32),
    pub from: Vec4,
    pub to: Vec4,
    /// 1 = pure light, 0 = opaque matter.
    pub light: f32,
    pub tile: Tile,
    pub spin: f32,
    pub drag: f32,
    pub gravity: f32,
    pub stretch: f32,
    pub bounce: bool,
}

impl Default for Puff {
    fn default() -> Self {
        Puff {
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            life: 1.0,
            size: (0.2, 0.4),
            from: Vec4::ONE,
            to: Vec4::new(1.0, 1.0, 1.0, 0.0),
            light: 0.0,
            tile: Tile::Smoke,
            spin: 0.0,
            drag: 0.0,
            gravity: 0.0,
            stretch: 0.0,
            bounce: false,
        }
    }
}

struct Live {
    p: Puff,
    age: f32,
    rot: f32,
    tile: u8,
}

#[derive(Resource, Default)]
pub struct Particles {
    live: Vec<Live>,
    rng: u32,
}

const CAP: usize = 5000;

impl Particles {
    pub fn add(&mut self, p: Puff) {
        if self.live.len() >= CAP {
            return;
        }
        let mut r = Rng(self.rng | 1);
        let rot = r.f() * TAU;
        let tile = p.tile as u8 + if matches!(p.tile, Tile::Smoke) { (r.f() * 4.0) as u8 % 4 } else { 0 };
        self.rng = r.0;
        self.live.push(Live { p, age: 0.0, rot, tile });
    }
    pub fn rng(&mut self) -> Rng {
        let mut r = Rng(self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) | 1);
        r.f();
        self.rng = r.0;
        r
    }
    pub fn clear(&mut self) {
        self.live.clear();
    }
}

#[derive(Component)]
pub struct ParticleMesh;

/// A chip of rock or wood with real motion.
#[derive(Component)]
pub struct Debris {
    vel: Vec3,
    axis: Vec3,
    spin: f32,
    r: f32,
    life: f32,
    rest: bool,
}

#[derive(Component)]
pub struct Flash {
    life: f32,
    max: f32,
    power: f32,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    commands.insert_resource(Particles { live: vec![], rng: 77 });
    let mat = mats.add(StandardMaterial {
        base_color_texture: Some(images.add(atlas())),
        unlit: true,
        alpha_mode: AlphaMode::Premultiplied,
        double_sided: true,
        cull_mode: None,
        fog_enabled: false,
        depth_bias: 20.0,
        ..default()
    });
    commands.spawn((
        ParticleMesh,
        Mesh3d(meshes.add(blank())),
        MeshMaterial3d(mat),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

fn blank() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32, -900.0, 0.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

/// Sixteen 128px sprites, premultiplied.
fn atlas() -> Image {
    const T: usize = 128;
    let n = T * 4;
    let mut data = vec![0u8; n * n * 4];
    for tile in 0..16usize {
        for y in 0..T {
            for x in 0..T {
                let (u, v) = ((x as f32 + 0.5) / T as f32 * 2.0 - 1.0, (y as f32 + 0.5) / T as f32 * 2.0 - 1.0);
                let r = (u * u + v * v).sqrt();
                let edge = (1.0 - r).clamp(0.0, 1.0);
                let (l, a) = match tile {
                    0..=3 => {
                        let s = tile as f32 * 9.7;
                        let nz = |k: f32| crate::terrain::noise(Vec3::new(u * k + s, v * k - s, s));
                        let f = nz(1.7) * 0.5 + nz(3.6) * 0.28 + nz(7.5) * 0.16 + nz(15.0) * 0.08;
                        let a = ((edge * 1.7).min(1.0).powf(1.3) * (0.62 + f * 0.95)).clamp(0.0, 1.0);
                        // Lit from above.
                        (0.66 + 0.34 * (-v * 0.6 + f * 0.9).clamp(-1.0, 1.0), a * edge.sqrt().min(1.0))
                    }
                    4 => (1.0, (edge.powf(2.4) + (edge - 0.72).max(0.0) * 2.4).min(1.0)),
                    5 => {
                        let w = (1.0 - (u.abs() * 5.0).min(1.0)).powf(1.4);
                        (1.0, w * (1.0 - v.abs()).max(0.0).powf(0.8))
                    }
                    6 => (1.0, (1.0 - ((r - 0.84) / 0.12).abs()).max(0.0).powf(1.6)),
                    7 => {
                        let a = v.atan2(u);
                        let arm = (a * 3.0).cos().abs().powf(9.0);
                        let branch = ((a * 3.0).cos().abs().powf(2.0)) * (1.0 - ((r - 0.5) / 0.08).abs()).max(0.0);
                        (1.0, ((arm + branch) * (r < 0.86) as u8 as f32 + (1.0 - r * 4.0).max(0.0)).min(1.0))
                    }
                    8 => {
                        let a = v.atan2(u);
                        let e = 0.62 + 0.2 * (a * 2.0 + 0.7).sin() + 0.12 * (a * 5.0).sin();
                        (0.75 + 0.25 * (-v), ((e - r) * 14.0).clamp(0.0, 1.0))
                    }
                    9 => {
                        let w = (1.0 - ((u * (1.8 + 1.2 * -v)).abs())).max(0.0);
                        let k = (w * (1.0 - v.abs()).max(0.0) * 3.0).min(1.0);
                        (0.8 + 0.2 * -u, k)
                    }
                    _ => (0.0, 0.0),
                };
                let o = ((tile / 4 * T + y) * n + tile % 4 * T + x) * 4;
                let c = (l * a * 255.0) as u8;
                data[o..o + 4].copy_from_slice(&[c, c, c, (a * 255.0) as u8]);
            }
        }
    }
    Image::new(
        Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Dust, chip and splash colours per world (linear).
struct Hues {
    dust: Vec3,
    chip: Vec3,
    splash: Vec3,
}

fn hues(world: usize) -> Hues {
    match world {
        0 => Hues { dust: Vec3::new(0.42, 0.30, 0.19), chip: Vec3::new(0.24, 0.15, 0.08), splash: Vec3::new(0.62, 0.80, 0.88) },
        1 => Hues { dust: Vec3::new(0.72, 0.82, 0.95), chip: Vec3::new(0.55, 0.78, 0.92), splash: Vec3::new(0.66, 0.84, 0.92) },
        _ => Hues { dust: Vec3::new(0.17, 0.13, 0.125), chip: Vec3::new(0.09, 0.07, 0.07), splash: Vec3::new(5.0, 1.1, 0.12) },
    }
}

fn v4(c: Vec3, a: f32) -> Vec4 {
    c.extend(a)
}

#[allow(clippy::too_many_arguments)]
pub fn run_fx(
    mut commands: Commands,
    mut ev: EventReader<Fx>,
    mut ps: ResMut<Particles>,
    mut rig: ResMut<CamRig>,
    game: Res<Game>,
    kit: Res<Kit>,
    settings: Res<Settings>,
    mut sfx: EventWriter<PlayAt>,
    debris: Query<(), With<Debris>>,
) {
    // Amount scale from the particle setting: off, low, medium, high.
    let k = [0.0, 0.45, 0.8, 1.3][settings.particles.min(3)];
    let h = hues(game.land());
    let mut room = ([0, 50, 130, 260][settings.particles.min(3)] as usize).saturating_sub(debris.iter().len());
    let mut lit = 0;
    for e in ev.read() {
        let mut r = ps.rng();
        let cnt = |n: f32| (n * k).round() as usize;
        let mut throw = |commands: &mut Commands, r: &mut Rng, at: Vec3, vel: Vec3, size: f32, wood: bool| {
            if room == 0 {
                return;
            }
            room -= 1;
            let (mesh, mat) = if wood {
                (kit.parts[Kit::PLANK].clone(), kit.oak.clone())
            } else {
                (kit.parts[Kit::ROCK + (r.f() * 3.0) as usize % 3].clone(), kit.rock[game.land()].clone())
            };
            let s = if wood { size * 3.0 } else { size };
            commands.spawn((
                LevelEntity,
                Debris { vel, axis: r.dir(), spin: r.r(4.0, 16.0), r: size * 0.7, life: r.r(2.2, 4.5), rest: false },
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(at).with_scale(Vec3::splat(s)).with_rotation(Quat::from_axis_angle(r.dir(), r.f() * TAU)),
            ));
        };
        let dust = |ps: &mut Particles, r: &mut Rng, at: Vec3, spread: f32, up: f32, size: f32, a: f32, life: f32| {
            ps.add(Puff {
                pos: at + r.dir() * spread * 0.35,
                vel: r.dir() * spread + Vec3::Y * up,
                life: life * r.r(0.7, 1.3),
                size: (size * 0.4, size * r.r(0.9, 1.5)),
                from: v4(h.dust, a),
                to: v4(h.dust * 1.1, 0.0),
                spin: r.r(-1.2, 1.2),
                drag: 2.2,
                gravity: -0.25,
                ..default()
            });
        };
        match *e {
            Fx::Pick(p, back) => {
                sfx.write(PlayAt(Sfx::Pick, p, 1.0));
                for _ in 0..cnt(5.0) {
                    dust(&mut ps, &mut r, p, 0.7, 0.3, 0.75, 0.42, 1.2);
                }
                for _ in 0..cnt(16.0) {
                    let v = back * r.r(1.0, 5.0) + r.dir() * 2.2 + Vec3::Y * r.r(0.5, 3.5);
                    ps.add(Puff { pos: p, vel: v, life: r.r(0.5, 1.1), size: (r.r(0.03, 0.08), 0.02), from: v4(h.chip, 1.0), to: v4(h.chip, 1.0), tile: Tile::Chip, spin: r.r(-12.0, 12.0), gravity: 12.0, bounce: true, ..default() });
                }
                for _ in 0..cnt(5.0) {
                    let v = back * r.r(2.0, 7.0) + r.dir() * 3.0;
                    ps.add(Puff { pos: p, vel: v, life: r.r(0.12, 0.35), size: (0.05, 0.02), from: Vec4::new(14.0, 7.0, 2.0, 1.0), to: Vec4::new(4.0, 0.8, 0.1, 0.0), light: 1.0, tile: Tile::Streak, stretch: 0.05, gravity: 9.0, ..default() });
                }
                for _ in 0..cnt(2.0) {
                    let v = back * r.r(0.8, 2.6) + Vec3::new(0.0, r.r(1.5, 3.5), r.r(-0.3, 1.6));
                    let s = r.r(0.05, 0.12);
                    throw(&mut commands, &mut r, p, v, s, false);
                }
                rig.shake(0.05);
            }
            Fx::Drill(p) => {
                for _ in 0..cnt(2.4).max(1) {
                    let a = r.f() * TAU;
                    let out = Vec3::new(a.cos(), 0.35, a.sin().abs() * 0.8);
                    ps.add(Puff { pos: p, vel: out * r.r(1.5, 5.0) + Vec3::Y * r.r(1.0, 3.5), life: r.r(0.4, 0.9), size: (r.r(0.03, 0.07), 0.02), from: v4(h.chip, 1.0), to: v4(h.chip, 1.0), tile: Tile::Chip, spin: r.r(-14.0, 14.0), gravity: 13.0, bounce: true, ..default() });
                }
                dust(&mut ps, &mut r, p, 0.9, 0.7, 0.8, 0.26, 1.3);
                if r.f() < 0.10 * k {
                    let v = Vec3::new(r.r(-1.8, 1.8), r.r(2.0, 4.0), r.r(0.2, 1.8));
                    let s = r.r(0.05, 0.11);
                    throw(&mut commands, &mut r, p, v, s, false);
                }
                rig.shake(0.012);
            }
            Fx::Crumble(p) => {
                sfx.write(PlayAt(Sfx::Crumble, p, 0.8));
                for _ in 0..cnt(9.0) {
                    let q = p + Vec3::new(r.r(-0.5, 0.5), r.r(-0.5, 0.5), r.r(-0.2, 1.1));
                    dust(&mut ps, &mut r, q, 0.6, 0.15, 1.1, 0.34, 1.9);
                }
                for _ in 0..cnt(5.0) {
                    let q = p + Vec3::new(r.r(-0.4, 0.4), r.r(-0.2, 0.5), r.r(-0.6, 0.9));
                    let v = Vec3::new(r.r(-1.2, 1.2), r.r(0.0, 1.8), r.r(0.0, 1.5));
                    let s = r.r(0.06, 0.17);
                    throw(&mut commands, &mut r, q, v, s, false);
                }
            }
            Fx::Hammer(p) => {
                sfx.write(PlayAt(Sfx::Hammer, p, 0.9));
                for _ in 0..cnt(5.0) {
                    let v = r.dir() * 1.6 + Vec3::Y * r.r(1.0, 2.6);
                    ps.add(Puff { pos: p, vel: v, life: r.r(0.4, 0.9), size: (0.035, 0.02), from: Vec4::new(0.55, 0.36, 0.17, 1.0), to: Vec4::new(0.5, 0.34, 0.16, 1.0), tile: Tile::Chip, spin: r.r(-15.0, 15.0), gravity: 9.0, bounce: true, ..default() });
                }
            }
            Fx::Placed(p) => {
                sfx.write(PlayAt(Sfx::Plank, p, 0.9));
                for _ in 0..cnt(6.0) {
                    let q = p + Vec3::new(r.r(-0.5, 0.5), 0.45, r.r(-0.8, 1.0));
                    ps.add(Puff { pos: q, vel: r.dir() * 0.5, life: r.r(0.6, 1.2), size: (0.15, 0.5), from: Vec4::new(0.6, 0.5, 0.36, 0.22), to: Vec4::new(0.6, 0.5, 0.36, 0.0), drag: 2.0, ..default() });
                }
            }
            Fx::Boom(p) => {
                sfx.write(PlayAt(Sfx::Boom, p, 1.0));
                rig.shake(0.75);
                // Burst all lights a few of its bursts: each light costs time in every pixel it reaches.
                lit += 1;
                if lit <= 4 {
                    commands.spawn((
                        LevelEntity,
                        Flash { life: 0.55, max: 0.55, power: 9_000_000.0 },
                        PointLight { color: Color::srgb(1.0, 0.62, 0.28), intensity: 9_000_000.0, range: 28.0, shadows_enabled: false, ..default() },
                        Transform::from_translation(p + Vec3::new(0.0, 0.6, 1.8)),
                    ));
                }
                ps.add(Puff { pos: p, life: 0.14, size: (3.0, 6.5), from: Vec4::new(30.0, 20.0, 10.0, 1.0), to: Vec4::new(8.0, 2.0, 0.4, 0.0), light: 1.0, tile: Tile::Glow, ..default() });
                ps.add(Puff { pos: p, life: 0.42, size: (0.6, 7.5), from: Vec4::new(3.0, 2.4, 1.8, 0.8), to: Vec4::new(0.4, 0.3, 0.25, 0.0), light: 0.9, tile: Tile::Ring, ..default() });
                // Fireball: hot cores that cool into soot.
                for _ in 0..cnt(34.0) {
                    let d = r.dir();
                    let hot = r.r(4.0, 11.0);
                    ps.add(Puff { pos: p + d * r.r(0.0, 0.7), vel: d * r.r(1.0, 7.5) + Vec3::Y * 1.2, life: r.r(0.30, 0.75), size: (r.r(0.4, 0.9), r.r(1.1, 2.1)), from: Vec4::new(hot, hot * 0.42, hot * 0.07, 0.95), to: Vec4::new(0.35, 0.05, 0.02, 0.0), light: 0.65, spin: r.r(-3.0, 3.0), drag: 4.2, gravity: -1.5, ..default() });
                }
                for _ in 0..cnt(30.0) {
                    let d = r.dir();
                    let g = r.r(0.05, 0.12);
                    ps.add(Puff { pos: p + d * 0.6, vel: d * r.r(0.6, 4.0) + Vec3::Y * r.r(0.8, 2.6), life: r.r(1.6, 3.6), size: (0.6, r.r(1.8, 3.4)), from: Vec4::new(g, g * 0.92, g * 0.88, 0.62), to: Vec4::new(0.30, 0.28, 0.27, 0.0), spin: r.r(-0.9, 0.9), drag: 2.3, gravity: -0.8, ..default() });
                }
                for _ in 0..cnt(16.0) {
                    let q = p + Vec3::new(r.r(-1.5, 1.5), r.r(-1.0, 0.4), r.r(0.0, 1.4));
                    dust(&mut ps, &mut r, q, 3.0, 0.6, 2.2, 0.5, 2.4);
                }
                for _ in 0..cnt(60.0) {
                    let d = r.dir();
                    ps.add(Puff { pos: p, vel: d * r.r(5.0, 17.0) + Vec3::Y * 2.0, life: r.r(0.35, 1.3), size: (0.09, 0.02), from: Vec4::new(22.0, 10.0, 2.4, 1.0), to: Vec4::new(5.0, 0.7, 0.05, 0.0), light: 1.0, tile: Tile::Streak, stretch: 0.045, drag: 1.4, gravity: 9.0, bounce: true, ..default() });
                }
                for _ in 0..cnt(30.0) {
                    let d = r.dir();
                    let v = d * r.r(3.0, 10.0) + Vec3::new(0.0, r.r(2.0, 7.0), r.r(0.0, 3.0));
                    let s = r.r(0.07, 0.30);
                    throw(&mut commands, &mut r, p + d * 0.8, v, s, false);
                }
            }
            Fx::Fuse(p) => {
                for _ in 0..2 {
                    ps.add(Puff { pos: p, vel: r.dir() * r.r(0.6, 2.6) + Vec3::Y * 0.8, life: r.r(0.12, 0.38), size: (0.05, 0.01), from: Vec4::new(18.0, 10.0, 3.0, 1.0), to: Vec4::new(6.0, 1.2, 0.1, 0.0), light: 1.0, tile: Tile::Streak, stretch: 0.05, gravity: 7.0, ..default() });
                }
                ps.add(Puff { pos: p, life: 0.07, size: (0.55, 0.3), from: Vec4::new(5.0, 2.4, 0.7, 0.6), to: Vec4::new(2.0, 0.6, 0.1, 0.0), light: 1.0, tile: Tile::Glow, ..default() });
                ps.add(Puff { pos: p, vel: Vec3::Y * 0.7 + r.dir() * 0.15, life: 0.9, size: (0.06, 0.34), from: Vec4::new(0.5, 0.5, 0.52, 0.30), to: Vec4::new(0.6, 0.6, 0.62, 0.0), drag: 0.6, ..default() });
            }
            Fx::Step(p, a) => {
                sfx.write(PlayAt(Sfx::Step, p, 0.35 * a));
                for _ in 0..cnt(1.4) {
                    dust(&mut ps, &mut r, p, 0.25, 0.12, 0.34, 0.20 * a, 0.7);
                }
            }
            Fx::Land(p, a) => {
                sfx.write(PlayAt(Sfx::Land, p, 0.5 + 0.5 * a));
                for i in 0..cnt(8.0) {
                    let s = if i % 2 == 0 { 1.0 } else { -1.0 };
                    ps.add(Puff { pos: p, vel: Vec3::new(s * r.r(0.6, 2.2) * (0.5 + a), r.r(0.05, 0.5), r.r(-0.6, 1.0)), life: r.r(0.5, 1.1), size: (0.15, 0.7), from: v4(h.dust, 0.34 * (0.4 + a)), to: v4(h.dust, 0.0), spin: r.r(-1.5, 1.5), drag: 3.2, gravity: -0.2, ..default() });
                }
            }
            Fx::AxeBite(p, back) => {
                sfx.write(PlayAt(Sfx::Axe, p, 0.7));
                for _ in 0..cnt(6.0) {
                    let v = back * r.r(0.5, 2.0) + r.dir() * 1.0;
                    ps.add(Puff { pos: p, vel: v, life: r.r(0.5, 1.2), size: (r.r(0.03, 0.07), 0.02), from: v4(h.chip, 1.0), to: v4(h.chip, 1.0), tile: Tile::Chip, spin: r.r(-9.0, 9.0), gravity: 10.0, bounce: true, ..default() });
                }
                dust(&mut ps, &mut r, p, 0.3, -0.2, 0.45, 0.3, 0.9);
            }
            Fx::ChuteOpen(p) => {
                sfx.write(PlayAt(Sfx::Chute, p, 1.0));
                for _ in 0..cnt(7.0) {
                    let d = r.dir();
                    ps.add(Puff { pos: p, vel: Vec3::new(d.x, d.y * 0.2, d.z) * 2.4, life: r.r(0.4, 0.8), size: (0.3, 1.1), from: Vec4::new(0.9, 0.92, 0.95, 0.16), to: Vec4::new(0.9, 0.92, 0.95, 0.0), drag: 2.6, ..default() });
                }
            }
            Fx::Splash(p) => {
                let lava = game.land() == 2;
                sfx.write(PlayAt(if lava { Sfx::Sizzle } else { Sfx::Splash }, p, 1.0));
                let light = if lava { 0.9 } else { 0.0 };
                for _ in 0..cnt(42.0) {
                    let a = r.f() * TAU;
                    let o = r.r(0.3, 2.6);
                    ps.add(Puff { pos: p, vel: Vec3::new(a.cos() * o, r.r(2.0, 7.5), a.sin().abs() * o + 0.4), life: r.r(0.6, 1.3), size: (r.r(0.05, 0.13), 0.03), from: v4(h.splash, 0.9), to: v4(h.splash * 0.7, 0.2), light, tile: Tile::Drop, stretch: 0.03, gravity: 13.0, ..default() });
                }
                for _ in 0..cnt(12.0) {
                    let c = if lava { Vec3::splat(0.10) } else { Vec3::splat(0.85) };
                    ps.add(Puff { pos: p, vel: Vec3::new(r.r(-1.0, 1.0), r.r(0.6, 2.4), r.r(0.0, 0.8)), life: r.r(0.8, 2.2), size: (0.3, 1.5), from: v4(c, 0.45), to: v4(c, 0.0), spin: r.r(-1.0, 1.0), drag: 1.6, gravity: -0.4, ..default() });
                }
                ps.add(Puff { pos: p + Vec3::Y * 0.1, life: 0.6, size: (0.3, 2.6), from: v4(h.splash, 0.5), to: v4(h.splash, 0.0), light, tile: Tile::Ring, ..default() });
            }
            Fx::Splat(p) => {
                sfx.write(PlayAt(Sfx::Splat, p, 1.0));
                rig.shake(0.16);
                for i in 0..cnt(16.0) {
                    let a = i as f32 / 16.0 * TAU;
                    ps.add(Puff { pos: p, vel: Vec3::new(a.cos() * 3.4, r.r(0.2, 1.0), a.sin() * 2.4), life: r.r(0.6, 1.3), size: (0.25, 1.1), from: v4(h.dust, 0.5), to: v4(h.dust, 0.0), spin: r.r(-2.0, 2.0), drag: 3.6, ..default() });
                }
                for _ in 0..cnt(4.0) {
                    let v = Vec3::new(r.r(-2.5, 2.5), r.r(2.0, 5.0), r.r(0.0, 2.0));
                    let s = r.r(0.05, 0.1);
                    throw(&mut commands, &mut r, p + Vec3::Y * 0.1, v, s, false);
                }
            }
            Fx::Home(p) => {
                sfx.write(PlayAt(Sfx::Saved, p, 0.9));
                for _ in 0..cnt(30.0) {
                    let a = r.f() * TAU;
                    let o = r.r(0.2, 2.4);
                    let c = [Vec3::new(9.0, 6.0, 2.0), Vec3::new(9.0, 3.2, 1.2), Vec3::new(6.0, 7.0, 8.0)][(r.f() * 3.0) as usize % 3];
                    ps.add(Puff { pos: p + Vec3::Y * r.r(0.2, 1.6), vel: Vec3::new(a.cos() * o, r.r(0.6, 3.4), a.sin() * o * 0.6 + 0.6), life: r.r(0.7, 1.8), size: (r.r(0.05, 0.12), 0.0), from: v4(c, 1.0), to: v4(c * 0.3, 0.0), light: 1.0, tile: Tile::Glow, drag: 1.6, gravity: 0.6, ..default() });
                }
                ps.add(Puff { pos: p + Vec3::Y, life: 0.5, size: (0.8, 3.4), from: Vec4::new(3.0, 2.2, 1.1, 0.5), to: Vec4::new(1.0, 0.6, 0.2, 0.0), light: 1.0, tile: Tile::Glow, ..default() });
            }
            Fx::Steam(p) => {
                sfx.write(PlayAt(Sfx::Sizzle, p, 0.7));
                for _ in 0..cnt(14.0) {
                    let c = Vec3::splat(r.r(0.75, 0.95));
                    ps.add(Puff { pos: p + Vec3::new(r.r(-0.5, 0.5), 0.4, r.r(0.0, 0.8)), vel: Vec3::new(r.r(-0.6, 0.6), r.r(1.0, 3.2), 0.2), life: r.r(0.8, 2.0), size: (0.25, 1.6), from: v4(c, 0.5), to: v4(c, 0.0), spin: r.r(-1.0, 1.0), drag: 1.4, gravity: -0.6, ..default() });
                }
            }
            Fx::Quake(p) => {
                sfx.write(PlayAt(Sfx::Boom, p, 0.8));
                rig.shake(0.55);
                for _ in 0..cnt(12.0) {
                    let v = Vec3::new(r.r(-3.0, 3.0), r.r(2.0, 6.0), r.r(0.0, 2.5));
                    let s = r.r(0.08, 0.2);
                    let from = p + Vec3::new(r.r(-3.0, 0.5), 0.3, 0.5);
                    throw(&mut commands, &mut r, from, v, s, false);
                }
            }
            Fx::Drop(p) => {
                sfx.write(PlayAt(Sfx::Spawn, p, 0.6));
                for _ in 0..cnt(6.0) {
                    let d = r.dir();
                    ps.add(Puff { pos: p, vel: Vec3::new(d.x * 1.3, -0.6, d.z * 1.3), life: r.r(0.4, 0.9), size: (0.2, 0.8), from: Vec4::new(0.9, 0.92, 0.95, 0.22), to: Vec4::new(0.9, 0.92, 0.95, 0.0), drag: 2.2, ..default() });
                }
            }
        }
    }
}

/// Is this point inside the ground (only the lane counts)?
fn blocked(g: &Game, p: Vec3) -> bool {
    if p.z > HALF || p.z < -HALF {
        return false;
    }
    let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
    x >= 0 && x < g.sim.w && y >= 0 && y < g.sim.h && g.sim.solid(x, y)
}

pub fn move_debris(
    mut commands: Commands,
    time: Res<Time>,
    game: Res<Game>,
    mut q: Query<(Entity, &mut Debris, &mut Transform)>,
) {
    let dt = (time.delta_secs() * if game.fast { 2.0 } else { 1.0 }).min(0.04);
    for (e, mut d, mut t) in q.iter_mut() {
        d.life -= dt;
        if d.life <= 0.0 || t.translation.y < -14.0 {
            commands.entity(e).despawn();
            continue;
        }
        if d.life < 0.4 {
            t.scale *= 1.0 - (dt * 5.0).min(0.9);
        }
        if d.rest {
            // Wakes up when the ground below is dug away.
            if blocked(&game, t.translation - Vec3::Y * (d.r + 0.12)) {
                continue;
            }
            d.rest = false;
        }
        d.vel.y -= 17.0 * dt;
        let r = d.r;
        for axis in 0..2 {
            let mut p = t.translation;
            p[axis] += d.vel[axis] * dt;
            let mut probe = p;
            probe[axis] += r * d.vel[axis].signum();
            if blocked(&game, probe) {
                let hit = d.vel[axis].abs();
                d.vel[axis] *= -0.36;
                let grip = if axis == 1 { 0.72 } else { 0.9 };
                d.vel[1 - axis] *= grip;
                d.vel.z *= grip;
                d.spin *= 0.7;
                if axis == 1 {
                    // Roll with the ground rather than spinning freely.
                    d.axis = Vec3::new(d.vel.z, 0.0, -d.vel.x).normalize_or(d.axis);
                    d.spin = (d.vel.x.hypot(d.vel.z) / r).min(18.0);
                    if hit < 1.0 && d.vel.x.hypot(d.vel.z) < 0.35 {
                        d.rest = true;
                    }
                }
            } else {
                t.translation = p;
            }
        }
        t.translation.z += d.vel.z * dt;
        t.rotation = Quat::from_axis_angle(d.axis.normalize_or(Vec3::X), d.spin * dt) * t.rotation;
    }
}

pub fn fade_flashes(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Flash, &mut PointLight)>) {
    for (e, mut f, mut l) in q.iter_mut() {
        f.life -= time.delta_secs();
        if f.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        let k = f.life / f.max;
        l.intensity = f.power * k * k * k;
    }
}

/// Moves every particle and writes the camera-facing quads for this frame.
pub fn draw_particles(
    time: Res<Time>,
    game: Res<Game>,
    mut ps: ResMut<Particles>,
    cam: Query<&Transform, With<MainCam>>,
    q: Query<&Mesh3d, With<ParticleMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let run = if game.running_any() { if game.fast { 2.0 } else { 1.0 } } else { 0.0 };
    let dt = (time.delta_secs() * run).min(0.05);
    for l in ps.live.iter_mut() {
        l.age += dt;
        let p = &mut l.p;
        p.vel.y -= p.gravity * dt;
        p.vel *= (-p.drag * dt).exp();
        let next = p.pos + p.vel * dt;
        if p.bounce && blocked(&game, next) {
            if blocked(&game, Vec3::new(p.pos.x, next.y, next.z)) {
                p.vel.y *= -0.3;
                p.vel.x *= 0.6;
                p.vel.z *= 0.6;
                p.spin *= 0.5;
            } else {
                p.vel.x *= -0.4;
            }
        } else {
            p.pos = next;
        }
        l.rot += p.spin * dt;
    }
    ps.live.retain(|l| l.age < l.p.life);
    let (Ok(cam), Ok(m)) = (cam.single(), q.single()) else { return };
    let (right, up, fwd) = (*cam.right(), *cam.up(), *cam.forward());
    ps.live.sort_unstable_by(|a, b| {
        let d = |l: &Live| (l.p.pos - cam.translation).dot(fwd);
        d(b).total_cmp(&d(a))
    });
    let n = ps.live.len();
    if n == 0 {
        if let Some(mesh) = meshes.get_mut(&m.0) {
            if mesh.count_vertices() > 3 {
                *mesh = blank();
            }
        }
        return;
    }
    let mut pos = Vec::with_capacity(n * 4);
    let mut col = Vec::with_capacity(n * 4);
    let mut uv = Vec::with_capacity(n * 4);
    let mut idx = Vec::with_capacity(n * 6);
    for l in &ps.live {
        let t = l.age / l.p.life;
        let grow = 1.0 - (1.0 - t) * (1.0 - t);
        let s = l.p.size.0 + (l.p.size.1 - l.p.size.0) * grow;
        let c = l.p.from.lerp(l.p.to, t);
        let fade = (l.age * 30.0).min(1.0);
        let a = c.w * fade;
        let c4 = [c.x * a, c.y * a, c.z * a, a * (1.0 - l.p.light)];
        let (ax, ay) = if l.p.stretch > 0.0 {
            let v = l.p.vel - fwd * l.p.vel.dot(fwd);
            let along = v.normalize_or(up);
            (along.cross(fwd) * s, along * (s + v.length() * l.p.stretch))
        } else {
            let (sn, cs) = l.rot.sin_cos();
            ((right * cs + up * sn) * s, (up * cs - right * sn) * s)
        };
        let b = pos.len() as u32;
        let (tx, ty) = ((l.tile % 4) as f32 * 0.25, (l.tile / 4) as f32 * 0.25);
        for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push((l.p.pos + ax * x * 0.5 + ay * y * 0.5).to_array());
            uv.push([tx + (0.5 + x * 0.492) * 0.25, ty + (0.5 - y * 0.492) * 0.25]);
            col.push(c4);
        }
        idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    if let Some(mesh) = meshes.get_mut(&m.0) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; pos.len()]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
        mesh.insert_indices(Indices::U32(idx));
    }
}

/// Air: pollen, snow, embers, low mist over the water and motes in the gate.
pub fn ambient(
    time: Res<Time>,
    game: Res<Game>,
    settings: Res<Settings>,
    rig: Res<CamRig>,
    mut ps: ResMut<Particles>,
    mut acc: Local<[f32; 4]>,
) {
    if settings.particles == 0 || !game.running_any() {
        return;
    }
    let k = [0.0, 0.35, 0.7, 1.2][settings.particles.min(3)];
    let dt = time.delta_secs().min(0.1);
    let mut r = ps.rng();
    let span = rig.dist * 0.8;
    let haze = crate::game::hex(crate::look::CITIES[game.city].haze).to_linear();
    let haze = Vec3::new(haze.red, haze.green, haze.blue);
    let rates = [[6.0, 26.0, 20.0][game.land()] * k, 0.9 * k, 9.0 * k, 7.0 * k];
    for (a, rate) in acc.iter_mut().zip(rates) {
        *a = (*a + dt * rate).min(6.0);
    }
    while acc[0] > 1.0 {
        acc[0] -= 1.0;
        let x = rig.target.x + (r.f() - 0.5) * span * 1.7;
        let z = r.r(-7.0, 6.0);
        match game.land() {
            0 => {
                let y = rig.target.y + (r.f() - 0.45) * span * 0.7;
                ps.add(Puff { pos: Vec3::new(x, y, z), vel: Vec3::new(r.r(0.2, 0.6), r.r(-0.05, 0.2), 0.0), life: r.r(4.0, 8.0), size: (0.05, 0.05), from: Vec4::new(1.8, 1.5, 0.8, 0.55), to: Vec4::new(1.8, 1.4, 0.7, 0.0), light: 0.8, tile: Tile::Glow, ..default() });
            }
            1 => {
                let y = rig.target.y + span * 0.55;
                let s = r.r(0.04, 0.10);
                ps.add(Puff { pos: Vec3::new(x, y, z), vel: Vec3::new(r.r(0.1, 0.8), -r.r(1.0, 2.0), r.r(-0.2, 0.2)), life: 11.0, size: (s, s), from: Vec4::new(0.95, 0.97, 1.0, 0.9), to: Vec4::new(0.95, 0.97, 1.0, 0.7), tile: if s > 0.092 { Tile::Flake } else { Tile::Glow }, spin: r.r(-1.5, 1.5), ..default() });
            }
            _ => {
                let y = rig.target.y - span * 0.35;
                ps.add(Puff { pos: Vec3::new(x, y, z), vel: Vec3::new(r.r(-0.3, 0.6), r.r(0.7, 2.2), 0.0), life: r.r(3.0, 7.0), size: (r.r(0.03, 0.08), 0.01), from: Vec4::new(9.0, 2.6, 0.4, 1.0), to: Vec4::new(3.0, 0.3, 0.02, 0.0), light: 1.0, tile: Tile::Glow, gravity: -0.05, ..default() });
            }
        }
    }
    while acc[1] > 1.0 {
        acc[1] -= 1.0;
        let x = rig.target.x + (r.f() - 0.5) * span * 2.6;
        let s = r.r(7.0, 13.0);
        ps.add(Puff { pos: Vec3::new(x, rig.target.y - span * r.r(0.30, 0.48), r.r(-22.0, -7.0)), vel: Vec3::new(r.r(0.15, 0.5), 0.02, 0.0), life: r.r(12.0, 18.0), size: (s * 0.8, s * 1.3), from: v4(haze, 0.16), to: v4(haze, 0.0), spin: r.r(-0.04, 0.04), ..default() });
    }
    while acc[2] > 1.0 {
        acc[2] -= 1.0;
        let l = game.level();
        let c = Vec3::new(l.exit.0 as f32 + 0.5, l.exit.1 as f32, 0.0);
        let a = r.f() * TAU;
        ps.add(Puff { pos: c + Vec3::new(a.cos() * 0.6, 1.1 + a.sin() * 0.9, r.r(-0.2, 0.3)), vel: Vec3::new(-a.sin() * 0.7, a.cos() * 0.7 + 0.35, 0.25), life: r.r(0.8, 1.9), size: (0.09, 0.01), from: Vec4::new(8.0, 5.0, 1.8, 0.9), to: Vec4::new(3.0, 1.0, 0.2, 0.0), light: 1.0, tile: Tile::Glow, drag: 0.5, ..default() });
    }
    // Spray where the falls leave the pools.
    while acc[3] > 1.0 {
        acc[3] -= 1.0;
        for _ in 0..6 {
            let x = (rig.target.x + (r.f() - 0.5) * span * 1.8) as i32;
            let Some(y) = (0..game.sim.h).rev().find(|y| x >= 0 && x < game.sim.w && game.sim.get(x, *y) == plumlings_core::Cell::Hazard) else {
                continue;
            };
            let p = Vec3::new(x as f32 + r.f(), y as f32 + 0.7, r.r(0.2, 1.3));
            if game.land() == 2 {
                ps.add(Puff { pos: p, vel: Vec3::new(r.r(-0.8, 0.8), r.r(1.5, 4.0), r.r(0.0, 0.8)), life: r.r(0.5, 1.2), size: (0.10, 0.02), from: Vec4::new(14.0, 4.5, 0.6, 1.0), to: Vec4::new(4.0, 0.5, 0.03, 0.0), light: 1.0, tile: Tile::Glow, gravity: 6.0, ..default() });
                ps.add(Puff { pos: p, vel: Vec3::Y * r.r(0.4, 1.1), life: r.r(1.5, 3.0), size: (0.4, 1.8), from: Vec4::new(0.9, 0.24, 0.06, 0.12), to: Vec4::new(0.12, 0.09, 0.09, 0.0), light: 0.4, spin: r.r(-0.6, 0.6), ..default() });
            } else {
                ps.add(Puff { pos: p, vel: Vec3::new(r.r(-0.3, 0.3), r.r(0.1, 0.6), r.r(0.1, 0.5)), life: r.r(1.2, 2.6), size: (0.3, 1.5), from: Vec4::new(0.92, 0.96, 1.0, 0.13), to: Vec4::new(0.92, 0.96, 1.0, 0.0), spin: r.r(-0.6, 0.6), ..default() });
            }
            break;
        }
    }
}
