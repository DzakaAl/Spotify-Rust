#!/bin/sh
# Semua tes, termasuk alur putar dan login dengan Soloist dan Web API tiruan.
set -e
cd "$(dirname "$0")/.."
scripts/translations.py
cargo test
data=$(mktemp -d)
tests/fake_web_api.py >"$data/web" &
web=$!
trap 'kill "$web"; rm -rf "$data"' EXIT
while [ ! -s "$data/web" ]; do sleep 0.1; done
SPOTIFY_RUST_DATA="$data/spotify-rust" SOLOIST_BIN="$PWD/tests/fake_soloist.py" UJI_KUNCI=uji \
    TIRUAN_MODE=berhenti UJI_WEB="$(cat "$data/web")" cargo test -- --ignored --skip mengunduh
