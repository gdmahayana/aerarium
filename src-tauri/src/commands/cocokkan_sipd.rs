//! Cocokkan rencana di Aerarium dengan isi SIPD menurut ekspor Excel-nya.
//!
//! Ekspor disimpan terpisah (`unggahan_sipd`) dan tidak mengubah rencana; itu tugas `ambil_sipd`. Ekspor tidak
//! membawa id item, jadi item dipasangkan dari letak dan uraiannya. Realisasi dan jenis
//! kelompok tidak ada di ekspor, sehingga tidak ikut dibandingkan.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use super::anggap_sama::{rapat as kunci, teks_barang, AnggapSama, Kecil};
use super::bandingkan::{angka, muat_sisi, Sumber};
use super::ekspor_sipd;
use super::impor_rincian::{cari_sumber_dana, Sub};
use super::nomenklatur::kunci_kode;
use super::rekening::{kode_sah, Kamus};
use super::tautan_shs::{kode_shs, rekening_gaji, KodeShs};
use crate::models::ruang_kerja::{Isi, IsiSubKegiatan};

type Hasil<T> = Result<T, String>;

fn e(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ── Unggahan ─────────────────────────────────────────────────────────────────

/// Hasil pemeriksaan satu berkas sebelum disimpan.
#[derive(Debug, Serialize)]
pub struct PeriksaBerkas {
    pub path: String,
    /// Nama di dalam ZIP, bila `path` menunjuk ke ZIP
    pub entri: Option<String>,
    pub nama: String,
    /// Waktu berkas diubah (milidetik sejak 1970), usulan untuk waktu ekspornya
    pub diubah: Option<u64>,
    pub kode: String,
    pub uraian: String,
    pub total: f64,
    pub jumlah_item: usize,
    /// Pagu Validasi di SIPD, bila berbeda dari Total Rincian-nya
    pub pagu_beda: Option<f64>,
    /// Waktu ekspor terbaru yang sudah tersimpan untuk sub kegiatan ini
    pub tersimpan: Option<String>,
    /// Alasan berkas ditolak
    pub galat: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BerkasInput {
    pub path: String,
    pub entri: Option<String>,
    /// Waktu setempat, `YYYY-MM-DDTHH:MM`
    pub waktu_ekspor: String,
}

fn nama_berkas(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn tahun_anggaran(conn: &Connection, anggaran_id: i64) -> Hasil<(i64, i64)> {
    conn.query_row(
        "SELECT t.id, t.tahun FROM anggaran a JOIN tahun_anggaran t ON t.id = a.tahun_anggaran_id WHERE a.id = ?1",
        [anggaran_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).map_err(e)
}

fn baca_untuk_tahun(path: &str, entri: Option<&str>, tahun: i64) -> Hasil<ekspor_sipd::Ekspor> {
    let ekspor = ekspor_sipd::baca(path, entri)?;
    if ekspor.tahun != tahun {
        return Err(format!("Berkas ini untuk tahun {}, sedangkan tahun yang aktif {tahun}", ekspor.tahun));
    }
    Ok(ekspor)
}

pub fn periksa(conn: &Connection, anggaran_id: i64, paths: &[String]) -> Hasil<Vec<PeriksaBerkas>> {
    let (_, tahun) = tahun_anggaran(conn, anggaran_id)?;
    let ada = unggahan_terbaru(conn, anggaran_id)?;
    let mut hasil = Vec::new();
    for path in paths {
        // Tiap berkas di dalam ZIP diperiksa sendiri, jadi satu yang ditolak tidak menahan yang lain
        let (daftar, galat_zip) = if !ekspor_sipd::berakhiran(path, "zip") {
            (vec![None], None)
        } else {
            match ekspor_sipd::isi_zip(path) {
                Ok(nama) => (nama.into_iter().map(Some).collect(), None),
                Err(galat) => (vec![None], Some(galat)),
            }
        };
        // Di satu ZIP waktunya sama, jadi tidak ada yang bisa dianggap lebih baru
        let mut sudah = HashMap::<String, String>::new();
        // SIPD mengosongkan waktu tiap berkas di dalam ZIP, jadi yang dipakai waktu ZIP-nya
        let diubah = std::fs::metadata(path).and_then(|m| m.modified()).ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        for entri in daftar {
            let nama = nama_berkas(entri.as_deref().unwrap_or(path));
            let mut p = PeriksaBerkas {
                path: path.clone(), entri, nama, diubah,
                kode: String::new(), uraian: String::new(), total: 0.0, jumlah_item: 0, pagu_beda: None, tersimpan: None, galat: None,
            };
            let dibaca = match &galat_zip {
                Some(galat) => Err(galat.clone()),
                None => baca_untuk_tahun(path, p.entri.as_deref(), tahun),
            };
            let dibaca = dibaca.and_then(|x| match sudah.insert(kunci_kode(&x.sub.kode), p.nama.clone()) {
                Some(lain) => Err(format!("Sub kegiatan {} juga ada di {lain} di ZIP yang sama", x.sub.kode)),
                None => Ok(x),
            });
            match dibaca {
                Ok(x) => {
                    p.tersimpan = ada.get(&kunci_kode(&x.sub.kode)).map(|u| u.waktu_ekspor.clone());
                    p.pagu_beda = x.pagu_validasi.filter(|a| !ekspor_sipd::sama(*a, x.total));
                    p.jumlah_item = x.sub.semua_item().count();
                    (p.kode, p.uraian, p.total) = (x.sub.kode, x.uraian, x.total);
                }
                Err(galat) => p.galat = Some(galat),
            }
            hasil.push(p);
        }
    }
    Ok(hasil)
}

/// Simpan semua berkas, atau tidak satu pun bila ada yang tidak bisa dibaca.
pub fn simpan(conn: &Connection, anggaran_id: i64, berkas: &[BerkasInput]) -> Hasil<usize> {
    let (_, tahun) = tahun_anggaran(conn, anggaran_id)?;
    let tx = conn.unchecked_transaction().map_err(e)?;
    for b in berkas {
        let nama = nama_berkas(b.entri.as_deref().unwrap_or(&b.path));
        // Urutan waktu dibandingkan sebagai teks, jadi bentuknya harus tetap
        let bentuk = b.waktu_ekspor.bytes().map(|c| if c.is_ascii_digit() { b'0' } else { c }).collect::<Vec<_>>();
        if bentuk != b"0000-00-00T00:00" {
            return Err(format!("Waktu ekspor {nama} belum diisi"));
        }
        let x = baca_untuk_tahun(&b.path, b.entri.as_deref(), tahun).map_err(|g| format!("{nama}: {g}"))?;
        tx.execute(
            "INSERT INTO unggahan_sipd (anggaran_id, kode_sub_kegiatan, uraian, nama_berkas, waktu_ekspor, total, isi_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![anggaran_id, x.sub.kode, x.uraian, nama, b.waktu_ekspor, x.total, serde_json::to_string(&x.sub).map_err(e)?],
        ).map_err(e)?;
    }
    tx.commit().map_err(e)?;
    Ok(berkas.len())
}

pub fn hapus(conn: &Connection, id: i64) -> Hasil<()> {
    match conn.execute("DELETE FROM unggahan_sipd WHERE id = ?1", [id]).map_err(e)? {
        0 => Err("Ekspor SIPD ini sudah tidak ada".into()),
        _ => Ok(()),
    }
}

struct Unggahan {
    id: i64,
    kode: String,
    uraian: String,
    nama_berkas: String,
    waktu_ekspor: String,
    total: f64,
    isi_json: String,
    /// Ekspor yang lebih lama untuk sub kegiatan yang sama
    lebih_lama: usize,
    /// Isi ekspor pertama, bila bukan ekspor ini
    pertama: Option<String>,
}

/// Ekspor terbaru tiap sub kegiatan, menurut kunci kodenya.
fn unggahan_terbaru(conn: &Connection, anggaran_id: i64) -> Hasil<HashMap<String, Unggahan>> {
    let semua = conn
        .prepare("SELECT id, kode_sub_kegiatan, uraian, nama_berkas, waktu_ekspor, total, isi_json
                  FROM unggahan_sipd WHERE anggaran_id = ?1 ORDER BY waktu_ekspor, id")
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| Ok(Unggahan {
                id: r.get(0)?, kode: r.get(1)?, uraian: r.get(2)?, nama_berkas: r.get(3)?,
                waktu_ekspor: r.get(4)?, total: r.get(5)?, isi_json: r.get(6)?, lebih_lama: 0, pertama: None,
            }))?.collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(e)?;
    let mut hasil = HashMap::<String, Unggahan>::new();
    for mut u in semua {
        let kunci = kunci_kode(&u.kode);
        if let Some(lama) = hasil.remove(&kunci) {
            u.lebih_lama = lama.lebih_lama + 1;
            u.pertama = lama.pertama.or(Some(lama.isi_json));
        }
        hasil.insert(kunci, u);
    }
    Ok(hasil)
}

// ── Pencocokan ───────────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Ada di rencana, belum ada di SIPD
    BelumDiinput,
    Berbeda,
    /// Ada di SIPD, tidak ada di rencana
    HanyaSipd,
    Selesai,
}

/// Satu isian yang harus diubah di SIPD.
#[derive(Debug, Serialize, PartialEq)]
pub struct Beda {
    pub isian: &'static str,
    pub sipd: String,
    pub rencana: String,
    /// Terisi bila perbedaan ini boleh dianggap sama
    pub kecil: Option<Kecil>,
}

#[derive(Debug, Serialize)]
pub struct SisiItem {
    pub koefisien: String,
    pub koef: Vec<(f64, String)>,
    pub harga: f64,
    pub ppn: f64,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct ItemCocok {
    pub status: Status,
    /// Dipasangkan hanya dari kemiripan, jadi perlu dilihat orang
    pub dugaan: bool,
    /// Dikenali lagi selama isi rencananya tidak berubah
    pub kunci: String,
    /// Sudah ditandai diketik di SIPD, dan belum ada ekspor yang lebih baru
    pub diketik: bool,
    /// Pernah ditandai diketik, tetapi ekspor sesudahnya belum menunjukkannya
    pub tanda_gugur: bool,
    /// Perubahan ini sudah terlihat di ekspor SIPD, jadi tidak perlu ditandai sendiri
    pub terlihat: bool,
    /// Pilihan Objek Belanja di formulir SIPD, bila diketahui
    pub objek: Option<String>,
    /// Formulir gaji di SIPD tidak punya uraian dan spesifikasi
    pub gaji: bool,
    pub jenis_kelompok: String,
    pub shs: Option<KodeShs>,
    pub kode_rekening: String,
    pub uraian_rekening: String,
    pub sumber_dana: String,
    /// Kode sumber dana di SIPD, bila sudah diketahui
    pub kode_dana: Option<String>,
    pub kelompok: String,
    pub keterangan: String,
    pub uraian: String,
    pub spesifikasi: String,
    pub rencana: Option<SisiItem>,
    pub sipd: Option<SisiItem>,
    pub beda: Vec<Beda>,
    /// Perbedaan yang sudah dikonfirmasi sama
    pub dianggap: Vec<Kecil>,
    /// Item di rencana, dan isinya di SIPD, untuk `ambil_sipd`
    #[serde(skip)]
    pub(super) id_rencana: Option<i64>,
    #[serde(skip)]
    pub(super) isi_sipd: Option<Baris>,
}

#[derive(Debug, Serialize)]
pub struct InfoUnggahan {
    pub id: i64,
    pub nama_berkas: String,
    pub waktu_ekspor: String,
    pub lebih_lama: usize,
}

#[derive(Debug, Serialize)]
pub struct SubCocok {
    pub kode: String,
    pub uraian: String,
    pub di_rencana: bool,
    pub total_rencana: f64,
    pub total_sipd: Option<f64>,
    /// Ekspor yang dipakai. Tanpa ekspor, isi SIPD diambil dari kondisi yang dianggap sama
    /// dengan SIPD; bila itu pun tidak ada, `total_sipd` kosong: belum diketahui.
    pub unggahan: Option<InfoUnggahan>,
    pub item: Vec<ItemCocok>,
    /// Item yang harus dihapus dan sudah tidak ada lagi di ekspor
    pub terhapus: Vec<ItemCocok>,
}

#[derive(Debug, Serialize)]
pub struct HasilCocok {
    pub label_rencana: String,
    pub total_rencana: f64,
    pub sub_kegiatan: Vec<SubCocok>,
}

#[derive(Debug, Clone)]
pub(super) struct Baris {
    /// Id item di Aerarium, kosong untuk isi ekspor
    pub(super) id: Option<i64>,
    pub(super) kode_rekening: String,
    pub(super) uraian_rekening: String,
    /// Id sumber dana di Aerarium, atau namanya bila tidak dikenali
    pub(super) kunci_dana: String,
    pub(super) sumber_dana: String,
    pub(super) jenis_kelompok: String,
    pub(super) kelompok: String,
    pub(super) keterangan: String,
    pub(super) uraian: String,
    pub(super) spesifikasi: String,
    pub(super) shs_id: Option<i64>,
    pub(super) koef: Vec<(f64, String)>,
    pub(super) harga: f64,
    pub(super) ppn: f64,
    pub(super) total: f64,
}

impl Baris {
    fn kunci_tempat(&self) -> String {
        [kunci_kode(&self.kode_rekening), self.kunci_dana.clone(), kunci(&self.kelompok), kunci(&self.keterangan)].join("\u{1}")
    }

    fn gaji(&self) -> bool {
        rekening_gaji(&self.kode_rekening)
    }

    /// Uraian item gaji dibuat SIPD sendiri dari nama rekening, jadi tidak ikut dibandingkan.
    fn kunci_uraian(&self) -> String {
        let uraian = if self.gaji() { String::new() } else { kunci(&self.uraian) };
        format!("{}\u{1}{uraian}", kunci_kode(&self.kode_rekening))
    }

    fn kunci_item(&self) -> String {
        let spesifikasi = if self.gaji() { String::new() } else { kunci(&self.spesifikasi) };
        format!("{}\u{1}{spesifikasi}", self.kunci_uraian())
    }

    /// Seperti `kunci_item`, untuk memasangkan. `kunci_item` ikut membentuk kunci tanda "sudah
    /// diketik", jadi bentuknya tidak boleh berubah.
    fn kunci_barang(&self) -> String {
        let barang = if self.gaji() { String::new() } else { teks_barang(&self.uraian, &self.spesifikasi).to_lowercase() };
        format!("{}\u{1}{barang}", kunci_kode(&self.kode_rekening))
    }

    fn kunci_letak(&self) -> String {
        format!("{}\u{1}{}", self.kunci_tempat(), self.kunci_barang())
    }

    fn kunci_penuh(&self) -> String {
        format!("{}\u{1}{}", self.kunci_tempat(), self.kunci_item())
    }

    fn kunci_koef(&self) -> String {
        self.koef.iter().map(|(n, s)| format!("{n:.6} {}", kunci(s))).collect::<Vec<_>>().join("x")
    }

    fn kunci_nilai(&self) -> String {
        format!("{}\u{1}{:.4}\u{1}{:.4}", self.kunci_koef(), self.harga, self.ppn)
    }

    fn koefisien(&self) -> String {
        self.koef.iter().map(|(n, s)| format!("{} {s}", angka(*n)).trim().to_string()).collect::<Vec<_>>().join(" x ")
    }

    fn sisi(&self) -> SisiItem {
        SisiItem { koefisien: self.koefisien(), koef: self.koef.clone(), harga: self.harga, ppn: self.ppn, total: self.total }
    }
}

struct Pasangan {
    rencana: Option<usize>,
    sipd: Option<usize>,
    dugaan: bool,
}

/// Pasangkan dari yang paling pasti. Item kembar dipasangkan dulu dengan yang nilainya sama.
/// Dua langkah terakhir hanya dugaan, dan hanya dilakukan bila calonnya tepat satu di tiap sisi.
fn pasangkan(rencana: &[Baris], sipd: &[Baris]) -> Vec<Pasangan> {
    type Kunci = fn(&Baris) -> String;
    let langkah: [(Kunci, bool, bool); 6] = [
        (|b| b.kunci_letak() + "\u{1}" + &b.kunci_nilai(), false, false),
        (Baris::kunci_letak, false, false),
        // Item yang dipindah ke kelompok atau keterangan lain
        (|b| b.kunci_barang() + "\u{1}" + &b.kunci_nilai(), false, false),
        (Baris::kunci_barang, true, false),
        // Spesifikasinya diganti
        (Baris::kunci_uraian, true, true),
        // Uraiannya diganti. Tempat yang sama saja belum cukup: bisa jadi item lama dihapus dan
        // item lain ditambahkan, jadi harganya juga harus sama
        (|b| format!("{}\u{1}{:.4}", b.kunci_tempat(), b.harga), true, true),
    ];
    let mut sisa_r: Vec<usize> = (0..rencana.len()).collect();
    let mut sisa_s: Vec<usize> = (0..sipd.len()).collect();
    let mut hasil = Vec::new();
    for (kunci, harus_tunggal, dugaan) in langkah {
        let mut calon = HashMap::<String, (Vec<usize>, Vec<usize>)>::new();
        sisa_r.iter().for_each(|i| calon.entry(kunci(&rencana[*i])).or_default().0.push(*i));
        sisa_s.iter().for_each(|i| calon.entry(kunci(&sipd[*i])).or_default().1.push(*i));
        for (r, s) in calon.into_values() {
            if harus_tunggal && (r.len() != 1 || s.len() != 1) {
                continue;
            }
            hasil.extend(r.into_iter().zip(s).map(|(r, s)| Pasangan { rencana: Some(r), sipd: Some(s), dugaan }));
        }
        sisa_r.retain(|i| !hasil.iter().any(|p| p.rencana == Some(*i)));
        sisa_s.retain(|i| !hasil.iter().any(|p| p.sipd == Some(*i)));
    }
    hasil.extend(sisa_r.into_iter().map(|i| Pasangan { rencana: Some(i), sipd: None, dugaan: false }));
    hasil.extend(sisa_s.into_iter().map(|i| Pasangan { rencana: None, sipd: Some(i), dugaan: false }));
    hasil
}

fn beda(kode_sub: &str, r: &Baris, s: &Baris) -> Vec<Beda> {
    let teks = |t: &str| if kunci(t).is_empty() { "(kosong)".to_string() } else { t.to_string() };
    let mut hasil = Vec::new();
    let mut catat = |berbeda: bool, isian, sipd: String, rencana: String, kecil: Option<(&str, &str, &str)>| {
        if berbeda {
            let kecil = kecil.map(|(nama, x, y)| {
                Kecil::baru(kode_sub, &r.kode_rekening, nama, x, y, format!("{isian}: di SIPD {sipd}, rencana {rencana}"))
            });
            hasil.push(Beda { isian, sipd, rencana, kecil });
        }
    };
    let barang = !r.gaji() && teks_barang(&r.uraian, &r.spesifikasi).to_lowercase() != teks_barang(&s.uraian, &s.spesifikasi).to_lowercase();
    catat(r.kunci_dana != s.kunci_dana, "Sumber dana", teks(&s.sumber_dana), teks(&r.sumber_dana), None);
    for (isian, nama, x, y, dipakai) in [
        ("Kelompok", "kelompok", &s.kelompok, &r.kelompok, true),
        ("Keterangan", "keterangan", &s.keterangan, &r.keterangan, true),
        ("Uraian", "uraian", &s.uraian, &r.uraian, barang),
        ("Spesifikasi", "spesifikasi", &s.spesifikasi, &r.spesifikasi, barang),
    ] {
        catat(dipakai && kunci(x) != kunci(y), isian, teks(x), teks(y), Some((nama, x, y)));
    }
    // Koefisien hanya perbedaan kecil bila angkanya sama dan yang berbeda satuannya
    let satuan = |b: &Baris| b.koef.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join("x");
    let angka_sama = r.koef.len() == s.koef.len() && r.koef.iter().zip(&s.koef).all(|(x, y)| (x.0 - y.0).abs() < 1e-6);
    let (x, y) = (satuan(s), satuan(r));
    catat(r.kunci_koef() != s.kunci_koef(), "Koefisien", s.koefisien(), r.koefisien(), angka_sama.then_some(("satuan", &x, &y)));
    catat((r.harga - s.harga).abs() > 1e-4, "Harga", angka(s.harga), angka(r.harga), None);
    catat((r.ppn - s.ppn).abs() > 1e-4, "PPN", format!("{}%", angka(s.ppn)), format!("{}%", angka(r.ppn)), None);
    hasil
}

/// Yang dipakai bersama oleh semua sub kegiatan dalam satu pencocokan.
struct Rujukan {
    kamus: Kamus,
    shs: HashMap<i64, KodeShs>,
    /// Kunci item yang ditandai sudah diketik, dan waktu menandainya
    centang: HashMap<String, String>,
    /// Kode SIPD menurut `kunci_dana`
    kode_dana: HashMap<String, String>,
    anggap: AnggapSama,
}

/// SIPD menyatukan barang, jasa, dan modal dalam satu pilihan. Untuk jenis belanja lain
/// pilihannya belum diketahui, jadi dibiarkan kosong daripada menyebut nama yang keliru.
fn objek_sipd(kode: &str, kamus: &Kamus) -> Option<String> {
    let di = |awal: &str| kode.starts_with(&format!("{awal}."));
    if di("5.1.01") {
        let objek = kode.split('.').take(4).collect::<Vec<_>>().join(".");
        return kamus.nama(&objek).map(String::from);
    }
    (di("5.1.02") || di("5.2")).then(|| "Belanja Barang Jasa dan Modal".into())
}

/// `sejak`: waktu ekspor SIPD. Tanda yang lebih lama gugur, karena ekspor itu menunjukkan
/// keadaan SIPD sesudahnya.
fn cocokkan_sub(kode_sub: &str, rencana: &[Baris], sipd: &[Baris], sejak: &str, rujukan: &Rujukan) -> Vec<ItemCocok> {
    let mut urutan = HashMap::<String, usize>::new();
    let mut pasangan = pasangkan(rencana, sipd);
    // Urut rekening, lalu mengikuti urutan rencana; yang hanya ada di SIPD paling akhir
    pasangan.sort_by_key(|p| {
        let b = p.rencana.map(|i| &rencana[i]).or(p.sipd.map(|i| &sipd[i]));
        (b.map(|b| b.kode_rekening.clone()), p.rencana.unwrap_or(usize::MAX), p.sipd)
    });
    pasangan
        .into_iter()
        .filter_map(|p| {
            let (r, s) = (p.rencana.map(|i| &rencana[i]), p.sipd.map(|i| &sipd[i]));
            let b = r.or(s)?;
            let semua = r.zip(s).map(|(r, s)| beda(kode_sub, r, s)).unwrap_or_default();
            let (dianggap, beda): (Vec<_>, Vec<_>) =
                semua.into_iter().partition(|b| b.kecil.as_ref().is_some_and(|k| rujukan.anggap.berlaku(k)));
            let status = match (r, s) {
                (Some(_), None) => Status::BelumDiinput,
                (None, _) => Status::HanyaSipd,
                _ if beda.is_empty() => Status::Selesai,
                _ => Status::Berbeda,
            };
            let jenis = if r.is_some() { "ketik" } else { "hapus" };
            let dasar = [kunci_kode(kode_sub).as_str(), jenis, &b.kunci_penuh(), &b.kunci_nilai()].join("\u{1}");
            let ke = urutan.entry(dasar.clone()).or_insert(0);
            *ke += 1;
            let kunci = format!("{dasar}\u{1}{ke}");
            let tanda = rujukan.centang.get(&kunci).filter(|_| status != Status::Selesai);
            Some(ItemCocok {
                status, dugaan: p.dugaan, beda,
                dianggap: dianggap.into_iter().filter_map(|b| b.kecil).collect(),
                diketik: tanda.is_some_and(|w| w.as_str() >= sejak),
                tanda_gugur: tanda.is_some_and(|w| w.as_str() < sejak),
                terlihat: false,
                kunci,
                objek: objek_sipd(&b.kode_rekening, &rujukan.kamus),
                gaji: b.gaji(),
                jenis_kelompok: b.jenis_kelompok.clone(),
                shs: b.shs_id.and_then(|id| rujukan.shs.get(&id).cloned()),
                kode_rekening: b.kode_rekening.clone(), uraian_rekening: b.uraian_rekening.clone(),
                sumber_dana: b.sumber_dana.clone(), kode_dana: rujukan.kode_dana.get(&b.kunci_dana).cloned(),
                kelompok: b.kelompok.clone(), keterangan: b.keterangan.clone(),
                uraian: b.uraian.clone(), spesifikasi: b.spesifikasi.clone(),
                rencana: r.map(Baris::sisi), sipd: s.map(Baris::sisi),
                id_rencana: r.and_then(|r| r.id), isi_sipd: s.cloned(),
            })
        })
        .collect()
}

/// Tandai item yang perubahannya sudah terlihat di ekspor, dan kembalikan penghapusan yang sudah
/// terjadi. `awal`: isi SIPD sebelum diubah. Tanpa itu, hanya tanda diketik yang bisa dipastikan.
fn tandai_terlihat(kode_sub: &str, rencana: &[Baris], awal: Option<&[Baris]>, item: &mut [ItemCocok], rujukan: &Rujukan) -> Vec<ItemCocok> {
    let mut perubahan = awal.map(|a| cocokkan_sub(kode_sub, rencana, a, "", rujukan)).unwrap_or_default();
    perubahan.retain(|i| i.status != Status::Selesai);
    let diubah: HashSet<&str> = perubahan.iter().map(|i| i.kunci.as_str()).collect();
    for i in item.iter_mut().filter(|i| i.status == Status::Selesai) {
        // Yang hanya dianggap sama belum tentu diubah di SIPD
        i.terlihat = i.dianggap.is_empty() && (diubah.contains(i.kunci.as_str()) || rujukan.centang.contains_key(&i.kunci));
    }
    // Item yang nilainya sudah berubah tetapi masih ada di SIPD belum terhapus
    let letak = |i: &ItemCocok| (kunci_kode(&i.kode_rekening), kunci(&i.uraian), kunci(&i.spesifikasi));
    let masih_ada: HashSet<_> = item.iter().filter(|i| i.status == Status::HanyaSipd).map(letak).collect();
    perubahan.retain(|i| i.status == Status::HanyaSipd && !masih_ada.contains(&letak(i)));
    for i in &mut perubahan {
        (i.terlihat, i.diketik) = (true, false);
    }
    perubahan
}

fn baris_rencana(sub: &IsiSubKegiatan, dana: &HashMap<i64, String>) -> Vec<Baris> {
    let mut hasil = Vec::new();
    for rek in &sub.rekening {
        for kel in &rek.pengelompokan {
            for ket in &kel.keterangan {
                hasil.extend(ket.item.iter().map(|i| {
                    let lain = [(i.koef2, &i.satuan2), (i.koef3, &i.satuan3), (i.koef4, &i.satuan4)];
                    let mut koef = vec![(i.volume, i.satuan.clone())];
                    koef.extend(lain.into_iter().filter_map(|(n, s)| Some((n?, s.clone().unwrap_or_default()))));
                    Baris {
                        id: Some(i.id),
                        kode_rekening: rek.kode.clone(), uraian_rekening: rek.uraian.clone(),
                        kunci_dana: kel.sumber_dana_id.map(|id| id.to_string()).unwrap_or_default(),
                        sumber_dana: kel.sumber_dana_id.and_then(|id| dana.get(&id).cloned()).unwrap_or_default(),
                        jenis_kelompok: kel.jenis.clone(), kelompok: kel.label.clone(), keterangan: ket.label.clone(),
                        uraian: i.uraian.clone(), spesifikasi: i.spesifikasi.clone().unwrap_or_default(),
                        shs_id: i.shs_id,
                        koef, harga: i.harga, ppn: i.ppn, total: i.total(),
                    }
                }));
            }
        }
    }
    hasil
}

fn baris_sipd(conn: &Connection, tahun_id: i64, sub: &Sub) -> Hasil<Vec<Baris>> {
    let mut hasil = Vec::new();
    for rek in &sub.rekening {
        for kel in &rek.kelompok {
            let id = if kel.sumber_dana.is_empty() { None } else { cari_sumber_dana(conn, tahun_id, &kel.sumber_dana).map_err(e)? };
            let kunci_dana = id.map(|id| id.to_string()).unwrap_or_else(|| kunci(&kel.sumber_dana));
            for ket in &kel.keterangan {
                hasil.extend(ket.item.iter().map(|i| Baris {
                    id: None,
                    kode_rekening: rek.kode.clone(), uraian_rekening: rek.uraian.clone(),
                    kunci_dana: kunci_dana.clone(), sumber_dana: kel.sumber_dana.clone(),
                    jenis_kelompok: String::new(), kelompok: kel.label.clone(), keterangan: ket.label.clone(),
                    uraian: i.uraian.clone(), spesifikasi: i.spesifikasi.clone(), shs_id: None,
                    koef: i.koef.clone(), harga: i.harga, ppn: i.ppn, total: i.total(),
                }));
            }
        }
    }
    Ok(hasil)
}

fn isi_sisi(conn: &Connection, sumber: &Sumber) -> Hasil<(String, i64, Isi)> {
    let sisi = muat_sisi(conn, sumber)?;
    if !sisi.penuh {
        return Err("Tag format lama hanya menyimpan jumlah per sub kegiatan, jadi tidak bisa dicocokkan".into());
    }
    Ok((sisi.label, sisi.anggaran_id, serde_json::from_value(sisi.data).map_err(e)?))
}

/// `dasar`: kondisi yang dianggap sama dengan isi SIPD, untuk sub kegiatan tanpa ekspor.
pub fn cocokkan(conn: &Connection, sumber: &Sumber, dasar: Option<&Sumber>) -> Hasil<HasilCocok> {
    let (label_rencana, anggaran_id, isi) = isi_sisi(conn, sumber)?;
    let isi_dasar = match dasar {
        Some(d) => {
            let (_, id, isi) = isi_sisi(conn, d)?;
            if id != anggaran_id {
                return Err("Kondisi yang dianggap sama dengan SIPD harus dari tahun yang sama".into());
            }
            Some(isi)
        }
        None => None,
    };
    let (tahun_id, tahun) = tahun_anggaran(conn, anggaran_id)?;
    let dana = conn
        .prepare("SELECT id, nama FROM sumber_dana")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<HashMap<i64, String>>>())
        .map_err(e)?;
    let kode_dana = conn
        .prepare("SELECT id, kode FROM sumber_dana")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get::<_, i64>(0)?.to_string(), r.get(1)?)))?.collect::<rusqlite::Result<HashMap<String, String>>>())
        .map_err(e)?
        .into_iter()
        // Yang diketik sendiri bisa berkode seperti "DAU"
        .filter(|(_, kode)| kode_sah(kode))
        .collect();
    let centang = conn
        .prepare("SELECT kunci, waktu FROM centang_sipd WHERE anggaran_id = ?1")
        .and_then(|mut s| s.query_map([anggaran_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>())
        .map_err(e)?;
    let ids: HashSet<i64> = isi.semua_item().filter_map(|i| i.shs_id).collect();
    let rujukan = Rujukan { kamus: Kamus::muat(conn, tahun).map_err(e)?, shs: kode_shs(conn, &ids).map_err(e)?, centang, kode_dana, anggap: AnggapSama::muat(conn, anggaran_id).map_err(e)? };

    // Semua sub kegiatan yang disebut di rencana, ekspor, atau kondisi dasar
    #[derive(Default)]
    struct Kumpulan<'a> {
        rencana: Option<&'a IsiSubKegiatan>,
        dasar: Option<&'a IsiSubKegiatan>,
        unggahan: Option<Unggahan>,
    }
    let mut semua = HashMap::<String, Kumpulan>::new();
    isi.sub_kegiatan.iter().for_each(|s| semua.entry(kunci_kode(&s.kode)).or_default().rencana = Some(s));
    for s in isi_dasar.iter().flat_map(|i| &i.sub_kegiatan) {
        semua.entry(kunci_kode(&s.kode)).or_default().dasar = Some(s);
    }
    for (kunci, u) in unggahan_terbaru(conn, anggaran_id)? {
        semua.entry(kunci).or_default().unggahan = Some(u);
    }

    let mut hasil = Vec::new();
    for k in semua.into_values() {
        let rencana = k.rencana.map(|s| baris_rencana(s, &dana)).unwrap_or_default();
        let sipd = match (&k.unggahan, &isi_dasar) {
            (Some(u), _) => Some(baris_sipd(conn, tahun_id, &serde_json::from_str(&u.isi_json).map_err(e)?)?),
            (None, Some(_)) => Some(k.dasar.map(|s| baris_rencana(s, &dana)).unwrap_or_default()),
            (None, None) => None,
        };
        let (kode, uraian) = match (k.rencana.or(k.dasar), &k.unggahan) {
            (Some(s), _) => (s.kode.clone(), s.uraian.clone()),
            (None, Some(u)) => (u.kode.clone(), u.uraian.clone()),
            (None, None) => continue,
        };
        // Isi SIPD sebelum diubah: kondisi yang dianggap sama, atau ekspor pertamanya
        let awal = match (&k.unggahan, &isi_dasar) {
            (Some(_), Some(_)) => Some(k.dasar.map(|s| baris_rencana(s, &dana)).unwrap_or_default()),
            (Some(Unggahan { pertama: Some(json), .. }), None) => Some(baris_sipd(conn, tahun_id, &serde_json::from_str(json).map_err(e)?)?),
            _ => None,
        };
        let sejak = k.unggahan.as_ref().map_or("", |u| u.waktu_ekspor.as_str());
        let mut item = sipd.as_ref().map(|s| cocokkan_sub(&kode, &rencana, s, sejak, &rujukan)).unwrap_or_default();
        let terhapus = match k.unggahan {
            Some(_) => tandai_terlihat(&kode, &rencana, awal.as_deref(), &mut item, &rujukan),
            None => Vec::new(),
        };
        hasil.push(SubCocok {
            item, terhapus,
            kode, uraian,
            di_rencana: k.rencana.is_some(),
            total_rencana: rencana.iter().map(|b| b.total).sum(),
            total_sipd: match &k.unggahan {
                Some(u) => Some(u.total),
                None => sipd.map(|s| s.iter().map(|b| b.total).sum()),
            },
            unggahan: k.unggahan.map(|u| InfoUnggahan {
                id: u.id, nama_berkas: u.nama_berkas, waktu_ekspor: u.waktu_ekspor, lebih_lama: u.lebih_lama,
            }),
        });
    }
    hasil.sort_by(|a, b| a.kode.cmp(&b.kode));
    Ok(HasilCocok { label_rencana, total_rencana: hasil.iter().map(|s| s.total_rencana).sum(), sub_kegiatan: hasil })
}

/// Tandai item sudah diketik di SIPD pada `waktu` (setempat), atau lepas tandanya bila kosong.
pub fn centang(conn: &Connection, anggaran_id: i64, kunci: &str, waktu: Option<&str>) -> Hasil<()> {
    match waktu {
        Some(w) => conn.execute(
            "INSERT INTO centang_sipd (anggaran_id, kunci, waktu) VALUES (?1, ?2, ?3)
             ON CONFLICT(anggaran_id, kunci) DO UPDATE SET waktu = excluded.waktu",
            params![anggaran_id, kunci, w],
        ),
        None => conn.execute("DELETE FROM centang_sipd WHERE anggaran_id = ?1 AND kunci = ?2", params![anggaran_id, kunci]),
    }
    .map(|_| ())
    .map_err(e)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::ekspor_sipd::tests::{contoh, tulis, Baris as BarisUji};
    use super::super::ruang_kerja;
    use super::*;

    const SUB_A: &str = "1.01.01.2.01.0001";

    /// Rencana di sub A sama persis dengan `contoh()`, sub B tidak punya data SIPD.
    pub fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, '1.01.01', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '1.01.01.2.01', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES
                (1, 1, '1.01.01.2.01.01', 'A'), (2, 1, '1.01.01.2.01.02', 'B');
            INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (1, 1, 'DC', 'Dana C'), (2, 1, 'PC', 'Pajak Contoh');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1.01', 'Gaji', 3), (2, '5.1.02', 'ATK', 3);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1, 0), (2, 1, 2, 0);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1), (2, 1, 2), (3, 2, 2);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, sumber_dana_id) VALUES
                (1, 1, 'Gaji', 1), (2, 2, 'ATK', 2), (3, 2, 'A TK', 2), (4, 3, 'x', 2);
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES
                (1, 1, 'Gaji Pokok'), (2, 2, 'ATK'), (3, 3, 'ATK'), (4, 3, 'Pelatih'), (5, 4, 'x');
            -- Dua pena kembar sengaja terbalik urutannya dari berkas SIPD
            INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, spesifikasi, volume, satuan, koef2, satuan2, harga, ppn, realisasi) VALUES
                (1, 1, 'Gaji Pokok', NULL, 1, 'Tahun', NULL, NULL, 4000, 0, 0),
                (2, 2, 'kertas', NULL, 2, 'Rim', NULL, NULL, 100, 0, 200),
                (3, 2, 'Pena', 'Biru', 2.5, 'Kotak', NULL, NULL, 100, 10, 0),
                (4, 3, 'Pena', 'Biru', 3, 'Kotak', NULL, NULL, 100, 0, 0),
                (5, 4, 'Pelatih', '-', 3, 'Orang/Hari', 10, 'Kali', 200, 0, 0),
                (6, 5, 'Lain', NULL, 1, 'Buah', NULL, NULL, 50, 0, 0);
        ").unwrap();
        conn
    }

    pub fn unggah(conn: &Connection, nama: &str, waktu: &str, baris: &[BarisUji]) -> Hasil<usize> {
        let path = tulis(nama, SUB_A, "Rp 10.775,00", baris);
        let hasil = simpan(conn, 1, &[BerkasInput { path: path.clone(), entri: None, waktu_ekspor: waktu.into() }]);
        std::fs::remove_file(path).unwrap();
        hasil
    }

    /// ZIP seperti "Semua RKA Rincian Excel", dari pasangan nama dan berkas asalnya.
    fn tulis_zip(nama: &str, isi: &[(&str, Option<&str>)]) -> String {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("aerarium-ekspor-{}-{nama}.zip", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opsi = zip::write::SimpleFileOptions::default();
        zip.add_directory("RKA/", opsi).unwrap();
        for (nama, asal) in isi {
            zip.start_file(*nama, opsi).unwrap();
            zip.write_all(&asal.map_or(b"x".to_vec(), |a| std::fs::read(a).unwrap())).unwrap();
        }
        zip.finish().unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn zip_dibaca_per_berkas_dan_yang_ditolak_tetap_terlihat() {
        let conn = db();
        let a = tulis("zip-a", SUB_A, "Rp 10.775,00", &contoh());
        let b = tulis("zip-b", "1.01.01.2.01.0002", "Rp 10.775,00", &contoh());
        let zip = tulis_zip("campur", &[
            ("RKA/A.xlsx", Some(&a)), ("RKA/B.XLSX", Some(&b)), ("RKA/C.xlsx", Some(&a)),
            ("RKA/Rusak.xlsx", None), ("RKA/Sampul.pdf", None), ("__MACOSX/RKA/._A.xlsx", None),
        ]);
        let hasil = periksa(&conn, 1, &[zip.clone()]).unwrap();
        let galat = |i: usize| hasil[i].galat.clone().unwrap_or_default();
        assert_eq!(hasil.iter().map(|p| p.nama.as_str()).collect::<Vec<_>>(), ["A.xlsx", "B.XLSX", "C.xlsx", "Rusak.xlsx", "Sampul.pdf"]);
        assert_eq!((hasil[0].jumlah_item, galat(0), galat(1)), (5, String::new(), String::new()));
        assert!(galat(2).contains("A.xlsx") && galat(3).contains("tidak bisa dibuka") && galat(4).contains("Bukan berkas Excel"));

        let baik = |p: &PeriksaBerkas| BerkasInput { path: p.path.clone(), entri: p.entri.clone(), waktu_ekspor: "2030-01-02T10:00".into() };
        let masukan: Vec<_> = hasil.iter().filter(|p| p.galat.is_none()).map(baik).collect();
        assert_eq!(simpan(&conn, 1, &masukan).unwrap(), 2);
        let h = cocok(&conn);
        assert!(h.sub_kegiatan.iter().all(|s| s.total_sipd == Some(10_775.0)));
        assert_eq!(h.sub_kegiatan[0].unggahan.as_ref().unwrap().nama_berkas, "A.xlsx");
        [a, b, zip].iter().for_each(|p| std::fs::remove_file(p).unwrap());
    }

    #[test]
    fn pagu_validasi_yang_berbeda_diberitahukan_dan_tetap_bisa_disimpan() {
        let conn = db();
        let path = tulis("pagu-beda", SUB_A, "Rp 10.000,00", &contoh());
        let hasil = periksa(&conn, 1, &[path.clone()]).unwrap();
        assert_eq!((hasil[0].galat.as_deref(), hasil[0].total, hasil[0].pagu_beda), (None, 10_775.0, Some(10_000.0)));
        simpan(&conn, 1, &[BerkasInput { path: path.clone(), entri: None, waktu_ekspor: "2030-01-02T10:00".into() }]).unwrap();
        assert_eq!(cocok(&conn).sub_kegiatan[0].total_sipd, Some(10_775.0));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn zip_tanpa_excel_atau_rusak_ditolak_utuh() {
        let conn = db();
        let pdf = tulis_zip("pdf", &[("RKA A.pdf", None), ("RKA B.pdf", None)]);
        let rusak = tulis_zip("rusak", &[("A.xlsx", None)]);
        std::fs::write(&rusak, b"PK terpotong").unwrap();
        let hasil = periksa(&conn, 1, &[pdf.clone(), rusak.clone()]).unwrap();
        assert_eq!(hasil.len(), 2);
        assert!(hasil[0].galat.as_ref().unwrap().contains("tidak berisi Excel"));
        assert!(hasil[1].galat.as_ref().unwrap().contains("ZIP tidak bisa dibuka"));
        [pdf, rusak].iter().for_each(|p| std::fs::remove_file(p).unwrap());
    }

    pub fn cocok(conn: &Connection) -> HasilCocok {
        cocokkan(conn, &Sumber::Sekarang { anggaran_id: 1 }, None).unwrap()
    }

    fn status(sub: &SubCocok) -> Vec<(&str, Status, bool)> {
        sub.item.iter().filter(|i| i.status != Status::Selesai).map(|i| (i.uraian.as_str(), i.status, i.dugaan)).collect()
    }

    #[test]
    fn isi_yang_sama_selesai_dan_yang_belum_diunggah_bukan_selisih() {
        let conn = db();
        let sebelum = ruang_kerja::baca_isi(&conn, 1).unwrap();
        unggah(&conn, "sama", "2030-01-02T10:00", &contoh()).unwrap();
        let h = cocok(&conn);
        assert_eq!(status(&h.sub_kegiatan[0]), []);
        assert_eq!((h.sub_kegiatan[0].item.len(), h.sub_kegiatan[0].total_sipd), (5, Some(10_775.0)));
        let b = &h.sub_kegiatan[1];
        assert!(b.unggahan.is_none() && b.total_sipd.is_none() && b.item.is_empty());
        assert_eq!(h.total_rencana, 10_825.0);
        assert_eq!(ruang_kerja::baca_isi(&conn, 1).unwrap(), sebelum);
    }

    #[test]
    fn tiap_perbedaan_disebut_isiannya() {
        let conn = db();
        unggah(&conn, "beda", "2030-01-02T10:00", &contoh()).unwrap();
        conn.execute_batch("
            UPDATE rincian_item SET harga = 5000 WHERE id = 1;
            UPDATE rincian_item SET uraian = 'Pelatih senam', koef2 = 12 WHERE id = 5;
            DELETE FROM rincian_item WHERE id = 2;
            INSERT INTO rincian_item (rincian_keterangan_id, uraian, satuan, volume, harga) VALUES (3, 'Map', 'Buah', 1, 10);
        ").unwrap();
        let h = cocok(&conn);
        let sub = &h.sub_kegiatan[0];
        assert_eq!(status(sub), [
            ("Gaji Pokok", Status::Berbeda, false),
            ("Map", Status::BelumDiinput, false),
            ("Pelatih senam", Status::Berbeda, true),
            ("Kertas", Status::HanyaSipd, false),
        ]);
        assert_eq!(sub.item[0].beda, [Beda { isian: "Harga", sipd: "4.000".into(), rencana: "5.000".into(), kecil: None }]);
        let pelatih = sub.item.iter().find(|i| i.dugaan).unwrap();
        assert_eq!(pelatih.beda.iter().map(|b| b.isian).collect::<Vec<_>>(), ["Uraian", "Koefisien"]);
        assert_eq!(pelatih.beda[1].rencana, "3 Orang/Hari x 12 Kali");
    }

    #[test]
    fn pindah_kelompok_dan_ganti_sumber_dana_tetap_item_yang_sama() {
        let conn = db();
        unggah(&conn, "pindah", "2030-01-02T10:00", &contoh()).unwrap();
        conn.execute_batch("
            UPDATE rincian_pengelompokan SET sumber_dana_id = 2 WHERE id = 1;
            UPDATE rincian_keterangan SET label = 'Honor' WHERE id = 4;
        ").unwrap();
        let sub = &cocok(&conn).sub_kegiatan[0];
        assert_eq!(status(sub), [("Gaji Pokok", Status::Berbeda, false), ("Pelatih", Status::Berbeda, false)]);
        let isian: Vec<_> = sub.item.iter().flat_map(|i| &i.beda).map(|b| b.isian).collect();
        assert_eq!(isian, ["Sumber dana", "Keterangan"]);
    }

    #[test]
    fn ekspor_terbaru_yang_dipakai_dan_bisa_dihapus() {
        let conn = db();
        let mut lama = contoh();
        lama[9].0 = "";
        lama[9].1 = "Kertas lama\nSpesifikasi : -";
        unggah(&conn, "baru", "2030-01-02T10:00", &contoh()).unwrap();
        unggah(&conn, "lama", "2030-01-01T10:00", &lama).unwrap();
        let h = cocok(&conn);
        let u = h.sub_kegiatan[0].unggahan.as_ref().unwrap();
        assert_eq!((status(&h.sub_kegiatan[0]).len(), u.lebih_lama), (0, 1));
        hapus(&conn, u.id).unwrap();
        assert_eq!(status(&cocok(&conn).sub_kegiatan[0]), [("kertas", Status::Berbeda, true)]);
        assert!(crate::commands::tahun_anggaran::hapus(&conn, 1).unwrap_err().contains("1 ekspor SIPD"));
    }

    #[test]
    fn berkas_yang_ditolak_tidak_menyimpan_apa_pun() {
        let conn = db();
        let baik = tulis("baik", SUB_A, "Rp 10.775,00", &contoh());
        let salah = tulis("salah", SUB_A, "Rp 10.775,00", &contoh()[..16]);
        let p = periksa(&conn, 1, &[baik.clone(), salah.clone()]).unwrap();
        assert_eq!((p[0].jumlah_item, p[0].total, p[0].galat.is_none(), p[0].diubah.is_some()), (5, 10_775.0, true, true));
        assert!(p[1].galat.is_some());
        let input = |path: &String, waktu: &str| BerkasInput { path: path.clone(), entri: None, waktu_ekspor: waktu.into() };
        assert!(simpan(&conn, 1, &[input(&baik, "2030-01-01T10:00"), input(&salah, "2030-01-01T10:00")]).is_err());
        assert!(simpan(&conn, 1, &[input(&baik, "")]).unwrap_err().contains("Waktu ekspor"));
        conn.execute("UPDATE tahun_anggaran SET tahun = 2031", []).unwrap();
        assert!(simpan(&conn, 1, &[input(&baik, "2030-01-01T10:00")]).unwrap_err().contains("tahun 2030"));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM unggahan_sipd", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        [baik, salah].iter().for_each(|p| std::fs::remove_file(p).unwrap());
    }

    #[test]
    fn uraian_gaji_tidak_dibandingkan() {
        let conn = db();
        conn.execute_batch("
            UPDATE rekening SET kode = '5.1.01.01.001.00001' WHERE id = 1;
            UPDATE rincian_item SET uraian = 'Nama lain' WHERE id = 1;
        ").unwrap();
        let mut baris = contoh();
        baris[2].0 = "5.1.01.01.001.00001";
        unggah(&conn, "gaji", "2030-01-02T10:00", &baris).unwrap();
        let sub = &cocok(&conn).sub_kegiatan[0];
        assert_eq!(status(sub), []);
        assert!(sub.item[0].gaji && !sub.item[1].gaji);
    }

    #[test]
    fn tanda_diketik_gugur_bila_rencana_berubah_atau_ada_ekspor_baru() {
        let conn = db();
        unggah(&conn, "centang", "2030-01-02T10:00", &contoh()).unwrap();
        conn.execute("UPDATE rincian_item SET harga = 5000 WHERE id = 1", []).unwrap();
        let gaji = |conn: &Connection| {
            let mut h = cocok(conn);
            h.sub_kegiatan[0].item.remove(0)
        };
        let kunci = gaji(&conn).kunci;
        centang(&conn, 1, &kunci, Some("2030-01-02T10:30")).unwrap();
        assert!(gaji(&conn).diketik);

        conn.execute("UPDATE rincian_item SET harga = 6000 WHERE id = 1", []).unwrap();
        assert!(!gaji(&conn).diketik);
        conn.execute("UPDATE rincian_item SET harga = 5000 WHERE id = 1", []).unwrap();
        assert!(gaji(&conn).diketik);

        // Ekspor sesudahnya masih berisi angka lama, berarti belum benar-benar masuk SIPD
        unggah(&conn, "centang2", "2030-01-02T11:00", &contoh()).unwrap();
        assert!(!gaji(&conn).diketik && gaji(&conn).tanda_gugur);
        centang(&conn, 1, &kunci, Some("2030-01-02T11:30")).unwrap();
        assert!(gaji(&conn).diketik && !gaji(&conn).tanda_gugur);
        centang(&conn, 1, &kunci, None).unwrap();
        assert!(!gaji(&conn).diketik);
    }

    #[test]
    fn perubahan_yang_sudah_ada_di_ekspor_terlihat() {
        let conn = db();
        // Isi SIPD semula: gaji masih 3.000, dan ada item yang harus dihapus
        conn.execute_batch("
            UPDATE rincian_item SET harga = 3000 WHERE id = 1;
            INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, harga) VALUES (9, 2, 'Map', 'Buah', 1, 10);
        ").unwrap();
        let rekam = ruang_kerja::rekam(&conn, 1, Some("RKA".into())).unwrap();
        conn.execute_batch("UPDATE rincian_item SET harga = 4000 WHERE id = 1; DELETE FROM rincian_item WHERE id = 9;").unwrap();
        let terlihat = |dasar: Option<&Sumber>| {
            let sub = cocokkan(&conn, &Sumber::Sekarang { anggaran_id: 1 }, dasar).unwrap().sub_kegiatan.remove(0);
            let nama = |i: &[ItemCocok]| i.iter().filter(|i| i.terlihat).map(|i| i.uraian.clone()).collect::<Vec<_>>();
            (nama(&sub.item), nama(&sub.terhapus))
        };
        let dasar = Sumber::Rekam { id: rekam };
        assert_eq!(terlihat(Some(&dasar)), (vec![], vec![]));
        unggah(&conn, "terlihat", "2030-01-02T10:00", &contoh()).unwrap();
        assert_eq!(terlihat(Some(&dasar)), (vec!["Gaji Pokok".into()], vec!["Map".into()]));
        // Tanpa keadaan semula, yang tidak pernah ditandai tidak bisa disebut baru diubah
        assert_eq!(terlihat(None), (vec![], vec![]));
        let kunci = cocok(&conn).sub_kegiatan[0].item[0].kunci.clone();
        centang(&conn, 1, &kunci, Some("2030-01-02T09:00")).unwrap();
        assert_eq!(terlihat(None).0, ["Gaji Pokok"]);
    }

    #[test]
    fn perbedaan_kecil_yang_dianggap_sama_hilang_sampai_nilainya_berubah() {
        let conn = db();
        unggah(&conn, "kecil", "2030-01-02T10:00", &contoh()).unwrap();
        conn.execute("UPDATE rincian_item SET satuan = 'Lembar' WHERE id = 2", []).unwrap();
        let kertas = |conn: &Connection| cocok(conn).sub_kegiatan[0].item.remove(1);
        let k = kertas(&conn).beda[0].kecil.clone().unwrap();
        super::super::anggap_sama::atur(&conn, 1, &[k.kunci.clone()], true).unwrap();
        let i = kertas(&conn);
        assert_eq!((i.status, i.beda.len(), i.dianggap.len(), i.terlihat), (Status::Selesai, 0, 1, false));

        // Nominal tidak pernah ikut dianggap sama
        conn.execute("UPDATE rincian_item SET volume = 9 WHERE id = 2", []).unwrap();
        assert!(kertas(&conn).beda[0].kecil.is_none());
        conn.execute("UPDATE rincian_item SET volume = 2, satuan = 'Dus' WHERE id = 2", []).unwrap();
        assert_eq!(kertas(&conn).status, Status::Berbeda);
        conn.execute("UPDATE rincian_item SET satuan = 'Lembar' WHERE id = 2", []).unwrap();
        super::super::anggap_sama::atur(&conn, 1, &[k.kunci], false).unwrap();
        assert_eq!(kertas(&conn).status, Status::Berbeda);
    }

    #[test]
    fn ekspor_pertama_menjadi_keadaan_semula() {
        let conn = db();
        let mut lama = contoh();
        lama[9].1 = "Kertas lama\nSpesifikasi : -";
        unggah(&conn, "semula", "2030-01-01T10:00", &lama).unwrap();
        unggah(&conn, "kini", "2030-01-02T10:00", &contoh()).unwrap();
        let sub = &cocok(&conn).sub_kegiatan[0];
        assert_eq!(sub.item.iter().filter(|i| i.terlihat).map(|i| i.uraian.as_str()).collect::<Vec<_>>(), ["kertas"]);
    }

    #[test]
    fn sub_tanpa_ekspor_memakai_kondisi_yang_dianggap_sama() {
        let conn = db();
        let rekam = ruang_kerja::rekam(&conn, 1, Some("RKA".into())).unwrap();
        conn.execute_batch("
            UPDATE rincian_item SET harga = 60 WHERE id = 6;
            UPDATE rincian_item SET harga = 5000 WHERE id = 1;
        ").unwrap();
        unggah(&conn, "dasar", "2030-01-02T10:00", &contoh()).unwrap();
        let h = cocokkan(&conn, &Sumber::Sekarang { anggaran_id: 1 }, Some(&Sumber::Rekam { id: rekam })).unwrap();
        assert_eq!(status(&h.sub_kegiatan[0]), [("Gaji Pokok", Status::Berbeda, false)]);
        let b = &h.sub_kegiatan[1];
        assert_eq!((status(b), b.total_sipd, b.unggahan.is_none()), (vec![("Lain", Status::Berbeda, false)], Some(50.0), true));
    }
}
