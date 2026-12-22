//! Winding time back, like flipping through the pages of a comic.

use crate::audio::{PlaySfx, Sfx};
use crate::figure::Doomed;
use crate::fx::{Debris, Flash, Particles};
use crate::game::{Game, Play, VisMap};
use crate::ui::{Overlay, Screen, UiFont, UiState};
use bevy::prelude::*;
use std::collections::VecDeque;
use zemmings_core::{Cell, Sim};

pub struct RewindPlugin;

impl Plugin for RewindPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tape>()
            .add_systems(Startup, setup)
            .add_systems(Update, ((wind_back, record).chain().before(Play), show_pages));
    }
}

/// Ticks between two pages.
const PAGE: u32 = 2;
/// About five minutes.
const PAGES: usize = 3000;

#[derive(Resource, Default)]
pub struct Tape {
    pages: VecDeque<Sim>,
    /// Seconds of play to run back by itself, after a failed level.
    pub auto: f32,
    pub active: bool,
    held: f32,
    owed: f32,
}

/// Rewinds for as long as it is held down.
#[derive(Component)]
pub struct RewindButton;

fn record(mut tape: ResMut<Tape>, game: Res<Game>) {
    let sim = &game.sim;
    if tape.active || game.demo {
        return;
    }
    // A fresh level starts a fresh tape.
    let stale = tape.pages.back().is_some_and(|p| p.tick > sim.tick || p.level.name != sim.level.name);
    if stale {
        tape.pages.clear();
    }
    let ink = tape.pages.back().is_some_and(|p| p.strokes.len() != sim.strokes.len());
    if ink || tape.pages.back().is_none_or(|p| sim.tick >= p.tick + PAGE) {
        if tape.pages.len() >= PAGES {
            tape.pages.pop_front();
        }
        let mut page = sim.clone();
        page.events.clear();
        tape.pages.push_back(page);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn wind_back(
    mut commands: Commands,
    mut tape: ResMut<Tape>,
    mut game: ResMut<Game>,
    ui: Res<UiState>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<&Interaction, With<RewindButton>>,
    mut vis: ResMut<VisMap>,
    doomed: Query<Entity, With<Doomed>>,
    flying: Query<Entity, Or<(With<Debris>, With<Flash>)>>,
    mut particles: ResMut<Particles>,
    mut sfx: EventWriter<PlaySfx>,
) {
    let can = !game.demo && ui.screen == Screen::Play && ui.overlay == Overlay::None;
    let held = keys.any_pressed([KeyCode::Backspace, KeyCode::KeyZ]) || buttons.iter().any(|i| *i == Interaction::Pressed);
    let was = tape.active;
    tape.active = can && (held || tape.auto > 0.0) && tape.pages.len() > 1;
    game.winding = tape.active;
    if !tape.active {
        tape.held = 0.0;
        tape.auto = 0.0;
        game.ghosts.clear();
        if was {
            // Hands the moment back to the player, who may want to think first.
            game.acc = 0.0;
        }
        return;
    }
    game.rewound = true;
    if !was {
        // Smoke and rubble do not run backwards: they are wiped off the page.
        particles.clear();
        for e in flying.iter() {
            commands.entity(e).despawn();
        }
    }
    let dt = time.delta_secs().min(0.05);
    tape.held += dt;
    // Two seconds a second at first, up to eight.
    let speed = (2.0 + tape.held * 1.5).min(8.0);
    tape.owed += dt * speed * zemmings_core::TPS / PAGE as f32;
    if tape.auto > 0.0 {
        tape.auto -= dt * speed;
        if tape.auto <= 0.0 {
            game.paused = true;
        }
    }
    let n = (tape.owed as usize).min(tape.pages.len() - 1);
    if n == 0 {
        return;
    }
    tape.owed = tape.owed.fract();
    for _ in 0..n {
        tape.pages.pop_back();
    }
    let Some(page) = tape.pages.back().cloned() else { return };
    let old = std::mem::replace(&mut game.sim, page);
    let g = &mut *game;
    g.ghosts.extend(old.walkers.iter().zip(&g.sim.walkers).filter(|(was, now)| was.death.is_some() && now.active()).map(|(_, now)| now.id));
    g.acc = 0.0;
    g.recorded = false;
    g.hovered = None;
    g.liquid_dirty = true;
    g.works_dirty = true;
    for y in 0..old.h {
        for x in 0..old.w {
            if old.get(x, y) == g.sim.get(x, y) {
                continue;
            }
            if g.ground.concerns(&g.sim, x, y) {
                g.ground.change(&g.sim, x, y, 0.12);
            }
            if g.sim.get(x, y) == Cell::Brick {
                g.built.push((x, y));
            }
        }
    }
    // Send-offs are cut short; whoever was lost is back.
    for e in doomed.iter() {
        commands.entity(e).despawn();
    }
    let born = g.sim.walkers.len() as u32;
    vis.0.retain(|id, e| {
        let keep = *id < born;
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    sfx.write(PlaySfx(Sfx::Page));
}

#[derive(Component)]
struct Pages;

#[derive(Component)]
struct Edge(f32);

fn setup(mut commands: Commands) {
    commands
        .spawn((
            Pages,
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), overflow: Overflow::clip(), ..default() },
            BackgroundColor(Color::srgba(0.98, 0.93, 0.80, 0.16)),
            Visibility::Hidden,
            GlobalZIndex(0),
        ))
        .with_children(|p| {
            // The edges of the pages flying past.
            for i in 0..4 {
                p.spawn((
                    Edge(i as f32 / 4.0),
                    Node { position_type: PositionType::Absolute, top: Val::Percent(-10.0), width: Val::Px(26.0 + 20.0 * (i % 2) as f32), height: Val::Percent(120.0), border: UiRect::left(Val::Px(4.0)), ..default() },
                    BackgroundColor(Color::srgba(0.99, 0.96, 0.88, 0.55)),
                    BorderColor(Color::srgb(0.03, 0.02, 0.06)),
                    Transform::from_rotation(Quat::from_rotation_z(0.10)),
                ));
            }
        });
}

fn show_pages(
    mut commands: Commands,
    tape: Res<Tape>,
    time: Res<Time>,
    font: Option<Res<UiFont>>,
    mut root: Query<(Entity, &mut Visibility), With<Pages>>,
    mut edges: Query<(&Edge, &mut Node)>,
    mut labelled: Local<bool>,
) {
    let Ok((e, mut v)) = root.single_mut() else { return };
    if let (false, Some(f)) = (*labelled, font) {
        *labelled = true;
        commands.entity(e).with_children(|p| {
            p.spawn((
                Text::new("Turning back the pages"),
                TextFont { font: f.0.clone(), font_size: 34.0, ..default() },
                TextColor(Color::srgb(0.03, 0.02, 0.06)),
                Node { position_type: PositionType::Absolute, top: Val::Percent(16.0), width: Val::Percent(100.0), justify_self: JustifySelf::Center, ..default() },
                TextLayout::new_with_justify(JustifyText::Center),
            ));
        });
    }
    v.set_if_neq(if tape.active { Visibility::Visible } else { Visibility::Hidden });
    if tape.active {
        for (edge, mut n) in edges.iter_mut() {
            n.left = Val::Percent((time.elapsed_secs() * 0.9 + edge.0).fract() * 120.0 - 10.0);
        }
    }
}
