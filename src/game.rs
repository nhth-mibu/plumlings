//! The 3D level scene: ground, scenery, camera, input and the fixed-tick simulation.

use crate::audio::{PlaySfx, Sfx};
use crate::figure::{animate_doomed, change_clothes, meshes_of, sync_walkers, wardrobe, Doomed, Wear, SCALE};
use crate::fx::{self, Fx, Particles, Rng};
use crate::library::asset;
use crate::look::*;
use crate::settings::{Progress, Settings};
use crate::terrain::{deck_mesh, liquid_key, liquid_mesh, Ground, MeshBuf, Rock};
use crate::ui::{Overlay, Screen, UiState};
use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::ImageLoaderSettings;
use bevy::gltf::{Gltf, GltfLoaderSettings, GltfMesh};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::pbr::{
    CascadeShadowConfigBuilder, DirectionalLightShadowMap, DistanceFog, FogFalloff, NotShadowCaster,
    NotShadowReceiver,
};
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::{NoFrustumCulling};
use bevy::window::PrimaryWindow;
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use plumlings_core::State;
use plumlings_core::*;
use plumlings_core::Event;

pub struct GamePlugin;

/// Everything that moves the level forward, before anything is drawn from it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Play;

/// What the player's hand does in the level. The buttons it may have hit are still there.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hand;

/// Stays when only the scenery is rebuilt.
#[derive(Component)]
pub struct Keep;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<LoadLevel>()
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .init_resource::<Packs>()
            .init_resource::<Skies>()
            .add_systems(Startup, setup_scene)
            .add_systems(Update, unpack_models)
            .add_systems(Update, warm_up.after(unpack_models).run_if(|| cfg!(target_arch = "wasm32")))
            .add_systems(
                Update,
                (
                    (
                        load_level,
                        tick_sim,
                        rebuild_terrain,
                        change_clothes,
                        sync_walkers,
                        animate_doomed,
                        animate_props,
                        fx::run_fx,
                        fx::move_debris,
                        fx::fade_flashes,
                        fx::ambient,
                    )
                        .chain()
                        .in_set(Play),
                    (
                        camera_input,
                        camera_apply,
                        fx::draw_particles,
                        pick_and_assign,
                        keyboard_play,
                        keep_smooth,
                        update_render_size,
                        apply_graphics,
                        ink_shade,
                    )
                        .chain()
                        .in_set(Hand),
                )
                    .chain(),
            );
    }
}

// ---------- resources & components ----------

#[derive(Event, Clone, Copy)]
pub struct LoadLevel {
    pub world: usize,
    pub index: usize,
    pub demo: bool,
}

#[derive(Resource)]
pub struct Game {
    pub levels: Vec<Vec<Level>>,
    pub sim: Sim,
    pub world: usize,
    pub index: usize,
    pub demo: bool,
    pub player: SolutionPlayer,
    pub fast: bool,
    pub paused: bool,
    pub acc: f32,
    pub selected: Skill,
    pub hovered: Option<usize>,
    pub liquid_dirty: bool,
    pub ground: Ground,
    pub built: Vec<(i32, i32)>,
    pub city: usize,
    /// The result is on screen.
    pub recorded: bool,
    /// Seconds since the level ended, while the last scenes play out.
    pub outro: f32,
    pub demo_wait: f32,
    pub demo_next: usize,
    pub decor_dirty: bool,
    /// The level that the built-in solution plays, by itself and without a trace in the saved files.
    pub autoplay: Option<(usize, usize)>,
    pub ticking: bool,
    /// The pen is out: dragging draws instead of picking a plumling.
    pub pen: bool,
    /// Time crawls while a stroke is being drawn.
    pub slow: bool,
    /// The picture hint is up.
    pub coached: bool,
    /// Time runs backwards.
    pub winding: bool,
    /// Time was turned back at least once in this try.
    pub rewound: bool,
    /// Lost plumlings that the rewind has brought back so far. They are ghosts until it stops.
    pub ghosts: HashSet<u32>,
    /// Ink, water or machinery changed since they were last drawn.
    pub works_dirty: bool,
    /// What happened in the last frame, for everyone who reacts to it.
    pub news: Vec<Event>,
    /// A recorded run on show, and its speed (0 to 1). Its moments take the place of `sim`.
    pub film: Option<(Replay, f32)>,
}

impl Game {
    pub fn level(&self) -> &Level {
        &self.levels[self.world][self.index]
    }
    /// The kind of ground: 0 meadow, 1 frost, 2 ember. For a city event that is not its place in the menu.
    pub fn land(&self) -> usize {
        self.level().world
    }
    pub fn autoplaying(&self) -> bool {
        self.autoplay == Some((self.world, self.index))
    }
    pub fn running(&self, ui: &UiState) -> bool {
        if self.demo {
            return true;
        }
        !self.paused && !self.winding && ui.overlay == Overlay::None && ui.screen == Screen::Play
    }
    pub fn running_any(&self) -> bool {
        self.ticking
    }
    /// Puts another moment of the same level on the stage. Cells that differ change over `secs`.
    pub fn jump(&mut self, to: Sim, secs: f32) {
        let old = std::mem::replace(&mut self.sim, to);
        self.acc = 0.0;
        self.hovered = None;
        self.liquid_dirty = true;
        self.works_dirty = true;
        for y in 0..old.h {
            for x in 0..old.w {
                if old.get(x, y) == self.sim.get(x, y) {
                    continue;
                }
                if self.ground.concerns(&self.sim, x, y) {
                    self.ground.change(&self.sim, x, y, secs);
                }
                if self.sim.get(x, y) == Cell::Brick {
                    self.built.push((x, y));
                }
            }
        }
    }
}

#[derive(Resource)]
pub struct RenderView {
    pub image: Handle<Image>,
    pub size: UVec2,
}

#[derive(Resource)]
pub struct CamRig {
    pub target: Vec3,
    pub goal_target: Vec3,
    pub dist: f32,
    pub goal_dist: f32,
    pub yaw: f32,
    pub goal_yaw: f32,
    pub pitch: f32,
    pub bounds: Vec2,
    /// Extra zoom for small screens (1.0 on desktop, ~0.55 on phones).
    pub small: f32,
    /// Shake energy, 0..1. Fades on its own.
    pub trauma: f32,
    /// Seconds into the opening view of the whole level; None once the camera has moved in.
    pub intro: Option<f32>,
    /// Zoom setting already worked into `goal_dist`.
    pub zoom: f32,
    /// Asks for a view of the whole level.
    pub survey: bool,
    /// Where the camera goes back to after that.
    pub before: Option<(Vec3, f32)>,
    /// The exact distance to stand at, whatever the shape of the window.
    pub fixed: Option<f32>,
}

/// How long a level shows itself whole, and how long moving in takes.
const INTRO_HOLD: f32 = 1.8;
const INTRO_EASE: f32 = 1.5;

impl CamRig {
    /// The whole level is on show and nothing moves yet.
    fn showing(&self) -> bool {
        self.intro.is_some_and(|t| t < INTRO_HOLD)
    }
    pub fn shake(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0).max(self.trauma);
    }
}

#[derive(Component)]
pub struct MainCam;
#[derive(Component)]
pub struct Sun;
#[derive(Component)]
pub struct LevelEntity;
#[derive(Component)]
struct GroundChunk(Rock, (i32, i32));
#[derive(Component)]
struct Deck {
    cell: (i32, i32),
    t: f32,
}
#[derive(Component)]
struct RimLight;
#[derive(Component)]
struct Matte;
#[derive(Component)]
struct HazardSurface(u64);
#[derive(Component)]
struct Spin(f32);
#[derive(Component)]
struct Bob {
    base: f32,
    amp: f32,
    speed: f32,
}
#[derive(Component)]
struct Decor(i32, i32);
#[derive(Component)]
pub struct HoverRing;
#[derive(Resource, Default)]
pub struct VisMap(pub HashMap<u32, Entity>);

/// Where each walker (by index) is drawn this frame, for precise picking.
#[derive(Resource, Default)]
pub struct VisPos(pub HashMap<usize, Vec3>);

#[derive(Resource, Default)]
pub struct TouchState {
    start: Vec2,
    start_time: f32,
    moved: bool,
    on_ui: bool,
    last: Vec2,
    pinch: Option<f32>,
    pub tap: Option<Vec2>,
}

/// Model files on their way, with the meshes they will fill, in file order.
/// Asking the asset server for each mesh by name would read the whole file again for every one.
#[derive(Resource, Default)]
pub struct Packs(Vec<(Handle<Gltf>, Vec<Handle<Mesh>>)>);

/// City pictures seen so far. Browsers keep them, so going back to a city costs nothing.
#[derive(Resource, Default)]
pub struct Skies(HashMap<usize, Handle<Image>>);

/// Meshes and materials shared by everything in the scene.
#[derive(Resource)]
pub struct Kit {
    pub parts: Vec<Handle<Mesh>>,
    fine: Vec<Handle<Mesh>>,
    light: Vec<Handle<Mesh>>,
    /// Garments, hats and faces; `wardrobe` says by name who wears which.
    pub cast: Vec<Handle<Mesh>>,
    cast_fine: Vec<Handle<Mesh>>,
    cast_light: Vec<Handle<Mesh>>,
    pub wardrobe: Vec<(&'static str, Wear)>,
    plants: Vec<Handle<Mesh>>,
    pub lines: Handle<Mesh>,
    /// Something to stand on.
    pub disc: Handle<Mesh>,
    pub blanket: Handle<Mesh>,
    deck: Handle<Mesh>,
    quad: Handle<Mesh>,
    torus: Handle<Mesh>,
    pub jersey: Handle<DetailMaterial>,
    pub sleeve: Handle<DetailMaterial>,
    pub denim: Handle<DetailMaterial>,
    pub skin: Handle<DetailMaterial>,
    pub hair: Handle<DetailMaterial>,
    /// Moulded plastic: the hard hat.
    pub shell: Handle<DetailMaterial>,
    pub leather: Handle<DetailMaterial>,
    pub canvas: Handle<DetailMaterial>,
    pub gear: Handle<DetailMaterial>,
    pub nylon: Handle<DetailMaterial>,
    pub oak: Handle<DetailMaterial>,
    pub cord: Handle<StandardMaterial>,
    earth: [Handle<DetailMaterial>; 3],
    pub rock: [Handle<DetailMaterial>; 3],
    steel: Handle<DetailMaterial>,
    stone: Handle<DetailMaterial>,
    plant: Handle<DetailMaterial>,
    ice: Handle<StandardMaterial>,
    ember: Handle<StandardMaterial>,
    lamp_glass: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    /// The blue cut-outs of an earlier run, see `race`.
    pub ghost: Handle<StandardMaterial>,
    pub water: [Handle<LiquidMaterial>; 3],
    pub mattes: Handle<Backdrop>,
}

/// Order of the meshes in plumling.glb (see PARTS in tools/bake/figure.py).
impl Kit {
    pub const TORSO: usize = 0;
    pub const PELVIS: usize = 1;
    pub const HEAD: usize = 2;
    pub const HAIR: usize = 3;
    pub const EYES: usize = 4;
    pub const GASP: usize = 5;
    pub const BROWS: usize = 6;
    pub const UPPER_ARM: usize = 7;
    pub const FOREARM: usize = 8;
    pub const THIGH: usize = 9;
    pub const SHIN: usize = 10;
    pub const BOOT: usize = 11;
    pub const HELMET: usize = 12;
    pub const PICKAXE: usize = 13;
    pub const DRILL: usize = 14;
    pub const HAMMER: usize = 15;
    pub const AXE: usize = 16;
    pub const PLANK: usize = 17;
    pub const DYNAMITE: usize = 18;
    pub const PACK: usize = 19;
    pub const ROPE: usize = 20;
    pub const CANOPY: usize = 21;
    pub const ROCK: usize = 22;
    const ARCH: usize = 25;
    const HATCH: usize = 26;
    pub const SAD: usize = 27;
    const COUNT: usize = 28;
}

/// Order of the meshes in foliage.glb.
#[derive(Clone, Copy)]
enum Plant {
    Oak,
    Birch,
    Fir,
    SnowTree,
    Charred,
    LawnA,
    LawnB,
    LawnC,
    FrostGrass,
    AshGrass,
    Ice,
    Ember,
    Lamp,
    LampGlass,
}
const PLANTS: usize = 14;

/// Rock colours near the surface and deep down, as multipliers on the baked texture.
fn rock_tint(world: usize) -> (Vec3, Vec3) {
    match world {
        0 => (Vec3::new(1.12, 1.04, 0.95), Vec3::new(0.52, 0.45, 0.42)),
        1 => (Vec3::new(1.0, 1.05, 1.08), Vec3::new(0.42, 0.58, 0.72)),
        _ => (Vec3::new(1.25, 1.12, 1.08), Vec3::new(0.60, 0.50, 0.52)),
    }
}

pub fn hex(s: &str) -> Color {
    Srgba::hex(s).map(Color::from).unwrap_or(Color::WHITE)
}

// ---------- setup ----------

pub const FOV: f32 = 34.0 * PI / 180.0;
/// Where the haze starts and where it hides everything.
const FOG: (f32, f32) = (40.0, 420.0);
const MATTE_ASPECT: f32 = 3840.0 / 1620.0;

#[allow(clippy::too_many_arguments)]
pub fn setup_scene(
    mut commands: Commands,
    server: Res<AssetServer>,
    surfaces: Res<Surfaces>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut details: ResMut<Assets<DetailMaterial>>,
    mut liquids: ResMut<Assets<LiquidMaterial>>,
    mut mattes: ResMut<Assets<Backdrop>>,
    mut images: ResMut<Assets<Image>>,
    settings: Res<Settings>,
    mut packs: ResMut<Packs>,
    mut ev: EventWriter<LoadLevel>,
) {
    let size = UVec2::new(1280, 720);
    let mut image = Image::new_fill(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let handle = images.add(image);
    commands.insert_resource(RenderView {
        image: handle.clone(),
        size,
    });
    commands.init_resource::<Smooth>();
    commands.init_resource::<Environment>();

    commands.spawn((
        MainCam,
        Camera3d::default(),
        Camera {
            hdr: true,
            target: RenderTarget::Image(handle.into()),
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            far: 700.0,
            ..default()
        }),
        Tonemapping::None,
        Msaa::Sample4,
        DistanceFog::default(),
        SpatialListener::new(6.0),
        Transform::from_xyz(20.0, 10.0, 40.0).looking_at(Vec3::new(20.0, 8.0, 0.0), Vec3::Y),
    ));
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            ..default()
        },
        // The interface has smooth edges of its own; this pass covers the whole window.
        Msaa::Off,
    ));

    commands.spawn((
        Sun,
        DirectionalLight {
            shadows_enabled: true,
            shadow_normal_bias: 1.2,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 34.0,
            maximum_distance: 90.0,
            ..default()
        }
        .build(),
        Transform::default(),
    ));
    // The low sun behind the skyline draws a bright edge around everything.
    // (WebGL has room for one sun only.)
    if !cfg!(target_arch = "wasm32") {
        commands.spawn((RimLight, DirectionalLight::default(), Transform::default()));
    }

    let mut load = |file: &str, n: usize| -> Vec<Handle<Mesh>> {
        let list: Vec<Handle<Mesh>> = (0..n).map(|_| meshes.reserve_handle()).collect();
        let pack = server.load_with_settings(asset(file), |s: &mut GltfLoaderSettings| {
            s.load_materials = RenderAssetUsages::empty();
            s.load_cameras = false;
            s.load_lights = false;
        });
        packs.0.push((pack, list.clone()));
        list
    };
    let light = load("models/plumling_lo.glb", Kit::COUNT);
    // Phones never use the heavy copy, so they do not download it.
    let fine = if cfg!(target_arch = "wasm32") { light.clone() } else { load("models/plumling.glb", Kit::COUNT) };
    let wardrobe = wardrobe();
    // The first of the hats to win follows the last Christmas figure.
    let garments = meshes_of(&wardrobe[..CITIES.len() * 2 + 6]);
    let hats = meshes_of(&wardrobe) - garments;
    let mut cast_light = load("models/cast_lo.glb", garments);
    cast_light.extend(load("models/hats_lo.glb", hats));
    let cast_fine = if cfg!(target_arch = "wasm32") {
        cast_light.clone()
    } else {
        let mut fine = load("models/cast.glb", garments);
        fine.extend(load("models/hats.glb", hats));
        fine
    };
    let plants = load("models/foliage.glb", PLANTS);

    let plain = |c: &str, rough: f32, metal: f32| StandardMaterial {
        base_color: hex(c),
        perceptual_roughness: rough,
        metallic: metal,
        ..default()
    };
    let two_sided = |m: StandardMaterial| StandardMaterial {
        double_sided: true,
        cull_mode: None,
        ..m
    };
    let mut d = |l: Look| details.add(l.build(&surfaces));
    let cloth = |c: &str, s: Surf, scale: f32, gain: f32| Look {
        base: StandardMaterial { reflectance: 0.28, ..plain(c, 0.9, 0.0) },
        side: Some(s),
        scale,
        bump: 0.55,
        rough: (0.98, 0.82),
        gain,
        ..default()
    };
    let jersey = d(cloth("ffffff", Surf::Jersey, 11.0, 1.55));
    let sleeve = d(Look { glow: Vec4::new(0.0, 0.0, 0.0, 0.02), ..cloth("ffffff", Surf::Jersey, 11.0, 1.55) });
    let denim = d(cloth("2f5cc4", Surf::Denim, 13.0, 2.1));
    let canvas = d(cloth("ffffff", Surf::Denim, 16.0, 2.0));
    let nylon = d(Look {
        base: two_sided(StandardMaterial { diffuse_transmission: 0.55, ..plain("ffffff", 0.55, 0.0) }),
        side: Some(Surf::Jersey),
        scale: 2.2,
        bump: 0.12,
        rough: (0.62, 0.5),
        gain: 1.45,
        ..default()
    });
    let skin = d(Look {
        base: StandardMaterial { reflectance: 0.42, ..plain("ffffff", 0.5, 0.0) },
        side: Some(Surf::Skin),
        scale: 14.0,
        bump: 0.16,
        rough: (0.62, 0.42),
        gain: 1.12,
        glow: Vec4::new(0.0, 0.0, 0.0, 0.16),
        ..default()
    });
    let hair = d(Look {
        base: StandardMaterial { reflectance: 0.55, ..plain("ffffff", 0.45, 0.0) },
        side: Some(Surf::Hair),
        scale: 9.0,
        bump: 0.75,
        rough: (0.62, 0.34),
        gain: 2.1,
        ..default()
    });
    let leather = d(Look {
        base: plain("ffffff", 0.5, 0.0),
        side: Some(Surf::Leather),
        scale: 12.0,
        bump: 0.45,
        rough: (0.7, 0.38),
        gain: 1.55,
        ..default()
    });
    let shell = d(Look {
        base: StandardMaterial { reflectance: 0.55, clearcoat: 0.6, clearcoat_perceptual_roughness: 0.2, ..plain("ffffff", 0.38, 0.0) },
        ..default()
    });
    let gear = d(Look {
        base: StandardMaterial { reflectance: 0.6, ..plain("ffffff", 0.35, 0.15) },
        side: Some(Surf::Leather),
        scale: 5.0,
        bump: 0.12,
        rough: (0.5, 0.26),
        gain: 1.5,
        ..default()
    });
    let oak = d(Look {
        base: StandardMaterial { reflectance: 0.35, ..plain("fff4e6", 0.7, 0.0) },
        side: Some(Surf::Oak),
        scale: 0.5,
        bump: 0.8,
        rough: (0.92, 0.6),
        gain: 1.35,
        ..default()
    });
    let steel = d(Look {
        base: StandardMaterial { reflectance: 0.6, ..plain("e8ecf2", 0.4, 0.85) },
        side: Some(Surf::Steel),
        scale: 0.5,
        bump: 0.6,
        rough: (0.75, 0.30),
        gain: 1.7,
        ..default()
    });
    let stone = d(Look {
        base: plain("fff8ea", 0.8, 0.0),
        side: Some(Surf::Limestone),
        scale: 0.62,
        bump: 0.8,
        rough: (0.95, 0.72),
        gain: 1.35,
        ..default()
    });
    let plant = d(Look {
        base: two_sided(StandardMaterial { diffuse_transmission: 0.35, reflectance: 0.25, ..plain("ffffff", 0.75, 0.0) }),
        sway: 0.17,
        ..default()
    });
    let ground = |w: usize, top: bool| {
        let (side, cover, scale, bump, rough, gain, refl) = match w {
            0 => (Surf::Soil, Surf::Turf, 0.40, 1.05, (0.98, 0.80), 1.35, 0.3),
            1 => (Surf::Ice, Surf::Snow, 0.32, 0.55, (0.55, 0.12), 0.95, 0.65),
            _ => (Surf::Basalt, Surf::Ash, 0.42, 1.15, (0.95, 0.50), 1.9, 0.45),
        };
        Look {
            base: StandardMaterial { reflectance: refl, ..plain("ffffff", 0.9, 0.0) },
            side: Some(side),
            top: top.then_some(cover),
            scale: if top { scale } else { 1.0 },
            bump,
            rough,
            gain: if top { gain } else { gain * 0.9 },
            glow: if w == 2 && top { Vec4::new(2.6, 0.42, 0.03, 0.0) } else { Vec4::ZERO },
            ..default()
        }
    };
    let earth = [0, 1, 2].map(|w| d(ground(w, true)));
    let rock = [0, 1, 2].map(|w| d(ground(w, false)));

    let mut liquid = |c: &str, a: f32, lava: bool| {
        liquids.add(LiquidMaterial {
            base: StandardMaterial {
                base_color: hex(c).with_alpha(a),
                reflectance: 0.6,
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
            extension: Liquid {
                kind: Vec4::new(lava as u8 as f32, 11.0, 0.0, 0.0),
                library: surfaces.array.clone(),
            },
        })
    };
    let water = [liquid("0f4a5c", 0.85, false), liquid("1d6f8c", 0.85, false), liquid("200a06", 1.0, true)];

    let ice = mats.add(StandardMaterial {
        base_color: hex("cfeeff").with_alpha(0.78),
        perceptual_roughness: 0.06,
        reflectance: 0.8,
        emissive: LinearRgba::rgb(0.02, 0.09, 0.14),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let ember = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.15,
        emissive: LinearRgba::rgb(2.8, 0.55, 0.05),
        ..default()
    });
    let glow = mats.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.86, 0.62, 1.0),
        base_color_texture: Some(images.add(soft_disc())),
        emissive: LinearRgba::BLACK,
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    let ring = mats.add(StandardMaterial {
        base_color: Color::linear_rgb(4.5, 3.6, 1.6),
        unlit: true,
        fog_enabled: false,
        ..default()
    });
    let kit = Kit {
        parts: if settings.detail >= 2 { fine.clone() } else { light.clone() },
        cast: if settings.detail >= 2 { cast_fine.clone() } else { cast_light.clone() },
        cast_fine,
        cast_light,
        wardrobe,
        fine,
        light,
        plants,
        lines: meshes.add(chute_lines()),
        disc: meshes.add(Cylinder::new(1.0, 1.0)),
        blanket: meshes.add(blanket()),
        deck: meshes.add(deck_mesh()),
        quad: meshes.add(Rectangle::new(1.0, 1.0)),
        torus: meshes.add(Torus::new(0.93, 1.0)),
        jersey,
        sleeve,
        denim,
        skin,
        hair,
        shell,
        leather,
        canvas,
        gear,
        nylon,
        oak,
        cord: mats.add(two_sided(plain("e8e2d2", 0.8, 0.0))),
        earth,
        rock,
        steel,
        stone,
        plant,
        ice,
        ember,
        lamp_glass: mats.add(StandardMaterial {
            base_color: Color::WHITE,
            emissive: LinearRgba::rgb(14.0, 8.4, 3.4),
            ..default()
        }),
        glow,
        ghost: mats.add(StandardMaterial {
            base_color_texture: Some(images.add(crate::race::poses())),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        }),
        water,
        mattes: mattes.add(Backdrop {
            matte: Handle::default(),
            look: Vec4::new(0.86, 0.0, 0.0, 0.0),
        }),
    };
    commands.spawn((
        Matte,
        Mesh3d(kit.quad.clone()),
        MeshMaterial3d(kit.mattes.clone()),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        HoverRing,
        Mesh3d(kit.torus.clone()),
        MeshMaterial3d(ring),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));
    commands.insert_resource(kit);
    commands.insert_resource(VisMap::default());
    commands.insert_resource(VisPos::default());
    commands.insert_resource(TouchState::default());
    commands.insert_resource(CamRig {
        target: Vec3::new(20.0, 8.0, 0.0),
        goal_target: Vec3::new(20.0, 8.0, 0.0),
        dist: 40.0,
        goal_dist: 40.0,
        yaw: 0.0,
        goal_yaw: 0.0,
        pitch: -0.15,
        bounds: Vec2::new(40.0, 20.0),
        small: 1.0,
        trauma: 0.0,
        intro: None,
        zoom: 1.0,
        survey: false,
        before: None,
        fixed: None,
    });
    let levels = whole_game();
    let sim = Sim::new(&levels[0][0]);
    let player = SolutionPlayer::new(&levels[0][0]);
    commands.insert_resource(Game {
        levels,
        ground: Ground::new(&sim),
        built: Vec::new(),
        city: 0,
        sim,
        world: 0,
        index: 0,
        demo: true,
        player,
        fast: false,
        paused: false,
        acc: 0.0,
        selected: Skill::Bridge,
        hovered: None,
        liquid_dirty: false,
        recorded: false,
        outro: 0.0,
        demo_wait: 0.0,
        demo_next: 10,
        decor_dirty: false,
        autoplay: None,
        ticking: false,
        pen: false,
        slow: false,
        coached: false,
        winding: false,
        rewound: false,
        ghosts: HashSet::default(),
        works_dirty: true,
        news: Vec::new(),
        film: None,
    });
    ev.write(LoadLevel {
        world: 0,
        index: 1,
        demo: true,
    });
}

/// Hands out the meshes of a model file once it has arrived, a few per frame.
fn unpack_models(mut packs: ResMut<Packs>, files: Res<Assets<Gltf>>, models: Res<Assets<GltfMesh>>, mut meshes: ResMut<Assets<Mesh>>) {
    let mut left = if cfg!(target_arch = "wasm32") { 12 } else { usize::MAX };
    packs.bypass_change_detection().0.retain_mut(|(file, list)| {
        let Some(gltf) = files.get(&*file) else { return true };
        while left > 0 {
            let Some(to) = list.pop() else { return false };
            left -= 1;
            let from = gltf.meshes.get(list.len()).and_then(|m| models.get(m)).and_then(|m| m.primitives.first());
            if let Some(mesh) = from.and_then(|p| meshes.remove(&p.mesh)) {
                meshes.insert(&to, mesh);
            }
        }
        !list.is_empty()
    });
}

/// Something drawn once behind the loading screen, too small to see.
#[derive(Component)]
struct WarmUp;

/// Browsers build a shader the first time it is drawn, and nothing answers meanwhile. This draws one
/// of everything while the loading screen is still up, then lets the page lift it.
fn warm_up(
    mut commands: Commands,
    packs: Res<Packs>,
    kit: Res<Kit>,
    rig: Res<CamRig>,
    tongue: Res<crate::lang::Tongue>,
    mut group: Query<(Entity, &mut Transform), With<WarmUp>>,
    mut frames: Local<u32>,
) {
    const LAST: u32 = 8;
    if !packs.0.is_empty() || !tongue.settled || *frames > LAST {
        return;
    }
    *frames += 1;
    for (e, mut tf) in group.iter_mut() {
        tf.translation = rig.target;
        if *frames == LAST {
            commands.entity(e).despawn();
        }
    }
    if *frames == LAST {
        #[cfg(target_arch = "wasm32")]
        if let Some(w) = web_sys::window() {
            let _ = js_sys::Reflect::set(&w, &"plumlingsReady".into(), &true.into());
        }
    }
    if *frames != 1 {
        return;
    }
    let mut detailed = vec![
        &kit.jersey, &kit.sleeve, &kit.denim, &kit.skin, &kit.hair, &kit.shell, &kit.leather, &kit.canvas, &kit.gear,
        &kit.nylon, &kit.oak, &kit.steel, &kit.stone, &kit.plant,
    ];
    detailed.extend(kit.earth.iter().chain(&kit.rock));
    let shapes = [&kit.parts[Kit::TORSO], &kit.plants[Plant::Oak as usize], &kit.lines];
    let plain = [
        (&kit.lines, &kit.cord),
        (&kit.plants[Plant::Ice as usize], &kit.ice),
        (&kit.plants[Plant::Ember as usize], &kit.ember),
        (&kit.plants[Plant::LampGlass as usize], &kit.lamp_glass),
        (&kit.quad, &kit.glow),
        (&kit.quad, &kit.ghost),
    ];
    commands
        .spawn((WarmUp, Transform::from_translation(rig.target).with_scale(Vec3::splat(1e-3)), Visibility::default()))
        .with_children(|p| {
            for mat in detailed {
                for mesh in shapes {
                    p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), NoFrustumCulling));
                }
            }
            for (mesh, mat) in plain {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), NoFrustumCulling));
            }
            for mat in &kit.water {
                p.spawn((Mesh3d(kit.lines.clone()), MeshMaterial3d(mat.clone()), NoFrustumCulling));
            }
        });
}

/// A round falloff for glows.
fn soft_disc() -> Image {
    const N: usize = 128;
    let mut data = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = ((x as f32 + 0.5) / N as f32 * 2.0 - 1.0, (y as f32 + 0.5) / N as f32 * 2.0 - 1.0);
            let k = (1.0 - (u * u + v * v).sqrt()).clamp(0.0, 1.0);
            let c = (k * k * (3.0 - 2.0 * k) * 255.0) as u8;
            data.extend_from_slice(&[c, c, c, c]);
        }
    }
    Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// A striped rescue blanket that sags in the middle, held at both ends of the x axis.
fn blanket() -> Mesh {
    const N: usize = 12;
    let mut b = MeshBuf::default();
    let at = |i: usize, k: usize| {
        let (u, v) = (i as f32 / N as f32 * 2.0 - 1.0, k as f32 / N as f32 * 2.0 - 1.0);
        let sag = (1.0 - u * u) * (1.0 - 0.55 * v * v);
        Vec3::new(u * 0.25, 0.012 - 0.075 * sag, 0.06 + v * 0.17)
    };
    for i in 0..N {
        let c = if (i / 2) % 2 == 0 { [0.85, 0.08, 0.07, 1.0] } else { [0.97, 0.94, 0.86, 1.0] };
        for k in 0..N {
            let q = [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)];
            b.quad(q, (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Y), c);
        }
    }
    b.into_mesh()
}

/// Parachute lines from the shoulder straps (y = 0) to the skirt (y = 1, radius 1).
fn chute_lines() -> Mesh {
    let mut b = MeshBuf::default();
    for i in 0..12 {
        let a = i as f32 / 12.0 * TAU;
        let top = Vec3::new(a.cos() * 0.97, 1.0, a.sin() * 0.97);
        let foot = Vec3::new(a.cos().signum() * 0.13, 0.0, a.sin() * 0.05);
        let along = (top - foot).normalize();
        for side in [along.cross(Vec3::Z).normalize(), along.cross(Vec3::X).normalize()] {
            let w = side * 0.007;
            b.quad([foot - w, foot + w, top + w, top - w], along.cross(side), [1.0; 4]);
        }
    }
    b.into_mesh()
}

// ---------- level loading ----------

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn load_level(
    mut commands: Commands,
    mut ev: EventReader<LoadLevel>,
    mut game: ResMut<Game>,
    old: Query<(Entity, Has<Keep>), With<LevelEntity>>,
    (server, mut skies, mut tape): (Res<AssetServer>, ResMut<Skies>, ResMut<crate::rewind::Tape>),
    (mut meshes, mut mattes): (ResMut<Assets<Mesh>>, ResMut<Assets<Backdrop>>),
    mut vis: ResMut<VisMap>,
    mut rig: ResMut<CamRig>,
    mut env: ResMut<Environment>,
    mut particles: ResMut<Particles>,
    mut cam: Query<(&mut DistanceFog, &mut Camera), With<MainCam>>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform, Has<Sun>)>,
    mut ambient: ResMut<AmbientLight>,
    settings: Res<Settings>,
    kit: Res<Kit>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    // A player's pick beats a demo reload sent in the same frame.
    let mut req: Option<LoadLevel> = None;
    for e in ev.read() {
        if req.is_none_or(|r| r.demo || !e.demo) {
            req = Some(*e);
        }
    }
    let decor_only = req.is_none() && game.decor_dirty;
    if req.is_none() && !decor_only {
        return;
    }
    game.decor_dirty = false;
    if let Some(r) = req {
        if r.world >= game.levels.len() || r.index >= game.levels[r.world].len() {
            return;
        }
        // Another try, another tape: nobody winds back into the level before.
        *tape = default();
        game.winding = false;
        game.ghosts.clear();
        // Trying again keeps the hint; another level starts without.
        game.coached &= !r.demo && (r.world, r.index) == (game.world, game.index);
        game.world = r.world;
        game.index = r.index;
        game.demo = r.demo;
        let lv = game.level().clone();
        game.sim = Sim::new(&lv);
        game.ground = Ground::new(&game.sim);
        game.player = SolutionPlayer::new(&lv);
        game.built.clear();
        game.paused = false;
        game.fast = false;
        game.acc = 0.0;
        game.recorded = false;
        game.rewound = false;
        game.outro = 0.0;
        game.hovered = None;
        game.pen = false;
        game.slow = false;
        game.works_dirty = true;
        game.news.clear();
        game.film = None;
        game.demo_wait = 0.0;
        if lv.skills[game.selected.index()] == 0 {
            if let Some(s) = Skill::ALL.iter().find(|s| lv.skills[s.index()] > 0) {
                game.selected = *s;
            }
        }
    }
    for (e, keep) in old.iter() {
        if !(keep && decor_only) {
            commands.entity(e).despawn();
        }
    }
    vis.0.clear();
    particles.clear();
    let lv = game.level().clone();
    let world = lv.world;

    // Camera framing.
    let (w, h) = (lv.w as f32, lv.h as f32);
    rig.bounds = Vec2::new(w, h);
    let fit_h = (h * 0.5) / (FOV * 0.5).tan();
    let ex = lv.entrance.0 as f32;
    let start_x = if game.demo {
        w * 0.5
    } else {
        (ex + 10.0).min(w * 0.5).max(ex)
    };
    if req.is_some() {
        // The view starts close to the entrance's ground level: figures come first.
        let short = windows
            .single()
            .map(|w| w.width().min(w.height()))
            .unwrap_or(900.0);
        let zoom = 0.6 + 0.4 * (1.0 - ((short - 420.0) / 380.0).clamp(0.0, 1.0));
        let start_y = if game.demo {
            h * 0.40
        } else {
            h * 0.42 + (lv.entrance.1 as f32 - 2.0 - h * 0.42) * zoom
        };
        rig.zoom = if game.demo { 1.0 } else { settings.zoom_factor() };
        rig.goal_dist = (fit_h * if game.demo { 0.66 } else { 0.58 }).clamp(18.0, 30.0) * rig.zoom;
        // Aim a little low, so the ground stays clear of the skill bar.
        rig.goal_target = Vec3::new(start_x, start_y - if game.demo { 0.0 } else { rig.goal_dist * 0.045 }, 0.0);
        rig.goal_yaw = if game.demo { -0.25 } else { 0.0 };
        rig.target = rig.goal_target + Vec3::new(-6.0, 3.0, 0.0);
        rig.dist = rig.goal_dist * 1.35;
        rig.yaw = rig.goal_yaw + 0.3;
        rig.trauma = 0.0;
        rig.before = None;
        rig.fixed = None;
        rig.intro = (!game.demo).then_some(0.0);
    }

    // The city: matte, sky light, sun and haze.
    let ci = city_of(game.world, game.index);
    let city = &CITIES[ci];
    game.city = ci;
    if let Some(m) = mattes.get_mut(&kit.mattes) {
        if !cfg!(target_arch = "wasm32") {
            skies.0.clear();
        }
        m.matte = skies.0.entry(ci).or_insert_with(|| {
            server.load_with_settings(asset(&format!("sky/{}.jpg", city.id)), |s: &mut ImageLoaderSettings| {
                s.asset_usage = RenderAssetUsages::RENDER_WORLD;
            })
        }).clone();
        m.look.x = 0.862;
    }
    env.city = ci;
    env.dirty = true;
    if let Ok((mut fog, mut view)) = cam.single_mut() {
        // Seen for a moment while the picture of the city is still loading.
        view.clear_color = ClearColorConfig::Custom(hex(city.haze));
        fog.color = hex(city.haze);
        fog.falloff = FogFalloff::Linear {
            start: FOG.0,
            end: FOG.1,
        };
    }
    for (mut light, mut tf, main) in suns.iter_mut() {
        let (dir, color, lux) = if main {
            (city.key, city.key_color, city.lux)
        } else {
            (city.rim, city.rim_color, city.rim_lux)
        };
        light.color = hex(color);
        light.illuminance = lux;
        let c = Vec3::new(w * 0.5, h * 0.4, 0.0);
        *tf = Transform::from_translation(c + compass(dir) * 60.0).looking_at(c, Vec3::Y);
    }
    // The sky's own light does the filling; this only covers the moment before it is ready.
    ambient.color = hex(city.haze);
    ambient.brightness = 60.0;

    // Ground, in chunks that are rebuilt on their own when something digs there.
    let (near, deep) = rock_tint(world);
    for c in game.ground.chunks() {
        for k in [Rock::Earth, Rock::Steel, Rock::Granite] {
            let mesh = game.ground.mesh(k, c, near, deep);
            let mat = match k {
                Rock::Earth => &kit.earth[world],
                Rock::Steel => &kit.steel,
                Rock::Granite => &kit.stone,
            };
            commands.spawn((
                LevelEntity,
                GroundChunk(k, c),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat.clone()),
                Transform::default(),
                NoFrustumCulling,
            ));
        }
    }
    commands.spawn((
        LevelEntity,
        HazardSurface(liquid_key(&game.sim, Cell::Hazard)),
        Mesh3d(meshes.add(liquid_mesh(&game.sim, Cell::Hazard))),
        MeshMaterial3d(kit.water[world].clone()),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
    for y in 0..lv.h {
        for x in 0..lv.w {
            if game.sim.get(x, y) == Cell::Brick {
                spawn_deck(&mut commands, &kit, (x, y), 1.0);
            }
        }
    }

    // Entrance: a riveted hatch that hangs in the air and drops walkers.
    let (ex, ey) = (lv.entrance.0 as f32 + 0.5, lv.entrance.1 as f32 + 3.0);
    commands
        .spawn((
            LevelEntity,
            Transform::from_xyz(ex, ey, 0.0).with_rotation(Quat::from_rotation_x(0.10)),
            Visibility::default(),
            Bob {
                base: ey,
                amp: 0.07,
                speed: 1.3,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(kit.parts[Kit::HATCH].clone()),
                MeshMaterial3d(kit.steel.clone()),
                Transform::from_scale(Vec3::new(0.80, 0.9, 0.80)),
            ));
            p.spawn((
                Mesh3d(kit.quad.clone()),
                MeshMaterial3d(kit.glow.clone()),
                Transform::from_xyz(0.0, -0.05, 0.0)
                    .with_rotation(Quat::from_rotation_x(-PI * 0.5))
                    .with_scale(Vec3::splat(1.9)),
                NotShadowCaster,
            ));
            p.spawn((
                PointLight {
                    color: hex("ffdca8"),
                    intensity: 160_000.0,
                    range: 9.0,
                    ..default()
                },
                Transform::from_xyz(0.0, -0.5, 0.5),
            ));
        });

    // Exit: a stone gate with warm light behind it.
    let (gx, gy) = (lv.exit.0 as f32 + 0.5, lv.exit.1 as f32);
    commands
        .spawn((LevelEntity, Transform::from_xyz(gx, gy, -0.62), Visibility::default()))
        .with_children(|p| {
            p.spawn((
                Mesh3d(kit.parts[Kit::ARCH].clone()),
                MeshMaterial3d(kit.stone.clone()),
                Transform::from_scale(Vec3::new(0.84, 0.80, 0.84)),
            ));
            for (s, z) in [(2.7, -0.30), (1.7, -0.22), (4.6, 0.30)] {
                p.spawn((
                    Mesh3d(kit.quad.clone()),
                    MeshMaterial3d(kit.glow.clone()),
                    Transform::from_xyz(0.0, 1.15, z).with_scale(Vec3::new(s * 0.8, s, 1.0)),
                    NotShadowCaster,
                    Spin(0.15),
                ));
            }
            p.spawn((
                PointLight {
                    color: hex("ffc880"),
                    intensity: 420_000.0,
                    range: 11.0,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.3, 1.1),
            ));
        });

    spawn_scenery(&mut commands, &game.sim, &lv, &kit, city, settings.detail);
}

fn spawn_deck(commands: &mut Commands, kit: &Kit, cell: (i32, i32), t: f32) {
    commands.spawn((
        LevelEntity,
        Deck { cell, t },
        Mesh3d(kit.deck.clone()),
        MeshMaterial3d(kit.oak.clone()),
        Transform::from_xyz(cell.0 as f32, cell.1 as f32 + if t < 1.0 { 0.9 } else { 0.0 }, 0.0),
    ));
}

/// Grass, trees, crystals and street lamps on the natural ground, clear of the walking lane.
fn spawn_scenery(commands: &mut Commands, sim: &Sim, lv: &Level, kit: &Kit, city: &City, detail: usize) {
    if detail == 0 {
        return;
    }
    let mut rng = Rng(0x9e37_79b9 ^ (lv.world as u32 * 977 + lv.index as u32 * 131 + 7));
    let density = [0.0, 0.07, 0.13, 0.17][detail.min(3)];
    let mut lamps = 0;
    let mut last_big = -10;
    for xi in 0..lv.w {
        for yi in 0..lv.h - 1 {
            if sim.get(xi, yi) != Cell::Earth || sim.get(xi, yi + 1) != Cell::Air {
                continue;
            }
            let (x, y) = (xi as f32 + 0.5, yi as f32 + 1.0);
            let mut put = |p: Plant, pos: Vec3, yaw: f32, s: Vec3| {
                let mat = match p {
                    Plant::Ice => None,
                    Plant::Ember => None,
                    _ => Some(kit.plant.clone()),
                };
                let mut e = commands.spawn((
                    LevelEntity,
                    Decor(xi, yi),
                    Mesh3d(kit.plants[p as usize].clone()),
                    Transform::from_translation(pos)
                        .with_rotation(Quat::from_rotation_y(yaw))
                        .with_scale(s),
                ));
                match (mat, p) {
                    (Some(m), _) => e.insert(MeshMaterial3d(m)),
                    (_, Plant::Ice) => e.insert(MeshMaterial3d(kit.ice.clone())),
                    _ => e.insert(MeshMaterial3d(kit.ember.clone())),
                };
                if matches!(p, Plant::LawnA | Plant::LawnB | Plant::LawnC | Plant::FrostGrass | Plant::AshGrass | Plant::Ice) {
                    e.insert(NotShadowCaster);
                }
            };
            // Ground cover on every cell.
            let flip = if rng.f() < 0.5 { 0.0 } else { PI };
            let cover = match lv.world {
                0 => [Plant::LawnA, Plant::LawnB, Plant::LawnC][(rng.f() * 3.0) as usize % 3],
                1 => Plant::FrostGrass,
                _ => Plant::AshGrass,
            };
            put(cover, Vec3::new(x, y - 0.02, 0.0), flip, Vec3::new(1.0, rng.r(0.8, 1.25), 1.0));
            // Bigger things stand at the back edge, never next to the gate or the hatch.
            let busy = (xi - lv.exit.0).abs() < 3 || (xi - lv.entrance.0).abs() < 2;
            // Nor where a landmark moves, or anything hangs overhead or walls it in.
            let busy = busy
                || sim.gizmos.iter().any(|g| g.prop != Prop::Wind && (g.x - 3..=g.x + g.w + 2).contains(&xi))
                || ((2..15).any(|k| sim.get(xi, yi + k).solid())
                        || [-1, 1].iter().all(|d| (1..5).any(|k| sim.get(xi + d * k, yi + 1).solid())));
            if busy || xi - last_big < 2 {
                continue;
            }
            let z = -rng.r(0.75, 1.0);
            let yaw = rng.f() * TAU;
            let roll = rng.f();
            let pick = rng.f();
            if roll < density {
                last_big = xi;
                let s = rng.r(1.7, 2.7);
                match lv.world {
                    0 => put(if pick < 0.5 { Plant::Oak } else { Plant::Birch }, Vec3::new(x, y, z), yaw, Vec3::splat(s)),
                    1 => match pick {
                        q if q < 0.55 => put(Plant::Fir, Vec3::new(x, y, z), yaw, Vec3::splat(s)),
                        q if q < 0.75 => put(Plant::SnowTree, Vec3::new(x, y, z), yaw, Vec3::splat(s)),
                        _ => put(Plant::Ice, Vec3::new(x, y, z), yaw, Vec3::splat(s * 0.55)),
                    },
                    _ => match pick {
                        q if q < 0.45 => put(Plant::Charred, Vec3::new(x, y, z), yaw, Vec3::splat(s)),
                        _ => put(Plant::Ember, Vec3::new(x, y, z), yaw, Vec3::splat(s * 0.45)),
                    },
                }
            } else if roll < density * 1.6 && lamps < 6 {
                last_big = xi;
                lamps += 1;
                put(Plant::Lamp, Vec3::new(x, y, z), 0.0, Vec3::splat(1.75));
                commands
                    .spawn((
                        LevelEntity,
                        Decor(xi, yi),
                        Mesh3d(kit.plants[Plant::LampGlass as usize].clone()),
                        MeshMaterial3d(kit.lamp_glass.clone()),
                        Transform::from_xyz(x, y, z).with_scale(Vec3::splat(1.75)),
                        NotShadowCaster,
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Mesh3d(kit.quad.clone()),
                            MeshMaterial3d(kit.glow.clone()),
                            Transform::from_xyz(0.0, 1.6, 0.06).with_scale(Vec3::splat(0.35 + 0.5 * city.night)),
                            NotShadowCaster,
                        ));
                        p.spawn((
                            PointLight {
                                color: hex("ffc37a"),
                                intensity: 60_000.0 + 220_000.0 * city.night,
                                range: 9.0,
                                ..default()
                            },
                            Transform::from_xyz(0.0, 1.6, 0.35),
                        ));
                    });
            }
        }
    }
    // Lava lights its surroundings.
    if lv.world == 2 {
        let mut x = 0;
        while x < lv.w {
            if let Some(y) = (0..lv.h).rev().find(|y| sim.get(x, *y) == Cell::Hazard) {
                commands.spawn((
                    LevelEntity,
                    PointLight {
                        color: hex("ff6a24"),
                        intensity: 520_000.0,
                        range: 10.0,
                        ..default()
                    },
                    Transform::from_xyz(x as f32 + 1.0, y as f32 + 1.4, 1.2),
                ));
                x += 4;
            } else {
                x += 1;
            }
        }
    }
}

/// Keeps the drawn ground in step with the simulation.
#[allow(clippy::too_many_arguments)]
fn rebuild_terrain(
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut chunks: Query<(&GroundChunk, &mut Mesh3d), Without<HazardSurface>>,
    mut hazard: Query<(&Mesh3d, &mut HazardSurface)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut decor: Query<(&Decor, &mut Visibility)>,
    decks: Query<(Entity, &Deck)>,
    kit: Res<Kit>,
    mut commands: Commands,
    mut held: Local<f32>,
) {
    let g = &mut *game;
    for cell in std::mem::take(&mut g.built) {
        spawn_deck(&mut commands, &kit, cell, 0.0);
    }
    // Crumbling is redrawn 60 times a second at most; phones get 25.
    *held += time.delta_secs().min(0.1) * if g.fast { 3.0 } else { 1.0 };
    if *held >= if cfg!(target_arch = "wasm32") { 0.04 } else { 0.016 } {
        let dirty = g.ground.advance(*held);
        *held = 0.0;
        if !dirty.is_empty() {
            let (near, deep) = rock_tint(g.land());
            for (c, mut m) in chunks.iter_mut() {
                if c.0 != Rock::Steel && dirty.contains(&c.1) {
                    m.0 = meshes.add(g.ground.mesh(c.0, c.1, near, deep));
                }
            }
        }
    }
    if !g.liquid_dirty {
        return;
    }
    g.liquid_dirty = false;
    // Pools that did not change keep their mesh.
    let key = liquid_key(&g.sim, Cell::Hazard);
    if let Ok((m, mut was)) = hazard.single_mut() {
        if was.0 != key {
            was.0 = key;
            if let Some(mesh) = meshes.get_mut(&m.0) {
                *mesh = liquid_mesh(&g.sim, Cell::Hazard);
            }
        }
    }
    // Plants stand while their ground does (rewinding brings both back).
    for (d, mut v) in decor.iter_mut() {
        let stands = g.sim.get(d.0, d.1).solid() && !g.sim.get(d.0, d.1 + 1).solid();
        v.set_if_neq(if stands { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (e, d) in decks.iter() {
        if g.sim.get(d.cell.0, d.cell.1) != Cell::Brick {
            commands.entity(e).despawn();
        }
    }
}

// ---------- simulation ----------

#[allow(clippy::too_many_arguments)]
fn tick_sim(
    time: Res<Time>,
    mut game: ResMut<Game>,
    mut ui: ResMut<UiState>,
    mut sfx: EventWriter<PlaySfx>,
    mut progress: ResMut<Progress>,
    mut kick: EventWriter<Fx>,
    mut load: EventWriter<LoadLevel>,
    rig: Res<CamRig>,
    doomed: Query<(), With<Doomed>>,
) {
    game.ticking = false;
    game.news.clear();
    let dt = time.delta_secs().min(0.1);
    if let Some((mut play, speed)) = game.film.take() {
        game.ticking = speed > 0.0;
        game.acc += dt * speed * TPS;
        while game.acc >= 1.0 && !play.done() {
            game.acc -= 1.0;
            play.step();
            let events = std::mem::take(&mut play.sim.events);
            game.sim = play.sim.clone();
            for e in events {
                handle_event(&mut game, &e, &mut kick, &mut sfx, false);
                game.news.push(e);
            }
        }
        game.acc = game.acc.min(1.0);
        game.film = Some((play, speed));
        return;
    }
    if game.demo && game.sim.finished && ui.screen != Screen::Play {
        game.demo_wait += dt;
        if game.demo_wait > 2.5 {
            let n = game.demo_next;
            game.demo_next = (n + 7) % (3 * PER_WORLD);
            load.write(LoadLevel {
                world: n / PER_WORLD,
                index: n % PER_WORLD,
                demo: true,
            });
        }
        return;
    }
    if !game.running(&ui) {
        return;
    }
    if !game.demo && game.sim.finished {
        if !game.recorded {
            finish(&mut game, &mut ui, &mut progress, &mut sfx, time.delta_secs().min(0.05), doomed.is_empty());
        }
        return;
    }
    game.outro = 0.0;
    game.ticking = true;
    if !game.demo && rig.showing() {
        return;
    }
    let speed = if game.slow { 0.15 } else if game.fast { 3.0 } else { 1.0 };
    game.acc += dt * speed * TPS;
    let mut steps = 0;
    while game.acc >= 1.0 && steps < 12 {
        game.acc -= 1.0;
        steps += 1;
        let g = &mut *game;
        if g.demo || g.autoplaying() {
            g.player.update(&mut g.sim);
        }
        g.sim.step();
        let events = std::mem::take(&mut g.sim.events);
        let quiet = g.demo;
        for e in events {
            handle_event(g, &e, &mut kick, &mut sfx, quiet);
            g.news.push(e);
        }
    }
    if game.acc > 1.0 {
        game.acc = 0.0;
    }
}

/// The level is over: lets blasts, tumbles and rubble play out, then shows the result.
fn finish(game: &mut Game, ui: &mut UiState, progress: &mut Progress, sfx: &mut EventWriter<PlaySfx>, dt: f32, quiet: bool) {
    let ok = game.sim.success();
    if game.outro == 0.0 {
        // Saved at once, in case the player leaves before the result is up.
        if !game.autoplaying() {
            progress.record(game.world, game.index, game.sim.saved, ok);
        }
    }
    game.outro += dt;
    // Whoever was lost in the last tick only appears a frame later. The limit is a safety net:
    // the longest send-off takes 2.4 seconds.
    let least = if game.sim.time_up { 0.15 } else { 0.8 };
    if game.outro < least || (!quiet && game.outro < 5.0) {
        game.ticking = true;
        return;
    }
    game.recorded = true;
    sfx.write(PlaySfx(if ok { Sfx::Win } else { Sfx::Lose }));
    ui.overlay = Overlay::Results;
    ui.dirty = true;
}

fn handle_event(g: &mut Game, e: &Event, kick: &mut EventWriter<Fx>, sfx: &mut EventWriter<PlaySfx>, quiet: bool) {
    match e {
        Event::CellChanged(x, y) => {
            // Blasts clear at once; dug cells crumble while the tool works (see Dug).
            if g.ground.concerns(&g.sim, *x, *y) {
                let sim = &g.sim;
                g.ground.change(sim, *x, *y, 0.09);
            }
            g.liquid_dirty = true;
            g.works_dirty = true;
        }
        Event::Placed(x, y) => {
            g.built.push((*x, *y));
            kick.write(Fx::Placed(cell_center(*x, *y)));
        }
        Event::Dug(x, y) => {
            let sim = &g.sim;
            g.ground.change(sim, *x, *y, 0.34);
            kick.write(Fx::Crumble(cell_center(*x, *y)));
        }
        Event::Spawned(_) | Event::Landed(_) => {}
        Event::Caught(id) => {
            if let Some(w) = g.sim.walkers.get(*id as usize) {
                kick.write(Fx::Land(Vec3::new(w.x as f32 + 0.5, w.y as f32 + 0.9, 0.3), 0.6));
            }
        }
        Event::Drawn(_) | Event::Tapped(_) | Event::Arrived(_) => g.works_dirty = true,
        Event::Smashed(x, y) => {
            kick.write(Fx::Crumble(cell_center(*x, *y)));
        }
        Event::Quenched(x, y) => {
            kick.write(Fx::Steam(cell_center(*x, *y)));
        }
        Event::Toppled(x, y, end) => {
            g.works_dirty = true;
            for k in 0..=(end - x).abs() / 3 {
                kick.write(Fx::Land(cell_center(*x + k * 3 * (end - x).signum(), *y), 1.0));
            }
            kick.write(Fx::Quake(cell_center(*end, *y)));
        }
        Event::Assigned { .. } => {
            if !quiet {
                sfx.write(PlaySfx(Sfx::Assign));
            }
        }
        Event::Saved(id) => {
            if let Some(w) = g.sim.walkers.get(*id as usize) {
                kick.write(Fx::Home(Vec3::new(w.x as f32 + 0.5, w.y as f32, 0.1)));
            }
        }
        Event::Exploded(x, y) => {
            kick.write(Fx::Boom(Vec3::new(*x as f32 + 0.5, *y as f32 + 0.8, 0.3)));
        }
        Event::Died { x, y, kind, .. } => {
            let p = Vec3::new(*x as f32 + 0.5, *y as f32, 0.2);
            match kind {
                Death::Hazard => {
                    kick.write(Fx::Splash(p + Vec3::Y * 0.8));
                    if !quiet {
                        sfx.write(PlaySfx(Sfx::Yelp));
                    }
                }
                Death::Splat => {
                    kick.write(Fx::Splat(p));
                }
                Death::Fell | Death::Burst => {
                    if !quiet {
                        sfx.write(PlaySfx(Sfx::Whee));
                    }
                }
            }
        }
    }
}

fn cell_center(x: i32, y: i32) -> Vec3 {
    Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 0.0)
}

/// Rope, planks and props that move on their own.
#[allow(clippy::type_complexity)]
fn animate_props(
    time: Res<Time>,
    mut spin: Query<(&Spin, &mut Transform), Without<Bob>>,
    mut bob: Query<(&Bob, &mut Transform), Without<Spin>>,
    mut decks: Query<(&mut Deck, &mut Transform), (Without<Spin>, Without<Bob>)>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs();
    for (s, mut tf) in spin.iter_mut() {
        tf.rotate_z(s.0 * dt);
    }
    for (b, mut tf) in bob.iter_mut() {
        tf.translation.y = b.base + (t * b.speed + b.base).sin() * b.amp;
    }
    // Fresh planks drop in, knock and settle.
    for (mut d, mut tf) in decks.iter_mut() {
        if d.t >= 1.0 {
            continue;
        }
        d.t = (d.t + dt * 1.9).min(1.0);
        let u = d.t;
        let h = if u < 0.32 { 0.85 * (1.0 - (u / 0.32).powi(2)) } else { 0.10 * ((u - 0.32) * 13.0).sin().abs() * (1.0 - u).powi(2) };
        tf.translation = Vec3::new(d.cell.0 as f32, d.cell.1 as f32 + h, 0.0);
        tf.rotation = Quat::from_rotation_x(h * 0.32) * Quat::from_rotation_z(h * 0.10);
    }
}

// ---------- camera ----------

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn camera_input(
    mut rig: ResMut<CamRig>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut motion: EventReader<MouseMotion>,
    mut wheel: EventReader<MouseWheel>,
    time: Res<Time>,
    game: Res<Game>,
    ui: Res<UiState>,
    touches: Res<Touches>,
    mut touch: ResMut<TouchState>,
    (ui_hits, buttons, window): (Query<&Interaction>, Query<(&ComputedNode, &GlobalTransform, &InheritedVisibility), With<Interaction>>, Query<&Window, With<PrimaryWindow>>),
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let in_play = ui.screen == Screen::Play && ui.overlay == Overlay::None;
    if !in_play {
        motion.clear();
        wheel.clear();
        // A finger still down when play resumes neither drags nor taps until it is lifted.
        touch.pinch = None;
        touch.on_ui = true;
        if game.demo && ui.screen != Screen::Crew {
            // Follow the crowd in the attract demo.
            let alive: Vec<f32> = game
                .sim
                .walkers
                .iter()
                .filter(|w| w.active())
                .map(|w| w.x as f32)
                .collect();
            if !alive.is_empty() {
                let mx = alive.iter().sum::<f32>() / alive.len() as f32;
                rig.goal_target.x += (mx + 4.0 - rig.goal_target.x) * (1.0 - (-dt * 0.4).exp());
            }
            rig.goal_yaw = -0.25 + (time.elapsed_secs() * 0.1).sin() * 0.12;
        }
        return;
    }
    // Any input cuts the opening view short (but not the click that started the level).
    if rig.showing() && rig.intro > Some(0.1) {
        let clicked = mouse.get_just_pressed().next().is_some() || touches.iter_just_pressed().next().is_some();
        if clicked || keys.get_just_pressed().next().is_some() || !wheel.is_empty() {
            rig.intro = Some(INTRO_HOLD);
        }
    }
    let pan = rig.dist * 0.9 * dt;
    let mut d = Vec2::ZERO;
    if keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        d.x -= pan;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        d.x += pan;
    }
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        d.y += pan;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        d.y -= pan;
    }
    if mouse.any_pressed([MouseButton::Right, MouseButton::Middle]) {
        for m in motion.read() {
            d.x -= m.delta.x * rig.dist * 0.0016;
            d.y += m.delta.y * rig.dist * 0.0016;
        }
    } else {
        motion.clear();
    }
    // Touch: one finger drags the view, two fingers pinch to zoom, a short tap assigns a skill.
    let active: Vec<Vec2> = touches.iter().map(|t| t.position()).collect();
    for t in touches.iter_just_pressed() {
        // None are left when a quick tap began and ended within one slow frame.
        if active.len() <= 1 {
            touch.start = t.position();
            touch.last = t.position();
            touch.start_time = now;
            touch.moved = false;
            touch.on_ui = ui_hits.iter().any(|i| *i != Interaction::None);
        }
    }
    if active.len() == 1 {
        let p = active[0];
        // The first frame after a pinch starts from the finger that stayed, so the view holds still.
        let delta = if touch.pinch.take().is_some() { Vec2::ZERO } else { p - touch.last };
        touch.last = p;
        if p.distance(touch.start) > 14.0 {
            touch.moved = true;
        }
        if touch.moved && !touch.on_ui && !game.pen {
            d.x -= delta.x * rig.dist * 0.0016;
            d.y += delta.y * rig.dist * 0.0016;
        }
    } else if active.len() == 2 {
        let span = active[0].distance(active[1]).max(1.0);
        if let Some(prev) = touch.pinch {
            rig.goal_dist = (rig.goal_dist * prev / span).clamp(6.0, 110.0);
        }
        touch.pinch = Some(span);
        touch.moved = true;
        touch.last = (active[0] + active[1]) * 0.5;
    } else {
        touch.pinch = None;
    }
    for t in touches.iter_just_released() {
        // Down and up within one slow frame: no button noticed, and nobody saw it move.
        if active.is_empty() && touches.just_pressed(t.id()) {
            touch.moved = t.position().distance(t.start_position()) > 14.0;
            touch.on_ui |= buttons.iter().any(|(node, at, seen)| {
                let far = (t.position() * window.single().map_or(1.0, |w| w.scale_factor()) - at.translation().truncate()).abs() * 2.0;
                seen.get() && far.cmple(node.size()).all()
            });
        }
        if !touch.moved && !touch.on_ui && t.position().distance(touch.start) <= 14.0 && now - touch.start_time < 0.5 {
            touch.tap = Some(t.position());
        }
    }
    for w in wheel.read() {
        let s = if w.unit == bevy::input::mouse::MouseScrollUnit::Line {
            w.y
        } else {
            w.y / 40.0
        };
        rig.goal_dist = (rig.goal_dist * 0.88f32.powf(s)).clamp(6.0, 110.0);
    }
    if keys.pressed(KeyCode::KeyQ) {
        rig.goal_yaw -= dt * 0.8;
    }
    if keys.pressed(KeyCode::KeyE) {
        rig.goal_yaw += dt * 0.8;
    }
    rig.goal_yaw = rig.goal_yaw.clamp(-0.7, 0.7);
    if keys.just_pressed(KeyCode::KeyC) {
        rig.goal_yaw = 0.0;
    }
    let yaw = rig.yaw;
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    rig.goal_target += right * d.x + Vec3::Y * d.y;
    let b = rig.bounds;
    rig.goal_target.x = rig.goal_target.x.clamp(-2.0, b.x + 2.0);
    rig.goal_target.y = rig.goal_target.y.clamp(0.0, b.y);
}

#[allow(clippy::too_many_arguments)]
fn camera_apply(
    mut rig: ResMut<CamRig>,
    time: Res<Time>,
    mut cam: Query<(&mut Transform, &mut DistanceFog), With<MainCam>>,
    mut matte: Query<&mut Transform, (With<Matte>, Without<MainCam>)>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut aspect_k: Local<f32>,
    game: Res<Game>,
    (ui, settings): (Res<UiState>, Res<Settings>),
) {
    // Narrow or square screens (portrait phones, unfolded foldables) pull the camera back so
    // about as much of the level stays in view; this re-fits instantly on fold or rotate.
    let (aspect, short) = windows
        .single()
        .map(|w| (w.width().max(1.0) / w.height().max(1.0), w.width().min(w.height())))
        .unwrap_or((16.0 / 9.0, 900.0));
    // Phones: zoom in so the plumlings stay big enough to see and tap (drag to pan).
    let small = if game.demo {
        1.0
    } else {
        0.55 + 0.45 * ((short - 420.0) / 380.0).clamp(0.0, 1.0)
    };
    rig.small = small;
    let target_k = (1.6 / aspect).max(1.0).powf(0.75) * small;
    if *aspect_k == 0.0 || !aspect_k.is_finite() || (*aspect_k - target_k).abs() > 0.3 {
        *aspect_k = target_k;
    }
    *aspect_k += (target_k - *aspect_k) * (1.0 - (-time.delta_secs() * 8.0).exp());
    // A new zoom setting shows at once, also in the middle of a level.
    let zoom = settings.zoom_factor();
    if !game.demo && rig.zoom != zoom {
        rig.goal_dist = (rig.goal_dist * zoom / rig.zoom).clamp(6.0, 110.0);
        rig.zoom = zoom;
    }
    // How far back the whole level fits, with room at the sides, and above and below for the bars.
    let half = (FOV * 0.5).tan();
    let b = rig.bounds;
    let fit = ((b.x * 0.5 + 1.5) / (half * aspect)).max(b.y * 0.5 / (half * 0.72)) / *aspect_k;
    if std::mem::take(&mut rig.survey) {
        rig.before = rig.before.or(Some((rig.goal_target, rig.goal_dist)));
        rig.goal_target = Vec3::new(b.x * 0.5, b.y * 0.5, 0.0);
        rig.goal_dist = fit;
    }
    let k = 1.0 - (-time.delta_secs() * 6.0).exp();
    let gt = rig.goal_target;
    let gd = rig.goal_dist;
    let gy = rig.goal_yaw;
    rig.target = rig.target.lerp(gt, k);
    rig.dist += (gd - rig.dist) * k;
    rig.yaw += (gy - rig.yaw) * k;
    if let Some(t) = rig.intro {
        // The whole level first, entrance to exit, then in to the plumlings.
        let wide = fit.max(gd);
        let u = ((t - INTRO_HOLD) / INTRO_EASE).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        rig.dist = wide * (gd / wide).powf(u);
        // Sliding in step with the distance keeps the path straight on screen.
        let slide = if wide - gd > 0.01 { (wide - rig.dist) / (wide - gd) } else { u };
        rig.target = Vec3::new(b.x * 0.5, b.y * 0.5, 0.0).lerp(gt, slide);
        rig.yaw = gy * u;
        if ui.screen == Screen::Play && ui.overlay == Overlay::None {
            let t = t + time.delta_secs().min(0.05);
            rig.intro = (t < INTRO_HOLD + INTRO_EASE).then_some(t);
        }
    }
    if let Ok((mut tf, mut fog)) = cam.single_mut() {
        // On a tall phone the opening view stands far back; the haze steps back with it.
        let far = rig.fixed.unwrap_or(rig.dist * *aspect_k);
        let back = (far - 110.0).max(0.0);
        fog.falloff = FogFalloff::Linear { start: FOG.0 + back, end: FOG.1 + back };
        let rot = Quat::from_euler(EulerRot::YXZ, rig.yaw, rig.pitch, 0.0);
        tf.translation = rig.target + rot * Vec3::new(0.0, 0.0, far);
        tf.look_at(rig.target, Vec3::Y);
        // Shake: smooth noise, squared so small knocks stay subtle.
        rig.trauma = (rig.trauma - time.delta_secs() * 1.5).max(0.0);
        let e = rig.trauma * rig.trauma * rig.fixed.unwrap_or(rig.dist) * 0.022;
        if e > 1e-4 {
            let t = time.elapsed_secs() * 17.0;
            let n = |k: f32| crate::terrain::noise(Vec3::new(t, k, 0.5));
            let (r, u) = (*tf.right(), *tf.up());
            tf.translation += r * n(3.0) * e + u * n(9.0) * e;
            tf.rotate_local_z(n(17.0) * rig.trauma * rig.trauma * 0.025);
        }
        // The city fills the view behind everything and slides slowly as the camera pans.
        if let Ok(mut m) = matte.single_mut() {
            const FAR: f32 = 320.0;
            let vis_h = 2.0 * FAR * (FOV * 0.5).tan();
            let vis_w = vis_h * aspect;
            let h = (vis_h * 1.07).max(vis_w * 1.05 / MATTE_ASPECT);
            let size = Vec2::new(h * MATTE_ASPECT, h);
            let slack = (size - Vec2::new(vis_w, vis_h)) * 0.5;
            let b = rig.bounds;
            let px = ((rig.target.x / b.x.max(1.0) - 0.5) * 1.7 + rig.yaw * 0.8).clamp(-1.0, 1.0);
            let py = ((rig.target.y / b.y.max(1.0) - 0.30) * 2.0).clamp(-1.0, 1.0);
            let c = tf.translation + *tf.forward() * FAR;
            m.translation = c - *tf.right() * px * slack.x * 0.94 - *tf.up() * py * slack.y * 0.94;
            m.rotation = tf.rotation;
            m.scale = Vec3::new(size.x, size.y, 1.0);
        }
    }
}

// ---------- input ----------

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[allow(clippy::too_many_arguments)]
fn pick_and_assign(
    mut game: ResMut<Game>,
    ui: Res<UiState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    view: Res<RenderView>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut touch: ResMut<TouchState>,
    ui_hits: Query<&Interaction>,
    vpos: Res<VisPos>,
    mut taps: EventWriter<crate::landmarks::Tap>,
    mut sfx: EventWriter<PlaySfx>,
) {
    game.hovered = None;
    let tap = touch.tap.take();
    if game.demo || game.pen || game.winding || game.sim.finished || ui.screen != Screen::Play || ui.overlay != Overlay::None {
        return;
    }
    let Ok(window) = windows.single() else { return };
    if window.width() < 1.0 || window.height() < 1.0 {
        return;
    }
    let Some(cursor) = tap.or(window.cursor_position()) else {
        return;
    };
    if tap.is_none() && ui_hits.iter().any(|i| *i != Interaction::None) {
        return;
    }
    let Ok((camera, cam_tf)) = cam.single() else {
        return;
    };
    let scale = Vec2::new(
        window.width() / view.size.x as f32,
        window.height() / view.size.y as f32,
    );
    let sel = game.selected;
    let min_radius = if tap.is_some() { 30.0 } else { 12.0 };
    let mut best: Option<(usize, f32, bool)> = None;
    for (i, w) in game.sim.walkers.iter().enumerate() {
        if !w.active() || w.state == State::Exiting {
            continue;
        }
        let Some(pos) = vpos.0.get(&i) else { continue };
        let (Ok(f), Ok(h)) = (
            camera.world_to_viewport(cam_tf, *pos + Vec3::Y * 0.08),
            camera.world_to_viewport(cam_tf, *pos + Vec3::Y * (0.62 * SCALE)),
        ) else {
            continue;
        };
        let (f, h) = (f * scale, h * scale);
        let d = seg_dist(cursor, f, h);
        let radius = (f.distance(h) * 0.38).max(min_radius);
        if d > radius {
            continue;
        }
        let ok = game.sim.can_assign(i, sel);
        let better = match best {
            None => true,
            Some((_, bd, bok)) => (ok && !bok) || (ok == bok && d < bd),
        };
        if better {
            best = Some((i, d, ok));
        }
    }
    let pressed = mouse.just_pressed(MouseButton::Left) || tap.is_some();
    let Some((i, _, _)) = best else {
        if pressed {
            taps.write(crate::landmarks::Tap(cursor / scale));
        }
        return;
    };
    game.hovered = Some(i);
    if (mouse.just_pressed(MouseButton::Left) || tap.is_some()) && !game.sim.assign(i, sel) {
        sfx.write(PlaySfx(Sfx::Denied));
    }
}

fn keyboard_play(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Game>,
    mut ui: ResMut<UiState>,
    mut load: EventWriter<LoadLevel>,
    mut sfx: EventWriter<PlaySfx>,
) {
    if ui.screen != Screen::Play || game.demo {
        // Escape closes whatever a menu has opened.
        if keys.just_pressed(KeyCode::Escape) && matches!(ui.overlay, Overlay::Settings | Overlay::Help | Overlay::Language) {
            ui.close();
        }
        return;
    }
    if matches!(ui.overlay, Overlay::Story | Overlay::Film) {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        match ui.overlay {
            Overlay::None => ui.overlay = Overlay::Pause,
            Overlay::Results => {}
            Overlay::Pause => ui.overlay = Overlay::None,
            _ => ui.close(),
        }
        ui.dirty = true;
        return;
    }
    if ui.overlay != Overlay::None || game.winding {
        return;
    }
    let digits = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
        KeyCode::Digit0,
    ];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) && game.level().skills[i] > 0 {
            game.selected = Skill::ALL[i];
            game.pen = false;
            sfx.write(PlaySfx(Sfx::Click));
        }
    }
    if keys.just_pressed(KeyCode::KeyP) || keys.just_pressed(KeyCode::Space) {
        game.paused = !game.paused;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        game.fast = !game.fast;
    }
    if keys.just_pressed(KeyCode::KeyH) && game.level().tough {
        game.coached = !game.coached;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        let (w, i) = (game.world, game.index);
        load.write(LoadLevel {
            world: w,
            index: i,
            demo: false,
        });
    }
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
        let r = game.sim.rate as i32 + 5;
        game.sim.set_rate(r);
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        let r = game.sim.rate as i32 - 5;
        game.sim.set_rate(r);
    }
}

// ---------- graphics settings ----------

/// Render scale chosen by the frame-rate guard.
#[derive(Resource)]
pub struct Smooth {
    pub scale: f32,
    /// Set by the screenshot tool, which picks the scale itself.
    pub pinned: bool,
    slow: f32,
    quick: f32,
    /// Highest scale known to be too slow, so it is not retried straight away.
    ceiling: f32,
    /// Frame time when the picture was last full size.
    full: f32,
    /// Fewer pixels did not help, so something else sets the pace.
    futile: bool,
}

impl Default for Smooth {
    fn default() -> Self {
        Smooth { scale: 1.0, pinned: false, slow: 0.0, quick: 0.0, ceiling: 2.0, full: 0.0, futile: false }
    }
}

/// Holds 120 frames per second (or the display's own rate, if lower) by easing the 3D resolution
/// down when the graphics processor falls behind, and back up when there is room.
fn keep_smooth(
    time: Res<Time>,
    settings: Res<Settings>,
    game: Res<Game>,
    monitors: Query<&bevy::window::Monitor, With<bevy::window::PrimaryMonitor>>,
    mut s: ResMut<Smooth>,
    mut avg: Local<f32>,
) {
    let dt = time.delta_secs();
    if s.pinned {
        return;
    }
    if !settings.smooth {
        s.scale = 1.0;
        return;
    }
    // Loading hitches and pauses say nothing about drawing speed.
    if dt > 0.12 || !game.ticking || time.elapsed_secs() < 4.0 {
        return;
    }
    *avg = if *avg == 0.0 { dt } else { *avg + (dt - *avg) * 0.05 };
    let hz = monitors.iter().next().and_then(|m| m.refresh_rate_millihertz).filter(|m| *m > 0).map_or(60.0, |m| m as f32 / 1000.0);
    let goal = 1.0 / if settings.vsync { hz.min(120.0) } else { 120.0 };
    if *avg > goal * 1.12 {
        s.slow += dt;
        s.quick = 0.0;
    } else {
        s.slow = 0.0;
        s.quick += dt;
    }
    if s.futile {
        return;
    }
    if s.slow > 0.8 && s.scale >= 1.0 {
        s.full = *avg;
    }
    if s.slow > 0.8 && s.scale < 0.7 && *avg > s.full * 0.92 {
        // The browser or a power-saving mode caps the rate: keep the sharp picture.
        s.scale = 1.0;
        s.futile = true;
        return;
    }
    if s.slow > 0.8 && s.scale > 0.5 {
        s.ceiling = s.scale;
        s.scale = (s.scale * 0.87).max(0.5);
        s.slow = 0.0;
        *avg = goal;
    } else if s.quick > 12.0 && s.scale < 1.0 {
        let up = (s.scale / 0.87).min(1.0);
        s.quick = 0.0;
        if up < s.ceiling - 0.01 {
            s.scale = up;
        } else {
            // Try the old limit again only now and then.
            s.ceiling += 0.04;
        }
    }
}

fn update_render_size(
    windows: Query<&Window, With<PrimaryWindow>>,
    settings: Res<Settings>,
    mut view: ResMut<RenderView>,
    smooth: Res<Smooth>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(window) = windows.single() else { return };
    let (pw, ph) = (window.physical_width(), window.physical_height());
    // A minimized window has no size: keep the picture as it was.
    if pw == 0 || ph == 0 {
        return;
    }
    let aspect = pw as f32 / ph as f32;
    let target_h = crate::settings::RESOLUTIONS[settings.resolution.min(4)].1;
    let size = if target_h == 0 {
        UVec2::new(pw, ph)
    } else {
        UVec2::new((target_h as f32 * aspect).round() as u32, target_h)
    };
    let size = size.as_vec2() * smooth.scale;
    // Graphics cards limit how large a picture can be; shrink both sides alike to keep its shape.
    let limit = if cfg!(target_arch = "wasm32") { 4096.0 } else { 8192.0 };
    let size = (size * (limit / size.max_element()).min(1.0)).as_uvec2().max(UVec2::splat(64));
    if size != view.size {
        view.size = size;
        if let Some(img) = images.get_mut(&view.image) {
            img.resize(Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            });
        }
    }
}

/// The brightness where light turns to hatched shade follows each city's sun.
fn ink_shade(game: Res<Game>, mut details: ResMut<Assets<DetailMaterial>>, mut last: Local<Option<usize>>) {
    if last.replace(game.city) == Some(game.city) {
        return;
    }
    for (_, m) in details.iter_mut() {
        m.extension.params.ink.x = CITIES[game.city].lux / 9500.0 * 1.5;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_graphics(
    mut commands: Commands,
    settings: Res<Settings>,
    cam: Query<Entity, With<MainCam>>,
    mut sun: Query<(&mut DirectionalLight, &mut bevy::pbr::CascadeShadowConfig), With<Sun>>,
    mut kit: ResMut<Kit>,
    mut map: ResMut<DirectionalLightShadowMap>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut sounds: ResMut<crate::audio::Sounds>,
    mut game: ResMut<Game>,
    mut last: Local<Option<Settings>>,
) {
    if last.as_ref() == Some(&*settings) {
        return;
    }
    let prev = last.replace(settings.clone());
    let Ok(e) = cam.single() else { return };
    let mut ec = commands.entity(e);
    ec.insert(match settings.msaa {
        0 => Msaa::Off,
        1 if !cfg!(target_arch = "wasm32") => Msaa::Sample2,
        _ => Msaa::Sample4,
    });
    if let Ok((mut light, mut cascades)) = sun.single_mut() {
        light.shadows_enabled = settings.shadows > 0;
        *cascades = CascadeShadowConfigBuilder {
            num_cascades: match settings.shadows {
                _ if cfg!(target_arch = "wasm32") => 1,
                3 => 3,
                _ => 2,
            },
            first_cascade_far_bound: 34.0,
            maximum_distance: 90.0,
            ..default()
        }
        .build();
    }
    let fine = settings.detail >= 2;
    kit.parts = if fine { kit.fine.clone() } else { kit.light.clone() };
    kit.cast = if fine { kit.cast_fine.clone() } else { kit.cast_light.clone() };
    map.size = [512, 1024, 2048, 4096][settings.shadows.min(3)];
    if let Ok(mut w) = windows.single_mut() {
        w.present_mode = if settings.vsync {
            bevy::window::PresentMode::AutoVsync
        } else {
            bevy::window::PresentMode::AutoNoVsync
        };
        let mode = match settings.display {
            1 => bevy::window::WindowMode::BorderlessFullscreen(
                bevy::window::MonitorSelection::Current,
            ),
            2 => bevy::window::WindowMode::Fullscreen(
                bevy::window::MonitorSelection::Current,
                bevy::window::VideoModeSelection::Current,
            ),
            _ => bevy::window::WindowMode::Windowed,
        };
        if w.mode != mode {
            w.mode = mode;
        }
    }
    sounds.volume = settings.volume as f32 / 10.0;
    if let Some(p) = prev {
        if p.detail != settings.detail {
            game.decor_dirty = true;
        }
    }
}
