# PRD Aplikasi Musik Lintas Platform

Dec 18, 2026 · @shuriza

## Ringkasan produk

Aplikasi pemutar dan streaming musik (nama kerja: **Nada**) yang berjalan di web, desktop (Windows, macOS, Linux) dan mobile (Android, iOS) dari satu basis kode. Inti logikanya ditulis dalam Rust dan dipakai bersama di semua platform, sedangkan UI ditulis sekali dengan teknologi web.

**Asumsi yang dipakai dokumen ini** (ubah bila tidak sesuai):

- Produk adalah pemutar + streaming musik, bukan alat produksi musik (DAW).
- Katalog awal berasal dari unggahan musisi independen dan file lokal milik pengguna, bukan katalog label besar.
- Tim kecil (2 sampai 5 developer) yang ingin satu bahasa backend dan core, yaitu Rust.
- Pasar awal Indonesia, dengan dukungan bahasa Indonesia dan Inggris.

## Masalah, tujuan, dan metrik sukses

Musisi independen di Indonesia sulit mendapat tempat di layanan streaming besar, dan pendengar yang menyimpan koleksi file sendiri tidak punya satu aplikasi yang menyatukan koleksi lokal dengan streaming di semua perangkat.

**Tujuan produk**

1. Satu aplikasi yang terasa native di 5 platform, dengan pengalaman pemutaran yang konsisten.
2. Pemutaran cepat dan hemat data: lagu mulai berbunyi dalam waktu singkat, bisa diunduh untuk offline.
3. Musisi independen bisa mengunggah, mengelola, dan melihat statistik pendengar sendiri.

**Metrik sukses** (target diisi tim setelah riset pasar)

| Metrik | Cara ukur | Target |
| --- | --- | --- |
| Waktu mulai putar (p95) | Dari klik play sampai suara keluar | < 1 detik |
| Crash-free sessions | Crash reporting per platform | > 99,5% |
| Pengguna aktif mingguan (WAU) | Analitik event | Ditentukan tim |
| Retensi hari ke-30 | Kohort pendaftaran | Ditentukan tim |
| Musisi yang mengunggah per bulan | Data backend | Ditentukan tim |

## Target pengguna dan persona

| Persona | Siapa | Kebutuhan utama | Platform utama |
| --- | --- | --- | --- |
| Pendengar harian | Pekerja dan pelajar, 18 sampai 35 tahun | Putar cepat, playlist, offline saat di jalan | Android, web |
| Kolektor audio | Punya koleksi FLAC/MP3 sendiri | Putar file lokal, kualitas lossless, tag lengkap | Desktop |
| Musisi independen | Merilis lagu sendiri | Unggah, atur rilisan, lihat statistik | Web, desktop |
| Admin / moderator | Tim internal | Moderasi konten, tangani laporan hak cipta | Web |

## Fitur dan ruang lingkup

MVP berfokus pada pemutaran yang andal di semua platform. Fitur sosial dan rekomendasi pintar menyusul setelah pemutaran stabil.

| Fitur | Deskripsi singkat | Fase |
| --- | --- | --- |
| Akun dan login | Email, Google, Apple (wajib di iOS bila ada login pihak ketiga) | MVP |
| Pemutar inti | Play/pause, seek, next/prev, shuffle, repeat, antrean | MVP |
| Pemutaran di latar belakang | Tetap berbunyi saat layar mati, kontrol di lock screen dan notifikasi | MVP |
| Streaming adaptif | Kualitas menyesuaikan jaringan (rendah, normal, tinggi) | MVP |
| Pencarian | Lagu, artis, album, playlist, toleran salah ketik | MVP |
| Library dan playlist | Suka, simpan album, buat dan edit playlist | MVP |
| File lokal | Pindai folder, baca tag, putar MP3/FLAC/AAC/OGG/Opus | MVP (desktop), Fase 2 (mobile) |
| Unggah musisi | Unggah audio + artwork, metadata, jadwal rilis | MVP (web) |
| Unduh offline | Unduhan terenkripsi, hanya bisa diputar di aplikasi | Fase 2 |
| Sinkronisasi antarperangkat | Lanjutkan lagu dari perangkat lain, antrean tersinkron | Fase 2 |
| Lirik tersinkron | Lirik berjalan sesuai waktu lagu (format LRC) | Fase 2 |
| Equalizer dan crossfade | EQ beberapa band, crossfade, gapless | Fase 2 |
| Statistik musisi | Jumlah putar, pendengar, lokasi kasar | Fase 2 |
| Rekomendasi | Mix harian, radio dari lagu | Fase 3 |
| Sosial | Ikuti teman, bagikan ke media sosial | Fase 3 |
| Langganan premium | Tanpa iklan, kualitas lossless, offline | Fase 3 |

**Di luar ruang lingkup:** podcast, video musik, karaoke, dan alat produksi musik.

## Arsitektur sistem

Semua klien memakai UI dan core Rust yang sama; hanya lapisan pemutar audio yang berbeda per platform. Data API lewat server Axum, sedangkan file audio dikirim CDN langsung dari object storage agar server tidak terbebani.

*Diagram: Satu UI dan satu core Rust melayani lima platform (arsitektur sistem · klien, backend, penyimpanan)*

Alur unggah: musisi mengunggah langsung ke object storage lewat presigned URL, worker mengubahnya ke beberapa bitrate HLS, lalu status lagu menjadi live.

## Tech stack

Rekomendasi: **Tauri 2 + UI web (SvelteKit) di klien, core Rust bersama, dan backend Rust dengan Axum.** Kombinasi ini memberi satu UI untuk 5 platform, performa Rust di bagian berat, dan ekosistem UI web yang matang. Versi di bawah dicek per Desember 2026.

### Klien (web, desktop, mobile)

| Lapisan | Pilihan | Versi | Alasan |
| --- | --- | --- | --- |
| Shell aplikasi | [Tauri](https://v2.tauri.app/blog/tauri-2.13/) | 2.13 | Satu proyek untuk Windows, macOS, Linux, Android, iOS. Frontend web berjalan di WebView sistem, core Rust. Bundle jauh lebih kecil dari Electron. |
| UI | SvelteKit + TypeScript + Tailwind CSS | Rilis stabil terbaru | Ringan, reaktif, build web dan Tauri dari kode yang sama. React/Next.js bisa dipakai bila tim lebih terbiasa. |
| Core bersama | Crate Rust `nada-core` | - | Logika antrean, library, cache, sinkronisasi, parsing metadata. Dikompilasi native untuk Tauri dan ke WebAssembly untuk web. |
| Decoding audio | [Symphonia](https://docs.rs/crate/symphonia/latest) | Rilis stabil terbaru | Decoder murni Rust yang aman untuk MP3, FLAC, AAC, Vorbis, WAV. |
| Output audio desktop | [rodio](https://docs.rs/crate/rodio/latest) di atas cpal | 0.22 | Library pemutaran Rust; output lewat cpal, decoding default lewat Symphonia. |
| Pemutaran web | HTML5 Audio + Media Source Extensions + Media Session API | Standar browser | Browser memutar stream HLS; kontrol media muncul di OS. |
| Pemutaran mobile | Plugin Tauri native: Media3/ExoPlayer (Android), AVPlayer (iOS) | - | Wajib untuk pemutaran latar belakang, lock screen, Bluetooth, dan headset. Ditulis dalam Kotlin dan Swift, dipanggil dari Rust. |
| Database lokal | SQLite (via `rusqlite` atau `sqlx`) | - | Library offline, cache, antrean. Di web memakai IndexedDB/OPFS. |

**Catatan penting soal mobile:** WebView saja tidak cukup untuk pemutaran latar belakang yang andal di Android dan iOS. Siapkan anggaran waktu untuk menulis plugin native kecil. Ini risiko teknis terbesar proyek.

### Backend

| Lapisan | Pilihan | Versi | Alasan |
| --- | --- | --- | --- |
| Framework API | [Axum](https://docs.rs/crate/axum/latest) di atas Tokio | 0.8.9 | Dibuat tim Tokio, overhead kecil, middleware Tower. Path memakai format `/tracks/{id}` sejak 0.8. |
| Database utama | PostgreSQL + `sqlx` | Rilis stabil terbaru | Relasional, query dicek saat kompilasi. |
| Cache dan antrean job | Redis (atau Valkey) | - | Sesi, rate limit, antrean transcoding. |
| Pencarian | Meilisearch (ditulis dalam Rust) | - | Cepat, toleran salah ketik, mudah di-host sendiri. |
| Penyimpanan audio | Object storage kompatibel S3 (Cloudflare R2, AWS S3, atau MinIO) | - | Murah untuk file besar. R2 tidak memungut biaya egress. |
| CDN | Cloudflare atau Bunny CDN | - | Lagu dikirim dari server terdekat dengan pengguna. |
| Transcoding | FFmpeg dalam worker Rust | - | Ubah unggahan ke Opus/AAC beberapa bitrate + segmen HLS. |
| Autentikasi | JWT + refresh token, OAuth (Google, Apple) | - | Satu skema untuk semua klien. |
| Realtime | WebSocket di Axum | - | Sinkronisasi pemutaran antarperangkat. |

### Alternatif yang dipertimbangkan

| Opsi | Kelebihan | Kekurangan | Keputusan |
| --- | --- | --- | --- |
| [Dioxus](https://docs.rs/crate/dioxus/latest) 0.7 (full Rust) | UI juga Rust, satu bahasa total, hot-patching Rust | Ekosistem komponen UI lebih kecil, 0.8 masih alpha | Cadangan bila tim ingin 100% Rust |
| Flutter | Mobile sangat matang | Dart, bukan Rust; web kurang ringan | Tidak dipilih |
| React Native + Expo | Ekosistem besar, pemutar audio siap pakai | Desktop dan web kurang mulus | Tidak dipilih |
| Electron | Matang di desktop | Bundle besar, tidak ada mobile | Tidak dipilih |

### Perkakas developer

- Monorepo dengan Cargo workspace (`core`, `server`, `worker`) + pnpm workspace (`app`).
- CI/CD: GitHub Actions dengan `tauri-action` untuk build semua platform.
- Observability: `tracing` + OpenTelemetry di backend, Sentry di klien.
- Deploy backend: container Docker di Fly.io, Railway, atau VPS dengan Kubernetes ringan.

## Kebutuhan non-fungsional

| Aspek | Kebutuhan |
| --- | --- |
| Performa | Mulai putar < 1 detik (p95) di 4G; aplikasi terbuka < 2 detik; scroll library 10.000 lagu tetap mulus |
| Ukuran aplikasi | Installer desktop < 15 MB; APK < 25 MB |
| Hemat data | Mode hemat data memakai Opus 64 kbps; normal 128 kbps; tinggi 256 kbps; lossless FLAC untuk premium |
| Ketersediaan | Uptime API 99,9%; lagu tetap bisa diputar dari cache/offline saat backend gangguan |
| Keamanan | HTTPS di semua jalur; URL audio bertanda tangan dan kedaluwarsa; file offline terenkripsi; password di-hash dengan Argon2 |
| Privasi | Patuh UU Pelindungan Data Pribadi (UU PDP); pengguna bisa unduh dan hapus datanya |
| Aksesibilitas | Navigasi keyboard penuh di desktop/web, label pembaca layar, kontras WCAG AA |
| Bahasa | Indonesia dan Inggris sejak MVP |
| Skalabilitas | Backend stateless, bisa ditambah instance; audio sepenuhnya lewat CDN |

## Model data dan API inti

**Entitas utama (PostgreSQL)**

| Entitas | Kolom penting | Relasi |
| --- | --- | --- |
| `users` | id, email, nama, role (listener/artist/admin), plan, created\_at | Punya banyak playlist, likes |
| `artists` | id, user\_id, nama, bio, avatar\_url, verified | Punya banyak album dan track |
| `albums` | id, artist\_id, judul, cover\_url, tanggal\_rilis, tipe (single/EP/album) | Punya banyak track |
| `tracks` | id, album\_id, judul, durasi\_ms, isrc, explicit, status (draft/processing/live) | Punya banyak `track_assets` |
| `track_assets` | id, track\_id, codec, bitrate, storage\_key, hls\_manifest\_key | Milik satu track |
| `playlists` | id, owner\_id, judul, publik, cover\_url | Banyak-ke-banyak dengan track (`playlist_tracks`, berurutan) |
| `plays` | id, user\_id, track\_id, device, started\_at, played\_ms | Untuk statistik dan royalti |
| `devices` | id, user\_id, platform, push\_token, last\_seen | Untuk sinkronisasi |

**Endpoint API inti (REST, JSON, prefix `/v1`)**

| Metode | Path | Fungsi |
| --- | --- | --- |
| POST | `/auth/login`, `/auth/refresh` | Login dan perbarui token |
| GET | `/search?q=` | Cari lagu, artis, album, playlist |
| GET | `/tracks/{id}` | Detail lagu |
| GET | `/tracks/{id}/stream?quality=` | Kembalikan URL HLS bertanda tangan |
| POST | `/tracks/{id}/plays` | Catat pemutaran |
| GET/POST/PATCH | `/playlists`, `/playlists/{id}` | Kelola playlist |
| PUT/DELETE | `/me/likes/{track_id}` | Suka atau batal suka |
| POST | `/artist/uploads` | Minta URL unggah langsung ke storage |
| GET | `/artist/stats` | Statistik musisi |
| WS | `/ws/sync` | Sinkronisasi antrean dan posisi putar |

Skema OpenAPI dihasilkan otomatis dari kode (misalnya dengan `utoipa`) agar tipe di klien TypeScript tetap sinkron.

## Lisensi musik, legal, dan monetisasi

Lisensi menentukan katalog yang boleh diputar. Karena itu MVP memakai musik dari musisi yang mengunggah sendiri dan file lokal milik pengguna, sehingga tidak perlu kontrak label sejak awal.

- **Perjanjian musisi:** saat mengunggah, musisi menyatakan memiliki hak atas rekaman dan lagu, serta memberi izin streaming non-eksklusif.
- **Royalti hak cipta lagu:** pemutaran publik di Indonesia terkait kewajiban royalti lewat LMKN. Konsultasikan dengan konsultan hukum sebelum peluncuran publik.
- **Penanganan pelanggaran:** formulir laporan hak cipta, proses takedown, dan sidik jari audio (audio fingerprinting) untuk mendeteksi unggahan ulang lagu terkenal.
- **File lokal:** hanya diputar di perangkat pengguna dan tidak pernah diunggah ke server.
- **Kebijakan toko aplikasi:** langganan di iOS dan Android tunduk pada aturan pembayaran dalam aplikasi masing-masing toko.

**Model monetisasi (Fase 3)**

| Model | Penjelasan |
| --- | --- |
| Gratis dengan iklan audio | Iklan singkat di antara lagu |
| Premium bulanan | Tanpa iklan, offline, lossless |
| Dukungan langsung ke musisi | Pendengar memberi tip; platform mengambil potongan kecil |

Catatan: bagian ini bukan nasihat hukum.

## Roadmap

Perkiraan untuk tim 3 sampai 4 developer; sesuaikan setelah ukuran tim dan target tanggal pasti.

*Diagram: MVP siap dalam sekitar 5 bulan, produk lengkap dalam 12 bulan (roadmap · 4 fase, 3 gate)*

Setiap fase baru dimulai setelah gate di depannya lolos. Gate pertama paling penting karena membuktikan stack Tauri sanggup memutar audio di latar belakang pada Android dan iOS.

## Risiko dan pertanyaan terbuka

| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| Pemutaran latar belakang di mobile lewat WebView tidak andal | Tinggi | Plugin native (Media3, AVPlayer) sejak sprint awal; uji di perangkat nyata, bukan hanya emulator |
| Perilaku WebView berbeda antar-OS (WebView2, WKWebView, WebKitGTK) | Sedang | Uji otomatis di semua platform lewat CI; hindari API web yang terlalu baru |
| Tim belum berpengalaman dengan Rust | Sedang | Mulai dari backend Axum dan core sederhana; UI tetap TypeScript |
| Biaya bandwidth audio membengkak | Sedang | CDN dengan egress murah, Opus bitrate rendah, cache agresif di klien |
| Unggahan lagu bajakan | Tinggi | Audio fingerprinting, verifikasi musisi, takedown cepat |
| Penolakan review App Store | Sedang | Ikuti pedoman sejak desain; sediakan login Apple; jangan arahkan pembayaran keluar aplikasi |

**Pertanyaan terbuka**

- [ ] Jenis aplikasi sudah tepat (pemutar + streaming), atau ada fokus lain seperti DAW, radio, atau komunitas?
- [ ] Katalog: hanya musisi independen, atau akan bernegosiasi dengan label/distributor?
- [ ] Ukuran dan keahlian tim: apakah sudah ada developer Rust?
- [ ] Anggaran infrastruktur bulanan untuk storage dan CDN?
- [ ] Target tanggal rilis MVP?
- [ ] Nama produk final dan identitas merek?
