"""Draws the app icons for phones into web/icons: an inked P on the game's orange."""
import math
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parents[2] / "web" / "icons"
N = 2048
ORANGE, CREAM, INK, PURPLE = "#faa842", "#fdf2d9", "#08050f", "#6b3a78"
# The P in a 32 x 32 square, like the small icon in web/index.html.
_CX, _CY, _R = 17.2, 13.9, 4.9
_BOWL = [
    (_CX + _R * math.cos(a), _CY + _R * math.sin(a))
    for a in (-math.pi / 2 + i * math.pi / 96 for i in range(97))
]
_STEM = [(10.8, 23.0), (10.8, _CY - _R), (_CX, _CY - _R)]
_BAR = [(_CX, _CY + _R), (10.8, _CY + _R)]


def stroke(d, width, fill, scale, dx=0.0, dy=0.0):
    at = lambda p: tuple((16 + (v - 16) * scale + o) * N / 32 for v, o in zip(p, (dx, dy)))
    w = width * scale * N / 32
    r = w / 2
    dot = lambda pt: d.ellipse((pt[0] - r, pt[1] - r, pt[0] + r, pt[1] + r), fill=fill)
    for seg in (_STEM[:2], _STEM[1:], _BAR):
        a, b = at(seg[0]), at(seg[1])
        d.line((a, b), fill=fill, width=round(w))
        dot(a)
        dot(b)
    for p in _BOWL:
        dot(at(p))


def icon(scale, round_corners):
    img = Image.new("RGB", (N, N), ORANGE)
    # The game's hatched purple shadow, down and to the right of the letter.
    shadow = Image.new("L", (N, N), 0)
    stroke(ImageDraw.Draw(shadow), 7.4, 255, scale, 1.7, 1.9)
    hatch = Image.new("RGB", (N, N), ORANGE)
    h = ImageDraw.Draw(hatch)
    for i in range(-N, N, N // 40):
        h.line((i, N, i + N, 0), fill=PURPLE, width=N // 75)
    img.paste(hatch, mask=shadow)
    d = ImageDraw.Draw(img)
    stroke(d, 7.4, INK, scale)
    stroke(d, 4.9, CREAM, scale)
    if round_corners:
        mask = Image.new("L", (N, N), 0)
        ImageDraw.Draw(mask).rounded_rectangle((0, 0, N - 1, N - 1), N * 7 // 32, fill=255)
        img.putalpha(mask)
    return img


OUT.mkdir(parents=True, exist_ok=True)
tile, full = icon(1.15, True), icon(1.15, False)
# Android cuts these to a circle or another shape, so the letter stays in the middle.
masked = icon(0.95, False)
for name, img, side in [("icon-192", tile, 192), ("icon-512", tile, 512), ("maskable-512", masked, 512), ("apple-180", full, 180)]:
    img.resize((side, side), Image.LANCZOS).save(OUT / f"{name}.png", optimize=True)
