use serde::{Deserialize, Serialize};

/// Isi lengkap satu anggaran, dari sub kegiatan sampai item. Disimpan sebagai JSON
/// di `rekam`, `uji_coba`, dan `penetapan`.
///
/// Id setiap baris ikut disimpan dan dipakai lagi saat isi dimuat, sehingga item
/// yang sama bisa dikenali di rekam mana pun. Id tidak pernah dipakai ulang untuk
/// baris lain karena semua tabel rincian memakai AUTOINCREMENT.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct Isi {
    pub sub_kegiatan: Vec<IsiSubKegiatan>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct IsiSubKegiatan {
    #[serde(alias = "ask_id")]
    pub id: i64,
    pub master_sub_kegiatan_id: i64,
    pub kode: String,
    pub uraian: String,
    pub pagu: f64,
    pub total_rincian: f64,
    pub sumber_dana_id: Option<i64>,
    pub lokasi: Option<String>,
    pub waktu_pelaksanaan: Option<String>,
    pub keluaran: Option<String>,
    pub target_keluaran: Option<String>,
    pub bebas_shs: bool,
    pub created_at: Option<String>,
    pub rekening: Vec<IsiRekening>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct IsiRekening {
    #[serde(alias = "rincian_rekening_id")]
    pub id: i64,
    pub rekening_id: i64,
    pub kode: String,
    pub uraian: String,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub urutan: i64,
    pub created_at: Option<String>,
    pub pengelompokan: Vec<IsiPengelompokan>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct IsiPengelompokan {
    #[serde(alias = "pengelompokan_id")]
    pub id: i64,
    pub label: String,
    pub jenis: String,
    pub sumber_dana_id: Option<i64>,
    #[serde(default)]
    pub urutan: i64,
    pub created_at: Option<String>,
    pub keterangan: Vec<IsiKeterangan>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct IsiKeterangan {
    #[serde(alias = "keterangan_id")]
    pub id: i64,
    pub label: String,
    #[serde(default)]
    pub urutan: i64,
    pub created_at: Option<String>,
    pub item: Vec<IsiItem>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct IsiItem {
    #[serde(alias = "item_id")]
    pub id: i64,
    pub shs_id: Option<i64>,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    pub volume: f64,
    pub satuan: String,
    pub koef2: Option<f64>,
    pub satuan2: Option<String>,
    pub koef3: Option<f64>,
    pub satuan3: Option<String>,
    pub koef4: Option<f64>,
    pub satuan4: Option<String>,
    pub harga: f64,
    pub ppn: f64,
    pub realisasi: f64,
    #[serde(default)]
    pub dikunci: bool,
    #[serde(default)]
    pub urutan: i64,
    pub created_at: Option<String>,
}

impl IsiItem {
    pub fn total(&self) -> f64 {
        self.volume
            * self.koef2.unwrap_or(1.0)
            * self.koef3.unwrap_or(1.0)
            * self.koef4.unwrap_or(1.0)
            * self.harga
            * (1.0 + self.ppn / 100.0)
    }
}

impl Isi {
    /// Baca isi yang tersimpan. Rekam dari format versi 2 dibaca apa adanya, tanpa
    /// menulis ulang datanya: nama id-nya berbeda, dan urutannya hanya tersirat dari
    /// posisi di dalam daftar.
    pub fn dari_json(json: &str) -> Result<Isi, serde_json::Error> {
        #[derive(Deserialize)]
        struct Format {
            versi: Option<i64>,
        }
        let mut isi: Isi = serde_json::from_str(json)?;
        if serde_json::from_str::<Format>(json)?.versi == Some(2) {
            for sub in &mut isi.sub_kegiatan {
                for (i, rek) in sub.rekening.iter_mut().enumerate() {
                    rek.urutan = i as i64;
                    rek.level = rek.kode.split('.').count() as i64;
                    for (i, pg) in rek.pengelompokan.iter_mut().enumerate() {
                        pg.urutan = i as i64;
                        for (i, ket) in pg.keterangan.iter_mut().enumerate() {
                            ket.urutan = i as i64;
                            for (i, item) in ket.item.iter_mut().enumerate() {
                                item.urutan = i as i64;
                            }
                        }
                    }
                }
            }
        }
        Ok(isi)
    }

    pub fn semua_item(&self) -> impl Iterator<Item = &IsiItem> {
        self.sub_kegiatan.iter().flat_map(|s| s.semua_item())
    }

    pub fn semua_item_mut(&mut self) -> impl Iterator<Item = &mut IsiItem> {
        self.sub_kegiatan
            .iter_mut()
            .flat_map(|s| &mut s.rekening)
            .flat_map(|r| &mut r.pengelompokan)
            .flat_map(|p| &mut p.keterangan)
            .flat_map(|k| &mut k.item)
    }

    pub fn ringkasan(&self) -> Ringkasan {
        Ringkasan {
            total_pagu: self.sub_kegiatan.iter().map(|s| s.pagu).sum(),
            total_rincian: self.sub_kegiatan.iter().map(|s| s.total_rincian).sum(),
            jumlah_sub_kegiatan: self.sub_kegiatan.len() as i64,
            jumlah_item: self.semua_item().count() as i64,
        }
    }

    /// Sama isinya sebagai rencana. Realisasi tidak dihitung karena merupakan
    /// catatan kejadian, dan nama dari master data bukan bagian dari rencana.
    pub fn sama_rencana(&self, lain: &Isi) -> bool {
        fn inti(isi: &Isi) -> Isi {
            let mut isi = isi.clone();
            isi.semua_item_mut().for_each(|i| i.realisasi = 0.0);
            for sub in &mut isi.sub_kegiatan {
                sub.kode.clear();
                sub.uraian.clear();
                sub.rekening.iter_mut().for_each(|r| r.uraian.clear());
            }
            isi
        }
        inti(self) == inti(lain)
    }
}

impl IsiSubKegiatan {
    pub fn semua_item(&self) -> impl Iterator<Item = &IsiItem> {
        self.rekening
            .iter()
            .flat_map(|r| &r.pengelompokan)
            .flat_map(|p| &p.keterangan)
            .flat_map(|k| &k.item)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Ringkasan {
    pub total_pagu: f64,
    pub total_rincian: f64,
    pub jumlah_sub_kegiatan: i64,
    pub jumlah_item: i64,
}

/// Titik simpan isi anggaran (commit), tanpa isinya.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Rekam {
    pub id: i64,
    pub anggaran_id: i64,
    /// None berarti direkam di anggaran utama
    pub uji_coba_id: Option<i64>,
    pub induk_id: Option<i64>,
    /// manual | otomatis | penetapan
    pub jenis: String,
    pub pesan: Option<String>,
    /// Tahap anggaran saat direkam. None untuk rekam sebelum migrasi 14
    pub tahap: Option<String>,
    pub ringkasan: Ringkasan,
    pub created_at: String,
}

/// Skenario uji coba (branch), tanpa isinya.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UjiCoba {
    pub id: i64,
    pub anggaran_id: i64,
    pub nama: String,
    pub rekam_dasar_id: Option<i64>,
    pub ringkasan: Ringkasan,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RuangKerja {
    /// None berarti yang sedang dikerjakan adalah anggaran utama
    pub uji_coba_aktif_id: Option<i64>,
    pub utama: Ringkasan,
    pub uji_coba: Vec<UjiCoba>,
    pub rekam: Vec<Rekam>,
    pub belum_direkam: bool,
}

/// Hal yang perlu diketahui perencana setelah isi anggaran diganti.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct HasilMuat {
    /// Item yang SHS-nya sudah dihapus: uraian dan harganya tetap, tautannya dilepas
    pub shs_dilepas: i64,
    /// Item anggaran utama yang punya realisasi tetapi tidak ada di isi yang baru
    pub realisasi_hilang: i64,
}
