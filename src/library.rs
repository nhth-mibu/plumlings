//! Files that ship with the game. Desktop builds carry them inside the executable, so there is
//! nothing to install next to it; the web build downloads them from `assets/` when needed.

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::prelude::*;
use std::path::{Path, PathBuf};

/// Where to load a shipped file from.
pub fn asset(path: &str) -> String {
    if cfg!(target_arch = "wasm32") {
        path.to_string()
    } else {
        format!("embedded://{path}")
    }
}

macro_rules! ship {
    ($reg:expr, $root:literal, $($file:literal),+ $(,)?) => {
        $($reg.insert_asset(PathBuf::from($file), Path::new($file), include_bytes!(concat!($root, $file)) as &'static [u8]);)+
    };
}

pub struct LibraryPlugin;

impl Plugin for LibraryPlugin {
    fn build(&self, app: &mut App) {
        let reg = app.world().resource::<EmbeddedAssetRegistry>();
        ship!(
            reg,
            "",
            "shaders/detail.wgsl",
            "shaders/liquid.wgsl",
            "shaders/backdrop.wgsl",
            "shaders/ink.wgsl"
        );
        #[cfg(not(target_arch = "wasm32"))]
        ship!(
            reg,
            "../assets/",
            "textures/albedo.jpg",
            "textures/relief.jpg",
            "models/zemming.glb",
            "models/zemming_lo.glb",
            "models/cast.glb",
            "models/cast_lo.glb",
            "models/foliage.glb",
            "sky/card0.jpg",
            "sky/card1.jpg",
            "sky/card2.jpg",
            "sky/paris.jpg",
            "sky/paris.hdr",
            "sky/london.jpg",
            "sky/london.hdr",
            "sky/rome.jpg",
            "sky/rome.hdr",
            "sky/copenhagen.jpg",
            "sky/copenhagen.hdr",
            "sky/tokyo.jpg",
            "sky/tokyo.hdr",
            "sky/seoul.jpg",
            "sky/seoul.hdr",
            "sky/istanbul.jpg",
            "sky/istanbul.hdr",
            "sky/shanghai.jpg",
            "sky/shanghai.hdr",
            "sky/hanoi.jpg",
            "sky/hanoi.hdr",
        );
        #[cfg(not(target_arch = "wasm32"))]
        crate::audio::ship_audio(reg);
    }
}
