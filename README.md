<div align="center">

<img src="assets/icons/icon.svg" width="96" alt="">

# Spotify Rust

**Klien Spotify desktop yang ringan untuk Linux, macOS, dan Windows.**

[![Build](https://github.com/DzakaAl/Spotify-Rust/actions/workflows/liftoff.yml/badge.svg)](https://github.com/DzakaAl/Spotify-Rust/actions/workflows/liftoff.yml)
![Rust 1.88+](https://img.shields.io/badge/Rust-1.88+-b7410e?logo=rust)
![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20macOS%20%7C%20Windows-555)

[Unduh](https://github.com/DzakaAl/Spotify-Rust/releases/latest) · [Penyiapan](#penyiapan) · [Pengembangan](#pengembangan) · [Rancangan](docs/design.md)

<img src="docs/screenshot.png" width="860" alt="Halaman playlist, dengan koleksi di kiri dan panel Sedang diputar di kanan">

</div>

## Tentang

Spotify Rust memutar musik lewat [Spotify Soloist](https://developer.spotify.com/documentation/soloist), pemutar resmi dari Spotify, dan mengambil koleksi lewat [Spotify Web API](https://developer.spotify.com/documentation/web-api). Antarmukanya ditulis dengan Rust dan [Slint](https://slint.dev), tanpa mesin browser.

Pada pengukuran di Linux, seluruh prosesnya memakai sekitar 80 MB RAM (PSS) saat memutar musik. Panggung lirik menambah sekitar 70 MB (PSS) selama terbuka. Cara dan hasil ukurnya ada di [dokumen rancangan](docs/design.md).

## Fitur

| | |
|---|---|
| **Pemutaran** | Putar, jeda, lompat, geser posisi, volume, acak, ulangi, dan antrean otomatis |
| **Perangkat** | Pindahkan musik ke HP, speaker, atau perangkat lain, lalu kendalikan dari sini |
| **Mini player dan tray** | Jendela kecil, dan musik tetap jalan saat jendela ditutup |
| **Lirik** | Mengikuti lagu, per kata kalau tersedia, dari [AMLL](https://github.com/amll-dev/amll-ttml-db) dan [LRCLIB](https://lrclib.net). LyricsPlus, server komunitas dengan lebih banyak lirik per kata, bisa ditambahkan di Pengaturan. Mati sampai diaktifkan di Pengaturan, karena [kebijakan developer Spotify](https://developer.spotify.com/policy) melarangnya mulai 7 Januari 2027 |
| **Panggung lirik** | Lirik bergerak layar penuh di satu atau semua layar: lima tema, tiga tata letak, dan bingkai story 9:16. Butuh GPU |
| **Timer tidur** | Volume mengecil perlahan, lalu musik dijeda setelah waktu tertentu atau di akhir lagu |
| **Statistik** | Lagu, artis, dan jam mendengarkan terbanyak, hanya disimpan di komputermu |
| **Koleksi** | Playlist, Lagu yang Disukai, album, artis, profil, dan lagu yang baru diputar |
| **Pencarian** | Lagu, artis, album, dan playlist |
| **Kelola playlist** | Buat, edit, hapus, tambah dan pindahkan lagu, cari, serta urutkan |
| **Tampilan** | Warna mengikuti sampul lagu. Menyesuaikan lebar jendela dan bilah judul tiap sistem, termasuk tema GNOME |
| **Pembaruan** | Memberi tahu saat ada versi baru, lalu memasangnya setelah kamu setujui |
| **Keamanan** | Kunci dan login tersimpan di penyimpanan kunci sistem |
| **Bahasa** | Indonesia, Inggris, Melayu, Spanyol, dan Jepang |

## Pemasangan

Unduh installer dari [rilis terbaru](https://github.com/DzakaAl/Spotify-Rust/releases/latest).

| Sistem | Berkas | Cara memasang |
|---|---|---|
| Ubuntu, Debian (x64) | `linux-amd64.deb` | `sudo apt install ./spotify-rust-*.deb` |
| macOS (Apple Silicon) | `macos-arm64.dmg` | Buka, lalu seret ke Applications |
| Windows (x64) | `windows-x64-setup.exe` | Jalankan installernya |

> [!NOTE]
> Installer belum ditandatangani, jadi macOS dan Windows menampilkan peringatan saat pertama dibuka. Di macOS, izinkan lewat **System Settings → Privacy & Security → Open Anyway**.

## Penyiapan

Yang dibutuhkan: akun Spotify Premium, dan aplikasi Spotify di HP untuk pairing pertama. Aplikasi memandu setiap langkah, lengkap dengan tautan dan contoh.

1. **Soloist** diunduh otomatis dari server Spotify.
2. **Kunci Soloist** dibuat di [dashboard Soloist](https://developer.spotify.com/dashboard/soloist). Kuncinya berawalan `spak_`.
3. **Perangkat** dipasangkan dengan memilih **Spotify Rust** dari aplikasi Spotify di HP, pada Wi-Fi yang sama.
4. **Koleksi** dihubungkan dengan Client ID dari [dashboard Spotify](https://developer.spotify.com/dashboard), memakai Redirect URI `http://127.0.0.1:27483/callback`. Langkah ini opsional; tanpa koleksi, musik tetap bisa diputar.

## Panggung lirik

Aktifkan lirik di **Pengaturan**, lalu tekan **Lirik layar penuh** di panel lirik. Pilih layar, tema (Swiss, Editorial, Sinema, Geometri, Memphis), tata letak (satu layar, berdampingan, atau atas bawah), dan bingkai story 9:16. Pilihanmu diingat.

| Tombol | Kegunaan |
|---|---|
| `Esc` | Tutup panggung |
| `Spasi` | Putar atau jeda |
| `→` atau `T` | Ganti tema |
| `L` | Ganti tata letak |
| `B` | Ketuk tempo: empat ketukan atau lebih mengikuti irama lagu itu |
| `0` | Hapus tempo ketukan lagu ini |

Semua ada juga sebagai tombol di layar; gerakkan tetikus untuk memunculkannya. Tombol reset tempo muncul untuk lagu yang temponya pernah diketuk. Judul lagu dan artis tidak ditampilkan di panggung.

## Pemecahan masalah

| Masalah | Solusi |
|---|---|
| Lagu melompat terus, atau login ditolak | Tekan **Coba lagi** untuk pairing ulang. Kalau tetap ditolak, buat kunci baru, lalu tekan **Ganti kunci**. |
| Perangkat tidak muncul di HP | Pastikan Wi-Fi-nya sama, lalu periksa VPN dan firewall. |
| Lagu yang baru diputar tidak muncul | Tekan **Hubungkan ulang** di beranda. Login lama belum punya izinnya. |
| Panggung lirik tidak mau terbuka | Panggung butuh GPU dengan Vulkan atau OpenGL (Linux), DirectX 12 (Windows), atau Metal (macOS). Perbarui driver grafisnya. |
| Ikon tray tidak ada di GNOME | Aktifkan ekstensi AppIndicator. Tanpa itu, menutup jendela berarti keluar. |
| Pembaruan gagal dipasang | Unduh installernya dari [rilis terbaru](https://github.com/DzakaAl/Spotify-Rust/releases/latest), lalu pasang seperti biasa. |
| Playlist tidak bisa diubah | Buka **Pengaturan**, tekan **Putuskan**, lalu **Hubungkan** lagi. |
| Penyebabnya belum jelas | Jalankan dengan `SPOTIFY_RUST_LOG=1`, lalu periksa `soloist/soloist.log` di folder data aplikasi. |

> [!WARNING]
> Log memuat nama akun dan judul lagu. Hapus bagian itu sebelum membagikannya.

## Pengembangan

Butuh Rust 1.88 atau lebih baru, dan Python 3 untuk skrip pengujian.

```sh
git clone https://github.com/DzakaAl/Spotify-Rust.git
cd Spotify-Rust
cargo run --release
```

| Perintah | Kegunaan |
|---|---|
| `scripts/test.sh` | Menjalankan semua tes dengan Soloist dan Web API tiruan |
| `scripts/preview.sh hasil.png playlist:1280x800` | Memotret tampilan dengan data tiruan (butuh Pillow) |
| `scripts/translations.py` | Memeriksa kelengkapan terjemahan |
| `scripts/icons.py` | Membuat ulang ikon tiap sistem (butuh Chrome dan Pillow) |
| `scripts/measure-ram.sh` | Mengukur RAM aplikasi yang sedang berjalan (Linux) |

### Struktur proyek

```
├── assets/         Logo, ikon aplikasi, dan huruf panggung lirik
├── docs/           Rancangan dan hasil pengukuran
├── packaging/      Installer untuk Linux, macOS, dan Windows
├── scripts/        Tes, pratinjau, terjemahan, dan rilis
├── src/            Kode Rust
│   ├── app.rs        Penghubung UI, Soloist, dan Web API
│   ├── browse.rs     Navigasi, daftar lagu, dan playlist
│   ├── lyrics.rs     Lirik dari AMLL, LyricsPlus, dan LRCLIB
│   ├── lyrics_screen.rs  Menjalankan dan mengendalikan panggung lirik
│   ├── stage/        Panggung lirik: proses terpisah yang digambar GPU
│   ├── player.rs     Status pemutar
│   ├── remote.rs     Memutar di perangkat lain
│   ├── sleep.rs      Timer tidur
│   ├── stats.rs      Statistik mendengarkan
│   ├── soloist.rs    Proses Soloist dan API lokalnya
│   ├── titlebar.rs   Bilah judul tiap sistem
│   ├── update.rs     Pembaruan dari rilis GitHub
│   ├── window.rs     Tray dan mini player
│   └── web/          Login dan Web API
├── tests/          Soloist dan Web API tiruan
├── translations/   Terjemahan (.po)
└── ui/             Antarmuka Slint
    ├── components/   Tombol, baris lagu, dan masukan
    ├── overlays/     Menu dan dialog
    ├── pages/        Halaman aplikasi
    └── panels/       Bilah atas, koleksi, panel kanan, dan pemutar
```

### Menambah bahasa

1. Salin salah satu folder di `translations/`, lalu terjemahkan setiap `msgstr`.
2. Daftarkan bahasanya di `src/i18n.rs`.
3. Jalankan `scripts/translations.py` untuk menemukan teks yang terlewat.
