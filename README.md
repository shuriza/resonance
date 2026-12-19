# Resonance

Pemutar dan streaming musik untuk web, desktop (Windows, macOS, Linux), dan ponsel (Android, iOS) dari satu basis kode. Kebutuhan produknya ada di [PRD](PRD%20Aplikasi%20Musik%20Lintas%20Platform.md), arah visualnya di [DESIGN.md](DESIGN.md).

## Web untuk pendengar

Versi web tersedia di [Resonance](https://resonance-musik.vercel.app/).

Beranda, Cari, Tangga lagu, dan Pustaka bisa dibuka tanpa akun. Dari YouTube Music, salin tautan playlist publik atau tidak publik (unlisted), album, artis, atau lagu. Buka **Pustaka → Impor tautan** untuk mengecek tautan dan menambahkannya ke koleksi. **Unduh JSON** dan **Pulihkan JSON** di Pustaka memindahkan data koleksi antarbrowser.

Untuk menjalankan katalog tanpa database, biarkan `DATABASE_URL` kosong di lingkungan server atau `.env`, lalu jalankan `pnpm server` dan `pnpm dev` setelah menyiapkan dependensi dan WebAssembly. Pemutar tersemat menentukan kualitas dan iklan YouTube. Unduhan JSON berisi metadata koleksi dan riwayat putar.

## Menjalankan di komputer sendiri

Yang dibutuhkan: Rust 1.95, Node 24, pnpm 11, dan FFmpeg di PATH.

```sh
pnpm install
cp .env.example .env            # lalu ganti JWT_SECRET dan STORAGE_SIGNING_SECRET
rustup target add wasm32-unknown-unknown
pnpm --filter nada-app build:wasm
```

Lalu di empat terminal:

```sh
pnpm services    # PostgreSQL dan Redis (Windows, tanpa Docker)
                 # macOS/Linux: docker compose -f deploy/docker-compose.yml up
pnpm server      # API di http://localhost:8080, dokumentasinya di /docs
pnpm worker      # transcoding lagu yang diunggah
pnpm dev         # web di http://localhost:5173
```

`pnpm seed` membuat akun dan lagu contoh. Semua akun memakai kata sandi `nada-lokal-123`: `pendengar@nada.test`, `musisi1@nada.test`, `musisi2@nada.test`.

Untuk mencoba halaman Moderasi, isi `ADMIN_EMAILS` di `.env` dengan email sebuah akun, mulai ulang server, lalu masuk lagi dengan akun itu.

### Aplikasi desktop

```sh
pnpm tauri dev
```

Windows dan Linux juga butuh CMake (untuk libopus). Linux: `libasound2-dev libwebkit2gtk-4.1-dev librsvg2-dev`.

### Android

Butuh Android SDK, NDK 27, dan JDK 21, dengan `ANDROID_HOME` dan `NDK_HOME` terisi.

```sh
adb reverse tcp:8080 tcp:8080        # supaya ponsel bisa membuka API di komputer ini
pnpm tauri android dev
```

### iOS

Hanya di macOS dengan Xcode: `pnpm tauri ios init`, lalu `pnpm tauri ios dev`.

## Isi repo

| Folder | Isi |
| --- | --- |
| `core` | Logika bersama dalam Rust: antrean, acak, sinkronisasi, pemindai file, lirik. Dipakai native di aplikasi dan lewat WebAssembly di web |
| `server` | API Axum, WebSocket sinkronisasi, migrasi database |
| `worker` | Transcoding FFmpeg ke HLS, sampul, sidik jari audio |
| `infra` | Storage S3 atau folder lokal, antrean job, pencarian, telemetri |
| `app/src` | Antarmuka SvelteKit untuk semua platform |
| `app/src-tauri` | Aplikasi desktop dan ponsel: mesin audio, library lokal |
| `app/src-tauri/media` | Pemutar latar belakang: Media3 (Kotlin) dan AVPlayer (Swift) |
| `deploy` | Docker dan Caddy |

## Pemeriksaan

```sh
cargo test --workspace     # butuh DATABASE_URL dari .env
cargo clippy --workspace --all-targets
pnpm check && pnpm test
```

Setelah mengubah query SQL: `cargo sqlx prepare --workspace -- -p nada-server -p nada-worker --all-targets`. Setelah mengubah bentuk API: `cargo run -p nada-server -- openapi > app/src/lib/api/openapi.json`, lalu `pnpm --filter nada-app gen:api`.

## Memasang di server

`docker compose -f deploy/docker-compose.yml --profile aplikasi up --build` menjalankan semuanya di satu mesin. Untuk produksi: storage `s3` (misalnya Cloudflare R2), `PUBLIC_BASE_URL` dan `VITE_API_URL` dengan HTTPS, dan `TRUSTED_PROXIES` sesuai jumlah proxy di depan server. Semua pengaturan dijelaskan di [.env.example](.env.example).

Tag `v*` membuat installer lewat GitHub Actions; rahasia yang diperlukan ditulis di [release.yml](.github/workflows/release.yml).

### Vercel untuk pendengar

`pnpm package:vercel` membangun frontend dan membuat direktori sementara berisi aset publik serta fungsi Rust untuk katalog. Jalankan `vercel deploy --prod --cwd <direktori>` dengan akun Vercel yang sudah terhubung. Deployment ini melayani web dan API katalog dari domain yang sama tanpa database.

## Gambar karakter

Tema bawaan mencakup potret Chisa karya Ruzhai yang dipublikasikan dengan izin. Gambar untuk pratinjau pribadi tersimpan di folder lokal `data/tema/`. [Tema karakter dan kredit ilustrasi](docs/tema-karakter.md)
