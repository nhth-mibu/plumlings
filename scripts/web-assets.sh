#!/usr/bin/env bash
# Collects the files a browser downloads into the given folder. Browsers get the lighter figures and
# the smaller pictures in assets/web (made by tools/bake/web.py).
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:?which folder?}
# It is emptied first, so nothing but a folder called assets will do.
case "$out" in
  assets | ./assets) echo "$out holds the originals" >&2; exit 1 ;;
  */assets) ;;
  *) echo "$out is not an assets folder" >&2; exit 1 ;;
esac
rm -rf "$out"
mkdir -p "$out"
cp -r assets/audio assets/models assets/sky assets/textures "$out"/
rm -f "$out"/models/{plumling,cast,hats}.glb "$out"/models/*.txt "$out"/sky/*.hdr
mkdir "$out"/fonts
cp assets/fonts/{vi,zh,ja,ko}.ttf "$out"/fonts/
cp -r assets/web/* "$out"/
