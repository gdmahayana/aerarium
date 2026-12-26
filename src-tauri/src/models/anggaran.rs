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

/// Dasar hukum sebuah tag resmi. Yang wajib diisi tergantung jenis tagnya.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct DasarHukum {
    /// Nomor dokumen: SE untuk RKA, Perda untuk APBD, DPA/DPPA itu sendiri untuk lainnya
    pub nomor: Option<String>,
    /// Tanggal SE, tanggal Perda, atau tanggal pengesahan DPA/DPPA
    pub tanggal: Option<String>,
    pub surat_edaran_id: Option<i64>,
    pub perda_nomor: Option<String>,
    pub perda_tanggal: Option<String>,
    pub perkada_nomor: Option<String>,
    pub perkada_tanggal: Option<String>,
    /// Hanya untuk tag pergeseran, satu per pejabat yang wajib menyetujui
    #[serde(default)]
    pub persetujuan: Vec<Persetujuan>,
}

/// Persetujuan seorang pejabat atas pergeseran. Pejabat dan jenisnya ditentukan dari isi
/// yang bergeser; pengguna hanya mengisi nomor dan tanggal.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Persetujuan {
    /// Lihat `pergeseran::Pejabat`
    pub pejabat: String,
    /// Jenis pergeseran yang disetujui, mis. "Antar objek"
    #[serde(default)]
    pub jenis: Vec<String>,
    pub nomor: Option<String>,
    pub tanggal: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Penetapan {
    pub id: i64,
    pub anggaran_id: i64,
    pub jenis: String,
    /// Nama untuk ditampilkan, mis. "DPA" atau "Pergeseran DPA 2"
    pub nama: String,
    /// Tag yang digeser. Hanya untuk tag pergeseran.
    pub dasar_id: Option<i64>,
    pub pergeseran_ke: Option<i64>,
    #[serde(flatten)]
    pub dasar: DasarHukum,
    /// Bagian dasar hukum yang wajib tetapi belum ada, untuk penetapan lama
    pub kurang: Vec<String>,
    pub created_at: String,
    /// Rekam yang diberi tag. None untuk penetapan sebelum migrasi 14.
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
    /// None berarti isi anggaran utama saat ini
    pub rekam_id: Option<i64>,
    pub dasar: DasarHukum,
}
