//! The plumlings: assembly from sculpted parts, and motion.
//!
//! Hands and feet are placed by two-bone inverse kinematics, so feet stay planted, tools stay in
//! both hands, and every pose blends into the next at whatever frame rate the display runs.

use crate::crew::{Crew, Mood, Moods};
use crate::dance::{dance, Step};
use crate::fx::Fx;
use crate::game::{Game, HoverRing, Kit, LevelEntity, VisMap, VisPos};
use crate::look::{DetailMaterial, CITIES};
use crate::settings::{Progress, Settings};
use crate::terrain::HALF;
use crate::wardrobe::{dance_of, BARE};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::MeshTag;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use plumlings_core::State;
use plumlings_core::*;

/// World units per figure unit: a plumling stands almost two cells tall.
pub const SCALE: f32 = 2.7;
/// How far from the middle of the road they walk: to the right in front, to the left behind.
const LANE: f32 = 0.42;
/// Where they pass the gate at the exit: in front of its pillars.
const GATE_LANE: f32 = 0.34;

const HIP: f32 = 0.24;
const THIGH: f32 = 0.12;
const SHIN: f32 = 0.085;
const ANKLE: f32 = 0.0367;
const UPPER: f32 = 0.070;
const FORE: f32 = 0.074;
/// Childlike: the head is a little larger than it was sculpted.
const HEAD: f32 = 1.55;
/// Height of the eyes, about which they blink.
const EYES: f32 = 0.268;
const NECK: Vec3 = Vec3::new(0.0, 0.205, -0.004);
const SHOULDER: Vec3 = Vec3::new(0.079, 0.166, -0.002);

#[derive(Component)]
pub struct WalkerVis {
    pub id: u32,
    yaw: f32,
    phase: f32,
    pose: Pose,
    room: f32,
    /// Hair spring: angle and speed for nod (x) and sway (y).
    hair: Vec2,
    hair_v: Vec2,
    chute: f32,
    chute_v: f32,
    /// Vertical give in the knees after a landing.
    give: f32,
    give_v: f32,
    last: Vec3,
    vel: Vec3,
    beat: f32,
    blink: f32,
    fuse: f32,
    born: f32,
    /// Where it stands in a waiting crowd, beside the middle of its cell.
    spread: Vec2,
    /// Seconds of cheering left, after a landing or a rescue.
    joy: f32,
    /// Cells reached so far on this stretch: left, right, bottom, top.
    ground: [i32; 4],
    /// Seconds without new ground, and turns made meanwhile.
    stale: f32,
    turns: u32,
    /// Looks sad: stuck, or missing somebody.
    pub sad: bool,
    heading: i32,
    /// Drawn as a ghost.
    ghost: bool,
    wear: Wear,
}

/// The expression a plumling wears; each is one mesh with eyebrows and mouth.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Glad,
    Sad,
    Gasp,
}

#[derive(Component)]
pub struct Face(pub [Handle<Mesh>; 3]);

/// Seconds without new ground before a plumling loses heart.
const PATIENCE: f32 = 4.5;

impl WalkerVis {
    /// Stuck means turning back and forth, or standing, for a while without reaching any new ground.
    fn stuck(&mut self, w: &Walker, idle: bool, live: f32) -> bool {
        let g = &mut self.ground;
        let fresh = w.x < g[0] || w.x > g[1] || w.y < g[2] || w.y > g[3];
        if w.dir != self.heading {
            self.heading = w.dir;
            self.turns += 1;
        }
        if w.state != State::Walking || w.riding {
            if self.stale > PATIENCE && self.turns > 1 {
                self.joy = 1.4;
            }
            *g = [w.x, w.x, w.y, w.y];
            (self.stale, self.turns) = (0.0, 0);
        } else if fresh {
            *g = [g[0].min(w.x), g[1].max(w.x), g[2].min(w.y), g[3].max(w.y)];
            (self.stale, self.turns) = (0.0, 0);
        } else {
            self.stale += live;
        }
        self.stale > PATIENCE && (self.turns > 1 || idle)
    }
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub hip: Vec3,
    /// Pitch, yaw, roll of the upper body.
    pub lean: Vec3,
    pub head: Vec3,
    pub hands: [Vec3; 2],
    pub feet: [Vec3; 2],
    pub toe: [f32; 2],
    tool: Vec3,
    tool_rot: f32,
}

impl Pose {
    pub const REST: Pose = Pose {
        hip: Vec3::new(0.0, 0.236, 0.0),
        lean: Vec3::ZERO,
        head: Vec3::ZERO,
        hands: [Vec3::new(-0.106, 0.268, 0.022), Vec3::new(0.106, 0.268, 0.022)],
        feet: [Vec3::new(-0.042, 0.0, 0.0), Vec3::new(0.042, 0.0, 0.0)],
        toe: [0.0; 2],
        tool: Vec3::ZERO,
        tool_rot: 0.0,
    };
    fn toward(&mut self, o: &Pose, k: f32, limb: f32) {
        self.hip = self.hip.lerp(o.hip, k);
        self.lean = self.lean.lerp(o.lean, k);
        self.head = self.head.lerp(o.head, k);
        self.tool = self.tool.lerp(o.tool, limb);
        self.tool_rot += (o.tool_rot - self.tool_rot) * limb;
        for i in 0..2 {
            self.hands[i] = self.hands[i].lerp(o.hands[i], limb);
            self.feet[i] = self.feet[i].lerp(o.feet[i], limb);
            self.toe[i] += (o.toe[i] - self.toe[i]) * limb;
        }
    }
}

#[derive(Component)]
pub struct Part(pub PartKind);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PartKind {
    Hips,
    Body,
    Head,
    Hair,
    Hat,
    Skirt,
    Eyes,
    Arm(usize),
    Fore(usize),
    Leg(usize),
    Shin(usize),
    Foot(usize),
    Canopy,
    Lines,
    Pack,
    Helmet,
    Rope,
    Dynamite,
    Pickaxe,
    Drill,
    Hammer,
    Plank,
    Axe,
    Blanket,
}

/// The pieces a costume can replace or add, as named in assets/models/cast.txt.
#[derive(Clone, Copy, PartialEq)]
pub enum Slot {
    Top,
    Sleeve,
    Cuff,
    Fore,
    Pelvis,
    Skirt,
    Thigh,
    Shin,
    Boot,
    Head,
    Hair,
    Hat,
    Face,
    Brows,
    Eyes,
    Sad,
    Gasp,
}
const SLOTS: [&str; 17] = [
    "top", "sleeve", "cuff", "fore", "pelvis", "skirt", "thigh", "shin", "boot", "head", "hair", "hat", "face", "brows", "eyes", "sad", "gasp",
];

/// One costume: which mesh of cast.glb goes into each slot.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Wear(pub [Option<usize>; 17]);

/// Every costume by name: two for each city, in the order of `CITIES`, the Christmas cast, then the
/// hats to win. The meshes of hats.glb are counted on from those of cast.glb.
pub fn wardrobe() -> Vec<(&'static str, Wear)> {
    let read = |list: &'static str, first: usize| -> Vec<(&'static str, Wear)> {
        list.lines()
            .map(|line| {
                let mut w = Wear::default();
                for (slot, i) in line.split(' ').filter_map(|p| p.split_once('=')) {
                    if let Some(k) = SLOTS.iter().position(|s| *s == slot) {
                        w.0[k] = i.parse().ok().map(|i: usize| i + first);
                    }
                }
                (line.split(' ').next().unwrap_or_default(), w)
            })
            .collect()
    };
    let mut all = read(include_str!("../assets/models/cast.txt"), 0);
    let garments = meshes_of(&all);
    all.extend(read(include_str!("../assets/models/hats.txt"), garments));
    all
}

/// How many meshes these costumes are made of.
pub fn meshes_of(list: &[(&'static str, Wear)]) -> usize {
    list.iter().flat_map(|w| w.1 .0).flatten().max().map_or(0, |i| i + 1)
}

/// Which costume a plumling wears: what the player picked for it, or else the Christmas figure, or
/// else an outfit of the city.
pub fn costume(kit: &Kit, settings: &Settings, crew: &Crew, city: usize, id: u32) -> Wear {
    let me = crew.get(id);
    if settings.christmas && !me.is_some_and(|m| m.dressed()) {
        // Father Christmas, elf, reindeer, Mrs Christmas, snowman, gingerbread figure.
        const PARTY: [usize; 6] = [0, 2, 3, 1, 4, 5];
        return kit.wardrobe[CITIES.len() * 2 + PARTY[id as usize % 6]].1;
    }
    let find = |key: &Option<String>| key.as_ref().and_then(|k| kit.wardrobe.iter().find(|w| w.0 == k.as_str())).map(|w| w.1);
    let mut wear = me.and_then(|m| find(&m.outfit)).unwrap_or(kit.wardrobe[city * 2 + id as usize % 2].1);
    if let Some(key) = me.and_then(|m| m.hat.as_ref()) {
        let hat = if key == BARE { Some(Wear::default()) } else { find(&Some(key.clone())) };
        if let Some(hat) = hat {
            // Hair is cut to fit the hat, so they come together.
            for s in [Slot::Hat, Slot::Hair] {
                wear.0[s as usize] = hat.0[s as usize];
            }
        }
    }
    wear
}

/// Re-dresses people on the spot when the Christmas switch is flipped or they get something else to wear.
pub fn change_clothes(
    mut commands: Commands,
    game: Res<Game>,
    kit: Res<Kit>,
    (settings, crew): (Res<Settings>, Res<Crew>),
    mut roots: Query<(Entity, &mut WalkerVis), Without<Doomed>>,
) {
    if !settings.is_changed() && !crew.is_changed() {
        return;
    }
    for (e, mut w) in roots.iter_mut() {
        let wear = costume(&kit, &settings, &crew, game.city, w.id);
        if w.wear != wear {
            w.wear = wear;
            // The new clothes are not marked as a ghost's yet.
            w.ghost = false;
            commands.entity(e).despawn_related::<Children>().with_children(|root| dress(root, &kit, &wear));
        }
    }
}

/// A walker whose rescue went wrong, playing its cartoon exit.
#[derive(Component)]
pub struct Doomed {
    kind: Death,
    t: f32,
    vel: Vec3,
    base: Vec3,
    hit: bool,
}

/// Newcomers slide out of the hatch, growing on the way. Whoever a rewind brings `back` has done that already.
fn spawn_walker(commands: &mut Commands, kit: &Kit, w: &Walker, wear: &Wear, back: bool) -> Entity {
    let id = w.id;
    commands
        .spawn((
            LevelEntity,
            WalkerVis {
                id,
                yaw: if back { w.dir as f32 * FRAC_PI_2 } else { FRAC_PI_2 },
                phase: id as f32 * 1.7,
                pose: Pose::REST,
                room: 2.0,
                hair: Vec2::ZERO,
                hair_v: Vec2::ZERO,
                chute: 0.0,
                chute_v: 0.0,
                give: 0.0,
                give_v: 0.0,
                last: Vec3::ZERO,
                vel: Vec3::ZERO,
                beat: 1.0,
                blink: 1.0 + (id * 37 % 50) as f32 * 0.07,
                fuse: 0.0,
                born: if back { 1.0 } else { 0.0 },
                spread: Vec2::ZERO,
                joy: 0.0,
                ground: [i32::MAX, i32::MIN, i32::MAX, i32::MIN],
                stale: 0.0,
                turns: 0,
                sad: false,
                heading: 1,
                ghost: false,
                wear: *wear,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|root| dress(root, kit, wear))
        .id()
}

/// Puts the figure together: the plain plumling, with whatever its costume replaces or adds.
pub fn dress(root: &mut ChildSpawnerCommands, kit: &Kit, wear: &Wear) {
    use PartKind::*;
    let m = |i: usize| Mesh3d(kit.parts[i].clone());
    let hidden = Visibility::Hidden;
    let extra = |s: Slot| {
        wear.0[s as usize].map(|i| (Mesh3d(kit.cast[i].clone()), MeshMaterial3d(kit.jersey.clone())))
    };
    let own = |s: Slot, i: usize, mat: &Handle<DetailMaterial>| match wear.0[s as usize] {
        Some(c) => {
            let cloth = !matches!(s, Slot::Hair | Slot::Boot);
            let mat = if cloth { &kit.jersey } else { mat };
            (Mesh3d(kit.cast[c].clone()), MeshMaterial3d(mat.clone()))
        }
        None => (m(i), MeshMaterial3d(mat.clone())),
    };
    root.spawn((Part(Hips), Transform::from_xyz(0.0, HIP, 0.0), Visibility::default()))
        .with_children(|h| {
            h.spawn((own(Slot::Pelvis, Kit::PELVIS, &kit.denim), Transform::default()));
        if let Some(s) = extra(Slot::Skirt) {
            h.spawn((Part(Skirt), s, Transform::default()));
        }
            for i in 0..2 {
                let s = i as f32 * 2.0 - 1.0;
                h.spawn((Part(Leg(i)), Transform::from_xyz(s * 0.036, 0.0, 0.0), Visibility::default()))
                    .with_children(|l| {
                        l.spawn((own(Slot::Thigh, Kit::THIGH, &kit.denim), Transform::default()));
                        l.spawn((Part(Shin(i)), Transform::from_xyz(0.0, -THIGH, 0.0), Visibility::default()))
                            .with_children(|k| {
                                k.spawn((own(Slot::Shin, Kit::SHIN, &kit.denim), Transform::default()));
                                k.spawn((Part(Foot(i)), Transform::from_xyz(0.0, -SHIN, 0.0), Visibility::default()))
                                    .with_children(|f| {
                                        f.spawn((
                                            own(Slot::Boot, Kit::BOOT, &kit.leather),
                                            Transform::from_xyz(0.0, SHIN, 0.0),
                                        ));
                                    });
                            });
                    });
            }
            h.spawn((Part(Body), Transform::default(), Visibility::default())).with_children(|b| {
                b.spawn((own(Slot::Top, Kit::TORSO, &kit.jersey), Transform::default()));
                b.spawn((Part(Pack), m(Kit::PACK), MeshMaterial3d(kit.canvas.clone()), Transform::default(), hidden));
                b.spawn((Part(Rope), m(Kit::ROPE), MeshMaterial3d(kit.canvas.clone()), Transform::default(), hidden));
                b.spawn((
                    Part(Dynamite),
                    m(Kit::DYNAMITE),
                    MeshMaterial3d(kit.gear.clone()),
                    Transform::from_xyz(0.0, 0.12, -0.075).with_rotation(Quat::from_rotation_y(PI)).with_scale(Vec3::splat(1.35)),
                    hidden,
                ));
                b.spawn((Part(Head), Transform::from_translation(NECK).with_scale(Vec3::splat(HEAD)), Visibility::default())).with_children(|n| {
                    let o = Transform::from_translation(-NECK);
                    n.spawn((own(Slot::Head, Kit::HEAD, &kit.skin), o));
                if let Some(s) = extra(Slot::Face) {
                    n.spawn((s, o));
                }
                if let Some(s) = extra(Slot::Hat) {
                    n.spawn((Part(Hat), s, o));
                }
                    let faces = [(Slot::Brows, Kit::BROWS), (Slot::Sad, Kit::SAD), (Slot::Gasp, Kit::GASP)].map(|(s, i)| own(s, i, &kit.jersey).0 .0);
                    n.spawn((Mesh3d(faces[0].clone()), MeshMaterial3d(kit.jersey.clone()), Face(faces), o, NotShadowCaster));
                    // Drawn around their own middle, so that a blink can squash them.
                    n.spawn((Part(Eyes), own(Slot::Eyes, Kit::EYES, &kit.jersey), o, NotShadowCaster));
                    n.spawn((Part(Helmet), m(Kit::HELMET), MeshMaterial3d(kit.shell.clone()), o, hidden));
                    let crown = Vec3::new(0.0, 0.33, -0.012);
                    n.spawn((Part(Hair), Transform::from_translation(crown - NECK), Visibility::default()))
                        .with_children(|h| {
                            h.spawn((
                                own(Slot::Hair, Kit::HAIR, &kit.hair),
                                Transform::from_translation(-crown),
                            ));
                        });
                });
                for i in 0..2 {
                    let s = i as f32 * 2.0 - 1.0;
                    let turn = Transform::from_rotation(Quat::from_rotation_y(if i == 0 { 0.0 } else { PI }));
                    b.spawn((Part(Arm(i)), Transform::from_translation(SHOULDER * Vec3::new(s, 1.0, 1.0)), Visibility::default()))
                        .with_children(|a| {
                            a.spawn((own(Slot::Sleeve, Kit::UPPER_ARM, &kit.sleeve), Transform::default()));
                            a.spawn((Part(Fore(i)), Transform::from_xyz(0.0, -UPPER, 0.0), Visibility::default()))
                                .with_children(|f| {
                                    f.spawn((own(Slot::Fore, Kit::FOREARM, &kit.skin), turn));
                            if let Some(s) = extra(Slot::Cuff) {
                                f.spawn((s, turn));
                            }
                                    f.spawn((
                                        Part(Axe),
                                        m(Kit::AXE),
                                        MeshMaterial3d(kit.gear.clone()),
                                        Transform::from_xyz(0.0, -0.082, 0.004)
                                            .with_rotation(Quat::from_rotation_x(PI - 0.35)),
                                        hidden,
                                    ));
                                });
                        });
                }
            });
        });
    for (kind, mesh, mat) in [
        (Pickaxe, Kit::PICKAXE, &kit.gear),
        (Drill, Kit::DRILL, &kit.gear),
        (Hammer, Kit::HAMMER, &kit.gear),
        (Plank, Kit::PLANK, &kit.oak),
    ] {
        root.spawn((Part(kind), m(mesh), MeshMaterial3d(mat.clone()), Transform::default(), hidden));
    }
    root.spawn((Part(Blanket), Mesh3d(kit.blanket.clone()), MeshMaterial3d(kit.nylon.clone()), Transform::default(), hidden));
    root.spawn((Part(Canopy), m(Kit::CANOPY), MeshMaterial3d(kit.nylon.clone()), Transform::default(), hidden));
    root.spawn((
        Part(Lines),
        Mesh3d(kit.lines.clone()),
        MeshMaterial3d(kit.cord.clone()),
        Transform::default(),
        NotShadowCaster,
        hidden,
    ));
}

/// Two-bone reach from `s` to `t`; returns the upper rotation and the lower one relative to it.
fn reach(s: Vec3, t: Vec3, a: f32, b: f32, pole: Vec3) -> (Quat, Quat) {
    let d = t - s;
    let len = d.length().clamp((a - b).abs() + 0.004, a + b - 0.0008);
    let dir = d.normalize_or(Vec3::NEG_Y);
    let side = (pole - dir * pole.dot(dir)).normalize_or(Vec3::Z);
    let c = ((a * a + len * len - b * b) / (2.0 * a * len)).clamp(-1.0, 1.0);
    let elbow = dir * a * c + side * a * (1.0 - c * c).sqrt();
    let up = Quat::from_rotation_arc(Vec3::NEG_Y, elbow.normalize_or(Vec3::NEG_Y));
    let low = Quat::from_rotation_arc(Vec3::NEG_Y, (dir * len - elbow).normalize_or(Vec3::NEG_Y));
    (up, up.inverse() * low)
}

type Joints = [(Quat, Quat); 2];

/// Bends arms and legs so that hands and feet are where the pose wants them.
fn limbs(ps: &Pose, hip: Vec3, lean: Quat) -> (Joints, Joints) {
    let into = |v: Vec3| lean.inverse() * (v - hip);
    let side = [-1.0, 1.0];
    let arm = [0, 1].map(|i| reach(SHOULDER * Vec3::new(side[i], 1.0, 1.0), into(ps.hands[i]), UPPER, FORE, Vec3::new(side[i] * 0.55, -0.35, -1.0)));
    let leg = [0, 1].map(|i| reach(Vec3::new(side[i] * 0.036, 0.0, 0.0), ps.feet[i] + Vec3::Y * ANKLE - hip, THIGH, SHIN, Vec3::new(side[i] * 0.12, 0.0, 1.0)));
    (arm, leg)
}

/// Raised hands pass beside the big round head, not through it.
fn pass_head(hands: &mut [Vec3; 2]) {
    for (h, side) in hands.iter_mut().zip([-1.0, 1.0]) {
        let up = ((h.y - 0.36) / 0.10).clamp(0.0, 1.0);
        h.x += side * (0.158 - h.x * side).max(0.0) * up;
    }
}

/// Eyes open wide or squeeze shut about their own middle.
fn squint(eyes: &mut Transform, wide: f32, shut: f32) {
    let open = wide * (1.0 - 0.92 * shut);
    eyes.scale.y = open;
    eyes.translation = -NECK + Vec3::new(0.0, EYES * (1.0 - open), 0.0022 * shut);
}

/// Cloth follows the knees: it leans with the legs and opens with the stride.
fn drape(ps: &Pose, hip: Vec3, leg: &Joints, flutter: f32) -> (Quat, Vec3) {
    let z = [ps.feet[0].z - hip.z, ps.feet[1].z - hip.z];
    let drop = (hip.y - ANKLE).max(0.08);
    let spread = (z[0] - z[1]).abs();
    let knee = leg.iter().map(|l| (l.0 * Vec3::NEG_Y * THIGH).z).fold(0.0, f32::max);
    let wide = (ps.feet[1].x - ps.feet[0].x).abs();
    let scale = Vec3::new(
        1.0 + (wide - 0.09).max(0.0) * 2.5,
        ((hip.y - 0.01) / 0.205).clamp(0.35, 1.08),
        (1.0 + (spread - 0.05).max(0.0) * 2.2).max((knee + 0.036) / 0.082),
    );
    (Quat::from_rotation_x(-(z[0] + z[1]) * 0.35 / drop + flutter * 0.12), scale)
}

/// Somebody who shows off clothes and a dance, outside of any level.
#[derive(Component)]
pub struct Dancer {
    pub dance: Option<usize>,
    /// Which way it faces.
    pub yaw: f32,
    pub t: f32,
    pose: Pose,
}

impl Dancer {
    pub fn new(dance: Option<usize>, yaw: f32) -> Dancer {
        Dancer { dance, yaw, t: 0.0, pose: Pose::REST }
    }
}

pub fn animate_dancers(
    time: Res<Time>,
    mut q: Query<(&mut Dancer, &mut Transform, &Children), Without<Part>>,
    mut parts: Query<(&Part, &mut Transform), Without<Dancer>>,
    children: Query<&Children>,
) {
    let dt = time.delta_secs().min(0.05);
    for (mut d, mut tf, kids) in q.iter_mut() {
        d.t += dt;
        let mut step = match d.dance {
            Some(k) => dance(k, d.t * 2.6),
            None => {
                // Swaying, and a wave now and then.
                let b = d.t * 3.4;
                let sway = b.sin();
                let mut pose = Pose { hip: Vec3::new(sway * 0.010, 0.230, 0.0), lean: Vec3::new(0.02, sway * 0.14, -sway * 0.06), head: Vec3::new(-0.05, 0.0, sway * 0.12), ..Pose::REST };
                if (d.t * 0.19).fract() < 0.34 {
                    pose.hands[1] = Vec3::new(0.150 + (d.t * 13.0).sin() * 0.030, 0.525, 0.030);
                }
                Step { pose, hop: 0.0, spin: 0.0 }
            }
        };
        pass_head(&mut step.pose.hands);
        let (k, kl) = (1.0 - (-dt * 20.0).exp(), 1.0 - (-dt * 34.0).exp());
        d.pose.toward(&step.pose, k, kl);
        let ps = d.pose;
        let lean = Quat::from_euler(EulerRot::YXZ, ps.lean.y, ps.lean.x, ps.lean.z);
        let (arm, leg) = limbs(&ps, ps.hip, lean);
        tf.translation.y = step.hop;
        tf.rotation = Quat::from_rotation_y(d.yaw + step.spin);
        let blink = (d.t * 0.31).fract() * 26.0;
        let shut = if blink < 1.0 { (blink * PI).sin() } else { 0.0 };
        let mut stack: Vec<Entity> = kids.iter().collect();
        while let Some(c) = stack.pop() {
            if let Ok(ch) = children.get(c) {
                stack.extend(ch.iter());
            }
            let Ok((part, mut pt)) = parts.get_mut(c) else { continue };
            match part.0 {
                PartKind::Hips => pt.translation = ps.hip,
                PartKind::Body => pt.rotation = lean,
                PartKind::Head => pt.rotation = Quat::from_euler(EulerRot::YXZ, ps.head.y, ps.head.x, ps.head.z),
                PartKind::Skirt => (pt.rotation, pt.scale) = drape(&ps, ps.hip, &leg, 0.0),
                PartKind::Eyes => squint(&mut pt, 1.0, shut),
                PartKind::Arm(i) => pt.rotation = arm[i].0,
                PartKind::Fore(i) => pt.rotation = arm[i].1,
                PartKind::Leg(i) => pt.rotation = leg[i].0,
                PartKind::Shin(i) => pt.rotation = leg[i].1,
                PartKind::Foot(i) => pt.rotation = (leg[i].0 * leg[i].1).inverse() * Quat::from_rotation_x(ps.toe[i]),
                _ => {}
            }
        }
    }
}

/// Where a foot is at gait phase `f` (0..1): planted for the first half, swinging for the rest.
fn stride(f: f32, half: f32, lift: f32) -> (f32, f32, f32) {
    let f = f.rem_euclid(1.0);
    if f < 0.5 {
        let u = f * 2.0;
        let roll = if u < 0.18 { -0.32 * (1.0 - u / 0.18) } else { 0.55 * ((u - 0.68) / 0.32).max(0.0) };
        (half * (1.0 - 2.0 * u), 0.05 * ((u - 0.72) / 0.28).max(0.0) * half / 0.09 * 0.3, roll)
    } else {
        let u = (f - 0.5) * 2.0;
        let e = u * u * (3.0 - 2.0 * u);
        (half * (2.0 * e - 1.0), (u * PI).sin().powf(0.8) * lift, 0.55 * (1.0 - u * 1.6).max(0.0) - 0.32 * ((u - 0.6) / 0.4).max(0.0))
    }
}

/// A child's little hop, about once a minute for each figure and at no regular time.
/// Gives how deep the knees bend and how high the hop is, both from 0 to 1.
fn little_hop(id: f32, beat: f32) -> Option<(f32, f32)> {
    const SPAN: f32 = 20.0;
    const LASTS: f32 = 0.75;
    let chance = |k: f32| (k.sin() * 4375.85).rem_euclid(1.0);
    let span = (beat / SPAN).floor();
    let key = id * 12.99 + span * 78.23;
    if chance(key) > 1.0 / 3.0 {
        return None;
    }
    let q = (beat - span * SPAN - chance(key + 3.7) * (SPAN - LASTS)) / LASTS;
    if !(0.0..1.0).contains(&q) {
        return None;
    }
    let up = ((q - 0.25) / 0.5).clamp(0.0, 1.0);
    let bend = if q < 0.25 { q / 0.25 } else { ((q - 0.75) / 0.25).max(0.0) };
    Some(((bend * PI).sin(), 4.0 * up * (1.0 - up)))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn sync_walkers(
    mut commands: Commands,
    game: Res<Game>,
    (kit, settings, moods, crew, progress, mut faces): (Res<Kit>, Res<Settings>, Res<Moods>, Res<Crew>, Res<Progress>, Query<(&Face, &mut Mesh3d)>),
    mut vis: ResMut<VisMap>,
    mut vpos: ResMut<VisPos>,
    time: Res<Time>,
    mut roots: Query<(&mut WalkerVis, &mut Transform, &Children), Without<Part>>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility), Without<WalkerVis>>,
    children: Query<&Children>,
    mut ring: Query<(&mut Transform, &mut Visibility), (With<HoverRing>, Without<WalkerVis>, Without<Part>)>,
    mut fx: EventWriter<Fx>,
) {
    let sim = &game.sim;
    let alpha = game.acc.clamp(0.0, 1.0);
    let t = time.elapsed_secs();
    let dt = time.delta_secs().min(0.05);
    let speed = if game.running_any() { if game.fast { 3.0 } else { 1.0 } } else { 0.0 };
    let live = dt * speed;
    vpos.0.clear();
    for w in &sim.walkers {
        let present = vis.0.get(&w.id).copied();
        if w.active() && present.is_none() {
            let e = spawn_walker(&mut commands, &kit, w, &costume(&kit, &settings, &crew, game.city, w.id), game.winding);
            vis.0.insert(w.id, e);
        } else if !w.active() {
            if let Some(e) = present {
                vis.0.remove(&w.id);
                match w.death {
                    // Failed rescues get a cartoon send-off before they vanish.
                    Some(kind) => {
                        let side = if w.id % 2 == 0 { 1.0 } else { -1.0 };
                        commands.entity(e).insert(Doomed {
                            kind,
                            t: 0.0,
                            vel: Vec3::new(side * 2.4, 10.5, 3.2),
                            base: Vec3::ZERO,
                            hit: false,
                        });
                    }
                    None => commands.entity(e).despawn(),
                }
            }
        }
    }
    for (mut wv, mut tf, kids) in roots.iter_mut() {
        let Some(w) = sim.walkers.get(wv.id as usize) else { continue };
        if !w.active() {
            continue;
        }
        let wv = &mut *wv;
        let id = wv.id as f32;
        let p = w.progress(alpha);
        let a = Vec3::new(w.from.0 as f32 + 0.5, w.from.1 as f32, 0.0);
        let b = Vec3::new(w.x as f32 + 0.5, w.y as f32, 0.0);
        let moving = a != b;
        let dir = w.dir as f32;
        let ease = p * p * (3.0 - 2.0 * p);
        let mut pos = a.lerp(b, p);
        // The way home: first to the middle of the gate, then through it.
        let arrive = if w.state != State::Exiting || !moving { 0.0 } else if a.x != b.x { 0.5 } else { 0.2 };
        let arriving = p < arrive;
        match w.state {
            State::Exiting => {
                let q = if arriving { p / arrive } else { 1.0 };
                pos = a.lerp(b, q);
                if b.x != a.x {
                    pos.y = a.y + (b.y - a.y) * (q * 1.5).min(1.0);
                }
            }
            State::Walking if moving && b.y != a.y => pos.y = a.y + (b.y - a.y) * (p * 1.5).min(1.0),
            State::Dodge if moving && b.y > a.y => pos.y = a.y + (b.y - a.y) * (p * 1.5).min(1.0),
            State::Dodge if moving => pos.y = a.y + (b.y - a.y) * p * p,
            State::Stairs => pos.y = a.y + (b.y - a.y) * (p * 1.4).min(1.0),
            State::Climbing | State::Drill => pos = a.lerp(b, ease),
            _ if w.riding => {}
            _ => {}
        }
        // Real acceleration for the first cells of a drop.
        if w.state == State::Falling && w.fall <= 2 && moving && !w.glider {
            let q = ((w.fall - 1) as f32 + p) / 2.0;
            pos.y = b.y + 2.0 - (2.0 - w.fall as f32) - q * q * 2.0;
            pos.y = pos.y.clamp(b.y, a.y);
        }
        let mut target_yaw = dir * FRAC_PI_2;
        let mut scale = Vec3::ONE;
        let gliding = w.glider && w.state == State::Falling && w.fall > 1;
        let falling = w.state == State::Falling && w.fall > 1 && !w.glider;
        let doomed_fall = falling && w.fall > MAX_SAFE_FALL;

        if wv.born == 0.0 {
            wv.last = pos;
            if w.age < 8 {
                fx.write(Fx::Drop(pos + Vec3::Y * 1.6));
            } else {
                // Already on its way when a replay cuts to it.
                wv.born = 1.0;
            }
        }
        wv.born += live;
        // Slide out of the hatch.
        let born = (wv.born / 0.35).min(1.0);
        pos.y += (1.0 - born) * (1.0 - born) * 1.0;
        scale *= 0.25 + 0.75 * born;

        // Headroom: stoop under low ceilings.
        let room = game.ground.headroom(sim, w.x, w.y).min(game.ground.headroom(sim, w.from.0, w.from.1));
        wv.room += (room - wv.room) * (1.0 - (-live * 14.0).exp());
        let stoop = ((1.95 - wv.room) / 0.95).clamp(0.0, 1.0);

        let mut pose = Pose::REST;
        let steps = dance_of(crew.get(wv.id).and_then(|m| m.dance.as_deref()), game.city, &progress);
        let mut stiff: f32 = 16.0;
        let horizontal = moving && a.x != b.x && !w.riding && w.state != State::Falling && w.state != State::Climbing && w.state != State::Drill;
        let strolling = w.state == State::Walking || arriving;
        let striding = horizontal && (strolling || matches!(w.state, State::Bridge | State::Stairs | State::Tunnel | State::Boost | State::Dodge));
        let working = matches!(w.state, State::Stairs | State::Bridge | State::Tunnel | State::Drill);
        let idle = w.state == State::Walking && !striding;
        let stuck = wv.stuck(w, idle, live);
        let fear = doomed_fall || (w.state == State::Dodge && w.wait < w.period && sim.walkers.iter().any(|o| o.active() && o.burst.is_some())) || w.burst.is_some_and(|left| (left as f32) < BURST_TICKS as f32 * 0.55);
        let mood = moods.of(wv.id);
        let look = match mood {
            _ if fear => Look::Gasp,
            Some(Mood::Scared) => Look::Gasp,
            Some(Mood::Sad) => Look::Sad,
            Some(Mood::Glad) => Look::Glad,
            None if stuck => Look::Sad,
            None => Look::Glad,
        };
        let glad = look == Look::Glad;
        wv.sad = look == Look::Sad;
        // Hops need headroom. They lift the drawn figure only; springs and effects follow the ground.
        let zip = ((wv.room - 1.75) / 0.2).clamp(0.0, 1.0) * (glad && w.burst.is_none()) as u8 as f32;
        let (mut hop, mut spin) = (0.0, 0.0);
        // Turning the head this way looks out of the picture, at the player.
        let out = -dir * 0.74;
        // The figure's own clock: it stops with the game.
        let beat = wv.born;
        // Arms in the air: the near one behind the face, the far one ahead of it.
        let cheer = |j: f32| [-1.0, 1.0].map(|s: f32| Vec3::new(s * 0.125, 0.520 - s * j, 0.030 + 0.085 * s * dir));
        let crossed = |at: f32, was: f32, now: f32| speed > 0.0 && if now >= was { was < at && now >= at } else { now >= at || was < at };
        if striding {
            // Phase follows the ground covered, so planted feet do not slide.
            let cells = TPS / (w.period.max(1) as f32 * if arriving { arrive } else { 1.0 });
            let before = wv.phase;
            wv.phase += live * cells * 0.95;
            let half = 1.0 / 0.95 / SCALE * 0.25;
            for i in 0..2 {
                let f = wv.phase + i as f32 * 0.5;
                let (z, y, toe) = stride(f, half, 0.046 + 0.02 * stoop);
                pose.feet[i] = Vec3::new((i as f32 * 2.0 - 1.0) * 0.032, y, z - 0.004);
                pose.toe[i] = toe;
                if (before + i as f32 * 0.5).rem_euclid(1.0) > f.rem_euclid(1.0) && speed > 0.0 {
                    fx.write(Fx::Step(pos + Vec3::new(dir * half * SCALE, 0.02, 0.12), if game.demo { 0.3 } else { 1.0 }));
                }
            }
            let c = (wv.phase * TAU).cos();
            let s2 = (wv.phase * TAU * 2.0 + 0.6).sin();
            if strolling && glad {
                // An easy, even walk: it is on screen all the time, so nothing bobs or flails.
                pose.hip = Vec3::new(c * 0.0035, 0.217 + s2 * 0.0035, 0.0);
                pose.lean = Vec3::new(0.06, out * 0.25 - c * 0.13, -c * 0.025);
                pose.head = Vec3::new(-0.06, out * 0.85 + c * 0.08, c * 0.02);
                for i in 0..2 {
                    let s = i as f32 * 2.0 - 1.0;
                    let sw = -c * s;
                    pose.hands[i] = Vec3::new(s * (0.102 - 0.012 * sw.max(0.0)), 0.268 + 0.024 * sw.max(0.0).powi(2), 0.020 + sw * 0.072);
                }
                // Once in a long while the child in them gives a little hop.
                if let Some((dip, air)) = little_hop(id, beat).filter(|_| zip > 0.9) {
                    hop = 0.24 * air;
                    pose.hip.y -= 0.020 * dip;
                    for i in 0..2 {
                        pose.hands[i] += Vec3::new((i as f32 * 2.0 - 1.0) * 0.030, 0.050, 0.0) * air;
                        pose.toe[i] += 0.35 * air;
                    }
                }
                target_yaw = dir * 1.32;
            } else if strolling && look == Look::Sad {
                // Trudging on bent knees: the feet never leave the ground, the toes scrape along behind.
                for i in 0..2 {
                    let drag = (((wv.phase + i as f32 * 0.5).rem_euclid(1.0) - 0.5).max(0.0) * TAU).sin();
                    pose.feet[i].y = 0.010 * drag;
                    pose.toe[i] = 0.24 * drag;
                }
                pose.hip = Vec3::new(c * 0.009, 0.184 + s2 * 0.003, -0.016);
                pose.lean = Vec3::new(0.38, out * 0.30 - c * 0.05, -c * 0.06);
                pose.head = Vec3::new(0.06 + 0.08 * (beat * 0.9 + id).sin(), out * 1.05, dir * 0.12 + c * 0.05);
                for i in 0..2 {
                    let s = i as f32 * 2.0 - 1.0;
                    pose.hands[i] = Vec3::new(s * 0.084, 0.186, 0.074 - c * s * 0.014);
                }
                target_yaw = dir * 1.32;
            } else {
                pose.hip = Vec3::new(c * 0.0035, 0.217 + s2 * 0.0055, 0.0);
                pose.lean = Vec3::new(0.085, -c * 0.16, -c * 0.035);
                pose.head = Vec3::new(-0.05 - s2 * 0.02, c * 0.13, c * 0.03);
                for i in 0..2 {
                    let s = i as f32 * 2.0 - 1.0;
                    let sw = -c * s;
                    pose.hands[i] = Vec3::new(s * (0.100 - 0.012 * sw.max(0.0)), 0.268 + 0.030 * sw.abs() * (sw > 0.0) as u8 as f32, 0.020 + sw * 0.078);
                }
            }
            stiff = 26.0;
        } else if idle && look == Look::Sad {
            // Waiting without hope: a sigh, and now and then a pleading look at the player.
            let sigh = (beat * 1.3 + id).sin();
            let plead = ((beat * 0.5 + id * 1.9).sin() * 3.0).clamp(-1.0, 1.0) * 0.5 + 0.5;
            pose.hip.y -= 0.028 - sigh * 0.002;
            pose.lean = Vec3::new(0.33 + sigh * 0.03, 0.0, 0.0);
            pose.head = Vec3::new(0.24 - 0.34 * plead, 0.0, 0.16 * plead);
            pose.hands = [Vec3::new(-0.084, 0.205 + sigh * 0.004, 0.066), Vec3::new(0.084, 0.205 + sigh * 0.004, 0.066)];
            target_yaw = dir * 0.45;
        } else if idle {
            // Waiting calmly: a slow sway, now and then a wave to the player, and once in a long while a little hop.
            let sway = (beat * 1.4 + id * 1.7).sin();
            pose.hip = Vec3::new(sway * 0.008, 0.220, 0.0);
            pose.lean = Vec3::new(0.02, sway * 0.12, -sway * 0.05);
            pose.head = Vec3::new(-0.06, -sway * 0.08, sway * 0.09);
            pose.hands = [Vec3::new(-0.110 + sway * 0.01, 0.272, 0.030 + sway * 0.015), Vec3::new(0.110 + sway * 0.01, 0.272, 0.030 - sway * 0.015)];
            if (beat * 0.07 + id * 0.27).fract() < 0.12 {
                pose.hands[1] = Vec3::new(0.150 + (beat * 9.0).sin() * 0.025, 0.525, 0.030);
            }
            if let Some((dip, air)) = little_hop(id, beat) {
                hop = 0.24 * air * zip;
                pose.hip.y -= 0.020 * dip;
            }
            target_yaw = dir * 0.40;
            if let Some(k) = steps {
                // Waiting is a chance to dance.
                let step = dance(k, beat * 2.6 + id * 0.2);
                pose = step.pose;
                (hop, spin) = (step.hop * zip, step.spin);
                stiff = 24.0;
            }
        } else if w.state == State::Blocking {
            let br = (t * 1.9 + id).sin();
            pose.hip.y += br * 0.0012;
            pose.lean.x = 0.02 + br * 0.012;
            pose.head = Vec3::new(0.02 * br, 0.5 * ((t * 0.37 + id * 1.9).sin() * 1.8).clamp(-1.0, 1.0), 0.10 * (t * 2.3 + id).sin());
        }
        match w.state {
            State::Climbing => {
                pos.x += dir * 0.235;
                let cyc = (w.y as f32 + p).rem_euclid(2.0);
                for i in 0..2 {
                    let s = i as f32 * 2.0 - 1.0;
                    // Each axe reaches for half the cycle, then holds while the body rises past it.
                    let u = (cyc * 0.5 + i as f32 * 0.5).rem_euclid(1.0);
                    let swing = if u < 0.3 { (u / 0.3).powi(2) } else { 1.0 - (u - 0.3) / 0.7 };
                    let off = if u < 0.3 { ((u / 0.3) * PI).sin() * 0.045 } else { 0.0 };
                    pose.hands[i] = Vec3::new(s * 0.072, 0.405 + swing * 0.115, 0.090 - off);
                    let v = (u + 0.5).rem_euclid(1.0);
                    let step = if v < 0.3 { (v / 0.3).powi(2) } else { 1.0 - (v - 0.3) / 0.7 };
                    pose.feet[i] = Vec3::new(s * 0.046, -0.012 + step * 0.088, 0.046 - off * 0.4);
                    pose.toe[i] = -0.45;
                }
                pose.hip = Vec3::new(((cyc * PI).sin()) * 0.008, 0.215, -0.022);
                pose.lean = Vec3::new(0.10, 0.0, (cyc * PI).sin() * 0.07);
                pose.head = Vec3::new(-0.42, (cyc * PI).sin() * 0.15 + out * 0.6, 0.0);
                if crossed(0.6, wv.beat, p) {
                    let s = if (w.y & 1) == 0 { 1.0 } else { -1.0 };
                    fx.write(Fx::AxeBite(pos + Vec3::new(dir * 0.27, 1.45, 0.19 * s), Vec3::new(-dir, 0.2, 0.3)));
                }
                stiff = 24.0;
            }
            State::Rope => {
                // Hand over hand, with the rope between the feet.
                target_yaw = PI * 0.82 * dir;
                pos.z += 0.16;
                let cyc = (w.y as f32 + if w.count == 1 { 1.0 - p } else { p }) * 0.5;
                for i in 0..2 {
                    let s = i as f32 * 2.0 - 1.0;
                    let u = (cyc + i as f32 * 0.5).rem_euclid(1.0);
                    let grip = if u < 0.3 { u / 0.3 } else { 1.0 - (u - 0.3) / 0.7 };
                    pose.hands[i] = Vec3::new(s * 0.016, 0.395 + grip * 0.13, 0.085);
                    pose.feet[i] = Vec3::new(s * 0.022, 0.012 + (1.0 - grip) * 0.055, 0.060);
                    pose.toe[i] = 0.4;
                }
                pose.head.x = -0.35;
                stiff = 24.0;
            }
            State::Blocking => {
                target_yaw = 0.0;
                let push = (t * 2.3 + id).sin();
                pose.feet = [Vec3::new(-0.078, 0.0, 0.012), Vec3::new(0.078, 0.0, -0.004)];
                pose.hip.y = 0.213 + 0.008 * (t * 4.6 + id).sin();
                pose.hands = [Vec3::new(-0.205, 0.405 + push * 0.004, 0.035), Vec3::new(0.205, 0.405 - push * 0.004, 0.035)];
                pose.lean.z = push * 0.055;
            }
            State::Dodge if striding => {
                // Runs for it, arms in the air.
                let c = (wv.phase * TAU).cos();
                pose.hands = cheer(0.03 * c);
                pose.lean.x = 0.24;
                pose.head.x = -0.15;
                stiff = 34.0;
            }
            State::Dodge if moving => {
                // Scrambles out of the shaft.
                let c = (p * PI).sin();
                pose.hands = [Vec3::new(-0.110, 0.520 - 0.10 * c, 0.090), Vec3::new(0.110, 0.420 + 0.10 * c, 0.090)];
                pose.feet = [Vec3::new(-0.042, 0.080 * c, 0.050), Vec3::new(0.042, 0.080 * (1.0 - c), 0.050)];
                pose.lean.x = 0.15;
                stiff = 34.0;
            }
            State::Dodge => {
                // Down on the ground, hands over the ears, trembling a little.
                let j = (t * 33.0 + id).sin() * 0.004;
                pose.feet = [Vec3::new(-0.055, 0.0, 0.030), Vec3::new(0.055, 0.0, -0.030)];
                pose.hip = Vec3::new(j, 0.130, -0.030);
                pose.lean = Vec3::new(0.55, 0.0, j * 4.0);
                pose.head = Vec3::new(0.15, out * 0.7, 0.0);
                pose.hands = [Vec3::new(-0.135 + j, 0.360, 0.120), Vec3::new(0.135 + j, 0.360, 0.120)];
                target_yaw = dir * 0.9;
                stiff = 24.0;
            }
            State::Boost if !moving => {
                // Back straight, hands cupped for the next foot; up they go when somebody steps in.
                let load = sim.walkers.iter().any(|o| o.state == State::Climbing && !o.climber && o.x == w.x && (w.y..w.y + 3).contains(&o.y));
                let up = if load { 1.0 } else { 0.0 };
                let beckon = (t * 3.1 + id).sin() * 0.012 * (1.0 - up);
                pose.feet = [Vec3::new(-0.066, 0.0, 0.030), Vec3::new(0.066, 0.0, -0.030)];
                pose.hip.y = 0.185 + 0.035 * up;
                pose.lean = Vec3::new(0.22 - 0.26 * up, 0.0, 0.0);
                pose.hands = [-1.0, 1.0].map(|s: f32| Vec3::new(s * (0.022 + 0.03 * up), 0.185 + 0.29 * up + beckon, 0.115 + 0.03 * up));
                pose.head = Vec3::new(-0.45 * up, out * 0.8 * (1.0 - up), 0.0);
                stiff = 16.0;
            }
            State::Catch => {
                target_yaw = 0.0;
                // Shuffles about, eyes on the sky.
                let sway = (t * 2.6 + id).sin();
                pose.feet = [Vec3::new(-0.085, 0.0, 0.0), Vec3::new(0.085, 0.010 * sway.max(0.0), 0.0)];
                pose.hip.y = 0.200;
                pose.hands = [Vec3::new(-0.165, 0.300 + 0.008 * sway, 0.120), Vec3::new(0.165, 0.300 - 0.008 * sway, 0.120)];
                pose.lean = Vec3::new(-0.06, 0.0, sway * 0.04);
                pose.head = Vec3::new(-0.40, sway * 0.25, 0.0);
                stiff = 18.0;
            }
            State::Tunnel => {
                // One heavy swing per cell: the blow lands as the rock gives way.
                let u = p;
                let ang = if u < 0.16 { -0.85 + (u / 0.16).powi(2) * 2.35 } else if u < 0.42 { 1.5 - (u - 0.16) * 0.6 } else { 1.34 - ((u - 0.42) / 0.58).powf(0.8) * 2.2 };
                let up = ((1.5 - ang) / 2.35).clamp(0.0, 1.0);
                pose.tool = Vec3::new(0.012, 0.255 + 0.115 * up, 0.085 - 0.020 * up);
                pose.tool_rot = ang;
                let along = Vec3::new(0.0, ang.cos(), ang.sin());
                pose.hands = [pose.tool + along * 0.062 + Vec3::X * -0.004, pose.tool - along * 0.018];
                pose.lean = Vec3::new(0.34 - 0.30 * up, 0.18 * (up - 0.5), 0.0);
                pose.hip.y -= 0.012 * (1.0 - up);
                pose.head = Vec3::new(-0.10, out * 0.6, 0.06 * (up - 0.5));
                if crossed(0.13, wv.beat, p) && w.count == 0 {
                    fx.write(Fx::Pick(pos + Vec3::new(dir * 0.62, 0.62, 0.15), Vec3::new(-dir, 0.35, 0.35)));
                }
                stiff = 42.0;
            }
            State::Drill => {
                target_yaw = dir * 0.65;
                let v = (t * 118.0).sin() * 0.0035 * speed.min(1.0);
                pose.feet = [Vec3::new(-0.060, 0.0, -0.012), Vec3::new(0.060, 0.0, 0.004)];
                pose.hip = Vec3::new(v * 0.4, 0.196 + v * 0.6, -0.030);
                pose.lean = Vec3::new(0.40 + v * 2.0, 0.0, v * 1.5);
                pose.head = Vec3::new(0.05 + v * 4.0, 0.0, -v * 3.0);
                pose.tool = Vec3::new(0.0, 0.205 + v, 0.072);
                pose.hands = [pose.tool + Vec3::new(-0.050, 0.004, 0.0), pose.tool + Vec3::new(0.050, 0.004, 0.0)];
                stiff = 60.0;
                wv.fuse += live;
                if wv.fuse > 0.035 {
                    wv.fuse = 0.0;
                    let q = Quat::from_rotation_y(wv.yaw) * Vec3::new(0.0, 0.0, 0.072 * SCALE);
                    fx.write(Fx::Drill(pos + q + Vec3::Y * 0.03));
                }
            }
            State::Stairs | State::Bridge => {
                // Two hammer blows per block.
                let u = (p * 2.0 + 0.25).fract();
                let ang = if u < 0.35 { -0.5 + (u / 0.35).powi(2) * 2.15 } else { 1.65 - ((u - 0.35) / 0.65) * 2.15 };
                let up = ((1.65 - ang) / 2.15).clamp(0.0, 1.0);
                pose.tool = Vec3::new(0.070, 0.215 + 0.12 * up, 0.115 - 0.03 * up);
                pose.tool_rot = ang;
                pose.hands[1] = pose.tool;
                pose.hands[0] = Vec3::new(-0.088, 0.300, 0.062);
                pose.lean = Vec3::new(0.40 - 0.16 * up, 0.12 * (0.5 - up), 0.0);
                pose.hip.y -= 0.016;
                // Bopping along with the hammer.
                pose.lean.z = 0.07 * (p * TAU).sin();
                pose.head = Vec3::new(0.04, out * 0.75, -0.14 * (p * TAU).sin());
                let pw = (wv.beat * 2.0 + 0.25).fract();
                if crossed(0.35, pw, u) {
                    fx.write(Fx::Hammer(pos + Vec3::new(dir * 0.62, 0.10, 0.2)));
                }
                stiff = 42.0;
            }
            State::Exiting if !arriving => {
                target_yaw = PI;
                let q = (p - arrive) / (1.0 - arrive);
                pos.z -= q * q * (3.0 - 2.0 * q) * 0.95;
                let cyc = t * 2.4;
                for i in 0..2 {
                    let (z, y, toe) = stride(cyc + i as f32 * 0.5, 0.085, 0.045);
                    pose.feet[i].z = z;
                    pose.feet[i].y = y;
                    pose.toe[i] = toe;
                }
                // Home! Both arms up and hopping.
                hop = (q * PI * 2.0).sin().abs() * 0.16;
                let wave = (t * 15.0).sin() * 0.03;
                pose.hands = [Vec3::new(-0.120 + wave, 0.545, 0.03), Vec3::new(0.120 + wave, 0.545, 0.03)];
                pose.head = Vec3::new(-0.10, -0.7, 0.15 * (t * 7.0).sin());
                scale *= 1.0 - 0.9 * ((q - 0.55) / 0.45).max(0.0);
                stiff = 24.0;
            }
            State::Falling if gliding => {
                let sw = (t * 2.0 + id).sin();
                pose.hands = [Vec3::new(-0.060, 0.500, 0.028), Vec3::new(0.060, 0.500, 0.028)];
                // Legs paddle with delight.
                let kick = (t * 7.5 + id).sin();
                pose.feet = [Vec3::new(-0.034, 0.030 + 0.022 * kick, 0.010 + 0.070 * kick), Vec3::new(0.034, 0.030 - 0.022 * kick, 0.010 - 0.070 * kick)];
                pose.toe = [0.35 - 0.3 * kick, 0.35 + 0.3 * kick];
                pose.hip.y = 0.236;
                pose.head = Vec3::new(-0.04, sw * 0.25, sw * 0.16);
                target_yaw = dir * 0.70;
                stiff = 9.0;
            }
            State::Falling => {
                let f = (t * 19.0 + id).sin();
                let g = (t * 16.0 + id * 2.0).cos();
                let k = if falling { 1.0 } else { 0.35 };
                pose.hands = [Vec3::new(-0.150, 0.44 + 0.05 * f * k, 0.03 - 0.09 * dir + 0.05 * g * k), Vec3::new(0.150, 0.44 - 0.05 * f * k, 0.03 + 0.09 * dir - 0.05 * g * k)];
                pose.feet = [Vec3::new(-0.045, 0.03, 0.05 * f * k), Vec3::new(0.045, 0.045, -0.05 * f * k)];
                pose.toe = [0.35; 2];
                pose.head = Vec3::new(0.25 * k, out, 0.1 * f * k);
                if doomed_fall {
                    // Tumble all the way down.
                    target_yaw = t * 9.0 + id;
                    wv.yaw = target_yaw;
                }
                stiff = 20.0;
            }
            _ => {}
        }
        // Lit fuse: sparks at the back, panic in the last second.
        if let Some(left) = w.burst {
            let n = left as f32 / BURST_TICKS as f32;
            if n < 0.55 && !working && !gliding {
                let f = (t * 24.0 + id).sin();
                pose.hands = [Vec3::new(-0.115, 0.545 + 0.02 * f, 0.02 + 0.03 * f), Vec3::new(0.115, 0.545 - 0.02 * f, 0.02 - 0.03 * f)];
                pose.head = Vec3::new(-0.1, (t * 11.0 + id).sin() * 0.7, 0.0);
            }
            wv.fuse += live;
            if wv.fuse > 0.02 && w.state != State::Drill {
                wv.fuse = 0.0;
                let up = 0.12 + 0.24 + 0.09 * (0.3 + 0.7 * n);
                let q = Quat::from_rotation_y(wv.yaw) * Vec3::new(-0.02, up, -0.085);
                fx.write(Fx::Fuse(pos + q * SCALE));
            }
        }
        // Those who wait for a ride each have a place of their own. Everybody else keeps to the lane
        // of their direction, so that two who meet pass each other, and stands in line in it.
        let own = Vec2::new((id * 0.618).fract() - 0.5, (id * 0.382).fract() - 0.5);
        let spot = if w.lined && w.state == State::Walking {
            Vec2::new(w.side as f32 * dir * 0.25, w.side as f32 * 0.45) + own * Vec2::new(0.10, 0.20)
        } else if matches!(w.state, State::Walking | State::Dodge) {
            // Where it is too full for that, they share a cell: beside each other, not inside.
            let shares = |o: &&Walker| o.id < w.id && o.state == w.state && !o.lined && (o.x, o.y, o.dir, o.from) == (w.x, w.y, w.dir, w.from);
            // A cell has room for so many; a larger heap starts again from the first place.
            let k = (sim.walkers.iter().filter(shares).count() % 8) as f32;
            let side = if k % 2.0 == 0.0 { 1.0 } else { -1.0 };
            Vec2::new(-dir * 0.36 * side * (k * 0.5).ceil(), dir * LANE - 0.16 * k * dir)
        } else {
            Vec2::ZERO
        };
        let gate = game.level().exit;
        let at_gate = (w.x - gate.0).abs() <= 2 && (w.y - gate.1).abs() <= 2;
        let level = arriving || matches!(w.state, State::Walking | State::Dodge | State::Stairs | State::Bridge);
        let spot = if at_gate && level && !w.lined { Vec2::new(spot.x, spot.y.max(GATE_LANE)) } else { spot };
        wv.spread += (spot - wv.spread) * (1.0 - (-live * 7.0).exp());
        pos += Vec3::new(wv.spread.x, 0.0, wv.spread.y);
        if w.state == State::Walking {
            if glad && (wv.joy > 0.0 || mood == Some(Mood::Glad)) && w.burst.is_none() && !(idle && steps.is_some()) {
                let j = (t * 9.0 + id).sin();
                pose.hands = cheer(0.02 * j);
                pose.head.x -= 0.10;
                if idle {
                    hop = (t * 7.0 + id).sin().abs() * 0.24 * speed.min(1.0) * zip;
                }
            } else if mood == Some(Mood::Scared) {
                let j = (t * 31.0 + id).sin() * 0.006;
                pose.hands = [Vec3::new(-0.062 + j, 0.445, 0.060), Vec3::new(0.062 + j, 0.445, 0.060)];
                pose.lean.x -= 0.10;
                pose.head = Vec3::new(0.10, j * 30.0, 0.0);
            }
            wv.joy = (wv.joy - live).max(0.0);
        }
        if !working && !gliding && !matches!(w.state, State::Climbing | State::Rope | State::Boost) {
            pass_head(&mut pose.hands);
        }
        if stoop > 0.01 && !matches!(w.state, State::Climbing | State::Rope) {
            let low = pose.hip.y - 0.095 * stoop;
            let extra = 1.02 * stoop;
            pose.hip.y = low;
            pose.hip.z -= 0.045 * stoop;
            pose.lean.x = pose.lean.x * (1.0 - stoop * 0.6) + extra;
            pose.head.x -= extra * 0.72;
            for h in pose.hands.iter_mut() {
                h.y -= 0.15 * stoop;
                h.z += 0.075 * stoop;
            }
            pose.tool.y -= 0.15 * stoop;
            pose.tool.z += 0.075 * stoop;
        }
        wv.beat = p;

        // Springs: knees after a landing, canopy, hair.
        let vel = if live > 1e-5 { (pos - wv.last) / live } else { wv.vel };
        if wv.vel.y < -3.0 && vel.y > -1.0 && born >= 1.0 && w.state == State::Walking {
            let hit = (-wv.vel.y / 7.0).min(1.0);
            wv.give_v -= hit * 1.5;
            wv.joy = wv.joy.max(0.8);
            fx.write(Fx::Land(pos + Vec3::Z * 0.15, if w.glider { hit * 0.4 } else { hit }));
        }
        let acc = ((vel - wv.vel) / live.max(1e-4)).clamp_length_max(90.0);
        wv.vel = vel;
        wv.last = pos;
        if live > 0.0 {
            // Small fixed steps keep the springs identical at 60, 120 or 240 frames per second.
            let mut left = live;
            while left > 1e-6 {
                let h = left.min(1.0 / 240.0);
                left -= h;
                wv.give_v += (-wv.give * 420.0 - wv.give_v * 21.0) * h;
                wv.give += wv.give_v * h;
                let goal = gliding as u8 as f32;
                let (k, c) = if gliding { (120.0, 9.0) } else { (300.0, 30.0) };
                wv.chute_v += ((goal - wv.chute) * k - wv.chute_v * c) * h;
                wv.chute += wv.chute_v * h;
                let fwd = acc.x * dir;
                let drive = Vec2::new(-fwd * 0.9 + (acc.y * 0.35) + (wv.phase * TAU * 2.0).cos() * striding as u8 as f32 * 26.0, acc.z * 0.5);
                let (hx, hv) = (wv.hair, wv.hair_v);
                wv.hair_v += (drive - hx * 330.0 - hv * 9.0) * h;
                wv.hair += wv.hair_v * h;
                wv.hair = wv.hair.clamp(Vec2::splat(-0.42), Vec2::splat(0.42));
            }
        }
        if gliding && w.fall == 2 && p < 0.35 && wv.chute < 0.03 && speed > 0.0 {
            wv.chute = 0.04;
            fx.write(Fx::ChuteOpen(pos + Vec3::Y * 2.6));
        }

        let k = 1.0 - (-dt * stiff.min(22.0)).exp();
        let kl = 1.0 - (-dt * stiff * 1.6).exp();
        wv.pose.toward(&pose, k, kl);
        let ps = wv.pose;

        let mut dy = target_yaw - wv.yaw;
        dy = (dy + PI).rem_euclid(TAU) - PI;
        // Turn through the camera side, so faces stay visible.
        if dy.abs() > 2.6 && wv.yaw.abs() < 2.0 {
            dy = -wv.yaw.signum() * dy.abs();
        }
        wv.yaw += dy * (1.0 - (-dt * 11.0).exp());
        let swing = if gliding { (t * 1.7 + id * 1.3).sin() * 0.13 * wv.chute.clamp(0.0, 1.0) } else { 0.0 };
        let tumble = if doomed_fall { (t * 6.0 + id).sin() * 0.5 } else { 0.0 };
        tf.translation = pos + Vec3::Y * hop;
        tf.rotation = Quat::from_rotation_z(-swing * 0.8 + tumble) * Quat::from_rotation_y(wv.yaw + spin);
        tf.scale = scale * SCALE;
        vpos.0.insert(wv.id as usize, pos);

        // Solve the skeleton.
        let hip = ps.hip + Vec3::Y * wv.give.clamp(-0.09, 0.03);
        let lean = Quat::from_euler(EulerRot::YXZ, ps.lean.y, ps.lean.x - wv.give.min(0.0) * 3.0, ps.lean.z);
        let (arm, leg) = limbs(&ps, hip, lean);
        wv.blink -= live;
        if wv.blink < -0.13 {
            wv.blink = 1.6 + ((id * 7.7 + t).sin() * 0.5 + 0.5) * 3.2;
        }
        let shut = if wv.blink < 0.0 { ((-wv.blink / 0.13) * PI).sin() } else { 0.0 };
        let wide = match look {
            Look::Gasp => 1.22,
            Look::Sad => 0.92,
            Look::Glad => 1.0,
        };
        let open = wv.chute.clamp(0.0, 1.35);
        let show = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
        let ghost = game.ghosts.contains(&wv.id);
        let turned = std::mem::replace(&mut wv.ghost, ghost) != ghost;
        let mut stack: Vec<Entity> = kids.iter().collect();
        while let Some(c) = stack.pop() {
            if let Ok(ch) = children.get(c) {
                stack.extend(ch.iter());
            }
            if turned {
                // Read by detail.wgsl. Bevy does not watch tags, so the mesh is marked instead.
                commands.entity(c).insert(MeshTag(ghost as u32)).entry::<Mesh3d>().and_modify(|mut m| m.set_changed());
            }
            if let Ok((face, mut mesh)) = faces.get_mut(c) {
                let want = &face.0[look as usize];
                if mesh.0 != *want {
                    mesh.0 = want.clone();
                }
            }
            let Ok((part, mut pt, mut pv)) = parts.get_mut(c) else { continue };
            match part.0 {
                PartKind::Hips => pt.translation = hip,
                PartKind::Body => pt.rotation = lean,
                PartKind::Head => pt.rotation = Quat::from_euler(EulerRot::YXZ, ps.head.y, ps.head.x, ps.head.z),
                PartKind::Hair => {
                    pt.rotation = Quat::from_euler(EulerRot::XYZ, wv.hair.x, 0.0, wv.hair.y);
                    // Under a hard hat buns and quiffs are pressed flat.
                    let tall = if working { 0.74 } else { 1.0 - 0.25 * stoop + wv.hair_v.x.clamp(-6.0, 6.0) * 0.006 };
                    pt.scale = Vec3::new(1.0, tall, 1.0);
                }
                PartKind::Hat => {
                    // Hats sway a little with the hair and make way for the hard hat.
                    *pv = show(!working);
                    let q = Quat::from_euler(EulerRot::XYZ, wv.hair.x * 0.3, 0.0, wv.hair.y * 0.3);
                    let brow = Vec3::new(0.0, 0.33 - 0.205, -0.008);
                    pt.rotation = q;
                    pt.translation = brow - q * (brow + Vec3::new(0.0, 0.205, -0.004));
                }
                PartKind::Skirt => (pt.rotation, pt.scale) = drape(&ps, hip, &leg, wv.hair.x),
                PartKind::Eyes => squint(&mut pt, wide, shut),
                PartKind::Arm(i) => pt.rotation = arm[i].0,
                PartKind::Fore(i) => pt.rotation = arm[i].1,
                PartKind::Leg(i) => pt.rotation = leg[i].0,
                PartKind::Shin(i) => pt.rotation = leg[i].1,
                PartKind::Foot(i) => {
                    pt.rotation = (leg[i].0 * leg[i].1).inverse() * Quat::from_rotation_x(ps.toe[i]);
                }
                PartKind::Pack => *pv = show(w.glider),
                PartKind::Rope => *pv = show(w.climber && !w.glider),
                PartKind::Dynamite => *pv = show(w.burst.is_some()),
                PartKind::Helmet => *pv = show(working),
                PartKind::Axe => *pv = show(w.state == State::Climbing && w.climber),
                PartKind::Blanket => {
                    *pv = show(w.state == State::Catch);
                    pt.translation = (ps.hands[0] + ps.hands[1]) * 0.5;
                    pt.rotation = Quat::from_rotation_z((ps.hands[1].y - ps.hands[0].y) * 2.5);
                }
                PartKind::Pickaxe => {
                    *pv = show(w.state == State::Tunnel);
                    pt.translation = ps.tool;
                    pt.rotation = Quat::from_rotation_x(ps.tool_rot);
                }
                PartKind::Drill => {
                    *pv = show(w.state == State::Drill);
                    pt.translation = ps.tool;
                }
                PartKind::Hammer => {
                    *pv = show(matches!(w.state, State::Stairs | State::Bridge));
                    pt.translation = ps.tool;
                    pt.rotation = Quat::from_rotation_x(ps.tool_rot);
                }
                PartKind::Plank => {
                    *pv = show(matches!(w.state, State::Stairs | State::Bridge) && w.count < BUILD_STEPS);
                    pt.translation = ps.hands[0] + Vec3::new(-0.035, -0.02, 0.0);
                    pt.rotation = Quat::from_rotation_y(FRAC_PI_2) * Quat::from_rotation_x(0.2);
                }
                PartKind::Canopy | PartKind::Lines => {
                    *pv = show(open > 0.03);
                    let wave = (t * 5.0 + id).sin() * 0.018 * open;
                    let r = 0.44 * open.powf(1.3);
                    if part.0 == PartKind::Canopy {
                        pt.translation = Vec3::new(0.0, 0.52 + 0.42 * open.min(1.1), 0.0);
                        pt.scale = Vec3::new(r * (1.0 + wave), 0.42 * (1.35 - 0.35 * open) * open.sqrt() * (1.0 - wave * 1.5), r * (1.0 - wave));
                    } else {
                        // The lines run from the straps (y = 0) to the skirt (y = 1).
                        pt.translation = Vec3::new(0.0, 0.40, 0.0);
                        pt.scale = Vec3::new(r * (1.0 + wave), 0.12 + 0.42 * open.min(1.1), r * (1.0 - wave));
                    }
                }
            }
        }
    }
    if let Ok((mut rt, mut rv)) = ring.single_mut() {
        if let Some(pos) = game.hovered.filter(|_| !game.demo).and_then(|i| vpos.0.get(&i)) {
            rt.translation = *pos + Vec3::Y * 0.05;
            rt.rotation = Quat::from_rotation_y(t * 1.6);
            rt.scale = Vec3::new(0.62, 0.35, 0.62) * (1.0 + 0.05 * (t * 6.0).sin());
            *rv = Visibility::Visible;
        } else {
            *rv = Visibility::Hidden;
        }
    }
}

#[allow(clippy::type_complexity)]
pub fn animate_doomed(
    mut commands: Commands,
    time: Res<Time>,
    game: Res<Game>,
    mut q: Query<(Entity, &mut Doomed, &mut Transform, &Children), Without<Part>>,
    mut parts: Query<(&Part, &mut Transform), Without<Doomed>>,
    children: Query<&Children>,
    mut fx: EventWriter<Fx>,
) {
    let dt = time.delta_secs().min(0.05) * if game.fast { 1.5 } else { 1.0 };
    let lava = game.land() == 2;
    for (e, mut d, mut tf, kids) in q.iter_mut() {
        if d.t == 0.0 {
            d.base = tf.translation;
        }
        d.t += dt;
        let t = d.t;
        let s = SCALE;
        let base = d.base;
        let arms: (Quat, Quat);
        let mut legs = (Quat::IDENTITY, Quat::IDENTITY);
        let flail = |f: f32, amp: f32| {
            (Quat::from_rotation_z(-2.5 + (t * f).sin() * amp), Quat::from_rotation_z(2.5 - (t * f + 1.3).sin() * amp))
        };
        let kick = |f: f32| (Quat::from_rotation_x((t * f).sin() * 0.9), Quat::from_rotation_x(-(t * f).sin() * 0.9));
        let end = match d.kind {
            Death::Splat => {
                // Pancake, wobble, then peel off and flutter away like paper.
                arms = (Quat::from_rotation_z(-1.5), Quat::from_rotation_z(1.5));
                if t < 1.1 {
                    let k = (t / 0.06).min(1.0);
                    let w = (t * 30.0).sin() * (-3.2 * t).exp();
                    tf.scale = Vec3::new(1.0 + k * (0.7 + 0.35 * w), 1.0 - k * (0.86 - 0.10 * w), 1.0 + k * (0.7 + 0.35 * w)) * s;
                    tf.translation = base;
                    legs = (Quat::from_rotation_z(-0.7), Quat::from_rotation_z(0.7));
                } else {
                    let u = t - 1.1;
                    tf.translation = base + Vec3::new((u * 4.0).sin() * 0.5, u * 1.5, 0.3 + u * 0.4);
                    tf.rotation = Quat::from_rotation_x(-1.2 + (u * 5.0).cos() * 0.3) * Quat::from_rotation_z((u * 6.0).sin() * 0.6);
                    tf.scale = Vec3::new(1.7, 0.14, 1.7) * s * (1.0 - u / 1.1).max(0.0);
                }
                2.2
            }
            Death::Hazard => {
                // Shocked hop, frantic flailing, then a slow sink with one last wave.
                let hop = if lava { (t * 13.0).sin().abs() * 0.55 * (1.0 - t / 0.9).max(0.0) } else { (t / 0.35 * PI).sin().max(0.0) * 0.6 * (t < 0.35) as u8 as f32 };
                let bob = (t * 5.0).sin() * 0.08;
                let sink = (t - 0.5).max(0.0) * 1.15;
                tf.translation = base + Vec3::new((t * 8.0).sin() * 0.06, hop - sink + bob, 0.0);
                tf.rotation = Quat::from_rotation_y(if lava { t * 8.0 } else { (t * 5.0).sin() * 0.6 });
                arms = flail(24.0, 0.7);
                legs = kick(28.0);
                tf.scale = Vec3::splat(s);
                2.3
            }
            Death::Fell => {
                // Cartwheel off into the void.
                d.vel.y -= 16.0 * dt;
                let v = d.vel.y - 14.0;
                tf.translation += Vec3::new(0.0, v * dt, 0.0);
                tf.rotation = Quat::from_rotation_z(t * 7.0) * Quat::from_rotation_y(t * 3.0);
                arms = flail(28.0, 0.8);
                legs = kick(24.0);
                1.6
            }
            Death::Burst => {
                // Thrown by the blast: ballistic, tumbling, bouncing off the ground.
                d.vel.y -= 17.0 * dt;
                let v = d.vel;
                let next = tf.translation + v * dt;
                let (cx, cy) = (next.x.floor() as i32, next.y.floor() as i32);
                let inside = next.z.abs() < HALF && cx >= 0 && cx < game.sim.w && cy >= 0 && cy < game.sim.h && game.sim.solid(cx, cy);
                if inside && v.y < 0.0 {
                    d.vel = Vec3::new(v.x * 0.6, -v.y * 0.45, v.z * 0.8 + 0.6);
                    if !d.hit {
                        fx.write(Fx::Land(next, 1.0));
                    }
                    d.hit = true;
                } else {
                    tf.translation = next;
                }
                let spin = if d.hit { 0.5 } else { 1.0 };
                tf.rotation = Quat::from_scaled_axis(Vec3::new(5.0, 2.0, -6.5) * spin * dt) * tf.rotation;
                tf.scale = Vec3::splat(s * (1.0 - ((t - 2.0) / 0.4).max(0.0)));
                arms = flail(26.0, 0.9);
                legs = kick(23.0);
                2.4
            }
        };
        if t > end {
            commands.entity(e).despawn();
            continue;
        }
        let mut stack: Vec<Entity> = kids.iter().collect();
        while let Some(c) = stack.pop() {
            if let Ok(ch) = children.get(c) {
                stack.extend(ch.iter());
            }
            let Ok((part, mut pt)) = parts.get_mut(c) else { continue };
            match part.0 {
                PartKind::Arm(0) => pt.rotation = arms.0,
                PartKind::Arm(_) => pt.rotation = arms.1,
                PartKind::Fore(_) => pt.rotation = Quat::from_rotation_x(-0.3),
                PartKind::Leg(0) => pt.rotation = legs.0,
                PartKind::Leg(_) => pt.rotation = legs.1,
                PartKind::Shin(_) => pt.rotation = Quat::from_rotation_x(0.5),
                PartKind::Eyes => pt.scale.y = 1.0,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_hops_are_rare_small_and_not_in_step() {
        // Half an hour of twenty figures, sampled sixty times a second.
        let mut hops = [0; 20];
        for (id, n) in hops.iter_mut().enumerate() {
            let mut was = 0.0;
            for f in 0..108_000 {
                let (dip, air) = little_hop(id as f32, f as f32 / 60.0).unwrap_or((0.0, 0.0));
                assert!((0.0..=1.0).contains(&dip) && (0.0..=1.0).contains(&air));
                assert!((air - was).abs() < 0.2, "a hop starts and ends on the ground");
                *n += (air > 0.0 && was == 0.0) as i32;
                was = air;
            }
        }
        let all: i32 = hops.iter().sum();
        assert!((400..800).contains(&all), "about one a minute each: {hops:?}");
        assert!(hops.iter().all(|n| (12..55).contains(n)), "nobody hops all the time or never: {hops:?}");
    }
}
