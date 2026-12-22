"""Performs the nine pieces of city music: traditional tunes, newly arranged for synthesized instruments.

Tune sources (all old enough to be in the public domain; the arrangements are this project's own):
  paris       Au clair de la lune, French, 18th century, set as a musette waltz
  london      Greensleeves, English, 16th century, with the Westminster Quarters (1793)
  rome        Santa Lucia, Neapolitan, published by Teodoro Cottrau in 1849
  copenhagen  Det var en loerdag aften, Danish folk song
  tokyo       Sakura Sakura, Japanese, Edo period
  seoul       Arirang, Korean folk song
  istanbul    Uskudar'a gider iken (Katibim), Istanbul folk song
  shanghai    Mo Li Hua (Jasmine Flower), Jiangnan folk song, 18th century
  hanoi       Trong com, northern Vietnamese folk song

Each piece is saved as three layers of the same length, which the game brings in one by one as a
city gets its colour back: 0 the accompaniment, 1 the tune, 2 the second voices.

Usage: python tools/bake/music.py [city ...]     (needs numpy, scipy and ffmpeg)
"""
import sys
from multiprocessing import Pool

import numpy as np
from scipy.signal import fftconvolve

from synth import SR, band, bell, bowed, drum, flute, hall, modes, pad, pluck, reed, rng, save, shaker, soft

NAMES = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def midi(n):
    """'C#4' -> 61"""
    acc = n.count("#") - n[1:].count("b")
    return 12 * (int(n[-1]) + 1) + NAMES[n[0]] + acc


def hz(m):
    return 440.0 * 2 ** ((m - 69) / 12)


def tune(text, shift=0):
    """'G4:1.5 -:1 C5:.5' -> [(midi or None, beats)]"""
    out = []
    for tok in text.replace("|", " ").split():
        n, d = tok.split(":")
        out.append((None if n == "-" else midi(n) + shift, float(d)))
    return out


def beats(notes):
    return sum(d for _, d in notes)


class Piece:
    def __init__(self, bpm, length, room=2.2, wet=0.012, bright=5000, seed=1):
        self.beat = 60 / bpm
        self.n = int(length * self.beat * SR)
        self.dry = np.zeros((3, self.n, 2))
        self.send = np.zeros((3, self.n, 2))
        self.layer = 0
        self.sung = set()
        self.ir = hall(room, bright, 11, 0.018)
        self.wet = wet
        self.r = rng(seed)

    def at(self, x, beat, pan=0.5, gain=1.0, send=1.0, sec=0.0):
        """Adds a sound; whatever rings past the end wraps to the start, so the loop has no seam."""
        i = int((beat * self.beat + sec) * SR) % self.n
        while len(x):
            m = min(len(x), self.n - i)
            for c, g in ((0, np.cos(pan * np.pi / 2)), (1, np.sin(pan * np.pi / 2))):
                self.dry[self.layer, i : i + m, c] += x[:m] * gain * g * 1.3
                self.send[self.layer, i : i + m, c] += x[:m] * gain * send * (0.7 + 0.3 * g)
            x, i = x[m:], 0

    def line(self, inst, notes, start, pan=0.5, gain=1.0, send=1.0, hold=1.0, human=0.010, grace=0.0, dyn=0.12, octave=0, **kw):
        """Plays a tune with small timing and loudness differences, phrased towards the long notes."""
        b = start
        prev = None
        # The first voice of a verse carries the tune; those that join it are second voices.
        self.layer = 2 if start in self.sung else 1
        self.sung.add(start)
        for m, d in notes:
            if m is not None:
                m += 12 * octave
                vel = np.clip(0.72 + dyn * np.sin(b * 0.8) + 0.06 * min(d, 2) + 0.05 * self.r.standard_normal(), 0.35, 1.0)
                late = self.r.standard_normal() * human
                if grace and prev is not None and prev != m and d >= 1 and self.r.random() < grace:
                    step = 2 if prev > m else -2
                    self.at(inst(hz(m + step), 0.09, vel=vel * 0.7, **kw), b, pan, gain, send, late - 0.07)
                self.at(inst(hz(m), max(d * hold * self.beat, 0.08), vel=vel, **kw), b, pan, gain, send, late)
            prev = m
            b += d
        self.layer = 0
        return b

    def chord(self, inst, notes, b, dur, pan=0.5, gain=1.0, roll=0.0, send=1.0, **kw):
        for i, n in enumerate(notes.split() if isinstance(notes, str) else notes):
            m = midi(n) if isinstance(n, str) else n
            self.at(inst(hz(m), dur * self.beat, vel=0.7 + 0.08 * self.r.standard_normal(), **kw), b, pan + 0.05 * (i % 3 - 1), gain, send, i * roll + self.r.random() * 0.006)

    def finish(self, name):
        layers = []
        for dry, send in zip(self.dry, self.send):
            tail = np.zeros_like(send)
            for c in (0, 1):
                w = fftconvolve(send[:, c], self.ir[:, c])
                for k in range(0, len(w), self.n):
                    part = w[k : k + self.n]
                    tail[: len(part), c] += part
            x = dry + tail * self.wet * 3
            # Two copies, so the filter has settled by the time the part that is kept begins.
            layers.append(band(np.concatenate([x, x]), lo=38)[self.n :])
        # One gain for all, so the layers add up to the balanced mix.
        gain = 0.12 / np.sqrt((sum(layers) ** 2).mean())
        for i, x in enumerate(layers):
            x = soft(x * gain, 0.9)
            save(f"music_{name}{i}", x, peak=min(np.abs(x).max(), 0.92), quality=2.5, trim=False)
        print(name, f"{self.n / SR:.0f}s", flush=True)


def warm(f, sec, vel=0.8):
    return pluck(f, sec + 0.25, vel, tau=1.1, bright=0.35, body=((110, 0.5), (220, 0.35)))


def bass(f, sec, vel=0.8):
    return pluck(f, sec + 0.2, vel, tau=0.8, bright=0.15, pick=0.3, body=((90, 0.6),))


def harp(f, sec, vel=0.8):
    return pluck(f, max(sec, 1.8), vel, tau=1.9, bright=0.3, pick=0.4, body=((230, 0.3),))


# ---------- the cities ----------


def paris():
    a = tune("C5:2 C5:1 | C5:2 D5:1 | E5:3 | D5:3 | C5:2 E5:1 | D5:2 D5:1 | C5:3 | C5:3")
    b = tune("D5:2 D5:1 | D5:2 D5:1 | A4:3 | A4:3 | D5:2 C5:1 | B4:2 A4:1 | G4:3 | G4:3")
    # Musette variation: running quavers around the same tune.
    v = tune("C5:.5 B4:.5 C5:.5 E5:.5 G5:1 | C5:.5 B4:.5 C5:.5 E5:.5 D5:1 | E5:.5 D#5:.5 E5:.5 G5:.5 C6:1 | D5:.5 C#5:.5 D5:.5 G5:.5 B5:1 |"
             "C5:.5 D5:.5 E5:.5 G5:.5 E5:1 | D5:.5 E5:.5 F5:.5 E5:.5 D5:1 | C5:.5 E5:.5 G5:.5 E5:.5 C6:1 | C5:2 -:1")
    ch = {"C": ("C3", "E4 G4 C5"), "G": ("G2", "F4 G4 B4"), "F": ("F2", "F4 A4 C5"), "D": ("D3", "F#4 A4 C5"), "Am": ("A2", "E4 A4 C5")}
    ca, cb = ["C", "C", "C", "G", "Am", "G", "C", "C"], ["G", "G", "D", "D", "G", "D", "G", "G"]
    form = [(a, ca), (a, ca), (b, cb), (a, ca), (v, ca), (v, ca), (b, cb), (v, ca)]
    p = Piece(152, 24 * len(form), 1.6, 0.010)
    for i, (mel, cs) in enumerate(form):
        s = i * 24
        p.line(reed, mel, s, 0.42, 0.50, hold=0.92, grace=0.25)
        if i in (1, 3, 6):
            p.line(reed, [(None if m is None else m - (4 if m % 12 in (4, 11, 9) else 3), d) for m, d in mel], s, 0.58, 0.22, hold=0.92)
        if i >= 4:
            p.line(lambda f, sec, vel=0.8: bowed(f, sec, vel, slide=0.02), a if mel is v else b, s, 0.68, 0.17, octave=0)
        for k, c in enumerate(cs):
            lo, hi = ch[c]
            p.chord(bass, lo if k % 2 == 0 else [midi(lo) + (7 if c != "G" else -5 + 12)], s + k * 3, 1.0, 0.5, 0.75)
            for q in (1, 2):
                p.chord(warm, hi, s + k * 3 + q, 0.45, 0.30, 0.20, 0.008)
                p.at(shaker(0.1, 0.16, 5000, 0.02, k * 3 + q), s + k * 3 + q, 0.65, 0.5)
    p.finish("paris")


def london():
    a1 = tune("A4:1 | C5:2 D5:1 E5:1.5 F5:.5 E5:1 | D5:2 B4:1 G4:1.5 A4:.5 B4:1 | C5:2 A4:1 A4:1.5 G#4:.5 A4:1 | B4:2 G#4:1 E4:2 A4:1 |"
              "C5:2 D5:1 E5:1.5 F5:.5 E5:1 | D5:2 B4:1 G4:1.5 A4:.5 B4:1 | C5:1.5 B4:.5 A4:1 G#4:1.5 F#4:.5 G#4:1 | A4:3 A4:2")
    a2 = tune("-:1 | G5:3 G5:1.5 F#5:.5 E5:1 | D5:2 B4:1 G4:1.5 A4:.5 B4:1 | C5:2 A4:1 A4:1.5 G#4:.5 A4:1 | B4:2 G#4:1 E4:3 |"
              "G5:3 G5:1.5 F#5:.5 E5:1 | D5:2 B4:1 G4:1.5 A4:.5 B4:1 | C5:1.5 B4:.5 A4:1 G#4:1.5 F#4:.5 G#4:1 | A4:3 A4:2")
    arp = {"Am": "A2 E3 A3 C4 E4 A4", "G": "G2 D3 G3 B3 D4 G4", "F": "F2 C3 F3 A3 C4 F4", "E": "E2 B2 E3 G#3 B3 E4", "C": "C3 G3 C4 E4 G4 C5"}
    c1, c2 = ["Am", "G", "Am", "E", "Am", "G", "E", "Am"], ["C", "G", "F", "E", "C", "G", "E", "Am"]
    p = Piece(168, 12 + 48 * 4 + 12, 2.8, 0.013, 4200)
    # Westminster Quarters from the clock tower.
    for i, n in enumerate(("G#4", "F#4", "E4", "B3", "E4", "G#4", "F#4", "B3")):
        p.at(bell(hz(midi(n)), 5.0, 0.8, 1.7, "church"), i * 1.35 + (1.2 if i > 3 else 0), 0.35, 0.34, 2.2)
    lute = lambda f, sec, vel=0.8: pluck(f, max(sec, 1.2), vel, 1.5, 0.55, 0.18)
    string = lambda f, sec, vel=0.8: bowed(f, sec, vel, vib=0.005, nasal=0.6, slide=0.01)
    for i, (mel, cs) in enumerate(((a1, c1), (a2, c2), (a1, c1), (a2, c2))):
        s = 12 + i * 48
        if i < 2:
            p.line(lute, mel, s - 1, 0.45, 0.62, grace=0.2)
        else:
            p.line(string, mel, s - 1, 0.42, 0.42, 1.4, grace=0.2)
            p.line(lute, mel, s - 1, 0.62, 0.28, octave=-1)
        if i in (1, 3):
            p.line(lambda f, sec, vel=0.8: flute(f, sec, vel, 0.08), mel, s - 1, 0.62, 0.20, 1.4)
        for k, c in enumerate(cs):
            ns = arp[c].split()
            for q in range(6):
                p.at(harp(hz(midi(ns[q if k % 2 == 0 else [0, 2, 3, 5, 4, 3][q]])), 2.0, 0.6), s + k * 6 + q, 0.62 - 0.04 * q, 0.30)
            if i >= 1:
                for n in (ns[2], ns[3], ns[4]):
                    p.at(pad(hz(midi(n)), 6 * p.beat, 0.6, k), s + k * 6, 0.5, 0.16 + 0.05 * (i > 1), 1.3)
    p.finish("london")


def rome():
    v = tune("G4:1 G4:1 C5:1 | C5:1.5 B4:.5 B4:1 | F4:1 F4:1 A4:1 | A4:1.5 G4:.5 G4:1 | E4:1 A4:1 G4:1 | G4:1 F#4:.5 F4:1.5 | F4:1 E4:1 D4:1 | A4:1 G4:2")
    v2 = v[:-5] + tune("F4:1 E4:1 D4:1 | D4:1 C4:2")
    c = tune("E5:1 D5:1 C5:1 | B4:1 A4:1 D5:1 | D5:1 C5:1 A4:1 | A4:1 G4:1 C5:1 | E5:1.5 C5:.5 C5:1 | G4:2 G4:1 | E4:1.5 F4:.5 D5:1 | D5:3 |"
             "D5:1.5 A4:.5 B4:1 | D5:1 C5:2")
    c2 = c[:-5] + tune("D5:1.5 E5:.5 D5:1 | D5:1 C5:2")
    ch = {"C": ("C3", "G3 C4 E4"), "G": ("G2", "G3 B3 F4"), "F": ("F2", "A3 C4 F4"), "D": ("D3", "A3 D4 F4")}
    cv, cc = ["C", "G", "G", "C", "C", "D", "G", "C"], ["C", "D", "F", "C", "C", "C", "G", "G", "G", "C"]
    form = [(v, cv), (v2, cv), (c, cc), (c2, cc)] * 2
    p = Piece(112, sum(3 * len(x[1]) for x in form), 2.0, 0.011)

    def mandolin(f, sec, vel=0.8):
        """Paired strings, tremolo on anything long."""
        n = max(1, int(round(sec / 0.088))) if sec > 0.4 else 1
        out = np.zeros(int((sec + 0.5) * SR))
        for i in range(n):
            x = pluck(f * (1 + 0.0012 * (-1) ** i), 0.45, vel * (0.62 + 0.38 * np.sin(np.pi * (i + 0.6) / (n + 0.4))) if n > 1 else vel, 0.28, 0.75, 0.11, ((420, 0.35),), seed=i)
            j = int(i * 0.088 * SR)
            out[j : j + len(x)] += x[: len(out) - j]
        return out

    s = 0
    for i, (mel, cs) in enumerate(form):
        p.line(mandolin, mel, s, 0.40, 0.55)
        if i in (2, 3, 6, 7):
            p.line(mandolin, [(m - (3 if m % 12 in (0, 5, 7) else 4), d) for m, d in mel], s, 0.62, 0.26)
        if i >= 4:
            p.line(lambda f, sec, vel=0.8: bowed(f, sec, vel, vib=0.009, slide=0.02), mel, s, 0.60, 0.22, 1.3, octave=-1 if i < 6 else 0)
        for k, name in enumerate(cs):
            lo, hi = ch[name]
            p.chord(bass, [midi(lo) + (7 if k % 2 and name != "G" else 0)], s + 3 * k, 1.4, 0.5, 0.62)
            for q in (1, 2):
                p.chord(warm, hi, s + 3 * k + q, 0.8, 0.66, 0.26, 0.014)
            if i >= 2:
                for q in range(3):
                    p.at(shaker(0.12, 0.22 if q == 0 else 0.13, 6500, 0.03, q), s + 3 * k + q, 0.3, 0.4)
        s += 3 * len(cs)
    p.finish("rome")


def copenhagen():
    a = tune("C4:.5 | F4:.5 F4:.5 C4:.5 C4:.5 | A4:1 F4:.5 A4:.5 | G4:.5 E4:.5 C4:.5 E4:.5 | F4:1 -:.5")
    b = tune("A4:.5 | A4:.5 A4:.5 C5:.5 A4:.5 | G4:.5 G4:.5 C5:.5 G4:.5 | F4:.5 F4:.5 D5:.5 D5:.5 | C5:1 -:.5")
    b2 = tune("Bb4:.5 | A4:.5 C5:.5 F4:.5 A4:.5 | G4:.5 Bb4:.5 E4:.5 G4:.5 | F4:.5 A4:.5 G4:.5 E4:.5 | F4:1 -:.5")
    ch = {"F": ("F2", "A3 C4 F4"), "C": ("C2", "G3 Bb3 E4"), "Bb": ("Bb1", "Bb3 D4 F4"), "G": ("G2", "G3 B3 F4"), "Dm": ("D2", "A3 D4 F4")}
    ca, cb, cb2 = ["F", "F", "C", "F"], ["F", "C", "G", "C"], ["F", "C", "C", "F"]
    form = [(a, ca), (a, ca), (b, cb), (b2, cb2)] * 4
    p = Piece(84, 8 * len(form), 2.0, 0.011, 4600)
    fiddle = lambda f, sec, vel=0.8: bowed(f, sec, vel, vib=0.004, nasal=0.9, attack=0.04, slide=0.015)
    for i, (mel, cs) in enumerate(form):
        s, rnd = i * 8, i // 4
        if rnd in (0, 2):
            p.line(lambda f, sec, vel=0.8: flute(f, sec, vel, 0.10, attack=0.035), mel, s - 0.5, 0.44, 0.40, 1.2, octave=1, hold=0.9, grace=0.3)
        if rnd in (1, 3):
            p.line(fiddle, mel, s - 0.5, 0.40, 0.42, octave=1, hold=0.95, grace=0.35)
        if rnd >= 2:
            p.line(fiddle, [(None if m is None else m - (3 if m % 12 in (0, 5, 10) else 4), d) for m, d in mel], s - 0.5, 0.64, 0.20, octave=1 if rnd == 3 else 0)
            p.line(lambda f, sec, vel=0.8: bell(f, max(sec, 0.9), vel * 0.7, 0.5), mel, s - 0.5, 0.7, 0.13, octave=2)
        for k, c in enumerate(cs):
            lo, hi = ch[c]
            p.chord(bass, [midi(lo) + 12], s + 2 * k, 0.8, 0.5, 0.60)
            p.chord(bass, [midi(lo) + (19 if c != "C" else 19)], s + 2 * k + 1, 0.6, 0.5, 0.42)
            for q in (0.5, 1.5):
                p.chord(warm, hi, s + 2 * k + q, 0.4, 0.33, 0.28, 0.01)
            if rnd:
                p.chord(lambda f, sec, vel=0.8: reed(f, sec, vel, 0.002), hi, s + 2 * k, 1.9, 0.66, 0.055)
                p.at(drum(82, 0.4, 0.7, 0.10, 0.2), s + 2 * k, 0.5, 0.35)
                p.at(shaker(0.1, 0.3, 3500, 0.02), s + 2 * k + 1, 0.55, 0.35)
    p.finish("copenhagen")


def koto(f, sec, vel=0.8):
    return pluck(f, max(sec, 1.6), vel, 1.3, 0.55, 0.09, ((260, 0.35), (520, 0.2)), bend=0.012)


def shaku(f, sec, vel=0.8):
    return flute(f, sec, vel, 0.30, 0.010, 4.2, 0.06, 0.10)


def tokyo():
    q = tune("A4:1 A4:1 B4:2 | A4:1 A4:1 B4:2 | A4:1 B4:1 C5:1 B4:1 | A4:1 B4:.5 A4:.5 F4:2 | E4:1 C4:1 E4:1 F4:1 | E4:1 E4:.5 C4:.5 B3:2 |"
             "A4:1 B4:1 C5:1 B4:1 | A4:1 B4:.5 A4:.5 F4:2 | E4:1 C4:1 E4:1 F4:1 | E4:1 E4:.5 C4:.5 B3:2 | A4:1 A4:1 B4:2 | A4:1 A4:1 B4:2 | E4:1 F4:1 B4:.5 A4:.5 F4:1 | E4:4")
    roots = ["A2 E3", "A2 E3", "F2 C3", "F2 C3", "A2 E3", "E2 B2", "F2 C3", "F2 C3", "A2 E3", "E2 B2", "A2 E3", "A2 E3", "D3 A3", "E2 B2"]
    n = 56
    p = Piece(76, 2 * n + 16, 3.4, 0.015, 3800)
    # A falling sweep over all strings opens each half.
    for s in (0, n + 8):
        for i, nn in enumerate("E6 C6 B5 A5 F5 E5 C5 B4 A4 F4 E4".split()):
            p.at(koto(hz(midi(nn)), 2.5, 0.55), s, 0.3 + 0.04 * i, 0.32, 1.3, 0.085 * i + 0.004 * i * i)
        p.at(modes(0.5, [(720, 1, 0.05), (1480, 0.5, 0.03), (2300, 0.3, 0.02)], 4), s + 5, 0.7, 0.35, 2)
        p.at(modes(0.5, [(720, 1, 0.05), (1480, 0.5, 0.03), (2300, 0.3, 0.02)], 4), s + 6.5, 0.7, 0.22, 2)
    for half, s in enumerate((8, n + 16)):
        if half == 0:
            p.line(koto, q, s, 0.42, 0.66, grace=0.35)
        else:
            p.line(shaku, q, s, 0.45, 0.42, 1.6, grace=0.4)
            p.line(koto, q, s, 0.62, 0.34, octave=-1)
        for k, ns in enumerate(roots):
            lo, hi = ns.split()
            p.at(koto(hz(midi(lo)), 3, 0.7), s + 4 * k, 0.6, 0.42)
            p.at(koto(hz(midi(hi)), 2.5, 0.6), s + 4 * k + 2, 0.6, 0.30)
            if half:
                for j, up in enumerate((0, 7, 12, 7)):
                    p.at(koto(hz(midi(lo) + 24 + up), 1.5, 0.45), s + 4 * k + j + 0.5, 0.75, 0.16)
                p.at(pad(hz(midi(lo) + 12), 4 * p.beat, 0.6, k), s + 4 * k, 0.5, 0.17, 1.4)
                p.at(pad(hz(midi(lo) + 19), 4 * p.beat, 0.5, k + 40), s + 4 * k, 0.5, 0.13, 1.4)
            if k % 4 == 0:
                p.at(drum(58, 1.4, 0.8, 0.45, 0.12), s + 4 * k, 0.5, 0.40, 1.6)
    p.finish("tokyo")


def seoul():
    a = tune("D4:1.5 E4:.5 D4:.5 E4:.5 | G4:1.5 A4:.5 G4:.5 A4:.5 | B4:1 A4:.33 B4:.33 A4:.34 G4:.5 E4:.5 | D4:1.5 E4:.5 D4:.5 E4:.5 |"
             "G4:1.5 A4:.5 G4:.5 A4:.5 | B4:.5 A4:.5 G4:.5 E4:.5 D4:.5 E4:.5 | G4:1.5 A4:.5 G4:1 | G4:3")
    b = tune("D5:2 D5:1 | D5:1 B4:1 A4:1 | B4:1 A4:.33 B4:.33 A4:.34 G4:.5 E4:.5 | D4:1.5 E4:.5 D4:.5 E4:.5 |"
             "G4:1.5 A4:.5 G4:.5 A4:.5 | B4:.5 A4:.5 G4:.5 E4:.5 D4:.5 E4:.5 | G4:1.5 A4:.5 G4:1 | G4:3")
    roots = [["G2", "G2", "E2", "D2", "G2", "E2", "C3", "G2"], ["G2", "D2", "E2", "D2", "G2", "E2", "C3", "G2"]]
    form = [(a, 0), (b, 1), (a, 0), (b, 1)]
    p = Piece(84, 24 * 4, 2.6, 0.013, 4200)
    zither = lambda f, sec, vel=0.8: pluck(f, max(sec, 1.2), vel, 1.0, 0.4, 0.12, ((210, 0.45),), bend=0.02)
    haegeum = lambda f, sec, vel=0.8: bowed(f, sec, vel, vib=0.016, rate=5.0, slide=0.05, nasal=1.7, breath=0.08)
    for i, (mel, ri) in enumerate(form):
        s = i * 24
        if i < 2:
            p.line(zither, mel, s, 0.42, 0.70, grace=0.3)
        else:
            p.line(haegeum, mel, s, 0.42, 0.34, 1.4, grace=0.35)
            p.line(zither, mel, s, 0.62, 0.32, octave=-1)
        if i in (1, 3):
            p.line(lambda f, sec, vel=0.8: flute(f, sec, vel, 0.22, 0.012, 4.6, 0.04, buzz=0.22), mel, s, 0.66, 0.16, 1.5)
        for k, rt in enumerate(roots[ri]):
            m = midi(rt)
            for q, up in ((0, 0), (1, 12), (1.67, 7), (2.34, 14 if rt != "E2" else 15)):
                p.at(zither(hz(m + up + 12 * (q > 0)), 1.6, 0.55), s + 3 * k + q, 0.62, 0.34 if q == 0 else 0.22)
            if i:
                for up in (12, 19):
                    p.at(pad(hz(m + up), 3 * p.beat, 0.6, k + up), s + 3 * k, 0.5, 0.15, 1.3)
                # Janggu: deep left skin, dry right skin.
                for q, lo, v in ((0, 1, 1.0), (0, 0, 0.6), (1, 0, 0.45), (1.67, 0, 0.6), (2, 1, 0.55), (2.67, 0, 0.45)):
                    p.at(drum(74 if lo else 260, 0.5, v, 0.16 if lo else 0.05, 0.15 if lo else 0.8), s + 3 * k + q, 0.55 if lo else 0.7, 0.42 if lo else 0.20)
    p.finish("seoul")


def istanbul():
    a = tune("E5:.5 F5:.5 E5:.5 D5:.5 C5:.5 B4:.5 C5:.5 D5:.5 | E5:.5 F5:.5 E5:.5 D5:.5 C5:.5 B4:.5 A4:1 | B4:.5 D5:.5 C5:.5 B4:.5 B4:.5 A4:.5 G#4:.5 A4:.5 | B4:3 -:1 |"
             "E5:.5 F5:.5 E5:.5 D5:.5 C5:.5 B4:.5 C5:.5 D5:.5 | E5:.5 F5:.5 E5:.5 D5:.5 C5:.5 B4:.5 A4:1 | B4:.5 D5:.5 C5:.5 B4:.5 B4:.5 A4:.25 A4:.25 G#4:1 | A4:3 -:1")
    run = "A4:.25 B4:.25 C5:.25 D5:.25 E5:.5 F5:.5 E5:.5 D5:.5 C5:.5 B4:.25 A4:.25 |"
    b = tune("A4:1 E5:1 E5:1 E5:1 | F5:.5 E5:.5 F5:.5 G5:.5 E5:1 E5:1 | D5:1 D5:1 D5:1 C5:.5 D5:.5 | E5:3 -:1 |"
             + run + "B4:.5 D5:.5 C5:.5 B4:.5 B4:.5 A4:.25 G#4:.25 A4:.5 B4:.5 |" + run + "B4:.5 D5:.5 C5:.5 B4:.25 B4:.25 A4:.25 A4:.25 G#4:.5 A4:1")
    ra, rb = ["A2", "A2", "E2", "E2", "A2", "A2", "E2", "A2"], ["A2", "A2", "D3", "A2", "A2", "E2", "A2", "E2"]
    form = [(a, ra), (b, rb), (a, ra), (b, rb)]
    p = Piece(112, 32 * 4, 2.2, 0.012, 4600)
    oud = lambda f, sec, vel=0.8: pluck(f, max(sec, 0.7), vel, 0.55, 0.45, 0.16, ((140, 0.6), (300, 0.35)), bend=0.01)
    ney = lambda f, sec, vel=0.8: flute(f, sec, vel, 0.36, 0.012, 5.2, 0.03, 0.06)
    kem = lambda f, sec, vel=0.8: bowed(f, sec, vel, vib=0.012, slide=0.035, nasal=1.3, attack=0.05)
    for i, (mel, rt) in enumerate(form):
        s = i * 32
        p.line(oud, mel, s, 0.40, 0.62 if i < 2 else 0.40, grace=0.3)
        if i in (1, 3):
            p.line(ney, mel, s, 0.60, 0.26, 1.5, grace=0.3)
        if i >= 2:
            p.line(kem, mel, s, 0.58, 0.30, 1.3, grace=0.4)
        for k, r_ in enumerate(rt):
            m = midi(r_)
            for q, up in ((0, 0), (1.5, 12), (2, 7), (3, 12), (3.5, 7)):
                p.at(oud(hz(m + up), 0.8, 0.6), s + 4 * k + q, 0.62, 0.40 if q == 0 else 0.24)
            for up in (12, 19):
                p.at(pad(hz(m + up), 4 * p.beat, 0.6, k + up), s + 4 * k, 0.5, 0.11 + 0.05 * (i > 0), 1.3)
            # Darbuka: dum tek . tek dum . tek .
            for q, kind, v in ((0, "d", 1.0), (0.5, "t", 0.6), (1.5, "t", 0.7), (2, "d", 0.85), (3, "t", 0.8), (3.5, "t", 0.35), (3.75, "t", 0.35)):
                if i or k >= 4:
                    x = drum(88, 0.45, v, 0.13, 0.15) if kind == "d" else drum(330, 0.2, v, 0.035, 1.0)
                    p.at(x, s + 4 * k + q, 0.5 if kind == "d" else 0.62, 0.45 if kind == "d" else 0.22)
            for q in range(8):
                p.at(modes(0.14, [(6100, 1, 0.02), (8300, 0.8, 0.015), (9900, 0.5, 0.012)], q), s + 4 * k + q / 2, 0.3, 0.035 * (1 + (q % 2)))
    p.finish("istanbul")


def shanghai():
    m1 = "E5:1 E5:.5 G5:.5 A5:.5 C6:.5 C6:.5 A5:.5 | G5:1 G5:.5 A5:.5 G5:2 |"
    q = tune(m1 + m1 + "G5:1 G5:1 G5:1 E5:.5 G5:.5 | A5:1 A5:1 G5:2 | E5:1 D5:.5 E5:.5 G5:1 E5:.5 D5:.5 | C5:1 C5:.5 D5:.5 C5:2 |"
             "E5:.5 D5:.5 C5:.5 E5:.5 D5:1.5 E5:.5 | G5:1 A5:.5 C6:.5 G5:2 | D5:1 E5:.5 G5:.5 D5:.5 E5:.5 C5:.5 A4:.5 | G4:2 A4:1 C5:1 |"
             "D5:1.5 E5:.5 C5:.5 D5:.5 C5:.5 A4:.5 | G4:4")
    ch = ["C", "G", "C", "G", "C", "F", "Am", "C", "Am", "G", "Dm", "Am", "Dm", "G"]
    tones = {"C": ("C3", "E4 G4 C5"), "G": ("G2", "D4 G4 B4"), "F": ("F2", "C4 F4 A4"), "Am": ("A2", "C4 E4 A4"), "Dm": ("D3", "D4 G4 A4")}
    n = 56
    p = Piece(80, 2 * n + 8, 3.0, 0.014, 4600)
    zheng = lambda f, sec, vel=0.8: pluck(f, max(sec, 1.5), vel, 1.6, 0.6, 0.10, ((330, 0.3), (640, 0.2)), bend=0.015)
    erhu = lambda f, sec, vel=0.8: bowed(f, sec, vel, vib=0.013, rate=5.8, slide=0.045, nasal=1.2, attack=0.07, breath=0.06)
    dizi = lambda f, sec, vel=0.8: flute(f, sec, vel, 0.14, 0.008, 5.2, 0.02, 0.035, buzz=0.35)
    for half in (0, 1):
        s = half * (n + 4)
        for i, nn in enumerate("G3 A3 C4 D4 E4 G4 A4 C5 D5 E5 G5 A5 C6".split()):
            p.at(zheng(hz(midi(nn)), 2, 0.5), s, 0.3 + 0.035 * i, 0.22, 1.3, 0.055 * i)
        s += 4
        if half == 0:
            p.line(zheng, q, s, 0.42, 0.55, grace=0.35, octave=0)
            p.line(erhu, q[len(tune(m1)) :], s + 8, 0.60, 0.24, 1.4, grace=0.3, octave=-1)
        else:
            p.line(erhu, q, s, 0.42, 0.34, 1.4, grace=0.4)
            p.line(dizi, q, s, 0.64, 0.15, 1.4, grace=0.3)
        for k, c in enumerate(ch):
            lo, hi = tones[c]
            h = hi.split()
            p.at(zheng(hz(midi(lo)), 3, 0.7), s + 4 * k, 0.55, 0.40)
            for j, nn in enumerate((h[0], h[1], h[2], h[1], h[0], h[2], h[1])):
                p.at(zheng(hz(midi(nn)), 1.2, 0.45), s + 4 * k + 0.5 + j / 2, 0.70, 0.17)
            for nn in h[:2]:
                p.at(pad(hz(midi(nn) - 12), 4 * p.beat, 0.6, k), s + 4 * k, 0.5, 0.16, 1.4)
            if half and k % 2 == 0:
                p.at(drum(66, 1.0, 0.7, 0.30, 0.1), s + 4 * k, 0.5, 0.34, 1.4)
            if k % 4 == 3:
                p.at(bell(hz(midi("G5")), 2.0, 0.5, 0.8), s + 4 * k + 2, 0.75, 0.10, 2)
        p.at(bell(130, 5, 0.7, 1.6, "gong"), s, 0.4, 0.12, 2)
    p.finish("shanghai")


def hanoi():
    q = tune("G4:.5 G4:.5 C5:.5 C5:.5 D5:.25 C5:.25 G4:1.5 | G4:.5 G4:.5 C5:.5 C5:.5 C5:.5 C5:.5 G4:1 | F4:.5 G4:.5 G4:3 | C5:.5 C5:.5 G4:1 F4:.5 G4:.5 G4:1 |"
             "C5:.5 C5:.5 D5:.25 C5:.25 D5:.5 E5:2 | C5:.5 C5:.5 D5:.25 C5:.25 D5:.5 E5:2 | E5:.5 E5:.5 G4:.5 A4:.5 A4:.5 A4:.5 C5:1 |"
             "C5:.5 C5:.5 A4:.5 G4:.5 A4:.5 G4:.5 A4:.25 C5:.25 A4:.5 | G4:4 |"
             "G4:.5 G4:.5 C5:1 C5:.5 C5:.5 G4:.25 A4:.25 C5:.5 | G4:.5 G4:.5 C5:1 C5:.5 C5:.5 G4:.25 A4:.25 C5:.5 |"
             "C5:.5 C5:.5 D5:.25 C5:.25 D5:.5 G4:2 | G5:.5 A5:.5 G5:1 G5:.5 G5:.5 E5:.25 D5:.25 E5:.5 | E5:.5 E5:.5 G5:.5 G5:.5 E5:.5 D5:.5 C5:.5 A4:.5 | C5:.5 A4:.5 G4:3 |"
             "G5:.5 E5:.5 G5:.5 E5:.5 D5:.5 C5:1.5 | G5:.5 E5:.5 G5:.5 E5:.5 D5:.5 C5:1.5")
    roots = "C3 C3 G2 G2 C3 C3 A2 F2 G2 C3 C3 G2 C3 A2 G2 C3 C3".split()
    n = 4 * len(roots)
    p = Piece(92, 2 * n + 8, 2.2, 0.012, 4800)
    bau = lambda f, sec, vel=0.8: band(pluck(f, max(sec, 1.4), vel, 1.6, 0.1, 0.5, ((300, 0.2),), bend=0.05), hi=2600)
    trung = lambda f, sec, vel=0.8: bell(f, max(sec, 0.5), vel, 1.3, "bamboo")
    sao = lambda f, sec, vel=0.8: flute(f, sec, vel, 0.20, 0.010, 5.4, 0.035, attack=0.04)
    zith = lambda f, sec, vel=0.8: pluck(f, max(sec, 1.2), vel, 1.2, 0.6, 0.10, ((300, 0.3),), bend=0.012)
    for half in (0, 1):
        s = half * n + 8
        if half == 0:
            p.line(bau, q, s, 0.45, 0.85, 1.3, grace=0.3)
            p.line(trung, q, s, 0.66, 0.26)
        else:
            p.line(sao, q, s, 0.42, 0.36, 1.4, grace=0.35)
            p.line(zith, q, s, 0.60, 0.40, grace=0.2)
        for k, rt in enumerate(roots):
            m = midi(rt)
            p.at(zith(hz(m), 2, 0.7), s + 4 * k, 0.55, 0.42)
            for j, up in enumerate((12, 19, 24, 19, 12, 24, 19)):
                p.at(trung(hz(m + up + 12), 0.5, 0.5), s + 4 * k + 0.5 + j / 2, 0.74, 0.17)
            for up in (12, 19):
                p.at(pad(hz(m + up), 4 * p.beat, 0.6, k + up), s + 4 * k, 0.5, 0.13, 1.3)
    # The rice drum itself, tuned a fifth apart, keeps time throughout.
    for k in range(int((2 * n + 8) / 4)):
        for t, hi, v in ((0, 0, 1.0), (0.75, 1, 0.5), (1.5, 1, 0.75), (2, 0, 0.8), (2.5, 1, 0.45), (3, 1, 0.8), (3.5, 1, 0.4)):
            p.at(drum(98 * (1.5 if hi else 1), 0.5, v, 0.11, 0.35), 4 * k + t, 0.62 if hi else 0.45, 0.38)
        p.at(shaker(0.1, 0.3, 5500, 0.02, k), 4 * k + 3, 0.3, 0.3)
    p.finish("hanoi")


CITIES = {f.__name__: f for f in (paris, london, rome, copenhagen, tokyo, seoul, istanbul, shanghai, hanoi)}


def bake(name):
    CITIES[name]()


if __name__ == "__main__":
    with Pool(4) as pool:
        pool.map(bake, sys.argv[1:] or list(CITIES), chunksize=1)
