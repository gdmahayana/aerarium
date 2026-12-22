use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TahapAnggaran {
    Bebas,
    Ppas,
    Rka,
    Perubahan,
}

impl TahapAnggaran {
    pub fn as_str(&self) -> &str {
        match self {
            TahapAnggaran::Bebas     => "bebas",
            TahapAnggaran::Ppas      => "ppas",
            TahapAnggaran::Rka       => "rka",
            TahapAnggaran::Perubahan => "perubahan",
        }
    }
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "bebas"     => Some(TahapAnggaran::Bebas),
            "ppas"      => Some(TahapAnggaran::Ppas),
            "rka"       => Some(TahapAnggaran::Rka),
            "perubahan" => Some(TahapAnggaran::Perubahan),
            _            => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Anggaran {
    pub id: i64,
    pub tahun_anggaran_id: i64,
    pub tahap: TahapAnggaran,
    pub catatan: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SuratEdaran {
    pub id: i64,
    pub anggaran_id: i64,
    pub jenis: String,
    pub nomor: String,
    pub tanggal: String,
    pub catatan: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Penetapan {
    pub id: i64,
    pub anggaran_id: i64,
    pub jenis: String,
    pub nomor: Option<String>,
    pub tanggal: Option<String>,
    pub surat_edaran_id: Option<i64>,
    pub created_at: String,
    /// Rekam yang dibuat saat penetapan. None untuk penetapan sebelum migrasi 14.
    pub rekam_id: Option<i64>,
    /// false untuk penetapan format lama yang hanya berisi total per sub kegiatan
    pub sampai_item: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BuatSuratEdaranInput {
    pub anggaran_id: i64,
    pub jenis: String,
    pub nomor: String,
    pub tanggal: String,
    pub catatan: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TetapkanInput {
    pub anggaran_id: i64,
    pub jenis: String,
    pub nomor: Option<String>,
    pub tanggal: Option<String>,
    pub surat_edaran_id: Option<i64>,
}
