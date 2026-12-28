# Database Aerarium

Seluruh data ada di satu file SQLite. Definisi lengkap tiap tabel, beserta alasan di baliknya, ada di
[`src-tauri/src/db/schema.rs`](../src-tauri/src/db/schema.rs). Dokumen ini adalah petanya.

## Lokasi

| Sistem | Lokasi |
|---|---|
| Linux | `~/.local/share/aerarium/aerarium.db` |
| Windows | `C:\Users\<user>\AppData\Roaming\aerarium\aerarium.db` |
| macOS | `~/Library/Application Support/aerarium/aerarium.db` |

Di Linux, `XDG_DATA_HOME` mengganti folder dasarnya. Ini berguna untuk mencoba aplikasi tanpa menyentuh data kerja; lihat [Pengembangan](workflow.md#mencoba-tanpa-menyentuh-data-kerja).

File ini memuat isi anggaran. Jangan mengunggahnya ke repositori atau issue.

## Tabel

### Anggaran

| Tabel | Isi |
|---|---|
| `tahun_anggaran` | Daftar tahun dan tahun yang aktif |
| `anggaran` | Satu baris per tahun: tahap, uji coba yang sedang dimuat, dan pilihan ancer-ancer |
| `surat_edaran` | Surat Edaran yang menjadi acuan tag RKA |
| `anggaran_sub_kegiatan` | Sub kegiatan yang dipakai di satu anggaran, beserta pagu dan targetnya |
| `rincian_rekening` | Rekening belanja di satu sub kegiatan |
| `rincian_pengelompokan` | Pengelompokan `[#]`, jenisnya, dan sumber dananya |
| `rincian_keterangan` | Keterangan `[-]` |
| `rincian_item` | Item: koefisien 1 sampai 4, harga, PPN, tautan SHS, dan realisasi |

`anggaran_sub_kegiatan` dan `rincian_*` adalah ruang kerja. Isinya milik anggaran utama atau satu uji coba, sesuai `anggaran.uji_coba_aktif_id`. Selama uji coba dimuat, isi anggaran utama disimpan di `anggaran.isi_utama_json`.

### Rekam, uji coba, dan tag

| Tabel | Isi |
|---|---|
| `rekam` | Isi lengkap anggaran pada satu saat (JSON) beserta jumlahnya |
| `uji_coba` | Isi tiap uji coba, dan isi anggaran utama saat uji coba dibuat (`dasar_json`) |
| `penetapan` | Tag resmi: jenis, dasar hukum, rekam yang ditandai, dan persetujuan pergeseran |
| `jejak_rekam` | Catatan pembuatan tag dan perbaikan dasar hukumnya |

### Katalog dan harga

| Tabel | Isi |
|---|---|
| `master_program`, `master_kegiatan`, `master_sub_kegiatan` | Nomenklatur dengan nama awalnya. Id dan kodenya sama untuk semua tahun |
| `rekening` | Kode dan nama awal rekening |
| `nama_tahun` | Nama, kinerja, indikator, dan satuan yang berubah sejak satu tahun |
| `sumber_dana` | Sumber dana per tahun |
| `shs`, `shs_rekening` | Standar harga rencana dan resmi, dan rekening tiap item |
| `kode_barang` | Nama kelompok barang |
| `bidang`, `sub_kegiatan_bidang` | Tag bidang dan sub kegiatan yang dipegangnya |

### Alat bantu penyusunan

| Tabel | Isi |
|---|---|
| `ancer_ancer`, `ancer_ancer_item`, `ancer_ancer_sub` | Ancer-ancer pagu, item yang memakainya, dan sub kegiatan yang terkena |
| `hitungan_gaji` | Isian Gaji & TPP: jumlah per rekening, tanpa data pegawai |
| `usulan_shs`, `usulan_shs_item` | Usulan SHS dan itemnya |
| `prakiraan_maju`, `prakiraan_maju_sub` | Persen kenaikan dan angka pengganti per sub kegiatan |

### Pencocokan dengan SIPD

| Tabel | Isi |
|---|---|
| `unggahan_sipd` | Isi sub kegiatan menurut ekspor SIPD, terpisah dari rencana |
| `centang_sipd` | Item yang sudah diketik di SIPD |
| `anggap_sama` | Perbedaan kecil yang dianggap sama |

Kunci `centang_sipd` dan `anggap_sama` memuat nilainya, bukan id item. Tandanya gugur sendiri begitu nilainya berubah.

### Pelaksanaan

| Tabel | Isi |
|---|---|
| `anggaran_kas`, `anggaran_kas_item` | Rencana per bulan: nominal per rekening dan volume per item |
| `anggaran_kas_catatan` | Anggaran kas yang sudah disampaikan ke Kuasa BUD |
| `realisasi_rekening` | Realisasi per rekening per bulan dari LPJ SIPD |
| `kebutuhan_rekening` | Kebutuhan setahun yang ditulis sendiri untuk penjagaan kredit |
| `realisasi_volume` | Realisasi fisik per item per bulan |
| `cara_fisik` | Metode realisasi fisik yang diganti dari bawaannya |

### Lainnya

| Tabel | Isi |
|---|---|
| `pengaturan` | Pilihan yang berlaku untuk seluruh aplikasi |
| `migrasi` | Versi skema yang sudah diterapkan |
| `arsip_dokumen` | Salinan dokumen dari model lama (v0.4.x), dibuat migrasi 10 |

## Yang tidak bisa diubah

Trigger SQLite menolak perubahan berikut:

- Isi `rekam`. Rekam yang belum diberi tag masih bisa dihapus.
- Isi `penetapan`, termasuk menghapusnya. Yang bisa diperbaiki hanya dasar hukumnya.
- `anggaran_kas_catatan`, diubah maupun dihapus.

## Migrasi

Daftar migrasi ada di [`src-tauri/src/db/migrasi.rs`](../src-tauri/src/db/migrasi.rs). Saat aplikasi dibuka:

1. Database baru langsung dibuat dengan skema terbaru.
2. Database lama disalin dulu ke `aerarium.db.bak-v<versi>` di folder yang sama, lalu dimigrasikan bertahap.
3. Tiap migrasi berjalan dalam satu transaksi. Bila gagal atau merusak relasi data, migrasi itu dibatalkan.

### Menambah perubahan skema

1. Ubah `schema.rs`, yang selalu memuat skema terbaru.
2. Tambahkan entri di `DAFTAR` pada `migrasi.rs`, lalu naikkan `VERSI_TERBARU`. Tabel yang sepenuhnya baru cukup memakai langkah kosong, karena `schema.rs` dijalankan setelah migrasi.
3. Tulis tes untuk database lama di `src-tauri/src/db/tests*.rs`.
4. Jangan mengubah migrasi yang sudah digabung.
