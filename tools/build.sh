#!/bin/sh
set -eu
cargo build --release --target wasm32-unknown-unknown --offline
cp "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/mashini.wasm" .
version=$(sed -n 's/^engine.version=//p' starhermit.txt)
engine=${STARHERMIT:-$HOME/sh/runtime/$version/starhermit-tools-$version-linux-x86_64/starhermit-tools}
"$engine" package --web .
"$engine" check .
