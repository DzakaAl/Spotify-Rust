# Klien Spotify ringan (Rust): rancangan

Status: pendekatan Soloist + Web API dipilih pengguna; rancangan rinci menunggu persetujuan. Menggantikan rancangan librespot.

## Tujuan

Aplikasi desktop Spotify yang hemat CPU dan RAM untuk Linux, macOS, dan Windows. Terutama untuk pemiliknya sendiri. Orang lain memakai kunci developer milik mereka sendiri, dipandu tutorial di aplikasi.

## Permintaan pengguna

- Ringan CPU dan RAM, ditulis dengan Rust.
- Autoplay dan antrean terisi otomatis, termasuk saat memutar satu lagu tanpa playlist.
- Tutorial penyiapan di dalam aplikasi.
- Aman, dengan risiko akun sekecil mungkin.

## Di luar cakupan

- librespot atau API privat Spotify.
- Unduhan lagu atau cara melewati Premium.
- Server dan telemetri.
- Mac Intel dan Windows ARM native (tidak ada build Soloist).

## Pendekatan

| Pilihan | Keputusan |
|---|---|
| **Soloist + Web API, UI Slint** | Dipilih: pemutar resmi, suara dari PC, tanpa mesin browser |
| librespot | Ditolak: tidak resmi, akun baru tidak mendapat kunci audio |
| Web Playback SDK | Ditolak: butuh tab browser |
| Remote saja | Ditolak: butuh aplikasi Spotify terus terbuka |

## Pembagian tugas

- **Soloist** (proses anak, WebSocket lokal): suara, putar/jeda, posisi, volume, antrean, autoplay.
- **Web API** (Client ID pengguna, OAuth PKCE): pencarian, library, playlist. Soloist tidak punya perintah untuk ini.
- **Aplikasi Rust**: UI, penyiapan, penyimpanan aman, dan pengelolaan proses Soloist.

## Perilaku antrean

- Satu lagu diputar dengan perintah `play` dan URI lagu itu. Spotify mengisi kelanjutannya.
- Panel mengelompokkan lagu menurut `source`: `queue`, `context`, `autoplay`.
- Tersedia: lihat dan tambah. API Soloist tidak punya perintah hapus, urutkan, atau kosongkan, dan tidak punya sakelar autoplay.

## Penyiapan pengguna

1. Buat aplikasi di Spotify Dashboard, salin redirect URI, tempel Client ID, login lewat browser.
2. Buat kunci Soloist di dashboard, tempel ke aplikasi.
3. Aplikasi mengunduh Soloist langsung dari Spotify; tidak dibundel karena redistribusi dilarang.
4. Pilih perangkat ini sekali dari aplikasi Spotify di jaringan yang sama.

## Keamanan

- PKCE tanpa Client Secret; callback hanya `127.0.0.1`, dengan `state` dan batas waktu.
- Token dan kunci Soloist di keychain OS. Jika tidak tersedia, hanya berlaku untuk sesi itu.
- WebSocket hanya di `127.0.0.1` dengan port acak. API ini tidak punya autentikasi, jadi program lain di PC yang sama bisa mengontrol pemutaran.
- Kunci Soloist diberikan lewat `setup-api-key` (stdin), bukan argumen proses. Soloist menyimpannya di berkas yang izinnya longgar, jadi berkasnya ditaruh di folder khusus pemilik dan dihapus setelah Soloist berhenti; salinan tetapnya ada di keychain.
- Folder data Soloist hanya bisa dibaca pemiliknya. Token dan kunci tidak masuk log.
- Unduhan hanya lewat HTTPS dari `soloist-builds.spotifycdn.com`; ekstraksi menolak tautan dan path tidak aman.

## Pembaruan Soloist

Build berlaku 90 hari. Aplikasi memeriksa versi baru dalam 30 hari terakhir dan menggantinya saat musik tidak diputar. Kode keluar 10 berarti kedaluwarsa. Build lama disimpan sebagai cadangan.

## Target keringanan

UI < 100 MB RAM; UI < 1% satu core saat diam dan < 3% saat memutar. Beban Soloist diukur terpisah dan ikut dilaporkan dalam total. Target total saat memutar < 250 MB, ditinjau setelah pengukuran.

## Urutan pengerjaan

1. Uji kelayakan (`uji-soloist/`, sekali pakai): pairing, satu lagu, autoplay, antrean, RAM/CPU. Jika gagal, berhenti dan tinjau.
2. Penyiapan, tutorial, keychain, dan pengelola Soloist.
3. Pemutar dan panel antrean.
4. Pencarian, library, dan playlist.
5. Tombol media, paket tiga OS, dan pengukuran.

## Risiko

- Spotify dapat mengubah atau menghentikan Soloist maupun Development Mode.
- Web API Development Mode dibatasi 5 pengguna per Client ID dan sebagian endpoint.
- Tidak ada jaminan mutlak soal akun; pengguna tetap terikat ketentuan Spotify.
