//! Lists the audio files so desktop builds can carry them inside the executable, and turns each
//! city's sky into light, so the game does not have to work that out while a level loads.
use half::f16;
use std::f32::consts::{PI, TAU};
use std::{env, fs, path::Path, thread};

fn main() {
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=build.rs");
    // Browsers fetch the sounds one by one.
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        audio(&Path::new(&root).join("assets/audio"));
    }
    light(&Path::new(&root).join("assets/sky"));
}

fn files(dir: &Path, end: &str) -> Vec<String> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(dir)
        .and_then(|d| d.map(|e| Ok(e?.file_name().to_string_lossy().into_owned())).collect())
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    names.retain(|n| n.ends_with(end));
    names.sort();
    assert!(!names.is_empty(), "no {end} files in {}", dir.display());
    // The folder only changes when files come or go, so each file is watched as well.
    for n in &names {
        println!("cargo:rerun-if-changed={}", dir.join(n).display());
    }
    names
}

fn write(name: &str, text: String) {
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join(name), text).unwrap();
}

fn audio(dir: &Path) {
    let mut out = String::from("[\n");
    for n in files(dir, ".ogg") {
        let path = dir.join(&n);
        out += &format!("({:?}, include_bytes!({:?}) as &'static [u8]),\n", format!("audio/{n}"), path.display().to_string());
    }
    write("audio_files.rs", out + "]\n");
}

// ---------- image-based lighting ----------

type V = [f32; 3];

fn light(dir: &Path) {
    let out = env::var("OUT_DIR").unwrap();
    let names = files(dir, ".hdr");
    let mut list = String::from("[\n");
    thread::scope(|s| {
        for n in &names {
            let id = n.trim_end_matches(".hdr");
            let path = |kind: &str| Path::new(&out).join(format!("{id}.{kind}"));
            let (diffuse, specular) = (path("diffuse"), path("specular"));
            list += &format!("({id:?}, include_bytes!({diffuse:?}) as &'static [u8], include_bytes!({specular:?}) as &'static [u8]),\n");
            s.spawn(move || {
                let sky = panorama(&dir.join(n));
                fs::write(diffuse, cube(8, 1, |d, _| lobe(&sky, d, 1.0))).unwrap();
                fs::write(specular, cube(32, 6, |d, m| lobe(&sky, d, [260.0, 90.0, 30.0, 11.0, 4.5, 2.0][m]))).unwrap();
            });
        }
    });
    write("light.rs", list + "]\n");
}

const PW: usize = 64;
const PH: usize = 32;

/// The sky averaged down to 64x32: direction, colour and size of every texel.
fn panorama(path: &Path) -> Vec<(V, V, f32)> {
    let img = image::open(path).expect("sky").to_rgb32f();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (sx, sy) = ((w / PW).max(1), (h / PH).max(1));
    (0..PW * PH)
        .map(|i| {
            let (x, y) = (i % PW, i / PW);
            let mut c = [0.0; 3];
            for k in 0..sx * sy {
                let p = img.get_pixel((x * sx + k % sx).min(w - 1) as u32, (y * sy + k / sx).min(h - 1) as u32);
                for (c, v) in c.iter_mut().zip(p.0) {
                    *c += v.min(12.0) / (sx * sy) as f32;
                }
            }
            // Column 0 is behind the camera; the middle looks at the city (-Z).
            let a = ((x as f32 + 0.5) / PW as f32 - 0.5) * TAU;
            let e = (0.5 - (y as f32 + 0.5) / PH as f32) * PI;
            ([a.sin() * e.cos(), e.sin(), -a.cos() * e.cos()], c, e.cos())
        })
        .collect()
}

fn lobe(sky: &[(V, V, f32)], d: V, sharp: f32) -> V {
    let (mut s, mut w) = ([0.0; 3], 0.0);
    for (dir, c, area) in sky {
        let k = dir[0] * d[0] + dir[1] * d[1] + dir[2] * d[2];
        if k > 0.0 {
            let g = k.powf(sharp) * area;
            for (s, c) in s.iter_mut().zip(c) {
                *s += c * g;
            }
            w += g;
        }
    }
    s.map(|v| v / f32::max(w, 1e-5))
}

/// Six faces with their smaller copies, as half floats.
fn cube(size: u32, mips: u32, f: impl Fn(V, usize) -> V) -> Vec<u8> {
    let mut data = Vec::new();
    for face in 0..6 {
        for m in 0..mips {
            let n = size >> m;
            for y in 0..n {
                for x in 0..n {
                    let u = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    let v = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    // Bevy samples cubemaps with z flipped (left-handed cube space).
                    let d = match face {
                        0 => [1.0, -v, u],
                        1 => [-1.0, -v, -u],
                        2 => [u, 1.0, -v],
                        3 => [u, -1.0, v],
                        4 => [u, -v, -1.0],
                        _ => [-u, -v, 1.0],
                    };
                    let l = (1.0 + u * u + v * v).sqrt();
                    let c = f(d.map(|k| k / l), m as usize);
                    for k in [c[0], c[1], c[2], 1.0] {
                        data.extend_from_slice(&f16::from_f32(k).to_le_bytes());
                    }
                }
            }
        }
    }
    data
}
