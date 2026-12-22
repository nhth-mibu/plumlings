//! Who the zemmings are: names, natures and friendships that travel from level to level,
//! what they feel about what happens to them, and what they shout about it.

use crate::figure::SCALE;
use crate::game::{Game, MainCam, Play, RenderView, VisPos};
use crate::look::CITIES;
use crate::settings::{path, read_json, write_json};
use crate::ui::{Overlay, Screen, UiFont, UiState};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zemmings_core::{Death, Event, Skill, State, MAX_SAFE_FALL};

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

    fn word(self) -> &'static str {
        ["brave", "shy", "grumpy", "dreamy", "cheeky", "tidy"][self as usize]
    }
    /// Given a job.
    fn job(self) -> &'static str {
        ["On it!", "M-me?", "Fine.", "Ooh, lovely.", "Watch this!", "By the book."][self as usize]
    }
    /// Asked to burst.
    fn fuse(self) -> &'static str {
        ["For the crew!", "Oh no. Oh no.", "Typical.", "So sparkly...", "Going out big!", "What a mess."][self as usize]
    }
    fn home(self) -> &'static str {
        ["We made it!", "Phew.", "About time.", "So pretty!", "Ta-da!", "Right on time."][self as usize]
    }
    fn ride(self) -> &'static str {
        ["Faster!", "Is it safe?", "No seats?", "We're flying!", "Wheee!", "Mind the gap."][self as usize]
    }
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
}

/// Everyone who travels with the player. The first walker out of the hatch is the first member.
#[derive(Resource, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Crew {
    pub members: Vec<Member>,
    seed: u32,
    /// Those who turned to ink on the way.
    pub lost: Vec<String>,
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
    ["Minjun", "Jiwoo", "Haneul", "Sora", "Dohyun", "Bora", "Yuna", "Taeho", "Narae", "Jin"],
    ["Elif", "Kerem", "Defne", "Cem", "Leyla", "Emre", "Nazan", "Tarik", "Ayla", "Deniz"],
    ["Mei", "Bao", "Lan", "Jun", "Xiu", "Feng", "Lili", "Chen", "Ning", "Tao"],
    ["Linh", "Minh", "Thu", "Khoa", "Mai", "Quang", "Ngoc", "Duc", "Hoa", "Binh"],
];

impl Crew {
    fn load() -> Crew {
        let mut c: Crew = read_json(&path("crew.json")).unwrap_or_default();
        c.seed = c.seed.max(77);
        c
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
        Member { name: name.into(), nature, from, cities: vec![], friend }
    }

    /// Fills the crew up to `n`, in pairs of friends.
    fn fill(&mut self, n: usize, city: usize) {
        while self.members.len() < n {
            let i = self.members.len();
            let m = self.recruit(city, i ^ 1);
            self.members.push(m);
        }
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
fn muster(mut crew: ResMut<Crew>, game: Res<Game>, mut moods: ResMut<Moods>, mut last: Local<(usize, usize, u32)>) {
    let n = game.sim.level.count as usize;
    if crew.members.len() < n {
        crew.fill(n, game.city);
    }
    // A new or restarted level (or time wound back a long way) starts with calm heads.
    if (last.0, last.1) != (game.world, game.index) || game.sim.tick < last.2 {
        moods.list.clear();
        moods.hush.clear();
    }
    *last = (game.world, game.index, game.sim.tick);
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
                                said.push((o, "Run!".into(), false));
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
                        said.push((f, format!("Wait for me, {}!", m.name), false));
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
                    said.push((o, "Fresh ink!".into(), false));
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
            said.push((w.id, "Aaaah!".into(), true));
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
            let lines = [format!("Keep up, {name}!"), format!("Nice view, {name}."), format!("Remember home, {name}?"), format!("After you, {name}.")];
            said.push((w.id, lines[(sim.tick as usize / 7) % 4].clone(), false));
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
    let lift = if ui.overlay == Overlay::Film { 0.70 } else { 0.45 };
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

/// Counts heads after a level: survivors remember the city, the lost are replaced.
fn take_stock(mut crew: ResMut<Crew>, game: Res<Game>, mut ui: ResMut<UiState>) {
    if !game.recorded || game.demo {
        crew.counted = false;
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
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    };
    let names: Vec<String> = gone.iter().filter_map(|i| Some(crew.members.get(*i)?.name.clone())).collect();
    if !game.sim.success() {
        // Nothing is final until the level is won.
        if !names.is_empty() {
            crew.report.push(format!("{} turned to ink. Rewind to save them.", list(&names)));
        }
        return;
    }
    let mut new = Vec::new();
    for w in &game.sim.walkers {
        let i = w.id as usize;
        if w.state == State::Saved {
            if let Some(m) = crew.members.get_mut(i).filter(|m| !m.cities.contains(&city)) {
                m.cities.push(city);
            }
        }
    }
    for i in &gone {
        let Some(friend) = crew.members.get(*i).map(|m| m.friend) else { continue };
        let m = crew.recruit(city, friend);
        new.push(m.name.clone());
        crew.members[*i] = m;
    }
    if names.is_empty() {
        crew.report.push("Everybody made it. Not one friend left behind.".into());
    } else {
        crew.report.push(format!("{} turned to ink for the others.", list(&names)));
        crew.report.push(format!("{} joined you in {}.", list(&new), CITIES[city].name));
    }
    let old = crew.members.iter().max_by_key(|m| m.cities.len()).filter(|m| m.cities.len() > 1);
    if let Some(m) = old {
        let line = format!("{} has now seen {} cities with you.", m.name, m.cities.len());
        crew.report.push(line);
    }
    crew.lost.extend(names);
    write_json(&path("crew.json"), &*crew);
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
        line += &format!(" · friend of {}", f.name);
    }
    if m.cities.len() > 1 {
        line += &format!(" · {} cities", m.cities.len());
    }
    if let Some(mut t) = kids.first().and_then(|k| texts.get_mut(*k).ok()) {
        if t.0 != line {
            t.0 = line.clone();
        }
    }
    n.left = Val::Px(p.x - line.chars().count() as f32 * 3.9);
    n.top = Val::Px(p.y + 4.0);
    v.set_if_neq(Visibility::Visible);
}
