//! Who the plumlings are: names, natures and friendships that travel from level to level,
//! what they feel about what happens to them, and what they shout about it.

use crate::lang::{say, shown, tr, width};
use crate::figure::SCALE;
use crate::game::{Game, MainCam, Play, RenderView, VisPos};
use crate::look::CITIES;
use crate::settings::{path, read_json, write_json, Progress};
use crate::ui::{Overlay, Screen, UiFont, UiState};
use crate::wardrobe;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use plumlings_core::{Death, Event, Skill, State, MAX_SAFE_FALL};

pub struct CrewPlugin;

impl Plugin for CrewPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Crew::load())
            .init_resource::<Moods>()
            .add_systems(Update, (muster, feel, take_stock, float_bubbles, name_tag).chain().after(Play));
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Nature {
    Brave,
    Shy,
    Grumpy,
    Dreamy,
    Cheeky,
    Tidy,
}

impl Nature {
    const ALL: [Nature; 6] = [Nature::Brave, Nature::Shy, Nature::Grumpy, Nature::Dreamy, Nature::Cheeky, Nature::Tidy];

    pub fn word(self) -> &'static str {
        self.line(0)
    }
    /// What it says when given a job.
    fn job(self) -> &'static str {
        self.line(1)
    }
    /// Asked to burst.
    fn fuse(self) -> &'static str {
        self.line(2)
    }
    fn home(self) -> &'static str {
        self.line(3)
    }
    fn ride(self) -> &'static str {
        self.line(4)
    }
    fn line(self, what: usize) -> &'static str {
        tr(LINES[what][self as usize])
    }
}

/// How each nature is called, and what it says: about a job, before a burst, at home and on a ride.
#[rustfmt::skip]
const LINES: [[&str; 6]; 5] = [
    ["brave", "shy", "grumpy", "dreamy", "cheeky", "tidy"],
    ["On it!", "M-me?", "Fine.", "Ooh, lovely.", "Watch this!", "By the book."],
    ["For the crew!", "Oh no. Oh no.", "Typical.", "So sparkly...", "Going out big!", "What a mess."],
    ["We made it!", "Phew.", "About time.", "So pretty!", "Ta-da!", "Right on time."],
    ["Faster!", "Is it safe?", "No seats?", "We're flying!", "Wheee!", "Mind the gap."],
];

/// Two friends on their way.
const CHAT: [&str; 4] = ["Keep up, {0}!", "Nice view, {0}.", "Remember home, {0}?", "After you, {0}."];

/// The fixed texts in here, for the check that all of them are translated.
#[cfg(test)]
pub fn words() -> Vec<&'static str> {
    LINES.iter().flatten().chain(&CHAT).copied().collect()
}

#[cfg(test)]
pub fn names() -> impl Iterator<Item = &'static str> {
    everyone()
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Member {
    pub name: String,
    pub nature: Nature,
    /// The city it joined in.
    pub from: usize,
    /// Cities it got home in.
    pub cities: Vec<usize>,
    /// Its best friend's place in the crew.
    pub friend: usize,
    /// What the player picked for it, as keys of the wardrobe. None follows the city, or Christmas.
    #[serde(default)]
    pub outfit: Option<String>,
    #[serde(default)]
    pub hat: Option<String>,
    #[serde(default)]
    pub dance: Option<String>,
}

impl Member {
    /// Got home at least once. Until then it only tags along.
    pub fn joined(&self) -> bool {
        !self.cities.is_empty()
    }
    pub fn dressed(&self) -> bool {
        self.outfit.is_some() || self.hat.is_some()
    }
    fn favourite(&self) -> bool {
        self.dressed() || self.dance.is_some()
    }
}

/// Everyone who travels with the player. The first walker out of the hatch is the first member.
/// Friends sit side by side: 0 and 1, 2 and 3, and so on.
#[derive(Resource, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Crew {
    pub members: Vec<Member>,
    seed: u32,
    /// Those who turned to ink on the way.
    pub lost: Vec<String>,
    /// Items the player was told about, and those not looked at yet.
    known: Vec<String>,
    pub new: Vec<String>,
    /// What to say about the last level.
    #[serde(skip)]
    pub report: Vec<String>,
    #[serde(skip)]
    counted: bool,
}

#[rustfmt::skip]
const NAMES: [[&str; 10]; 9] = [
    ["Colette", "Hugo", "Margaux", "Gaston", "Odette", "Lucien", "Fleur", "Marcel", "Amélie", "Basile"],
    ["Alfie", "Poppy", "Winston", "Mabel", "Archie", "Hattie", "Reggie", "Nell", "Barnaby", "Dot"],
    ["Bruno", "Chiara", "Enzo", "Livia", "Nino", "Ornella", "Tullio", "Pia", "Aldo", "Fiamma"],
    ["Freja", "Aksel", "Ida", "Viggo", "Karla", "Bertil", "Signe", "Otto", "Liva", "Rasmus"],
    ["Haru", "Yuki", "Sora", "Kenji", "Hana", "Riku", "Momo", "Taro", "Aoi", "Nori"],
    ["Minjun", "Jiwoo", "Haneul", "Seoyeon", "Dohyun", "Bora", "Yuna", "Taeho", "Narae", "Jin"],
    ["Elif", "Kerem", "Defne", "Cem", "Leyla", "Emre", "Nazan", "Tarik", "Ayla", "Deniz"],
    ["Mei", "Bao", "Lan", "Jun", "Xiu", "Feng", "Lili", "Chen", "Ning", "Tao"],
    ["Linh", "Minh", "Thu", "Khoa", "Mai", "Quang", "Ngoc", "Duc", "Hoa", "Binh"],
];

/// How many lost friends the crew remembers by name.
const MOURNED: usize = 200;

/// Every name there is, without doubles.
fn everyone() -> impl Iterator<Item = &'static str> {
    let list = || NAMES.iter().flatten().copied();
    list().enumerate().filter(move |(i, n)| list().position(|m| m == *n) == Some(*i)).map(|(_, n)| n)
}

/// How large a crew can grow.
pub fn full_crew() -> usize {
    everyone().count()
}

impl Crew {
    fn load() -> Crew {
        let mut c: Crew = read_json(&path("crew.json")).unwrap_or_default();
        c.seed = c.seed.max(77);
        c.tidy();
        c
    }

    /// Mends what an old or damaged file got wrong.
    fn tidy(&mut self) {
        let c = self;
        c.members.truncate(full_crew());
        if c.members.len() % 2 == 1 {
            let m = c.recruit(0, c.members.len() - 1);
            c.members.push(m);
        }
        let skip = c.lost.len().saturating_sub(MOURNED);
        c.lost.drain(..skip);
        for list in [&mut c.known, &mut c.new] {
            let mut seen = HashSet::new();
            list.retain(|k| seen.insert(k.clone()));
        }
        // Friends are always neighbours, whatever an old or damaged file says.
        for (i, m) in c.members.iter_mut().enumerate() {
            m.friend = i ^ 1;
            let mut seen = HashSet::new();
            m.cities.retain(|c| *c < CITIES.len() && seen.insert(*c));
            m.from = m.from.min(CITIES.len() - 1);
        }
    }

    fn roll(&mut self, n: usize) -> usize {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 11) as usize % n
    }

    fn recruit(&mut self, city: usize, friend: usize) -> Member {
        let start = self.roll(10);
        let free = |n: &&str| !self.members.iter().any(|m| m.name == **n);
        // Someone from this city, or from the next one along if everybody here has joined.
        let (from, name) = (0..9)
            .flat_map(|c| (0..10).map(move |i| ((city + c) % 9, (start + i) % 10)))
            .map(|(c, i)| (c, NAMES[c][i]))
            .find(|(_, n)| free(n))
            .unwrap_or((city, "Pip"));
        let nature = Nature::ALL[self.roll(6)];
        Member { name: name.into(), nature, from, cities: vec![], friend, outfit: None, hat: None, dance: None }
    }

    /// Lines everybody up for a level with `n` places. Those the player dressed go first. A level
    /// that is `new` always has two strangers from the city along, who join if they get home.
    fn line_up(&mut self, n: usize, city: usize, new: bool) {
        if self.members.len() % 2 == 1 {
            let m = self.recruit(city, self.members.len() - 1);
            self.members.push(m);
        }
        let mut pairs: Vec<[Member; 2]> = Vec::new();
        let mut all = std::mem::take(&mut self.members).into_iter();
        while let (Some(a), Some(b)) = (all.next(), all.next()) {
            // Strangers who never got home are not waited for.
            if a.joined() || b.joined() {
                pairs.push([a, b]);
            }
        }
        pairs.sort_by_key(|p| !p.iter().any(|m| m.favourite()));
        let places = n.div_ceil(2);
        // With an odd number the last friend stays behind, so the strangers go one place earlier.
        let at = if new { (n / 2).saturating_sub(1) } else { places };
        self.members = pairs.into_iter().flatten().collect();
        let known = self.members.len();
        // Always in pairs, even when the names run out.
        while self.members.len() < n.next_multiple_of(2) || (new && self.members.len() < known + 2 && self.names_left() > 0) || self.members.len() % 2 == 1 {
            let i = self.members.len();
            let m = self.recruit(city, i ^ 1);
            self.members.push(m);
        }
        if new && known > at * 2 && self.members.len() > known {
            self.members[at * 2..].rotate_right(2);
        }
        for (i, m) in self.members.iter_mut().enumerate() {
            m.friend = i ^ 1;
        }
    }

    fn names_left(&self) -> usize {
        everyone().filter(|n| !self.members.iter().any(|m| m.name == *n)).count()
    }

    pub fn joined(&self) -> impl Iterator<Item = (usize, &Member)> {
        self.members.iter().enumerate().filter(|(_, m)| m.joined())
    }

    /// Notes what has been won since the last look, and returns the names.
    fn unpack(&mut self, p: &Progress) -> Vec<&'static str> {
        let fresh: Vec<_> = wardrobe::all().filter(|i| i.won(p) && !self.known.iter().any(|k| k == i.key)).collect();
        for i in &fresh {
            self.known.push(i.key.into());
            self.new.push(i.key.into());
        }
        fresh.iter().map(|i| i.name).collect()
    }

    pub fn save(&self) {
        write_json(&path("crew.json"), self);
    }

    pub fn get(&self, id: u32) -> Option<&Member> {
        self.members.get(id as usize)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Glad,
    Scared,
    Sad,
}

/// What each walker feels right now, and until when.
#[derive(Resource, Default)]
pub struct Moods {
    now: f32,
    list: HashMap<u32, (Mood, f32)>,
    /// Nobody speaks again before this time.
    hush: HashMap<u32, f32>,
}

impl Moods {
    pub fn of(&self, id: u32) -> Option<Mood> {
        self.list.get(&id).filter(|(_, t)| *t > self.now).map(|m| m.0)
    }
    fn set(&mut self, id: u32, m: Mood, secs: f32) {
        // Grief is not talked over.
        if self.of(id) != Some(Mood::Sad) || m == Mood::Sad {
            self.list.insert(id, (m, self.now + secs));
        }
    }
}

/// Everybody has a name before the first one drops.
fn muster(mut crew: ResMut<Crew>, game: Res<Game>, progress: Res<Progress>, mut moods: ResMut<Moods>, mut last: Local<(usize, usize, bool, u32)>) {
    let n = game.sim.level.count as usize;
    let here = (game.world, game.index, game.demo);
    let arrived = (last.0, last.1, last.2) != here;
    if !game.demo && (arrived || crew.members.len() < n) {
        let done = progress.done.get(game.world).and_then(|w| w.get(game.index)).copied().unwrap_or(false);
        crew.line_up(n, game.city, !done);
    }
    // A new or restarted level (or time wound back a long way) starts with calm heads.
    if arrived || game.sim.tick < last.3 {
        moods.list.clear();
        moods.hush.clear();
    }
    *last = (here.0, here.1, here.2, game.sim.tick);
}

#[derive(Component)]
pub struct Bubble {
    id: u32,
    left: f32,
}

const MOST: usize = 6;

#[allow(clippy::too_many_arguments)]
fn feel(
    mut commands: Commands,
    game: Res<Game>,
    crew: Res<Crew>,
    font: Option<Res<UiFont>>,
    mut moods: ResMut<Moods>,
    time: Res<Time>,
    bubbles: Query<&Bubble>,
    mut chat: Local<f32>,
) {
    if game.ticking {
        moods.now += time.delta_secs() * if game.fast { 3.0 } else { 1.0 };
    }
    let Some(font) = font else { return };
    if game.demo || !game.ticking {
        return;
    }
    let sim = &game.sim;
    let mut said: Vec<(u32, String, bool)> = Vec::new();
    let near = |x: i32, y: i32, r: i32, but: u32| {
        sim.walkers.iter().filter(move |w| w.active() && w.id != but && (w.x - x).abs() <= r && (w.y - y).abs() <= 4).map(|w| w.id)
    };
    for e in &game.news {
        match e {
            Event::Assigned { id, skill } => {
                let Some(m) = crew.get(*id) else { continue };
                if *skill == Skill::Burst {
                    said.push((*id, m.nature.fuse().into(), true));
                    if let Some(w) = sim.walkers.get(*id as usize) {
                        for (k, o) in near(w.x, w.y, 5, *id).enumerate() {
                            moods.set(o, Mood::Scared, 3.0);
                            if k == 0 {
                                said.push((o, tr("Run!").into(), false));
                            }
                        }
                    }
                } else {
                    said.push((*id, m.nature.job().into(), false));
                }
            }
            Event::Died { id, x, y, kind } => {
                for o in near(*x, *y, 5, *id) {
                    moods.set(o, if *kind == Death::Burst { Mood::Sad } else { Mood::Scared }, 2.5);
                }
                let Some(m) = crew.get(*id) else { continue };
                if sim.walkers.get(m.friend).is_some_and(|f| f.active()) {
                    let f = m.friend as u32;
                    moods.set(f, Mood::Sad, 12.0);
                    said.push((f, format!("{}!", m.name), true));
                }
            }
            Event::Saved(id) => {
                let Some(m) = crew.get(*id) else { continue };
                let f = m.friend as u32;
                if let Some(w) = sim.walkers.get(m.friend).filter(|f| f.active()) {
                    moods.set(f, Mood::Glad, 2.0);
                    if w.state == State::Walking && id % 3 == 0 {
                        said.push((f, say("Wait for me, {0}!", &[&m.name]), false));
                    }
                }
            }
            Event::Quenched(..) | Event::Toppled(..) => {
                for w in sim.walkers.iter().filter(|w| w.active()) {
                    moods.set(w.id, Mood::Glad, 1.6);
                }
            }
            Event::Drawn(i) => {
                let Some(c) = sim.strokes.get(*i).and_then(|s| s.cells.first()) else { continue };
                if let Some(o) = near(c.0, c.1, 9, u32::MAX).next() {
                    moods.set(o, Mood::Glad, 1.5);
                    said.push((o, tr("Fresh ink!").into(), false));
                }
            }
            _ => {}
        }
    }
    for w in &sim.walkers {
        let Some(m) = crew.get(w.id) else { continue };
        if w.state == State::Exiting && w.wait + 2 > w.period {
            said.push((w.id, m.nature.home().into(), false));
        }
        if w.state == State::Falling && w.fall == MAX_SAFE_FALL + 1 && !w.glider {
            said.push((w.id, tr("Aaaah!").into(), true));
        }
        if w.riding && moods.of(w.id).is_none() {
            moods.set(w.id, Mood::Glad, 2.5);
            if w.id % 3 == 0 {
                said.push((w.id, m.nature.ride().into(), false));
            }
        }
    }
    // Now and then two friends walk close together and one of them says something.
    *chat += time.delta_secs();
    if *chat > 7.0 && said.is_empty() {
        *chat = 0.0;
        let pair = sim.walkers.iter().find(|w| {
            w.active() && w.state == State::Walking && crew.get(w.id).and_then(|m| sim.walkers.get(m.friend)).is_some_and(|f| f.active() && (f.x - w.x).abs() < 5 && f.y == w.y)
        });
        if let Some(w) = pair {
            let name = crew.get(w.id).and_then(|m| crew.members.get(m.friend)).map_or("", |f| f.name.as_str());
            said.push((w.id, say(CHAT[(sim.tick as usize / 7) % 4], &[&name]), false));
        }
    }
    let mut showing = bubbles.iter().len();
    // Replays are watched on small screens, and from close up.
    let big = if game.film.is_some() { 1.6 } else { 1.0 };
    let now = moods.now;
    for (id, text, urgent) in said {
        let hushed = moods.hush.get(&id).is_some_and(|t| *t > now);
        if (hushed && !urgent) || showing >= MOST + urgent as usize * 2 {
            continue;
        }
        moods.hush.insert(id, now + 5.0);
        showing += 1;
        commands
            .spawn((
                Bubble { id, left: 1.9 },
                Node {
                    position_type: PositionType::Absolute,
                    padding: UiRect::axes(Val::Px(9.0 * big), Val::Px(3.0 * big)),
                    border: UiRect::all(Val::Px(2.5)),
                    ..default()
                },
                BackgroundColor(Color::srgb(1.0, 0.98, 0.92)),
                BorderColor(Color::srgb(0.03, 0.02, 0.06)),
                BorderRadius { bottom_left: Val::Px(2.0), ..BorderRadius::all(Val::Px(13.0)) },
                GlobalZIndex(0),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new(text),
                    TextFont { font: font.0.clone(), font_size: big * if urgent { 21.0 } else { 17.0 }, ..default() },
                    TextColor(if urgent { Color::srgb(0.75, 0.08, 0.10) } else { Color::srgb(0.03, 0.02, 0.06) }),
                    TextLayout::new_with_no_wrap(),
                ));
            });
    }
}

/// Where a point in the level is on the interface.
pub struct Eye {
    cam: Camera,
    at: GlobalTransform,
    scale: Vec2,
}

impl Eye {
    pub fn new(cam: &Query<(&Camera, &GlobalTransform), With<MainCam>>, windows: &Query<&Window, With<PrimaryWindow>>, view: &RenderView, ui: f32) -> Option<Eye> {
        let ((cam, at), w) = (cam.single().ok()?, windows.single().ok()?);
        Some(Eye { cam: cam.clone(), at: *at, scale: Vec2::new(w.width() / view.size.x as f32, w.height() / view.size.y as f32) / ui })
    }
    pub fn see(&self, p: Vec3) -> Option<Vec2> {
        Some(self.cam.world_to_viewport(&self.at, p).ok()? * self.scale)
    }
}

#[allow(clippy::too_many_arguments)]
fn float_bubbles(
    mut commands: Commands,
    game: Res<Game>,
    ui: Res<UiState>,
    time: Res<Time>,
    vpos: Res<VisPos>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (view, scale): (Res<RenderView>, Res<UiScale>),
    mut q: Query<(Entity, &mut Bubble, &mut Node, &mut Visibility, &ComputedNode)>,
    mut last: Local<HashMap<u32, Vec3>>,
) {
    let eye = Eye::new(&cam, &windows, &view, scale.0);
    // Close up, words beside the head would cover the face.
    let lift = if ui.overlay == Overlay::Film { 0.85 } else { 0.72 };
    if q.is_empty() {
        last.clear();
    }
    let mut placed: Vec<Rect> = Vec::new();
    for (e, mut b, mut n, mut v, size) in q.iter_mut() {
        if game.ticking {
            b.left -= time.delta_secs();
        }
        let gone = b.left <= 0.0 || ui.screen != Screen::Play || game.demo || b.id as usize >= game.sim.walkers.len();
        if gone {
            commands.entity(e).despawn();
            continue;
        }
        // Words outlive the speaker for a moment.
        if let Some(p) = vpos.0.get(&(b.id as usize)) {
            last.insert(b.id, *p);
        }
        let at = last.get(&b.id).and_then(|p| eye.as_ref()?.see(*p + Vec3::Y * lift * SCALE));
        let Some(p) = at else { continue };
        let s = size.size() * size.inverse_scale_factor();
        let mut r = Rect::from_corners(p + Vec2::new(2.0, -s.y - 6.0), p + Vec2::new(2.0 + s.x, -6.0));
        // Stack instead of covering each other.
        while let Some(o) = placed.iter().find(|o| !o.intersect(r).is_empty()) {
            let up = r.max.y - o.min.y + 3.0;
            r.min.y -= up;
            r.max.y -= up;
        }
        placed.push(r);
        n.left = Val::Px(r.min.x);
        n.top = Val::Px(r.min.y);
        v.set_if_neq(if s.x > 0.0 && matches!(ui.overlay, Overlay::None | Overlay::Film) { Visibility::Visible } else { Visibility::Hidden });
    }
}

/// Counts heads after a level: whoever got home belongs to the crew now, and the lost are gone.
fn take_stock(mut crew: ResMut<Crew>, game: Res<Game>, progress: Res<Progress>, mut ui: ResMut<UiState>) {
    if !game.recorded || game.demo {
        if crew.counted {
            crew.counted = false;
        }
        return;
    }
    if crew.counted {
        return;
    }
    crew.counted = true;
    crew.report.clear();
    ui.dirty = true;
    let city = game.city;
    let mut gone: Vec<usize> = Vec::new();
    for w in &game.sim.walkers {
        if w.state == State::Dead {
            gone.push(w.id as usize);
        }
    }
    let list = |v: &[String]| match v {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => say("{0} and {1}", &[a, b]),
        [a, b, rest @ ..] => say("{0}, {1} and {2} more", &[a, b, &rest.len()]),
    };
    let names: Vec<String> = gone.iter().filter_map(|i| Some(crew.members.get(*i)?.name.clone())).collect();
    if !game.sim.success() {
        // Nothing is final until the level is won.
        if !names.is_empty() {
            crew.report.push(say("{0} turned to ink. Rewind to save them.", &[&list(&names)]));
        }
        return;
    }
    let mut new = Vec::new();
    for w in game.sim.walkers.iter().filter(|w| w.state == State::Saved) {
        if let Some(m) = crew.members.get_mut(w.id as usize).filter(|m| !m.cities.contains(&city)) {
            if !m.joined() {
                new.push(m.name.clone());
            }
            m.cities.push(city);
        }
    }
    // Their friends stay with the crew, and somebody new keeps them company next time.
    for i in &gone {
        let m = crew.recruit(city, i ^ 1);
        if let Some(old) = crew.members.get_mut(*i) {
            *old = m;
        }
    }
    if names.is_empty() {
        crew.report.push(tr("Everybody made it. Not one friend left behind.").into());
    } else {
        crew.report.push(say("{0} turned to ink for the others.", &[&list(&names)]));
    }
    if !new.is_empty() {
        let size = crew.joined().count();
        crew.report.push(say("{0} joined your crew of {1}.", &[&list(&new), &size]));
    }
    let won: Vec<String> = crew.unpack(&progress).iter().map(|n| shown(n).to_string()).collect();
    if !won.is_empty() {
        crew.report.push(say("New in the wardrobe: {0}.", &[&list(&won)]));
    }
    let old = crew.members.iter().max_by_key(|m| m.cities.len()).filter(|m| m.cities.len() > 1);
    if let Some(m) = old.filter(|_| new.is_empty() && won.is_empty()) {
        let line = say("{0} has now seen {1} cities with you.", &[&m.name, &m.cities.len()]);
        crew.report.push(line);
    }
    crew.lost.extend(names);
    let skip = crew.lost.len().saturating_sub(MOURNED);
    crew.lost.drain(..skip);
    if !game.autoplaying() {
        crew.save();
    }
}

#[derive(Component)]
struct Tag;

/// Says who is under the pointer.
#[allow(clippy::too_many_arguments)]
fn name_tag(
    mut commands: Commands,
    game: Res<Game>,
    crew: Res<Crew>,
    font: Option<Res<UiFont>>,
    vpos: Res<VisPos>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (view, scale): (Res<RenderView>, Res<UiScale>),
    tag: Query<(Entity, &Children), With<Tag>>,
    mut nodes: Query<(&mut Node, &mut Visibility), With<Tag>>,
    mut texts: Query<&mut Text>,
) {
    let Ok((e, kids)) = tag.single() else {
        let Some(font) = font else { return };
        commands
            .spawn((
                Tag,
                Node { position_type: PositionType::Absolute, padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)), ..default() },
                BackgroundColor(Color::srgba(0.03, 0.02, 0.06, 0.82)),
                BorderRadius::all(Val::Px(8.0)),
                GlobalZIndex(0),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new(""),
                    TextFont { font: font.0.clone(), font_size: 16.0, ..default() },
                    TextColor(Color::srgb(1.0, 0.95, 0.82)),
                    TextLayout::new_with_no_wrap(),
                ));
            });
        return;
    };
    let Ok((mut n, mut v)) = nodes.get_mut(e) else { return };
    let who = game.hovered.filter(|_| !game.demo).and_then(|i| Some((crew.members.get(i)?, vpos.0.get(&i)?)));
    let spot = who.and_then(|(m, p)| Some((m, Eye::new(&cam, &windows, &view, scale.0)?.see(*p - Vec3::Y * 0.12)?)));
    let Some((m, p)) = spot else {
        v.set_if_neq(Visibility::Hidden);
        return;
    };
    let mut line = format!("{}, {}", m.name, m.nature.word());
    if let Some(f) = crew.members.get(m.friend).filter(|_| m.friend < game.sim.level.count as usize) {
        line += &say(" · friend of {0}", &[&f.name]);
    }
    if m.cities.len() > 1 {
        line += &say(" · {0} cities", &[&m.cities.len()]);
    }
    if let Some(mut t) = kids.first().and_then(|k| texts.get_mut(*k).ok()) {
        if t.0 != line {
            t.0 = line.clone();
        }
    }
    n.left = Val::Px(p.x - width(&line) * 8.0);
    n.top = Val::Px(p.y + 4.0);
    v.set_if_neq(Visibility::Visible);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rescue(c: &mut Crew, n: usize, city: usize) {
        c.members.iter_mut().take(n).filter(|m| !m.cities.contains(&city)).for_each(|m| m.cities.push(city));
    }

    fn friends_are_mutual(c: &Crew) {
        assert!(c.members.iter().enumerate().all(|(i, m)| c.members[m.friend].friend == i && m.friend != i));
    }

    #[test]
    fn the_crew_grows_by_those_who_get_home() {
        let mut c = Crew { seed: 77, ..default() };
        c.line_up(12, 0, true);
        assert_eq!((c.members.len(), c.joined().count()), (12, 0));
        rescue(&mut c, 12, 0);
        for city in 0..9 {
            c.line_up(11, city, true);
            friends_are_mutual(&c);
            let strangers: Vec<usize> = (0..11).filter(|i| !c.members[*i].joined()).collect();
            assert_eq!(strangers, [8, 9], "two strangers walk along");
            let before = c.joined().count();
            rescue(&mut c, 11, city);
            assert_eq!(c.joined().count(), before + 2);
        }
        let mut names: Vec<_> = c.members.iter().map(|m| m.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), c.members.len());
    }

    #[test]
    fn a_full_crew_takes_nobody_else() {
        let mut c = Crew { seed: 5, ..default() };
        for i in 0..80 {
            c.line_up(12, i % 9, true);
            rescue(&mut c, 12, i % 9);
        }
        assert!(c.members.len() <= full_crew() + 1);
        assert!(c.members.iter().filter(|m| m.name == "Pip").count() <= 1);
    }

    /// Friends stay friends when only one name is left.
    #[test]
    fn friends_stay_in_pairs_to_the_last_name() {
        assert_eq!(full_crew(), NAMES.len() * NAMES[0].len(), "a name is there twice");
        let mut c = Crew { seed: 5, ..default() };
        c.line_up(full_crew(), 0, false);
        rescue(&mut c, full_crew(), 0);
        c.members.truncate(full_crew() - 2);
        c.members[3].name = everyone().find(|n| !c.members.iter().any(|m| m.name == *n)).unwrap().into();
        c.members[4].name = c.members[3].name.clone();
        for i in 0..4 {
            c.line_up(12, i, true);
            friends_are_mutual(&c);
        }
    }

    #[test]
    fn damaged_crews_are_mended() {
        let raw = r#"{"members":[{"name":"Hugo","nature":"Shy","from":99,"cities":[0,0,77],"friend":5}],"new":["a","a"]}"#;
        let mut c: Crew = serde_json::from_str(raw).unwrap();
        c.lost = vec!["Pia".into(); 5000];
        c.tidy();
        assert_eq!((c.members.len(), &c.members[0].cities[..], c.lost.len(), c.new.len()), (2, &[0][..], MOURNED, 1));
        friends_are_mutual(&c);
    }

    #[test]
    fn favourites_go_first_and_strangers_are_not_kept() {
        let mut c = Crew { seed: 77, ..default() };
        c.line_up(20, 0, true);
        rescue(&mut c, 18, 0);
        c.members[17].hat = Some("tokyo_cat".into());
        let name = c.members[17].name.clone();
        c.line_up(10, 1, false);
        assert_eq!(c.members[1].name, name);
        assert_eq!(c.members.len(), 18);
        friends_are_mutual(&c);
    }

    #[test]
    fn old_crews_still_load() {
        let raw = r#"{"members":[{"name":"Hugo","nature":"Shy","from":0,"cities":[0],"friend":1}],"seed":9,"lost":[]}"#;
        let c: Crew = serde_json::from_str(raw).unwrap();
        assert!(c.members[0].joined() && !c.members[0].dressed());
    }
}
