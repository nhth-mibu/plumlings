//! Player settings and progress, stored as JSON in the user's config folder.

use bevy::prelude::*;
use chrono::Datelike;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use crate::festival::{today, FESTIVALS};
use plumlings_core::{CLASSIC, EVENTS, PER_WORLD, STARS};

pub const RESOLUTIONS: [(&str, u32); 5] = [
    ("Native (window size)", 0),
    ("1280 × 720 (HD)", 720),
    ("1920 × 1080 (Full HD)", 1080),
    ("2560 × 1440 (QHD)", 1440),
    ("3840 × 2160 (4K UHD)", 2160),
];
pub const DISPLAY_MODES: [&str; 3] = ["Windowed", "Borderless fullscreen", "Exclusive fullscreen"];
pub const PROCESSORS: [&str; 4] = [
    "Automatic",
    "GPU: high performance",
    "GPU: power saving",
    "CPU (software rendering)",
];
pub const PRESETS: [&str; 5] = ["Low", "Medium", "High", "Ultra", "Custom"];
pub const SHADOWS: [&str; 4] = ["Off", "Low (1024)", "High (2048)", "Ultra (4096)"];
pub const MSAA: [&str; 3] = ["Off", "2× MSAA", "4× MSAA"];
/// How far the camera stands back during play, as a multiple of the closest framing that suits a level.
pub const ZOOMS: [(&str, f32); 5] = [
    ("Very far", 1.95),
    ("Far", 1.56),
    ("Medium", 1.25),
    ("zoom|Close", 1.0),
    ("Very close", 0.8),
];
pub const LEVELS4: [&str; 4] = ["Off", "Low", "Medium", "High"];

#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// The code of the language; none follows the device.
    pub language: Option<String>,
    pub display: usize,
    pub resolution: usize,
    pub processor: usize,
    pub preset: usize,
    pub shadows: usize,
    pub msaa: usize,
    pub detail: usize,
    pub particles: usize,
    /// Index into ZOOMS.
    pub zoom: usize,
    pub vsync: bool,
    pub show_fps: bool,
    pub volume: u32,
    pub music: u32,
    /// Father Christmas and friends instead of the city outfits.
    pub christmas: bool,
    /// The season the choice above was made in; a new season brings back its default.
    pub season: i32,
    /// Eases the 3D resolution to hold 120 frames per second.
    pub smooth: bool,
    /// The best run so far walks along.
    pub ghost: bool,
    /// Comic clips may use Cisco's video encoder. Only on computers.
    pub clips: bool,
    pub unlock_all: bool,
    pub cpu_pending: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut s = Settings {
            language: None,
            display: 0,
            resolution: 0,
            processor: 0,
            preset: 2,
            shadows: 0,
            msaa: 0,
            detail: 0,
            particles: 0,
            zoom: 2,
            vsync: true,
            show_fps: false,
            volume: 7,
            music: 6,
            christmas: false,
            season: 0,
            smooth: true,
            ghost: true,
            clips: true,
            unlock_all: false,
            cpu_pending: false,
        };
        s.apply_preset(2);
        if cfg!(target_arch = "wasm32") {
            // Phones and browsers: lighter defaults.
            s.apply_preset(1);
            s.resolution = 1;
        }
        s
    }
}

impl Settings {
    pub fn apply_preset(&mut self, p: usize) {
        self.preset = p;
        let (sh, aa, de, pa) = match p {
            0 => (0, 0, 0, 1),
            1 => (1, 1, 1, 2),
            2 => (2, 2, 2, 3),
            3 => (3, 2, 3, 3),
            _ => return,
        };
        self.shadows = sh;
        self.msaa = aa;
        self.detail = de;
        self.particles = pa;
    }

    /// Camera distance factor for the chosen zoom.
    pub fn zoom_factor(&self) -> f32 {
        ZOOMS[self.zoom.min(ZOOMS.len() - 1)].1
    }

    /// Puts values from an old or damaged file that no menu offers back to their defaults.
    fn sanitize(&mut self) {
        let d = Settings::default();
        for (value, count, normal) in [
            (&mut self.display, DISPLAY_MODES.len(), d.display),
            (&mut self.resolution, RESOLUTIONS.len(), d.resolution),
            (&mut self.processor, PROCESSORS.len(), d.processor),
            (&mut self.preset, PRESETS.len(), d.preset),
            (&mut self.shadows, SHADOWS.len(), d.shadows),
            (&mut self.msaa, MSAA.len(), d.msaa),
            (&mut self.detail, LEVELS4.len(), d.detail),
            (&mut self.particles, LEVELS4.len(), d.particles),
            (&mut self.zoom, ZOOMS.len(), d.zoom),
        ] {
            if *value >= count {
                *value = normal;
            }
        }
        self.volume = self.volume.min(10);
        self.music = self.music.min(10);
        if cfg!(target_arch = "wasm32") {
            // Browsers have no monitors to pick from: asking for fullscreen at the start stops the game.
            self.display = 0;
            // Nor does the menu offer this one there.
            self.clips = true;
        }
    }

    pub fn load() -> Settings {
        let mut s: Settings = read_json(&path("settings.json")).unwrap_or_default();
        s.sanitize();
        let today = chrono::Local::now();
        s.enter_season(today.year(), today.month());
        s
    }

    /// December starts with the Christmas figures on, every other month with them off.
    /// What the player picks holds until the season changes.
    fn enter_season(&mut self, year: i32, month: u32) {
        let december = month == 12;
        let season = year * 2 + december as i32;
        if self.season != season {
            self.season = season;
            self.christmas = december;
        }
    }

    pub fn save(&self) {
        write_json(&path("settings.json"), self);
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Progress {
    /// Best number saved per level, as [world][level].
    pub best: Vec<Vec<Option<u32>>>,
    /// Whether each level was completed, as [world][level].
    pub done: Vec<Vec<bool>>,
    /// The stars earned, one bit each, as [world][level]. Rows grow when needed.
    pub stars: Vec<Vec<u8>>,
}

impl Progress {
    pub fn load() -> Progress {
        let mut p: Progress = read_json(&path("progress.json")).unwrap_or_default();
        p.tidy();
        p
    }
    /// Gives every level its place, and keeps only what a level can have.
    fn tidy(&mut self) {
        let p = self;
        p.stars.truncate(EVENTS + 1);
        p.best.resize(EVENTS + 1, vec![]);
        p.done.resize(EVENTS + 1, vec![]);
        for w in 0..=EVENTS {
            let n = if w == EVENTS { FESTIVALS.len() } else { PER_WORLD };
            p.best[w].resize(n, None);
            p.done[w].resize(n, false);
            if let Some(row) = p.stars.get_mut(w) {
                row.truncate(n);
                row.iter_mut().for_each(|s| *s &= (1 << STARS) - 1);
            }
        }
    }
    pub fn save(&self) {
        write_json(&path("progress.json"), self);
    }
    pub fn record(&mut self, w: usize, i: usize, saved: u32, success: bool) {
        let b = &mut self.best[w][i];
        *b = Some(b.unwrap_or(0).max(saved));
        if success {
            self.done[w][i] = true;
        }
        self.save();
    }
    /// The stars of a level, one bit each.
    pub fn star_bits(&self, w: usize, i: usize) -> u8 {
        self.stars.get(w).and_then(|r| r.get(i)).copied().unwrap_or(0)
    }
    /// How many stars a level has, 0 to 3.
    pub fn stars_at(&self, w: usize, i: usize) -> u32 {
        self.star_bits(w, i).count_ones()
    }
    pub fn stars_in(&self, w: usize) -> u32 {
        (0..self.stars.get(w).map_or(0, Vec::len)).map(|i| self.stars_at(w, i)).sum()
    }
    /// Adds stars to those a level has. They are never taken away.
    pub fn add_stars(&mut self, w: usize, i: usize, bits: u8) {
        if self.star_bits(w, i) | bits == self.star_bits(w, i) {
            return;
        }
        self.stars.resize(self.stars.len().max(w + 1), vec![]);
        let row = &mut self.stars[w];
        row.resize(row.len().max(i + 1), 0);
        row[i] |= bits;
        self.save();
    }
    pub fn unlocked(&self, s: &Settings, w: usize, i: usize) -> bool {
        if s.unlock_all {
            return true;
        }
        // Events follow the calendar, and stay open once they are done.
        if w == EVENTS {
            return self.done[w][i] || FESTIVALS[i].is_on(today());
        }
        // A world opens after the one before it, and its landmark levels open with it.
        if i == 0 || i >= CLASSIC {
            return w == 0 || self.done[w - 1][CLASSIC - 1] || self.done[w - 1][CLASSIC..].iter().all(|d| *d);
        }
        self.done[w][i - 1]
    }
    pub fn completed_in(&self, w: usize) -> usize {
        self.done[w].iter().filter(|d| **d).count()
    }
}

fn dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("plumlings")
}

#[cfg(not(target_arch = "wasm32"))]
fn legacy_path(p: &Path) -> Option<PathBuf> {
    if p.parent() != Some(dir().as_path()) {
        return None;
    }
    let name = p.file_name()?;
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    Some(base.join("zemmings").join(name))
}

pub(crate) fn path(name: &str) -> PathBuf {
    dir().join(name)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_json_with_fallback<T: for<'a> Deserialize<'a>>(p: &Path, legacy: Option<&Path>) -> Option<T> {
    let source = if p.exists() {
        p
    } else if let Some(old) = legacy.filter(|old| old.exists()) {
        old
    } else {
        return None;
    };
    let text = std::fs::read_to_string(source).ok()?;
    let read = serde_json::from_str(&text);
    if read.is_err() {
        // The next save starts afresh; what is left of the old file stays beside it.
        let _ = std::fs::copy(source, source.with_extension("json.damaged"));
    }
    read.ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_json<T: for<'a> Deserialize<'a>>(p: &Path) -> Option<T> {
    // Players upgrading from the old name keep their saves, crew and ghosts.
    let legacy = legacy_path(p);
    read_json_with_fallback(p, legacy.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_json<T: Serialize>(p: &Path, v: &T) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(text) = serde_json::to_string_pretty(v) {
        // Written beside it and then swapped, so a crash never leaves half a file behind.
        let new = p.with_extension("json.new");
        if let Err(e) = std::fs::write(&new, text).and_then(|_| std::fs::rename(&new, p)) {
            warn!("could not save {}: {e}", p.display());
        }
    }
}

// In the browser, settings and progress live in localStorage.
#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_arch = "wasm32")]
fn key_in(prefix: &str, p: &Path) -> String {
    format!(
        "{prefix}/{}",
        p.file_name().and_then(|f| f.to_str()).unwrap_or("data")
    )
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn read_json<T: for<'a> Deserialize<'a>>(p: &Path) -> Option<T> {
    let st = storage()?;
    // Players coming over from /zemmings/ share the same origin and keep their saves.
    let text = st
        .get_item(&key_in("plumlings", p))
        .ok()
        .flatten()
        .or_else(|| st.get_item(&key_in("zemmings", p)).ok().flatten())?;
    serde_json::from_str(&text).ok()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn write_json<T: Serialize>(p: &Path, v: &T) {
    if let (Some(st), Ok(text)) = (storage(), serde_json::to_string(v)) {
        let key = key_in("plumlings", p);
        if st.set_item(&key, &text).is_ok() {
            return;
        }
        // The browser gives a page only so much room. Ghosts take the most and matter the least.
        const GHOSTS: [&str; 2] = ["plumlings/ghost-", "zemmings/ghost-"];
        if !key.starts_with(GHOSTS[0]) {
            let all: Vec<String> = (0..st.length().unwrap_or(0)).filter_map(|i| st.key(i).ok()?).collect();
            for k in all.iter().filter(|k| GHOSTS.iter().any(|g| k.starts_with(g))) {
                let _ = st.remove_item(k);
            }
            if st.set_item(&key, &text).is_ok() {
                return;
            }
        }
        warn!("could not save {key}: the browser has no room left");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_is_remembered_and_old_files_get_the_default() {
        let old: Settings = serde_json::from_str(r#"{"volume": 3}"#).unwrap();
        assert_eq!((old.volume, ZOOMS[old.zoom].0), (3, "Medium"));
        let s = Settings { zoom: 4, ..Settings::default() };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.zoom, 4);
        assert_eq!(Settings { zoom: 99, ..s }.zoom_factor(), ZOOMS[4].1);
    }

    #[test]
    fn damaged_settings_come_back_in_range() {
        let raw = r#"{"display":999,"resolution":999,"processor":999,"preset":999,"shadows":999,
            "msaa":999,"detail":999,"particles":999,"zoom":999,"volume":999,"music":999}"#;
        let mut s: Settings = serde_json::from_str(raw).unwrap();
        s.sanitize();
        let d = Settings::default();
        assert_eq!((s.display, s.resolution, s.processor, s.preset), (d.display, d.resolution, d.processor, d.preset));
        assert_eq!((s.shadows, s.msaa, s.detail, s.particles), (d.shadows, d.msaa, d.detail, d.particles));
        assert_eq!((s.volume, s.music, s.zoom), (10, 10, d.zoom));
    }

    #[test]
    fn stars_add_up_and_old_progress_has_none() {
        let mut p: Progress = serde_json::from_str(r#"{"best":[[5]],"done":[[true]]}"#).unwrap();
        assert_eq!((p.stars_at(0, 0), p.stars_in(7)), (0, 0));
        p.stars = vec![vec![], vec![0, 0b101]];
        assert_eq!((p.stars_at(1, 1), p.stars_in(1), p.star_bits(1, 0)), (2, 2, 0));
    }

    #[test]
    fn damaged_progress_is_mended() {
        let mut p: Progress = serde_json::from_str(r#"{"done":[[true]],"stars":[[255,7,0,0,0,0,0,0,0,0,0,0,0,7,7],[],[],[],[7]]}"#).unwrap();
        p.tidy();
        assert_eq!((p.stars_in(0), p.stars.len(), p.done[EVENTS].len()), (6, EVENTS + 1, FESTIVALS.len()));
        assert!(p.done[0][0] && !p.done[0][1]);
    }

    #[test]
    fn christmas_figures_follow_the_calendar() {
        let mut s = Settings::default();
        s.enter_season(2026, 11);
        assert!(!s.christmas);
        s.enter_season(2026, 12);
        assert!(s.christmas);
        // Switched off by the player: stays off for the rest of December, back on next year.
        s.christmas = false;
        s.enter_season(2026, 12);
        assert!(!s.christmas);
        s.enter_season(2027, 1);
        assert!(!s.christmas);
        s.enter_season(2027, 12);
        assert!(s.christmas);
        s.enter_season(2028, 1);
        assert!(!s.christmas);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn legacy_save_falls_back_until_new_file_exists() {
        let dir = std::env::temp_dir().join(format!("plumlings-settings-{}", std::process::id()));
        let old = dir.join("zemmings").join("settings.json");
        let new = dir.join("plumlings").join("settings.json");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&old, r#"{"volume": 4}"#).unwrap();
        let loaded: Settings = read_json_with_fallback(&new, Some(&old)).unwrap();
        assert_eq!(loaded.volume, 4);
        std::fs::write(&new, r#"{"volume": 9}"#).unwrap();
        let loaded: Settings = read_json_with_fallback(&new, Some(&old)).unwrap();
        assert_eq!(loaded.volume, 9);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
