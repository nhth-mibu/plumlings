//! What the crew sounds like at work: heaving, running out of planks, catching their breath, losing heart.
//!
//! Tools and blasts make their own noise where they strike (see fx.rs); this listens to the people.

use crate::audio::{PlayAt, Sfx};
use crate::figure::WalkerVis;
use crate::game::{Game, Play};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use plumlings_core::{State, Walker, BUILD_STEPS, BURST_TICKS, MAX_SAFE_FALL};

pub struct EffortPlugin;

impl Plugin for EffortPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, listen.after(Play));
    }
}

/// What was last heard of a walker.
struct Heard {
    state: State,
    cell: (i32, i32),
    /// Cells covered in the current job.
    cells: u32,
    count: u32,
    fall: i32,
    panic: bool,
    sad: bool,
    /// When a standing complaint or warning may come again.
    again: f32,
}

impl Heard {
    fn new(w: &Walker, now: f32) -> Self {
        Heard { state: w.state, cell: (w.x, w.y), cells: 0, count: w.count, fall: w.fall, panic: panics(w), sad: false, again: now + 4.0 }
    }
}

fn builds(s: State) -> bool {
    matches!(s, State::Stairs | State::Bridge)
}

fn works(s: State) -> bool {
    builds(s) || matches!(s, State::Tunnel | State::Drill)
}

fn panics(w: &Walker) -> bool {
    w.burst.is_some_and(|left| left < BURST_TICKS / 2)
}

fn listen(
    game: Res<Game>,
    time: Res<Time>,
    figures: Query<&WalkerVis>,
    mut out: EventWriter<PlayAt>,
    mut heard: Local<HashMap<u32, Heard>>,
    mut clock: Local<f32>,
    mut last: Local<(usize, usize, bool, u32)>,
) {
    // A new level, a rewind or a cut in a comic: start listening afresh, without a word about what is already going on.
    let now = (game.world, game.index, game.demo, game.sim.tick);
    if (now.0, now.1, now.2) != (last.0, last.1, last.2) || now.3 < last.3 || now.3 > last.3 + 14 {
        heard.clear();
    }
    *last = now;
    if !game.ticking {
        return;
    }
    *clock += time.delta_secs();
    let sad: HashSet<u32> = figures.iter().filter(|v| v.sad).map(|v| v.id).collect();
    for w in &game.sim.walkers {
        if !w.active() {
            heard.remove(&w.id);
            continue;
        }
        let h = heard.entry(w.id).or_insert_with(|| Heard::new(w, *clock));
        let mut say = |s: Sfx, loud: f32| {
            out.write(PlayAt(s, Vec3::new(w.x as f32 + 0.5, w.y as f32 + 1.0, 0.2), loud));
        };
        let fresh = w.state != h.state;
        if fresh {
            if works(h.state) && w.state == State::Walking {
                say(Sfx::Phew, 1.0);
            }
            if works(h.state) && w.state == State::Dodge {
                say(Sfx::Yelp, 0.7);
            }
            if w.state == State::Blocking {
                say(Sfx::Halt, 1.0);
                h.again = *clock + 8.0;
            }
            h.cells = 0;
        }
        if (w.x, w.y) != h.cell {
            h.cells += 1;
            if w.state == State::Rope {
                say(Sfx::Creak, 1.0);
            }
            // Every third cell takes an audible effort; the first one always does.
            if (works(w.state) || w.state == State::Climbing) && h.cells % 3 == 1 {
                say(Sfx::Heave, 1.0);
            }
        }
        if builds(w.state) && w.count == BUILD_STEPS && h.count < BUILD_STEPS {
            say(Sfx::Empty, 1.0);
        }
        if w.state == State::Falling && !w.glider && w.fall > MAX_SAFE_FALL && h.fall <= MAX_SAFE_FALL {
            say(Sfx::Yelp, 1.0);
        }
        let panic = panics(w);
        if panic && !h.panic {
            say(Sfx::Yelp, 0.8);
        }
        // Whoever holds the line repeats the warning, more quietly.
        if w.state == State::Blocking && *clock > h.again {
            say(Sfx::Halt, 0.4);
            h.again = *clock + 8.0;
        }
        // Tired of getting nowhere. Each sighs in their own time, so a crowd does not sigh as one.
        let tired = w.state == State::Walking && sad.contains(&w.id);
        if tired && (!h.sad || *clock > h.again) {
            say(Sfx::Tired, 1.0);
            h.again = *clock + 5.0 + (w.id as f32 * 0.618).fract() * 4.0;
        }
        *h = Heard { state: w.state, cell: (w.x, w.y), cells: h.cells, count: w.count, fall: w.fall, panic, sad: tired, again: h.again };
    }
}
