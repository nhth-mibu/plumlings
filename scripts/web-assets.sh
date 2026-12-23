#!/usr/bin/env bash
# Collects the files a browser downloads into the given folder. Browsers get the lighter figures and
# the smaller pictures in assets/web (made by tools/bake/web.py).
set -euo pipefail
cd "$(dirname "$0")/.."
out=$1
rm -rf "$out"
mkdir -p "$out"
cp -r assets/audio assets/models assets/sky assets/textures "$out"/
rm -f "$out"/models/{zemming,cast,hats}.glb "$out"/models/*.txt "$out"/sky/*.hdr
mkdir "$out"/fonts
cp assets/fonts/{vi,zh,ja,ko}.ttf "$out"/fonts/
cp -r assets/web/* "$out"/
