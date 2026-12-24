//! The pictures on the buttons and in the picture hints: white line drawings, tinted where they are used.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub struct IconPlugin;

impl Plugin for IconPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, draw_icons);
    }
}

/// In the order of `DRAWINGS`. The skills come first, in their own order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)] // The skills are picked by number.
pub enum Icon {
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
    Pen,
    Tap,
    Fast,
    Normal,
    Play,
    Pause,
    Bomb,
    Warning,
    Rewind,
    Restart,
    Bulb,
    Menu,
    Home,
    Levels,
    Crew,
    Help,
    Settings,
    Quit,
    Back,
    Next,
    Check,
    Cross,
    Shirt,
    Comic,
    Ghost,
    Move,
    Zoom,
    Landmark,
    Star,
    Globe,
}

const COUNT: usize = Icon::Globe as usize + 1;

/// The pictures, ready for the screen.
#[derive(Resource)]
pub struct Icons(Vec<Handle<Image>>);

/// Straight lines (x0, y0, x1, y1) and arcs (x, y, radius, from, to) on a 24 x 24 grid, y down. Angles are
/// in degrees, clockwise from three o'clock.
type Drawing = (&'static [[f32; 4]], &'static [[f32; 5]]);

#[rustfmt::skip]
const DRAWINGS: [Drawing; COUNT] = [
    // Climb: a wall, and an arrow up along it.
    (&[[17.0, 4.0, 17.0, 20.0], [22.0, 4.0, 22.0, 20.0], [8.5, 20.0, 8.5, 5.0], [8.5, 5.0, 4.0, 10.0], [8.5, 5.0, 13.0, 10.0]], &[]),
    // Glide: a parachute.
    (&[[3.0, 11.0, 6.0, 6.0], [6.0, 6.0, 12.0, 4.0], [12.0, 4.0, 18.0, 6.0], [18.0, 6.0, 21.0, 11.0], [3.0, 11.0, 21.0, 11.0], [3.0, 11.0, 12.0, 20.0], [21.0, 11.0, 12.0, 20.0]], &[]),
    // Burst: a star.
    (&[[12.0, 3.0, 12.0, 21.0], [3.0, 12.0, 21.0, 12.0], [5.5, 5.5, 18.5, 18.5], [18.5, 5.5, 5.5, 18.5]], &[]),
    // Block: somebody with both arms out.
    (&[[12.0, 4.0, 12.0, 5.5], [12.0, 9.0, 12.0, 15.0], [3.0, 10.0, 21.0, 10.0], [3.0, 7.0, 3.0, 13.0], [21.0, 7.0, 21.0, 13.0], [12.0, 15.0, 8.0, 21.0], [12.0, 15.0, 16.0, 21.0]], &[]),
    // Stairs.
    (&[[3.0, 20.0, 8.0, 20.0], [8.0, 20.0, 8.0, 15.0], [8.0, 15.0, 13.0, 15.0], [13.0, 15.0, 13.0, 10.0], [13.0, 10.0, 18.0, 10.0], [18.0, 10.0, 18.0, 5.0], [18.0, 5.0, 21.5, 5.0]], &[]),
    // Bridge: a deck from bank to bank.
    (&[[2.5, 10.0, 21.5, 10.0], [2.5, 10.0, 2.5, 20.0], [21.5, 10.0, 21.5, 20.0], [7.5, 10.0, 7.5, 13.0], [12.0, 10.0, 12.0, 13.0], [16.5, 10.0, 16.5, 13.0]], &[]),
    // Tunnel: an arrow through a hole.
    (&[[3.0, 5.0, 21.0, 5.0], [3.0, 19.0, 21.0, 19.0], [3.0, 12.0, 20.0, 12.0], [20.0, 12.0, 15.5, 8.5], [20.0, 12.0, 15.5, 15.5]], &[]),
    // Drill: an arrow down a shaft.
    (&[[5.0, 3.0, 5.0, 21.0], [19.0, 3.0, 19.0, 21.0], [12.0, 3.0, 12.0, 20.0], [12.0, 20.0, 8.5, 15.5], [12.0, 20.0, 15.5, 15.5]], &[]),
    // Boost: a wall, and somebody with raised arms under an arrow.
    (&[[20.0, 3.0, 20.0, 21.0], [11.0, 12.5, 11.0, 13.5], [11.0, 16.0, 11.0, 21.0], [5.5, 13.0, 11.0, 17.0], [16.5, 13.0, 11.0, 17.0], [11.0, 9.0, 11.0, 3.0], [11.0, 3.0, 8.0, 6.0], [11.0, 3.0, 14.0, 6.0]], &[]),
    // Catch: a blanket, and an arrow down into it.
    (&[[3.0, 13.0, 7.0, 17.5], [7.0, 17.5, 17.0, 17.5], [17.0, 17.5, 21.0, 13.0], [3.0, 13.0, 3.0, 21.0], [21.0, 13.0, 21.0, 21.0], [12.0, 3.0, 12.0, 12.5], [12.0, 12.5, 8.5, 9.0], [12.0, 12.5, 15.5, 9.0]], &[]),
    // Pen.
    (&[[4.0, 20.0, 6.0, 14.0], [6.0, 14.0, 16.0, 4.0], [16.0, 4.0, 20.0, 8.0], [20.0, 8.0, 10.0, 18.0], [10.0, 18.0, 4.0, 20.0]], &[]),
    // Tap: a target.
    (&[[12.0, 12.0, 12.0, 12.5], [7.0, 5.0, 17.0, 5.0], [17.0, 5.0, 20.0, 12.0], [20.0, 12.0, 17.0, 19.0], [17.0, 19.0, 7.0, 19.0], [7.0, 19.0, 4.0, 12.0], [4.0, 12.0, 7.0, 5.0]], &[]),
    // Fast: release rate: two arrows, fast forward.
    (&[[4.0, 5.0, 11.0, 12.0], [11.0, 12.0, 4.0, 19.0], [13.0, 5.0, 20.0, 12.0], [20.0, 12.0, 13.0, 19.0]], &[]),
    // Normal: one arrow: ordinary speed.
    (&[[8.0, 5.0, 15.5, 12.0], [15.5, 12.0, 8.0, 19.0]], &[]),
    // Play.
    (&[[6.5, 4.0, 19.5, 12.0], [19.5, 12.0, 6.5, 20.0], [6.5, 20.0, 6.5, 4.0]], &[]),
    // Pause.
    (&[[8.0, 5.0, 8.0, 19.0], [16.0, 5.0, 16.0, 19.0]], &[]),
    // Bomb: a bomb with its fuse lit.
    (&[[13.4, 9.6, 15.6, 7.4], [21.0, 2.5, 21.0, 2.6], [21.6, 7.2, 21.6, 7.3]], &[[9.0, 14.5, 6.2, 0.0, 360.0], [9.0, 14.5, 4.0, 0.0, 360.0], [9.0, 14.5, 1.5, 0.0, 360.0], [17.6, 6.2, 2.3, 150.0, 300.0]]),
    // Warning.
    (&[[12.0, 3.5, 21.5, 20.0], [21.5, 20.0, 2.5, 20.0], [2.5, 20.0, 12.0, 3.5], [12.0, 9.5, 12.0, 13.5], [12.0, 16.7, 12.0, 16.8]], &[]),
    // Rewind: two arrows back.
    (&[[20.0, 5.0, 13.0, 12.0], [13.0, 12.0, 20.0, 19.0], [11.0, 5.0, 4.0, 12.0], [4.0, 12.0, 11.0, 19.0]], &[]),
    // Restart: an arrow going round.
    (&[[20.5, 3.0, 20.5, 9.0], [20.5, 9.0, 14.5, 9.0]], &[[11.5, 12.5, 8.0, 40.0, 325.0]]),
    // Bulb: a light bulb.
    (&[[9.4, 17.4, 14.6, 17.4], [10.2, 21.0, 13.8, 21.0], [9.4, 14.6, 9.4, 17.4], [14.6, 14.6, 14.6, 17.4]], &[[12.0, 9.0, 6.2, 115.0, 425.0]]),
    // Menu.
    (&[[4.0, 6.0, 20.0, 6.0], [4.0, 12.0, 20.0, 12.0], [4.0, 18.0, 20.0, 18.0]], &[]),
    // Home: a house.
    (&[[2.5, 12.0, 12.0, 3.5], [12.0, 3.5, 21.5, 12.0], [5.5, 10.0, 5.5, 20.5], [5.5, 20.5, 18.5, 20.5], [18.5, 20.5, 18.5, 10.0], [12.0, 15.5, 12.0, 20.5]], &[]),
    // Levels: four tiles.
    (&[[4.0, 4.0, 10.0, 4.0], [10.0, 4.0, 10.0, 10.0], [10.0, 10.0, 4.0, 10.0], [4.0, 10.0, 4.0, 4.0], [14.0, 4.0, 20.0, 4.0], [20.0, 4.0, 20.0, 10.0], [20.0, 10.0, 14.0, 10.0], [14.0, 10.0, 14.0, 4.0], [4.0, 14.0, 10.0, 14.0], [10.0, 14.0, 10.0, 20.0], [10.0, 20.0, 4.0, 20.0], [4.0, 20.0, 4.0, 14.0], [14.0, 14.0, 20.0, 14.0], [20.0, 14.0, 20.0, 20.0], [20.0, 20.0, 14.0, 20.0], [14.0, 20.0, 14.0, 14.0]], &[]),
    // Crew: two heads and shoulders.
    (&[], &[[9.0, 7.5, 3.6, 0.0, 360.0], [9.0, 20.5, 6.5, 180.0, 360.0], [16.5, 7.5, 3.3, 270.0, 440.0], [16.0, 20.5, 6.0, 290.0, 360.0]]),
    // Help: a question mark.
    (&[[12.0, 13.0, 12.0, 14.8], [12.0, 19.6, 12.0, 19.7]], &[[12.0, 8.2, 4.6, 170.0, 450.0]]),
    // Settings: three sliders.
    (&[[3.0, 6.0, 12.4, 6.0], [17.6, 6.0, 21.0, 6.0], [3.0, 12.0, 5.4, 12.0], [10.6, 12.0, 21.0, 12.0], [3.0, 18.0, 11.4, 18.0], [16.6, 18.0, 21.0, 18.0]], &[[15.0, 6.0, 2.4, 0.0, 360.0], [8.0, 12.0, 2.4, 0.0, 360.0], [14.0, 18.0, 2.4, 0.0, 360.0]]),
    // Quit: a way out.
    (&[[13.0, 4.0, 4.5, 4.0], [4.5, 4.0, 4.5, 20.0], [4.5, 20.0, 13.0, 20.0], [10.0, 12.0, 21.0, 12.0], [16.8, 7.8, 21.0, 12.0], [21.0, 12.0, 16.8, 16.2]], &[]),
    // Back.
    (&[[20.5, 12.0, 4.0, 12.0], [10.5, 5.5, 4.0, 12.0], [4.0, 12.0, 10.5, 18.5]], &[]),
    // Next.
    (&[[3.5, 12.0, 20.0, 12.0], [13.5, 5.5, 20.0, 12.0], [20.0, 12.0, 13.5, 18.5]], &[]),
    // Check.
    (&[[4.0, 12.5, 9.5, 18.0], [9.5, 18.0, 20.0, 6.5]], &[]),
    // Cross.
    (&[[5.5, 5.5, 18.5, 18.5], [18.5, 5.5, 5.5, 18.5]], &[]),
    // Shirt.
    (&[[8.5, 4.0, 2.5, 8.0], [2.5, 8.0, 5.0, 12.0], [5.0, 12.0, 7.0, 11.0], [7.0, 11.0, 7.0, 20.5], [7.0, 20.5, 17.0, 20.5], [17.0, 20.5, 17.0, 11.0], [17.0, 11.0, 19.0, 12.0], [19.0, 12.0, 21.5, 8.0], [21.5, 8.0, 15.5, 4.0]], &[[12.0, 3.8, 3.5, 5.0, 175.0]]),
    // Comic: a page with three pictures.
    (&[[4.0, 3.5, 20.0, 3.5], [20.0, 3.5, 20.0, 20.5], [20.0, 20.5, 4.0, 20.5], [4.0, 20.5, 4.0, 3.5], [4.0, 11.0, 20.0, 11.0], [13.5, 11.0, 10.5, 20.5]], &[]),
    // Ghost: a sheet with two eyes.
    (&[[5.0, 11.0, 5.0, 20.5], [19.0, 11.0, 19.0, 20.5], [5.0, 20.5, 8.5, 17.5], [8.5, 17.5, 12.0, 20.5], [12.0, 20.5, 15.5, 17.5], [15.5, 17.5, 19.0, 20.5], [9.5, 11.0, 9.5, 11.6], [14.5, 11.0, 14.5, 11.6]], &[[12.0, 11.0, 7.0, 180.0, 360.0]]),
    // Move: arrows all four ways.
    (&[[12.0, 3.0, 12.0, 21.0], [3.0, 12.0, 21.0, 12.0], [12.0, 3.0, 9.0, 6.0], [12.0, 3.0, 15.0, 6.0], [12.0, 21.0, 9.0, 18.0], [12.0, 21.0, 15.0, 18.0], [3.0, 12.0, 6.0, 9.0], [3.0, 12.0, 6.0, 15.0], [21.0, 12.0, 18.0, 9.0], [21.0, 12.0, 18.0, 15.0]], &[]),
    // Zoom: a magnifying glass.
    (&[[15.3, 15.3, 21.0, 21.0], [7.0, 10.0, 13.0, 10.0], [10.0, 7.0, 10.0, 13.0]], &[[10.0, 10.0, 7.2, 0.0, 360.0]]),
    // Landmark: a temple front.
    (&[[2.5, 9.0, 12.0, 3.5], [12.0, 3.5, 21.5, 9.0], [21.5, 9.0, 2.5, 9.0], [6.0, 9.0, 6.0, 20.0], [12.0, 9.0, 12.0, 20.0], [18.0, 9.0, 18.0, 20.0], [3.0, 20.5, 21.0, 20.5]], &[]),
    // Star.
    (&[[12.0, 3.3, 14.5, 9.3], [14.5, 9.3, 21.0, 9.9], [21.0, 9.9, 16.1, 14.1], [16.1, 14.1, 17.6, 20.5], [17.6, 20.5, 12.0, 17.1], [12.0, 17.1, 6.4, 20.5], [6.4, 20.5, 7.9, 14.1], [7.9, 14.1, 3.0, 9.9], [3.0, 9.9, 9.5, 9.3], [9.5, 9.3, 12.0, 3.3]], &[]),
    // Globe: with its equator and a meridian on each side.
    (&[[2.5, 12.0, 21.5, 12.0]], &[[12.0, 12.0, 9.5, 0.0, 360.0], [4.5, 12.0, 12.1, -52.0, 52.0], [19.5, 12.0, 12.1, 128.0, 232.0]]),
];

/// Half the width of a line.
const PEN: f32 = 1.45;

fn distance(d: &Drawing, p: Vec2) -> f32 {
    let lines = d.0.iter().map(|l| {
        let (a, b) = (Vec2::new(l[0], l[1]), Vec2::new(l[2], l[3]));
        let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-4)).clamp(0.0, 1.0);
        p.distance(a + (b - a) * t)
    });
    let arcs = d.1.iter().map(|&[x, y, r, from, to]| {
        let v = p - Vec2::new(x, y);
        if (v.to_angle().to_degrees() - from).rem_euclid(360.0) <= to - from {
            return (v.length() - r).abs();
        }
        let end = |a: f32| v.distance(Vec2::from_angle(a.to_radians()) * r);
        end(from).min(end(to))
    });
    lines.chain(arcs).fold(f32::MAX, f32::min)
}

fn draw(d: &Drawing) -> Image {
    const N: u32 = 72;
    let mut px = Vec::with_capacity((N * N * 4) as usize);
    for i in 0..N * N {
        let p = Vec2::new((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) * 24.0 / N as f32;
        let edge = (PEN - distance(d, p)) * N as f32 / 24.0 + 0.5;
        px.extend([255, 255, 255, (edge.clamp(0.0, 1.0) * 255.0) as u8]);
    }
    let size = Extent3d { width: N, height: N, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

fn draw_icons(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Icons(DRAWINGS.iter().map(|d| images.add(draw(d))).collect()));
}

impl Icon {
    pub fn skill(i: usize) -> Icon {
        use Icon::*;
        [Climb, Glide, Burst, Block, Stairs, Bridge, Tunnel, Drill, Boost, Catch][i]
    }
}

impl Icons {
    pub fn get(&self, icon: Icon) -> &Handle<Image> {
        &self.0[icon as usize]
    }

    pub fn image(&self, icon: Icon, color: Color) -> ImageNode {
        ImageNode::new(self.get(icon).clone()).with_color(color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plumlings_core::Skill;

    #[test]
    fn every_skill_has_its_own_picture() {
        for (i, s) in Skill::ALL.iter().enumerate() {
            assert_eq!(format!("{:?}", Icon::skill(i)), s.name());
            assert_eq!(Icon::skill(i) as usize, i);
        }
    }

    #[test]
    fn pictures_stay_inside_their_frame() {
        for (i, d) in DRAWINGS.iter().enumerate() {
            for k in 0..240 {
                let t = k as f32 / 10.0;
                for p in [Vec2::new(t, 0.0), Vec2::new(t, 24.0), Vec2::new(0.0, t), Vec2::new(24.0, t)] {
                    assert!(distance(d, p) > PEN - 0.5, "picture {i} is cut off at {p}");
                }
            }
        }
    }
}
