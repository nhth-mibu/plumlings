"""Renders the city backdrops with Blender's Cycles path tracer (pip install bpy numpy pillow).

  assets/sky/<city>.jpg   3840x1616 matte with the landmark skyline
  assets/sky/<city>.hdr   small panorama of the same sky, used for image-based lighting
Every building is modelled below from primitives; nothing is downloaded.
Usage: python tools/bake/cities.py [city ...] [--fast]
"""
import math
import os
import random
import sys
import tempfile
import bpy
import numpy as np
from mathutils import Matrix, Vector
from PIL import Image, ImageChops, ImageFilter

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "sky")
TMP = os.path.join(tempfile.gettempdir(), "plumlings-cities")
TAU = math.tau


def rgb(h, k=1.0):
    c = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    return tuple(k * (x / 12.92 if x < 0.04045 else ((x + 0.055) / 1.055) ** 2.4) for x in c)


# ---------- geometry collector: one mesh per material ----------
class Geo:
    def __init__(self):
        self.m = {}

    def face(self, mat, pts, uv=None):
        v, f, u = self.m.setdefault(mat, ([], [], []))
        b = len(v)
        v.extend(tuple(p) for p in pts)
        f.append(tuple(range(b, b + len(pts))))
        if uv is None:
            a, c, e = Vector(pts[0]), Vector(pts[1]), Vector(pts[-1])
            t = (c - a)
            t = t.normalized() if t.length > 1e-6 else Vector((1, 0, 0))
            n = t.cross(e - a)
            s = n.cross(t).normalized() if n.length > 1e-9 else Vector((0, 0, 1))
            uv = [((Vector(p) - a).dot(t), (Vector(p) - a).dot(s)) for p in pts]
        u.extend(uv)

    def prism(self, mat, poly, z0, z1, top=None, taper=1.0, uoff=0.0, cap=True):
        """Extrudes a counter-clockwise ground polygon; u runs along the wall in metres."""
        n = len(poly)
        cx, cy = sum(p[0] for p in poly) / n, sum(p[1] for p in poly) / n
        up = [(cx + (x - cx) * taper, cy + (y - cy) * taper) for x, y in poly]
        u = uoff
        for i in range(n):
            a, b, c, d = poly[i], poly[(i + 1) % n], up[(i + 1) % n], up[i]
            w = math.hypot(b[0] - a[0], b[1] - a[1])
            self.face(mat, [(*a, z0), (*b, z0), (*c, z1), (*d, z1)], [(u, 0), (u + w, 0), (u + w, z1 - z0), (u, z1 - z0)])
            u += w
        if cap:
            self.face(top or mat, [(*p, z1) for p in up])

    def box(self, mat, x, y, z, w, d, h, rot=0.0, top=None, taper=1.0, uoff=0.0):
        """Box standing on z, centred on x, y."""
        c, s = math.cos(rot), math.sin(rot)
        p = [(x + c * a - s * b, y + s * a + c * b) for a, b in ((-w / 2, -d / 2), (w / 2, -d / 2), (w / 2, d / 2), (-w / 2, d / 2))]
        self.prism(mat, p, z, z + h, top, taper, uoff)

    def lathe(self, mat, x, y, prof, n=24, sq=0.0, rot=0.0):
        """Revolves (radius, z) pairs. sq > 0 squares the plan off."""
        ring = []
        for i in range(n):
            a = TAU * i / n + rot
            c, s = math.cos(a), math.sin(a)
            k = (1 - sq) + sq / max(abs(c), abs(s))
            ring.append((c * k, s * k))
        for (r0, z0), (r1, z1) in zip(prof[:-1], prof[1:]):
            for i in range(n):
                a, b = ring[i], ring[(i + 1) % n]
                w0 = TAU * max(r0, r1) / n
                q = [(x + a[0] * r0, y + a[1] * r0, z0), (x + b[0] * r0, y + b[1] * r0, z0),
                     (x + b[0] * r1, y + b[1] * r1, z1), (x + a[0] * r1, y + a[1] * r1, z1)]
                uv = [(i * w0, z0), ((i + 1) * w0, z0), ((i + 1) * w0, z1), (i * w0, z1)]
                if r1 < 1e-4:
                    q, uv = q[:3], uv[:3]
                elif r0 < 1e-4:
                    q, uv = [q[0], q[2], q[3]], [uv[0], uv[2], uv[3]]
                self.face(mat, q, uv)

    def beam(self, mat, a, b, r):
        a, b = Vector(a), Vector(b)
        d = b - a
        if d.length < 1e-6:
            return
        q = d.to_track_quat("Z", "Y")
        c = [q @ Vector((r * sx, r * sy, 0)) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        for i in range(4):
            self.face(mat, [a + c[i], a + c[(i + 1) % 4], b + c[(i + 1) % 4], b + c[i]])

    def gable(self, mat, wall, x, y, z, w, d, h, along_x=False, over=0.5):
        if along_x:
            p = lambda a, b, c: (x + b, y + a, z + c)
            w, d = d, w
        else:
            p = lambda a, b, c: (x + a, y + b, z + c)
        o, e = w / 2 + over, d / 2 + over
        self.face(mat, [p(-o, -e, 0), p(-o, e, 0), p(0, e, h), p(0, -e, h)][::1 if along_x else -1])
        self.face(mat, [p(o, -e, 0), p(0, -e, h), p(0, e, h), p(o, e, 0)][::1 if along_x else -1])
        for s in (-1, 1):
            self.face(wall, [p(-w / 2, s * d / 2, 0), p(w / 2, s * d / 2, 0), p(0, s * d / 2, h * 0.95)])

    def eaves(self, mat, x, y, z, w, d, h, over, lift, n=10, ridge=0.35, rot=0.0):
        """East-Asian hipped roof: concave slopes with upturned corners."""
        cr, sr = math.cos(rot), math.sin(rot)

        def pt(side, t, v):
            hw, hd = w / 2 + over, d / 2 + over
            rw, rd = w * ridge / 2, 0.02
            k = v ** 0.62  # concave
            curl = lift * (1 - v) ** 3 * abs(2 * t - 1) ** 3
            X, Y = hw + (rw - hw) * v, hd + (rd - hd) * v
            s = 2 * t - 1
            a, b = [(s * X, -Y), (X, s * Y), (-s * X, Y), (-X, -s * Y)][side]
            zz = z + h * (1 - (1 - v) ** 1.0) * (0.45 + 0.55 * k) + curl
            return (x + cr * a - sr * b, y + sr * a + cr * b, zz)
        for side in range(4):
            for i in range(n):
                for j in range(6):
                    t0, t1, v0, v1 = i / n, (i + 1) / n, j / 6, (j + 1) / 6
                    L = (w if side % 2 == 0 else d) + 2 * over
                    self.face(mat, [pt(side, t0, v0), pt(side, t1, v0), pt(side, t1, v1), pt(side, t0, v1)],
                              [(t0 * L, v0 * h * 2), (t1 * L, v0 * h * 2), (t1 * L, v1 * h * 2), (t0 * L, v1 * h * 2)])
        self.beam(mat, (x - cr * w * ridge / 2, y - sr * w * ridge / 2, z + h), (x + cr * w * ridge / 2, y + sr * w * ridge / 2, z + h), h * 0.05 + 0.12)

    def build(self, mats):
        for name, (v, f, u) in self.m.items():
            me = bpy.data.meshes.new(name)
            me.from_pydata(v, [], f)
            uv = me.uv_layers.new(name="UVMap")
            uv.data.foreach_set("uv", np.array(u, np.float32).ravel())
            me.materials.append(mats[name])
            ob = bpy.data.objects.new(name, me)
            bpy.context.scene.collection.objects.link(ob)


# ---------- facade textures, painted with numpy ----------
def facade(name, wall, bays, floors, win, seed, lit=0.3, trim="ffffff", glass="1c2733", style="", warm=("ffc46b", "ffe2a8", "ffab4a")):
    """One tile of `bays` x `floors` windows. win = (width, height) as a share of a bay. Returns colour, glow and bump images."""
    r = np.random.default_rng(seed)
    cw, ch = 64, 80
    H, W = floors * ch, bays * cw
    n = r.standard_normal((H // 8 + 1, W // 8 + 1))
    n = np.kron(n, np.ones((8, 8)))[:H, :W]
    streak = np.repeat(r.standard_normal((1, W)), H, 0)
    wallc = np.array(rgb(wall)) if isinstance(wall, str) else None
    al = np.zeros((H, W, 3))
    for b in range(bays):
        al[:, b * cw:(b + 1) * cw] = wallc
    al *= (1 + 0.05 * n + 0.04 * streak + 0.03 * r.standard_normal((H, W)))[..., None]
    gl = np.zeros((H, W, 3))
    bp = np.full((H, W), 0.6)
    tr, gs = np.array(rgb(trim)), np.array(rgb(glass))
    ww, wh = int(cw * win[0]), int(ch * win[1])
    for fl in range(floors):
        y0 = fl * ch
        if style in ("haus", "stone"):
            al[y0:y0 + 3] *= 0.62
            bp[y0:y0 + 3] = 0.75
        for b in range(bays):
            x0 = b * cw + (cw - ww) // 2
            ys = y0 + int((ch - wh) * 0.42)
            t = 0 if style == "glass" else 3
            al[ys - t:ys + wh + t + 2, x0 - t:x0 + ww + t] = tr
            bp[ys - t:ys + wh + t + 2, x0 - t:x0 + ww + t] = 0.72
            g = gs * (0.7 + 0.6 * r.random())
            al[ys:ys + wh, x0:x0 + ww] = g
            bp[ys:ys + wh, x0:x0 + ww] = 0.25
            if r.random() < lit:
                c = np.array(rgb(warm[r.integers(len(warm))])) * (0.35 + 0.9 * r.random() ** 2)
                grad = np.linspace(0.65, 1.15, wh)[:, None, None] * (0.8 + 0.4 * r.random((1, ww // 8 + 1, 1)).repeat(8, 1)[:, :ww])
                gl[ys:ys + wh, x0:x0 + ww] = c * grad
                if r.random() < 0.4:  # curtains
                    k = int(ww * (0.15 + 0.2 * r.random()))
                    gl[ys:ys + wh, x0:x0 + k] *= 0.45
                    gl[ys:ys + wh, x0 + ww - k:x0 + ww] *= 0.45
            if style != "glass":
                for q in (0.5,):
                    m = x0 + int(ww * q)
                    al[ys:ys + wh, m - 1:m + 2] = tr
                    gl[ys:ys + wh, m - 1:m + 2] *= 0.05
                for q in (0.36, 0.7):
                    m = ys + int(wh * q)
                    al[m - 1:m + 1, x0:x0 + ww] = tr
                    gl[m - 1:m + 1, x0:x0 + ww] *= 0.05
            if style == "haus":  # iron balconies
                al[ys:ys + int(wh * 0.27), x0 - 4:x0 + ww + 4][:, ::4] = 0.012
                al[ys + int(wh * 0.27) - 2:ys + int(wh * 0.27), x0 - 5:x0 + ww + 5] = 0.012
                gl[ys:ys + int(wh * 0.27), x0:x0 + ww][:, ::4] *= 0.05
    if style == "glass":
        al[:, ::cw] *= 0.4
    out = []
    for i, (a, tag) in enumerate(((al, "c"), (gl, "g"), (np.repeat(bp[..., None], 3, -1), "b"))):
        a = np.clip(a, 0, 1)
        if tag != "b":
            a = np.where(a < 0.0031308, a * 12.92, 1.055 * np.maximum(a, 1e-6) ** (1 / 2.4) - 0.055)
        p = os.path.join(TMP, f"{name}_{tag}.png")
        Image.fromarray((a[::-1] * 255).astype(np.uint8)).save(p)
        im = bpy.data.images.load(p)
        if tag == "b":
            im.colorspace_settings.name = "Non-Color"
        out.append(im)
    return out


class Look:
    """Materials share one haze term so distance reads as real air."""

    def __init__(self, haze, dist, glow=1.0, snow=0.0):
        self.haze, self.dist, self.glow, self.snow = haze, dist, glow, snow
        self.mats = {}

    def _wrap(self, m, shader):
        nt = m.node_tree
        N, L = nt.nodes.new, nt.links.new
        out = nt.nodes.get("Material Output") or N("ShaderNodeOutputMaterial")
        cam = N("ShaderNodeCameraData")
        geo = N("ShaderNodeNewGeometry")
        sep = N("ShaderNodeSeparateXYZ")
        L(geo.outputs["Position"], sep.inputs[0])
        low = N("ShaderNodeMath"); low.operation = "MULTIPLY_ADD"  # thicker near the water
        L(sep.outputs["Z"], low.inputs[0]); low.inputs[1].default_value = -0.0035; low.inputs[2].default_value = 1.15
        cl = N("ShaderNodeClamp"); cl.inputs["Min"].default_value = 0.35; cl.inputs["Max"].default_value = 1.15
        L(low.outputs[0], cl.inputs[0])
        d = N("ShaderNodeMath"); d.operation = "MULTIPLY"
        L(cam.outputs["View Distance"], d.inputs[0]); L(cl.outputs[0], d.inputs[1])
        e = N("ShaderNodeMath"); e.operation = "DIVIDE"; L(d.outputs[0], e.inputs[0]); e.inputs[1].default_value = -self.dist
        x = N("ShaderNodeMath"); x.operation = "EXPONENT"; L(e.outputs[0], x.inputs[0])
        inv = N("ShaderNodeMath"); inv.operation = "SUBTRACT"; inv.inputs[0].default_value = 1.0; L(x.outputs[0], inv.inputs[1])
        lp = N("ShaderNodeLightPath")
        g = N("ShaderNodeMath"); g.operation = "MAXIMUM"; L(lp.outputs["Is Camera Ray"], g.inputs[0]); L(lp.outputs["Is Glossy Ray"], g.inputs[1])
        f = N("ShaderNodeMath"); f.operation = "MULTIPLY"; L(inv.outputs[0], f.inputs[0]); L(g.outputs[0], f.inputs[1])
        em = N("ShaderNodeEmission"); em.inputs[0].default_value = (*self.haze, 1)
        mix = N("ShaderNodeMixShader"); L(f.outputs[0], mix.inputs[0]); L(shader, mix.inputs[1]); L(em.outputs[0], mix.inputs[2])
        L(mix.outputs[0], out.inputs["Surface"])

    def _new(self, name):
        m = bpy.data.materials.new(name)
        m.use_nodes = True
        self.mats[name] = m
        nt = m.node_tree
        return m, nt, nt.nodes["Principled BSDF"]

    def _snow(self, nt, color, b, k=1.0):
        """Whitens upward faces."""
        if self.snow <= 0:
            return color
        N, L = nt.nodes.new, nt.links.new
        geo = N("ShaderNodeNewGeometry"); sep = N("ShaderNodeSeparateXYZ"); L(geo.outputs["Normal"], sep.inputs[0])
        noi = N("ShaderNodeTexNoise"); noi.inputs["Scale"].default_value = 0.35; L(geo.outputs["Position"], noi.inputs["Vector"])
        ad = N("ShaderNodeMath"); ad.operation = "MULTIPLY_ADD"; L(noi.outputs[0], ad.inputs[0]); ad.inputs[1].default_value = 0.7; ad.inputs[2].default_value = -0.35
        s = N("ShaderNodeMath"); s.operation = "ADD"; L(sep.outputs["Z"], s.inputs[0]); L(ad.outputs[0], s.inputs[1])
        r = N("ShaderNodeMapRange"); L(s.outputs[0], r.inputs[0]); r.inputs[1].default_value = 0.35; r.inputs[2].default_value = 0.62; r.inputs[4].default_value = self.snow * k
        mix = N("ShaderNodeMix"); mix.data_type = "RGBA"; L(r.outputs[0], mix.inputs[0]); L(color, mix.inputs[6]); mix.inputs[7].default_value = (0.82, 0.87, 0.95, 1)
        L(mix.outputs[2], b.inputs["Base Color"])
        return mix.outputs[2]

    def plain(self, name, col, rough=0.7, metal=0.0, emit=None, power=0.0, var=0.25, scale=0.5, bump=0.0, tiles=None, snow=1.0):
        m, nt, b = self._new(name)
        N, L = nt.nodes.new, nt.links.new
        b.inputs["Roughness"].default_value = rough
        b.inputs["Metallic"].default_value = metal
        geo = N("ShaderNodeNewGeometry")
        noi = N("ShaderNodeTexNoise"); noi.inputs["Scale"].default_value = scale; noi.inputs["Detail"].default_value = 6
        L(geo.outputs["Position"], noi.inputs["Vector"])
        ramp = N("ShaderNodeValToRGB")
        c = rgb(col)
        ramp.color_ramp.elements[0].color = (*[x * (1 - var) for x in c], 1); ramp.color_ramp.elements[0].position = 0.3
        ramp.color_ramp.elements[1].color = (*[min(1, x * (1 + var)) for x in c], 1); ramp.color_ramp.elements[1].position = 0.7
        L(noi.outputs[0], ramp.inputs[0])
        col_out = ramp.outputs[0]
        if tiles:  # roof tiles: courses across the slope and along it
            uv = N("ShaderNodeUVMap"); w = N("ShaderNodeTexBrick")
            w.inputs["Scale"].default_value = 1.0; w.inputs["Brick Width"].default_value = tiles[0]; w.inputs["Row Height"].default_value = tiles[1]
            w.inputs["Mortar Size"].default_value = tiles[1] * 0.12
            w.inputs["Color1"].default_value = (1, 1, 1, 1); w.inputs["Color2"].default_value = (0.66, 0.66, 0.66, 1); w.inputs["Mortar"].default_value = (0.25, 0.25, 0.25, 1)
            L(uv.outputs[0], w.inputs["Vector"])
            mu = N("ShaderNodeMix"); mu.data_type = "RGBA"; mu.blend_type = "MULTIPLY"; mu.inputs[0].default_value = 1; L(col_out, mu.inputs[6]); L(w.outputs[0], mu.inputs[7])
            col_out = mu.outputs[2]
            bn = N("ShaderNodeBump"); bn.inputs["Distance"].default_value = 0.25; L(w.outputs[0], bn.inputs["Height"]); L(bn.outputs[0], b.inputs["Normal"])
        elif bump:
            bn = N("ShaderNodeBump"); bn.inputs["Distance"].default_value = bump; L(noi.outputs[0], bn.inputs["Height"]); L(bn.outputs[0], b.inputs["Normal"])
        L(col_out, b.inputs["Base Color"])
        self._snow(nt, col_out, b, snow)
        if emit:
            b.inputs["Emission Color"].default_value = (*rgb(emit), 1); b.inputs["Emission Strength"].default_value = power * self.glow
        self._wrap(m, b.outputs[0])
        return name

    def windows(self, name, wall, bays=12, floors=10, win=(0.42, 0.62), bay_m=3.2, floor_m=3.6, seed=1, lit=0.3, rough=0.75, power=5.0, **k):
        im = facade(name, wall, bays, floors, win, seed, lit, **k)
        m, nt, b = self._new(name)
        N, L = nt.nodes.new, nt.links.new
        uv = N("ShaderNodeUVMap"); mp = N("ShaderNodeMapping")
        mp.inputs["Scale"].default_value = (1 / (bays * bay_m), 1 / (floors * floor_m), 1)
        L(uv.outputs[0], mp.inputs[0])
        t = []
        for i in im:
            x = N("ShaderNodeTexImage"); x.image = i; L(mp.outputs[0], x.inputs[0]); t.append(x)
        geo = N("ShaderNodeNewGeometry")
        noi = N("ShaderNodeTexNoise"); noi.inputs["Scale"].default_value = 0.09; noi.inputs["Detail"].default_value = 8; L(geo.outputs["Position"], noi.inputs["Vector"])
        mr = N("ShaderNodeMapRange"); L(noi.outputs[0], mr.inputs[0]); mr.inputs[1].default_value = 0.3; mr.inputs[2].default_value = 0.7; mr.inputs[3].default_value = 0.68; mr.inputs[4].default_value = 1.12
        mu = N("ShaderNodeMix"); mu.data_type = "RGBA"; mu.blend_type = "MULTIPLY"; mu.inputs[0].default_value = 1; L(t[0].outputs[0], mu.inputs[6]); L(mr.outputs[0], mu.inputs[7])
        L(mu.outputs[2], b.inputs["Base Color"])
        self._snow(nt, mu.outputs[2], b)
        L(t[1].outputs[0], b.inputs["Emission Color"]); b.inputs["Emission Strength"].default_value = power * self.glow
        rr = N("ShaderNodeMapRange"); L(t[2].outputs[0], rr.inputs[0]); rr.inputs[1].default_value = 0.25; rr.inputs[2].default_value = 0.6; rr.inputs[3].default_value = 0.06; rr.inputs[4].default_value = rough
        L(rr.outputs[0], b.inputs["Roughness"])
        bn = N("ShaderNodeBump"); bn.inputs["Distance"].default_value = 0.5; bn.inputs["Strength"].default_value = 0.8; L(t[2].outputs[0], bn.inputs["Height"]); L(bn.outputs[0], b.inputs["Normal"])
        self._wrap(m, b.outputs[0])
        return name

    def water(self, name, deep, ripple=0.25):
        m, nt, b = self._new(name)
        N, L = nt.nodes.new, nt.links.new
        b.inputs["Base Color"].default_value = (*rgb(deep), 1)
        b.inputs["Roughness"].default_value = 0.045
        b.inputs["IOR"].default_value = 1.45
        geo = N("ShaderNodeNewGeometry"); mp = N("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (0.16, 0.5, 1); L(geo.outputs["Position"], mp.inputs[0])
        n1 = N("ShaderNodeTexNoise"); n1.inputs["Scale"].default_value = 1.0; n1.inputs["Detail"].default_value = 5; n1.inputs["Roughness"].default_value = 0.55; L(mp.outputs[0], n1.inputs["Vector"])
        bn = N("ShaderNodeBump"); bn.inputs["Distance"].default_value = ripple; L(n1.outputs[0], bn.inputs["Height"]); L(bn.outputs[0], b.inputs["Normal"])
        self._wrap(m, b.outputs[0])
        return name


# ---------- shared set dressing ----------
def hills(g, mat, y, h, seed, w=1400, base=0.0, n=140, rough=1.0):
    r = random.Random(seed)
    ph = [(r.uniform(1, 2.2) * (i + 1), r.uniform(0, TAU), 1 / (i + 1) ** 1.1) for i in range(7)]
    f = lambda t: base + h * max(0.0, 0.5 + 0.38 * sum(a * math.sin(k * t * 3 + p) for k, p, a in ph) * rough)
    for i in range(n):
        for j in range(7):
            t0, t1 = i / n, (i + 1) / n
            z = lambda t, v: f(t) * (math.sin(v * math.pi / 2) ** 1.4) * (1 + 0.10 * math.sin(t * 90 + v * 9) * v)
            p = lambda t, v: ((t - 0.5) * w, y - 160 * (1 - v), z(t, v) - 1)
            v0, v1 = j / 7, (j + 1) / 7
            g.face(mat, [p(t0, v0), p(t1, v0), p(t1, v1), p(t0, v1)])


def tree(g, leaf, trunk, x, y, z, s, r, kind="round"):
    g.beam(trunk, (x, y, z), (x, y, z + s * 0.5), 0.05 * s)
    if kind == "pine":  # Roman umbrella pine
        g.beam(trunk, (x, y, z), (x + 0.05 * s, y, z + s * 1.0), 0.035 * s)
        blob(g, leaf, x, y, z + s * 1.12, s * 0.52, s * 0.20, r)
    elif kind == "fir":
        for i in range(5):
            k = 1 - i / 5.5
            g.lathe(leaf, x, y, [(0.30 * s * k, z + s * (0.12 + 0.17 * i)), (0.0, z + s * (0.42 + 0.17 * i))], 9, rot=i)
    elif kind == "bare":
        for _ in range(16):
            a, e = r.random() * TAU, r.uniform(0.5, 1.2)
            b = Vector((x, y, z + s * r.uniform(0.3, 0.55)))
            c = b + Vector((math.cos(a) * math.cos(e), math.sin(a) * math.cos(e), math.sin(e))) * s * r.uniform(0.25, 0.45)
            g.beam(trunk, b, c, 0.014 * s)
            for _ in range(3):
                g.beam(trunk, c, c + Vector((r.uniform(-1, 1), r.uniform(-1, 1), r.uniform(0.2, 1))) * s * 0.13, 0.007 * s)
    else:
        for _ in range(6):
            blob(g, leaf, x + r.uniform(-.25, .25) * s, y + r.uniform(-.25, .25) * s, z + s * r.uniform(0.6, 1.0), s * r.uniform(0.2, 0.34), s * r.uniform(0.17, 0.27), r)


def blob(g, mat, x, y, z, rx, rz, r, n=11, m=7):
    j = [[1 + r.uniform(-.16, .16) for _ in range(n)] for _ in range(m + 1)]
    p = lambda i, k: (x + math.cos(TAU * i / n) * math.sin(math.pi * k / m) * rx * j[k][i % n], y + math.sin(TAU * i / n) * math.sin(math.pi * k / m) * rx * j[k][i % n], z - math.cos(math.pi * k / m) * rz * j[k][i % n])
    for i in range(n):
        for k in range(m):
            g.face(mat, [p(i, k), p(i + 1, k), p(i + 1, k + 1), p(i, k + 1)])


def quay(g, stone, lamp, x0, x1, y, z=3.0, step=16, iron="iron"):
    g.box(stone, (x0 + x1) / 2, y + 6, -2, x1 - x0, 14, z + 2)
    g.box(stone, (x0 + x1) / 2, y - 0.8, z, x1 - x0, 0.7, 1.1)
    x = x0 + step / 2
    while x < x1:
        g.box(stone, x + step / 2, y - 0.8, z, 0.9, 1.0, 1.4)
        g.beam(iron, (x, y + 0.6, z), (x, y + 0.6, z + 5.2), 0.10)
        g.lathe(lamp, x, y + 0.6, [(0.0, z + 5.0), (0.36, z + 5.5), (0.0, z + 6.2)], 8)
        x += step


def bridge(g, stone, lamp, x0, x1, y, z, arches, w=9):
    n = 14
    L = (x1 - x0) / arches
    for s in (-1, 1):
        for a in range(arches):
            cx = x0 + (a + 0.5) * L
            hw = L * 0.42
            f = lambda t: (z - 2.2) * math.sqrt(max(0, 1 - (2 * t - 1) ** 2)) * 0.95 - 0.5
            for i in range(n):
                t0, t1 = i / n, (i + 1) / n
                g.face(stone, [(cx - hw + 2 * hw * t0, y + s * w / 2, f(t0)), (cx - hw + 2 * hw * t1, y + s * w / 2, f(t1)), (cx - hw + 2 * hw * t1, y + s * w / 2, z), (cx - hw + 2 * hw * t0, y + s * w / 2, z)])
                if s == 1:
                    g.face(stone, [(cx - hw + 2 * hw * t0, y - w / 2, f(t0)), (cx - hw + 2 * hw * t1, y - w / 2, f(t1)), (cx - hw + 2 * hw * t1, y + w / 2, f(t1)), (cx - hw + 2 * hw * t0, y + w / 2, f(t0))])
    for a in range(arches + 1):
        g.box(stone, x0 + a * L, y, -2, L * 0.16, w + 1.6, z + 2)
        g.beam("iron", (x0 + a * L, y - w / 2, z), (x0 + a * L, y - w / 2, z + 5), 0.10)
        g.lathe(lamp, x0 + a * L, y - w / 2, [(0, z + 4.8), (0.4, z + 5.4), (0, z + 6.1)], 8)
    g.box(stone, (x0 + x1) / 2, y, z, x1 - x0, w + 0.6, 1.3)


def rowhouses(g, r, x0, x1, y, walls, roof, chim, hmin, hmax, wmin=8, wmax=14, depth=12, z=3.0, style="gable"):
    x = x0
    while x < x1:
        w = r.uniform(wmin, wmax)
        h = r.uniform(hmin, hmax)
        wl = r.choice(walls)
        yy = y + r.uniform(0, 1.2)
        g.box(wl, x + w / 2, yy + depth / 2, z, w, depth, h, uoff=r.randrange(8) * 3.2)
        g.box(chim, x + w / 2, yy + depth / 2, z + h, w + 0.5, depth + 0.7, 0.45)
        if style == "gable":
            if r.random() < 0.5:
                g.gable(roof, wl, x + w / 2, yy + depth / 2, z + h + .4, w, depth, w * 0.55)
            else:
                g.gable(roof, wl, x + w / 2, yy + depth / 2, z + h + .4, w, depth, depth * 0.42, along_x=True)
                for k in range(int(w // 4)):
                    dx = x + 2.4 + k * 4
                    g.box(wl, dx, yy + 1.8, z + h + .6, 1.6, 2.2, 2.0)
                    g.gable(roof, wl, dx, yy + 1.8, z + h + 2.6, 1.6, 2.4, 0.9, over=.2)
        elif style == "mansard":
            g.box(roof, x + w / 2, yy + depth / 2, z + h + .4, w, depth, 3.6, taper=0.80)
            for k in range(int(w // 3.2)):
                dx = x + 1.8 + k * 3.2
                g.box(wl, dx, yy + 0.9, z + h + .4, 1.5, 1.6, 2.6, uoff=0.85)
                g.gable(roof, wl, dx, yy + .9, z + h + 3.0, 1.5, 1.8, 0.7, over=.15)
        else:
            g.box(chim, x + w / 2, yy + depth / 2, z + h + .4, w * 0.5, depth * 0.5, 2.2)
        for _ in range(r.randint(1, 3)):
            g.box(chim, x + r.uniform(0.15, 0.85) * w, yy + depth * r.uniform(0.3, 0.8), z + h, 1.0, 0.8, r.uniform(3, 6))
        x += w + (0.0 if r.random() < 0.8 else r.uniform(0.5, 3))


def lattice(g, mat, x, y, prof, r, rot=0.0, sub=3, faces=4):
    """Four-sided truss tower: prof = [(z, half-width)], X-braced between levels."""
    def c(i, z, w):
        a = rot + math.pi / 4 + i * math.pi / 2
        return Vector((x + math.cos(a) * w * 1.4142, y + math.sin(a) * w * 1.4142, z))
    for (z0, w0), (z1, w1) in zip(prof[:-1], prof[1:]):
        for i in range(faces):
            a0, b0, a1, b1 = c(i, z0, w0), c(i + 1, z0, w0), c(i, z1, w1), c(i + 1, z1, w1)
            g.beam(mat, a0, a1, r * 1.7)
            g.beam(mat, a1, b1, r)
            for k in range(sub):
                l0, l1 = k / sub, (k + 1) / sub
                p0, p1 = a0.lerp(b0, l0), a0.lerp(b0, l1)
                q0, q1 = a1.lerp(b1, l0), a1.lerp(b1, l1)
                g.beam(mat, p0, q1, r * 0.6)
                g.beam(mat, p1, q0, r * 0.6)


def boat(g, hull, deck, x, y, s, r, masts=0):
    n = 12
    pr = lambda t: math.sin(math.pi * min(1, t * 1.15 + 0.02)) ** 0.6
    for i in range(n):
        t0, t1 = i / n, (i + 1) / n
        for sd in (-1, 1):
            a = lambda t, z, k: (x + (t - .5) * s, y + sd * pr(t) * s * 0.13 * k, z + 0.08 * s * (2 * t - 1) ** 2 * (z > 0))
            g.face(hull, [a(t0, -0.5, .6), a(t1, -0.5, .6), a(t1, s * 0.09, 1), a(t0, s * 0.09, 1)][::-sd])
        g.face(deck, [(x + (t0 - .5) * s, y - pr(t0) * s * .13, s * .085), (x + (t1 - .5) * s, y - pr(t1) * s * .13, s * .085), (x + (t1 - .5) * s, y + pr(t1) * s * .13, s * .085), (x + (t0 - .5) * s, y + pr(t0) * s * .13, s * .085)])
    g.box(deck, x + s * .18, y, s * .085, s * .22, s * .14, s * .07)
    for m in range(masts):
        mx = x + s * (-0.22 + 0.36 * m)
        hh = s * r.uniform(0.75, 0.95)
        g.beam(deck, (mx, y, 0), (mx, y, hh), 0.12)
        g.beam(deck, (mx - s * .02, y, hh * .45), (mx + s * .22, y, hh * .40), 0.08)
        for tx in (-.46, .46):
            g.beam("iron", (mx, y, hh * .97), (x + s * tx, y, s * .1), 0.03)
        for k in (0.55, 0.8):
            g.beam(deck, (mx, y - s * .13, hh * k), (mx, y + s * .13, hh * k), 0.06)
            g.beam("sail", (mx - s * 0.0, y - s * .12, hh * k - .3), (mx, y + s * .12, hh * k - .3), 0.28)


# ---------- landmarks ----------
def eiffel(g, mat, glow, x, y, z, h):
    s = h / 300
    w = lambda t: s * (62.5 * math.exp(-t * 3.3) * (1 - t) + 2.2 + 3.0 * (1 - t))
    # four splayed legs up to the second floor, then one shaft
    for sx in (-1, 1):
        for sy in (-1, 1):
            pr = []
            for i in range(9):
                t = 0.385 * i / 8
                pr.append((z + t * h, s * (12.5 - 7.0 * i / 8)))
            for (z0, a0), (z1, a1) in zip(pr[:-1], pr[1:]):
                t0, t1 = (z0 - z) / h, (z1 - z) / h
                c0, c1 = max(w(t0) - a0, a0 * .5), max(w(t1) - a1, a1 * .5)
                q = lambda c, a, zz: [Vector((x + sx * c + i * a, y + sy * c + j * a, zz)) for i, j in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
                A, B = q(c0, a0, z0), q(c1, a1, z1)
                for i in range(4):
                    g.beam(mat, A[i], B[i], .95 * s)
                    g.beam(mat, B[i], B[(i + 1) % 4], .55 * s)
                    m0, m1 = A[i].lerp(A[(i + 1) % 4], .5), B[i].lerp(B[(i + 1) % 4], .5)
                    for p, qv in ((A[i], m1), (A[(i + 1) % 4], m1), (m0, B[i]), (m0, B[(i + 1) % 4])):
                        g.beam(mat, p, qv, .36 * s)
    pr = [(z + h * (0.385 + 0.535 * i / 16), w(0.385 + 0.535 * i / 16)) for i in range(17)]
    lattice(g, mat, x, y, pr, .42 * s, sub=2)
    for t, k in ((0.19, 1.05), (0.385, 1.12), (0.92, 1.9)):
        W = w(t) * 2 * k
        g.box(mat, x, y, z + t * h - 1.6 * s, W, W, 4.2 * s)
        g.box(glow, x, y, z + t * h + 2.6 * s, W * .97, W * .97, 1.3 * s)
    # decorative arches between the legs
    R = w(0.0) - 26 * s
    for sd in (-1, 1):
        for ax in (0, 1):
            for i in range(20):
                a0, a1 = math.pi * i / 20, math.pi * (i + 1) / 20
                o = lambda a: sd * w(.035 + math.sin(a) * R * .90 / h) * 1.01
                f = lambda a, r: ((x + math.cos(a) * r, y + o(a), z + h * .035 + math.sin(a) * r * 0.90) if ax == 0 else (x + o(a), y + math.cos(a) * r, z + h * .035 + math.sin(a) * r * .90))
                g.beam(mat, f(a0, R), f(a1, R), .7 * s)
                g.beam(mat, f(a0, R * .92), f(a1, R * .92), .5 * s)
                g.beam(mat, f(a0, R), f(a1, R * .92), .3 * s)
    g.lathe(mat, x, y, [(4.5 * s, z + h * .925), (4.5 * s, z + h * .945), (2 * s, z + h * .965), (.7 * s, z + h * .97), (.35 * s, z + h * 1.06)], 12)


def dome(g, mat, wall, x, y, z, r, drum=0.5, lantern="gold", ribs=0, pointy=1.0):
    g.lathe(wall, x, y, [(r * 1.02, z), (r * 1.02, z + r * drum), (r * 1.08, z + r * drum), (r * 1.08, z + r * drum + .4)], 32)
    z += r * drum + .4
    pf = [(r * math.cos(a), z + r * pointy * math.sin(a)) for a in [math.pi / 2 * i / 12 for i in range(12)]]
    g.lathe(mat, x, y, pf + [(r * .1, z + r * pointy)], 32)
    for i in range(ribs):
        a = TAU * i / ribs
        for (r0, z0), (r1, z1) in zip(pf[:-1], pf[1:]):
            g.beam(mat, (x + math.cos(a) * r0 * 1.01, y + math.sin(a) * r0 * 1.01, z0), (x + math.cos(a) * r1 * 1.01, y + math.sin(a) * r1 * 1.01, z1), r * .02)
    zt = z + r * pointy
    g.lathe(lantern, x, y, [(r * .11, zt - r * .02), (r * .11, zt + r * .2), (r * .14, zt + r * .22), (r * .02, zt + r * .38), (r * .015, zt + r * .6), (0, zt + r * .62)], 12)


def bigben(g, stone, trim, roof, face, x, y, z, h):
    w = h * .125
    g.box(stone, x, y, z, w, w, h * .56)
    for i in (-1, 1):
        for j in (-1, 1):
            g.box(trim, x + i * w * .47, y + j * w * .47, z, w * .14, w * .14, h * .60)
    for k in range(9):
        g.box(trim, x, y, z + h * .06 * k + h * .04, w * 1.04, w * 1.04, h * .006)
    for k in range(-2, 3):
        g.box(trim, x + k * w * .16, y, z, w * .035, w * 1.05, h * .56)
    g.box(trim, x, y, z + h * .56, w * 1.22, w * 1.22, h * .15)
    for a in range(4):
        c, s = math.cos(a * math.pi / 2), math.sin(a * math.pi / 2)
        cx, cy = x + s * w * .615, y - c * w * .615
        n = 40
        pt = lambda r, t, o=0: (cx + c * r * math.cos(t) + s * o, cy + s * r * math.cos(t) - c * o, z + h * .635 + r * math.sin(t))
        g.face(face, [pt(w * .46, TAU * i / n, .05) for i in range(n)])
        for i in range(n):
            g.beam("gold", pt(w * .48, TAU * i / n, .1), pt(w * .48, TAU * (i + 1) / n, .1), w * .022)
        for i in range(12):
            g.beam("iron", pt(w * .36, TAU * i / 12, .12), pt(w * .43, TAU * i / 12, .12), w * .012)
        g.beam("iron", pt(0, 0, .16), pt(w * .27, 0.9, .16), w * .018)
        g.beam("iron", pt(0, 0, .16), pt(w * .40, 2.2, .16), w * .013)
    g.box(stone, x, y, z + h * .71, w * 1.05, w * 1.05, h * .055)
    g.box(roof, x, y, z + h * .765, w * 1.18, w * 1.18, h * .075, taper=.55)
    g.box("gold", x, y, z + h * .84, w * .60, w * .60, h * .035)
    g.box(roof, x, y, z + h * .875, w * .66, w * .66, h * .105, taper=.03)
    g.beam("gold", (x, y, z + h * .97), (x, y, z + h * 1.02), w * .02)
    for i in (-1, 1):
        for j in (-1, 1):
            g.box(roof, x + i * w * .56, y + j * w * .56, z + h * .71, w * .13, w * .13, h * .07, taper=.05)


def gothic(g, stone, trim, roof, x0, x1, y, z, h, d=22, step=7):
    g.box(stone, (x0 + x1) / 2, y + d / 2, z, x1 - x0, d, h)
    g.gable(roof, stone, (x0 + x1) / 2, y + d / 2, z + h, x1 - x0, d * .8, h * .35, along_x=True, over=0)
    n = int((x1 - x0) / step)
    for i in range(n + 1):
        x = x0 + (x1 - x0) * i / n
        g.box(trim, x, y - .4, z, 1.1, 1.4, h * 1.10)
        g.box(trim, x, y - .4, z + h * 1.10, 1.0, 1.2, h * .22, taper=.04)
        g.box(trim, x + step / 2, y - .1, z + h, .6, .6, h * .12, taper=.1)
    g.box(trim, (x0 + x1) / 2, y - .2, z + h * .96, x1 - x0, 1, h * .05)


def colosseum(g, stone, dark, glow, x, y, z, R, h, tiers=4):
    """Elliptical arcade; the outer ring is broken away on one side."""
    n = 64
    ey = .82
    for t in range(tiers):
        th = h / tiers
        z0 = z + t * th
        for i in range(n):
            a = TAU * i / n
            full = -3.6 < a - TAU < -0.75 or a > TAU - .75 + 9 or (math.pi * .72 < a < math.pi * 1.80)
            r = R if full else R * .87
            if not full and t >= 2:
                continue
            m = 8
            aw = TAU / n
            p = lambda q, zz, rr: (x + math.cos(a + q * aw) * rr, y + math.sin(a + q * aw) * rr * ey, zz)
            # piers
            g.face(stone, [p(0, z0, r), p(.2, z0, r), p(.2, z0 + th, r), p(0, z0 + th, r)])
            g.face(stone, [p(.8, z0, r), p(1, z0, r), p(1, z0 + th, r), p(.8, z0 + th, r)])
            g.beam(stone, p(0, z0, r * 1.006), p(0, z0 + th * .9, r * 1.006), R * .008)
            if t == 3:
                g.face(stone, [p(.2, z0, r), p(.8, z0, r), p(.8, z0 + th * .35, r), p(.2, z0 + th * .35, r)])
                g.face(stone, [p(.2, z0 + th * .7, r), p(.8, z0 + th * .7, r), p(.8, z0 + th, r), p(.2, z0 + th, r)])
                g.face(stone, [p(.2, z0 + th * .35, r), p(.35, z0 + th * .35, r), p(.35, z0 + th * .7, r), p(.2, z0 + th * .7, r)])
                g.face(stone, [p(.65, z0 + th * .35, r), p(.8, z0 + th * .35, r), p(.8, z0 + th * .7, r), p(.65, z0 + th * .7, r)])
            else:
                for k in range(m):
                    u0, u1 = k / m, (k + 1) / m
                    f = lambda u: z0 + th * (.50 + .24 * math.sqrt(max(0, 1 - (2 * u - 1) ** 2)))
                    g.face(stone, [p(.2 + .6 * u0, f(u0), r), p(.2 + .6 * u1, f(u1), r), p(.2 + .6 * u1, z0 + th, r), p(.2 + .6 * u0, z0 + th, r)])
                    g.face(stone, [p(.2 + .6 * u0, f(u0), r * .90), p(.2 + .6 * u1, f(u1), r * .90), p(.2 + .6 * u1, f(u1), r), p(.2 + .6 * u0, f(u0), r)])
            for q in (.2, .8):
                g.face(stone, [p(q, z0, r), p(q, z0, r * .90), p(q, z0 + th * .55, r * .90), p(q, z0 + th * .55, r)])
            g.face(glow if t < 2 and i % 2 == 0 else dark, [p(.0, z0, r * .89), p(1, z0, r * .89), p(1, z0 + th, r * .89), p(0, z0 + th, r * .89)])
            g.beam(stone, p(0, z0 + th * .95, r * 1.012), p(1, z0 + th * .95, r * 1.012), R * .010)


def pagoda(g, wall, wood, roof, x, y, z, w, tiers, th, shrink=.88, lift=.9, spire=True, over=.32, glow=None):
    for i in range(tiers):
        W = w * shrink ** i
        zz = z + i * th
        g.box(wood, x, y, zz, W * 1.12, W * 1.12, th * .07)
        g.box(wall, x, y, zz, W * .80, W * .80, th * .72)
        if glow:
            g.box(glow, x, y, zz + th * .15, W * .815, W * .42, th * .34)
            g.box(glow, x, y, zz + th * .15, W * .42, W * .815, th * .34)
        for k in range(5):
            o = (k / 4 - .5) * W * .82
            for a, b in ((o, -W * .42), (o, W * .42), (-W * .42, o), (W * .42, o)):
                g.beam(wood, (x + a, y + b, zz), (x + a, y + b, zz + th * .72), W * .014)
        for s in (-1, 1):
            g.box(wood, x, y + s * W * .52, zz + th * .20, W * 1.06, W * .012, W * .02)
            g.box(wood, x + s * W * .52, y, zz + th * .20, W * .012, W * 1.06, W * .02)
        g.box(wood, x, y, zz + th * .60, W * 1.05, W * 1.05, th * .08)
        g.eaves(roof, x, y, zz + th * .68, W * .8, W * .8, th * (.42 if i < tiers - 1 else .75), W * over, W * .10 * lift, ridge=.55 if i < tiers - 1 else .05)
    zt = z + tiers * th + th * .3
    if spire:
        g.beam("gold", (x, y, zt - th * .3), (x, y, zt + th * 1.7), w * .012)
        for k in range(8):
            g.lathe("gold", x, y, [(w * .06 * (1 - k * .06), zt + th * (.2 + .15 * k)), (w * .06 * (1 - k * .06), zt + th * (.24 + .15 * k))], 12)


def palace(g, wall, wood, roof, x, y, z, w, d, h, tiers=2, glow=None, base="stone"):
    g.box(base, x, y, z, w * 1.25, d * 1.4, h * .22)
    z += h * .22
    for t in range(tiers):
        k = 1 - .22 * t
        W, D, H = w * k, d * k, h * (.52 if t == 0 else .30)
        g.box(wall, x, y, z, W * .9, D * .84, H)
        n = max(5, int(W / 4.5))
        for i in range(n + 1):
            for s in (-1, 1):
                g.beam(wood, (x + (i / n - .5) * W * .96, y + s * D * .46, z), (x + (i / n - .5) * W * .96, y + s * D * .46, z + H), W * .0085)
            if glow and i < n:
                g.box(glow, x + ((i + .5) / n - .5) * W * .96, y - D * .425, z + H * .12, W / n * .62, .1, H * .55)
        g.box("dancheong", x, y, z + H * .84, W * .98, D * .96, H * .16)
        g.eaves(roof, x, y, z + H, W * .9, D * .9, h * (.26 if t < tiers - 1 else .46), W * .09, h * .13, n=16, ridge=.98 if t < tiers - 1 else .78)
        z += H + h * .17


def minaret(g, stone, lead, x, y, z, h, r):
    g.box(stone, x, y, z, r * 3, r * 3, h * .16)
    g.lathe(stone, x, y, [(r, z + h * .16), (r * .88, z + h * .80)], 16)
    for t in (.42, .60, .76):
        g.lathe(stone, x, y, [(r * .95, z + h * (t - .025)), (r * 1.7, z + h * t), (r * 1.7, z + h * (t + .018)), (r * .9, z + h * (t + .018))], 16)
        g.lathe("lamp", x, y, [(r * 1.72, z + h * (t + .019)), (r * 1.72, z + h * (t + .023))], 16)
    g.lathe(lead, x, y, [(r * 1.08, z + h * .80), (r * .9, z + h * .83), (0, z + h * .985)], 16)
    g.beam("gold", (x, y, z + h * .97), (x, y, z + h * 1.03), r * .10)


def mosque(g, wall, stone, lead, x, y, z, s):
    g.box(wall, x, y, z, s * 1.9, s * 1.7, s * .55)
    g.box(stone, x, y - s * .95, z, s * 2.3, s * .5, s * .30)
    for i in range(9):
        dome(g, lead, stone, x + (i - 4) * s * .25, y - s * .95, z + s * .30, s * .105, .1)
    for (dx, dy, r, zz) in ((0, 0, .60, .80), (-.62, 0, .40, .55), (.62, 0, .40, .55), (0, -.62, .42, .56), (0, .62, .42, .56), (-.72, -.66, .19, .56), (.72, -.66, .19, .56)):
        dome(g, lead, wall, x + dx * s, y + dy * s, z + zz * s, r * s, .22, ribs=16)
    g.box(wall, x, y, z + s * .5, s * 1.18, s * 1.18, s * .32)
    for i in (-1, 1):
        for j in (-1, 1):
            g.lathe(stone, x + i * s * .60, y + j * s * .60, [(s * .085, z + s * .5), (s * .085, z + s * 1.02), (s * .10, z + s * 1.03), (0, z + s * 1.2)], 10)
            minaret(g, stone, lead, x + i * s * 1.12, y + j * s * 1.0, z, s * (2.35 if j < 0 else 2.2), s * .062)


def pearl(g, mat, ball, glow, x, y, z, h):
    r = h * .018
    for i in range(3):
        a = TAU * i / 3 + .5
        dx, dy = math.cos(a), math.sin(a)
        g.lathe(mat, x + dx * h * .042, y + dy * h * .042, [(r, z), (r, z + h * .60)], 14)
        g.beam(mat, (x + dx * h * .15, y + dy * h * .15, z), (x + dx * h * .035, y + dy * h * .035, z + h * .20), r * .85)
    for zz, R in ((.19, .072), (.62, .056), (.755, .022)):
        pf = [(math.sin(math.pi * i / 16) * R * h, z + zz * h - math.cos(math.pi * i / 16) * R * h) for i in range(17)]
        g.lathe(ball, x, y, pf, 32)
        for k in (-.35, 0, .35):
            rr = math.sqrt(1 - k * k) * R * h * 1.01
            g.lathe(glow, x, y, [(rr, z + (zz + k * R - .0025) * h), (rr, z + (zz + k * R + .0025) * h)], 32)
    for k in range(5):
        g.lathe(ball, x, y, [(math.sin(math.pi * i / 8) * .017 * h, z + (.31 + .053 * k) * h - math.cos(math.pi * i / 8) * .017 * h) for i in range(9)], 16)
    g.lathe(mat, x, y, [(h * .014, z + h * .66), (h * .012, z + h * .76), (h * .006, z + h * .80), (h * .004, z + h * .92), (0, z + h * 1.0)], 12)


def twist_tower(g, mat, x, y, z, h, r, turn=2.0, n=60):
    f = lambda a: 1 - .16 * math.cos(3 * a)
    ring = lambda t: [(x + math.cos(TAU * i / 24 + t * turn) * r * (1 - .45 * t) * f(TAU * i / 24), y + math.sin(TAU * i / 24 + t * turn) * r * (1 - .45 * t) * f(TAU * i / 24), z + h * t * (1 - .0) + (h * .05 * (i / 24) if t > .99 else 0)) for i in range(24)]
    for k in range(n):
        A, B = ring(k / n), ring((k + 1) / n)
        for i in range(24):
            j = (i + 1) % 24
            g.face(mat, [A[i], A[j], B[j], B[i]], [(i * 2.2, k * h / n), (i * 2.2 + 2.2, k * h / n), (i * 2.2 + 2.2, (k + 1) * h / n), (i * 2.2, (k + 1) * h / n)])


def spiral_spire(g, stone, roof, x, y, z, h):
    """Our Saviour's: square brick tower and a dark spire with a gilt stair winding outside."""
    w = h * .16
    g.box(stone, x, y, z, w, w, h * .50)
    for k in (.18, .34, .50):
        g.box("stone", x, y, z + h * k, w * 1.12, w * 1.12, h * .012)
    for a in range(4):
        c, s = math.cos(a * math.pi / 2), math.sin(a * math.pi / 2)
        g.box("dark", x + s * w * .5, y - c * w * .5, z + h * .36, w * (.26 if c else .05), w * (.05 if c else .26), h * .10)
        g.lathe("gold", x + s * w * .53, y - c * w * .53, [(0, z + h * .535), (w * .12, z + h * .535), (w * .12, z + h * .54)], 4)
    g.lathe(roof, x, y, [(w * .56, z + h * .512), (w * .52, z + h * .60), (w * .40, z + h * .61), (w * .38, z + h * .66)], 8, rot=math.pi / 8)
    pf = lambda t: w * .40 * (1 - t) ** .85 + .15
    g.lathe(roof, x, y, [(pf(t / 14), z + h * (.66 + .29 * t / 14)) for t in range(15)], 16)
    N = 150
    for i in range(N):
        t0, t1 = i / N, (i + 1) / N
        a0, a1 = -t0 * TAU * 4, -t1 * TAU * 4
        for r, zz, th in ((1.45, 0, .16), (1.5, 1.5, .11)):
            p = lambda t, a: (x + math.cos(a) * pf(t) * r, y + math.sin(a) * pf(t) * r, z + h * (.665 + .27 * t) + zz * h / 100)
            g.beam("gold", p(t0, a0), p(t1, a1), th * h / 90)
        if i % 3 == 0:
            q = lambda r, zz: (x + math.cos(a0) * pf(t0) * r, y + math.sin(a0) * pf(t0) * r, z + h * (.665 + .27 * t0) + zz * h / 100)
            g.beam("gold", q(1.45, 0), q(1.5, 1.5), .05 * h / 90)
            g.beam(roof, q(.95, 0), q(1.45, 0), .16 * h / 90)
    g.lathe("gold", x, y, [(0, z + h * .945), (w * .13, z + h * .965), (0, z + h * .985)], 14)
    g.beam("gold", (x, y, z + h * .97), (x, y, z + h * 1.04), w * .035)


def tokyo_tower(g, red, white, glow, x, y, z, h):
    w = lambda t: h * (.150 * math.exp(-t * 3.6) + .013 * (1 - t))
    lv = [i / 26 * .80 for i in range(27)]
    for i in range(26):
        m = red if (i // 3) % 2 == 0 or i < 7 else white
        lattice(g, m, x, y, [(z + lv[i] * h, w(lv[i])), (z + lv[i + 1] * h, w(lv[i + 1]))], h * (.0021 if i < 12 else .0015), rot=.35, sub=3 if i < 8 else 1)
    for t, k, hh in ((.40, 3.4, .045), (.70, 3.6, .018)):
        g.box(white, x, y, z + h * t, w(t) * k, w(t) * k, h * hh, rot=.35)
        g.box(glow, x, y, z + h * (t + hh * .3), w(t) * k * 1.01, w(t) * k * 1.01, h * hh * .3, rot=.35)
    g.lathe(white, x, y, [(h * .006, z + .8 * h), (h * .005, z + .9 * h)], 10)
    g.lathe(red, x, y, [(h * .005, z + .9 * h), (h * .001, z + 1.0 * h)], 10)


def fuji(g, mat, x, y, h, R):
    n, m = 90, 40
    r = random.Random(4)
    ph = [r.uniform(0, TAU) for _ in range(6)]

    def p(i, k):
        a, t = TAU * i / n, k / m
        rr = R * (1 - t) + R * .055
        z = h * (t ** 1.75) * .92 + h * .08 * t
        rid = sum(math.sin(a * f + ph[j]) / (j + 1) for j, f in enumerate((9, 17, 29, 41, 57)))
        z += h * .017 * rid * math.sin(math.pi * min(1, t * 1.05)) + (h * .010 * math.sin(a * 5) if k == m else 0)
        return (x + math.cos(a) * rr, y + math.sin(a) * rr, z)
    for i in range(n):
        for k in range(m):
            g.face(mat, [p(i, k), p(i + 1, k), p(i + 1, k + 1), p(i, k + 1)])


def skyline(g, r, mats, n, x0, x1, y0, y1, hmin, hmax, avoid=()):
    for _ in range(n):
        x, y = r.uniform(x0, x1), r.uniform(y0, y1)
        if any(abs(x - a) < b for a, b in avoid):
            continue
        w, d = r.uniform(12, 26), r.uniform(12, 24)
        h = hmin + (hmax - hmin) * r.random() ** 2.2
        m = r.choice(mats)
        rot = r.uniform(-.3, .3)
        u = r.randrange(12) * 3.2
        g.box(m, x, y, 0, w, d, h * .8, rot, top="flat", uoff=u)
        g.box(m, x, y, h * .8, w * .78, d * .78, h * .2, rot, top="flat", uoff=u)
        g.box("flat", x + w * .1, y, h, w * .3, d * .3, 3.0, rot)
        if h > hmax * .55:
            g.beam("iron", (x, y, h), (x, y, h * 1.12), .22)
            g.lathe("beacon", x, y, [(0, h * 1.12), (.5, h * 1.12 + .5), (0, h * 1.12 + 1)], 6)


def lanterns(g, mat, a, b, sag, n, s):
    a, b = Vector(a), Vector(b)
    prev = a
    for i in range(1, n + 1):
        t = i / n
        p = a.lerp(b, t) - Vector((0, 0, sag * 4 * t * (1 - t)))
        g.beam("iron", prev, p, .03)
        if i < n:
            g.lathe(mat, p.x, p.y, [(s * .35, p.z - s * 2.1), (s * .9, p.z - s * 1.6), (s, p.z - s * 1.1), (s * .9, p.z - s * .6), (s * .35, p.z - s * .1)], 12)
        prev = p


# ---------- the nine views ----------
CAM_Z = 13.0
SKIES = dict(
    # sun: (azimuth from view direction, elevation), light colours, sky gradient stops (zenith, mid, low, horizon), clouds
    paris=dict(sun=(-52, 13), sunc="ffc98a", sunp=7.4, sky=("2f6fb8", "7fb0dd", "f3cfa2", "ffd9a0"), cloud=("fff0da", "9c8fa8"), cover=.50, haze="e8c9a6", dist=2550, glow=.8, exp=.0),
    london=dict(sun=(58, 11), sunc="ffd2a0", sunp=6.1, sky=("3c6a9e", "8fa9c4", "e9cdb0", "f8d8ae"), cloud=("fff1e2", "7d8798"), cover=.62, haze="d6c6b6", dist=1870, glow=1.0, exp=.0),
    rome=dict(sun=(-40, 9), sunc="ffb56b", sunp=8.0, sky=("3a6db0", "8eb0d2", "ffc48a", "ffb56a"), cloud=("ffe2bd", "a8808c"), cover=.42, haze="f0b987", dist=2040, glow=1.0, exp=.0),
    copenhagen=dict(sun=(48, 6), sunc="ffb98e", sunp=4.3, sky=("22406f", "5c7eab", "d3a6a8", "ffc09a"), cloud=("ffd9c9", "5d6786"), cover=.52, haze="b9a4b0", dist=1700, glow=1.6, exp=.15, moon=(-19, 20, 2.1)),
    tokyo=dict(sun=(-62, 4), sunc="ff9f86", sunp=3.7, sky=("172b58", "4a5f98", "c78aa2", "ffb08c"), cloud=("ffc4bd", "4a4d78"), cover=.40, haze="a38aa6", dist=2550, glow=2.0, exp=.25, moon=(21, 19, 2.5)),
    seoul=dict(sun=(70, 5), sunc="ffb2a0", sunp=3.5, sky=("1b3462", "5272a4", "b99db6", "f3b7a4"), cloud=("ffd3cc", "4f5a80"), cover=.48, haze="9d9ab6", dist=2040, glow=1.9, exp=.25, moon=(-15, 21, 2.2)),
    istanbul=dict(sun=(-24, 3.5), sunc="ff7a3a", sunp=5.8, sky=("241a4a", "7a3560", "f2683c", "ffb04a"), cloud=("ff9a62", "3f2148"), cover=.55, haze="c8603e", dist=1785, glow=1.8, exp=.15, moon=(27, 21, 2.3)),
    shanghai=dict(sun=(40, 1.5), sunc="ff6a4a", sunp=2.1, sky=("120f33", "3a2058", "a83a52", "f2734a"), cloud=("d9636a", "20163c"), cover=.50, haze="6f3350", dist=1700, glow=3.0, exp=.5, moon=(-22, 21, 2.8)),
    hanoi=dict(sun=(-46, 2), sunc="ff7e48", sunp=2.7, sky=("171338", "4d2756", "c74f48", "ff9a55"), cloud=("e8785f", "2a1b40"), cover=.46, haze="8d4350", dist=1530, glow=2.6, exp=.45, moon=(17, 21, 3.0)),
)


def common(L, S):
    L.plain("stone", "b8a88e", .8, var=.2, bump=.05)
    L.plain("iron", "1c1e22", .5, .6, snow=0)
    L.plain("gold", "d9a441", .28, 1.0, var=.08, snow=0)
    L.plain("dark", "15130f", .9, snow=0)
    L.plain("flat", "6c6a68", .85)
    L.plain("lamp", "fff0c8", .5, emit="ffc877", power=26, snow=0)
    L.plain("beacon", "ff2a1a", .5, emit="ff2a1a", power=20, snow=0)
    L.plain("trunk", "4a3a2c", .9, snow=.4)
    L.plain("leaf", "50642c", .8, var=.5, scale=.9, bump=.3)
    L.plain("fir", "1f3a2a", .85, var=.4, scale=.9)
    L.plain("hullb", "20344e", .35, snow=0)
    L.plain("hullr", "7c2a20", .4, snow=0)
    L.plain("deck", "8c6038", .6)
    L.plain("sail", "d8ccb4", .8)
    L.plain("land", "5b5a3c", .95, var=.4, scale=.06)


def bank(g, y=212, w=900):
    g.box("land", 0, y + 700, -4, w * 3, 1400, 6.8)


def paris(g, L, r):
    hs = [L.windows(f"h{i}", c, seed=i, style="haus", win=(.36, .66), lit=.22, trim=c, bays=12, floors=6) for i, c in enumerate(("d9c7a4", "e2d3b4", "cdb893", "d6c5a8"))]
    L.plain("zinc", "6d7a86", .45, .3, var=.15, tiles=(1.2, 3.5))
    L.plain("chim", "b98f6a", .85); L.plain("puddle", "7a5535", .45, .55, var=.12)
    L.plain("lime", "d8c9a8", .8, var=.14, bump=.05)
    L.plain("white", "efe6d6", .7, var=.08)
    bank(g)
    quay(g, "lime", "lamp", -400, 400, 205)
    for row, (y, a, b) in enumerate(((232, 13, 18), (262, 16, 21), (300, 17, 23), (350, 18, 26))):
        for x0, x1 in ((-420, -128), (4, 420)) if row < 3 else ((-600, 600),):
            rowhouses(g, r, x0, x1, y, hs, "zinc", "chim", a, b, 14, 24, 15, style="mansard")
    eiffel(g, "puddle", "lamp", -62, 300, 3, 142)
    for x in range(-122, 2, 9):
        tree(g, "leaf", "trunk", x + r.uniform(-2, 2), 226 + r.uniform(-4, 8), 3, r.uniform(8, 12), r)
    for x in range(8, 400, 13):
        tree(g, "leaf", "trunk", x, 222 + r.uniform(-1, 2), 3, r.uniform(7, 10), r)
    hills(g, "land", 760, 60, 3)
    dome(g, "white", "white", 210, 560, 78, 15, .9, "white", pointy=1.5)
    for s in (-1, 1):
        dome(g, "white", "white", 210 + s * 23, 556, 78, 6.5, .9, "white", pointy=1.5)
    g.box("white", 210, 565, 40, 62, 30, 42); g.box("land", 210, 575, 0, 240, 60, 46, taper=.6)
    dome(g, "gold", "lime", 128, 330, 30, 11, 1.1, ribs=12); g.box(hs[1], 128, 335, 3, 40, 30, 28)
    bridge(g, "lime", "lamp", 60, 330, 176, 9, 7)
    boat(g, "hullb", "deck", -118, 168, 26, r); boat(g, "hullr", "deck", 22, 150, 20, r)


def london(g, L, r):
    st = L.windows("goth", "c2a878", bays=16, floors=5, win=(.40, .74), lit=.40, trim="d8c294", style="stone", seed=2, bay_m=2.3, floor_m=6.5)
    L.windows("shaft", "bda272", bays=6, floors=10, win=(.30, .82), lit=.06, trim="cdb585", seed=3, bay_m=2.2, floor_m=6)
    L.plain("trim", "cdb485", .8, var=.15); L.plain("slate", "3d4650", .5, .2, tiles=(.8, 1.2))
    L.plain("face", "f6ecd0", .4, emit="ffe9b8", power=2.2, var=.04)
    br = [L.windows(f"b{i}", c, seed=8 + i, lit=.35, win=(.34, .56), trim="e8e2d4") for i, c in enumerate(("8a4a36", "9b5a40", "b9a78c", "74493a"))]
    gl = [L.windows(f"g{i}", c, bay_m=1.9, floor_m=3.2, seed=20 + i, style="glass", win=(.88, .84), lit=.35, trim="38424c", glass="35506a", bays=16, floors=14, rough=.3) for i, c in enumerate(("56616c", "77808a"))]
    L.plain("chim", "8a5844", .85); L.plain("lead", "7f8e94", .5, .3, tiles=(1.5, 4)); L.plain("port", "d8d0bf", .75)
    bank(g)
    quay(g, "trim", "lamp", -500, 500, 205)
    bigben(g, "shaft", "trim", "slate", "face", -74, 226, 3, 113)
    gothic(g, st, "trim", "slate", -66, 118, 226, 3, 27)
    g.box("shaft", 132, 240, 3, 26, 26, 92)
    for i in (-1, 1):
        for j in (-1, 1):
            g.lathe("trim", 132 + i * 13, 240 + j * 13, [(2.6, 3), (2.6, 101), (3.2, 102), (0, 114)], 8)
    g.box("trim", 132, 240, 94, 27, 27, 3); g.box("slate", 132, 240, 97, 22, 22, 9, taper=.2)
    g.lathe("trim", 24, 242, [(9, 28), (9, 48), (7, 50), (6, 62), (1.2, 86), (0, 92)], 8)
    rowhouses(g, r, -460, -96, 236, br, "slate", "chim", 14, 24, 12, 22, 16)
    rowhouses(g, r, 170, 460, 236, br, "slate", "chim", 14, 24, 12, 22, 16)
    skyline(g, r, gl + br[2:3], 60, -520, 620, 380, 640, 26, 92, avoid=((-190, 40),))
    dome(g, "lead", "port", -200, 330, 48, 21, .85, ribs=24); g.box("port", -200, 335, 3, 74, 44, 32); g.lathe("port", -200, 330, [(23, 34), (23, 49)], 24)
    for s in (-1, 1):
        g.lathe("port", -200 + s * 32, 314, [(5, 3), (5, 52), (6, 53), (4, 58), (0, 72)], 10)
    g.box(gl[0], 330, 520, 0, 46, 46, 215, taper=.04)
    # the great wheel
    cx, cy, cz, R = 262, 214, 66, 58
    for k in range(64):
        a0, a1 = TAU * k / 64, TAU * (k + 1) / 64
        for dy in (-1.4, 1.4):
            g.beam("port", (cx + math.cos(a0) * R, cy + dy, cz + math.sin(a0) * R), (cx + math.cos(a1) * R, cy + dy, cz + math.sin(a1) * R), .32)
        if k % 2 == 0:
            g.beam("port", (cx, cy, cz), (cx + math.cos(a0) * R, cy, cz + math.sin(a0) * R), .07)
            blob(g, "face", cx + math.cos(a0) * (R + 2.8), cy, cz + math.sin(a0) * (R + 2.8), 2.0, 1.4, r, 8, 5)
    for s in (-1, 1):
        g.beam("port", (cx + s * 24, cy + 12, 2), (cx, cy, cz), .9)
    bridge(g, "trim", "lamp", -420, -92, 190, 9, 8)
    for x in range(-60, 480, 15):
        tree(g, "leaf", "trunk", x, 215, 3, r.uniform(6, 9), r)
    boat(g, "hullr", "deck", 60, 160, 28, r); boat(g, "hullb", "deck", 190, 178, 22, r)


def rome(g, L, r):
    oc = [L.windows(f"o{i}", c, seed=40 + i, lit=.22, win=(.32, .52), trim="e6d3b0", bays=10, floors=6) for i, c in enumerate(("d99a5c", "c97f4a", "e3b77e", "c4674a", "e0c49a"))]
    L.plain("tile", "b0603a", .8, tiles=(.7, 1.0)); L.plain("trav", "d3b88f", .85, var=.28, scale=.25, bump=.15)
    L.plain("glowin", "5a3418", .8, emit="ff9b45", power=1.6); L.plain("leadb", "8fa3a8", .5, .2); L.plain("cream", "e2d0ac", .75)
    L.plain("pineleaf", "3f5526", .85, var=.5, scale=.9, bump=.4)
    bank(g)
    quay(g, "trav", "lamp", -500, 500, 205)
    colosseum(g, "trav", "dark", "glowin", -78, 290, 3, 74, 62)
    rowhouses(g, r, 44, 420, 236, oc, "tile", "cream", 12, 20, 10, 20, 14)
    rowhouses(g, r, 20, 460, 268, oc, "tile", "cream", 16, 27, 12, 22, 14)
    rowhouses(g, r, -520, -170, 250, oc, "tile", "cream", 12, 22, 10, 20, 14)
    rowhouses(g, r, -520, 520, 400, oc, "tile", "cream", 16, 34, 14, 24, 14)
    dome(g, "leadb", "cream", 168, 380, 62, 31, .75, "cream", ribs=16, pointy=1.18); g.box("cream", 168, 380, 3, 110, 60, 46); g.lathe("cream", 168, 380, [(36, 48), (36, 62)], 32)
    for s in (-1, 1):
        dome(g, "leadb", "cream", 168 + s * 38, 362, 48, 9, .8, "cream", ribs=8)
    g.lathe("trav", 312, 246, [(30, 3), (30, 24), (31, 25), (31, 27)], 32); g.lathe("trav", 312, 246, [(17, 27), (17, 42), (18, 43), (18, 45), (0, 45)], 24)
    for x in list((-196, -168, -6, 14)) + list(range(60, 440, 46)):
        tree(g, "pineleaf", "trunk", x + r.uniform(-4, 4), 222 + r.uniform(-3, 6), 3, r.uniform(15, 21), r, "pine")
    for x in (28, 36, 44, 350, 358, 366):
        g.lathe("pineleaf", x, 232, [(.6, 3), (2.4, 8), (2.0, 20), (0, 30)], 10)
    bridge(g, "trav", "lamp", 90, 300, 178, 10, 5)
    hills(g, "land", 820, 46, 9)
    boat(g, "hullb", "deck", -40, 165, 18, r)


def copenhagen(g, L, r):
    ny = [L.windows(f"n{i}", c, seed=60 + i, lit=.50, win=(.40, .56), trim="f2efe8", bays=9, floors=6, bay_m=2.7, floor_m=3.2) for i, c in enumerate(("c2452e", "e0a02c", "3a6f94", "e8d9b8", "a8362c", "d97b34", "5f8a78", "c9b48c"))]
    L.plain("tile", "a04a30", .8, tiles=(.7, 1.0)); L.plain("brick", "8f4a34", .85, tiles=(1.2, .5)); L.plain("copper", "5fa08a", .55, .2, var=.2); L.plain("chim", "a5614a", .85); L.plain("slate", "2b3138", .5)
    bank(g)
    quay(g, "stone", "lamp", -500, 500, 205, step=18)
    rowhouses(g, r, -480, 500, 224, ny, "tile", "chim", 13, 22, 8.5, 13, 13)
    rowhouses(g, r, -520, 520, 262, ny, "tile", "chim", 20, 30, 10, 18, 14)
    spiral_spire(g, "brick", "slate", -70, 300, 3, 128)
    # Rosenborg-like castle with copper spires
    for x, h, w in ((92, 66, 13), (124, 92, 16), (156, 66, 13)):
        g.box("brick", x, 300, 3, w, w, h * .62); g.box("stone", x, 300, 3 + h * .62, w * 1.1, w * 1.1, 1.5)
        g.lathe("copper", x, 300, [(w * .62, h * .64 + 3), (w * .5, h * .72), (w * .24, h * .78), (w * .26, h * .86), (w * .1, h * .92), (0, h * 1.22)], 8, rot=math.pi / 8)
    g.box("brick", 124, 306, 3, 72, 16, 38); g.gable("copper", "brick", 124, 306, 41, 72, 16, 11, along_x=True)
    dome(g, "copper", "stone", 250, 360, 44, 24, .8, ribs=16); g.box("stone", 250, 365, 3, 60, 50, 36); g.lathe("stone", 250, 360, [(26, 38), (26, 45)], 28)
    g.lathe("stone", -205, 300, [(11, 3), (11, 52), (12, 53), (12, 55), (0, 55)], 24)
    hu = ["hullb", "hullr"]
    for i, x in enumerate((-250, -196, -140, -30, 26, 88, 176, 236, 300)):
        boat(g, hu[i % 2], "deck", x + r.uniform(-6, 6), 196 + r.uniform(-3, 2), r.uniform(30, 40), r, 2)
    for x in range(-480, 480, 27):
        tree(g, "leaf", "trunk", x, 216, 3, r.uniform(8, 11), r, "bare")


def tokyo(g, L, r):
    tw = [L.windows(f"t{i}", c, bay_m=1.9, floor_m=3.2, seed=80 + i, style=s, win=w, lit=.30, power=2.6, trim=t, glass="26384c", bays=16, floors=16, rough=.4, warm=("ffd9a0", "ffe9c8", "cfe4ff")) for i, (c, s, w, t) in enumerate((("8b8f98", "glass", (.86, .7), "4a525c"), ("c2bdb4", "", (.6, .5), "a8a49c"), ("5d6672", "glass", (.9, .8), "39424c"), ("a89c90", "", (.7, .45), "8c8278")))]
    L.plain("red", "d8401f", .5, .2, var=.08, snow=.3); L.plain("whitep", "efe9e0", .5, var=.05, snow=.3); L.plain("cinnabar", "a8321f", .65); L.plain("plaster", "efe3cc", .8)
    L.plain("kawara", "3b4450", .5, .1, tiles=(.5, 1.0)); L.plain("shoji", "ffe3b0", .6, emit="ffbf70", power=1.5)
    m, nt, b = L._new("fuji")
    N, K = nt.nodes.new, nt.links.new
    geo = N("ShaderNodeNewGeometry"); sp = N("ShaderNodeSeparateXYZ"); K(geo.outputs["Position"], sp.inputs[0]); no = N("ShaderNodeTexNoise"); no.inputs["Scale"].default_value = .02; no.inputs["Detail"].default_value = 8; K(geo.outputs["Position"], no.inputs["Vector"])
    a = N("ShaderNodeMath"); a.operation = "MULTIPLY_ADD"; K(no.outputs[0], a.inputs[0]); a.inputs[1].default_value = 260; K(sp.outputs["Z"], a.inputs[2])
    rr = N("ShaderNodeMapRange"); K(a.outputs[0], rr.inputs[0]); rr.inputs[1].default_value = 285; rr.inputs[2].default_value = 330
    mx = N("ShaderNodeMix"); mx.data_type = "RGBA"; K(rr.outputs[0], mx.inputs[0]); mx.inputs[6].default_value = (*rgb("47506a"), 1); mx.inputs[7].default_value = (.86, .89, .97, 1); K(mx.outputs[2], b.inputs["Base Color"]); b.inputs["Roughness"].default_value = .8
    L._wrap(m, b.outputs[0])
    bank(g)
    fuji(g, "fuji", 60, 1750, 520, 1150)
    hills(g, "land", 900, 34, 12)
    quay(g, "stone", "lamp", -500, 500, 205)
    tokyo_tower(g, "red", "whitep", "shoji", 118, 330, 3, 172)
    pagoda(g, "plaster", "cinnabar", "kawara", -98, 246, 3, 25, 5, 15.5, glow="shoji")
    palace(g, "plaster", "cinnabar", "kawara", -188, 250, 3, 60, 30, 26, 2, glow="shoji")
    g.beam("cinnabar", (-52, 216, 3), (-52, 216, 25), .9); g.beam("cinnabar", (-26, 216, 3), (-26, 216, 25), .9)
    g.box("cinnabar", -39, 216, 19, 31, 1.4, 1.6); g.box("cinnabar", -39, 216, 24, 37, 2.0, 1.4); g.box("kawara", -39, 216, 25.4, 40, 2.6, 1.0)
    skyline(g, r, tw, 26, 20, 520, 250, 320, 22, 60, avoid=((118, 36),))
    skyline(g, r, tw, 70, -560, 620, 400, 640, 30, 110, avoid=((60, 60), (-98, 26)))
    L.plain("dancheong", "7c2a1c", .7)
    for x in range(-290, 20, 14):
        tree(g, "fir", "trunk", x, 226 + r.uniform(-4, 6), 3, r.uniform(9, 15), r, "fir" if r.random() < .5 else "bare")
    for x in range(30, 460, 17):
        tree(g, "leaf", "trunk", x, 218, 3, r.uniform(7, 10), r, "bare")
    boat(g, "hullr", "deck", 40, 168, 24, r); lanterns(g, "lampred", (-300, 212, 14), (-120, 212, 14), 3, 22, .9)
    L.plain("lampred", "ff6a3a", .5, emit="ff5a28", power=9, snow=0)


def seoul(g, L, r):
    tw = [L.windows(f"t{i}", c, bay_m=1.9, floor_m=3.2, seed=100 + i, style=s, win=w, lit=.28, power=2.6, trim=t, glass="26384c", bays=16, floors=16, rough=.4, warm=("ffd9a0", "ffe9c8", "d6e6ff")) for i, (c, s, w, t) in enumerate((("8b8f98", "glass", (.86, .7), "4a525c"), ("cfc9be", "", (.6, .5), "a8a49c"), ("5d6672", "glass", (.9, .8), "39424c")))]
    L.plain("wood", "8c2f20", .65, snow=.2); L.plain("plaster", "c9b48e", .8); L.plain("giwa", "39424a", .55, tiles=(.5, 1.0)); L.plain("dancheong", "2f7a68", .6, var=.4, scale=2, snow=.1)
    L.plain("shoji", "ffe3b0", .6, emit="ffb765", power=1.5); L.plain("granite", "b3ada3", .85, tiles=(2.4, 1.1)); L.plain("whitep", "e6e8ea", .5)
    bank(g)
    hills(g, "land", 980, 210, 21, rough=1.15); hills(g, "land", 700, 90, 5)
    quay(g, "granite", "lamp", -500, 500, 205)
    g.box("granite", -66, 246, 3, 122, 22, 18)
    for s in (-1, 0, 1):
        n = 12
        g.face("dark", [(-66 + s * 24 + 6.5 * (1 if s == 0 else .8) * x, 234.9, 3 + z) for x, z in [(-1, 0), (1, 0)] + [(math.cos(math.pi * i / n), 7 + 6.5 * math.sin(math.pi * i / n)) for i in range(n + 1)]])
    palace(g, "plaster", "wood", "giwa", -66, 246, 17, 88, 20, 34, 2, glow="shoji", base="granite")
    palace(g, "plaster", "wood", "giwa", 90, 262, 3, 84, 34, 46, 2, glow="shoji", base="granite")
    for x in (-190, 190, 262):
        palace(g, "plaster", "wood", "giwa", x, 250, 3, 48, 20, 22, 1, glow="shoji", base="granite")
    g.box("granite", 0, 228, 3, 900, 1.6, 5.5); g.gable("giwa", "granite", 0, 228, 8.5, 900, 2.0, 1.4, along_x=True)
    # tower on Namsan
    g.lathe("land", 176, 520, [(170, 0), (120, 38), (60, 74), (22, 88), (0, 90)], 30)
    g.lathe("whitep", 176, 520, [(5, 86), (3.6, 128), (11, 131), (12, 134), (12, 141), (9, 143), (9, 147), (3, 149), (2.2, 170), (.6, 172), (.3, 205)], 20); g.lathe("shoji", 176, 520, [(12.1, 135), (12.1, 140)], 20)
    g.box(tw[2], -300, 560, 0, 48, 48, 235, taper=.25)
    skyline(g, r, tw, 74, -600, 620, 360, 600, 26, 96, avoid=((176, 60), (-300, 30)))
    for x in range(-460, 460, 13):
        tree(g, "fir", "trunk", x, 221 + r.uniform(-4, 4), 3, r.uniform(8, 16), r, "fir" if r.random() < .55 else "bare")
    boat(g, "hullb", "deck", 60, 170, 22, r)


def istanbul(g, L, r):
    oc = [L.windows(f"o{i}", c, seed=120 + i, lit=.5, win=(.34, .52), trim="d9c2a0", bays=10, floors=6) for i, c in enumerate(("b98d62", "a86b48", "cdb089", "8f5a48", "c49a6c"))]
    L.windows("mw", "cdb596", bays=14, floors=4, win=(.34, .60), lit=.65, trim="e0ceb0", seed=9, bay_m=3, floor_m=5)
    L.plain("tile", "9c5236", .8, tiles=(.7, 1.0)); L.plain("lead", "66727e", .45, .35, tiles=(1.4, 4)); L.plain("marb", "dccab0", .7, var=.12); L.plain("steel", "6f6a72", .5, .5)
    bank(g)
    quay(g, "stone", "lamp", -520, 520, 205)
    g.lathe("land", -52, 330, [(122, 0), (112, 12), (95, 20), (0, 20)], 40)
    mosque(g, "mw", "marb", "lead", -52, 320, 20, 48)
    g.lathe("land", 205, 350, [(120, 0), (90, 22), (0, 28)], 30)
    g.lathe("marb", 205, 330, [(10, 22), (10, 66), (11.5, 67), (11.5, 69), (9.5, 69), (9.5, 78), (10.5, 79)], 24); g.lathe("lead", 205, 330, [(10.8, 79), (0, 102)], 24)
    for a in range(12):
        g.box("lamp", 205 + math.cos(a / 12 * TAU) * 9.6, 330 + math.sin(a / 12 * TAU) * 9.6, 70, 1.6, 1.6, 5, rot=a / 12 * TAU)
    for y, z, a, b in ((232, 3, 10, 18), (256, 8, 12, 19), (284, 14, 12, 20)):
        rowhouses(g, r, 96, 470, y, oc, "tile", "marb", a, b, 9, 16, 12, z=z)
        rowhouses(g, r, -500, -190, y, oc, "tile", "marb", a, b, 9, 16, 12, z=z)
    rowhouses(g, r, -190, 96, 230, oc, "tile", "marb", 8, 13, 9, 16, 12)
    # the Bosphorus bridge, far right to left
    y = 640
    for x in (-420, -150):
        for s in (-6, 6):
            g.box("steel", x + s, y, 0, 3.4, 5, 128)
        for zz in (60, 98, 125):
            g.box("steel", x, y, zz, 14, 4, 4)
    f = lambda x: 58 + 66 * ((x + 285) / 135) ** 2
    prev = None
    for i in range(61):
        x = -420 + 270 * i / 60
        p = (x, y, f(x))
        if prev:
            g.beam("steel", prev, p, .55)
        g.beam("steel", p, (x, y, 52), .13)
        if i % 3 == 0:
            g.lathe("lamp", x, y, [(0, f(x)), (.8, f(x) + .8), (0, f(x) + 1.6)], 6)
        prev = p
    g.beam("steel", (-420, y, 124), (-560, y, 52), .5); g.beam("steel", (-150, y, 124), (-20, y, 52), .5); g.box("steel", -285, y, 50, 620, 8, 2.4)
    mosque(g, "mw", "marb", "lead", 350, 470, 26, 24); hills(g, "land", 900, 62, 31)
    for x in list(range(-150, 60, 11)) + [240, 250, 262]:
        g.lathe("fir", x + r.uniform(-3, 3), 262, [(.5, 12), (2.2, 18), (1.7, 30), (0, 40)], 9)
    for x, s in ((-150, 30), (30, 24), (140, 34), (250, 22)):
        boat(g, r.choice(("hullb", "hullr")), "deck", x, 170 + r.uniform(-14, 14), s, r)


def shanghai(g, L, r):
    W = ("ffd08a", "ffe2b8", "ff9a5a", "9ad0ff", "ff6aa0")
    tw = [L.windows(f"t{i}", c, bay_m=1.9, floor_m=3.2, seed=140 + i, style="glass", win=w, lit=.46, trim="2a2f3a", glass="1a2434", bays=18, floors=20, rough=.3, warm=W, power=1.5) for i, (c, w) in enumerate((("4a5060", (.86, .66)), ("5c5866", (.7, .5)), ("3a4456", (.9, .8))))]
    bund = [L.windows(f"b{i}", c, seed=150 + i, lit=.75, win=(.36, .62), trim="d8c4a0", style="stone", bays=12, floors=6, power=4) for i, c in enumerate(("c9b088", "b59a76"))]
    L.plain("conc", "9a8f98", .45, .3); L.plain("ball", "b8305a", .18, .7, emit="ff3a78", power=.9); L.plain("neon", "ff7ab0", .5, emit="ff5a9c", power=22); L.plain("blue", "7ac8ff", .5, emit="58b0ff", power=16)
    L.plain("wood", "8c2a1c", .6); L.plain("plaster", "d8b890", .8); L.plain("glaze", "39424c", .4, tiles=(.5, 1.0)); L.plain("shoji", "ffd090", .6, emit="ffa748", power=1.8); L.plain("lampred", "ff4a28", .5, emit="ff3a18", power=14); L.plain("dancheong", "a8361f", .6)
    bank(g)
    quay(g, "stone", "lamp", -520, 520, 205, step=12)
    pearl(g, "conc", "ball", "neon", -84, 300, 3, 176)
    twist_tower(g, tw[2], 122, 420, 0, 262, 27)
    g.box(tw[0], 66, 400, 0, 36, 36, 200, taper=.55)
    # bottle-opener tower
    g.box(tw[1], 186, 410, 0, 38, 34, 178, taper=.9); g.box(tw[1], 173, 410, 178, 8, 28, 36); g.box(tw[1], 199, 410, 178, 8, 28, 36); g.box("blue", 186, 410, 212, 34, 28, 3)
    # Jin Mao: stepped crown
    for k in range(7):
        g.box(tw[0], 66, 400, 200 + k * 7, 20 - k * 2.6, 20 - k * 2.6, 7, taper=.9)
    g.beam("lamp", (66, 400, 247), (66, 400, 268), .5)
    skyline(g, r, tw, 40, -560, 560, 300, 380, 40, 105, avoid=((-84, 40), (122, 34), (186, 26), (66, 24)))
    skyline(g, r, tw, 70, -640, 680, 430, 660, 50, 170, avoid=((-84, 30), (122, 26)))
    rowhouses(g, r, -500, -170, 228, bund, "flat", "stone", 20, 30, 22, 34, 18, style="flat")
    rowhouses(g, r, 200, 500, 228, bund, "flat", "stone", 20, 30, 22, 34, 18, style="flat")
    palace(g, "plaster", "wood", "glaze", 18, 234, 3, 62, 26, 34, 2, glow="shoji"); pagoda(g, "plaster", "wood", "glaze", 96, 232, 3, 20, 3, 13, glow="shoji", lift=2.2); palace(g, "plaster", "wood", "glaze", 156, 236, 3, 40, 20, 22, 1, glow="shoji")
    for a in range(-170, 190, 36):
        lanterns(g, "lampred", (a, 214, 13), (a + 36, 214, 13), 3, 8, 1.0); g.beam("wood", (a, 214, 3), (a, 214, 14), .25)
    for x, s in ((-190, 34), (-30, 26), (120, 36), (230, 24)):
        boat(g, "hullr", "deck", x, 172 + r.uniform(-14, 12), s, r); lanterns(g, "lampred", (x - s * .4, 172, s * .3), (x + s * .4, 172, s * .3), 1, 7, .55)


def hanoi(g, L, r):
    sh = [L.windows(f"s{i}", c, seed=160 + i, lit=.62, win=(.46, .60), trim="e8d6ae", bays=6, floors=5, bay_m=2.2, floor_m=3.5, power=4) for i, c in enumerate(("d8a648", "c98a3c", "b9784a", "8fa58a", "e0c890"))]
    L.plain("tile", "8a4630", .8, tiles=(.6, .9)); L.plain("old", "a8977a", .9, var=.4, scale=.6, bump=.12); L.plain("brickp", "a8452e", .8, tiles=(1.0, .5)); L.plain("wood", "7c2418", .6); L.plain("plaster", "d9b98a", .8)
    L.plain("shoji", "ffd090", .6, emit="ffa748", power=1.8); L.plain("lampred", "ff4a28", .5, emit="ff3a18", power=14); L.plain("lampgold", "ffb03a", .5, emit="ff9a28", power=14); L.plain("steel", "5a4a48", .6, .5); L.plain("dancheong", "a8361f", .6)
    tw = [L.windows(f"t{i}", c, bay_m=1.9, floor_m=3.2, seed=170 + i, style="glass", win=(.8, .6), lit=.34, trim="2a2f3a", glass="1a2434", bays=16, floors=16, power=2.2) for i, c in enumerate(("4a4654", "5c5058"))]
    bank(g)
    quay(g, "old", "lamp", -520, 520, 205, step=18)
    # Turtle Tower on its islet
    g.lathe("land", -58, 168, [(30, -1), (25, 1.6), (0, 2.2)], 30)
    z = 1.8
    for t, (w, h) in enumerate(((23, 12), (18, 9.5), (12, 7.5))):
        n = 5 if t == 0 else 3 if t == 1 else 1
        g.box("old", -58, 168, z, w, w * .62, h)
        for i in range(n):
            x = -58 + ((i + .5) / n - .5) * w * .92
            hw = w / n * .27 if n > 1 else 2.0
            pts = [(-1, .08), (1, .08)] + [(math.cos(math.pi * k / 8), .50 + .22 * math.sin(math.pi * k / 8)) for k in range(9)]
            g.face("shoji", [(x + hw * a, 168 - w * .31 - .06, z + h * b) for a, b in pts])
        g.box("old", -58, 168, z + h, w * 1.08, w * .72, .7)
        z += h + .6
        if t < 2:
            for i in (-1, 1):
                g.box("old", -58 + i * w * .48, 168 - w * .28, z, .9, .9, 1.8, taper=.3)
    g.eaves("tile", -58, 168, z, 12, 7.5, 4.6, 1.2, 1.7, ridge=.6)
    for x in (-84, -36):
        tree(g, "leaf", "trunk", x, 170, 1.5, 11, r)
    # the red bridge
    prev = None
    for i in range(41):
        t = i / 40
        x, yy, zz = 40 + 120 * t, 186 + 6 * math.sin(t * 3), 4 + 8 * math.sin(math.pi * t)
        if prev:
            g.beam("wood", prev, (x, yy, zz), .7); g.beam("wood", (prev[0], prev[1], prev[2] + 2.6), (x, yy, zz + 2.6), .22)
        g.beam("wood", (x, yy, zz), (x, yy, zz + 2.8), .16)
        if i % 5 == 0:
            g.beam("wood", (x, yy, -1), (x, yy, zz), .4); g.lathe("lampgold", x, yy, [(0, zz + 2.8), (.6, zz + 3.4), (0, zz + 4.2)], 8)
        prev = (x, yy, zz)
    # Tran Quoc: eleven-storey red pagoda
    for k in range(11):
        w = 17 * (1 - .058 * k)
        g.lathe("brickp", 98, 262, [(w * .5, 3 + k * 8.6), (w * .5, 3 + k * 8.6 + 6.6), (w * .66, 3 + k * 8.6 + 7.4), (w * .5, 3 + k * 8.6 + 8.6)], 6)
        for a in range(6):
            q = TAU * (a + .5) / 6
            g.box("shoji", 98 + math.cos(q) * w * .435, 262 + math.sin(q) * w * .435, 4.6 + k * 8.6, .3, w * .17, 3.4, rot=q)
    g.lathe("gold", 98, 262, [(4, 97), (4.4, 100), (1.4, 104), (1.8, 107), (.4, 116), (0, 124)], 12)
    palace(g, "plaster", "wood", "tile", 180, 246, 3, 60, 26, 28, 2, glow="shoji", base="old"); palace(g, "plaster", "wood", "tile", 22, 250, 3, 48, 24, 26, 2, glow="shoji", base="old")
    rowhouses(g, r, -500, -20, 230, sh, "tile", "old", 12, 24, 5.5, 8, 14, style="gable"); rowhouses(g, r, 220, 500, 230, sh, "tile", "old", 12, 24, 5.5, 8, 14, style="gable")
    rowhouses(g, r, -520, 520, 290, sh, "tile", "old", 18, 32, 6, 9, 14, style="gable")
    # Long Bien truss bridge in the distance
    for i in range(9):
        x0 = -520 + i * 52
        for s in (0, 1):
            for k in range(8):
                f = lambda t: 34 + 20 * math.sin(math.pi * t) ** .8
                a, b = k / 8, (k + 1) / 8
                g.beam("steel", (x0 + 52 * a, 470 + s * 8, f(a)), (x0 + 52 * b, 470 + s * 8, f(b)), .5); g.beam("steel", (x0 + 52 * a, 470 + s * 8, 32), (x0 + 52 * b, 470 + s * 8, f(b)), .28); g.beam("steel", (x0 + 52 * b, 470 + s * 8, 32), (x0 + 52 * b, 470 + s * 8, f(b)), .28)
        g.box("old", x0, 474, 0, 5, 14, 32)
    g.box("steel", -286, 474, 31, 470, 9, 1.6)
    skyline(g, r, tw, 36, -200, 640, 430, 640, 30, 110); hills(g, "land", 900, 70, 41)
    for x in range(-480, 480, 19):
        tree(g, "leaf", "trunk", x + r.uniform(-4, 4), 217, 3, r.uniform(9, 14), r)
    for a in range(-320, 330, 40):
        lanterns(g, r.choice(("lampred", "lampgold")), (a, 211, 15), (a + 40, 211, 15), 3.5, 9, .95)
    for x, s in ((-150, 15), (20, 13), (110, 16), (190, 13)):
        boat(g, "deck", "deck", x, 160 + r.uniform(-12, 8), s, r); g.lathe("lampgold", x + 2, 160, [(0, 3), (.7, 3.8), (0, 4.8)], 8)


# ---------- sky, sun and camera ----------
def world(S, clouds=True):
    w = bpy.data.worlds.new("w"); bpy.context.scene.world = w; w.use_nodes = True
    nt = w.node_tree; N, L = nt.nodes.new, nt.links.new
    bg = nt.nodes["Background"]
    tc = N("ShaderNodeTexCoord"); sp = N("ShaderNodeSeparateXYZ"); L(tc.outputs["Generated"], sp.inputs[0])
    rp = N("ShaderNodeValToRGB"); L(sp.outputs["Z"], rp.inputs[0])
    z, m, lo, ho = S["sky"]
    e = rp.color_ramp.elements
    e[0].position, e[0].color = 0.0, (*rgb(ho), 1)
    e[1].position, e[1].color = 0.95, (*rgb(z, .55), 1)
    for p, c in ((.07, lo), (.26, m), (.55, z)):
        x = e.new(p); x.color = (*rgb(c), 1)
    # glow around the sun
    az, el = [math.radians(a) for a in S["sun"]]
    sd = (math.sin(az) * math.cos(el), math.cos(az) * math.cos(el), math.sin(el))
    dt = N("ShaderNodeVectorMath"); dt.operation = "DOT_PRODUCT"; L(tc.outputs["Generated"], dt.inputs[0]); dt.inputs[1].default_value = sd
    mx = N("ShaderNodeMath"); mx.operation = "MAXIMUM"; L(dt.outputs["Value"], mx.inputs[0]); mx.inputs[1].default_value = 0
    col = rp.outputs[0]
    for power, k in ((6, .35), (60, .7), (1400, 5.0)):
        pw = N("ShaderNodeMath"); pw.operation = "POWER"; L(mx.outputs[0], pw.inputs[0]); pw.inputs[1].default_value = power
        ad = N("ShaderNodeMix"); ad.data_type = "RGBA"; ad.blend_type = "ADD"; ad.clamp_factor = False
        ml = N("ShaderNodeMath"); ml.operation = "MULTIPLY"; L(pw.outputs[0], ml.inputs[0]); ml.inputs[1].default_value = k
        L(ml.outputs[0], ad.inputs[0]); L(col, ad.inputs[6]); ad.inputs[7].default_value = (*rgb(S["sunc"]), 1); col = ad.outputs[2]
    if clouds:
        # flat cloud deck in perspective: direction divided by height
        zc = N("ShaderNodeMath"); zc.operation = "ADD"; L(sp.outputs["Z"], zc.inputs[0]); zc.inputs[1].default_value = .10
        dv = N("ShaderNodeVectorMath"); dv.operation = "DIVIDE"; L(tc.outputs["Generated"], dv.inputs[0]); cb = N("ShaderNodeCombineXYZ")
        for i in range(3):
            L(zc.outputs[0], cb.inputs[i])
        L(cb.outputs[0], dv.inputs[1])
        sc = N("ShaderNodeVectorMath"); sc.operation = "MULTIPLY"; L(dv.outputs[0], sc.inputs[0]); sc.inputs[1].default_value = (.62, .95, 0)

        def fbm(off, detail):
            o = N("ShaderNodeVectorMath"); o.operation = "ADD"; L(sc.outputs[0], o.inputs[0]); o.inputs[1].default_value = off
            n = N("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = 1.15; n.inputs["Detail"].default_value = detail; n.inputs["Roughness"].default_value = .58; n.inputs["Distortion"].default_value = .25; L(o.outputs[0], n.inputs["Vector"])
            return n.outputs[0]
        s0 = (S.get("seed", 3.1), 7.7, 0)
        d = fbm(s0, 10)
        d2 = fbm((s0[0] + sd[0] * .16, s0[1] + sd[1] * .16, 0), 6)
        cov = N("ShaderNodeMapRange"); cov.interpolation_type = "SMOOTHSTEP"; L(d, cov.inputs[0]); cov.inputs[1].default_value = 1 - S["cover"]; cov.inputs[2].default_value = 1.20 - S["cover"]
        li = N("ShaderNodeMath"); li.operation = "SUBTRACT"; L(d, li.inputs[0]); L(d2, li.inputs[1])
        lm = N("ShaderNodeMapRange"); L(li.outputs[0], lm.inputs[0]); lm.inputs[1].default_value = -.10; lm.inputs[2].default_value = .12
        cc = N("ShaderNodeMix"); cc.data_type = "RGBA"; L(lm.outputs[0], cc.inputs[0]); cc.inputs[6].default_value = (*rgb(S["cloud"][1]), 1); cc.inputs[7].default_value = (*rgb(S["cloud"][0], 1.15), 1)
        hz = N("ShaderNodeMapRange"); L(sp.outputs["Z"], hz.inputs[0]); hz.inputs[1].default_value = .02; hz.inputs[2].default_value = .16
        fa = N("ShaderNodeMath"); fa.operation = "MULTIPLY"; L(cov.outputs[0], fa.inputs[0]); L(hz.outputs[0], fa.inputs[1])
        fb = N("ShaderNodeMath"); fb.operation = "MULTIPLY"; L(fa.outputs[0], fb.inputs[0]); fb.inputs[1].default_value = .88
        mm = N("ShaderNodeMix"); mm.data_type = "RGBA"; L(fb.outputs[0], mm.inputs[0]); L(col, mm.inputs[6]); L(cc.outputs[2], mm.inputs[7]); col = mm.outputs[2]
    L(col, bg.inputs[0]); bg.inputs[1].default_value = 1.0
    sun = bpy.data.lights.new("sun", "SUN"); sun.energy = S["sunp"]; sun.color = [c / max(rgb(S["sunc"])) for c in rgb(S["sunc"])]; sun.angle = math.radians(1.2)
    o = bpy.data.objects.new("sun", sun); bpy.context.scene.collection.objects.link(o)
    # keep the key light a little in front so facades are lit, not only rimmed
    a2, e2 = max(-1.9, min(1.9, az * 2.0)), max(el, math.radians(12))
    kd = Vector((math.sin(a2) * math.cos(e2), math.cos(a2) * math.cos(e2), math.sin(e2)))
    o.rotation_euler = kd.to_track_quat("Z", "Y").to_euler()


def moon(S):
    az, el, size = S["moon"]
    size *= 1.3
    el -= 1.5
    n = 512
    y, x = np.mgrid[-1:1:n * 1j, -1:1:n * 1j]
    rr = x * x + y * y
    r = np.random.default_rng(7)
    h = np.zeros((n, n))
    for o in range(1, 7):
        g = r.standard_normal((2 ** o + 3, 2 ** o + 3))
        xi, yi = (x + 1) / 2 * 2 ** o, (y + 1) / 2 * 2 ** o
        i, j = xi.astype(int), yi.astype(int)
        a, b = xi - i, yi - j
        a, b = a * a * (3 - 2 * a), b * b * (3 - 2 * b)
        h += (g[j, i] * (1 - a) * (1 - b) + g[j, i + 1] * a * (1 - b) + g[j + 1, i] * (1 - a) * b + g[j + 1, i + 1] * a * b) / 2 ** (o * .8)
    v = .86 - .42 / (1 + np.exp(-3.2 * h))
    for _ in range(260):
        cx, cy, cr = r.uniform(-.95, .95), r.uniform(-.95, .95), .012 + .11 * r.random() ** 5
        d = np.hypot(x - cx, y - cy) / cr
        v += .07 * np.exp(-((d - 1) / .22) ** 2) * (.5 + .5 * np.sign(cx - x + cy - y)) - .05 * np.exp(-(d / .75) ** 4) + .05 * np.exp(-d * .9) * (cr > .05)
    v *= np.sqrt(np.clip(1 - rr, 0, 1)) ** .28
    al = np.clip((1 - np.sqrt(rr)) * n / 3, 0, 1)
    p = os.path.join(TMP, "moon.png")
    Image.fromarray((np.dstack([np.clip(v * 1.0, 0, 1), np.clip(v * .95, 0, 1), np.clip(v * .86, 0, 1), al]) * 255).astype(np.uint8)).save(p)
    m = bpy.data.materials.new("moon"); m.use_nodes = True; nt = m.node_tree; N, L = nt.nodes.new, nt.links.new
    t = N("ShaderNodeTexImage"); t.image = bpy.data.images.load(p)
    em = N("ShaderNodeEmission"); em.inputs[1].default_value = 3.0; L(t.outputs[0], em.inputs[0])
    tr = N("ShaderNodeBsdfTransparent"); mx = N("ShaderNodeMixShader"); L(t.outputs[1], mx.inputs[0]); L(tr.outputs[0], mx.inputs[1]); L(em.outputs[0], mx.inputs[2]); L(mx.outputs[0], nt.nodes["Material Output"].inputs[0])
    D = 5000
    a, e = math.radians(az), math.radians(el)
    c = Vector((math.sin(a) * math.cos(e), math.cos(a) * math.cos(e), math.sin(e))) * D
    s = math.tan(math.radians(size)) * D
    ux, uz = Vector((1, 0, 0)), Vector((0, 0, 1))  # parallel to the film, so it stays round
    me = bpy.data.meshes.new("moon"); me.from_pydata([c - ux * s - uz * s, c + ux * s - uz * s, c + ux * s + uz * s, c - ux * s + uz * s], [], [(0, 1, 2, 3)])
    uv = me.uv_layers.new(); uv.data.foreach_set("uv", [0, 0, 1, 0, 1, 1, 0, 1]); me.materials.append(m)
    o = bpy.data.objects.new("moon", me); bpy.context.scene.collection.objects.link(o)
    o.visible_shadow = False; o.visible_diffuse = False


def halation(im):
    """Soft glow round the brightest lights, as a real lens and film give."""
    w, h = im.size
    small = im.resize((w // 4, h // 4), Image.BOX)
    hot = small.point(lambda v: max(0, v - 205) * 5)
    out = im
    for radius, k in ((w / 640, .30), (w / 190, .22), (w / 60, .16)):
        glow = hot.filter(ImageFilter.GaussianBlur(radius)).point(lambda v, k=k: v * k).resize((w, h), Image.BICUBIC)
        out = ImageChops.screen(out, glow)
    return out


def render(city, fast=False):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    S = SKIES[city]
    sc = bpy.context.scene
    L = Look(rgb(S["haze"], .85), S["dist"], S["glow"], snow=.95 if city in ("copenhagen", "tokyo", "seoul") else 0)
    common(L, S)
    L.water("water", {"copenhagen": "1c3040", "tokyo": "141f38", "seoul": "16263a"}.get(city, "12202a" if S["glow"] < 1.5 else "120f1e"), .30)
    g = Geo()
    globals()[city](g, L, random.Random(sum(map(ord, city))))
    g.box("water", 0, 80, -1.0, 2400, 420, .9)
    g.build(L.mats)
    world(S)
    if "moon" in S:
        moon(S)
    sc.render.engine = "CYCLES"
    c = sc.cycles
    c.samples = 24 if fast else 48; c.use_denoising = True; c.max_bounces = 5; c.diffuse_bounces = 2; c.glossy_bounces = 3; c.sample_clamp_indirect = 4; c.caustics_reflective = False; c.caustics_refractive = False
    c.use_adaptive_sampling = True; c.adaptive_threshold = .03
    cam = bpy.data.cameras.new("c"); o = bpy.data.objects.new("c", cam); sc.collection.objects.link(o); sc.camera = o
    o.location = (0, 0, CAM_Z); o.rotation_euler = (math.pi / 2, 0, 0)
    cam.angle = math.radians(72); cam.clip_end = 9000; cam.shift_y = .115
    r = sc.render
    r.resolution_x, r.resolution_y = (1280, 540) if fast else (3840, 1620)
    sc.view_settings.view_transform = "AgX"; sc.view_settings.look = "AgX - Medium High Contrast"; sc.view_settings.exposure = S["exp"]
    r.image_settings.file_format = "PNG"
    p = os.path.join(TMP, city + ".png"); r.filepath = p
    bpy.ops.render.render(write_still=True)
    dst = os.path.join(TMP, "fast") if fast else OUT
    os.makedirs(dst, exist_ok=True)
    halation(Image.open(p).convert("RGB")).save(os.path.join(dst, city + ".jpg"), quality=90, subsampling=0)
    if fast:
        return
    # small panorama of the sky alone, seen from the level
    for ob in list(sc.collection.objects):
        if ob.type == "MESH" and ob.name not in ("water", "land"):
            ob.hide_render = True
        if ob.name == "sun":
            ob.hide_render = True
    cam.type = "PANO"; cam.panorama_type = "EQUIRECTANGULAR"; cam.shift_y = 0
    c.samples = 32; r.resolution_x, r.resolution_y = 256, 128
    sc.view_settings.view_transform = "Raw"; sc.view_settings.look = "None"; sc.view_settings.exposure = 0
    r.image_settings.file_format = "HDR"; r.image_settings.color_mode = "RGB"; r.filepath = os.path.join(OUT, city + ".hdr")
    bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    fast = "--fast" in sys.argv
    os.makedirs(TMP, exist_ok=True)
    wanted = [a for a in sys.argv[1:] if a != "--fast"]
    if unknown := [a for a in wanted if a not in SKIES]:
        sys.exit(f"unknown city: {', '.join(unknown)} (there are {', '.join(SKIES)})")
    for c in wanted or list(SKIES):
        render(c, fast)
        print("done", c, flush=True)
