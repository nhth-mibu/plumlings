//! Developer hooks, driven by environment variables (used for automated screenshots):
//! PLUMLINGS_AUTOPLAY=2-5  starts level 2-5 and plays its built-in solution.
//! PLUMLINGS_AUTOPLAY=4-9  city events are world 4, in the order of the cities.
//! PLUMLINGS_DATE=2027-02-06  pretends it is that day.
//! PLUMLINGS_MENU=4  opens the list of levels of that world, 0: the worlds.
//! PLUMLINGS_STEP=0.05  runs on a fixed clock and draws the 3D view only around each screenshot,
//!                      which keeps software-rendered checks quick and repeatable.
//! PLUMLINGS_CLOSE=9  keeps the camera that close to whoever is using a skill, or else to the first in line.
//! PLUMLINGS_AT=20,8,30  holds the camera on that cell, from that distance.
//! PLUMLINGS_CHRISTMAS=0  city outfits, 1: Christmas figures (with PLUMLINGS_AUTOPLAY).
//! PLUMLINGS_PARADE=0  lines up eight costumes from that number on, facing the camera.
//! PLUMLINGS_PARADE=0,1,18,21  lines up those costumes, close by.
//! PLUMLINGS_DANCE=1  lets the line-up do the dances of its cities.
//! PLUMLINGS_FACE=1  gives the line-up its sad face, 2: startled.
//! PLUMLINGS_NUKE=8  presses "Burst all" at that time (seconds).
//! PLUMLINGS_REWIND=8,5  turns back time from that moment on, for so many seconds of play.
//! PLUMLINGS_COACH=3  puts up the picture hint at that time. With a solution playing, the level goes on 2 seconds later.
//! PLUMLINGS_SETTINGS=3  opens the settings at that time.
//! PLUMLINGS_FILM=1  shares the result as a comic at once, then quits. Needs PLUMLINGS_STEP.
//! PLUMLINGS_CREW=3  opens "My crew" at that time, 3c: the collection.
//! PLUMLINGS_LANG=ja  plays in that language. PLUMLINGS_LANGUAGES=3  opens the menu of languages at that time.
//! PLUMLINGS_HELP=3  opens "How to play" at that time, 3t: as after a tap.
//! PLUMLINGS_SHOT=a.png@4,b.png@9  saves screenshots at those times (seconds), then quits.

use crate::figure::{dress, Dancer, SCALE};
use crate::film::{Film, MakeFilm};
use crate::game::{CamRig, Game, Kit, LoadLevel, MainCam, Smooth};
use crate::ui::{Overlay, Screen, UiState};
use bevy::prelude::*;
use bevy::time::common_conditions::once_after_delay;
use bevy::time::TimeUpdateStrategy;
use bevy::render::view::RenderLayers;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use std::time::Duration;
use plumlings_core::{State, Walker};

pub struct DevPlugin;

/// Seconds from an environment variable, whatever somebody wrote there.
fn after(t: f32) -> Duration {
    Duration::try_from_secs_f32(t).unwrap_or_default()
}

#[derive(Resource, Default)]
struct Shots(Vec<(String, f32)>);

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        let shots = std::env::var("PLUMLINGS_SHOT")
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
        if let Some(d) = std::env::var("PLUMLINGS_CLOSE").ok().and_then(|v| v.parse::<f32>().ok()) {
            app.add_systems(Update, move |game: Res<Game>, mut rig: ResMut<CamRig>| {
                let busy = |w: &&Walker| w.active() && w.state != State::Walking;
                let Some(w) = game.sim.walkers.iter().find(|w| w.burst.is_some()).or(game.sim.walkers.iter().find(busy)).or(game.sim.walkers.iter().find(|w| w.active())) else {
                    return;
                };
                rig.intro = None;
                rig.goal_target = Vec3::new(w.x as f32 + 0.5, w.y as f32 + 1.2, 0.0);
                rig.target = rig.goal_target;
                rig.goal_dist = d;
                rig.dist = d;
            });
        }
        let at: Vec<f32> = std::env::var("PLUMLINGS_AT").map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
        if let [x, y, d] = at[..] {
            app.add_systems(Update, move |mut rig: ResMut<CamRig>| {
                rig.intro = None;
                rig.goal_target = Vec3::new(x, y, 0.0);
                rig.target = rig.goal_target;
                rig.goal_dist = d;
                rig.dist = d;
            });
        }
        let at = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f32>().ok());
        if let Some(t) = at("PLUMLINGS_NUKE") {
            app.add_systems(Update, (move |mut game: ResMut<Game>| game.sim.nuke()).run_if(once_after_delay(after(t))));
        }
        let wind: Vec<f32> = std::env::var("PLUMLINGS_REWIND").map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
        if let [t, back] = wind[..] {
            app.add_systems(Update, (move |mut tape: ResMut<crate::rewind::Tape>| tape.auto = back).run_if(once_after_delay(after(t))));
        }
        if let Some(t) = at("PLUMLINGS_COACH") {
            app.add_systems(Update, (move |mut game: ResMut<Game>| game.coached = true).run_if(once_after_delay(after(t))));
            if std::env::var("PLUMLINGS_NOSOLVE").is_err() {
                app.add_systems(Update, (|mut game: ResMut<Game>| game.paused = false).run_if(once_after_delay(after(t + 2.0))));
            }
        }
        if let Some(t) = at("PLUMLINGS_SETTINGS") {
            let open = |mut ui: ResMut<UiState>| {
                ui.overlay = Overlay::Settings;
                ui.dirty = true;
            };
            app.add_systems(Update, open.run_if(once_after_delay(after(t))));
        }
        if let Some(w) = std::env::var("PLUMLINGS_MENU").ok().and_then(|v| v.parse::<usize>().ok()) {
            app.add_systems(PostStartup, move |mut ui: ResMut<UiState>| {
                ui.screen = if w == 0 { Screen::Worlds } else { Screen::Levels };
                ui.world = w.clamp(1, 4) - 1;
                ui.dirty = true;
            });
        }
        if let Ok(v) = std::env::var("PLUMLINGS_CREW") {
            let collection = v.ends_with('c');
            let open = move |mut ui: ResMut<UiState>, mut page: ResMut<crate::crew_page::CrewPage>, crew: Res<crate::crew::Crew>| {
                crate::crew_page::open(&mut page, &crew, Screen::Title);
                page.collection = collection;
                ui.screen = Screen::Crew;
                ui.overlay = Overlay::None;
                ui.dirty = true;
            };
            if let Ok(t) = v.trim_end_matches('c').parse() {
                app.add_systems(Update, open.run_if(once_after_delay(after(t))));
            }
        }
        // PLUMLINGS_LANG=ja: play in another language without changing the settings file.
        if let Ok(code) = std::env::var("PLUMLINGS_LANG") {
            app.add_systems(PreStartup, move |mut s: ResMut<crate::settings::Settings>| s.language = Some(code.clone()));
        }
        if let Some(t) = at("PLUMLINGS_LANGUAGES") {
            let open = |mut ui: ResMut<UiState>| {
                ui.overlay = Overlay::Language;
                ui.dirty = true;
            };
            app.add_systems(Update, open.run_if(once_after_delay(after(t))));
        }
        if let Ok(v) = std::env::var("PLUMLINGS_HELP") {
            let touch = v.ends_with('t');
            let open = move |mut ui: ResMut<UiState>| {
                ui.overlay = Overlay::Help;
                ui.touch = touch;
                ui.dirty = true;
            };
            if let Ok(t) = v.trim_end_matches('t').parse() {
                app.add_systems(Update, open.run_if(once_after_delay(after(t))));
            }
        }
        if let Some(look) = std::env::var("PLUMLINGS_FACE").ok().and_then(|v| v.parse::<usize>().ok()) {
            app.add_systems(Update, move |mut faces: Query<(&crate::figure::Face, &mut Mesh3d)>| {
                for (f, mut m) in faces.iter_mut() {
                    m.0 = f.0[look.min(2)].clone();
                }
            });
        }
        if let Ok(list) = std::env::var("PLUMLINGS_PARADE") {
            // One number starts a row of eight; several name the costumes themselves.
            let list: Vec<usize> = list.split(',').filter_map(|v| v.parse().ok()).collect();
            let close = list.len() > 1;
            let list = if close { list } else { list.iter().flat_map(|i| *i..i.saturating_add(8)).collect() };
            let dancing = std::env::var("PLUMLINGS_DANCE").is_ok();
            app.add_systems(
                Update,
                move |mut commands: Commands, kit: Res<Kit>, time: Res<Time>, mut rig: ResMut<CamRig>, mut done: Local<bool>| {
                    let middle = Vec3::new(20.0, 14.0, 6.0);
                    rig.intro = None;
                    rig.goal_target = middle + Vec3::Y * if close { 1.35 } else { 0.15 };
                    rig.target = rig.goal_target;
                    rig.goal_dist = if close { 5.0 } else { 10.5 };
                    rig.dist = rig.goal_dist;
                    if *done || time.elapsed_secs() < 0.5 {
                        return;
                    }
                    *done = true;
                    for (i, (who, (_, wear))) in list.iter().filter_map(|i| Some((*i, kit.wardrobe.get(*i)?))).enumerate() {
                        let at = middle + Vec3::new((i % 4) as f32 * 1.5 - 2.25, 0.35 - (i / 4) as f32 * 1.95, 0.0);
                        let turn = Quat::from_rotation_y([0.35, -0.35][i % 2]);
                        if dancing {
                            commands.spawn((Transform::from_translation(at), Visibility::default())).with_children(|spot| {
                                spot.spawn((Dancer::new(Some(who / 2 % 9), [0.35, -0.35][i % 2]), Transform::from_scale(Vec3::splat(SCALE)), Visibility::default()))
                                    .with_children(|root| dress(root, &kit, wear));
                            });
                            continue;
                        }
                        commands
                            .spawn((Transform::from_translation(at).with_rotation(turn).with_scale(Vec3::splat(SCALE)), Visibility::default()))
                            .with_children(|root| dress(root, &kit, wear));
                    }
                },
            );
        }
        if std::env::var("PLUMLINGS_FILM").is_ok() {
            app.add_systems(Update, |ui: Res<UiState>, film: Res<Film>, mut asked: Local<bool>, mut ask: EventWriter<MakeFilm>, mut exit: EventWriter<AppExit>| {
                if ui.overlay == Overlay::Results && !*asked {
                    *asked = true;
                    ask.write(MakeFilm);
                }
                if let Some(line) = film.note.as_ref().filter(|_| *asked && !film.waiting) {
                    println!("{line}");
                    exit.write(AppExit::Success);
                }
            });
        }
        if let Some(step) = std::env::var("PLUMLINGS_STEP").ok().and_then(|v| v.parse().ok()) {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(after(step)))
                .add_systems(Last, skip_drawing);
        }
    }
}

fn autoplay(mut game: ResMut<Game>, mut settings: ResMut<crate::settings::Settings>, mut ui: ResMut<UiState>, mut load: EventWriter<LoadLevel>) {
    let Ok(v) = std::env::var("PLUMLINGS_AUTOPLAY") else {
        return;
    };
    let Some((w, i)) = v.split_once('-') else {
        return;
    };
    let (Ok(w), Ok(i)) = (w.parse::<usize>(), i.parse::<usize>()) else {
        return;
    };
    if w == 0 || i == 0 || w > game.levels.len() || i > game.levels[w - 1].len() {
        return;
    }
    if let Some(on) = std::env::var("PLUMLINGS_CHRISTMAS").ok().and_then(|v| v.parse::<u8>().ok()) {
        settings.christmas = on == 1;
    }
    game.autoplay = std::env::var("PLUMLINGS_NOSOLVE").is_err().then_some((w - 1, i - 1));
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

/// Leaves the 3D view out unless a screenshot is close.
#[allow(clippy::too_many_arguments)]
fn skip_drawing((shots, film): (Res<Shots>, Res<Film>), time: Res<Time>, mut commands: Commands, mut smooth: ResMut<Smooth>, mut clock: ResMut<TimeUpdateStrategy>, cam: Query<Entity, With<MainCam>>, mut left: Local<u32>, mut frame: Local<u32>, mut step: Local<Duration>) {
    let t = time.elapsed_secs();
    if step.is_zero() {
        if let TimeUpdateStrategy::ManualDuration(d) = *clock {
            *step = d;
        }
    }
    let next = shots.0.iter().map(|s| s.1 - t).fold(9.0, f32::min);
    *clock = TimeUpdateStrategy::ManualDuration(if film.playing() {
        Duration::from_secs_f32(1.0 / 30.0)
    } else if next < 1.0 {
        *step
    } else {
        Duration::from_millis(100)
    });
    if film.playing() || next < 0.3 || t < 0.2 {
        *left = 4;
    }
    *left = left.saturating_sub(1);
    // Pictures, meshes and shaders get ready during the first, slowed-down frames.
    *frame += 1;
    let warm_up = *frame < 60;
    if warm_up {
        std::thread::sleep(Duration::from_millis(100));
    }
    smooth.scale = if *left > 0 { 1.0 } else { 0.05 };
    smooth.pinned = true;
    for c in cam.iter() {
        commands.entity(c).insert(RenderLayers::layer(if *left > 0 || warm_up { 0 } else { 31 }));
    }
}
