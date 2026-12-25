//! "How to play": two paper pages side by side, the tools on one and the controls on the other.

use crate::icons::Icon;
use crate::lang::fit;
use crate::ui::{button, center_root, skill_color, Action, B};
use bevy::prelude::*;
use plumlings_core::Skill;

const PAPER: Color = Color::srgb(0.99, 0.95, 0.85);
const INK: Color = Color::srgb(0.03, 0.02, 0.06);
const TEXT: Color = Color::srgb(0.16, 0.12, 0.24);
const RULE: Color = Color::srgba(0.16, 0.12, 0.24, 0.16);

/// What a player does, and with what.
enum By {
    Key(&'static str),
    Say(&'static str),
}
use By::*;

type Row = (Icon, &'static str, &'static [By]);

const PLAY: [Row; 5] = [
    (Icon::Levels, "Pick a tool", &[Key("1"), Say("to"), Key("0"), Say("or click it")]),
    (Icon::Tap, "Use it", &[Say("Click a plumling")]),
    (Icon::Pen, "Draw with ink", &[Key("I"), Say("then drag")]),
    (Icon::Landmark, "Work a landmark", &[Say("Click its gold marker")]),
    (Icon::Rewind, "Turn back time", &[Say("Hold"), Key("Z")]),
];
const CAMERA: [Row; 3] = [
    (Icon::Move, "Move", &[Say("Right-drag or"), Key("W"), Key("A"), Key("S"), Key("D")]),
    (Icon::Zoom, "Zoom", &[Say("Mouse wheel")]),
    (Icon::Restart, "Turn / recentre", &[Key("Q"), Key("E"), Say("/"), Key("C")]),
];
const GAME: [Row; 6] = [
    (Icon::Pause, "Pause", &[Key("Space")]),
    (Icon::Fast, "Fast", &[Key("F")]),
    (Icon::Restart, "Restart", &[Key("R")]),
    (Icon::Bulb, "Hint", &[Key("H")]),
    (Icon::Crew, "Release rate", &[Key("+"), Key("-")]),
    (Icon::Menu, "Menu", &[Key("Esc")]),
];

const PLAY_TOUCH: [Row; 5] = [
    (Icon::Levels, "Pick a tool", &[Say("Tap it in the bottom bar")]),
    (Icon::Tap, "Use it", &[Say("Tap a plumling")]),
    (Icon::Pen, "Draw with ink", &[Say("Tap the pen, then drag")]),
    (Icon::Landmark, "Work a landmark", &[Say("Tap its gold marker")]),
    (Icon::Rewind, "Turn back time", &[Say("Hold Rewind")]),
];
const CAMERA_TOUCH: [Row; 2] = [
    (Icon::Move, "Move", &[Say("Drag with one finger")]),
    (Icon::Zoom, "Zoom", &[Say("Pinch with two fingers")]),
];

const TIPS: [(Icon, &str); 4] = [
    (Icon::Pen, "Ink drawn across is a bridge or ramp. Upright it is a wall, or a rope beside a ledge."),
    (Icon::Quit, "A lever opens the door of its colour. A plate does so only while somebody stands on it."),
    (Icon::Bomb, "Only a blast breaks pale rock. Vents hiss before they blow."),
    (Icon::Star, "Three stars: everyone home, few tools, and fast. Your fastest run is the blue ghost to race."),
];

/// The texts of the lists above, for the check that all of them are translated.
#[cfg(test)]
pub fn words() -> Vec<&'static str> {
    let rows = PLAY.iter().chain(&CAMERA).chain(&GAME).chain(&PLAY_TOUCH).chain(&CAMERA_TOUCH);
    let by = rows.clone().flat_map(|r| r.2).map(|b| match b {
        Key(s) | Say(s) => *s,
    });
    rows.map(|r| r.1).chain(by).chain(TIPS.iter().map(|t| t.1)).chain(["Tools", "Controls", "Camera", "Game"]).filter(|s| *s != "Esc").collect()
}

/// How the screen is laid out: `room` is its size in interface units.
struct Page<'a> {
    b: &'a B<'a>,
    /// Upright screens stack the pages, since two narrow ones would be too small to read.
    tall: bool,
    touch: bool,
    /// Everything grows where there is height to spare.
    k: f32,
    /// Running text, where the pages are wide enough for larger letters.
    text: f32,
}

pub fn upright(room: Vec2) -> bool {
    room.y > room.x * 1.2
}

pub fn build(commands: &mut Commands, b: &B, room: Vec2, touch: bool) {
    let tall = upright(room);
    let k = if tall { (room.y / 1240.0).clamp(1.0, 1.6) } else { (room.y / 860.0).clamp(1.0, 1.25) };
    let wide = room.x >= 1600.0;
    let g = Page { b, tall, touch, k, text: if wide { 20.0 } else { 17.0 } * k };
    let root = center_root(commands, true);
    commands.entity(root).with_children(|p| {
        p.spawn((
            Node {
                // Not a `max_width`: the height would be measured before the lines wrap to it.
                width: Val::Px((room.x * 0.95).min(if wide { 1540.0 } else { 1300.0 })),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(24.0), Val::Px(18.0)),
                ..default()
            },
            // Darker than the other panels: there is more to read here.
            BackgroundColor(Color::srgba(0.018, 0.020, 0.032, 0.95)),
            BorderRadius::all(Val::Px(22.0)),
            Interaction::default(),
        ))
        .with_children(|q| {
            q.spawn(Node {
                width: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(20.0),
                margin: UiRect::bottom(Val::Px(8.0)),
                ..default()
            })
            .with_children(|h| {
                h.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 1.0, ..default() }).with_children(|t| {
                    t.spawn(b.text("How to play", 34.0 * k, Color::WHITE));
                    t.spawn(b.text("Get enough plumlings into the glowing gate before time runs out.", 19.0 * k, Color::srgb(0.90, 0.91, 0.94)));
                });
                button(h, b, Icon::Cross, "Close", Action::CloseOverlay, 170.0, true);
            });
            q.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: if tall { FlexDirection::Column } else { FlexDirection::Row },
                column_gap: Val::Px(16.0),
                row_gap: Val::Px(16.0),
                ..default()
            })
            .with_children(|r| {
                g.page(r, "Tools", |c| g.tools(c));
                g.page(r, "Controls", |c| g.controls(c));
            });
            g.tips(q);
        });
    });
}

impl Page<'_> {
    fn page(&self, p: &mut ChildSpawnerCommands, title: &str, f: impl FnOnce(&mut ChildSpawnerCommands)) {
        p.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                // Both pages are equally wide, whatever they say.
                flex_basis: if self.tall { Val::Auto } else { Val::Px(0.0) },
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                border: UiRect { bottom: Val::Px(7.0), right: Val::Px(6.0), ..UiRect::all(Val::Px(3.0)) },
                ..default()
            },
            BackgroundColor(PAPER),
            BorderColor(INK),
        ))
        .with_children(|c| {
            c.spawn((self.b.text(title, 28.0 * self.k, INK), Node { margin: UiRect::bottom(Val::Px(2.0)), ..default() }));
            f(c);
        });
    }

    /// One line of a page, with a thin rule above it.
    fn line(&self, height: f32) -> impl Bundle {
        (
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(height * self.k),
                flex_grow: 1.0,
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.0 * self.k),
                border: UiRect::top(Val::Px(1.0)),
                ..default()
            },
            BorderColor(RULE),
        )
    }

    fn tools(&self, p: &mut ChildSpawnerCommands) {
        let (b, k) = (self.b, self.k);
        for (i, s) in Skill::ALL.iter().enumerate() {
            p.spawn(self.line(43.0)).with_children(|r| {
                r.spawn((
                    Node {
                        width: Val::Px(36.0 * k),
                        height: Val::Px(36.0 * k),
                        flex_shrink: 0.0,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(skill_color(i)),
                    BorderRadius::all(Val::Px(9.0 * k)),
                ))
                .with_children(|c| {
                    c.spawn(b.icon(Icon::skill(i), 26.0 * k, Color::WHITE));
                });
                r.spawn((b.text(s.name(), fit(s.name(), 21.0 * k, 92.0 * k), INK), Node { width: Val::Px(92.0 * k), flex_shrink: 0.0, ..default() }));
                r.spawn((b.text(s.describe(), self.text, TEXT), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                if !self.touch {
                    self.key(r, ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"][i]);
                }
            });
        }
    }

    fn controls(&self, p: &mut ChildSpawnerCommands) {
        let (play, camera): (&[Row], &[Row]) = if self.touch { (&PLAY_TOUCH, &CAMERA_TOUCH) } else { (&PLAY, &CAMERA) };
        for row in play {
            self.control(p, row);
        }
        self.heading(p, "Camera");
        for row in camera {
            self.control(p, row);
        }
        if self.touch {
            return;
        }
        self.heading(p, "Game");
        for pair in GAME.chunks(2) {
            p.spawn(Node { width: Val::Percent(100.0), flex_grow: 1.0, column_gap: Val::Px(28.0), ..default() }).with_children(|r| {
                for row in pair {
                    r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|c| self.control(c, row));
                }
            });
        }
    }

    fn heading(&self, p: &mut ChildSpawnerCommands, title: &str) {
        p.spawn((self.b.text(title, 22.0 * self.k, INK), Node { margin: UiRect::top(Val::Px(6.0)), ..default() }));
    }

    fn control(&self, p: &mut ChildSpawnerCommands, (icon, label, by): &Row) {
        let (b, k) = (self.b, self.k);
        p.spawn(self.line(34.0)).with_children(|r| {
            r.spawn(b.icon(*icon, 24.0 * k, INK));
            r.spawn((b.text(*label, 19.0 * k, INK), Node { flex_grow: 1.0, flex_shrink: 1.0, ..default() }));
            r.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0 * k), flex_shrink: 0.0, ..default() }).with_children(|w| {
                for part in *by {
                    match part {
                        Key(s) => self.key(w, s),
                        Say(s) => {
                            w.spawn(b.text(*s, self.text + 1.0, TEXT));
                        }
                    }
                }
            });
        });
    }

    /// A key as it looks on a keyboard.
    fn key(&self, p: &mut ChildSpawnerCommands, name: &str) {
        let k = self.k;
        p.spawn((
            Node {
                min_width: Val::Px(29.0 * k),
                height: Val::Px(28.0 * k),
                flex_shrink: 0.0,
                padding: UiRect::horizontal(Val::Px(7.0 * k)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect { bottom: Val::Px(4.0), ..UiRect::all(Val::Px(2.0)) },
                ..default()
            },
            BackgroundColor(Color::WHITE),
            BorderColor(INK),
            BorderRadius::all(Val::Px(7.0)),
        ))
        .with_children(|c| {
            c.spawn(self.b.text(name, 16.0 * k, INK));
        });
    }

    fn tips(&self, p: &mut ChildSpawnerCommands) {
        let (b, k) = (self.b, self.k);
        for tips in TIPS.chunks(if self.tall { 2 } else { 4 }) {
            p.spawn(Node { width: Val::Percent(100.0), column_gap: Val::Px(16.0), margin: UiRect::top(Val::Px(12.0)), ..default() }).with_children(|r| {
                for (icon, tip) in tips {
                    r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), column_gap: Val::Px(10.0), ..default() }).with_children(|c| {
                        c.spawn(b.icon(*icon, 26.0 * k, Color::srgb(1.0, 0.84, 0.52)));
                        c.spawn((b.text(*tip, self.text - 1.0, Color::srgb(0.90, 0.91, 0.94)), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                    });
                }
            });
        }
    }
}
