//! "My crew": everybody who got home so far, what they wear and dance, and the collection of
//! everything there is to win.

use crate::lang::{fit, say, tr};
use crate::crew::{full_crew, Crew, Member};
use crate::figure::{animate_dancers, costume, dress, Dancer, Wear, SCALE};
use crate::game::{CamRig, Game, Kit};
use crate::icons::Icon;
use crate::look::CITIES;
use crate::settings::{Progress, Settings};
use crate::ui::{center_root, Action, Screen, UiState, ACCENT, B};
use crate::wardrobe::{all, choices, dance_of, shelf, Item, Kind, BARE};
use bevy::prelude::*;

pub struct CrewPagePlugin;

impl Plugin for CrewPagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CrewPage>().add_systems(Update, (show_off, animate_dancers).chain().after(crate::game::Play)).add_systems(Update, hover);
    }
}

#[derive(Resource)]
pub struct CrewPage {
    /// Place in the crew of the one on stage.
    pub who: usize,
    page: usize,
    pub collection: bool,
    /// Where the page was opened from.
    pub back: Screen,
}

impl Default for CrewPage {
    fn default() -> Self {
        CrewPage { who: 0, page: 0, collection: false, back: Screen::Title }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Who(usize),
    Page(i32),
    Turn(Kind, i32),
    /// Everybody gets what this one wears and dances.
    Same,
    Collection,
    /// Puts on something from the collection: city and place on its shelf.
    Pick(usize, usize),
}

/// Names on one page of the list.
const PAGE: usize = 16;

/// The place of a choice among those on offer. Whatever the city wears comes first.
fn place(m: &Member, kind: Kind, list: &[Option<String>]) -> usize {
    list.iter().position(|o| *o == *field(m, kind)).unwrap_or(0)
}

fn field(m: &Member, kind: Kind) -> &Option<String> {
    match kind {
        Kind::Outfit => &m.outfit,
        Kind::Hat => &m.hat,
        Kind::Dance => &m.dance,
    }
}

fn put(m: &mut Member, kind: Kind, what: Option<String>) {
    match kind {
        Kind::Outfit => m.outfit = what,
        Kind::Hat => m.hat = what,
        Kind::Dance => m.dance = what,
    }
}

fn offers(kind: Kind, p: &Progress) -> Vec<Option<String>> {
    let bare = (kind == Kind::Hat).then(|| Some(BARE.to_string()));
    std::iter::once(None).chain(bare).chain(choices(p, kind).into_iter().map(|i| Some(i.key.to_string()))).collect()
}

/// Opens on somebody who is really there.
pub fn open(page: &mut CrewPage, crew: &Crew, back: Screen) {
    page.collection = false;
    page.back = back;
    let list: Vec<usize> = crew.joined().map(|(i, _)| i).collect();
    if !list.contains(&page.who) {
        page.who = list.first().copied().unwrap_or(0);
    }
    page.page = list.iter().position(|i| *i == page.who).unwrap_or(0) / PAGE;
}

/// Does what a button says. Returns false if there is nothing to do.
pub fn act(a: Act, page: &mut CrewPage, crew: &mut Crew, p: &Progress) -> bool {
    let n = crew.joined().count();
    let known = crew.get(page.who as u32).is_some_and(|m| m.joined());
    match a {
        Act::Who(i) => page.who = i,
        Act::Page(d) => page.page = (page.page as i32 + d).rem_euclid(n.div_ceil(PAGE).max(1) as i32) as usize,
        Act::Collection => page.collection = !page.collection,
        _ if !known => return false,
        Act::Turn(kind, d) => {
            let list = offers(kind, p);
            let m = &mut crew.members[page.who];
            let i = (place(m, kind, &list) as i32 + d).rem_euclid(list.len() as i32) as usize;
            put(m, kind, list[i].clone());
            crew.save();
        }
        Act::Same => {
            let from = crew.members[page.who].clone();
            for m in crew.members.iter_mut().filter(|m| m.joined()) {
                (m.outfit, m.hat, m.dance) = (from.outfit.clone(), from.hat.clone(), from.dance.clone());
            }
            crew.save();
        }
        Act::Pick(city, i) => {
            let item = shelf(city)[i];
            if !item.won(p) {
                return false;
            }
            put(&mut crew.members[page.who], item.kind, Some(item.key.into()));
            page.collection = false;
            crew.save();
        }
    }
    true
}

// ---------- the page ----------

const PAPER: Color = Color::srgb(0.99, 0.95, 0.85);
const PALE: Color = Color::srgb(0.93, 0.87, 0.74);
const WARM: Color = Color::srgb(1.0, 0.86, 0.55);
const BLACK: Color = Color::srgb(0.03, 0.02, 0.06);
const PLUM: Color = Color::srgb(0.16, 0.12, 0.24);
const FAINT: Color = Color::srgb(0.42, 0.37, 0.46);
const RED: Color = Color::srgb(0.75, 0.08, 0.10);

/// A button on paper, with its resting colour.
#[derive(Component)]
struct Inked(Color);

fn hover(mut q: Query<(&Interaction, &Inked, &mut BackgroundColor), Changed<Interaction>>) {
    for (i, own, mut bg) in q.iter_mut() {
        bg.0 = if *i == Interaction::Hovered { WARM } else { own.0 };
    }
}

fn sheet(p: &mut ChildSpawnerCommands, node: Node, tilt: f32, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(20.0)),
            border: UiRect { bottom: Val::Px(8.0), right: Val::Px(6.0), ..UiRect::all(Val::Px(3.5)) },
            row_gap: Val::Px(6.0),
            ..node
        },
        BackgroundColor(PAPER),
        BorderColor(BLACK),
        Transform::from_rotation(Quat::from_rotation_z(tilt)),
        Interaction::default(),
    ))
    .with_children(f);
}

fn inked(p: &mut ChildSpawnerCommands, action: Action, width: Val, height: f32, bg: Color, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Button,
        action,
        Inked(bg),
        Node {
            width,
            height: Val::Px(height),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(2.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(bg),
        BorderColor(BLACK),
        BorderRadius::all(Val::Px(9.0)),
    ))
    .with_children(f);
}

/// A picture and a word side by side.
fn worded(c: &mut ChildSpawnerCommands, b: &B, icon: Icon, label: &str, size: f32) {
    c.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(9.0), ..default() }).with_children(|c| {
        c.spawn(b.icon(icon, size * 1.15, BLACK));
        c.spawn(b.text(label, size, BLACK));
    });
}

fn row(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Row, width: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, column_gap: Val::Px(gap), ..default() }
}

fn cities(m: &Member) -> String {
    m.cities.iter().map(|c| tr(CITIES[*c].name)).collect::<Vec<_>>().join(tr(", "))
}

pub fn build(commands: &mut Commands, b: &B, crew: &Crew, p: &Progress, settings: &Settings, page: &CrewPage) {
    let root = center_root(commands, false);
    if page.collection {
        commands.entity(root).insert(BackgroundColor(Color::srgba(0.01, 0.01, 0.02, 0.55))).with_children(|r| collection(r, b, crew, p));
        return;
    }
    commands.entity(root).with_children(|r| {
        r.spawn(Node { padding: UiRect::axes(Val::Px(26.0), Val::Px(20.0)), height: Val::Percent(100.0), ..row(0.0) }).with_children(|r| {
            sheet(r, Node { width: Val::Px(400.0), ..default() }, 0.006, |q| roll_call(q, b, crew, page));
            sheet(r, Node { width: Val::Px(400.0), ..default() }, -0.006, |q| portrait(q, b, crew, p, settings, page));
        });
    });
}

fn roll_call(q: &mut ChildSpawnerCommands, b: &B, crew: &Crew, page: &CrewPage) {
    let list: Vec<(usize, &Member)> = crew.joined().collect();
    q.spawn(b.text("My crew", 40.0, BLACK));
    if list.is_empty() {
        q.spawn(b.text("Nobody yet. Every plumling you bring home joins your crew, and travels on with you to the next city.", 20.0, PLUM));
    } else {
        q.spawn(b.text(say("{0} of {1} have joined", &[&list.len(), &full_crew().max(list.len())]), 18.0, FAINT));
    }
    q.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(8.0), row_gap: Val::Px(7.0), margin: UiRect::vertical(Val::Px(6.0)), ..row(0.0) }).with_children(|g| {
        for (i, m) in list.iter().skip(page.page * PAGE).take(PAGE) {
            inked(g, Action::Crew(Act::Who(*i)), Val::Px(170.0), 48.0, if *i == page.who { ACCENT } else { PAPER }, |c| {
                c.spawn(b.text(m.name.clone(), 19.0, BLACK));
                let line = say("{0}, from {1}", &[&m.nature.word(), &tr(CITIES[m.from].name)]);
                c.spawn(b.text(line.as_str(), fit(&line, 12.5, 158.0), PLUM));
            });
        }
    });
    let pages = list.len().div_ceil(PAGE);
    if pages > 1 {
        q.spawn(row(8.0)).with_children(|r| {
            arrow(r, b, "<", Act::Page(-1));
            r.spawn(b.text(say("Page {0} of {1}", &[&(page.page + 1), &pages]), 17.0, PLUM));
            arrow(r, b, ">", Act::Page(1));
        });
    }
    if !crew.lost.is_empty() {
        let last: Vec<&str> = crew.lost.iter().rev().take(3).map(|s| s.as_str()).collect();
        let last = last.join(tr(", "));
        let line = match crew.lost.len() {
            0..=3 => say("Not forgotten: {0}.", &[&last]),
            n => say("Not forgotten: {0} and {1} more.", &[&last, &(n - 3)]),
        };
        q.spawn(b.text(line, 15.0, FAINT));
    }
    inked(q, Action::CloseCrew, Val::Percent(100.0), 46.0, PALE, |c| {
        worded(c, b, Icon::Back, "Back", 20.0);
    });
}

fn arrow(r: &mut ChildSpawnerCommands, b: &B, label: &str, a: Act) {
    inked(r, Action::Crew(a), Val::Px(40.0), 38.0, PALE, |c| {
        c.spawn(b.text(label, 20.0, BLACK));
    });
}

fn portrait(q: &mut ChildSpawnerCommands, b: &B, crew: &Crew, p: &Progress, settings: &Settings, page: &CrewPage) {
    if let Some(m) = crew.members.get(page.who).filter(|m| m.joined()) {
        q.spawn(b.text(m.name.clone(), 40.0, BLACK));
        let (from, always) = (tr(CITIES[m.from].name), m.nature.word());
        let line = match crew.members.get(m.friend).filter(|f| f.joined()) {
            Some(f) => say("From {0}, friend of {1}. Always {2}.", &[&from, &f.name, &always]),
            None => say("From {0}. Always {1}.", &[&from, &always]),
        };
        q.spawn(b.text(line, 18.0, PLUM));
        q.spawn(b.text(say("Got home in {0}.", &[&cities(m)]), 16.0, FAINT));
        let usual = if settings.christmas && !m.dressed() { tr("Christmas") } else { tr("As the city does") };
        for (label, kind) in [(tr("Outfit"), Kind::Outfit), (tr("Hat"), Kind::Hat), (tr("Dance"), Kind::Dance)] {
            let list = choices(p, kind);
            let value = match (field(m, kind), kind) {
                (None, Kind::Hat) => tr("Goes with the outfit"),
                (None, Kind::Outfit) => usual,
                (None, Kind::Dance) => tr("As the city does"),
                (Some(k), Kind::Hat) if k == BARE => tr("No hat"),
                // Something this version does not know is not worn either.
                (Some(k), _) => list.iter().find(|i| i.key == k.as_str()).map_or(tr("As the city does"), |i| tr(i.name)),
            };
            q.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
                arrow(r, b, "<", Act::Turn(kind, -1));
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() }).with_children(|c| {
                    c.spawn(b.text(say("{0}: {1} to pick from", &[&label, &list.len()]), 13.0, FAINT));
                    c.spawn(b.text(value, fit(value, 21.0, 262.0), BLACK));
                });
                arrow(r, b, ">", Act::Turn(kind, 1));
            });
        }
        q.spawn(b.text("Those you dress travel first, and keep it on at Christmas too.", 14.0, FAINT));
        inked(q, Action::Crew(Act::Same), Val::Percent(100.0), 44.0, PALE, |c| {
            worded(c, b, Icon::Crew, "The same for everyone", 18.0);
        });
    } else {
        q.spawn(b.text("The wardrobe", 40.0, BLACK));
        q.spawn(b.text("Outfits, hats and dances from nine cities wait here for your crew.", 18.0, PLUM));
    }
    let have = all().filter(|i| i.won(p)).count();
    let every = all().filter(|i| i.exists(p)).count();
    let fresh = crew.new.len();
    inked(q, Action::Crew(Act::Collection), Val::Percent(100.0), 54.0, ACCENT, |c| {
        worded(c, b, Icon::Shirt, "Collection", 20.0);
        c.spawn(b.text(if fresh > 0 { say("{0} of {1} won, {2} new", &[&have, &every, &fresh]) } else { say("{0} of {1} won", &[&have, &every]) }, 14.0, PLUM));
    });
    // The nearest things to win.
    let next: Vec<Item> = all().filter(|i| i.exists(p) && !i.won(p) && i.city <= first_open_city(p)).take(2).collect();
    for i in next {
        q.spawn(b.text(say("Next: {0}. {1} in {2}.", &[&tr(i.name), &i.how_to(), &tr(CITIES[i.city].name)]), 14.0, PLUM));
    }
}

/// The furthest city worth pointing at: the first one with something left to win.
fn first_open_city(p: &Progress) -> usize {
    all().find(|i| i.exists(p) && !i.won(p)).map_or(0, |i| i.city)
}

fn collection(r: &mut ChildSpawnerCommands, b: &B, crew: &Crew, p: &Progress) {
    sheet(r, Node { width: Val::Px(1230.0), padding: UiRect::axes(Val::Px(20.0), Val::Px(12.0)), ..default() }, 0.0, |q| {
        q.spawn(row(10.0)).with_children(|r| {
            r.spawn(b.text("Collection", 34.0, BLACK));
            let who = crew.joined().next().is_some();
            r.spawn(b.text(if who { tr("Pick something you have won to put it on.") } else { tr("Bring somebody home first, then dress them up here.") }, 17.0, PLUM));
            inked(r, Action::Crew(Act::Collection), Val::Px(130.0), 40.0, PALE, |c| {
                worded(c, b, Icon::Cross, "Close", 19.0);
            });
        });
        for (city, place) in CITIES.iter().enumerate() {
            q.spawn(row(8.0)).with_children(|r| {
                r.spawn(Node { width: Val::Px(120.0), ..default() }).with_children(|c| {
                    c.spawn(b.text(place.name, 19.0, BLACK));
                });
                for (i, item) in shelf(city).iter().enumerate().filter(|(_, i)| i.exists(p)) {
                    let won = item.won(p);
                    let new = crew.new.iter().any(|k| k == item.key);
                    inked(r, Action::Crew(Act::Pick(city, i)), Val::Px(200.0), 56.0, if won { WARM } else { PALE }, |c| {
                        c.spawn(b.text(item.name, fit(item.name, 17.0, 184.0), if won { BLACK } else { FAINT }));
                        let what = match item.kind {
                            Kind::Outfit => tr("Outfit and hat"),
                            Kind::Hat => tr("Hat"),
                            Kind::Dance => tr("Dance"),
                        };
                        match (won, new) {
                            (true, true) => c.spawn(b.text(say("New! {0}", &[&what]), 13.0, RED)),
                            (true, false) => c.spawn(b.text(what, 13.0, PLUM)),
                            _ => c.spawn(b.text(item.how_to(), fit(&item.how_to(), 13.0, 184.0), FAINT)),
                        };
                    });
                }
            });
        }
    });
}

// ---------- the stage ----------

#[derive(Component)]
struct Stage;

/// How far the camera stands from the stage.
const NEAR: f32 = 7.4;

/// Puts the chosen one and a friend in front of the city, and holds the camera on them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show_off(
    mut commands: Commands,
    (ui, page, crew, progress, settings): (Res<UiState>, Res<CrewPage>, Res<Crew>, Res<Progress>, Res<Settings>),
    game: Res<Game>,
    kit: Res<Kit>,
    mut rig: ResMut<CamRig>,
    mut stage: Query<(Entity, &mut Transform), With<Stage>>,
    mut held: Local<Option<(Vec3, f32)>>,
    mut shown: Local<Vec<(usize, Wear, Option<usize>)>>,
) {
    let clear = |commands: &mut Commands, stage: &Query<(Entity, &mut Transform), With<Stage>>| stage.iter().for_each(|(e, _)| commands.entity(e).despawn());
    if ui.screen != Screen::Crew {
        if let Some((target, dist)) = held.take() {
            // Unless a level was loaded meanwhile and has set up its own view.
            if rig.goal_dist == NEAR {
                (rig.goal_target, rig.goal_dist) = (target, dist);
            }
            clear(&mut commands, &stage);
            shown.clear();
        }
        return;
    }
    // Well in front of the level, which becomes part of the view behind.
    let at = Vec3::new(rig.bounds.x * 0.5, rig.bounds.y * 0.5 + 2.0, 34.0);
    if held.is_none() || rig.goal_dist != NEAR {
        *held = Some((rig.goal_target, rig.goal_dist));
    }
    rig.goal_target = at + Vec3::Y * 0.72;
    rig.target = rig.goal_target;
    (rig.goal_dist, rig.dist) = (NEAR, NEAR);
    let turn = Quat::from_rotation_y(rig.yaw);
    for (_, mut tf) in stage.iter_mut() {
        (tf.translation, tf.rotation) = (at, turn);
    }
    let friend = crew.members.get(page.who).map(|m| m.friend);
    let cast: Vec<(usize, Wear, Option<usize>)> = [Some(page.who), friend]
        .into_iter()
        .flatten()
        .filter_map(|i| Some((i, crew.members.get(i).filter(|m| m.joined())?)))
        .map(|(i, m)| (i, costume(&kit, &settings, &crew, game.city, i as u32), dance_of(m.dance.as_deref(), game.city, &progress)))
        .collect();
    if *shown == cast {
        return;
    }
    clear(&mut commands, &stage);
    commands.spawn((Stage, Transform::from_translation(at).with_rotation(turn), Visibility::default())).with_children(|s| {
        for (i, (_, wear, steps)) in cast.iter().enumerate() {
            // The friend stands behind, looking over.
            let (place, yaw) = if i == 0 { (Vec3::new(-0.30, 0.0, 0.5), 0.22) } else { (Vec3::new(0.85, 0.0, -0.9), -0.30) };
            s.spawn((Transform::from_translation(place), Visibility::default())).with_children(|spot| {
                spot.spawn((
                    Mesh3d(kit.disc.clone()),
                    MeshMaterial3d(kit.cord.clone()),
                    Transform::from_xyz(0.0, -0.09, 0.0).with_scale(Vec3::new(0.62, 0.16, 0.62)),
                ));
                spot.spawn((Dancer::new(*steps, yaw), Transform::from_scale(Vec3::splat(SCALE)), Visibility::default())).with_children(|root| dress(root, &kit, wear));
            });
        }
    });
    *shown = cast;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::Nature;
    use plumlings_core::PER_WORLD;

    fn member(name: &str, friend: usize) -> Member {
        Member { name: name.into(), nature: Nature::Shy, from: 0, cities: vec![0], friend, outfit: None, hat: None, dance: None }
    }

    #[test]
    fn only_what_was_won_can_be_worn() {
        let mut p = Progress { done: vec![vec![false; PER_WORLD]; 3], best: vec![vec![None; PER_WORLD]; 3], ..Default::default() };
        let list = offers(Kind::Outfit, &p);
        assert_eq!(list, [None]);
        p.done[0][0] = true;
        assert_eq!(offers(Kind::Outfit, &p).len(), 2);
        assert_eq!(offers(Kind::Hat, &p).len(), 3);
        let m = Member { outfit: Some("paris_a".into()), ..member("Hugo", 1) };
        assert_eq!(place(&m, Kind::Outfit, &offers(Kind::Outfit, &p)), 1);
    }
}
