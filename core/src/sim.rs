//! Deterministic tick-based simulation of the walkers and the terrain grid.
//! Coordinates: x grows to the right, y grows upwards, cell (0,0) is bottom-left.

use crate::levels::Level;
use crate::replay::{Input, Move};
use crate::works::{Gizmo, Stroke};
use std::sync::Arc;

pub const TPS: f32 = 20.0;
pub const MAX_SAFE_FALL: i32 = 6;
pub const BUILD_STEPS: u32 = 6;
pub const BURST_TICKS: u32 = 60;
/// The highest wall a leg-up gets somebody onto.
pub const BOOST_HEIGHT: i32 = 4;
/// How far somebody walks on to find a wall to give a leg-up at.
const BOOST_SEARCH: u32 = 8;
/// How long the player has to give a helper other work once nobody else is left.
const PATIENCE: u32 = 200;

pub(crate) const WALK: u32 = 8;
pub(crate) const FALL: u32 = 3;
pub(crate) const GLIDE: u32 = 7;
pub(crate) const CLIMB: u32 = 10;
const STAIRS: u32 = 12;
const BRIDGE: u32 = 10;
const TUNNEL: u32 = 12;
const DRILL: u32 = 14;
const EXIT: u32 = 16;
const LAND: u32 = 4;
const START_DELAY: u32 = 30;
/// One hurried step away from a burning fuse.
const RUN: u32 = 4;
/// How short a fuse is when those around it run, and how many cells away they feel safe.
const ALARM: u32 = 36;
pub const SAFE: i32 = 4;
/// How long those without work stay down after the blast.
const PEEK: u32 = 14;
/// How deep a shaft a driller still gets out of in a hurry.
const HOIST: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    Earth,
    Steel,
    Brick,
    Hazard,
    /// A stroke of the player's pen.
    Ink,
    /// A drawn rope: walkers climb it, or slide down it.
    Rope,
    /// Loose snow. Falls and slides as soon as nothing holds it.
    Snow,
    /// Running water. Deadly, but it cools lava to rock and washes ink away.
    Flood,
    /// Lava that water turned to rock.
    Crust,
    /// Part of a landmark's machinery (see `works`).
    Machine,
    /// Too hard to dig: only a blast breaks it.
    Rock,
}

impl Cell {
    pub fn solid(self) -> bool {
        !matches!(self, Cell::Air | Cell::Hazard | Cell::Rope | Cell::Flood)
    }
    pub fn diggable(self) -> bool {
        matches!(self, Cell::Earth | Cell::Brick | Cell::Ink | Cell::Snow)
    }
    pub fn breakable(self) -> bool {
        self.diggable() || self == Cell::Rock
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skill {
    Climb,
    Glide,
    Burst,
    Block,
    Stairs,
    Bridge,
    Tunnel,
    Drill,
    Boost,
    Catch,
}

/// How many skills there are.
pub const SKILLS: usize = 10;

impl Skill {
    pub const ALL: [Skill; SKILLS] = [
        Skill::Climb,
        Skill::Glide,
        Skill::Burst,
        Skill::Block,
        Skill::Stairs,
        Skill::Bridge,
        Skill::Tunnel,
        Skill::Drill,
        Skill::Boost,
        Skill::Catch,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
    /// Work done standing on the ground, as opposed to a gift for life or a lit fuse.
    pub fn on_ground(self) -> bool {
        !matches!(self, Skill::Climb | Skill::Glide | Skill::Burst)
    }
    pub fn name(self) -> &'static str {
        match self {
            Skill::Climb => "Climb",
            Skill::Glide => "Glide",
            Skill::Burst => "Burst",
            Skill::Block => "Block",
            Skill::Stairs => "Stairs",
            Skill::Bridge => "Bridge",
            Skill::Tunnel => "Tunnel",
            Skill::Drill => "Drill",
            Skill::Boost => "Boost",
            Skill::Catch => "Catch",
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            Skill::Climb => "Scales any wall. Lasts forever.",
            Skill::Glide => "Opens a parachute, so any fall is safe. Lasts forever.",
            Skill::Burst => "Pops after 3 seconds and blasts the earth and rock around it.",
            Skill::Block => "Stands still and turns everyone around.",
            Skill::Stairs => "Builds 6 steps up and forward.",
            Skill::Bridge => "Lays 6 flat blocks ahead, even over lava and water.",
            Skill::Tunnel => "Digs straight ahead through earth.",
            Skill::Drill => "Drills straight down through earth.",
            Skill::Boost => "Helps everyone up a wall, 4 blocks high, until given other work.",
            Skill::Catch => "Holds a blanket, so anyone lands safely, until given other work.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Falling,
    Walking,
    Climbing,
    Blocking,
    Stairs,
    Bridge,
    Tunnel,
    Drill,
    Rope,
    /// Gives others a leg-up at a wall, or is on the way to one.
    Boost,
    /// Holds a blanket out for those who fall.
    Catch,
    /// Gets away from a burning fuse, ducks, and goes back afterwards.
    Dodge,
    Exiting,
    Saved,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    Splat,
    Hazard,
    Fell,
    Burst,
}

#[derive(Clone, Debug)]
pub struct Walker {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub from: (i32, i32),
    pub dir: i32,
    pub state: State,
    pub wait: u32,
    pub period: u32,
    pub fall: i32,
    pub climber: bool,
    pub glider: bool,
    pub burst: Option<u32>,
    pub count: u32,
    pub dug: bool,
    /// Standing still on a landmark that is carrying it.
    pub riding: bool,
    /// Waiting in a crowd: aboard a landmark, or in the queue for one.
    pub lined: bool,
    /// Its place in a cell it shares with somebody: 1 in front, -1 behind.
    pub side: i32,
    /// What it was doing, where and which way, before it ran from a fuse.
    pub back: Option<Post>,
    pub death: Option<Death>,
    pub age: u32,
}

/// Work somebody left for a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    pub x: i32,
    pub y: i32,
    pub dir: i32,
    pub state: State,
}

impl Walker {
    /// Standing there for the others, until it is given other work.
    pub fn helping(&self) -> bool {
        matches!(self.state, State::Boost | State::Catch)
    }
    /// Drills, or has only stepped aside from it for a blast.
    fn drilling(&self) -> bool {
        self.state == State::Drill || (self.state == State::Dodge && self.back.is_some_and(|b| b.state == State::Drill))
    }
    pub fn active(&self) -> bool {
        !matches!(self.state, State::Saved | State::Dead)
    }
    /// How far along it is seen right after a tick.
    fn seen_x(&self) -> f32 {
        self.from.0 as f32 + (self.x - self.from.0) as f32 * self.progress(0.0)
    }
    /// Progress of the current motion in [0,1], given the fraction of time since the last tick.
    pub fn progress(&self, alpha: f32) -> f32 {
        let p = self.period.max(1) as f32;
        (1.0 - (self.wait as f32 + 1.0 - alpha) / p).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Spawned(u32),
    CellChanged(i32, i32),
    Placed(i32, i32),
    Dug(i32, i32),
    Died {
        id: u32,
        x: i32,
        y: i32,
        kind: Death,
    },
    Saved(u32),
    Exploded(i32, i32),
    Assigned {
        id: u32,
        skill: Skill,
    },
    Landed(u32),
    /// Fell from high up into somebody's blanket.
    Caught(u32),
    /// A stroke was drawn; its place in `Sim::strokes`.
    Drawn(usize),
    /// A landmark was tapped.
    Tapped(usize),
    /// A landmark came to rest at a stop.
    Arrived(usize),
    /// Something heavy crushed this cell.
    Smashed(i32, i32),
    /// A column hit the ground, from its foot to its far end.
    Toppled(i32, i32, i32),
    /// Lava met water here.
    Quenched(i32, i32),
}

#[derive(Clone)]
pub struct Sim {
    pub level: Arc<Level>,
    pub w: i32,
    pub h: i32,
    pub grid: Vec<Cell>,
    pub walkers: Vec<Walker>,
    pub skills: [u32; SKILLS],
    pub tick: u32,
    pub spawned: u32,
    pub saved: u32,
    /// When enough of them were home.
    pub won_at: Option<u32>,
    pub dead: u32,
    pub rate: u32,
    pub(crate) spawn_timer: u32,
    /// Cells the player can still draw.
    pub ink: u32,
    pub strokes: Vec<Stroke>,
    pub gizmos: Vec<Gizmo>,
    pub nuking: bool,
    pub events: Vec<Event>,
    pub finished: bool,
    pub time_up: bool,
    /// Every move the player made, see `replay`.
    pub log: Arc<Vec<Move>>,
    /// How long nobody but helpers has been left.
    idle: u32,
}

impl Sim {
    pub fn new(level: &Level) -> Sim {
        let mut sim = Sim {
            w: level.w,
            h: level.h,
            grid: level.grid.clone(),
            walkers: Vec::new(),
            skills: level.skills,
            tick: 0,
            spawned: 0,
            saved: 0,
            won_at: None,
            dead: 0,
            rate: level.rate,
            spawn_timer: START_DELAY,
            nuking: false,
            events: Vec::new(),
            finished: false,
            time_up: false,
            idle: 0,
            ink: level.ink,
            strokes: Vec::new(),
            gizmos: level.gizmos.clone(),
            level: Arc::new(level.clone()),
            log: Arc::default(),
        };
        sim.place_gizmos();
        sim
    }

    pub fn get(&self, x: i32, y: i32) -> Cell {
        if x < 0 || x >= self.w || y >= self.h {
            return Cell::Steel;
        }
        if y < 0 {
            return Cell::Air;
        }
        self.grid[(y * self.w + x) as usize]
    }

    pub fn solid(&self, x: i32, y: i32) -> bool {
        self.get(x, y).solid()
    }

    /// Solid for a walker. The level ends in open air on both sides: whoever walks past the last
    /// block falls into the deep.
    pub(crate) fn firm(&self, x: i32, y: i32) -> bool {
        (0..self.w).contains(&x) && self.solid(x, y)
    }

    pub(crate) fn set(&mut self, x: i32, y: i32, c: Cell) {
        if x < 0 || x >= self.w || y < 0 || y >= self.h {
            return;
        }
        self.grid[(y * self.w + x) as usize] = c;
        self.events.push(Event::CellChanged(x, y));
    }

    /// Ticks between two releases at the given rate (1..=99).
    pub fn interval(&self) -> u32 {
        6 + (100 - self.rate.clamp(1, 99)) * 6 / 10
    }

    pub fn set_rate(&mut self, r: i32) {
        let min_rate = (self.level.rate as i32).clamp(1, 99);
        let r = r.clamp(min_rate, 99) as u32;
        if r != self.rate && !self.finished {
            self.rate = r;
            self.note(Input::Rate(r));
        }
    }

    pub(crate) fn note(&mut self, what: Input) {
        Arc::make_mut(&mut self.log).push(Move { tick: self.tick, what });
    }

    pub fn time_limit(&self) -> u32 {
        self.level.time_s * TPS as u32
    }

    pub fn time_left_secs(&self) -> u32 {
        self.time_limit().saturating_sub(self.tick) / TPS as u32
    }

    pub fn out(&self) -> u32 {
        self.walkers.iter().filter(|w| w.active()).count() as u32
    }

    pub fn success(&self) -> bool {
        self.saved >= self.level.need
    }

    pub fn nuke(&mut self) {
        if self.nuking || self.finished {
            return;
        }
        self.note(Input::Nuke);
        self.nuking = true;
        for w in self.walkers.iter_mut() {
            if w.active() && w.state != State::Exiting && w.burst.is_none() {
                w.burst = Some(BURST_TICKS);
            }
        }
    }

    /// From "Burst all" until nobody is left to go off.
    pub fn bursting(&self) -> bool {
        self.nuking && !self.finished && self.out() > 0
    }

    pub fn step(&mut self) {
        if self.finished {
            return;
        }
        self.tick += 1;
        if !self.nuking && self.spawned < self.level.count {
            if self.spawn_timer == 0 {
                let (ex, ey) = self.level.entrance;
                let id = self.walkers.len() as u32;
                self.walkers.push(Walker {
                    id,
                    x: ex,
                    y: ey,
                    from: (ex, ey + 1),
                    dir: 1,
                    state: State::Falling,
                    wait: FALL - 1,
                    period: FALL,
                    fall: 0,
                    climber: false,
                    glider: false,
                    burst: None,
                    count: 0,
                    dug: false,
                    riding: false,
                    lined: false,
                    side: 1,
                    back: None,
                    death: None,
                    age: 0,
                });
                self.spawned += 1;
                self.events.push(Event::Spawned(id));
                self.spawn_timer = self.interval();
            } else {
                self.spawn_timer -= 1;
            }
        }
        self.run_works();
        for i in 0..self.walkers.len() {
            self.update_walker(i);
        }
        if self.tick >= self.time_limit() {
            self.finished = true;
            self.time_up = true;
        }
        let busy = self
            .walkers
            .iter()
            // A blocker stands still for good, unless its fuse is burning.
            .filter(|w| w.active() && (!self.settled(w) || w.burst.is_some()))
            .count();
        // A helper can still come along if there is other work to give.
        let hope = self.walkers.iter().enumerate().any(|(i, w)| w.helping() && Skill::ALL.iter().any(|s| self.frees(i, *s)));
        self.idle = if busy == 0 { self.idle + 1 } else { 0 };
        if busy == 0 && (!hope || self.nuking || self.idle > PATIENCE) && (self.spawned >= self.level.count || self.nuking) && self.tick > START_DELAY
        {
            self.finished = true;
        }
    }

    /// Stands there for good: a blocker or a helper at its post, with ground under its feet.
    fn settled(&self, w: &Walker) -> bool {
        let there = match w.state {
            State::Blocking | State::Catch => true,
            State::Boost => w.count >= BOOST_SEARCH,
            _ => false,
        };
        there && self.firm(w.x, w.y - 1)
    }

    fn update_walker(&mut self, i: usize) {
        let mut w = self.walkers[i].clone();
        if !w.active() {
            return;
        }
        w.age += 1;
        if w.state == State::Exiting {
            if w.wait > 0 {
                w.wait -= 1;
            } else {
                w.state = State::Saved;
                self.saved += 1;
                if self.success() {
                    self.won_at.get_or_insert(self.tick);
                }
                self.events.push(Event::Saved(w.id));
            }
            self.walkers[i] = w;
            return;
        }
        if let Some(t) = w.burst {
            if t <= 1 {
                self.explode(&mut w);
                self.walkers[i] = w;
                return;
            }
            w.burst = Some(t - 1);
        }
        if self.get(w.x, w.y) == Cell::Flood || self.scalding(w.x, w.y) {
            self.die(&mut w, Death::Hazard);
            self.walkers[i] = w;
            return;
        }
        if w.wait > 0 {
            w.wait -= 1;
            self.walkers[i] = w;
            return;
        }
        w.from = (w.x, w.y);
        w.riding = false;
        // Pushed out if a block was built where it stands.
        if self.firm(w.x, w.y) && !self.firm(w.x, w.y + 1) {
            w.y += 1;
        } else if self.get(w.x, w.y) == Cell::Snow && self.get(w.x, w.y + 1) == Cell::Snow {
            // Buried: digs its way up.
            w.y += 1;
            w.state = State::Walking;
            w.back = None;
            wait(&mut w, WALK);
            self.walkers[i] = w;
            return;
        }
        if self.alarmed(&w) {
            w.back = Some(Post { x: w.x, y: w.y, dir: w.dir, state: w.state });
            w.state = State::Dodge;
        }
        match w.state {
            State::Falling => self.act_fall(&mut w),
            State::Walking => self.act_walk(&mut w),
            State::Climbing => self.act_climb(&mut w),
            State::Blocking => {
                if !self.firm(w.x, w.y - 1) {
                    self.start_fall(&mut w);
                } else {
                    wait(&mut w, 10);
                }
            }
            State::Stairs => self.act_stairs(&mut w),
            State::Bridge => self.act_bridge(&mut w),
            State::Tunnel => self.act_tunnel(&mut w),
            State::Drill => self.act_drill(&mut w),
            State::Rope => self.act_rope(&mut w),
            State::Boost => self.act_boost(&mut w),
            State::Dodge => self.act_dodge(&mut w),
            State::Catch => {
                if !self.firm(w.x, w.y - 1) {
                    self.start_fall(&mut w);
                } else {
                    wait(&mut w, 10);
                }
            }
            _ => {}
        }
        // Only walkers stand in line.
        w.lined &= w.state == State::Walking;
        self.walkers[i] = w;
    }

    pub(crate) fn anchor_at(&self, x: i32, y: i32, me: u32) -> bool {
        self.walkers
            .iter()
            .any(|o| o.id != me && o.state == State::Blocking && o.x == x && o.y == y)
    }

    /// Whether a blocker stands where the next step leads: ahead, one block up or one block down.
    fn turned_back(&self, w: &Walker) -> bool {
        let nx = w.x + w.dir;
        let ny = if self.firm(nx, w.y) {
            w.y + 1
        } else if self.firm(nx, w.y - 1) {
            w.y
        } else {
            w.y - 1
        };
        self.anchor_at(nx, ny, w.id)
    }

    /// Whoever is about to brush past a new blocker goes back to its own side. A walker belongs to
    /// the cell it is stepping into, so it can be in the blocker's cell or beyond before it is seen
    /// to pass. `seen` is where the blocker was seen when it was told to stop.
    fn stand_firm(&mut self, i: usize, seen: f32) {
        let b = &self.walkers[i];
        let (id, x, y) = (b.id, b.x, b.y);
        for j in 0..self.walkers.len() {
            let w = &self.walkers[j];
            let stepping = w.state == State::Walking && !w.riding && (w.x - w.from.0).abs() <= 1;
            let passing = (w.x - x) * w.dir >= 0 && (w.y - y).abs() <= 1 && (seen - w.seen_x()) * w.dir as f32 > 0.0;
            if w.id == id || !stepping || !passing || self.firm(w.from.0, w.from.1) {
                continue;
            }
            let w = &mut self.walkers[j];
            w.dir = -w.dir;
            w.lined = false;
            if w.x == w.from.0 {
                // Stands in the cell the blocker is still coming into.
                continue;
            }
            ((w.x, w.y), w.from) = (w.from, (w.x, w.y));
            w.wait = w.period.saturating_sub(w.wait + 2);
        }
    }

    pub(crate) fn die(&mut self, w: &mut Walker, kind: Death) {
        w.state = State::Dead;
        w.death = Some(kind);
        self.dead += 1;
        self.events.push(Event::Died {
            id: w.id,
            x: w.x,
            y: w.y,
            kind,
        });
    }

    pub(crate) fn check_cell(&mut self, w: &mut Walker) {
        let c = self.get(w.x, w.y);
        if matches!(c, Cell::Hazard | Cell::Flood) {
            self.die(w, Death::Hazard);
        } else if c == Cell::Rope && matches!(w.state, State::Walking | State::Falling) {
            self.grab_rope(w);
        } else if (w.x, w.y) == self.level.exit {
            w.state = State::Exiting;
            wait(w, EXIT);
        }
    }

    fn start_fall(&mut self, w: &mut Walker) {
        w.state = State::Falling;
        w.fall = 0;
        self.act_fall(w);
    }

    /// Comes down on something.
    pub(crate) fn land(&mut self, w: &mut Walker) {
        let far = w.fall > MAX_SAFE_FALL && !w.glider;
        let caught = far && self.walkers.iter().any(|o| o.id != w.id && o.state == State::Catch && (o.x - w.x).abs() <= 1 && o.y == w.y);
        if caught {
            self.events.push(Event::Caught(w.id));
        }
        if far && !caught {
            self.die(w, Death::Splat);
        } else {
            w.state = State::Walking;
            if w.fall > 0 {
                self.events.push(Event::Landed(w.id));
            }
            w.fall = 0;
            wait(w, LAND);
        }
    }

    fn act_fall(&mut self, w: &mut Walker) {
        if self.firm(w.x, w.y - 1) {
            return self.land(w);
        }
        if w.glider && self.blown(w) {
            return self.check_cell(w);
        }
        w.y -= 1;
        w.fall += 1;
        if w.y < 0 {
            self.die(w, Death::Fell);
            return;
        }
        let p = if w.glider && w.fall > 1 { GLIDE } else { FALL };
        wait(w, p);
        self.check_cell(w);
    }

    fn act_walk(&mut self, w: &mut Walker) {
        if !self.firm(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        if self.must_wait(w) || self.held_up(w) {
            if !w.lined {
                // Whoever was here first may have joined the queue only after this one came.
                if !self.pick_side(w) && !self.anchor_at(w.x - w.dir, w.y, w.id) && !self.solid(w.x - w.dir, w.y) && self.firm(w.x - w.dir, w.y - 1) {
                    // No room left: takes a turn and comes back.
                    w.dir = -w.dir;
                    (w.x, w.from) = (w.x + w.dir, (w.x, w.y));
                    wait(w, WALK);
                    self.check_cell(w);
                    return;
                }
                w.lined = true;
            }
            wait(w, 4);
            return;
        }
        let nx = w.x + w.dir;
        if self.turned_back(w) || self.no_entry(w) {
            w.dir = -w.dir;
            wait(w, WALK);
            return;
        }
        // With a burning fuse there is no better place than right at the rock.
        if w.burst.is_some() && self.get(nx, w.y) == Cell::Rock {
            wait(w, 2);
            return;
        }
        let Some(pace) = self.pace(w) else {
            wait(w, 1);
            return;
        };
        if !self.firm(nx, w.y) {
            w.x = nx;
        } else if !self.firm(nx, w.y + 1) && !self.firm(w.x, w.y + 1) {
            w.x = nx;
            w.y += 1;
        } else if w.climber || self.legged_up(w) {
            w.state = State::Climbing;
            wait(w, CLIMB);
            return;
        } else {
            w.dir = -w.dir;
        }
        self.line_up(w);
        wait(w, pace);
        self.check_cell(w);
    }

    /// How fast a walker can take its next step without running into whoever walks ahead of it, or
    /// None if it has to wait in line. Those who come the other way pass on their own side, and a
    /// burning fuse is let through. Rides have queues of their own.
    fn pace(&self, w: &Walker) -> Option<u32> {
        let nx = w.x + w.dir;
        let mut pace = WALK;
        if w.burst.is_some() || w.lined {
            return Some(pace);
        }
        let wall = self.firm(nx, w.y) && (self.firm(nx, w.y + 1) || self.firm(w.x, w.y + 1));
        // Nobody jumps down a shaft onto the head of whoever is drilling it.
        if !wall && self.walkers.iter().any(|o| o.drilling() && o.x == nx && o.y < w.y && (o.y..=w.y).all(|y| !self.firm(nx, y))) {
            return None;
        }
        for o in self.walkers.iter().filter(|o| o.id != w.id && o.active() && o.dir == w.dir && !o.lined && o.burst.is_none()) {
            if wall {
                // Turning takes no room; going up the same wall does.
                if o.state == State::Climbing && o.x == w.x && (w.y..w.y + 2).contains(&o.y) && (w.climber || self.legged_up(w)) {
                    return None;
                }
                continue;
            }
            let near = |x: i32| o.x == x && (o.y - w.y).abs() <= 1;
            match o.state {
                State::Exiting if near(nx) && o.wait > WALK => return None,
                State::Walking | State::Tunnel if near(nx) => return None,
                // Nor past those who still lie low.
                State::Dodge if near(nx) && o.back.is_some_and(|b| b.state == State::Walking) => return None,
                // Follows a digger at the digger's own speed.
                State::Tunnel if near(nx + w.dir) && o.from.0 == nx => pace = TUNNEL,
                _ => {}
            }
        }
        Some(pace)
    }

    /// The burning fuse nearest to a walker, if one is about to go off close by.
    fn danger(&self, w: &Walker, reach: i32) -> Option<i32> {
        self.walkers
            .iter()
            .filter(|o| o.id != w.id && o.active() && o.burst.is_some_and(|t| t <= ALARM) && (o.x - w.x).abs() < reach && (o.y - w.y).abs() <= if w.state == State::Dodge { HOIST + 1 } else { 2 })
            .map(|o| o.x)
            .min_by_key(|x| (x - w.x).abs())
    }

    /// Whether a walker drops what it is doing to get away from a fuse.
    fn alarmed(&self, w: &Walker) -> bool {
        let free = matches!(w.state, State::Walking | State::Tunnel | State::Drill | State::Stairs | State::Bridge);
        free && w.burst.is_none() && !w.lined && self.firm(w.x, w.y - 1) && self.danger(w, SAFE).is_some()
    }

    /// The next cell on foot that way, if it is a safe one.
    fn footing(&self, (x, y): (i32, i32), dir: i32) -> Option<(i32, i32)> {
        let nx = x + dir;
        let ny = [y, y + 1, y - 1].into_iter().find(|&ny| !self.firm(nx, ny) && self.firm(nx, ny - 1))?;
        let clear = self.get(nx, ny.max(y)) == Cell::Air && self.get(nx, ny) == Cell::Air && self.get(x, ny.max(y)) == Cell::Air;
        (clear && !self.anchor_at(nx, ny, u32::MAX) && !self.scalding(nx, ny)).then_some((nx, ny))
    }

    /// How far up a driller has to climb out of its shaft to get away on this side, if it can.
    fn hoist(&self, w: &Walker, dir: i32) -> Option<i32> {
        (0..=HOIST).take_while(|k| self.get(w.x, w.y + k) == Cell::Air).find(|k| self.footing((w.x, w.y + k), dir).is_some())
    }

    /// Runs until the fuse is far enough away, ducks there, and goes back to work after the blast.
    fn act_dodge(&mut self, w: &mut Walker) {
        let post = w.back.unwrap_or(Post { x: w.x, y: w.y, dir: w.dir, state: State::Walking });
        let shaft = post.state == State::Drill && w.x == post.x;
        if !self.firm(w.x, w.y - 1) && !shaft {
            w.back = None;
            return self.start_fall(w);
        }
        let fuse = if w.burst.is_none() { self.danger(w, 2 * SAFE + 1) } else { None };
        if let Some(bx) = fuse {
            // How far from the fuse the way leads on this side.
            let reach = |dir: i32| {
                let up = if shaft { self.hoist(w, dir).unwrap_or(0) } else { 0 };
                let mut at = (w.x, w.y + up);
                while (at.0 - bx) * dir < SAFE {
                    let Some(next) = self.footing(at, dir) else { break };
                    at = next;
                }
                (at.0 - bx) * dir
            };
            let away = if w.x == bx { -post.dir } else { (w.x - bx).signum() };
            let dir = if reach(away) >= SAFE || reach(away) >= reach(-away) { away } else { -away };
            // Far enough, but not on top of somebody who already lies there.
            let taken = self.walkers.iter().any(|o| o.id != w.id && o.state == State::Dodge && (o.x, o.y) == (w.x, w.y) && o.from == (o.x, o.y));
            let far = (w.x - bx) * dir;
            let near = far < SAFE || (taken && far < 2 * SAFE);
            let next = self.footing((w.x, w.y), dir).filter(|_| near);
            // Runs behind whoever runs ahead, not inside them.
            let behind = |c: (i32, i32)| {
                self.walkers.iter().any(|o| {
                    let going = (o.state == State::Dodge && o.dir == dir && o.from != (o.x, o.y)) || (o.state == State::Walking && self.alarmed(o));
                    o.id != w.id && (o.x, o.y) == c && going
                })
            };
            if next.is_some_and(behind) {
                wait(w, 1);
            } else if shaft && near && next.is_none() && self.hoist(w, dir).is_some() {
                w.y += 1;
                wait(w, RUN);
            } else if let Some(next) = next {
                w.dir = dir;
                (w.x, w.y) = next;
                wait(w, RUN);
                self.check_cell(w);
            } else {
                // Ducks, facing the fuse.
                w.dir = if w.x == bx { w.dir } else { (bx - w.x).signum() };
                wait(w, 2);
            }
            return;
        }
        if post.state != State::Walking && w.x != post.x {
            let dir = (post.x - w.x).signum();
            // A driller jumps back into what is left of its shaft.
            let hop = (post.state == State::Drill)
                .then(|| (0..=HOIST).map(|k| (w.x + dir, w.y - k)).take_while(|c| self.get(c.0, c.1) == Cell::Air).find(|c| self.firm(c.0, c.1 - 1)))
                .flatten();
            if let Some(next) = self.footing((w.x, w.y), dir).or(hop) {
                let drop = (w.y - next.1).max(0) as u32;
                w.dir = dir;
                (w.x, w.y) = next;
                wait(w, RUN + drop);
                self.check_cell(w);
                return;
            }
        }
        // Back at work, if the work is still there.
        w.back = None;
        w.dir = post.dir;
        w.state = if shaft || (w.x, w.y) == (post.x, post.y) { post.state } else { State::Walking };
        if w.state == State::Tunnel {
            (w.count, w.dug) = (0, false);
        } else if w.state == State::Drill {
            w.dug = true;
        }
        // Whoever has work to do goes first; the others need a moment to look up again.
        wait(w, if post.state == State::Walking { PEEK } else { 2 });
    }

    /// Whether somebody here can lift this walker onto the wall it faces.
    fn legged_up(&self, w: &Walker) -> bool {
        let nx = w.x + w.dir;
        let helped = self.walkers.iter().any(|o| o.id != w.id && o.state == State::Boost && (o.x, o.y) == (w.x, w.y));
        helped
            && (0..self.w).contains(&nx)
            && (1..=BOOST_HEIGHT).find(|k| !self.firm(nx, w.y + k)).is_some_and(|k| (1..=k).all(|j| !self.firm(w.x, w.y + j)))
    }

    /// Walks up to the next wall, and stays there.
    fn act_boost(&mut self, w: &mut Walker) {
        if !self.firm(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        let up = self.firm(nx, w.y) as i32;
        let wall = up == 1 && (self.firm(nx, w.y + 1) || self.firm(w.x, w.y + 1));
        let edge = !wall && !self.firm(nx, w.y + up - 1);
        if wall || edge || w.count >= BOOST_SEARCH || self.must_wait(w) {
            w.count = BOOST_SEARCH;
            wait(w, 10);
            return;
        }
        w.count += 1;
        if self.turned_back(w) {
            w.dir = -w.dir;
            wait(w, WALK);
            return;
        }
        (w.x, w.y) = (nx, w.y + up);
        wait(w, WALK);
        self.check_cell(w);
    }

    fn act_climb(&mut self, w: &mut Walker) {
        if self.firm(w.x, w.y + 1) {
            w.dir = -w.dir;
            w.state = State::Falling;
            w.fall = 0;
            wait(w, FALL);
            return;
        }
        let nx = w.x + w.dir;
        if self.firm(nx, w.y + 1) {
            w.y += 1;
            wait(w, CLIMB);
        } else if self.firm(nx, w.y) && self.anchor_at(nx, w.y + 1, w.id) {
            // A blocker at the top turns climbers back, too.
            w.dir = -w.dir;
            w.state = State::Falling;
            w.fall = 0;
            wait(w, FALL);
        } else if self.firm(nx, w.y) {
            w.x = nx;
            w.y += 1;
            w.state = State::Walking;
            wait(w, CLIMB);
        } else {
            w.state = State::Falling;
            w.fall = 0;
            wait(w, FALL);
        }
        self.check_cell(w);
    }

    /// Where nobody may build, or the others could not get in or out.
    fn doorway(&self, x: i32, y: i32) -> bool {
        (x, y) == self.level.exit || (x, y) == self.level.entrance
    }

    fn act_stairs(&mut self, w: &mut Walker) {
        if !self.firm(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        if w.count >= BUILD_STEPS || !(0..self.w).contains(&nx) || self.firm(nx, w.y) || self.firm(nx, w.y + 1) || self.firm(w.x, w.y + 1) || self.doorway(nx, w.y) || self.turned_back(w) {
            w.state = State::Walking;
            return self.act_walk(w);
        }
        self.set(nx, w.y, Cell::Brick);
        self.events.push(Event::Placed(nx, w.y));
        w.x = nx;
        w.y += 1;
        w.count += 1;
        wait(w, STAIRS);
        self.check_cell(w);
    }

    fn act_bridge(&mut self, w: &mut Walker) {
        if !self.firm(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        if w.count >= BUILD_STEPS || !(0..self.w).contains(&nx) || self.firm(nx, w.y) || self.doorway(nx, w.y - 1) || self.turned_back(w) {
            w.state = State::Walking;
            return self.act_walk(w);
        }
        if !self.firm(nx, w.y - 1) {
            self.set(nx, w.y - 1, Cell::Brick);
            self.events.push(Event::Placed(nx, w.y - 1));
        }
        w.x = nx;
        w.count += 1;
        wait(w, BRIDGE);
        self.check_cell(w);
    }

    fn act_tunnel(&mut self, w: &mut Walker) {
        if !self.firm(w.x, w.y - 1) {
            return self.start_fall(w);
        }
        let nx = w.x + w.dir;
        let c = self.get(nx, w.y);
        if c.diggable() {
            self.set(nx, w.y, Cell::Air);
            self.events.push(Event::Dug(nx, w.y));
            w.x = nx;
            w.dug = true;
            w.count = 0;
            wait(w, TUNNEL);
            self.check_cell(w);
        } else if c == Cell::Rock {
            // Knocks on it until somebody blows it away.
            w.dug = false;
            w.count = 0;
            wait(w, TUNNEL);
        } else if c.solid() || w.dug || w.count >= 3 || self.turned_back(w) {
            w.state = State::Walking;
            self.act_walk(w);
        } else {
            w.count += 1;
            w.x = nx;
            wait(w, WALK);
            self.check_cell(w);
        }
    }

    fn act_drill(&mut self, w: &mut Walker) {
        let b = self.get(w.x, w.y - 1);
        if b.diggable() {
            self.set(w.x, w.y - 1, Cell::Air);
            self.events.push(Event::Dug(w.x, w.y - 1));
            w.y -= 1;
            w.dug = false;
            wait(w, DRILL);
            self.check_cell(w);
        } else if b == Cell::Rock {
            // Knocks on it until somebody blows it away, and then goes on down.
            w.dug = true;
            wait(w, DRILL);
        } else if w.dug && !b.solid() && (2..=HOIST + 1).any(|k| self.solid(w.x, w.y - k)) {
            // Down into the crater, to go on from there.
            w.y -= 1;
            wait(w, FALL);
            self.check_cell(w);
        } else if b.solid() && w.y > 0 {
            w.state = State::Walking;
            wait(w, WALK);
        } else {
            self.start_fall(w);
        }
    }

    fn explode(&mut self, w: &mut Walker) {
        let (cx, cy) = (w.x, w.y);
        for dy in -2..=3 {
            for dx in -3..=3 {
                let fx = dx as f32;
                let fy = dy as f32 - 0.5;
                if fx * fx + fy * fy <= 4.5 && self.get(cx + dx, cy + dy).breakable() {
                    self.set(cx + dx, cy + dy, Cell::Air);
                }
            }
        }
        self.events.push(Event::Exploded(cx, cy));
        self.shake_columns(cx, cy);
        self.die(w, Death::Burst);
    }

    /// Whether this skill gives a helper other work, so that it moves on.
    fn frees(&self, i: usize, skill: Skill) -> bool {
        let stays = skill == Skill::Block || skill == Skill::Catch;
        self.can_assign(i, skill) && !stays && (skill.on_ground() || skill == Skill::Climb)
    }

    pub fn can_assign(&self, i: usize, skill: Skill) -> bool {
        if self.finished || self.skills[skill.index()] == 0 {
            return false;
        }
        let Some(w) = self.walkers.get(i) else {
            return false;
        };
        if !w.active() || w.state == State::Exiting {
            return false;
        }
        use State::*;
        let grounded = self.firm(w.x, w.y - 1);
        let able = grounded && (w.helping() || matches!(w.state, Walking | Stairs | Bridge | Tunnel | Drill | Dodge));
        match skill {
            Skill::Climb => !w.climber,
            Skill::Glide => !w.glider,
            Skill::Burst => w.burst.is_none(),
            Skill::Block | Skill::Stairs | Skill::Bridge => able,
            Skill::Tunnel => able && w.state != Tunnel,
            Skill::Drill => able && w.state != Drill,
            Skill::Boost => able && w.state != Boost,
            Skill::Catch => able && w.state != Catch,
        }
    }

    pub fn assign(&mut self, i: usize, skill: Skill) -> bool {
        if !self.can_assign(i, skill) {
            return false;
        }
        self.note(Input::Give(i, skill));
        self.skills[skill.index()] -= 1;
        let w = &self.walkers[i];
        let seen = w.seen_x();
        // Whoever lent a shoulder faces the wall: other work starts on the other side, unless it goes through.
        let ahead = self.get(w.x + w.dir, w.y);
        let turn = w.state == State::Boost && ahead.solid() && !matches!(skill, Skill::Climb | Skill::Glide | Skill::Burst | Skill::Drill) && !(skill == Skill::Tunnel && ahead.diggable());
        let w = &mut self.walkers[i];
        if skill.on_ground() {
            if let Some(post) = w.back.take() {
                w.dir = post.dir;
            }
        }
        if turn {
            w.dir = -w.dir;
        }
        // Start ground work promptly: finish the current step faster instead of waiting it out.
        if skill.on_ground() && w.state == State::Walking && w.wait > 2 {
            w.period = (3 * w.period / (w.wait + 1)).max(3);
            w.wait = 2;
        }
        match skill {
            Skill::Climb => {
                w.climber = true;
                if w.helping() {
                    w.state = State::Walking;
                }
            }
            Skill::Glide => w.glider = true,
            Skill::Burst => w.burst = Some(BURST_TICKS),
            Skill::Block => w.state = State::Blocking,
            Skill::Stairs => {
                w.state = State::Stairs;
                w.count = 0;
            }
            Skill::Bridge => {
                w.state = State::Bridge;
                w.count = 0;
            }
            Skill::Tunnel => {
                w.state = State::Tunnel;
                w.count = 0;
                w.dug = false;
            }
            Skill::Drill => {
                w.state = State::Drill;
                w.dug = false;
            }
            Skill::Boost => {
                w.state = State::Boost;
                w.count = 0;
            }
            Skill::Catch => w.state = State::Catch,
        }
        w.lined &= w.state == State::Walking;
        let id = w.id;
        if skill == Skill::Block {
            self.stand_firm(i, seen);
        }
        self.events.push(Event::Assigned { id, skill });
        true
    }
}

pub(crate) fn wait(w: &mut Walker, p: u32) {
    w.period = p;
    w.wait = p - 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::all_levels;

    #[test]
    fn can_assign_out_of_bounds_returns_false() {
        let levels = all_levels();
        let mut sim = Sim::new(&levels[0][1]);
        assert!(!sim.can_assign(0, Skill::Bridge));
        assert!(!sim.can_assign(999, Skill::Bridge));
        assert!(!sim.assign(999, Skill::Bridge));
    }

    #[test]
    fn set_rate_clamps_safely_even_with_extreme_level_rate() {
        let levels = all_levels();
        let mut lv = levels[0][0].clone();
        lv.rate = 0;
        let mut sim = Sim::new(&lv);
        sim.set_rate(-10);
        assert_eq!(sim.rate, 1);
        sim.set_rate(150);
        assert_eq!(sim.rate, 99);

        lv.rate = 120;
        let mut sim_high = Sim::new(&lv);
        sim_high.set_rate(50);
        assert_eq!(sim_high.rate, 99);
        sim_high.set_rate(200);
        assert_eq!(sim_high.rate, 99);
    }
}
