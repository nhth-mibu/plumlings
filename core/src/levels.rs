//! What a level is, and the player for the solution each one carries. Solutions are used by the
//! tests, the title demo and the picture hints. The levels themselves are in `classic` and `landmarks`.

use crate::sim::{Cell, Event, Sim, Skill, State, SKILLS};
use crate::works::{Cue, CuePlayer, Gizmo, Mark, Todo};

#[derive(Clone, Debug)]
pub struct Level {
    pub name: String,
    pub hint: String,
    pub world: usize,
    pub index: usize,
    /// One of the city events, which have a row of their own.
    pub event: bool,
    pub w: i32,
    pub h: i32,
    pub grid: Vec<Cell>,
    pub entrance: (i32, i32),
    pub exit: (i32, i32),
    pub count: u32,
    pub need: u32,
    pub rate: u32,
    pub time_s: u32,
    pub skills: [u32; SKILLS],
    pub solution: Vec<Step>,
    /// Cells of ink the player may draw.
    pub ink: u32,
    pub gizmos: Vec<Gizmo>,
    /// Strokes and taps that belong to the solution.
    pub cues: Vec<Cue>,
    /// Hard enough to offer the picture hint.
    pub tough: bool,
}

/// Levels per world: ten classic ones, then one landmark level for each of its three cities.
pub const CLASSIC: usize = 10;
pub const PER_WORLD: usize = 13;

impl Level {
    pub fn cell(&self, x: i32, y: i32) -> Cell {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return Cell::Air;
        }
        self.grid[(y * self.w + x) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Any,
    Nth(u32),
    Same(usize),
    FirstSpawns(u32),
}

#[derive(Clone, Debug)]
pub struct Step {
    pub skill: Skill,
    pub at: Option<(i32, i32)>,
    /// The way the walker faces at `at`.
    pub dir: i32,
    pub need_state: Option<State>,
    pub who: Who,
    /// Waits for the step before it, and then `delay` ticks. Otherwise `delay` counts from the start.
    pub seq: bool,
    pub delay: u32,
}

pub const WORLD_NAMES: [&str; 3] = ["Meadow Isles", "Frost Glacier", "Ember Peaks"];
pub const WORLD_BLURB: [&str; 3] = [
    "Sunny floating islands. Learn every skill.",
    "Icy shelves, cold water and steel. Combine your tools.",
    "Lava and ash. Tight counts and fast crowds.",
];

/// All levels, as worlds[world][level].
pub fn all_levels() -> Vec<Vec<Level>> {
    (0..3).map(|w| crate::classic::levels(w).into_iter().chain(crate::landmarks::levels(w)).collect()).collect()
}

/// Where the city event levels go: a row of their own after the three worlds.
pub const EVENTS: usize = 3;

impl Level {
    /// Where the level is in `whole_game`, together with its `index`. The `world` of a city event
    /// only says what ground it has.
    pub fn row(&self) -> usize {
        if self.event { EVENTS } else { self.world }
    }
    /// Whether the pools hold lava, which water turns to rock.
    pub fn lava(&self) -> bool {
        self.world == 2
    }
}

/// The levels for the festivals, one for each city.
pub fn event_levels() -> Vec<Level> {
    crate::festivals::levels()
}

/// Every level there is: the three worlds, then the city events.
pub fn whole_game() -> Vec<Vec<Level>> {
    all_levels().into_iter().chain([event_levels()]).collect()
}

/// Plays a level's built-in solution step by step.
#[derive(Clone, Default)]
pub struct SolutionPlayer {
    done: Vec<Option<(u32, u32)>>,
    given: Vec<u32>,
    cues: CuePlayer,
    /// The moves made so far.
    pub log: Vec<Mark>,
}

impl SolutionPlayer {
    pub fn new(level: &Level) -> Self {
        SolutionPlayer {
            done: vec![None; level.solution.len()],
            given: vec![0; level.solution.len()],
            cues: CuePlayer::default(),
            log: Vec::new(),
        }
    }

    pub fn update(&mut self, sim: &mut Sim) {
        self.cues.update(sim, &mut self.log);
        let steps = sim.level.solution.clone();
        for (i, st) in steps.iter().enumerate() {
            if self.done[i].is_some() {
                continue;
            }
            if st.seq && i > 0 {
                match self.done[i - 1] {
                    None => continue,
                    Some((t, _)) if sim.tick < t + st.delay => continue,
                    _ => {}
                }
            }
            if !st.seq && sim.tick < st.delay {
                continue;
            }
            if let Who::FirstSpawns(n) = st.who {
                for wi in 0..sim.walkers.len() {
                    if sim.walkers[wi].id < n
                        && self.given[i] <= sim.walkers[wi].id
                        && sim.assign(wi, st.skill)
                    {
                        if self.given[i] == 0 {
                            self.log.push(mark(sim, wi, st.skill));
                        }
                        self.given[i] = sim.walkers[wi].id + 1;
                    }
                }
                if self.given[i] >= n || sim.spawned >= sim.level.count {
                    self.done[i] = Some((sim.tick, 0));
                }
                continue;
            }
            for wi in 0..sim.walkers.len() {
                let w = &sim.walkers[wi];
                let who_ok = match st.who {
                    Who::Any => true,
                    Who::Nth(k) => w.id == k,
                    Who::Same(j) => self.done.get(j).copied().flatten().map(|d| d.1) == Some(w.id),
                    Who::FirstSpawns(_) => false,
                };
                if !who_ok {
                    continue;
                }
                if let Some((x, y)) = st.at {
                    if w.x != x || w.y != y || w.dir != st.dir {
                        continue;
                    }
                }
                let state_ok = match st.need_state {
                    Some(s) => w.state == s,
                    // Whoever is at work already is not the one to sacrifice.
                    None => !(st.skill.on_ground() || (st.skill == Skill::Burst && st.who == Who::Any)) || w.state == State::Walking,
                };
                if !state_ok {
                    continue;
                }
                if sim.assign(wi, st.skill) {
                    self.log.push(mark(sim, wi, st.skill));
                    self.done[i] = Some((sim.tick, sim.walkers[wi].id));
                    break;
                }
            }
        }
    }
}

fn mark(sim: &Sim, i: usize, skill: Skill) -> Mark {
    let w = &sim.walkers[i];
    Mark { tick: sim.tick, at: (w.x as f32 + 0.5, w.y as f32), dir: w.dir, todo: Todo::Give(skill), beat: sim.beat() }
}

/// How a level is solved, in pictures: the moves in order, and the shortest way home.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub marks: Vec<Mark>,
    pub route: Vec<(i32, i32)>,
    /// Bricks laid on the way.
    pub built: Vec<(i32, i32)>,
}

pub fn plan(level: &Level) -> Plan {
    let mut sim = Sim::new(level);
    let mut player = SolutionPlayer::new(level);
    let mut trails: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut home = Vec::new();
    let mut built = Vec::new();
    while !sim.finished {
        player.update(&mut sim);
        sim.step();
        for e in sim.events.drain(..) {
            match e {
                Event::Saved(id) => home.push(id as usize),
                Event::Placed(x, y) => built.push((x, y)),
                _ => {}
            }
        }
        trails.resize(sim.walkers.len(), Vec::new());
        for (w, t) in sim.walkers.iter().zip(&mut trails) {
            if w.active() && t.last() != Some(&(w.x, w.y)) {
                t.push((w.x, w.y));
            }
        }
    }
    let route = home.into_iter().map(|i| std::mem::take(&mut trails[i])).min_by_key(Vec::len).unwrap_or_default();
    Plan { marks: player.log, route, built }
}

/// Runs a level to the end, optionally playing its solution. Returns the number saved.
pub fn run_level(level: &Level, with_solution: bool) -> Sim {
    let mut sim = Sim::new(level);
    let mut player = SolutionPlayer::new(level);
    let limit = level.time_s * 20 + 10;
    while !sim.finished && sim.tick < limit {
        if with_solution {
            player.update(&mut sim);
        }
        sim.step();
        sim.events.clear();
    }
    sim
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::SAFE;
    use crate::works::Kind;

    #[test]
    fn thirteen_levels_each() {
        let all = all_levels();
        assert_eq!(all.len(), 3);
        for w in &all {
            assert_eq!(w.len(), PER_WORLD);
        }
    }

    /// Whoever walks the same way walks in line. Only an overfull pen or a landing squeezes them.
    #[test]
    fn nobody_walks_inside_somebody_else() {
        let (mut all, mut bad) = (0, 0);
        for lv in whole_game().iter().flatten() {
            let mut sim = Sim::new(lv);
            let mut player = SolutionPlayer::new(lv);
            let (mut n, mut m) = (0, 0);
            while !sim.finished {
                player.update(&mut sim);
                sim.step();
                let at: Vec<_> = sim
                    .walkers
                    .iter()
                    .filter(|w| w.active() && !w.lined && w.burst.is_none() && matches!(w.state, State::Walking | State::Tunnel))
                    .map(|w| {
                        let p = w.progress(0.0);
                        let mix = |a: i32, b: i32| a as f32 + (b - a) as f32 * p;
                        (mix(w.from.0, w.x), mix(w.from.1, w.y), w.dir)
                    })
                    .collect();
                n += at.len();
                m += at.iter().enumerate().filter(|(i, a)| at[..*i].iter().any(|b| a.2 == b.2 && (a.0 - b.0).abs() < 0.65 && (a.1 - b.1).abs() < 0.9)).count();
            }
            assert!(m * 100 <= n * 11, "{}: {m} of {n}", lv.name);
            (all, bad) = (all + n, bad + m);
        }
        assert!(bad * 100 <= all * 3, "{bad} of {all}");
    }

    #[test]
    fn every_level_is_solvable() {
        let mut fails = Vec::new();
        for w in whole_game() {
            for lv in w {
                let sim = run_level(&lv, true);
                println!(
                    "{}-{} {:<18} saved {:>2}/{:<2} need {:>2} dead {:>2} t={}s",
                    lv.row() + 1,
                    lv.index + 1,
                    lv.name,
                    sim.saved,
                    lv.count,
                    lv.need,
                    sim.dead,
                    sim.tick / 20
                );
                if sim.saved < lv.need {
                    fails.push(format!("{}-{} {}", lv.row() + 1, lv.index + 1, lv.name));
                }
            }
        }
        assert!(fails.is_empty(), "unsolved: {:?}", fails);
    }

    /// Later levels ask for more moves, and later worlds for more than earlier ones.
    #[test]
    fn levels_get_harder() {
        let moves: Vec<Vec<usize>> = all_levels().iter().map(|w| w[..CLASSIC].iter().map(|l| plan(l).marks.len()).collect()).collect();
        println!("moves: {moves:?}");
        let sum = |m: &[usize]| m.iter().sum::<usize>();
        for m in &moves {
            assert!(sum(&m[7..]) > sum(&m[..3]), "{m:?}");
        }
        assert!(moves.windows(2).all(|m| sum(&m[1]) > sum(&m[0])), "{moves:?}");
    }

    #[test]
    fn vents_are_survived_in_the_pauses_only() {
        let lv = &all_levels()[1][0];
        let (packed, strolling) = (run_level(lv, true), {
            let mut slow = lv.clone();
            slow.cues.clear();
            run_level(&slow, true)
        });
        assert!(packed.saved >= lv.need && strolling.saved < lv.need);
    }

    /// A timed door shuts again, but never on somebody, and its lever works a second time.
    #[test]
    fn timed_door_shuts_and_reopens() {
        let mut lv = all_levels()[1][2].clone();
        (lv.gizmos[1].x, lv.gizmos[1].y) = (12, 4);
        lv.skills = [0; SKILLS];
        // A wall on the left keeps them walking to and fro.
        for y in 4..7 {
            lv.grid[(y * lv.w) as usize] = Cell::Steel;
        }
        let mut sim = Sim::new(&lv);
        let (mut opened, mut shut) = (0, 0);
        for _ in 0..1500 {
            sim.step();
            for e in sim.events.drain(..) {
                match e {
                    Event::Tapped(0 | 1) => opened += 1,
                    Event::Arrived(0) => shut += 1,
                    _ => {}
                }
            }
            for w in sim.walkers.iter().filter(|w| w.active()) {
                assert!(!sim.solid(w.x, w.y), "a door fell on {}", w.id);
            }
        }
        assert!(opened > 2 && shut > 1, "{opened} {shut}");
    }

    #[test]
    fn levels_need_skills() {
        let mut trivial = Vec::new();
        for w in whole_game() {
            for lv in w {
                if lv.row() == 0 && lv.index == 0 {
                    continue;
                }
                let sim = run_level(&lv, false);
                if sim.saved >= lv.need {
                    trivial.push(format!("{} {}/{}", lv.name, sim.saved, lv.need));
                }
            }
        }
        assert!(trivial.is_empty(), "solvable without skills: {:?}", trivial);
    }

    #[test]
    fn climbers_only_climb_real_walls() {
        for lv in whole_game().iter().flatten() {
            for solve in [false, true] {
                let mut sim = Sim::new(lv);
                sim.skills[Skill::Climb.index()] += lv.count;
                let mut player = SolutionPlayer::new(lv);
                while !sim.finished {
                    if solve {
                        player.update(&mut sim);
                    }
                    for i in 0..sim.walkers.len() {
                        sim.assign(i, Skill::Climb);
                    }
                    sim.step();
                    for w in sim.walkers.iter().filter(|w| w.state == State::Climbing) {
                        let wall = w.x + w.dir;
                        assert!((0..sim.w).contains(&wall), "{}: climbs thin air at {},{}", lv.name, w.x, w.y);
                    }
                }
            }
        }
    }

    /// Where the ground runs out at the side of a level and nothing stands in the way, everybody
    /// walks off and falls. A wall there turns them back, climbers too.
    #[test]
    fn open_edges_lead_into_the_deep() {
        let hill = |walled: bool| {
            let mut d = crate::draft::draft(0, 0, "", "", 14, &[(12, 4)]).ends((6, 4), (0, 13)).crowd(4, 4, 90).skill(Skill::Climb, 2);
            if walled {
                d = d.stop(4, 1).stop(4, -1);
            }
            let mut sim = Sim::new(&d.time(60).lv);
            let mut fell = Vec::new();
            while !sim.finished {
                for i in 0..sim.walkers.len() {
                    sim.assign(i, Skill::Climb);
                }
                sim.step();
                for e in sim.events.drain(..) {
                    if let Event::Died { x, kind, .. } = e {
                        fell.push((x, kind));
                    }
                }
            }
            fell
        };
        assert_eq!(hill(false), vec![(12, crate::sim::Death::Fell); 4]);
        assert!(hill(true).is_empty());
    }

    /// Aboard a ride and in the queue for it everybody has a place of their own, and they step
    /// off one after another.
    #[test]
    fn nobody_melts_together_on_rides() {
        let mut rides = 0;
        for lv in whole_game().iter().flatten().filter(|lv| lv.gizmos.iter().any(|g| matches!(g.kind, crate::works::Kind::Ride { .. }))) {
            rides += 1;
            let mut sim = Sim::new(lv);
            let mut player = SolutionPlayer::new(lv);
            let mut left = vec![0; sim.gizmos.len()];
            while !sim.finished {
                player.update(&mut sim);
                sim.step();
                let mut places = std::collections::HashSet::new();
                for w in sim.walkers.iter().filter(|w| w.lined && w.state == State::Walking) {
                    assert!(places.insert((w.x, w.y, w.dir, w.side)), "{}: two in one place at {},{}", lv.name, w.x, w.y);
                }
                for (g, left) in sim.gizmos.iter().zip(&mut left) {
                    let off = |w: &&crate::sim::Walker| {
                        let began = w.active() && !w.riding && w.from != (w.x, w.y) && w.wait + 1 == w.period;
                        began && g.aboard(w.from.0, w.from.1) && !g.aboard(w.x, w.y)
                    };
                    let n = sim.walkers.iter().filter(off).count();
                    assert!(n <= 1 && (n == 0 || *left == 0 || sim.tick - *left >= 8), "{}: a crowd leaves at once", lv.name);
                    if n == 1 {
                        *left = sim.tick;
                    }
                }
            }
            assert!(left.iter().any(|l| *l > 0), "{}: nobody rode", lv.name);
        }
        assert!(rides >= 4);
    }

    /// "Burst all" with only blockers left: the level goes on until their fuses have burned down.
    #[test]
    fn level_waits_for_the_last_fuse() {
        let mut lv = all_levels()[0][0].clone();
        lv.count = 2;
        lv.skills[Skill::Block.index()] = 2;
        let mut sim = Sim::new(&lv);
        for _ in 0..2000 {
            for i in 0..sim.walkers.len() {
                sim.assign(i, Skill::Block);
            }
            if sim.walkers.len() == 1 && sim.walkers[0].state == State::Blocking {
                break;
            }
            sim.step();
        }
        assert!(!sim.finished && sim.walkers[0].state == State::Blocking);
        assert!(!sim.bursting());
        sim.nuke();
        sim.events.clear();
        while !sim.finished {
            // The button stays on "Bursting" as long as anybody is left.
            assert_eq!(sim.bursting(), sim.out() > 0);
            sim.step();
        }
        assert!(!sim.bursting());
        assert_eq!(sim.out(), 0);
        assert!(sim.events.iter().any(|e| matches!(e, crate::sim::Event::Exploded(..))));
    }

    /// A flat floor with walls at both ends, for trying one thing at a time.
    fn yard(fill: &[(i32, i32, i32, i32, Cell)]) -> Level {
        let mut d = crate::draft::draft(0, 0, "", "", 30, &[(1, 28), (30, 5), (1, 28)]).ends((5, 5), (30, 5)).crowd(2, 1, 90);
        for (x, y, w, h, c) in fill {
            d = d.fill(*x, *y, *w, *h, *c);
        }
        d.lv.skills = [9; SKILLS];
        d.lv
    }

    /// Runs until somebody walks at this column, facing right.
    fn until(sim: &mut Sim, x: i32) -> usize {
        for _ in 0..2000 {
            if let Some(i) = sim.walkers.iter().position(|w| w.x == x && w.dir == 1 && w.state == State::Walking) {
                return i;
            }
            sim.step();
        }
        panic!("nobody came by {x}");
    }

    fn run(sim: &mut Sim, ticks: u32) {
        (0..ticks).for_each(|_| sim.step());
    }

    /// One is past the other, who starts to block at any moment, and comes back from a wall later:
    /// it stays on the far side, on flat ground as well as on steps.
    #[test]
    fn a_blocker_blocks_both_ways() {
        type Ground = &'static [(i32, i32, i32, i32, Cell)];
        let grounds: [Ground; 5] = [
            &[],
            &[(12, 5, 8, 1, Cell::Earth)],
            &[(8, 5, 4, 1, Cell::Earth)],
            &[(10, 5, 10, 1, Cell::Earth), (11, 6, 9, 1, Cell::Earth), (12, 7, 8, 1, Cell::Earth), (13, 8, 7, 1, Cell::Earth)],
            &[(8, 5, 5, 1, Cell::Earth), (8, 6, 4, 1, Cell::Earth), (9, 7, 2, 1, Cell::Earth)],
        ];
        let seen = |w: &crate::sim::Walker| w.from.0 as f32 + (w.x - w.from.0) as f32 * w.progress(0.0);
        let mut tried = 0;
        let mut through = Vec::new();
        for (g, ground) in grounds.iter().enumerate() {
            let mut lv = yard(&[ground, &[(17, 5, 3, 25, Cell::Steel)][..]].concat());
            lv.rate = 60;
            let mut sim = Sim::new(&lv);
            for tick in 0..400 {
                sim.step();
                let [a, b] = &sim.walkers[..] else { continue };
                let ahead = seen(a) - seen(b);
                if a.state != State::Walking || b.state != State::Walking || b.dir != 1 || ahead < 0.05 {
                    continue;
                }
                let mut sim = sim.clone();
                if !sim.assign(1, Skill::Block) {
                    continue;
                }
                tried += 1;
                for _ in 0..300 {
                    sim.step();
                    if seen(&sim.walkers[0]) < seen(&sim.walkers[1]) - 0.05 {
                        through.push((g, tick, ahead));
                        break;
                    }
                }
            }
        }
        assert!(tried > 100 && through.is_empty(), "{} of {tried}: {through:?}", through.len());
    }

    #[test]
    fn a_digger_waits_at_rock_until_a_blast_clears_it() {
        let mut sim = Sim::new(&yard(&[(12, 5, 2, 25, Cell::Earth), (14, 5, 2, 25, Cell::Rock), (16, 5, 4, 25, Cell::Earth), (10, 4, 12, 1, Cell::Steel)]));
        let digger = until(&mut sim, 11);
        assert!(sim.assign(digger, Skill::Tunnel));
        run(&mut sim, 400);
        assert_eq!((sim.walkers[digger].state, sim.walkers[digger].x), (State::Tunnel, 13));
        assert_eq!(sim.get(14, 5), Cell::Rock);
        let other = until(&mut sim, 12);
        assert!(other != digger && sim.assign(other, Skill::Burst));
        // It steps aside for the blast, and comes back to the same spot.
        let mut far = 0;
        while sim.dead == 0 {
            sim.step();
            far = 13 - sim.walkers[digger].x;
        }
        assert!(far >= crate::sim::SAFE && sim.get(14, 5) == Cell::Air, "{far} cells away");
        run(&mut sim, 400);
        assert_eq!((sim.saved, sim.dead), (1, 1), "the digger gets through");
    }

    #[test]
    fn a_leg_up_reaches_four_blocks_and_no_more() {
        for (h, up) in [(4, true), (5, false)] {
            let mut sim = Sim::new(&yard(&[(12, 5, 19, h, Cell::Earth)]));
            sim.level = std::sync::Arc::new(Level { exit: (29, 5 + h), ..(*sim.level).clone() });
            let i = until(&mut sim, 9);
            assert!(sim.assign(i, Skill::Boost));
            run(&mut sim, 900);
            assert_eq!(sim.walkers[i].x, 11, "walks on to the wall");
            assert_eq!(sim.saved == 1, up, "{h} high");
        }
    }

    #[test]
    fn a_blanket_saves_whoever_falls_into_it() {
        for catch in [true, false] {
            let mut sim = Sim::new(&yard(&[(1, 5, 9, 12, Cell::Earth)]));
            sim.level = std::sync::Arc::new(Level { entrance: (5, 21), exit: (30, 20), ..(*sim.level).clone() });
            let i = until(&mut sim, 7);
            sim.assign(i, Skill::Glide);
            // The other one waits upstairs until the first is down.
            let j = 1 - i;
            for _ in 0..400 {
                if sim.walkers.get(j).is_some_and(|w| w.state == State::Walking) {
                    sim.assign(j, Skill::Boost);
                }
                if catch && sim.walkers[i].y == 5 && sim.walkers[i].state == State::Walking {
                    sim.assign(i, Skill::Catch);
                }
                sim.step();
                // Two helpers and nobody else end the level after a while.
                if catch && sim.walkers[i].state == State::Catch {
                    break;
                }
            }
            assert!(sim.assign(j, Skill::Climb), "free to go");
            run(&mut sim, 400);
            assert_ne!(sim.walkers[j].state, State::Boost, "went on");
            assert_eq!(sim.dead == 0, catch);
        }
    }

    #[test]
    fn a_plate_holds_its_door_only_while_somebody_stands_on_it() {
        let mut lv = crate::draft::draft(0, 0, "", "", 30, &[(1, 28), (30, 5), (1, 28)]).ends((5, 5), (30, 5)).crowd(2, 1, 1).guarded(20, 5, (9, 5)).lv;
        lv.skills = [9; SKILLS];
        let mut sim = Sim::new(&lv);
        let i = until(&mut sim, 9);
        assert!(sim.assign(i, Skill::Catch));
        run(&mut sim, 60);
        assert!(!sim.solid(20, 5), "open while held");
        assert!(sim.assign(i, Skill::Block) && sim.assign(i, Skill::Burst));
        let mut shut = false;
        for _ in 0..100 {
            sim.step();
            shut |= sim.solid(20, 5);
        }
        assert!(shut, "shut afterwards");
    }

    /// A stroke from a damaged or made-up recording costs nothing: no endless line, no overflow.
    #[test]
    fn wild_strokes_are_refused() {
        let mut lv = yard(&[]);
        lv.ink = 20;
        let mut sim = Sim::new(&lv);
        for (a, b) in [((0.0, 5.0), (1e9, 5.0)), ((5.0, -1e9), (5.0, 1e9)), ((-1e20, 5.0), (1e20, 5.0)), ((1e20, -1e20), (1e20, 1e20)), ((f32::NAN, f32::NAN), (f32::NAN, 9.0)), ((3.0, f32::INFINITY), (9.0, 5.0))] {
            assert!(sim.draw(&[a, b]).is_err(), "{a:?} {b:?}");
        }
        assert!(sim.log.is_empty());
        assert!(sim.draw(&[(10.0, 8.0), (14.0, 8.0)]).is_ok());
    }

    /// A driller who is already far enough from the second fuse stays on the ground.
    #[test]
    fn nobody_climbs_into_thin_air_to_get_away() {
        let mut sim = Sim::new(&yard(&[]));
        let i = until(&mut sim, 12);
        let (x, y) = (sim.walkers[i].x, sim.walkers[i].y);
        let mut bomb = sim.walkers[i].clone();
        (bomb.id, bomb.x, bomb.from, bomb.state, bomb.burst) = (7, x + SAFE, (x + SAFE, y), State::Catch, Some(30));
        sim.walkers.push(bomb);
        let w = &mut sim.walkers[i];
        (w.state, w.wait, w.from) = (State::Dodge, 0, (x, y));
        w.back = Some(crate::sim::Post { x, y, dir: 1, state: State::Drill });
        for _ in 0..25 {
            sim.step();
            assert!(sim.walkers[i].y <= y, "hangs in the air");
        }
    }

    /// The ground under the last blocker is blown away: the level waits until it has come down.
    #[test]
    fn the_level_goes_on_while_a_blocker_falls() {
        let mut lv = yard(&[(12, 5, 6, 3, Cell::Earth), (1, 5, 11, 3, Cell::Earth)]);
        lv.count = 1;
        lv.entrance.1 += 3;
        let mut sim = Sim::new(&lv);
        let i = until(&mut sim, 14);
        assert!(sim.assign(i, Skill::Block));
        sim.skills = [0; SKILLS];
        let (x, y) = (sim.walkers[i].x, sim.walkers[i].y);
        for x in x..18 {
            (5..y).for_each(|y| sim.set(x, y, Cell::Air));
        }
        while !sim.finished {
            sim.step();
        }
        assert_eq!(sim.saved, 1, "walks home after the fall");
    }

    /// Somebody sent off to give a leg-up arrives before the level can end.
    #[test]
    fn the_level_waits_for_a_helper_on_the_way() {
        let mut lv = yard(&[]);
        lv.count = 1;
        let mut sim = Sim::new(&lv);
        let i = until(&mut sim, 22);
        sim.skills = [0; SKILLS];
        sim.skills[Skill::Boost.index()] = 1;
        assert!(sim.assign(i, Skill::Boost));
        while !sim.finished {
            sim.step();
        }
        assert!(sim.walkers[i].x >= 30 || sim.saved == 1, "stopped at {}", sim.walkers[i].x);
    }

    #[test]
    fn stairs_stop_at_a_ceiling_and_never_wall_up_the_door() {
        let mut sim = Sim::new(&yard(&[(10, 6, 12, 1, Cell::Steel)]));
        let i = until(&mut sim, 12);
        assert!(sim.assign(i, Skill::Stairs));
        run(&mut sim, 60);
        assert!(sim.walkers[i].y == 5 && sim.get(13, 5) == Cell::Air, "through the ceiling");

        for skill in [Skill::Stairs, Skill::Bridge] {
            let mut sim = Sim::new(&yard(&[]));
            let exit = if skill == Skill::Stairs { (14, 6) } else { (14, 4) };
            sim.set(14, 4, Cell::Air);
            sim.level = std::sync::Arc::new(Level { exit, ..(*sim.level).clone() });
            let i = until(&mut sim, 12);
            assert!(sim.assign(i, skill));
            run(&mut sim, 200);
            assert_eq!((sim.get(exit.0, exit.1), sim.saved > 0), (Cell::Air, true), "{skill:?}");
        }
    }

    /// Climbers who come up at a blocker go back, too.
    #[test]
    fn a_blocker_on_the_edge_turns_climbers_back() {
        let mut lv = yard(&[(15, 5, 16, 4, Cell::Earth)]);
        lv.exit = (30, 9);
        lv.rate = 1;
        let mut sim = Sim::new(&lv);
        let a = until(&mut sim, 10);
        assert!(sim.assign(a, Skill::Climb));
        while sim.walkers[a].x < 15 {
            sim.step();
        }
        assert!(sim.assign(a, Skill::Block));
        run(&mut sim, 20);
        let b = (0..2000)
            .find_map(|_| {
                sim.step();
                sim.walkers.iter().position(|w| w.id != sim.walkers[a].id && w.x == 10 && w.dir == 1)
            })
            .unwrap();
        assert!(sim.assign(b, Skill::Climb));
        for _ in 0..600 {
            sim.step();
            assert!(sim.walkers[b].x < 16, "got past");
        }
    }

    /// A drawbridge waits with closing until nobody is in the way.
    #[test]
    fn a_bridge_never_closes_on_somebody() {
        let mut d = crate::draft::draft(0, 0, "", "", 30, &[(1, 28), (30, 5), (1, 28)]).ends((5, 5), (30, 5)).crowd(6, 1, 90);
        d = d.hand(crate::works::Prop::Bascule, 14, 5, 5, 40, &[(0, 1), (1, 0)]);
        let mut sim = Sim::new(&d.lv);
        let mut shut = 0;
        for _ in 0..1500 {
            sim.step();
            shut += sim.events.drain(..).filter(|e| matches!(e, crate::sim::Event::Arrived(0))).count();
            for w in sim.walkers.iter().filter(|w| w.active()) {
                assert!(!sim.solid(w.x, w.y), "{} is inside the bridge", w.id);
            }
        }
        assert!(shut > 3);
    }

    /// A lift that starts to move does not break a fall that is too deep.
    #[test]
    fn a_moving_deck_is_as_hard_as_the_ground() {
        for (fall, dead) in [(3, 0), (12, 1)] {
            let mut d = crate::draft::draft(0, 0, "", "", 30, &[(1, 28), (30, 5), (1, 28)]).ends((5, 5), (30, 5)).crowd(1, 1, 90);
            d = d.ride(crate::works::Prop::Lift, 3, [(10, 6), (10, 12)], [1, 1], 4, (9, 5));
            let mut sim = Sim::new(&d.lv);
            let i = until(&mut sim, 8);
            // Falls onto the deck just as it goes up.
            while !matches!(sim.gizmos[0].kind, Kind::Ride { going: true, at: 1, clock, .. } if clock >= 7) {
                sim.step();
            }
            let y = sim.gizmos[0].y + 1;
            let w = &mut sim.walkers[i];
            ((w.x, w.y), w.from, w.state, w.fall, w.wait) = ((11, y), (11, y + 1), State::Falling, fall, 2);
            run(&mut sim, 3);
            assert_eq!(sim.dead, dead, "after {fall}");
        }
    }

    /// Ink in the way of a lift: it turns around and pushes nobody into the ground.
    #[test]
    fn a_ride_turns_around_where_something_is_in_the_way() {
        let mut d = crate::draft::draft(0, 0, "", "", 30, &[(1, 28), (30, 5), (1, 28)]).ends((5, 5), (30, 5)).crowd(4, 1, 90);
        d = d.ride(crate::works::Prop::Lift, 3, [(10, 4), (10, 12)], [40, 40], 4, (9, 5)).fill(10, 4, 3, 1, Cell::Air).fill(8, 9, 7, 1, Cell::Steel).fill(13, 5, 1, 4, Cell::Steel);
        let mut sim = Sim::new(&d.lv);
        let mut rode = 0;
        for _ in 0..2000 {
            sim.step();
            rode += sim.walkers.iter().filter(|w| w.riding).count();
            for w in sim.walkers.iter().filter(|w| w.active()) {
                assert!(!sim.solid(w.x, w.y), "{} is inside the ground", w.id);
            }
        }
        assert!(rode > 0 && sim.gizmos[0].y < 9, "{rode} {:?}", sim.gizmos[0]);
    }
}
