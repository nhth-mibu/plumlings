"""Makes the smaller pictures for the browser version. Run it after textures.py or cities.py.

  assets/web/sky/<city>.jpg     half-size mattes: a browser unpacks pictures on the thread that also
                                answers clicks, and draws the 3D view at 720 lines by default
  assets/web/textures/*.jpg     the surface library at a quarter of the memory
"""
from pathlib import Path

from PIL import Image

ASSETS = Path(__file__).resolve().parents[2] / "assets"
WEB = ASSETS / "web"

(WEB / "sky").mkdir(parents=True, exist_ok=True)
(WEB / "textures").mkdir(parents=True, exist_ok=True)
for p in sorted((ASSETS / "sky").glob("*.jpg")):
    im = Image.open(p)
    if im.width > 1920:
        im.resize((1920, round(im.height * 1920 / im.width)), Image.LANCZOS).save(WEB / "sky" / p.name, quality=86)
for name in ("albedo.jpg", "relief.jpg"):
    im = Image.open(ASSETS / "textures" / name)
    im.resize((im.width // 2, im.height // 2), Image.BOX).save(WEB / "textures" / name, quality=90, subsampling=0)
