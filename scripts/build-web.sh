#!/usr/bin/env bash
# Builds the browser version into web/ (index.html + pkg/). Needs: rustup target wasm32-unknown-unknown,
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
rm -rf web/pkg
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir web/pkg target/wasm32-unknown-unknown/wasm-release/zemmings.wasm
# Optional size optimisation; needs binaryen 116 or newer (older versions break reference types).
if command -v wasm-opt >/dev/null && [ "$(wasm-opt --version | grep -o '[0-9]\+' | head -1)" -ge 116 ]; then
  # Only features every current browser has: --all-features also writes ones that Chrome refuses.
  wasm-opt -O2 --enable-bulk-memory --enable-bulk-memory-opt --enable-reference-types --enable-sign-ext \
    --enable-mutable-globals --enable-nontrapping-float-to-int --enable-multivalue web/pkg/zemmings_bg.wasm -o web/pkg/zemmings_bg.opt.wasm && mv web/pkg/zemmings_bg.opt.wasm web/pkg/zemmings_bg.wasm
fi
# Stop here rather than publish a game that browsers cannot open.
if command -v node >/dev/null; then
  node -e 'new WebAssembly.Module(require("fs").readFileSync("web/pkg/zemmings_bg.wasm"))'
fi
# Pictures, models and sound are fetched as they are needed, so the first load stays small.
scripts/web-assets.sh web/assets
# The loading bar needs the unpacked size; servers only report the compressed one.
echo "window.zemmingsSize = $(wc -c < web/pkg/zemmings_bg.wasm | tr -d ' ');" > web/pkg/size.js
cp LICENSE THIRD_PARTY_NOTICES.md web/pkg/
ls -la web/pkg
du -sh web/assets
