# Berkas ekspor untuk Displan

Dibuat lewat **Anggaran → Ekspor untuk Displan**. Satu berkas JSON (UTF-8) berisi satu DPA, DPPA, atau pergeseran yang berlaku, anggaran kas 12 bulan, dan realisasi satu bulan. Aerarium tidak terhubung ke Displan; berkasnya diunggah sendiri.

## Isi, format versi 1

| Bagian | Isi |
|---|---|
| `meta` | `format` ("aerarium-displan"), `versi` (1), pembuat, waktu dibuat (UTC), dan judul |
| `dpa` | `tahun`, `jenis`, `nama`, `pergeseran_ke`, `nomor`, `tanggal`, `total_pagu` |
| `anggaran_kas` | Tiap sub kegiatan: `kode`, `uraian`, `pagu`, 12 angka `bulan`, dan `rekening` dengan isian yang sama |
| `snapshot` | `tahun`, `bulan` (1–12), dan `catatan` |
| `detail` | Baris sub kegiatan dan rekening: `pagu`, `realisasi_bulan_ini`, `realisasi_sd_bulan_ini`, `sisa` |

- `jenis` berisi `DPA`, `DPPA`, `PERGESERAN_DPA`, atau `PERGESERAN_DPPA`
- `dpa.nomor` bisa `null`, karena yang wajib di tag resmi hanya tanggal pengesahannya
- Tanpa realisasi, `snapshot` berisi `null` dan `detail` berisi `[]`
- Nominal berupa angka rupiah, paling banyak dua desimal, dan nonnegatif. Kecuali `realisasi_bulan_ini`, yang bisa minus bila LPJ memuat koreksi
- Kode sub kegiatan ditulis lengkap dengan nol di depan, misalnya 2.13.01.2.01.0006
- Item belanja dan data pegawai tidak ikut

## Kapan ditolak

- Belum ada tag DPA, atau tanggal pengesahannya kosong
- Jumlah 12 bulan sebuah rekening berbeda dari pagunya
- Pagu di laporan realisasi berbeda Rp1 atau lebih dari DPA, misalnya karena laporannya dibuat sebelum pergeseran
- Realisasi sejak Januari minus, atau melebihi pagu
- Kode sub kegiatan tidak lengkap
