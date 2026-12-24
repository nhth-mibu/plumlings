//! Comic replays: picks the best moments of the run that just ended, plays them as a short comic and
//! records them as a clip to share. The run itself is only a list of moves (`plumlings_core::replay`),
//! so nothing is recorded, and nothing slows down, while somebody plays.

use crate::lang::{say, shown, tr};
use crate::audio::{PlaySfx, Sfx};
use crate::crew::{Bubble, Crew, Member};
use crate::figure::Doomed;
use crate::fx::{Debris, Flash, Particles};
use crate::game::{hex, CamRig, Game, Play, VisMap, VisPos, FOV};
use crate::look::CITIES;
use crate::reel::Reel;
use crate::settings::Settings;
use crate::ui::{Buttons, Overlay, Screen, UiFont, UiState};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use plumlings_core::{highlights, Beat, Death, Run, Shot, Sim, Skill, State, TPS};

pub struct FilmPlugin;

impl Plugin for FilmPlugin {
    fn build(&self, app: &mut App) {
        crate::reel::plug(app);
        app.init_resource::<Film>()
            .init_resource::<Reel>()
            .add_event::<MakeFilm>()
            .add_systems(Update, ((remember_cast, open, direct).chain().before(Play).after(Buttons), (lay_out, pop, saved).after(Play)));
    }
}

/// Asks for a clip of the level that just ended.
#[derive(Event)]
pub struct MakeFilm;

const SHOTS: usize = 3;
const TITLE: f32 = 1.8;
const END: f32 = 2.6;
/// Half the time a page takes to turn. The cut happens when it covers everything.
const TURN: f32 = 0.24;
pub const LINK: &str = "nhth-mibu.github.io/plumlings";

const INK: Color = Color::srgb(0.03, 0.02, 0.06);
const PAGE: Color = Color::srgb(0.99, 0.95, 0.85);
const CAPTION: Color = Color::srgb(1.0, 0.87, 0.45);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Title,
    Shot(usize),
    End,
}

/// How things were before the show.
struct Before {
    sim: Sim,
    crew: Vec<Member>,
    target: Vec3,
    yaw: f32,
    coached: bool,
    paused: bool,
    fast: bool,
}

struct Show {
    shots: Vec<Shot>,
    stage: Stage,
    /// Seconds in this stage, and in the whole clip.
    t: f32,
    total: f32,
    /// Ticks into the level; runs on when the level is over.
    clock: f32,
    /// The big word has been drawn.
    said: bool,
    before: Before,
    won: bool,
}

#[derive(Resource, Default)]
pub struct Film {
    show: Option<Show>,
    /// The crew as it was during the last level: whoever is lost is replaced once a level is won.
    cast: Vec<Member>,
    /// Asked for, but the video encoder is still on its way.
    pub waiting: bool,
    /// What became of the last clip, for the result card.
    pub note: Option<String>,
}

impl Film {
    pub fn playing(&self) -> bool {
        self.show.is_some()
    }
}

/// A picture smaller than this is not worth showing, and leaves no room for the cancel button.
const LEAST: u32 = 64;

/// The square that ends up in the clip, in window pixels: left, top, side.
fn frame(w: &Window) -> UVec3 {
    let (pw, ph) = (w.physical_width(), w.physical_height());
    // Room for the cancel button beside or below the picture, so it never ends up in the clip.
    let room = |v: f32| (2.0 * v * w.scale_factor()) as u32;
    let side = if pw > ph { ph.min(pw.saturating_sub(room(116.0))) } else { pw.min(ph.saturating_sub(room(64.0))) };
    let side = side & !1;
    UVec3::new((pw - side) / 2, (ph - side) / 2, side)
}

fn remember_cast(mut film: ResMut<Film>, game: Res<Game>, crew: Res<Crew>) {
    if !game.recorded && film.note.is_some() {
        film.note = None;
    }
    if game.demo || game.recorded || game.film.is_some() || !(crew.is_changed() || game.sim.tick <= 1) {
        return;
    }
    if film.cast != crew.members {
        film.cast = crew.members.clone();
    }
}

#[allow(clippy::too_many_arguments)]
fn open(
    mut commands: Commands,
    mut ask: EventReader<MakeFilm>,
    mut film: ResMut<Film>,
    mut reel: ResMut<Reel>,
    mut game: ResMut<Game>,
    mut crew: ResMut<Crew>,
    (rig, settings): (Res<CamRig>, Res<Settings>),
    mut ui: ResMut<UiState>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let asked = ask.read().count() > 0;
    if !asked && !film.waiting {
        return;
    }
    // Whoever leaves the result card no longer waits for a clip.
    film.waiting = false;
    if film.show.is_some() || !game.sim.finished || game.demo || ui.overlay != Overlay::Results {
        return;
    }
    let not_yet = if settings.clips {
        match reel.ready() {
            Ok(true) => None,
            Ok(false) => {
                film.waiting = true;
                Some(tr("Fetching the video encoder from Cisco..."))
            }
            Err(e) => {
                warn!("no video encoder: {e}");
                Some(tr("The video encoder could not be fetched. Are you online?"))
            }
        }
    } else {
        Some(tr("Comic clips are switched off in Settings."))
    };
    if let Some(line) = not_yet {
        if film.note.as_deref() != Some(line) {
            film.note = Some(line.into());
            ui.dirty = true;
        }
        return;
    }
    let Ok(w) = windows.single() else { return };
    let shots = highlights(&Run::of(&game.sim), game.level(), SHOTS).unwrap_or_default();
    if shots.is_empty() || frame(w).z < LEAST {
        film.note = Some(tr("The clip could not be recorded.").into());
        ui.dirty = true;
        return;
    }
    let cast = film.cast.clone();
    // Changed for the show only, and never saved.
    let crew = if cast.len() >= game.sim.level.count as usize { std::mem::replace(&mut crew.members, cast) } else { crew.members.clone() };
    let before = Before {
        sim: game.sim.clone(),
        crew,
        target: rig.goal_target,
        yaw: rig.goal_yaw,
        coached: std::mem::take(&mut game.coached),
        paused: std::mem::take(&mut game.paused),
        fast: std::mem::take(&mut game.fast),
    };
    film.note = None;
    film.show = Some(Show { shots, stage: Stage::Title, t: 0.0, total: 0.0, clock: 0.0, said: false, won: game.sim.success(), before });
    ui.overlay = Overlay::Film;
    ui.dirty = true;
    reel.start(&mut commands, frame(w));
}

/// What flies about and belongs to one moment only.
type Loose = Or<(With<Debris>, With<Flash>, With<Bubble>)>;

/// Clears the stage for another moment of the level.
#[derive(bevy::ecs::system::SystemParam)]
struct Stagehand<'w, 's> {
    vis: ResMut<'w, VisMap>,
    doomed: Query<'w, 's, Entity, With<Doomed>>,
    flying: Query<'w, 's, Entity, Loose>,
    particles: ResMut<'w, Particles>,
}

impl Stagehand<'_, '_> {
    fn clear(&mut self, commands: &mut Commands) {
        let figures = self.vis.0.drain().map(|(_, e)| e);
        for e in figures.chain(self.doomed.iter()).chain(self.flying.iter()) {
            commands.entity(e).despawn();
        }
        self.particles.clear();
    }
}

#[derive(Component)]
struct FilmRoot;
/// The square with the picture.
#[derive(Component)]
struct Panel;
/// Belongs to one stage.
#[derive(Component)]
struct Bit;
/// The page that turns between two stages.
#[derive(Component)]
struct Leaf;
#[derive(Component)]
struct Cancel;
/// Jumps onto the page; the tilt it comes to rest at and its age.
#[derive(Component)]
struct Pop(f32, f32);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn direct(
    mut commands: Commands,
    mut film: ResMut<Film>,
    mut reel: ResMut<Reel>,
    mut game: ResMut<Game>,
    mut crew: ResMut<Crew>,
    mut rig: ResMut<CamRig>,
    mut ui: ResMut<UiState>,
    mut hand: Stagehand,
    (time, keys, vpos): (Res<Time>, Res<ButtonInput<KeyCode>>, Res<VisPos>),
    (font, scale): (Res<UiFont>, Res<UiScale>),
    windows: Query<&Window, With<PrimaryWindow>>,
    cancel: Query<&Interaction, With<Cancel>>,
    (root, panel, bits): (Query<Entity, With<FilmRoot>>, Query<Entity, With<Panel>>, Query<Entity, With<Bit>>),
    mut leaf: Query<(&mut Node, &mut Visibility), With<Leaf>>,
    mut sfx: EventWriter<PlaySfx>,
) {
    let Film { show, note, .. } = &mut *film;
    let Some(s) = show else { return };
    let Ok(w) = windows.single() else { return };
    let shot = frame(w);
    // One 720th of the picture's side, in interface units.
    let u = shot.z as f32 / w.scale_factor() / scale.0 / 720.0;
    let pen = Pen { font: &font.0, u, thumb: 1.0 / scale.0 };
    // The same limit as in tick_sim, so words and pictures stay together on slow machines.
    let dt = time.delta_secs().min(0.1);
    let opening = s.total == 0.0;
    s.t += dt;
    s.total += dt;
    let speed = game.film.as_ref().map_or(1.0, |f| f.1);
    s.clock += dt * speed * TPS;

    let left = match s.stage {
        Stage::Title => TITLE - s.t,
        Stage::Shot(i) => (s.shots[i].to as f32 - s.clock) / TPS / speed.max(0.1),
        Stage::End => END - s.t,
    };
    // Nor does the show go on in a window that has become too small for it.
    let stopped = shot.z < LEAST || keys.just_pressed(KeyCode::Escape) || cancel.iter().any(|i| *i == Interaction::Pressed) || ui.overlay != Overlay::Film;
    let over = stopped || (s.stage == Stage::End && left <= 0.0);
    if over {
        if stopped {
            reel.cancel();
        } else {
            let who = say("{0} of {1} home", &[&s.before.sim.saved, &s.before.sim.level.count]);
            let text = say("{0} {1}. {2}", &[&headline(&s.before.sim, &game), &who, &dare(&s.before.sim)]);
            let made = reel.finish(CITIES[game.city].id, &text);
            *note = made.err().map(str::to_string);
        }
        let Some(s) = show.take() else { return };
        for e in root.iter() {
            commands.entity(e).despawn();
        }
        hand.clear(&mut commands);
        game.film = None;
        game.jump(s.before.sim, 0.01);
        (game.coached, game.paused, game.fast) = (s.before.coached, s.before.paused, s.before.fast);
        crew.members = s.before.crew;
        rig.fixed = None;
        rig.goal_target = s.before.target;
        rig.goal_yaw = s.before.yaw;
        if ui.overlay == Overlay::Film {
            ui.overlay = Overlay::Results;
        }
        ui.dirty = true;
        return;
    }

    let panel = panel.single().ok().unwrap_or_else(|| curtain(&mut commands, &pen));
    if opening || left <= 0.0 {
        if !opening {
            s.stage = match s.stage {
                Stage::Title => Stage::Shot(0),
                Stage::Shot(i) if i + 1 < s.shots.len() => Stage::Shot(i + 1),
                _ => Stage::End,
            };
            s.t = 0.0;
        }
        s.said = false;
        for e in bits.iter() {
            commands.entity(e).despawn();
        }
        let start = match s.stage {
            Stage::Title => Some(0),
            Stage::Shot(i) => Some(i),
            // The last scene stays in view behind the closing words.
            Stage::End => None,
        };
        if let Some(i) = start {
            let play = s.shots[i].start.clone();
            s.clock = play.sim.tick as f32;
            hand.clear(&mut commands);
            game.jump(play.sim.clone(), 0.01);
            game.film = Some((play, 1.0));
        }
        let made = match s.stage {
            Stage::Title => cover(&mut commands, &pen, &headline(&s.before.sim, &game), shown(&game.level().name)),
            Stage::Shot(i) => {
                let line = caption(&s.shots[i], &crew.members, game.land(), i + 1 == s.shots.len() && s.won);
                caption_box(&mut commands, &pen, &line, i)
            }
            Stage::End => closing(&mut commands, &pen, &s.before.sim),
        };
        commands.entity(panel).add_children(&made);
    }

    // Slower while the big moment happens.
    let since = match s.stage {
        Stage::Shot(i) => s.clock - s.shots[i].tick as f32,
        _ => f32::MIN,
    };
    if let Some(f) = &mut game.film {
        f.1 = match s.stage {
            Stage::Title => 0.3,
            Stage::Shot(_) if (-2.0..6.0).contains(&since) => 0.45,
            Stage::Shot(_) => 1.0,
            Stage::End => 0.3,
        };
    }
    if let Stage::Shot(i) = s.stage {
        if since >= 0.0 && !s.said {
            s.said = true;
            let (word, color) = shout(s.shots[i].beat, game.land());
            let e = big_word(&mut commands, &pen, word, color, i);
            commands.entity(panel).add_child(e);
        }
    }

    // The page on its way across, just before and just after a cut.
    if let Ok((mut n, mut v)) = leaf.single_mut() {
        let p = if left < TURN && s.stage != Stage::End {
            Some(-left / TURN)
        } else if s.t < TURN && s.stage != Stage::Title {
            Some(s.t / TURN)
        } else {
            None
        };
        if left < TURN && left + dt >= TURN && s.stage != Stage::End {
            sfx.write(PlaySfx(Sfx::Page));
        }
        v.set_if_neq(if p.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(p) = p {
            n.left = Val::Percent(-20.0 - p * 130.0);
        }
    }

    // The camera: the whole scene first, then close to whoever it is about.
    let b = rig.bounds;
    let cut = s.t == 0.0 || opening;
    let (at, span, yaw) = match s.stage {
        Stage::Title => {
            let span = (b.y * 1.15).clamp(16.0, 28.0) * (1.0 - 0.05 * s.t);
            (Vec3::new((s.shots[0].at.0 as f32).clamp(span * 0.4, (b.x - span * 0.4).max(span * 0.4)), b.y * 0.45, 0.0), span, 0.12)
        }
        Stage::Shot(i) => {
            let m = &s.shots[i];
            let seen = m.who.filter(|id| game.sim.walkers.get(*id as usize).is_some_and(|w| w.active() && w.state != State::Exiting));
            let at = match seen.and_then(|id| vpos.0.get(&(id as usize))) {
                Some(p) if !cut => *p,
                _ if m.who.is_some() && since < 0.0 => {
                    let w = m.who.and_then(|id| game.sim.walkers.get(id as usize)).map_or(m.at, |w| (w.x, w.y));
                    Vec3::new(w.0 as f32 + 0.5, w.1 as f32, 0.0)
                }
                _ => Vec3::new(m.at.0 as f32 + 0.5, m.at.1 as f32, 0.0),
            };
            let wide = if m.beat == Beat::Toppled || m.others > 2 { 12.0 } else { 8.5 };
            let close = (s.t / 1.6).min(1.0);
            (Vec3::new(at.x, at.y.max(0.5) + 1.0, 0.0), wide - 1.3 * close, [0.20, -0.20, 0.10][i % 3])
        }
        Stage::End => (rig.goal_target, 9.0, rig.goal_yaw),
    };
    rig.intro = None;
    rig.goal_target = at;
    rig.goal_yaw = yaw;
    rig.fixed = Some(span * w.physical_height() as f32 / shot.z as f32 / (2.0 * (FOV * 0.5).tan()));
    if cut && s.stage != Stage::End {
        rig.target = at;
        rig.yaw = yaw;
    }
    reel.shoot(&mut commands, shot, s.total);
}

// ---------- words ----------

fn headline(sim: &Sim, game: &Game) -> String {
    let city = tr(CITIES[game.city].name);
    // Helpers who stayed behind are not home, even though they are well.
    match (sim.success(), sim.saved == sim.level.count) {
        (true, true) => say("Everybody home in {0}!", &[&city]),
        (true, false) => say("Rescue in {0}!", &[&city]),
        _ => say("Disaster in {0}!", &[&city]),
    }
}

fn dare(sim: &Sim) -> &'static str {
    if sim.saved == sim.level.count { tr("Can you do it too?") } else { tr("Can you do better?") }
}

fn caption(s: &Shot, crew: &[Member], world: usize, finale: bool) -> String {
    let name = s.who.and_then(|id| crew.get(id as usize)).map_or(tr("Somebody"), |m| m.name.as_str());
    let who = match s.others {
        0 => name.to_string(),
        1 => say("{0} and a friend", &[&name]),
        n => say("{0} and {1} others", &[&name, &n]),
    };
    match s.beat {
        Beat::Home if finale => say("{0} made it. Rescue complete!", &[&name]),
        Beat::Home => say("{0} made it home.", &[&who]),
        Beat::Lost(Death::Splat) => say("{0} forgot the parachute.", &[&who]),
        Beat::Lost(Death::Hazard) if world == 2 => say("{0} took a hot bath.", &[&who]),
        Beat::Lost(Death::Hazard) => say("{0} went for a swim.", &[&who]),
        Beat::Lost(Death::Fell) => say("{0} left the picture.", &[&who]),
        Beat::Lost(Death::Burst) => say("{0} went out with a bang.", &[&who]),
        Beat::Job(k) => match k {
            Skill::Climb => say("{0} saw only one way: up.", &[&name]),
            Skill::Glide => say("{0} took the quick way down.", &[&name]),
            Skill::Burst => say("{0} had a short fuse.", &[&name]),
            Skill::Block => say("{0} stood firm.", &[&name]),
            Skill::Stairs => say("{0} built the stairs.", &[&name]),
            Skill::Bridge => say("{0} built a bridge.", &[&name]),
            Skill::Tunnel => say("{0} went straight through.", &[&name]),
            Skill::Drill => say("{0} got to the bottom of it.", &[&name]),
            Skill::Boost => say("{0} lent a shoulder.", &[&name]),
            Skill::Catch => say("{0} fell into good hands.", &[&name]),
        },
        Beat::Drawn => tr("Then came a line of living ink...").into(),
        Beat::Machine => tr("Something began to move...").into(),
        Beat::Toppled => tr("And down it came.").into(),
        Beat::Quenched => tr("Water met fire.").into(),
        Beat::Walk => say("{0} set out, full of hope.", &[&name]),
    }
}

/// The word in big letters, and its colour.
fn shout(b: Beat, world: usize) -> (&'static str, Color) {
    let (word, c) = match b {
        Beat::Home => (tr("HOME!"), "ffd24a"),
        Beat::Lost(Death::Splat) => (tr("SPLAT!"), "ff5a4a"),
        Beat::Lost(Death::Hazard) if world == 2 => (tr("SIZZLE!"), "ff8a2a"),
        Beat::Lost(Death::Hazard) => (tr("SPLASH!"), "4ac0ff"),
        Beat::Lost(Death::Fell) => (tr("AAAAH!"), "ffffff"),
        Beat::Lost(Death::Burst) | Beat::Job(Skill::Burst) => (tr("KABOOM!"), "ff7a2a"),
        Beat::Job(Skill::Climb) => (tr("HUP!"), "7aa8ff"),
        Beat::Job(Skill::Glide) => (tr("FWOOSH!"), "8ae0a0"),
        Beat::Job(Skill::Block) => (tr("STOP!"), "ff6a5a"),
        Beat::Job(Skill::Stairs | Skill::Bridge) => (tr("TOCK TOCK!"), "ffc45a"),
        Beat::Job(Skill::Tunnel) => (tr("CLANG!"), "e0b080"),
        Beat::Job(Skill::Drill) => (tr("BRRRR!"), "6ad8e0"),
        Beat::Job(Skill::Boost) => (tr("HOPLA!"), "ffb0d0"),
        Beat::Job(Skill::Catch) => (tr("BOING!"), "ffa0c0"),
        Beat::Drawn => (tr("SCRITCH!"), "c8a8ff"),
        Beat::Machine => (tr("CLUNK!"), "e0e4f0"),
        Beat::Toppled => (tr("CRASH!"), "ff5a4a"),
        Beat::Quenched => (tr("PSSSH!"), "c0e8ff"),
        Beat::Walk => (tr("HELLO!"), "ffd24a"),
    };
    (word, hex(c))
}

// ---------- drawing ----------

struct Pen<'a> {
    font: &'a Handle<Font>,
    u: f32,
    /// Undoes the shrinking of the interface on phones, for what a thumb has to hit.
    thumb: f32,
}

impl Pen<'_> {
    fn px(&self, v: f32) -> Val {
        Val::Px(v * self.u)
    }
    fn text(&self, s: &str, size: f32, color: Color) -> impl Bundle {
        (Text::new(s), TextFont { font: self.font.clone(), font_size: size * self.u, ..default() }, TextColor(color), TextLayout::new_with_justify(JustifyText::Center))
    }
    fn word(&self, s: &str, color: Color) -> impl Bundle {
        (Text::new(s), TextFont { font: self.font.clone(), font_size: 104.0 * self.u, ..default() }, TextColor(color), TextLayout::new_with_no_wrap())
    }
}

/// The dark surroundings, the picture's paper edge, the turning page and the cancel button.
fn curtain(commands: &mut Commands, pen: &Pen) -> Entity {
    let mut panel = Entity::PLACEHOLDER;
    let k = pen.thumb;
    let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    commands.spawn((FilmRoot, full.clone(), GlobalZIndex(20))).with_children(|root| {
        for _ in 0..2 {
            root.spawn((Shade, Node { position_type: PositionType::Absolute, ..default() }, BackgroundColor(Color::srgb(0.03, 0.02, 0.05))));
        }
        panel = root
            .spawn((Panel, Node { position_type: PositionType::Absolute, overflow: Overflow::clip(), ..default() }))
            .with_children(|p| {
                // Paper around the picture, then the pen line.
                p.spawn((Node { border: UiRect::all(pen.px(16.0)), ..full.clone() }, BorderColor(PAGE), ZIndex(1))).with_children(|p| {
                    p.spawn((Node { border: UiRect::all(pen.px(5.0)), flex_grow: 1.0, ..default() }, BorderColor(INK)));
                });
                p.spawn((
                    Leaf,
                    Node { position_type: PositionType::Absolute, width: Val::Percent(140.0), height: Val::Percent(100.0), border: UiRect::horizontal(pen.px(9.0)), ..default() },
                    BackgroundColor(PAGE),
                    BorderColor(INK),
                    Visibility::Hidden,
                    ZIndex(9),
                ));
            })
            .id();
        root.spawn((
            Cancel,
            Button,
            Node { position_type: PositionType::Absolute, right: Val::Px(12.0 * k), bottom: Val::Px(12.0 * k), padding: UiRect::axes(Val::Px(18.0 * k), Val::Px(11.0 * k)), ..default() },
            BackgroundColor(Color::srgb(0.20, 0.18, 0.26)),
            BorderRadius::all(Val::Px(14.0 * k)),
        ))
        .with_children(|b| {
            b.spawn((Text::new(tr("Cancel")), TextFont { font: pen.font.clone(), font_size: 18.0 * k, ..default() }, TextColor(PAGE)));
        });
    });
    panel
}

/// Covers the window beside or above and below the picture.
#[derive(Component)]
struct Shade;

fn boxed(pen: &Pen, tilt: f32, color: Color) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            max_width: pen.px(620.0),
            padding: UiRect::axes(pen.px(22.0), pen.px(11.0)),
            border: UiRect { bottom: pen.px(8.0), right: pen.px(7.0), ..UiRect::all(pen.px(4.0)) },
            ..default()
        },
        BackgroundColor(color),
        BorderColor(INK),
        Pop(tilt, 0.0),
        Transform::from_scale(Vec3::ZERO),
    )
}

fn row(pen: &Pen, top: f32) -> impl Bundle {
    (
        Bit,
        Node { position_type: PositionType::Absolute, top: pen.px(top), width: Val::Percent(100.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: pen.px(14.0), ..default() },
        ZIndex(3),
    )
}

fn cover(commands: &mut Commands, pen: &Pen, title: &str, level: &str) -> Vec<Entity> {
    vec![commands
        .spawn(row(pen, 66.0))
        .with_children(|p| {
            p.spawn(boxed(pen, -0.03, Color::srgb(0.95, 0.30, 0.24))).with_children(|b| {
                b.spawn(pen.text("PLUMLINGS", 30.0, PAGE));
            });
            p.spawn(boxed(pen, 0.012, PAGE)).with_children(|b| {
                b.spawn(pen.text(title, 58.0, INK));
                b.spawn(pen.text(level, 28.0, Color::srgb(0.34, 0.24, 0.46)));
            });
        })
        .id()]
}

fn caption_box(commands: &mut Commands, pen: &Pen, line: &str, i: usize) -> Vec<Entity> {
    vec![commands
        .spawn(row(pen, 574.0))
        .with_children(|p| {
            p.spawn(boxed(pen, [-0.014, 0.012, -0.008][i % 3], CAPTION)).with_children(|b| {
                b.spawn(pen.text(line, 32.0, INK));
            });
        })
        .id()]
}

fn big_word(commands: &mut Commands, pen: &Pen, word: &str, color: Color, i: usize) -> Entity {
    commands
        .spawn(row(pen, 62.0))
        .with_children(|p| {
            p.spawn((Node::default(), Pop([-0.13, 0.10, -0.08][i % 3], 0.0), Transform::from_scale(Vec3::ZERO))).with_children(|w| {
                // A thick outline, from copies set around the letters.
                let copy = |x: f32, y: f32| Node { position_type: PositionType::Absolute, left: pen.px(x), top: pen.px(y), ..default() };
                for k in 0..12 {
                    let a = k as f32 / 12.0 * std::f32::consts::TAU;
                    w.spawn((pen.word(word, INK), copy(a.cos() * 6.0 + 2.0, a.sin() * 6.0 + 3.0)));
                }
                w.spawn(pen.word(word, color));
            });
        })
        .id()
}

fn closing(commands: &mut Commands, pen: &Pen, sim: &Sim) -> Vec<Entity> {
    vec![commands
        .spawn(row(pen, 190.0))
        .with_children(|p| {
            p.spawn(boxed(pen, -0.015, PAGE)).with_children(|b| {
                b.spawn(pen.text(&say("{0} of {1} home", &[&sim.saved, &sim.level.count]), 66.0, INK));
                b.spawn(pen.text(dare(sim), 36.0, Color::srgb(0.80, 0.20, 0.16)));
            });
            p.spawn(boxed(pen, 0.01, CAPTION)).with_children(|b| {
                b.spawn(pen.text(LINK, 27.0, INK));
            });
        })
        .id()]
}

/// Keeps the picture square and in the middle, whatever happens to the window.
#[allow(clippy::type_complexity)]
fn lay_out(windows: Query<&Window, With<PrimaryWindow>>, scale: Res<UiScale>, mut panel: Query<&mut Node, With<Panel>>, mut shades: Query<&mut Node, (With<Shade>, Without<Panel>)>) {
    let (Ok(mut p), Ok(w)) = (panel.single_mut(), windows.single()) else { return };
    let f = frame(w).as_vec3() / w.scale_factor() / scale.0;
    (p.left, p.top, p.width, p.height) = (Val::Px(f.x), Val::Px(f.y), Val::Px(f.z), Val::Px(f.z));
    let wide = f.x > f.y;
    for (i, mut n) in shades.iter_mut().enumerate() {
        let (long, short) = (Val::Percent(100.0), Val::Px(f.x.max(f.y)));
        (n.width, n.height) = if wide { (short, long) } else { (long, short) };
        let (near, far) = if i == 0 { (Val::Px(0.0), Val::Auto) } else { (Val::Auto, Val::Px(0.0)) };
        (n.left, n.right, n.top, n.bottom) = if wide { (near, far, Val::Auto, Val::Auto) } else { (Val::Auto, Val::Auto, near, far) };
    }
}

fn pop(time: Res<Time>, mut q: Query<(&mut Pop, &mut Transform)>) {
    for (mut p, mut tf) in q.iter_mut() {
        p.1 += time.delta_secs();
        // Overshoots a little, like a stamp.
        let k = 1.0 - (-p.1 * 11.0).exp() * (p.1 * 17.0).cos();
        tf.scale = Vec3::splat(k);
        tf.rotation = Quat::from_rotation_z(p.0);
    }
}

/// Tells the player where the finished clip is.
fn saved(mut film: ResMut<Film>, mut reel: ResMut<Reel>, mut ui: ResMut<UiState>) {
    if let Some(line) = reel.news() {
        film.note = Some(line);
        if ui.screen == Screen::Play && ui.overlay == Overlay::Results {
            ui.dirty = true;
        }
    }
}
