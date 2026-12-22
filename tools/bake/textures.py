"""Bakes the tiling surface library used by the detail shader (src/detail.wgsl).

Writes two vertical strips of 512x512 layers:
  assets/textures/albedo.jpg   sRGB colour
  assets/textures/relief.jpg   R,G = tangent-space normal, B = height
Everything is generated here, so no third-party textures are involved.
Usage: python tools/bake/textures.py
"""
import os
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.spatial import cKDTree

N = 512
OUT = os.path.join(os.path.dirname(__file__), "..", "..", "assets", "textures")
YY, XX = np.mgrid[0:N, 0:N].astype(np.float32) / N


def norm(a):
    return (a - a.min()) / (a.max() - a.min() + 1e-9)


def spectral(seed, beta, lo=1, hi=256, sx=1.0, sy=1.0):
    """Tileable noise with a power-law spectrum; sx/sy stretch it along an axis."""
    r = np.random.default_rng(seed)
    f = np.fft.fft2(r.standard_normal((N, N)))
    ky = np.fft.fftfreq(N, 1 / N)[:, None] * sy
    kx = np.fft.fftfreq(N, 1 / N)[None, :] * sx
    k = np.hypot(kx, ky)
    amp = np.where((k >= lo) & (k <= hi), np.maximum(k, 1e-3) ** (-beta / 2), 0)
    out = np.real(np.fft.ifft2(f * amp))
    return (out / (out.std() + 1e-9)).astype(np.float32)


def u(a, k=2.0):
    """Squashes unit-variance noise to 0..1."""
    return 0.5 + 0.5 * np.tanh(a / k)


def warp(img, dx, dy):
    return map_coordinates(img, [(YY + dy) * N, (XX + dx) * N], order=1, mode="wrap")


def cells(seed, n, warp_amt=0.0, jitter=1.0):
    """Tileable Worley noise: nearest, second nearest distance (in cell sizes) and cell id."""
    r = np.random.default_rng(seed)
    g = int(round(np.sqrt(n)))
    gy, gx = np.mgrid[0:g, 0:g]
    pts = np.stack([(gx + 0.5 + jitter * (r.random((g, g)) - 0.5)) / g,
                    (gy + 0.5 + jitter * (r.random((g, g)) - 0.5)) / g], -1).reshape(-1, 2) % 1.0
    x = XX + warp_amt * spectral(seed + 1, 4.2, 2, 28)
    y = YY + warp_amt * spectral(seed + 2, 4.2, 2, 28)
    q = np.stack([x, y], -1).reshape(-1, 2) % 1.0
    d, i = cKDTree(pts, boxsize=1.0).query(q, k=2)
    d = (d * g).reshape(N, N, 2)
    return d[..., 0], d[..., 1], r.random(len(pts))[i[:, 0]].reshape(N, N)


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def ramp(t, stops):
    t = np.clip(t, 0, 1)
    xs = [s[0] for s in stops]
    cs = np.array([[int(s[1][i:i + 2], 16) / 255 for i in (0, 2, 4)] for s in stops])
    return np.stack([np.interp(t, xs, cs[:, c]) for c in range(3)], -1)


def shade(c, h, amt=0.5):
    """Darkens creases: a cheap cavity term baked into the colour."""
    cav = h - gaussian_filter(h, 7, mode="wrap")
    return c * (1 + amt * np.clip(cav * 5, -0.8, 0.5))[..., None]


LAYERS = []


def layer(name, albedo, height, bump):
    h = norm(height)
    gy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * 0.5 * bump * N / 32
    gx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 0.5 * bump * N / 32
    inv = 1 / np.sqrt(gx * gx + gy * gy + 1)
    relief = np.stack([-gx * inv * 0.5 + 0.5, gy * inv * 0.5 + 0.5, h], -1)
    LAYERS.append((name, np.clip(albedo, 0, 1), relief))


# 0 soil: packed earth with bedded stones
f1, f2, cid = cells(10, 144, 0.012)
big1, big2, bid = cells(11, 30, 0.02)
grain = spectral(12, 1.6, 6)
stone = smooth(0.06, 0.3, f2 - f1) * (cid > 0.68)
big = smooth(0.04, 0.22, big2 - big1) * (bid > 0.62)
soil_h = 0.42 * u(spectral(13, 2.4)) + 0.10 * u(grain) + 0.34 * stone * (0.6 + 0.4 * cid) + 0.55 * big
c = ramp(0.55 * u(spectral(14, 2.2)) + 0.45 * u(grain), [(0, "2e2118"), (0.45, "5c4633"), (0.8, "7f6549"), (1, "a48c6c")])
sc = ramp(0.6 * cid + 0.4 * u(grain), [(0, "5d5347"), (0.6, "8d8272"), (1, "b9ae9a")])
m = np.clip(stone * 0.85 + big, 0, 1)[..., None]
layer("soil", shade(c * (1 - m) + sc * m, soil_h, 0.9), soil_h, 1.6)

# 1 turf seen from above: overlapping blades
g = np.zeros((N, N), np.float32)
tone = np.zeros((N, N), np.float32)
r = np.random.default_rng(20)
for _ in range(9000):
    x, y, a, ln = r.random() * N, r.random() * N, r.random() * 6.283, 10 + r.random() * 22
    t = np.linspace(0, 1, int(ln * 1.5))
    bend = (r.random() - 0.5) * 1.4
    px = (x + np.cos(a + bend * t) * t * ln).astype(int) % N
    py = (y + np.sin(a + bend * t) * t * ln).astype(int) % N
    z = 0.25 + 0.75 * t * (0.5 + 0.5 * r.random())
    top = z > g[py, px]
    g[py[top], px[top]] = z[top]
    tone[py[top], px[top]] = r.random()
g = gaussian_filter(g, 0.7, mode="wrap")
c = ramp(0.65 * g + 0.2 * tone + 0.15 * u(spectral(21, 2.4)), [(0, "141c0b"), (0.4, "36491f"), (0.75, "61773a"), (1, "9fa968")])
layer("turf", c, g, 1.1)

# 2 glacier ice: smooth body, deep cracks, trapped air
f1, f2, cid = cells(30, 25, 0.03)
a1, a2, _ = cells(31, 169, 0.02)
crack = np.exp(-((f2 - f1) / 0.035) ** 2) + 0.35 * np.exp(-((a2 - a1) / 0.05) ** 2)
strata = spectral(32, 2.4, 1, 80, sx=5)
bub = (spectral(33, 0.4, 30) > 2.4).astype(np.float32)
h = 0.6 * u(strata) + 0.25 * cid - 0.35 * crack + 0.12 * u(spectral(34, 2.0))
c = ramp(0.5 * u(strata) + 0.3 * cid + 0.2 * u(spectral(35, 2.2)), [(0, "2f6b8f"), (0.45, "6fb0cc"), (0.8, "b4dcea"), (1, "e6f6fb")])
c = c + (0.35 * np.clip(crack, 0, 1) + 0.25 * gaussian_filter(bub, 1))[..., None] * np.array([0.8, 0.95, 1.0])
layer("ice", c, h, 0.9)

# 3 snow: wind-packed drifts with crystals
h = 0.8 * u(spectral(40, 2.8)) + 0.2 * u(spectral(41, 1.0, 20))
c = ramp(h + 0.06 * spectral(42, 0.3, 40), [(0, "c3d4e6"), (0.5, "e6eef6"), (1, "fdfeff")])
layer("snow", c, h, 0.7)

# 4 basalt: fractured dark rock, low cracks glow in the shader
f1, f2, cid = cells(50, 49, 0.035)
b1, b2, bid = cells(51, 256, 0.02)
edge = smooth(0.0, 0.16, f2 - f1)
h = 0.55 * edge * (0.6 + 0.4 * cid) + 0.2 * smooth(0, 0.3, b2 - b1) * bid + 0.25 * u(spectral(52, 2.0))
c = ramp(0.5 * u(spectral(53, 1.8)) + 0.3 * cid + 0.2 * bid, [(0, "17131a"), (0.5, "352d33"), (0.85, "584a4a"), (1, "7a6660")])
layer("basalt", shade(c, h, 0.9), h, 1.8)

# 5 ash and cinder
f1, f2, cid = cells(60, 400, 0.01)
peb = smooth(0.05, 0.35, f2 - f1) * (cid > 0.6)
h = 0.5 * u(spectral(61, 2.2)) + 0.3 * peb + 0.2 * u(spectral(62, 1.0, 10))
c = ramp(0.6 * u(spectral(63, 1.8)) + 0.4 * cid * peb, [(0, "2a2324"), (0.5, "594a48"), (1, "9a8378")])
layer("ash", shade(c, h, 0.7), h, 1.3)

# 6 oak planks: grain runs along x, joints every quarter
v = YY * 4
plank = np.floor(v)
joint = smooth(0.0, 0.05, np.minimum(v % 1, 1 - v % 1))
gr = spectral(70, 2.0, 2, 256, sx=14, sy=1.0)
rings = np.sin((YY * 34 + 1.1 * spectral(71, 3.0, 1, 24, sx=5) + plank * 1.7) * 6.283)
knot1, _, kid = cells(72, 9)
knot = np.exp(-(knot1 / 0.16) ** 2) * (kid > 0.55)
h = joint * (0.55 + 0.16 * u(gr) + 0.08 * rings) - 0.2 * knot
pt = np.random.default_rng(73).random(4)[plank.astype(int) % 4]
c = ramp(0.35 * u(gr) + 0.18 * (rings * 0.5 + 0.5) + 0.35 * pt + 0.12 * u(spectral(74, 2.0)) - 0.5 * knot,
         [(0, "3b2312"), (0.35, "79502a"), (0.7, "a97a45"), (1, "d0a568")])
layer("oak", c * (0.25 + 0.75 * joint)[..., None], h, 1.2)

# 7 worn steel: brushed, scratched, rust in the pits
br = spectral(80, 1.2, 4, 256, sx=26)
sc = np.zeros((N, N), np.float32)
r = np.random.default_rng(81)
for _ in range(260):
    x, y, a, ln = r.random() * N, r.random() * N, r.random() * 6.283, 20 + r.random() * 150
    t = np.arange(0, ln, 0.6)
    sc[(y + np.sin(a) * t).astype(int) % N, (x + np.cos(a) * t).astype(int) % N] = 0.4 + 0.6 * r.random()
rust = smooth(0.62, 0.86, u(spectral(82, 2.2), 1.4)) * u(spectral(83, 1.2, 8), 1.0)
h = 0.6 + 0.10 * u(br) - 0.25 * gaussian_filter(sc, 0.6) - 0.25 * rust
c = ramp(0.55 + 0.25 * (u(br) - 0.5) + 0.4 * gaussian_filter(sc, 0.5), [(0, "3c4046"), (0.5, "7d838b"), (1, "ccd2d8")])
rc = ramp(u(spectral(84, 1.5, 6)), [(0, "3a1c0e"), (0.6, "7a3d1b"), (1, "b06a32")])
layer("steel", c * (1 - rust[..., None]) + rc * rust[..., None], h, 0.7)

# 8 knitted jersey (neutral, tinted by the garment colour)
px, py = XX * 48, YY * 40
col = np.abs((px % 1) - 0.5) * 2
v = (py + 0.9 * col) % 1
stitch = np.sqrt(np.clip(1 - (col * 1.0 - 0.45) ** 2 * 3.2, 0, 1)) * np.sin(v * np.pi) ** 0.7
fz = spectral(90, 0.8, 30)
h = stitch + 0.05 * fz
c = np.repeat((0.60 + 0.34 * stitch + 0.025 * fz + 0.05 * spectral(91, 2.6))[..., None], 3, -1)
layer("jersey", c, h, 0.9)

# 9 denim twill (neutral)
tw = 0.5 + 0.5 * np.sin((XX * 64 + YY * 64) * 6.283)
th = 0.5 + 0.5 * np.sin(XX * 128 * 6.283)
slub = spectral(100, 1.2, 4, 256, sy=12)
h = 0.6 * tw + 0.25 * th + 0.1 * u(slub)
c = np.repeat((0.52 + 0.28 * tw + 0.08 * slub * 0.6 + 0.06 * spectral(101, 2.4))[..., None], 3, -1)
layer("denim", c, h, 0.7)

# 10 skin: pores and soft mottling (neutral-warm)
f1, f2, _ = cells(110, 1600, 0.004)
pore = np.exp(-(f1 / 0.22) ** 2)
h = smooth(0, 0.35, f2 - f1) * 0.5 - 0.5 * pore + 0.2 * u(spectral(111, 2))
mott = spectral(112, 2.2)
c = np.stack([0.95 + 0.015 * mott, 0.90 + 0.035 * mott, 0.88 + 0.04 * mott], -1) - 0.06 * pore[..., None]
layer("skin", c, h, 0.25)

# 11 leather
f1, f2, cid = cells(120, 900, 0.006)
h = 0.5 * smooth(0.0, 0.3, f2 - f1) * (0.7 + 0.3 * cid) + 0.5 * u(spectral(121, 2.4))
c = np.repeat((0.72 + 0.14 * smooth(0, 0.3, f2 - f1) + 0.06 * spectral(122, 2.0))[..., None], 3, -1)
layer("leather", shade(c, h, 0.5), h, 0.7)

# 12 hair strands along y
st = spectral(130, 1.0, 6, 256, sy=22)
lock = spectral(131, 2.0, 3, 40, sy=8)
h = 0.6 * u(st, 1.4) + 0.4 * u(lock)
c = np.repeat((0.45 + 0.4 * u(st, 1.4) + 0.2 * u(lock))[..., None], 3, -1)
layer("hair", c, h, 1.2)

# 13 honed limestone blocks for the gate
bx, by = XX * 2, YY * 4
bx = bx + 0.5 * (np.floor(by) % 2)
j = smooth(0.0, 0.035, np.minimum(np.minimum(bx % 1, 1 - bx % 1) * 2, np.minimum(by % 1, 1 - by % 1)))
pit = smooth(1.2, 2.2, spectral(140, 1.2, 12))
bid = np.random.default_rng(141).random((4, 3))[np.floor(by).astype(int) % 4, np.floor(bx).astype(int) % 2]
h = j * (0.75 + 0.12 * u(spectral(142, 2.2)) + 0.08 * bid) - 0.2 * pit
c = ramp(0.45 * u(spectral(143, 2.0)) + 0.35 * bid + 0.2 * u(spectral(144, 1.0, 12)), [(0, "8d7f69"), (0.5, "bdae93"), (1, "e6dcc4")])
layer("limestone", c * (0.45 + 0.55 * j)[..., None] * (1 - 0.35 * pit)[..., None], h, 1.0)

os.makedirs(OUT, exist_ok=True)
al = np.concatenate([a for _, a, _ in LAYERS])
rl = np.concatenate([b for _, _, b in LAYERS])
Image.fromarray((al * 255).astype(np.uint8)).save(os.path.join(OUT, "albedo.jpg"), quality=88, subsampling=0)
Image.fromarray((np.clip(rl, 0, 1) * 255).astype(np.uint8)).save(os.path.join(OUT, "relief.jpg"), quality=90, subsampling=0)
print(len(LAYERS), [n for n, _, _ in LAYERS])
