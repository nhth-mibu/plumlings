//! Stars, and racing against yourself. The best run of a level is kept on this device; the next time
//! its figures walk along as flat blue cut-outs. They are only a picture: nothing touches them.

use crate::lang::{say, tr};
use crate::game::{Game, Kit, LevelEntity, Play};
use crate::settings::{path, read_json, write_json, Progress, Settings};
use crate::ui::{Overlay, Screen, UiState};
use bevy::asset::RenderAssetUsages;
use bevy::pbr::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::NoFrustumCulling;
use std::collections::HashMap;
use plumlings_core::{Ghost, GoalFinder, Goals, Run, State, TPS};

pub struct RacePlugin;

impl Plugin for RacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Race>().add_systems(Startup, setup).add_systems(Update, (prepare, judge, haunt).chain().after(Play));
    }
}

/// What the stars of the current level ask for, and the run to beat.
#[derive(Resource, Default)]
pub struct Race {
    /// Goals worked out so far, by level.
    known: HashMap<(usize, usize), Goals>,
    finder: Option<GoalFinder>,
    /// The try this was set up for.
    level: Option<(usize, usize)>,
    last_tick: u32,
    pub goals: Option<Goals>,
    pub ghost: Option<Ghost>,
    /// How the try ended, until the next one starts.
    pub result: Option<Outcome>,
    pub star: Handle<Image>,
}

#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    /// The stars of this very run.
    pub stars: u8,
    pub time: Option<u32>,
    /// The time to beat, if there was one.
    pub rival: Option<u32>,
}

impl Race {
    /// What a star asks for, in a few words, and whether this run can still earn it.
    pub fn goal(&self, i: usize, game: &Game) -> (String, bool) {
        let Some(g) = &self.goals else { return (String::new(), true) };
        let sim = &game.sim;
        match (i, g.tools) {
            (0, _) => (say("Save {0}", &[&g.saved]), sim.level.count - sim.dead >= g.saved),
            (1, Some(n)) => (say("Tools {0}/{1}", &[&sim.tools_used(), &n]), sim.tools_used() <= n),
            (1, None) => (tr("No rewind").into(), !game.rewound),
            _ => {
                let t = sim.won_at.unwrap_or(sim.tick);
                (say("Time {0}/{1}", &[&clock(t), &clock(g.ticks)]), t <= g.ticks)
            }
        }
    }

    /// The race in one line.
    pub fn standing(&self, game: &Game) -> Option<String> {
        let (ghost, sim) = (self.ghost.as_ref()?, &game.sim);
        if let Some(t) = sim.won_at {
            return Some(versus(t, ghost.won_at));
        }
        Some(say("You {0}   Ghost {1}", &[&sim.saved, &ghost.home_by(sim.tick)]))
    }
}

/// Ticks as minutes and seconds.
pub fn clock(ticks: u32) -> String {
    let s = ticks / TPS as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// How a time compares with the ghost's.
pub fn versus(time: u32, rival: u32) -> String {
    let gap = format!("{:.1}", time.abs_diff(rival) as f32 / TPS);
    match time.cmp(&rival) {
        std::cmp::Ordering::Less => say("{0} s faster than your ghost", &[&gap]),
        std::cmp::Ordering::Equal => tr("Neck and neck with your ghost").into(),
        std::cmp::Ordering::Greater => say("{0} s behind your ghost", &[&gap]),
    }
}

fn file(w: usize, i: usize) -> std::path::PathBuf {
    path(&format!("ghost-{}-{}.json", w + 1, i + 1))
}

/// A new try: calls up the ghost, then works out the goals over the next few frames.
fn prepare(mut race: ResMut<Race>, game: Res<Game>, mut progress: ResMut<Progress>, mut ui: ResMut<UiState>) {
    // A comic plays the run again on the same stage.
    if game.film.is_some() {
        return;
    }
    let here = (!game.demo).then_some((game.world, game.index));
    let fresh = race.level != here || (game.sim.tick < race.last_tick && !game.winding);
    race.last_tick = game.sim.tick;
    if fresh {
        race.level = here;
        race.finder = None;
        race.result = None;
        race.ghost = None;
        race.goals = here.and_then(|at| race.known.get(&at).copied());
        let Some((w, i)) = here else { return };
        ui.dirty = true;
        let run = read_json::<String>(&file(w, i)).and_then(|t| Run::from_text(&t));
        race.ghost = run.and_then(|r| Ghost::new(&r, game.level()));
        if race.goals.is_none() {
            race.finder = Some(GoalFinder::new(game.level()));
        }
        return;
    }
    let Some(goals) = race.finder.as_mut().and_then(|f| f.step()) else { return };
    let Some((w, i)) = here else { return };
    race.finder = None;
    race.goals = Some(goals);
    race.known.insert((w, i), goals);
    // Whoever saved everybody before there were stars gets that one now.
    if progress.done[w][i] && progress.best[w][i].is_some_and(|b| b >= goals.saved) {
        progress.add_stars(w, i, 1);
        ui.dirty = true;
    }
}

/// The level is over: hands out the stars, and keeps the run if it was the fastest.
fn judge(mut race: ResMut<Race>, game: Res<Game>, mut progress: ResMut<Progress>) {
    if game.film.is_some() {
        return;
    }
    if game.demo || !game.sim.finished {
        // Winding back out of a lost level opens the matter again.
        if race.result.is_some() {
            race.result = None;
        }
        return;
    }
    let Some(goals) = race.goals else { return };
    if race.result.is_some() {
        return;
    }
    let sim = &game.sim;
    let out = Outcome { stars: goals.earned(sim, game.rewound), time: sim.won_at, rival: race.ghost.as_ref().map(|g| g.won_at) };
    race.result = Some(out);
    if game.autoplaying() {
        return;
    }
    progress.add_stars(game.world, game.index, out.stars);
    if out.time.is_some_and(|t| out.rival.is_none_or(|r| t < r)) {
        write_json(&file(game.world, game.index), &Run::of(sim).to_text());
    }
}

// ---------- the cut-outs ----------

/// Pixels per pose, and cells it shows.
const N: u32 = 96;
const VIEW: f32 = 2.4;
const POSES: usize = 10;
const CLIMB: usize = 4;
const BLOCK: usize = 6;
const WORK: usize = 7;
const FALL: usize = 8;
const GLIDE: usize = 9;

/// Bones of a pose, facing right: (x0, y0, x1, y1, thickness), in cells, from the feet up.
fn bones(pose: usize) -> Vec<[f32; 5]> {
    // Trunk, neck, head and the tall zigzag of hair.
    let mut b = vec![
        [0.0, 0.62, 0.02, 0.98, 0.15],
        [0.02, 0.98, 0.04, 1.18, 0.09],
        [0.05, 1.28, 0.07, 1.33, 0.17],
        [-0.08, 1.46, 0.22, 1.49, 0.075],
        [0.22, 1.49, -0.05, 1.66, 0.075],
        [-0.05, 1.66, 0.27, 1.72, 0.075],
    ];
    let mut limb = |a: (f32, f32), m: (f32, f32), z: (f32, f32), t: f32| {
        b.push([a.0, a.1, m.0, m.1, t]);
        b.push([m.0, m.1, z.0, z.1, t * 0.85]);
    };
    let (hip, neck) = ((0.0, 0.60), (0.02, 1.02));
    match pose {
        // Four steps of a walk.
        0..=3 => {
            let s: f32 = [1.0, 0.25, -1.0, -0.25][pose];
            for s in [s, -s] {
                let lift = if s.abs() < 0.5 && s > 0.0 { 0.14 } else { 0.0 };
                limb(hip, (0.15 * s + 0.07, 0.33 + lift * 0.4), (0.30 * s, 0.07 + lift), 0.075);
                limb(neck, (-0.20 * s - 0.03, 0.80), (-0.26 * s + 0.09, 0.62), 0.055);
            }
        }
        4 | 5 => {
            let s = if pose == CLIMB { 1.0 } else { -1.0 };
            for s in [s, -s] {
                limb(hip, (0.26, 0.52 + 0.12 * s), (0.30, 0.24 + 0.18 * s), 0.075);
                limb(neck, (0.24, 1.10 + 0.14 * s), (0.36, 1.32 + 0.18 * s), 0.055);
            }
        }
        6 => {
            for s in [1.0, -1.0] {
                limb(hip, (0.12 * s, 0.34), (0.20 * s, 0.07), 0.075);
                limb(neck, (0.28 * s, 1.02), (0.54 * s, 1.06), 0.055);
            }
        }
        7 => {
            for s in [1.0, -1.0] {
                limb(hip, (0.14 * s + 0.06, 0.34), (0.22 * s, 0.07), 0.075);
            }
            limb(neck, (0.24, 0.86), (0.46, 0.98), 0.055);
            limb(neck, (0.20, 0.76), (0.42, 0.80), 0.055);
            limb((0.30, 0.72), (0.48, 0.98), (0.62, 1.22), 0.04);
        }
        _ => {
            for s in [1.0, -1.0] {
                limb(hip, (0.14 * s + 0.05, 0.36), (0.16 * s - 0.05, 0.12), 0.075);
                limb(neck, (0.24 * s, 1.18), (0.30 * s, 1.44), 0.055);
            }
        }
    }
    if pose == GLIDE {
        // The canopy, and a line to each hand.
        let arch: Vec<(f32, f32)> = (0..=8).map(|i| (i as f32 / 8.0 * std::f32::consts::PI).sin_cos()).map(|(s, c)| (c * 0.95, 1.86 + s * 0.30)).collect();
        b.extend(arch.windows(2).map(|p| [p[0].0, p[0].1, p[1].0, p[1].1, 0.09]));
        for s in [1.0, -1.0] {
            b.push([0.30 * s, 1.44, 0.90 * s, 1.86, 0.02]);
        }
    }
    b
}

fn near(p: Vec2, l: &[f32; 5]) -> f32 {
    let (a, b) = (Vec2::new(l[0], l[1]), Vec2::new(l[2], l[3]));
    let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + (b - a) * t) - l[4]
}

/// All poses side by side: see-through blue with a pale rim, so nobody takes them for the living
/// or the lost.
pub fn poses() -> Image {
    let all: Vec<_> = (0..POSES).map(bones).collect();
    let mut px = Vec::with_capacity(N as usize * N as usize * POSES * 4);
    for y in 0..N {
        for x in 0..N * POSES as u32 {
            let p = Vec2::new((x % N) as f32 + 0.5 - N as f32 * 0.5, N as f32 - y as f32 - 0.5) * VIEW / N as f32;
            let d = all[(x / N) as usize].iter().map(|l| near(p, l)).fold(f32::MAX, f32::min) * N as f32 / VIEW;
            let shape = (0.5 - d + 1.6).clamp(0.0, 1.0);
            let rim = (d + 1.6).clamp(0.0, 1.0);
            let mix = |a: f32, b: f32| ((a + (b - a) * rim) * 255.0) as u8;
            px.extend([mix(0.16, 0.86), mix(0.55, 0.97), mix(1.0, 1.0), (shape * (0.50 + 0.45 * rim) * 255.0) as u8]);
        }
    }
    picture(N * POSES as u32, N, px)
}

fn picture(width: u32, height: u32, px: Vec<u8>) -> Image {
    let size = Extent3d { width, height, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

/// A plump five-pointed star, white, to be tinted.
fn star() -> Image {
    const S: u32 = 64;
    let tips: Vec<Vec2> = (0..10).map(|i| Vec2::from_angle((i as f32 * 0.2 + 0.5) * std::f32::consts::PI) * if i % 2 == 0 { 25.0 } else { 13.0 }).collect();
    let mut px = Vec::with_capacity((S * S * 4) as usize);
    for i in 0..S * S {
        let p = Vec2::new((i % S) as f32 + 0.5 - 32.0, 30.0 - (i / S) as f32);
        let mut far = f32::MAX;
        let mut inside = false;
        for k in 0..10 {
            let (a, b) = (tips[k], tips[(k + 1) % 10]);
            far = far.min(near(p, &[a.x, a.y, b.x, b.y, 0.0]));
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        let d = if inside { -far } else { far } - 4.0;
        px.extend([255, 255, 255, ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8]);
    }
    picture(S, S, px)
}

/// One cut-out for each pose.
#[derive(Resource)]
struct Cuts(Vec<Handle<Mesh>>);

#[derive(Component)]
struct Cut(usize);

fn setup(mut commands: Commands, mut race: ResMut<Race>, mut images: ResMut<Assets<Image>>, mut meshes: ResMut<Assets<Mesh>>) {
    race.star = images.add(star());
    let cuts = (0..POSES).map(|i| {
        let (u0, u1) = (i as f32 / POSES as f32, (i + 1) as f32 / POSES as f32);
        let quad = Mesh::from(Rectangle::new(VIEW, VIEW).mesh()).translated_by(Vec3::Y * VIEW * 0.5);
        meshes.add(quad.with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[u1, 0.0], [u0, 0.0], [u0, 1.0], [u1, 1.0]]))
    });
    commands.insert_resource(Cuts(cuts.collect()));
}

#[allow(clippy::too_many_arguments)]
/// Puts the cut-outs where the earlier run had its figures at this moment.
fn haunt(
    mut commands: Commands,
    race: Res<Race>,
    game: Res<Game>,
    ui: Res<UiState>,
    settings: Res<Settings>,
    kit: Option<Res<Kit>>,
    cuts: Res<Cuts>,
    mut shown: Query<(Entity, &Cut, &mut Transform, &mut Visibility, &mut Mesh3d)>,
) {
    let ghost = race.ghost.as_ref().filter(|_| settings.ghost && !game.demo && game.film.is_none() && ui.screen == Screen::Play && ui.overlay != Overlay::Results);
    let (Some(ghost), Some(kit)) = (ghost, kit) else {
        for (e, ..) in shown.iter() {
            commands.entity(e).despawn();
        }
        return;
    };
    if shown.is_empty() {
        for i in 0..ghost.len() {
            commands.spawn((
                LevelEntity,
                Cut(i),
                Mesh3d(cuts.0[0].clone()),
                MeshMaterial3d(kit.ghost.clone()),
                Transform::default(),
                Visibility::Hidden,
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
        return;
    }
    let time = game.sim.tick as f32 + if game.sim.finished { 0.0 } else { game.acc.clamp(0.0, 1.0) };
    for (_, cut, mut tf, mut vis, mut mesh) in shown.iter_mut() {
        let Some(((x, y), leg)) = ghost.at(cut.0, time) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        vis.set_if_neq(Visibility::Visible);
        let step = (time * 0.5 + cut.0 as f32 * 1.3) as usize;
        let pose = match leg.state {
            State::Falling if leg.glider => GLIDE,
            State::Falling => FALL,
            State::Climbing | State::Rope => CLIMB + (step / 2) % 2,
            State::Blocking | State::Boost | State::Catch => BLOCK,
            State::Tunnel | State::Drill | State::Stairs | State::Bridge => WORK,
            _ if leg.moving() => step % 4,
            _ => 1,
        };
        if mesh.0 != cuts.0[pose] {
            mesh.0 = cuts.0[pose].clone();
        }
        // Behind the living, but in front of ground that is still whole in this run.
        let deep = game.sim.solid(leg.to.0, leg.to.1);
        tf.translation = Vec3::new(x + 0.5, y, if deep { 1.4 } else { -0.45 });
        tf.scale.x = leg.dir as f32;
    }
}
