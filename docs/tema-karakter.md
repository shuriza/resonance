# Tema karakter

Tema karakter menentukan latar dan warna aksen Resonance. Buka **Pengaturan → Tema karakter → Ganti karakter** untuk memilih tema. Lihat kedua adegan di palet Siang atau Malam, lalu tekan **Terapkan**. Warna pratinjau hanya berlaku di pemilih.

## Dari mana karakternya

| Sumber | Tersimpan di | Ikut git | Ikut hasil build |
| --- | --- | --- | --- |
| Preset Resonance | `app/src/lib/assets/themes/` | Ya | Ya |
| Ditambahkan pengguna lewat "Tambah karakter" | IndexedDB perangkat itu | Tidak | Tidak |
| `data/tema/` di komputer pengembang | Folder lokal, disajikan server Vite di `/tema` | Tidak | Tidak |
| Tema tambahan di `app/static/tema/` | Repo | Ya | Ya |

The Shorekeeper menjadi tema awal. Resonance menyimpan pilihan tema pengguna di browser. Aksen untuk mode Malam dan Siang dihitung dari warna dasar masing-masing tema.

## Ilustrasi preset Resonance

Latar lanskap dihasilkan dengan ImageGen bawaan sebagai ilustrasi anime orisinal berasio 16:9. Bagian kiri dibuat tenang untuk teks dan kontrol, dengan fokus terang di kanan agar tetap terbaca saat gambar dipotong di ponsel. Setiap berkas WebP mempunyai thumbnail untuk kartu tema.

| Preset | Beranda | Sedang Diputar | Referensi |
| --- | --- | --- | --- |
| The Shorekeeper | Pantai kobalt dan kupu-kupu bioluminesen | Gua pasang dan riak biru di bawah bulan | [Zerochan](https://www.zerochan.net/4357213) |
| Jinhsi | Puncak karst dan gerbang batu putih | Paviliun bernuansa giok di tepi kolam berkabut | [Zerochan](https://www.zerochan.net/4206497) |
| Changli | Lembah basal saat senja dengan lengkung daun maple merah | Teras basal dengan bingkai bundar dan cahaya ambar | [Zerochan](https://www.zerochan.net/4252148) |
| Camellya | Taman malam, lengkung batu tua, dan bunga camellia | Camellia merah di depan kaca rumah kaca yang dibasahi hujan | [Zerochan](https://www.zerochan.net/4357000) |
| Chisa · Benang merah | Benang sutra merah di peron yang diguyur hujan | Potret karya Ruzhai | [Ruzhai di Zerochan](https://www.zerochan.net/4520705) |
| Chisa · Potret | Potret karya Ruzhai | Benang sutra merah di peron hujan | [Ruzhai di Pixiv](https://www.pixiv.net/en/artworks/131630794) |

Tema pribadi yang punya satu gambar memakainya di kedua adegan. **Efek visual tema** mengatur transisi latar dan gerakan kecil mengikuti kursor. Preferensi pengurangan gerak perangkat juga berlaku.

## Hak cipta

Pengguna mengonfirmasi izin publikasi untuk Chisa · Potret. Kredit Ruzhai tercantum di Pengaturan saat tema itu aktif, serta di pratinjau dan layar pemutar saat potret tersebut ditampilkan.

Gambar Wuthering Waves di `data/tema/` adalah karya resmi Kuro Games, dipakai untuk pratinjau pribadi. Pedoman karya turunan mereka ([halaman resmi](https://wutheringwaves.kurogames.com/p/en/produce.html)) tidak mencakup perangkat lunak dan melarang membagikan ulang materinya, dan proyek nonkomersial tidak dikecualikan. Karena itu:

- jangan memindahkan isi `data/tema/` ke `app/static/`, rilis GitHub, atau server publik;
- fan art butuh izin dari senimannya masing-masing;
- pengguna dapat menambahkan gambar pribadi melalui pemilih tema.

## Format `tema.json`

Gambar diletakkan di folder yang sama dengan `tema.json`: `<file>.webp` (maksimal 2560 px) dan `<file>-kecil.webp` (480 px, untuk kartu pilihan dan latar kabur).

```json
[
  {
    "id": "contoh-senja",
    "file": "senja",
    "name": "Senja",
    "accent": "#f2c14e",
    "focus": { "x": 0.68, "y": 0.4 },
    "ratio": 1.7778,
    "credit": "Nama seniman",
    "creditUrl": "https://contoh.id"
  }
]
```

- `accent`: warna dasar. Varian untuk tema malam dan siang dihitung di `app/src/lib/theme/color.ts` sampai kontrasnya minimal 4,5:1.
- `focus`: titik yang harus selalu terlihat, biasanya wajah. 0,0 adalah kiri atas. Di layar lebar titik ini jatuh di sepertiga kanan, di ponsel di tengah paruh atas.
- `credit`: tampil di bawah nama tema aktif di Pengaturan.
