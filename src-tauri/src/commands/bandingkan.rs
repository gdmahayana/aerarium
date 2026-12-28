//! Bandingkan dua kondisi anggaran: kondisi sekarang, rekam, atau penetapan.
//!
//! Kedua sisi diubah dulu menjadi pohon JSON (lihat `ke_pohon`),
//! lalu dibandingkan bertingkat: sub kegiatan > rekening > pengelompokan >
//! keterangan > item. Penetapan format lama (sebelum ada rekam)
//! hanya punya tingkat sub kegiatan, jadi perbandingannya berhenti di situ.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::commands::anggap_sama::{teks_barang, AnggapSama, Kecil};
use crate::commands::rekening::{belum_bernama, Kamus};
use crate::commands::tautan_shs::{kode_shs, rekening_gaji, KodeShs};
use crate::commands::{anggaran, nama_tahun, ruang_kerja};
use crate::models::ruang_kerja::Isi;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "jenis", rename_all = "lowercase")]
pub enum Sumber {
    /// Kondisi kerja saat ini
    Sekarang { anggaran_id: i64 },
    /// Anggaran utama, juga saat yang sedang dikerjakan sebuah uji coba
    Utama { anggaran_id: i64 },
    #[serde(rename = "uji_coba")]
    UjiCoba { id: i64 },
    Rekam { id: i64 },
    Penetapan { id: i64 },
}

pub(super) struct Sisi {
    pub(super) label: String,
    pub(super) anggaran_id: i64,
    pub(super) data: Value,
    /// Isi sampai item? (false untuk penetapan format lama)
    pub(super) penuh: bool,
}

/// Isi anggaran sebagai pohon JSON, dengan `total` di setiap tingkat.
fn ke_pohon(isi: &Isi) -> Result<Value, String> {
    fn isi_total(simpul: &mut Value, anak: &[&str]) -> f64 {
        let total = match anak.split_first() {
            Some((k, sisa)) => {
                simpul[*k].as_array_mut().into_iter().flatten().map(|n| isi_total(n, sisa)).sum()
            }
            None => ["koef2", "koef3", "koef4"]
                .iter()
                .fold(simpul["volume"].as_f64().unwrap_or(0.0), |n, k| n * simpul[*k].as_f64().unwrap_or(1.0))
                * simpul["harga"].as_f64().unwrap_or(0.0)
                * (1.0 + simpul["ppn"].as_f64().unwrap_or(0.0) / 100.0),
        };
        simpul["total"] = json!(total);
        total
    }
    let mut data = serde_json::to_value(isi).map_err(|e| e.to_string())?;
    for sub in data["sub_kegiatan"].as_array_mut().into_iter().flatten() {
        isi_total(sub, &["rekening", "pengelompokan", "keterangan", "item"]);
    }
    if let Some(sub) = data["sub_kegiatan"].as_array_mut() {
        sub.sort_by(|a, b| a["kode"].as_str().cmp(&b["kode"].as_str()));
    }
    Ok(data)
}

pub(super) fn muat_sisi(conn: &Connection, sumber: &Sumber) -> Result<Sisi, String> {
    match sumber {
        Sumber::Sekarang { anggaran_id } => {
            let label = match ruang_kerja::get_uji_coba_aktif(conn, *anggaran_id)? {
                Some(u) => format!("Uji coba \"{}\" sekarang", u.nama),
                None => "Kondisi sekarang".into(),
            };
            let data = ke_pohon(&ruang_kerja::baca_isi(conn, *anggaran_id)?)?;
            Ok(Sisi { label, anggaran_id: *anggaran_id, data, penuh: true })
        }
        Sumber::Utama { anggaran_id } => {
            let data = ke_pohon(&ruang_kerja::isi_utama(conn, *anggaran_id)?)?;
            Ok(Sisi { label: "Anggaran utama".into(), anggaran_id: *anggaran_id, data, penuh: true })
        }
        Sumber::UjiCoba { id } => {
            let (u, isi) = ruang_kerja::isi_uji_coba(conn, *id)?;
            let label = format!("Uji coba \"{}\"", u.nama);
            Ok(Sisi { label, anggaran_id: u.anggaran_id, data: ke_pohon(&isi)?, penuh: true })
        }
        Sumber::Rekam { id } => {
            let (r, isi) = ruang_kerja::rekam_by_id(conn, *id)?;
            let label = format!("Rekam: {}", r.pesan.unwrap_or(r.created_at));
            Ok(Sisi { label, anggaran_id: r.anggaran_id, data: ke_pohon(&isi)?, penuh: true })
        }
        Sumber::Penetapan { id } => {
            let p = anggaran::get_penetapan_by_id(conn, *id)?;
            let json = anggaran::get_penetapan_json(conn, *id)?;
            let data = if p.sampai_item {
                ke_pohon(&ruang_kerja::dari_json(&json)?)?
            } else {
                serde_json::from_str(&json).map_err(|e| e.to_string())?
            };
            let label = match p.dasar.nomor.filter(|n| !n.is_empty()) {
                Some(n) => format!("{} {}", p.nama, n),
                None => p.nama,
            };
            Ok(Sisi { label, anggaran_id: p.anggaran_id, data, penuh: p.sampai_item })
        }
    }
}

/// Muat snapshot dari sumber mana pun: (label, data JSON, penuh sampai item?)
pub fn muat_snapshot(conn: &Connection, sumber: &Sumber) -> Result<(String, Value, bool), String> {
    let s = muat_sisi(conn, sumber)?;
    Ok((s.label, s.data, s.penuh))
}

// ─── Definisi tingkat ──────────────────────────────────────

struct Tingkat {
    nama: &'static str,
    /// nama array anak di JSON
    anak: Option<&'static str>,
    /// nama field total di JSON
    total: &'static str,
    /// kunci bila kedua sisi dari anggaran yang sama (id stabil)
    kunci_id: &'static str,
}

const TINGKAT: [Tingkat; 5] = [
    Tingkat { nama: "sub_kegiatan",  anak: Some("rekening"),      total: "total_rincian", kunci_id: "master_sub_kegiatan_id" },
    Tingkat { nama: "rekening",      anak: Some("pengelompokan"), total: "total",         kunci_id: "rekening_id" },
    Tingkat { nama: "pengelompokan", anak: Some("keterangan"),    total: "total",         kunci_id: "id" },
    Tingkat { nama: "keterangan",    anak: Some("item"),          total: "total",         kunci_id: "id" },
    Tingkat { nama: "item",          anak: None,                  total: "total",         kunci_id: "id" },
];

fn teks(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

/// Kunci pencocokan. Sub kegiatan & rekening selalu memakai id master
/// (stabil antar tahun). Tingkat di bawahnya memakai id baris bila kedua
/// sisi dari anggaran yang sama; selain itu memakai label/uraian.
fn kunci(tingkat: usize, v: &Value, anggaran_sama: bool) -> String {
    let t = &TINGKAT[tingkat];
    let pakai_id = tingkat <= 1 || anggaran_sama;
    if pakai_id {
        if let Some(id) = v[t.kunci_id].as_i64() {
            return id.to_string();
        }
    }
    match tingkat {
        2 | 3 => teks(v, "label").to_lowercase(),
        4 => format!(
            "{}|{}|{}",
            teks(v, "uraian").to_lowercase(),
            teks(v, "spesifikasi").to_lowercase(),
            teks(v, "satuan").to_lowercase()
        ),
        _ => teks(v, "kode"),
    }
}

fn label(tingkat: usize, v: &Value) -> String {
    match tingkat {
        0 | 1 if belum_bernama(&teks(v, "kode"), &teks(v, "uraian")) => teks(v, "kode"),
        0 | 1 => format!("{} — {}", teks(v, "kode"), teks(v, "uraian")),
        2 => format!("# {}", teks(v, "label")),
        3 => format!("- {}", teks(v, "label")),
        _ => {
            let sp = teks(v, "spesifikasi");
            if sp.is_empty() { teks(v, "uraian") } else { format!("{} ({})", teks(v, "uraian"), sp) }
        }
    }
}

pub(super) fn angka(n: f64) -> String {
    // 1234567.5 → "1.234.567,5" (format Indonesia, tanpa desimal bila bulat)
    let neg = n < 0.0;
    let abs = n.abs();
    let mut bulat = abs.trunc();
    let mut desimal = format!("{:.2}", abs - bulat); // "0.50"
    if desimal.starts_with('1') {
        // 0.999 dibulatkan ke 1.00
        bulat += 1.0;
        desimal = "0.00".into();
    }
    let s = format!("{}", bulat as i64);
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    let pecahan = desimal[2..].trim_end_matches('0');
    if !pecahan.is_empty() {
        out.push(',');
        out.push_str(pecahan);
    }
    if neg && out != "0" { format!("-{}", out) } else { out }
}

/// Isi item yang hanya ada di satu sisi, mis. "volume 0 → 30 Buah" dan "harga 106.300".
pub(super) fn isi_item(v: &Value, baru: bool) -> Vec<String> {
    let koef: Vec<String> = [("volume", "satuan"), ("koef2", "satuan2"), ("koef3", "satuan3"), ("koef4", "satuan4")]
        .iter()
        .filter_map(|(k, s)| Some(format!("{} {}", angka(v[*k].as_f64()?), teks(v, s)).trim().to_string()))
        .collect();
    let volume = koef.join(" x ");
    let mut out = vec![
        if baru { format!("volume 0 → {volume}") } else { format!("volume {volume} → 0") },
        format!("harga {}", angka(v["harga"].as_f64().unwrap_or(0.0))),
    ];
    if let Some(ppn) = v["ppn"].as_f64().filter(|p| *p > 0.0) {
        out.push(format!("PPN {}%", angka(ppn)));
    }
    out
}

/// Daftar perubahan isian item, mis. "harga 50.000 → 55.000".
pub(super) fn perubahan_item(a: &Value, b: &Value) -> Vec<String> {
    isian_berubah(a, b).into_iter().map(|(_, teks)| teks).collect()
}

/// Satuan semua koefisien, seperti yang dibandingkan di Cocokkan SIPD.
fn semua_satuan(v: &Value) -> String {
    let koef = [("volume", "satuan"), ("koef2", "satuan2"), ("koef3", "satuan3"), ("koef4", "satuan4")];
    koef.iter().filter(|(k, _)| v[*k].is_number()).map(|(_, s)| teks(v, s)).collect::<Vec<_>>().join("x")
}

/// Perubahan item beserta nama isiannya.
fn isian_berubah(a: &Value, b: &Value) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for k in ["uraian", "spesifikasi", "satuan"] {
        let (x, y) = (teks(a, k), teks(b, k));
        if x != y {
            out.push((k, format!("{} \"{}\" → \"{}\"", k, x, y)));
        }
    }
    let angka_field = [
        ("volume", "volume"), ("koef2", "koefisien 2"), ("koef3", "koefisien 3"),
        ("koef4", "koefisien 4"), ("harga", "harga"), ("ppn", "PPN %"), ("realisasi", "realisasi"),
    ];
    for (k, nama) in angka_field {
        let (x, y) = (a[k].as_f64(), b[k].as_f64());
        let beda = match (x, y) {
            (Some(x), Some(y)) => (x - y).abs() > 1e-6,
            (None, None) => false,
            _ => true,
        };
        if beda {
            let f = |v: Option<f64>| v.map(angka).unwrap_or_else(|| "—".into());
            out.push((k, format!("{} {} → {}", nama, f(x), f(y))));
        }
    }
    out
}

#[derive(Default, Serialize, Debug, Clone, Copy, PartialEq)]
pub struct Ringkasan {
    pub tambah: i64,
    pub hapus: i64,
    pub ubah: i64,
}

/// Perbedaan yang sudah dianggap sama, untuk ditampilkan dan dibatalkan.
#[derive(Debug, Clone, Serialize)]
pub struct Dianggap {
    pub sub: String,
    pub label: String,
    #[serde(flatten)]
    pub kecil: Kecil,
}

/// Keluarkan perbedaan yang sudah dianggap sama dari `n`, dan isi `kecil` dengan yang masih bisa.
fn terapkan_anggap(n: &mut Value, sub: &str, rekening: &str, anggap: &AnggapSama, hasil: &mut Vec<Dianggap>) {
    let kode = teks(n, "kode");
    let (sub, rekening) = match n["tingkat"].as_str() {
        Some("sub_kegiatan") => (kode.as_str(), rekening),
        Some("rekening") => (sub, kode.as_str()),
        _ => (sub, rekening),
    };
    let mut ada_beda = false;
    for a in n["anak"].as_array_mut().into_iter().flatten() {
        terapkan_anggap(a, sub, rekening, anggap, hasil);
        ada_beda |= a["status"] != "sama";
    }
    let mentah: Vec<[String; 4]> = serde_json::from_value(n["kecil"].take()).unwrap_or_default();
    let (sudah, belum): (Vec<Kecil>, Vec<Kecil>) = mentah
        .into_iter()
        .map(|[isian, x, y, teks]| Kecil::baru(sub, rekening, &isian, &x, &y, teks))
        .partition(|k| anggap.berlaku(k));
    if let Some(p) = n["perubahan"].as_array_mut() {
        p.retain(|t| !sudah.iter().any(|k| *t == k.teks));
        ada_beda |= !p.is_empty();
    }
    if n["status"] == "ubah" && !ada_beda && n["selisih"].as_f64().unwrap_or(0.0).abs() <= 0.5 {
        n["status"] = json!("sama");
    }
    n["kecil"] = json!(belum);
    let label = teks(n, "label");
    hasil.extend(sudah.into_iter().map(|kecil| Dianggap { sub: sub.into(), label: label.clone(), kecil }));
}

/// Jumlah item yang berubah di bawah tiap simpul, dicatat di `ringkasan` simpul itu.
fn hitung_item(node: &mut Value) -> Ringkasan {
    let mut r = Ringkasan::default();
    if node["tingkat"] == "item" {
        match node["status"].as_str() {
            Some("tambah") => r.tambah += 1,
            Some("hapus") => r.hapus += 1,
            Some("ubah") => r.ubah += 1,
            _ => {}
        }
        return r;
    }
    for a in node["anak"].as_array_mut().into_iter().flatten() {
        let n = hitung_item(a);
        r.tambah += n.tambah;
        r.hapus += n.hapus;
        r.ubah += n.ubah;
    }
    node["ringkasan"] = json!(r);
    r
}

/// Rekam menyimpan nama rekening saat itu, yang mungkin belum ada. Pakai nama
/// yang sekarang diketahui bila begitu.
fn lengkapi_nama(data: &mut Value, kamus: &Kamus) {
    for sub in data["sub_kegiatan"].as_array_mut().into_iter().flatten() {
        for rek in sub["rekening"].as_array_mut().into_iter().flatten() {
            let kode = teks(rek, "kode");
            if belum_bernama(&kode, &teks(rek, "uraian")) {
                if let Some(nama) = kamus.nama(&kode) {
                    rek["uraian"] = json!(nama);
                }
            }
        }
    }
}

fn nama_dana(conn: &Connection) -> Result<HashMap<i64, (String, String)>, String> {
    conn.prepare("SELECT id, kode, nama FROM sumber_dana")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect())
        .map_err(|e| e.to_string())
}

/// Satu kondisi beserta nama rekening dan sumber dananya, untuk daftar tanpa pembanding.
pub(super) fn sisi_bernama(conn: &Connection, sumber: &Sumber) -> Result<Sisi, String> {
    let mut sisi = muat_sisi(conn, sumber)?;
    let kamus = nama_tahun::dari_anggaran(conn, sisi.anggaran_id).and_then(|tahun| Kamus::muat(conn, tahun)).map_err(|e| e.to_string())?;
    lengkapi_nama(&mut sisi.data, &kamus);
    lengkapi_dana(&mut sisi.data, &nama_dana(conn)?);
    Ok(sisi)
}

/// Id sumber dana diganti kode dan namanya, karena idnya berbeda di tiap tahun.
fn lengkapi_dana(data: &mut Value, dana: &HashMap<i64, (String, String)>) {
    let isi = |n: &mut Value| {
        if let Some(id) = n["sumber_dana_id"].as_i64() {
            let (kode, nama) = dana.get(&id).cloned().unwrap_or_else(|| (format!("#{id}"), "(sudah dihapus)".into()));
            n["sumber_dana"] = json!({ "kode": kode.trim().to_lowercase(), "nama": nama });
        }
    };
    for sub in data["sub_kegiatan"].as_array_mut().into_iter().flatten() {
        isi(sub);
        for rek in sub["rekening"].as_array_mut().into_iter().flatten() {
            rek["pengelompokan"].as_array_mut().into_iter().flatten().for_each(isi);
        }
    }
}

fn hapus_kecil(n: &mut Value) {
    n["kecil"] = json!([]);
    n["anak"].as_array_mut().into_iter().flatten().for_each(hapus_kecil);
}

fn beda_dana(a: &Value, b: &Value) -> Option<String> {
    let (a, b) = (&a["sumber_dana"], &b["sumber_dana"]);
    let nama = |d: &Value| d["nama"].as_str().unwrap_or("(belum diisi)").to_string();
    (a["kode"] != b["kode"]).then(|| format!("sumber dana {} → {}", nama(a), nama(b)))
}

pub(super) fn nama_jenis(jenis: &str) -> &'static str {
    if jenis == "pemaketan" { "paket pekerjaan" } else { "pengelompokan belanja" }
}

/// Id SHS semua item di kedua sisi.
fn id_shs(simpul: &[Value], ids: &mut HashSet<i64>) {
    for n in simpul {
        ids.extend(["shs_id", "shs_id_lama"].iter().filter_map(|k| n[*k].as_i64()));
        id_shs(n["anak"].as_array().map_or(&[][..], |a| a), ids);
    }
}

/// Lengkapi item dengan kode SHS-nya (`shs`), atau tandai `tanpa_shs` bila item itu
/// seharusnya memakai SHS tetapi belum terhubung.
fn lengkapi_shs(n: &mut Value, kode: &HashMap<i64, KodeShs>, wajib: bool) {
    let wajib = match n["tingkat"].as_str() {
        Some("sub_kegiatan") => n["bebas_shs"] != true,
        Some("rekening") => wajib && !rekening_gaji(n["kode"].as_str().unwrap_or("")),
        _ => wajib,
    };
    if n["tingkat"] == "item" {
        let cari = |k: &str| n[k].as_i64().and_then(|id| kode.get(&id));
        let (baru, lama) = (cari("shs_id"), cari("shs_id_lama"));
        // Tautan yang berganti sendiri saat SHS diimpor bukan perubahan anggaran, jadi
        // hanya disebut pada item yang isinya memang berubah
        if let (Some(x), Some(y), "ubah") = (lama, baru, n["status"].as_str().unwrap_or("")) {
            if x.kode != y.kode {
                let teks = format!("kode SHS {} → {}", x.kode, y.kode);
                n["shs"] = json!(y);
                n["perubahan"].as_array_mut().into_iter().for_each(|p| p.push(json!(teks)));
                return;
            }
        }
        let (shs, tanpa) = (json!(baru), wajib && baru.is_none());
        n["shs"] = shs;
        n["tanpa_shs"] = json!(tanpa);
        return;
    }
    for a in n["anak"].as_array_mut().into_iter().flatten() {
        lengkapi_shs(a, kode, wajib);
    }
}

/// Satu baris rekap: jumlah semua sub kegiatan untuk satu tingkat kode rekening.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct RekapRekening {
    pub kode: String,
    /// 1 = akun, sampai 6 = sub rincian objek
    pub level: usize,
    pub tingkat: &'static str,
    pub uraian: Option<String>,
    pub a: f64,
    pub b: f64,
    pub selisih: f64,
    /// Nilainya berubah, atau ada rekening di bawahnya yang nilainya berubah
    pub berubah: bool,
}

fn rekap_rekening(a: &Value, b: &Value, kamus: &Kamus) -> Vec<RekapRekening> {
    let mut nilai = BTreeMap::<String, [f64; 2]>::new();
    for (i, sisi) in [a, b].into_iter().enumerate() {
        for sub in daftar(Some(sisi), "sub_kegiatan") {
            for rek in daftar(Some(sub), "rekening") {
                nilai.entry(teks(rek, "kode")).or_default()[i] += rek["total"].as_f64().unwrap_or(0.0);
            }
        }
    }
    let mut hasil = BTreeMap::<String, RekapRekening>::new();
    for (kode, [a, b]) in nilai {
        let berubah = (a - b).abs() > 0.5;
        for (i, j) in kamus.jenjang(&kode).into_iter().enumerate() {
            let r = hasil.entry(j.kode.clone()).or_insert(RekapRekening {
                kode: j.kode, level: i + 1, tingkat: j.tingkat, uraian: j.uraian,
                a: 0.0, b: 0.0, selisih: 0.0, berubah: false,
            });
            r.a += a;
            r.b += b;
            r.selisih = r.b - r.a;
            r.berubah |= berubah;
        }
    }
    hasil.into_values().collect()
}

fn daftar<'a>(v: Option<&'a Value>, kunci_anak: &str) -> Vec<&'a Value> {
    v.and_then(|v| v[kunci_anak].as_array()).map(|a| a.iter().collect()).unwrap_or_default()
}

/// Bandingkan dua daftar simpul pada satu tingkat, urutan mengikuti A lalu
/// tambahan dari B. Kunci ganda diberi nomor kemunculan.
fn bandingkan_tingkat(
    tingkat: usize,
    a: &[&Value],
    b: &[&Value],
    anggaran_sama: bool,
    dalam: bool,
) -> Vec<Value> {
    fn berkunci<'a>(t: usize, xs: &[&'a Value], sama: bool) -> Vec<(String, &'a Value)> {
        let mut hitung = std::collections::HashMap::<String, usize>::new();
        xs.iter()
            .map(|v| {
                let k = kunci(t, v, sama);
                let n = hitung.entry(k.clone()).or_insert(0);
                *n += 1;
                (if *n > 1 { format!("{}#{}", k, n) } else { k }, *v)
            })
            .collect()
    }
    let ka = berkunci(tingkat, a, anggaran_sama);
    let kb = berkunci(tingkat, b, anggaran_sama);
    let peta_b: HashMap<&str, &Value> = kb.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let kunci_a: HashSet<&str> = ka.iter().map(|(k, _)| k.as_str()).collect();
    let mut sisa_b: Vec<&Value> =
        kb.iter().filter(|(k, _)| !kunci_a.contains(k.as_str())).map(|(_, v)| *v).collect();

    let mut urutan: Vec<(Option<&Value>, Option<&Value>)> = Vec::new();
    for (k, va) in &ka {
        // Id berganti kalau rinciannya diimpor atau diketik ulang; kenali dari uraiannya
        let vb = peta_b.get(k.as_str()).copied().or_else(|| {
            let i = sisa_b.iter().position(|vb| kunci(tingkat, vb, false) == kunci(tingkat, va, false))?;
            Some(sisa_b.remove(i))
        });
        urutan.push((Some(*va), vb));
    }
    urutan.extend(sisa_b.into_iter().map(|vb| (None, Some(vb))));

    let t = &TINGKAT[tingkat];
    urutan
        .into_iter()
        .map(|(va, vb)| simpul(tingkat, t, va, vb, anggaran_sama, dalam))
        .collect()
}

fn simpul(
    tingkat: usize,
    t: &Tingkat,
    va: Option<&Value>,
    vb: Option<&Value>,
    anggaran_sama: bool,
    dalam: bool,
) -> Value {
    let wakil = vb.or(va).expect("salah satu sisi ada");
    let total_a = va.map(|v| v[t.total].as_f64().unwrap_or(0.0));
    let total_b = vb.map(|v| v[t.total].as_f64().unwrap_or(0.0));

    let anak: Vec<Value> = match (t.anak, dalam) {
        (Some(k), true) => bandingkan_tingkat(tingkat + 1, &daftar(va, k), &daftar(vb, k), anggaran_sama, dalam),
        _ => Vec::new(),
    };

    let mut perubahan = Vec::new();
    // Perbedaan yang boleh dianggap sama: [isian, nilai A, nilai B, teks]
    let mut kecil: Vec<[String; 4]> = Vec::new();
    if tingkat == 4 {
        perubahan = match (va, vb) {
            (Some(a), Some(b)) => {
                let barang = |v: &Value| teks_barang(&teks(v, "uraian"), &teks(v, "spesifikasi"));
                let barang_sama = barang(a) == barang(b);
                let mut isian = isian_berubah(a, b);
                isian.retain(|(k, _)| !barang_sama || !matches!(*k, "uraian" | "spesifikasi"));
                kecil.extend(isian.iter().filter_map(|(k, t)| match *k {
                    "satuan" => Some([k.to_string(), semua_satuan(a), semua_satuan(b), t.clone()]),
                    "uraian" | "spesifikasi" => Some([k.to_string(), teks(a, k), teks(b, k), t.clone()]),
                    _ => None,
                }));
                isian.into_iter().map(|(_, t)| t).collect()
            }
            _ => isi_item(wakil, va.is_none()),
        };
    }
    if let (2 | 3, Some(a), Some(b)) = (tingkat, va, vb) {
        if teks(a, "label") != teks(b, "label") {
            let t = format!("nama \"{}\" → \"{}\"", teks(a, "label"), teks(b, "label"));
            let isian = if tingkat == 2 { "kelompok" } else { "keterangan" };
            kecil.push([isian.into(), teks(a, "label"), teks(b, "label"), t.clone()]);
            perubahan.push(t);
        }
    }
    // Nama kelompok yang berganti adalah perubahan uraian; sumber dana dan jenisnya bukan
    let ganti_nama = !perubahan.is_empty();
    if let (2, Some(a), Some(b)) = (tingkat, va, vb) {
        if a["jenis"] != b["jenis"] {
            perubahan.push(format!("jenis {} → {}", nama_jenis(&teks(a, "jenis")), nama_jenis(&teks(b, "jenis"))));
        }
    }
    if let (0 | 2, Some(a), Some(b)) = (tingkat, va, vb) {
        perubahan.extend(beda_dana(a, b));
    }
    if tingkat == 0 {
        if let (Some(a), Some(b)) = (va, vb) {
            let (pa, pb) = (a["pagu"].as_f64().unwrap_or(0.0), b["pagu"].as_f64().unwrap_or(0.0));
            if (pa - pb).abs() > 0.5 {
                perubahan.push(format!("pagu {} → {}", angka(pa), angka(pb)));
            }
        }
    }

    let status = match (va, vb) {
        (None, Some(_)) => "tambah",
        (Some(_), None) => "hapus",
        _ => {
            let total_beda = (total_a.unwrap_or(0.0) - total_b.unwrap_or(0.0)).abs() > 0.5;
            let anak_beda = anak.iter().any(|n| n["status"] != "sama");
            if total_beda || anak_beda || !perubahan.is_empty() { "ubah" } else { "sama" }
        }
    };

    let mut n = json!({
        "tingkat": t.nama,
        "label": label(tingkat, wakil),
        "a": total_a,
        "b": total_b,
        "selisih": total_b.unwrap_or(0.0) - total_a.unwrap_or(0.0),
        "status": status,
        "perubahan": perubahan,
        "kecil": kecil,
        "anak": anak,
    });
    if tingkat == 2 || tingkat == 3 {
        n["ganti_nama"] = json!(ganti_nama);
    }
    if tingkat <= 1 {
        n["kode"] = json!(teks(wakil, "kode"));
    }
    if tingkat == 4 {
        n["shs_id"] = wakil["shs_id"].clone();
        n["shs_id_lama"] = va.map_or(Value::Null, |v| v["shs_id"].clone());
    }
    if tingkat == 0 {
        n["bebas_shs"] = wakil["bebas_shs"].clone();
        n["pagu_a"] = json!(va.map(|v| v["pagu"].as_f64().unwrap_or(0.0)));
        n["pagu_b"] = json!(vb.map(|v| v["pagu"].as_f64().unwrap_or(0.0)));
    }
    n
}

#[derive(Serialize, Debug)]
pub struct HasilBandingkan {
    pub label_a: String,
    pub label_b: String,
    /// false bila salah satu sisi penetapan format lama → hanya sampai sub kegiatan
    pub sampai_item: bool,
    pub total_pagu_a: f64,
    pub total_pagu_b: f64,
    pub total_rincian_a: f64,
    pub total_rincian_b: f64,
    pub ringkasan_item: Ringkasan,
    /// Perbedaan yang tidak ditampilkan karena sudah dianggap sama
    pub dianggap: Vec<Dianggap>,
    pub sub_kegiatan: Vec<Value>,
    /// Kosong bila `sampai_item` false
    pub rekap_rekening: Vec<RekapRekening>,
}

fn jumlah(data: &Value, k: &str) -> f64 {
    data["sub_kegiatan"]
        .as_array()
        .map(|a| a.iter().map(|s| s[k].as_f64().unwrap_or(0.0)).sum())
        .unwrap_or(0.0)
}

pub fn bandingkan(conn: &Connection, a: Sumber, b: Sumber) -> Result<HasilBandingkan, String> {
    let (sa, sb) = (muat_sisi(conn, &a)?, muat_sisi(conn, &b)?);
    let anggap = AnggapSama::muat(conn, sb.anggaran_id).map_err(|e| e.to_string())?;
    // Konfirmasi tersimpan per anggaran, jadi tidak berlaku antar tahun
    let anggap = (sa.anggaran_id == sb.anggaran_id).then_some(&anggap);
    bandingkan_dengan(conn, sa, sb, anggap)
}

/// Tanpa konfirmasi "anggap sama", untuk pergeseran resmi yang harus memuat semua perubahan.
pub(super) fn bandingkan_sisi(conn: &Connection, sa: Sisi, sb: Sisi) -> Result<HasilBandingkan, String> {
    bandingkan_dengan(conn, sa, sb, None)
}

fn bandingkan_dengan(conn: &Connection, mut sa: Sisi, mut sb: Sisi, anggap: Option<&AnggapSama>) -> Result<HasilBandingkan, String> {
    let kamus = nama_tahun::dari_anggaran(conn, sb.anggaran_id).and_then(|tahun| Kamus::muat(conn, tahun)).map_err(|e| e.to_string())?;
    lengkapi_nama(&mut sa.data, &kamus);
    lengkapi_nama(&mut sb.data, &kamus);
    let dana = nama_dana(conn)?;
    lengkapi_dana(&mut sa.data, &dana);
    lengkapi_dana(&mut sb.data, &dana);
    let anggaran_sama = sa.anggaran_id == sb.anggaran_id;
    let dalam = sa.penuh && sb.penuh;

    let mut sub = bandingkan_tingkat(
        0,
        &daftar(Some(&sa.data), "sub_kegiatan"),
        &daftar(Some(&sb.data), "sub_kegiatan"),
        anggaran_sama,
        dalam,
    );
    let mut ids = HashSet::new();
    id_shs(&sub, &mut ids);
    let kode = kode_shs(conn, &ids).map_err(|e| e.to_string())?;
    let mut ringkasan = Ringkasan::default();
    let mut dianggap = Vec::new();
    for s in &mut sub {
        match anggap {
            Some(anggap) => terapkan_anggap(s, "", "", anggap, &mut dianggap),
            None => hapus_kecil(s),
        }
        lengkapi_shs(s, &kode, true);
        let n = hitung_item(s);
        ringkasan.tambah += n.tambah;
        ringkasan.hapus += n.hapus;
        ringkasan.ubah += n.ubah;
        for rek in s["anak"].as_array_mut().into_iter().flatten() {
            let mut induk = kamus.jenjang(rek["kode"].as_str().unwrap_or(""));
            induk.pop();
            rek["induk"] = json!(induk);
        }
    }
    let rekap_rekening = if dalam { rekap_rekening(&sa.data, &sb.data, &kamus) } else { Vec::new() };

    Ok(HasilBandingkan {
        label_a: sa.label,
        label_b: sb.label,
        sampai_item: dalam,
        total_pagu_a: jumlah(&sa.data, "pagu"),
        total_pagu_b: jumlah(&sb.data, "pagu"),
        total_rincian_a: jumlah(&sa.data, "total_rincian"),
        total_rincian_b: jumlah(&sb.data, "total_rincian"),
        ringkasan_item: ringkasan,
        dianggap,
        sub_kegiatan: sub,
        rekap_rekening,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn db_berisi() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2027);
             INSERT INTO anggaran (tahun_anggaran_id) VALUES (1);
             INSERT INTO master_program (kode, uraian) VALUES ('1', 'P');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian)
                VALUES (1, '1.1.1', 'S1'), (1, '1.1.2', 'S2');
             INSERT INTO rekening (kode, uraian, level) VALUES ('5.1.02.01', 'Belanja ATK', 4);
             INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu)
                VALUES (1, 1, 1000000), (1, 2, 500000);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1);
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label) VALUES (1, 'ATK');
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (1, 'Kertas');
             INSERT INTO rincian_item (rincian_keterangan_id, uraian, volume, satuan, harga, ppn)
                VALUES (1, 'Kertas A4', 10, 'rim', 50000, 0),
                       (1, 'Map', 5, 'buah', 2000, 0),
                       (1, 'Pena', 12, 'buah', 3000, 0);",
        )
        .unwrap();
        conn
    }

    fn cari<'a>(n: &'a Value, label_awal: &str) -> Option<&'a Value> {
        if n["label"].as_str().map(|l| l.starts_with(label_awal)).unwrap_or(false) {
            return Some(n);
        }
        n["anak"].as_array()?.iter().find_map(|a| cari(a, label_awal))
    }

    #[test]
    fn perbedaan_kecil_bisa_dianggap_sama() {
        let conn = db_berisi();
        let id = ruang_kerja::rekam(&conn, 1, Some("awal".into())).unwrap();
        conn.execute_batch(
            "UPDATE rincian_item SET satuan = 'pak' WHERE uraian = 'Map';
             UPDATE rincian_item SET satuan = 'pak', harga = 1 WHERE uraian = 'Pena';
             UPDATE rincian_item SET uraian = 'Kertas', spesifikasi = 'A4 Spesifikasi : -' WHERE uraian = 'Kertas A4';",
        ).unwrap();
        let banding = || bandingkan(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
        let h = banding();
        assert_eq!((h.ringkasan_item.ubah, h.dianggap.len()), (3, 0));
        let map = cari(&h.sub_kegiatan[0], "Map").unwrap();
        let kunci = map["kecil"][0]["kunci"].as_str().unwrap().to_string();
        crate::commands::anggap_sama::atur(&conn, 1, &[kunci.clone()], true).unwrap();

        let h = banding();
        assert_eq!(cari(&h.sub_kegiatan[0], "Map").unwrap()["status"], "sama");
        // Pasangan satuannya sama, tetapi harganya tetap tampil
        assert_eq!(cari(&h.sub_kegiatan[0], "Pena").unwrap()["perubahan"], json!(["harga 3.000 → 1"]));
        assert_eq!((h.ringkasan_item.ubah, h.dianggap.len()), (2, 2));

        conn.execute("UPDATE rincian_item SET satuan = 'dus' WHERE uraian = 'Map'", []).unwrap();
        assert_eq!(cari(&banding().sub_kegiatan[0], "Map").unwrap()["status"], "ubah");
        crate::commands::anggap_sama::atur(&conn, 1, &[kunci], false).unwrap();
        assert_eq!(banding().dianggap.len(), 0);
    }

    #[test]
    fn uraian_dan_spesifikasi_yang_hanya_beda_potongan_tidak_berubah() {
        let conn = db_berisi();
        conn.execute("UPDATE rincian_item SET uraian = 'PDU', spesifikasi = 'Lengkap Spesifikasi : -' WHERE uraian = 'Map'", []).unwrap();
        let id = ruang_kerja::rekam(&conn, 1, Some("awal".into())).unwrap();
        conn.execute("UPDATE rincian_item SET uraian = 'PDU Spesifikasi : Lengkap', spesifikasi = NULL WHERE uraian = 'PDU'", []).unwrap();
        let h = bandingkan(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
        assert_eq!((h.ringkasan_item, h.sub_kegiatan[0]["status"].as_str()), (Ringkasan::default(), Some("sama")));
    }

    #[test]
    fn rekam_vs_sekarang_sampai_item() {
        let conn = db_berisi();
        let id = ruang_kerja::rekam(&conn, 1, Some("awal".into())).unwrap();

        // Ubah harga, hapus satu item, tambah satu item, ubah pagu
        conn.execute_batch(
            "UPDATE rincian_item SET harga = 55000 WHERE uraian = 'Kertas A4';
             DELETE FROM rincian_item WHERE uraian = 'Pena';
             INSERT INTO rincian_item (rincian_keterangan_id, uraian, volume, satuan, harga, ppn)
                VALUES (1, 'Stapler', 2, 'buah', 25000, 0);
             UPDATE anggaran_sub_kegiatan SET pagu = 1200000 WHERE id = 1;",
        )
        .unwrap();

        let h = bandingkan(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
        assert!(h.sampai_item);
        assert_eq!(h.ringkasan_item.tambah, 1);
        assert_eq!(h.ringkasan_item.hapus, 1);
        assert_eq!(h.ringkasan_item.ubah, 1);
        assert_eq!(h.total_pagu_b - h.total_pagu_a, 200_000.0);
        // 10*55000 + 5*2000 + 2*25000 − (10*50000 + 5*2000 + 12*3000)
        assert_eq!(h.total_rincian_b - h.total_rincian_a, 610_000.0 - 546_000.0);

        let s1 = &h.sub_kegiatan[0];
        assert_eq!(s1["status"], "ubah");
        assert!(s1["perubahan"][0].as_str().unwrap().contains("pagu 1.000.000 → 1.200.000"));
        let kertas = cari(s1, "Kertas A4").unwrap();
        assert_eq!(kertas["status"], "ubah");
        assert_eq!(kertas["perubahan"][0], "harga 50.000 → 55.000");
        let pena = cari(s1, "Pena").unwrap();
        assert_eq!(pena["status"], "hapus");
        assert_eq!(pena["perubahan"], json!(["volume 12 buah → 0", "harga 3.000"]));
        let stapler = cari(s1, "Stapler").unwrap();
        assert_eq!(stapler["status"], "tambah");
        assert_eq!(stapler["perubahan"], json!(["volume 0 → 2 buah", "harga 25.000"]));
        assert_eq!(cari(s1, "Map").unwrap()["status"], "sama");
        // Sub kegiatan tanpa perubahan
        assert_eq!(h.sub_kegiatan[1]["status"], "sama");
    }

    #[test]
    fn sumber_dana_dan_jenis_kelompok_dibandingkan() {
        let conn = db_berisi();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2028);
             INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES
                (1, 'DAU', 'Dana Alokasi Umum'), (1, 'PAD', 'Pendapatan Asli Daerah'), (2, 'dau', 'DAU 2028');
             UPDATE rincian_pengelompokan SET sumber_dana_id = 1;",
        ).unwrap();
        let id = ruang_kerja::rekam(&conn, 1, None).unwrap();
        let ganti = |dana: i64, jenis: &str| {
            conn.execute("UPDATE rincian_pengelompokan SET sumber_dana_id = ?1, jenis = ?2", params![dana, jenis]).unwrap();
            bandingkan(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }).unwrap()
        };
        let h = ganti(2, "pemaketan");
        assert_eq!(h.sub_kegiatan[0]["status"], "ubah");
        let kelompok = cari(&h.sub_kegiatan[0], "# ATK").unwrap();
        assert_eq!(kelompok["perubahan"], json!([
            "jenis pengelompokan belanja → paket pekerjaan",
            "sumber dana Dana Alokasi Umum → Pendapatan Asli Daerah"
        ]));
        assert_eq!(h.ringkasan_item, Ringkasan::default());
        // Sumber dana yang sama di tahun lain hanya berbeda id dan nama
        assert_eq!(ganti(3, "pengelompokan").sub_kegiatan[0]["status"], "sama");
    }

    #[test]
    fn item_membawa_kode_shs() {
        let conn = db_berisi();
        conn.execute_batch(
            "INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, kode_kelompok, uraian, satuan, harga) VALUES
                (1, 1, 'resmi', '1.1.12.01.03.0001.00012', '1.1.12.01.03.0001', 'Kertas A4', 'rim', 50000),
                (2, 1, 'resmi', '1.1.12.01.03.0001.00013', '1.1.12.01.03.0001', 'Kertas A4 80gr', 'rim', 55000),
                (3, 1, 'resmi', '1.1.12.01.03.0002.00001', '1.1.12.01.03.0002', 'Map', 'buah', 2000);
             UPDATE rincian_item SET shs_id = 1 WHERE uraian = 'Kertas A4';",
        ).unwrap();
        let id = ruang_kerja::rekam(&conn, 1, None).unwrap();
        // Map baru terhubung, isinya tetap
        conn.execute_batch(
            "UPDATE rincian_item SET shs_id = 2, harga = 55000 WHERE uraian = 'Kertas A4';
             UPDATE rincian_item SET shs_id = 3 WHERE uraian = 'Map';",
        ).unwrap();
        let banding = || bandingkan(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
        let h = banding();
        let item = |nama: &str| cari(&h.sub_kegiatan[0], nama).unwrap();
        assert_eq!(item("Kertas A4")["shs"]["kode"], "1.1.12.01.03.0001.00013");
        assert_eq!(item("Kertas A4")["perubahan"], json!([
            "harga 50.000 → 55.000", "kode SHS 1.1.12.01.03.0001.00012 → 1.1.12.01.03.0001.00013"
        ]));
        assert_eq!(item("Map")["shs"]["kode_kelompok"], "1.1.12.01.03.0002");
        assert_eq!(item("Map")["status"], "sama");
        assert_eq!(item("Pena")["tanpa_shs"], true);

        // Gaji tidak memakai SHS
        conn.execute("UPDATE rekening SET kode = '5.1.01.01' WHERE id = 1", []).unwrap();
        let h = banding();
        assert_eq!(cari(&h.sub_kegiatan[0], "Pena").unwrap()["tanpa_shs"], false);
    }

    #[test]
    fn rekening_bernama_dan_direkap_bertingkat() {
        let conn = db_berisi();
        // Keadaan database yang rekeningnya berasal dari impor SHS versi lama
        conn.execute_batch(
            "INSERT INTO rekening (kode, uraian, level) VALUES
                ('5.1.02.01.001.00024', '5.1.02.01.001.00024', 6),
                ('5.1.02.01.001.00029', '5.1.02.01.001.00029', 6);
             UPDATE rincian_rekening SET rekening_id = 2;
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (2, 3);
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label) VALUES (2, 'IT');
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (2, 'IT');
             INSERT INTO rincian_item (rincian_keterangan_id, uraian, volume, satuan, harga, ppn)
                VALUES (2, 'Tinta', 4, 'botol', 6000, 0);",
        ).unwrap();
        let id = ruang_kerja::rekam(&conn, 1, None).unwrap();
        // Geser 6.000 antar rekening
        conn.execute_batch(
            "UPDATE rincian_item SET volume = 14 WHERE uraian = 'Pena';
             UPDATE rincian_item SET volume = 3 WHERE uraian = 'Tinta';",
        ).unwrap();
        let h = bandingkan(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();

        let rek = &h.sub_kegiatan[0]["anak"][0];
        assert_eq!(rek["label"], "5.1.02.01.001.00024 — Belanja Alat/Bahan untuk Kegiatan Kantor-Alat Tulis Kantor");
        assert_eq!(rek["induk"].as_array().unwrap().len(), 5);
        assert_eq!(rek["induk"][4]["uraian"], "Belanja Barang Pakai Habis");
        assert_eq!(rek["ringkasan"], json!({"tambah": 0, "hapus": 0, "ubah": 1}));

        let rekap = |kode: &str| h.rekap_rekening.iter().find(|r| r.kode == kode).unwrap();
        assert_eq!(h.rekap_rekening.len(), 7);
        assert_eq!((rekap("5").a, rekap("5").b), (570_000.0, 570_000.0));
        assert!(rekap("5").berubah);
        assert_eq!(rekap("5.1.02.01.001").selisih, 0.0);
        assert_eq!(rekap("5.1.02.01.001.00024").selisih, 6_000.0);
        assert_eq!(rekap("5.1.02.01.001.00029").selisih, -6_000.0);
        assert_eq!(rekap("5.1.02.01.001.00029").level, 6);
    }

    #[test]
    fn penetapan_format_lama_hanya_sub_kegiatan() {
        let conn = db_berisi();
        conn.execute(
            "INSERT INTO penetapan (anggaran_id, jenis, data_json) VALUES (1, 'DPA', ?1)",
            params![r#"{"anggaran":{"id":1},"sub_kegiatan":[
                {"master_sub_kegiatan_id":1,"kode":"1.1.1","uraian":"S1","pagu":900000,"total_rincian":546000}]}"#],
        )
        .unwrap();
        let h = bandingkan(&conn, Sumber::Penetapan { id: 1 }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
        assert!(!h.sampai_item);
        assert_eq!(h.sub_kegiatan.len(), 2);
        assert_eq!(h.sub_kegiatan[0]["status"], "ubah"); // pagu berubah
        assert_eq!(h.sub_kegiatan[0]["anak"].as_array().unwrap().len(), 0);
        assert_eq!(h.sub_kegiatan[1]["status"], "tambah");
    }

    #[test]
    fn format_angka_indonesia() {
        assert_eq!(angka(1234567.0), "1.234.567");
        assert_eq!(angka(0.0), "0");
        assert_eq!(angka(-2500.0), "-2.500");
        assert_eq!(angka(2.5), "2,5");
    }
}
