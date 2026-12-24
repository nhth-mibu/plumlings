//! The languages of the game. English is written in the code; the texts in src/lang/*.txt give the other
//! languages, one block per text: the English line, then a line per language.

use crate::library::asset;
use crate::settings::Settings;
use crate::ui::{UiFont, UiState};
use bevy::asset::LoadState;
use bevy::prelude::*;
use chrono::{Datelike, NaiveDate};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

pub struct Lang {
    pub code: &'static str,
    /// What its speakers call it.
    pub name: &'static str,
    /// Its own letters, if Fredoka lacks them. Made by tools/bake/fonts.py.
    font: Option<&'static str>,
    /// Just enough letters to write the name before the font is there.
    sign: Option<&'static [u8]>,
}

/// English comes first. The rest is in the order of the menu.
#[rustfmt::skip]
pub const LANGS: [Lang; 8] = [
    Lang { code: "en", name: "English", font: None, sign: None },
    Lang { code: "da", name: "Dansk", font: None, sign: None },
    Lang { code: "de", name: "Deutsch", font: None, sign: None },
    Lang { code: "fr", name: "Français", font: None, sign: None },
    Lang { code: "vi", name: "Tiếng Việt", font: Some("fonts/vi.ttf"), sign: Some(include_bytes!("../assets/fonts/sign-vi.ttf")) },
    Lang { code: "zh", name: "简体中文", font: Some("fonts/zh.ttf"), sign: Some(include_bytes!("../assets/fonts/sign-zh.ttf")) },
    Lang { code: "ja", name: "日本語", font: Some("fonts/ja.ttf"), sign: Some(include_bytes!("../assets/fonts/sign-ja.ttf")) },
    Lang { code: "ko", name: "한국어", font: Some("fonts/ko.ttf"), sign: Some(include_bytes!("../assets/fonts/sign-ko.ttf")) },
];

const TEXTS: [&str; 3] = [include_str!("lang/ui.txt"), include_str!("lang/levels.txt"), include_str!("lang/story.txt")];

/// The language on the screen, as a place in `LANGS`.
static NOW: AtomicUsize = AtomicUsize::new(0);

pub struct LangPlugin;

impl Plugin for LangPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tongue>().add_systems(PostStartup, make_signs).add_systems(PreUpdate, switch);
    }
}

type Book = HashMap<&'static str, [&'static str; LANGS.len()]>;

fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| {
        let mut book = Book::new();
        let line = |s: &'static str| if s.contains("\\n") { &*s.replace("\\n", "\n").leak() } else { s };
        for block in TEXTS.iter().flat_map(|t| t.split("\n\n")) {
            let mut lines = block.trim_matches('\n').lines();
            let Some(key) = lines.next().map(line) else { continue };
            let row = book.entry(key).or_insert([""; LANGS.len()]);
            for l in lines {
                if let Some((code, text)) = l.split_once(": ") {
                    if let Some(i) = LANGS.iter().position(|l| l.code == code) {
                        row[i] = line(text);
                    }
                }
            }
        }
        book
    })
}

fn find(key: &str, lang: usize) -> Option<&'static str> {
    if lang == 0 {
        return None;
    }
    book().get(key).map(|row| row[lang]).filter(|t| !t.is_empty())
}

/// The text in the player's language, or unchanged if it has no translation.
pub fn shown(text: &str) -> &str {
    find(text, NOW.load(Relaxed)).unwrap_or(text)
}

/// A text from the code in the player's language. A word with two meanings carries a note in
/// front: "zoom|Close".
pub fn tr(key: &'static str) -> &'static str {
    find(key, NOW.load(Relaxed)).unwrap_or_else(|| key.split_once('|').map_or(key, |k| k.1))
}

/// Like `tr`, with {0}, {1} and so on filled in. Languages put them in their own order.
pub fn say(key: &'static str, args: &[&dyn Display]) -> String {
    fill(tr(key), args)
}

fn fill(text: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out += &rest[..at];
        let hole = rest[at..].find('}').and_then(|end| Some((args.get(rest[at + 1..at + end].parse::<usize>().ok()?)?, at + end + 1)));
        match hole {
            Some((arg, next)) => {
                out += &arg.to_string();
                rest = &rest[next..];
            }
            None => {
                out.push('{');
                rest = &rest[at + 1..];
            }
        }
    }
    out + rest
}

/// A day without its year, such as "14 July".
pub fn day(d: NaiveDate) -> String {
    match LANGS[NOW.load(Relaxed)].code {
        "da" | "de" => format!("{}. {}", d.day(), month(d)),
        "fr" if d.day() == 1 => format!("1er {}", month(d)),
        "vi" => format!("{} tháng {}", d.day(), d.month()),
        "zh" | "ja" => format!("{}月{}日", d.month(), d.day()),
        "ko" => format!("{}월 {}일", d.month(), d.day()),
        _ => format!("{} {}", d.day(), month(d)),
    }
}

pub fn day_and_year(d: NaiveDate) -> String {
    match LANGS[NOW.load(Relaxed)].code {
        "vi" => format!("{}, {}", day(d), d.year()),
        "zh" | "ja" => format!("{}年{}", d.year(), day(d)),
        "ko" => format!("{}년 {}", d.year(), day(d)),
        _ => format!("{} {}", day(d), d.year()),
    }
}

fn month(d: NaiveDate) -> &'static str {
    let names = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    tr(names[d.month0() as usize])
}

/// Roughly how wide a line is, as a multiple of its letters' size.
pub fn width(line: &str) -> f32 {
    line.chars()
        .map(|c| match c {
            ' ' | 'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '!' | '\'' | '|' | '(' | ')' => 0.29,
            'm' | 'w' | 'M' | 'W' => 0.88,
            'A'..='Z' => 0.66,
            _ if c >= '\u{1100}' && !('\u{1e00}'..'\u{2e80}').contains(&c) => 1.0,
            _ => 0.56,
        })
        .sum()
}

/// The size at which a text fits into some room, at most the one asked for.
pub fn fit(line: &str, size: f32, room: f32) -> f32 {
    (room / width(shown(line)).max(0.1)).clamp(size * 0.6, size)
}

/// A text that stays on the screen when the language changes.
#[derive(Component)]
pub struct Lasting(pub &'static str);

/// Which language is on its way, and whether the first one has arrived.
#[derive(Resource, Default)]
pub struct Tongue {
    coming: Option<(usize, Handle<Font>)>,
    pub settled: bool,
}

/// The names of the languages in their own letters, for the menu, and Fredoka for the others.
#[derive(Resource)]
pub struct Signs(pub Vec<Option<Handle<Font>>>, pub Handle<Font>);

fn make_signs(mut commands: Commands, mut fonts: ResMut<Assets<Font>>, font: Res<UiFont>) {
    let own = LANGS.iter().map(|l| Some(fonts.add(Font::try_from_bytes(l.sign?.to_vec()).ok()?))).collect();
    commands.insert_resource(Signs(own, font.0.clone()));
}

/// The language of this device, or English if the game does not speak it.
fn of_device() -> usize {
    static DEVICE: OnceLock<usize> = OnceLock::new();
    *DEVICE.get_or_init(|| best(sys_locale::get_locales()))
}

fn best(wishes: impl Iterator<Item = String>) -> usize {
    wishes.filter_map(|w| LANGS.iter().position(|l| w.split(['-', '_', '.']).next().is_some_and(|c| c.eq_ignore_ascii_case(l.code)))).next().unwrap_or(0)
}

/// The language the settings ask for.
pub fn chosen(settings: &Settings) -> usize {
    settings.language.as_ref().and_then(|c| LANGS.iter().position(|l| l.code == c)).unwrap_or_else(of_device)
}

/// Follows the settings. The old language stays until the letters of the new one are there.
fn switch(
    settings: Res<Settings>,
    server: Res<AssetServer>,
    fonts: Res<Assets<Font>>,
    signs: Option<Res<Signs>>,
    mut tongue: ResMut<Tongue>,
    (font, ui): (Option<ResMut<UiFont>>, Option<ResMut<UiState>>),
    mut texts: Query<(&mut TextFont, &mut Text, Option<&Lasting>)>,
) {
    let (Some(mut font), Some(mut ui), Some(signs)) = (font, ui, signs) else { return };
    let want = chosen(&settings);
    if tongue.coming.as_ref().map_or(NOW.load(Relaxed), |c| c.0) != want {
        tongue.coming = Some((want, LANGS[want].font.map_or_else(|| signs.1.clone(), |f| server.load(asset(f)))));
    }
    let Some((lang, new)) = tongue.coming.clone() else {
        tongue.settled = true;
        return;
    };
    if let LoadState::Failed(e) = server.load_state(&new) {
        if !tongue.settled {
            warn!("no letters for {}: {e}", LANGS[lang].name);
        }
        tongue.settled = true;
        return;
    }
    if !fonts.contains(&new) {
        return;
    }
    NOW.store(lang, Relaxed);
    let old = std::mem::replace(&mut font.0, new);
    for (mut f, mut t, lasting) in texts.iter_mut() {
        if f.font == old {
            f.font = font.0.clone();
        }
        if let Some(l) = lasting {
            t.0 = tr(l.0).into();
        }
    }
    (tongue.coming, tongue.settled) = (None, true);
    ui.dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The English texts that the code marks for translation, found by reading the code.
    fn in_code() -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|e| e != "rs") || file.ends_with("lang.rs") {
                continue;
            }
            let code = std::fs::read_to_string(&file).unwrap();
            let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
            for mark in ["tr(", "say(", ".text(", "Lasting("] {
                for (at, _) in code.match_indices(mark) {
                    if let Some(text) = code[at + mark.len()..].trim_start().strip_prefix('"') {
                        found.insert(text[..text.find('"').unwrap()].replace("\\n", "\n"));
                    }
                }
            }
            // The words on buttons follow their picture.
            for (at, _) in code.match_indices("Icon::") {
                let after = code[at + 6..].trim_start_matches(char::is_alphanumeric);
                if let Some(text) = after.strip_prefix(',').and_then(|a| a.trim_start().strip_prefix('"')) {
                    found.insert(text[..text.find('"').unwrap()].to_string());
                }
            }
        }
        found
    }

    fn in_data() -> BTreeSet<String> {
        use crate::{crew, festival, help, look, settings::*, story, wardrobe};
        let mut all: BTreeSet<String> = BTreeSet::new();
        let mut add = |s: &str| {
            all.insert(s.to_string());
        };
        for lv in plumlings_core::whole_game().iter().flatten() {
            add(&lv.name);
            add(&lv.hint);
        }
        plumlings_core::Skill::ALL.iter().for_each(|s| [s.name(), s.describe()].into_iter().for_each(&mut add));
        plumlings_core::WORLD_NAMES.into_iter().for_each(&mut add);
        look::CITIES.iter().for_each(|c| add(c.name));
        festival::FESTIVALS.iter().for_each(|f| [f.name, f.story].into_iter().for_each(&mut add));
        story::pages().into_iter().for_each(&mut add);
        wardrobe::words().into_iter().for_each(&mut add);
        crew::words().into_iter().chain(help::words()).for_each(&mut add);
        DISPLAY_MODES.into_iter().chain(PROCESSORS).chain(PRESETS).chain(LEVELS4).chain(SHADOWS).for_each(&mut add);
        ZOOMS.iter().for_each(|z| add(z.0));
        add(RESOLUTIONS[0].0);
        all
    }

    fn holes(s: &str) -> BTreeSet<&str> {
        s.match_indices('{').map(|(i, _)| &s[i..i + 3]).collect()
    }

    #[test]
    fn everything_is_translated() {
        let has_words = |s: &String| holes(s).iter().fold(s.clone(), |s, h| s.replace(h, "")).chars().filter(|c| c.is_alphabetic()).count() > 1;
        let same_everywhere = ["PLUMLINGS", "Plumlings"];
        let missing: Vec<String> = in_code().into_iter().chain(in_data()).filter(has_words).filter(|s| !same_everywhere.contains(&s.as_str()) && !book().contains_key(s.as_str())).collect();
        assert!(missing.is_empty(), "not in src/lang: {missing:#?}");
    }

    #[test]
    fn translations_are_whole() {
        for (key, row) in book() {
            for (l, text) in LANGS.iter().zip(row).skip(1) {
                assert!(!text.is_empty(), "{}: no {:?}", l.code, key);
                assert_eq!(holes(key), holes(text), "{}: {key:?}", l.code);
                assert_eq!(key.matches('\n').count(), text.matches('\n').count(), "{}: {key:?}", l.code);
            }
            // Some texts pass through `shown` twice; the second time must change nothing.
            for (i, text) in row.iter().enumerate().skip(1) {
                assert!(book().get(text).is_none_or(|r| r[i] == *text), "{}: {text:?} is also an English text", LANGS[i].code);
            }
        }
    }

    #[test]
    fn every_letter_is_in_the_font() {
        // Whatever the code itself puts between the words, and the names of the crew.
        let extra: String = "0123456789%·×–—<>+-/:.,()'!?… 年月日년월일tháng1er".chars().chain(crate::crew::names().flat_map(str::chars)).collect();
        for (i, l) in LANGS.iter().enumerate() {
            let bytes = std::fs::read(format!("{}/assets/{}", env!("CARGO_MANIFEST_DIR"), l.font.unwrap_or("fonts/Fredoka-SemiBold.ttf"))).unwrap();
            let face = ttf_parser::Face::parse(&bytes, 0).unwrap();
            let own = |c: &char| l.font.is_some() || !('\u{1100}'..'\u{ffff}').contains(c) || ('\u{2000}'..'\u{2e80}').contains(c);
            let local = |c: &char| match l.code {
                "ko" => !"年月日".contains(*c),
                "zh" | "ja" => !"년월일".contains(*c),
                _ => !"年月日년월일".contains(*c),
            };
            let texts = book().iter().map(|(k, r)| if i == 0 { *k } else { r[i] });
            let missing: BTreeSet<char> = texts.flat_map(str::chars).chain(extra.chars().filter(own).filter(local)).filter(|c| *c != '\n' && face.glyph_index(*c).is_none()).collect();
            assert!(missing.is_empty(), "{}: run tools/bake/fonts.py for {missing:?}", l.code);
        }
        for l in LANGS.iter().filter(|l| l.sign.is_some()) {
            let face = ttf_parser::Face::parse(l.sign.unwrap(), 0).unwrap();
            assert!(l.name.chars().all(|c| face.glyph_index(c).is_some()), "{}", l.code);
        }
    }

    /// The text layout tells fonts apart by name, and stops the game if one has none.
    #[test]
    fn every_font_has_its_own_name() {
        let name = |bytes: &[u8], id| ttf_parser::Face::parse(bytes, 0).unwrap().names().into_iter().find(|n| n.name_id == id && n.is_unicode()).and_then(|n| n.to_string()).unwrap();
        let mut seen = BTreeSet::new();
        let read = |f: &str| std::fs::read(format!("{}/assets/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        for bytes in LANGS.iter().filter_map(|l| l.font).chain(["fonts/Fredoka-SemiBold.ttf"]).map(read).chain(LANGS.iter().filter_map(|l| Some(l.sign?.to_vec()))) {
            assert!(!name(&bytes, 6).is_empty() && seen.insert(name(&bytes, 1)), "{seen:?}");
        }
    }

    #[test]
    fn holes_are_filled_in_any_order() {
        assert_eq!(fill("{1} of {0}, {x} {7}", &[&3, &"two"]), "two of 3, {x} {7}");
    }

    #[test]
    fn the_device_decides_at_first() {
        let pick = |list: &[&str]| LANGS[best(list.iter().map(|s| s.to_string()))].code;
        assert_eq!(pick(&["pt-BR", "ko-KR", "da"]), "ko");
        assert_eq!(pick(&["zh_CN.UTF-8"]), "zh");
        assert_eq!(pick(&["en-GB", "da-DK"]), "en");
        assert_eq!(pick(&["nl"]), "en");
        let s = Settings { language: Some("ja".into()), ..Settings::default() };
        assert_eq!(LANGS[chosen(&s)].code, "ja");
    }

    #[test]
    fn days_read_naturally() {
        let d = NaiveDate::from_ymd_opt(2027, 7, 14).unwrap();
        assert_eq!((day(d).as_str(), day_and_year(d).as_str()), ("14 July", "14 July 2027"));
    }
}
