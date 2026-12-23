//! Building blocks for levels: the ground, what stands on it, and the moves that solve it.

use crate::levels::{Level, Step, Who};
use crate::sim::{Cell, Skill, State, SKILLS};
use crate::works::{Act, Cue, Gizmo, Kind, Prop, When};

pub(crate) struct Draft {
    pub lv: Level,
}

pub(crate) fn draft(world: usize, index: usize, name: &str, hint: &str, h: i32, ground: &[(i32, i32)]) -> Draft {
    let w = ground.iter().map(|g| g.0).sum();
    let mut lv = Level {
        name: name.into(),
        hint: hint.into(),
        world,
        index,
        event: false,
        w,
        h,
        grid: vec![Cell::Air; (w * h) as usize],
        entrance: (0, 0),
        exit: (0, 0),
        count: 12,
        need: 8,
        rate: 50,
        time_s: 300,
        skills: [0; SKILLS],
        solution: vec![],
        ink: 0,
        gizmos: vec![],
        cues: vec![],
        tough: false,
    };
    let mut x = 0;
    for &(n, top) in ground {
        for xx in x..x + n {
            for y in 0..top {
                lv.grid[(y * w + xx) as usize] = Cell::Earth;
            }
        }
        x += n;
    }
    Draft { lv }
}

impl Draft {
    pub fn ends(mut self, entrance: (i32, i32), exit: (i32, i32)) -> Self {
        self.lv.entrance = (entrance.0, entrance.1 + 4);
        self.lv.exit = exit;
        self
    }
    pub fn crowd(mut self, count: u32, need: u32, rate: u32) -> Self {
        (self.lv.count, self.lv.need, self.lv.rate) = (count, need, rate);
        self
    }
    pub fn ink(mut self, n: u32) -> Self {
        self.lv.ink = n;
        self
    }
    pub fn skill(mut self, s: Skill, n: u32) -> Self {
        self.lv.skills[s.index()] = n;
        self
    }
    pub fn fill(mut self, x: i32, y: i32, w: i32, h: i32, c: Cell) -> Self {
        for yy in y..y + h {
            for xx in x..x + w {
                self.lv.grid[(yy * self.lv.w + xx) as usize] = c;
            }
        }
        self
    }
    /// Steel at the edge of the level that turns everybody back, where they would walk off into the
    /// deep. The lip on top stops climbers too. `dir` is the way they come.
    pub fn stop(self, y: i32, dir: i32) -> Self {
        let x = if dir > 0 { self.lv.w - 1 } else { 0 };
        self.fill(x, y, 1, 3, Cell::Steel).fill(x - dir, y + 2, 1, 1, Cell::Steel)
    }
    pub fn gizmo(mut self, prop: Prop, x: i32, y: i32, w: i32, kind: Kind) -> Self {
        self.lv.gizmos.push(Gizmo::new(prop, x, y, w, kind));
        self
    }
    pub fn ride(self, prop: Prop, w: i32, stops: [(i32, i32); 2], dwell: [u32; 2], speed: u32, gate: (i32, i32)) -> Self {
        let (x, y) = stops[0];
        self.gizmo(
            prop,
            x,
            y,
            w,
            Kind::Ride { stops: stops.to_vec(), dwell: dwell.to_vec(), speed, gates: vec![(gate.0, gate.1, 1), (stops[1].0 + w, stops[1].1 + 1, -1)], at: 0, clock: 0, going: false },
        )
    }
    pub fn hand(self, prop: Prop, x: i32, y: i32, len: i32, every: u32, arms: &[(i32, i32)]) -> Self {
        self.gizmo(prop, x, y, 1, Kind::Hand { arms: arms.to_vec(), len, every, at: 0, clock: 0, swing: 0 })
    }
    pub fn cue(mut self, when: When, act: Act) -> Self {
        self.lv.cues.push(Cue { when, act });
        self
    }
    /// Sends the ride off each time this many are aboard.
    pub fn loads(self, n: &[usize]) -> Self {
        n.iter().fold(self, |d, n| d.cue(When::Aboard(0, *n), Act::Tap(0)))
    }
    pub fn line(self, when: When, a: (f32, f32), b: (f32, f32)) -> Self {
        self.cue(when, Act::Draw(vec![a, b]))
    }
    pub fn step(mut self, s: Step) -> Self {
        self.lv.solution.push(s);
        self
    }
    pub fn everyone(self, skill: Skill) -> Self {
        let n = self.lv.count;
        self.step(Step { skill, at: None, dir: 1, need_state: None, who: Who::FirstSpawns(n), seq: false, delay: 0 })
    }
    /// The next walker who comes by here, facing this way, gets the skill.
    pub fn go(self, skill: Skill, x: i32, y: i32, dir: i32) -> Self {
        self.step(Step { skill, at: Some((x, y)), dir, need_state: None, who: Who::Any, seq: false, delay: 0 })
    }
    /// Changes the last step.
    fn tweak(mut self, f: impl FnOnce(&mut Step)) -> Self {
        f(self.lv.solution.last_mut().expect("a step to change"));
        self
    }
    /// The last step waits for the one before it, and this many ticks more.
    pub fn after(self, delay: u32) -> Self {
        self.tweak(|s| (s.seq, s.delay) = (true, delay))
    }
    /// The last step waits until the game has run this many ticks.
    pub fn late(self, tick: u32) -> Self {
        self.tweak(|s| s.delay = tick)
    }
    /// The last step is for this walker, counted from 0.
    pub fn by(self, n: u32) -> Self {
        self.tweak(|s| s.who = Who::Nth(n))
    }
    /// Whoever did step `n` bursts, this many ticks after the step before this one.
    pub fn burst(self, n: usize, delay: u32) -> Self {
        self.step(Step { skill: Skill::Burst, at: None, dir: 1, need_state: None, who: Who::Same(n), seq: true, delay })
    }
    /// Whoever did step `n` lays another bridge here, before the last one is done.
    pub fn more(self, n: usize, skill: Skill, x: i32, y: i32, dir: i32) -> Self {
        let state = if skill == Skill::Bridge { State::Bridge } else { State::Stairs };
        self.go(skill, x, y, dir).tweak(|s| (s.who, s.need_state) = (Who::Same(n), Some(state)))
    }
    /// Someone blocks here, then bursts.
    pub fn pop(self, x: i32, y: i32, dir: i32) -> Self {
        let n = self.lv.solution.len();
        self.go(Skill::Block, x, y, dir).burst(n, 4)
    }
    /// Whoever helps since step `n` gets other work, this many ticks after the step before this one.
    pub fn free(self, n: usize, skill: Skill, delay: u32) -> Self {
        let state = if self.lv.solution[n].skill == Skill::Boost { State::Boost } else { State::Catch };
        self.step(Step { skill, at: None, dir: 1, need_state: Some(state), who: Who::Same(n), seq: true, delay })
    }
    pub fn skills(mut self, list: &[(Skill, u32)]) -> Self {
        for (s, n) in list {
            self = self.skill(*s, *n);
        }
        self
    }
    pub fn time(mut self, s: u32) -> Self {
        self.lv.time_s = s;
        self
    }
    pub fn tough(mut self) -> Self {
        self.lv.tough = true;
        self
    }
    /// A door, and the lever that opens it for `hold` ticks (0: for good).
    pub fn doorway(self, x: i32, y: i32, h: i32, hold: u32, lever: (i32, i32)) -> Self {
        self.gizmo(Prop::Door, x, y, 1, Kind::Door { h, hold, open: false, clock: 0 }).lever(lever.0, lever.1)
    }
    /// A steel tower across the way, with a door at its foot. Climbers can go over it.
    pub fn gatehouse(self, x: i32, y: i32, hold: u32, lever: (i32, i32)) -> Self {
        self.fill(x, y, 4, 6, Cell::Steel).fill(x, y, 4, 3, Cell::Air).doorway(x, y, 3, hold, lever)
    }
    /// A lever for the gizmo added last.
    pub fn lever(mut self, x: i32, y: i32) -> Self {
        let target = self.lv.gizmos.len() - 1;
        self.lv.gizmos[target].wired = true;
        self.gizmo(Prop::Lever, x, y, 1, Kind::Lever { target, pulled: false })
    }
    /// A plate that works the gizmo added last, for as long as somebody stands on it.
    pub fn plate(mut self, x: i32, y: i32) -> Self {
        let target = self.lv.gizmos.len() - 1;
        self.lv.gizmos[target].wired = true;
        self.gizmo(Prop::Plate, x, y, 1, Kind::Plate { target, down: false })
    }
    /// A steel tower across the way, whose door is open while somebody stands on the plate.
    pub fn guarded(self, x: i32, y: i32, plate: (i32, i32)) -> Self {
        self.fill(x, y, 4, 6, Cell::Steel)
            .fill(x, y, 4, 3, Cell::Air)
            .gizmo(Prop::Door, x, y, 1, Kind::Door { h: 3, hold: 6, open: false, clock: 0 })
            .plate(plate.0, plate.1)
    }
    /// The gizmo added last runs by itself, whatever the player taps.
    pub fn wired(mut self) -> Self {
        self.lv.gizmos.last_mut().expect("a gizmo").wired = true;
        self
    }
    /// A vent that is quiet for `off` ticks and deadly for `on`. `clock` is where in that it starts.
    pub fn vent(self, x: i32, y: i32, (w, h): (i32, i32), off: u32, on: u32, clock: u32) -> Self {
        self.gizmo(Prop::Vent, x, y, w, Kind::Jet { h, on, off, clock })
    }
}
