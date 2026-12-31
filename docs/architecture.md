# Arsitektur Aerarium

## Prinsip

**Mendukung, bukan menggantikan.** SIPD tetap sistem resminya. Aerarium membantu pekerjaan sebelum dan sesudah data masuk ke sana.

**Data di komputer sendiri.** Seluruh data tersimpan di satu file SQLite. Aplikasi tidak membutuhkan internet, akun, atau server.

**Bebas mencoba, resmi bila berdasar hukum.** Perencana boleh mengubah isi anggaran kapan saja. Melebihi pagu, melebihi ancer-ancer, atau turun di bawah realisasi hanya ditandai. Yang dibatasi adalah tag resmi: tag hanya bisa dibuat bila dasar hukumnya lengkap.

**Riwayat tidak berubah.** Isi rekam dan tag resmi dijaga trigger database, sehingga tidak bisa diubah lewat aplikasi.

**Diperiksa dulu, baru disimpan.** Impor dan perubahan harga massal menampilkan akibatnya sebelum menulis ke database.

## Model anggaran

Satu tahun anggaran punya satu anggaran. RKA, DPA, dan DPPA bukan dokumen yang terpisah, melainkan keadaan anggaran yang sama pada waktu berbeda.

```
Bebas → PPAS → RKA → APBD → DPA → DPPA
```

- **Tahap** (`bebas`, `ppas`, `rka`, `perubahan`) dipilih perencana dan boleh berpindah maju atau mundur.
- **Tag resmi** menandai satu rekam sebagai RKA, APBD, DPA, DPPA, atau pergeseran DPA/DPPA beserta dasar hukumnya.
- **Posisi** di halaman Anggaran adalah langkah terjauh menurut tahap dan tag (`src/lib/tahap.ts`).
- **Surat Edaran** adalah acuan untuk tag RKA, bukan pemicu versi baru.

Tag di Aerarium adalah catatan perencana. Penetapan resminya tetap dokumen pemerintah daerah.

### Rekam dan uji coba

| Git | Aerarium | Tabel |
|---|---|---|
| commit | Rekam | `rekam` |
| branch | Uji coba | `uji_coba` |
| working tree | Ruang kerja | `anggaran_sub_kegiatan`, `rincian_*` |
| merge tiga sisi | Terapkan | dihitung dari `uji_coba.dasar_json` |
| tag | Tag resmi | `penetapan` |
| diff | Bandingkan | dihitung saat dibuka |

Ruang kerja selalu berisi satu cabang: anggaran utama atau satu uji coba. Saat berpindah, isi ruang kerja disimpan ke cabang asal, lalu isi cabang tujuan dimuat. Karena itu halaman penyusunan bekerja sama di cabang mana pun.

Terapkan membandingkan tiga sisi: isi saat uji coba dibuat, isi uji coba sekarang, dan anggaran utama sekarang. Perubahan yang hanya terjadi di anggaran utama tidak tertimpa. Perubahan di kedua sisi yang hasilnya berbeda diputuskan perencana.

Tag resmi dan realisasi hanya dicatat di anggaran utama.

### Susunan rincian

```
Program → Kegiatan → Sub Kegiatan → Rekening → Pengelompokan [#] → Keterangan [-] → Item
```

Program, kegiatan, dan sub kegiatan adalah katalog yang tidak terikat tahun. Sub kegiatan yang dipakai dipilih untuk tiap anggaran beserta pagunya.

Data yang harus bertahan saat berpindah uji coba, misalnya anggaran kas dan realisasi, disimpan terpisah dari ruang kerja dengan kode atau id item sebagai kuncinya.

## Lapisan kode

```
Svelte (src/)  →  perintah Tauri (lib.rs)  →  commands/*.rs  →  SQLite
```

- **Tampilan** ada di `src/routes`, dan komponen bersama di `src/lib/components`. Hitungan untuk tampilan, misalnya perkiraan kredit dan rencana gaji, ada di `src/lib/*.ts`.
- **Perintah Tauri** di `src-tauri/src/lib.rs` membuka database lalu memanggil modul yang sesuai. Perintah baca yang berat berjalan di luar thread utama.
- **Logika bisnis** ada di `src-tauri/src/commands`, satu modul per fitur. Aturan modul yang rumit ditulis di komentar awal berkasnya.
- **Skema dan migrasi** ada di `src-tauri/src/db`.

### Modul utama di `src-tauri/src/commands`

| Modul | Tugas |
|---|---|
| `anggaran`, `rincian`, `kegiatan`, `rekening`, `tahun_anggaran` | Data dasar anggaran dan katalog |
| `ruang_kerja`, `terapkan` | Rekam, uji coba, dan penerapannya |
| `bandingkan`, `anggap_sama`, `pergeseran` | Perbandingan dan pemeriksaan pergeseran |
| `bahan_rup` | Ekspor bahan Rencana Umum Pengadaan dari dua kondisi |
| `import_ssh`, `tautan_shs`, `usulan_shs`, `berkas_usulan` | SHS, tautan ke item, dan usulannya |
| `nomenklatur`, `referensi_sipd`, `impor_pagu`, `impor_rincian`, `salin` | Impor dan salin data |
| `ekspor_sipd`, `cocokkan_sipd`, `ambil_sipd` | Membaca ekspor SIPD, mencocokkannya, dan mengambil isinya ke rencana |
| `ancer_ancer`, `tempel_gaji`, `prakiraan_maju` | Alat bantu penyusunan |
| `anggaran_kas`, `banding_kas` | Anggaran kas dan perbandingannya |
| `ekspor_displan` | Berkas JSON berisi DPA, anggaran kas, dan realisasi untuk Displan |
| `realisasi`, `realisasi_fisik`, `bidang`, `laporan_realisasi`, `pdf` | Realisasi dan laporan |
| `profil` | Profil OPD |
| `cadangan` | Cadangan dan pemulihan |
| `rujukan_kode`, `jalur`, `export` | Rujukan kode, nama program dan kegiatan, dan ekspor Excel |

### Data bawaan

`src-tauri/src/data` berisi nomenklatur urusan 2.13, nama rekening belanja, kodefikasi kelompok aset, dan daftar satuan. Isinya data rujukan, bukan anggaran suatu OPD.

## Susunan folder

```
aerarium/
├── src/                    Tampilan (SvelteKit)
│   ├── routes/
│   │   ├── anggaran/       Anggaran, rincian, uji coba, bandingkan, kas, realisasi
│   │   ├── alat/           Gaji & TPP, Usulan SHS, Prakiraan Maju
│   │   ├── ssh/            Database SHS
│   │   ├── kode/           Rujukan Kode
│   │   ├── master-data/    Katalog, sumber dana, rekening, bidang
│   │   ├── cadangan/       Cadangan dan pemulihan
│   │   ├── tahun-anggaran/
│   │   └── dokumen/        Halaman model lama, tidak lagi ditautkan dari menu
│   └── lib/                Komponen, store, dan hitungan tampilan
├── src-tauri/              Aplikasi Tauri (Rust)
│   └── src/
│       ├── commands/       Logika bisnis per fitur
│       ├── db/             Skema, migrasi, dan tes database
│       ├── data/           Data bawaan
│       ├── models/         Struktur data
│       └── lib.rs          Daftar perintah Tauri
└── docs/                   Dokumentasi
```
