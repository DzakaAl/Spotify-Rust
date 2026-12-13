#!/bin/sh
# Mengukur RAM (MB) aplikasi dan Soloist tiap 30 detik. Hanya Linux.
# Pakai: scripts/measure-ram.sh [jumlah sampel]
#
# pss:     bagian RAM tiap proses; memori bersama dibagi rata, jadi boleh dijumlahkan.
# pribadi: RAM yang baru kembali kalau prosesnya ditutup. Sisanya salinan berkas
#          program, yang bisa dilepas sistem kapan saja.
# pelapor: proses pelapor kerusakan bawaan Soloist.
app=$(pgrep -x spotify-rust) || { echo "Aplikasi belum berjalan" >&2; exit 1; }
mb() { awk -v pola="$2" '$1 ~ pola { n += $2 } END { printf "%.1f", n / 1024 }' "/proc/$1/smaps_rollup" 2>/dev/null || echo 0; }
echo "detik,ui_pss,soloist_pss,pelapor_pss,total_pss,soloist_pribadi,total_pribadi"
for i in $(seq 1 "${1:-60}"); do
    [ -d "/proc/$app" ] || { echo "Aplikasi sudah ditutup" >&2; exit 1; }
    soloist=$(pgrep -P "$app" -x soloist | head -n 1)
    pelapor=0
    for pid in $(pgrep -x soloist); do
        grep -qa 'type=crashpad-handler.*spotify-rust/soloist' "/proc/$pid/cmdline" && pelapor=$pid
    done
    echo "$((i * 30 - 30)) $(mb "$app" '^Pss:') $(mb "${soloist:-0}" '^Pss:') $(mb "$pelapor" '^Pss:')" \
        "$(mb "$app" '^Private_') $(mb "${soloist:-0}" '^Private_') $(mb "$pelapor" '^Private_')" |
        awk -v OFS=, '{ print $1, $2, $3, $4, $2 + $3 + $4, $6, $5 + $6 + $7 }'
    [ "$i" -eq "${1:-60}" ] || sleep 30
done
