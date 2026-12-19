#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
"${RUSTC:-rustc}" --target wasm32-unknown-unknown --edition 2024 -C opt-level=s \
  -C panic=abort -C strip=symbols --crate-type cdylib viewer/navigation.rs -o viewer/navigation.wasm
"${RUSTC:-rustc}" --target wasm32-unknown-unknown --edition 2024 -C opt-level=3 \
  -C panic=abort -C strip=symbols --crate-type cdylib viewer/raster.rs -o viewer/raster.wasm
