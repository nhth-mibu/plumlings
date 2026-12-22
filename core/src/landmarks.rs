//! One level for each city, built around the thing the city is known for.

use crate::levels::{Level, Step, Who, CLASSIC};
use crate::sim::{Cell, Skill, State};
use crate::works::{Act, Cue, Fate, Gizmo, Kind, Prop, When};
use Cell::*;

struct Draft {
    lv: Level,
}

fn draft(world: usize, city: usize, name: &str, hint: &str, h: i32, ground: &[(i32, i32)]) -> Draft {
    let w = ground.iter().map(|g| g.0).sum();
    let mut lv = Level {
        name: name.into(),
        hint: hint.into(),
        world,
        index: CLASSIC + city,
        w,
        h,
        grid: vec![Air; (w * h) as usize],
        entrance: (0, 0),
        exit: (0, 0),
        count: 12,
        need: 8,
        rate: 50,
        time_s: 300,
        skills: [0; 8],
        solution: vec![],
        ink: 0,
        gizmos: vec![],
        cues: vec![],
    };
    let mut x = 0;
    for &(n, top) in ground {
        for xx in x..x + n {
            for y in 0..top {
                lv.grid[(y * w + xx) as usize] = Earth;
            }
        }
        x += n;
    }
    Draft { lv }
}

impl Draft {
    fn ends(mut self, entrance: (i32, i32), exit: (i32, i32)) -> Self {
        self.lv.entrance = (entrance.0, entrance.1 + 4);
        self.lv.exit = exit;
        self
    }
    fn crowd(mut self, count: u32, need: u32, rate: u32) -> Self {
        (self.lv.count, self.lv.need, self.lv.rate) = (count, need, rate);
        self
    }
    fn ink(mut self, n: u32) -> Self {
        self.lv.ink = n;
        self
    }
    fn skill(mut self, s: Skill, n: u32) -> Self {
        self.lv.skills[s.index()] = n;
        self
    }
    fn fill(mut self, x: i32, y: i32, w: i32, h: i32, c: Cell) -> Self {
        for yy in y..y + h {
            for xx in x..x + w {
                self.lv.grid[(yy * self.lv.w + xx) as usize] = c;
            }
        }
        self
    }
    fn gizmo(mut self, prop: Prop, x: i32, y: i32, w: i32, kind: Kind) -> Self {
        self.lv.gizmos.push(Gizmo::new(prop, x, y, w, kind));
        self
    }
    fn ride(self, prop: Prop, w: i32, stops: [(i32, i32); 2], dwell: [u32; 2], speed: u32, gate: (i32, i32)) -> Self {
        let (x, y) = stops[0];
        self.gizmo(
            prop,
            x,
            y,
            w,
            Kind::Ride { stops: stops.to_vec(), dwell: dwell.to_vec(), speed, gates: vec![(gate.0, gate.1, 1), (stops[1].0 + w, stops[1].1 + 1, -1)], at: 0, clock: 0, going: false },
        )
    }
    fn hand(self, prop: Prop, x: i32, y: i32, len: i32, every: u32, arms: &[(i32, i32)]) -> Self {
        self.gizmo(prop, x, y, 1, Kind::Hand { arms: arms.to_vec(), len, every, at: 0, clock: 0, swing: 0 })
    }
    fn cue(mut self, when: When, act: Act) -> Self {
        self.lv.cues.push(Cue { when, act });
        self
    }
    /// Sends the ride off each time this many are aboard.
    fn loads(self, n: &[usize]) -> Self {
        n.iter().fold(self, |d, n| d.cue(When::Aboard(0, *n), Act::Tap(0)))
    }
    fn line(self, when: When, a: (f32, f32), b: (f32, f32)) -> Self {
        self.cue(when, Act::Draw(vec![a, b]))
    }
    fn step(mut self, s: Step) -> Self {
        self.lv.solution.push(s);
        self
    }
    fn everyone(self, skill: Skill) -> Self {
        let n = self.lv.count;
        self.step(Step { skill, at: None, need_state: None, who: Who::FirstSpawns(n), seq: false, delay: 0 })
    }
    /// Someone blocks here, then bursts.
    fn pop(self, x: i32, y: i32) -> Self {
        let first = self.lv.solution.len();
        let mut block = Step::at(Skill::Block, x, y);
        block.seq = false;
        self.step(block).step(Step {
            skill: Skill::Burst,
            at: None,
            need_state: Some(State::Blocking),
            who: Who::Same(first),
            seq: true,
            delay: 4,
        })
    }
}

pub(crate) fn levels(world: usize) -> Vec<Level> {
    let drafts = match world {
        0 => [paris(), london(), rome()],
        1 => [copenhagen(), tokyo(), seoul()],
        _ => [istanbul(), shanghai(), hanoi()],
    };
    drafts.into_iter().map(|d| d.lv).collect()
}

fn paris() -> Draft {
    draft(0, 0, "Iron Lady", "Draw a line over the Seine with your pen. Then tap the lift when it is full.", 22, &[(14, 4), (6, 0), (8, 4), (3, 3), (14, 14)])
        .fill(14, 0, 6, 2, Hazard)
        .ends((4, 4), (40, 14))
        .crowd(12, 9, 60)
        .ink(10)
        .ride(Prop::Lift, 3, [(28, 3), (28, 13)], [0, 50], 5, (27, 4))
        .line(When::After(10), (14.2, 3.5), (19.8, 3.5))
        .loads(&[6, 5, 1])
}

fn london() -> Draft {
    draft(0, 1, "Big Ben's Hands", "Tap the hands of the clock. Level hands make a bridge.", 20, &[(14, 6), (6, 0), (2, 6), (6, 0), (14, 6)])
        .fill(14, 0, 6, 2, Hazard)
        .fill(22, 0, 6, 2, Hazard)
        .fill(20, 0, 2, 6, Steel)
        .ends((4, 6), (37, 6))
        .crowd(14, 11, 50)
        .ink(3)
        .hand(Prop::ClockHand, 20, 5, 6, 0, &[(0, 1), (-1, 1), (-1, 0), (-1, -1)])
        .hand(Prop::ClockHand, 21, 5, 6, 0, &[(1, 1), (1, 0), (1, -1), (0, -1)])
        .cue(When::After(5), Act::Tap(0))
        .cue(When::After(20), Act::Tap(0))
        .cue(When::After(5), Act::Tap(1))
}

fn rome() -> Draft {
    draft(0, 2, "The Emperor's Column", "A blast at its foot topples the column. Which way should it fall?", 20, &[(18, 5), (7, 0), (9, 5), (12, 8)])
        .fill(18, 0, 7, 2, Hazard)
        .fill(11, 4, 7, 1, Steel)
        .ends((4, 5), (41, 8))
        .crowd(14, 10, 45)
        .skill(Skill::Block, 2)
        .skill(Skill::Burst, 1)
        .ink(5)
        .gizmo(Prop::Column, 17, 5, 1, Kind::Column { h: 9, dir: 1, fate: Fate::Ready, clock: 0 })
        .pop(16, 5)
        .line(When::At(27, 5), (31.2, 5.5), (33.8, 7.5))
}

fn copenhagen() -> Draft {
    draft(1, 0, "The Opening Bridge", "The harbour bridge opens for every ship. Send them over fast, and draw a rope up the quay.", 20, &[(16, 5), (7, 0), (9, 5), (13, 10)])
        .fill(16, 0, 7, 2, Hazard)
        .ends((4, 5), (40, 10))
        .crowd(14, 11, 50)
        .skill(Skill::Block, 1)
        .ink(7)
        .hand(Prop::Bascule, 15, 4, 7, 290, &[(1, 0), (0, 1)])
        .cue(When::After(1), Act::Rate(99))
        .line(When::After(5), (31.5, 10.4), (31.5, 5.4))
}

fn tokyo() -> Draft {
    draft(1, 1, "Bullet Train, Falling Snow", "Ride the train. Then set off an avalanche to fill the crevasse.", 20, &[(12, 5), (23, 0), (11, 5), (3, 1), (14, 5)])
        .fill(12, 0, 23, 2, Hazard)
        // Snow on an icy shelf, between two steel posts.
        .fill(41, 7, 7, 1, Earth)
        .fill(41, 8, 1, 6, Steel)
        .fill(47, 8, 1, 6, Steel)
        .fill(42, 8, 5, 3, Snow)
        .ends((3, 5), (57, 5))
        .crowd(14, 9, 60)
        .skill(Skill::Block, 2)
        .skill(Skill::Burst, 1)
        .ink(2)
        .ride(Prop::Train, 5, [(12, 4), (30, 4)], [70, 40], 2, (11, 5))
        .pop(44, 5)
}

fn seoul() -> Draft {
    draft(1, 2, "Cable Car to Namsan", "Tap the cable car. On the far side, hang a rope to get down.", 26, &[(13, 5), (16, 0), (10, 17), (15, 7)])
        .fill(13, 0, 16, 2, Hazard)
        .ends((3, 5), (48, 7))
        .crowd(14, 10, 60)
        .ink(12)
        .ride(Prop::Gondola, 4, [(13, 4), (25, 16)], [0, 50], 4, (12, 5))
        .line(When::After(5), (39.5, 17.5), (39.5, 7.5))
        .loads(&[8, 5, 1])
}

fn istanbul() -> Draft {
    draft(2, 0, "Hezarfen's Flight", "The wind over the Bosphorus carries anyone who can glide.", 28, &[(9, 14), (31, 0), (14, 8)])
        .fill(9, 0, 31, 2, Hazard)
        // A minaret stands in the way; the warm air in front of it rises.
        .fill(22, 0, 2, 19, Steel)
        .ends((3, 14), (49, 8))
        .crowd(14, 11, 50)
        .skill(Skill::Glide, 12)
        .ink(2)
        .gizmo(Prop::Wind, 9, 9, 10, Kind::Wind { h: 8, push: (1, 0) })
        .gizmo(Prop::Wind, 19, 5, 3, Kind::Wind { h: 16, push: (0, 1) })
        .gizmo(Prop::Wind, 19, 21, 22, Kind::Wind { h: 4, push: (1, 0) })
        .everyone(Skill::Glide)
}

fn shanghai() -> Draft {
    draft(2, 1, "The Runaway Pearl", "Tap the pearl. It rolls through walls, and over anyone in its way.", 20, &[(6, 10), (34, 5), (2, 3), (14, 5)])
        .fill(40, 3, 2, 2, Hazard)
        .fill(24, 5, 2, 15, Earth)
        .fill(32, 5, 2, 15, Earth)
        .ends((12, 5), (51, 5))
        .crowd(16, 12, 55)
        .skill(Skill::Climb, 1)
        .ink(1)
        .gizmo(Prop::Pearl, 2, 10, 2, Kind::Ball { dir: 1, fate: Fate::Ready })
        .cue(When::After(1), Act::Tap(0))
}

fn hanoi() -> Draft {
    draft(2, 2, "The Turtle of Sword Lake", "Water turns lava to rock. The old turtle knows the rest of the way.", 22, &[(12, 6), (6, 6), (9, 6), (12, 3), (13, 6)])
        .fill(12, 4, 6, 2, Hazard)
        .fill(27, 3, 12, 2, Flood)
        // The reservoir.
        .fill(4, 14, 8, 1, Steel)
        .fill(4, 14, 1, 5, Steel)
        .fill(5, 15, 6, 3, Flood)
        .ends((3, 6), (48, 6))
        .crowd(14, 10, 55)
        .skill(Skill::Block, 1)
        .ink(4)
        .gizmo(Prop::Sluice, 11, 15, 1, Kind::Sluice { h: 4, open: false })
        .ride(Prop::Turtle, 4, [(27, 5), (35, 5)], [70, 40], 5, (26, 6))
        .cue(When::After(1), Act::Tap(0))
}
