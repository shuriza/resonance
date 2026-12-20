# Arah desain Resonance

Dial: ENERGY 2 / RHYTHM 2 / MOTION 2

Dibaca sebagai: aplikasi pemutar dan streaming musik (layar yang dipakai berjam-jam) untuk pendengar dan musisi independen Indonesia, dengan bahasa visual HUD game anime yang gelap: garis tipis, sudut terpotong, penanda berlian, dan motif gelombang frekuensi.

Arahan dari pemilik produk: gelap dengan sampul album sebagai pusat perhatian, bernuansa layar karakter game anime (referensi rasa: Wuthering Waves), dengan konsep per karakter. Aset milik game tidak ikut di repo maupun hasil build; lihat [docs/tema-karakter.md](docs/tema-karakter.md).

## Identitas

- **Motif utama.** Nama Resonance terinspirasi oleh resonansi suara. Garis gelombang dan batang spektrum muncul di bilah pemutar saat lagu berjalan, di layar masuk, dan sebagai sampul pengganti untuk lagu tanpa artwork.
- **Logo web.** Phoenix putih yang menyatu dengan not musik dipasangkan dengan wordmark Resonance. Bidang hitamnya memberi kontras yang sama di tema Malam dan Siang. Aset juga menjadi favicon.
- **Sudut terpotong (chamfer).** Bingkai sampul, tombol utama, dan panel penting memotong sudut kiri atas dan kanan bawah (`clip-path`). Ini bahasa HUD game anime yang paling mudah dikenali, dan dipakai terbatas: hanya pada elemen yang menjadi fokus, bukan pada setiap kartu.
- **Penanda berlian.** Kotak kecil diputar 45 derajat menandai item aktif: lagu yang sedang diputar, menu navigasi yang terbuka. Berlian selalu menandai status nyata, tidak pernah dekorasi.
- **Garis rambut.** Pemisah 1 px dan tick mark kecil menggantikan bayangan besar. Kedalaman datang dari lapisan permukaan, bukan dari blur atau glow.

## Tema karakter

Satu karakter aktif mengisi latar dan menentukan aksen. Ilustrasi lanskap bawaan mengambil inspirasi palet dan suasana The Shorekeeper, Jinhsi, Changli, Camellya, dan Chisa. The Shorekeeper menjadi pilihan awal.

- **Layar lebar:** teks dan kontrol di kiri di atas tirai pekat, fokus ilustrasi atau wajah di sepertiga kanan. **Ponsel:** fokus di paruh atas, teks di bawah.
- **Beranda dan Sedang diputar** punya adegan berbeda untuk preset yang menyediakan dua gambar. Halaman berisi daftar meredupkan latar ke 12–16%, dan beranda ikut meredup saat digulir.
- Teks redup tetap minimal 4,5:1 di atas bagian gambar terburuk (putih di tema malam, hitam di tema siang).
- Pemilih tema ada di Pengaturan dan menampilkan kedua adegan dalam palet Siang dan Malam. Kredit seni untuk latar Beranda, jika ada, tampil di bawah nama tema aktif di Pengaturan.
- Gambar bergeser maksimal 7 px mengikuti kursor; mati di layar sentuh dan saat gerak dikurangi.
- Tanpa karakter ("Polos"), tampilan kembali ke latar datar dengan aksen emas.

## Warna

Dua tema dengan toggle (Malam bawaan, Siang, atau ikut sistem). Malam jadi bawaan karena sampul album lebih menonjol di latar gelap dan aplikasi banyak dipakai malam hari.

| Token | Malam | Siang | Dipakai untuk |
| --- | --- | --- | --- |
| `--bg` | `#0B0E14` | `#F3F0E8` | Latar halaman |
| `--surface` | `#121722` | `#FFFFFF` | Panel, bilah pemutar |
| `--surface-2` | `#1A2130` | `#EAE5D9` | Hover, input |
| `--surface-3` | `#222B3D` | `#E0D9CA` | Tekan, item terpilih |
| `--line` | `#263044` | `#DDD5C5` | Garis pemisah dekoratif |
| `--line-strong` | `#5D6A85` | `#827966` | Batas input dan tombol garis (min 3:1) |
| `--text` | `#E9EDF4` | `#151922` | Teks utama |
| `--dim` | `#A2ADC2` | `#4F5666` | Teks sekunder |
| `--accent` | `#F2C14E` | `#8F6200` | Satu aksen: tombol putar, progres, penanda aktif, cincin fokus |
| `--on-accent` | `#1A1405` | `#FFFFFF` | Teks di atas aksen |
| `--danger` | `#FF8A80` | `#B3261E` | Galat (selalu disertai teks) |
| `--success` | `#6FD8AE` | `#1E7B57` | Berhasil (selalu disertai teks) |

Semua pasangan teks lolos WCAG AA (diperiksa dengan skrip kontras). Contoh: `--dim` di atas `--surface-2` Malam 7,13:1; aksen Siang di atas latar 4,71:1 sebagai batas komponen dan 5,36:1 untuk teks putih di atasnya.

Aksen (emas bawaan, atau warna karakter aktif) dipakai di satu momen per layar: tombol putar utama dan progres lagu. Bukan untuk ikon biasa, tautan, atau latar.

## Tipografi

- **Chakra Petch** untuk judul dan angka (durasi, posisi putar, statistik). Bentuk hurufnya bersudut terpotong, sejalan dengan motif chamfer dan rasa HUD game.
- **Plus Jakarta Sans** untuk teks antarmuka dan isi. Dirancang oleh Tokotype, foundry Indonesia, untuk identitas Jakarta; nyaman dibaca di ukuran kecil.
- Keduanya disertakan lewat `@fontsource` (tanpa permintaan ke pihak ketiga, tetap jalan offline di aplikasi desktop).
- Tidak ada label huruf kapital dengan spasi lebar. Label kecil memakai huruf kecil dengan bobot lebih tebal.

## Tata letak

- Desktop: rel navigasi kiri berkelompok (Dengarkan, Koleksi, Studio), konten di tengah, panel antrean bisa dibuka di kanan, bilah pemutar di bawah.
- Tablet: rel menyempit jadi ikon dengan penanda aktif yang tetap terlihat.
- Ponsel: navigasi bawah, pemutar mini di atasnya, layar Sedang Diputar penuh saat pemutar mini disentuh.
- Dalam mode Fokus musik, video YouTube dan tab pemutar tampil di kolom kanan desktop. Tombol ringkas menyembunyikan isi tab, dan memilih tab membukanya kembali. Bingkai video tetap terpasang saat pengguna berpindah halaman.
- Di browser ponsel, bilah musik memuat sampul dan kontrol. Video YouTube tampil di layar Sedang diputar, dan menutup layar menjeda lagu pada posisinya.
- Halaman album dan playlist: sampul besar di kiri atas sebagai titik fokus, daftar lagu di bawahnya.

## Gerak (MOTION 2)

- Batang spektrum di pemutar bergerak hanya saat lagu diputar, berhenti saat dijeda.
- Transisi panel dan layar Sedang Diputar: geser 180 ms.
- Latar masuk dengan fade dan zoom pendek saat berganti adegan. Sakelar Efek visual tema mengatur gerak latar.
- Semua gerak non-esensial mati di bawah `prefers-reduced-motion: reduce`.

## Aset

- Ikon installer aplikasi masih memakai huruf N di bingkai bersudut terpotong.
- Sampul pengganti untuk lagu tanpa artwork dibuat dari pola gelombang deterministik berdasarkan judul, bukan ilustrasi buatan.
