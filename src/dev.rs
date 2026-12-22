//! Developer hooks, driven by environment variables (used for automated screenshots):
//! ZEMMINGS_AUTOPLAY=2-5  starts level 2-5 and plays its built-in solution.
//! ZEMMINGS_STEP=0.05  runs on a fixed clock and draws the 3D view only around each screenshot,
//!                      which keeps software-rendered checks quick and repeatable.
//! ZEMMINGS_CLOSE=9  keeps the camera that close to whoever is using a skill.
//! ZEMMINGS_STYLE=1  uses the inked look (with ZEMMINGS_AUTOPLAY).
//! ZEMMINGS_SHOT=a.png@4,b.png@9  saves screenshots at those times (seconds), then quits.

use crate::game::{CamRig, Game, LoadLevel, MainCam, Smooth};
use crate::ui::{Overlay, Screen, UiState};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::render::view::RenderLayers;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use std::time::Duration;
use zemmings_core::{State, Walker};

pub struct DevPlugin;

#[derive(Resource, Default)]
struct Shots(Vec<(String, f32)>);

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        let shots = std::env::var("ZEMMINGS_SHOT")
            .ok()
            .map(|v| {
                v.split(',')
                    .filter_map(|s| {
                        let (p, t) = s.split_once('@')?;
                        Some((p.to_string(), t.parse().ok()?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        app.insert_resource(Shots(shots))
            .add_systems(PostStartup, autoplay)
            .add_systems(Update, take_shots);
        if let Some(d) = std::env::var("ZEMMINGS_CLOSE").ok().and_then(|v| v.parse::<f32>().ok()) {
            app.add_systems(Update, move |game: Res<Game>, mut rig: ResMut<CamRig>| {
                let busy = |w: &&Walker| w.active() && w.state != State::Walking;
                let Some(w) = game.sim.walkers.iter().find(|w| w.burst.is_some()).or(game.sim.walkers.iter().find(busy)) else {
                    return;
                };
                rig.goal_target = Vec3::new(w.x as f32 + 0.5, w.y as f32 + 1.2, 0.0);
                rig.target = rig.goal_target;
                rig.goal_dist = d;
                rig.dist = d;
            });
        }
        if let Some(step) = std::env::var("ZEMMINGS_STEP").ok().and_then(|v| v.parse().ok()) {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(step)))
                .add_systems(Last, skip_drawing);
        }
    }
}

fn autoplay(mut game: ResMut<Game>, mut settings: ResMut<crate::settings::Settings>, mut ui: ResMut<UiState>, mut load: EventWriter<LoadLevel>) {
    let Ok(v) = std::env::var("ZEMMINGS_AUTOPLAY") else {
        return;
    };
    let Some((w, i)) = v.split_once('-') else {
        return;
    };
    let (Ok(w), Ok(i)) = (w.parse::<usize>(), i.parse::<usize>()) else {
        return;
    };
    if let Some(style) = std::env::var("ZEMMINGS_STYLE").ok().and_then(|v| v.parse().ok()) {
        settings.style = style;
    }
    game.autoplay = std::env::var("ZEMMINGS_NOSOLVE").is_err();
    ui.screen = Screen::Play;
    ui.overlay = Overlay::None;
    ui.dirty = true;
    load.write(LoadLevel {
        world: w - 1,
        index: i - 1,
        demo: false,
    });
}

fn take_shots(
    mut commands: Commands,
    mut shots: ResMut<Shots>,
    time: Res<Time>,
    mut exit: EventWriter<AppExit>,
    mut done: Local<bool>,
    mut quit_at: Local<f32>,
) {
    if *done {
        if time.elapsed_secs() > *quit_at {
            exit.write(AppExit::Success);
        }
        return;
    }
    let t = time.elapsed_secs();
    let mut i = 0;
    while i < shots.0.len() {
        if t >= shots.0[i].1 {
            let (path, _) = shots.0.remove(i);
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
            if shots.0.is_empty() {
                *done = true;
                *quit_at = t + 3.0;
            }
        } else {
            i += 1;
        }
    }
}

/// Turns the 3D camera off unless a screenshot is close.
fn skip_drawing(shots: Res<Shots>, time: Res<Time>, mut commands: Commands, mut smooth: ResMut<Smooth>, mut clock: ResMut<TimeUpdateStrategy>, cam: Query<Entity, With<MainCam>>, mut left: Local<u32>, mut step: Local<Duration>) {
    let t = time.elapsed_secs();
    if step.is_zero() {
        if let TimeUpdateStrategy::ManualDuration(d) = *clock {
            *step = d;
        }
    }
    let next = shots.0.iter().map(|s| s.1 - t).fold(9.0, f32::min);
    *clock = TimeUpdateStrategy::ManualDuration(if next < 1.0 { *step } else { Duration::from_millis(100) });
    if next < 0.25 || t < 0.2 {
        *left = 4;
    }
    *left = left.saturating_sub(1);
    smooth.scale = if *left > 0 { 1.0 } else { 0.05 };
    smooth.pinned = true;
    for c in cam.iter() {
        commands.entity(c).insert(RenderLayers::layer(if *left > 0 { 0 } else { 31 }));
    }
}
