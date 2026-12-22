"""Builds every sound effect and ambience loop from physical models and shaped noise. No samples.

Usage: python tools/bake/sounds.py [name ...]     (needs numpy, scipy and ffmpeg)
"""
import sys

import numpy as np

from synth import SR, band, bell, decay, hall, loop, modes, noise, put, rng, save, soft, t_of, wet

ROOM = hall(0.9, 4200, 3, 0.008)
OPEN = hall(2.6, 2600, 7, 0.03)
JOBS = {}


def sound(name, takes=1):
    def add(fn):
        JOBS[name] = (fn, takes)
        return fn

    return add


def mono(x):
    return x.mean(1) if x.ndim == 2 else x


def room(x, amount=0.012, ir=ROOM):
    return mono(wet(x, ir, amount))


def pebbles(sec, n, seed, lo=700, hi=3800, late=1.5, size=1.0):
    """Small stones knocking and rolling: many tiny two-mode clicks, thinning out."""
    r = rng(seed)
    out = np.zeros(int(sec * SR))
    for _ in range(n):
        at = sec * 0.85 * r.random() ** late
        f = lo * (hi / lo) ** r.random() / size
        d = 0.012 + 0.03 * r.random()
        hit = modes(d * 5, [(f, 1, d * 0.4), (f * 1.83, 0.5, d * 0.25), (f * 2.6, 0.3, d * 0.15)], int(r.integers(1 << 30)))
        put(out, hit, at, (0.15 + 0.85 * r.random() ** 2) * (1 - at / sec) ** 0.7)
    return out


def dirt(sec, seed, tau=0.12, lo=180, hi=2600):
    """Loose earth: noise broken into grains."""
    r = rng(seed)
    n = int(sec * SR)
    grain = np.repeat(r.random(n // 90 + 1) ** 3, 90)[:n]
    return band(noise(sec, seed) * (0.25 + grain), lo, hi) * decay(sec, tau, 0.004)


def thump(f, sec, tau, seed=0, drop=1.2):
    t = t_of(sec)
    ph = 2 * np.pi * np.cumsum(f * (1 + drop * np.exp(-t / 0.02))) / SR
    return np.sin(ph) * decay(sec, tau, 0.002)


def voice(sec, pitch, vowels, seed=0, breath=0.05, rough=0.0):
    """A small cartoon voice: glottal pulses through moving formants."""
    t = t_of(sec)
    f = np.interp(t / sec, *zip(*pitch)) * (1 + 0.012 * np.sin(2 * np.pi * 6.5 * t))
    if rough:
        f = f * (1 + rough * band(noise(sec, seed + 1), hi=60) / 0.05 * 0.02)
    ph = np.cumsum(f) / SR
    out = np.zeros_like(t)
    for k in range(1, 34):
        fk = f * k
        amp = np.zeros_like(t)
        for i in range(3):
            fc = np.interp(t / sec, [v[0] for v in vowels], [v[1][i] for v in vowels])
            amp += [1.0, 0.6, 0.28][i] * np.exp(-(((fk - fc) / (110 + 60 * i)) ** 2))
        out += (amp + 0.03) / k**0.35 * np.sin(2 * np.pi * k * ph) * (fk < 9000)
    out += band(noise(sec, seed), 1500, 7000) * breath
    return out


A, E_, I_, O_, U_ = (980, 1500, 3100), (640, 2300, 3200), (380, 2900, 3600), (600, 1050, 3000), (420, 950, 2900)


@sound("spawn", 2)
def spawn(i):
    out = np.zeros(int(0.9 * SR))
    # Iron hatch flap, then a puff of air as somebody drops through.
    put(out, modes(0.7, [(310 + 20 * i, 0.7, 0.10), (742, 0.55, 0.14), (1210, 0.4, 0.10), (2105, 0.3, 0.07), (3320, 0.2, 0.05)], 3 + i, 0.02), 0)
    put(out, thump(105, 0.3, 0.06), 0, 0.9)
    t = t_of(0.35)
    put(out, band(noise(0.35, 5 + i), 350, 1900) * np.sin(np.pi * t / 0.35) ** 2, 0.05, 0.35)
    return room(out, 0.02)


@sound("assign")
def assign(_):
    out = np.zeros(int(0.8 * SR))
    put(out, bell(1318.5, 0.7, 0.6, 0.22), 0)
    put(out, bell(1975.5, 0.7, 0.7, 0.26), 0.055)
    put(out, modes(0.1, [(900, 1, 0.012), (2300, 0.5, 0.008)], 2), 0, 0.5)
    return room(out, 0.012)


def step(kind, i):
    s = 40 + i
    out = np.zeros(int(0.32 * SR))
    if kind == "meadow":  # boot on turf: soft heel, blades brushing
        put(out, thump(92 + 6 * i, 0.12, 0.028), 0, 0.9)
        put(out, band(noise(0.16, s), 900, 5200) * decay(0.16, 0.035, 0.008), 0.004, 0.35)
        put(out, band(noise(0.1, s + 9), 1800, 7000) * decay(0.1, 0.02, 0.006), 0.075, 0.22)
        put(out, dirt(0.12, s, 0.03), 0, 0.5)
    elif kind == "frost":  # squeaking snow crust
        r = rng(s)
        n = int(0.2 * SR)
        crush = np.zeros(n)
        for _ in range(70):
            put(crush, band(noise(0.006, int(r.integers(1 << 30))), 1500, 8000) * decay(0.006, 0.0015), 0.13 * r.random() ** 1.2, r.random())
        put(out, crush, 0, 0.5)
        put(out, band(noise(0.18, s), 500, 2600) * decay(0.18, 0.05, 0.015), 0, 0.5)
        put(out, thump(110, 0.1, 0.025), 0, 0.6)
    else:  # cinder: gritty, stony
        put(out, pebbles(0.25, 16, s, 900, 4200), 0, 0.5)
        put(out, dirt(0.18, s, 0.04, 300, 4200), 0, 0.8)
        put(out, thump(100 + 5 * i, 0.12, 0.03), 0, 0.8)
    return room(out, 0.008)


for _k in ("meadow", "frost", "ember"):
    JOBS[f"step_{_k}"] = ((lambda k: lambda i: step(k, i))(_k), 4)


@sound("land", 3)
def land(i):
    out = np.zeros(int(0.7 * SR))
    put(out, thump(78 + 5 * i, 0.3, 0.07), 0, 1.3)
    put(out, dirt(0.4, 60 + i, 0.09), 0, 0.9)
    put(out, pebbles(0.5, 10, 70 + i), 0.05, 0.25)
    put(out, band(noise(0.1, 66 + i), 1200, 4500) * decay(0.1, 0.02), 0.03, 0.2)
    return room(out)


@sound("splat")
def splat(_):
    out = np.zeros(int(1.0 * SR))
    put(out, thump(70, 0.4, 0.10), 0, 1.6)
    put(out, dirt(0.5, 80, 0.10, 120, 1800), 0, 1.4)
    t = t_of(0.18)
    squish = np.sin(2 * np.pi * np.cumsum(900 * np.exp(-t / 0.06) + 160) / SR) * decay(0.18, 0.05) + band(noise(0.18, 81), 500, 1800) * decay(0.18, 0.045)
    put(out, squish, 0.012, 0.6)
    put(out, pebbles(0.8, 18, 82), 0.09, 0.35)
    # The helmet comes to rest.
    for k in range(4):
        put(out, modes(0.3, [(820, 1, 0.05), (1730, 0.5, 0.04), (2950, 0.3, 0.03)], 83 + k), 0.30 + 0.5 * (1 - 0.62**k), 0.30 * 0.6**k)
    return room(out)


def bubbles(sec, n, seed, lo=320, hi=1500, late=1.0):
    r = rng(seed)
    out = np.zeros(int(sec * SR))
    for _ in range(n):
        f = lo * (hi / lo) ** r.random()
        d = 0.018 + 0.05 * r.random() * (500 / f) ** 0.4
        t = t_of(d * 5)
        ph = 2 * np.pi * np.cumsum(f * (1 + 0.5 * t / (d * 5))) / SR
        put(out, np.sin(ph) * decay(d * 5, d, 0.002), sec * 0.9 * r.random() ** late, 0.2 + 0.8 * r.random() ** 2)
    return out


@sound("splash", 2)
def splash(i):
    out = np.zeros(int(1.9 * SR))
    put(out, thump(88 - 8 * i, 0.4, 0.09, drop=2.0), 0, 1.4)
    t = t_of(1.2)
    crown = band(noise(1.2, 90 + i), 700, 7500) * (np.minimum(t / 0.02, 1) * np.exp(-t / 0.16) + 0.35 * np.exp(-(((t - 0.42) / 0.16) ** 2)))
    put(out, crown, 0.01, 0.75)
    put(out, band(noise(0.7, 93 + i), 200, 900) * decay(0.7, 0.14, 0.02), 0.02, 1.0)
    put(out, bubbles(1.5, 80, 95 + i, late=1.4), 0.12, 0.6)
    put(out, bubbles(0.9, 45, 97 + i, 900, 4000, 0.7), 0.4, 0.22)
    return room(out, 0.02)


@sound("sizzle", 2)
def sizzle(i):
    out = np.zeros(int(2.2 * SR))
    put(out, thump(58, 0.6, 0.16, drop=1.5), 0, 1.5)
    put(out, bubbles(1.6, 34, 110 + i, 70, 260), 0.05, 1.0)
    t = t_of(2.0)
    r = rng(112 + i)
    crackle = (r.random(len(t)) > 0.9985) * r.standard_normal(len(t)) * 9
    hiss = band(noise(2.0, 113 + i), 2600, 12000) * np.minimum(t / 0.03, 1) * np.exp(-t / 0.5)
    put(out, hiss, 0.02, 0.7)
    put(out, band(crackle, 900, 8000) * np.exp(-t / 0.6), 0.02, 0.8)
    put(out, band(noise(1.2, 115 + i), 90, 500) * decay(1.2, 0.3, 0.05), 0, 1.4)
    return room(out, 0.015)


@sound("boom", 2)
def boom(i):
    out = np.zeros(int(3.6 * SR))
    t = t_of(3.2)
    crack = band(noise(0.08, 120 + i), 900, 14000) * decay(0.08, 0.010, 0.0004)
    blast = band(noise(1.4, 121 + i), 60, 1400) * decay(1.4, 0.16, 0.002)
    ph = 2 * np.pi * np.cumsum(34 + 95 * np.exp(-t / 0.05)) / SR
    sub = np.sin(ph) * np.exp(-t / 0.42) * np.minimum(t / 0.003, 1)
    rumble = band(noise(3.2, 122 + i), 28, 170, 3) * np.minimum(t / 0.08, 1) * np.exp(-t / 0.75)
    put(out, crack, 0, 1.5)
    put(out, blast, 0.002, 2.4)
    put(out, sub, 0.002, 2.6)
    put(out, rumble, 0.02, 5.0)
    out = soft(out * 0.55, 1.5)
    # Earth and stones raining back down.
    put(out, pebbles(2.4, 110, 124 + i, 350, 3400, 1.1, 1.0), 0.32, 0.30)
    put(out, dirt(1.8, 125 + i, 0.6, 300, 3000), 0.30, 0.22)
    return mono(wet(out, OPEN, 0.022))


@sound("saved", 3)
def saved(i):
    out = np.zeros(int(2.2 * SR))
    root = [523.25, 587.33, 659.25][i]
    t = t_of(1.4)
    air = band(noise(1.4, 130 + i), 1200, 6500) * np.sin(np.pi * np.minimum(t / 1.4, 1)) ** 2
    put(out, air, 0, 0.10)
    for k, m in enumerate((1, 1.25, 1.5, 2, 3)):
        put(out, bell(root * m, 1.8, 0.7, 0.75), k * 0.055, 0.7 / (1 + 0.22 * k))
    return mono(wet(out, OPEN, 0.02))


@sound("pick", 4)
def pick(i):
    out = np.zeros(int(0.8 * SR))
    f = 1500 + 90 * i
    ring = modes(0.6, [(f, 0.8, 0.055), (f * 1.52, 0.6, 0.075), (f * 2.31, 0.5, 0.05), (f * 3.37, 0.35, 0.035), (f * 4.9, 0.2, 0.02)], 140 + i, 0.015)
    put(out, ring, 0.0, 0.5)
    put(out, band(noise(0.03, 141 + i), 2000, 12000) * decay(0.03, 0.004, 0.0004), 0, 1.1)
    put(out, thump(125 + 8 * i, 0.2, 0.04), 0, 1.2)
    put(out, dirt(0.35, 142 + i, 0.07, 220, 3200), 0.006, 1.2)
    put(out, pebbles(0.6, 14, 143 + i), 0.05, 0.42)
    return room(out, 0.02)


@sound("crumble", 3)
def crumble(i):
    out = np.zeros(int(1.5 * SR))
    put(out, band(noise(1.0, 150 + i), 70, 420) * decay(1.0, 0.20, 0.03), 0, 1.6)
    put(out, dirt(1.1, 151 + i, 0.26, 200, 2800), 0, 1.0)
    put(out, pebbles(1.3, 60, 152 + i, 380, 3300, 1.3), 0, 0.75)
    for k in range(4):
        put(out, thump(110 + 20 * k, 0.15, 0.03), 0.05 + 0.13 * k + 0.02 * i, 0.6 * 0.75**k)
    return room(out, 0.02)


@sound("hammer", 4)
def hammer(i):
    out = np.zeros(int(0.7 * SR))
    f = 2350 + 170 * i
    put(out, modes(0.5, [(f, 0.7, 0.05), (f * 1.47, 0.5, 0.04), (f * 2.2, 0.35, 0.025)], 160 + i), 0, 0.42)
    put(out, modes(0.35, [(265 + 12 * i, 1, 0.045), (540, 0.7, 0.03), (930, 0.45, 0.022), (1480, 0.3, 0.014)], 161 + i, 0.02), 0, 1.0)
    put(out, band(noise(0.02, 162 + i), 1500, 9000) * decay(0.02, 0.003, 0.0004), 0, 0.8)
    return room(out, 0.022)


@sound("plank", 3)
def plank(i):
    out = np.zeros(int(0.8 * SR))
    parts = [(168 + 14 * i, 1, 0.09), (405, 0.75, 0.055), (760, 0.5, 0.035), (1240, 0.35, 0.02), (1900, 0.2, 0.014)]
    put(out, modes(0.6, parts, 170 + i, 0.02), 0, 1.0)
    put(out, modes(0.5, parts, 173 + i, 0.03), 0.062 + 0.01 * i, 0.55)
    put(out, band(noise(0.12, 171 + i), 700, 4200) * decay(0.12, 0.025, 0.004), 0, 0.45)
    return room(out, 0.02)


@sound("axe", 3)
def axe(i):
    out = np.zeros(int(0.6 * SR))
    f = 2900 + 200 * i
    put(out, modes(0.4, [(f, 0.6, 0.05), (f * 1.61, 0.45, 0.035), (f * 2.4, 0.3, 0.02)], 180 + i), 0, 0.35)
    put(out, band(noise(0.05, 181 + i), 1400, 9000) * decay(0.05, 0.008, 0.0005), 0, 0.9)
    put(out, thump(170, 0.12, 0.025), 0, 0.8)
    put(out, pebbles(0.45, 8, 182 + i, 1200, 4800), 0.03, 0.35)
    return room(out, 0.015)


@sound("chute", 2)
def chute(i):
    out = np.zeros(int(1.5 * SR))
    t = t_of(0.32)
    # Silk pulled from the pack, the canopy cracking open, then the lines taking the weight.
    rip = band(noise(0.32, 190 + i), 1400, 8000) * (t / 0.32) ** 1.5 * (0.6 + 0.4 * np.sin(2 * np.pi * (60 + 240 * t) * t))
    put(out, rip, 0, 0.6)
    put(out, thump(74 + 6 * i, 0.4, 0.09, drop=1.6), 0.31, 1.8)
    put(out, band(noise(0.4, 191 + i), 150, 1500) * decay(0.4, 0.05, 0.003), 0.31, 2.0)
    t2 = t_of(1.0)
    flap = band(noise(1.0, 192 + i), 300, 3600) * np.exp(-t2 / 0.25) * np.abs(np.sin(2 * np.pi * 9 * t2)) ** 2
    put(out, flap, 0.38, 0.7)
    put(out, modes(0.3, [(420, 1, 0.03), (980, 0.6, 0.02)], 193), 0.34, 0.3)
    return room(out, 0.02)


@sound("click")
def click(_):
    out = np.zeros(int(0.15 * SR))
    put(out, modes(0.1, [(1150, 1, 0.010), (2400, 0.5, 0.006), (420, 0.7, 0.016)], 200), 0)
    put(out, band(noise(0.01, 201), 2500, 9000) * decay(0.01, 0.0015), 0, 0.5)
    return room(out, 0.006)


@sound("win")
def win(_):
    out = np.zeros(int(4.2 * SR))
    from synth import bowed, drum

    for k, (f, at) in enumerate([(392, 0), (523.25, 0.16), (659.25, 0.32), (783.99, 0.48), (1046.5, 0.72)]):
        put(out, bell(f, 2.4, 0.8, 0.9), at, 0.8)
        put(out, bell(f * 2, 2.0, 0.5, 0.6), at + 0.03, 0.35)
    for f in (261.6, 392, 523.25, 659.25):
        put(out, bowed(f, 2.4, 0.6, attack=0.18, nasal=0.3, spread=3), 0.66, 0.16)
    put(out, drum(65, 1.2, 1.0, 0.4), 0.70, 0.9)
    return wet(out, OPEN, 0.026)


@sound("lose")
def lose(_):
    from synth import bowed

    out = np.zeros(int(3.4 * SR))
    for f, at, d in [(329.63, 0, 0.42), (311.13, 0.45, 0.42), (293.66, 0.9, 0.42), (277.18, 1.35, 1.3)]:
        put(out, bowed(f, d, 0.7, vib=0.012, slide=0.03, nasal=0.8), at, 0.5)
        put(out, bowed(f / 2, d, 0.6, vib=0.008, slide=0.02), at, 0.4)
    return wet(out, OPEN, 0.024)


@sound("denied")
def denied(_):
    out = np.zeros(int(0.4 * SR))
    for at in (0, 0.10):
        put(out, modes(0.2, [(196, 1, 0.04), (392, 0.5, 0.025), (610, 0.3, 0.015)], 210), at, 0.8)
    return room(out, 0.01)


@sound("whee", 2)
def whee(i):
    b = 420 + 50 * i
    v = voice(0.62, [(0, b), (0.35, b * 1.75), (0.7, b * 1.6), (1, b * 1.1)], [(0, U_), (0.25, I_), (1, I_)], 220 + i)
    return room(v * np.sin(np.pi * np.linspace(0, 1, len(v)) ** 0.6) ** 0.7, 0.02)


@sound("yelp", 3)
def yelp(i):
    b = 480 + 60 * i
    v = voice(0.40 + 0.06 * i, [(0, b * 0.9), (0.15, b * 1.7), (0.6, b * 1.35), (1, b * 0.7)], [(0, A), (0.5, O_ if i == 1 else A), (1, O_)], 230 + i, 0.08, 0.4)
    return room(v * np.minimum(np.linspace(0, 12, len(v)), 1) * np.linspace(1, 0, len(v)) ** 0.7, 0.02)


# ---------- loops ----------


@sound("drill")
def drill(_):
    sec = 2.4
    t = t_of(sec)
    r = rng(240)
    f = 62 * (1 + 0.02 * np.sin(2 * np.pi * 1.25 * t))
    ph = np.cumsum(f) / SR
    motor = sum(np.sin(2 * np.pi * k * ph + k) / k**0.8 for k in range(1, 26))
    teeth = np.sin(2 * np.pi * np.cumsum(f * 7.5) / SR) ** 8
    grind = band(noise(sec, 241), 350, 5200) * (0.35 + 0.65 * teeth)
    chips = np.zeros(len(t))
    for _i in range(60):
        put(chips, pebbles(0.12, 2, int(r.integers(1 << 30))), r.random() * (sec - 0.15), r.random())
    x = band(motor, 60, 2400) * 0.25 + grind * 0.5 + chips * 0.9 + band(noise(sec, 243), 60, 240) * 0.8
    return loop(soft(x, 0.7), 0.3)


@sound("fuse")
def fuse(_):
    sec = 2.2
    r = rng(250)
    n = int(sec * SR)
    spit = (r.random(n) > 0.997) * r.standard_normal(n) * 7
    x = band(noise(sec, 251), 3200, 13000) * (0.6 + 0.4 * np.abs(band(noise(sec, 252), hi=14)) * 25) * 0.4 + band(spit, 1200, 9000)
    return loop(x, 0.2)


@sound("flutter")
def flutter(_):
    sec = 3.2
    t = t_of(sec)
    ph = np.cumsum(7.5 + 1.8 * np.sin(2 * np.pi * 0.62 * t)) / SR
    x = band(noise(sec, 260), 220, 2200) * (0.25 + np.abs(np.sin(np.pi * ph)) ** 3) + band(noise(sec, 261), 500, 1100) * 0.5
    return loop(x, 0.4)


def gusts(sec, seed, lo, hi, depth=0.6, rate=0.16):
    """Wind: two decorrelated channels whose loudness and colour drift together."""
    t = t_of(sec)
    r = rng(seed)
    g = sum(np.sin(2 * np.pi * rate * k * t + r.random() * 6.28) / k for k in (1, 1.7, 2.9, 4.3)) / 2.2
    a = 1 + depth * g
    chans = []
    for c in range(2):
        x = noise(sec, seed + 1 + c)
        chans.append(band(x, lo, (lo * hi) ** 0.5) * a + band(x, (lo * hi) ** 0.5, hi) * np.clip(a, 0, 3) ** 2.2 * 0.5)
    return np.stack(chans, 1)


def spread(dst, src, at, pan, gain):
    n = min(len(src), len(dst) - int(at * SR))
    if n > 0:
        i = int(at * SR)
        dst[i : i + n, 0] += src[:n] * gain * np.cos(pan * np.pi / 2)
        dst[i : i + n, 1] += src[:n] * gain * np.sin(pan * np.pi / 2)


def chirps(kind, seed):
    """One bird phrase."""
    r = rng(seed)
    out = np.zeros(int(1.6 * SR))
    at = 0.0
    for _i in range(r.integers(3, 9)):
        d = 0.05 + 0.09 * r.random()
        t = t_of(d)
        f0 = (3000 if kind == 0 else 4300) * (0.85 + 0.4 * r.random())
        f = f0 * (1 + (r.random() - 0.4) * 0.5 * t / d + 0.05 * np.sin(2 * np.pi * (28 + 20 * r.random()) * t))
        put(out, np.sin(2 * np.pi * np.cumsum(f) / SR) * np.sin(np.pi * t / d) ** 1.4, at, 0.5 + 0.5 * r.random())
        at += d + 0.03 + 0.10 * r.random()
        if at > 1.4:
            break
    return out


@sound("air_meadow")
def air_meadow(_):
    sec = 27.0
    r = rng(300)
    x = gusts(sec, 301, 180, 2600, 0.5) * 0.35
    x += gusts(sec, 305, 2200, 8000, 0.9, 0.21) * 0.10  # leaves
    birds = np.zeros_like(x)
    for k in range(17):
        spread(birds, chirps(k % 2, 310 + k), r.random() * 24, r.random(), 0.05 + 0.10 * r.random())
    x += wet(birds, OPEN, 0.03)[: len(x)]
    return loop(x, 3.0)


@sound("air_frost")
def air_frost(_):
    sec = 27.0
    r = rng(330)
    t = t_of(sec)
    x = gusts(sec, 331, 140, 1800, 0.8, 0.13) * 0.55
    # Wind whistling round an edge.
    for c, f0 in ((0, 610), (1, 760)):
        lfo = 0.5 + 0.5 * np.sin(2 * np.pi * 0.074 * t + c * 2)
        w = band(noise(sec, 335 + c), f0 * 0.93, f0 * 1.07) * lfo**3
        x[:, c] += w * 1.3
    far = np.zeros_like(x)
    for k in range(9):  # ice settling
        f = 700 + 1500 * r.random()
        spread(far, modes(1.0, [(f, 1, 0.12), (f * 1.7, 0.6, 0.08), (f * 2.9, 0.4, 0.04)], 340 + k), r.random() * 24, r.random(), 0.08)
    x += wet(far, OPEN, 0.05)[: len(x)]
    return loop(x, 3.0)


@sound("air_ember")
def air_ember(_):
    sec = 27.0
    r = rng(350)
    n = int(sec * SR)
    x = gusts(sec, 351, 45, 420, 0.7, 0.11) * 1.1
    spit = np.stack([(rng(355 + c).random(n) > 0.99985) * rng(357 + c).standard_normal(n) * 16 for c in (0, 1)], 1)
    x += band(spit, 700, 7000) * 0.35
    x += gusts(sec, 360, 900, 4200, 0.8, 0.19) * 0.08
    far = np.zeros_like(x)
    for k in range(5):
        spread(far, thump(38, 2.0, 0.6) + band(noise(2.0, 365 + k), 30, 130) * decay(2.0, 0.5, 0.1) * 2, r.random() * 23, r.random(), 0.45)
    x += wet(far, OPEN, 0.02)[: len(x)]
    return loop(x, 3.0)


@sound("falls")
def falls(_):
    sec = 9.0
    x = gusts(sec, 370, 260, 5200, 0.12, 0.4) * 0.7
    for c in (0, 1):
        x[:, c] += bubbles(sec, 700, 375 + c, 350, 1900) * 0.13
        x[:, c] += band(noise(sec, 378 + c), 90, 320) * 0.7
    return loop(x, 1.0)


@sound("lava")
def lava(_):
    sec = 11.0
    x = gusts(sec, 380, 35, 260, 0.5, 0.3) * 1.3
    for c in (0, 1):
        x[:, c] += bubbles(sec, 60, 385 + c, 55, 230) * 0.9
        x[:, c] += band(noise(sec, 388 + c), 2500, 9000) * 0.05
    return loop(x, 1.0)


@sound("pen", 3)
def pen(i):
    """A nib dragged over rough paper, ending in a wet dab."""
    sec = 0.42
    r = rng(400 + i)
    n = int(sec * SR)
    grain = np.interp(np.arange(n), np.linspace(0, n, 60), r.uniform(0.25, 1.0, 60))
    out = np.zeros(int(0.7 * SR))
    put(out, band(noise(sec, 401 + i), 1900 + 250 * i, 7800) * grain * decay(sec, 0.3, 0.02), 0, 0.8)
    put(out, band(noise(0.12, 405 + i), 300, 1500) * decay(0.12, 0.025, 0.004), 0.36, 0.6)
    return room(out, 0.006)


@sound("page", 3)
def page(i):
    """A page turned back."""
    out = np.zeros(int(0.4 * SR))
    put(out, band(noise(0.2, 410 + i), 900, 6500) * decay(0.2, 0.05, 0.05), 0, 0.7)
    put(out, band(noise(0.1, 415 + i), 400, 2600) * decay(0.1, 0.018, 0.002), 0.09, 0.9)
    return room(out, 0.006)


@sound("machine", 2)
def machine(i):
    """A heavy mechanism lets go and starts to move."""
    out = np.zeros(int(1.6 * SR))
    put(out, thump(64 + 6 * i, 0.5, 0.12), 0, 1.0)
    put(out, modes(0.9, [(310, 1, 0.16), (742, 0.6, 0.10), (1190, 0.4, 0.07), (1930, 0.25, 0.04)], 420 + i), 0.01, 0.35)
    for k in range(6):
        put(out, band(noise(0.06, 425 + k + 9 * i), 500, 3200) * decay(0.06, 0.012), 0.16 + 0.11 * k, 0.45 - 0.05 * k)
        put(out, thump(105, 0.1, 0.02), 0.16 + 0.11 * k, 0.35)
    return room(out, 0.02)


@sound("bloom")
def bloom(_):
    """Colour comes back: a rising run of small bells."""
    out = np.zeros(int(2.6 * SR))
    for k, f in enumerate((523.3, 659.3, 784.0, 1046.5, 1318.5)):
        put(out, modes(1.8, [(f, 1, 0.7), (f * 2.76, 0.35, 0.3), (f * 5.4, 0.12, 0.12)], 440 + k), 0.09 * k, 0.4)
    return room(out, 0.04)


# ---------- voices of the crew ----------


def swell(v, attack=0.08, fade=0.6):
    """Eases a voice in and lets it die away."""
    u = np.linspace(0, 1, len(v))
    return v * np.minimum(u / attack, 1) * np.minimum((1 - u) / fade, 1) ** 0.8


@sound("heave", 4)
def heave(i):
    """The little "hup!" of somebody putting their back into it."""
    b = [330, 385, 300, 430][i]
    sec = 0.24 + 0.02 * i
    vowel = [U_, O_, A, U_][i]
    v = voice(sec, [(0, b * 0.92), (0.25, b * 1.22), (1, b * 0.72)], [(0, vowel), (1, U_)], 500 + i, 0.12, 0.8)
    out = np.zeros(int(0.5 * SR))
    put(out, swell(v, 0.05, 0.7), 0.02)
    put(out, band(noise(0.09, 505 + i), 900, 4200) * decay(0.09, 0.02, 0.012), 0, 0.5)  # breath let go
    return room(out, 0.012)


@sound("phew", 3)
def phew(i):
    """Job done: a long breath out through pursed lips, with a falling "whew" inside it."""
    sec = 0.85 + 0.08 * i
    t = t_of(sec)
    b = 520 - 45 * i
    v = swell(voice(sec, [(0, b * 0.8), (0.18, b * 1.35), (1, b * 0.55)], [(0, U_), (0.3, I_), (1, U_)], 510 + i, 0.03), 0.12, 0.8)
    air = band(noise(sec, 515 + i), 700, 3400) * np.minimum(t / 0.09, 1) * np.exp(-t / 0.32)
    out = np.zeros(int((sec + 0.3) * SR))
    put(out, v, 0, 0.55)
    put(out, air / np.abs(air).max(), 0, 1.6)
    return room(out, 0.014)


@sound("tired", 4)
def tired(i):
    """Worn out and going nowhere: a breath in, then a drooping "ohhh"."""
    sec = 0.95 + 0.10 * i
    b = [400, 350, 450, 375][i]
    out = np.zeros(int((sec + 0.75) * SR))
    t = t_of(0.34)
    put(out, band(noise(0.34, 520 + i), 1100, 4600) * np.sin(np.pi * t / 0.34) ** 1.5, 0, 0.9)
    fall = [(0, b), (0.12, b * 1.16), (0.55, b * 0.86), (1, b * 0.58)]
    v = voice(sec, fall, [(0, A if i % 2 else O_), (0.5, O_), (1, U_)], 525 + i, 0.16, 0.5)
    put(out, swell(v, 0.12, 0.75), 0.38, 1.0)
    return room(out, 0.014)


@sound("halt", 2)
def halt(i):
    """A guard's whistle: two short blasts with a rolling pea."""
    out = np.zeros(int(0.75 * SR))
    for at, d in ((0, 0.11), (0.17, 0.26)):
        t = t_of(d)
        f = (2150 + 130 * i) * (1 + 0.035 * np.sin(2 * np.pi * 34 * t))
        ph = 2 * np.pi * np.cumsum(f) / SR
        blow = (np.sin(ph) + 0.35 * np.sin(2 * ph)) * (0.72 + 0.28 * np.sin(2 * np.pi * 34 * t + 1))
        blow += band(noise(d, 530 + i), 1800, 6000) * 0.10
        put(out, blow * np.minimum(t / 0.012, 1) * np.minimum((d - t) / 0.03, 1), at, 0.8)
    return room(out, 0.02)


@sound("empty", 2)
def empty(i):
    """The last plank is used up: a knock on an empty box, twice."""
    out = np.zeros(int(0.8 * SR))
    for k, at in enumerate((0, 0.15)):
        hollow = [(430 + 40 * i - 60 * k, 1, 0.06), (905, 0.6, 0.035), (1520, 0.4, 0.02), (2300, 0.2, 0.012)]
        put(out, modes(0.4, hollow, 540 + i + 3 * k, 0.02), at, 1.0)
        put(out, band(noise(0.02, 545 + k), 1200, 6000) * decay(0.02, 0.003, 0.0004), at, 0.6)
    return room(out, 0.022)


@sound("creak", 3)
def creak(i):
    """Rope taking weight: fibres slipping in little jerks."""
    sec = 0.42 + 0.05 * i
    n = int(sec * SR)
    out = np.zeros(int((sec + 0.2) * SR))
    r = rng(550 + i)
    at = 0.0
    while at < sec * 0.92:
        u = at / sec
        f = (620 + 90 * i) * (1 + 0.5 * u)
        put(out, modes(0.05, [(f, 1, 0.009), (f * 2.1, 0.7, 0.007), (f * 3.7, 0.4, 0.004)], int(r.integers(1 << 30)), 0.03), at, np.sin(np.pi * u) ** 0.7 + 0.05)
        at += 0.017 - 0.008 * np.sin(np.pi * u) + 0.002 * r.random()
    put(out, band(noise(sec, 555 + i), 1500, 5500) * np.sin(np.pi * np.arange(n) / n) ** 2, 0, 0.12)
    return room(out, 0.012)


LOOPS = {"drill", "fuse", "flutter", "air_meadow", "air_frost", "air_ember", "falls", "lava"}

# The sounds of work carry the game, so they are pressed together to be heard over the music,
# also from the small speaker of a phone.
PRESS = {"pick": 2.6, "crumble": 2.2, "hammer": 2.6, "plank": 2.2, "axe": 2.8, "chute": 2.2, "creak": 2.2, "empty": 1.8, "phew": 1.6, "tired": 1.4, "heave": 1.6}

if __name__ == "__main__":
    for name in sys.argv[1:] or JOBS:
        fn, takes = JOBS[name]
        for i in range(takes):
            if name in LOOPS:
                # Even loudness across loops; rare loud crackles are rounded off.
                x = fn(0)
                x = np.tanh(x * 0.11 / np.sqrt(np.mean(x**2)))
                save(name, x, peak=np.abs(x).max(), quality=3, trim=False)
            else:
                x = fn(i)
                if name in PRESS:
                    x = soft(x / np.abs(x).max(), PRESS[name])
                save(f"{name}{i}", x)
        print(name, flush=True)
