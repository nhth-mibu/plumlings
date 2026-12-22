"""Grows the plants and small set pieces and writes assets/models/foliage.glb.

Vertex alpha is the sway weight used by the detail shader (0 = rooted, 1 = tip).
Usage: python tools/bake/foliage.py
"""
import os
import numpy as np
from figure import OUT, V, glb, lin, ln


class Buf:
    def __init__(self):
        self.v, self.n, self.c, self.t, self.k = [], [], [], [], 0

    def add(self, v, n, c, t):
        self.v.append(np.asarray(v, float)); self.n.append(np.asarray(n, float)); self.c.append(np.asarray(c, float))
        self.t.append(np.asarray(t) + self.k); self.k += len(v)

    def out(self, name):
        v, n = np.concatenate(self.v), np.concatenate(self.n)
        return name, v, n / np.maximum(ln(n), 1e-9)[:, None], np.concatenate(self.c), np.concatenate(self.t)


def tint(h, w):
    return np.append(lin(h), w)


def mixc(a, b, t, w):
    return np.append(lin(a) * (1 - t) + lin(b) * t, w)


def blade(b, p, yaw, h, w, lean, root, tip, seg=3):
    d, s = V(np.cos(yaw), 0, np.sin(yaw)), V(-np.sin(yaw), 0, np.cos(yaw))
    vs, ns, cs = [], [], []
    for i in range(seg + 1):
        t = i / seg
        c = V(*p) + V(0, 1, 0) * h * t * (1 - .25 * lean * t) + d * h * lean * t * t
        ww = w * (1 - t ** 1.6)
        # normals lean upwards so a lawn shades like a surface, not like cards
        nn = V(0, 1.0, 0) + .45 * d * (1 - t) + .25 * s
        col = mixc(root, tip, t, t * t)
        if i == seg:
            vs += [c]; ns += [nn]; cs += [col]
        else:
            vs += [c - s * ww / 2, c + s * ww / 2]; ns += [nn - .3 * s, nn + .3 * s]; cs += [col, col]
    t = []
    for i in range(seg - 1):
        t += [[2 * i, 2 * i + 1, 2 * i + 3], [2 * i, 2 * i + 3, 2 * i + 2]]
    t += [[2 * seg - 2, 2 * seg - 1, 2 * seg]]
    b.add(vs, ns, cs, t)


def tube(b, pts, rad, col, sides=7, sway=(0, 0)):
    pts = [V(*p) for p in pts]
    vs, ns, cs, ts = [], [], [], []
    for i, p in enumerate(pts):
        d = pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]
        d /= np.linalg.norm(d)
        u = np.cross(d, V(.31, .1, .95)); u /= np.linalg.norm(u); w = np.cross(d, u)
        f = i / (len(pts) - 1)
        for k in range(sides):
            a = 2 * np.pi * k / sides
            n = u * np.cos(a) + w * np.sin(a)
            vs.append(p + n * rad[i]); ns.append(n); cs.append(np.append(lin(col) * (.85 + .3 * ((k * 7 + i * 3) % 5) / 5), sway[0] + (sway[1] - sway[0]) * f))
            if i:
                a0, a1, b0, b1 = (i - 1) * sides + k, (i - 1) * sides + (k + 1) % sides, i * sides + k, i * sides + (k + 1) % sides
                ts += [[a0, a1, b1], [a0, b1, b0]]
    b.add(vs, ns, cs, ts)


def leaf(b, p, n, r, s, col, sway, out):
    u = np.cross(n, r.standard_normal(3)); u /= np.linalg.norm(u) + 1e-9; w = np.cross(n, u)
    k = .5 * s
    v = [p - u * s * .6, p + w * k - n * s * .10, p + u * s * .75, p - w * k - n * s * .10]
    nn = [out * .75 + n * .4] * 4
    b.add(v, nn, [np.append(lin(col) * g, sway) for g in (.75, 1, 1.15, 1)], [[0, 1, 2], [0, 2, 3]])


def rand_dir(r):
    d = r.standard_normal(3)
    return d / np.linalg.norm(d)


def tree(seed, leaves, cols, bare=False, snow=False):
    r = np.random.default_rng(seed); b = Buf(); tips = []

    def grow(p, d, L, rad, lvl):
        pts, rr = [p], [rad]
        for i in range(4):
            d = d + rand_dir(r) * .16 + V(0, .05, 0); d /= np.linalg.norm(d)
            p = p + d * L / 4; pts.append(p); rr.append(rad * (1 - .11 * (i + 1)))
        tube(b, pts, rr, "4b3a2b" if not snow else "4a3d36", 8 if lvl == 0 else 5, (0 if lvl == 0 else .05 * lvl, .06 * (lvl + 1)))
        if snow and lvl:
            tube(b, [q + V(0, rad * .75, 0) for q in pts], [x * .72 for x in rr], "e8eff8", 5, (.05 * lvl, .06 * (lvl + 1)))
        if lvl == 3:
            tips.append(p); return
        for k in range((4, 3, 3)[lvl]):
            a = rand_dir(r); a[1] = abs(a[1]) * .5
            grow(pts[-1 - (k % 2)], d * .55 + a * .8, L * (.62 + .15 * r.random()), rr[-1] * .68, lvl + 1)
    grow(V(0, -.05, 0), V(0, 1, 0), .62, .062, 0)
    c0 = np.mean(tips, 0)
    if not bare:
        for i in range(leaves):
            t = tips[r.integers(len(tips))]
            o = rand_dir(r) * .21 * r.random() ** .45
            p = t + o
            out = (p - c0) / (np.linalg.norm(p - c0) + 1e-6)
            leaf(b, p, rand_dir(r), r, .05 + .03 * r.random(), cols[r.integers(len(cols))], .25 + .2 * r.random(), out + V(0, .35, 0))
    return b


def fir(seed):
    r = np.random.default_rng(seed); b = Buf()
    tube(b, [(0, -.05, 0), (.01, .7, 0), (0, 1.5, 0)], [.05, .035, .008], "43342a", 7, (0, .15))
    for i in range(15):
        t = i / 14; y = .20 + 1.24 * t; R = .50 * (1 - t) ** .85 + .045
        n = int(12 - 6 * t)
        for k in range(n):
            a = 2 * np.pi * (k + r.random() * .5) / n + i
            d = V(np.cos(a), 0, np.sin(a)); s = V(-d[2], 0, d[0])
            L = R * (.85 + .3 * r.random())
            for seg in range(6):
                f = (seg + .5) / 6
                p = V(0, y, 0) + d * L * f + V(0, -.42 * L * f ** 1.6, 0)
                w = .16 * L * (1.15 - f) + .025
                for sd in (-1, 1):
                    q = p + (s * sd * .9 + d * .55) * w + V(0, -.25 * w, 0)
                    e = d * L / 11
                    b.add([p - e, p + e, q + e * .4, q - e * .4], [V(0, 1, 0) + d * .5] * 4, [tint("16301f", .1 + .1 * f), tint("1f4129", .1 + .1 * f), tint("35593a", .2), tint("2a4c32", .2)], [[0, 1, 2], [0, 2, 3]])
                if seg > 0 or r.random() < .7:  # snow resting on the bough
                    h = V(0, .022 + .012 * r.random(), 0); m = w * .62
                    e = d * L / 9
                    b.add([p - e, p + s * m, p + e, p - s * m, p + h], [V(0, .7, 0) - d * .6, V(0, .6, 0) + s, V(0, .6, 0) + d, V(0, .6, 0) - s, V(0, 1, 0)], [tint("e9f1fa", .12)] * 5, [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]])
    return b


def lawn(seed, n, root, tip, h, flowers=0, dry=None):
    r = np.random.default_rng(seed); b = Buf()
    for _ in range(n):
        z = 1.14 * (2 * r.random() - 1)
        edge = abs(z) / 1.14
        c = tip if dry is None or r.random() > .22 else dry
        blade(b, (r.random() - .5, -.04, z), r.random() * 6.28, h * (.55 + .75 * r.random()) * (1 + .35 * edge ** 4), .020 + .012 * r.random(), .25 + .6 * r.random(), root, c)
    for _ in range(flowers):
        p = V(r.random() * .8 - .4, 0, -.35 - .7 * r.random() if r.random() < .7 else .85)
        hh = .17 + .14 * r.random()
        tube(b, [p, p + V(.01, hh * .5, 0), p + V(.03, hh, .01)], [.006, .005, .004], "4d7a2c", 4, (0, 1))
        col = ("f4f1e8", "e8c23a", "c8424a", "7a5cc8")[r.integers(4)]
        c = p + V(.03, hh, .01); k = 9
        for i in range(k):
            a = 2 * np.pi * i / k; d = V(np.cos(a), .25, np.sin(a)); s = V(-d[2], 0, d[0]) * .013
            b.add([c + d * .008, c + d * .036 + s, c + d * .046, c + d * .036 - s], [V(0, 1, 0)] * 4, [tint(col, 1)] * 4, [[0, 1, 2], [0, 2, 3]])
        b.add([c + V(np.cos(a) * .012, .010, np.sin(a) * .012) for a in np.linspace(0, 6.28, 7)[:-1]] + [c + V(0, .018, 0)], [V(0, 1, 0)] * 7, [tint("d99a1e", 1)] * 7, [[i, (i + 1) % 6, 6] for i in range(6)])
    return b


def crystal(seed, c0, c1):
    r = np.random.default_rng(seed); b = Buf()
    for i in range(7):
        L = (.75 if i == 0 else .25 + .4 * r.random()); rad = L * (.13 + .04 * r.random())
        d = V(0, 1, 0) + (0 if i == 0 else 1) * V(r.uniform(-.9, .9), 0, r.uniform(-.6, .6)); d /= np.linalg.norm(d)
        u = np.cross(d, V(.3, 0, .9)); u /= np.linalg.norm(u); w = np.cross(d, u); p = V(d[0] * .10, -.05, d[2] * .10)
        ring = lambda y, k: [p + d * y + (u * np.cos(a) + w * np.sin(a)) * rad * k for a in np.linspace(0, 2 * np.pi, 7)[:-1] + i]
        A, B, tip = ring(0, .8), ring(L * .78, 1), p + d * L
        for k in range(6):
            q = [A[k], A[(k + 1) % 6], B[(k + 1) % 6], B[k]]; n = np.cross(q[1] - q[0], q[3] - q[0]); n *= np.sign(n @ (q[0] - p + 1e-6))
            b.add(q, [n] * 4, [mixc(c0, c1, 0, 0)] * 2 + [mixc(c0, c1, .8, 0)] * 2, [[0, 1, 2], [0, 2, 3]])
            q = [B[k], B[(k + 1) % 6], tip]; n = np.cross(q[1] - q[0], q[2] - q[0]); n *= np.sign(n @ d)
            b.add(q, [n] * 3, [mixc(c0, c1, .8, 0)] * 2 + [mixc(c0, c1, 1, 0)], [[0, 1, 2]])
    return b


def lamp():
    b = Buf()
    tube(b, [(0, -.05, 0), (0, .10, 0), (0, .12, 0), (0, .16, 0), (0, .9, 0), (0, 1.42, 0), (0, 1.45, 0), (0, 1.47, 0)], [.10, .095, .06, .04, .028, .024, .06, .03], "17191c", 12)
    for k in range(6):
        a = k * np.pi / 3; c, s = np.cos(a), np.sin(a)
        tube(b, [(c * .055, 1.47, s * .055), (c * .095, 1.70, s * .095)], [.007, .007], "17191c", 4)
    tube(b, [(0, 1.70, 0), (0, 1.715, 0), (0, 1.78, 0), (0, 1.82, 0), (0, 1.87, 0)], [.115, .12, .05, .018, .004], "17191c", 12)
    return b


def lamp_glass():
    b = Buf()
    tube(b, [(0, 1.475, 0), (0, 1.70, 0)], [.052, .090], "fff2cf", 6)
    return b


if __name__ == "__main__":
    ms = [
        tree(3, 2600, ("4f7a24", "6b9630", "3d641d", "86a83c")).out("oak"),
        tree(8, 2200, ("5d8a2a", "7ba338", "4a7420", "a3b04a")).out("birch"),
        fir(2).out("fir"),
        tree(5, 0, (), bare=True, snow=True).out("snowtree"),
        tree(11, 0, (), bare=True).out("charred"),
        lawn(1, 130, "20360f", "7fa63c", .20, 2, "b8b060").out("lawn_a"),
        lawn(2, 140, "1d330e", "8cb045", .17, 0, "a9a855").out("lawn_b"),
        lawn(3, 120, "233a11", "76a038", .23, 5, "bdb468").out("lawn_c"),
        lawn(4, 26, "8fa0ae", "eef5fb", .15).out("frostgrass"),
        lawn(5, 30, "1c1514", "7a5140", .17, 0, "c8592a").out("ashgrass"),
        crystal(1, "2f7fb0", "d8f4ff").out("ice"),
        crystal(4, "6a1206", "ffb040").out("ember"),
        lamp().out("lamp"),
        lamp_glass().out("lamp_glass"),
    ]
    glb(os.path.join(OUT, "foliage.glb"), ms)
    print({m[0]: len(m[4]) for m in ms})
