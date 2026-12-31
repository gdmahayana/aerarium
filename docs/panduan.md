<picture>
  <source media="(prefers-color-scheme: dark)" srcset="logo/logo-latar-gelap.svg">
  <img src="logo/logo-latar-terang.svg" alt="Aerarium" height="72">
</picture>

# Panduan Penggunaan Aerarium

Aerarium adalah ruang kerja perencana di sekitar SIPD: rincian belanja disusun dan diperiksa di sini, diketik ke SIPD, lalu dicocokkan dengan hasil ekspornya. Panduan ini berlaku untuk versi 0.5.1 dan ditujukan bagi perencana atau operator anggaran. Semua angka pada gambar adalah data contoh.

- [Mengenal Aerarium](#mengenal-aerarium)
- [Memasang dan menyiapkan](#memasang-dan-menyiapkan)
- [Menyusun rincian belanja](#menyusun-rincian-belanja)
- [Merekam dan mencoba perubahan](#merekam-dan-mencoba-perubahan)
- [Memasukkan dan mencocokkan dengan SIPD](#memasukkan-dan-mencocokkan-dengan-sipd)
- [Menandai tahap resmi](#menandai-tahap-resmi)
- [Membagi anggaran kas](#membagi-anggaran-kas)
- [Mencatat realisasi](#mencatat-realisasi)
- [Mencari kode](#mencari-kode)
- [Menjaga data](#menjaga-data)
- [Bila ada masalah](#bila-ada-masalah)
- [Yang belum tersedia](#yang-belum-tersedia)

## Mengenal Aerarium

Aerarium tidak terhubung langsung ke SIPD. Pertukaran datanya lewat berkas Excel, ZIP, atau CSV, dan semua data tersimpan di komputer Anda sendiri tanpa akun.

### Istilah penting

| Istilah | Artinya |
| --- | --- |
| Anggaran utama | Isi anggaran yang dianggap berlaku untuk satu tahun |
| Uji coba | Salinan terpisah untuk mencoba perubahan. Anggaran utama tidak ikut berubah |
| Terapkan | Memasukkan perubahan pilihan dari uji coba ke anggaran utama |
| Rekam | Salinan lengkap isi anggaran pada satu saat, bisa dipulihkan kapan saja |
| Tag resmi | Tanda RKA, APBD, DPA, DPPA, atau pergeseran pada sebuah rekam. Wajib punya dasar hukum |
| SHS rencana | Harga yang belum terbit di SHS resmi |
| SHS resmi | Harga hasil impor dari Excel SIPD |

### Susunan menu

| Kelompok | Menu | Dipakai untuk |
| --- | --- | --- |
| (teratas) | Anggaran | Melihat posisi, langkah berikutnya, angka penting, dan riwayat |
| Susun | Rincian Belanja | Mengisi sub kegiatan, pagu, dan rincian sampai item |
| Susun | Gaji & TPP | Menghitung kebutuhan gaji dan menjaga kreditnya |
| Susun | Usulan SHS | Mengajukan harga yang belum ada di SHS resmi |
| Susun | Prakiraan Maju | Menghitung alokasi tahun berikutnya |
| Periksa | Rekam & Uji Coba | Menyimpan salinan dan mencoba skenario |
| Periksa | Bandingkan | Melihat selisih dua kondisi anggaran |
| Periksa | Cocokkan SIPD | Memeriksa rencana terhadap isi SIPD |
| Laksanakan | Anggaran Kas | Membagi anggaran per bulan |
| Laksanakan | Realisasi | Mencatat realisasi keuangan dan fisik, serta membuat laporan |
| Rujukan | Database SHS | Mengimpor dan mencari standar harga |
| Rujukan | Rujukan Kode | Mencari kode rekening dan kode barang |
| Rujukan | Master Data | Mengatur profil OPD, program, bidang, sumber dana, dan rekening |

Di atas menu ada pilihan tahun anggaran dan kotak **Sedang mengisi**. Kotak itu menunjukkan apakah yang Anda ubah anggaran utama atau uji coba, jadi periksa dulu sebelum mengetik. Di bawah menu ada **Cadangan data** dan tombol tema terang atau gelap.

![Halaman Anggaran dengan menu di kiri, enam posisi, dan langkah berikutnya](panduan/anggaran.webp)

### Urutan kerja setahun

1. Siapkan tahun anggaran, Master Data, dan Database SHS.
2. Isi sub kegiatan, pagu, lalu rincian belanjanya.
3. Rekam isinya, dan coba perubahan lewat uji coba.
4. Beri tag RKA setelah Surat Edaran terbit dan rinciannya selesai.
5. Ketik ke SIPD dengan lembar input, lalu cocokkan dengan ekspornya.
6. Beri tag APBD dan DPA setelah ditetapkan, lalu bagi anggaran kasnya.
7. Masukkan realisasi tiap bulan.
8. Catat pergeseran, dan beri tag DPPA setelah Perubahan APBD.

## Memasang dan menyiapkan

### Memasang di Windows

1. Buka [halaman rilis Aerarium](https://github.com/gdmahayana/aerarium/releases) dan unduh `Aerarium_0.5.1_x64-setup.exe`.
2. Jalankan berkasnya. Bila muncul peringatan SmartScreen, pilih **More info**, lalu **Run anyway**. Peringatan itu muncul karena pemasangnya belum bertanda tangan digital.
3. Ikuti langkahnya sampai selesai, lalu buka Aerarium. Diperlukan Windows 10 atau 11 versi 64-bit.

### Memasang di Arch Linux dan turunannya, termasuk CachyOS

1. Unduh `aerarium-0.5.1-1-x86_64.pkg.tar.zst` dari [halaman rilis](https://github.com/gdmahayana/aerarium/releases).
2. Buka terminal, lalu masuk ke folder tempat berkas itu tersimpan. Biasanya Downloads:

```bash
cd ~/Downloads
sudo pacman -U ./aerarium-0.5.1-1-x86_64.pkg.tar.zst
```

3. Buka Aerarium dari daftar aplikasi.

Bila muncul pesan berkas tidak ditemukan, jalankan `ls ~/Downloads` untuk memastikan nama berkas dan foldernya.

### Memperbarui ke versi baru

1. Cadangkan data lewat **Cadangan data** di kiri bawah.
2. Tutup Aerarium, lalu pasang versi baru dengan cara yang sama. Versi lama tidak perlu dihapus dulu.
3. Buka lagi. Data lama terbaca sendiri, dan disalin otomatis lebih dulu bila susunannya perlu disesuaikan.

Nomor versi yang terpasang tertulis di kiri bawah.

### Persiapan pertama

1. **Isi Profil OPD** yang muncul saat aplikasi pertama dibuka: nama, singkatan, kabupaten/kota, dan kode bidang urusan. Kode bidang urusan adalah dua angka pertama kode program di RKA, misalnya 2.13. Profil bisa diubah lagi di Master Data.
2. **Buat tahun anggaran.** Klik **+ Buat tahun** di kiri atas, ketik tahunnya, lalu tekan **Tambah**. Setelah itu tekan **Pakai tahun ini** supaya tahunnya aktif.
3. **Lengkapi Master Data.** Nomenklatur urusan 2.13 terpasang sendiri bila kode itu yang diisi di Profil OPD. Untuk urusan lain, akun, sumber dana, dan satuan, ikuti bagian Mengimpor referensi di bawah.
4. **Impor Database SHS** supaya harga bisa dipilih saat mengisi item.
5. **Nyalakan cadangan otomatis** sebelum mulai mengisi.

![Isian Profil OPD saat aplikasi pertama dibuka](panduan/profil-opd.webp)

### Mengimpor referensi dari SIPD

1. Di SIPD, tekan **Unduh Excel** pada halaman Nomenklatur, Akun, Sumber Dana, atau Daftar Satuan.
2. Di Aerarium, buka **Master Data**, lalu tekan **Pilih Excel SIPD**. Beberapa berkas bisa dipilih sekaligus, karena jenisnya dikenali sendiri.
3. Periksa hasilnya. Pada tahap ini belum ada yang tersimpan.
4. Centang **Ganti isian yang berbeda** hanya bila isi berkas memang lebih benar, lalu tekan **Impor**.

Data yang tidak ada di berkas tidak dihapus. Nama yang diganti hanya berlaku untuk tahun aktif, jadi pastikan tahunnya benar.

### Mengimpor SHS

1. Buka **Database SHS**, pilih **SHS Resmi**, lalu tekan **Impor Excel**.
2. Pilih jenisnya: SSH, SBU, HSPK, atau ASB.
3. Tekan **Pilih file dan impor**. Ulangi untuk jenis lainnya.

Setelah impor ulang, harga di rincian tidak langsung berubah. Pemberitahuan **harganya berbeda dengan SHS** muncul, dan Anda memilih item yang harganya disamakan lewat **Lihat selisih**.

## Menyusun rincian belanja

### Menambah sub kegiatan dan pagu

1. Buka **Rincian Belanja**, lalu tekan **+ Sub kegiatan** (pada anggaran kosong: **+ Tambah manual**).
2. Cari sub kegiatannya, isi pagu dan targetnya, lalu tekan **Simpan**.

Untuk mengisi banyak sekaligus, buka menu **Impor dan salin**:

| Pilihan | Isi berkas atau sumbernya |
| --- | --- |
| Impor pagu (CSV) | Kolom `kode` dan `pagu`, ditambah `target` bila ada |
| Impor rincian (CSV) | Satu baris per item. Kolom wajib: `kode_sub_kegiatan`, `kode_rekening`, `uraian_rekening`, `kelompok`, `keterangan`, `uraian`, `koef1`, `satuan1`, `harga` |
| Salin dari tahun lain | Rekam, tag, atau kondisi terakhir tahun lain. Pilihan ini muncul bila ada lebih dari satu tahun |

Impor selalu menampilkan hasil pemeriksaan sebelum ada yang disimpan. Satu baris yang salah membatalkan seluruh impor rincian, jadi tidak ada data yang masuk setengah.

Mengubah pagu atau menghapus sub kegiatan dilakukan lewat tombol **⋯** di barisnya.

![Daftar sub kegiatan dengan pagu, rincian, dan sisanya](panduan/rincian-belanja.webp)

### Mengisi rincian satu sub kegiatan

Klik nama sub kegiatan untuk membuka rinciannya. Susunannya empat tingkat, sama dengan SIPD:

1. **Rekening.** Tekan **+ Rekening**, lalu cari kode atau namanya.
2. **Pengelompokan**, tanda `[#]` di SIPD. Isi nama, jenis (pengelompokan belanja atau paket pekerjaan), dan sumber dananya.
3. **Keterangan**, tanda `[-]` di SIPD.
4. **Item.** Cari barang atau jasanya di SHS supaya uraian, spesifikasi, satuan, dan harga terisi sendiri. Setelah itu isi koefisiennya. Tekan **+ Koefisien** untuk perkalian, sampai empat tingkat, dan centang **PPN 11%** bila perlu.

Isian tingkat berikutnya terbuka sendiri setelah Anda menyimpan. Rekening gaji diisi langsung tanpa SHS.

![Rincian satu sub kegiatan: rekening, pengelompokan, keterangan, dan item](panduan/satu-sub-kegiatan.webp)

Yang perlu diperhatikan di halaman ini:

- Bagian atas menampilkan total, pagu, dan sisanya. Melebihi pagu hanya ditandai, tidak menghalangi penyimpanan.
- Tombol **item perlu dilihat** membawa Anda ke item yang belum terhubung ke SHS, memakai SHS rencana, atau harganya berbeda dari SHS.
- **Ubah** di baris item dipakai untuk mengganti volume, harga, atau SHS. Mengganti SHS tidak mengubah volumenya.
- **Sebelumnya** dan **Berikutnya** mengikuti pencarian dan saringan yang terakhir dipakai di daftar sub kegiatan.
- Setelah ada tag DPA, setiap item bisa diisi realisasinya.

### Memakai ancer-ancer pagu dari Bapeda

Ancer-ancer bersifat pilihan dan hanya tampil sebelum tahap RKA.

1. Di **Rincian Belanja**, buka **Ancer-ancer pagu**, lalu tekan **Pakai ancer-ancer**.
2. Tekan **Tempel dari spreadsheet** untuk memasukkan uraian dan pagunya, atau **+ Satu baris** untuk mengetik sendiri.
3. Tekan **Pilih sub kegiatan** untuk menentukan sub kegiatan mana yang terkena. Bawaannya program penunjang.
4. Tekan **Tandai belanja** pada tiap baris, lalu centang belanja yang memakainya.

Halaman ini kemudian menunjukkan persentase terpakai, belanja yang belum ditandai, dan pergeseran dari angka Bapeda.

### Menghitung gaji dan TPP

1. Buka **Gaji & TPP**. Di tab **Rencana setahun**, isi nominal **Sekali bayar** tiap rekening, atau tekan **Tempel dari Excel**.
2. Buka **Setelan THR, gaji ke-13, dan cadangan** untuk mengatur bulan bayar, persen cadangan, dan tarif iuran.
3. Bila ada bulan yang berbeda, misalnya karena kenaikan berkala, ubah di tab **Rencana per bulan**.
4. Periksa tab **Cukup berapa bulan** untuk melihat pagu cukup sampai bulan apa dan berapa tambahan yang diperlukan.
5. Tekan **Periksa untuk rincian**, periksa perubahannya, lalu tekan **Isi rekening**. Isi sebelumnya direkam lebih dulu.

Yang disimpan hanya jumlah per rekening, tanpa data pegawai.

### Mengusulkan harga yang belum ada di SHS

1. Buka **Usulan SHS**, lalu tekan **Buat usulan**. Isi nomor, judul, dan data pengusul.
2. Tekan **Ambil dari rincian** untuk memilih item yang harganya belum ada di SHS resmi, atau **Tambah sendiri**.
3. Lengkapi rekening, kode kelompok aset, dan jenisnya. Tanda **Belum lengkap** menyebutkan isian yang kurang.
4. Tekan **Bantu tentukan** untuk memilih dasar harga: survei 3 penyedia, tarif dari peraturan, atau gelondongan. Kertas kerjanya diisi di tempat yang sama.
5. Tekan **Ekspor Excel**, kirim berkasnya, lalu centang **Sudah diajukan**. Setelah dicentang, harganya masuk SHS rencana dan bisa dipakai di rincian.
6. Setelah SHS resmi terbit, impor lagi di **Database SHS**. Aerarium mengenali usulan yang disetujui, yang terbit dengan harga berbeda, dan yang masih menunggu.
7. Tekan **Kirim kode ke bidang** untuk menyalin kode SHS yang sudah terbit sebagai pesan.

Format Excel usulan mengikuti OPD pengembangnya, dan rujukan Perbup di kertas kerja khusus daerah itu. Sesuaikan dengan aturan daerah Anda.

Bila harga terbit dengan uraian lain, pasangkan sendiri di **Database SHS**, tab **SHS rencana ke resmi**.

### Menghitung prakiraan maju

Buka **Prakiraan Maju**, lalu isi persen kenaikan belanja pegawai, barang dan jasa, modal, dan lainnya. Angka redup adalah hasil hitungan. Ketik angka sendiri untuk menggantinya, atau 0 bila tidak dianggarkan lagi. Hasilnya dipakai untuk isian Alokasi Tahun +1 di RKA dan bisa diekspor ke Excel.

## Merekam dan mencoba perubahan

### Merekam isi anggaran

Tekan **Rekam** di bilah kiri, tulis catatannya bila perlu, lalu simpan. Rekamlah sebelum perubahan besar dan setelah satu tahap pekerjaan selesai.

Untuk kembali ke isi lama, buka **Rekam & Uji Coba**, lalu tekan **Pulihkan** pada rekam yang dipilih. Isi yang sekarang direkam dulu, jadi pemulihan ini masih bisa dibatalkan. Rekam boleh dihapus selama belum diberi tag resmi.

### Membuat uji coba

1. Di kotak **Sedang mengisi**, pilih **+ Uji coba baru...**, lalu beri nama yang jelas, misalnya “perjalanan dinas dikurangi 10%”.
2. Ubah isinya dengan bebas di **Rincian Belanja**. Anggaran utama tetap seperti semula.
3. Untuk berpindah, pilih **Anggaran utama** atau uji coba lain di kotak yang sama.

Beberapa uji coba bisa disimpan berdampingan. Yang tidak dipakai dihapus lewat **⋯**, lalu **Buang uji coba**.

### Menerapkan uji coba ke anggaran utama

1. Pindah ke uji cobanya, lalu tekan **Terapkan ke utama** di bilah kiri. Bisa juga dengan menekan **Terapkan** di halaman **Rekam & Uji Coba**.
2. Periksa daftar perubahannya. Yang hanya berubah di uji coba sudah tercentang.
3. Putuskan perubahan yang belum tercentang, menurut tabel di bawah.
4. Periksa **Total rincian anggaran utama** di bagian bawah, lalu tekan **Terapkan**.

| Keadaan perubahan | Arti bila dicentang | Arti bila dibiarkan |
| --- | --- | --- |
| Anggaran utama juga berubah sejak uji coba dibuat | Memakai isi uji coba | Memakai isi anggaran utama yang sekarang |
| Item dihapus di uji coba, tetapi sudah ada realisasinya | Item dihapus dari anggaran utama | Item tetap ada |
| Hanya berubah di anggaran utama (tersembunyi, tampil bila dicentang **Tampilkan ... yang hanya berubah di anggaran utama**) | Dikembalikan ke isi uji coba | Perubahan di anggaran utama tetap |

**Pilih semua dari uji coba** mencentang semuanya, termasuk yang perlu diputuskan. **Kembali ke pilihan awal** mengembalikan centang bawaan. Isi anggaran utama direkam dulu sebelum diganti, jadi hasilnya bisa dibatalkan lewat **Pulihkan**.

![Halaman Terapkan dengan satu perubahan yang belum tercentang karena perlu diputuskan](panduan/terapkan.webp)

### Membandingkan dua kondisi

Buka **Bandingkan**, lalu pilih kondisi di **Dari** dan **Ke**. Keduanya bisa berupa isi sekarang, uji coba, rekam, atau tag.

- **Per sub kegiatan** menunjukkan perubahan sampai item. **Per rekening** menunjukkan rekapnya.
- **Anggap sama** menyembunyikan perbedaan kecil yang nominalnya sama, misalnya ejaan. Perbedaannya muncul lagi bila salah satu isinya berubah.
- **Ekspor Bahan RUP** membuat daftar belanja di sisi **Ke** untuk mengisi Rencana Umum Pengadaan. Golongannya masih perkiraan, jadi baris bertanda Perlu dipastikan harus diperiksa.
- **Ekspor Excel** ada di menu **Lainnya**.

![Halaman Bandingkan antara anggaran utama dan uji coba](panduan/bandingkan.webp)

## Memasukkan dan mencocokkan dengan SIPD

### Mencocokkan dengan ekspor SIPD

1. Di SIPD, buka Sub Kegiatan Belanja, pilih **Cetak RKA**, lalu **Semua RKA Rincian Excel (ZIP)**. Excel per sub kegiatan juga bisa dipakai.
2. Di Aerarium, buka **Cocokkan SIPD**, lalu tekan **Unggah ekspor SIPD**. ZIP tidak perlu diekstrak.
3. Periksa waktu ekspornya, karena yang dipakai adalah ekspor terbaru. Setelah itu tekan **Simpan**.
4. Klik sub kegiatan untuk melihat item yang belum sama.

| Status | Artinya | Yang dilakukan |
| --- | --- | --- |
| Belum diinput | Ada di rencana, belum ada di SIPD | Ketik ke SIPD |
| Berbeda | Ada di keduanya, isinya tidak sama | Ubah di SIPD, atau ambil dari SIPD |
| Hanya di SIPD | Ada di SIPD, tidak ada di rencana | Hapus di SIPD, atau ambil dari SIPD |
| Selesai | Sudah sama | Tidak ada |

Bila belum punya ekspornya, pilih rekam yang isinya sama dengan SIPD di isian **Isi SIPD bila ekspornya belum diunggah**. **Cek cepat dengan dua angka dari SIPD** hanya membandingkan pagu dan totalnya.

### Mengetik dengan lembar input

1. Tekan **Buka lembar input** di **Cocokkan SIPD**, atau **Buka lembar input SIPD** di **Bandingkan**.
2. Kerjakan dari atas ke bawah. Pengurangan didahulukan supaya batasan pagu di SIPD tidak terlewati.
3. Klik sebuah isian untuk menyalinnya, lalu tempel di SIPD. Urutannya mengikuti formulir SIPD.
4. Centang **Sudah diketik** setelah itemnya tersimpan di SIPD.
5. Setelah selesai, unggah ekspor SIPD yang baru. Item yang terbukti masuk ditandai **Terlihat di SIPD**, sedangkan yang belum terlihat diberi peringatan.

![Lembar input SIPD dengan isian yang berubah berwarna](panduan/lembar-input.webp)

### Mengambil perubahan dari SIPD

Pakai cara ini bila bidang mengubah item langsung di SIPD.

1. Pilih rencana yang sedang dikerjakan, buka sub kegiatannya, lalu tekan **Ambil dari SIPD ke rencana**.
2. Centang item yang mengikuti SIPD, dan bandingkan **Sekarang** dengan **Sesudahnya**.
3. Tekan **Ambil**. Pagu tidak ikut berubah, dan isi sebelumnya direkam.

Item yang ditandai **Tidak ada di SIPD** hanya dicentang bila memang sudah dihapus. Kalau hanya belum diinput, biarkan kosong.

## Menandai tahap resmi

Halaman **Anggaran** menampilkan enam posisi: Bebas, PPAS, RKA, APBD, DPA, dan DPPA. Klik satu posisi untuk membaca artinya atau pindah ke sana. Posisi APBD dan DPA hanya tercapai lewat tag, sedangkan centang muncul setelah dasar hukumnya lengkap.

### Dasar hukum tiap tag

| Tag | Yang wajib diisi |
| --- | --- |
| RKA | Surat Edaran Kepala Daerah |
| APBD | Nomor dan tanggal Perda APBD dan Perkada Penjabaran |
| DPA | Sama dengan APBD, ditambah tanggal pengesahan DPA |
| DPPA | Nomor dan tanggal Perda dan Perkada Perubahan, ditambah tanggal pengesahan DPPA |
| Pergeseran | Persetujuan pejabat sesuai tingkat pergeserannya, ditambah tanggal pengesahan PPKD |

### Memberi tag RKA

1. Pastikan **Sedang mengisi** menunjuk ke **Anggaran utama**. Uji coba tidak bisa diberi tag, jadi terapkan dulu ke anggaran utama.
2. Di halaman **Anggaran**, klik langkah **RKA**.
3. Tekan **Tambah Surat Edaran**. Pilih jenisnya (Normal atau Perubahan), isi nomor dan tanggal, lalu tekan **Simpan**.
4. Tekan **Beri tag RKA**, pilih Surat Edarannya, lalu tekan **Beri tag RKA** sekali lagi.

![Menambah Surat Edaran di langkah RKA](panduan/surat-edaran.webp)

![Memilih Surat Edaran saat memberi tag RKA](panduan/beri-tag.webp)

Untuk menandai isi yang lebih lama, tekan **Beri tag** pada rekamnya di bagian **Riwayat**.

### Beberapa tag RKA dalam satu tahun

Satu tahun boleh punya beberapa tag RKA, misalnya RKA awal dan RKA setelah penyesuaian. Tiap tag mengunci rekamnya sendiri, jadi keduanya bisa dibandingkan di **Bandingkan**. Beberapa tag boleh memakai Surat Edaran yang sama. Yang tidak bisa adalah memberi tag sejenis dua kali pada rekam yang sama.

### Sifat tag

- Tag dan rekamnya tidak bisa dihapus. Rekam dulu dan periksa angkanya sebelum memberi tag.
- Nomor dan tanggal dasar hukum bisa diperbaiki lewat **Perbaiki**. Nilai lamanya tetap tercatat.
- Anggaran utama dan uji coba tetap bebas diubah setelah ada tag.

### Menggeser anggaran setelah DPA

1. Di halaman **Anggaran**, tekan **Geser anggaran**, lalu beri nama. Tombol ini muncul setelah ada tag DPA. Isinya disalin sebagai uji coba.
2. Ubah rinciannya, lalu tekan **Cek pergeseran**. Aerarium menunjukkan apa yang bergeser dan siapa yang perlu menyetujuinya.
3. Setelah disahkan, tekan **Terapkan ke anggaran utama**.
4. Tekan **Catat Pergeseran DPA 1** (nomornya mengikuti urutan), lalu isi persetujuan dan pengesahannya.
5. Sesuaikan **Anggaran Kas**.

![Hasil cek pergeseran: nilai yang bergeser dan penyetujunya](panduan/pergeseran.webp)

| Yang bergeser | Penyetuju |
| --- | --- |
| Total anggaran, atau antar program, kegiatan, sub kegiatan, kelompok, atau jenis belanja | Lewat Perubahan APBD. Dalam kondisi tertentu dengan ketetapan Kepala Daerah dan pemberitahuan kepada pimpinan DPRD |
| Antar objek dalam jenis yang sama | Sekretaris Daerah |
| Antar rincian objek atau sub rincian objek | PPKD |
| Isi dalam sub rincian objek yang sama, jumlahnya tetap | Pengguna Anggaran |

Daftar penyetuju ini mengikuti Permendagri 77/2020, Lampiran, hlm. 332–334. Peraturan kepala daerah bisa mengatur lebih rinci, jadi pastikan ke BPKAD sebelum dipakai.

## Membagi anggaran kas

1. Buka **Anggaran Kas**, lalu tekan **Isi otomatis yang kosong**. Volume tiap item disebar ke 12 bulan, dan rekening gaji mengikuti rencana di Gaji & TPP.
2. Klik sub kegiatan untuk menyesuaikannya. Pakai **Bagi per bulan** untuk satu rekening, **Bagi semua rekening** untuk semuanya, atau ketik volumenya di tiap bulan. Ketikan tersimpan sendiri.
3. Pastikan kolom **Sisa** berisi **Sesuai** di semua baris.
4. Setelah disampaikan ke Kuasa BUD, tekan **Catat anggaran kas** dan isi tanggalnya. Tombol ini muncul setelah ada tag DPA dan semua rekening sesuai.
5. Tekan **Ekspor Excel** bila perlu. Kolom UP/GU, LS, dan TU diisi sendiri.

Setelah pergeseran, tekan **Sesuaikan selisih** dan pilih bulan mulainya. Bulan sebelumnya tidak berubah. Tampilan **Dibanding realisasi** menunjukkan bulan yang meleset lebih dari 10% dari rencana.

![Anggaran Kas yang semua rekeningnya sudah sesuai](panduan/anggaran-kas.webp)

## Mencatat realisasi

### Realisasi keuangan

1. Di SIPD, unduh **LPJ Administratif (SPJ Fungsional)** bulanan dalam bentuk Excel.
2. Di Aerarium, buka **Realisasi**, tab **Keuangan**, lalu tekan **Unggah laporan**. Beberapa bulan bisa dipilih sekaligus.
3. Buka saringan **Akan kurang** untuk melihat rekening yang diperkirakan tidak cukup sampai akhir tahun.
4. Pada rekening yang **Belum diperkirakan**, tulis sendiri kebutuhan setahunnya.

Perkiraan gaji diambil dari Gaji & TPP, dan belanja rutin dari rata-ratanya. Laporan SIPD hanya memuat nominal, jadi volume dicatat di realisasi fisik.

### Realisasi fisik

1. Buka **Master Data**, tab **Bidang**, lalu pasang bidang ke tiap sub kegiatan. Sub kegiatan tanpa bidang tidak ikut dibuatkan lembar.
2. Di **Realisasi**, tab **Fisik**, pilih bulannya, lalu tekan **Buat lembar**. Hasilnya satu berkas Excel per bidang.
3. Kirim lembarnya. Bidang mengisi volume yang diterima, nilai yang dibayar bila berbeda, dan buktinya.
4. Tekan **Masukkan lembar** setelah berkasnya kembali.
5. Periksa saringan **Tanpa bukti**, **Melebihi target**, dan **Beda dengan LPJ**. Saringan ini hanya muncul bila ada isinya, dan **Beda dengan LPJ** memerlukan LPJ bulan yang sama.

![Tab Fisik dengan daftar bidang dan peringatan sub kegiatan tanpa bidang](panduan/realisasi-fisik.webp)

Klik nama metode pada sebuah item untuk mengganti cara menghitungnya:

| Metode | Cocok untuk |
| --- | --- |
| Volume | Barang, orang, dan kali kegiatan |
| Layanan per bulan | Langganan, sewa, honorarium bulanan, dan jasa tenaga |
| Persen selesai | Dokumen, kajian, dan konstruksi |
| Nilai diterima | Belanja setahun yang volumenya tidak bisa dirinci, seperti BBM |

### Rekap dan laporan

Tab **Rekap dan laporan** menampilkan fisik dan keuangan per bidang, program, kegiatan, atau sub kegiatan. Cara menggabungkan persentase fisiknya bisa dipilih: bobot pagu, rata-rata biasa, atau tidak digabung.

Tekan **Salin** untuk menempelkannya ke format daerah, atau **Buat laporan** untuk menyimpan PDF atau Excel dengan nama penanda tangan. Profil OPD harus sudah terisi, karena namanya tercetak di laporan.

### Mengekspor untuk Displan

1. Di halaman **Anggaran**, tekan **Ekspor untuk Displan**. Tombol ini muncul setelah ada tag DPA.
2. Periksa isinya: DPA yang berlaku, anggaran kas, dan realisasi keuangan. Pilih bulan realisasinya, atau **Tanpa realisasi**.
3. Tekan **Simpan berkas**, lalu unggah sendiri berkasnya ke Displan.

Bila ditolak, pesannya menyebut rekening yang belum cocok. Isi berkasnya dijelaskan di [Berkas ekspor untuk Displan](ekspor-displan.md).

## Mencari kode

Buka **Rujukan Kode**, lalu ketik kode, nama rekening, kelompok barang, atau item SHS. Pilih satu hasil untuk melihat susunan kodenya, rekening atau barang yang terkait, dan sub kegiatan yang memakainya.

## Menjaga data

Seluruh data ada di komputer Anda, jadi cadangan menjadi satu-satunya pengaman bila laptop rusak.

### Mencadangkan

1. Klik **Cadangan data** di kiri bawah.
2. Di **Otomatis tiap hari**, tekan **Pilih folder...**. Pilih folder di luar laptop, misalnya folder yang tersinkron ke Google Drive.
3. Untuk cadangan saat itu juga, tekan **Cadangkan sekarang**.

![Halaman Cadangan Data](panduan/cadangan-data.webp)

Cadangan otomatis menyimpan satu berkas per hari untuk 30 hari terakhir. Penandanya berwarna kuning bila cadangan sudah lebih dari 7 hari atau gagal dibuat.

### Memulihkan atau pindah komputer

1. Pasang Aerarium di komputer tujuan, lalu buka **Cadangan data**.
2. Tekan **Pilih file cadangan...**, dan bandingkan **Isi cadangan** dengan **Isi sekarang**.
3. Tekan **Pulihkan**. Seluruh isi Aerarium diganti dengan isi cadangan.

Isi sebelumnya disalin ke **Salinan otomatis di laptop ini**, jadi pemulihan bisa dibatalkan dari daftar itu. Cadangan dari versi yang lebih baru ditolak, jadi samakan dulu versinya.

## Bila ada masalah

| Yang terjadi | Penyebab dan yang dilakukan |
| --- | --- |
| Memberi tag gagal dengan pesan `table jejak_rekam has no column named anggaran_id` | Terjadi di versi 0.5.0 pada sebagian data dari versi 0.4. Pasang versi 0.5.1 |
| Tombol **Beri tag RKA** tidak ada | Anda sedang di uji coba. Kembali ke **Anggaran utama** di kotak **Sedang mengisi** |
| **Beri tag** RKA tidak bisa ditekan | Belum ada Surat Edaran. Tambahkan di halaman **Anggaran**, langkah RKA |
| Surat Edaran tidak bisa dihapus | Sudah menjadi dasar tag resmi |
| **Geser anggaran** tidak ada | Belum ada tag DPA |
| **Ancer-ancer pagu** tidak ada | Anggaran sudah masuk tahap RKA |
| Sebagian perubahan tidak ikut diterapkan | Perubahan itu belum dicentang karena perlu diputuskan. Buka lagi **Terapkan ke utama** dan periksa |
| CSV ditolak | Simpan ulang dari Excel sebagai CSV UTF-8. Pemisah koma dan titik koma sama-sama terbaca |
| Ekspor SIPD ditolak | Ada subtotal yang tidak cocok dengan itemnya. Unduh ulang dari SIPD dan jangan ubah isinya |
| Harga item tidak berubah setelah impor SHS | Memang tidak otomatis. Tekan **Lihat selisih**, lalu samakan harganya |
| Sub kegiatan tidak ada di lembar realisasi | Bidangnya belum dipasang di Master Data |
| Isi anggaran terhapus atau salah ubah | Buka **Rekam & Uji Coba**, lalu **Pulihkan** rekam sebelumnya |

Masalah lain bisa dilaporkan di [halaman Issues](https://github.com/gdmahayana/aerarium/issues). Halaman itu terbuka untuk umum, jadi jangan sertakan data anggaran atau data pegawai yang asli.

## Yang belum tersedia

- Ekspor rincian belanja ke PDF
- Peringatan bila rekening sebuah item tidak sesuai dengan SHS-nya
- Pemasang untuk macOS dan distro Linux selain turunan Arch
- Pemakaian bersama lewat jaringan atau web

Aerarium masih dikembangkan. Cocokkan angkanya dengan SIPD sebelum dipakai untuk dokumen resmi.
