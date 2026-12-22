//! What a level is, and the player for the solution each one carries. Solutions are used by the
//! tests, the title demo and the picture hints. The levels themselves are in `classic` and `landmarks`.

use crate::sim::{Cell, Event, Sim, Skill, State};
use crate::works::{Cue, CuePlayer, Gizmo, Mark, Todo};

#[derive(Clone, Debug)]
pub struct Level {
    pub name: String,
    pub hint: String,
    pub world: usize,
    pub index: usize,
    pub w: i32,
    pub h: i32,
    pub grid: Vec<Cell>,
    pub entrance: (i32, i32),
    pub exit: (i32, i32),
    pub count: u32,
    pub need: u32,
    pub rate: u32,
    pub time_s: u32,
    pub skills: [u32; 8],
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

/// The levels for the festivals, one for each city. Their `world` only says what ground they have.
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
                let ground = matches!(
                    st.skill,
                    Skill::Block | Skill::Stairs | Skill::Bridge | Skill::Tunnel | Skill::Drill
                );
                let state_ok = match st.need_state {
                    Some(s) => w.state == s,
                    None => !ground || w.state == State::Walking,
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

    #[test]
    fn thirteen_levels_each() {
        let all = all_levels();
        assert_eq!(all.len(), 3);
        for w in &all {
            assert_eq!(w.len(), PER_WORLD);
        }
    }

    #[test]
    fn every_level_is_solvable() {
        let mut fails = Vec::new();
        for w in whole_game() {
            for lv in w {
                let sim = run_level(&lv, true);
                println!(
                    "{}-{} {:<18} saved {:>2}/{:<2} need {:>2} dead {:>2} t={}s",
                    lv.world + 1,
                    lv.index + 1,
                    lv.name,
                    sim.saved,
                    lv.count,
                    lv.need,
                    sim.dead,
                    sim.tick / 20
                );
                if sim.saved < lv.need {
                    fails.push(format!("{}-{} {}", lv.world + 1, lv.index + 1, lv.name));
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
        lv.skills = [0; 8];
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
                if lv.world == 0 && lv.index == 0 {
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
        sim.nuke();
        sim.events.clear();
        while !sim.finished {
            sim.step();
        }
        assert_eq!(sim.out(), 0);
        assert!(sim.events.iter().any(|e| matches!(e, crate::sim::Event::Exploded(..))));
    }
}
