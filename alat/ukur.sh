#!/bin/sh
# Mengukur RAM (MB) aplikasi dan Soloist tiap 30 detik. Hanya Linux.
# Pakai: alat/ukur.sh [jumlah sampel]
app=$(pgrep -x spotify-rust) || { echo "Aplikasi belum berjalan" >&2; exit 1; }
rss() { awk '/^VmRSS/ { printf "%.1f", $2 / 1024 }' "/proc/$1/status"; }
echo "detik,ui_mb,soloist_mb,total_mb"
for i in $(seq 1 "${1:-60}"); do
    soloist=$(pgrep -P "$app" | head -n 1)
    ui=$(rss "$app") || exit 1
    player=$([ -n "$soloist" ] && rss "$soloist" || echo 0)
    echo "$((i * 30 - 30)),$ui,$player,$(echo "$ui $player" | awk '{ print $1 + $2 }')"
    sleep 30
done
