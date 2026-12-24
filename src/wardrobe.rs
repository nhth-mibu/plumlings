//! What a crew can win: outfits, hats and dances from every city, and how each is won.

use crate::lang::{say, tr};
use crate::look::{city_of, CITIES};
use crate::settings::Progress;
use plumlings_core::{CLASSIC, EVENTS, PER_WORLD};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Outfit,
    Hat,
    Dance,
}

/// How an item is won in its city.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    /// Finish this many levels there.
    Levels(usize),
    /// Finish the landmark level.
    Landmark,
    /// Finish every level there.
    Whole,
    /// Finish the city's festive level.
    Festival,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Item {
    /// Its line in cast.txt or hats.txt; dances have a key of their own.
    pub key: &'static str,
    pub name: &'static str,
    pub city: usize,
    pub kind: Kind,
    pub how: How,
}

/// The key for bare hair, which everybody owns.
pub const BARE: &str = "bare";


struct Shelf {
    outfits: [(&'static str, &'static str); 2],
    /// The hats that belong to those outfits.
    hats: [&'static str; 2],
    souvenir: (&'static str, &'static str),
    festive: (&'static str, &'static str),
    festival: &'static str,
    dance: &'static str,
}

#[rustfmt::skip]
const SHELVES: [Shelf; 9] = [
    Shelf { outfits: [("paris_a", "Sailor"), ("paris_b", "Alsace dress")], hats: ["Red beret", "Great black bow"],
        souvenir: ("paris_tower", "Tower beret"), festive: ("paris_festive", "Liberty cap"), festival: "Bastille Day", dance: "Can-can" },
    Shelf { outfits: [("london_a", "Royal guard"), ("london_b", "Pearly queen")], hats: ["Bearskin", "Feather hat"],
        souvenir: ("london_bus", "Double-decker"), festive: ("london_festive", "Rocket hat"), festival: "Bonfire Night", dance: "Knees-up" },
    Shelf { outfits: [("rome_a", "Centurion"), ("rome_b", "Ciociara")], hats: ["Crested helmet", "Headcloth"],
        souvenir: ("rome_gelato", "Dropped gelato"), festive: ("rome_festive", "Beach parasol"), festival: "Ferragosto", dance: "Tarantella" },
    Shelf { outfits: [("copenhagen_a", "Red waistcoat"), ("copenhagen_b", "Shawl and apron")], hats: ["Knitted cap", "Bonnet"],
        souvenir: ("copenhagen_swan", "Proud swan"), festive: ("copenhagen_festive", "Crown of candles"), festival: "Christmas in Copenhagen", dance: "Harbour reel" },
    Shelf { outfits: [("tokyo_a", "Festival coat"), ("tokyo_b", "Kimono")], hats: ["Festival headband", "Hair flowers"],
        souvenir: ("tokyo_cat", "Lucky cat"), festive: ("tokyo_festive", "Cherry blossom"), festival: "Cherry blossom time", dance: "Bon dance" },
    Shelf { outfits: [("seoul_a", "Scholar's hanbok"), ("seoul_b", "Rainbow hanbok")], hats: ["Horsehair hat", "Jewelled cap"],
        souvenir: ("seoul_tiger", "Tiger cub"), festive: ("seoul_festive", "Moon rabbit"), festival: "Chuseok", dance: "Fan dance" },
    Shelf { outfits: [("istanbul_a", "Bazaar vest"), ("istanbul_b", "Caftan")], hats: ["Fez", "Veiled cap"],
        souvenir: ("istanbul_tea", "Glass of tea"), festive: ("istanbul_festive", "Giant tulip"), festival: "Tulip festival", dance: "Halay" },
    Shelf { outfits: [("shanghai_a", "Tang jacket"), ("shanghai_b", "Qipao")], hats: ["Melon cap", "Peony buns"],
        souvenir: ("shanghai_panda", "Sleepy panda"), festive: ("shanghai_festive", "Dragon boat"), festival: "Dragon Boat", dance: "Ribbon dance" },
    Shelf { outfits: [("hanoi_a", "Blue ao dai"), ("hanoi_b", "Yellow ao dai")], hats: ["Silk turban", "Non la"],
        souvenir: ("hanoi_turtle", "Lake turtle"), festive: ("hanoi_festive", "Kumquat tree"), festival: "Tet", dance: "Bamboo dance" },
];

/// One key for each city's dance.
#[rustfmt::skip]
pub const DANCES: [&str; 9] = ["dance_paris", "dance_london", "dance_rome", "dance_copenhagen", "dance_tokyo", "dance_seoul", "dance_istanbul", "dance_shanghai", "dance_hanoi"];

/// Everything won in one city, in the order the collection shows it. An outfit brings its hat along.
pub fn shelf(city: usize) -> [Item; 5] {
    let s = &SHELVES[city];
    let item = |(key, name), kind, how| Item { key, name, city, kind, how };
    [
        item(s.outfits[0], Kind::Outfit, How::Levels(1)),
        item(s.outfits[1], Kind::Outfit, How::Levels(2)),
        item((DANCES[city], s.dance), Kind::Dance, How::Landmark),
        item(s.souvenir, Kind::Hat, How::Whole),
        item(s.festive, Kind::Hat, How::Festival),
    ]
}

/// The hat that comes with an outfit, to wear with any other.
fn own_hats(city: usize) -> [Item; 2] {
    let s = &SHELVES[city];
    [0, 1].map(|i| Item { key: s.outfits[i].0, name: s.hats[i], city, kind: Kind::Hat, how: How::Levels(i + 1) })
}

pub fn all() -> impl Iterator<Item = Item> {
    (0..CITIES.len()).flat_map(shelf)
}

impl Item {
    pub fn won(&self, p: &Progress) -> bool {
        let done = |i: usize| p.done[self.city / 3].get(i).copied().unwrap_or(false);
        let mut here = (0..PER_WORLD).filter(|i| city_of(self.city / 3, *i) == self.city);
        match self.how {
            How::Levels(n) => here.filter(|i| done(*i)).count() >= n,
            How::Landmark => here.any(|i| i >= CLASSIC && done(i)),
            How::Whole => here.all(done),
            How::Festival => p.done.get(EVENTS).and_then(|r| r.get(self.city)).copied().unwrap_or(false),
        }
    }

    /// Festive hats stay out of sight in a game that has no festive levels.
    pub fn exists(&self, p: &Progress) -> bool {
        self.how != How::Festival || p.done.len() > EVENTS
    }

    pub fn how_to(&self) -> String {
        match self.how {
            How::Levels(1) => tr("Finish a level").into(),
            How::Levels(n) => say("Finish {0} levels", &[&n]),
            How::Landmark => tr("Finish the landmark").into(),
            How::Whole => tr("Finish every level").into(),
            How::Festival => say("Finish {0}", &[&tr(SHELVES[self.city].festival)]),
        }
    }
}

/// The names of everything in here, for the check that all of them are translated.
#[cfg(test)]
pub fn words() -> Vec<&'static str> {
    all().chain((0..CITIES.len()).flat_map(own_hats)).map(|i| i.name).chain(SHELVES.iter().map(|s| s.festival)).collect()
}

/// What can be put on right now, in the order of the cities.
pub fn choices(p: &Progress, kind: Kind) -> Vec<Item> {
    let hats = (0..CITIES.len()).flat_map(|c| own_hats(c).into_iter().filter(move |_| kind == Kind::Hat).chain(shelf(c)));
    hats.filter(|i| i.kind == kind && i.won(p)).collect()
}

/// The dance a plumling does: its own, or else that of the city once it is won.
pub fn dance_of(own: Option<&str>, city: usize, p: &Progress) -> Option<usize> {
    match own {
        Some(k) => DANCES.iter().position(|d| *d == k),
        None => shelf(city)[2].won(p).then_some(city),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Progress {
        Progress { done: vec![vec![false; PER_WORLD]; 3], best: vec![vec![None; PER_WORLD]; 3], ..Default::default() }
    }

    #[test]
    fn every_item_has_a_look() {
        let keys: Vec<&str> = crate::figure::wardrobe().into_iter().map(|w| w.0).collect();
        for i in all().chain((0..9).flat_map(own_hats)) {
            assert!(i.kind == Kind::Dance || keys.contains(&i.key), "{} is in neither cast.txt nor hats.txt", i.key);
        }
    }

    #[test]
    fn levels_open_the_shelf_step_by_step() {
        let mut p = fresh();
        let won = |p: &Progress| shelf(0).map(|i| i.won(p));
        assert_eq!(won(&p), [false; 5]);
        p.done[0][0] = true;
        assert_eq!(won(&p), [true, false, false, false, false]);
        assert_eq!(choices(&p, Kind::Hat).len(), 1);
        p.done[0][CLASSIC] = true;
        assert_eq!(won(&p), [true, true, true, false, false]);
        for i in 0..PER_WORLD {
            p.done[0][i] |= city_of(0, i) == 0;
        }
        assert_eq!(won(&p), [true, true, true, true, false]);
        assert!(!shelf(1)[0].won(&p));
        assert!(!shelf(0)[4].exists(&p));
        p.done.push(vec![true]);
        assert!(shelf(0)[4].exists(&p) && shelf(0)[4].won(&p));
    }
}
