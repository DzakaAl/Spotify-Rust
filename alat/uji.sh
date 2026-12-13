#!/bin/sh
# Semua tes, termasuk alur putar dengan Soloist tiruan.
set -e
cd "$(dirname "$0")/.."
cargo test
data=$(mktemp -d)
trap 'rm -rf "$data"' EXIT
SPOTIFY_RUST_DATA="$data" SOLOIST_BIN="$PWD/alat/soloist-tiruan.py" UJI_KUNCI=uji TIRUAN_MODE=berhenti \
    cargo test -- --ignored
