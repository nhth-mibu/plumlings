"""Sculpts the zemming, tools and props as signed-distance fields and writes them to glTF.

  assets/models/zemming.glb      full detail
  assets/models/zemming_lo.glb   lighter copy for phones and the Low preset
Mesh order is the PARTS list at the bottom; src/game.rs loads them by index.
Local position is stored in TEXCOORD_0/1 so the detail shader can texture without seams.
Usage: python tools/bake/figure.py [preview.png]
"""
import json
import os
import struct
import sys
import numpy as np

OUT = os.path.join(os.path.dirname(__file__), "..", "..", "assets", "models")
V = lambda *a: np.array(a, np.float64)


# ---------- distance field toolkit (points p are (n, 3)) ----------
def ln(v):
    return np.sqrt((v * v).sum(-1))


def ell(p, c, r):
    q = p - V(*c)
    r = V(*r)
    k0 = ln(q / r)
    k1 = ln(q / (r * r))
    return k0 * (k0 - 1) / np.maximum(k1, 1e-9)


def cap(p, a, b, ra, rb=None):
    a, b = V(*a), V(*b)
    rb = ra if rb is None else rb
    ab = b - a
    t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
    return ln(p - a - t[:, None] * ab) - (ra + (rb - ra) * t)


def box(p, c, h, r=0.0):
    q = np.abs(p - V(*c)) - (V(*h) - r)
    return ln(np.maximum(q, 0)) + np.minimum(q.max(-1), 0) - r


def cyl(p, c, r, h, axis=1, rnd=0.0):
    q = p - V(*c)
    o = [i for i in range(3) if i != axis]
    d = np.stack([np.hypot(q[:, o[0]], q[:, o[1]]) - r + rnd, np.abs(q[:, axis]) - h + rnd], -1)
    return ln(np.maximum(d, 0)) + np.minimum(d.max(-1), 0) - rnd


def torus(p, c, R, r, axis=1):
    q = p - V(*c)
    o = [i for i in range(3) if i != axis]
    return np.hypot(np.hypot(q[:, o[0]], q[:, o[1]]) - R, q[:, axis]) - r


def su(a, b, k):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b + (a - b) * h - k * h * (1 - h)


def ss(a, b, k):
    return -su(-a, b, k)


def rot(p, axis, a, c=(0, 0, 0)):
    q = p - V(*c)
    i, j = [(1, 2), (2, 0), (0, 1)][axis]
    s, co = np.sin(a), np.cos(a)
    r = q.copy()
    r[:, i] = co * q[:, i] + s * q[:, j]
    r[:, j] = -s * q[:, i] + co * q[:, j]
    return r + V(*c)


def mx(p):
    q = p.copy()
    q[:, 0] = np.abs(q[:, 0])
    return q


# ---------- meshing: surface nets, then snap vertices to the true surface ----------
def mesh(f, lo, hi, step):
    lo, hi = V(*lo) - 2 * step, V(*hi) + 2 * step
    n = np.ceil((hi - lo) / step).astype(int) + 1
    ax = [lo[i] + step * np.arange(n[i]) for i in range(3)]
    g = np.stack(np.meshgrid(*ax, indexing="ij"), -1).reshape(-1, 3)
    d = np.concatenate([f(c) for c in np.array_split(g, max(1, len(g) // 200000))]).reshape(n)
    s = d < 0
    cs = [s[i:n[0] - 1 + i, j:n[1] - 1 + j, k:n[2] - 1 + k] for i in (0, 1) for j in (0, 1) for k in (0, 1)]
    cnt = sum(c.astype(int) for c in cs)
    act = (cnt > 0) & (cnt < 8)
    idx = -np.ones(act.shape, int)
    idx[act] = np.arange(act.sum())
    ijk = np.argwhere(act)
    acc, w = np.zeros((len(ijk), 3)), np.zeros(len(ijk))
    corners = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]
    for a in corners:
        for x in range(3):
            if a[x] == 0:
                b = list(a)
                b[x] = 1
                da = d[tuple((ijk + a).T)]
                db = d[tuple((ijk + b).T)]
                m = (da < 0) != (db < 0)
                t = np.where(m, da / np.where(m, da - db, 1), 0)
                pt = ijk + V(*a)
                pt[:, x] += t
                acc[m] += pt[m]
                w[m] += 1
    v = lo + step * acc / w[:, None]
    tris = []
    for x in range(3):
        o1, o2 = (x + 1) % 3, (x + 2) % 3
        sl0 = [slice(1, -1)] * 3
        sl1 = [slice(1, -1)] * 3
        sl0[x], sl1[x] = slice(0, -1), slice(1, None)
        a, b = s[tuple(sl0)], s[tuple(sl1)]
        for flip, m in ((False, a & ~b), (True, ~a & b)):
            e = np.argwhere(m) + 1
            e[:, x] -= 1
            u1, u2 = np.eye(3, dtype=int)[o1], np.eye(3, dtype=int)[o2]
            q = [idx[tuple((e - u1 - u2).T)], idx[tuple((e - u2).T)], idx[tuple(e.T)], idx[tuple((e - u1).T)]]
            if flip:
                q = q[::-1]
            tris += [np.stack([q[0], q[1], q[2]], -1), np.stack([q[0], q[2], q[3]], -1)]
    t = np.concatenate(tris)

    def grad(p, e):
        return np.stack([f(p + V(*(e if i == j else 0 for j in range(3)))) - f(p - V(*(e if i == j else 0 for j in range(3))))
                         for i in range(3)], -1) / (2 * e)
    for _ in range(3):
        gr = grad(v, step * 0.2)
        dv = f(v)[:, None] * gr / np.maximum((gr * gr).sum(-1), 0.2)[:, None]
        v = v - np.clip(dv, -step * 0.4, step * 0.4)
    nrm = grad(v, step * 0.25)
    nrm /= np.maximum(ln(nrm), 1e-9)[:, None]
    return v, nrm, t


def lin(h):
    c = V(*(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)))
    return np.where(c < 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def paint(base, *layers):
    """Vertex colours: base plus (colour, mask function) layers."""
    def g(p):
        c = np.tile(lin(base), (len(p), 1))
        for col, m in layers:
            k = np.clip(m(p), 0, 1)[:, None]
            c = c * (1 - k) + lin(col) * k
        return c
    return g


def fall(d, w):
    return np.exp(-np.maximum(d, 0) ** 2 / (w * w))


# ---------- the zemming (body space: origin at the hips) ----------
STYLES = dict(
    mochi=dict(kind="dot", bun=((0, 0.2700, 0.002), (0.088, 0.064, 0.074)), eye=(0.0430, 0.2680, 0.0095, 0.0130), mouth=(0.2560, 0.0125), brow=0.0125, brow_w=0.0019, cheek=(0.0610, 0.2500)),
    spark=dict(kind="spark", bun=((0, 0.2700, 0.004), (0.079, 0.060, 0.070)), chin=((0, 0.2240, 0.030), (0.030, 0.018, 0.026)), eye=(0.0350, 0.2740, 0.0175, 0.0235), mouth=(0.2420, 0.0150),
               brow=0.0080, brow_w=0.0019, cheek=(0.0560, 0.2435), nose=((0, 0.2510, 0.0760), (0.0045, 0.0035, 0.0045))),
    puppy=dict(kind="button", bun=((0, 0.2690, 0.004), (0.083, 0.063, 0.072)), eye=(0.0370, 0.2720, 0.0185, 0.0195), mouth=(0.2430, 0.0140), brow=0.0095, brow_w=0.0026, cheek=(0.0600, 0.2440),
               nose=((0, 0.2560, 0.0780), (0.0095, 0.0075, 0.0080))),
)
STYLE = STYLES[os.environ.get("STYLE", "puppy")]
EX, EY = STYLE["eye"][:2]


def torso(p):
    q = mx(p)
    d = ell(p, (0, 0.135, -0.002), (0.066, 0.075, 0.049))
    d = su(d, ell(p, (0, 0.055, 0.004), (0.064, 0.05, 0.053)), 0.03)
    d = su(d, cap(q, (0.02, 0.178, -0.004), (0.074, 0.166, -0.004), 0.024, 0.026), 0.022)
    # soft folds at the waist and under the arms
    f = np.sin(p[:, 1] * 190 + 2.2 * np.sin(p[:, 0] * 38 + 1.0) + p[:, 2] * 30)
    d += 0.0016 * f * np.exp(-((p[:, 1] - 0.05) / 0.03) ** 2)
    f2 = np.sin((p[:, 0] * 1.0 + p[:, 1] * 1.4) * 120 + 1.5 * np.sin(p[:, 2] * 60))
    d += 0.0011 * f2 * np.exp(-((q[:, 0] - 0.06) / 0.022) ** 2)
    d = ss(d, p[:, 1] - 0.018, 0.006)
    hem = torus(p * V(1, 1, 1.24), (0, 0.021, 0.004), 0.0625, 0.0042)
    d = su(d, hem, 0.004)
    d = ss(d, cap(p, (0, 0.185, 0.004), (0, 0.25, 0.012), 0.033), 0.006)
    col = torus(rot(p, 0, 0.16, (0, 0.196, 0.002)), (0, 0.196, 0.002), 0.0345, 0.0052)
    return su(d, col, 0.005)


def pelvis(p):
    d = ell(p, (0, 0.006, 0), (0.056, 0.038, 0.046))
    d = su(d, cap(mx(p), (0.036, -0.004, 0), (0.04, -0.024, 0), 0.029), 0.014)
    return d


def head(p):
    """A round, soft head: full cheeks, hardly any chin or nose, nothing carved in. The face is drawn on."""
    q = mx(p)
    d = ell(p, (0, 0.302, -0.006), (0.071, 0.072, 0.074))
    d = su(d, ell(p, *STYLE["bun"]), 0.030)
    if "chin" in STYLE:
        d = su(d, ell(p, *STYLE["chin"]), 0.022)
    if "nose" in STYLE:
        d = su(d, ell(p, *STYLE["nose"]), 0.003)
    d = su(d, ell(q, (0.077, 0.276, -0.010), (0.011, 0.015, 0.010)), 0.005)
    return su(d, cap(p, (0, 0.175, -0.006), (0, 0.235, -0.010), 0.030, 0.030), 0.012)


def _tress(p, pts, w, t):
    """A flattened ribbon of hair through the given (y, z) points."""
    d = 1e9
    for (a, b) in zip(pts[:-1], pts[1:]):
        x = np.clip(p[:, 0], -w, w)
        q = p.copy()
        q[:, 0] -= x
        d1 = cap(q, (0, *a[:2]), (0, *b[:2]), a[2], b[2])
        d = d1 if isinstance(d, float) else su(d, d1, 0.010)
    return d


def hair(p):
    q = mx(p)
    d = ell(p, (0, 0.309, -0.014), (0.078, 0.073, 0.077))
    face = ell(p, (0, 0.262, 0.066), (0.070, 0.060, 0.060))
    d = ss(d, face, 0.008)
    d = ss(d, p[:, 1] - 0.256 - 0.35 * np.clip(p[:, 2] + 0.03, 0, 0.1), 0.010)
    d = ss(d, ell(q, (0.080, 0.285, -0.002), (0.018, 0.024, 0.020)), 0.006)
    d = su(d, cap(q, (0.071, 0.305, 0.022), (0.070, 0.268, 0.018), 0.0065, 0.0045), 0.006)
    # the Z: sweeps forward over the brow, snaps back, then forward again on top
    z = _tress(p, [(0.352, -0.050, 0.024), (0.368, 0.066, 0.023)], 0.038, 0)
    z = su(z, _tress(p, [(0.372, 0.062, 0.019), (0.418, -0.030, 0.021)], 0.034, 0), 0.010)
    z = su(z, _tress(p, [(0.424, -0.032, 0.020), (0.456, 0.040, 0.020), (0.470, 0.092, 0.011)], 0.030, 0), 0.010)
    d = su(d, z, 0.014)
    comb = np.sin(p[:, 0] * 520 + 1.6 * np.sin(p[:, 1] * 60 + p[:, 2] * 40)) + 0.6 * np.sin(p[:, 0] * 1130 + p[:, 1] * 50)
    return (d + 0.0011 * comb) * 0.8


# ---------- faces: flat shapes laid on the skin, like stickers ----------
def on_skin(skin, x, y, lift):
    """Points of the drawing (x, y), pushed onto the front of a head, and the skin's direction there."""
    z = np.full(len(x), 0.17)
    p = lambda z: np.stack([x, y, z], -1)
    for _ in range(80):
        z = z - np.clip(skin(p(z)), -0.01, 0.01) * 0.8
    e = 0.0015
    n = np.stack([skin(p(z) + e * a) - skin(p(z) - e * a) for a in np.eye(3)], -1)
    n /= np.maximum(ln(n), 1e-9)[:, None]
    return p(z) + n * lift, n


def soft_light(p, n):
    """Lights a face as comics do: evenly in front, with the shade kept to the rim."""
    front = np.clip(n[:, 2:3], 0, 1) ** 0.5 * np.clip((p[:, 1:2] - 0.205) / 0.02, 0, 1)
    n = n + V(-0.5, 0.8, 1.0) * 3.0 * front
    return n / ln(n)[:, None]


class Sticker:
    """Layers of flat shapes: (outline points or stroke, colour, height above the skin)."""

    def __init__(self, skin, layers):
        self.skin, self.layers = skin, layers

    def mesh(self):
        vs, ns, cs, ts, k = [], [], [], [], 0
        for i, (xy, tri, col) in enumerate(self.layers):
            v, n = on_skin(self.skin, xy[:, 0], xy[:, 1], 0.0012 + 0.00055 * i)
            vs.append(v)
            ns.append(soft_light(v, n))
            cs.append(np.tile(lin(col), (len(v), 1)) if isinstance(col, str) else col(xy))
            ts.append(tri + k)
            k += len(v)
        return np.concatenate(vs), np.concatenate(ns), np.concatenate(cs), np.concatenate(ts)


def blob(c, rx, ry, col, n=20, bend=0.0, cut=None, tip=0.0):
    """An oval. `cut` flattens it above that height (a laughing mouth), `tip` pulls the top to a point (a tear)."""
    a = np.arange(n) * 2 * np.pi / n
    rings = [np.zeros((1, 2))]
    for r in (0.5, 1.0):
        x, y = np.cos(a), np.sin(a)
        x = x * (1 - tip * np.clip(y, 0, 1))
        y = y + tip * 0.9 * np.clip(y, 0, 1) ** 3
        q = np.stack([x * rx, y * ry], -1) * r
        if cut is not None:
            q[:, 1] = np.minimum(q[:, 1], cut + bend * q[:, 0] ** 2)
        rings.append(q)
    xy = np.concatenate(rings) + np.array(c)
    i, k = np.arange(n), (np.arange(n) + 1) % n
    t = np.concatenate([np.stack([0 * i, 1 + i, 1 + k], -1), np.stack([1 + i, 1 + n + i, 1 + n + k], -1), np.stack([1 + i, 1 + n + k, 1 + k], -1)])
    return xy, t, col


def stroke(pts, w, col, n=12):
    """A pen stroke with round ends through three points."""
    a, b, c = (np.array(q, float) for q in pts)
    t = np.linspace(0, 1, n)[:, None]
    m = 2 * b - (a + c) / 2
    q = (1 - t) ** 2 * a + 2 * t * (1 - t) * m + t * t * c
    d = np.gradient(q, axis=0)
    d /= np.hypot(d[:, 0], d[:, 1])[:, None]
    q[0] -= d[0] * w * 0.5
    q[-1] += d[-1] * w * 0.5
    r = w * np.sqrt(np.clip(1 - (2 * t - 1) ** 6, 0.10, 1))
    side = np.stack([-d[:, 1], d[:, 0]], -1) * r
    xy = np.concatenate([q + side, q - side])
    i = np.arange(n - 1)
    return xy, np.concatenate([np.stack([i, n + i, n + i + 1], -1), np.stack([i, n + i + 1, i + 1], -1)]), col


def both(*layers):
    """The same on the other side of the face."""
    out = []
    for xy, t, col in layers:
        out += [(xy, t, col), (xy * [-1, 1], t[:, ::-1], col)]
    return out


def pair(f):
    """Eyes: the light falls on both from the same side."""
    return [q for l, r in zip(f(-1), f(1)) for q in (l, r)]


INK = "1d1014"


def eyes(skin=None):
    x, y, w, h = STYLE["eye"]
    kind = STYLE["kind"]

    def one(s):
        c = (s * x, y)
        at = lambda dx, dy: (c[0] + dx * w, c[1] + dy * h)
        if kind == "dot":
            return [blob(c, w, h, INK), blob(at(-0.30, 0.38), w * 0.36, h * 0.30, "ffffff", 12)]
        if kind == "spark":
            glow = lambda xy: lin("5a2a17") + (lin("f0a04a") - lin("5a2a17")) * np.clip((c[1] - 0.10 * h - xy[:, 1:2]) / (0.75 * h), 0, 1)
            return [blob(c, w, h, INK, 26), blob(at(0, -0.12), w * 0.80, h * 0.78, glow, 24), blob(at(0, 0.02), w * 0.42, h * 0.46, INK, 18),
                    stroke([at(-1.12 if s < 0 else -0.90, 0.42 if s < 0 else 0.55), at(0, 1.02), at(0.90 if s < 0 else 1.12, 0.55 if s < 0 else 0.42)], h * 0.12, INK),
                    blob(at(-0.32, 0.42), w * 0.36, h * 0.30, "ffffff", 14), blob(at(0.38, -0.46), w * 0.19, h * 0.15, "ffffff", 10)]
        glow = lambda xy: lin("2a1512") + (lin("9a5430") - lin("2a1512")) * np.clip((c[1] - 0.25 * h - xy[:, 1:2]) / (0.6 * h), 0, 1)
        return [blob(c, w, h, INK, 26), blob(at(0, -0.10), w * 0.80, h * 0.80, glow, 24),
                blob(at(-0.30, 0.36), w * 0.34, h * 0.32, "ffffff", 14), blob(at(0.36, -0.36), w * 0.16, h * 0.16, "ffffff", 10)]
    return Sticker(skin or head, pair(one))


def face(kind, skin=None, brow="4a2a14", y=0.0, blush="ff8f8f", w=1.0):
    """Eyebrows, cheeks and mouth in one mesh, so changing the expression only swaps a mesh."""
    ex, ey, ew, eh = STYLE["eye"]
    my, mw = STYLE["mouth"][0] + y, STYLE["mouth"][1] * w
    by = ey + eh + STYLE["brow"]
    bw = STYLE["brow_w"]
    cx, cy = STYLE["cheek"]
    out = both(blob((cx, cy), 0.0125, 0.0075, blush, 16))
    b = dict(glad=[(-0.009, 0.0), (0.001, 0.0045), (0.011, 0.0005)], sad=[(-0.011, 0.0075), (0.0, 0.0035), (0.010, -0.0030)], gasp=[(-0.009, 0.0065), (0.001, 0.0110), (0.011, 0.0070)])[kind]
    out += both(stroke([(ex + u, by + v) for u, v in b], bw, brow))
    if kind == "glad":
        out += [blob((0, my), mw, mw * 1.05, "7a1526", 22, 9.0, 0.0008), blob((0, my - mw * 0.62), mw * 0.58, mw * 0.36, "ff7d8c", 14),
                stroke([(-mw * 1.12, my + 0.0022), (0, my - 0.0002), (mw * 1.12, my + 0.0022)], 0.0017, INK)]
    elif kind == "sad":
        out += [stroke([(-mw * 0.80, my - 0.0085), (0, my - 0.0030), (mw * 0.80, my - 0.0085)], 0.0021, INK),
                blob((ex + ew * 0.55, ey - eh - 0.0085), 0.0062, 0.0078, "57bdf5", 16, tip=0.75), blob((ex + ew * 0.55 - 0.002, ey - eh - 0.0100), 0.0017, 0.0024, "ffffff", 8)]
    else:
        out += [blob((0, my - 0.0035), mw * 0.52, mw * 0.66, "7a1526", 18), blob((0, my - 0.0035 - mw * 0.30), mw * 0.32, mw * 0.22, "ff7d8c", 12)]
    return Sticker(skin or head, out)


def upper_arm(p):
    d = cap(p, (0, 0.002, 0), (0, -0.045, 0), 0.0268, 0.0275)
    d += 0.0012 * np.sin(p[:, 1] * 260 + 1.8 * np.sin(p[:, 0] * 90))
    d = ss(d, p[:, 1] + 0.052, 0.003)
    d = su(d, torus(p, (0, -0.0505, 0), 0.0245, 0.0034), 0.002)
    return np.minimum(d, cap(p, (0, -0.03, 0), (0, -0.074, 0), 0.0185, 0.0165))


def forearm(p):
    d = cap(p, (0, 0, 0), (0, -0.020, 0), 0.0165, 0.0178)
    d = su(d, cap(p, (0, -0.02, 0), (0, -0.058, 0), 0.0172, 0.0122), 0.006)
    palm = box(p, (0, -0.073, 0.002), (0.0085, 0.0145, 0.0135), 0.007)
    d = su(d, palm, 0.009)
    for i, z in enumerate((-0.0105, -0.0035, 0.0035, 0.0105)):
        L = (0.0175, 0.021, 0.022, 0.020)[i]
        k = (0.0, -0.0855, z)
        m = (0.0015, -0.0855 - L * 0.62, z * 1.12)
        e = (0.0075, -0.0855 - L * 1.05, z * 1.08)
        f = su(cap(p, k, m, 0.0046, 0.0043), cap(p, m, e, 0.0043, 0.0037), 0.0015)
        d = su(d, f, 0.0028)
    th = su(cap(p, (0.001, -0.068, 0.013), (0.004, -0.082, 0.021), 0.0055, 0.0048),
            cap(p, (0.004, -0.082, 0.021), (0.0075, -0.093, 0.0205), 0.0048, 0.004), 0.002)
    return su(d, th, 0.005)


def thigh(p):
    d = cap(p, (0, 0.006, 0), (0, -0.118, 0.002), 0.0325, 0.0262)
    f = np.sin(p[:, 1] * 170 + 2.0 * np.sin(p[:, 0] * 60 + p[:, 2] * 40))
    return d + 0.0013 * f * np.exp(-((p[:, 1] + 0.105) / 0.03) ** 2)


def shin(p):
    d = cap(p, (0, 0, 0.002), (0, -0.074, -0.001), 0.0262, 0.0252)
    f = np.sin(p[:, 1] * 230 + 2.4 * np.sin(p[:, 0] * 55 - p[:, 2] * 50))
    d += 0.0017 * f * (0.35 + np.exp(-((p[:, 1] + 0.066) / 0.02) ** 2))
    d = ss(d, p[:, 1] + 0.080, 0.004)
    return su(d, torus(p, (0, -0.0765, -0.001), 0.0240, 0.0048), 0.003)


def boot(p):
    d = cap(p, (0, -0.062, -0.002), (0, -0.092, -0.002), 0.0245, 0.0255)
    d = su(d, ell(p, (0, -0.099, 0.032), (0.0262, 0.0195, 0.040)), 0.016)
    d = np.maximum(d, -0.1125 - p[:, 1])
    lace = np.minimum.reduce([cap(p, (-0.012, y, z), (0.012, y, z), 0.0023) for y, z in
                              ((-0.0765, 0.0245), (-0.0815, 0.031), (-0.0855, 0.040))])
    d = su(d, lace, 0.002)
    q = p.copy()
    q[:, 2] = (q[:, 2] - 0.018)
    sole = np.maximum(ln(np.stack([q[:, 0] / 1.0, np.maximum(np.abs(q[:, 2]) - 0.030, 0)], -1)) - 0.0282 + 0.12 * np.maximum(-q[:, 2], 0) * 0.6,
                      np.abs(p[:, 1] + 0.1155) - 0.0052)
    return np.minimum(d, sole - 0.0012)


# ---------- gear ----------
def helmet(p):
    q = p - V(0, 0.325, -0.008)
    o = ell(q, (0, 0, 0), (0.093, 0.080, 0.100))
    d = np.maximum(np.abs(o + 0.001) - 0.0048, -q[:, 1])
    brim = np.maximum(np.abs(ell(q * V(1, 0, 1), (0, 0, 0.012), (0.099, 1, 0.120))) - 0.0, np.abs(q[:, 1] - 0.002)) - 0.004
    d = su(d, np.maximum(brim, -ell(q, (0, 0, 0), (0.088, 0.075, 0.095))), 0.004)
    for x in (-0.024, 0, 0.024):
        d = su(d, np.maximum(np.abs(o - 0.001) - 0.004, np.maximum(np.abs(q[:, 0] - x) - 0.0045, 0.01 - q[:, 1])), 0.003)
    lamp = np.minimum(cyl(q, (0, 0.040, 0.094), 0.017, 0.012, 2, 0.003), box(q, (0, 0.040, 0.080), (0.010, 0.010, 0.014), 0.002))
    return np.minimum(d, lamp)


def pickaxe(p):  # grip at the origin, handle along +y, blade along z
    d = cap(p, (0, -0.05, 0), (0, 0.165, 0), 0.0068, 0.0078)
    y = p[:, 1] - 0.168 + 5.5 * p[:, 2] ** 2
    w = np.clip(1 - np.abs(p[:, 2]) / 0.098, 0, 1)
    h = np.maximum(np.maximum(np.abs(y) - 0.0022 - 0.0115 * w, np.abs(p[:, 0]) - 0.0018 - 0.0085 * w), np.abs(p[:, 2]) - 0.098) * 0.8 - 0.0012
    return np.minimum(d, np.minimum(h, box(p, (0, 0.166, 0), (0.0125, 0.016, 0.0145), 0.003)))


def drill(p):  # jackhammer, grips at the origin, bit points down
    d = cyl(p, (0, -0.045, 0), 0.0235, 0.046, 1, 0.005)
    for y in (-0.02, -0.035, -0.05, -0.065):
        d = su(d, torus(p, (0, y, 0), 0.0235, 0.003), 0.0015)
    d = np.minimum(d, cap(p, (-0.062, 0, 0), (0.062, 0, 0), 0.0078))
    d = np.minimum(d, cyl(p, (0, -0.100, 0), 0.0145, 0.012, 1, 0.002))
    a = np.arctan2(p[:, 2], p[:, 0])
    bit = np.hypot(p[:, 0], p[:, 2]) - np.clip((p[:, 1] + 0.195) * 0.14, 0, 0.0098) - 0.0018 * np.cos(2 * (a + p[:, 1] * 150))
    return np.minimum(d, np.maximum(bit, np.abs(p[:, 1] + 0.150) - 0.045) * 0.8)


def hammer(p):
    d = cap(p, (0, -0.03, 0), (0, 0.10, 0), 0.0065, 0.0072)
    d = np.minimum(d, cyl(p, (0, 0.105, 0.020), 0.0135, 0.016, 2, 0.003))
    claw = np.maximum(np.abs(p[:, 1] - 0.107 + 7 * (p[:, 2] + 0.0) ** 2) - 0.0055, np.maximum(np.abs(p[:, 0]) - 0.0115, np.abs(p[:, 2] + 0.022) - 0.027))
    return np.minimum(d, np.maximum(claw, 0.0032 - np.abs(p[:, 0]) - 0.12 * (p[:, 2] + 0.022).clip(0)) - 0.001)


def axe(p):  # ice axe for climbing
    d = cap(p, (0, -0.045, 0), (0, 0.085, 0.006), 0.0062)
    y = p[:, 1] - 0.09 + 6 * np.maximum(p[:, 2], 0) ** 2
    w = np.clip(1 - p[:, 2] / 0.075, 0.12, 1)
    b = np.maximum(np.maximum(np.abs(y) - 0.0085 * w, np.abs(p[:, 0]) - 0.0035), np.abs(p[:, 2] - 0.025) - 0.05)
    return np.minimum(d, b * 0.8 - 0.0008)


def plank(p):
    d = box(p, (0, 0, 0), (0.105, 0.0125, 0.032), 0.003)
    return d + 0.0008 * np.sin(p[:, 2] * 380 + 1.5 * np.sin(p[:, 0] * 25))


def dynamite(p):
    d = 1e9 * np.ones(len(p))
    for x, y in ((-0.0125, 0), (0.0125, 0), (0, 0.021)):
        d = np.minimum(d, cyl(p, (x, 0, y), 0.0118, 0.036, 1, 0.002))
    for y in (-0.016, 0.016):
        d = np.minimum(d, np.maximum(np.minimum.reduce([ln((p - V(x, 0, z)) * V(1, 0, 1)) - 0.0132 for x, z in ((-0.0125, 0), (0.0125, 0), (0, 0.021))]), np.abs(p[:, 1] - y) - 0.0035))
    d = np.minimum(d, box(p, (0, 0.0, -0.016), (0.017, 0.017, 0.006), 0.002))
    return np.minimum(d, su(cap(p, (0, 0.036, 0.006), (0.004, 0.054, 0.010), 0.0021), cap(p, (0.004, 0.054, 0.010), (0.016, 0.066, 0.006), 0.0019), 0.003))


def pack(p):
    d = box(p, (0, 0.115, -0.070), (0.043, 0.050, 0.021), 0.014)
    d += 0.0012 * np.sin(p[:, 1] * 220 + np.sin(p[:, 0] * 70) * 2)
    q = mx(p)
    st = np.maximum(np.abs(torso(p)) - 0.0035, np.abs(q[:, 0] - 0.036) - 0.0075)
    st = np.maximum(st, 0.05 - p[:, 1])
    ch = np.maximum(np.abs(torso(p)) - 0.0035, np.abs(p[:, 1] - 0.125) - 0.005)
    return np.minimum(d, np.minimum(st, np.maximum(ch, -p[:, 2])))


def rope(p):
    d = 1e9 * np.ones(len(p))
    q = rot(p - V(0, 0.105, 0.0), 2, 0.62)
    for i, (dx, dz) in enumerate(((0, 0), (0.008, 0.003), (-0.007, 0.004))):
        r = np.hypot(q[:, 1] * 0.80, q[:, 2] * 1.25)
        a = np.arctan2(q[:, 2], q[:, 1])
        d = np.minimum(d, np.hypot(r - 0.076 - dz, q[:, 0] - dx) - 0.0052 - 0.0007 * np.sin(a * 60 + 900 * q[:, 0]))
    return d * 0.8


def canopy(k):
    """Round parachute, unit radius, skirt at y=0: one curved sheet whose gores bulge between seams."""
    na, nr = int(120 / k), int(20 / k)
    e = 1e-4

    def at(u, w):  # u around, w from vent (0) to skirt (1)
        t = 0.10 + w * (np.pi / 2 + 0.12 - 0.10)
        g = np.abs(np.sin(u * 6)) ** 0.65
        R = 1 + 0.085 * (g - 0.6) * np.sin(np.minimum(t, np.pi / 2)) ** 2
        y = 0.62 * np.cos(t) * R + 0.05 * (1 - g) * w ** 6
        rr = np.sin(t) * R * (1 - 0.06 * np.clip(w - 0.9, 0, 1) / 0.1)
        return np.stack([np.cos(u) * rr, y, np.sin(u) * rr], -1)
    uu, ww = np.meshgrid(np.linspace(0, 2 * np.pi, na, endpoint=False) + 0.0007, np.linspace(0, 1, nr), indexing="ij")
    uu, ww = uu.ravel(), ww.ravel()
    v = at(uu, ww)
    n = np.cross(at(uu, ww + e) - at(uu, ww - e), at(uu + e, ww) - at(uu - e, ww))
    n /= np.maximum(ln(n), 1e-12)[:, None]
    n *= np.sign((n * (v + V(0, 0.2, 0))).sum(-1))[:, None]
    i, j = np.meshgrid(np.arange(na), np.arange(nr - 1), indexing="ij")
    i, j = i.ravel(), j.ravel()
    q = [i * nr + j, ((i + 1) % na) * nr + j, ((i + 1) % na) * nr + j + 1, i * nr + j + 1]
    t = np.concatenate([np.stack([q[0], q[1], q[2]], -1), np.stack([q[0], q[2], q[3]], -1)])
    return v, n, t


def rock(seed):
    r = np.random.default_rng(seed)
    n = r.standard_normal((11, 3))
    n /= ln(n)[:, None]
    o = 0.62 + 0.34 * r.random(11)

    def f(p):
        d = ell(p, (0, 0, 0), (1.0, 0.8, 0.9))
        for a, b in zip(n, o):
            d = ss(d, b - p @ a, 0.05)
        return d + 0.022 * np.sin(p[:, 0] * 9 + seed) * np.sin(p[:, 1] * 11) * np.sin(p[:, 2] * 8 + 2)
    return f


def arch(p):
    """City gate: two piers, a round arch with voussoirs, cornice and steps. Opening centred on x=0."""
    q = mx(p)
    sq = box(q, (1.02, 0.95, 0), (0.26, 0.95, 0.42), 0.02)
    sq = np.minimum(sq, box(q, (1.02, 0.14, 0), (0.33, 0.14, 0.49), 0.03))
    sq = np.minimum(sq, box(q, (1.02, 1.84, 0), (0.32, 0.07, 0.48), 0.025))
    r = np.hypot(p[:, 0], p[:, 1] - 1.9)
    a = np.arctan2(p[:, 1] - 1.9, q[:, 0])
    ring = np.maximum(np.abs(r - 1.02) - 0.26, np.maximum(np.abs(p[:, 2]) - 0.40, 1.9 - p[:, 1]))
    seg = (a / (np.pi / 2) * 5.5) % 1
    ring = ring + 0.022 * np.exp(-(np.minimum(seg, 1 - seg) / 0.045) ** 2)
    d = np.minimum(sq, ring - 0.012)
    d = np.minimum(d, torus(np.where(p[:, 1:2] < 1.9, p + V(0, 0, 9), p), (0, 1.9, 0.40), 1.30, 0.035, 2))
    key = np.maximum(box(p, (0, 3.02, 0), (0.17 , 0.30, 0.50), 0.03), np.abs(p[:, 0]) - 0.10 - 0.12 * (p[:, 1] - 2.7))
    d = np.minimum(d, key)
    d = np.minimum(d, box(p, (0, 0.03, 0), (1.45, 0.05, 0.62), 0.02))
    return d


def hatch(p):
    """Entrance: riveted brass-and-steel ring with a collar, opening down the middle. Radius 1."""
    q = p.copy()
    d = np.maximum(cyl(p, (0, 0, 0), 1.12, 0.17, 1, 0.05), 0.90 - np.hypot(p[:, 0], p[:, 2]))
    d = np.minimum(d, torus(p, (0, 0.17, 0), 1.03, 0.075))
    d = np.minimum(d, torus(p, (0, -0.17, 0), 1.03, 0.075))
    a = np.arctan2(p[:, 2], p[:, 0])
    k = np.round(a / (np.pi / 8)) * (np.pi / 8)
    c, s = np.cos(k), np.sin(k)
    q[:, 0] = c * p[:, 0] + s * p[:, 2]
    q[:, 2] = -s * p[:, 0] + c * p[:, 2]
    d = np.minimum(d, ell(q, (1.13, 0, 0), (0.05, 0.06, 0.06)))
    k = np.round(a / (np.pi / 2)) * (np.pi / 2)
    c, s = np.cos(k), np.sin(k)
    q[:, 0] = c * p[:, 0] + s * p[:, 2]
    q[:, 2] = -s * p[:, 0] + c * p[:, 2]
    return np.minimum(d, box(q, (1.17, 0.02, 0), (0.09, 0.27, 0.13), 0.03))


# ---------- colours ----------
SK = "ffcfae"
skin_paint = paint(
    SK,
    ("ffb3a0", lambda p: 0.8 * fall(ell(p, *STYLE.get("nose", ((0, 0, 9), (1, 1, 1)))), 0.002)),
    ("f0a08c", lambda p: 0.7 * fall(0.081 - np.abs(p[:, 0]), 0.004)),
)


def canopy_paint(p):
    a = np.arctan2(p[:, 2], p[:, 0])
    k = np.floor((a + np.pi) / (np.pi / 6)).astype(int) % 2
    c = np.where((k == 0)[:, None], lin("e2442c"), lin("f4ead6"))
    seam = np.abs(((a / (np.pi / 6)) % 1) - 0.5) > 0.475
    return np.where(seam[:, None], c * 0.45, c)


wood = lambda f: paint("c98f55", ("aab0b8", f))
PARTS = [
    ("torso", torso, (-.12, 0, -.07), (.12, .24, .07), 1.0, paint("d2261f", ("8f1512", lambda p: 1.0 * (torus(rot(p, 0, 0.16, (0, 0.196, 0.002)), (0, 0.196, 0.002), 0.0345, 0.0052) < 0.002)))),
    ("pelvis", pelvis, (-.08, -.07, -.06), (.08, .05, .06), 1.2, paint("ffffff")),
    ("head", head, (-.1, .14, -.09), (.1, .39, .1), 0.8, skin_paint),
    ("hair", hair, (-.09, .24, -.1), (.09, .5, .12), 0.9, paint("6b3f1f")),
    ("eyes", eyes()),
    ("lids", eyes()),
    ("brows", face("glad")),
    ("upper_arm", upper_arm, (-.035, -.095, -.035), (.035, .035, .035), 0.9, paint("d2261f", (SK, lambda p: (p[:, 1] < -0.0545) * 1.0))),
    ("forearm", forearm, (-.03, -.115, -.03), (.03, .02, .03), 0.72, paint(SK, ("e09a80", lambda p: 0.7 * fall(p[:, 1] + 0.098, 0.006)))),
    ("thigh", thigh, (-.045, -.155, -.045), (.045, .05, .045), 1.2, paint("ffffff")),
    ("shin", shin, (-.04, -.09, -.04), (.04, .035, .04), 1.0, paint("ffffff", ("c9d4ea", lambda p: 0.8 * (p[:, 1] < -0.071)))),
    ("boot", boot, (-.035, -.13, -.035), (.035, -.03, .08), 0.95, paint("6b3a1c", ("191412", lambda p: (p[:, 1] < -0.1095) * 1.0), ("d8c39a", lambda p: 1.0 * (np.minimum.reduce([cap(p, (-0.012, y, z), (0.012, y, z), 0.0026) for y, z in ((-0.0765, 0.0245), (-0.0815, 0.031), (-0.0855, 0.040))]) < 0.0008)))),
    ("helmet", helmet, (-.11, .31, -.12), (.11, .42, .13), 0.8, paint("f5b400", ("fff6d8", lambda p: 1.0 * (cyl(p, (0, 0.365, 0.094), 0.0135, 0.02, 2) < 0)))),
    ("pickaxe", pickaxe, (-.02, -.06, -.11), (.02, .2, .11), 0.7, wood(lambda p: (p[:, 1] > 0.10 + 0 * p[:, 0]) * ((np.abs(p[:, 2]) > 0.009) | (np.abs(p[:, 0]) > 0.0085)) * 1.0)),
    ("drill", drill, (-.075, -.2, -.035), (.075, .015, .035), 0.8, paint("e8a013", ("8f959c", lambda p: (p[:, 1] < -0.089) * 1.0), ("22211f", lambda p: ((np.abs(p[:, 0]) > 0.028) & (p[:, 1] > -0.02)) * 1.0))),
    ("hammer", hammer, (-.02, -.04, -.055), (.02, .13, .045), 0.7, wood(lambda p: (p[:, 1] > 0.09) * 1.0)),
    ("axe", axe, (-.015, -.06, -.035), (.015, .11, .085), 0.7, paint("1f2a33", ("b9c0c8", lambda p: (p[:, 1] - 0.09 + 6 * np.maximum(p[:, 2], 0) ** 2 > -0.0095) * 1.0), ("e2442c", lambda p: (p[:, 1] < 0.0) * 1.0))),
    ("plank", plank, (-.115, -.02, -.04), (.115, .02, .04), 1.2, paint("ffffff")),
    ("dynamite", dynamite, (-.03, -.04, -.025), (.03, .072, .037), 0.65, paint("c3241c", ("2a2a2c", lambda p: np.maximum(np.abs(np.abs(p[:, 1]) - 0.016) < 0.0038, p[:, 2] < -0.0125) * 1.0), ("cbb892", lambda p: (p[:, 1] > 0.0355) * 1.0))),
    ("pack", pack, (-.075, .03, -.1), (.075, .24, .07), 1.0, paint("3f5a3a")),
    ("rope", rope, (-.1, -.01, -.075), (.1, .22, .075), 0.9, paint("d9763a", ("f0dcc0", lambda p: 0.8 * (np.sin(p[:, 0] * 700 + p[:, 1] * 500) > 0.6)))),
    ("canopy", None, None, None, 1.0, canopy_paint),
    ("rock_a", rock(1), (-1.1, -.95, -1), (1.1, .95, 1), 26.0, paint("ffffff")),
    ("rock_b", rock(5), (-1.1, -.95, -1), (1.1, .95, 1), 26.0, paint("ffffff")),
    ("rock_c", rock(9), (-1.1, -.95, -1), (1.1, .95, 1), 26.0, paint("ffffff")),
    ("arch", arch, (-1.5, -.03, -.65), (1.5, 3.4, .65), 11.0, paint("ffffff")),
    ("hatch", hatch, (-1.3, -.3, -1.3), (1.3, .3, 1.3), 10.0, paint("b8bcc2", ("c98a3a", lambda p: (np.minimum(torus(p, (0, 0.17, 0), 1.03, 0.08), torus(p, (0, -0.17, 0), 1.03, 0.08)) < 0) * 1.0))),
    ("sad", face("sad")),
    ("gasp", face("gasp")),
]


def glb(path, meshes, small=False):
    buf, views, accs, ms = b"", [], [], []

    def add(a, typ, comp, target, mm=False, norm=False):
        nonlocal buf
        views.append(dict(buffer=0, byteOffset=len(buf), byteLength=a.nbytes, target=target))
        x = dict(bufferView=len(views) - 1, componentType=comp, count=len(a) if typ != "SCALAR" else a.size, type=typ)
        if norm:
            x["normalized"] = True
        if mm:
            x["min"], x["max"] = a.min(0).tolist(), a.max(0).tolist()
        accs.append(x)
        buf += a.tobytes()
        buf += b"\0" * (-len(buf) % 4)
        return len(accs) - 1
    for name, v, n, c, t, *pattern in meshes:
        v = v.astype(np.float32)
        rgba = c if c.shape[1] == 4 else np.concatenate([c, np.ones((len(c), 1))], -1)
        at = dict(POSITION=add(v, "VEC3", 5126, 34962, True), NORMAL=add(n.astype(np.float32), "VEC3", 5126, 34962),
                  TEXCOORD_0=add(v[:, :2].copy(), "VEC2", 5126, 34962),
                  TEXCOORD_1=add(np.stack([v[:, 2], np.full(len(v), pattern[0] if pattern else 0, np.float32)], -1), "VEC2", 5126, 34962),
                  COLOR_0=add(np.round(np.clip(rgba, 0, 1) * 65535).astype(np.uint16), "VEC4", 5123, 34962, norm=True) if small else add(rgba.astype(np.float32), "VEC4", 5126, 34962))
        idx = add(t.astype(np.uint16).ravel(), "SCALAR", 5123, 34963) if small else add(t.astype(np.uint32).ravel(), "SCALAR", 5125, 34963)
        ms.append(dict(name=name, primitives=[dict(attributes=at, indices=idx)]))
    js = json.dumps(dict(asset=dict(version="2.0", generator="zemmings figure.py"), scene=0,
                         scenes=[dict(nodes=list(range(len(ms))))], nodes=[dict(mesh=i, name=m["name"]) for i, m in enumerate(ms)],
                         meshes=ms, accessors=accs, bufferViews=views, buffers=[dict(byteLength=len(buf))])).encode()
    js += b" " * (-len(js) % 4)
    with open(path, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(js) + len(buf)))
        f.write(struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(buf), b"BIN\0") + buf)


def build(k):
    out = []
    for name, *part in PARTS:
        if len(part) == 1:
            v, n, c, t = part[0].mesh()
            out.append((name, v, n, c, t))
            continue
        f, lo, hi, s, col = part
        v, n, t = mesh(f, lo, hi, 0.0046 * s * k) if f else canopy(k)
        out.append((name, v, soft_light(v, n) if name == "head" else n, col(v), t))
    return out


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for fn, k in (("zemming.glb", 1.65), ("zemming_lo.glb", 2.5)):
        ms = build(k)
        glb(os.path.join(OUT, fn), ms)
        print(fn, sum(len(m[4]) for m in ms[:12]), "figure tris;", {m[0]: len(m[4]) for m in ms})
