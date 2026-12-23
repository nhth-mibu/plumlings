"""Shared building blocks for the sound bakes: filters, physical-model strings, bars, winds, a hall."""
import subprocess
from pathlib import Path

import numpy as np
from scipy.signal import butter, fftconvolve, sosfilt

SR = 44100
OUT = Path(__file__).resolve().parents[2] / "assets/audio"


def rng(seed):
    return np.random.default_rng(seed)


def t_of(sec):
    return np.arange(int(sec * SR)) / SR


def noise(sec, seed=0):
    return rng(seed).standard_normal(int(sec * SR))


def band(x, lo=None, hi=None, order=2):
    if lo and hi:
        s = butter(order, [lo, min(hi, SR * 0.49)], "band", fs=SR, output="sos")
    elif lo:
        s = butter(order, lo, "high", fs=SR, output="sos")
    else:
        s = butter(order, min(hi, SR * 0.49), "low", fs=SR, output="sos")
    return sosfilt(s, x, axis=0)


def decay(sec, tau, attack=0.001):
    t = t_of(sec)
    return np.minimum(t / attack, 1) * np.exp(-t / tau)


def put(dst, src, at, gain=1.0):
    i = int(at * SR)
    if i < 0:
        src, i = src[-i:], 0
    n = min(len(src), len(dst) - i)
    if n > 0:
        dst[i : i + n] += src[:n] * gain
    return dst


def modes(sec, parts, seed=0, jitter=0.0):
    """Struck object: (frequency, level, decay) for each way it rings."""
    t = t_of(sec)
    r = rng(seed)
    out = np.zeros_like(t)
    for f, a, tau in parts:
        f = f * (1 + jitter * r.standard_normal())
        if f < SR * 0.45:
            out += a * np.sin(2 * np.pi * f * t + r.random() * 6.28) * np.exp(-t / tau)
    return out * np.minimum(t / 0.0006, 1)


def hall(sec=1.8, bright=5200.0, seed=5, early=0.012):
    """A stereo room response: a few early echoes, then a tail that darkens."""
    n = int(sec * SR)
    t = np.arange(n) / SR
    ir = np.stack([rng(seed + c).standard_normal(n) for c in (0, 1)], 1) * np.exp(-t * 6.9 / sec)[:, None]
    dark = band(ir, hi=1400)
    k = np.exp(-t * 3.5 / sec)[:, None]
    ir = band(ir, hi=bright) * k + dark * (1 - k)
    ir[: int(early * SR)] = 0
    r = rng(seed + 9)
    for i in range(9):
        d = int((early * 0.4 + 0.045 * r.random()) * SR)
        ir[d, i % 2] += 5.0 * (1 - i / 11)
    ir = band(ir, lo=120)
    return ir / np.sqrt((ir**2).sum(0).mean())


def wet(x, ir, amount):
    """Dry plus room; mono in, stereo out."""
    if x.ndim == 1:
        x = np.stack([x, x], 1)
    tail = np.stack([fftconvolve(x[:, c], ir[:, c]) for c in (0, 1)], 1)
    out = tail * amount
    out[: len(x)] += x
    return out


def loop(x, fade):
    """Makes a seamless loop by folding the end over the beginning."""
    n = int(fade * SR)
    k = np.sin(np.linspace(0, np.pi / 2, n))
    k = k[:, None] if x.ndim == 2 else k
    head = x[:n] * k + x[-n:] * np.sqrt(1 - k**2)
    return np.concatenate([head, x[n:-n]])


def soft(x, drive=1.0):
    return np.tanh(x * drive) / np.tanh(drive)


def save(name, x, peak=0.89, quality=4, trim=True):
    x = np.asarray(x, np.float64)
    if trim and x.ndim == 1:
        k = np.nonzero(np.abs(x) > np.abs(x).max() * 0.0012)[0]
        assert len(k), f"{name} is silent"
        x = x[: k[-1] + 1].copy()
        n = min(len(x), 400)
        x[-n:] *= np.linspace(1, 0, n)
    x = x / max(np.abs(x).max(), 1e-9) * peak
    OUT.mkdir(parents=True, exist_ok=True)
    pcm = (np.clip(x, -1, 1) * 32767).astype("<i2").tobytes()
    ch = 1 if x.ndim == 1 else 2
    cmd = ["ffmpeg", "-v", "error", "-y", "-f", "s16le", "-ar", str(SR), "-ac", str(ch), "-i", "-",
           "-c:a", "libvorbis", "-q:a", str(quality), "-map_metadata", "-1", "-bitexact", str(OUT / f"{name}.ogg")]
    subprocess.run(cmd, input=pcm, check=True)


# ---------- instruments: note(freq, seconds, loudness 0..1) -> mono ----------


def pluck(f, sec, vel=0.8, tau=1.2, bright=0.5, pick=0.13, body=((190, 0.4), (410, 0.25)), bend=0.0, seed=0):
    """Plucked string: partials with stiffness, a pick position and a wooden body."""
    t = t_of(sec)
    r = rng(int(f * 10) + seed)
    out = np.zeros_like(t)
    glide = 1 + bend * np.exp(-t / 0.05)
    ph = 2 * np.pi * np.cumsum(f * glide) / SR
    for k in range(1, 40):
        fk = f * k * np.sqrt(1 + 0.00009 * k * k)
        if fk > 11000:
            break
        a = abs(np.sin(np.pi * k * pick)) / k ** (2.0 - bright * (0.6 + 0.5 * vel))
        out += a * np.sin(ph * fk / f + r.random() * 0.6) * np.exp(-t * (1 + 0.32 * (k - 1) ** 0.9) / tau)
    click = band(noise(min(sec, 0.03), int(f)), 900, 6000) * decay(min(sec, 0.03), 0.005)
    out[: len(click)] += click * 0.10 * vel
    for bf, g in body:
        out += g * band(out, bf * 0.8, bf * 1.25)
    return out * vel * np.minimum(t / 0.0012, 1) * np.minimum((sec - t) / 0.04, 1).clip(0, 1)


def reed(f, sec, vel=0.8, detune=0.0035, seed=0, voices=2):
    """Accordion: beating pairs of free reeds pushed by a bellows."""
    t = t_of(sec + 0.12)
    env = np.minimum(t / 0.045, 1) * np.clip((sec + 0.12 - t) / 0.12, 0, 1)
    env *= 0.9 + 0.1 * np.sin(2 * np.pi * 0.6 * t + f)
    out = np.zeros_like(t)
    for v in range(voices):
        fv = f * (1 + detune * (v - (voices - 1) / 2) * 2)
        for k in range(1, 26):
            if fv * k > 9500:
                break
            a = (1.0 if k % 2 else 0.72) / k**1.25 * (1 + 0.8 * np.exp(-(((fv * k - 1500) / 700) ** 2)))
            out += a * np.sin(2 * np.pi * fv * k * t + v * 1.3 + k * k * 0.4)
    return out * env * vel * 0.5


def bowed(f, sec, vel=0.8, vib=0.006, rate=5.4, slide=0.0, attack=0.09, nasal=1.0, breath=0.05, seed=0, spread=1):
    """Bowed string: slip-stick waveform through a resonant body, with a player's vibrato."""
    t = t_of(sec + 0.14)
    r = rng(int(f * 7) + seed)
    env = np.minimum(t / attack, 1) ** 0.8 * np.clip((sec + 0.14 - t) / 0.16, 0, 1) ** 1.3
    out = np.zeros_like(t)
    for v in range(spread):
        d = 1 + (r.random() - 0.5) * 0.007 * (spread > 1)
        depth = vib * np.clip((t - 0.12) / 0.25, 0, 1)
        fm = f * d * (1 + depth * np.sin(2 * np.pi * rate * (1 + 0.06 * v) * t + r.random() * 6) - slide * np.exp(-t / 0.045))
        ph = 2 * np.pi * np.cumsum(fm) / SR + r.random() * 6
        for k in range(1, 32):
            if f * k > 9000:
                break
            fk = f * k
            form = 0.5 + nasal * (np.exp(-(((fk - 900) / 350) ** 2)) + 0.8 * np.exp(-(((fk - 2700) / 800) ** 2))) + 0.6 * np.exp(-(((fk - 440) / 160) ** 2))
            out += form / k**1.15 * np.sin(ph * k)
    hiss = band(r.standard_normal(len(t)), 1800, 7000) * breath
    return (out / spread**0.6 * 0.42 + hiss * env) * env * vel


def flute(f, sec, vel=0.8, breath=0.16, vib=0.005, rate=4.8, slide=0.0, attack=0.06, buzz=0.0, seed=0):
    """Bamboo flute: nearly pure tone wrapped in breath, with an optional membrane buzz."""
    t = t_of(sec + 0.1)
    r = rng(int(f * 5) + seed)
    env = np.minimum(t / attack, 1) * np.clip((sec + 0.1 - t) / 0.12, 0, 1)
    fm = f * (1 + vib * np.clip((t - 0.15) / 0.3, 0, 1) * np.sin(2 * np.pi * rate * t) - slide * np.exp(-t / 0.05))
    ph = 2 * np.pi * np.cumsum(fm) / SR
    trem = 1 + 0.12 * np.clip((t - 0.15) / 0.3, 0, 1) * np.sin(2 * np.pi * rate * t + 0.6)
    out = np.sin(ph) + 0.34 * np.sin(2 * ph + 0.4) + 0.16 * np.sin(3 * ph + 1) + 0.05 * np.sin(4 * ph)
    if buzz:
        for k in range(4, 14):
            if f * k < 10000:
                out += buzz * 0.5 / k**0.6 * np.sin(k * ph + k)
    air = band(r.standard_normal(len(t)), max(f * 0.7, 200), min(f * 3.2, 9000))
    chiff = 1 + 2.5 * np.exp(-t / 0.03)
    return (out * trem * 0.5 + air * breath * chiff) * env * vel


def bell(f, sec, vel=0.8, tau=1.6, kind="glock", seed=0):
    parts = {
        "glock": [(1, 1, 1), (2.76, 0.45, 0.45), (5.4, 0.22, 0.2), (8.93, 0.08, 0.1)],
        "church": [(0.5, 0.7, 2.2), (1, 0.8, 1.4), (1.2, 0.55, 1.1), (1.5, 0.3, 0.8), (2, 0.75, 0.9), (2.67, 0.3, 0.5), (3.0, 0.25, 0.4), (4.1, 0.18, 0.25)],
        "bamboo": [(1, 1, 0.16), (2.9, 0.3, 0.06), (5.1, 0.14, 0.03)],
        "gong": [(1, 1, 2.0), (1.48, 0.7, 1.7), (1.93, 0.6, 1.3), (2.51, 0.5, 1.0), (3.17, 0.4, 0.7), (4.3, 0.3, 0.5), (5.9, 0.2, 0.3)],
    }[kind]
    x = modes(sec, [(f * m, a, tau * d) for m, a, d in parts], seed + int(f), 0.0008)
    n = min(len(x), int(0.02 * SR))
    x[:n] += noise(0.02, seed)[:n] * decay(0.02, 0.003)[:n] * 0.15
    return x * vel * 0.5


def pad(f, sec, vel=0.5, seed=0):
    """Hushed string section, for harmony under the tune."""
    x = bowed(f, sec, vel, vib=0.004, attack=min(0.7, sec * 0.4), nasal=0.15, breath=0.02, spread=3, seed=seed)
    return band(x, hi=1700)


def drum(f, sec=0.6, vel=0.8, tau=0.22, snap=0.3, drop=0.35, seed=0):
    t = t_of(sec)
    ph = 2 * np.pi * np.cumsum(f * (1 + drop * np.exp(-t / 0.028))) / SR
    x = np.sin(ph) * np.exp(-t / tau) + 0.35 * np.sin(1.59 * ph) * np.exp(-t / (tau * 0.4)) + 0.2 * np.sin(2.14 * ph) * np.exp(-t / (tau * 0.25))
    x += snap * band(noise(sec, seed + int(f)), 500, 5000) * np.exp(-t / 0.012)
    return x * vel * np.minimum(t / 0.0008, 1)


def shaker(sec=0.12, vel=0.4, lo=4500, tau=0.03, seed=0):
    return band(noise(sec, seed), lo, 14000) * decay(sec, tau, 0.006) * vel


