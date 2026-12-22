//! One level for each city, built around the thing the city is known for.

use crate::draft::{draft, Draft};
use crate::levels::{Level, CLASSIC};
use crate::sim::{Cell::*, Skill};
use crate::works::{Act, Fate, Kind, Prop, When};

pub(crate) fn levels(world: usize) -> Vec<Level> {
    let drafts = match world {
        0 => [paris(), london(), rome()],
        1 => [copenhagen(), tokyo(), seoul()],
        _ => [istanbul(), shanghai(), hanoi()],
    };
    drafts.into_iter().map(|d| d.lv).collect()
}

fn paris() -> Draft {
    draft(0, CLASSIC, "Iron Lady", "Draw a line over the Seine with your pen. Then tap the lift when it is full. More work waits at the top.", 28, &[(14, 4), (6, 0), (8, 4), (3, 3), (14, 14), (6, 4), (10, 14), (12, 18)])
        .fill(14, 0, 6, 2, Hazard)
        .ends((4, 4), (68, 18))
        .crowd(12, 9, 60)
        .ink(10)
        .skills(&[(Skill::Bridge, 1), (Skill::Stairs, 1)])
        .ride(Prop::Lift, 3, [(28, 3), (28, 13)], [0, 50], 5, (27, 4))
        .line(When::After(10), (14.2, 3.5), (19.8, 3.5))
        .go(Skill::Bridge, 44, 14, 1)
        .go(Skill::Stairs, 57, 14, 1)
        .loads(&[6, 5, 1])
}

fn london() -> Draft {
    draft(0, CLASSIC + 1, "Big Ben's Hands", "Tap the hands of the clock. Level hands make a bridge. Then find a climber for the gatehouse.", 20, &[(14, 6), (6, 0), (2, 6), (6, 0), (38, 6)])
        .fill(14, 0, 6, 2, Hazard)
        .fill(22, 0, 6, 2, Hazard)
        .fill(20, 0, 2, 6, Steel)
        .stop(6, -1)
        .ends((4, 6), (61, 6))
        .crowd(14, 11, 50)
        .ink(3)
        .skill(Skill::Climb, 1)
        .hand(Prop::ClockHand, 20, 5, 6, 0, &[(0, 1), (-1, 1), (-1, 0), (-1, -1)])
        .hand(Prop::ClockHand, 21, 5, 6, 0, &[(1, 1), (1, 0), (1, -1), (0, -1)])
        .gatehouse(41, 6, 0, (52, 6))
        .cue(When::After(5), Act::Tap(0))
        .cue(When::After(20), Act::Tap(0))
        .cue(When::After(5), Act::Tap(1))
        .go(Skill::Climb, 38, 6, 1)
}

fn rome() -> Draft {
    draft(0, CLASSIC + 2, "The Emperor's Column", "A blast at its foot topples the column. Which way should it fall?", 24, &[(18, 5), (7, 0), (9, 5), (12, 8), (4, 18), (6, 8), (6, 0), (12, 8)])
        .fill(18, 0, 7, 2, Hazard)
        .fill(11, 4, 7, 1, Steel)
        .stop(5, -1)
        .ends((4, 5), (69, 8))
        .crowd(14, 10, 45)
        .skill(Skill::Block, 2)
        .skills(&[(Skill::Burst, 1), (Skill::Tunnel, 1), (Skill::Bridge, 1)])
        .fill(56, 0, 6, 3, Hazard)
        .ink(5)
        .gizmo(Prop::Column, 17, 5, 1, Kind::Column { h: 9, dir: 1, fate: Fate::Ready, clock: 0 })
        .pop(16, 5, 1)
        .go(Skill::Tunnel, 45, 8, 1)
        .go(Skill::Bridge, 55, 8, 1)
        .line(When::At(27, 5), (31.2, 5.5), (33.8, 7.5))
}

fn copenhagen() -> Draft {
    draft(1, CLASSIC, "The Opening Bridge", "The harbour bridge opens for every ship. Send them over fast, and draw a rope up the quay. Stay together for the hot spring.", 20, &[(16, 5), (7, 0), (9, 5), (13, 10), (24, 6), (12, 11)])
        .fill(16, 0, 7, 2, Hazard)
        .ends((4, 5), (75, 11))
        .crowd(14, 11, 50)
        .skill(Skill::Block, 1)
        .skill(Skill::Stairs, 1)
        .ink(7)
        .vent(53, 6, (2, 6), 140, 70, 150)
        .hand(Prop::Bascule, 15, 4, 7, 290, &[(1, 0), (0, 1)])
        .cue(When::After(1), Act::Rate(99))
        .go(Skill::Stairs, 64, 6, 1)
        .line(When::After(5), (31.5, 10.4), (31.5, 5.4))
}

fn tokyo() -> Draft {
    draft(1, CLASSIC + 1, "Bullet Train, Falling Snow", "Ride the train. Then set off an avalanche to fill the crevasse.", 20, &[(12, 5), (23, 0), (11, 5), (3, 1), (44, 5)])
        .fill(12, 0, 23, 2, Hazard)
        // Snow on an icy shelf, between two steel posts.
        .fill(41, 7, 7, 1, Earth)
        .fill(41, 8, 1, 6, Steel)
        .fill(47, 8, 1, 6, Steel)
        .fill(42, 8, 5, 3, Snow)
        .ends((3, 5), (87, 5))
        .crowd(14, 9, 60)
        .skill(Skill::Block, 2)
        .skills(&[(Skill::Burst, 1), (Skill::Climb, 1), (Skill::Tunnel, 1)])
        .fill(69, 5, 4, 9, Earth)
        .ink(2)
        .ride(Prop::Train, 5, [(12, 4), (30, 4)], [70, 40], 2, (11, 5))
        .gatehouse(58, 5, 0, (78, 5))
        .pop(44, 5, 1)
        .go(Skill::Climb, 55, 5, 1)
        .go(Skill::Tunnel, 68, 5, 1)
}

fn seoul() -> Draft {
    draft(1, CLASSIC + 2, "Cable Car to Namsan", "Tap the cable car. On the far side, hang a rope to get down.", 26, &[(13, 5), (16, 0), (10, 17), (12, 7), (5, 18), (7, 7), (9, 0), (12, 7)])
        .fill(13, 0, 16, 2, Hazard)
        .ends((3, 5), (78, 7))
        .crowd(14, 10, 60)
        .skills(&[(Skill::Tunnel, 1), (Skill::Bridge, 2)])
        .fill(63, 0, 9, 2, Hazard)
        .ink(12)
        .ride(Prop::Gondola, 4, [(13, 4), (25, 16)], [0, 50], 4, (12, 5))
        .line(When::After(5), (39.5, 17.5), (39.5, 7.5))
        .go(Skill::Tunnel, 50, 7, 1)
        .go(Skill::Bridge, 62, 7, 1)
        .more(1, Skill::Bridge, 66, 7, 1)
        .loads(&[8, 5, 1])
}

fn istanbul() -> Draft {
    draft(2, CLASSIC, "Hezarfen's Flight", "The wind over the Bosphorus carries anyone who can glide.", 28, &[(9, 14), (31, 0), (20, 8), (6, 0), (12, 8), (12, 13)])
        .fill(9, 0, 31, 2, Hazard)
        // Keeps those who turn around out of the water.
        .fill(40, 8, 1, 4, Earth)
        // A minaret stands in the way; the warm air in front of it rises.
        .fill(22, 0, 2, 19, Steel)
        .ends((3, 14), (84, 13))
        .tough()
        .crowd(14, 11, 50)
        .skills(&[(Skill::Glide, 12), (Skill::Climb, 1), (Skill::Bridge, 1), (Skill::Stairs, 1)])
        .gatehouse(52, 8, 0, (68, 8))
        .fill(60, 0, 6, 2, Hazard)
        .ink(2)
        .gizmo(Prop::Wind, 9, 9, 10, Kind::Wind { h: 8, push: (1, 0) })
        .gizmo(Prop::Wind, 19, 5, 3, Kind::Wind { h: 16, push: (0, 1) })
        .gizmo(Prop::Wind, 19, 21, 22, Kind::Wind { h: 4, push: (1, 0) })
        .everyone(Skill::Glide)
        .go(Skill::Climb, 48, 8, 1)
        .go(Skill::Bridge, 59, 8, 1)
        .go(Skill::Stairs, 73, 8, 1)
}

fn shanghai() -> Draft {
    draft(2, CLASSIC + 1, "The Runaway Pearl", "Tap the pearl. It rolls through walls, and over anyone in its way.", 20, &[(6, 10), (34, 5), (2, 3), (20, 5), (8, 0), (26, 5)])
        .fill(40, 3, 2, 2, Hazard)
        .fill(24, 5, 2, 15, Earth)
        .fill(32, 5, 2, 15, Earth)
        .ends((12, 5), (90, 5))
        .tough()
        .crowd(16, 12, 55)
        .skills(&[(Skill::Bridge, 2), (Skill::Block, 1), (Skill::Burst, 1)])
        .fill(62, 0, 8, 3, Hazard)
        .fill(79, 5, 2, 15, Earth)
        .ink(1)
        .gizmo(Prop::Pearl, 2, 10, 2, Kind::Ball { dir: 1, fate: Fate::Ready })
        .go(Skill::Bridge, 61, 5, 1)
        .more(0, Skill::Bridge, 65, 5, 1)
        .pop(78, 5, 1)
        .cue(When::After(1), Act::Tap(0))
}

fn hanoi() -> Draft {
    draft(2, CLASSIC + 2, "The Turtle of Sword Lake", "Water turns lava to rock. The old turtle knows the rest of the way. The last door shuts after ten seconds, so gather first.", 22, &[(12, 6), (6, 6), (9, 6), (12, 3), (35, 6), (12, 11)])
        .fill(12, 4, 6, 2, Hazard)
        .fill(27, 3, 12, 2, Flood)
        // The reservoir.
        .fill(4, 14, 8, 1, Steel)
        .fill(4, 14, 1, 5, Steel)
        .fill(5, 15, 6, 3, Flood)
        .ends((3, 6), (80, 11))
        .tough()
        .crowd(14, 10, 55)
        .skills(&[(Skill::Block, 1), (Skill::Climb, 1), (Skill::Stairs, 1)])
        .ink(4)
        .gizmo(Prop::Sluice, 11, 15, 1, Kind::Sluice { h: 4, open: false })
        .ride(Prop::Turtle, 4, [(27, 5), (35, 5)], [70, 40], 5, (26, 6))
        .gatehouse(50, 6, 200, (62, 6))
        .go(Skill::Climb, 47, 6, 1)
        .late(800)
        .go(Skill::Stairs, 69, 6, 1)
        .cue(When::After(1), Act::Tap(0))
}
