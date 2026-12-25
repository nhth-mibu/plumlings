//! City events: each city has a day of the year with a level of its own. The device's calendar
//! opens it around that day, and a level that was finished once stays open.

use crate::lang::{day, day_and_year, say, tr};
use crate::audio::{PlayAt, Sfx};
use crate::fx::{Particles, Puff, Tile};
use crate::game::{CamRig, Game, Kit, LevelEntity, Play};
use crate::landmarks::v;
use crate::look::CITIES;
use crate::party::bead;
use crate::settings::Settings;
use crate::terrain::{liquid_key, MeshBuf};
use bevy::prelude::*;
use chrono::{Datelike, Days, NaiveDate};
use std::f32::consts::TAU;
use plumlings_core::{Cell, Prop, EVENTS};

pub struct FestivalPlugin;

impl Plugin for FestivalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (decorate, rice, air).after(Play));
    }
}

pub struct Festival {
    pub name: &'static str,
    /// Told when the level is first opened.
    pub story: &'static str,
    day: Day,
    /// How many days before and after the day itself the level is open.
    span: (u64, u64),
}

enum Day {
    /// Month and day.
    Fixed(u32, u32),
    /// Follows the moon; month and day for each year from 2026.
    Moon(&'static [(u32, u32); 25]),
}

/// Vietnamese new year. In 2030 it is a day before the Chinese one.
#[rustfmt::skip]
const TET: [(u32, u32); 25] = [
    (2, 17), (2, 6), (1, 26), (2, 13), (2, 2), (1, 23), (2, 11), (1, 31), (2, 19), (2, 8), (1, 28), (2, 15), (2, 4),
    (1, 24), (2, 12), (2, 1), (1, 22), (2, 10), (1, 30), (2, 17), (2, 6), (1, 26), (2, 14), (2, 2), (1, 23),
];
/// The fifth day of the fifth month in China.
#[rustfmt::skip]
const DRAGON_BOATS: [(u32, u32); 25] = [
    (6, 19), (6, 9), (5, 28), (6, 16), (6, 5), (6, 24), (6, 12), (6, 1), (6, 20), (6, 10), (5, 30), (6, 18), (6, 7),
    (5, 27), (6, 14), (6, 3), (6, 22), (6, 11), (5, 31), (6, 19), (6, 8), (5, 29), (6, 15), (6, 4), (6, 23),
];
/// The fifteenth day of the eighth month in Korea.
#[rustfmt::skip]
const CHUSEOK: [(u32, u32); 25] = [
    (9, 25), (9, 15), (10, 3), (9, 22), (9, 12), (10, 1), (9, 19), (9, 8), (9, 27), (9, 16), (10, 4), (9, 24), (9, 13),
    (10, 2), (9, 21), (9, 10), (9, 28), (9, 17), (10, 5), (9, 25), (9, 15), (10, 4), (9, 22), (9, 11), (9, 30),
];

/// One for each city, in the order of `CITIES`.
#[rustfmt::skip]
pub const FESTIVALS: [Festival; 9] = [
    Festival { name: "Bastille Day", day: Day::Fixed(7, 14), span: (7, 7), story: "On the fourteenth of July the whole of Paris is out on the quays, waiting for the sky to light up. Somebody has set off the ground fountains early." },
    Festival { name: "Bonfire Night", day: Day::Fixed(11, 5), span: (7, 7), story: "Remember, remember the fifth of November. In 1605 there was gunpowder in the cellars of Parliament. Tonight there are only plumlings." },
    Festival { name: "Ferragosto", day: Day::Fixed(8, 15), span: (7, 7), story: "In the middle of August Rome shuts its shops and goes to the sea. The holiday is as old as Emperor Augustus. The melon is this morning's." },
    Festival { name: "Christmas", day: Day::Fixed(12, 24), span: (23, 7), story: "Hearts of woven paper hang in every window, and the whole family dances round the tree. Someone has locked the door from the inside. Luckily there is another way in." },
    Festival { name: "Cherry blossom", day: Day::Fixed(3, 30), span: (10, 11), story: "For a week or so, all of Tokyo sits under the cherry trees and looks up. Then the wind comes, and the petals fly. So can you." },
    Festival { name: "Chuseok", day: Day::Moon(&CHUSEOK), span: (7, 7), story: "The harvest is in and the moon is full. In Seoul people go home to their families, share rice cakes and make a wish. They say a rabbit up there is pounding rice too." },
    Festival { name: "Tulip festival", day: Day::Fixed(4, 15), span: (14, 15), story: "Tulips grew in the gardens of Istanbul long before Holland heard of them. Every April millions of them open at once, terrace above terrace." },
    Festival { name: "Dragon Boat Festival", day: Day::Moon(&DRAGON_BOATS), span: (7, 7), story: "On the fifth day of the fifth month the long boats race, and the drummer in the bow sets the pace. They will not wait for anybody." },
    Festival { name: "Tet", day: Day::Moon(&TET), span: (7, 14), story: "Tet is the first morning of spring. Peach blossom stands in every doorway in Hanoi, and a tall bamboo pole keeps bad luck away. Until someone rolls a drum into it." },
];

impl Festival {
    fn day_in(&self, year: i32) -> Option<NaiveDate> {
        let (m, d) = match self.day {
            Day::Fixed(m, d) => (m, d),
            // The moon returns to nearly the same dates every 19 years.
            Day::Moon(table) => {
                let mut i = year - 2026;
                while i >= table.len() as i32 {
                    i -= 19;
                }
                *table.get(usize::try_from(i).ok()?)?
            }
        };
        NaiveDate::from_ymd_opt(year, m, d)
    }

    /// First and last day the level is open in a year.
    fn window(&self, year: i32) -> Option<(NaiveDate, NaiveDate)> {
        let day = self.day_in(year)?;
        Some((day.checked_sub_days(Days::new(self.span.0))?, day.checked_add_days(Days::new(self.span.1))?))
    }

    /// The window that is open on this day, or else the next one.
    pub fn next(&self, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
        (today.year()..=today.year() + 1).filter_map(|y| self.window(y)).find(|w| today <= w.1)
    }

    pub fn is_on(&self, today: NaiveDate) -> bool {
        self.next(today).is_some_and(|w| today >= w.0)
    }
}

/// The date on this device. PLUMLINGS_DATE=2027-02-06 sets another one.
pub fn today() -> NaiveDate {
    std::env::var("PLUMLINGS_DATE").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| chrono::Local::now().date_naive())
}

/// What to say about a festival's dates.
pub fn when(f: &Festival, today: NaiveDate) -> String {
    let Some((from, to)) = f.next(today) else { return String::new() };
    if today >= from {
        say("On now, until {0}", &[&day(to)])
    } else {
        say("Opens {0}", &[&day_and_year(from)])
    }
}

/// With its city, such as "Tet in Hanoi".
fn full_name(f: &Festival) -> String {
    let city = FESTIVALS.iter().position(|g| g.name == f.name).map_or("", |i| tr(CITIES[i].name));
    say("{0} in {1}", &[&tr(f.name), &city])
}

/// One line for the world menu: what is on, or what comes next.
pub fn headline(today: NaiveDate) -> String {
    if let Some(f) = FESTIVALS.iter().filter(|f| f.is_on(today)).min_by_key(|f| f.next(today).map(|w| w.1)) {
        return say("{0}. {1}", &[&full_name(f), &when(f, today)]);
    }
    let next = FESTIVALS.iter().filter_map(|f| Some((f.next(today)?.0, f))).min_by_key(|n| n.0);
    next.map_or(String::new(), |(_, f)| say("Next: {0}. {1}", &[&full_name(f), &when(f, today)]))
}

/// Puts up the decorations with an event's level.
fn decorate(mut commands: Commands, game: Res<Game>, kit: Res<Kit>, mut meshes: ResMut<Assets<Mesh>>, old: Query<(), With<Decorations>>) {
    if game.world != EVENTS || !old.is_empty() {
        return;
    }
    let mesh = meshes.add(crate::party::decorations(&game.sim, game.city).into_mesh());
    commands.spawn((LevelEntity, Decorations, Mesh3d(mesh), MeshMaterial3d(kit.shell.clone()), Transform::default()));
}

#[derive(Component)]
struct Decorations;

const RICE: [f32; 4] = [0.98, 0.80, 0.42, 1.0];
const FRONT: f32 = 1.52;
const BACK: f32 = -1.82;

/// The harvest in Seoul's granary, and which cells it was last drawn for.
#[derive(Component)]
struct Rice(u64);

/// Loose snow pours like rice, so in Seoul it is rice: pale grains drawn over it.
fn rice(mut commands: Commands, game: Res<Game>, kit: Res<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut heap: Query<(&mut Rice, &mut Mesh3d)>) {
    if game.world != EVENTS || game.land() == 1 {
        return;
    }
    let sim = &game.sim;
    let grain = |x: i32, y: i32| sim.get(x, y) == Cell::Snow;
    let key = liquid_key(sim, Cell::Snow);
    if heap.single().is_ok_and(|h| h.0 .0 == key) || !sim.level.grid.contains(&Cell::Snow) {
        return;
    }
    let mut m = MeshBuf::default();
    for (x, y) in (0..sim.h).flat_map(|y| (0..sim.w).map(move |x| (x, y))).filter(|c| grain(c.0, c.1)) {
        let (fx, fy) = (x as f32, y as f32);
        // A skin just outside the ground the rice stands for, without seams between the cells.
        let edge = |dx: i32, dy: i32| if grain(x + dx, y + dy) { 0.0 } else { 0.06 };
        let (x0, x1, y1) = (fx - edge(-1, 0), fx + 1.0 + edge(1, 0), fy + 1.0 + edge(0, 1));
        m.quad([v(x0, fy, FRONT), v(x1, fy, FRONT), v(x1, y1, FRONT), v(x0, y1, FRONT)], Vec3::Z, RICE);
        if !grain(x, y + 1) {
            m.quad([v(x0, y1, FRONT), v(x1, y1, FRONT), v(x1, y1, BACK), v(x0, y1, BACK)], Vec3::Y, RICE);
        }
        if !grain(x - 1, y) {
            m.quad([v(x0, fy, BACK), v(x0, fy, FRONT), v(x0, y1, FRONT), v(x0, y1, BACK)], Vec3::NEG_X, RICE);
        }
        if !grain(x + 1, y) {
            m.quad([v(x1, fy, FRONT), v(x1, fy, BACK), v(x1, y1, BACK), v(x1, y1, FRONT)], Vec3::X, RICE);
        }
        let mut r = crate::fx::Rng((x * 71 + y * 977 + 5) as u32);
        for _ in 0..6 {
            let tone = r.r(0.72, 1.0);
            bead(&mut m, v(fx + r.f(), fy + r.f(), FRONT), v(0.12, 0.06, 0.05), [tone, tone * 0.84, tone * 0.48, 1.0]);
        }
        if !grain(x, y + 1) {
            for _ in 0..5 {
                bead(&mut m, v(fx + r.f(), fy + 1.04, r.r(-1.4, 1.4)), v(0.30, 0.13, 0.28), RICE);
            }
        }
    }
    let mesh = meshes.add(m.into_mesh());
    if let Ok((mut was, mut old)) = heap.single_mut() {
        was.0 = key;
        old.0 = mesh;
    } else {
        commands.spawn((LevelEntity, Rice(key), Mesh3d(mesh), MeshMaterial3d(kit.shell.clone()), Transform::default()));
    }
}

/// Petals, confetti and fireworks.
#[allow(clippy::too_many_arguments)]
fn air(time: Res<Time>, game: Res<Game>, settings: Res<Settings>, rig: Res<CamRig>, mut ps: ResMut<Particles>, mut at: EventWriter<PlayAt>, mut owed: Local<f32>, mut fuse: Local<f32>) {
    if game.world != EVENTS || settings.particles == 0 || !game.running_any() {
        return;
    }
    let k = [0.0, 0.4, 0.7, 1.1][settings.particles.min(3)];
    let dt = time.delta_secs().min(0.1);
    let mut r = ps.rng();
    let span = rig.dist * 0.8;
    // Colours of what drifts by, and how much of it there is.
    #[rustfmt::skip]
    let (petals, rate): (&[[f32; 3]], f32) = match game.city {
        0 => (&[[0.05, 0.12, 0.55], [0.95, 0.95, 0.95], [0.80, 0.05, 0.05]], 10.0),
        2 => (&[[0.30, 0.55, 0.12], [0.85, 0.75, 0.20]], 3.0),
        4 => (&[[0.98, 0.62, 0.74], [1.0, 0.80, 0.86], [0.95, 0.48, 0.63]], 34.0),
        5 => (&[[0.85, 0.26, 0.05], [0.92, 0.55, 0.08], [0.70, 0.10, 0.05]], 12.0),
        6 => (&[[0.85, 0.08, 0.08], [0.98, 0.70, 0.08], [0.95, 0.45, 0.62]], 14.0),
        8 => (&[[0.95, 0.35, 0.50], [0.98, 0.55, 0.65], [0.98, 0.78, 0.20]], 18.0),
        _ => (&[], 0.0),
    };
    *owed = (*owed + dt * rate * k).min(8.0);
    while *owed > 1.0 {
        *owed -= 1.0;
        let [red, green, blue] = petals[(r.f() * petals.len() as f32) as usize % petals.len()];
        let c = Vec4::new(red, green, blue, 1.0);
        let s = r.r(0.15, 0.25);
        ps.add(Puff {
            pos: Vec3::new(rig.target.x + (r.f() - 0.6) * span * 1.9, rig.target.y + span * r.r(0.1, 0.6), r.r(-6.0, 4.0)),
            vel: Vec3::new(r.r(0.5, 1.8), -r.r(0.5, 1.3), r.r(-0.2, 0.2)),
            life: 9.0,
            size: (s, s),
            from: c,
            to: c,
            tile: Tile::Chip,
            spin: r.r(-3.5, 3.5),
            ..default()
        });
    }
    // The bonfire burns taller than any vent.
    for g in game.sim.gizmos.iter().filter(|g| g.prop == Prop::Bonfire) {
        for _ in 0..(110.0 * k * dt + r.f()) as usize {
            let side = r.r(-1.0, 1.0);
            ps.add(Puff {
                pos: v(g.x as f32 + g.w as f32 * (0.5 + side * 0.36), g.y as f32 + r.r(0.1, 1.2), r.r(-0.5, 1.2)),
                vel: v(-side * 1.1, r.r(3.0, 6.5), 0.0),
                life: r.r(0.4, 0.8),
                // Solid tongues that shrink: soft ones drown in a bright sky.
                size: (r.r(0.6, 1.1), 0.05),
                from: Vec4::new(1.0, r.r(0.30, 0.70), 0.02, 1.0),
                to: Vec4::new(0.90, 0.08, 0.01, 1.0),
                tile: Tile::Drop,
                stretch: 0.07,
                ..default()
            });
        }
    }
    // Paris, London and Hanoi let off fireworks, high up behind the level.
    if !matches!(game.city, 0 | 1 | 8) {
        return;
    }
    *fuse -= dt;
    if *fuse > 0.0 {
        return;
    }
    *fuse = r.r(0.8, 2.4);
    let c = Vec3::new(rig.target.x + (r.f() - 0.5) * span * 1.6, rig.target.y + span * r.r(0.25, 0.50), r.r(-14.0, -8.0));
    let hue = [Vec3::new(0.95, 0.06, 0.03), Vec3::new(1.0, 0.58, 0.03), Vec3::new(0.04, 0.16, 0.90), Vec3::new(0.05, 0.55, 0.12), Vec3::new(0.85, 0.08, 0.50)][(r.f() * 5.0) as usize % 5];
    let (n, size) = ((80.0 * k) as usize, r.r(5.0, 8.5));
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        // Two rings and a loose middle.
        let out = [1.0, 0.62, r.f()][i % 3] * size;
        ps.add(Puff {
            pos: c,
            vel: Vec3::new(a.cos() * out, a.sin() * out + 0.8, r.r(-1.0, 1.0)),
            life: r.r(1.0, 1.8),
            // Flat colour, not light: light alone would drown in a bright sky.
            size: (0.95, 0.22),
            from: hue.extend(1.0),
            to: hue.extend(1.0),
            tile: Tile::Drop,
            drag: 1.3,
            gravity: 1.6,
            stretch: 0.06,
            ..default()
        });
    }
    ps.add(Puff { pos: c, life: 0.25, size: (0.8, 4.0), from: Vec4::new(1.0, 0.95, 0.8, 0.9), to: Vec4::new(1.0, 0.9, 0.7, 0.0), light: 0.5, tile: Tile::Glow, ..default() });
    at.write(PlayAt(Sfx::Sizzle, c, if game.demo { 0.05 } else { 0.16 }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn events_open_and_close_with_the_calendar() {
        let tet = &FESTIVALS[8];
        assert_eq!(tet.next(day(2026, 12, 22)), Some((day(2027, 1, 30), day(2027, 2, 20))));
        assert!(!tet.is_on(day(2027, 1, 29)) && tet.is_on(day(2027, 1, 30)));
        assert!(tet.is_on(day(2027, 2, 20)) && !tet.is_on(day(2027, 2, 21)));
        // Christmas runs into the last day of the year, and no further.
        let jul = &FESTIVALS[3];
        assert!(jul.is_on(day(2026, 12, 1)) && jul.is_on(day(2026, 12, 31)) && !jul.is_on(day(2027, 1, 1)));
    }

    #[test]
    fn there_is_always_a_next_event() {
        let mut d = day(2026, 1, 1);
        while d < day(2070, 1, 1) {
            assert!(!headline(d).is_empty(), "{d}");
            for f in &FESTIVALS {
                let (a, z) = f.next(d).unwrap_or_else(|| panic!("{} after {d}", f.name));
                assert!(a <= z && d <= z);
            }
            d = d.checked_add_days(Days::new(5)).unwrap();
        }
    }

    /// The moon's festivals stay in their season.
    #[test]
    fn moon_dates_are_in_season() {
        for y in 2026..2070 {
            let at = |i: usize| FESTIVALS[i].day_in(y).unwrap();
            assert!((day(y, 1, 20)..=day(y, 2, 21)).contains(&at(8)), "{y}");
            assert!((day(y, 5, 26)..=day(y, 6, 26)).contains(&at(7)), "{y}");
            assert!((day(y, 9, 6)..=day(y, 10, 9)).contains(&at(5)), "{y}");
        }
    }
}
