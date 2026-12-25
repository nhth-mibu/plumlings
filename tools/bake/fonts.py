#!/usr/bin/env python3
"""Makes the fonts for the languages Fredoka has no letters for, with only the letters the game uses.

Run it after changing the texts in src/lang. Needs `pip install fonttools skia-pathops`, and downloads the full
fonts from https://github.com/google/fonts once.
"""
import re
import sys
import tempfile
import urllib.request
from pathlib import Path

from fontTools import merge, subset
from fontTools.ttLib import TTFont
from fontTools.ttLib.removeOverlaps import removeOverlaps
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/fonts"
FREDOKA = OUT / "Fredoka-SemiBold.ttf"
CACHE = Path(tempfile.gettempdir()) / "plumlings-fonts"
SOURCE = "https://raw.githubusercontent.com/google/fonts/main/ofl/"
FONTS = {
    "vi": ("baloo2/Baloo2%5Bwght%5D.ttf", 700),
    "zh": ("notosanssc/NotoSansSC%5Bwght%5D.ttf", 700),
    "ja": ("mplusrounded1c/MPLUSRounded1c-Bold.ttf", None),
    "ko": ("jua/Jua-Regular.ttf", None),
}
# What the code itself puts between the words.
EXTRA = {"vi": "tháng", "zh": "年月日", "ja": "年月日", "ko": "년월일"}
LATIN = "".join(map(chr, [*range(0x20, 0x7F), *range(0xA0, 0x180)])) + "–—‘’“”…•€"


def texts(lang):
    out = ""
    for f in (ROOT / "src/lang").glob("*.txt"):
        out += "".join(re.findall(rf"(?m)^{lang}: (.*)$", f.read_text("utf-8")))
    return out


def fetch(name):
    CACHE.mkdir(exist_ok=True)
    file = CACHE / name.split("/")[-1].replace("%5B", "-").replace("%5D", "")
    if not file.exists():
        urllib.request.urlretrieve(SOURCE + name, file)
    return file


def cut(font, letters):
    """Only these letters, without hints and without tables the game has no use for."""
    o = subset.Options()
    o.hinting = False
    o.layout_features = []
    o.name_IDs = [0, 1, 2, 13, 14]
    o.drop_tables += ["GDEF", "GPOS", "GSUB", "BASE", "vhea", "vmtx", "VORG", "DSIG", "STAT", "HVAR", "avar", "MVAR"]
    s = subset.Subsetter(o)
    s.populate(text=letters)
    s.subset(font)
    # Where two parts of a letter overlap, the game draws the seam as a small bump: l looks like ł.
    removeOverlaps(font)
    return font


def label(font, name):
    """A name of its own: the game tells fonts apart by it, and the licence asks for one."""
    for id, text in ((1, name), (2, "Regular"), (4, name), (6, name.replace(" ", ""))):
        font["name"].removeNames(nameID=id)
        font["name"].setName(text, id, 3, 1, 0x409)
    font["OS/2"].usWeightClass = 600


def main():
    fredoka = TTFont(FREDOKA)
    latin = {chr(c) for c in fredoka.getBestCmap()} & set(LATIN)
    names = dict(re.findall(r'code: "(\w+)", name: "([^"]+)"', (ROOT / "src/lang.rs").read_text("utf-8")))
    for lang, (source, weight) in FONTS.items():
        def load():
            font = TTFont(fetch(source), recalcTimestamp=False)
            return instancer.instantiateVariableFont(font, {"wght": weight}) if weight else font

        want = set(texts(lang)) | set(EXTRA[lang])
        have = {chr(c) for c in load().getBestCmap()}
        if lang == "vi":
            # Its marked letters sit among plain ones, so all of them come from one font.
            made = cut(load(), "".join(want | set(LATIN)))
        else:
            # Latin letters and digits stay the ones of the other languages.
            with tempfile.TemporaryDirectory() as tmp:
                parts = [Path(tmp) / "a.ttf", Path(tmp) / "b.ttf"]
                cut(TTFont(FREDOKA, recalcTimestamp=False), "".join(latin)).save(parts[0])
                cut(load(), "".join(want - latin)).save(parts[1])
                made = merge.Merger().merge([str(p) for p in parts])
            have |= latin
        # The same line height as in the other languages, so that nothing moves.
        for table, up, down in (("hhea", "ascent", "descent"), ("OS/2", "sTypoAscender", "sTypoDescender")):
            for key in (up, down):
                setattr(made[table], key, getattr(fredoka[table], key))
        made["hhea"].lineGap = fredoka["hhea"].lineGap
        label(made, f"Plumlings {lang}")
        # The same texts make the same files.
        made.recalcTimestamp = False
        made["head"].created, made["head"].modified = fredoka["head"].created, fredoka["head"].modified
        made.save(OUT / f"{lang}.ttf")
        sign = cut(load(), names[lang])
        label(sign, f"Plumlings sign {lang}")
        sign.save(OUT / f"sign-{lang}.ttf")
        sizes = [(OUT / f).stat().st_size // 1024 for f in (f"{lang}.ttf", f"sign-{lang}.ttf")]
        print(lang, len(want), "letters,", *sizes, "kB")
        if want - have:
            sys.exit(f"{lang}: the font lacks {sorted(want - have)}")


main()
