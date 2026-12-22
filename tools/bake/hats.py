"""Sculpts the hats a crew can win: a souvenir and a festive hat from each of the nine cities.

  assets/models/hats.glb, hats_lo.glb   the hats, and one flat hairdo that fits under all of them
  assets/models/hats.txt                one hat per line, in the format of cast.txt
Usage: python tools/bake/hats.py
"""
import os
from multiprocessing import Pool
import numpy as np
import figure as fg
import cast as c
from cast import Piece, dome, drooping, flower, fur, ring, GOLD, WHITE, BLACK
from figure import V, ln, ell, cap, box, cyl, torus, su, ss, rot, mx, paint

Z = -0.008
EYE = "17131c"
GREEN = "2f9a4c"


def at(f, dx=0.0, dy=0.0, dz=0.0):
    return lambda p: f(p - V(dx, dy, dz))


def both(f):
    return lambda p: f(mx(p))


def blob(x, y, z, *r):
    return lambda p: ell(p, (x, y, z), r if len(r) == 3 else r * 3)


def rod(a, b, ra, rb=None):
    return lambda p: cap(p, a, b, ra, rb)


def lathe(profile, lo, hi, z=Z):
    """A turned shape: radius by height."""
    return lambda p: np.maximum((np.hypot(p[:, 0], p[:, 2] - z) - profile(p[:, 1])) * 0.7, np.maximum(p[:, 1] - hi, lo - p[:, 1]))


def corners(p):
    q = p - V(0, 0, Z)
    q[:, 0], q[:, 2] = np.abs(q[:, 0]), np.abs(q[:, 2])
    return q


def turned(p):
    return np.arctan2(p[:, 0], p[:, 2] - Z)


# ---------- souvenirs ----------
IRON, IRON_DARK = "b9793a", "7d4a22"


def _tower(p):
    q = corners(p)
    d = su(cap(q, (0.052, 0.372, 0.052), (0.021, 0.440, 0.021), 0.0125, 0.0085), cap(q, (0.021, 0.440, 0.021), (0.003, 0.540, 0.003), 0.0085, 0.0075), 0.006)
    return np.minimum(d, cap(p, (0, 0.54, Z), (0, 0.572, Z), 0.006, 0.004))


def _bus(p):
    return box(p, (0, 0.435, Z), (0.050, 0.062, 0.098), 0.014)


def _panes(p):
    """Windows on both decks, proud of the red so that they stay crisp when the mesh is thinned."""
    q = mx(p)
    z = np.clip(np.round((p[:, 2] - Z) / 0.040), -2, 2) * 0.040 + Z
    side = np.stack([q[:, 0], p[:, 1], p[:, 2] - z], -1)
    front = np.stack([q[:, 0], p[:, 1], np.abs(p[:, 2] - Z)], -1)
    d = [f for y in (0.4655, 0.4165) for f in (box(side, (0.050, y, 0), (0.0035, 0.0125, 0.0145), 0.003), box(front, (0, y, 0.098), (0.034, 0.0125, 0.0035), 0.003))]
    return np.minimum.reduce(d)


def _drips(p):
    d = ell(p, (0, 0.372, Z), (0.092, 0.056, 0.092))
    for a, y in ((0.35, 0.325), (1.3, 0.312), (2.3, 0.330), (3.4, 0.308), (4.4, 0.325), (5.5, 0.336)):
        x, z = 0.083 * np.sin(a), 0.083 * np.cos(a) + Z
        d = su(d, cap(p, (x, 0.366, z), (x * 1.03, y, z * 1.03), 0.013, 0.012), 0.012)
    return np.maximum(d, -ell(p, (0, 0.300, -0.006), (0.066, 0.068, 0.070)))


def _swan(p):
    d = su(ell(p, (0, 0.392, -0.024), (0.066, 0.040, 0.082)), cap(p, (0, 0.408, -0.085), (0, 0.438, -0.118), 0.024, 0.008), 0.03)
    neck = [(0, 0.405, 0.040), (0, 0.450, 0.070), (0, 0.492, 0.052), (0, 0.522, 0.058)]
    for i, (a, b) in enumerate(zip(neck[:-1], neck[1:])):
        d = su(d, cap(p, a, b, 0.019 - 0.002 * i, 0.017 - 0.002 * i), 0.014)
    return su(d, ell(p, (0, 0.527, 0.064), (0.019, 0.018, 0.025)), 0.008)


def cub(base, *extra, ear=0.017, ears="round", nose=EYE, muzzle=WHITE, y=0.0):
    """A small animal that lies on the head and looks ahead."""
    e = blob(0.034, 0.477 + y, 0.022, ear, ear, ear * 0.7) if ears == "round" else rod((0.029, 0.466 + y, 0.022), (0.036, 0.500 + y, 0.020), 0.017, 0.004)
    return [(blob(0, 0.388 + y, -0.030, 0.064, 0.040, 0.078), base), (blob(0, 0.437 + y, 0.030, 0.052, 0.044, 0.043), base), (both(e), base),
            (both(blob(0.040, 0.368 + y, 0.045, 0.018, 0.015, 0.026)), base), (blob(0, 0.424 + y, 0.066, 0.021, 0.015, 0.013), muzzle), (blob(0, 0.432 + y, 0.079, 0.0075, 0.0055, 0.005), nose),
            (both(blob(0.0215, 0.445 + y, 0.0675, 0.0068, 0.0082, 0.006)), EYE), *extra]


STRIPE = lambda p: (np.sin(p[:, 2] * 210) > 0.45) * (p[:, 1] > 0.385) * (p[:, 2] < -0.005) * 1.0 + ((np.sin(p[:, 0] * 260) ** 2 < 0.25) * (p[:, 1] > 0.458) * (p[:, 2] > 0.0)) * 1.0


def _glass(y):
    t = np.clip((y - 0.385) / 0.135, 0, 1)
    return 0.030 + 0.016 * np.sin(np.pi * (t * 1.65 + 0.02)) + 0.010 * t ** 3 * 2


def _shell(p):
    return np.maximum(ell(p, (0, 0.372, -0.014), (0.090, 0.062, 0.100)), 0.366 - p[:, 1])


def _scutes(p):
    a, r = turned(p), np.hypot(p[:, 0], p[:, 2] + 0.014)
    return ((np.abs(r - 0.046) < 0.0045) | ((np.abs(np.sin(a * 3)) < 0.10 / np.maximum(r / 0.05, 0.4)) & (r > 0.046))) * 1.0


SOUVENIRS = dict(
    paris_tower=[(lambda p: ell(rot(p, 2, -0.10, (0, 0.36, 0)), (0.004, 0.366, -0.010), (0.098, 0.024, 0.094)), "27408f"), (_tower, IRON),
                 (lambda p: box(corners(p), (0, 0.438, 0), (0.030, 0.006, 0.030), 0.002), IRON_DARK), (lambda p: box(corners(p), (0, 0.486, 0), (0.0175, 0.005, 0.0175), 0.002), IRON_DARK),
                 (lambda p: np.maximum(np.abs(np.hypot(mx(p)[:, 0], p[:, 1] - 0.376) - 0.040) - 0.005, np.maximum(np.abs(np.abs(p[:, 2] - Z) - 0.046) - 0.005, 0.378 - p[:, 1])), IRON_DARK)],
    london_bus=[(_bus, "d8161f"), (_panes, "26334f"), (lambda p: np.maximum(_bus(p) - 0.0025, np.abs(p[:, 1] - 0.441) - 0.0045), "f7e7c4"), (lambda p: cyl(corners(p), (0.046, 0.380, 0.056), 0.021, 0.009, 0, 0.004), BLACK), (lambda p: cyl(corners(p), (0.054, 0.380, 0.056), 0.009, 0.004, 0, 0.002), "cfd3da"),
                (both(blob(0.032, 0.392, 0.089, 0.0085, 0.0085, 0.006)), "ffe9a0")],
    rome_gelato=[(_drips, "ff9fbe"), (blob(0, 0.424, Z, 0.062, 0.030, 0.062), "fff0cf"),
                 (lathe(lambda y: np.clip(0.058 - (y - 0.432) * 0.44, 0.003, 1), 0.432, 0.560), paint("dd9a45", ("a8652a", lambda p: ((np.abs(np.sin(turned(p) * 4 + p[:, 1] * 60)) < 0.22) | (np.abs(np.sin(turned(p) * 4 - p[:, 1] * 60)) < 0.22)) * 1.0))),
                 (lambda p: torus(p, (0, 0.435, Z), 0.057, 0.0065), "b8702e"), (blob(0.058, 0.398, 0.050, 0.013), "d8161f")],
    copenhagen_swan=[(_swan, WHITE), (both(lambda p: ell(rot(p, 2, 0.35, (0.05, 0.40, -0.03)), (0.057, 0.406, -0.034), (0.017, 0.034, 0.066))), "e9e6f2"),
                     (rod((0, 0.523, 0.084), (0, 0.516, 0.107), 0.0095, 0.0055), "f08a1d"), (both(blob(0.0155, 0.532, 0.074, 0.0050)), EYE),
                     (lambda p: np.maximum(torus(p, (0, 0.552, 0.058), 0.012, 0.0055), -p[:, 1] + 0.54), GOLD), (lambda p: np.minimum.reduce([ell(p, (0.013 * np.sin(a), 0.563, 0.058 + 0.013 * np.cos(a)), (0.0045, 0.008, 0.0045)) for a in (0, 2.1, 4.2)]), GOLD)],
    tokyo_cat=cub(WHITE, (lambda p: torus(rot(p, 0, 0.5, (0, 0.402, 0.022)), (0, 0.402, 0.022), 0.040, 0.0075), "d8161f"), (blob(0, 0.390, 0.064, 0.0125), GOLD),
                  (rod((0.050, 0.405, 0.020), (0.068, 0.470, 0.034), 0.014, 0.015), WHITE), (blob(0.069, 0.482, 0.036, 0.0165, 0.0155, 0.0155), WHITE), (both(rod((0.030, 0.474, 0.034), (0.035, 0.490, 0.031), 0.0085, 0.003)), "f58a9b"), ears="pointed", nose="e8566c"),
    seoul_tiger=cub(paint("f28a1c", (BLACK, STRIPE)), (rod((0, 0.395, -0.095), (0.012, 0.445, -0.128), 0.012, 0.011), "f28a1c"), (blob(0.013, 0.456, -0.130, 0.0135), BLACK), (both(blob(0.034, 0.478, 0.031, 0.009, 0.010, 0.006)), "ffd9c0")),
    istanbul_tea=[(lambda p: np.minimum(cyl(p, (0, 0.374, Z), 0.092, 0.006, 1, 0.004), torus(p, (0, 0.381, Z), 0.088, 0.006)), paint(WHITE, ("d8161f", lambda p: (np.sin(turned(p) * 10) > 0.35) * (np.hypot(p[:, 0], p[:, 2] - Z) > 0.066) * 1.0))),
                  (lathe(_glass, 0.385, 0.500), "c9430f"), (lathe(lambda y: _glass(y) + 0.0015, 0.499, 0.522), "f4efe6"), (lathe(lambda y: _glass(y) + 0.002, 0.516, 0.524), GOLD), (lathe(lambda y: _glass(y) + 0.002, 0.383, 0.391), GOLD),
                  (lambda p: box(rot(p, 1, 0.5, (0.062, 0.39, 0.030)), (0.062, 0.392, 0.030), (0.010, 0.010, 0.010), 0.003), WHITE)],
    shanghai_panda=[(blob(0, 0.388, -0.030, 0.066, 0.042, 0.078), WHITE), (blob(0, 0.440, 0.028, 0.056, 0.046, 0.044), WHITE), (both(blob(0.041, 0.480, 0.020, 0.0185, 0.0180, 0.013)), BLACK), (both(blob(0.044, 0.370, 0.046, 0.020, 0.017, 0.028)), BLACK),
                    (both(lambda p: ell(rot(p, 2, 0.5, (0.024, 0.444, 0.064)), (0.024, 0.444, 0.0635), (0.0125, 0.0160, 0.0085))), BLACK), (both(blob(0.0220, 0.447, 0.0712, 0.0048)), WHITE), (blob(0, 0.428, 0.073, 0.0085, 0.006, 0.006), BLACK),
                    (rod((-0.075, 0.395, 0.078), (0.050, 0.412, 0.090), 0.0065), "67b04a"), (lambda p: ell(rot(p, 2, 0.6, (0.055, 0.42, 0.09)), (0.060, 0.424, 0.090), (0.022, 0.007, 0.005)), GREEN)],
    hanoi_turtle=[(_shell, paint("3f8f4f", ("235c36", _scutes))), (lambda p: np.maximum(_shell(p) - 0.006, np.abs(p[:, 1] - 0.371) - 0.0065), "c9b45a"), (rod((0, 0.383, 0.078), (0, 0.407, 0.104), 0.019, 0.022), "8fbf5a"),
                  (both(blob(0.0160, 0.416, 0.118, 0.0055)), EYE), (lambda p: ell(corners(p), (0.080, 0.370, 0.062), (0.028, 0.010, 0.019)), "8fbf5a"),
                  (lambda p: box(p, (0, 0.455, -0.014), (0.024, 0.034, 0.024), 0.003), paint("e9dcc0", ("6d5a4a", lambda p: ((np.abs(p[:, 0]) < 0.009) | (np.abs(p[:, 2] + 0.014) < 0.009)) * (np.abs(p[:, 1] - 0.455) < 0.016) * 1.0))),
                  (lambda p: box(p, (0, 0.507, -0.014), (0.015, 0.018, 0.015), 0.003), "e9dcc0"),
                  *[((lambda y, w: lambda p: np.maximum((np.maximum(np.abs(p[:, 0]), np.abs(p[:, 2] + 0.014)) - w + (p[:, 1] - y) * 1.5) * 0.55, y - p[:, 1]))(y, w), "c23a22") for y, w in ((0.486, 0.035), (0.524, 0.025))]],
)

# ---------- festive hats ----------
BLUE = "1f45b0"


def _rocket(p):
    return rot(p, 2, -0.42, (0, 0.44, Z))


def _parasol(p):
    r = np.hypot(p[:, 0], p[:, 2] - Z)
    roof = lambda y0: (r - (0.545 - y0 - p[:, 1]) / 0.078 * 0.158 - 0.004 * np.cos(8 * turned(p))) * 0.42
    return np.maximum(np.maximum(roof(0.0), -roof(0.014)), 0.462 - p[:, 1])


def _wreath(y=0.352, r=0.082, t=0.015, a=0.005):
    return lambda p: torus(p, (0, y, Z), r, t) + a * np.sin(turned(p) * 18 + p[:, 1] * 260) * np.sin(p[:, 1] * 210 + turned(p) * 7) - a * 0.5


def _candle(a, r=0.074):
    x, z = r * np.sin(a), r * np.cos(a) + Z
    return [(rod((x, 0.36, z), (x, 0.440, z), 0.0098), WHITE), (rod((x, 0.458, z), (x, 0.481, z), 0.0095, 0.0025), "ffb52e")]


def _petal(a, r=0.024):
    x, z = np.sin(a) * r, np.cos(a) * r + Z
    return lambda p: su(ell(p, (x, 0.474, z), (0.030, 0.050, 0.030)), cap(p, (x * 1.15, 0.50, z * 1.15), (x * 1.55, 0.552, z * 1.55 - Z * 0.55), 0.015, 0.003), 0.014)


def _leaf(s):
    return lambda p: ell(rot(p, 2, s * 0.62, (0, 0.38, Z)), (0, 0.425, Z + 0.012), (0.021, 0.075, 0.008))


def ringed(n, r, y, f, turn=0.0):
    return [q for i in range(n) for q in f(r * np.sin(2 * np.pi * i / n + turn), y, r * np.cos(2 * np.pi * i / n + turn) + Z)]


FESTIVE = dict(
    paris_festive=[(lambda p: drooping(p, [(0, 0.372, -0.012, 0.080), (0, 0.420, -0.006, 0.060), (0.004, 0.462, 0.022, 0.040), (0.008, 0.462, 0.066, 0.022)]), "d8202c"), (ring(0.344, 0.077, 0.0115), "b3121d"),
                   (lambda p: cyl(p, (0.052, 0.372, 0.060), 0.0245, 0.006, 2, 0.002), BLUE), (lambda p: cyl(p, (0.052, 0.372, 0.063), 0.0165, 0.007, 2, 0.002), WHITE), (lambda p: cyl(p, (0.052, 0.372, 0.066), 0.0085, 0.008, 2, 0.002), "d8202c"),
                   (rod((0.046, 0.350, 0.066), (0.040, 0.312, 0.068), 0.0065, 0.0085), BLUE), (rod((0.058, 0.350, 0.066), (0.064, 0.314, 0.066), 0.0065, 0.0085), "d8202c")],
    london_festive=[(dome((0.084, 0.050, 0.084), 0.345, (0, 0.348, -0.010)), "2b2550"), (ring(0.349, 0.081, 0.0075), GOLD),
                    (lambda p: cap(_rocket(p), (0, 0.415, Z), (0, 0.492, Z), 0.0255), "2f6fe0"),
                    *[((lambda y: lambda p: torus(_rocket(p), (0, y, Z), 0.0235, 0.0065))(y), "ffd23e") for y in (0.418, 0.452, 0.486)],
                    (lambda p: cap(_rocket(p), (0, 0.512, Z), (0, 0.556, Z), 0.031, 0.003), "e2202c"), (lambda p: cap(_rocket(p), (0, 0.392, Z), (0, 0.352, Z), 0.017, 0.006), "ff8a1f"),
                    (lambda p: ell(corners(_rocket(p)), (0.027, 0.408, 0), (0.014, 0.022, 0.0055)), "e2202c"),
                    *[(blob(x, y, z, r), col) for x, y, z, r, col in ((-0.052, 0.418, 0.050, 0.0095, "ffe27a"), (-0.078, 0.396, 0.020, 0.0085, "ff8a1f"), (-0.030, 0.402, 0.066, 0.0075, "ff5fa2"))]],
    rome_festive=[(_parasol, paint("fff6e0", ("e2303a", lambda p: (np.cos(4 * turned(p)) > 0) * 1.0))), (rod((0, 0.36, Z), (0, 0.545, Z), 0.0055), "caa36a"), (blob(0, 0.553, Z, 0.0105), "f2c230"),
                  (dome((0.084, 0.034, 0.084), 0.352, (0, 0.352, -0.010)), "f3d58c"), (lambda p: ell(p, (0.045, 0.382, 0.042), (0.020, 0.018, 0.020)), paint("f0483a", (WHITE, lambda p: (np.cos(6 * np.arctan2(p[:, 0] - 0.045, p[:, 1] - 0.382)) > 0.2) * 1.0)))],
    copenhagen_festive=[(_wreath(), "1f7a3d"), *[q for i in range(5) for q in _candle(2 * np.pi * i / 5 + 0.62)], *ringed(8, 0.094, 0.356, lambda x, y, z: [(blob(x, y, z, 0.0085), "d8161f")])],
    tokyo_festive=[(_wreath(0.350, 0.080, 0.0095, 0.002), "6d4632"), (rod((0.066, 0.36, -0.02), (0.090, 0.445, -0.030), 0.0075, 0.005), "6d4632"), (rod((0.090, 0.445, -0.03), (0.070, 0.510, -0.020), 0.005, 0.0035), "6d4632"),
                   (rod((0.084, 0.42, -0.028), (0.125, 0.470, -0.020), 0.005, 0.0035), "6d4632"),
                   *[q for (x, y, z), s, col in (((-0.062, 0.360, 0.058), 0.021, "ffb3cf"), ((-0.014, 0.366, 0.084), 0.023, "ffd3e2"), ((0.036, 0.362, 0.076), 0.020, "ff8fb8"), ((0.074, 0.364, 0.040), 0.019, "ffc4da"), ((-0.088, 0.360, 0.010), 0.018, "ff8fb8"),
                                                 ((0.098, 0.442, -0.014), 0.018, "ffb3cf"), ((0.066, 0.514, -0.008), 0.021, "ffd3e2"), ((0.126, 0.474, -0.010), 0.018, "ff8fb8"), ((0.078, 0.400, -0.014), 0.015, "ffd3e2"))
                     for q in flower((x, y, z), col, s, "e8436f", facing=(x * 4, 0.15, 1) if y > 0.38 else (x, 0.03, z - Z))], (_wreath(0.351, 0.0835, 0.0085, 0.005), "7fbf6a")],
    seoul_festive=[(lambda p: cyl(p, (0, 0.462, -0.040), 0.104, 0.011, 2, 0.008), paint("ffd95a", ("f3bd2f", lambda p: ((np.hypot(p[:, 0] + 0.052, p[:, 1] - 0.51) < 0.020) | (np.hypot(p[:, 0] - 0.064, p[:, 1] - 0.485) < 0.014) | (np.hypot(p[:, 0] - 0.030, p[:, 1] - 0.535) < 0.011)) * 1.0))),
                   (dome((0.083, 0.040, 0.083), 0.350, (0, 0.350, -0.010)), "3b3f8f"), (blob(0, 0.400, 0.004, 0.040, 0.036, 0.034), WHITE), (blob(0, 0.446, 0.018, 0.034, 0.030, 0.029), WHITE),
                   (both(rod((0.014, 0.466, 0.010), (0.022, 0.520, 0.002), 0.0115, 0.0085)), WHITE), (both(rod((0.015, 0.476, 0.018), (0.021, 0.514, 0.010), 0.0055, 0.004)), "ff9fbe"), (both(blob(0.0140, 0.449, 0.0435, 0.0055)), EYE), (blob(0, 0.440, 0.0470, 0.0055, 0.004, 0.004), "ff6f91")],
    istanbul_festive=[(dome((0.084, 0.044, 0.084), 0.348, (0, 0.348, -0.010)), GREEN), (_leaf(1), "3fae5a"), (_leaf(-1), "3fae5a"), (rod((0, 0.38, Z), (0, 0.436, Z), 0.009), "3fae5a"),
                      *[(_petal(2 * np.pi * i / 5), paint("e2202c" if i % 2 else "ff4a3a", ("ffc13a", lambda p: np.clip((p[:, 1] - 0.522) / 0.012, 0, 1)))) for i in range(5)]],
    shanghai_festive=[(blob(0, 0.392, -0.022, 0.066, 0.044, 0.082), "1f9e63"), (lambda p: su(ell(p, (0, 0.436, 0.022), (0.050, 0.040, 0.046)), ell(p, (0, 0.424, 0.080), (0.036, 0.021, 0.036)), 0.02), "1f9e63"), (blob(0, 0.404, 0.078, 0.032, 0.0085, 0.034), "d8202c"),
                      (both(blob(0.028, 0.468, 0.048, 0.0155)), WHITE), (both(blob(0.030, 0.470, 0.0600, 0.0072)), EYE), (both(blob(0.014, 0.446, 0.106, 0.0095, 0.008, 0.0095)), GOLD),
                      (both(lambda p: drooping(p, [(0.026, 0.474, 0.012, 0.0095), (0.040, 0.520, -0.022, 0.008), (0.062, 0.550, -0.020, 0.0045)])), GOLD), (both(rod((0.030, 0.428, 0.100), (0.072, 0.404, 0.112), 0.005, 0.003)), "ff5a3a"),
                      *[(rod((0, y, z), (0, y + 0.030, z - 0.022), 0.0135, 0.004), "ff5a3a") for y, z in ((0.468, 0.004), (0.440, -0.034), (0.428, -0.068))], (both(blob(0.020, 0.399, 0.106, 0.0045, 0.0085, 0.0045)), WHITE)],
    hanoi_festive=[(lathe(lambda y: 0.052 + (y - 0.352) * 0.45, 0.352, 0.402), paint("d8161f", (GOLD, lambda p: (np.abs(p[:, 1] - 0.378) < 0.0055) * 1.0))), (lambda p: torus(p, (0, 0.402, Z), 0.074, 0.0075), GOLD),
                   (lambda p: su(ell(p, (0, 0.455, Z), (0.078, 0.052, 0.078)), ell(p, (0, 0.508, Z), (0.050, 0.044, 0.050)), 0.02) + 0.0035 * np.sin(p[:, 0] * 170) * np.sin(p[:, 1] * 190 + 1) * np.sin(p[:, 2] * 180 + 2), "2c8a3e"),
                   *ringed(6, 0.076, 0.446, lambda x, y, z: [(blob(x, y, z, 0.0145), "ff9a1a")]), *ringed(5, 0.060, 0.488, lambda x, y, z: [(blob(x, y, z, 0.0135), "ffb02a")], 0.5), *ringed(3, 0.036, 0.530, lambda x, y, z: [(blob(x, y, z, 0.0125), "ff9a1a")], 0.2),
                   *flower((0, 0.566, Z), "ffe14a", 0.012, "e8436f", facing=(0, 0.3, 1))],
)

HATS = {**SOUVENIRS, **FESTIVE}
# The little faces need more triangles than cloth does.
c.KEEP = (0.45, 0.24)
JOBS = [("hair.hair", "hair", c.hair("5a3419", tuft=False))] + [(f"{k}.hat", "hat", Piece(*v)) for k, v in HATS.items()]


def _run(i):
    return c.bake(JOBS[i])


if __name__ == "__main__":
    with Pool(3) as pool:
        baked = pool.map(_run, range(len(JOBS)), chunksize=1)
    for j, fn in enumerate(("hats.glb", "hats_lo.glb")):
        ms = [b[j] for b in baked]
        fg.glb(os.path.join(fg.OUT, fn), ms, small=True)
        print(fn, os.path.getsize(os.path.join(fg.OUT, fn)) // 1024, "KB", {m[0]: len(m[4]) for m in ms})
    with open(os.path.join(fg.OUT, "hats.txt"), "w") as f:
        for i, k in enumerate(HATS):
            f.write(f"{k} hair=0 hat={i + 1}\n")
