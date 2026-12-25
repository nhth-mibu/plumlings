//! What makes a level more than ground: the player's ink, the machinery of the landmarks,
//! and the snow, water and falling stone that react to all of it.

use crate::replay::Input;
use crate::sim::*;

// ---------- ink ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InkKind {
    /// A ramp or bridge to walk on.
    Path,
    /// An upright stroke that turns walkers around.
    Wall,
    /// An upright stroke that hangs from a ledge.
    Rope,
}

/// A stroke that became part of the level.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub kind: InkKind,
    /// Where it came to rest, in drawing order.
    pub cells: Vec<(i32, i32)>,
    /// How far it fell before it did.
    pub drop: i32,
    pub tick: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InkFail {
    /// Nothing to draw: too short, or all of it inside the ground.
    Empty,
    NoInk,
    /// It would fall into the depths.
    NoHold,
}

/// How far outside the level a stroke may go, in cells.
const MARGIN: f32 = 200.0;

impl Sim {
    /// What a line through these points (in cells) would become, without drawing it.
    pub fn plan(&self, pts: &[(f32, f32)]) -> Result<Stroke, InkFail> {
        if self.ink == 0 {
            return Err(InkFail::NoInk);
        }
        let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
            return Err(InkFail::Empty);
        };
        // Recorded runs come from outside: no stroke starts or ends far away from the level.
        let near = |v: f32, size: i32| (-MARGIN..=size as f32 + MARGIN).contains(&v);
        if !pts.iter().all(|p| near(p.0, self.w) && near(p.1, self.h)) {
            return Err(InkFail::Empty);
        }
        let span = |f: fn(&(f32, f32)) -> f32| {
            let v = pts.iter().map(f);
            (v.clone().fold(f32::MAX, f32::min), v.fold(f32::MIN, f32::max))
        };
        let ((x0, x1), (y0, y1)) = (span(|p| p.0), span(|p| p.1));
        let (kind, mut cells) = if y1 - y0 > 1.6 && y1 - y0 > (x1 - x0) * 2.0 {
            self.upright((x0 + x1) * 0.5, y0, y1, first.1 > last.1)
        } else {
            (InkKind::Path, path(pts))
        };
        cells.retain(|c| self.drawable(*c));
        cells.truncate(self.ink as usize);
        if cells.is_empty() {
            return Err(InkFail::Empty);
        }
        // Ink sticks to anything it touches; a loose stroke falls until it lands on something.
        let mut drop = 0;
        if kind != InkKind::Rope && !cells.iter().any(|c| self.touches(*c)) {
            loop {
                if cells.iter().any(|c| c.1 - drop < 1 || !self.drawable((c.0, c.1 - drop))) {
                    return Err(InkFail::NoHold);
                }
                if cells.iter().any(|c| self.solid(c.0, c.1 - drop - 1)) {
                    break;
                }
                drop += 1;
            }
        }
        for c in &mut cells {
            c.1 -= drop;
        }
        Ok(Stroke { kind, cells, drop, tick: self.tick })
    }

    pub fn draw(&mut self, pts: &[(f32, f32)]) -> Result<usize, InkFail> {
        let s = self.plan(pts)?;
        self.note(Input::Draw(pts.to_vec()));
        let c = if s.kind == InkKind::Rope { Cell::Rope } else { Cell::Ink };
        for (x, y) in &s.cells {
            self.set(*x, *y, c);
        }
        self.ink -= s.cells.len() as u32;
        self.strokes.push(s);
        self.events.push(Event::Drawn(self.strokes.len() - 1));
        Ok(self.strokes.len() - 1)
    }

    fn drawable(&self, (x, y): (i32, i32)) -> bool {
        let (e, g) = (self.level.entrance, self.level.exit);
        let hatch = (x - e.0).abs() <= 1 && (-1..=3).contains(&(y - e.1));
        let gate = (x - g.0).abs() <= 1 && (0..=2).contains(&(y - g.1));
        self.get(x, y) == Cell::Air && x >= 0 && y >= 0 && !hatch && !gate
    }

    fn touches(&self, (x, y): (i32, i32)) -> bool {
        (-1..=1).any(|dy| (-1..=1).any(|dx| (0..self.w).contains(&(x + dx)) && y + dy < self.h && self.solid(x + dx, y + dy)))
    }

    /// An upright stroke: a rope if its top reaches a ledge high above its foot, otherwise a wall.
    fn upright(&self, x: f32, y0: f32, y1: f32, down: bool) -> (InkKind, Vec<(i32, i32)>) {
        let (x, y0, y1) = (x.floor() as i32, y0.floor() as i32, y1.floor() as i32);
        for x in [x, x - 1, x + 1] {
            for top in [y1, y1 + 1, y1 - 1, y1 + 2, y1 - 2] {
                let ledge = |s: i32| self.solid(x + s, top - 1) && !self.solid(x + s, top) && (0..self.w).contains(&(x + s));
                if top - y0 >= 3 && !self.solid(x, top) && !self.solid(x, top - 1) && (ledge(1) || ledge(-1)) {
                    // It unrolls from the ledge, to just above the ground if that is near.
                    let mut foot = y0;
                    while foot > y0 - 2 && !self.solid(x, foot - 1) {
                        foot -= 1;
                    }
                    while foot < top && self.solid(x, foot) {
                        foot += 1;
                    }
                    return (InkKind::Rope, (foot..=top).rev().map(|y| (x, y)).collect());
                }
            }
        }
        let up = (y0..=y1).map(|y| (x, y));
        (InkKind::Wall, if down { up.rev().collect() } else { up.collect() })
    }

    pub(crate) fn grab_rope(&mut self, w: &mut Walker) {
        let up = w.state == State::Walking && self.solid(w.x, w.y - 1) && self.get(w.x, w.y + 1) == Cell::Rope;
        // `count` is 0 on the way up and 1 on the way down.
        w.count = !up as u32;
        w.fall = 0;
        w.state = State::Rope;
    }

    pub(crate) fn act_rope(&mut self, w: &mut Walker) {
        if self.get(w.x, w.y) != Cell::Rope {
            w.state = State::Falling;
            wait(w, 1);
        } else if w.count == 1 {
            if self.firm(w.x, w.y - 1) {
                w.state = State::Walking;
                wait(w, 2);
            } else {
                w.y -= 1;
                wait(w, 5);
                if w.y < 0 {
                    return self.die(w, Death::Fell);
                }
                if self.get(w.x, w.y) != Cell::Rope {
                    // Lets go at the end of the rope.
                    w.state = State::Falling;
                    w.fall = 1;
                }
                self.check_cell(w);
            }
        } else if self.get(w.x, w.y + 1) == Cell::Rope {
            w.y += 1;
            wait(w, CLIMB);
        } else {
            // Not past a blocker who stands up there.
            let ledge = |s: i32| self.firm(w.x + s, w.y - 1) && !self.firm(w.x + s, w.y) && !self.anchor_at(w.x + s, w.y, w.id);
            if ledge(w.dir) || ledge(-w.dir) {
                if !ledge(w.dir) {
                    w.dir = -w.dir;
                }
                w.x += w.dir;
                w.state = State::Walking;
                wait(w, WALK);
                self.check_cell(w);
            } else {
                w.count = 1;
                wait(w, 4);
            }
        }
    }
}

/// One cell per column, never steeper than a walker can step.
fn path(pts: &[(f32, f32)]) -> Vec<(i32, i32)> {
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let dir = if b.0 >= a.0 { 1 } else { -1 };
    let (x0, x1) = (a.0.floor() as i32, b.0.floor() as i32);
    let mut out: Vec<(i32, i32)> = Vec::new();
    for i in 0..=(x1 - x0).abs() {
        let x = x0 + i * dir;
        let mid = if i == 0 { a.0 } else if x == x1 { b.0 } else { x as f32 + 0.5 };
        // The height of the line where it crosses the middle of this column.
        let y = pts
            .windows(2)
            .find(|s| (s[0].0 - mid) * (s[1].0 - mid) <= 0.0)
            .map_or(if i == 0 { a.1 } else { b.1 }, |s| {
                let d = s[1].0 - s[0].0;
                if d.abs() < 1e-4 { s[1].1 } else { s[0].1 + (s[1].1 - s[0].1) * (mid - s[0].0) / d }
            });
        let mut y = y.floor() as i32;
        if let Some(p) = out.last() {
            y = y.clamp(p.1 - 1, p.1 + 1);
        }
        out.push((x, y));
    }
    out
}

// ---------- landmarks ----------

/// What a landmark looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Lift,
    ClockHand,
    Column,
    Bascule,
    Train,
    Gondola,
    Wind,
    Pearl,
    Sluice,
    Turtle,
    Door,
    Lever,
    Vent,
    // Made for the city events.
    Balloon,
    Moon,
    DragonBoat,
    Melon,
    Drum,
    Pole,
    Bonfire,
    Plate,
    Boat,
    Carriage,
    MineCart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Ready,
    Going,
    Done,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A deck that carries whoever stands on it from stop to stop.
    Ride {
        stops: Vec<(i32, i32)>,
        /// Ticks it waits at each stop; 0 waits for a tap.
        dwell: Vec<u32>,
        speed: u32,
        /// Where walkers wait for it: a cell and the way they face. Those who come back towards it
        /// (facing -1) are turned around instead.
        gates: Vec<(i32, i32, i32)>,
        /// The stop it is at, or heading to.
        at: usize,
        clock: u32,
        going: bool,
    },
    /// An arm that turns around (x, y).
    Hand {
        arms: Vec<(i32, i32)>,
        len: i32,
        /// Ticks it holds its first position by itself, and half as long the others; 0 waits for a tap.
        every: u32,
        at: usize,
        clock: u32,
        swing: u32,
    },
    /// Two cells wide, two high. Rolls on until it stops for good.
    Ball { dir: i32, fate: Fate },
    /// Falls over when its foot is knocked away, and lies there as a bridge.
    Column { h: i32, dir: i32, fate: Fate, clock: u32 },
    Sluice { h: i32, open: bool },
    /// Air that carries gliders along.
    Wind { h: i32, push: (i32, i32) },
    /// Shut until a lever opens it; after `hold` ticks it falls shut again (0: never).
    Door { h: i32, hold: u32, open: bool, clock: u32 },
    /// Whoever walks past pulls it, and that sets off gizmo `target`.
    Lever { target: usize, pulled: bool },
    /// Quiet for `off` ticks, then deadly for `on`.
    Jet { h: i32, on: u32, off: u32, clock: u32 },
    /// Works gizmo `target` for as long as somebody stands on it: holds a door open, or keeps a ride running.
    Plate { target: usize, down: bool },
}

/// How many can wait in one cell without standing in each other.
pub const PER_CELL: usize = 2;
pub const SWING: u32 = 14;
pub const TOPPLE: u32 = 18;
/// How long before it blows a vent starts to hiss.
pub const HISS: u32 = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Gizmo {
    pub prop: Prop,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub from: (i32, i32),
    pub wait: u32,
    pub period: u32,
    /// Set off by a lever, so tapping it does nothing.
    pub wired: bool,
    pub kind: Kind,
}

impl Gizmo {
    pub fn new(prop: Prop, x: i32, y: i32, w: i32, kind: Kind) -> Gizmo {
        Gizmo { prop, x, y, w, from: (x, y), wait: 0, period: 1, wired: false, kind }
    }

    /// Whether a tap does anything right now.
    pub fn ready(&self) -> bool {
        !self.wired && self.idle()
    }

    fn idle(&self) -> bool {
        match &self.kind {
            Kind::Ride { going, .. } => !going,
            Kind::Hand { swing, .. } => *swing == 0,
            Kind::Ball { fate, .. } => *fate == Fate::Ready,
            Kind::Sluice { open, .. } => !open,
            Kind::Door { open, .. } => !open,
            Kind::Column { .. } | Kind::Wind { .. } | Kind::Lever { .. } | Kind::Jet { .. } | Kind::Plate { .. } => false,
        }
    }

    /// Whether a vent is blowing right now.
    pub fn blowing(&self) -> bool {
        matches!(self.kind, Kind::Jet { off, clock, .. } if clock >= off)
    }

    /// Driven or sailed, so it needs a clear way.
    pub fn vehicle(&self) -> bool {
        matches!(self.prop, Prop::Boat | Prop::Carriage | Prop::MineCart)
    }

    /// Whether somebody at (x, y) stands on its deck.
    pub fn aboard(&self, x: i32, y: i32) -> bool {
        y == self.y + 1 && (self.x..self.x + self.w).contains(&x)
    }

    /// Where it is drawn, given the fraction of time since the last tick.
    pub fn place(&self, alpha: f32) -> (f32, f32) {
        let p = (1.0 - (self.wait as f32 + 1.0 - alpha) / self.period.max(1) as f32).clamp(0.0, 1.0);
        let l = |a: i32, b: i32| a as f32 + (b - a) as f32 * p;
        (l(self.from.0, self.x), l(self.from.1, self.y))
    }

    fn step_to(&mut self, x: i32, y: i32, ticks: u32) {
        self.from = (self.x, self.y);
        (self.x, self.y) = (x, y);
        self.period = ticks;
        self.wait = ticks - 1;
    }

    /// The cells its solid parts fill.
    pub fn cells(&self) -> Vec<(i32, i32)> {
        let (x, y) = (self.x, self.y);
        match &self.kind {
            Kind::Ride { .. } => (0..self.w).map(|i| (x + i, y)).collect(),
            Kind::Hand { arms, len, at, swing: 0, .. } => (1..=*len).map(|k| (x + arms[*at].0 * k, y + arms[*at].1 * k)).collect(),
            Kind::Ball { .. } => vec![(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)],
            Kind::Column { h, fate: Fate::Ready, .. } => (0..*h).map(|k| (x, y + k)).collect(),
            Kind::Column { h, dir, fate: Fate::Done, .. } => (1..=*h).map(|k| (x + dir * k, y)).collect(),
            Kind::Sluice { h, open: false } | Kind::Door { h, open: false, .. } => (0..*h).map(|k| (x, y + k)).collect(),
            _ => vec![],
        }
    }
}

impl Sim {
    fn put(&mut self, cells: &[(i32, i32)], from: Cell, to: Cell) {
        for &(x, y) in cells {
            if x >= 0 && y >= 0 && x < self.w && y < self.h && self.get(x, y) == from {
                // No event: landmarks are drawn on their own.
                self.grid[(y * self.w + x) as usize] = to;
            }
        }
    }

    pub(crate) fn place_gizmos(&mut self) {
        for g in self.gizmos.clone() {
            self.put(&g.cells(), Cell::Air, Cell::Machine);
        }
    }

    pub fn tap(&mut self, i: usize) -> bool {
        let done = !self.finished && self.gizmos.get(i).is_some_and(|g| g.ready()) && self.set_off(i);
        if done {
            self.note(Input::Tap(i));
        }
        done
    }

    fn set_off(&mut self, i: usize) -> bool {
        let Some(mut g) = self.gizmos.get(i).cloned() else { return false };
        if !g.idle() {
            return false;
        }
        match &mut g.kind {
            Kind::Ride { stops, at, clock, going, .. } => {
                *at = (*at + 1) % stops.len();
                *clock = 0;
                *going = true;
            }
            Kind::Hand { .. } => self.swing(&mut g),
            Kind::Ball { fate, .. } => *fate = Fate::Going,
            Kind::Sluice { open, h } => {
                *open = true;
                let gate: Vec<_> = (0..*h).map(|k| (g.x, g.y + k)).collect();
                self.put(&gate, Cell::Machine, Cell::Air);
            }
            Kind::Door { h, hold, open, clock } => {
                *open = true;
                *clock = *hold;
                let gate: Vec<_> = (0..*h).map(|k| (g.x, g.y + k)).collect();
                self.put(&gate, Cell::Machine, Cell::Air);
            }
            _ => {}
        }
        self.gizmos[i] = g;
        self.events.push(Event::Tapped(i));
        true
    }

    fn swing(&mut self, g: &mut Gizmo) {
        self.put(&g.cells(), Cell::Machine, Cell::Air);
        if let Kind::Hand { arms, at, clock, swing, .. } = &mut g.kind {
            *at = (*at + 1) % arms.len();
            *clock = 0;
            *swing = SWING;
        }
    }

    pub(crate) fn run_works(&mut self) {
        for i in 0..self.gizmos.len() {
            let mut g = self.gizmos[i].clone();
            if g.wait > 0 {
                g.wait -= 1;
            } else {
                g.from = (g.x, g.y);
                match g.kind {
                    Kind::Ride { .. } => self.run_ride(i, &mut g),
                    Kind::Hand { .. } => self.run_hand(i, &mut g),
                    Kind::Ball { .. } => self.run_ball(&mut g),
                    Kind::Column { .. } => self.run_column(&mut g),
                    Kind::Door { .. } => self.run_door(i, &mut g),
                    Kind::Jet { on, off, ref mut clock, .. } => *clock = (*clock + 1) % (on + off).max(1),
                    _ => {}
                }
            }
            self.gizmos[i] = g;
        }
        for i in 0..self.gizmos.len() {
            self.run_lever(i);
            self.run_plate(i);
        }
        if self.tick.is_multiple_of(2) {
            self.run_snow();
            self.run_water();
        }
    }

    fn run_ride(&mut self, i: usize, g: &mut Gizmo) {
        let leaving = self.unloading(g);
        let powered = self.powered(i);
        let halted = self.halted(g);
        let empty = !self.walkers.iter().any(|w| w.active() && g.aboard(w.x, w.y));
        let vehicle = g.vehicle();
        let Kind::Ride { stops, dwell, speed, at, clock, going, .. } = &mut g.kind else { return };
        let (tx, ty) = stops[*at];
        if !*going {
            // A vehicle waits for its first passenger.
            if vehicle && *at == 0 && empty {
                *clock = 0;
                return;
            }
            if powered && dwell[*at] > 0 {
                *clock += 1;
                if *clock >= dwell[*at] && !leaving {
                    *at = (*at + 1) % stops.len();
                    *clock = 0;
                    *going = true;
                }
            }
            return;
        }
        // Everyone aboard finishes the step they are on before it leaves.
        *clock += 1;
        if *clock < WALK {
            return;
        }
        if (g.x, g.y) == (tx, ty) {
            *going = false;
            *clock = 0;
            self.events.push(Event::Arrived(i));
            return;
        }
        let (nx, ny) = (g.x + (tx - g.x).signum(), g.y + (ty - g.y).signum());
        if halted {
            // Nobody aboard can clear the way, so it comes back for more.
            if empty {
                *at = (*at + 1) % stops.len();
            }
            return;
        }
        let speed = (*speed).max(1);
        // Never comes down on somebody's head.
        if ny < g.y && self.walkers.iter().any(|w| w.active() && w.y == ny && (nx..nx + g.w).contains(&w.x)) {
            return;
        }
        let (dx, dy) = (nx - g.x, ny - g.y);
        // Something was built in the way of the deck or of whoever stands on it: turns around.
        if self.jammed(g, dx, dy) {
            if let Kind::Ride { stops, at, .. } = &mut g.kind {
                *at = (*at + 1) % stops.len();
            }
            return;
        }
        self.put(&g.cells(), Cell::Machine, Cell::Air);
        for j in 0..self.walkers.len() {
            let mut w = self.walkers[j].clone();
            if w.active() && w.state != State::Exiting && g.aboard(w.x, w.y) {
                if w.state == State::Falling {
                    self.land(&mut w);
                }
                w.from = (w.x, w.y);
                w.x += dx;
                w.y += dy;
                w.period = speed;
                // One more than the deck: walkers count down later in this same tick.
                w.wait = speed;
                w.riding = true;
                self.walkers[j] = w;
            }
        }
        g.step_to(nx, ny, speed);
        self.put(&g.cells(), Cell::Air, Cell::Machine);
    }

    /// Whether the deck, or somebody aboard, would be pushed into something solid.
    fn jammed(&self, g: &Gizmo, dx: i32, dy: i32) -> bool {
        let deck = g.cells();
        let hits = |x: i32, y: i32| self.solid(x + dx, y + dy) && !deck.contains(&(x + dx, y + dy));
        let aboard = |w: &&Walker| w.active() && w.state != State::Exiting && g.aboard(w.x, w.y);
        deck.iter().any(|c| hits(c.0, c.1)) || self.walkers.iter().filter(aboard).any(|w| hits(w.x, w.y))
    }

    /// Whether all plates that work this gizmo are pressed.
    fn powered(&self, i: usize) -> bool {
        !self.gizmos.iter().any(|g| matches!(g.kind, Kind::Plate { target, down: false } if target == i))
    }

    /// Whether something solid lies on a vehicle's way.
    pub fn halted(&self, g: &Gizmo) -> bool {
        let Kind::Ride { stops, at, going: true, .. } = &g.kind else { return false };
        let dir = (stops[*at].0 - g.x).signum();
        let x = if dir > 0 { g.x + g.w } else { g.x - 1 };
        g.vehicle() && dir != 0 && x < self.w && (g.y..=g.y + 1).any(|y| self.solid(x, y))
    }

    /// Whether a walker stays where it is: aboard a moving deck, at its edge, or waiting for it.
    pub(crate) fn must_wait(&self, w: &Walker) -> bool {
        let nx = w.x + w.dir;
        self.gizmos.iter().any(|g| {
            let Kind::Ride { gates, going, .. } = &g.kind else { return false };
            let on = |x: i32| g.aboard(x, w.y);
            if on(w.x) {
                return *going || (!on(nx) && !(self.solid(nx, w.y - 1) && !self.solid(nx, w.y)));
            }
            w.dir > 0 && gates.contains(&(w.x, w.y, 1)) && !(on(nx) && !*going)
        })
    }

    /// Whether somebody aboard can step off where the deck is now.
    fn unloading(&self, g: &Gizmo) -> bool {
        self.walkers.iter().any(|w| {
            let edge = if w.dir > 0 { g.x + g.w } else { g.x - 1 };
            w.state == State::Walking && g.aboard(w.x, w.y) && self.solid(edge, w.y - 1) && !self.solid(edge, w.y)
        })
    }

    /// Whether the crowd ahead keeps a walker where it is. Two fit in a cell, and those who
    /// waited set off one after another.
    pub(crate) fn held_up(&self, w: &Walker) -> bool {
        let nx = w.x + w.dir;
        let mut ahead = 0;
        for o in self.walkers.iter().filter(|o| o.id != w.id && o.state == State::Walking && o.dir == w.dir) {
            if o.lined && (o.x, o.y) == (w.x, w.y) && w.lined && o.side > w.side {
                return true;
            }
            if o.x != nx || (o.y - w.y).abs() > 1 {
                continue;
            }
            if w.lined && o.wait > 0 && o.from == (w.x, w.y) {
                return true;
            }
            // At a gate, whoever is still arriving takes up room as well.
            let gate = self.gizmos.iter().any(|g| matches!(&g.kind, Kind::Ride { gates, .. } if gates.contains(&(o.x, o.y, o.dir))));
            ahead += (o.lined || gate) as usize;
        }
        ahead >= PER_CELL
    }

    /// Finds a walker its place in the cell it just stepped into.
    pub(crate) fn line_up(&self, w: &mut Walker) {
        w.lined = self.gizmos.iter().any(|g| matches!(g.kind, Kind::Ride { .. }) && g.aboard(w.x, w.y)) || self.must_wait(w);
        self.pick_side(w);
    }

    /// Finds a free side in this cell. Returns whether there was one.
    pub(crate) fn pick_side(&self, w: &mut Walker) -> bool {
        let taken = |side: i32| {
            self.walkers.iter().filter(|o| o.id != w.id && o.lined && o.state == State::Walking && (o.x, o.y, o.dir, o.side) == (w.x, w.y, w.dir, side)).count()
        };
        w.side = if taken(1) <= taken(-1) { 1 } else { -1 };
        taken(w.side) == 0
    }

    pub(crate) fn no_entry(&self, w: &Walker) -> bool {
        self.gizmos.iter().any(|g| matches!(&g.kind, Kind::Ride { gates, .. } if w.dir < 0 && gates.contains(&(w.x, w.y, -1))))
    }

    fn run_hand(&mut self, i: usize, g: &mut Gizmo) {
        let Kind::Hand { every, at, clock, swing, .. } = &mut g.kind else { return };
        if *swing > 0 {
            *swing -= 1;
            if *swing == 0 {
                let cells = g.cells();
                // Never closes on somebody.
                if self.walkers.iter().any(|w| w.active() && cells.contains(&(w.x, w.y))) {
                    if let Kind::Hand { swing, .. } = &mut g.kind {
                        *swing = 1;
                    }
                    return;
                }
                self.put(&g.cells(), Cell::Air, Cell::Machine);
                self.events.push(Event::Arrived(i));
            }
            return;
        }
        *clock += 1;
        if *every > 0 && *clock >= if *at == 0 { *every } else { *every / 2 } {
            self.swing(g);
            self.events.push(Event::Tapped(i));
        }
    }

    fn run_door(&mut self, i: usize, g: &mut Gizmo) {
        let (x, y) = (g.x, g.y);
        let Kind::Door { h, hold, open, clock } = &mut g.kind else { return };
        if !*open || *hold == 0 {
            return;
        }
        *clock = clock.saturating_sub(1);
        // Never falls shut on somebody.
        let h = *h;
        if *clock == 0 && !self.walkers.iter().any(|w| w.active() && w.x == x && (y..y + h).contains(&w.y)) {
            *open = false;
            self.put(&g.cells(), Cell::Air, Cell::Machine);
            self.events.push(Event::Arrived(i));
        }
    }

    fn run_lever(&mut self, i: usize) {
        let g = &self.gizmos[i];
        let Kind::Lever { target, pulled } = g.kind else { return };
        // Swings back once its door has fallen shut.
        let shut = matches!(self.gizmos.get(target), Some(Gizmo { kind: Kind::Door { open: false, .. }, .. }));
        let mut now = pulled && !shut;
        if !now && self.walkers.iter().any(|w| w.active() && (w.x, w.y) == (g.x, g.y)) {
            now = true;
            self.set_off(target);
            self.events.push(Event::Tapped(i));
        }
        if let Kind::Lever { pulled, .. } = &mut self.gizmos[i].kind {
            *pulled = now;
        }
    }

    fn run_plate(&mut self, i: usize) {
        let (x, y) = (self.gizmos[i].x, self.gizmos[i].y);
        let Kind::Plate { target, down } = self.gizmos[i].kind else { return };
        let now = self.walkers.iter().any(|w| w.active() && (w.x, w.y) == (x, y));
        if now {
            if let Some(Gizmo { kind: Kind::Door { open, hold, clock, .. }, .. }) = self.gizmos.get_mut(target) {
                if *open {
                    *clock = *hold;
                } else {
                    self.set_off(target);
                }
            }
        }
        if now != down {
            self.events.push(if now { Event::Tapped(i) } else { Event::Arrived(i) });
            self.gizmos[i].kind = Kind::Plate { target, down: now };
        }
    }

    /// Where the first vent is in its beat.
    pub fn beat(&self) -> Option<u32> {
        self.gizmos.iter().filter(|g| g.prop == Prop::Vent).find_map(|g| if let Kind::Jet { clock, .. } = g.kind { Some(clock) } else { None })
    }

    /// Whether a vent is blowing through this cell.
    pub fn scalding(&self, x: i32, y: i32) -> bool {
        self.gizmos.iter().any(|g| {
            matches!(g.kind, Kind::Jet { h, .. } if g.blowing() && (g.x..g.x + g.w).contains(&x) && (g.y..g.y + h).contains(&y))
        })
    }

    fn run_ball(&mut self, g: &mut Gizmo) {
        let Kind::Ball { dir, fate } = &mut g.kind else { return };
        if *fate != Fate::Going {
            return;
        }
        let (x, y, dir) = (g.x, g.y, *dir);
        let below = [(x, y - 1), (x + 1, y - 1)];
        let (nx, ny) = if below.iter().all(|c| !self.solid(c.0, c.1)) {
            (x, y - 1)
        } else {
            let col = if dir > 0 { x + 2 } else { x - 1 };
            for c in [(col, y), (col, y + 1)] {
                match self.get(c.0, c.1) {
                    c if c.diggable() || !c.solid() => {}
                    _ => {
                        self.knock_columns(c.0, c.1, dir);
                        *fate = Fate::Done;
                        return;
                    }
                }
            }
            for c in [(col, y), (col, y + 1)] {
                if self.solid(c.0, c.1) {
                    self.set(c.0, c.1, Cell::Air);
                    self.events.push(Event::Smashed(c.0, c.1));
                }
            }
            (x + dir, y)
        };
        let old = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
        self.put(&old, Cell::Machine, Cell::Air);
        if ny < 0 {
            // Gone for good, far below.
            *fate = Fate::Done;
            g.step_to(nx, -30, 60);
            return;
        }
        // Wedged in a pit it fits, it becomes the way across.
        let wet = self.get(nx, ny) == Cell::Hazard || self.get(nx + 1, ny) == Cell::Hazard;
        if wet && self.solid(nx, ny - 1) && self.solid(nx + 1, ny - 1) {
            *fate = Fate::Done;
        }
        g.step_to(nx, ny, 3);
        let cells = g.cells();
        for c in &cells {
            if self.get(c.0, c.1) != Cell::Air && !self.solid(c.0, c.1) {
                self.set(c.0, c.1, Cell::Air);
            }
        }
        self.put(&cells, Cell::Air, Cell::Machine);
        self.crush(&cells);
    }

    fn crush(&mut self, cells: &[(i32, i32)]) {
        for i in 0..self.walkers.len() {
            let mut w = self.walkers[i].clone();
            if w.active() && w.state != State::Exiting && cells.contains(&(w.x, w.y)) {
                self.die(&mut w, Death::Splat);
                self.walkers[i] = w;
            }
        }
    }

    pub(crate) fn shake_columns(&mut self, x: i32, y: i32) {
        for i in 0..self.gizmos.len() {
            let g = &self.gizmos[i];
            if (g.x - x).abs() <= 3 && (g.y - y).abs() <= 2 {
                let away = if g.x >= x { 1 } else { -1 };
                self.topple(i, away);
            }
        }
    }

    fn knock_columns(&mut self, x: i32, y: i32, dir: i32) {
        for i in 0..self.gizmos.len() {
            if self.gizmos[i].cells().contains(&(x, y)) {
                self.topple(i, dir);
            }
        }
    }

    fn topple(&mut self, i: usize, away: i32) {
        let cells = self.gizmos[i].cells();
        if let Kind::Column { dir, fate, clock, .. } = &mut self.gizmos[i].kind {
            if *fate == Fate::Ready {
                *dir = away;
                *fate = Fate::Going;
                *clock = 0;
                self.put(&cells, Cell::Machine, Cell::Air);
            }
        }
    }

    fn run_column(&mut self, g: &mut Gizmo) {
        let (x, y) = (g.x, g.y);
        let unsupported = !self.solid(x, y - 1);
        let standing = g.cells();
        let Kind::Column { h, dir, fate, clock } = &mut g.kind else { return };
        match fate {
            Fate::Ready if unsupported => {
                *fate = Fate::Going;
                self.put(&standing, Cell::Machine, Cell::Air);
            }
            Fate::Going => {
                *clock += 1;
                if *clock >= TOPPLE {
                    *fate = Fate::Done;
                    self.events.push(Event::Toppled(x, y, x + *dir * *h));
                    let cells = g.cells();
                    self.crush(&cells);
                    self.put(&cells, Cell::Air, Cell::Machine);
                }
            }
            _ => {}
        }
    }

    /// Carries a glider along with the wind. Returns whether there was any.
    pub(crate) fn blown(&mut self, w: &mut Walker) -> bool {
        let push = self.gizmos.iter().find_map(|g| match g.kind {
            Kind::Wind { h, push } if (g.x..g.x + g.w).contains(&w.x) && (g.y..g.y + h).contains(&w.y) => Some(push),
            _ => None,
        });
        let Some((px, py)) = push else { return false };
        let (nx, ny) = (w.x + px, w.y + py);
        if self.solid(nx, ny) {
            return false;
        }
        (w.x, w.y) = (nx, ny);
        if px != 0 {
            w.dir = px.signum();
        }
        // The parachute opens at the second cell of a fall.
        w.fall = w.fall.max(1) + 1;
        wait(w, 5);
        true
    }

    // ---------- snow and water ----------

    fn run_snow(&mut self) {
        for y in 0..self.h {
            for i in 0..self.w {
                // Alternate sweeps, so heaps come out even.
                let x = if self.tick.is_multiple_of(4) { i } else { self.w - 1 - i };
                if self.get(x, y) != Cell::Snow {
                    continue;
                }
                let free = |s: &Sim, x: i32, y: i32| matches!(s.get(x, y), Cell::Air | Cell::Rope);
                let side = if (x + y) % 2 == 0 { 1 } else { -1 };
                let slide = |s: &Sim, d: i32| s.solid(x, y - 1) && free(s, x + d, y) && free(s, x + d, y - 1);
                // Loose snow also creeps towards an edge two cells away, so heaps end up shallow.
                let creep = |s: &Sim, d: i32| free(s, x + d, y) && free(s, x + 2 * d, y) && free(s, x + 2 * d, y - 1);
                let to = if free(self, x, y - 1) {
                    (x, y - 1)
                } else if let Some(d) = [side, -side].into_iter().find(|d| slide(self, *d)) {
                    (x + d, y - 1)
                } else if let Some(d) = [side, -side].into_iter().find(|d| creep(self, *d)) {
                    (x + d, y)
                } else {
                    continue;
                };
                self.set(x, y, Cell::Air);
                self.set(to.0, to.1, Cell::Snow);
            }
        }
    }

    fn run_water(&mut self) {
        let lava = self.level.lava();
        let mut moved = vec![false; self.grid.len()];
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) != Cell::Flood || moved[(y * self.w + x) as usize] {
                    continue;
                }
                for d in [-1, 1] {
                    if self.get(x + d, y) == Cell::Ink {
                        self.set(x + d, y, Cell::Air);
                    }
                }
                let to = match self.get(x, y - 1) {
                    Cell::Air | Cell::Rope | Cell::Ink | Cell::Hazard => (x, y - 1),
                    _ => match self.downhill(x, y) {
                        Some(d) => (x + d, y),
                        None => {
                            // Puddles dry up; a full pool stays.
                            let open = |s: &Sim, d: i32| !s.solid(x + d, y) && s.get(x + d, y) != Cell::Flood;
                            if self.tick.is_multiple_of(40) && self.get(x, y + 1) != Cell::Flood && (open(self, 1) || open(self, -1)) {
                                self.set(x, y, Cell::Air);
                            }
                            continue;
                        }
                    },
                };
                self.set(x, y, Cell::Air);
                if to.1 < 0 {
                    continue;
                }
                if self.get(to.0, to.1) == Cell::Hazard {
                    // Water joins water, and turns lava to rock.
                    if lava {
                        self.set(to.0, to.1, Cell::Crust);
                        self.events.push(Event::Quenched(to.0, to.1));
                    }
                    continue;
                }
                self.set(to.0, to.1, Cell::Flood);
                moved[(to.1 * self.w + to.0) as usize] = true;
            }
        }
    }

    /// The way towards the nearest place where water at (x, y) could sink further.
    fn downhill(&self, x: i32, y: i32) -> Option<i32> {
        let reach = |d: i32| {
            for k in 1..24 {
                let c = self.get(x + d * k, y);
                if c == Cell::Hazard {
                    return Some(k);
                }
                if c.solid() || (k == 1 && c == Cell::Flood) {
                    return None;
                }
                if !self.solid(x + d * k, y - 1) && self.get(x + d * k, y - 1) != Cell::Flood {
                    return Some(k);
                }
            }
            None
        };
        match (reach(-1), reach(1)) {
            (Some(a), Some(b)) => Some(if a < b { -1 } else { 1 }),
            (Some(_), None) => Some(-1),
            (None, Some(_)) => Some(1),
            _ => None,
        }
    }
}

// ---------- solutions ----------

/// One move of a solution, as it was played.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub tick: u32,
    pub at: (f32, f32),
    /// The way the plumling faced.
    pub dir: i32,
    pub todo: Todo,
    /// Where the first vent was in its beat.
    pub beat: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Todo {
    Give(Skill),
    Draw(Vec<(f32, f32)>),
    Tap,
    Rate(i32),
}

#[derive(Clone, Debug)]
pub enum When {
    /// This many ticks after the previous cue.
    After(u32),
    /// Someone stands here.
    At(i32, i32),
    /// The game has run for this many ticks.
    Tick(u32),
    /// A landmark waits at its first stop with at least this many aboard.
    Aboard(usize, usize),
}

#[derive(Clone, Debug)]
pub enum Act {
    Draw(Vec<(f32, f32)>),
    Tap(usize),
    /// Sets the release rate.
    Rate(i32),
}

/// A stroke or a tap in a level's solution. Cues follow one another.
#[derive(Clone, Debug)]
pub struct Cue {
    pub when: When,
    pub act: Act,
}

#[derive(Clone, Default)]
pub(crate) struct CuePlayer {
    next: usize,
    since: u32,
}

/// Where a finger goes to set off a landmark.
fn grip(g: &Gizmo) -> (f32, f32) {
    (g.x as f32 + g.w as f32 * 0.5, g.y as f32 + 1.0)
}

impl CuePlayer {
    pub fn update(&mut self, sim: &mut Sim, log: &mut Vec<Mark>) {
        let level = sim.level.clone();
        let Some(cue) = level.cues.get(self.next) else { return };
        let due = match cue.when {
            When::After(n) => sim.tick >= self.since + n,
            When::Tick(t) => sim.tick >= t,
            When::At(x, y) => sim.walkers.iter().any(|w| w.active() && (w.x, w.y) == (x, y)),
            When::Aboard(i, n) => sim.gizmos.get(i).is_some_and(|g| {
                let home = matches!(g.kind, Kind::Ride { at: 0, going: false, .. });
                home && sim.walkers.iter().filter(|w| w.active() && g.aboard(w.x, w.y)).count() >= n
            }),
        };
        if !due {
            return;
        }
        let ok = match &cue.act {
            Act::Draw(p) => sim.draw(p).is_ok(),
            Act::Tap(i) => sim.tap(*i),
            Act::Rate(r) => {
                sim.set_rate(*r);
                true
            }
        };
        if ok {
            let (at, todo) = match &cue.act {
                Act::Draw(p) => (p[0], Todo::Draw(p.clone())),
                Act::Tap(i) => (grip(&sim.gizmos[*i]), Todo::Tap),
                Act::Rate(r) => ((level.entrance.0 as f32 + 0.5, level.entrance.1 as f32), Todo::Rate(*r)),
            };
            log.push(Mark { tick: sim.tick, at, dir: 1, todo, beat: sim.beat() });
            self.next += 1;
            self.since = sim.tick;
        }
    }
}
