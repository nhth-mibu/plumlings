#!/usr/bin/env bash
# Builds the browser version into site/: the page from web/, the game and its files. Needs: rustup target wasm32-unknown-unknown,
# wasm-bindgen-cli matching the wasm-bindgen version in Cargo.lock, and optionally binaryen's wasm-opt.
set -euo pipefail
cd "$(dirname "$0")/.."
# The glue and the game must come from the same version.
want=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')
have=$(wasm-bindgen --version | cut -d' ' -f2)
if [ "$want" != "$have" ]; then
  echo "wasm-bindgen $want is needed, found $have: cargo install wasm-bindgen-cli --version $want" >&2
  exit 1
fi
cargo build --locked --profile wasm-release --target wasm32-unknown-unknown
rm -rf site
cp -r web site
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir site/pkg target/wasm32-unknown-unknown/wasm-release/plumlings.wasm
# Optional size optimisation; needs binaryen 116 or newer (older versions break reference types).
if command -v wasm-opt >/dev/null && [ "$(wasm-opt --version | grep -o '[0-9]\+' | head -1)" -ge 116 ]; then
  # Only features every current browser has: --all-features also writes ones that Chrome refuses.
  wasm-opt -O2 --enable-bulk-memory --enable-bulk-memory-opt --enable-reference-types --enable-sign-ext \
    --enable-mutable-globals --enable-nontrapping-float-to-int --enable-multivalue site/pkg/plumlings_bg.wasm -o site/pkg/plumlings_bg.opt.wasm && mv site/pkg/plumlings_bg.opt.wasm site/pkg/plumlings_bg.wasm
fi
# Stop here rather than publish a game that browsers cannot open.
if command -v node >/dev/null; then
  node -e 'new WebAssembly.Module(require("fs").readFileSync("site/pkg/plumlings_bg.wasm"))'
fi
# Pictures, models and sound are fetched as they are needed, so the first load stays small.
scripts/web-assets.sh site/assets
# The page lists every file with the start of its SHA-256. It asks for them by that, and the installed
# game checks its downloads against it.
scripts/web-list.sh site
cp LICENSE THIRD_PARTY_NOTICES.md site/pkg/
ls -la site/pkg
du -sh site/assets
