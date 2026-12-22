#!/usr/bin/env bash
# Builds the browser version into web/ (index.html + pkg/). Needs: rustup target wasm32-unknown-unknown,
# wasm-bindgen-cli matching the wasm-bindgen version in Cargo.lock, and optionally binaryen's wasm-opt.
set -euo pipefail
cd "$(dirname "$0")/.."
RUSTFLAGS='--cfg getrandom_backend="wasm_js"' cargo build --profile wasm-release --target wasm32-unknown-unknown
rm -rf web/pkg
wasm-bindgen --target web --no-typescript --out-dir web/pkg target/wasm32-unknown-unknown/wasm-release/zemmings.wasm
# Optional size optimisation; needs binaryen 116 or newer (older versions break reference types).
if command -v wasm-opt >/dev/null && [ "$(wasm-opt --version | grep -o '[0-9]\+' | head -1)" -ge 116 ]; then
  wasm-opt -Os --all-features web/pkg/zemmings_bg.wasm -o web/pkg/zemmings_bg.opt.wasm && mv web/pkg/zemmings_bg.opt.wasm web/pkg/zemmings_bg.wasm
fi
# Pictures, models and sound are fetched as they are needed, so the first load stays small.
rm -rf web/assets
mkdir -p web/assets
cp -r assets/audio assets/models assets/sky assets/textures web/assets/
rm -f web/assets/models/{zemming,cast}.glb # browsers use the lighter figures
ls -la web/pkg
du -sh web/assets
