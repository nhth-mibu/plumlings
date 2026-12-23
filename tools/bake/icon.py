"""Draws the app icons for phones into web/icons: an inked Z on the game's orange."""
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parents[2] / "web" / "icons"
N = 2048
ORANGE, CREAM, INK, PURPLE = "#faa842", "#fdf2d9", "#08050f", "#6b3a78"
# The Z in a 32 x 32 square, like the small icon in web/index.html.
Z = [(9.2, 9.6), (22.8, 9.6), (9.6, 22.4), (22.8, 22.4)]


def stroke(d, width, fill, scale, dx=0.0, dy=0.0):
    at = lambda p: tuple((16 + (v - 16) * scale + o) * N / 32 for v, o in zip(p, (dx, dy)))
    w = width * scale * N / 32
    pts = [at(p) for p in Z]
    d.line(pts, fill=fill, width=round(w))
    for x, y in pts:
        d.ellipse((x - w / 2, y - w / 2, x + w / 2, y + w / 2), fill=fill)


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
