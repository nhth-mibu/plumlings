"""Crops the three world-select pictures out of the finished city backdrops."""
from pathlib import Path

from PIL import Image

SKY = Path(__file__).resolve().parents[2] / "assets/sky"
# world card: city, horizontal centre of the crop
for i, (city, cx) in enumerate([("paris", 0.33), ("tokyo", 0.40), ("istanbul", 0.50)]):
    im = Image.open(SKY / f"{city}.jpg")
    w = im.height * 340 / 400
    x = min(max(im.width * cx - w / 2, 0), im.width - w)
    im.crop((int(x), 0, int(x + w), im.height)).resize((680, 800), Image.LANCZOS).save(SKY / f"card{i}.jpg", quality=88)
