# Fitur Aerarium

> Plan with Confidence. Change with Control.

## Status

- ✅ Selesai
- 🚧 Dalam pengerjaan
- 📋 Direncanakan
- 🔮 Roadmap jauh

## Modul Inti

### 1. Manajemen Tahun Anggaran dan Dokumen
Status: 🚧

- Tambah dan kelola tahun anggaran
- Buat dokumen RKA-SKPD dipicu oleh SE resmi
- State machine dokumen: draft → konsep → ditetapkan → dikunci → diarsipkan
- Salin seluruh rincian saat versi baru dibuat
- Kunci versi lama saat versi baru dibuat
- Hanya versi terakhir yang bisa ditetapkan menjadi DPA-SKPD

### 2. Import SSH/SHBJ
Status: 🚧

- Import dari file Excel SIPD
- Validasi format dan struktur file
- Update database harga per tahun anggaran
- Cari dan filter data SSH

### Import Nomenklatur
Status: ✅

- Katalog urusan 2.13 (Pemberdayaan Masyarakat dan Desa) terpasang otomatis satu kali,
  tanpa menimpa isian yang sudah ada
- Import program, kegiatan, dan sub kegiatan beserta kinerja, indikator, dan satuan
  dari CSV nomenklatur Kemendagri (Master Data → Impor Nomenklatur)
- Katalog tidak terikat tahun; sub kegiatan tiap tahun dipilih di anggaran sesuai Renja
- Hasil diperiksa dulu sebelum disimpan; isian yang berbeda hanya diganti bila diminta

### Impor Data Referensi dari SIPD
Status: ✅

- Membaca Excel dari tombol Unduh Excel di SIPD: Nomenklatur, Akun, Sumber Dana, dan Daftar Satuan
  (Master Data → Impor dari SIPD). Beberapa berkas bisa dipilih sekaligus; jenisnya dikenali dari judul kolom
- Hasil diperiksa dulu sebelum disimpan. Data yang tidak ada di berkas tidak dihapus, id tidak berubah, dan
  nama yang berbeda hanya diganti bila diminta
- Program penunjang (`X.XX.01`) masuk ke bidang urusan dinas. Sub kegiatan otonomi khusus serta akun
  pendapatan dan pembiayaan hanya ikut bila dicentang
- Sumber dana yang sudah dipakai dipasangkan dengan kode SIPD; bila namanya ada dua, kodenya bisa dipilih
- Daftar satuan hanya mengganti saran isian

### Import Pagu Sub Kegiatan
Status: ✅

- Import sub kegiatan dan pagu ke anggaran tahun aktif dari CSV berkolom `kode`, `pagu`,
  dan opsional `target` (Rincian Belanja → Impor Pagu)
- Kode dicocokkan dengan Master Data; pagu yang berbeda hanya diganti bila diminta

### Import Rincian Belanja
Status: ✅

- Import rincian sampai item dari CSV, satu baris per item (Rincian Belanja → Impor Rincian).
  Daftar kolomnya ada di awal `src-tauri/src/commands/impor_rincian.rs`
- Jumlah tiap item dihitung ulang; satu baris yang salah membatalkan seluruh impor
- Rincian yang sudah ada hanya diganti bila diminta; yang sudah ada realisasi tidak diganti
- Kondisi sebelum dan sesudah impor direkam otomatis

### 3. Penyusunan Rincian Belanja
Status: 📋

- Tambah kegiatan dan sub kegiatan
- Pilih item dari database SSH
- Input volume, satuan, harga
- Mapping ke kode rekening
- Kalkulasi otomatis total per rekening dan sub kegiatan
- Kalkulasi otomatis total per kegiatan dan dokumen

### 3a. Ancer-ancer Pagu
Status: ✅

- Opsional per tahun anggaran, mati dari awal, dan hanya tampil sebelum tahap RKA
- Daftar batas belanja dari Bapeda ditempel dari spreadsheet atau diisi manual
- Item rincian ditandai memakai ancer-ancer mana; terlihat persen terpakai dan sub kegiatannya
- Perencana memilih sub kegiatan mana yang terkena; bawaannya program penunjang
- Angka Bapeda tetap; pergeseran antar baris terbaca dari rincian yang diinput, dan totalnya dicocokkan dengan total Bapeda
- Hanya penunjuk: melebihi ancer-ancer tidak menghalangi, dan penandanya tidak masuk rekam atau tag resmi

### 4. Rekam (commit)
Status: ✅

- Simpan isi lengkap anggaran sampai item kapan saja, dengan pesan opsional
- Pulihkan isi dari rekam mana pun; isi sebelumnya direkam otomatis
- Isi rekam tidak bisa diubah. Rekam bebas dihapus selama belum diberi tag resmi
- Dibuat otomatis saat ganti tahap, memberi tag pada isi saat ini, dan salin dari tahun lain

### 5. Uji Coba (branch)
Status: ✅

- Beberapa skenario berdampingan, terpisah dari anggaran utama
- Tidak ada isian wajib atau peringatan saat mengubah isi
- Lanjutkan, ubah nama, atau buang
- Terapkan (merge) per perubahan: pilih item, pengelompokan, pagu, atau sub kegiatan yang masuk ke anggaran utama.
  Yang hanya berubah di anggaran utama sejak uji coba dibuat tetap, dan yang berubah di keduanya diputuskan sendiri
- Tag resmi dan realisasi hanya dicatat di anggaran utama

### Prakiraan Maju
Status: ✅

Perkiraan kebutuhan tahun berikutnya per sub kegiatan (menu Susun → Prakiraan Maju), untuk isian
Alokasi Tahun +1 di RKA. Dasarnya Permendagri 77/2020 tentang penyusunan RKA-SKPD.

- Hitungannya pagu ditambah persen kenaikan belanja pegawai, barang dan jasa, modal, dan lainnya, menurut susunan rincian tiap sub kegiatan. Persennya diisi perencana, tidak ada bawaan
- Tiap sub kegiatan bisa diganti dengan angka sendiri, atau 0 kalau tidak dianggarkan lagi
- Angka dari RKA Rekap Belanja bisa ditempel. Baris bernilai nol dilewati karena biasanya berarti belum diisi
- Ekspor Excel. Tidak masuk ke rekam atau tag resmi, dan rincian belanja tidak berubah
- Belum ada: memakai prakiraan ini sebagai pagu awal tahun berikutnya, dan tahun N+2 untuk PPAS

### Halaman Anggaran
Status: ✅

Dari atas ke bawah: posisi sekarang (Bebas → PPAS → RKA → APBD → DPA → DPPA), langkah berikutnya,
angka penting (pagu, rincian belanja, sisa pagu), dan riwayat.

- Posisi adalah langkah terjauh menurut kolom `tahap` dan tag resmi; centang berarti tagnya punya dasar hukum lengkap (`src/lib/tahap.ts`)
- Klik satu langkah untuk membaca artinya, pindah ke sana, atau mengelola tagnya. Surat Edaran ada di langkah RKA
- Riwayat menggabungkan rekam, tag, dan pergeseran dari anggaran utama dan uji coba yang sedang dikerjakan

### Navigasi
Status: ✅

- Tautan kembali (←) hanya ada di halaman yang tidak punya menu sendiri, dan mengarah ke halaman pembukanya
- Menu mengikuti urutan kerja: Susun, Periksa, Laksanakan, lalu Rujukan (Database SHS, Rujukan Kode, Master Data).
  Halaman hanya menjadi tab bila isinya satu pekerjaan, misalnya "SHS rencana ke resmi" di Database SHS (`TabShs.svelte`)
- Cadangan Data dibuka dari baris keadaannya di bawah menu
- Rujukan kode menamai tingkat atas kode barang (mis. 1.1.12 Persediaan) dari daftar kodefikasi `src-tauri/src/data/kelompok-aset.csv`,
  karena file SHS hanya memuat nama tingkat keenam. Nama yang tersimpan sendiri atau dari SHS didahulukan
- Kotak "Sedang mengisi" di bilah samping menunjukkan yang sedang diisi (anggaran utama atau uji coba). Dari sana bisa
  merekam, berganti atau membuat uji coba, dan membuka penerapannya tanpa pindah halaman (`BilahKerja.svelte`)
- Daftar sub kegiatan selalu memuat program dan kegiatannya: judul di daftar (`KepalaKegiatan.svelte`), satu baris
  di halaman atau kartu yang memuat satu sub kegiatan (`JalurKegiatan.svelte`), dan baris judul di ekspor (`jalur.rs`)
- Sebelumnya dan Berikutnya di halaman rincian mengikuti pencarian dan saringan di daftar sub kegiatan
- Tahun anggaran dikelola lewat pilihan tahun di kiri atas
- Realisasi satu menu dengan tab Keuangan, Fisik, serta Rekap dan laporan (`TabRealisasi.svelte`)
- Rincian halaman mengikuti fungsinya: halaman kerja (rincian satu sub kegiatan, lembar input SIPD) menampilkan
  spesifikasi, kode, dan catatan langsung di baris. Hanya tindakan yang jarang dipakai yang ada di menu ⋯ (`MenuTombol.svelte`)
- Lembar input SIPD menampilkan semua isian sesuai form SIPD; "Hanya isian yang berubah" untuk memeriksa cepat

### Tag Resmi (tag)
Status: ✅

Menandai satu rekam anggaran utama, atau isi anggaran utama saat ini, sebagai riwayat resmi.
Tag hanya bisa dibuat kalau dasar hukumnya lengkap:

| Tag | Dasar yang wajib diisi |
|---|---|
| RKA | Surat Edaran Kepala Daerah |
| APBD | Nomor dan tanggal Perda APBD dan Perkada Penjabaran |
| DPA | Perda APBD, Perkada Penjabaran, dan tanggal pengesahan DPA |
| DPPA | Perda dan Perkada Perubahan APBD, dan tanggal pengesahan DPPA |
| Pergeseran DPA / DPPA | Persetujuan pejabat sesuai tingkat pergeserannya, dan tanggal pengesahan PPKD |

- Rekam yang diberi tag terkunci dan tag tidak bisa dihapus; nomor dan tanggal dasar hukumnya bisa diperbaiki, dan nilai lamanya tercatat di jejak_rekam
- Tidak menghalangi apa pun: anggaran utama dan uji coba tetap bebas diubah

### Pergeseran
Status: ✅

Membaca apa yang bergeser dari DPA, DPPA, atau pergeseran terakhir ke uji coba atau anggaran
utama, lalu menunjukkan penyetujunya. Tombol **Geser anggaran** muncul di halaman Anggaran
setelah ada tag DPA; halaman Pergeseran hanya terbuka untuk memproses satu pergeseran. Dasarnya Permendagri 77/2020,
Lampiran, hlm. 332–334:

| Yang bergeser | Penyetuju |
|---|---|
| Total anggaran, atau antar program, kegiatan, sub kegiatan, kelompok, jenis belanja | Lewat Perubahan APBD; dalam kondisi tertentu ketetapan Kepala Daerah dan pemberitahuan kepada pimpinan DPRD |
| Antar objek dalam jenis yang sama | Sekretaris Daerah |
| Antar rincian objek atau sub rincian objek | PPKD |
| Isi dalam sub rincian objek yang sama, jumlahnya tetap | Pengguna Anggaran |

- Kurang dan tambah dipasangkan dari tingkat terbawah ke atas, jadi satu rencana bisa memuat beberapa jenis; semua penyetujunya wajib diisi saat dicatat
- Sebelum Perubahan APBD namanya Pergeseran DPA 1, 2, dan seterusnya; setelah tag DPPA penomorannya mulai lagi sebagai Pergeseran DPPA 1
- Item yang anggaran barunya di bawah realisasi ditandai, tidak dihalangi
- Tanpa tag DPA pun rencana bisa diperiksa terhadap tag atau rekam lain, hanya belum bisa dicatat
- Sumber dana atau jenis pengelompokan yang berganti hanya ditampilkan, karena penyetujunya tidak disebut di aturan itu
- Selisih di bawah Rp1 dianggap pembulatan

### Anggaran Kas
Status: ✅

Rencana penarikan dana per bulan tiap rekening (menu Laksanakan → Anggaran Kas). Dasarnya PP 12/2019
pasal 134 dan Permendagri 77/2020, Lampiran, hlm. 225–228:

- Dihitung dari tag DPA, DPPA, atau pergeseran terakhir. Sebelum ada DPA, dari anggaran utama. Uji coba tidak memengaruhinya
- Yang dibagi adalah volume tiap item; nominal rekening dihitung dari volume kali harga termasuk PPN. Volume tidak dipecah, kecuali belanja bersatuan Tahun yang dibagi nilainya
- Isi otomatis hanya mengisi rekening yang kosong: gaji mengikuti rencana di Gaji & TPP, item lain disebar ke 12 bulan
- Volume satu rekening atau satu sub kegiatan bisa disebar ke bulan pilihan, atau diketik per item per bulan
- Setelah pergeseran, selisihnya disesuaikan mulai bulan tertentu tanpa mengubah bulan sebelumnya
- Bila semua rekening sesuai, dicatat beserta tanggal disampaikan ke Kuasa BUD. Catatannya terkunci dan menjadi angka semula untuk perubahan berikutnya
- Ekspor Excel: format Anggaran Kas SKPD (kolom UP/GU, LS, TU diisi sendiri), rincian per rekening, per item, dan semula–menjadi
- Dibanding realisasi: rencana tiap bulan disandingkan dengan LPJ dari Realisasi Keuangan, untuk bulan itu saja dan sejak Januari, sampai sub kegiatan dan rekening. Disebut meleset bila bedanya lebih dari 10% dari rencana. Satu bulan yang laporannya belum diunggah dihitung dari laporan sesudahnya bila bisa

Belum ada: pendapatan dan pembiayaan, serta perbandingan dengan SPD.

### Salin dari Tahun Lain
Status: ✅

- Salin sub kegiatan dan rinciannya dari penetapan, rekam, atau kondisi terakhir tahun lain
- SHS dan sumber dana dicocokkan ke tahun tujuan; harga bisa ikut disesuaikan
- Realisasi tidak disalin, dan sub kegiatan yang sudah berisi dilewati

### 6. Realization Conflict Engine
Status: 📋

Deteksi benturan antara rencana perubahan dan realisasi:

| Level | Makna | Contoh |
|---|---|---|
| Critical | Melanggar integritas wajib | Pagu di bawah realisasi |
| Warning | Perlu pemeriksaan | Perubahan volume pada komponen terealisasi |
| Information | Konsekuensi perlu diketahui | Penambahan rekening baru |

Setiap benturan menampilkan:
- Objek yang terdampak
- Kondisi sebelum dan sesudah
- Nilai selisih
- Level keparahan
- Rekomendasi tindak lanjut

### 7. Budget Impact Analyzer
Status: 📋

Gambaran dampak perubahan sebelum direkam ke dokumen resmi:
- Selisih pagu per kegiatan dan sub kegiatan
- Sisa alokasi setelah memperhitungkan realisasi
- Rekening yang mengalami perubahan
- Potensi benturan dengan realisasi
- Ringkasan perubahan keseluruhan

### 8. Perbandingan Dokumen (Diff)
Status: 🚧

Sudah ada: bandingkan kondisi sekarang, uji coba, rekam, atau tag resmi sampai level item
(Anggaran → Bandingkan).
Setiap item menampilkan kode SHS dan kode kelompok barangnya untuk pencarian di SIPD.
Sumber dana dan jenis pengelompokan ikut dibandingkan.
Hasilnya bisa dibuka sebagai lembar input SIPD: A dianggap isi SIPD sekarang, B yang diketik.
Perbedaan kecil yang nominalnya sama (uraian, spesifikasi, satuan, nama kelompok, keterangan) bisa dikonfirmasi
"Anggap sama", satu per satu atau semua yang sejenis. Berlaku juga di Cocokkan SIPD dan lembar input, bisa dibatalkan,
dan perbedaannya muncul lagi bila salah satu isinya berubah. Pergeseran resmi tetap memuat semua perubahan.

Bandingkan dua versi dokumen secara terstruktur:
- RKA-SKPD v1 vs v2 — perubahan antar SE
- RKA-SKPD vs DPA-SKPD — kesesuaian setelah penetapan
- DPA-SKPD vs RKA-SKPD Perubahan — perubahan di siklus perubahan
- RKA-SKPD Perubahan vs DPPA-SKPD — kesesuaian setelah penetapan

Hasil perbandingan menampilkan:
- Data yang ditambahkan
- Data yang dihapus
- Data yang diubah (nilai lama vs baru)
- Perubahan nominal dan persentase
- Perubahan struktur rekening

### 9. Export Dokumen
Status: 📋

- Export Excel — rincian belanja terstruktur per rekening
- Export PDF — dokumen referensi input SIPD
- Format output memudahkan input manual ke SIPD

## Fitur Lanjutan

### Import Reconciliation Engine
Status: 🚧

Sudah ada (menu Periksa → Cocokkan SIPD):
- Unggah ekspor Excel RKA-Belanja SIPD per sub kegiatan, atau ZIP "Semua RKA Rincian Excel" sekaligus. Berkas ditolak bila ada jumlah yang tidak cocok
- Tiap item berstatus Belum diinput, Berbeda, Hanya di SIPD, atau Selesai, beserta isian yang berbeda
- Cek cepat dari batasan pagu dan total rincian di SIPD tanpa mengunggah berkas
- Ekspor disimpan terpisah dan tidak mengubah rencana
- Sub kegiatan tanpa ekspor bisa dianggap sama dengan rekam, tag, atau uji coba tertentu
- Lembar input: isian tiap item menurut urutan formulir SIPD, pengurangan lebih dulu, dengan tanda sudah diketik.
  Dibuka dari Cocokkan SIPD atau Bandingkan, dan tandanya sama di keduanya. Sub kegiatan yang punya ekspor selalu memakai ekspornya
- Perubahan yang sudah ada di ekspor tercentang sendiri di lembar input. Tanda manual yang belum terbukti di ekspor berikutnya gugur dan diberi peringatan

Alat bantu gaji dan TPP (menu Susun → Gaji & TPP), terpisah dari rincian:
- Rencana per bulan, THR, dan gaji ketiga belas per rekening. Iuran jaminan dan cadangan dihitung sendiri
- Yang tampil hanya rekening gaji di rincian belanja, ditambah rekening lain yang sudah punya isian. Selama rincian gajinya masih kosong, yang tampil rekening gaji dari katalog bawaan
- Bulan THR diusulkan dari tanggal Idul Fitri tahun anggaran itu dan bisa diganti
- Realisasi per bulan diketik atau ditempel dari tabel Excel yang memuat kode rekening
- Penjagaan kredit: realisasi ditambah rencana yang belum dibayar dibandingkan dengan pagu tiap rekening, beserta bulan saat kreditnya habis
- Hasilnya bisa diisikan ke rincian sub kegiatan gaji setelah diperiksa. Hanya jumlah per rekening, tanpa data pegawai
- Rincian direkam sebelum dan sesudah diisi. Rekening yang tidak ditempel tidak diubah

Usulan SHS (menu Susun → Usulan SHS), satu usulan menjadi satu berkas Excel:
- Item diambil dari rincian yang harganya tidak ada di SHS resmi, atau ditambah sendiri. Gaji dan sub kegiatan bebas SHS tidak ikut
- Kode kelompok aset terisi otomatis hanya bila daftar kodefikasi (`src-tauri/src/data/kelompok-aset.csv`) memasangkannya dengan rekening itu. Selain itu dipilih sendiri, dengan saran dari SHS resmi dan usulan lain
- Ekspor mengikuti format usulan DPMD: Kode, Uraian, Spesifikasi, Satuan, Harga, Rekening 1, Rekening 2 (bila dipakai), Kelompok (1 SSH, 2 HSPK, 3 ASB, 4 SBU)
- Usulan yang ditandai sudah diajukan masuk SHS rencana dan mengikuti perubahannya. SHS rencana bisa dipakai di semua tahap, termasuk pergeseran DPA dan DPPA
- Hasil usulan diketahui dari impor SHS resmi: isi, kelompok, dan harganya sama berarti disetujui; harga lain yang baru muncul berarti terbit dengan harga berbeda; selain itu menunggu. Harga yang sudah ada saat diajukan tidak dianggap hasil usulan
- Setelah terbit, item di rincian memakai SHS resminya beserta kode SHS dan ID Standar Harga. Harga di rincian baru berubah setelah diterapkan dari selisih harga
- Bila terbit di kelompok aset lain atau dengan uraian lain, operator memilih sendiri SHS resminya
- Dasar harga tiap item: survei 3 penyedia, tarif dari peraturan, atau gelondongan. Tiga pertanyaan singkat membantu memilihnya
- Hasil survei = rata-rata x pengali justifikasi x inflasi. Survei diekspor ke lembar Kertas Kerja, tarif dan gelondongan ke lembar Dasar Harga
- Usulan yang sudah pernah dibuat bisa diimpor dari Excel berformat sama
- Item yang harganya sudah terbit di SHS resmi ditandai. Kalau terbitnya di kelompok aset lain, kelompok itu ditampilkan dan item tetap bisa diusulkan; setelah diajukan, item di rincian tertaut ke SHS rencana di kelompok yang diusulkan. Harga di rincian tidak berubah

Belum ada:
- Memasangkan item sendiri bila dugaan aplikasi keliru

### Cadangan dan Pemulihan Data
Status: ✅

- Cadangan data (kiri bawah) menyimpan seluruh database ke satu file di folder pilihan
  operator, dan menampilkan umur cadangan terakhir. Setelah 7 hari penandanya berwarna kuning
- Otomatis tiap hari ke folder pilihan: satu file per tanggal, dibuat saat aplikasi dibuka dan
  diperbarui tiap jam kalau ada perubahan. Disimpan 30 tanggal terakhir. File hari yang sama
  dari komputer lain tidak ditimpa, dan kegagalan tampil di bilah samping
- File lama baru diganti setelah file yang baru terbukti bisa dibaca
- Sebelum memulihkan, isi cadangan dan isi sekarang ditampilkan bersebelahan. Cadangan dari
  versi lama disesuaikan dulu; cadangan dari versi yang lebih baru ditolak
- Isi sekarang disalin ke `aerarium.db.sebelum-pulih-...` sebelum diganti, jadi pemulihan
  bisa dibatalkan dari daftar salinan otomatis

### Realisasi Keuangan
Status: ✅

- Unggah LPJ Administratif (SPJ Fungsional) bulanan dari SIPD, satu berkas Excel per bulan
- Realisasi dan sisa pagu tiap rekening di semua sub kegiatan
- Penjagaan kredit, yaitu rekening yang akan kurang: gaji dari rencana di Gaji & TPP, belanja rutin dari rata-ratanya,
  dan yang lain dari kebutuhan setahun yang ditulis sendiri
- Pagu bisa dibaca dari laporan SIPD atau dari rincian yang sedang dibuka, termasuk uji coba
- Hanya nominal, karena laporan SIPD tidak memuat volume

### Realisasi Fisik
Status: ✅

- Persentase barang dan jasa yang sudah diterima, per item apa adanya
- Satu persentase per sub kegiatan untuk laporan daerah, bisa disalin ke Excel. Bawaannya
  bobot pagu, dan bisa diganti ke rata-rata biasa atau tidak digabung
- Rekap fisik dan keuangan per bidang, program, kegiatan, dan sub kegiatan,
  beserta jumlah seluruh OPD. Gaji ikut dihitung, dan angka tanpa gaji bisa ikut ditampilkan
- Laporan realisasi keuangan dan fisik dalam PDF atau Excel, dengan lampiran per item bila perlu
- Metode ditebak dari satuan dan bisa diganti per item beserta alasannya: volume, layanan per
  bulan, persen selesai, atau nilai yang diterima. Gaji dihitung dari kali pembayarannya di LPJ
- Volume item "1 Tahun" bisa dirinci sendiri, dan item yang terpenuhi di bawah pagu bisa
  dinyatakan selesai
- Tiap sub kegiatan menampilkan jumlah item yang selesai, berjalan, dan belum mulai
- Satu lembar Excel per bidang per bulan, berisi item dari sub kegiatan yang dipegangnya.
  Bidang mengisi yang diterima, nilai dibayar bila berbeda, dan buktinya
- Nilainya dicocokkan per rekening dengan LPJ bulan yang sama

### Bidang
Status: ✅

- Tag di Master Data > Bidang, dipasang ke sub kegiatan dari program mana saja
- Program penunjang otomatis dipegang Sekretariat selama belum diatur
- Berlaku untuk semua tahun anggaran

### Validasi Kesesuaian Barang dan Rekening
Status: 🔮 v0.3.x

- Cek kesesuaian item SSH dengan kode rekening
- Peringatan jika mapping tidak sesuai
- Saran rekening yang tepat

### Web App Kontributor
Status: 🔮 v1.x

- Kontributor lihat progress dokumen
- Tinggalkan komentar dan masukan
- Perencana baca komentar via desktop app
- Tidak ada edit langsung oleh kontributor

### Self-Hosting Server
Status: 🔮 v1.x

- Server OPD opsional
- Kirim dokumen ke server
- Tarik dokumen dari server
- Sinkronisasi antar perangkat

## Roadmap

### v0.1.0 — Fondasi
- Setup database + migrasi schema
- Manajemen tahun anggaran
- Import SSH/SHBJ dari Excel SIPD
- Penyusunan rincian belanja dasar
- Export Excel

### v0.2.0 — Versioning dan Simulasi
- Jejak rekam dan riwayat lengkap
- Rencana sementara (simulasi)
- Perbandingan antar dokumen
- Realization Conflict Engine
- Budget Impact Analyzer
- Export PDF

### v0.3.0 — Penguatan
- Import reconciliation engine
- Backup dan restore
- Validasi kesesuaian barang dan rekening
- Pengujian integritas database

### v1.0.0 — Self-Hosting dan Kolaborasi
- Server OPD opsional
- Web app kontributor
- Kirim dan tarik dokumen