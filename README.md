# Spotify Rust

Klien Spotify desktop ringan dengan Rust untuk Linux, macOS, dan Windows. Audio diputar oleh [Spotify Soloist](https://developer.spotify.com/documentation/soloist); pencarian dan library memakai Spotify Web API.

Status: tahap 1 (uji kelayakan) lolos, tahap 2 dimulai. Aplikasinya belum ada. Proyek ini tidak berafiliasi dengan Spotify.

## Rencana

1. Uji kelayakan: pairing, satu lagu, autoplay, antrean, RAM/CPU.
2. Penyiapan, tutorial, penyimpanan aman, dan pengelola Soloist.
3. Pemutar dan panel antrean.
4. Pencarian, library, dan playlist.
5. Tombol media, paket tiga OS, dan pengukuran.

[Rancangan lengkap](docs/superpowers/specs/2026-12-12-klien-spotify-ringan-design.md)

## Menjalankan uji tahap 1

Butuh Spotify Premium, Rust, dan aplikasi Spotify di jaringan yang sama untuk pairing pertama.

1. Buat kunci di <https://developer.spotify.com/dashboard/soloist>. Jangan bagikan atau simpan di repo ini.
2. Unduh Soloist dari [halaman resmi](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates), lalu taruh programnya di `uji-soloist/bin/`.
3. Jalankan:

   ```sh
   cd uji-soloist
   cargo run --release -- "https://open.spotify.com/track/..."
   ```

4. Masukkan kunci saat diminta, lalu pilih perangkat **Uji Soloist** dari aplikasi Spotify.

Pengukuran RAM/CPU hanya tersedia di Linux.

## Mengukur UI bersama Soloist (tahap 2, Linux)

`uji-ui` adalah tampilan contoh; tombolnya belum mengendalikan musik. Lagu dan sampulnya diambil dari antrean terakhir yang dicatat `uji-soloist`. Setel `UJI_BUATAN=1` untuk memakai data buatan.

1. Di `uji-soloist/`, putar musik selama 35 menit:

   ```sh
   cargo run --release -- "https://open.spotify.com/track/..." 35
   ```

2. Setelah muncul `[INFO] Musik diputar`, buka terminal kedua di `uji-ui/` dan ukur 30 menit:

   ```sh
   cargo run --release -- 1800 "$(cat ../uji-soloist/data/soloist.pid)" | tee target/hasil.csv
   ```

Logo Spotify di `uji-ui/ui/spotify-logo.svg` berasal dari [panduan desain Spotify](https://developer.spotify.com/documentation/design) dan milik Spotify; dipakai hanya untuk menandai sumber konten.
