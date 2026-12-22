//! Prints a level as text while its solution plays: cargo run -p zemmings_core --example watch -- 1 11 40
use zemmings_core::*;

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).filter_map(|v| v.parse().ok()).collect();
    let (w, i, every) = (a[0] - 1, a[1] - 1, a.get(2).copied().unwrap_or(60) as u32);
    let lv = &all_levels()[w][i];
    let mut sim = Sim::new(lv);
    let mut player = SolutionPlayer::new(lv);
    while !sim.finished {
        if sim.tick.is_multiple_of(every) {
            println!("t={} out={} saved={} dead={} ink={}", sim.tick, sim.out(), sim.saved, sim.dead, sim.ink);
            for y in (0..sim.h).rev() {
                let row: String = (0..sim.w)
                    .map(|x| {
                        if sim.walkers.iter().any(|w| w.active() && (w.x, w.y) == (x, y)) {
                            return 'i';
                        }
                        if (x, y) == lv.exit {
                            return 'E';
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
                        }
                    })
                    .collect();
                println!("{row}");
            }
        }
        player.update(&mut sim);
        sim.step();
        for e in sim.events.drain(..) {
            if let Event::Died { x, y, kind, .. } = e {
                println!("died {kind:?} at {x},{y}");
            }
        }
    }
    println!("saved {}/{} (need {}) in {}s", sim.saved, lv.count, lv.need, sim.tick / 20);
}
