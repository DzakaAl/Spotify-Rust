#!/bin/sh
# Memotret tampilan dengan data tiruan ke satu gambar. Butuh Python dengan Pillow.
# Pakai: scripts/preview.sh hasil.png tampilan:LEBARxTINGGI ...
# Tampilan ada di src/preview.rs; "kunci", "pairing", dan "tanpa-login" mengatur penyiapan.
set -e
cd "$(dirname "$0")/.."
hasil=$1
shift
cargo build --quiet
data=$(mktemp -d)
tests/fake_web_api.py >"$data/web" &
web=$!
trap 'kill "$web"; rm -rf "$data"' EXIT
while [ ! -s "$data/web" ]; do sleep 0.1; done
nomor=0
for potret in "$@"; do
    nomor=$((nomor + 1))
    (
        tampilan=${potret%%:*}
        export UJI_KUNCI=uji UJI_LOGIN='{"client_id":"x","refresh_token":"y"}' TIRUAN_MODE=memutar
        case $tampilan in
        kunci) unset UJI_KUNCI ;;
        pairing) export TIRUAN_MODE=belum-login UJI_TUNGGU=8 ;;
        ditolak) export TIRUAN_MODE=ditolak UJI_TUNGGU=8 ;;
        tanpa-login) unset UJI_LOGIN ;;
        esac
        SPOTIFY_RUST_DATA="$data/spotify-rust" SOLOIST_BIN="$PWD/tests/fake_soloist.py" \
            UJI_WEB="$(cat "$data/web")" UJI_TAMPILAN=$tampilan UJI_UKURAN="${potret##*:}" \
            UJI_BAHASA="$UJI_BAHASA" UJI_GAMBAR="$data/$nomor.ppm" \
            timeout $((${UJI_TUNGGU:-4} + 2)) target/debug/spotify-rust || [ $? -eq 124 ]
    )
done
python3 - "$data" "$nomor" "$hasil" <<'PY'
import sys
from PIL import Image
data, count, output = sys.argv[1], int(sys.argv[2]), sys.argv[3]
shots = [Image.open(f"{data}/{i + 1}.ppm") for i in range(count)]
rows = [shots[i:i + 2] for i in range(0, count, 2)]
gap = 10 if count > 1 else 0
width = max(sum(s.width + gap for s in row) for row in rows)
sheet = Image.new("RGB", (width, sum(max(s.height for s in row) + gap for row in rows)), (90, 90, 90))
y = 0
for row in rows:
    x = 0
    for shot in row:
        sheet.paste(shot, (x, y))
        x += shot.width + gap
    y += max(s.height for s in row) + gap
sheet.save(output, optimize=True)
PY
