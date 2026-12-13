<div align="center">

<img src="assets/icon.svg" width="88" alt="">

# Spotify Rust

Klien Spotify desktop yang ringan untuk Linux, macOS, dan Windows.

[![Liftoff](https://github.com/DzakaAl/Spotify-Rust/actions/workflows/liftoff.yml/badge.svg)](https://github.com/DzakaAl/Spotify-Rust/actions/workflows/liftoff.yml)

<img src="docs/screenshot.png" width="860" alt="Halaman playlist dengan koleksi di kiri dan panel Sedang diputar di kanan">

</div>

Musik diputar oleh [Spotify Soloist](https://developer.spotify.com/documentation/soloist), pemutar resmi dari Spotify. Antarmukanya ditulis dengan Rust dan [Slint](https://slint.dev), tanpa mesin browser.

## Fitur

- Putar, jeda, lompat, geser posisi, volume, acak, dan ulangi
- Playlist, Lagu yang Disukai, album, artis, dan profil
- Pencarian lagu, artis, album, dan playlist
- Playlist: buat, edit detail, hapus, tambah dan pindahkan lagu, cari, serta urutkan (klik kanan untuk menu)
- Bahasa Indonesia, Inggris, Melayu, Spanyol, dan Jepang
- Antrean yang terisi otomatis, termasuk saat memutar satu lagu
- Tata letak yang menyesuaikan lebar jendela
- Bilah judul yang mengikuti sistem, termasuk tombol dari tema GNOME
- Kunci dan login tersimpan di penyimpanan kunci sistem
- Sekitar 80 MB RAM untuk semua proses saat memutar musik di Linux (versi 0.1)

## Memasang

Unduh dari [Releases](https://github.com/DzakaAl/Spotify-Rust/releases/latest):

| Sistem | Berkas | Cara memasang |
|---|---|---|
| Ubuntu, Debian (x64) | `linux-amd64.deb` | `sudo apt install ./namaberkas.deb` |
| macOS (Apple Silicon) | `macos-arm64.dmg` | Buka, lalu seret ke Applications |
| Windows (x64) | `windows-x64-setup.exe` | Klik dua kali |

Installer belum ditandatangani, jadi macOS dan Windows menampilkan peringatan saat pertama dibuka. Di macOS, izinkan lewat **System Settings → Privacy & Security → Open Anyway**.

## Penyiapan pertama

Butuh akun Spotify Premium.

Aplikasi memandu empat langkah ini, lengkap dengan tautan dan contoh:

1. **Soloist** diunduh otomatis dari server Spotify.
2. **Kunci Soloist** (berawalan `spak_`) dari [dashboard Soloist](https://developer.spotify.com/dashboard/soloist).
3. **Perangkat:** dari aplikasi Spotify di HP pada Wi-Fi yang sama, pilih **Spotify Rust**.
4. **Koleksi (opsional):** Client ID dari [dashboard Spotify](https://developer.spotify.com/dashboard) untuk memunculkan playlist, pencarian, dan profil.

## Jika lagu tidak mau diputar

- **Lagu melompat terus atau login ditolak:** tekan **Coba lagi** untuk pairing ulang. Kalau tetap ditolak, buat kunci baru di [dashboard Soloist](https://developer.spotify.com/dashboard/soloist), lalu tekan **Ganti kunci**.
- **Penyebab lain:** jalankan dengan `SPOTIFY_RUST_LOG=1 spotify-rust`, lalu lihat `soloist/soloist.log` di folder data aplikasi. Log itu memuat nama akun dan judul lagu, jadi jangan dibagikan mentah-mentah.

## Mengembangkan

Butuh Rust 1.88 atau lebih baru.

```sh
cargo run --release       # menjalankan aplikasi
scripts/test.sh           # semua tes, dengan Soloist dan Web API tiruan
scripts/preview.sh        # memotret tampilan dengan data tiruan
scripts/measure-ram.sh    # RAM aplikasi yang sedang berjalan (Linux)
```

Mencoba tampilan tanpa akun, dengan lagu buatan:

```sh
SPOTIFY_RUST_DATA=/tmp/spotify-rust UJI_KUNCI=uji TIRUAN_MODE=memutar \
    SOLOIST_BIN=tests/fake_soloist.py cargo run
```

### Struktur

```
assets/      logo dan ikon aplikasi
docs/        rancangan dan hasil pengukuran
packaging/   installer untuk Linux, macOS, dan Windows
scripts/     tes, pengukuran RAM, dan nomor versi
src/         kode Rust
  app.rs       penghubung UI, Soloist, dan Web API
  browse.rs    navigasi, daftar lagu, dan playlist
  player.rs    status pemutar
  soloist.rs   proses Soloist dan API lokalnya
  titlebar.rs  bilah judul tiap sistem
  web/         login dan Web API
translations/  terjemahan (.po)
tests/       Soloist dan Web API tiruan
ui/          antarmuka Slint
  components/  tombol, baris lagu, dan masukan
  overlays/    menu lagu dan dialog playlist
  pages/       beranda, daftar lagu, pengaturan, dan penyiapan
  panels/      bilah atas, koleksi, panel kanan, dan pemutar
```

Alasan di balik keputusannya ada di [docs/design.md](docs/design.md).

### Menambah bahasa

Salin salah satu folder di `translations/`, terjemahkan `msgstr`-nya, lalu tambahkan satu baris di `src/i18n.rs`. `scripts/translations.py` memeriksa teks yang terlewat.

### Rilis

Push ke `main` yang mengubah aplikasi otomatis menerbitkan versi baru. Nomornya mengikuti jenis commit:

| Commit | Contoh kenaikan |
|---|---|
| `feat(x): ...` | 0.1.0 → 0.2.0 |
| `fix`, `perf`, `refactor`, `style(x): ...` | 0.2.0 → 0.2.1 |
| `feat(x)!: ...` | 0.2.1 → 1.0.0 |
| `docs`, `chore`, `test`, `ci(x): ...` | tidak rilis |

Versi juga bisa dinaikkan manual lewat **Actions → Liftoff 🚀 → Run workflow**.

## Catatan

Proyek pribadi yang tidak berafiliasi dengan Spotify. Nama dan logo Spotify milik Spotify AB; keduanya harus diganti sebelum aplikasi ini dibagikan ke orang lain, sesuai [panduan desain Spotify](https://developer.spotify.com/documentation/design).
