<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/logo/logo-latar-gelap.svg">
  <img src="docs/logo/logo-latar-terang.svg" alt="Aerarium" height="88">
</picture>

# Aerarium

> Plan with Confidence. Change with Control.

Aplikasi desktop open source untuk menyusun dan mengelola anggaran OPD/SKPD di pemerintah daerah Indonesia.

Aerarium membawa cara kerja Git ke perencanaan anggaran. Isi anggaran bisa direkam kapan saja, diubah bebas di uji coba yang terpisah, dibandingkan sampai tingkat item, lalu ditandai resmi begitu dasar hukumnya lengkap.

Aerarium bukan pengganti SIPD. Aplikasi ini adalah ruang kerja perencana di sekitar SIPD: rincian disusun dan diperiksa di sini, diketik ke SIPD, lalu dicocokkan dengan ekspornya. Aerarium tidak terhubung langsung ke SIPD; pertukaran datanya lewat berkas.

**Status:** masih dikembangkan. Versi siap pasang untuk Windows dan Arch Linux ada di [halaman rilis](https://github.com/gdmahayana/aerarium/releases).

## Yang bisa dilakukan

**Menyusun**
- Rincian belanja per sub kegiatan: rekening, pengelompokan, keterangan, dan item, dengan koefisien bertingkat dan PPN
- Database SHS (SSH, SBU, HSPK, ASB) dari Excel SIPD. Harga rencana dan harga resmi dipisah, dan selisihnya ditampilkan sebelum diterapkan
- Alat bantu Gaji & TPP, Usulan SHS, Prakiraan Maju, dan ancer-ancer pagu
- Salin rincian dari tahun lain, atau impor dari CSV

**Merekam dan mencoba**
- Rekam isi lengkap anggaran, lalu pulihkan kapan saja
- Beberapa uji coba berdampingan, yang diterapkan ke anggaran utama per perubahan
- Tag resmi RKA, APBD, DPA, DPPA, dan pergeserannya, yang hanya bisa dibuat bila dasar hukumnya diisi
- Pemeriksaan pergeseran: apa yang bergeser dan siapa yang menyetujui menurut Permendagri 77/2020

**Memeriksa dan memasukkan ke SIPD**
- Bandingkan dua kondisi anggaran mana pun sampai tingkat item
- Cocokkan rencana dengan ekspor Excel atau ZIP dari SIPD
- Lembar input yang mengikuti urutan formulir SIPD, dengan tanda item yang sudah diketik

**Melaksanakan**
- Anggaran kas per bulan sampai volume tiap item, dibandingkan dengan realisasinya
- Realisasi keuangan dari LPJ SIPD, termasuk penjagaan kredit
- Realisasi fisik lewat lembar Excel per bidang, serta laporan PDF dan Excel

**Data**
- Tersimpan di komputer sendiri, tanpa akun dan tanpa server
- Cadangan manual atau otomatis tiap hari, dan pemulihan yang bisa dibatalkan

Cara memakainya langkah demi langkah ada di [panduan penggunaan](docs/panduan.md). Penjelasan tiap fitur, termasuk yang belum ada, dapat dibaca di [docs/features.md](docs/features.md).

## Padanan dengan Git

| Git | Aerarium | Artinya |
|---|---|---|
| commit | Rekam | Isi lengkap anggaran pada satu saat, tidak bisa diubah |
| branch | Uji coba | Skenario terpisah yang bebas diubah |
| merge | Terapkan | Perubahan dari uji coba dipilih satu per satu untuk masuk ke anggaran utama |
| tag | Tag resmi | Rekam yang punya dasar hukum: RKA, APBD, DPA, DPPA, atau pergeseran |
| diff | Bandingkan | Selisih dua kondisi sampai tingkat item |
| log | Riwayat | Rekam, tag, dan pergeseran menurut waktu |

## Memasang

Unduh dari [halaman rilis](https://github.com/gdmahayana/aerarium/releases):

- **Windows 10/11 (64-bit):** jalankan `Aerarium_<versi>_x64-setup.exe`. Berkasnya belum bertanda tangan digital, jadi SmartScreen bisa menampilkan peringatan; pilih **More info**, lalu **Run anyway**.
- **Arch Linux dan turunannya:** `sudo pacman -U aerarium-<versi>-1-x86_64.pkg.tar.zst`

`SHA256SUMS` di halaman yang sama dipakai untuk memeriksa keutuhan unduhan.

## Menjalankan dari kode sumber

### Prasyarat

- [Rust](https://rustup.rs/) stable, versi 1.90 atau lebih baru
- [Node.js](https://nodejs.org/) 20.19 ke atas, atau 22.12 ke atas
- [pnpm](https://pnpm.io/) 10
- Dependensi sistem Tauri menurut sistem operasinya: [Prerequisites Tauri](https://v2.tauri.app/start/prerequisites/)

Pengembangan dilakukan di Linux. Di Windows, tes otomatis dan pemasangannya diperiksa tiap rilis, tetapi pemakaian sehari-harinya belum banyak dicoba. macOS didukung Tauri, tetapi Aerarium belum diuji di sana.

### Mode pengembangan

```bash
git clone https://github.com/gdmahayana/aerarium.git
cd aerarium
pnpm install
pnpm tauri dev
```

Build pertama mengompilasi semua dependensi Rust, jadi perlu beberapa menit.

### Membuat aplikasi terpasang

```bash
pnpm tauri build
```

Hasilnya ada di `src-tauri/target/release/bundle/`.

### Langkah pertama di aplikasi

1. Isi **Profil OPD** yang muncul saat aplikasi pertama dibuka, lalu buat tahun anggaran di kiri atas.
2. Lengkapi **Master Data**. Nomenklatur urusan 2.13 (Pemberdayaan Masyarakat dan Desa) terpasang bila itu bidang urusan OPD Anda; urusan lain, akun, dan sumber dana bisa diimpor dari Excel SIPD.
3. Impor harga di **Database SHS**.
4. Tambahkan sub kegiatan dan pagunya di **Rincian Belanja**, lalu isi rinciannya.
5. Nyalakan cadangan otomatis lewat **Cadangan data** di kiri bawah.

## Teknologi

| Bagian | Teknologi |
|---|---|
| Kerangka desktop | Tauri v2 |
| Tampilan | Svelte 5, SvelteKit, TypeScript, Tailwind CSS |
| Logika dan data | Rust, SQLite (rusqlite, sudah termasuk di aplikasi) |
| Excel dan PDF | calamine, rust_xlsxwriter, pdf-writer |
| Build | Vite, pnpm |

## Dokumentasi

| Dokumen | Isi |
|---|---|
| [Panduan penggunaan](docs/panduan.md) | Langkah memasang dan memakai aplikasi, dengan gambar |
| [Fitur](docs/features.md) | Cara kerja tiap fitur dan yang belum ada |
| [Arsitektur](docs/architecture.md) | Prinsip, model anggaran, dan susunan kode |
| [Database](docs/database.md) | Lokasi data, tabel, dan migrasi |
| [Pengembangan](docs/workflow.md) | Branch, pengujian, dan konvensi kode |

## Berkontribusi

Kontribusi disambut baik.

1. Fork repositori, lalu buat branch, misalnya `feat/nama-fitur`.
2. Baca konvensi dan cara menguji di [docs/workflow.md](docs/workflow.md).
3. Buat pull request ke branch `dev`.

**Jangan menyertakan data anggaran asli atau data pegawai** di issue, pull request, tangkapan layar, maupun berkas uji. Repositori ini terbuka untuk umum.

## Lisensi

[GNU Affero General Public License v3.0](LICENSE). Aerarium bebas dipakai, dipelajari, diubah, dan disebarkan. Versi yang diubah lalu disebarkan, atau dijalankan sebagai layanan jaringan, harus membuka kode sumbernya dengan lisensi yang sama.
