//! Materials, image-based lighting and the city behind each level.

use crate::library::asset;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderRef, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use std::collections::HashMap;
use plumlings_core::EVENTS;

pub type DetailMaterial = ExtendedMaterial<StandardMaterial, Detail>;
pub type LiquidMaterial = ExtendedMaterial<StandardMaterial, Liquid>;

pub struct LookPlugin;

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<DetailMaterial>::default(),
            MaterialPlugin::<LiquidMaterial> {
                prepass_enabled: false,
                ..default()
            },
            MaterialPlugin::<Backdrop> {
                prepass_enabled: false,
                shadows_enabled: false,
                ..default()
            },
            UiMaterialPlugin::<InkLines>::default(),
        ))
        .add_systems(PreStartup, start_surfaces)
        .add_systems(Update, (build_surfaces, build_environment));
    }
}

/// Layers of the baked surface library, in the order tools/bake/textures.py writes them.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Surf {
    Soil,
    Turf,
    Ice,
    Snow,
    Basalt,
    Ash,
    Oak,
    Steel,
    Jersey,
    Denim,
    Skin,
    Leather,
    Hair,
    Limestone,
}
const LAYERS: u32 = 14;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Detail {
    #[uniform(100)]
    pub params: DetailParams,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    pub library: Handle<Image>,
}

pub use params::DetailParams;

// ShaderType writes helper functions that nothing calls; the allow has to sit around them.
#[allow(dead_code)]
mod params {
    use bevy::prelude::Vec4;

    #[derive(bevy::render::render_resource::ShaderType, Clone, Debug)]
    pub struct DetailParams {
        pub layers: Vec4,
        pub surf: Vec4,
        pub glow: Vec4,
        /// Brightness where shade begins, 1 for ground.
        pub ink: Vec4,
    }
}

impl MaterialExtension for Detail {
    fn vertex_shader() -> ShaderRef {
        "embedded://shaders/detail.wgsl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://shaders/detail.wgsl".into()
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Liquid {
    #[uniform(100)]
    pub kind: Vec4,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    pub library: Handle<Image>,
}

impl MaterialExtension for Liquid {
    fn fragment_shader() -> ShaderRef {
        "embedded://shaders/liquid.wgsl".into()
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Backdrop {
    #[texture(0)]
    #[sampler(1)]
    pub matte: Handle<Image>,
    #[uniform(2)]
    pub look: Vec4,
}

impl Material for Backdrop {
    fn fragment_shader() -> ShaderRef {
        "embedded://shaders/backdrop.wgsl".into()
    }
}

/// The finished 3D frame with pen lines drawn over it.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct InkLines {
    #[texture(0)]
    #[sampler(1)]
    pub frame: Handle<Image>,
}

impl UiMaterial for InkLines {
    fn fragment_shader() -> ShaderRef {
        "embedded://shaders/ink.wgsl".into()
    }
}

/// The surface library: colour layers first, relief layers after them, in one array texture.
#[derive(Resource)]
pub struct Surfaces {
    pub array: Handle<Image>,
    sources: Option<(Handle<Image>, Handle<Image>)>,
}

/// Describes a surface; `mat` turns it into a material.
pub struct Look {
    pub base: StandardMaterial,
    pub side: Option<Surf>,
    pub top: Option<Surf>,
    pub scale: f32,
    pub bump: f32,
    pub rough: (f32, f32),
    pub sway: f32,
    pub gain: f32,
    pub glow: Vec4,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            base: StandardMaterial::default(),
            side: None,
            top: None,
            scale: 1.0,
            bump: 1.0,
            rough: (0.95, 0.75),
            sway: 0.0,
            gain: 1.0,
            glow: Vec4::ZERO,
        }
    }
}

impl Look {
    pub fn build(self, surfaces: &Surfaces) -> DetailMaterial {
        let id = |s: Option<Surf>| s.map_or(-1.0, |s| s as u8 as f32);
        ExtendedMaterial {
            base: self.base,
            extension: Detail {
                params: DetailParams {
                    layers: Vec4::new(id(self.side), id(self.top), self.scale, self.bump),
                    surf: Vec4::new(self.rough.0, self.rough.1, self.sway, self.gain),
                    glow: self.glow,
                    ink: Vec4::new(1.0, self.top.is_some() as u8 as f32, 0.0, 0.0),
                },
                library: surfaces.array.clone(),
            },
        }
    }
}

fn start_surfaces(mut commands: Commands, server: Res<AssetServer>, images: Res<Assets<Image>>) {
    let raw = |p: &str| {
        server.load_with_settings(asset(p), |s: &mut ImageLoaderSettings| {
            s.is_srgb = false;
            s.asset_usage = RenderAssetUsages::MAIN_WORLD;
        })
    };
    commands.insert_resource(Surfaces {
        array: images.reserve_handle(),
        sources: Some((raw("textures/albedo.jpg"), raw("textures/relief.jpg"))),
    });
}

/// Packs the two strips into one mip-mapped array once both have arrived.
fn build_surfaces(mut surfaces: ResMut<Surfaces>, mut images: ResMut<Assets<Image>>) {
    let Some((a, r)) = surfaces.sources.clone() else {
        return;
    };
    let (Some(ia), Some(ir)) = (images.get(&a), images.get(&r)) else {
        return;
    };
    let size = ia.width() as usize;
    let mut layers: Vec<Vec<u8>> = Vec::new();
    for img in [ia, ir] {
        let Some(data) = img.data.as_ref() else {
            return;
        };
        let step = size * size * 4;
        layers.extend(data.chunks_exact(step).map(|c| c.to_vec()));
    }
    let mips = size.ilog2();
    let mut data = Vec::with_capacity(layers.len() * size * size * 16 / 3);
    for mut l in layers {
        let mut n = size;
        data.extend_from_slice(&l);
        for _ in 1..mips {
            l = halve(&l, n);
            n /= 2;
            data.extend_from_slice(&l);
        }
    }
    let mut img = Image::new_uninit(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: LAYERS * 2,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = mips;
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: if cfg!(target_arch = "wasm32") { 1 } else { 8 },
        ..default()
    });
    images.insert(&surfaces.array, img);
    images.remove(&a);
    images.remove(&r);
    surfaces.sources = None;
}

fn halve(src: &[u8], n: usize) -> Vec<u8> {
    let m = n / 2;
    let mut out = vec![0u8; m * m * 4];
    for y in 0..m {
        for x in 0..m {
            let a = (y * 2 * n + x * 2) * 4;
            let b = a + n * 4;
            let o = (y * m + x) * 4;
            for c in 0..4 {
                let s = src[a + c] as u32 + src[a + 4 + c] as u32 + src[b + c] as u32 + src[b + 4 + c] as u32;
                out[o + c] = ((s + 2) / 4) as u8;
            }
        }
    }
    out
}

// ---------- cities ----------

pub struct City {
    pub id: &'static str,
    pub name: &'static str,
    /// Key light: compass angle from the view direction and height, in degrees.
    pub key: (f32, f32),
    pub key_color: &'static str,
    pub lux: f32,
    /// Low sun behind the skyline, as a rim light.
    pub rim: (f32, f32),
    pub rim_color: &'static str,
    pub rim_lux: f32,
    pub sky_light: f32,
    pub haze: &'static str,
    pub night: f32,
}

#[rustfmt::skip]
pub const CITIES: [City; 9] = [
    City { id: "paris", name: "Paris", key: (-114.0, 34.0), key_color: "ffdfb4", lux: 9500.0, rim: (-52.0, 16.0), rim_color: "ffc27a", rim_lux: 4200.0, sky_light: 900.0, haze: "e8c9a6", night: 0.0 },
    City { id: "london", name: "London", key: (114.0, 36.0), key_color: "ffe6c8", lux: 8200.0, rim: (58.0, 15.0), rim_color: "ffd2a0", rim_lux: 3600.0, sky_light: 950.0, haze: "d6c6b6", night: 0.0 },
    City { id: "rome", name: "Rome", key: (-114.0, 30.0), key_color: "ffd09a", lux: 9500.0, rim: (-40.0, 13.0), rim_color: "ffa95a", rim_lux: 5200.0, sky_light: 900.0, haze: "f0b987", night: 0.1 },
    City { id: "copenhagen", name: "Copenhagen", key: (114.0, 32.0), key_color: "ffdcc6", lux: 7600.0, rim: (48.0, 12.0), rim_color: "ffa67c", rim_lux: 4200.0, sky_light: 1100.0, haze: "b9a4b0", night: 0.35 },
    City { id: "tokyo", name: "Tokyo", key: (-114.0, 34.0), key_color: "ffd2cc", lux: 7400.0, rim: (-62.0, 12.0), rim_color: "ff8f86", rim_lux: 4200.0, sky_light: 1200.0, haze: "a38aa6", night: 0.5 },
    City { id: "seoul", name: "Seoul", key: (114.0, 34.0), key_color: "ffe0d4", lux: 7400.0, rim: (62.0, 12.0), rim_color: "ffa896", rim_lux: 3800.0, sky_light: 1250.0, haze: "9d9ab6", night: 0.5 },
    City { id: "istanbul", name: "Istanbul", key: (-114.0, 32.0), key_color: "ffc09a", lux: 9800.0, rim: (-24.0, 11.0), rim_color: "ff7436", rim_lux: 7000.0, sky_light: 1100.0, haze: "c8603e", night: 0.6 },
    City { id: "shanghai", name: "Shanghai", key: (114.0, 36.0), key_color: "ffc8c0", lux: 8800.0, rim: (40.0, 11.0), rim_color: "ff5a5a", rim_lux: 5600.0, sky_light: 1500.0, haze: "6f3350", night: 1.0 },
    City { id: "hanoi", name: "Hanoi", key: (-114.0, 34.0), key_color: "ffcaa6", lux: 8600.0, rim: (-46.0, 11.0), rim_color: "ff7a44", rim_lux: 5600.0, sky_light: 1400.0, haze: "8d4350", night: 0.9 },
];

/// Three cities per world; the view changes every three or four levels.
pub fn city_of(world: usize, level: usize) -> usize {
    if world == EVENTS {
        return level;
    }
    // Levels past the tenth are the landmark levels, one for each city.
    world * 3 + if level < 10 { level * 3 / 10 } else { (level - 10).min(2) }
}

/// Direction from a compass angle (0 = away from the camera, positive = right) and height.
pub fn compass((az, el): (f32, f32)) -> Vec3 {
    let (a, e) = (az.to_radians(), el.to_radians());
    Vec3::new(a.sin() * e.cos(), e.sin(), -a.cos() * e.cos())
}

// ---------- image-based lighting ----------

/// Which city lights the scene; `dirty` until the camera has its light.
#[derive(Resource, Default)]
pub struct Environment {
    pub city: usize,
    pub dirty: bool,
}

/// Light cubes for each city, worked out from its sky by build.rs: city, diffuse, specular.
const LIGHT: &[(&str, &[u8], &[u8])] = &include!(concat!(env!("OUT_DIR"), "/light.rs"));

type Lit = (Handle<Image>, Handle<Image>);

fn build_environment(
    mut commands: Commands,
    mut env: ResMut<Environment>,
    mut images: ResMut<Assets<Image>>,
    cam: Query<Entity, With<crate::game::MainCam>>,
    mut made: Local<HashMap<usize, Lit>>,
) {
    if !env.dirty {
        return;
    }
    let Ok(e) = cam.single() else { return };
    env.dirty = false;
    let city = &CITIES[env.city];
    let Some((_, diffuse, specular)) = LIGHT.iter().find(|l| l.0 == city.id) else { return };
    let (diffuse_map, specular_map) = made
        .entry(env.city)
        .or_insert_with(|| (images.add(cube(8, 1, diffuse)), images.add(cube(32, 6, specular))))
        .clone();
    commands.entity(e).insert(EnvironmentMapLight {
        diffuse_map,
        specular_map,
        intensity: city.sky_light,
        ..default()
    });
}

fn cube(size: u32, mips: u32, data: &[u8]) -> Image {
    let mut img = Image::new_uninit(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data.to_vec());
    img.texture_descriptor.mip_level_count = mips;
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    img.sampler = ImageSampler::linear();
    img
}
