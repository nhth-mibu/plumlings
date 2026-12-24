//! Turns the cell grid into carved, natural-looking ground.
//!
//! Every cell contributes to a density field with rounded edges and rocky noise, and surface nets
//! pull a smooth mesh out of it, in chunks, so digging only rebuilds the ground around the hole.
//! Cells fade out of the field instead of vanishing, which is what makes a tunnel crumble open.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use plumlings_core::*;

/// Half the depth of the walkable lane.
pub const HALF: f32 = 1.2;
/// Everything behind this stays standing when a tunnel is dug, as the tunnel's back wall.
const WALL: f32 = -0.85;
const BACK: f32 = -1.75;
const STEP: f32 = 0.25;
pub const CHUNK: i32 = 8;
/// Rows of hanging rock drawn below the level.
const ROOTS: i32 = 9;

#[derive(Default)]
pub struct MeshBuf {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub uv: Vec<[f32; 2]>,
    pub uv_b: Vec<[f32; 2]>,
    pub idx: Vec<u32>,
}

impl MeshBuf {
    pub fn vert(&mut self, p: Vec3, n: Vec3, c: [f32; 4], extra: f32) -> u32 {
        self.pos.push(p.to_array());
        self.nor.push(n.to_array());
        self.col.push(c);
        self.uv.push([p.x, p.y]);
        self.uv_b.push([p.z, extra]);
        self.pos.len() as u32 - 1
    }

    pub fn quad(&mut self, c: [Vec3; 4], n: Vec3, col: [f32; 4]) {
        let v = c.map(|p| self.vert(p, n, col, 0.0));
        self.idx.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
    }

    /// A box with chamfered edges, so it catches light along its rim.
    pub fn slab(&mut self, a: Vec3, b: Vec3, r: f32, col: [f32; 4]) {
        let (c, h) = ((a + b) * 0.5, (b - a) * 0.5);
        let r = r.min(h.min_element() * 0.9);
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for s in [-1.0f32, 1.0] {
                let mut n = Vec3::ZERO;
                n[axis] = s;
                let at = |su: f32, sv: f32| {
                    let mut p = c;
                    p[axis] += s * h[axis];
                    p[u] += su * (h[u] - r);
                    p[v] += sv * (h[v] - r);
                    p
                };
                let mut q = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
                if s < 0.0 {
                    q.reverse();
                }
                self.quad(q, n, col);
            }
            // Chamfers running along `axis`.
            for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let mut n = Vec3::ZERO;
                n[u] = su;
                n[v] = sv;
                let at = |e: f32, on_u: bool| {
                    let mut p = c;
                    p[axis] += e * (h[axis] - r);
                    p[u] += su * (h[u] - if on_u { 0.0 } else { r });
                    p[v] += sv * (h[v] - if on_u { r } else { 0.0 });
                    p
                };
                let mut q = [at(-1.0, true), at(1.0, true), at(1.0, false), at(-1.0, false)];
                if (q[1] - q[0]).cross(q[3] - q[0]).dot(n) < 0.0 {
                    q.reverse();
                }
                self.quad(q, n.normalize(), col);
            }
        }
    }

    pub fn into_mesh(mut self) -> Mesh {
        // WebGL cannot upload empty buffers: give an empty mesh one invisible triangle.
        if self.idx.is_empty() {
            for _ in 0..3 {
                self.vert(Vec3::new(0.0, -500.0, 0.0), Vec3::Y, [0.0; 4], 0.0);
            }
            self.idx = vec![0, 1, 2];
        }
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.uv_b)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rock {
    Earth,
    Steel,
    /// Only a blast breaks it.
    Granite,
}

/// The visible state of the ground, which trails the simulation while things crumble.
pub struct Ground {
    pub w: i32,
    pub h: i32,
    /// How much of each cell is left, 0..1.
    fill: Vec<f32>,
    goal: Vec<(f32, f32)>,
    /// Bottom slice missing from a cell above a tunnel, so tall figures fit.
    cut: Vec<f32>,
    cut_goal: Vec<f32>,
    steel: Vec<bool>,
    /// Rock that only a blast breaks, drawn on its own.
    hard: Vec<bool>,
    /// Rock inside a hill: once blasted, the hill shows behind it.
    inside: Vec<bool>,
    /// Loose snow, drawn white all through.
    snow: Vec<bool>,
    orig: Vec<bool>,
    /// Depth of the hanging rock under each column.
    roots: Vec<f32>,
    moving: Vec<(i32, i32)>,
}

fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ (z as u32).wrapping_mul(2_147_483_647 / 3);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth value noise in -1..1.
pub fn noise(p: Vec3) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (i.x as i32, i.y as i32, i.z as i32);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |dx, dy, dz| hash3(x + dx, y + dy, z + dz);
    let a = l(l(c(0, 0, 0), c(1, 0, 0), f.x), l(c(0, 1, 0), c(1, 1, 0), f.x), f.y);
    let b = l(l(c(0, 0, 1), c(1, 0, 1), f.x), l(c(0, 1, 1), c(1, 1, 1), f.x), f.y);
    l(a, b, f.z) * 2.0 - 1.0
}

/// Cells that are drawn as part of the ground.
fn packed(c: Cell) -> bool {
    matches!(c, Cell::Earth | Cell::Steel | Cell::Snow | Cell::Crust | Cell::Rock)
}

impl Ground {
    pub fn new(sim: &Sim) -> Ground {
        let n = (sim.w * sim.h) as usize;
        let at = |i: usize| sim.grid[i];
        let mut roots = Vec::new();
        for x in 0..sim.w {
            let near = |k: i32| x + k >= 0 && x + k < sim.w && sim.get(x + k, 0) != Cell::Air;
            let edge = (0..7).take_while(|k| near(*k) && near(-*k)).count() as f32;
            let r = noise(Vec3::new(x as f32 * 0.31, 3.0, 0.5)) * 0.5 + 0.5;
            let r2 = noise(Vec3::new(x as f32 * 0.9, 9.0, 0.5)) * 0.5 + 0.5;
            roots.push(edge * (0.25 + 0.75 * r) * 1.0 + r2 * 1.2 * (edge > 0.0) as u8 as f32);
        }
        let inside = |i: usize| {
            let (x, y) = (i as i32 % sim.w, i as i32 / sim.w);
            let ends = |d: i32| {
                let mut x = x;
                while sim.get(x, y) == Cell::Rock && x > 0 && x < sim.w - 1 {
                    x += d;
                }
                sim.get(x, y) == Cell::Earth
            };
            at(i) == Cell::Rock && ends(-1) && ends(1)
        };
        Ground {
            inside: (0..n).map(inside).collect(),
            w: sim.w,
            h: sim.h,
            fill: (0..n).map(|i| packed(at(i)) as u8 as f32).collect(),
            goal: vec![(0.0, 0.0); n],
            cut: vec![0.0; n],
            cut_goal: vec![0.0; n],
            snow: (0..n).map(|i| at(i) == Cell::Snow).collect(),
            hard: (0..n).map(|i| at(i) == Cell::Rock).collect(),
            steel: (0..n).map(|i| at(i) == Cell::Steel).collect(),
            orig: (0..n).map(|i| matches!(at(i), Cell::Earth | Cell::Steel | Cell::Rock)).collect(),
            roots,
            moving: Vec::new(),
        }
    }

    fn idx(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| (y * self.w + x) as usize)
    }

    pub fn was_ground(&self, x: i32, y: i32) -> bool {
        self.idx(x, y).is_some_and(|i| self.orig[i])
    }

    /// Whether a change at this cell shows in the ground.
    pub fn concerns(&self, sim: &Sim, x: i32, y: i32) -> bool {
        self.idx(x, y).is_some_and(|i| self.orig[i] || self.fill[i] > 0.0 || packed(sim.get(x, y)))
    }

    /// The simulation removed or restored a cell: let it crumble over `secs`.
    pub fn change(&mut self, sim: &Sim, x: i32, y: i32, secs: f32) {
        let Some(i) = self.idx(x, y) else { return };
        let solid = packed(sim.get(x, y));
        if solid {
            self.snow[i] = sim.get(x, y) == Cell::Snow;
            if let Some(j) = self.idx(x, y + 1) {
                if self.cut_goal[j] > 0.0 {
                    self.cut_goal[j] = 0.0;
                    self.goal[j].1 = 1.0 / secs.max(0.01);
                    self.moving.push((x, y + 1));
                }
            }
        }
        self.goal[i] = (solid as u8 as f32, 1.0 / secs.max(0.01));
        self.moving.push((x, y));
        if !solid && self.orig[i] {
            if let Some(j) = self.idx(x, y + 1) {
                if self.orig[j] && !self.steel[j] && sim.get(x, y + 1) == Cell::Earth {
                    self.cut_goal[j] = 0.62;
                    self.goal[j] = (1.0, 1.0 / secs.max(0.01));
                    self.moving.push((x, y + 1));
                }
            }
        }
    }

    /// Free height above a walker's feet, in cells (up to 2).
    pub fn headroom(&self, sim: &Sim, x: i32, y: i32) -> f32 {
        if !sim.solid(x, y + 1) || y + 1 >= self.h {
            return 2.0;
        }
        1.0 + self.idx(x, y + 1).map_or(0.0, |i| self.cut_goal[i])
    }

    /// Moves crumbling cells along; returns the chunks that need new meshes.
    pub fn advance(&mut self, dt: f32) -> Vec<(i32, i32)> {
        let mut dirty = Vec::new();
        let mut still = Vec::new();
        for (x, y) in std::mem::take(&mut self.moving) {
            let Some(i) = self.idx(x, y) else { continue };
            let (g, rate) = self.goal[i];
            let go = |v: f32, g: f32| if v < g { (v + rate * dt).min(g) } else { (v - rate * dt).max(g) };
            self.fill[i] = go(self.fill[i], g);
            self.cut[i] = go(self.cut[i], self.cut_goal[i]);
            if (self.fill[i] != g || self.cut[i] != self.cut_goal[i]) && !still.contains(&(x, y)) {
                still.push((x, y));
            }
            for (dx, dy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let c = ((x + dx).div_euclid(CHUNK), (y + dy).div_euclid(CHUNK));
                if !dirty.contains(&c) {
                    dirty.push(c);
                }
            }
        }
        self.moving = still;
        dirty
    }

    pub fn chunks(&self) -> Vec<(i32, i32)> {
        let mut v = Vec::new();
        for cy in (-ROOTS).div_euclid(CHUNK)..=(self.h - 1).div_euclid(CHUNK) {
            for cx in (-1i32).div_euclid(CHUNK)..=self.w.div_euclid(CHUNK) {
                v.push((cx, cy));
            }
        }
        v
    }

    /// Share of a small window around (px, py) that is filled.
    fn cover(&self, k: Rock, px: f32, py: f32, r: f32, behind: bool) -> f32 {
        let (x0, x1, y0, y1) = (px - r, px + r, py - r, py + r);
        let mut s = 0.0;
        for y in y0.floor() as i32..=y1.floor() as i32 {
            for x in x0.floor() as i32..=x1.floor() as i32 {
                let ox = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
                let (f, bottom) = if y < 0 {
                    // Hanging rock.
                    let d = if x >= 0 && x < self.w { self.roots[x as usize] } else { 0.0 };
                    ((k == Rock::Earth) as u8 as f32, -d - y as f32)
                } else {
                    match self.idx(x, y) {
                        Some(i) if self.steel[i] => ((k == Rock::Steel) as u8 as f32 * self.fill[i], 0.0),
                        Some(i) if self.hard[i] && k == Rock::Granite => (self.fill[i], 0.0),
                        Some(i) if self.hard[i] => ((k == Rock::Earth && behind && self.inside[i]) as u8 as f32, 0.0),
                        Some(i) if k == Rock::Earth => {
                            if behind {
                                (self.orig[i] as u8 as f32, 0.0)
                            } else {
                                (self.fill[i], self.cut[i])
                            }
                        }
                        _ => (0.0, 0.0),
                    }
                };
                if f > 0.0 {
                    let b = y as f32 + bottom.clamp(0.0, 1.0);
                    s += ox * (y1.min(y as f32 + 1.0) - y0.max(b)).max(0.0) * f;
                }
            }
        }
        s / (4.0 * r * r)
    }

    fn density(&self, k: Rock, p: Vec3) -> f32 {
        let r = if k == Rock::Steel { 0.13 } else { 0.25 };
        if k == Rock::Granite && p.z < BACK + 0.5 {
            return -r;
        }
        let c = self.cover(k, p.x, p.y, r, false);
        let front = ((c - 0.5) * 2.0 * r).min((HALF - p.z).min(r));
        if k == Rock::Steel {
            return front;
        }
        let back = if k == Rock::Earth && p.z < WALL + 0.5 {
            let b = self.cover(k, p.x, p.y, r, true);
            ((b - 0.5) * 2.0 * r).min((WALL - p.z).min(r))
        } else {
            -r
        };
        let d = front.max(back);
        if d.abs() >= r - 0.002 && c.fract() == 0.0 && p.z < HALF - 0.5 && p.z > WALL + 0.5 {
            return d;
        }
        // Walkable tops stay level; faces and dug walls are rough.
        let up = self.cover(k, p.x, p.y - 0.25, r, false) - self.cover(k, p.x, p.y + 0.25, r, false);
        let flat = (up * 1.6).clamp(0.0, 1.0);
        let n = noise(p * Vec3::new(0.95, 1.25, 0.95)) * 0.65 + noise(p * 2.3 + 7.0) * 0.35;
        d + n * (0.17 * (1.0 - flat) + 0.03 * flat)
    }

    /// Builds one chunk; `tint` colours the rock and `deep` the darker rock far below the grass.
    pub fn mesh(&self, k: Rock, (cx, cy): (i32, i32), tint: Vec3, deep: Vec3) -> Mesh {
        let mut buf = MeshBuf::default();
        let n = (CHUNK as f32 / STEP) as usize;
        let nz = ((HALF + 0.4 - BACK) / STEP).ceil() as usize + 1;
        let org = Vec3::new(
            (cx * CHUNK) as f32 - STEP * 0.5,
            (cy * CHUNK) as f32 - STEP * 0.5,
            BACK,
        );
        // Skip chunks with nothing in them.
        let mut any = false;
        for y in -1..=CHUNK {
            for x in -1..=CHUNK {
                let (gx, gy) = (cx * CHUNK + x, cy * CHUNK + y);
                any |= match self.idx(gx, gy) {
                    Some(i) => (self.orig[i] || self.fill[i] > 0.0) && match k {
                        Rock::Steel => self.steel[i],
                        Rock::Granite => self.hard[i],
                        Rock::Earth => !self.steel[i],
                    },
                    None => k == Rock::Earth && gy < 0 && gx >= 0 && gx < self.w,
                };
            }
        }
        if !any {
            return buf.into_mesh();
        }
        let (sx, sy) = (n + 2, n + 2);
        let at = |i: usize, j: usize, l: usize| (l * sy + j) * sx + i;
        let pos = |i: f32, j: f32, l: f32| org + Vec3::new(i, j, l) * STEP;
        let mut d = vec![0.0f32; sx * sy * nz];
        for l in 0..nz {
            for j in 0..sy {
                for i in 0..sx {
                    d[at(i, j, l)] = self.density(k, pos(i as f32, j as f32, l as f32));
                }
            }
        }
        let mut ids = vec![u32::MAX; sx * sy * nz];
        for l in 0..nz - 1 {
            for j in 0..sy - 1 {
                for i in 0..sx - 1 {
                    let c = |a: usize| d[at(i + (a & 1), j + (a >> 1 & 1), l + (a >> 2))];
                    let v: [f32; 8] = std::array::from_fn(c);
                    let inside = v.iter().filter(|x| **x > 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let (mut sum, mut cnt) = (Vec3::ZERO, 0.0);
                    for a in 0..8usize {
                        for b in [1usize, 2, 4] {
                            if a & b == 0 && (v[a] > 0.0) != (v[a | b] > 0.0) {
                                let t = v[a] / (v[a] - v[a | b]);
                                let mut q = Vec3::new((a & 1) as f32, (a >> 1 & 1) as f32, (a >> 2) as f32);
                                match b {
                                    1 => q.x = t,
                                    2 => q.y = t,
                                    _ => q.z = t,
                                }
                                sum += q;
                                cnt += 1.0;
                            }
                        }
                    }
                    let q = sum / cnt;
                    let p = pos(i as f32 + q.x, j as f32 + q.y, l as f32 + q.z);
                    let g = Vec3::new(
                        v[1] + v[3] + v[5] + v[7] - v[0] - v[2] - v[4] - v[6],
                        v[2] + v[3] + v[6] + v[7] - v[0] - v[1] - v[4] - v[5],
                        v[4] + v[5] + v[6] + v[7] - v[0] - v[1] - v[2] - v[3],
                    );
                    let nrm = (-g).normalize_or(Vec3::Z);
                    ids[at(i, j, l)] = self.vertex(k, &mut buf, p, nrm, tint, deep);
                }
            }
        }
        // One quad per grid edge that crosses the surface.
        for l in 0..nz - 1 {
            for j in 1..=n {
                for i in 1..=n {
                    let a = d[at(i, j, l)] > 0.0;
                    for axis in 0..3 {
                        let (di, dj, dl) = [(1, 0, 0), (0, 1, 0), (0, 0, 1)][axis];
                        if axis != 2 && l == 0 {
                            continue;
                        }
                        let b = d[at(i + di, j + dj, l + dl)] > 0.0;
                        if a == b {
                            continue;
                        }
                        let mut q = match axis {
                            0 => [at(i, j - 1, l - 1), at(i, j, l - 1), at(i, j, l), at(i, j - 1, l)],
                            1 => [at(i - 1, j, l - 1), at(i - 1, j, l), at(i, j, l), at(i, j, l - 1)],
                            _ => [at(i - 1, j - 1, l), at(i, j - 1, l), at(i, j, l), at(i - 1, j, l)],
                        }
                        .map(|c| ids[c]);
                        if q.contains(&u32::MAX) {
                            continue;
                        }
                        if !a {
                            q.reverse();
                        }
                        buf.idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
                    }
                }
            }
        }
        buf.into_mesh()
    }

    fn vertex(&self, k: Rock, buf: &mut MeshBuf, p: Vec3, n: Vec3, tint: Vec3, deep: Vec3) -> u32 {
        let any = |x: f32, y: f32| {
            self.idx(x.floor() as i32, y.floor() as i32).map_or(0.0, |i| self.fill[i])
        };
        // Occlusion: what stands around this point, and how deep inside the hill it lies.
        let o = Vec2::new(p.x, p.y) + n.truncate() * 0.55;
        let mut near = 0.0;
        for (dx, dy) in [(0.45, 0.0), (-0.45, 0.0), (0.0, 0.5), (0.5, 0.9), (-0.5, 0.9), (0.0, 1.1)] {
            near += any(o.x + dx, o.y + dy);
        }
        let inside = ((HALF - p.z) / 1.4).clamp(0.0, 1.0);
        let mut ao = 1.0 - (near / 6.0) * (0.25 + 0.75 * inside) * 0.95;
        let hollow = p.z < HALF - 0.35 && self.was_ground(p.x.floor() as i32, (p.y + n.y * 0.4).floor() as i32);
        if hollow && n.y < 0.6 {
            ao *= 0.62;
        }
        let ao = ao.clamp(0.14, 1.0);
        // Natural tops carry grass, snow or ash. Dug floors stay bare.
        let (cx, cy) = (p.x.floor() as i32, (p.y - 0.3).floor() as i32);
        let below = self.was_ground(cx, cy);
        let bare = self.was_ground(cx, cy + 1);
        let lip = (((p.y - 0.3).rem_euclid(1.0) - 0.42) * 2.6).clamp(0.0, 1.0);
        let cover = if k == Rock::Earth && below && !bare {
            (n.y * 0.75 + 0.35).clamp(0.0, 1.0) * lip.max(n.y.max(0.0))
        } else {
            0.0
        };
        let mut depth = 0;
        while depth < 9 && self.was_ground(cx, cy + 1 + depth) {
            depth += 1;
        }
        let broad = noise(Vec3::new(p.x * 0.22, p.y * 0.5, 4.0)) * 0.14;
        let white = [(0.0, -0.3), (0.0, 0.2), (0.4, 0.0), (-0.4, 0.0)]
            .iter()
            .any(|(dx, dy)| self.idx((p.x + dx).floor() as i32, (p.y + dy).floor() as i32).is_some_and(|i| self.snow[i] && self.fill[i] > 0.05));
        if k == Rock::Earth && white {
            // Blue in the hollows and down the sides, so a heap reads as a heap.
            let lit = (n.y * 0.55 + 0.45 + broad * 0.6).clamp(0.0, 1.0) * ao.max(0.5);
            let c = Vec3::new(0.50, 0.62, 0.86).lerp(Vec3::splat(1.1), lit);
            return buf.vert(p, n, [c.x, c.y, c.z, 1.0], 0.85);
        }
        if k == Rock::Granite {
            // Pale and cracked in every world, so nobody takes it for something to dig.
            let crack = (1.0 - noise(Vec3::new(p.x * 0.8 + p.y * 0.3, p.y * 0.9, 2.0 + p.z * 0.5)).abs() * 11.0).clamp(0.0, 1.0);
            let c = Vec3::new(0.80, 0.77, 0.70).lerp(Vec3::new(0.16, 0.13, 0.17), crack) * (1.0 + noise(p * 4.0) * 0.14) * ao.max(0.5);
            return buf.vert(p, n, [c.x, c.y, c.z, 1.0], 0.0);
        }
        let depth = if p.y < 0.0 { 9.0 - p.y * 0.2 } else { depth as f32 };
        let mut c = tint.lerp(deep, (depth / 8.0 + broad).clamp(0.0, 1.0)) * (1.0 + broad);
        c = c.lerp(Vec3::splat(1.0), cover) * ao;
        buf.vert(p, n, [c.x, c.y, c.z, 1.0], cover)
    }
}

/// Where a liquid stands and what surrounds it, as one number: the same number, the same mesh.
/// Zero when there is none.
pub fn liquid_key(sim: &Sim, kind: Cell) -> u64 {
    let mut key = 0u64;
    for (i, _) in sim.grid.iter().enumerate().filter(|(_, c)| **c == kind) {
        let (x, y) = (i as i32 % sim.w, i as i32 / sim.w);
        let walls = (sim.solid(x - 1, y) as u64) << 2 | (sim.solid(x + 1, y) as u64) << 1 | sim.solid(x, y - 1) as u64;
        // A room anywhere below keeps the fall short, see `liquid_mesh`.
        let walls = walls << 1 | (kind == Cell::Hazard && room_below(sim, kind, x, y)) as u64;
        key = (key ^ ((i as u64 + 1) << 4 | walls)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23);
    }
    key
}

fn room_below(sim: &Sim, kind: Cell, x: i32, y: i32) -> bool {
    (0..y).any(|k| sim.get(x, k) != kind && !sim.solid(x, k))
}

/// Pools and the falls that spill from them over the front edge.
pub fn liquid_mesh(sim: &Sim, kind: Cell) -> Mesh {
    let mut b = MeshBuf::default();
    let haz = |x: i32, y: i32| x >= 0 && x < sim.w && y >= 0 && sim.get(x, y) == kind;
    let c = [1.0; 4];
    let z1 = HALF + 0.10;
    // Height of the surface of cell (x, y) at its edge towards `d`; moving water slopes.
    let edge = |x: i32, y: i32, d: i32| {
        let own = y as f32 + 0.78;
        if kind != Cell::Flood || sim.solid(x + d, y) {
            return own;
        }
        match [y + 1, y, y - 1].into_iter().find(|k| haz(x + d, *k) && !haz(x + d, k + 1)) {
            Some(k) => (own + k as f32 + 0.78) * 0.5,
            None if haz(x + d, y) => y as f32 + 1.0,
            None => y as f32 + 0.32,
        }
    };
    for x in 0..sim.w {
        for y in 0..sim.h {
            if !haz(x, y) {
                continue;
            }
            let (l, r) = (x as f32, x as f32 + 1.0);
            let open = !haz(x, y + 1);
            let full = y as f32 + 1.0;
            let (tl, tr) = if open { (edge(x, y, -1), edge(x, y, 1)) } else { (full, full) };
            if open {
                let up = Vec3::new(tl - tr, 1.0, 0.0).normalize();
                b.quad(
                    [Vec3::new(l, tl, HALF - 0.1), Vec3::new(r, tr, HALF - 0.1), Vec3::new(r, tr, BACK), Vec3::new(l, tl, BACK)],
                    up,
                    c,
                );
                // A curled lip joins the pool to the fall.
                let mid = Vec3::new(0.0, 0.7, 0.7);
                let a = [
                    b.vert(Vec3::new(l, tl, HALF - 0.1), up, c, 0.0),
                    b.vert(Vec3::new(r, tr, HALF - 0.1), up, c, 0.0),
                    b.vert(Vec3::new(l, tl - 0.06, z1 - 0.04), mid, c, 0.0),
                    b.vert(Vec3::new(r, tr - 0.06, z1 - 0.04), mid, c, 0.0),
                    b.vert(Vec3::new(l, tl - 0.22, z1), Vec3::Z, c, 0.0),
                    b.vert(Vec3::new(r, tr - 0.22, z1), Vec3::Z, c, 0.0),
                ];
                b.idx.extend([a[2], a[3], a[1], a[2], a[1], a[0], a[4], a[5], a[3], a[4], a[3], a[2]]);
            }
            // Pools spill off the edge of the world, unless there is a room below them that the fall
            // would hide; running water ends where it lands.
            let bottom = if haz(x, y - 1) || (kind == Cell::Flood && sim.solid(x, y - 1)) || (kind == Cell::Hazard && room_below(sim, kind, x, y)) {
                y as f32
            } else if kind == Cell::Flood {
                y as f32 - 0.7
            } else {
                -12.0
            };
            let lip = if open { 0.22 } else { 0.0 };
            b.quad(
                [Vec3::new(l, bottom, z1), Vec3::new(r, bottom, z1), Vec3::new(r, tr - lip, z1), Vec3::new(l, tl - lip, z1)],
                Vec3::Z,
                c,
            );
        }
    }
    b.into_mesh()
}

/// One built block: deck planks on cross beams, spanning a cell. Origin at the cell's corner.
pub fn deck_mesh() -> Mesh {
    let mut b = MeshBuf::default();
    let z = HALF - 0.22;
    for i in 0..4 {
        let x = 0.02 + i as f32 * 0.245;
        let j = hash3(i, 3, 5);
        let c = 0.85 + 0.3 * hash3(i, 1, 2);
        b.slab(
            Vec3::new(x, 0.86 + 0.012 * j, -z - 0.06 * j),
            Vec3::new(x + 0.225, 0.99 + 0.008 * j, z + 0.10 * j),
            0.02,
            [c, c, c, 1.0],
        );
    }
    for s in [-0.72f32, 0.72] {
        b.slab(Vec3::new(0.0, 0.62, s - 0.09), Vec3::new(1.0, 0.86, s + 0.09), 0.025, [0.72, 0.68, 0.64, 1.0]);
    }
    for (x, y) in [(0.14, 0.99), (0.38, 0.99), (0.63, 0.99), (0.88, 0.99)] {
        for s in [-0.72f32, 0.72] {
            b.slab(Vec3::new(x - 0.02, y, s - 0.02), Vec3::new(x + 0.02, y + 0.018, s + 0.02), 0.005, [0.12, 0.12, 0.13, 1.0]);
        }
    }
    b.into_mesh()
}
