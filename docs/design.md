# Klien Spotify ringan (Rust): rancangan

Status: disetujui pengguna pada 2026-12-13; uji tahap 1 lolos. Menggantikan rancangan librespot.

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
- Podcast.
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

## Tampilan

- Susunannya mengikuti Spotify supaya akrab: koleksi di kiri, isi playlist di tengah, antrean di kanan, pemutar di bawah, pencarian di atas.
- Logo resmi Spotify tampil utuh di bilah atas sebagai sumber konten. Pengguna memutuskan nama yang tampil dan ikon tetap Spotify karena dipakai sendiri; panduan Spotify melarangnya, jadi keduanya harus diganti sebelum aplikasi dibagikan. Nama internal dan nama perangkat: `spotify-rust`.
- Sampul asli dari CDN Spotify, tidak dipotong atau ditutupi, dan disimpan di RAM dengan batas 4 MB.
- Latar hitam dan panel abu-abu gelap seperti Spotify, dengan ikon yang digambar ulang dan ikon suka resmi.
- Saat jendela menyempit: koleksi menciut dulu, di bawah 900 px panel kanan menutupi halaman saat diminta, dan di bawah 560 px koleksi disembunyikan. Kepala playlist ikut bergulir supaya jendela pendek tetap muat daftar lagu.
- Kepala playlist dan beranda diberi gradasi dari warna sampul; selebihnya hitam.
- Playlist bisa dibuat dan diubah isinya. Playlist baru bersifat privat. Login lama perlu dihubungkan ulang untuk mendapat izinnya.
- Bilah atas menyatu dengan bilah judul. GNOME: susunan dan gambar tombol mengikuti tema GTK, atau gaya Adwaita jika temanya tidak punya gambar. macOS: tombol bawaan sistem. Windows dan desktop Linux lain: bilah judul sistem.
- Ikon aplikasi: di macOS kotak membulat, di Windows dan Linux lingkaran. Di Linux dengan tema gaya macOS (misalnya MacTahoe atau WhiteSur), aplikasi memasang versi kotak membulatnya sendiri, bukan ikon dari tema.
- Sudut jendela di GNOME siku, karena renderer software di Wayland tidak mendukung transparansi.
- Halaman: beranda, playlist dan album, artis, pencarian, profil, dan pengaturan, dengan riwayat maju dan mundur.
- Mengurutkan dan mencari di dalam playlist dikerjakan di aplikasi setelah semua lagunya dimuat (maksimal 3.000).
- Teks sumber berbahasa Indonesia; terjemahan UI dan Rust memakai berkas `.po` yang sama.
- Profil: Web API hanya bisa membaca nama dan foto, jadi **Edit profil** membuka situs Spotify. Playlist yang tampil di profil diatur dari aplikasi lewat status publiknya.
- Perangkat lain: selama musik diputar di sana, pesan Soloist diabaikan, keadaannya dibaca dari Web API tiap 5 detik, dan tombol pemutar mengirim perintah ke perangkat itu. Musik kembali ke Soloist saat perangkat ini aktif lagi.
- Statistik dicatat aplikasi sendiri di `history.jsonl`, satu baris per pemutaran minimal 30 detik. Datanya tidak dikirim ke mana pun dan bisa dimatikan atau dihapus.
- Warna aksen diambil dari rona paling menonjol di sampul, lalu dicerahkan sampai teks hitam di atasnya terbaca. Bisa dimatikan.
- Timer tidur mengecilkan volume selama 30 detik, menjeda, lalu mengembalikan volume. Di perangkat lain musik langsung dijeda.
- Mini player memakai jendela yang sama, supaya tidak menambah RAM. Jendela selalu di atas tidak didukung di Wayland; pakai menu jendela GNOME.
- Menutup jendela menyembunyikannya ke tray (bisa dimatikan). Di Linux tray hanya dipakai jika desktopnya punya tempat ikon. Membuka aplikasi lagi memunculkan jendela yang sudah ada, lewat port lokal di `app.port`.
- Panel kanan: sedang diputar dan antrean. Koleksi dan panel kanan bisa diciutkan.
- Fitur yang belum tersambung disembunyikan: keluaran audio, buka otomatis, dan tombol media. Koleksi, pencarian, profil, dan tombol suka muncul setelah Web API dihubungkan.
- Memilih lagu di tengah playlist memakai `PUT /me/player/play` ke perangkat Soloist, karena Soloist tidak bisa mulai dari tengah. Jika gagal, lagunya diputar langsung lewat Soloist.
- Fitur yang tidak didukung API tidak ditampilkan. Soloist tidak punya opsi untuk kualitas audio, crossfade, equalizer, normalisasi, maupun sakelar autoplay.
- Lirik dari [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db) dan LRCLIB, mati secara bawaan. Soloist tidak menyediakan lirik, dan [kebijakan developer Spotify](https://developer.spotify.com/policy) bagian III.5 (berlaku 7 Januari 2027) melarang integrasi dengan lirik dari layanan lain. Pengguna memilih menerima risikonya; pengaturannya menjelaskan bahwa Client ID dan kunci Soloist bisa dicabut.
- Lirik hanya diminta selama panel atau panggung liriknya terlihat dan hanya disimpan di RAM. AMLL (CC0, berkas di GitHub) ditanya lebih dulu karena waktunya per kata; yang dikirim ke sana hanya ID lagu Spotify. Kalau tidak ada, LyricsPlus lalu LRCLIB yang ditanya. Yang dikirim ke LRCLIB: judul, artis, durasi, serta nama dan repo aplikasi. Album tidak dikirim karena nama yang sedikit berbeda membuat LRCLIB menjawab tidak ditemukan.
- **LyricsPlus** mati secara bawaan dan punya sakelar sendiri. Servernya (`lyricsplus.binimum.org`) dijalankan komunitas dan mengambil lirik dari Apple Music, QQ Music, dan lainnya tanpa izin yang jelas. Yang dikirim: judul, artis, dan durasi, dengan User-Agent `SpotifyRust`. Batas waktunya 4 detik; kalau gagal, tidak ditanya lagi selama 60 detik. Hanya jawaban dengan waktu per kata yang dipakai. Judul yang berbeda dan lirik yang lebih panjang dari lagunya ditolak, tetapi versi lain dengan judul sama masih bisa lolos karena servernya mengabaikan durasi.
- Batas Web API: pencarian maksimal 10 hasil per permintaan; simpan lagu lewat `/me/library`. Aturan membaca isi playlist milik orang lain perlu dicek saat dibangun.

## Panggung lirik

- **Proses terpisah.** Binari yang sama dijalankan dengan `--panggung` dan menggambar lewat `wgpu` (Vulkan, OpenGL, DirectX 12, atau Metal). Aplikasi utama tetap memakai renderer software, dan panggung yang rusak tidak menghentikan musik. Keduanya berbicara lewat baris JSON di stdin/stdout; yang dikirim hanya baris lirik, posisi, pilihan tampilan, URI lagu, dan tempo. Judul, artis, dan sampul tidak dikirim.
- **Butuh GPU.** Tanpa adapter grafis, panggung menutup diri dan aplikasi memberi tahu.
- **Tema:** Swiss, Editorial, Sinema, Geometri, dan Memphis. Setiap frame dihitung dari posisi lagu. Swiss, Editorial, dan Sinema serumpun (bidang tegas dan huruf besar), dengan ciri masing-masing: Swiss merah-hitam dengan huruf tebal, Editorial gading-burgundi dengan huruf berkait, Sinema hitam-kuning dengan bilah film dan huruf lebar. Bagian lagu mengubah warna dan temponya. Bagian tanpa lirik hanya menampilkan ♪ yang bergerak.
- **100 variasi per tema:** 20 susunan dikali 5 gerakan kata, ditambah 6 cara berganti baris. Variasinya dikocok dari URI lagu: semuanya terpakai sebelum ada yang terulang, dan dua baris berurutan tidak pernah memakai susunan atau gerakan yang sama. Lagu yang sama selalu mendapat urutan yang sama. Baris di atas 24 kata memakai susunan penuh supaya tetap terbaca.
- **Tata letak:** satu layar, berdampingan (50:50 kiri-kanan), atau atas bawah (50:50). Kedua panel satu jam tetapi punya peran berbeda. Di semua layar, monitor yang tersusun searah belahan menjadi satu panel masing-masing; selain itu tiap monitor dibelah sendiri. Panel yang lebarnya lebih dari 2,6 kali tingginya (separuh layar atas bawah) punya ukuran huruf dan hiasan sendiri, supaya terisi sampai ke sisinya. Ganti tata letak beranimasi 0,9 detik tanpa mengganggu musik, dengan gerakan sendiri di tiap tema: Swiss diiris lalu tersusun lagi, Editorial dilipat seperti halaman, Sinema disapu kamera, Geometri dibuka lingkaran dan segitiga, Memphis dijatuhi kertas sobek yang memantul. Huruf pilihan baru disiapkan sedikit demi sedikit sebelum dipakai, supaya tidak tersendat.
- **Baris kanan-ke-kiri** (Arab, Ibrani) yang dibelah kiri-kanan dimulai dari panel kanan. Kata yang lebih dari 24 huruf dipotong jadi beberapa potongan.
- **Waktu tiap kata** diambil dari liriknya kalau ada, umumnya dari AMLL. Lirik yang hanya punya waktu per baris memakai perkiraan: suku kata dikali kecepatan nyanyi lagu itu. Kata yang ditahan atau dipercepat di tengah baris bisa meleset.
- **Ketukan hanya perkiraan.** Kebijakan Spotify melarang analisis audio dan aplikasi tidak merekam suara, jadi tempo ditebak dari waktu awal baris lirik. Drop, kick, dan bass tidak dideteksi. Pengguna bisa mengetuk tempo sendiri; hasilnya disimpan per lagu di `settings.json` (maksimal 200 lagu).
- **Pengaturan yang diingat:** tema, tata letak, story, dan tempo ketukan.
- **Huruf:** Inter, Archivo, Space Grotesk, Bodoni Moda, Instrument Serif, Manrope, Unbounded, Bungee, dan Lilita One, semuanya SIL Open Font License 1.1 (teksnya di `assets/fonts/lisensi`). `nada.ttf` dibuat sendiri. Aksara lain, misalnya Jepang dan Arab, memakai huruf sistem.
- **Risiko kebijakan.** [Kebijakan developer Spotify](https://developer.spotify.com/policy) yang berlaku 7 Januari 2027 melarang integrasi dengan lirik dari layanan lain (III.5) dan melarang menyinkronkan rekaman dengan media visual (III.6). Panggung lirik terkena keduanya. Akses Client ID dan kunci Soloist bisa dicabut; pengguna memilih menerima risiko ini.
- **Ukuran.** Panggung menambah sekitar 7 MB pada binari rilis Linux (dari 27,9 MB menjadi 35,2 MB), sekitar 1,4 MB di antaranya huruf. Fitur `wgpu` sudah dibatasi pada Vulkan, OpenGL, DirectX 12, Metal, dan WGSL.

## Keamanan

- PKCE tanpa Client Secret; callback hanya `127.0.0.1`, dengan `state` dan batas waktu.
- Token dan kunci Soloist di keychain OS. Jika tidak tersedia, hanya berlaku untuk sesi itu.
- WebSocket hanya di `127.0.0.1` dengan port acak. API ini tidak punya autentikasi, jadi program lain di PC yang sama bisa mengontrol pemutaran.
- Kunci Soloist diberikan lewat `setup-api-key` (stdin), bukan argumen proses. Soloist menyimpannya di berkas yang izinnya longgar, jadi berkasnya ditaruh di folder khusus pemilik dan dihapus setelah Soloist berhenti; salinan tetapnya ada di keychain.
- Soloist tidak menerima lirik atau keterangan tentang sumbernya: tidak lewat WebSocket, argumen, maupun berkas. Di Linux 5.19 ke atas, Landlock juga mencegahnya membaca memori aplikasi. Yang tidak dicegah: Soloist tetap bisa membuka internet dan membaca berkas milik pengguna, termasuk `settings.json` yang mencatat apakah lirik aktif.
- Folder data Soloist hanya bisa dibaca pemiliknya. Token dan kunci tidak masuk log.
- Unduhan hanya lewat HTTPS dari `soloist-builds.spotifycdn.com`; ekstraksi menolak tautan dan path tidak aman.

## Pembaruan aplikasi

- Versi terbaru dibaca dari pengalihan `releases/latest`, bukan API GitHub yang dibatasi 60 permintaan per jam. Diperiksa 10 detik setelah dibuka, lalu sekali sehari.
- Workflow rilis menandatangani `SHA256SUMS` dengan Ed25519. Kunci rahasianya hanya ada di GitHub Secrets (`UPDATE_SIGNING_KEY`), dan pasangannya di `assets/update.pub`. Kalau kuncinya hilang atau diganti, pengguna harus memasang satu versi secara manual.
- Nama berkas di daftar itu memuat versinya, jadi rilis lama tidak bisa disajikan sebagai versi baru.
- Linux: `pkexec` menyalin dan memeriksa ulang `.deb` di folder milik root sebelum `apt-get install`. macOS: bundelnya diganti di tempat. Windows: installer berjalan diam-diam setelah aplikasi ditutup.
- Build dari kode sumber tidak memeriksa pembaruan.

## Pembaruan Soloist

Soloist diunduh otomatis ke folder data aplikasi karena Spotify melarangnya dibagikan bersama aplikasi lain. Build berlaku 90 hari; aplikasi mengambil yang baru saat dibuka jika yang terpasang berumur lebih dari 60 hari atau sudah kedaluwarsa (kode keluar 10). Build lama tetap dipakai kalau pembaruannya gagal.

## Target keringanan

Angka di bawah berlaku saat panggung lirik tertutup; prosesnya berhenti total saat ditutup.

Ukuran UI dengan panggung tertutup (Linux, 2026-12-23, build uji tanpa LTO, data tiruan, memutar musik): RSS 45,7-45,8 MB, PSS 37,3-37,5 MB, memori pribadi yang berubah sekitar 5 MB, CPU 0,4-0,8% satu core. Versi sebelum ada panggung, diukur sama: RSS 38,6-43,9 MB. Selisihnya sekitar 2 MB halaman berkas dari binari yang lebih besar (kode dan relokasi), yang bisa dibuang sistem kapan saja; pengukuran lain mendapat selisih sampai 7 MB. Target lama 40 MB tidak tercapai. Panggung yang terbuka menambah prosesnya sendiri: RSS sekitar 100 MB, atau PSS sekitar 67 MB.

Total RAM saat memutar di Linux sekitar 100 MB dihitung dengan RSS: UI sekitar 45 MB, Soloist sekitar 60 MB (dipantau, di luar kendali aplikasi). Dengan PSS, yang tidak menghitung ganda memori bersama, sekitar 80 MB; angka itu diukur sebelum ada panggung. CPU UI < 1% satu core saat diam dan < 3% saat memutar. Target macOS dan Windows ditentukan setelah diukur.

- Slint memakai renderer software, dengan animasi sederhana.
- Sampul dimuat dalam ukuran kecil; hanya yang terakhir dipakai disimpan di RAM. Tidak disimpan di disk karena ketentuan Spotify membatasi penyimpanan konten.
- Daftar dimuat per halaman.
- Jendela dilepas saat ditutup ke tray.

## Hasil uji tahap 1 (2026-12-13, Linux, Soloist 2.0.0.24)

- Satu lagu diputar, antrean terisi 80 lagu `autoplay`, dan musik berlanjut ke lagu berikutnya.
- Soloist: 56 MB RAM dan 8,6% satu core. Ini sampel 10 detik di awal lagu dengan log lengkap aktif.
- Percobaan pertama gagal: lagu berhenti sekitar 0,4 detik setelah mulai. Penyebabnya belum pasti; dugaan: bertabrakan dengan perpindahan musik saat pairing, atau terpengaruh klien lain yang sedang berjalan.

Akibatnya untuk pengelola Soloist:

- Setelah pairing, tunggu pemutar stabil dan pastikan lagu benar-benar berjalan; jika berhenti sendiri, coba sekali lagi.
- `logged_in: false` saat mulai bisa berarti login tersimpan masih diproses; tunggu beberapa detik sebelum meminta pairing.

## Hasil ukur tahap 2 (2026-12-13, Linux, 30 menit memutar musik)

| Bagian | RAM tertinggi | CPU rata-rata, satu core |
|---|---|---|
| UI contoh | 37,2 MB | 0,3% |
| Soloist | 60,1 MB | 2,7% |
| Total | 97,4 MB | 3,0% |

Koreksi: angka ini tidak memuat proses pelapor kerusakan Soloist (sekitar 22 MB RSS atau 11 MB PSS tanpa login), jadi diukur ulang di bawah. UI contoh sudah memuat sampul lewat HTTPS, tetapi belum memuat login, keychain, WebSocket, tray, dan tombol media. RAM diukur ulang setiap kali salah satunya ditambahkan.

### Ukur ulang dengan aplikasi asli (PSS semua proses, 5 menit)

| Bagian | Biasa | `MALLOC_ARENA_MAX=1` |
|---|---|---|
| UI | 26,9 MB | 26,5 MB |
| Soloist | 44,4 MB | 42,9 MB |
| Pelapor kerusakan Soloist | 12,0 MB | 12,2 MB |
| Total tertinggi | 83,3 MB | 81,6 MB |

Target < 100 MB tercapai, diukur dengan PSS semua proses (`scripts/measure-ram.sh`). `MALLOC_ARENA_MAX=1` dipakai sebagai bawaan untuk Soloist; selisihnya kecil dan baru diukur sekali. Batas memori dari sistem tidak dipakai karena berisiko membuat musik tersendat.

UI juga memakai satu arena glibc, dan memori di atas 128 KB (terutama bekas mengolah sampul) langsung dikembalikan ke sistem. Diukur 2027-01-01 di Linux dengan build uji, data tiruan, dan sampul asli, enam pasang: PSS UI turun rata-rata dari 60 MB menjadi 52 MB (selisih 6-9 MB), CPU tidak naik. Angka mutlaknya lebih tinggi daripada build rilis. Proses panggung tidak memakainya.

## Urutan pengerjaan

1. Uji kelayakan: pairing, satu lagu, autoplay, antrean, RAM/CPU. Jika gagal, berhenti dan tinjau.
2. Ukur jendela Slint bersama Soloist selama 30 menit (selesai). Penyiapan, keychain, dan pengelola Soloist (selesai; pengunduh Soloist otomatis belum).
3. Pemutar dan panel antrean.
4. Pencarian, library, dan playlist (selesai; pencarian baru mencakup lagu).
5. Tombol media, paket tiga OS, dan pengukuran.

## Risiko

- Spotify dapat mengubah atau menghentikan Soloist maupun Development Mode.
- Web API Development Mode dibatasi 5 pengguna per Client ID dan sebagian endpoint.
- Tidak ada jaminan mutlak soal akun; pengguna tetap terikat ketentuan Spotify.
