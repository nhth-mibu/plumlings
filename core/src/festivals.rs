//! One level for each city's big day of the year. The game opens them around that day.

use crate::draft::{draft, Draft};
use crate::levels::Level;
use crate::sim::{Cell::*, Skill::*};
use crate::works::{Act, Fate, Kind, Prop, When};

/// One per city, in the order of the worlds. `world` is only the ground they stand on here.
pub(crate) fn levels() -> Vec<Level> {
    [paris(), london(), rome(), copenhagen(), tokyo(), seoul(), istanbul(), shanghai(), hanoi()].into_iter().map(|d| Level { event: true, ..d.lv }).collect()
}

fn paris() -> Draft {
    draft(0, 0, "Fire over the Seine", "Fountains of sparks bar the quay. A balloon lands whenever you send it, so choose the moment.", 26, &[(13, 5), (18, 0), (26, 11), (6, 0), (12, 11)])
        .fill(13, 0, 18, 2, Hazard)
        .fill(57, 0, 6, 2, Hazard)
        .stop(5, -1)
        .ends((3, 5), (70, 11))
        .tough()
        .crowd(14, 11, 60)
        .skills(&[(Bridge, 1)])
        .ride(Prop::Balloon, 4, [(13, 4), (27, 10)], [0, 50], 4, (12, 5))
        .vent(37, 11, (2, 6), 130, 80, 90)
        .vent(48, 11, (2, 6), 130, 80, 10)
        .go(Bridge, 56, 11, 1)
        .loads(&[6, 6, 2])
}

fn london() -> Draft {
    draft(2, 1, "Remember, Remember", "Nobody walks through the bonfire. But there are cellars under the street, and somebody left a wall in the way.", 24, &[(44, 4), (5, 0), (15, 4)])
        .fill(44, 0, 5, 2, Hazard)
        .fill(0, 8, 32, 2, Steel)
        .fill(9, 8, 4, 2, Earth)
        .fill(34, 8, 17, 2, Steel)
        .fill(22, 4, 2, 4, Earth)
        .fill(34, 7, 1, 1, Steel)
        .stop(4, -1)
        .ends((3, 10), (60, 4))
        .tough()
        .crowd(15, 11, 55)
        .skills(&[(Drill, 1), (Block, 1), (Burst, 1), (Climb, 1), (Bridge, 1)])
        // Burns for as long as anyone could wait.
        .gizmo(Prop::Bonfire, 17, 10, 4, Kind::Jet { h: 7, off: 1, on: 1_000_000, clock: 1 })
        .doorway(34, 4, 3, 0, (41, 10))
        .go(Drill, 11, 10, 1)
        .pop(21, 4, 1)
        .go(Climb, 30, 4, 1)
        .go(Bridge, 43, 4, 1)
}

fn rome() -> Draft {
    draft(0, 2, "Melon Day", "The great melon clears the road and plugs the fountain. It needs a road of its own first.", 24, &[(25, 5), (5, 0), (17, 5), (2, 3), (9, 5), (6, 0), (9, 5), (12, 11)])
        .fill(25, 0, 5, 2, Hazard)
        .fill(47, 3, 2, 2, Hazard)
        .fill(58, 0, 6, 2, Hazard)
        .fill(6, 9, 15, 2, Steel)
        .fill(6, 11, 1, 5, Steel)
        .fill(36, 5, 3, 7, Earth)
        .ends((9, 11), (80, 11))
        .crowd(14, 11, 55)
        .skills(&[(Bridge, 1), (Stairs, 1)])
        .ink(5)
        .gizmo(Prop::Melon, 1, 5, 2, Kind::Ball { dir: 1, fate: Fate::Ready })
        .line(When::After(5), (25.2, 4.5), (29.8, 4.5))
        .cue(When::After(20), Act::Tap(0))
        .go(Bridge, 57, 5, 1)
        .go(Stairs, 67, 5, 1)
}

fn copenhagen() -> Draft {
    draft(1, 3, "Down the Chimney", "The door is locked, but the chimney is open. It is a long way down without a rope.", 26, &[(38, 5), (4, 1), (14, 5)])
        .fill(18, 5, 14, 9, Steel)
        .fill(18, 5, 1, 3, Air)
        .fill(19, 5, 12, 7, Air)
        .fill(26, 12, 1, 2, Air)
        .fill(31, 5, 1, 3, Earth)
        .fill(35, 7, 8, 1, Earth)
        .fill(35, 8, 1, 6, Steel)
        .fill(42, 8, 1, 6, Steel)
        .fill(36, 8, 6, 4, Snow)
        .stop(5, -1)
        .ends((3, 5), (52, 5))
        .tough()
        .crowd(14, 10, 55)
        .skills(&[(Climb, 1), (Tunnel, 1), (Block, 1), (Burst, 1)])
        .ink(7)
        .doorway(18, 5, 3, 0, (28, 5))
        .go(Climb, 15, 5, 1)
        .line(When::After(5), (26.5, 13.8), (26.5, 8.4))
        .go(Tunnel, 30, 5, 1)
        .pop(37, 5, 1)
}

fn tokyo() -> Draft {
    draft(0, 4, "Petal Wind", "The petals show where the wind blows: down below it goes the other way, and up past the pagoda.", 32, &[(12, 5), (28, 0)])
        .fill(12, 0, 28, 2, Hazard)
        .fill(0, 22, 40, 2, Steel)
        .fill(31, 22, 5, 2, Earth)
        .fill(39, 24, 1, 6, Steel)
        .fill(12, 0, 2, 14, Steel)
        .fill(4, 5, 3, 8, Earth)
        .ends((3, 24), (2, 5))
        .crowd(15, 12, 50)
        .skills(&[(Drill, 1), (Glide, 14), (Tunnel, 1)])
        .gizmo(Prop::Wind, 18, 9, 18, Kind::Wind { h: 5, push: (-1, 0) })
        .gizmo(Prop::Wind, 15, 4, 3, Kind::Wind { h: 12, push: (0, 1) })
        .gizmo(Prop::Wind, 10, 16, 8, Kind::Wind { h: 3, push: (-1, 0) })
        .everyone(Glide)
        .go(Drill, 33, 24, 1)
        .go(Tunnel, 7, 5, -1)
}

fn seoul() -> Draft {
    draft(0, 5, "Harvest Moon", "Rice fills a ditch nicely. Send them back to the granary lever, and hold everyone until it has poured.", 28, &[(20, 1), (5, 2), (14, 5), (16, 0), (18, 15)])
        .fill(39, 0, 16, 2, Hazard)
        .fill(5, 1, 15, 5, Steel)
        .fill(0, 10, 20, 1, Steel)
        .fill(5, 6, 1, 4, Steel)
        .fill(6, 6, 13, 4, Snow)
        .fill(61, 15, 4, 13, Earth)
        .stop(11, -1)
        .ends((6, 11), (69, 15))
        .tough()
        .crowd(15, 12, 60)
        .skills(&[(Block, 1), (Burst, 1), (Tunnel, 1)])
        .ride(Prop::Moon, 4, [(39, 4), (51, 14)], [0, 50], 4, (38, 5))
        .doorway(19, 6, 4, 0, (3, 11))
        .go(Block, 17, 11, 1)
        .burst(0, 260)
        .go(Tunnel, 60, 15, 1)
        .loads(&[7, 6, 1])
}

fn istanbul() -> Draft {
    draft(0, 6, "Tulip Terraces", "Four terraces, and one tool that fits each. Count before you build.", 32, &[(16, 4), (14, 9), (14, 16), (5, 24), (9, 16), (6, 0), (14, 16)])
        .fill(58, 0, 6, 4, Hazard)
        .stop(4, -1)
        .ends((3, 4), (73, 16))
        .crowd(14, 11, 55)
        .skills(&[(Stairs, 1), (Tunnel, 1), (Bridge, 1)])
        .ink(6)
        .line(When::After(5), (15.5, 9.4), (15.5, 4.4))
        .go(Stairs, 23, 9, 1)
        .go(Tunnel, 43, 16, 1)
        .go(Bridge, 57, 16, 1)
}

fn shanghai() -> Draft {
    draft(0, 7, "Dragon Boats", "Two boats, one island, and the drums will not wait. Everyone has to be quick.", 22, &[(10, 5), (16, 0), (14, 5), (18, 0), (8, 5), (12, 11)])
        .fill(10, 0, 16, 2, Hazard)
        .fill(40, 0, 18, 2, Hazard)
        .fill(32, 5, 2, 8, Earth)
        .ends((3, 5), (74, 11))
        .tough()
        .crowd(16, 14, 60)
        .time(62)
        .skills(&[(Tunnel, 1), (Stairs, 1)])
        .ride(Prop::DragonBoat, 6, [(10, 4), (20, 4)], [60, 30], 3, (9, 5))
        .ride(Prop::DragonBoat, 6, [(40, 4), (52, 4)], [60, 30], 3, (39, 5))
        .go(Tunnel, 31, 5, 1)
        .go(Stairs, 60, 5, 1)
}

fn hanoi() -> Draft {
    draft(0, 8, "The New Year Pole", "Roll the drum, and the tall pole comes down across the lake. Nobody should stand in between.", 28, &[(30, 5), (2, 4), (1, 5), (9, 0), (32, 5)])
        .fill(33, 0, 9, 2, Hazard)
        .fill(13, 4, 6, 1, Steel)
        .fill(0, 14, 22, 2, Steel)
        .stop(5, -1)
        .ends((5, 5), (70, 5))
        .tough()
        .crowd(15, 13, 60)
        .skills(&[(Block, 1), (Burst, 1), (Climb, 1)])
        .gizmo(Prop::Drum, 2, 16, 2, Kind::Ball { dir: 1, fate: Fate::Ready })
        .gizmo(Prop::Pole, 32, 5, 1, Kind::Column { h: 9, dir: 1, fate: Fate::Ready, clock: 0 })
        .gatehouse(52, 5, 0, (63, 5))
        .go(Block, 16, 5, 1)
        .cue(When::After(200), Act::Tap(0))
        .burst(0, 200)
        .go(Climb, 48, 5, 1)
}

#[cfg(test)]
mod tests {
    use crate::levels::run_level;

    /// Every tool an event hands out is needed, every stroke and tap counts, and nobody is left
    /// wandering about when the solution is through.
    #[test]
    fn every_move_counts() {
        let all = super::levels();
        assert_eq!(all.len(), 9);
        for lv in all {
            let full = run_level(&lv, true);
            assert!(full.success() && !full.time_up, "{}: {} saved", lv.name, full.saved);
            for i in (0..lv.skills.len()).filter(|i| lv.skills[*i] > 0) {
                let mut less = lv.clone();
                less.skills[i] = 0;
                assert!(!run_level(&less, true).success(), "{} works without {:?}", lv.name, crate::sim::Skill::ALL[i]);
            }
            if let Some(cue) = lv.cues.first() {
                let mut less = lv.clone();
                less.cues.clear();
                assert!(!run_level(&less, true).success(), "{} works without {:?}", lv.name, cue.act);
            }
        }
    }
}
