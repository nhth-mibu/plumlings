//! Sound: recorded-style effects placed in space, ambience for each world and music for each city.
//!
//! Every file is produced by tools/bake/sounds.py and tools/bake/music.py. Nothing is sampled.

use crate::game::{Game, MainCam};
use crate::library::asset;
use crate::look::CITIES;
use crate::settings::Settings;
use crate::ui::{Overlay, Screen, UiState};
use bevy::audio::{AudioSinkPlayback, PlaybackMode, SpatialScale, Volume};
use bevy::prelude::*;
use std::collections::HashMap;
use plumlings_core::{Cell, State};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Spawn,
    Assign,
    Step,
    Land,
    Splat,
    Splash,
    Sizzle,
    Boom,
    Saved,
    Pick,
    Crumble,
    Hammer,
    Plank,
    Axe,
    Chute,
    Click,
    Win,
    Lose,
    Denied,
    Whee,
    Yelp,
    Pen,
    Page,
    Machine,
    Bloom,
    Heave,
    Phew,
    Tired,
    Halt,
    Empty,
    Creak,
}

/// Effect, file stem, number of takes, shortest gap between plays, volume, pitch spread.
type Spec = (Sfx, &'static str, usize, f32, f32, f32);

#[rustfmt::skip]
const SPECS: [Spec; 31] = [
    (Sfx::Spawn,   "spawn",   2, 0.08, 0.55, 0.08),
    (Sfx::Assign,  "assign",  1, 0.05, 0.50, 0.0),
    (Sfx::Step,    "step",    4, 0.07, 0.62, 0.12),
    (Sfx::Land,    "land",    3, 0.05, 0.85, 0.08),
    (Sfx::Splat,   "splat",   1, 0.08, 1.0, 0.06),
    (Sfx::Splash,  "splash",  2, 0.08, 1.0, 0.08),
    (Sfx::Sizzle,  "sizzle",  2, 0.08, 1.0, 0.08),
    (Sfx::Boom,    "boom",    2, 0.07, 1.0, 0.05),
    (Sfx::Saved,   "saved",   3, 0.08, 0.7, 0.0),
    (Sfx::Pick,    "pick",    4, 0.05, 0.95, 0.08),
    (Sfx::Crumble, "crumble", 3, 0.08, 0.85, 0.10),
    (Sfx::Hammer,  "hammer",  4, 0.05, 0.85, 0.05),
    (Sfx::Plank,   "plank",   3, 0.05, 0.85, 0.08),
    (Sfx::Axe,     "axe",     3, 0.05, 0.7, 0.08),
    (Sfx::Chute,   "chute",   2, 0.10, 0.95, 0.05),
    (Sfx::Click,   "click",   1, 0.03, 0.5, 0.0),
    (Sfx::Win,     "win",     1, 0.5, 0.85, 0.0),
    (Sfx::Lose,    "lose",    1, 0.5, 0.8, 0.0),
    (Sfx::Denied,  "denied",  1, 0.05, 0.5, 0.0),
    (Sfx::Whee,    "whee",    2, 0.15, 0.6, 0.06),
    (Sfx::Yelp,    "yelp",    3, 0.10, 0.65, 0.08),
    (Sfx::Pen,     "pen",     3, 0.05, 0.8, 0.06),
    (Sfx::Page,    "page",    3, 0.07, 0.6, 0.08),
    (Sfx::Machine, "machine", 2, 0.10, 0.9, 0.06),
    (Sfx::Bloom,   "bloom",   1, 0.5, 0.7, 0.0),
    (Sfx::Heave,   "heave",   4, 0.22, 0.5, 0.10),
    (Sfx::Phew,    "phew",    3, 0.30, 0.8, 0.10),
    (Sfx::Tired,   "tired",   4, 2.50, 0.9, 0.10),
    (Sfx::Halt,    "halt",    2, 0.30, 0.45, 0.03),
    (Sfx::Empty,   "empty",   2, 0.10, 0.85, 0.05),
    (Sfx::Creak,   "creak",   3, 0.12, 0.5, 0.10),
];

/// Interface sounds and anything else without a place.
#[derive(Event)]
pub struct PlaySfx(pub Sfx);

/// A sound at a point in the level, with its own loudness.
#[derive(Event)]
pub struct PlayAt(pub Sfx, pub Vec3, pub f32);

#[derive(Resource)]
pub struct Sounds {
    takes: HashMap<(Sfx, usize), Vec<Handle<AudioSource>>>,
    last: HashMap<Sfx, f32>,
    seed: u32,
    /// Follows the volume setting.
    pub volume: f32,
    pub music: f32,
    /// Dips the music under explosions.
    duck: f32,
    /// Steps the music back a little while somebody works.
    busy: f32,
    /// The city and the ground it is heard on.
    city: Option<(usize, usize)>,
    /// The layers of the next piece, until all of them have arrived.
    next: Vec<Handle<AudioSource>>,
}

/// Loops that fade with what is happening on screen.
#[derive(Component, Clone, Copy, PartialEq)]
enum Bed {
    Air,
    Falls,
    Drill,
    Fuse,
    Flutter,
}

#[derive(Component)]
struct Music {
    /// 0 the accompaniment, 1 the tune, 2 the second voices.
    layer: usize,
    level: f32,
    leaving: bool,
}

#[derive(Component)]
struct Fade(f32);

pub struct AudioFxPlugin;

impl Plugin for AudioFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<PlaySfx>()
            .add_event::<PlayAt>()
            .add_systems(Startup, setup)
            .add_systems(Update, (play, change_city, mix).chain());
    }
}

const WORLDS: [&str; 3] = ["meadow", "frost", "ember"];

fn setup(mut commands: Commands, server: Res<AssetServer>, settings: Res<Settings>) {
    let mut takes = HashMap::new();
    for (s, stem, n, ..) in SPECS {
        for (w, world) in WORLDS.iter().enumerate() {
            // Footsteps depend on the ground; everything else is shared.
            let list = (0..n)
                .map(|i| {
                    let name = if s == Sfx::Step { format!("step_{world}{i}") } else { format!("{stem}{i}") };
                    server.load(asset(&format!("audio/{name}.ogg")))
                })
                .collect();
            takes.insert((s, w), list);
        }
    }
    commands.insert_resource(Sounds {
        takes,
        last: HashMap::new(),
        seed: 9,
        volume: settings.volume as f32 / 10.0,
        music: settings.music as f32 / 10.0,
        duck: 0.0,
        busy: 0.0,
        city: None,
        next: Vec::new(),
    });
    for (bed, file) in [(Bed::Drill, "drill"), (Bed::Fuse, "fuse"), (Bed::Flutter, "flutter")] {
        commands.spawn((
            bed,
            Fade(0.0),
            AudioPlayer::new(server.load(asset(&format!("audio/{file}.ogg")))),
            PlaybackSettings { volume: Volume::SILENT, ..PlaybackSettings::LOOP },
        ));
    }
}

/// Level units to the unit distance inside which a sound is not weakened.
const NEAR: f32 = 0.034;

/// Where to put a sound around the listener, and how loud it is there. Everything in view is heard
/// in full, however far out the camera is, and the rest stays audible. Left and right follow the view.
fn hear(camera: &Camera, eye: &GlobalTransform, p: Vec3) -> (Vec3, f32) {
    let out = camera.world_to_ndc(eye, p).map_or(9.0, |n| n.x.abs().max(n.y.abs()));
    let at = eye.translation() + (p - eye.translation()).normalize_or_zero() * (0.6 / NEAR);
    (at, (1.0 / out.max(1.0)).max(0.4))
}

fn play(
    mut commands: Commands,
    mut ui: EventReader<PlaySfx>,
    mut at: EventReader<PlayAt>,
    mut sounds: ResMut<Sounds>,
    game: Res<Game>,
    time: Res<Time>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
) {
    let now = time.elapsed_secs();
    // The title screen's demo plays quietly behind the menu.
    let back = if game.demo { 0.28 } else { 1.0 };
    let list: Vec<(Sfx, Option<Vec3>, f32)> =
        ui.read().map(|e| (e.0, None, 1.0)).chain(at.read().map(|e| (e.0, Some(e.1), e.2 * back))).collect();
    for (s, pos, vol) in list {
        if sounds.volume <= 0.001 {
            continue;
        }
        let Some((_, _, n, gap, base, spread)) = SPECS.iter().find(|k| k.0 == s) else { continue };
        if sounds.last.get(&s).is_some_and(|t| now - *t < *gap) {
            continue;
        }
        sounds.last.insert(s, now);
        sounds.seed = sounds.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let r = (sounds.seed >> 9) as usize;
        let Some(h) = sounds.takes.get(&(s, game.land())).and_then(|t| t.get(r % n)).cloned() else { continue };
        let pitch = 1.0 + ((r / 7 % 100) as f32 / 50.0 - 1.0) * spread;
        if s == Sfx::Boom {
            sounds.duck = 1.0;
        }
        let spot = pos.map(|p| cam.single().map_or((p, 1.0), |(c, eye)| hear(c, eye, p)));
        let set = PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::Linear(sounds.volume * vol * base * spot.map_or(1.0, |s| s.1)),
            speed: pitch,
            spatial: spot.is_some(),
            spatial_scale: Some(SpatialScale::new(NEAR)),
            ..default()
        };
        let mut e = commands.spawn((AudioPlayer::new(h), set));
        if let Some((p, _)) = spot {
            e.insert(Transform::from_translation(p));
        }
    }
}

/// Swaps music and ambience when the view moves to another city.
fn change_city(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    game: Res<Game>,
    server: Res<AssetServer>,
    files: Res<Assets<AudioSource>>,
    mut old: Query<&mut Music>,
    beds: Query<(Entity, &Bed)>,
) {
    let looped = PlaybackSettings { volume: Volume::SILENT, ..PlaybackSettings::LOOP };
    let moved = sounds.city != Some((game.city, game.land()));
    if moved {
        // Whatever was still on its way belongs to the city before.
        sounds.next.clear();
    }
    // All layers start in the same frame, so they stay together.
    if !sounds.next.is_empty() && sounds.next.iter().all(|h| files.contains(h)) {
        for (layer, h) in std::mem::take(&mut sounds.next).into_iter().enumerate() {
            commands.spawn((Music { layer, level: 0.0, leaving: false }, AudioPlayer::new(h), looped));
        }
    }
    if !moved {
        return;
    }
    sounds.city = Some((game.city, game.land()));
    for mut m in old.iter_mut() {
        m.leaving = true;
    }
    sounds.next = (0..3).map(|l| server.load(asset(&format!("audio/music_{}{l}.ogg", CITIES[game.city].id)))).collect();
    for (e, b) in beds.iter() {
        if matches!(b, Bed::Air | Bed::Falls) {
            commands.entity(e).despawn();
        }
    }
    let falls = if game.land() == 2 { "lava" } else { "falls" };
    for (bed, file) in [(Bed::Air, format!("air_{}", WORLDS[game.land()])), (Bed::Falls, falls.to_string())] {
        commands.spawn((
            bed,
            Fade(0.0),
            AudioPlayer::new(server.load(asset(&format!("audio/{file}.ogg")))),
            looped,
        ));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn mix(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    settings: Res<Settings>,
    game: Res<Game>,
    rig: Res<crate::game::CamRig>,
    time: Res<Time>,
    mut music: Query<(Entity, &mut Music, Option<&mut AudioSink>)>,
    mut beds: Query<(&Bed, &mut Fade, &mut AudioSink), Without<Music>>,
    (story, ui): (Res<crate::story::Story>, Res<UiState>),
) {
    let dt = time.delta_secs().min(0.1);
    sounds.music = settings.music as f32 / 10.0;
    sounds.duck = (sounds.duck - dt * 0.8).max(0.0);
    let work = game.running_any() && !game.demo && game.sim.walkers.iter().any(|w| matches!(w.state, State::Stairs | State::Bridge | State::Tunnel | State::Drill));
    sounds.busy += (work as u8 as f32 - sounds.busy) * (1.0 - (-dt * 3.0).exp());
    let calm = if game.paused || (ui.screen == Screen::Play && ui.overlay != Overlay::None && ui.overlay != Overlay::Film) { 0.5 } else { 1.0 };
    for (e, mut m, sink) in music.iter_mut() {
        let goal = if m.leaving { 0.0 } else { story.voice(m.layer) };
        m.level += (goal - m.level).clamp(-dt * 0.6, dt * 0.45);
        if m.leaving && m.level <= 0.001 {
            commands.entity(e).despawn();
            continue;
        }
        // Computers without a loudspeaker have none.
        let Some(mut sink) = sink else { continue };
        sink.set_volume(Volume::Linear(sounds.music * 0.62 * m.level * calm * (1.0 - 0.72 * sounds.duck) * (1.0 - 0.3 * sounds.busy)));
    }
    let active = |f: &dyn Fn(&plumlings_core::Walker) -> bool| {
        let n = game.sim.walkers.iter().filter(|w| w.active() && f(w)).count() as f32;
        (n / 2.0).powf(0.25).min(1.0)
    };
    let run = game.running_any() as u8 as f32;
    let demo = if game.demo { 0.25 } else { 1.0 };
    for (b, mut f, mut sink) in beds.iter_mut() {
        let goal = match b {
            Bed::Air => 0.55,
            Bed::Falls => {
                // Louder the more liquid is near the middle of the view.
                let c = rig.target.x as i32;
                let n = (c - 14..c + 14)
                    .filter(|x| *x >= 0 && *x < game.sim.w && (0..game.sim.h).any(|y| game.sim.get(*x, y) == Cell::Hazard))
                    .count();
                0.5 * (n as f32 / 8.0).min(1.0) * if game.demo { 0.6 } else { 1.0 }
            }
            Bed::Drill => 1.35 * active(&|w| w.state == State::Drill) * run * demo,
            Bed::Fuse => 0.95 * active(&|w| w.burst.is_some()) * run * demo,
            Bed::Flutter => 0.95 * active(&|w| w.glider && w.state == State::Falling && w.fall > 1) * run * demo,
        };
        let rate = if matches!(b, Bed::Air | Bed::Falls) { 0.6 } else { 12.0 };
        f.0 += (goal - f.0) * (1.0 - (-dt * rate).exp());
        // A loop nobody can hear does not need decoding.
        let level = f.0 * sounds.volume;
        if level < 0.002 && (goal == 0.0 || sounds.volume < 0.001) {
            if !sink.is_paused() {
                sink.pause();
            }
            continue;
        }
        if sink.is_paused() {
            sink.play();
        }
        sink.set_volume(Volume::Linear(level));
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ship_audio(reg: &bevy::asset::io::embedded::EmbeddedAssetRegistry) {
    use std::path::{Path, PathBuf};
    let files: &[(&str, &[u8])] = &include!(concat!(env!("OUT_DIR"), "/audio_files.rs"));
    for (name, bytes) in files {
        reg.insert_asset(PathBuf::from(name), Path::new(name), *bytes);
    }
}
