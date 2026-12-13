# Spotify Rust

Klien Spotify desktop ringan dengan Rust untuk Linux, macOS, dan Windows. Audio diputar oleh [Spotify Soloist](https://developer.spotify.com/documentation/soloist); pencarian dan library memakai Spotify Web API.

Status: pemutar, koleksi, pencarian, dan profil sudah jalan (tahap 4). Untuk pemakaian pribadi. Proyek ini tidak berafiliasi dengan Spotify.

## Memasang

Unduh dari halaman [Releases](https://github.com/DzakaAl/Spotify-Rust/releases):

| Sistem | Berkas | Cara |
|---|---|---|
| Ubuntu/Debian (x64) | `...-linux-amd64.deb` | Klik dua kali, atau `sudo apt install ./namaberkas.deb` |
| macOS (Apple Silicon) | `...-macos-arm64.dmg` | Buka, lalu seret ke Applications |
| Windows (x64) | `...-windows-x64-setup.exe` | Klik dua kali |

Installer belum ditandatangani, jadi macOS dan Windows menampilkan peringatan saat pertama dibuka. Di macOS, izinkan lewat System Settings → Privacy & Security → Open Anyway.

## Menjalankan

Butuh Spotify Premium. Rust hanya perlu jika menjalankan dari kode sumber.

1. Unduh Soloist dari [halaman resmi](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates), lalu taruh programnya di `~/.local/share/spotify-rust/bin/soloist` (Linux). Di macOS dan Windows, aplikasi menampilkan lokasinya.
2. Buka aplikasinya (atau `cargo run --release`), lalu ikuti petunjuk di layar: masukkan kunci Soloist dan pilih perangkat **Spotify Rust** dari aplikasi Spotify. Keduanya cukup sekali.
3. Di beranda, pilih **Hubungkan** dan ikuti langkahnya untuk memunculkan playlist, pencarian, dan profil. Butuh Client ID dari [dashboard Spotify](https://developer.spotify.com/dashboard) dengan Redirect URI `http://127.0.0.1:8000/callback`; Client Secret tidak dipakai.
4. Cari lagu di kotak atas, atau tempel tautan lagu, album, atau playlist.

## Rilis otomatis

Setiap push ke `main` yang mengubah aplikasi menerbitkan versi baru. Nomornya mengikuti jenis commit:

| Commit | Contoh kenaikan |
|---|---|
| `feat(x): ...` | 0.1.0 → 0.2.0 |
| `fix`, `perf`, `refactor`, `style(x): ...` | 0.2.0 → 0.2.1 |
| `feat(x)!: ...` (dengan tanda seru) | 0.2.1 → 1.0.0 → 2.0.0 |
| `docs`, `chore`, `test`, `ci(x): ...` | tidak rilis |

Versi juga bisa dinaikkan manual dari tab Actions → Liftoff 🚀 → Run workflow.

## Mengembangkan

- `alat/uji.sh`: semua tes, termasuk alur putar dan login dengan Soloist dan Web API tiruan.
- `alat/ukur.sh`: mengukur RAM aplikasi dan Soloist yang sedang berjalan (Linux).
- Mencoba UI tanpa akun, dengan lagu buatan:

  ```sh
  SPOTIFY_RUST_DATA=/tmp/uji-spotify UJI_KUNCI=uji TIRUAN_MODE=memutar \
      SOLOIST_BIN=alat/soloist-tiruan.py cargo run
  ```

Logo di `ui/` berasal dari [panduan desain Spotify](https://developer.spotify.com/documentation/design) dan milik Spotify.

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
