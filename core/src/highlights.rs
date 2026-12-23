//! Finds the moments of a recorded run worth showing to somebody else.

use crate::levels::Level;
use crate::replay::{Replay, Run};
use crate::sim::{Death, Event, Skill, State, TPS};
use crate::works::Kind;

/// What happens in a shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    Lost(Death),
    Home,
    Job(Skill),
    Drawn,
    Machine,
    Toppled,
    Quenched,
    /// Nothing in particular: the crowd on its way.
    Walk,
}

/// A few seconds of a run.
#[derive(Clone)]
pub struct Shot {
    pub beat: Beat,
    /// When it happens.
    pub tick: u32,
    /// The shot ends here, counted on past the end of the level if need be.
    pub to: u32,
    pub at: (i32, i32),
    /// The walker to follow.
    pub who: Option<u32>,
    /// How many others the same thing happens to during the shot.
    pub others: u32,
    /// The level as it is when the shot begins, ready to play on.
    pub start: Replay,
}

const LEAD: u32 = 34;
const TAIL: u32 = 24;

struct Moment {
    tick: u32,
    beat: Beat,
    at: (i32, i32),
    who: Option<u32>,
}

/// How much there is to see.
fn weight(b: Beat) -> f32 {
    match b {
        Beat::Toppled => 9.0,
        Beat::Lost(Death::Burst) => 7.0,
        Beat::Lost(_) => 6.0,
        Beat::Drawn | Beat::Quenched => 4.0,
        Beat::Machine | Beat::Job(Skill::Tunnel | Skill::Drill | Skill::Glide | Skill::Boost) => 3.0,
        Beat::Job(Skill::Catch) => 5.0,
        Beat::Job(_) => 2.5,
        Beat::Home => 1.0,
        Beat::Walk => 0.1,
    }
}

/// Up to `most` shots in the order they happened. The last one always shows how the run ended.
/// None if the level has changed since the run was recorded.
pub fn highlights(run: &Run, level: &Level, most: usize) -> Option<Vec<Shot>> {
    let mut play = Replay::new(run, level)?;
    let mut all: Vec<Moment> = Vec::new();
    // Gliding is worth watching from the jump on, not from when the parachute was handed out.
    let mut gliding = Vec::new();
    while !play.done() {
        play.step();
        let tick = play.sim.tick;
        let events = std::mem::take(&mut play.sim.events);
        let spot = |id: u32| play.sim.walkers.get(id as usize).map(|w| (w.x, w.y));
        for e in &events {
            let (beat, at, who) = match *e {
                Event::Died { id, x, y, kind } => (Beat::Lost(kind), (x, y.max(0)), Some(id)),
                Event::Saved(id) => (Beat::Home, level.exit, Some(id)),
                // The blast is the moment, not the fuse; the jump and the catch come later.
                Event::Assigned { skill: Skill::Burst | Skill::Glide | Skill::Catch, .. } => continue,
                Event::Assigned { id, skill } => match spot(id) {
                    Some(at) => (Beat::Job(skill), at, Some(id)),
                    None => continue,
                },
                Event::Caught(id) => match spot(id) {
                    Some(at) => (Beat::Job(Skill::Catch), at, Some(id)),
                    None => continue,
                },
                Event::Drawn(i) => match play.sim.strokes.get(i).and_then(|s| s.cells.get(s.cells.len() / 2)) {
                    Some(c) => (Beat::Drawn, *c, None),
                    None => continue,
                },
                Event::Tapped(i) => match play.sim.gizmos.get(i) {
                    Some(g) if !matches!(g.kind, Kind::Lever { .. } | Kind::Plate { .. }) => (Beat::Machine, (g.x + g.w / 2, g.y), None),
                    _ => continue,
                },
                Event::Toppled(x, y, end) => (Beat::Toppled, ((x + end) / 2, y), None),
                Event::Quenched(x, y) => (Beat::Quenched, (x, y), None),
                Event::Spawned(0) => (Beat::Walk, level.entrance, Some(0)),
                _ => continue,
            };
            all.push(Moment { tick, beat, at, who });
        }
        for w in &play.sim.walkers {
            if w.glider && w.state == State::Falling && w.fall >= 3 && !gliding.contains(&w.id) {
                gliding.push(w.id);
                all.push(Moment { tick, beat: Beat::Job(Skill::Glide), at: (w.x, w.y), who: Some(w.id) });
            }
        }
    }
    let end = play.sim.tick;

    // The end: the rescue that decided it, or else the last loss.
    let homes = || all.iter().enumerate().filter(|(_, m)| m.beat == Beat::Home);
    let lost = || all.iter().enumerate().filter(|(_, m)| matches!(m.beat, Beat::Lost(_)));
    let last = if play.sim.success() {
        homes().nth(level.need.max(1) as usize - 1).or(homes().next_back())
    } else {
        lost().next_back().or(homes().next_back())
    };
    let last = last.or(all.iter().enumerate().next_back()).map(|(i, _)| i);
    let Some(last) = last else { return Some(Vec::new()) };
    let mut picked = vec![last];

    let near = |a: &Moment, b: &Moment| a.tick.abs_diff(b.tick) <= TAIL;
    let crowd = |i: usize| all.iter().filter(|o| o.beat == all[i].beat && o.tick >= all[i].tick && near(o, &all[i])).count();
    while picked.len() < most.max(1) {
        let score = |i: usize| {
            // The same thing twice is only half as interesting; many at once are more so.
            let seen = picked.iter().filter(|p| all[**p].beat == all[i].beat).count() as i32;
            let many = if all[i].beat == Beat::Home { 0.2 } else { 1.5 };
            (weight(all[i].beat) + many * (crowd(i).min(8) as f32 - 1.0)) * 0.4f32.powi(seen)
        };
        // Whatever follows the end only spoils it.
        let free = (0..picked[0]).filter(|i| picked.iter().all(|p| all[*p].tick.abs_diff(all[*i].tick) >= LEAD + TAIL));
        let Some(best) = free.max_by(|a, b| score(*a).total_cmp(&score(*b)).then(b.cmp(a))) else { break };
        picked.push(best);
    }
    picked.sort_unstable();

    let mut play = Replay::new(run, level)?;
    let mut shots = Vec::new();
    for i in picked {
        let m = &all[i];
        while play.sim.tick < m.tick.saturating_sub(LEAD).min(end) {
            play.step();
            play.sim.events.clear();
        }
        shots.push(Shot { beat: m.beat, tick: m.tick, to: m.tick + TAIL, at: m.at, who: m.who, others: crowd(i) as u32 - 1, start: play.clone() });
    }
    Some(shots)
}

/// How long a shot runs at normal speed.
pub fn seconds(s: &Shot) -> f32 {
    (s.to - s.start.sim.tick) as f32 / TPS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::{all_levels, whole_game};
    use crate::sim::Sim;
    use crate::SolutionPlayer;

    fn play(lv: &Level, solve: bool, nuke_at: u32) -> Run {
        let mut sim = Sim::new(lv);
        let mut player = SolutionPlayer::new(lv);
        while !sim.finished {
            if solve {
                player.update(&mut sim);
            }
            if sim.tick == nuke_at {
                sim.nuke();
            }
            sim.step();
            sim.events.clear();
        }
        Run::of(&sim)
    }

    #[test]
    fn every_level_makes_a_short_story() {
        for lv in whole_game().iter().flatten() {
            for (solve, nuke) in [(true, u32::MAX), (false, u32::MAX), (false, 200)] {
                let run = play(lv, solve, nuke);
                let shots = highlights(&run, lv, 3).expect("same level");
                assert!((1..=3).contains(&shots.len()), "{}", lv.name);
                assert!(shots.windows(2).all(|p| p[0].to <= p[1].start.sim.tick), "{}: shots overlap", lv.name);
                assert!(shots.iter().map(seconds).sum::<f32>() < 9.0);
                if solve {
                    assert_eq!(shots.last().unwrap().beat, Beat::Home, "{}", lv.name);
                }
                // Playing on from a shot gives back the run.
                let mut last = shots.last().unwrap().start.clone();
                while !last.done() {
                    last.step();
                }
                assert_eq!((last.sim.tick, last.sim.saved), (run.ticks, run.saved));
            }
        }
    }

    #[test]
    fn a_disaster_ends_with_the_disaster() {
        let lv = &all_levels()[0][3];
        let shots = highlights(&play(lv, false, 200), lv, 3).unwrap();
        assert!(matches!(shots.last().unwrap().beat, Beat::Lost(_)));
    }
}
