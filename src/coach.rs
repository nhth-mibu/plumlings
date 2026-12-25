//! The picture hint of the very hard levels: the way home as a dotted line, and a numbered picture
//! wherever something has to be done. It comes from playing the level's own solution.

use crate::crew::Eye;
use crate::game::{CamRig, Game, Keep, Kit, LevelEntity, MainCam, Play, RenderView};
use crate::icons::{Icon, Icons};
use crate::pen::tube;
use crate::terrain::MeshBuf;
use crate::ui::{skill_color, Overlay, Screen, UiFont, UiState};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::view::NoFrustumCulling;
use bevy::window::PrimaryWindow;
use plumlings_core::{plan, Mark, Plan, Sim, Skill, Todo};

pub struct CoachPlugin;

impl Plugin for CoachPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (coach, place_pins).chain().after(Play));
    }
}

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

fn look(todo: &Todo) -> (Icon, Color) {
    match todo {
        Todo::Give(s) => (Icon::skill(s.index()), skill_color(s.index())),
        Todo::Draw(_) => (Icon::Pen, Color::srgb(0.20, 0.18, 0.62)),
        Todo::Tap => (Icon::Tap, Color::srgb(0.78, 0.50, 0.08)),
        Todo::Rate(_) => (Icon::Fast, Color::srgb(0.35, 0.38, 0.46)),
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
        (LevelEntity, Keep),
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
                p.spawn((icons.image(icon, Color::WHITE), Node { width: Val::Px(29.0), height: Val::Px(29.0), ..default() }));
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
