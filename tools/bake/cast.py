"""Sculpts the traditional outfits of the nine cities and the Christmas figures.

  assets/models/cast.glb, cast_lo.glb   garments, hats, hair and faces, worn over the zemming skeleton
  assets/models/cast.txt                who wears which mesh: one figure per line, slot=mesh index
Every garment is a union of (distance field, colour, patterned?) pieces; a vertex takes the colour of
the piece it lies on. Fine patterns (stripes, flowers, waves) are drawn by detail.wgsl: the pattern is
packed into TEXCOORD_1.y and vertex alpha 0 marks where it shows.
Usage: python tools/bake/cast.py
"""
import os
from multiprocessing import Pool
import fast_simplification
import numpy as np
import figure as fg
from figure import V, ln, ell, cap, box, cyl, torus, su, ss, rot, mx, lin, paint

STRIPES, PLEATS, DOTS, FLOWERS, CHECKS, WAVES, DIAMONDS, ZIGZAG = range(1, 9)
AROUND = [4, 6, 8, 10, 12, 16, 20, 24]
SK = fg.SK
GOLD, WHITE, BLACK = "e9b13a", "fbf6ec", "1d1a22"


def pat(kind, around, col):
    r, g, b = (int(int(col[i:i + 2], 16) / 17 + 0.5) for i in (0, 2, 4))
    return float((((kind * 8 + AROUND.index(around)) * 16 + r) * 16 + g) * 16 + b)


class Piece:
    """pieces: (sdf, colour or paint function, patterned: bool or mask function)."""

    def __init__(self, *pieces, pattern=0.0, s=1.0, lo=None, hi=None):
        self.pieces = [(*q, False) if len(q) == 2 else q for q in pieces]
        self.pattern, self.s, self.lo, self.hi = pattern, s, lo, hi

    def f(self, p):
        return np.minimum.reduce([q[0](p) for q in self.pieces])

    def color(self, p):
        i = np.argmin(np.stack([q[0](p) for q in self.pieces]), 0)
        c, a = np.zeros((len(p), 3)), np.ones(len(p))
        for k, (_, col, on) in enumerate(self.pieces):
            m = i == k
            if m.any():
                c[m] = lin(col) if isinstance(col, str) else col(p[m])
                a[m] = 1 - (on(p[m]) * 1.0 if callable(on) else float(on))
        return np.concatenate([c, a[:, None]], -1)


BOX = dict(top=((-.13, -.03, -.12), (.13, .25, .13)), sleeve=((-.05, -.09, -.05), (.05, .045, .05)),
           cuff=((-.05, -.1, -.06), (.05, .035, .06)), fore=((-.035, -.12, -.035), (.035, .03, .035)),
           pelvis=((-.09, -.08, -.08), (.09, .06, .08)), skirt=((-.16, -.21, -.16), (.16, .07, .16)),
           thigh=((-.055, -.16, -.055), (.055, .055, .055)), shin=((-.05, -.1, -.05), (.05, .045, .05)),
           boot=((-.04, -.13, -.04), (.04, -.025, .11)), head=((-.11, .14, -.1), (.11, .4, .13)),
           hair=((-.12, .1, -.15), (.12, .5, .13)), hat=((-.17, .17, -.17), (.17, .58, .17)),
           face=((-.09, .09, .0), (.09, .36, .16)), brows=((-.055, .31, .03), (.055, .345, .095)),
           lids=((-.052, -.023, -.023), (.052, .023, .023)))


# ---------- garments ----------
def body(puff=0.003):
    return lambda p: fg.torso(p) - puff


def front(p):
    return p[:, 2] > 0.0


def strip(a, b, w, puff=0.007):
    """A raised ribbon on the chest from (x, y) a to b."""
    a, b = np.array(a, float), np.array(b, float)

    def f(p):
        q, ab = p[:, :2], b - a
        t = np.clip((q - a) @ ab / (ab @ ab), 0, 1)
        d = np.hypot(*(q - a - t[:, None] * ab).T)
        return np.maximum(np.maximum(fg.torso(p) - puff, d - w), -p[:, 2]) * 0.9
    return f


def belt(y, h, puff=0.008):
    return lambda p: np.maximum(fg.torso(p * V(1, 0, 1) + V(0, 1, 0) * np.clip(p[:, 1:2], y - h, y + h)) - puff, np.abs(p[:, 1] - y) - h) * 0.9


def buttons(ys, x=0.0, r=0.0062, z=0.056):
    def f(p):
        q = mx(p) if x else p
        return np.minimum.reduce([ell(q, (x, y, z - 0.10 * max(y - 0.12, 0)), (r, r, r * 0.9)) for y in ys])
    return f


def collar(r=0.036, t=0.010, y=0.196):
    return lambda p: torus(rot(p, 0, 0.16, (0, y, 0.002)) * V(1, 0.75, 1), (0, y * 0.75, 0.002), r, t) * 0.85


def bow(c, s=1.0, drop=0.03):
    c = V(*c)

    def f(p):
        q = (p - c) / s
        a = mx(q)
        d = su(ell(a, (0.018, 0, 0), (0.016, 0.011, 0.008)), ell(q, (0, 0, 0.002), (0.006, 0.007, 0.007)), 0.003)
        d = np.minimum(d, cap(a, (0.004, -0.004, 0), (0.013, -drop, 0.004), 0.004, 0.0065))
        return d * s
    return f


def skirt(length, r0=0.066, r1=0.11, pleats=0, depth=0.004, waist=0.045, zk=0.92, wall=0.013, power=0.75):
    def f(p):
        t = np.clip((waist - p[:, 1]) / (waist + length), 0, 1)
        r = r0 + (r1 - r0) * t ** power
        if pleats:
            r = r + depth * t * np.cos(pleats * np.arctan2(p[:, 0], p[:, 2]))
        d = (np.hypot(p[:, 0], p[:, 2] / zk) - r) * 0.82
        d = np.maximum(np.maximum(d, -(d + wall)), np.maximum(p[:, 1] - waist, -length - p[:, 1]))
        return d - 0.002
    return f


def apron(sk, half=0.5, top=0.05, bottom=-0.15):
    """Front panel lying on a skirt."""
    return lambda p: np.maximum(sk(p) - 0.005, np.maximum(np.abs(np.arctan2(p[:, 0], p[:, 2])) - half,
                                np.maximum(p[:, 1] - top, bottom - p[:, 1])) * 0.09)


def hem(sk, y0, y1, puff=0.003):
    return lambda p: np.maximum(sk(p) - puff, np.maximum(p[:, 1] - y1, y0 - p[:, 1]))


def sleeve(col, on=False, r=0.0285, pattern=0.0, extra=()):
    def f(p):
        d = cap(p, (0, 0.002, 0), (0, -0.064, 0), r, r - 0.002)
        return d + 0.001 * np.sin(p[:, 1] * 260 + 1.8 * np.sin(p[:, 0] * 90))
    return Piece((f, col, on), *extra, pattern=pattern)


def puff_sleeve(col, trim, on=False, pattern=0.0):
    return Piece((lambda p: ell(p, (0, -0.022, 0), (0.038, 0.040, 0.038)), col, on),
                 (lambda p: torus(p, (0, -0.058, 0), 0.021, 0.0065), trim),
                 (lambda p: cap(p, (0, -0.03, 0), (0, -0.074, 0), 0.0185, 0.0165), SK), pattern=pattern)


def cuff(col, trim=None, on=False, r=0.0235, pattern=0.0, end=0.056, band=0.0055):
    ps = [(lambda p: cap(p, (0, 0, 0), (0, -end, 0), r, r - 0.0035) + 0.0008 * np.sin(p[:, 1] * 300), col, on)]
    if trim:
        ps.append((lambda p: torus(p * V(1, 0.8, 1), (0, -end * 0.8, 0), r - 0.003, band), trim))
    return Piece(*ps, pattern=pattern)


def bell(col, trim, on=False, z1=0.044, pattern=0.0):
    """Wide sleeve, flat across and deep front to back at the wrist."""
    def f(p):
        t = np.clip(-p[:, 1] / 0.066, 0, 1)
        d = (np.hypot(p[:, 0] / (0.024 + 0.001 * t), p[:, 2] / (0.024 + (z1 - 0.024) * t)) - 1) * 0.023
        return np.maximum(d, np.maximum(p[:, 1] - 0.012 - 0 * t, -0.066 - p[:, 1])) - 0.002
    return Piece((f, col, on), (lambda p: np.maximum(f(p) - 0.003, p[:, 1] + 0.058), trim), pattern=pattern)


def legs(col, low=None, puff=0.0, on=False, pattern=0.0, tie=None, low_on=False, low_pattern=0.0):
    sh = [(lambda p: fg.shin(p) - puff, low or col, low_on if low else on)]
    if tie:
        sh.append((lambda p: torus(p, (0, 0.002, 0.002), 0.0265 + puff, 0.006), tie))
    return dict(pelvis=Piece((lambda p: fg.pelvis(p) - puff, col, on), pattern=pattern, s=1.2),
                thigh=Piece((lambda p: fg.thigh(p) - puff, col, on), pattern=pattern, s=1.2),
                shin=Piece(*sh, pattern=low_pattern if low else pattern, s=1.1))


def shoe(col, sole="2a1c18", high=False, curl=False, trim=None, toe=None):
    def f(p):
        d = ell(p, (0, -0.099, 0.030), (0.0255, 0.0185, 0.041))
        d = su(d, cap(p, (0, -0.095, -0.004), (0, -0.062 if high else -0.084, -0.003), 0.0245, 0.0255), 0.014)
        if curl:
            d = su(d, cap(p, (0, -0.100, 0.060), (0, -0.088, 0.083), 0.012, 0.007), 0.012)
            d = su(d, cap(p, (0, -0.088, 0.083), (0, -0.068, 0.079), 0.007, 0.005), 0.004)
        return np.maximum(d, -0.112 - p[:, 1])
    ps = [(f, col), (lambda p: np.maximum(f(p * V(1, 0, 1) + V(0, -0.100, 0)) - 0.002, np.abs(p[:, 1] + 0.1155) - 0.005), sole)]
    if trim:
        y = -0.066 if high else -0.082
        ps.append((lambda p: torus(p, (0, y, -0.003), 0.0245, 0.0065 if high else 0.0045), trim))
    if toe:
        ps.append((lambda p: ell(p, (0, -0.064, 0.079) if curl else (0, -0.083, 0.045), (0.0085,) * 3), toe))
    return Piece(*ps, s=0.95)


# ---------- hair, hats ----------
def scalp(p, low=0.256):
    q = mx(p)
    d = ell(p, (0, 0.309, -0.014), (0.078, 0.073, 0.077))
    d = ss(d, ell(p, (0, 0.262, 0.066), (0.066, 0.076, 0.060)), 0.008)
    d = ss(d, p[:, 1] - low - 0.35 * np.clip(p[:, 2] + 0.03, 0, 0.1), 0.010)
    d = ss(d, ell(q, (0.080, 0.285, -0.002), (0.018, 0.024, 0.020)), 0.006)
    return su(d, cap(q, (0.071, 0.305, 0.022), (0.070, 0.268, 0.018), 0.0065, 0.0045), 0.006)


def combed(d, p):
    return (d + 0.001 * np.sin(p[:, 0] * 520 + 1.6 * np.sin(p[:, 1] * 60 + p[:, 2] * 40))) * 0.85


def hair(col, *extra, back=0.0, tuft=True, pieces=()):
    """Short hair that fits under a hat, with the zemming quiff peeping out at the front."""
    def f(p):
        d = scalp(p)
        if back:
            d = su(d, cap(p, (0, 0.30, -0.055), (0, 0.30 - back, -0.050), 0.046, 0.030), 0.03)
        if tuft:
            d = su(d, cap(p, (-0.026, 0.352, 0.052), (0.020, 0.360, 0.074), 0.017, 0.012), 0.012)
            d = su(d, cap(p, (0.020, 0.360, 0.074), (0.036, 0.376, 0.078), 0.011, 0.005), 0.008)
        for e in extra:
            d = su(d, e(p), 0.006)
        return combed(d, p)
    return Piece((f, col), *pieces, s=0.9)


def bun(y=0.385, z=-0.045, r=0.036, x=0.0):
    return lambda p: ell(mx(p) if x else p, (x, y, z), (r, r * 0.92, r))


def braid(x0, side=1):
    def f(p):
        d = 9.0
        for i in range(7):
            y = 0.262 - 0.021 * i
            d = np.minimum(d, ell(p, (x0 * (1 + 0.05 * i) + 0.004 * (-1) ** i, y, -0.055 + 0.006 * i), (0.0155 - 0.0008 * i, 0.0145, 0.0135)))
        return d
    return f


def flower(c, col, r=0.013, heart=GOLD, facing=(0, 0, 1)):
    c = V(*c)
    n = V(*facing) / ln(V(*facing))
    a = np.cross(n, V(0, 1, 0.01))
    a /= ln(a)
    b = np.cross(n, a)

    def petals(p):
        d = 9.0
        for i in range(5):
            t = i * 2 * np.pi / 5
            d = np.minimum(d, ell(p, c + r * 0.85 * (np.cos(t) * a + np.sin(t) * b), (r * 0.68,) * 3))
        return d
    return [(petals, col), (lambda p: ell(p, c + n * r * 0.5, (r * 0.5,) * 3), heart)]


def disc(p, y, r, h, x=0.0, z=-0.008):
    return cyl(p, (x, y, z), r, h, 1, min(h, 0.004))


def dome(r=(0.086, 0.078, 0.086), low=0.335, c=(0, 0.312, -0.012)):
    return lambda p: np.maximum(ell(p, c, r), low - p[:, 1])


def drooping(p, pts):
    d = 9.0
    for a, b in zip(pts[:-1], pts[1:]):
        d1 = cap(p, a[:3], b[:3], a[3], b[3])
        d = d1 if isinstance(d, float) else su(d, d1, 0.012)
    return d


def fur(f, a=0.0022):
    return lambda p: f(p) + a * np.sin(p[:, 0] * 330 + 2 * np.sin(p[:, 1] * 140)) * np.sin(p[:, 1] * 290 + p[:, 2] * 210) - a


def ring(y, r, t, c=(0, -0.010), zk=1.0):
    return lambda p: torus(p * V(1, 1, zk), (c[0], y, c[1] * zk), r, t)


# ---------- the figures ----------
CAST = {}
F, P = Piece, pat

# Paris: Breton sailor, and an Alsatian girl with the great black bow.
CAST["paris_a"] = dict(
    top=F((body(), "fbf6ec", True), (collar(0.036, 0.012), "d8202c"), (bow((0.012, 0.176, 0.050), 0.95), "d8202c"), pattern=P(STRIPES, 20, "1f3f97")),
    sleeve=sleeve("fbf6ec", True, pattern=P(STRIPES, 8, "1f3f97")), cuff=cuff("fbf6ec", "1f3f97", True, pattern=P(STRIPES, 8, "1f3f97")),
    **legs("27408f"), boot=shoe("c93a2c", "f3ead8"),
    hair=hair("5a3419"),
    hat=F((lambda p: ell(rot(p, 2, -0.16, (0, 0.36, 0)), (0.008, 0.378, -0.010), (0.106, 0.027, 0.101)), "d8202c"), (ring(0.352, 0.074, 0.0075), "8f121c"),
          (lambda p: cap(p, (0.006, 0.40, -0.010), (0.010, 0.418, -0.012), 0.005, 0.004), "8f121c")))
_sk = skirt(0.145, r1=0.125, pleats=14, depth=0.005)
CAST["paris_b"] = dict(
    top=F((body(), "fdf9f0"), (lambda p: np.maximum(fg.torso(p) - 0.007, np.maximum(p[:, 1] - 0.135 + 0.5 * np.abs(p[:, 0]), -p[:, 1] + 0.02)), "23202b"),
          (buttons((0.05, 0.075, 0.10), 0.010, 0.0045, 0.062), GOLD), (collar(0.035, 0.009), "fdf9f0"), (strip((-0.05, 0.05), (0.05, 0.05), 0.004, 0.010), "d8202c")),
    sleeve=puff_sleeve("fdf9f0", "d8202c"), **legs("fdf9f0"), boot=shoe("23202b", trim="d8202c"),
    skirt=F((_sk, "d41f2b"), (hem(_sk, -0.128, -0.112), "23202b"), (apron(_sk, 0.62), "2f8f63", True), pattern=P(FLOWERS, 20, "ffd23e")),
    hair=hair("b9762c", back=0.07),
    hat=F((lambda p: su(ell(mx(p) * V(1, 1, 1), (0.066, 0.412, -0.02), (0.066, 0.042, 0.015)), ell(p, (0, 0.392, -0.018), (0.024, 0.024, 0.020)), 0.010), "23202b"),
          (lambda p: cap(mx(p), (0.03, 0.385, -0.05), (0.062, 0.235, -0.075), 0.012, 0.021), "23202b"),
          *flower((0, 0.398, 0.006), "e8363f", 0.011)))

# London: King's Guard, and a Pearly Queen.
CAST["london_a"] = dict(
    top=F((body(0.004), "d3161f"), (buttons((0.05, 0.075, 0.10, 0.125, 0.15), 0, 0.0062, 0.060), GOLD), (belt(0.045, 0.011), WHITE), (collar(0.036, 0.012), "22356f"),
          (lambda p: ell(p, (0, 0.045, 0.064), (0.012, 0.012, 0.007)), GOLD), (lambda p: ell(mx(p), (0.080, 0.182, -0.004), (0.026, 0.0095, 0.021)), "22356f")),
    sleeve=sleeve("d3161f"), cuff=cuff("d3161f", "22356f", band=0.0085), fore=F((fg.forearm, "f7f3ea"), s=0.75),
    skirt=F((skirt(0.045, r0=0.064, r1=0.082, waist=0.03), "d3161f")),
    **legs(paint("20233a", ("d3161f", lambda p: (p[:, 0] > 0.0205) * (np.abs(p[:, 2]) < 0.009) * 1.0))), boot=shoe("17151c"),
    hair=hair("7a4a22", tuft=False),
    hat=F((fur(lambda p: np.maximum(ell(p, (0, 0.402, -0.010), (0.087, 0.112, 0.092)), 0.338 - p[:, 1]), 0.0032), "1c1a24"),
          (lambda p: np.maximum(torus(p * V(1, 0.95, 1), (0, 0.300 * 0.95, 0.024), 0.080, 0.0042, 2), p[:, 1] - 0.345), GOLD)))
_sk = skirt(0.155, r1=0.118, pleats=10)
CAST["london_b"] = dict(
    top=F((body(0.004), "26232e", True), (collar(0.036, 0.010), "f2ead8"), (bow((0, 0.180, 0.052), 1.0), "ff5fa2"), pattern=P(DOTS, 20, "fff6e0")),
    sleeve=sleeve("26232e", True, pattern=P(DOTS, 8, "fff6e0")), cuff=cuff("26232e", "f2ead8", True, pattern=P(DOTS, 8, "fff6e0")),
    skirt=F((_sk, "26232e", True), (hem(_sk, -0.153, -0.140), "f2ead8"), pattern=P(DOTS, 24, "fff6e0")), **legs("f2ead8"), boot=shoe("7a1f3d"),
    hair=hair("a5512a", back=0.075),
    hat=F((lambda p: disc(p, 0.362, 0.116, 0.006), "26232e"), (lambda p: np.maximum(ell(p, (0, 0.37, -0.012), (0.072, 0.052, 0.072)), 0.36 - p[:, 1]), "26232e"),
          (ring(0.374, 0.071, 0.0075), "f2ead8"),
          (fur(lambda p: drooping(p, [(0.05, 0.385, 0.03, 0.016), (0.085, 0.445, 0.01, 0.024), (0.125, 0.455, -0.01, 0.015)])), "ff5fa2"),
          (fur(lambda p: drooping(p, [(0.03, 0.385, 0.045, 0.016), (0.045, 0.468, 0.02, 0.025), (0.078, 0.505, 0.0, 0.014)])), "36b4e8"),
          (fur(lambda p: drooping(p, [(0.0, 0.39, 0.05, 0.015), (-0.012, 0.462, 0.03, 0.022), (-0.045, 0.492, 0.01, 0.013)])), "ffd23e")))

# Rome: a centurion, and a ciociara in headcloth, corset and striped apron.
_sk = skirt(0.105, r0=0.064, r1=0.104, pleats=14, depth=0.008, waist=0.04)
CAST["rome_a"] = dict(
    top=F((body(0.006), paint("e2a63a", ("b87820", lambda p: ((np.abs(p[:, 1] - 0.112) < 0.0045) | ((np.abs(p[:, 0]) < 0.004) & (p[:, 1] > 0.05))) * 1.0))),
          (lambda p: ell(mx(p), (0.031, 0.140, 0.037), (0.030, 0.024, 0.018)), "efbd4e"), (belt(0.040, 0.010, 0.010), "8c2a1c"),
          (lambda p: ell(p, (0, 0.040, 0.066), (0.012, 0.011, 0.007)), GOLD), (collar(0.037, 0.011), "cf1d27"),
          (lambda p: box(p, (0, 0.075, -0.066), (0.072, 0.115, 0.007), 0.006), "cf1d27")),
    sleeve=F((lambda p: ell(p, (0, -0.010, 0), (0.034, 0.030, 0.034)), "e2a63a"), (lambda p: cap(p, (0, -0.02, 0), (0, -0.055, 0), 0.027, 0.0285), "cf1d27")),
    upper_skin=True, cuff=F((lambda p: cap(p, (0, -0.028, 0), (0, -0.052, 0), 0.0195, 0.0175), "e2a63a")),
    skirt=F((_sk, paint("cf1d27", ("8c2a1c", lambda p: (np.cos(14 * np.arctan2(p[:, 0], p[:, 2])) < -0.35) * 1.0))), (hem(_sk, -0.103, -0.091, 0.002), GOLD)),
    pelvis=F((fg.pelvis, "cf1d27")), thigh=F((fg.thigh, SK)), shin=F((fg.shin, SK), (lambda p: np.maximum(fg.shin(p) - 0.005, -p[:, 2]), "e2a63a")), boot=shoe("8a5426", "5a3416"),
    hair=hair("3a2415", tuft=False),
    hat=F((lambda p: np.maximum(np.maximum(ell(p, (0, 0.312, -0.012), (0.088, 0.084, 0.090)), -ell(p, (0, 0.262, 0.075), (0.062, 0.072, 0.075))), 0.262 - p[:, 1]), "e2a63a"),
          (lambda p: ell(mx(p), (0.074, 0.262, 0.026), (0.010, 0.036, 0.022)), "efbd4e"), (lambda p: np.maximum(ring(0.340, 0.090, 0.006)(p), -p[:, 2]), "efbd4e"),
          (fur(lambda p: np.maximum(np.maximum(np.hypot(p[:, 0], p[:, 1] - 0.345) - 0.128, 0.072 - np.hypot(p[:, 0], p[:, 1] - 0.345)), np.maximum(np.abs(p[:, 2] + 0.012) - 0.013, 0.372 - p[:, 1])), 0.0026), "d9202b"),
          (lambda p: np.maximum(np.abs(np.hypot(p[:, 0], p[:, 1] - 0.345) - 0.074) - 0.006, np.maximum(np.abs(p[:, 2] + 0.012) - 0.017, 0.372 - p[:, 1])), GOLD)))
_sk = skirt(0.155, r1=0.122, pleats=12, depth=0.005)
CAST["rome_b"] = dict(
    top=F((body(), "fdf9f0"), (lambda p: np.maximum(fg.torso(p) - 0.008, np.maximum(p[:, 1] - 0.120 + 0.4 * np.abs(p[:, 0]), -p[:, 1] + 0.02)), "c3202b"),
          (strip((-0.02, 0.055), (0.02, 0.105), 0.003, 0.012), GOLD), (strip((0.02, 0.055), (-0.02, 0.105), 0.003, 0.012), GOLD),
          (lambda p: np.minimum.reduce([ell(p, (0.036 * np.sin(a), 0.178 - 0.022 * np.cos(a), 0.047 + 0.006 * np.cos(a)), (0.0068,) * 3) for a in np.linspace(-1.5, 1.5, 9)]), "ff5533")),
    sleeve=puff_sleeve("fdf9f0", "c3202b"), cuff=cuff("fdf9f0", "c3202b"), **legs("fdf9f0"), boot=shoe("8a4a22", trim="c3202b"),
    skirt=F((_sk, "2451b5"), (hem(_sk, -0.142, -0.128), "ffc52e"), (apron(_sk, 0.60), "ffc52e", True), pattern=P(STRIPES, 16, "d0242e")),
    hair=hair("33201a", back=0.06),
    hat=F((lambda p: box(rot(p, 0, -0.10, (0, 0.39, 0)), (0, 0.394, -0.008), (0.062, 0.008, 0.075), 0.007), "fdf9f0"), (lambda p: box(p, (0, 0.302, -0.090), (0.060, 0.092, 0.008), 0.007), "fdf9f0"),
          (lambda p: box(p, (0, 0.222, -0.090), (0.062, 0.006, 0.010), 0.005), "d0242e"), (lambda p: box(rot(p, 0, -0.10, (0, 0.39, 0)), (0, 0.394, 0.060), (0.064, 0.0095, 0.005), 0.004), "d0242e"),
          *flower((0.060, 0.362, 0.045), "ff5533", 0.012, facing=(0.5, 0, 1))))

# Copenhagen: Danish folk dress with red knitted cap and waistcoat, and bonnet, shawl and apron.
CAST["copenhagen_a"] = dict(
    top=F((body(), "fdf9f0"), (lambda p: np.maximum(np.maximum(fg.torso(p) - 0.007, p[:, 1] - 0.185), np.where(p[:, 2] > 0, 0.009 + 0.16 * np.maximum(p[:, 1] - 0.13, 0) - np.abs(p[:, 0]), -1)), "d8242c", True),
          (buttons((0.045, 0.07, 0.095, 0.12), 0.020, 0.0056, 0.062), "dfe6ef"), (collar(0.036, 0.011), "2a5fbf"), (bow((0, 0.180, 0.050), 0.9), "2a5fbf"), pattern=P(PLEATS, 16, "2f9e62")),
    sleeve=sleeve("fdf9f0", r=0.030), cuff=cuff("fdf9f0", "fdf9f0"), **legs("f0b52c", "fdf9f0", 0.002, tie="d8242c"), boot=shoe("23202b", toe="dfe6ef"),
    hair=hair("e2a84a"),
    hat=F((lambda p: su(dome((0.083, 0.075, 0.084), 0.340)(p), drooping(p, [(0, 0.375, -0.015, 0.050), (0.025, 0.435, -0.02, 0.030), (0.075, 0.445, -0.01, 0.020), (0.112, 0.405, 0.005, 0.012)]), 0.02), "d8242c", True),
          (ring(0.345, 0.078, 0.011), "fdf9f0"), (fur(lambda p: ell(p, (0.118, 0.388, 0.008), (0.017,) * 3)), "fdf9f0"), pattern=P(ZIGZAG, 16, "fdf9f0")))
_sk = skirt(0.158, r1=0.125, pleats=16, depth=0.004)
CAST["copenhagen_b"] = dict(
    top=F((body(), "1f7a55", True), (strip((-0.055, 0.17), (0, 0.095), 0.016, 0.009), "fdf9f0"), (strip((0.055, 0.17), (0, 0.095), 0.016, 0.0095), "fdf9f0"),
          (buttons((0.05, 0.072, 0.095), 0, 0.0065, 0.060), "dfe6ef"), (collar(0.035, 0.009), "d8242c"), pattern=P(FLOWERS, 16, "ffd86a")),
    sleeve=sleeve("d8242c", r=0.030), cuff=cuff("d8242c", "fdf9f0"), **legs("fdf9f0"), boot=shoe("23202b", toe="dfe6ef"),
    skirt=F((_sk, "d8242c"), (hem(_sk, -0.143, -0.133), "1f7a55"), (hem(_sk, -0.125, -0.118), "ffd23e"), (apron(_sk, 0.66), "fdf6e6", True), pattern=P(FLOWERS, 20, "3a78d8")),
    hair=hair("f0c060", braid(0.052), braid(-0.052)),
    hat=F((lambda p: np.maximum(np.maximum(ell(p, (0, 0.314, -0.022), (0.090, 0.082, 0.088)), -ell(p, (0, 0.255, 0.085), (0.078, 0.108, 0.080))), 0.275 - p[:, 1]), "2a5fbf", True),
          (lambda p: np.abs(np.maximum(ell(p, (0, 0.255, 0.085), (0.078, 0.108, 0.080)), 0)) + np.abs(np.minimum(ell(p, (0, 0.255, 0.085), (0.078, 0.108, 0.080)), 0)) - 0.005 + np.maximum(ell(p, (0, 0.314, -0.022), (0.094, 0.086, 0.092)), 0) + np.maximum(0.275 - p[:, 1], 0), "fdf9f0"),
          pattern=P(FLOWERS, 16, "ffd23e")))

# Tokyo: festival happi with headband, and a sakura kimono with obi.
_sk = skirt(0.04, r0=0.066, r1=0.084, waist=0.03)
CAST["tokyo_a"] = dict(
    top=F((body(0.004), "1e4fb8", True), (strip((-0.034, 0.195), (-0.010, 0.03), 0.0095, 0.008), "f8f4ea"), (strip((0.034, 0.195), (0.010, 0.03), 0.0095, 0.0085), "f8f4ea"),
          (belt(0.050, 0.010, 0.011), "e0242e"), (bow((0.03, 0.05, 0.064), 0.9, 0.04), "e0242e"), (lambda p: cyl(p, (0, 0.130, -0.052), 0.033, 0.009, 2, 0.003), "e0242e"), pattern=P(WAVES, 16, "e6f2ff")),
    sleeve=sleeve("1e4fb8", True, r=0.030, pattern=P(WAVES, 6, "e6f2ff")), cuff=bell("1e4fb8", "f8f4ea", True, 0.034, P(WAVES, 6, "e6f2ff")),
    skirt=F((_sk, "1e4fb8", True), (hem(_sk, -0.040, -0.026), "f8f4ea"), pattern=P(WAVES, 16, "e6f2ff")),
    **legs("f8f4ea", "23264a"), boot=shoe("f8f4ea", "8a5426", trim="e0242e"), hair=hair("1c1820", lambda p: ell(p, (0, 0.398, -0.03), (0.020, 0.028, 0.020))),
    hat=F((lambda p: np.maximum(np.abs(ell(p, (0, 0.309, -0.012), (0.083, 0.079, 0.083))) - 0.005, np.abs(p[:, 1] - 0.349) - 0.010), "fbf6ec"),
          (lambda p: ell(p, (0, 0.350, 0.066), (0.010, 0.010, 0.010)), "e0242e"), (bow((0.075, 0.352, -0.035), 1.3, 0.028), "fbf6ec")))
_sk = skirt(0.178, r0=0.062, r1=0.096, power=1.0)
CAST["tokyo_b"] = dict(
    top=F((body(0.004), "ff8fb4", True), (strip((-0.036, 0.195), (0.022, 0.085), 0.0095, 0.008), "fdf9f0"), (strip((0.036, 0.195), (-0.022, 0.085), 0.0095, 0.0095), "d5265b"),
          (belt(0.070, 0.026, 0.010), "f2b632"), (belt(0.070, 0.0055, 0.014), "2f9e8a"), (lambda p: box(p, (0, 0.088, -0.066), (0.040, 0.034, 0.017), 0.012), "f2b632"),
          (lambda p: box(p, (0, 0.088, -0.070), (0.011, 0.038, 0.018), 0.006), "d5265b"), pattern=P(FLOWERS, 16, "fff6fa")),
    sleeve=sleeve("ff8fb4", True, r=0.030, pattern=P(FLOWERS, 6, "fff6fa")), cuff=bell("ff8fb4", "d5265b", True, 0.047, P(FLOWERS, 6, "fff6fa")),
    skirt=F((_sk, "ff8fb4", True), (hem(_sk, -0.178, -0.160), "d5265b"), (lambda p: np.maximum(_sk(p) - 0.004, np.abs(p[:, 0] - 0.022 - 0.12 * (p[:, 1] + 0.1)) - 0.005 + 9 * (p[:, 2] < 0)), "d5265b"), pattern=P(FLOWERS, 20, "fff6fa")),
    **legs("fdf9f0"), boot=shoe("fdf9f0", "c0392b", trim="d5265b"), hair=hair("1c1820", bun(0.388, -0.040, 0.040), bun(0.275, -0.030, 0.026, 0.058), tuft=False),
    hat=F(*flower((0.062, 0.372, 0.030), "ff5f95", 0.0165, facing=(0.6, 0.2, 1)), *flower((0.074, 0.346, 0.010), "fdf9f0", 0.012, "ff5f95", (0.8, 0.0, 0.8)),
          (lambda p: np.minimum.reduce([ell(p, (0.082, 0.330 - 0.015 * i, 0.018), (0.0062,) * 3) for i in range(4)]), GOLD),
          (lambda p: cap(p, (-0.062, 0.415, -0.045), (0.060, 0.385, -0.038), 0.0042), "d5265b"), (lambda p: ell(p, (-0.066, 0.416, -0.045), (0.010,) * 3), GOLD)))

# Seoul: blue durumagi with the black gat, and hanbok with rainbow sleeves.
_sk = skirt(0.13, r0=0.066, r1=0.102, power=1.0)
CAST["seoul_a"] = dict(
    top=F((body(0.005), "3f8fd8"), (strip((-0.034, 0.195), (0.024, 0.10), 0.0095, 0.009), "fdf9f0"), (strip((0.034, 0.195), (-0.010, 0.12), 0.0095, 0.0085), "fdf9f0"),
          (bow((0.020, 0.105, 0.060), 1.05, 0.06), "e0304a"), (belt(0.045, 0.006, 0.010), "e0304a")),
    sleeve=sleeve("3f8fd8", r=0.032), cuff=bell("3f8fd8", "fdf9f0", z1=0.036),
    skirt=F((_sk, "3f8fd8"), (hem(_sk, -0.13, -0.118), "fdf9f0"), (lambda p: np.maximum(_sk(p) - 0.004, np.abs(p[:, 0] - 0.018) - 0.0045 + 9 * (p[:, 2] < 0)), "2a62a8")),
    **legs("fdf9f0", puff=0.004), boot=shoe("23202b", "fdf9f0"), hair=hair("1c1820", bun(0.385, -0.01, 0.022), tuft=False),
    hat=F((lambda p: disc(p, 0.366, 0.132, 0.0055), "24222e"), (lambda p: cyl(p, (0, 0.402, -0.008), 0.050, 0.038, 1, 0.006), "24222e"), (ring(0.374, 0.051, 0.006, (0, -0.008)), "e0304a"),
          (lambda p: np.minimum.reduce([ell(mx(p), (0.080 - 0.062 * t ** 2, 0.345 - 0.128 * t, 0.028 + 0.025 * t), (0.0062,) * 3) for t in np.linspace(0, 1, 9)]), "ff8a3d")))
_sk = skirt(0.178, r0=0.074, r1=0.132, pleats=18, depth=0.004, waist=0.095, power=0.6)
_rain = ["e0304a", "ffd23e", "2f9e62", "3f8fd8", "ff8fb4", "fdf9f0"]
_bands = lambda y0, h: (lambda p: np.stack([lin(c) for c in _rain])[(np.floor((y0 - p[:, 1]) / h).astype(int)) % 6])
CAST["seoul_b"] = dict(
    top=F((body(0.004), "ffd23e", True), (strip((-0.034, 0.195), (0.024, 0.12), 0.0095, 0.008), "fdf9f0"), (strip((0.034, 0.195), (-0.010, 0.135), 0.0095, 0.009), "e0304a"),
          (bow((0.018, 0.122, 0.060), 1.1, 0.075), "e0304a"), pattern=P(FLOWERS, 16, "ffffff")),
    sleeve=sleeve(_bands(0.01, 0.0135), r=0.032), cuff=F((bell("ffffff", "ffffff", z1=0.044).pieces[0][0], _bands(0.0, 0.0135)), s=0.9),
    skirt=F((_sk, "e8285a", True), (hem(_sk, -0.178, -0.158), GOLD), pattern=P(FLOWERS, 24, "ff9dbb")), **legs("fdf9f0"), boot=shoe("ffd23e", "fdf9f0", toe="e0304a"),
    hair=hair("1c1820", lambda p: cap(p, (0, 0.27, -0.075), (0, 0.13, -0.066), 0.020, 0.013), tuft=False, pieces=[(lambda p: su(ell(mx(p), (0.017, 0.150, -0.072), (0.017, 0.013, 0.010)), cap(p, (0, 0.15, -0.072), (0, 0.105, -0.070), 0.010, 0.014), 0.004), "e0304a")]),
    hat=F((lambda p: cyl(p, (0, 0.392, 0.018), 0.027, 0.016, 1, 0.005), "23202b"), (ring(0.380, 0.027, 0.005, (0, 0.018)), "e0304a"), (lambda p: ell(p, (0, 0.413, 0.018), (0.009,) * 3), "ff5533"),
          *flower((0, 0.392, 0.045), "ffd23e", 0.009, "e0304a"), *flower((0.062, 0.362, 0.028), "ff8fb4", 0.011, facing=(0.6, 0, 1))))

# Istanbul: fez, gold-braided cepken, sash and salvar, and a caftan with veil and coins.
CAST["istanbul_a"] = dict(
    top=F((body(), "fdf9f0"), (lambda p: np.maximum(np.maximum(fg.torso(p) - 0.008, 0.062 - p[:, 1]), np.where(p[:, 2] > 0, 0.020 + 0.10 * np.maximum(0.17 - p[:, 1], 0) - np.abs(p[:, 0]), -1)), "1a7f8e", True),
          (belt(0.045, 0.020, 0.011), "e0382a"), (lambda p: np.maximum(belt(0.045, 0.004, 0.014)(p), -9), GOLD), (lambda p: cap(p, (0.045, 0.03, 0.05), (0.052, -0.02, 0.055), 0.010, 0.013), "e0382a"), (collar(0.035, 0.009), GOLD), pattern=P(DIAMONDS, 16, "ffcf52")),
    sleeve=sleeve("1a7f8e", True, r=0.031, pattern=P(DIAMONDS, 6, "ffcf52")), cuff=bell("fdf9f0", GOLD, z1=0.034),
    pelvis=F((lambda p: fg.pelvis(p) - 0.012, "6b2f9a")), thigh=F((lambda p: ell(p, (0, -0.055, 0), (0.046, 0.090, 0.050)), "6b2f9a"), s=1.2),
    shin=F((lambda p: su(ell(p, (0, 0.0, 0), (0.040, 0.044, 0.044)), fg.shin(p), 0.012), "6b2f9a"), (lambda p: torus(p, (0, -0.066, 0), 0.0245, 0.006), GOLD)), boot=shoe("d23a22", curl=True, toe=GOLD),
    hair=hair("2a1a14"),
    hat=F((lambda p: np.maximum(np.hypot(p[:, 0], p[:, 2] + 0.012) - 0.071 + 0.14 * (p[:, 1] - 0.355), np.abs(p[:, 1] - 0.393) - 0.043) - 0.003, "d8202c"), (ring(0.355, 0.073, 0.0065, (0, -0.012)), GOLD),
          (lambda p: drooping(p, [(0, 0.440, -0.012, 0.005), (0.052, 0.443, 0.0, 0.004), (0.070, 0.420, 0.006, 0.004)]), "23202b"), (lambda p: cap(p, (0.071, 0.418, 0.006), (0.078, 0.372, 0.008), 0.0065, 0.0115), "23202b")),
    face=F((lambda p: su(cap(mx(p), (0.004, 0.2505, 0.082), (0.026, 0.2525, 0.069), 0.0066, 0.0045), cap(mx(p), (0.026, 0.2525, 0.069), (0.035, 0.263, 0.062), 0.0045, 0.0025), 0.003), "2a1a14"), s=0.6))
_sk = skirt(0.176, r0=0.066, r1=0.118, pleats=10, power=0.9)
CAST["istanbul_b"] = dict(
    top=F((body(0.004), "8a2fb0", True), (strip((0, 0.185), (0, 0.03), 0.014, 0.008), "ff9d2e"), (buttons((0.075, 0.095, 0.115, 0.135, 0.155), 0, 0.005, 0.063), GOLD), (belt(0.050, 0.010, 0.011), GOLD),
          (lambda p: ell(p, (0, 0.05, 0.068), (0.013, 0.011, 0.007)), "2fc0b0"), pattern=P(DIAMONDS, 16, "ffcf52")),
    sleeve=sleeve("8a2fb0", True, r=0.030, pattern=P(DIAMONDS, 6, "ffcf52")), cuff=bell("8a2fb0", "ff9d2e", True, 0.046, P(DIAMONDS, 6, "ffcf52")),
    skirt=F((_sk, "8a2fb0", True), (hem(_sk, -0.176, -0.162), GOLD), (apron(_sk, 0.26, bottom=-0.18), "ff9d2e"), pattern=P(DIAMONDS, 20, "ffcf52")), **legs("2fc0b0"), boot=shoe("ff9d2e", curl=True, toe=GOLD),
    hair=hair("2a1a14", braid(0.050), braid(-0.050)),
    hat=F((lambda p: np.maximum(np.hypot(p[:, 0], p[:, 2] + 0.012) - 0.070, np.abs(p[:, 1] - 0.380) - 0.024) - 0.004, "2fc0b0", True), (ring(0.356, 0.074, 0.006, (0, -0.012)), GOLD),
          (lambda p: np.minimum.reduce([ell(p, (0.076 * np.sin(a), 0.343, -0.012 + 0.079 * np.cos(a)), (0.0075, 0.0080, 0.0055)) for a in np.linspace(-1.2, 1.2, 9)]), GOLD),
          (lambda p: np.maximum(np.maximum(np.abs(ell(p, (0, 0.30, -0.03), (0.098, 0.115, 0.088))) - 0.0062, p[:, 2] + 0.035), 0.205 - p[:, 1]), "ffd9f0"), pattern=P(DIAMONDS, 16, "ffcf52")))

# Shanghai: brocade tang jacket with melon cap, and a red qipao with peonies.
_sk = skirt(0.04, r0=0.066, r1=0.080, waist=0.03)
_frog = lambda ys, c: [(strip((-0.017, y), (0.017, y), 0.0036, 0.010), c) for y in ys]
CAST["shanghai_a"] = dict(
    top=F((body(0.004), "1f4fae", True), (strip((0, 0.19), (0, 0.02), 0.003, 0.006), "163a86"), *_frog((0.055, 0.09, 0.125, 0.16), GOLD), (collar(0.036, 0.012, 0.200), GOLD), pattern=P(DIAMONDS, 16, "ffcf52")),
    sleeve=sleeve("1f4fae", True, pattern=P(DIAMONDS, 6, "ffcf52")), cuff=cuff("1f4fae", "fdf9f0", True, r=0.026, pattern=P(DIAMONDS, 6, "ffcf52"), band=0.0085),
    skirt=F((_sk, "1f4fae", True), (hem(_sk, -0.040, -0.028), GOLD), pattern=P(DIAMONDS, 16, "ffcf52")), **legs("23202b"), boot=shoe("23202b", "fdf9f0"),
    hair=hair("1c1820", lambda p: cap(p, (0, 0.26, -0.078), (0, 0.10, -0.068), 0.014, 0.008), tuft=False, pieces=[(lambda p: ell(p, (0, 0.10, -0.068), (0.012, 0.014, 0.012)), "d8202c")]),
    hat=F((lambda p: dome((0.085, 0.082, 0.086), 0.338)(p) + 0.0022 * np.cos(6 * np.arctan2(p[:, 0], p[:, 2] + 0.012)), "23202b"), (ring(0.343, 0.080, 0.0085), "d8202c"),
          (lambda p: ell(p, (0, 0.402, -0.012), (0.014,) * 3), "ff3b30"), (lambda p: ell(p, (0, 0.348, 0.072), (0.010, 0.012, 0.008)), "3fd09a")))
_sk = skirt(0.150, r0=0.060, r1=0.080, power=1.0)
CAST["shanghai_b"] = dict(
    top=F((body(0.003), "e01f2e", True), (strip((0.0, 0.185), (0.052, 0.140), 0.004, 0.008), GOLD), (collar(0.036, 0.011, 0.200), GOLD), (buttons((0.182,), 0, 0.0065, 0.056), GOLD),
          (lambda p: ell(p, (0.030, 0.158, 0.047), (0.0075,) * 3), GOLD), pattern=P(FLOWERS, 16, "ffcf52")),
    sleeve=F((lambda p: cap(p, (0, 0.002, 0), (0, -0.030, 0), 0.0288, 0.0285), "e01f2e", True), (lambda p: torus(p, (0, -0.048, 0), 0.024, 0.0055), GOLD), pattern=P(FLOWERS, 6, "ffcf52")), upper_skin=True,
    skirt=F((_sk, "e01f2e", True), (hem(_sk, -0.150, -0.138), GOLD), pattern=P(FLOWERS, 16, "ffcf52")), pelvis=F((fg.pelvis, "e01f2e")), thigh=F((fg.thigh, SK)), shin=F((fg.shin, SK)), boot=shoe("e01f2e", GOLD, toe="ff9dbb"),
    cuff=F((lambda p: torus(p, (0, -0.052, 0), 0.0145, 0.0048), "3fd09a")),
    hair=hair("1c1820", bun(0.378, -0.022, 0.032, 0.052)),
    hat=F(*[q for x in (1, -1) for q in flower((0.060 * x, 0.372, 0.014), "ff6fa0", 0.013, facing=(0.4 * x, 0.1, 1))], (lambda p: cap(mx(p), (0.066, 0.355, 0.0), (0.084, 0.275, 0.004), 0.0045, 0.0065), "e01f2e"),
          (lambda p: ell(mx(p), (0.085, 0.262, 0.004), (0.009, 0.012, 0.009)), GOLD)))

# Hanoi: blue ao dai with khan dong turban, and a yellow ao dai with the conical non la.
_sk = skirt(0.150, r0=0.062, r1=0.090, power=1.0)
CAST["hanoi_a"] = dict(
    top=F((body(0.004), "1559b5", True), (collar(0.036, 0.011, 0.200), "1559b5"), (buttons((0.182,), 0, 0.006, 0.056), GOLD), (lambda p: ell(p, (0.030, 0.160, 0.047), (0.0065,) * 3), GOLD),
          (lambda p: ell(p, (0.054, 0.130, 0.036), (0.0065,) * 3), GOLD), pattern=P(DOTS, 12, "ffcf52")),
    sleeve=sleeve("1559b5", True, pattern=P(DOTS, 6, "ffcf52")), cuff=cuff("1559b5", GOLD, True, pattern=P(DOTS, 6, "ffcf52")),
    skirt=F((_sk, "1559b5", True), (hem(_sk, -0.150, -0.140), GOLD), pattern=P(DOTS, 12, "ffcf52")), **legs("fdf9f0", puff=0.003), boot=shoe("23202b", GOLD), hair=hair("1c1820", tuft=False),
    hat=F(*[((lambda y, r: ring(y, r, 0.0125, zk=0.96))(0.344 + 0.017 * i, 0.076 + 0.005 * i), "1559b5" if i != 1 else "2f78dc") for i in range(3)], (dome((0.080, 0.070, 0.080), 0.345), "1c1820")))
_sk = skirt(0.176, r0=0.060, r1=0.096, power=1.1)
_cone = lambda p: np.maximum((np.hypot(p[:, 0], p[:, 2] + 0.008) - 0.162 * (0.478 - p[:, 1]) / 0.125) * 0.61, 0.353 - p[:, 1])
CAST["hanoi_b"] = dict(
    top=F((body(0.003), "ffc21f", True), (collar(0.036, 0.011, 0.200), "ffc21f"), (strip((0.0, 0.185), (0.052, 0.140), 0.0032, 0.007), "e0382a"), pattern=P(FLOWERS, 16, "e8332a")),
    sleeve=sleeve("ffc21f", True, pattern=P(FLOWERS, 6, "e8332a")), cuff=cuff("ffc21f", "e0382a", True, pattern=P(FLOWERS, 6, "e8332a")),
    skirt=F((_sk, "ffc21f", True), (hem(_sk, -0.176, -0.166), "e0382a"), pattern=P(FLOWERS, 20, "e8332a")), **legs("fdf9f0", puff=0.004), boot=shoe("e0382a", GOLD),
    hair=hair("1c1820", lambda p: cap(p, (0, 0.30, -0.062), (0, 0.13, -0.066), 0.040, 0.020), tuft=False),
    hat=F((lambda p: np.maximum(_cone(p) - 0.0016 * np.cos((p[:, 1] - 0.353) * 2 * np.pi / 0.0145), -(_cone(p + V(0, 0.016, 0)))), paint("f3dfa6", ("cf9f52", lambda p: 0.8 * (np.cos((p[:, 1] - 0.353) * 2 * np.pi / 0.0145) < -0.55)))),
          (lambda p: torus(p, (0, 0.353, -0.008), 0.160, 0.0055), "c98a3a"),
          (lambda p: cap(mx(p), (0.074, 0.345, 0.022), (0.052, 0.240, 0.040), 0.0048, 0.0048), "ff6fa0"), (lambda p: cap(mx(p), (0.052, 0.240, 0.040), (0.004, 0.214, 0.066), 0.0048), "ff6fa0")))

# ---------- Christmas ----------
RED, FUR, PINE = "d5141f", "fffaf0", "1f8a45"
furry = lambda f, a=0.0024: fur(f, a)


def _belly(p):
    return su(fg.torso(p) - 0.004, ell(p, (0, 0.070, 0.014), (0.086, 0.078, 0.078)), 0.02)


def _beard(p):
    q = mx(p)
    d = su(ell(p, (0, 0.205, 0.062), (0.050, 0.054, 0.030)), cap(p, (0, 0.18, 0.068), (0, 0.128, 0.078), 0.032, 0.012), 0.02)
    d = su(d, cap(q, (0.068, 0.285, 0.018), (0.046, 0.215, 0.050), 0.014, 0.026), 0.018)
    d = ss(d, ell(p, (0, 0.243, 0.088), (0.020, 0.0095, 0.024)), 0.005)
    a = np.arctan2(p[:, 0], 0.32 - p[:, 1])
    return (d + 0.0028 * np.sin(a * 34 + 1.5 * np.sin(p[:, 1] * 70))) * 0.85


def _stache(p):
    q = mx(p)
    return su(cap(q, (0.006, 0.2555, 0.086), (0.030, 0.2510, 0.078), 0.0105, 0.0095), cap(q, (0.030, 0.2510, 0.078), (0.050, 0.262, 0.062), 0.009, 0.004), 0.004)


def _glasses(p):
    q = mx(p)
    d = torus(rot(q, 1, 0.22, (0.030, 0.290, 0.074)), (0.030, 0.290, 0.074), 0.0195, 0.0032, 2)
    d = np.minimum(d, cap(q, (0, 0.293, 0.078), (0.011, 0.293, 0.077), 0.003))
    return np.minimum(d, cap(q, (0.049, 0.292, 0.069), (0.076, 0.296, 0.005), 0.003))


def _santa_hat(c1, c2, tip=(0.115, 0.385, 0.012)):
    x, y, z = tip
    return [(lambda p: su(dome((0.085, 0.078, 0.086), 0.342)(p), drooping(p, [(0, 0.375, -0.015, 0.054), (0.020, 0.442, -0.020, 0.034), (0.078, 0.455, -0.008, 0.022), (x, y, z, 0.011)]), 0.02), c1),
            (furry(ring(0.346, 0.081, 0.0145)), c2), (furry(lambda p: ell(p, (x + 0.006, y - 0.018, z + 0.004), (0.021,) * 3)), c2)]


mitten = lambda c: F((lambda p: np.minimum(fg.forearm(p) + 0.001, su(ell(p, (0.002, -0.084, 0), (0.0145, 0.024, 0.0190)), cap(p, (0.001, -0.068, 0.013), (0.005, -0.086, 0.026), 0.0085, 0.0075), 0.006)), c), s=0.9)
_sk = skirt(0.050, r0=0.080, r1=0.100, waist=0.045)
santa_face = [(_beard, FUR), (_stache, "ffffff"), (_glasses, GOLD)]
white_brows = F((lambda p: cap(mx(p), (0.013, 0.3265, 0.0745), (0.045, 0.3285, 0.0570), 0.0078, 0.0052), FUR), s=0.7)
CAST["xmas_santa"] = dict(
    top=F((_belly, RED), (furry(lambda p: np.maximum(np.maximum(_belly(p) - 0.007, np.abs(p[:, 0]) - 0.015), -p[:, 2])), FUR), (lambda p: np.maximum(_belly(p) - 0.009, np.abs(p[:, 1] - 0.050) - 0.013), "1d1a22"),
          (lambda p: np.maximum(box(p, (0, 0.050, 0.098), (0.021, 0.019, 0.009), 0.004), -box(p, (0, 0.050, 0.108), (0.012, 0.010, 0.012), 0.002)), GOLD), (furry(collar(0.040, 0.014)), FUR)),
    sleeve=sleeve(RED, r=0.032), cuff=F((lambda p: cap(p, (0, 0, 0), (0, -0.045, 0), 0.027, 0.024), RED), (furry(lambda p: torus(p, (0, -0.052, 0), 0.0195, 0.0095)), FUR)), fore=mitten("1d1a22"),
    skirt=F((_sk, RED), (furry(hem(_sk, -0.050, -0.026, 0.005)), FUR)), **legs(RED, puff=0.004), boot=shoe("1d1a22", high=True, trim=FUR), hair=hair(FUR, tuft=False, back=0.05), hat=F(*_santa_hat(RED, FUR)), face=F(*santa_face, s=0.75), brows=white_brows)
_sk = skirt(0.155, r1=0.125, pleats=10)
CAST["xmas_mrsclaus"] = dict(
    top=F((body(0.004), RED), (buttons((0.075, 0.10, 0.125), 0, 0.006, 0.060), GOLD), (belt(0.045, 0.010, 0.010), "1d1a22"), (furry(collar(0.044, 0.016)), FUR), (bow((0, 0.176, 0.062), 1.1), PINE)),
    sleeve=puff_sleeve(RED, FUR), cuff=F((lambda p: cap(p, (0, 0, 0), (0, -0.045, 0), 0.0235, 0.022), RED), (furry(lambda p: torus(p, (0, -0.052, 0), 0.0185, 0.0085)), FUR)),
    skirt=F((_sk, RED), (furry(hem(_sk, -0.155, -0.130, 0.005)), FUR), (apron(_sk, 0.60, bottom=-0.120), FUR, True), pattern=P(FLOWERS, 20, "2f9e4f")), **legs(FUR), boot=shoe("1d1a22", high=True, trim=FUR),
    hair=hair("f2efe8", bun(0.392, -0.030, 0.036), tuft=False), hat=F((lambda p: np.maximum(np.abs(ell(p, (0, 0.309, -0.012), (0.083, 0.078, 0.083))) - 0.006, np.abs(p[:, 2] - 0.010 + 0.3 * (p[:, 1] - 0.33)) - 0.010 + 9 * (p[:, 1] < 0.33)), RED), *flower((0.050, 0.366, 0.030), PINE, 0.014, "ff2f3c", (0.5, 0.4, 1))),
    face=F((_glasses, GOLD), s=0.6), brows=F((lambda p: fg.brows(p), "d8d2c8"), s=0.7))
_zig = lambda p: np.maximum(ell(p * V(1, 1, 1), (0, 0.186, 0.0), (0.088, 0.020, 0.066)) * 0.8 - 0.002 - 0.006 * np.cos(9 * np.arctan2(p[:, 0], p[:, 2])), -9.0)
_sk = skirt(0.045, r0=0.064, r1=0.088, waist=0.03, pleats=9, depth=0.010)
CAST["xmas_elf"] = dict(
    top=F((body(0.004), PINE), (_zig, RED), (belt(0.045, 0.010, 0.010), "5a2f14"), (lambda p: ell(p, (0, 0.045, 0.066), (0.013, 0.012, 0.006)), GOLD), (buttons((0.08, 0.105, 0.13), 0, 0.0068, 0.060), GOLD)),
    sleeve=sleeve(PINE), cuff=cuff("fff4e6", RED, True, pattern=P(STRIPES, 8, "e0202c")), skirt=F((_sk, PINE)),
    **legs("fff4e6", on=True, pattern=P(STRIPES, 8, "e0202c")), boot=shoe(PINE, "5a2f14", curl=True, trim=RED, toe=GOLD), hair=hair("d9812a"),
    hat=F((lambda p: su(dome((0.084, 0.078, 0.085), 0.344)(p), drooping(p, [(0, 0.38, -0.015, 0.052), (-0.010, 0.465, -0.02, 0.026), (-0.042, 0.515, -0.012, 0.010)]), 0.02), PINE), (ring(0.349, 0.081, 0.011), RED),
          (lambda p: ell(p, (-0.048, 0.522, -0.010), (0.014,) * 3), GOLD), (lambda p: ell(rot(mx(p), 2, -0.55, (0.074, 0.29, -0.006)), (0.098, 0.292, -0.010), (0.034, 0.0135, 0.0075)), SK)))
BR, CR = "9a5a2c", "f0d5a8"


def _deer(p):
    d = su(fg.head(p), ell(p, (0, 0.262, 0.064), (0.037, 0.031, 0.036)), 0.014)
    return ss(d, cap(p * V(1, 1, 1) - np.stack([0 * p[:, 0], 14 * p[:, 0] ** 2, 0 * p[:, 0]], -1), (-0.02, 0.243, 0.094), (0.02, 0.243, 0.094), 0.0030), 0.003)


def _antlers(p):
    q = mx(p)
    d = drooping(q, [(0.030, 0.365, -0.012, 0.0115), (0.060, 0.425, -0.022, 0.0100), (0.078, 0.485, -0.012, 0.0085), (0.066, 0.530, -0.004, 0.0060)])
    d = su(d, cap(q, (0.060, 0.425, -0.020), (0.098, 0.452, -0.004), 0.0088, 0.0060), 0.006)
    return su(d, cap(q, (0.077, 0.482, -0.012), (0.110, 0.512, -0.012), 0.0080, 0.0055), 0.006)


CAST["xmas_reindeer"] = dict(
    head=F((_deer, paint(BR, (CR, lambda p: fg.fall(ell(p, (0, 0.258, 0.072), (0.036, 0.028, 0.036)), 0.004)), ("6b3a18", lambda p: 0.9 * (_deer(p) < 9) * (np.abs(p[:, 1] - 0.243 - 14 * p[:, 0] ** 2) < 0.0035) * (np.abs(p[:, 0]) < 0.022) * (p[:, 2] > 0.075)))), s=0.85),
    lids=F((fg.lids, "7d4520"), s=0.55), brows=F((fg.brows, "4a2712"), s=0.7),
    face=F((lambda p: ell(p, (0, 0.283, 0.102), (0.0165, 0.0145, 0.014)), "ff1f2a"), s=0.7),
    top=F((_belly, paint(BR, (CR, lambda p: fg.fall(ell(p, (0, 0.080, 0.075), (0.052, 0.066, 0.040)), 0.006)))), (collar(0.044, 0.016), RED), (lambda p: cap(p, (0.030, 0.185, 0.050), (0.040, 0.095, 0.082), 0.012, 0.016), RED), (lambda p: ell(p, (0, 0.166, 0.066), (0.0145,) * 3), GOLD),
          (lambda p: ell(p, (0, 0.050, -0.070), (0.018, 0.026, 0.020)), CR)),
    sleeve=sleeve(BR), cuff=cuff(BR, r=0.0215), fore=mitten("4a2712"), **legs(BR), boot=shoe("4a2712", "2a1408", high=True),
    hair=F((lambda p: combed(su(ell(p, (0, 0.366, 0.004), (0.034, 0.024, 0.036)), drooping(p, [(0, 0.372, 0.02, 0.018), (0.012, 0.392, 0.05, 0.007)]), 0.01), p), "6b3a18")),
    hat=F((_antlers, "d9b27a"), (lambda p: ell(rot(mx(p), 2, 0.25, (0.075, 0.32, -0.01)), (0.104, 0.322, -0.014), (0.036, 0.018, 0.011)), paint(BR, (CR, lambda p: (np.abs(ell(rot(mx(p), 2, 0.25, (0.075, 0.32, -0.01)), (0.106, 0.322, 0.0), (0.026, 0.011, 0.012))) < 0.006) * 1.0)))))
SNOW = "f7fbff"
_ball = lambda p: ss(ell(p, (0, 0.298, -0.002), (0.086, 0.083, 0.082)), ell(mx(p), (fg.EX, fg.EY, fg.EZ + 0.024), (0.021, 0.0175, 0.018)), 0.010)
CAST["xmas_snowman"] = dict(
    head=F((lambda p: su(_ball(p), cap(p, (0, 0.18, -0.004), (0, 0.23, -0.006), 0.036), 0.01), SNOW), (lambda p: np.minimum.reduce([ell(mx(p), (x, 0.240 + 9 * x * x, 0.069 - 6 * x * x), (0.0058,) * 3) for x in (0.0, 0.014, 0.027)]), "1d1a22"), s=0.85),
    lids=F((fg.lids, "dbe8f7"), s=0.55), face=F((lambda p: cap(p, (0, 0.275, 0.072), (0.004, 0.270, 0.135), 0.0135, 0.0035) + 0.0006 * np.sin(p[:, 2] * 500), "ff7a1c"), s=0.7),
    top=F((lambda p: su(ell(p, (0, 0.145, 0), (0.074, 0.062, 0.062)), ell(p, (0, 0.045, 0.004), (0.092, 0.078, 0.082)), 0.012), SNOW), (buttons((0.03, 0.065), 0, 0.0095, 0.086), "1d1a22"), (lambda p: ell(p, (0, 0.128, 0.062), (0.0095,) * 3), "1d1a22"),
          (collar(0.046, 0.017), RED), (lambda p: cap(p, (-0.034, 0.185, 0.050), (-0.044, 0.085, 0.082), 0.012, 0.016), paint(RED, (PINE, lambda p: (np.sin(p[:, 1] * 210) > 0.2) * 1.0)))),
    sleeve=sleeve(SNOW, r=0.029), cuff=cuff(SNOW, PINE, r=0.023, band=0.0085), fore=mitten(RED), pelvis=F((lambda p: ell(p, (0, -0.005, 0), (0.080, 0.055, 0.072)), SNOW)),
    thigh=F((lambda p: fg.thigh(p) - 0.006, SNOW), s=1.2), shin=F((lambda p: fg.shin(p) - 0.004, SNOW)), boot=shoe("1d1a22", high=True),
    hair=F((lambda p: ell(p, (0, 0.34, -0.01), (0.05, 0.03, 0.05)), SNOW)),
    hat=F((lambda p: disc(p, 0.366, 0.108, 0.006), "23202b"), (lambda p: np.maximum(np.hypot(p[:, 0], p[:, 2] + 0.008) - 0.064 - 0.10 * (p[:, 1] - 0.37), np.abs(p[:, 1] - 0.420) - 0.052) - 0.003, "23202b"), (lambda p: np.maximum(np.hypot(p[:, 0], p[:, 2] + 0.008) - 0.072, np.abs(p[:, 1] - 0.384) - 0.011), RED),
          (lambda p: ell(rot(mx(p), 2, 0.5, (0.0, 0.386, 0.066)), (0.018, 0.386, 0.068), (0.018, 0.009, 0.006)), PINE), (lambda p: ell(p, (0, 0.386, 0.071), (0.0085,) * 3), "ff2f3c")))
GB, ICE = "b86a2c", "fff8ee"
_ice = lambda y, a=0.004, n=9, w=0.0034: (lambda p: (np.abs(p[:, 1] - y - a * np.sin(n * np.arctan2(p[:, 0], p[:, 2]))) < w) * 1.0)
CAST["xmas_gingerbread"] = dict(
    head=F((lambda p: su(ss(ell(p, (0, 0.298, -0.004), (0.090, 0.086, 0.066)), ell(mx(p), (fg.EX, fg.EY, fg.EZ + 0.024), (0.021, 0.0175, 0.018)), 0.010), cap(p, (0, 0.18, -0.004), (0, 0.23, -0.006), 0.034), 0.01), paint(GB, ("ff9d86", lambda p: 0.9 * fg.fall(ln((mx(p) - V(0.054, 0.264, 0.05)) * V(1, 1, 0.4)) - 0.008, 0.006)))),
           (lambda p: drooping(mx(p), [(0, 0.243, 0.0535, 0.0052), (0.016, 0.247, 0.0525, 0.005), (0.030, 0.259, 0.047, 0.0042)]), ICE), (lambda p: np.maximum(torus(p, (0, 0.298, 0.020), 0.0835, 0.0052, 2), 0.325 - p[:, 1]), ICE), s=0.85),
    lids=F((fg.lids, "9a5420"), s=0.55), brows=F((fg.brows, ICE), s=0.7),
    top=F((body(0.006), GB), (buttons((0.06,), 0, 0.0095, 0.062), "2fbf5f"), (buttons((0.095,), 0, 0.0095, 0.062), "ff2f3c"), (buttons((0.13,), 0, 0.0095, 0.062), "ffd23e"), (bow((0, 0.180, 0.056), 1.35), "ff2f3c"), (collar(0.036, 0.008), ICE)),
    sleeve=sleeve(paint(GB, (ICE, _ice(-0.045, 0.004, 5))), r=0.030), cuff=cuff(paint(GB, (ICE, _ice(-0.042, 0.004, 5))), r=0.027), fore=mitten(GB),
    pelvis=F((lambda p: fg.pelvis(p) - 0.005, GB)), thigh=F((lambda p: fg.thigh(p) - 0.003, GB), s=1.2), shin=F((lambda p: fg.shin(p) - 0.003, paint(GB, (ICE, _ice(-0.052, 0.005, 5, 0.0042))))), boot=shoe(GB, "8a4a1c", high=True),
    hair=F((lambda p: drooping(p, [(-0.03, 0.377, 0.015, 0.008), (-0.01, 0.395, 0.015, 0.009), (0.012, 0.380, 0.015, 0.008), (0.032, 0.392, 0.015, 0.006)]), ICE)),
    hat=F((lambda p: ell(rot(p, 2, 0.4, (0.045, 0.37, 0.02)), (0.066, 0.372, 0.022), (0.026, 0.012, 0.007)), PINE),
          (lambda p: ell(rot(p, 2, -0.5, (0.045, 0.37, 0.02)), (0.030, 0.386, 0.022), (0.024, 0.012, 0.007)), PINE), (lambda p: ell(p, (0.048, 0.374, 0.030), (0.0095,) * 3), "ff2f3c")))


def bake(job):
    """Meshes finely, so thin braid and tassels survive, then thins the mesh out in two steps."""
    name, slot, pc = job
    lo, hi = BOX[slot]
    v, n, t = fg.mesh(pc.f, lo, hi, 0.0046 * pc.s * 1.3)
    out = []
    for keep in KEEP:
        w, u = fast_simplification.simplify(v.astype(np.float32), t.astype(np.int32), 1 - keep, agg=4)
        w = w.astype(np.float64)
        e = 0.0008
        g = np.stack([pc.f(w + e * a) - pc.f(w - e * a) for a in np.eye(3)], -1)
        g /= np.maximum(ln(g), 1e-9)[:, None]
        out.append((name, w, g, pc.color(w), u, pc.pattern))
    return out


for wear in CAST.values():
    if wear.pop("upper_skin", False):
        wear["sleeve"].pieces.append(((lambda p: cap(p, (0, -0.03, 0), (0, -0.074, 0), 0.0185, 0.0165)), SK, False))

KEEP = (0.34, 0.12)
JOBS = [(f"{who}.{slot}", slot, pc) for who, wear in CAST.items() for slot, pc in wear.items() if isinstance(pc, Piece)]


def _run(i):
    return bake(JOBS[i])


if __name__ == "__main__":
    os.makedirs(fg.OUT, exist_ok=True)
    with Pool(3) as pool:
        baked = pool.map(_run, range(len(JOBS)), chunksize=4)
    for j, fn in enumerate(("cast.glb", "cast_lo.glb")):
        ms = [b[j] for b in baked]
        fg.glb(os.path.join(fg.OUT, fn), ms, small=True)
        print(fn, os.path.getsize(os.path.join(fg.OUT, fn)) // 1024, "KB", {w: sum(len(m[4]) for m in ms if m[0].startswith(w + ".")) for w in CAST})
    with open(os.path.join(fg.OUT, "cast.txt"), "w") as f:
        for who in CAST:
            f.write(" ".join([who, *(f"{n.split('.')[1]}={i}" for i, (n, _, _) in enumerate(JOBS) if n.startswith(who + "."))]) + "\n")
