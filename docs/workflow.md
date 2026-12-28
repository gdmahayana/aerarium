# Pengembangan Aerarium

## Menyiapkan

Prasyarat dan cara menjalankan ada di [README](../README.md#menjalankan-dari-kode-sumber). Dependensi sistem di Arch Linux:

```bash
sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl \
  appmenu-gtk-module gtk3 libappindicator-gtk3 librsvg
```

Untuk distro lain, lihat [Prerequisites Tauri](https://v2.tauri.app/start/prerequisites/).

### Mencoba tanpa menyentuh data kerja

Di Linux, arahkan folder data ke tempat lain:

```bash
env XDG_DATA_HOME=/tmp/aerarium-uji pnpm tauri dev
```

## Memeriksa perubahan

```bash
cargo test --manifest-path src-tauri/Cargo.toml   # tes logika dan migrasi
pnpm check                                        # tipe TypeScript dan Svelte
pnpm build                                        # build tampilan
```

`pnpm check` masih melaporkan 2 galat lama di `src/routes/dokumen/[id]/sipd/+page.svelte`, halaman model lama yang tidak lagi ditautkan. Pastikan tidak ada galat baru.

Perubahan tampilan perlu dicoba di aplikasi aslinya (`pnpm tauri dev`), di tema terang dan gelap. Ukuran jendela terkecil adalah 1100 x 680.

## Branch

| Branch | Isi |
|---|---|
| `main` | Versi stabil |
| `dev` | Pengembangan. Pull request ditujukan ke sini |
| `feat/`, `fix/`, `docs/`, `refactor/` | Satu perubahan, digabung ke `dev` |

Nomor versi mengikuti [Semantic Versioning](https://semver.org/).

## Rilis

1. Samakan nomor versi di `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, dan `paket/arch/PKGBUILD`.
2. Tulis catatannya di `docs/rilis/v<versi>.md`.
3. Setelah digabung, buat tag `v<versi>` dan kirim ke GitHub.
4. Buka draf rilis di GitHub, periksa `windows.png` dan `arch.png`, hapus kedua gambar itu, lalu terbitkan.

GitHub Actions (`.github/workflows/rilis.yml`) membuat pemasang Windows dan paket Arch, memasang dan membukanya, lalu menyiapkan draf rilis bila keduanya berhasil. Pull request yang mengubah berkas pemaketan menjalankan langkah yang sama tanpa membuat draf.

Tag `v0.1.1` sampai `v0.4.3` (November 2026) berasal dari model lama dan tidak punya paket siap pasang.

## Commit

Pesan commit mengikuti [Conventional Commits](https://www.conventionalcommits.org/) dalam bahasa Indonesia:

```
feat: tambah impor SHS dari Excel
fix: perbaiki jumlah pagu per kegiatan
docs: perbarui README
refactor: pisahkan pencarian SHS
test: tambah tes migrasi
```

## Konvensi kode

### Umum

- Nama di kode dan teks di aplikasi memakai bahasa Indonesia.
- Istilah di layar mengikuti istilah penganggaran dan SIPD.
- Aturan yang berasal dari peraturan ditulis bersama sumbernya: nomor peraturan dan halamannya.

### Rust

- Logika bisnis ada di `src-tauri/src/commands`. Perintah Tauri di `lib.rs` hanya membuka database dan memanggilnya.
- Perintah baru didaftarkan di `invoke_handler` pada `lib.rs`.
- Galat dikembalikan sebagai `Result` dengan pesan yang bisa dipahami perencana. `unwrap()` hanya untuk tes.
- Nilai SQL selalu lewat parameter.
- Perubahan ke beberapa tabel memakai transaksi. Fungsi yang membaca lalu menulis memakai transaksi `Immediate`.

### Svelte

- Memakai Svelte 5 runes dan TypeScript.
- Pesan ke pengguna lewat `toast` dan `tanya` (`src/lib/stores`), bukan `alert()` atau `confirm()`.
- Nominal ditampilkan lengkap, misalnya Rp 1.200.000.000.
- Daftar sub kegiatan selalu memuat program dan kegiatannya, lewat `KepalaKegiatan.svelte` atau `JalurKegiatan.svelte`.
- Halaman kerja menampilkan spesifikasi, kode, dan catatan langsung di baris. Menu ⋯ hanya untuk tindakan yang jarang dipakai.
- Tautan kembali (←) hanya ada di halaman yang tidak punya menu sendiri.

### Database

Cara menambah migrasi ada di [Database](database.md#menambah-perubahan-skema).

## Data uji

Repositori ini terbuka untuk umum. Pakai data karangan di tes, tangkapan layar, issue, dan pull request. Jangan menyertakan RKA, DPA, LPJ, data pegawai, atau file `aerarium.db` yang asli.
