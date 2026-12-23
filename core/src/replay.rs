//! Recorded runs. The simulation always plays out the same way, so a run is no more than the
//! player's moves: small enough to keep, and to play again as a replay or as a ghost to race.
//! `Sim` keeps the list itself, which means that winding time back also takes back the moves.

use crate::levels::Level;
use crate::sim::{Sim, Skill};

/// No stroke reaches further out than this, in cells.
const FAR: f32 = 10_000.0;

/// Something the player did.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// Gave a skill to a walker, by its place in `Sim::walkers`.
    Give(usize, Skill),
    Rate(u32),
    Nuke,
    /// Drew a stroke through these points.
    Draw(Vec<(f32, f32)>),
    /// Set off a landmark, by its place in `Sim::gizmos`.
    Tap(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    /// Done after this tick, and before the next one.
    pub tick: u32,
    pub what: Input,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Where the level is in `whole_game`.
    pub world: usize,
    pub index: usize,
    /// Tells whether the level still is what it was, see `print_of`.
    pub level_print: u32,
    pub ticks: u32,
    pub saved: u32,
    pub moves: Vec<Move>,
}

impl Run {
    /// The run that led to where this level is now.
    pub fn of(sim: &Sim) -> Run {
        Run {
            world: sim.level.row(),
            index: sim.level.index,
            level_print: print_of(&sim.level),
            ticks: sim.tick,
            saved: sim.saved,
            moves: sim.log.to_vec(),
        }
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("z1 {} {} {:08x} {} {}", self.world, self.index, self.level_print, self.ticks, self.saved);
        for m in &self.moves {
            s += &format!(" {}", m.tick);
            match &m.what {
                Input::Give(i, k) => s += &format!("g{i},{}", k.index()),
                Input::Rate(r) => s += &format!("r{r}"),
                Input::Nuke => s.push('n'),
                Input::Tap(i) => s += &format!("t{i}"),
                // Numbers are written so that reading them gives back exactly the same ones.
                Input::Draw(pts) => s += &format!("d{}", pts.iter().map(|p| format!("{},{}", p.0, p.1)).collect::<Vec<_>>().join(",")),
            }
        }
        s
    }

    /// None if the text is damaged or from a version this one cannot read.
    pub fn from_text(s: &str) -> Option<Run> {
        let mut words = s.split_ascii_whitespace();
        if words.next()? != "z1" {
            return None;
        }
        let mut run = Run {
            world: words.next()?.parse().ok()?,
            index: words.next()?.parse().ok()?,
            level_print: u32::from_str_radix(words.next()?, 16).ok()?,
            ticks: words.next()?.parse().ok()?,
            saved: words.next()?.parse().ok()?,
            moves: Vec::new(),
        };
        for w in words {
            let at = w.find(|c: char| !c.is_ascii_digit())?;
            let kind = w[at..].chars().next()?;
            let rest = &w[at + kind.len_utf8()..];
            let what = match kind {
                'g' => {
                    let (i, k) = rest.split_once(',')?;
                    Input::Give(i.parse().ok()?, *Skill::ALL.get(k.parse::<usize>().ok()?)?)
                }
                'r' => Input::Rate(rest.parse().ok().filter(|r| (1..=99).contains(r))?),
                'n' if rest.is_empty() => Input::Nuke,
                't' => Input::Tap(rest.parse().ok()?),
                'd' => {
                    let n: Vec<f32> = rest.split(',').map(|v| v.parse().ok().filter(|f: &f32| f.abs() <= FAR)).collect::<Option<_>>()?;
                    if n.is_empty() || n.len() % 2 == 1 {
                        return None;
                    }
                    Input::Draw(n.chunks(2).map(|p| (p[0], p[1])).collect())
                }
                _ => return None,
            };
            let tick = w[..at].parse().ok()?;
            if run.moves.last().is_some_and(|m| m.tick > tick) {
                return None;
            }
            run.moves.push(Move { tick, what });
        }
        Some(run)
    }
}

/// A short number that changes with anything in the level that changes how it plays, or with the
/// rules (count those up when the same moves lead somewhere else than before). Its name, hint,
/// solution and goal do not.
pub fn print_of(lv: &Level) -> u32 {
    let text = format!(
        "rules 5 {} {} {} {:?} {:?} {:?} {} {} {} {:?} {} {:?}",
        lv.lava(), lv.w, lv.h, lv.grid, lv.entrance, lv.exit, lv.count, lv.rate, lv.time_s, lv.skills, lv.ink, lv.gizmos
    );
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Plays a recorded run, tick by tick.
#[derive(Clone)]
pub struct Replay {
    pub sim: Sim,
    moves: Vec<Move>,
    next: usize,
    ticks: u32,
}

impl Replay {
    /// None if the level has changed since the run was recorded.
    pub fn new(run: &Run, level: &Level) -> Option<Replay> {
        (run.level_print == print_of(level)).then(|| Replay { sim: Sim::new(level), moves: run.moves.clone(), next: 0, ticks: run.ticks })
    }

    pub fn done(&self) -> bool {
        self.sim.finished || self.sim.tick >= self.ticks
    }

    /// Makes the moves that are due, then moves on one tick. The events are left in `sim.events`.
    pub fn step(&mut self) {
        if self.done() {
            return;
        }
        while let Some(m) = self.moves.get(self.next).filter(|m| m.tick <= self.sim.tick) {
            match &m.what {
                Input::Give(i, k) => {
                    self.sim.assign(*i, *k);
                }
                Input::Rate(r) => self.sim.set_rate(*r as i32),
                Input::Nuke => self.sim.nuke(),
                Input::Draw(pts) => {
                    let _ = self.sim.draw(pts);
                }
                Input::Tap(i) => {
                    self.sim.tap(*i);
                }
            }
            self.next += 1;
        }
        self.sim.step();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::{all_levels, whole_game, SolutionPlayer};

    fn same(a: &Sim, b: &Sim) {
        assert_eq!((a.tick, a.saved, a.dead, a.ink), (b.tick, b.saved, b.dead, b.ink), "{}", a.level.name);
        assert!(a.grid == b.grid, "{}: the ground differs", a.level.name);
        assert_eq!(format!("{:?}", a.walkers), format!("{:?}", b.walkers));
    }

    #[test]
    fn every_solution_plays_again_from_its_text() {
        let game = whole_game();
        for lv in game.iter().flatten() {
            let mut sim = Sim::new(lv);
            let mut player = SolutionPlayer::new(lv);
            while !sim.finished {
                player.update(&mut sim);
                sim.step();
                sim.events.clear();
            }
            let run = Run::of(&sim);
            let read = Run::from_text(&run.to_text()).expect("readable");
            assert_eq!(run, read);
            let lv = &game[read.world][read.index];
            let mut replay = Replay::new(&read, lv).expect("same level");
            while !replay.done() {
                replay.step();
                replay.sim.events.clear();
            }
            same(&sim, &replay.sim);
            assert_eq!(sim.log, replay.sim.log);
        }
    }

    #[test]
    fn winding_back_takes_back_the_moves() {
        let lv = &all_levels()[0][0];
        let mut sim = Sim::new(lv);
        for _ in 0..60 {
            sim.step();
        }
        let page = sim.clone();
        sim.set_rate(99);
        sim.nuke();
        assert_eq!(sim.log.len(), 2);
        sim = page;
        assert!(sim.log.is_empty());
    }

    #[test]
    fn damaged_or_outdated_runs_are_refused() {
        for s in ["", "z2 0 0 0 0 0", "z1 0 0", "z1 0 0 00 5 0 12", "z1 0 0 00 5 0 3g1,99", "z1 0 0 00 5 0 3d1,2,3", "z1 0 0 00 5 0 3dNaN,1", "z1 0 0 00 5 0 3é", "z1 0 0 00 5 0 3nGARBAGE", "z1 0 0 00 5 0 3r4294967295", "z1 0 0 00 5 0 4n 3r60", "z1 0 0 00 5 0 3d0,5,1000000000,5"] {
            assert_eq!(Run::from_text(s), None, "{s}");
        }
        let levels = all_levels();
        assert!(Replay::new(&Run::of(&Sim::new(&levels[0][0])), &levels[0][1]).is_none());
    }
}
