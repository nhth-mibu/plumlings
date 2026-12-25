//! Menus, settings and the in-game HUD, built with Bevy UI.

use crate::lang::{chosen, fit, say, shown, tr, width, Signs, LANGS};
use crate::audio::{PlaySfx, Sfx};
use crate::festival::{self, FESTIVALS};
use crate::crew::Crew;
use crate::crew_page::{self, CrewPage};
use crate::icons::{Icon, Icons};
use crate::library::asset;
use crate::look::{city_of, InkLines, CITIES};
use crate::race::{clock, versus, Race};
use crate::game::{hex, Game, Hand, LoadLevel, Play};
use crate::settings::*;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::ui::FocusPolicy;
use bevy::render::renderer::RenderAdapterInfo;
use plumlings_core::*;

pub struct UiPlugin;

/// Pressed buttons take effect before anything else in a frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Buttons;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_ui.after(crate::game::setup_scene))
            .add_systems(
                Update,
                (
                    (scale_ui, ink_view, button_actions).chain().in_set(Buttons).before(Play),
                    // After the hand, so that a click on a button never lands on what lies behind it.
                    (rebuild_ui, update_hud, button_hover).chain().after(Play).after(Hand),
                ),
            );
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, tell_page);
    }
}

/// The page may load a new version of the game, but never in the middle of a level.
#[cfg(target_arch = "wasm32")]
fn tell_page(ui: Res<UiState>, mut told: Local<Option<bool>>) {
    let playing = ui.screen == Screen::Play;
    if *told != Some(playing) {
        *told = Some(playing);
        if let Some(w) = web_sys::window() {
            let _ = js_sys::Reflect::set(&w, &"plumlingsPlaying".into(), &playing.into());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Crew,
    Worlds,
    Levels,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Pause,
    Settings,
    Language,
    Results,
    Help,
    Story,
    /// A comic replay plays and is recorded, see film.rs.
    Film,
}

#[derive(Resource)]
pub struct UiState {
    /// Story pages waiting to be read, and what comes after them.
    pub pages: std::collections::VecDeque<(String, String)>,
    pub after: Overlay,
    /// What How to play was opened from.
    help_from: Overlay,
    pub screen: Screen,
    pub overlay: Overlay,
    pub dirty: bool,
    pub world: usize,
    pub nuke_armed: f32,
    pub notice: String,
    pub processor_at_start: usize,
    /// The window in interface units.
    pub room: Vec2,
    /// The last press was a finger, not the mouse.
    pub touch: bool,
}

#[derive(Resource)]
pub struct UiFont(pub Handle<Font>);

#[derive(Component)]
pub struct UiRoot;

#[derive(Component)]
struct ViewImage;

#[derive(Component, Clone, Copy, PartialEq)]
enum Hud {
    Title,
    Stats,
    Rate,
    Count(usize),
    SkillBtn(usize),
    PenBtn,
    Ink,
    PauseLbl,
    FastLbl,
    NukeLbl,
    NukeBtn,
    Fps,
    Hint,
    Info,
    CoachBtn,
    Goal(usize),
    Race,
}

/// The picture on a button that changes with what the button does.
#[derive(Component)]
struct HudIcon(Hud);

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Action {
    OpenCrew,
    CloseCrew,
    Crew(crew_page::Act),
    Play,
    OpenSettings,
    OpenLanguage,
    Speak(usize),
    OpenHelp,
    Quit,
    ToTitle,
    ToWorlds,
    World(usize),
    Level(usize, usize),
    Skill(usize),
    Pen,
    Rewind,
    UndoFail,
    Film,
    Coach,
    TurnPage,
    RateDown,
    RateUp,
    Pause,
    Fast,
    Nuke,
    Restart,
    Menu,
    Resume,
    Next,
    CloseOverlay,
    Set(Key, i32),
    RestartApp,
    Ghost,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Christmas,
    Zoom,
    Display,
    Resolution,
    Processor,
    Preset,
    Shadows,
    Msaa,
    Detail,
    Particles,
    Vsync,
    Fps,
    Smooth,
    Volume,
    Music,
    Clips,
    Unlock,
}

/// Dark glass over the scene, with one warm accent.
const PANEL: Color = Color::srgba(0.018, 0.020, 0.032, 0.80);
const EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.11);
const BTN: Color = Color::srgba(1.0, 1.0, 1.0, 0.09);
const BTN_HOVER: Color = Color::srgba(1.0, 0.80, 0.46, 0.30);
pub const ACCENT: Color = Color::srgb(0.98, 0.66, 0.26);
const ACCENT_HOVER: Color = Color::srgb(1.0, 0.77, 0.42);
const INK: Color = Color::srgb(0.10, 0.06, 0.02);
const LIGHT: Color = Color::srgb(0.90, 0.91, 0.94);
const SOFT: Color = Color::srgb(0.70, 0.73, 0.80);
const PAPER: Color = Color::srgb(0.98, 0.93, 0.80);
/// Behind everything about the city events.
const FEAST: Color = Color::srgba(0.36, 0.05, 0.10, 0.90);
const GOLD: Color = Color::srgb(1.0, 0.84, 0.52);
const STAR: Color = Color::srgb(1.0, 0.76, 0.16);
/// Burst all, from the first press until the last bang.
const ALARM: Color = Color::srgba(0.86, 0.20, 0.14, 0.92);

pub fn skill_color(i: usize) -> Color {
    hex([
        "5b8def", "4fae74", "e2574c", "e8873a", "d9ab3c", "9a78e0", "b28257", "3fa9b0", "d4588f", "6f9a35",
    ][i])
}

impl UiState {
    /// Back from settings, help or languages to where they were opened.
    pub fn close(&mut self) {
        let from = self.overlay;
        self.overlay = match from {
            Overlay::Help => self.help_from,
            _ if self.screen == Screen::Play => Overlay::Pause,
            _ => Overlay::None,
        };
        if from == Overlay::Settings {
            self.notice.clear();
        }
        self.dirty = true;
    }
}

fn setup_ui(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    settings: Res<Settings>,
) {
    let font =
        Font::try_from_bytes(include_bytes!("../assets/fonts/Fredoka-SemiBold.ttf").to_vec())
            .expect("font");
    commands.insert_resource(UiFont(fonts.add(font)));
    commands.spawn((
        ViewImage,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        GlobalZIndex(-10),
    ));
    commands.insert_resource(UiState {
        pages: Default::default(),
        after: Overlay::None,
        help_from: Overlay::None,
        screen: Screen::Title,
        overlay: Overlay::None,
        dirty: true,
        world: 0,
        nuke_armed: 0.0,
        notice: String::new(),
        processor_at_start: settings.processor,
        room: Vec2::new(1360.0, 760.0),
        touch: false,
    });
}

/// Draws the pen lines over the 3D frame.
fn ink_view(
    mut commands: Commands,
    view: Res<crate::game::RenderView>,
    mut lines: ResMut<Assets<InkLines>>,
    node: Query<(Entity, Has<MaterialNode<InkLines>>), With<ViewImage>>,
) {
    for (e, inked) in node.iter() {
        if !inked {
            commands.entity(e).insert(MaterialNode(lines.add(InkLines { frame: view.image.clone() })));
        } else if view.is_changed() {
            // A resized frame is a new texture; touching the material binds it again.
            for (_, _m) in lines.iter_mut() {}
        }
    }
}

/// Shrinks the whole interface on small screens such as phones.
fn scale_ui(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
    mut ui: ResMut<UiState>,
    touches: Res<Touches>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    if touches.any_just_pressed() {
        ui.touch = true;
    } else if mouse.get_just_pressed().next().is_some() {
        ui.touch = false;
    }
    let Ok(w) = windows.single() else { return };
    // Works for phones, tablets and foldables in any posture: fit the tighter side.
    let s = (w.width() / 1360.0).min(w.height() / 760.0).clamp(0.4, 1.0);
    if (scale.0 - s).abs() > 0.01 {
        scale.0 = s;
    }
    let room = w.size() / s;
    if room != ui.room {
        ui.room = room;
        // How to play and the settings are laid out for the shape of the screen.
        ui.dirty |= matches!(ui.overlay, Overlay::Help | Overlay::Settings);
    }
}

const WEB: bool = cfg!(target_arch = "wasm32");

// ---------- helpers ----------

pub struct B<'a> {
    font: &'a Handle<Font>,
    icons: &'a Icons,
}

impl B<'_> {
    /// Shows a text in the player's language, if it is one that has a translation.
    pub fn text(&self, s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(shown(&s.into())),
            TextFont {
                font: self.font.clone(),
                font_size: size,
                ..default()
            },
            TextColor(color),
        )
    }

    pub fn icon(&self, icon: Icon, size: f32, color: Color) -> impl Bundle {
        (self.icons.image(icon, color), Node { width: Val::Px(size), height: Val::Px(size), flex_shrink: 0.0, ..default() })
    }
}

/// A row of stars, gold for the ones in `bits`.
fn stars(p: &mut ChildSpawnerCommands, star: &Handle<Image>, bits: u8, size: f32) {
    p.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(size * 0.15), ..default() }).with_children(|r| {
        for i in 0..STARS {
            r.spawn(star_icon(star, bits >> i & 1 == 1, size));
        }
    });
}

fn star_icon(star: &Handle<Image>, lit: bool, size: f32) -> impl Bundle {
    (
        ImageNode { image: star.clone(), color: if lit { STAR } else { Color::srgba(1.0, 1.0, 1.0, 0.18) }, ..default() },
        Node { width: Val::Px(size), height: Val::Px(size), ..default() },
    )
}

pub fn button(
    p: &mut ChildSpawnerCommands,
    b: &B,
    icon: Icon,
    label: &str,
    action: Action,
    width: f32,
    primary: bool,
) {
    let bg = if primary { ACCENT } else { BTN };
    let fg = if primary { INK } else { LIGHT };
    p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(width),
            min_height: Val::Px(48.0),
            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            column_gap: Val::Px(11.0),
            margin: UiRect::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(bg),
        BorderRadius::all(Val::Px(14.0)),
    ))
    .with_children(|c| {
        c.spawn(b.icon(icon, 25.0, fg));
        c.spawn(b.text(label, fit(label, 22.0, width - 32.0 - 36.0), fg));
    });
}

fn sign(p: &mut ChildSpawnerCommands, b: &B, name: &str, action: Action, on: bool) {
    p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(260.0),
            height: Val::Px(62.0),
            margin: UiRect::all(Val::Px(6.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(if on { ACCENT } else { BTN }),
        BorderRadius::all(Val::Px(14.0)),
    ))
    .with_children(|c| {
        c.spawn(b.text(name, 26.0, if on { INK } else { LIGHT }));
    });
}

fn panel(p: &mut ChildSpawnerCommands, width: f32, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            width: Val::Px(width),
            max_width: Val::Percent(94.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            padding: UiRect::all(Val::Px(24.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(PANEL),
        BorderColor(EDGE),
        BorderRadius::all(Val::Px(22.0)),
        Interaction::default(),
    ))
    .with_children(f);
}

pub fn center_root(commands: &mut Commands, dim: bool) -> Entity {
    commands
        .spawn((
            UiRoot,
            // A tap beside the buttons does not reach whatever lies behind.
            if dim { FocusPolicy::Block } else { FocusPolicy::Pass },
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(if dim {
                Color::srgba(0.01, 0.01, 0.02, 0.55)
            } else {
                Color::NONE
            }),
            GlobalZIndex(if dim { 10 } else { 1 }),
        ))
        .id()
}

// ---------- building screens ----------

#[allow(clippy::too_many_arguments)]
fn rebuild_ui(
    mut commands: Commands,
    mut ui: ResMut<UiState>,
    roots: Query<Entity, With<UiRoot>>,
    font: Res<UiFont>,
    game: Res<Game>,
    progress: Res<Progress>,
    settings: Res<Settings>,
    adapter: Option<Res<RenderAdapterInfo>>,
    (server, icons): (Res<AssetServer>, Res<Icons>),
    (crew, crew_page, film): (Res<Crew>, Res<CrewPage>, Res<crate::film::Film>),
    (race, signs): (Res<Race>, Res<Signs>),
    mut last: Local<(usize, usize, bool)>,
) {
    // A level can finish loading after the screen for it was built.
    let here = (game.world, game.index, game.demo);
    if !ui.dirty && !settings.is_changed() && *last == here {
        return;
    }
    *last = here;
    ui.dirty = false;
    for e in roots.iter() {
        commands.entity(e).despawn();
    }
    let b = B { font: &font.0, icons: &icons };
    match ui.screen {
        Screen::Title => {
            let root = center_root(&mut commands, false);
            commands.entity(root).with_children(|p| {
                p.spawn((Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(28.0)),
                    ..default()
                },))
                    .with_children(|t| {
                        t.spawn((
                            b.text("Plumlings", 112.0, Color::WHITE),
                            TextShadow {
                                offset: Vec2::new(4.0, 6.0),
                                color: Color::srgba(0.1, 0.05, 0.25, 0.6),
                            },
                        ));
                        t.spawn((
                            b.text("Guide the plumlings home", 30.0, Color::WHITE),
                            TextShadow::default(),
                        ));
                    });
                if !ui.notice.is_empty() {
                    p.spawn((b.text(ui.notice.clone(), 18.0, GOLD), TextShadow::default(), Node { margin: UiRect::bottom(Val::Px(14.0)), ..default() }));
                }
                panel(p, 380.0, |q| {
                    button(q, &b, Icon::Play, "Play", Action::Play, 300.0, true);
                    let crew_label = match crew.new.len() {
                        0 => tr("My crew").to_string(),
                        n => say("My crew ({0} new)", &[&n]),
                    };
                    button(q, &b, Icon::Crew, &crew_label, Action::OpenCrew, 300.0, false);
                    button(q, &b, Icon::Help, "How to play", Action::OpenHelp, 300.0, false);
                    button(q, &b, Icon::Settings, "Settings", Action::OpenSettings, 300.0, false);
                    button(q, &b, Icon::Globe, "Language", Action::OpenLanguage, 300.0, false);
                    if !WEB {
                        button(q, &b, Icon::Quit, "Quit", Action::Quit, 300.0, false);
                    }
                });
            });
        }
        Screen::Crew => crew_page::build(&mut commands, &b, &crew, &progress, &settings, &crew_page),
        Screen::Worlds => {
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                p.spawn(b.text("Choose a world", 52.0, Color::WHITE));
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    margin: UiRect::vertical(Val::Px(20.0)),
                    ..default()
                })
                .with_children(|row| {
                    for w in 0..3 {
                        let open = progress.unlocked(&settings, w, 0);
                        row.spawn((
                            Button,
                            Action::World(w),
                            Node {
                                width: Val::Px(340.0),
                                height: Val::Px(400.0),
                                margin: UiRect::all(Val::Px(12.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::FlexEnd,
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            BorderColor(EDGE),
                            BorderRadius::all(Val::Px(20.0)),
                            ImageNode {
                                image: server.load(asset(&format!("sky/card{w}.jpg"))),
                                color: if open { Color::WHITE } else { Color::srgb(0.32, 0.33, 0.38) },
                                ..default()
                            },
                        ))
                        .with_children(|c| {
                            c.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::all(Val::Px(18.0)),
                                    row_gap: Val::Px(4.0),
                                    ..default()
                                },
                                BackgroundColor(PANEL),
                                BorderRadius::bottom(Val::Px(18.0)),
                            ))
                            .with_children(|c| {
                                c.spawn(b.text(WORLD_NAMES[w], 32.0, Color::WHITE));
                                let names: Vec<&str> = (0..3).map(|i| tr(CITIES[w * 3 + i].name)).collect();
                                c.spawn(b.text(names.join("  ·  "), 18.0, GOLD));
                                let status = if open {
                                    say("{0} of {1} complete", &[&progress.completed_in(w), &PER_WORLD])
                                } else {
                                    tr("Locked: finish the previous world").into()
                                };
                                c.spawn(b.text(status, 17.0, SOFT));
                                if open {
                                    c.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..default() }).with_children(|r| {
                                        r.spawn(star_icon(&race.star, true, 20.0));
                                        r.spawn(b.text(say("{0} of {1}", &[&progress.stars_in(w), &(game.levels[w].len() * STARS)]), 17.0, GOLD));
                                    });
                                }
                            });
                        });
                    }
                });
                let today = festival::today();
                p.spawn((
                    Button,
                    Action::World(EVENTS),
                    Node {
                        width: Val::Px(1068.0),
                        max_width: Val::Percent(94.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                        margin: UiRect::bottom(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(FEAST),
                    BorderColor(if FESTIVALS.iter().any(|f| f.is_on(today)) { ACCENT } else { EDGE }),
                    BorderRadius::all(Val::Px(18.0)),
                ))
                .with_children(|c| {
                    c.spawn(b.text("City events", 28.0, Color::WHITE));
                    c.spawn(b.text(festival::headline(today), 18.0, GOLD));
                });
                button(p, &b, Icon::Back, "Back", Action::ToTitle, 220.0, false);
            });
        }
        Screen::Levels => {
            let w = ui.world;
            let today = festival::today();
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                p.spawn(b.text(if w == EVENTS { tr("City events") } else { WORLD_NAMES[w] }, 52.0, Color::WHITE));
                if w == EVENTS {
                    p.spawn(b.text("One special level for each city's big day. Finish it while it is on, and it stays yours.", 19.0, SOFT));
                }
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    width: Val::Px(1100.0),
                    max_width: Val::Percent(96.0),
                    margin: UiRect::vertical(Val::Px(18.0)),
                    ..default()
                })
                .with_children(|grid| {
                    for i in 0..game.levels[w].len() {
                        let lv = &game.levels[w][i];
                        let open = progress.unlocked(&settings, w, i);
                        let done = progress.done[w][i];
                        let feast = w == EVENTS;
                        let landmark = !feast && i >= CLASSIC;
                        let bg = if feast && open {
                            FEAST
                        } else if feast {
                            Color::srgba(0.05, 0.02, 0.05, 0.74)
                        } else if landmark && open {
                            Color::srgba(0.16, 0.08, 0.30, 0.88)
                        } else if !open {
                            Color::srgba(0.02, 0.02, 0.03, 0.55)
                        } else {
                            PANEL
                        };
                        grid.spawn((
                            Button,
                            Action::Level(w, if open { i } else { 99 }),
                            Node {
                                width: Val::Px(if feast { 330.0 } else { 196.0 }),
                                height: Val::Px(142.0),
                                margin: UiRect::all(Val::Px(8.0)),
                                padding: UiRect::all(Val::Px(14.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                border: UiRect::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(bg),
                            BorderColor(if done { ACCENT } else { EDGE }),
                            BorderRadius::all(Val::Px(16.0)),
                        ))
                        .with_children(|c| {
                            let ink = if open { LIGHT } else { SOFT.with_alpha(if w == EVENTS { 0.9 } else { 0.6 }) };
                            let city = tr(CITIES[city_of(w, i)].name);
                            let head = if feast { format!("{city}  ·  {}", tr(FESTIVALS[i].name)) } else if landmark { say("Landmark  {0}", &[&city]) } else { format!("{}-{}  {city}", w + 1, i + 1) };
                            let room = if feast { 299.0 } else { 165.0 };
                            c.spawn(b.text(
                                head.as_str(),
                                fit(&head, 17.0, room),
                                if done { GOLD } else { ink },
                            ));
                            c.spawn(b.text(lv.name.clone(), if width(shown(&lv.name)) * 22.0 > room { 17.0 } else { 22.0 }, ink));
                            let s = if feast && progress.best[w][i].is_none() {
                                festival::when(&FESTIVALS[i], today)
                            } else if !open {
                                if feast { festival::when(&FESTIVALS[i], today) } else { tr("Locked").to_string() }
                            } else if let Some(best) = progress.best[w][i] {
                                say("Best {0}/{1}", &[&best, &lv.count])
                            } else {
                                say("Save {0} of {1}", &[&lv.need, &lv.count])
                            };
                            let s = if open && lv.tough && !(feast && progress.best[w][i].is_none()) { format!("{s}  {}", tr("Very hard")) } else { s };
                            c.spawn(b.text(s.as_str(), fit(&s, 16.0, room), ink));
                            if open {
                                stars(c, &race.star, progress.star_bits(w, i), 20.0);
                            }
                        });
                    }
                });
                button(p, &b, Icon::Back, "Back", Action::ToWorlds, 220.0, false);
            });
        }
        Screen::Play if ui.overlay == Overlay::Film => {}
        Screen::Play => build_hud(&mut commands, &b, &game, &race, progress.star_bits(game.world, game.index)),
    }

    match ui.overlay {
        Overlay::None | Overlay::Film => {}
        Overlay::Pause => {
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                panel(p, 380.0, |q| {
                    q.spawn(b.text("Paused", 44.0, Color::WHITE));
                    button(q, &b, Icon::Play, "Resume", Action::Resume, 300.0, true);
                    button(q, &b, Icon::Restart, "Restart level", Action::Restart, 300.0, false);
                    if race.ghost.is_some() {
                        button(q, &b, Icon::Ghost, if settings.ghost { tr("Ghost: on") } else { tr("Ghost: off") }, Action::Ghost, 300.0, false);
                    }
                    button(q, &b, Icon::Help, "How to play", Action::OpenHelp, 300.0, false);
                    button(q, &b, Icon::Settings, "Settings", Action::OpenSettings, 300.0, false);
                    button(q, &b, Icon::Globe, "Language", Action::OpenLanguage, 300.0, false);
                    button(
                        q,
                        &b,
                        Icon::Levels,
                        "Level select",
                        Action::World(game.world),
                        300.0,
                        false,
                    );
                    button(q, &b, Icon::Home, "Main menu", Action::ToTitle, 300.0, false);
                });
            });
        }
        Overlay::Results => {
            let sim = &game.sim;
            let ok = sim.success();
            let last = next_level(&game).is_none();
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                panel(p, 460.0, |q| {
                    let title = if ok { tr("Home sweet home!") } else { tr("Not quite") };
                    q.spawn(b.text(
                        title,
                        fit(title, 46.0, 410.0),
                        if ok { GOLD } else { Color::WHITE },
                    ));
                    let saved = say("You saved {0} of {1}. You needed {2}.", &[&sim.saved, &sim.level.count, &sim.level.need]);
                    q.spawn(b.text(
                        saved.as_str(),
                        fit(&saved, 22.0, 410.0),
                        LIGHT,
                    ));
                    if let (true, Some(out)) = (ok, race.result) {
                        q.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(18.0), margin: UiRect::vertical(Val::Px(10.0)), ..default() }).with_children(|r| {
                            for i in 0..STARS {
                                let lit = out.stars >> i & 1 == 1;
                                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, width: Val::Px(118.0), row_gap: Val::Px(4.0), ..default() }).with_children(|c| {
                                    c.spawn(star_icon(&race.star, lit, if i == 1 { 66.0 } else { 54.0 }));
                                    c.spawn(b.text(race.goal(i, &game).0, 16.0, if lit { GOLD } else { SOFT }));
                                });
                            }
                        });
                        if let Some(t) = out.time {
                            let line = match out.rival {
                                Some(r) => versus(t, r),
                                None => say("Your {0} is now the ghost to beat", &[&clock(t)]),
                            };
                            q.spawn((b.text(line, 18.0, hex("9fd4ff")), TextLayout::new_with_justify(JustifyText::Center)));
                        }
                    }
                    if sim.time_up {
                        q.spawn(b.text("Time ran out.", 20.0, hex("ffb0b0")));
                    }
                    for line in &crew.report {
                        q.spawn((b.text(line.clone(), 18.0, SOFT), TextLayout::new_with_justify(JustifyText::Center)));
                    }
                    let feast = game.world == EVENTS;
                    let city = city_of(game.world, game.index);
                    let got = (crate::story::restored(&progress, city) * 100.0).round();
                    if feast && ok {
                        q.spawn(b.text("This level now stays open all year.", 18.0, GOLD));
                    }
                    if got > 0.0 && !feast {
                        q.spawn(b.text(say("{0} has {1}% of its colour back.", &[&tr(CITIES[city].name), &got]), 18.0, GOLD));
                    }
                    q.spawn(Node {
                        height: Val::Px(14.0),
                        ..default()
                    });
                    if !ok {
                        button(q, &b, Icon::Rewind, "Rewind", Action::UndoFail, 320.0, true);
                    }
                    if ok && !last {
                        button(q, &b, Icon::Next, "Next level", Action::Next, 320.0, true);
                    }
                    if ok && last && !feast {
                        q.spawn(b.text(
                            "You finished every world. Thanks for playing!",
                            20.0,
                            GOLD,
                        ));
                    }
                    if !ok && sim.level.tough {
                        button(q, &b, Icon::Bulb, "Show me how", Action::Coach, 320.0, false);
                    }
                    button(q, &b, Icon::Comic, "Share as a comic", Action::Film, 320.0, false);
                    if let Some(line) = &film.note {
                        q.spawn((b.text(line.clone(), 16.0, GOLD), TextLayout::new_with_justify(JustifyText::Center)));
                    }
                    if ok && !crew.new.is_empty() {
                        button(q, &b, Icon::Shirt, "Dress up my crew", Action::OpenCrew, 320.0, false);
                    }
                    button(q, &b, Icon::Restart, "Try again", Action::Restart, 320.0, false);
                    button(
                        q,
                        &b,
                        Icon::Levels,
                        "Level select",
                        Action::World(game.world),
                        320.0,
                        false,
                    );
                });
            });
        }
        Overlay::Story => {
            let root = center_root(&mut commands, true);
            let (title, body) = ui.pages.front().cloned().unwrap_or_default();
            let ink = Color::srgb(0.03, 0.02, 0.06);
            commands.entity(root).with_children(|p| {
                p.spawn((
                    Node {
                        width: Val::Px(640.0),
                        max_width: Val::Percent(92.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        padding: UiRect::all(Val::Px(30.0)),
                        border: UiRect { bottom: Val::Px(9.0), right: Val::Px(7.0), ..UiRect::all(Val::Px(4.0)) },
                        row_gap: Val::Px(14.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.99, 0.95, 0.85)),
                    BorderColor(ink),
                    Transform::from_rotation(Quat::from_rotation_z(-0.008)),
                    Interaction::default(),
                ))
                .with_children(|q| {
                    q.spawn(b.text(title, 36.0, ink));
                    q.spawn(b.text(body, 22.0, Color::srgb(0.16, 0.12, 0.24)));
                    q.spawn(Node { width: Val::Percent(100.0), justify_content: JustifyContent::FlexEnd, ..default() }).with_children(|r| {
                        button(r, &b, Icon::Next, if ui.pages.len() > 1 { tr("Turn the page") } else { tr("Go on") }, Action::TurnPage, 220.0, true);
                    });
                });
            });
        }
        Overlay::Language => {
            let root = center_root(&mut commands, true);
            let now = chosen(&settings);
            commands.entity(root).with_children(|p| {
                panel(p, 620.0, |q| {
                    q.spawn(b.icon(Icon::Globe, 46.0, Color::WHITE));
                    q.spawn(Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, margin: UiRect::vertical(Val::Px(12.0)), ..default() }).with_children(|r| {
                        for (i, l) in LANGS.iter().enumerate() {
                            // Each in its own letters, so everybody finds theirs.
                            let own = B { font: signs.0[i].as_ref().unwrap_or(&signs.1), icons: &icons };
                            sign(r, &own, l.name, Action::Speak(i), i == now);
                        }
                    });
                    button(q, &b, Icon::Back, "Back", Action::CloseOverlay, 220.0, false);
                });
            });
        }
        Overlay::Help => crate::help::build(&mut commands, &b, ui.room, ui.touch),
        Overlay::Settings => {
            let root = center_root(&mut commands, true);
            let gpu = adapter
                .map(|a| {
                    say("Running on: {0}", &[&format!("{} ({:?}, {:?})", a.name, a.device_type, a.backend)])
                })
                .unwrap_or_default();
            let restart_needed = settings.processor != ui.processor_at_start;
            let notice = ui.notice.clone();
            commands.entity(root).with_children(|p| {
                // One long list where there is height for it, two short ones beside each other elsewhere.
                let wide = ui.room.y < 900.0 && ui.room.x > 1300.0;
                panel(p, if wide { 1260.0 } else { 720.0 }, |q| {
                    q.spawn(b.text("Settings", 40.0, Color::WHITE));
                    let mut rows: Vec<(&str, String, Key)> = vec![
                        (tr("Christmas figures"), onoff(settings.christmas), Key::Christmas),
                        (tr("Zoom"), tr(ZOOMS[settings.zoom.min(ZOOMS.len() - 1)].0).into(), Key::Zoom),
                        (
                            tr("Display mode"),
                            DISPLAY_MODES[settings.display].into(),
                            Key::Display,
                        ),
                        (
                            tr("Render resolution"),
                            RESOLUTIONS[settings.resolution].0.into(),
                            Key::Resolution,
                        ),
                        (
                            tr("Graphics processor"),
                            PROCESSORS[settings.processor].into(),
                            Key::Processor,
                        ),
                        (
                            tr("Quality preset"),
                            PRESETS[settings.preset].into(),
                            Key::Preset,
                        ),
                        (tr("Shadows"), SHADOWS[settings.shadows].into(), Key::Shadows),
                        (
                            tr("Anti-aliasing"),
                            if WEB && settings.msaa == 1 {
                                "4× MSAA".into()
                            } else {
                                MSAA[settings.msaa].into()
                            },
                            Key::Msaa,
                        ),
                        (
                            tr("Scenery detail"),
                            LEVELS4[settings.detail].into(),
                            Key::Detail,
                        ),
                        (
                            tr("Particles"),
                            LEVELS4[settings.particles].into(),
                            Key::Particles,
                        ),
                        (tr("V-sync"), onoff(settings.vsync), Key::Vsync),
                        (tr("Hold 120 FPS"), onoff(settings.smooth), Key::Smooth),
                        (tr("Show FPS"), onoff(settings.show_fps), Key::Fps),
                        (
                            tr("Sound volume"),
                            format!("{}%", settings.volume * 10),
                            Key::Volume,
                        ),
                        (tr("Music volume"), format!("{}%", settings.music * 10), Key::Music),
                        (tr("Comic clips"), onoff(settings.clips), Key::Clips),
                        (tr("Unlock all levels"), onoff(settings.unlock_all), Key::Unlock),
                    ];
                    if WEB {
                        rows.retain(|r| !matches!(r.2, Key::Display | Key::Processor | Key::Vsync | Key::Clips));
                    }
                    let list = Node {
                        width: Val::Percent(100.0),
                        flex_direction: if wide { FlexDirection::Row } else { FlexDirection::Column },
                        column_gap: Val::Px(44.0),
                        margin: UiRect::vertical(Val::Px(if wide { 14.0 } else { 0.0 })),
                        ..default()
                    };
                    let half = if wide { rows.len().div_ceil(2) } else { rows.len() };
                    let column = || Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: if wide { Val::Px(0.0) } else { Val::Auto }, ..default() };
                    q.spawn(list).with_children(|l| {
                        for rows in rows.chunks(half) {
                            l.spawn(column()).with_children(|q| {
                                for (label, value, key) in rows {
                                    let key = *key;
                                    q.spawn(Node {
                                        flex_direction: FlexDirection::Row,
                                        width: Val::Percent(100.0),
                                        justify_content: JustifyContent::SpaceBetween,
                                        align_items: AlignItems::Center,
                                        margin: UiRect::vertical(Val::Px(1.0)),
                                        ..default()
                                    })
                                    .with_children(|r| {
                                        r.spawn(b.text(*label, 20.0, LIGHT));
                                        r.spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            align_items: AlignItems::Center,
                                            ..default()
                                        })
                                        .with_children(|v| {
                                            small(v, &b, "<", Action::Set(key, -1));
                                            v.spawn(Node {
                                                width: Val::Px(260.0),
                                                justify_content: JustifyContent::Center,
                                                ..default()
                                            })
                                            .with_children(|t| {
                                                t.spawn(b.text(value.as_str(), fit(value, 19.0, 252.0), Color::WHITE));
                                            });
                                            small(v, &b, ">", Action::Set(key, 1));
                                        });
                                    });
                                    #[cfg(not(target_arch = "wasm32"))]
                                    if key == Key::Clips {
                                        q.spawn(b.text(crate::codec::CREDIT, 14.0, SOFT));
                                    }
                                }
                            });
                        }
                    });
                    q.spawn(Node {
                        height: Val::Px(8.0),
                        ..default()
                    });
                    q.spawn(b.text(gpu, 15.0, SOFT));
                    if !notice.is_empty() {
                        q.spawn(b.text(notice, 15.0, GOLD));
                    }
                    if restart_needed {
                        q.spawn(b.text(
                            "The graphics processor changes after a restart.",
                            16.0,
                            GOLD,
                        ));
                    }
                    q.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|r| {
                        if restart_needed {
                            button(r, &b, Icon::Restart, "Restart now", Action::RestartApp, 220.0, false);
                        }
                        button(r, &b, Icon::Check, "Done", Action::CloseOverlay, 220.0, true);
                    });
                });
            });
        }
    }
}

fn onoff(b: bool) -> String {
    if b {
        tr("On").into()
    } else {
        tr("Off").into()
    }
}

fn small(p: &mut ChildSpawnerCommands, b: &B, label: &str, action: Action) {
    p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(40.0),
            height: Val::Px(34.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(BTN),
        BorderRadius::all(Val::Px(10.0)),
    ))
    .with_children(|c| {
        c.spawn(b.text(label, 20.0, LIGHT));
    });
}

/// How a skill button shows its picture and what is left of it, side by side.
fn tally() -> Node {
    Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..default() }
}

fn tool_size(label: &str) -> f32 {
    fit(label, 15.0, 74.0)
}

/// A button of the bottom bar, for a picture above a word. Its width holds the longest word it may show.
fn tool<'a>(row: &'a mut ChildSpawnerCommands, action: Action, bg: Color) -> EntityCommands<'a> {
    row.spawn((
        Button,
        action,
        Node {
            width: Val::Px(80.0),
            height: Val::Px(84.0),
            margin: UiRect::all(Val::Px(4.0)),
            border: UiRect::all(Val::Px(2.0)),
            row_gap: Val::Px(5.0),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(bg),
        BorderColor(Color::NONE),
        BorderRadius::all(Val::Px(14.0)),
    ))
}

fn build_hud(commands: &mut Commands, b: &B, game: &Game, race: &Race, had: u8) {
    let lv = game.level();
    commands
        .spawn((
            UiRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            },
            GlobalZIndex(1),
        ))
        .with_children(|root| {
            // Top bar.
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            })
            .with_children(|top| {
                top.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderColor(EDGE),
                    BorderRadius::all(Val::Px(16.0)),
                    Interaction::default(),
                ))
                .with_children(|t| {
                    t.spawn((
                        Hud::Title,
                        b.text(
                            format!("{}  {}", level_label(game), shown(&lv.name)),
                            26.0,
                            Color::WHITE,
                        ),
                    ));
                    t.spawn(b.text(CITIES[game.city].name, 17.0, GOLD));
                    if !game.demo {
                        t.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..default() }).with_children(|r| {
                            for i in 0..STARS {
                                r.spawn(star_icon(&race.star, had >> i & 1 == 1, 20.0));
                                r.spawn((Hud::Goal(i), Node { margin: UiRect::right(Val::Px(10.0)), ..default() }, b.text("", 17.0, LIGHT)));
                            }
                        });
                    }
                    t.spawn((Hud::Hint, b.text(lv.hint.clone(), 17.0, SOFT)));
                });
                top.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderColor(EDGE),
                    BorderRadius::all(Val::Px(16.0)),
                    Interaction::default(),
                ))
                .with_children(|t| {
                    t.spawn((Hud::Stats, b.text("", 24.0, Color::WHITE)));
                    if race.ghost.is_some() {
                        t.spawn((Hud::Race, b.text("", 17.0, hex("9fd4ff"))));
                    }
                    t.spawn((Hud::Fps, b.text("", 15.0, SOFT)));
                });
            });
            root.spawn((Node {
                justify_content: JustifyContent::Center,
                ..default()
            },))
                .with_children(|m| {
                    m.spawn((
                        Hud::Info,
                        b.text("", 22.0, Color::WHITE),
                        TextShadow::default(),
                    ));
                });
            // Bottom bar.
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(12.0)),
                ..default()
            })
            .with_children(|bar| {
                // A little wider than its buttons: rounding at some window sizes would push the last
                // one onto a new line, out of sight.
                let offered = lv.skills.iter().filter(|n| **n > 0).count() + (lv.ink > 0) as usize + lv.tough as usize;
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        width: Val::Px(640.0 + 100.0 * offered as f32),
                        max_width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderColor(EDGE),
                    BorderRadius::all(Val::Px(20.0)),
                    Interaction::default(),
                ))
                .with_children(|row| {
                    // Only what this level offers.
                    for (i, s) in Skill::ALL.iter().enumerate().filter(|(i, _)| lv.skills[*i] > 0) {
                        row.spawn((
                            Button,
                            Action::Skill(i),
                            Hud::SkillBtn(i),
                            Node {
                                width: Val::Px(92.0),
                                height: Val::Px(84.0),
                                margin: UiRect::all(Val::Px(4.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(skill_color(i)),
                            BorderColor(Color::NONE),
                            BorderRadius::all(Val::Px(14.0)),
                        ))
                        .with_children(|c| {
                            c.spawn(tally()).with_children(|t| {
                                t.spawn(b.icon(Icon::skill(i), 33.0, Color::WHITE));
                                t.spawn((Hud::Count(i), b.text("0", 27.0, Color::WHITE)));
                            });
                            let word = format!("{} {}", (i + 1) % 10, tr(s.name()));
                            c.spawn(b.text(word.as_str(), fit(&word, 15.0, 84.0), Color::WHITE));
                        });
                    }
                    if lv.ink > 0 {
                        row.spawn((
                            Button,
                            Action::Pen,
                            Hud::PenBtn,
                            Node {
                                width: Val::Px(92.0),
                                height: Val::Px(84.0),
                                margin: UiRect::all(Val::Px(4.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(PAPER),
                            BorderColor(Color::NONE),
                            BorderRadius::all(Val::Px(14.0)),
                        ))
                        .with_children(|c| {
                            c.spawn(tally()).with_children(|t| {
                                t.spawn(b.icon(Icon::Pen, 33.0, INK));
                                t.spawn((Hud::Ink, b.text("0", 27.0, INK)));
                            });
                            c.spawn(b.text("I Pen", 15.0, INK));
                        });
                    }
                    row.spawn(Node {
                        width: Val::Px(14.0),
                        ..default()
                    });
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn(b.text("Release", 14.0, LIGHT));
                        c.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|r| {
                            small(r, b, "-", Action::RateDown);
                            r.spawn(Node {
                                width: Val::Px(40.0),
                                justify_content: JustifyContent::Center,
                                ..default()
                            })
                            .with_children(|t| {
                                t.spawn((Hud::Rate, b.text("50", 20.0, Color::WHITE)));
                            });
                            small(r, b, "+", Action::RateUp);
                        });
                    });
                    for (icon, label, action, hud) in [
                        (Icon::Pause, "Pause", Action::Pause, Hud::PauseLbl),
                        (Icon::Fast, "Fast", Action::Fast, Hud::FastLbl),
                        (Icon::Bomb, "Burst all", Action::Nuke, Hud::NukeLbl),
                    ] {
                        let mut e = tool(row, action, BTN);
                        if hud == Hud::NukeLbl {
                            e.insert(Hud::NukeBtn);
                        }
                        e.with_children(|c| {
                            c.spawn((HudIcon(hud), b.icon(icon, 31.0, LIGHT)));
                            c.spawn((hud, b.text(label, tool_size(label), LIGHT)));
                        });
                    }
                    tool(row, Action::Rewind, BTN).insert(crate::rewind::RewindButton).with_children(|c| {
                        c.spawn(b.icon(Icon::Rewind, 31.0, LIGHT));
                        c.spawn(b.text("Rewind", tool_size("Rewind"), LIGHT));
                    });
                    // The hardest levels show how they are done, if asked.
                    if lv.tough {
                        tool(row, Action::Coach, GOLD).insert(Hud::CoachBtn).with_children(|c| {
                            c.spawn(b.icon(Icon::Bulb, 31.0, INK));
                            c.spawn(b.text("Hint", tool_size("Hint"), INK));
                        });
                    }
                    tool(row, Action::Menu, BTN).with_children(|c| {
                        c.spawn(b.icon(Icon::Menu, 31.0, LIGHT));
                        c.spawn(b.text("Menu", tool_size("Menu"), LIGHT));
                    });
                });
            });
        });
}

// ---------- per-frame HUD ----------

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_hud(
    game: Res<Game>,
    (pen, race): (Res<crate::pen::Pen>, Res<Race>),
    mut ui: ResMut<UiState>,
    time: Res<Time>,
    settings: Res<Settings>,
    diagnostics: Res<DiagnosticsStore>,
    mut texts: Query<(&Hud, &mut Text, &mut TextColor)>,
    mut btns: Query<(&Hud, &mut BorderColor, &mut BackgroundColor), Without<Text>>,
    icons: Res<Icons>,
    mut pictures: Query<(&HudIcon, &mut ImageNode)>,
) {
    if ui.nuke_armed > 0.0 {
        ui.nuke_armed -= time.delta_secs();
    }
    if ui.screen != Screen::Play {
        return;
    }
    let sim = &game.sim;
    let bursting = sim.bursting();
    let armed = !bursting && ui.nuke_armed > 0.0;
    for (h, mut image) in pictures.iter_mut() {
        let icon = match h.0 {
            Hud::PauseLbl if game.paused => Icon::Play,
            Hud::PauseLbl => Icon::Pause,
            Hud::FastLbl if game.fast => Icon::Normal,
            Hud::FastLbl => Icon::Fast,
            _ if bursting => Icon::Burst,
            _ if armed => Icon::Warning,
            _ => Icon::Bomb,
        };
        if image.image != *icons.get(icon) {
            image.image = icons.get(icon).clone();
        }
    }
    for (h, mut t, mut c) in texts.iter_mut() {
        match h {
            Hud::Stats => {
                let secs = sim.time_left_secs();
                t.0 = say("Out {0}   Home {1}/{2}   {3}", &[&sim.out(), &sim.saved, &sim.level.need, &format!("{}:{:02}", secs / 60, secs % 60)]);
                c.0 = if sim.saved >= sim.level.need {
                    GOLD
                } else {
                    Color::WHITE
                };
            }
            Hud::Goal(i) => {
                let (text, open) = race.goal(*i, &game);
                if t.0 != text {
                    t.0 = text;
                }
                c.0 = if open { LIGHT } else { SOFT.with_alpha(0.45) };
            }
            Hud::Race => {
                let text = race.standing(&game).filter(|_| settings.ghost).unwrap_or_default();
                if t.0 != text {
                    t.0 = text;
                }
            }
            Hud::Rate => t.0 = format!("{}", sim.rate),
            Hud::Ink => {
                t.0 = sim.ink.saturating_sub(pen.cost).to_string();
            }
            Hud::Count(i) => t.0 = format!("{}", sim.skills[*i]),
            Hud::PauseLbl => {
                t.0 = if game.paused {
                    tr("Play").into()
                } else {
                    tr("Pause").into()
                }
            }
            Hud::FastLbl => {
                t.0 = if game.fast {
                    tr("Normal").into()
                } else {
                    tr("Fast").into()
                }
            }
            Hud::NukeLbl => {
                t.0 = if bursting {
                    tr("Bursting").into()
                } else if armed {
                    tr("Sure?").into()
                } else {
                    tr("Burst all").into()
                }
            }
            Hud::Fps => {
                t.0 = if settings.show_fps {
                    diagnostics
                        .get(&FrameTimeDiagnosticsPlugin::FPS)
                        .and_then(|d| d.smoothed())
                        .map(|f| format!("{f:.0} fps"))
                        .unwrap_or_default()
                } else {
                    String::new()
                }
            }
            Hud::Hint => {
                if sim.tick > 20 * 20 {
                    t.0.clear();
                }
            }
            Hud::Info => {
                t.0 = if let Some((why, _)) = pen.complaint {
                    match why {
                        InkFail::Empty => tr("Nothing to draw on there"),
                        InkFail::NoInk => tr("The bottle is empty"),
                        InkFail::NoHold => tr("Ink needs something to hold on to"),
                    }
                    .into()
                } else if game.paused && !game.coached {
                    tr("Paused").into()
                } else {
                    String::new()
                };
            }
            _ => {}
        }
    }
    for (h, mut border, mut bg) in btns.iter_mut() {
        if *h == Hud::CoachBtn {
            border.0 = if game.coached { Color::WHITE } else { Color::NONE };
            bg.0 = GOLD.with_alpha(if game.coached { 1.0 } else { 0.8 });
        }
        if *h == Hud::NukeBtn {
            if bursting || armed {
                bg.0 = ALARM;
            } else if bg.0 == ALARM {
                bg.0 = BTN;
            }
        }
        if *h == Hud::PenBtn {
            border.0 = if game.pen { ACCENT } else { Color::NONE };
            bg.0 = PAPER.with_alpha(if game.pen { 1.0 } else if sim.ink > 0 { 0.75 } else { 0.3 });
        }
        if let Hud::SkillBtn(i) = h {
            let sel = game.selected.index() == *i && !game.pen;
            let base = skill_color(*i);
            let left = sim.skills[*i] > 0;
            border.0 = match (sel, left) {
                (true, _) => Color::WHITE,
                (false, true) => base,
                (false, false) => Color::srgba(1.0, 1.0, 1.0, 0.06),
            };
            bg.0 = match (sel, left) {
                (true, true) => base.with_alpha(0.85),
                (false, true) => base.with_alpha(0.32),
                _ => Color::srgba(1.0, 1.0, 1.0, 0.03),
            };
        }
    }
}

fn button_hover(mut q: Query<(&Interaction, &mut BackgroundColor, &Action), Changed<Interaction>>) {
    for (i, mut bg, a) in q.iter_mut() {
        if matches!(a, Action::Crew(_) | Action::CloseCrew | Action::Pen | Action::Coach | Action::Skill(_) | Action::World(_) | Action::Level(..)) {
            continue;
        }
        if bg.0 == ALARM {
            continue;
        }
        let primary = bg.0 == ACCENT || bg.0 == ACCENT_HOVER;
        bg.0 = match (i, primary) {
            (Interaction::Hovered, true) => ACCENT_HOVER,
            (Interaction::None, true) | (Interaction::Pressed, true) => ACCENT,
            (Interaction::Hovered, false) => BTN_HOVER,
            _ => BTN,
        };
    }
}

// ---------- actions ----------

#[allow(clippy::too_many_arguments)]
fn button_actions(
    q: Query<(&Interaction, &Action), Changed<Interaction>>,
    mut ui: ResMut<UiState>,
    mut game: ResMut<Game>,
    mut settings: ResMut<Settings>,
    progress: Res<Progress>,
    mut tape: ResMut<crate::rewind::Tape>,
    (mut load, mut film): (EventWriter<LoadLevel>, EventWriter<crate::film::MakeFilm>),
    mut sfx: EventWriter<PlaySfx>,
    mut exit: EventWriter<AppExit>,
    (mut crew, mut crew_page): (ResMut<Crew>, ResMut<CrewPage>),
) {
    for (i, a) in q.iter() {
        if *i != Interaction::Pressed {
            continue;
        }
        sfx.write(PlaySfx(Sfx::Click));
        match *a {
            Action::Play => {
                ui.screen = Screen::Worlds;
                ui.overlay = Overlay::None;
            }
            Action::OpenSettings => ui.overlay = Overlay::Settings,
            Action::OpenLanguage => ui.overlay = Overlay::Language,
            Action::Speak(i) => {
                settings.language = Some(LANGS[i].code.to_string());
                settings.save();
                ui.overlay = if ui.screen == Screen::Play { Overlay::Pause } else { Overlay::None };
            }
            Action::OpenHelp => {
                ui.help_from = ui.overlay;
                ui.overlay = Overlay::Help;
            }
            Action::Quit => {
                exit.write(AppExit::Success);
            }
            Action::ToTitle => {
                if ui.screen == Screen::Play {
                    load.write(LoadLevel {
                        world: game.world,
                        index: game.index,
                        demo: true,
                    });
                }
                ui.screen = Screen::Title;
                ui.overlay = Overlay::None;
            }
            Action::OpenCrew => {
                // Coming from a level, the way back leads to the level list.
                let back = if ui.screen == Screen::Play { Screen::Levels } else { ui.screen };
                if ui.screen == Screen::Play {
                    ui.world = game.world;
                    load.write(LoadLevel {
                        world: game.world,
                        index: game.index,
                        demo: true,
                    });
                }
                crew_page::open(&mut crew_page, &crew, back);
                ui.screen = Screen::Crew;
                ui.overlay = Overlay::None;
            }
            Action::CloseCrew => {
                ui.screen = crew_page.back;
                if !crew.new.is_empty() {
                    crew.new.clear();
                    crew.save();
                }
            }
            Action::Crew(what) => {
                if !crew_page::act(what, &mut crew_page, &mut crew, &progress) {
                    sfx.write(PlaySfx(Sfx::Denied));
                }
            }
            Action::ToWorlds => ui.screen = Screen::Worlds,
            Action::World(w) => {
                if w == EVENTS || progress.unlocked(&settings, w, 0) {
                    if ui.screen == Screen::Play {
                        load.write(LoadLevel {
                            world: game.world,
                            index: game.index,
                            demo: true,
                        });
                    }
                    ui.world = w;
                    ui.screen = Screen::Levels;
                    ui.overlay = Overlay::None;
                } else {
                    sfx.write(PlaySfx(Sfx::Denied));
                }
            }
            Action::Level(w, i) => {
                if i < PER_WORLD {
                    load.write(LoadLevel {
                        world: w,
                        index: i,
                        demo: false,
                    });
                    ui.screen = Screen::Play;
                    ui.overlay = Overlay::Help;
                    ui.help_from = Overlay::None;
                    // An event may well be the first level somebody plays.
                    let newcomer = if w == EVENTS { progress.done.iter().flatten().all(|d| !d) } else { w == 0 && i < 2 };
                    if progress.best[w][i].is_some() || !newcomer {
                        ui.overlay = Overlay::None;
                    }
                } else {
                    sfx.write(PlaySfx(Sfx::Denied));
                }
            }
            Action::Skill(i) => {
                game.selected = Skill::ALL[i];
                game.pen = false;
                continue;
            }
            Action::Pen => {
                game.pen = !game.pen;
                continue;
            }
            // Holding the button does the work, see rewind.rs.
            Action::Rewind => continue,
            Action::UndoFail => {
                ui.overlay = Overlay::None;
                game.sim.finished = false;
                game.recorded = false;
                // Time stands still until it runs backwards.
                game.winding = true;
                tape.auto = 8.0;
            }
            Action::Film => {
                film.write(crate::film::MakeFilm);
                continue;
            }
            Action::Coach => {
                game.coached = !game.coached || game.recorded;
                if !game.recorded {
                    continue;
                }
                load.write(LoadLevel {
                    world: game.world,
                    index: game.index,
                    demo: false,
                });
                ui.overlay = Overlay::None;
            }
            Action::TurnPage => {
                ui.pages.pop_front();
                if ui.pages.is_empty() {
                    ui.overlay = ui.after;
                }
                sfx.write(PlaySfx(Sfx::Page));
            }
            Action::RateDown | Action::RateUp | Action::Nuke if game.winding || game.sim.finished => continue,
            Action::RateDown => {
                let r = game.sim.rate as i32 - 5;
                game.sim.set_rate(r);
                continue;
            }
            Action::RateUp => {
                let r = game.sim.rate as i32 + 5;
                game.sim.set_rate(r);
                continue;
            }
            Action::Pause => {
                game.paused = !game.paused;
                continue;
            }
            Action::Fast => {
                game.fast = !game.fast;
                continue;
            }
            Action::Nuke => {
                if game.sim.bursting() {
                    // Already under way.
                } else if ui.nuke_armed > 0.0 {
                    game.sim.nuke();
                    ui.nuke_armed = 0.0;
                } else {
                    ui.nuke_armed = 2.0;
                }
                continue;
            }
            Action::Restart => {
                load.write(LoadLevel {
                    world: game.world,
                    index: game.index,
                    demo: false,
                });
                ui.screen = Screen::Play;
                ui.overlay = Overlay::None;
            }
            Action::Ghost => {
                settings.ghost = !settings.ghost;
                settings.save();
            }
            Action::Menu => ui.overlay = Overlay::Pause,
            Action::Resume => ui.overlay = Overlay::None,
            Action::Next => {
                if let Some((w, i)) = next_level(&game) {
                    load.write(LoadLevel {
                        world: w,
                        index: i,
                        demo: false,
                    });
                    ui.overlay = Overlay::None;
                }
            }
            Action::CloseOverlay => {
                ui.close();
                if ui.screen == Screen::Play && game.sim.finished && game.recorded {
                    ui.overlay = Overlay::Results;
                }
            }
            Action::Set(key, d) => {
                change_setting(&mut settings, key, d);
                settings.save();
            }
            Action::RestartApp => {
                settings.save();
                let ok = std::env::current_exe()
                    .ok()
                    .and_then(|exe| std::process::Command::new(exe).spawn().ok())
                    .is_some();
                if ok {
                    exit.write(AppExit::Success);
                } else {
                    ui.notice = tr("Could not restart automatically. Please reopen the game.").into();
                }
            }
        }
        ui.dirty = true;
    }
}

/// The ten classic levels lead to the landmarks, and those to the next world.
fn next_level(game: &Game) -> Option<(usize, usize)> {
    match (game.world, game.index + 1) {
        (EVENTS, _) => None,
        (w, i) if i < PER_WORLD => Some((w, i)),
        (w, _) if w < 2 => Some((w + 1, 0)),
        _ => None,
    }
}

/// What a level is called in short: its number, or the day it celebrates.
pub fn level_label(game: &Game) -> String {
    if game.world == EVENTS {
        format!("{}:", tr(FESTIVALS[game.index].name))
    } else {
        format!("{}-{}", game.world + 1, game.index + 1)
    }
}

fn cycle(v: usize, n: usize, d: i32) -> usize {
    ((v as i32 + d).rem_euclid(n as i32)) as usize
}

fn change_setting(s: &mut Settings, key: Key, d: i32) {
    let custom = |s: &mut Settings| s.preset = 4;
    match key {
        Key::Display => s.display = cycle(s.display, 3, d),
        Key::Resolution => s.resolution = cycle(s.resolution, RESOLUTIONS.len(), d),
        Key::Processor => {
            s.processor = cycle(s.processor, 4, d);
            if s.processor == 3 {
                // Software rendering is slow: suggest light settings.
                s.apply_preset(0);
                s.resolution = 1;
            }
        }
        Key::Preset => {
            let p = cycle(s.preset.min(3), 4, d);
            s.apply_preset(p);
        }
        Key::Shadows => {
            s.shadows = cycle(s.shadows, 4, d);
            custom(s)
        }
        Key::Msaa => {
            if WEB {
                s.msaa = if s.msaa == 0 { 2 } else { 0 };
            } else {
                s.msaa = cycle(s.msaa, 3, d);
            }
            custom(s)
        }
        Key::Detail => {
            s.detail = cycle(s.detail, 4, d);
            custom(s)
        }
        Key::Particles => {
            s.particles = cycle(s.particles, 4, d);
            custom(s)
        }
        Key::Vsync => s.vsync = !s.vsync,
        Key::Fps => s.show_fps = !s.show_fps,
        Key::Volume => s.volume = (s.volume as i32 + d).clamp(0, 10) as u32,
        Key::Christmas => s.christmas = !s.christmas,
        // Steps from far to close, without wrapping round.
        Key::Zoom => s.zoom = (s.zoom as i32 + d).clamp(0, ZOOMS.len() as i32 - 1) as usize,
        Key::Smooth => s.smooth = !s.smooth,
        Key::Music => s.music = (s.music as i32 + d).clamp(0, 10) as u32,
        Key::Clips => s.clips = !s.clips,
        Key::Unlock => s.unlock_all = !s.unlock_all,
    }
}
