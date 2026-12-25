use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::commands::rekening::Jenjang;
use crate::commands::tautan_shs::KodeShs;

// Sumber Dana
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SumberDana {
    pub id: i64,
    pub tahun_anggaran_id: i64,
    pub kode: String,
    pub nama: String,
    pub created_at: String,
    /// Dipakai di rincian atau sub kegiatan
    pub dipakai: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TambahSumberDanaInput {
    pub tahun_anggaran_id: i64,
    pub kode: String,
    pub nama: String,
}

// Rincian Rekening
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RincianRekening {
    pub id: i64,
    pub anggaran_sub_kegiatan_id: i64,
    pub rekening_id: i64,
    pub rekening_kode: Option<String>,
    pub rekening_uraian: Option<String>,
    /// Akun sampai rekening ini, untuk menampilkan induknya
    #[serde(skip_deserializing)]
    pub jenjang: Vec<Jenjang>,
    pub urutan: i32,
    pub created_at: String,
    /// Gaji dan tunjangan: angkanya tidak berasal dari SHS
    pub gaji: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TambahRincianRekeningInput {
    pub anggaran_sub_kegiatan_id: i64,
    pub rekening_id: i64,
    pub urutan: Option<i32>,
}

// Rincian Pengelompokan
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RincianPengelompokan {
    pub id: i64,
    pub rincian_rekening_id: i64,
    pub label: String,
    pub jenis: String,
    pub sumber_dana_id: Option<i64>,
    pub sumber_dana_nama: Option<String>,
    pub urutan: i32,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TambahRincianPengelompokanInput {
    pub rincian_rekening_id: i64,
    pub label: String,
    pub jenis: Option<String>,
    pub sumber_dana_id: Option<i64>,
    pub urutan: Option<i32>,
}

// Rincian Keterangan
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RincianKeterangan {
    pub id: i64,
    pub rincian_pengelompokan_id: i64,
    pub label: String,
    pub urutan: i32,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TambahRincianKeteranganInput {
    pub rincian_pengelompokan_id: i64,
    pub label: String,
    pub urutan: Option<i32>,
}

// Rincian Item
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RincianItem {
    pub id: i64,
    pub rincian_keterangan_id: i64,
    pub shs_id: Option<i64>,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    pub volume: f64,
    pub satuan: String,
    pub harga: f64,
    pub ppn: f64,
    pub realisasi: f64,
    pub koef2: Option<f64>,
    pub satuan2: Option<String>,
    pub koef3: Option<f64>,
    pub satuan3: Option<String>,
    pub koef4: Option<f64>,
    pub satuan4: Option<String>,
    pub dikunci: bool,
    pub urutan: i32,
    pub created_at: String,
    pub shs_kode: Option<String>,
    pub shs_uraian: Option<String>,
    pub shs_satuan: Option<String>,
    pub shs_harga: Option<f64>,
    /// resmi | rencana
    pub shs_sumber: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TambahRincianItemInput {
    pub rincian_keterangan_id: i64,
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
    pub ppn: Option<f64>,
    pub urutan: Option<i32>,
    }

// Rincian satu sub kegiatan, dibaca sekaligus
#[derive(Debug, Serialize)]
pub struct RincianSub {
    pub rekening: Vec<RekeningUtuh>,
    /// Kode SHS yang dipakai itemnya, menurut id SHS
    pub kode_shs: HashMap<i64, KodeShs>,
}

#[derive(Debug, Serialize)]
pub struct RekeningUtuh {
    #[serde(flatten)]
    pub rekening: RincianRekening,
    #[serde(rename = "pengelompokanList")]
    pub pengelompokan: Vec<PengelompokanUtuh>,
}

#[derive(Debug, Serialize)]
pub struct PengelompokanUtuh {
    #[serde(flatten)]
    pub pengelompokan: RincianPengelompokan,
    #[serde(rename = "keteranganList")]
    pub keterangan: Vec<KeteranganUtuh>,
}

#[derive(Debug, Serialize)]
pub struct KeteranganUtuh {
    #[serde(flatten)]
    pub keterangan: RincianKeterangan,
    #[serde(rename = "items")]
    pub item: Vec<RincianItem>,
}
