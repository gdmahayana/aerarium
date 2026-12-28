//! Pergeseran anggaran: apa yang bergeser, apa jenisnya, dan siapa yang menyetujui.
//!
//! Dasar: Permendagri 77/2020, Lampiran, bagian D Pergeseran Anggaran (hlm. 332-334).
//! Berlaku sama sebelum Perubahan APBD (menggeser DPA) dan sesudahnya (menggeser DPPA).
//!
//! Selisih tiap rekening dipasangkan dari tingkat terbawah ke atas. Kurang dan tambah yang
//! bertemu di bawah induk yang sama adalah pergeseran antar anak induk itu; sisanya naik
//! satu tingkat. Yang tidak bertemu sampai puncak berarti total anggaran SKPD berubah.
//!
//! Pemeriksaan ini hanya memberi informasi. Uji coba tidak pernah dihalangi olehnya.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use super::bandingkan::{bandingkan_sisi, muat_sisi, Sumber};
use super::rekening::{Jenjang, Kamus};
use super::{anggaran, nama_tahun, ruang_kerja};
use crate::models::anggaran::{Penetapan, Persetujuan};

type Hasil<T> = Result<T, String>;

/// Selisih di bawah satu rupiah berasal dari pembulatan PPN, bukan pergeseran.
const TERKECIL: f64 = 1.0;

fn rapikan(n: f64) -> f64 {
    if n.abs() < TERKECIL { 0.0 } else { n }
}

// ── Jenis pergeseran dan penyetujunya ────────────────────────────────────────

/// Urut dari tingkat tertinggi.
#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Jenis {
    TotalBerubah,
    Program,
    Kegiatan,
    SubKegiatan,
    Kelompok,
    JenisBelanja,
    Objek,
    RincianObjek,
    SubRincianObjek,
    Uraian,
}

impl Jenis {
    /// Arti tiap tingkat jalur sub kegiatan: program, kegiatan, sub kegiatan
    const PROGRAM: [Jenis; 3] = [Jenis::Program, Jenis::Kegiatan, Jenis::SubKegiatan];
    /// Arti tiap tingkat kode rekening. Akun disamakan dengan kelompok karena keduanya
    /// sama-sama mengubah APBD.
    const REKENING: [Jenis; 6] = [
        Jenis::Kelompok, Jenis::Kelompok, Jenis::JenisBelanja, Jenis::Objek, Jenis::RincianObjek, Jenis::SubRincianObjek,
    ];

    pub fn nama(self) -> &'static str {
        match self {
            Jenis::TotalBerubah => "Total anggaran berubah",
            Jenis::Program => "Antar program",
            Jenis::Kegiatan => "Antar kegiatan",
            Jenis::SubKegiatan => "Antar sub kegiatan",
            Jenis::Kelompok => "Antar kelompok belanja",
            Jenis::JenisBelanja => "Antar jenis belanja",
            Jenis::Objek => "Antar objek",
            Jenis::RincianObjek => "Antar rincian objek",
            Jenis::SubRincianObjek => "Antar sub rincian objek",
            Jenis::Uraian => "Isi dalam rekening yang sama",
        }
    }

    pub fn mengubah_apbd(self) -> bool {
        self <= Jenis::JenisBelanja
    }

    fn penyetuju(self) -> &'static [Pejabat] {
        match self {
            j if j.mengubah_apbd() => &[Pejabat::KepalaDaerah, Pejabat::Dprd],
            Jenis::Objek => &[Pejabat::Sekda],
            Jenis::RincianObjek | Jenis::SubRincianObjek => &[Pejabat::Ppkd],
            _ => &[Pejabat::PenggunaAnggaran],
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Pejabat {
    KepalaDaerah,
    /// Tidak menyetujui, hanya diberi tahu
    Dprd,
    Sekda,
    Ppkd,
    PenggunaAnggaran,
}

impl Pejabat {
    const SEMUA: [Pejabat; 5] =
        [Pejabat::KepalaDaerah, Pejabat::Dprd, Pejabat::Sekda, Pejabat::Ppkd, Pejabat::PenggunaAnggaran];

    pub fn kode(self) -> &'static str {
        match self {
            Pejabat::KepalaDaerah => "kepala_daerah",
            Pejabat::Dprd => "dprd",
            Pejabat::Sekda => "sekda",
            Pejabat::Ppkd => "ppkd",
            Pejabat::PenggunaAnggaran => "pengguna_anggaran",
        }
    }

    pub fn dari_kode(kode: &str) -> Option<Self> {
        Self::SEMUA.into_iter().find(|p| p.kode() == kode)
    }

    /// Dokumen yang menjadi bukti persetujuannya
    pub fn dokumen(self) -> &'static str {
        match self {
            Pejabat::KepalaDaerah => "ketetapan Kepala Daerah",
            Pejabat::Dprd => "pemberitahuan kepada pimpinan DPRD",
            Pejabat::Sekda => "persetujuan Sekretaris Daerah",
            Pejabat::Ppkd => "persetujuan PPKD",
            Pejabat::PenggunaAnggaran => "persetujuan Pengguna Anggaran",
        }
    }

    /// Ketetapan dan surat pemberitahuan pasti bernomor; persetujuan lain belum tentu.
    pub fn wajib_bernomor(self) -> bool {
        matches!(self, Pejabat::KepalaDaerah | Pejabat::Dprd)
    }
}

// ── Hasil pemeriksaan ────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Geser {
    pub jenis: Jenis,
    pub nama: &'static str,
    /// Nilai yang berpindah; nol untuk `Uraian`, dan selisihnya untuk `TotalBerubah`
    pub nilai: f64,
    pub mengubah_apbd: bool,
}

#[derive(Debug, Serialize)]
pub struct ItemBerubah {
    pub label: String,
    pub status: String,
    pub selisih: f64,
    pub perubahan: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct RekeningBerubah {
    pub kode: String,
    /// Kosong bila namanya belum diketahui
    pub uraian: String,
    pub induk: Vec<Jenjang>,
    pub a: f64,
    pub b: f64,
    pub selisih: f64,
    pub item: Vec<ItemBerubah>,
}

#[derive(Debug, Serialize)]
pub struct SubBerubah {
    pub kode: String,
    pub uraian: String,
    pub a: f64,
    pub b: f64,
    pub selisih: f64,
    /// Pagu yang tercatat di sisi b, untuk mengingatkan kalau belum ikut disesuaikan
    pub pagu: f64,
    /// Pergeseran di dalam sub kegiatan ini
    pub geser: Vec<Geser>,
    pub rekening: Vec<RekeningBerubah>,
}

/// Item yang anggaran barunya lebih kecil dari yang sudah direalisasikan.
#[derive(Debug, Serialize)]
pub struct Benturan {
    pub sub_kegiatan: String,
    pub item: String,
    pub realisasi: f64,
    pub anggaran: f64,
}

#[derive(Debug, Serialize)]
pub struct WajibSetuju {
    pub pejabat: Pejabat,
    pub jenis: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct HasilPergeseran {
    pub total_a: f64,
    pub total_b: f64,
    /// Jumlah yang berpindah tempat, tanpa penambahan atau pengurangan total
    pub nilai_geser: f64,
    /// Semua jenis yang ditemukan, tertinggi dulu
    pub geser: Vec<Geser>,
    pub mengubah_apbd: bool,
    pub penyetuju: Vec<WajibSetuju>,
    pub sub_kegiatan: Vec<SubBerubah>,
    pub benturan: Vec<Benturan>,
}

impl HasilPergeseran {
    /// Persetujuan yang wajib diisi untuk memberi tag, nomor dan tanggalnya masih kosong.
    pub fn persetujuan(&self) -> Vec<Persetujuan> {
        self.penyetuju
            .iter()
            .map(|p| Persetujuan {
                pejabat: p.pejabat.kode().into(),
                jenis: p.jenis.iter().map(|j| j.to_string()).collect(),
                ..Default::default()
            })
            .collect()
    }
}

// ── Pemeriksaan ──────────────────────────────────────────────────────────────

/// Nilai yang berpindah di tiap tingkat jalur, dari selisih masing-masing jalur.
fn pasangkan(selisih: &[(Vec<String>, f64)]) -> Vec<f64> {
    let dalam = selisih.iter().map(|(jalur, _)| jalur.len()).max().unwrap_or(0);
    (0..dalam)
        .map(|tingkat| {
            let mut anak = BTreeMap::<&[String], f64>::new();
            for (jalur, n) in selisih.iter().filter(|(j, _)| j.len() > tingkat) {
                *anak.entry(&jalur[..=tingkat]).or_default() += n;
            }
            let mut induk = HashMap::<&[String], (f64, f64)>::new();
            for (jalur, n) in anak {
                let (tambah, kurang) = induk.entry(&jalur[..tingkat]).or_default();
                let n = rapikan(n);
                *tambah += n.max(0.0);
                *kurang += (-n).max(0.0);
            }
            induk.values().map(|(tambah, kurang)| tambah.min(*kurang)).sum()
        })
        .collect()
}

fn jadi_geser(arti: &[Jenis], nilai: Vec<f64>) -> Vec<(Jenis, f64)> {
    // Kode yang lebih dalam dari sub rincian objek dianggap sub rincian objek
    nilai
        .into_iter()
        .enumerate()
        .filter(|(_, n)| *n > 0.0)
        .map(|(i, n)| (arti[i.min(arti.len() - 1)], n))
        .collect()
}

fn gabung(geser: impl IntoIterator<Item = (Jenis, f64)>) -> Vec<Geser> {
    let mut jumlah = BTreeMap::<Jenis, f64>::new();
    for (jenis, n) in geser {
        *jumlah.entry(jenis).or_default() += n;
    }
    jumlah
        .into_iter()
        .map(|(jenis, nilai)| Geser { jenis, nama: jenis.nama(), nilai, mengubah_apbd: jenis.mengubah_apbd() })
        .collect()
}

/// Kode program dan kegiatan tiap sub kegiatan menurut Master Data.
fn jalur_program(conn: &Connection) -> rusqlite::Result<HashMap<String, [String; 2]>> {
    conn.prepare(
        "SELECT s.kode, p.kode, k.kode FROM master_sub_kegiatan s
         JOIN master_kegiatan k ON k.id = s.master_kegiatan_id
         JOIN master_program p ON p.id = k.master_program_id ORDER BY s.aktif, s.id DESC",
    )?
    .query_map([], |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?])))?
    .collect()
}

fn teks(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn angka(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.0)
}

/// Label simpul berbentuk "kode — uraian"
fn uraian(v: &Value) -> String {
    teks(v, "label").split_once(" — ").map_or(String::new(), |(_, u)| u.to_string())
}

fn anak<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}

/// Item yang berubah di bawah sebuah rekening, juga nama kelompok yang berganti.
fn kumpulkan_item(n: &Value, hasil: &mut Vec<ItemBerubah>) {
    for a in anak(n, "anak").filter(|a| a["status"] != "sama") {
        let perubahan: Vec<String> = anak(a, "perubahan").filter_map(Value::as_str).map(String::from).collect();
        if a["tingkat"] == "item" || !perubahan.is_empty() {
            hasil.push(ItemBerubah {
                label: teks(a, "label"),
                status: teks(a, "status"),
                selisih: if a["tingkat"] == "item" { angka(a, "selisih") } else { 0.0 },
                perubahan,
            });
        }
        kumpulkan_item(a, hasil);
    }
}

/// Ada item atau nama kelompok yang berubah. Sumber dana dan jenis kelompok hanya ditampilkan:
/// penyetujunya tidak disebut di Permendagri 77/2020, jadi tidak ditebak.
fn isi_berubah(n: &Value) -> bool {
    anak(n, "anak")
        .filter(|a| a["status"] != "sama")
        .any(|a| a["tingkat"] == "item" || a["ganti_nama"] == true || isi_berubah(a))
}

/// Simpul semua item beserta nama sub kegiatannya, dari pohon sebelum dibandingkan.
fn semua_item(data: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    anak(data, "sub_kegiatan").flat_map(|sub| {
        anak(sub, "rekening")
            .flat_map(|r| anak(r, "pengelompokan"))
            .flat_map(|p| anak(p, "keterangan"))
            .flat_map(|k| anak(k, "item"))
            .map(move |i| (sub, i))
    })
}

/// Pergeseran dari `a` (biasanya tag terakhir) ke `b` (rencana).
pub fn periksa(conn: &Connection, a: Sumber, b: Sumber) -> Hasil<HasilPergeseran> {
    let mut sa = muat_sisi(conn, &a)?;
    let mut sb = muat_sisi(conn, &b)?;
    if !sa.penuh || !sb.penuh {
        return Err("Salah satunya berasal dari versi lama yang hanya menyimpan total per sub kegiatan, jadi pergeserannya tidak bisa dibaca".into());
    }
    if sa.anggaran_id != sb.anggaran_id {
        return Err("Pergeseran hanya bisa diperiksa dalam tahun anggaran yang sama".into());
    }

    // Realisasi selalu dari anggaran utama sekarang, bukan dari saat isinya disimpan
    let utama = ruang_kerja::isi_utama(conn, sb.anggaran_id)?;
    let baru: HashMap<i64, f64> =
        semua_item(&sb.data).filter_map(|(_, i)| Some((i["id"].as_i64()?, angka(i, "total")))).collect();
    let di_utama: HashSet<i64> = utama.semua_item().map(|i| i.id).collect();
    // Item yang sudah dihapus dari anggaran utama hanya diketahui realisasinya dari sisi a
    let terhapus = semua_item(&sa.data)
        .filter(|(_, i)| i["id"].as_i64().is_some_and(|id| !di_utama.contains(&id)))
        .map(|(sub, i)| (teks(sub, "uraian"), teks(i, "uraian"), i["id"].as_i64(), angka(i, "realisasi")));
    let benturan = utama
        .sub_kegiatan
        .iter()
        .flat_map(|sub| sub.semua_item().map(|i| (sub.uraian.clone(), i.uraian.clone(), Some(i.id), i.realisasi)))
        .chain(terhapus)
        .filter_map(|(sub_kegiatan, item, id, realisasi)| {
            let anggaran = id.and_then(|id| baru.get(&id)).copied().unwrap_or(0.0);
            (realisasi - anggaran >= TERKECIL).then_some(Benturan { sub_kegiatan, item, realisasi, anggaran })
        })
        .collect();

    // Realisasi bukan bagian rencana, jadi tidak boleh tampak sebagai perubahan
    for data in [&mut sa.data, &mut sb.data] {
        for sub in data["sub_kegiatan"].as_array_mut().into_iter().flatten() {
            for rek in sub["rekening"].as_array_mut().into_iter().flatten() {
                for pg in rek["pengelompokan"].as_array_mut().into_iter().flatten() {
                    for ket in pg["keterangan"].as_array_mut().into_iter().flatten() {
                        for item in ket["item"].as_array_mut().into_iter().flatten() {
                            item["realisasi"] = Value::Null;
                        }
                    }
                }
            }
        }
    }

    let tahun = nama_tahun::dari_anggaran(conn, sb.anggaran_id).map_err(|e| e.to_string())?;
    let banding = bandingkan_sisi(conn, sa, sb)?;
    let program = jalur_program(conn).map_err(|e| e.to_string())?;
    let kamus = Kamus::muat(conn, tahun).map_err(|e| e.to_string())?;

    let mut antar_sub = Vec::new();
    let mut semua = Vec::new();
    let mut sub_kegiatan = Vec::new();
    for s in banding.sub_kegiatan.iter().filter(|s| s["status"] != "sama") {
        let kode = teks(s, "kode");
        let mut rekening = Vec::new();
        let mut selisih = Vec::new();
        let mut ada_uraian = false;
        for r in anak(s, "anak").filter(|r| r["status"] != "sama") {
            let mut item = Vec::new();
            kumpulkan_item(r, &mut item);
            let n = rapikan(angka(r, "selisih"));
            if n == 0.0 && item.is_empty() {
                continue; // rekening yang ditambah atau dihapus selagi masih kosong
            }
            let kode = teks(r, "kode");
            let mut induk = kamus.jenjang(&kode);
            induk.pop();
            ada_uraian |= n == 0.0 && isi_berubah(r);
            selisih.push((kode.split('.').map(String::from).collect::<Vec<_>>(), n));
            rekening.push(RekeningBerubah {
                uraian: uraian(r), induk, a: angka(r, "a"), b: angka(r, "b"), selisih: n, item, kode,
            });
        }
        let mut geser = jadi_geser(&Jenis::REKENING, pasangkan(&selisih));
        if ada_uraian {
            geser.push((Jenis::Uraian, 0.0));
        }
        let n = rapikan(angka(s, "selisih"));
        let [p, k] = program.get(&kode).cloned().unwrap_or_else(|| {
            // Sub kegiatan yang sudah dihapus dari master: 2.13.01.2.01.0001
            let bagian: Vec<&str> = kode.split('.').collect();
            [bagian[..bagian.len().min(3)].join("."), bagian[..bagian.len() - 1].join(".")]
        });
        antar_sub.push((vec![p, k, kode.clone()], n));
        let pagu = angka(s, "pagu_b");
        if rekening.is_empty() && rapikan(pagu - angka(s, "pagu_a")) == 0.0 && n == 0.0 {
            continue;
        }
        semua.extend(geser.iter().copied());
        sub_kegiatan.push(SubBerubah {
            uraian: uraian(s), a: angka(s, "a"), b: angka(s, "b"), selisih: n, pagu,
            geser: gabung(geser), rekening, kode,
        });
    }
    semua.extend(jadi_geser(&Jenis::PROGRAM, pasangkan(&antar_sub)));
    let nilai_geser = semua.iter().map(|(_, n)| n).sum();
    let bersih = rapikan(antar_sub.iter().map(|(_, n)| n).sum());
    if bersih != 0.0 {
        semua.push((Jenis::TotalBerubah, bersih));
    }
    let geser = gabung(semua);

    let mut penyetuju = BTreeMap::<Pejabat, Vec<&'static str>>::new();
    for g in &geser {
        for p in g.jenis.penyetuju() {
            penyetuju.entry(*p).or_default().push(g.nama);
        }
    }
    Ok(HasilPergeseran {
        total_a: banding.total_rincian_a,
        total_b: banding.total_rincian_b,
        nilai_geser,
        mengubah_apbd: geser.iter().any(|g| g.mengubah_apbd),
        geser,
        penyetuju: penyetuju
            .into_iter()
            .map(|(pejabat, jenis)| WajibSetuju { pejabat, jenis })
            .collect(),
        sub_kegiatan,
        benturan,
    })
}

// ── Tag ──────────────────────────────────────────────────────────────────────

/// Tag yang digeser oleh pergeseran berikutnya: DPA, DPPA, atau pergeseran yang terakhir.
pub fn asal(conn: &Connection, anggaran_id: i64) -> Hasil<Option<Penetapan>> {
    Ok(anggaran::get_penetapan(conn, anggaran_id)?.into_iter().rfind(|p| p.jenis != "RKA" && p.jenis != "APBD"))
}

pub fn jenis_berikutnya(asal: &Penetapan) -> &'static str {
    if asal.jenis.ends_with("DPPA") { "PERGESERAN_DPPA" } else { "PERGESERAN_DPA" }
}
