//! Prints a level as text while its solution plays: cargo run -p plumlings_core --example watch -- 1 11 40
//! World 4 holds the city events.
use plumlings_core::*;

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).filter_map(|v| v.parse().ok()).collect();
    let game = whole_game();
    let level = |w: usize, i: usize| game.get(w.checked_sub(1)?)?.get(i.checked_sub(1)?);
    let Some(lv) = a.first().zip(a.get(1)).and_then(|(w, i)| level(*w, *i)) else {
        eprintln!("usage: watch WORLD LEVEL [TICKS BETWEEN PICTURES], for example 1 11 40");
        std::process::exit(2);
    };
    let every = a.get(2).copied().unwrap_or(60).max(1) as u32;
    let mut sim = Sim::new(lv);
    let mut player = SolutionPlayer::new(lv);
    while !sim.finished {
        if sim.tick.is_multiple_of(every) {
            let vents: Vec<_> = sim.gizmos.iter().filter(|g| matches!(g.kind, Kind::Jet { .. })).map(|g| if g.blowing() { "on" } else { "off" }).collect();
            println!("t={} out={} saved={} dead={} ink={} vents={vents:?}", sim.tick, sim.out(), sim.saved, sim.dead, sim.ink);
            for y in (0..sim.h).rev() {
                let row: String = (0..sim.w)
                    .map(|x| {
                        if sim.walkers.iter().any(|w| w.active() && (w.x, w.y) == (x, y)) {
                            return 'i';
                        }
                        if (x, y) == lv.exit {
                            return 'E';
                        }
                        if sim.scalding(x, y) {
                            return '!';
                        }
                        if let Some(g) = sim.gizmos.iter().find(|g| (g.y == y) && (g.x..g.x + g.w).contains(&x)) {
                            match g.kind {
                                Kind::Lever { .. } => return 'L',
                                Kind::Jet { .. } => return 'v',
                                Kind::Plate { .. } => return 'P',
                                _ => {}
                            }
                        }
                        match sim.get(x, y) {
                            Cell::Air => '.',
                            Cell::Earth => '#',
                            Cell::Steel => 'S',
                            Cell::Brick => '=',
                            Cell::Hazard => '~',
                            Cell::Ink => 'k',
                            Cell::Rope => '|',
                            Cell::Snow => '*',
                            Cell::Flood => 'w',
                            Cell::Crust => 'c',
                            Cell::Machine => 'M',
                            Cell::Rock => 'R',
                        }
                    })
                    .collect();
                println!("{row}");
            }
        }
        let n = player.log.len();
        player.update(&mut sim);
        for m in &player.log[n..] {
            println!("  t={} {:?} at {:?} facing {}", m.tick, m.todo, m.at, m.dir);
        }
        sim.step();
        for e in sim.events.drain(..) {
            match e {
                Event::Died { id, x, y, kind } => println!("  t={} {id} died {kind:?} at {x},{y}", sim.tick),
                Event::Saved(id) => println!("  t={} {id} home", sim.tick),
                Event::Tapped(i) => println!("  t={} {:?} {i}", sim.tick, sim.gizmos[i].prop),
                _ => {}
            }
        }
    }
    println!("saved {}/{} (need {}) in {}s", sim.saved, lv.count, lv.need, sim.tick / 20);
}
