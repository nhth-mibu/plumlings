//! The picture hint of the very hard levels: the way home as a dotted line, and a numbered picture
//! wherever something has to be done. It comes from playing the level's own solution.

use crate::crew::Eye;
use crate::game::{CamRig, Game, Kit, LevelEntity, MainCam, Play, RenderView};
use crate::pen::tube;
use crate::terrain::MeshBuf;
use crate::ui::{skill_color, Overlay, Screen, UiFont, UiState};
use bevy::asset::RenderAssetUsages;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::NoFrustumCulling;
use bevy::window::PrimaryWindow;
use zemmings_core::{plan, Mark, Plan, SKILLS, Sim, Skill, Todo};

pub struct CoachPlugin;

impl Plugin for CoachPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, draw_icons).add_systems(Update, (coach, place_pins).chain().after(Play));
    }
}

/// One picture for each skill, then the pen, a tap and the release rate.
#[derive(Resource)]
struct Icons(Vec<Handle<Image>>);

/// The dotted way through the level.
#[derive(Component)]
struct Trail;

/// The picture for some moves, all made at the same spot.
#[derive(Component)]
struct Pin {
    /// Where it points.
    at: Vec3,
    /// Its place among the pins.
    order: usize,
    todo: Todo,
    /// How many moves of this kind come before it.
    nth: u32,
    /// Where the vents are in their beat when the moment is right.
    beat: Option<u32>,
}

/// The line from a pin down to its spot.
#[derive(Component)]
struct Stem(usize);

const PIN: f32 = 46.0;
const INK: Color = Color::srgb(0.05, 0.03, 0.09);
const GOLD: Color = Color::srgb(1.0, 0.82, 0.20);
const PAPER: Color = Color::srgb(0.99, 0.95, 0.84);

/// Line drawings on a 24 x 24 grid: (x0, y0, x1, y1), y down.
#[rustfmt::skip]
const DRAWINGS: [&[[f32; 4]]; 13] = [
    // Climb: a wall, and an arrow up along it.
    &[[18.0, 4.0, 18.0, 20.0], [21.0, 4.0, 21.0, 20.0], [10.0, 20.0, 10.0, 5.0], [10.0, 5.0, 5.5, 10.0], [10.0, 5.0, 14.5, 10.0]],
    // Glide: a parachute.
    &[[3.0, 11.0, 6.0, 6.0], [6.0, 6.0, 12.0, 4.0], [12.0, 4.0, 18.0, 6.0], [18.0, 6.0, 21.0, 11.0], [3.0, 11.0, 21.0, 11.0], [3.0, 11.0, 12.0, 20.0], [21.0, 11.0, 12.0, 20.0]],
    // Burst: a star.
    &[[12.0, 3.0, 12.0, 21.0], [3.0, 12.0, 21.0, 12.0], [5.5, 5.5, 18.5, 18.5], [18.5, 5.5, 5.5, 18.5]],
    // Block: somebody with both arms out.
    &[[12.0, 4.0, 12.0, 5.5], [12.0, 9.0, 12.0, 15.0], [3.0, 10.0, 21.0, 10.0], [3.0, 7.0, 3.0, 13.0], [21.0, 7.0, 21.0, 13.0], [12.0, 15.0, 8.0, 21.0], [12.0, 15.0, 16.0, 21.0]],
    // Stairs.
    &[[3.0, 20.0, 8.0, 20.0], [8.0, 20.0, 8.0, 15.0], [8.0, 15.0, 13.0, 15.0], [13.0, 15.0, 13.0, 10.0], [13.0, 10.0, 18.0, 10.0], [18.0, 10.0, 18.0, 5.0], [18.0, 5.0, 21.5, 5.0]],
    // Bridge: a deck from bank to bank.
    &[[2.5, 10.0, 21.5, 10.0], [2.5, 10.0, 2.5, 20.0], [21.5, 10.0, 21.5, 20.0], [7.5, 10.0, 7.5, 13.0], [12.0, 10.0, 12.0, 13.0], [16.5, 10.0, 16.5, 13.0]],
    // Tunnel: an arrow through a hole.
    &[[3.0, 5.0, 21.0, 5.0], [3.0, 19.0, 21.0, 19.0], [3.0, 12.0, 20.0, 12.0], [20.0, 12.0, 15.5, 8.5], [20.0, 12.0, 15.5, 15.5]],
    // Drill: an arrow down a shaft.
    &[[5.0, 3.0, 5.0, 21.0], [19.0, 3.0, 19.0, 21.0], [12.0, 3.0, 12.0, 20.0], [12.0, 20.0, 8.5, 15.5], [12.0, 20.0, 15.5, 15.5]],
    // Boost: a wall, and somebody with raised arms under an arrow.
    &[[20.0, 3.0, 20.0, 21.0], [11.0, 12.5, 11.0, 13.5], [11.0, 16.0, 11.0, 21.0], [5.5, 13.0, 11.0, 17.0], [16.5, 13.0, 11.0, 17.0], [11.0, 9.0, 11.0, 3.0], [11.0, 3.0, 8.0, 6.0], [11.0, 3.0, 14.0, 6.0]],
    // Catch: a blanket, and an arrow down into it.
    &[[3.0, 13.0, 7.0, 17.5], [7.0, 17.5, 17.0, 17.5], [17.0, 17.5, 21.0, 13.0], [3.0, 13.0, 3.0, 21.0], [21.0, 13.0, 21.0, 21.0], [12.0, 3.0, 12.0, 12.5], [12.0, 12.5, 8.5, 9.0], [12.0, 12.5, 15.5, 9.0]],
    // Pen.
    &[[4.0, 20.0, 6.0, 14.0], [6.0, 14.0, 16.0, 4.0], [16.0, 4.0, 20.0, 8.0], [20.0, 8.0, 10.0, 18.0], [10.0, 18.0, 4.0, 20.0]],
    // Tap: a target.
    &[[12.0, 12.0, 12.0, 12.5], [7.0, 5.0, 17.0, 5.0], [17.0, 5.0, 20.0, 12.0], [20.0, 12.0, 17.0, 19.0], [17.0, 19.0, 7.0, 19.0], [7.0, 19.0, 4.0, 12.0], [4.0, 12.0, 7.0, 5.0]],
    // Release rate: two arrows, fast forward.
    &[[4.0, 5.0, 11.0, 12.0], [11.0, 12.0, 4.0, 19.0], [13.0, 5.0, 20.0, 12.0], [20.0, 12.0, 13.0, 19.0]],
];

fn draw_icons(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    const N: u32 = 72;
    let icons = DRAWINGS.map(|lines| {
        let mut px = Vec::with_capacity((N * N * 4) as usize);
        for i in 0..N * N {
            let p = Vec2::new((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) * 24.0 / N as f32;
            let far = lines.iter().map(|l| {
                let (a, b) = (Vec2::new(l[0], l[1]), Vec2::new(l[2], l[3]));
                let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-4)).clamp(0.0, 1.0);
                p.distance(a + (b - a) * t)
            });
            let edge = (1.45 - far.fold(f32::MAX, f32::min)) * N as f32 / 24.0 + 0.5;
            px.extend([255, 255, 255, (edge.clamp(0.0, 1.0) * 255.0) as u8]);
        }
        let size = Extent3d { width: N, height: N, depth_or_array_layers: 1 };
        images.add(Image::new(size, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD))
    });
    commands.insert_resource(Icons(icons.into()));
}

fn look(todo: &Todo) -> (usize, Color) {
    match todo {
        Todo::Give(s) => (s.index(), skill_color(s.index())),
        Todo::Draw(_) => (SKILLS, Color::srgb(0.20, 0.18, 0.62)),
        Todo::Tap => (SKILLS + 1, Color::srgb(0.78, 0.50, 0.08)),
        Todo::Rate(_) => (SKILLS + 2, Color::srgb(0.35, 0.38, 0.46)),
    }
}

/// Whether the player has made this move, going by what is used up. Rewinding takes it back.
fn made(sim: &Sim, todo: &Todo, nth: u32) -> bool {
    match todo {
        Todo::Give(s) => sim.level.skills[s.index()] - sim.skills[s.index()] > nth,
        Todo::Draw(_) => sim.strokes.len() as u32 > nth,
        Todo::Tap => false,
        Todo::Rate(r) => sim.rate as i32 >= *r,
    }
}

/// The dotted way home, the bricks to lay and the lines to draw.
fn trail(plan: &Plan) -> MeshBuf {
    const DOT: [f32; 4] = [1.0, 0.62, 0.08, 1.0];
    let mut b = MeshBuf::default();
    let at = |c: &(i32, i32)| Vec3::new(c.0 as f32 + 0.5, c.1 as f32 + 0.55, 1.6);
    for (i, p) in plan.route.windows(3).enumerate() {
        let (a, z) = (at(&p[0]), at(&p[2]));
        if i % 9 == 0 {
            // Now and then an arrowhead, so the direction is clear.
            let d = (z - a).normalize_or(Vec3::X);
            let side = Vec3::new(-d.y, d.x, 0.0) * 0.42;
            let tip = at(&p[1]) + d * 0.5;
            for s in [side, -side] {
                tube(&mut b, &[tip - d * 0.62 + s, tip], |_| Vec2::splat(0.16), DOT);
            }
        } else if i % 3 == 0 {
            tube(&mut b, &[at(&p[0]), at(&p[1])], |_| Vec2::splat(0.15), DOT);
        }
    }
    for &(x, y) in &plan.built {
        let (x, y, z, m) = (x as f32, y as f32, 1.5, 0.08);
        let c = [Vec3::new(x + m, y + m, z), Vec3::new(x + 1.0 - m, y + m, z), Vec3::new(x + 1.0 - m, y + 1.0 - m, z), Vec3::new(x + m, y + 1.0 - m, z)];
        for i in 0..4 {
            tube(&mut b, &[c[i], c[(i + 1) % 4]], |_| Vec2::splat(0.045), [0.95, 0.90, 0.75, 1.0]);
        }
    }
    for m in &plan.marks {
        if let Todo::Draw(p) = &m.todo {
            let line: Vec<Vec3> = p.iter().map(|p| Vec3::new(p.0, p.1 + 0.4, 1.6)).collect();
            tube(&mut b, &line, |_| Vec2::splat(0.16), [0.25, 0.22, 0.85, 1.0]);
        }
    }
    b
}

/// Pins for the moves; the same move at the same spot needs only one.
fn pins(marks: &[Mark]) -> Vec<Pin> {
    let mut out: Vec<Pin> = Vec::new();
    for m in marks {
        let at = Vec3::new(m.at.0, m.at.1 + 0.6, 1.0);
        let same = |t: &Todo| std::mem::discriminant(t) == std::mem::discriminant(&m.todo) && look(t).0 == look(&m.todo).0;
        if m.todo == Todo::Tap && out.iter().any(|p| p.todo == Todo::Tap && p.at == at) {
            continue;
        }
        let nth = out.iter().filter(|p| same(&p.todo)).count() as u32;
        out.push(Pin { at, order: out.len(), todo: m.todo.clone(), nth, beat: m.beat.filter(|_| m.todo == Todo::Give(Skill::Burst)) });
    }
    out
}

/// Puts the hint up and takes it down. The game waits while the player looks.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn coach(
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut rig: ResMut<CamRig>,
    ui: Res<UiState>,
    kit: Option<Res<Kit>>,
    icons: Res<Icons>,
    font: Option<Res<UiFont>>,
    mut meshes: ResMut<Assets<Mesh>>,
    trails: Query<Entity, With<Trail>>,
    old: Query<Entity, Or<(With<Pin>, With<Stem>)>>,
) {
    let on = game.coached && !game.demo && ui.screen == Screen::Play;
    if !on {
        for e in trails.iter().chain(old.iter()) {
            commands.entity(e).despawn();
        }
        if !trails.is_empty() {
            game.paused = false;
        }
    }
    if !on || !game.paused {
        // Back to where the player was looking.
        if let Some((target, dist)) = rig.before.take() {
            (rig.goal_target, rig.goal_dist) = (target, dist);
        }
    }
    let (true, true, Some(kit), Some(font)) = (on, trails.is_empty(), kit, font) else { return };
    for e in old.iter() {
        commands.entity(e).despawn();
    }
    game.paused = true;
    rig.survey = true;
    let plan = plan(game.level());
    commands.spawn((
        LevelEntity,
        Trail,
        Mesh3d(meshes.add(trail(&plan).into_mesh())),
        MeshMaterial3d(kit.shell.clone()),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
    for pin in pins(&plan.marks) {
        let (icon, color) = look(&pin.todo);
        commands.spawn((
            Stem(pin.order),
            Node { position_type: PositionType::Absolute, width: Val::Px(3.0), ..default() },
            BackgroundColor(INK),
            Visibility::Hidden,
        ));
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(PIN),
                    height: Val::Px(PIN),
                    border: UiRect::all(Val::Px(3.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(color),
                BorderColor(INK),
                BorderRadius::MAX,
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((ImageNode::new(icons.0[icon].clone()), Node { width: Val::Px(29.0), height: Val::Px(29.0), ..default() }));
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(-11.0),
                        top: Val::Px(-11.0),
                        min_width: Val::Px(23.0),
                        height: Val::Px(23.0),
                        border: UiRect::all(Val::Px(2.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(PAPER),
                    BorderColor(INK),
                    BorderRadius::MAX,
                ))
                .with_children(|n| {
                    n.spawn((Text::new((pin.order + 1).to_string()), TextFont { font: font.0.clone(), font_size: 15.0, ..default() }, TextColor(INK)));
                });
            })
            .insert(pin);
    }
}

/// Keeps the pins over their spots, without covering each other. The next one to do throbs.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn place_pins(
    game: Res<Game>,
    ui: Res<UiState>,
    time: Res<Time>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (view, scale): (Res<RenderView>, Res<UiScale>),
    mut pins: Query<(&Pin, &mut Node, &mut Visibility, &mut BorderColor, &mut BackgroundColor, &mut Transform), Without<Stem>>,
    mut stems: Query<(&Stem, &mut Node, &mut Visibility), Without<Pin>>,
) {
    if pins.is_empty() {
        return;
    }
    let Some(eye) = Eye::new(&cam, &windows, &view, scale.0) else { return };
    let mut list: Vec<_> = pins.iter_mut().collect();
    list.sort_by_key(|p| p.0.order);
    let next = list.iter().find(|p| p.0.todo != Todo::Tap && !made(&game.sim, &p.0.todo, p.0.nth)).map(|p| p.0.order);
    let mut placed: Vec<Rect> = Vec::new();
    let mut lines = vec![None; list.len()];
    for (pin, node, vis, border, bg, tf) in &mut list {
        let done = made(&game.sim, &pin.todo, pin.nth);
        let spot = eye.see(pin.at).filter(|_| ui.overlay == Overlay::None);
        vis.set_if_neq(if spot.is_some() { Visibility::Visible } else { Visibility::Hidden });
        let Some(p) = spot else { continue };
        let mut r = Rect::from_center_size(p - Vec2::Y * (PIN * 0.5 + 34.0), Vec2::splat(PIN + 8.0));
        while let Some(o) = placed.iter().find(|o| !o.intersect(r).is_empty()) {
            let up = r.max.y - o.min.y + 1.0;
            r.min.y -= up;
            r.max.y -= up;
        }
        placed.push(r);
        lines[pin.order] = Some((p, r.max.y - 4.0, done));
        node.left = Val::Px(r.min.x + 4.0);
        node.top = Val::Px(r.min.y + 4.0);
        let now = next == Some(pin.order);
        // Letting a crowd go past the vents takes the right moment: then the pin swells and turns gold.
        let ripe = now && pin.beat.zip(game.sim.beat()).is_some_and(|(a, b)| a.abs_diff(b) <= 12);
        border.0 = if ripe { GOLD } else if now { PAPER } else { INK };
        bg.0.set_alpha(if done { 0.25 } else { 1.0 });
        tf.scale = Vec3::splat(if ripe { 1.7 } else if now { 1.08 + 0.10 * (time.elapsed_secs() * 5.0).sin() } else { 1.0 });
    }
    for (stem, mut node, mut vis) in stems.iter_mut() {
        let line = lines.get(stem.0).copied().flatten().filter(|l| !l.2);
        vis.set_if_neq(if line.is_some() { Visibility::Visible } else { Visibility::Hidden });
        let Some((p, top, _)) = line else { continue };
        node.left = Val::Px(p.x - 1.5);
        node.top = Val::Px(top);
        node.height = Val::Px((p.y - top).max(0.0));
    }
}
