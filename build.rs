//! Lists the audio files so desktop builds can carry them inside the executable.
use std::{env, fs, path::Path};

fn main() {
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let dir = Path::new(&root).join("assets/audio");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed=build.rs");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.retain(|n| n.ends_with(".ogg"));
    names.sort();
    let mut out = String::from("[\n");
    for n in &names {
        let path = dir.join(n);
        out += &format!("({:?}, include_bytes!({:?}) as &'static [u8]),\n", format!("audio/{n}"), path.display().to_string());
    }
    out += "]\n";
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("audio_files.rs"), out).unwrap();
}
