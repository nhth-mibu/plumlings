//! Three stars for every level: everybody home, few tools, fast. What each one asks for comes from
//! playing the level's own solution, so the goals follow when a level changes.
//! Also the ghost: where everybody was, at every moment of an earlier run.

use crate::levels::{Level, SolutionPlayer};
use crate::replay::{Replay, Run};
use crate::sim::{Event, Sim, State, TPS};

pub const STARS: usize = 3;

/// What the stars of a level ask for. All of them also need the level to be won.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goals {
    /// Bring this many home.
    pub saved: u32,
    /// Give or draw no more than this. None if the level has nothing to spare: then the star is
    /// for winning without turning back time.
    pub tools: Option<u32>,
    /// Have enough of them home by this tick.
    pub ticks: u32,
}

impl Goals {
    /// The stars of a finished run, one bit each.
    pub fn earned(&self, sim: &Sim, rewound: bool) -> u8 {
        if !sim.success() {
            return 0;
        }
        let few = self.tools.map_or(!rewound, |n| sim.tools_used() <= n);
        let fast = sim.won_at.is_some_and(|t| t <= self.ticks);
        (sim.saved >= self.saved) as u8 | (few as u8) << 1 | (fast as u8) << 2
    }
}

impl Sim {
    /// Skills given and strokes drawn.
    pub fn tools_used(&self) -> u32 {
        let (had, left) = (self.level.skills.iter().sum::<u32>(), self.skills.iter().sum::<u32>());
        had.saturating_sub(left) + self.strokes.len() as u32
    }
}

/// Release rates the solution is tried at, to see how fast the level can go. 0 is the solution as written.
const RATES: [i32; 5] = [0, 55, 70, 85, 99];

/// Works out the goals of a level, one played solution per call: together they would take long
/// enough to make a browser stutter.
#[derive(Clone)]
pub struct GoalFinder {
    level: Level,
    tried: usize,
    goals: Goals,
}

impl GoalFinder {
    pub fn new(level: &Level) -> GoalFinder {
        GoalFinder { level: level.clone(), tried: 0, goals: Goals { saved: level.need, tools: None, ticks: u32::MAX } }
    }

    /// The goals, once everything has been tried.
    pub fn step(&mut self) -> Option<Goals> {
        let lv = &self.level;
        if let Some(&rate) = RATES.get(self.tried) {
            self.tried += 1;
            if rate > 0 && rate <= lv.rate as i32 {
                return None;
            }
            let mut sim = Sim::new(lv);
            let mut player = SolutionPlayer::new(lv);
            if rate > 0 {
                sim.set_rate(rate);
            }
            while !sim.finished {
                player.update(&mut sim);
                sim.step();
                sim.events.clear();
            }
            if rate == 0 {
                self.goals.saved = sim.saved.max(lv.need);
                let used = sim.tools_used();
                let spare = lv.ink > 0 || used < lv.skills.iter().sum();
                self.goals.tools = spare.then_some(used);
            }
            self.goals.ticks = self.goals.ticks.min(sim.won_at.unwrap_or(u32::MAX));
            return None;
        }
        // The solution never hesitates; people do. Whole seconds are easier to read.
        let (best, second) = (self.goals.ticks.min(sim_limit(lv)), TPS as u32);
        let ticks = (best + (best / 8).max(3 * second)).div_ceil(second) * second;
        Some(Goals { ticks: ticks.min(sim_limit(lv)), ..self.goals })
    }
}

fn sim_limit(lv: &Level) -> u32 {
    lv.time_s * TPS as u32
}

pub fn goals(level: &Level) -> Goals {
    let mut finder = GoalFinder::new(level);
    loop {
        if let Some(g) = finder.step() {
            return g;
        }
    }
}

/// A stretch of somebody's way: from one cell to the next, or standing still.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    /// The tick this leg is on record from, and the one its motion began.
    since: u32,
    start: i32,
    period: u32,
    from: (i32, i32),
    pub to: (i32, i32),
    pub dir: i32,
    pub state: State,
    pub glider: bool,
}

impl Leg {
    pub fn moving(&self) -> bool {
        self.from != self.to
    }
}

/// An earlier run, unrolled: where everybody was at any moment. Looking something up works in any
/// order, so a ghost follows when the player turns back time.
#[derive(Clone, Debug, Default)]
pub struct Ghost {
    ways: Vec<Vec<Leg>>,
    /// When each of them got home, in order.
    pub home: Vec<u32>,
    pub won_at: u32,
}

impl Ghost {
    /// None if the level has changed since, or the run does not win it any more.
    pub fn new(run: &Run, level: &Level) -> Option<Ghost> {
        let mut replay = Replay::new(run, level)?;
        let mut ghost = Ghost::default();
        while !replay.done() {
            replay.step();
            let sim = &mut replay.sim;
            for e in sim.events.drain(..) {
                if let Event::Saved(_) = e {
                    ghost.home.push(sim.tick);
                }
            }
            ghost.ways.resize(sim.walkers.len(), Vec::new());
            for (w, way) in sim.walkers.iter().zip(&mut ghost.ways) {
                let leg = Leg {
                    since: sim.tick,
                    start: (sim.tick + w.wait + 1) as i32 - w.period as i32,
                    period: w.period.max(1),
                    from: w.from,
                    to: (w.x, w.y),
                    dir: w.dir,
                    state: w.state,
                    glider: w.glider,
                };
                let same = |l: &Leg| {
                    let still = !leg.moving() || (l.start, l.period) == (leg.start, leg.period);
                    still && (l.from, l.to, l.dir, l.state, l.glider) == (leg.from, leg.to, leg.dir, leg.state, leg.glider)
                };
                if !way.last().is_some_and(same) {
                    way.push(leg);
                }
            }
        }
        ghost.won_at = replay.sim.won_at?;
        Some(ghost)
    }

    pub fn len(&self) -> usize {
        self.ways.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ways.is_empty()
    }

    /// Where one of them is at this moment, in cells. None before the hatch and after the end.
    pub fn at(&self, who: usize, time: f32) -> Option<((f32, f32), &Leg)> {
        let way = self.ways.get(who)?;
        let n = way.partition_point(|l| l.since as f32 <= time);
        let leg = way.get(n.checked_sub(1)?)?;
        if matches!(leg.state, State::Saved | State::Dead) {
            return None;
        }
        let p = ((time - leg.start as f32) / leg.period as f32).clamp(0.0, 1.0);
        let mix = |a: i32, b: i32| a as f32 + (b - a) as f32 * p;
        Some(((mix(leg.from.0, leg.to.0), mix(leg.from.1, leg.to.1)), leg))
    }

    pub fn home_by(&self, tick: u32) -> usize {
        self.home.partition_point(|t| *t <= tick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::{all_levels, whole_game};

    fn solve(lv: &Level, rate: i32) -> Sim {
        let mut sim = Sim::new(lv);
        let mut player = SolutionPlayer::new(lv);
        if rate > 0 {
            sim.set_rate(rate);
        }
        while !sim.finished {
            player.update(&mut sim);
            sim.step();
            sim.events.clear();
        }
        sim
    }

    #[test]
    fn every_star_can_be_earned() {
        for lv in whole_game().iter().flatten() {
            let g = goals(lv);
            println!("{}-{} {g:?}", lv.row() + 1, lv.index + 1);
            let got = RATES.iter().map(|r| g.earned(&solve(lv, *r), false)).fold(0, |a, b| a | b);
            assert_eq!(got, 7, "{}", lv.name);
            assert!(g.saved >= lv.need && g.saved <= lv.count);
        }
    }

    #[test]
    fn a_lost_level_earns_nothing() {
        let lv = &all_levels()[0][1];
        let mut sim = Sim::new(lv);
        while !sim.finished {
            sim.step();
        }
        assert_eq!(goals(lv).earned(&sim, false), 0);
    }

    #[test]
    fn turning_back_time_costs_a_star_only_where_nothing_is_spare() {
        for lv in whole_game().iter().flatten() {
            let (g, sim) = (goals(lv), solve(lv, 0));
            assert_eq!(g.earned(&sim, true) & 2 == 0, g.tools.is_none(), "{}", lv.name);
        }
    }

    /// The ghost stands where the figures of its run stood, at every tick.
    #[test]
    fn ghosts_walk_the_recorded_way() {
        for lv in whole_game().iter().flatten() {
            let run = Run::of(&solve(lv, 0));
            let ghost = Ghost::new(&run, lv).expect(&lv.name);
            assert_eq!(ghost.home.len() as u32, run.saved);
            let mut replay = Replay::new(&run, lv).unwrap();
            while !replay.done() {
                replay.step();
                let sim = &mut replay.sim;
                sim.events.clear();
                assert_eq!(ghost.home_by(sim.tick) as u32, sim.saved);
                for (i, w) in sim.walkers.iter().enumerate() {
                    let Some(((x, y), leg)) = ghost.at(i, sim.tick as f32) else {
                        assert!(!w.active());
                        continue;
                    };
                    let p = w.progress(0.0);
                    let want = |a: i32, b: i32| a as f32 + (b - a) as f32 * p;
                    let far = (x - want(w.from.0, w.x)).abs() + (y - want(w.from.1, w.y)).abs();
                    assert!(w.active() && leg.to == (w.x, w.y) && far < 1e-3, "{}: {} at {}", lv.name, i, sim.tick);
                }
            }
        }
    }

    #[test]
    fn ghosts_of_changed_levels_and_lost_runs_stay_away() {
        let lv = &all_levels()[0][1];
        let run = Run::of(&solve(lv, 0));
        let mut other = lv.clone();
        other.skills[0] += 1;
        assert!(Ghost::new(&run, &other).is_none());
        assert!(Ghost::new(&Run { moves: Vec::new(), ..run }, lv).is_none());
    }
}
