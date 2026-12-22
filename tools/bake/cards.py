"""Crops the three world-select pictures out of the finished city backdrops and inks them."""
from pathlib import Path

import numpy as np
from PIL import Image

SKY = Path(__file__).resolve().parents[2] / "assets/sky"


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def inked(im):
    """The poster colours of src/shaders/backdrop.wgsl, with pen lines where the picture changes."""
    s = np.asarray(im, np.float32) / 255
    h, w, _ = s.shape
    x, y = np.meshgrid(np.arange(w) / h, np.arange(h) / h)
    grey = np.array([0.30, 0.55, 0.15], np.float32)
    level = np.maximum(s @ grey, 0.001)
    wave = y * 105 + np.sin(x * 3.9) * 1.6 + np.sin(x * 9.9 + 1) * 0.5
    groove = np.abs(wave % 1 - 0.5) * 2
    q = np.floor(level * 6 + 0.25 + 0.5 * smooth(0.35, 0.65, groove)) / 6 + 0.04
    o = s / level[..., None] * q[..., None]
    g = (o @ grey)[..., None]
    o = np.clip((g + (o - g) * 1.22) * [1.10, 1.0, 0.98] + [0.045, 0.015, 0.035], 0, 1)
    edge = np.zeros((h, w), np.float32)
    edge[1:-1, 1:-1] = np.maximum(np.abs(s[2:, 2:] - s[:-2, :-2]).max(-1), np.abs(s[2:, :-2] - s[:-2, 2:]).max(-1))
    line = smooth(0.16, 0.36, edge)[..., None] * 0.85
    return Image.fromarray(((o * (1 - line) + np.array([0.10, 0.08, 0.16]) * line) * 255).astype(np.uint8))


# world card: city, horizontal centre of the crop
for i, (city, cx) in enumerate([("paris", 0.33), ("tokyo", 0.40), ("istanbul", 0.50)]):
    im = Image.open(SKY / f"{city}.jpg")
    w = im.height * 340 / 400
    x = min(max(im.width * cx - w / 2, 0), im.width - w)
    inked(im.crop((int(x), 0, int(x + w), im.height)).resize((680, 800), Image.LANCZOS)).save(SKY / f"card{i}.jpg", quality=88)
