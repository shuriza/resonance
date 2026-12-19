# Gerbang desain (antislop), 19 Desember 2026

Hasil: **semua butir PASS**. Angka di bawah berasal dari pengujian otomatis tanpa jendela pada web, emulator Android 35, dan uji Rust.

## Blok 1: gerbang keras

| Butir | Status | Bukti |
| --- | --- | --- |
| R-02 tanda em dash | PASS | 0 di `app/src`; `i18n.spec.ts` menolaknya di kamus |
| R-03 ponsel | PASS | 8 halaman di 320 dan 360 px, 4 halaman di perbesaran 200%: tidak ada geser samping |
| R-17 angka tanpa sumber | PASS | Semua angka dari API atau dihitung dari data pengguna |
| R-18 testimoni | PASS | Tidak ada |
| R-23 aset visual | PASS | Gambar karakter atas permintaan pemilik dan hanya lokal; ikon aplikasi ditandai sementara di DESIGN.md |
| R-24 navigasi | PASS | Setiap tautan menu dibuka dalam uji dan menampilkan halaman nyata |
| R-25 kontras | PASS | 780 teks di 72 layar (6 karakter, 2 tema, 2 ukuran) diukur dari piksel: terendah 5,06:1 |
| R-26 kontrol palsu | PASS | Tombol Google dan Apple hanya muncul bila server dikonfigurasi; sisanya diklik satu per satu |
| R-27 keadaan kosong, memuat, galat | PASS | Server dimatikan: halaman dan pemutar menjelaskan sebabnya, satu "Coba lagi" memulihkan semuanya; 404 punya jalan pulang |
| R-28 FAQ | Tidak berlaku | Tidak ada FAQ |
| R-32 keyboard | PASS | Lompat ke konten, Tab, Enter, Spasi, Escape, dan panah diuji; cincin fokus 2 px |
| R-33 tambalan luar | PASS | Semua fitur ada di kode sumber |
| R-34 dua tema | PASS | 20 layar per tema diaudit |
| R-35 dijalankan | PASS | Build web, Windows, dan Android dijalankan; alur daftar, unggah, playlist, antrean, dua perangkat, moderasi, ekspor, dan hapus akun diklik |
| R-36, R-38 klaim karangan | PASS | Tidak ada klaim pemasaran di aplikasi |
| R-37 arah desain | PASS | Dipilih pemilik: gelap, fokus artwork, bergaya game anime, satu tema per karakter |
| R-39 interaksi | PASS | axe-core di 40 layar: 0 pelanggaran WCAG 2.2 A/AA; gerak mati saat dikurangi |
| R-40 performa | PASS | Gambar berdimensi, gambar utama berprioritas tinggi, tanpa skrip pihak ketiga; angka performa diukur |

## Blok 2: teknik dan alasannya

| Teknik | Status | Alasan |
| --- | --- | --- |
| Gradien (R-01) | PASS | Hanya tirai di atas gambar karakter, supaya teks terbaca |
| Ikon (R-04) | PASS | Set sendiri bersudut siku; berlian selalu menandai status aktif |
| Huruf (R-06) | PASS | Chakra Petch untuk rasa HUD, Plus Jakarta Sans untuk teks; alasan di DESIGN.md |
| Blur (R-10) | PASS | Satu tempat: salinan kabur gambar karakter di latar; panel tetap pekat |
| Gerak (R-19) | PASS | Batang spektrum saat memutar, geser panel 180 ms, gambar bergeser maksimal 7 px |
| R-07, R-08, R-09, R-12, R-13, R-14, R-22 | PASS | Tidak dipakai |

## Blok 3: kehidupan

Semua **ya**: dial ENERGY 2 / RHYTHM 2 / MOTION 2 tertulis di DESIGN.md; titik fokus tiap layar adalah karakter atau sampul; satu aksen yang mengikuti karakter; motif berulang berupa sudut terpotong, berlian, dan garis frekuensi.

## Blok 4: kerajinan

Semua **tidak** untuk C-1 sampai C-5, R-05, R-11, R-15, R-16, R-20, R-21, R-29, R-30, dan R-31. Tema gelap menjadi bawaan atas pilihan pemilik, dengan pilihan terang dan ikut sistem di Pengaturan.
