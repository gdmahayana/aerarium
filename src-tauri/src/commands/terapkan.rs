//! Terapkan uji coba ke anggaran utama per perubahan (merge tiga sisi).
//!
//! Tiga sisi yang dibandingkan: dasar (isi saat uji coba dibuat), uji coba, dan
//! anggaran utama sekarang. Dari dasar diketahui siapa yang mengubah sebuah item,
//! sehingga perubahan di anggaran utama setelah uji coba dibuat tidak tertimpa
//! kecuali memang dipilih.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;
use serde_json::{json, Value};

use super::bandingkan::{angka, isi_item, nama_jenis, perubahan_item};
use super::ruang_kerja::{self as rk, amankan, baca_isi, dari_json, ke_json, muat, pindah};
use crate::models::ruang_kerja::{
    HasilMuat, Isi, IsiItem, IsiKeterangan, IsiPengelompokan, IsiRekening, IsiSubKegiatan,
};

type Hasil<T> = Result<T, String>;

/// Urutan sisi di setiap `Tiga`
const DASAR: usize = 0;
const UJI: usize = 1;
const UTAMA: usize = 2;

#[derive(Debug, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Asal {
    /// Hanya diubah di uji coba
    Uji,
    /// Hanya diubah di anggaran utama, setelah uji coba dibuat
    Utama,
    /// Diubah di keduanya dengan hasil berbeda, atau dasarnya tidak diketahui
    Keduanya,
}

/// Satu perbedaan antara anggaran utama dan uji coba yang bisa dipilih sendiri.
#[derive(Debug, Serialize, Clone)]
pub struct Perubahan {
    pub kunci: String,
    pub label: String,
    /// Akibatnya bagi anggaran utama: tambah | hapus | ubah
    pub jenis: &'static str,
    pub asal: Asal,
    /// Aman dipilih tanpa ditanyakan
    pub disarankan: bool,
    /// Pagu untuk sub kegiatan, total untuk item
    pub nilai_utama: f64,
    pub nilai_uji: f64,
    /// Anggaran utama sekarang → uji coba
    pub perubahan: Vec<String>,
    /// Yang diubah di anggaran utama sejak uji coba dibuat
    pub di_utama: Vec<String>,
    pub realisasi: f64,
    /// Kosong untuk sub kegiatan
    pub rekening: String,
    pub kelompok: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct PerubahanSub {
    pub kode: String,
    pub uraian: String,
    pub ada_di_utama: bool,
    pub pagu_utama: f64,
    pub rincian_utama: f64,
    /// Sub kegiatan ditambah, dihapus, atau pagu dan isian lainnya berubah
    pub sub: Option<Perubahan>,
    /// Kelompok yang nama, jenis, atau sumber dananya berganti, lalu item yang berubah
    pub item: Vec<Perubahan>,
}

#[derive(Debug, Serialize, Clone)]
pub struct DaftarPerubahan {
    pub uji_coba_id: i64,
    pub nama: String,
    /// false: isi awal uji coba sudah tidak ada, jadi asal perubahan tidak bisa dibedakan
    pub dasar_diketahui: bool,
    pub total_pagu_utama: f64,
    pub total_rincian_utama: f64,
    pub sub_kegiatan: Vec<PerubahanSub>,
}

#[cfg(test)]
impl DaftarPerubahan {
    pub fn semua(&self) -> impl Iterator<Item = &Perubahan> {
        self.sub_kegiatan.iter().flat_map(|s| s.sub.iter().chain(&s.item))
    }
}

// ── Mencocokkan ketiga sisi ──────────────────────────────────────────────────

/// Item beserta tempatnya.
#[derive(Clone, Copy)]
struct Baris<'a> {
    sub: &'a IsiSubKegiatan,
    rek: &'a IsiRekening,
    pg: &'a IsiPengelompokan,
    ket: &'a IsiKeterangan,
    item: &'a IsiItem,
}

/// Pengelompokan beserta tempatnya.
#[derive(Clone, Copy)]
struct Kelompok<'a> {
    sub: &'a IsiSubKegiatan,
    rek: &'a IsiRekening,
    pg: &'a IsiPengelompokan,
}

type Tiga<T> = [Option<T>; 3];

fn semua_kelompok(isi: &Isi) -> Vec<Kelompok<'_>> {
    let mut hasil = Vec::new();
    for sub in &isi.sub_kegiatan {
        for rek in &sub.rekening {
            hasil.extend(rek.pengelompokan.iter().map(|pg| Kelompok { sub, rek, pg }));
        }
    }
    hasil
}

fn semua_baris(isi: &Isi) -> Vec<Baris<'_>> {
    let mut hasil = Vec::new();
    for sub in &isi.sub_kegiatan {
        for rek in &sub.rekening {
            for pg in &rek.pengelompokan {
                for ket in &pg.keterangan {
                    hasil.extend(ket.item.iter().map(|item| Baris { sub, rek, pg, ket, item }));
                }
            }
        }
    }
    hasil
}

fn gabung_kunci(bagian: &[&str]) -> String {
    bagian.iter().map(|t| t.trim().to_lowercase()).collect::<Vec<_>>().join("\u{1f}")
}

fn kunci_isi(b: &Baris) -> String {
    gabung_kunci(&[
        b.sub.kode.as_str(), &b.rek.kode, &b.pg.label, &b.ket.label, &b.item.uraian,
        b.item.spesifikasi.as_deref().unwrap_or(""), &b.item.satuan,
    ])
}

fn kunci_kelompok(k: &Kelompok) -> String {
    gabung_kunci(&[&k.sub.kode, &k.rek.kode, &k.pg.label])
}

/// Baris yang sama di ketiga sisi, dikenali dari id-nya. Baris yang id-nya berganti,
/// misalnya karena rinciannya diimpor ulang, dikenali dari tempat dan
/// uraiannya (`kunci`); tanpa itu menerapkannya akan menggandakan item.
fn cocokkan<T: Copy>(sisi_isi: [Vec<T>; 3], id: impl Fn(&T) -> i64, kunci: impl Fn(&T) -> String) -> Vec<Tiga<T>> {
    let mut tiga: Vec<Tiga<T>> = Vec::new();
    let mut menurut_id: HashMap<i64, usize> = HashMap::new();
    for sisi in [UTAMA, UJI, DASAR] {
        for b in sisi_isi[sisi].iter().copied() {
            let i = *menurut_id.entry(id(&b)).or_insert_with(|| {
                tiga.push([None; 3]);
                tiga.len() - 1
            });
            tiga[i][sisi] = Some(b);
        }
    }

    let belum_lengkap = |t: &Tiga<T>| t.iter().any(Option::is_none);
    let mut menurut_isi: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, t) in tiga.iter().enumerate().filter(|(_, t)| belum_lengkap(t)) {
        for k in t.iter().flatten().map(&kunci).collect::<HashSet<_>>() {
            menurut_isi.entry(k).or_default().push(i);
        }
    }
    for i in 0..tiga.len() {
        for sisi in 0..3 {
            let Some(b) = tiga[i][sisi] else { continue };
            if !belum_lengkap(&tiga[i]) {
                break;
            }
            for &j in menurut_isi.get(&kunci(&b)).into_iter().flatten().filter(|j| **j > i) {
                let terpisah = (0..3).all(|s| tiga[i][s].is_none() || tiga[j][s].is_none());
                if terpisah {
                    let lain = std::mem::take(&mut tiga[j]);
                    for (s, b) in lain.into_iter().enumerate().filter(|(_, b)| b.is_some()) {
                        tiga[i][s] = b;
                    }
                }
            }
        }
    }
    tiga.retain(|t| t.iter().any(Option::is_some));
    tiga
}

fn cocokkan_sub<'a>(isi: [&'a Isi; 3]) -> Vec<Tiga<&'a IsiSubKegiatan>> {
    let mut tiga: Vec<Tiga<&IsiSubKegiatan>> = Vec::new();
    let mut menurut_kode: HashMap<&str, usize> = HashMap::new();
    for sisi in [UTAMA, UJI, DASAR] {
        for sub in &isi[sisi].sub_kegiatan {
            let i = *menurut_kode.entry(&sub.kode).or_insert_with(|| {
                tiga.push([None; 3]);
                tiga.len() - 1
            });
            tiga[i][sisi] = Some(sub);
        }
    }
    tiga.sort_by_key(|t| t.iter().flatten().next().map(|s| s.kode.clone()));
    tiga
}

// ── Menilai perbedaan ────────────────────────────────────────────────────────

fn nilai(i: &IsiItem) -> Value {
    // Realisasi selalu menurut anggaran utama, jadi bukan perbedaan rencana
    json!(IsiItem { realisasi: 0.0, ..i.clone() })
}

fn beda_item(a: &IsiItem, b: &IsiItem) -> Vec<String> {
    let mut beda = perubahan_item(&nilai(a), &nilai(b));
    // Item yang baru terhubung ke SHS dicocokkan otomatis; itu bukan perubahan anggaran
    if matches!((a.shs_id, b.shs_id), (Some(x), Some(y)) if x != y) {
        beda.push("SHS diganti".into());
    }
    beda
}

fn beda_sub(a: &IsiSubKegiatan, b: &IsiSubKegiatan, sumber_dana: &HashMap<i64, String>) -> Vec<String> {
    let mut beda = Vec::new();
    if (a.pagu - b.pagu).abs() > 0.005 {
        beda.push(format!("pagu {} → {}", angka(a.pagu), angka(b.pagu)));
    }
    let dana = |id: Option<i64>| id.map(|i| sumber_dana.get(&i).cloned().unwrap_or_else(|| "(sudah dihapus)".into()));
    let teks = |t: &Option<String>| t.as_deref().map(str::trim).unwrap_or("").to_string();
    for (nama, x, y) in [
        ("sumber dana", dana(a.sumber_dana_id).unwrap_or_default(), dana(b.sumber_dana_id).unwrap_or_default()),
        ("lokasi", teks(&a.lokasi), teks(&b.lokasi)),
        ("waktu pelaksanaan", teks(&a.waktu_pelaksanaan), teks(&b.waktu_pelaksanaan)),
        ("keluaran", teks(&a.keluaran), teks(&b.keluaran)),
        ("target keluaran", teks(&a.target_keluaran), teks(&b.target_keluaran)),
    ] {
        if x != y {
            beda.push(format!("{nama} \"{x}\" → \"{y}\""));
        }
    }
    if a.bebas_shs != b.bebas_shs {
        beda.push(if b.bebas_shs { "tidak lagi wajib SHS" } else { "menjadi wajib SHS" }.into());
    }
    beda
}

fn beda_kelompok(a: &IsiPengelompokan, b: &IsiPengelompokan, sumber_dana: &HashMap<i64, String>) -> Vec<String> {
    let mut beda = Vec::new();
    if a.label.trim() != b.label.trim() {
        beda.push(format!("nama \"{}\" → \"{}\"", a.label, b.label));
    }
    if a.jenis != b.jenis {
        beda.push(format!("jenis {} → {}", nama_jenis(&a.jenis), nama_jenis(&b.jenis)));
    }
    if a.sumber_dana_id != b.sumber_dana_id {
        let nama = |id: Option<i64>| match id {
            Some(i) => sumber_dana.get(&i).map_or("(sudah dihapus)", String::as_str),
            None => "(belum diisi)",
        };
        beda.push(format!("sumber dana {} → {}", nama(a.sumber_dana_id), nama(b.sumber_dana_id)));
    }
    beda
}

/// Item yang dipindah ke kelompok atau keterangan lain, bukan yang kelompoknya berganti nama:
/// itu perubahan kelompoknya. `sekelompok`: id kelompok yang dikenali sama walaupun berganti id,
/// misalnya karena diimpor ulang.
fn beda_letak(a: &Baris, b: &Baris, sekelompok: &HashSet<(i64, i64)>) -> Option<String> {
    let kelompok = a.pg.id != b.pg.id
        && !sekelompok.contains(&(a.pg.id, b.pg.id))
        && (a.pg.label.trim() != b.pg.label.trim() || a.pg.sumber_dana_id != b.pg.sumber_dana_id);
    let keterangan = a.ket.id != b.ket.id && a.ket.label.trim() != b.ket.label.trim();
    let letak = |b: &Baris| format!("{} / {}", b.pg.label.trim(), b.ket.label.trim());
    (kelompok || keterangan).then(|| match letak(a) == letak(b) {
        true => "pindah ke kelompok bersumber dana lain".into(),
        false => format!("pindah dari \"{}\" ke \"{}\"", letak(a), letak(b)),
    })
}

fn beda_baris(a: &Baris, b: &Baris, sekelompok: &HashSet<(i64, i64)>) -> Vec<String> {
    let mut beda = beda_item(a.item, b.item);
    beda.extend(beda_letak(a, b, sekelompok));
    beda
}

/// None kalau uji coba dan anggaran utama sudah sama.
fn asal<T: Copy>(t: &Tiga<T>, dasar_diketahui: bool, sama: impl Fn(T, T) -> bool) -> Option<Asal> {
    let sama = |a: Option<T>, b: Option<T>| match (a, b) {
        (Some(a), Some(b)) => sama(a, b),
        (None, None) => true,
        _ => false,
    };
    if sama(t[UJI], t[UTAMA]) {
        None
    } else if !dasar_diketahui {
        Some(Asal::Keduanya)
    } else if sama(t[DASAR], t[UTAMA]) {
        Some(Asal::Uji)
    } else if sama(t[DASAR], t[UJI]) {
        Some(Asal::Utama)
    } else {
        Some(Asal::Keduanya)
    }
}

fn jenis<T>(t: &Tiga<T>) -> &'static str {
    match (&t[UTAMA], &t[UJI]) {
        (None, _) => "tambah",
        (_, None) => "hapus",
        _ => "ubah",
    }
}

/// Yang terjadi di anggaran utama sejak uji coba dibuat, untuk ditampilkan.
fn di_utama<T: Copy>(t: &Tiga<T>, asal: Asal, dasar_diketahui: bool, beda: impl Fn(T, T) -> Vec<String>) -> Vec<String> {
    if asal == Asal::Uji || !dasar_diketahui {
        return Vec::new();
    }
    match (t[DASAR], t[UTAMA]) {
        (Some(d), Some(m)) => beda(d, m),
        (Some(_), None) => vec!["dihapus".into()],
        (None, _) => vec!["ditambahkan".into()],
    }
}

/// Satu baris yang dibandingkan: tiga sisinya, dan perbedaannya kalau ada.
struct Banding<'a, T> {
    tiga: Tiga<T>,
    kode_sub: &'a str,
    perubahan: Option<Perubahan>,
}

struct Perbandingan<'a> {
    sub: Vec<Banding<'a, &'a IsiSubKegiatan>>,
    kelompok: Vec<Banding<'a, Kelompok<'a>>>,
    item: Vec<Banding<'a, Baris<'a>>>,
    sekelompok: HashSet<(i64, i64)>,
}

impl Perbandingan<'_> {
    fn semua_perubahan(&self) -> impl Iterator<Item = &Perubahan> {
        (self.sub.iter().filter_map(|s| s.perubahan.as_ref()))
            .chain(self.kelompok.iter().filter_map(|k| k.perubahan.as_ref()))
            .chain(self.item.iter().filter_map(|i| i.perubahan.as_ref()))
    }
}

fn banding_sub<'a>(t: Tiga<&'a IsiSubKegiatan>, diketahui: bool, dana: &HashMap<i64, String>) -> Banding<'a, &'a IsiSubKegiatan> {
    let wakil = t[UTAMA].or(t[UJI]).or(t[DASAR]).expect("salah satu sisi ada");
    let beda = |a, b| beda_sub(a, b, dana);
    let perubahan = asal(&t, diketahui, |a, b| beda(a, b).is_empty()).map(|asal| Perubahan {
        kunci: format!("sub:{}", wakil.kode),
        label: wakil.uraian.clone(),
        jenis: jenis(&t),
        asal,
        disarankan: asal == Asal::Uji,
        nilai_utama: t[UTAMA].map_or(0.0, |s| s.pagu),
        nilai_uji: t[UJI].map_or(0.0, |s| s.pagu),
        perubahan: match (t[UTAMA], t[UJI]) {
            (Some(m), Some(u)) => beda(m, u),
            _ => vec![format!("pagu {}", angka(wakil.pagu))],
        },
        di_utama: di_utama(&t, asal, diketahui, beda),
        realisasi: 0.0,
        rekening: String::new(),
        kelompok: String::new(),
    });
    Banding { tiga: t, kode_sub: &wakil.kode, perubahan }
}

fn banding_item<'a>(t: Tiga<Baris<'a>>, diketahui: bool, sekelompok: &HashSet<(i64, i64)>) -> Banding<'a, Baris<'a>> {
    let wakil = t[UTAMA].or(t[UJI]).or(t[DASAR]).expect("salah satu sisi ada");
    let beda = |a: Baris, b: Baris| beda_baris(&a, &b, sekelompok);
    let perubahan = asal(&t, diketahui, |a, b| beda(a, b).is_empty()).map(|asal| {
        let realisasi = t[UTAMA].map_or(0.0, |b| b.item.realisasi);
        let jenis = jenis(&t);
        let spesifikasi = wakil.item.spesifikasi.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "-");
        Perubahan {
            kunci: format!("item:{}", wakil.item.id),
            label: match spesifikasi {
                Some(s) => format!("{} ({s})", wakil.item.uraian),
                None => wakil.item.uraian.clone(),
            },
            jenis,
            asal,
            // Menghapus item yang sudah terealisasi harus diputuskan sendiri
            disarankan: asal == Asal::Uji && !(jenis == "hapus" && realisasi > 0.0),
            nilai_utama: t[UTAMA].map_or(0.0, |b| b.item.total()),
            nilai_uji: t[UJI].map_or(0.0, |b| b.item.total()),
            perubahan: match (t[UTAMA], t[UJI]) {
                (Some(m), Some(u)) => beda(m, u),
                _ => isi_item(&nilai(wakil.item), t[UTAMA].is_none()),
            },
            di_utama: di_utama(&t, asal, diketahui, beda),
            realisasi,
            rekening: wakil.rek.kode.clone(),
            kelompok: if wakil.pg.label.trim() == wakil.ket.label.trim() {
                wakil.pg.label.clone()
            } else {
                format!("{} / {}", wakil.pg.label, wakil.ket.label)
            },
        }
    });
    Banding { tiga: t, kode_sub: &wakil.sub.kode, perubahan }
}

/// Hanya untuk kelompok yang ada di uji coba dan anggaran utama. Kelompok yang baru atau
/// dihapus mengikuti itemnya.
fn banding_kelompok<'a>(t: Tiga<Kelompok<'a>>, diketahui: bool, dana: &HashMap<i64, String>) -> Option<Banding<'a, Kelompok<'a>>> {
    let (utama, uji) = (t[UTAMA]?, t[UJI]?);
    let beda = |a: Kelompok, b: Kelompok| beda_kelompok(a.pg, b.pg, dana);
    let perubahan = asal(&t, diketahui, |a, b| beda(a, b).is_empty()).map(|asal| {
        let total = utama.pg.keterangan.iter().flat_map(|k| &k.item).map(IsiItem::total).sum();
        Perubahan {
            kunci: format!("kelompok:{}", utama.pg.id),
            label: utama.pg.label.clone(),
            jenis: "ubah",
            asal,
            disarankan: asal == Asal::Uji,
            // Jumlahnya berubah lewat item, bukan lewat kelompoknya
            nilai_utama: total,
            nilai_uji: total,
            perubahan: beda(utama, uji),
            di_utama: di_utama(&t, asal, diketahui, beda),
            realisasi: 0.0,
            rekening: utama.rek.kode.clone(),
            kelompok: "pengelompokan".into(),
        }
    });
    Some(Banding { tiga: t, kode_sub: &utama.sub.kode, perubahan })
}

fn bandingkan<'a>(isi: [&'a Isi; 3], diketahui: bool, dana: &HashMap<i64, String>) -> Perbandingan<'a> {
    let mut sub: Vec<_> = cocokkan_sub(isi).into_iter().map(|t| banding_sub(t, diketahui, dana)).collect();
    let tiga_kelompok = cocokkan(isi.map(semua_kelompok), |k| k.pg.id, kunci_kelompok);
    let sekelompok: HashSet<(i64, i64)> = tiga_kelompok
        .iter()
        .flat_map(|t| t.iter().flatten().flat_map(|a| t.iter().flatten().map(|b| (a.pg.id, b.pg.id))))
        .collect();
    let kelompok = tiga_kelompok
        .into_iter()
        .filter_map(|t| banding_kelompok(t, diketahui, dana))
        .collect();
    let mut item: Vec<_> = cocokkan(isi.map(semua_baris), |b| b.item.id, kunci_isi).into_iter().map(|t| banding_item(t, diketahui, &sekelompok)).collect();

    // Saran di satu sub kegiatan harus masuk akal bersama-sama: sub kegiatan yang
    // dihapus tidak menyisakan item, dan item tidak masuk tanpa sub kegiatannya.
    for s in &mut sub {
        let (di_utama, di_uji) = (s.tiga[UTAMA].is_some(), s.tiga[UJI].is_some());
        let Some(p) = s.perubahan.as_mut().filter(|_| di_utama != di_uji) else { continue };
        let mut miliknya: Vec<_> = item.iter_mut().filter(|i| i.kode_sub == s.kode_sub).collect();
        if di_utama {
            p.disarankan &= miliknya
                .iter()
                .filter(|i| i.tiga[UTAMA].is_some())
                .all(|i| i.perubahan.as_ref().is_some_and(|p| p.disarankan));
        }
        if !p.disarankan {
            miliknya.iter_mut().filter_map(|i| i.perubahan.as_mut()).for_each(|p| p.disarankan = false);
        }
    }
    Perbandingan { sub, kelompok, item, sekelompok }
}

// ── Menulis perubahan ke satu sisi ───────────────────────────────────────────

/// Anak yang cocok, atau salinan `asal` tanpa isinya kalau belum ada.
fn cari_atau_tambah<'t, T>(daftar: &'t mut Vec<T>, cocok: &[&dyn Fn(&T) -> bool], baru: impl FnOnce() -> T) -> &'t mut T {
    let i = cocok.iter().find_map(|c| daftar.iter().position(|x| c(x))).unwrap_or_else(|| {
        daftar.push(baru());
        daftar.len() - 1
    });
    &mut daftar[i]
}

fn sub_tujuan<'t>(isi: &'t mut Isi, asal: &IsiSubKegiatan) -> &'t mut IsiSubKegiatan {
    cari_atau_tambah(&mut isi.sub_kegiatan, &[&|s| s.kode == asal.kode], || IsiSubKegiatan { rekening: Vec::new(), ..asal.clone() })
}

fn tambah_item(isi: &mut Isi, b: &Baris) {
    let sub = sub_tujuan(isi, b.sub);
    let rek = cari_atau_tambah(&mut sub.rekening, &[&|r| r.kode == b.rek.kode], || {
        IsiRekening { pengelompokan: Vec::new(), ..b.rek.clone() }
    });
    let pg = cari_atau_tambah(
        &mut rek.pengelompokan,
        &[&|p| p.id == b.pg.id, &|p| p.label == b.pg.label && p.jenis == b.pg.jenis && p.sumber_dana_id == b.pg.sumber_dana_id],
        || IsiPengelompokan { keterangan: Vec::new(), ..b.pg.clone() },
    );
    let ket = cari_atau_tambah(&mut pg.keterangan, &[&|k| k.id == b.ket.id, &|k| k.label == b.ket.label], || {
        IsiKeterangan { item: Vec::new(), ..b.ket.clone() }
    });
    ket.item.push(b.item.clone());
}

/// Samakan `isi`, yaitu `sisi` dari perbandingan, dengan uji coba untuk baris yang dipilih.
fn samakan(isi: &mut Isi, sisi: usize, uji: &Isi, p: &Perbandingan, pilih: impl Fn(&Option<Perubahan>) -> bool) {
    for s in p.sub.iter().filter(|s| pilih(&s.perubahan)) {
        if let Some(uji) = s.tiga[UJI] {
            let sub = sub_tujuan(isi, uji);
            *sub = IsiSubKegiatan {
                id: sub.id,
                master_sub_kegiatan_id: sub.master_sub_kegiatan_id,
                created_at: sub.created_at.take(),
                rekening: std::mem::take(&mut sub.rekening),
                ..uji.clone()
            };
        }
    }

    let ganti_kelompok: HashMap<i64, &IsiPengelompokan> = (p.kelompok.iter())
        .filter(|k| pilih(&k.perubahan))
        .filter_map(|k| Some((k.tiga[sisi]?.pg.id, k.tiga[UJI]?.pg)))
        .collect();
    for pg in isi.sub_kegiatan.iter_mut().flat_map(|s| &mut s.rekening).flat_map(|r| &mut r.pengelompokan) {
        if let Some(uji) = ganti_kelompok.get(&pg.id) {
            pg.label.clone_from(&uji.label);
            pg.jenis.clone_from(&uji.jenis);
            pg.sumber_dana_id = uji.sumber_dana_id;
        }
    }

    let mut ganti: HashMap<i64, Option<&IsiItem>> = HashMap::new();
    let mut pindah: Vec<(Baris, IsiItem)> = Vec::new();
    for i in p.item.iter().filter(|i| pilih(&i.perubahan)) {
        match (i.tiga[sisi], i.tiga[UJI]) {
            (Some(lama), Some(uji)) if beda_letak(&lama, &uji, &p.sekelompok).is_some() => {
                ganti.insert(lama.item.id, None);
                pindah.push((uji, IsiItem {
                    id: lama.item.id,
                    realisasi: lama.item.realisasi,
                    created_at: lama.item.created_at.clone(),
                    ..uji.item.clone()
                }));
            }
            (Some(lama), uji) => {
                ganti.insert(lama.item.id, uji.map(|b| b.item));
            }
            (None, Some(uji)) => tambah_item(isi, &uji),
            (None, None) => {}
        }
    }
    // Kelompok yang menjadi kosong ikut dibuang, kecuali masih ada di uji coba
    let (mut rek_uji, mut pg_uji, mut ket_uji) = (HashSet::new(), HashSet::new(), HashSet::new());
    for rek in uji.sub_kegiatan.iter().flat_map(|s| &s.rekening) {
        rek_uji.insert(rek.id);
        for pg in &rek.pengelompokan {
            pg_uji.insert(pg.id);
            ket_uji.extend(pg.keterangan.iter().map(|k| k.id));
        }
    }
    for sub in &mut isi.sub_kegiatan {
        sub.rekening.retain_mut(|rek| {
            let semula = rek.pengelompokan.len();
            rek.pengelompokan.retain_mut(|pg| {
                let semula = pg.keterangan.len();
                pg.keterangan.retain_mut(|ket| {
                    let semula = ket.item.len();
                    ket.item.retain_mut(|item| match ganti.get(&item.id) {
                        None => true,
                        Some(None) => false,
                        Some(Some(uji)) => {
                            *item = IsiItem {
                                id: item.id,
                                realisasi: item.realisasi,
                                urutan: item.urutan,
                                created_at: item.created_at.take(),
                                ..(*uji).clone()
                            };
                            true
                        }
                    });
                    !ket.item.is_empty() || semula == 0 || ket_uji.contains(&ket.id)
                });
                !pg.keterangan.is_empty() || semula == 0 || pg_uji.contains(&pg.id)
            });
            !rek.pengelompokan.is_empty() || semula == 0 || rek_uji.contains(&rek.id)
        });
    }

    // Sesudah tempat lamanya dibersihkan, karena id itemnya tetap
    for (tujuan, item) in &pindah {
        tambah_item(isi, &Baris { item, ..*tujuan });
    }

    let dihapus: HashSet<&str> =
        p.sub.iter().filter(|s| s.tiga[UJI].is_none() && pilih(&s.perubahan)).map(|s| s.kode_sub).collect();
    isi.sub_kegiatan.retain(|s| !dihapus.contains(s.kode.as_str()));
    for sub in &mut isi.sub_kegiatan {
        sub.total_rincian = sub.semua_item().map(IsiItem::total).sum();
    }
}

// ── Perintah ─────────────────────────────────────────────────────────────────

/// Kode yang berlaku sekarang. Isi yang tersimpan memuat kode saat disimpan, yang bisa
/// berbeda kalau master datanya diperbaiki sesudahnya.
fn kode_master(conn: &Connection, tabel: &str) -> Hasil<HashMap<i64, String>> {
    conn.prepare(&format!("SELECT id, kode FROM {tabel}"))
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(|e| e.to_string())
}

struct Bahan {
    anggaran_id: i64,
    nama: String,
    dasar: Option<Isi>,
    uji: Isi,
    utama: Isi,
    sumber_dana: HashMap<i64, String>,
}

/// Bahan dibaca dulu baru ditulis. Transaksi biasa yang naik dari baca ke tulis
/// langsung gagal "database is locked" bila koneksi lain sempat menulis, jadi
/// kuncinya diambil sejak awal supaya ikut menunggu busy_timeout.
fn mulai_menulis(conn: &Connection) -> Hasil<Transaction<'_>> {
    Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(|e| e.to_string())
}

impl Bahan {
    /// Pindah ke anggaran utama, lalu baca ketiga sisinya.
    fn siapkan(tx: &Connection, id: i64) -> Hasil<Bahan> {
        let anggaran_id: i64 = tx
            .query_row("SELECT anggaran_id FROM uji_coba WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or("Uji coba tidak ditemukan")?;
        pindah(tx, anggaran_id, None)?;
        let (nama, uji, dasar): (String, String, Option<String>) = tx
            .query_row("SELECT nama, data_json, dasar_json FROM uji_coba WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(|e| e.to_string())?;
        let sumber_dana = tx
            .prepare("SELECT id, nama FROM sumber_dana")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .map_err(|e| e.to_string())?;
        let master = kode_master(tx, "master_sub_kegiatan")?;
        let rekening = kode_master(tx, "rekening")?;
        let baca = |json: &str| -> Hasil<Isi> {
            let mut isi = dari_json(json)?;
            for sub in &mut isi.sub_kegiatan {
                if let Some(k) = master.get(&sub.master_sub_kegiatan_id) {
                    sub.kode.clone_from(k);
                }
                for rek in &mut sub.rekening {
                    if let Some(k) = rekening.get(&rek.rekening_id) {
                        rek.kode.clone_from(k);
                    }
                }
            }
            Ok(isi)
        };
        Ok(Bahan {
            anggaran_id,
            nama,
            dasar: dasar.as_deref().map(baca).transpose()?,
            uji: baca(&uji)?,
            utama: baca_isi(tx, anggaran_id)?,
            sumber_dana,
        })
    }

    fn bandingkan<'a>(&'a self, kosong: &'a Isi) -> Perbandingan<'a> {
        let sisi = [self.dasar.as_ref().unwrap_or(kosong), &self.uji, &self.utama];
        bandingkan(sisi, self.dasar.is_some(), &self.sumber_dana)
    }
}

/// Semua perbedaan antara uji coba dan anggaran utama. Tidak mengubah apa pun.
pub fn get_perubahan(conn: &Connection, id: i64) -> Hasil<DaftarPerubahan> {
    // Dibaca lewat jalur yang sama dengan `terapkan` supaya hasilnya pasti sama,
    // lalu transaksinya dibatalkan.
    let bahan = Bahan::siapkan(&*mulai_menulis(conn)?, id)?;
    let kosong = Isi::default();
    let p = bahan.bandingkan(&kosong);
    let mut item: HashMap<&str, Vec<Perubahan>> = HashMap::new();
    for k in p.kelompok {
        item.entry(k.kode_sub).or_default().extend(k.perubahan);
    }
    for i in p.item {
        item.entry(i.kode_sub).or_default().extend(i.perubahan);
    }
    let sub_kegiatan = p
        .sub
        .into_iter()
        .filter_map(|s| {
            let mut item = item.remove(s.kode_sub).unwrap_or_default();
            item.sort_by(|a, b| a.rekening.cmp(&b.rekening));
            let wakil = s.tiga[UTAMA].or(s.tiga[UJI])?;
            (s.perubahan.is_some() || !item.is_empty()).then(|| PerubahanSub {
                kode: wakil.kode.clone(),
                uraian: wakil.uraian.clone(),
                ada_di_utama: s.tiga[UTAMA].is_some(),
                pagu_utama: s.tiga[UTAMA].map_or(0.0, |s| s.pagu),
                rincian_utama: s.tiga[UTAMA].map_or(0.0, |s| s.total_rincian),
                sub: s.perubahan,
                item,
            })
        })
        .collect();
    let utama = bahan.utama.ringkasan();
    Ok(DaftarPerubahan {
        uji_coba_id: id,
        nama: bahan.nama.clone(),
        dasar_diketahui: bahan.dasar.is_some(),
        total_pagu_utama: utama.total_pagu,
        total_rincian_utama: utama.total_rincian,
        sub_kegiatan,
    })
}

/// Bawa perubahan yang dipilih ke anggaran utama. Sisanya, dan perubahan yang dibuat
/// di anggaran utama, tetap. Isi uji coba tidak berubah, dan isi anggaran utama
/// sebelumnya tersimpan sebagai rekam.
pub fn terapkan(conn: &Connection, id: i64, pilihan: &[String]) -> Hasil<HasilMuat> {
    let tx = mulai_menulis(conn)?;
    let bahan = Bahan::siapkan(&tx, id)?;
    let kosong = Isi::default();
    let p = bahan.bandingkan(&kosong);

    let pilihan: HashSet<&str> = pilihan.iter().map(String::as_str).collect();
    let dipilih = |x: &Option<Perubahan>| x.as_ref().is_some_and(|x| pilihan.contains(x.kunci.as_str()));
    let ada: HashSet<&str> = p.semua_perubahan().map(|x| x.kunci.as_str()).collect();
    if pilihan.is_empty() {
        return Err("Belum ada perubahan yang dipilih".into());
    }
    if !pilihan.is_subset(&ada) {
        return Err("Isi anggaran sudah berubah sejak daftar ini dibuka. Buka ulang halaman ini.".into());
    }
    for s in p.sub.iter().filter(|s| s.tiga[UTAMA].is_some() != s.tiga[UJI].is_some()) {
        let sub_dipilih = dipilih(&s.perubahan);
        let miliknya = || p.item.iter().filter(|i| i.kode_sub == s.kode_sub);
        if s.tiga[UTAMA].is_none() && !sub_dipilih && miliknya().any(|i| dipilih(&i.perubahan)) {
            return Err(format!("Sub kegiatan {} belum ada di anggaran utama, jadi harus ikut dipilih", s.kode_sub));
        }
        if s.tiga[UJI].is_none() && sub_dipilih && miliknya().any(|i| i.tiga[UTAMA].is_some() && !dipilih(&i.perubahan)) {
            return Err(format!("Sub kegiatan {} tidak bisa dihapus selama masih ada item yang dipertahankan", s.kode_sub));
        }
    }

    let nama = &bahan.nama;
    amankan(&tx, bahan.anggaran_id, &format!("Sebelum menerapkan uji coba \"{nama}\""))?;
    let mut hasil = bahan.utama.clone();
    samakan(&mut hasil, UTAMA, &bahan.uji, &p, &dipilih);
    let hasil = muat(&tx, bahan.anggaran_id, hasil, &bahan.utama)?;
    // Yang hanya berubah di anggaran utama bukan perubahan uji coba, kecuali ikut dipilih
    let total = p
        .semua_perubahan()
        .filter(|x| x.asal != Asal::Utama || pilihan.contains(x.kunci.as_str()))
        .count();
    let pesan = if pilihan.len() == total {
        format!("Menerapkan uji coba \"{nama}\"")
    } else {
        format!("Menerapkan {} dari {total} perubahan uji coba \"{nama}\"", pilihan.len())
    };
    amankan(&tx, bahan.anggaran_id, &pesan)?;

    // Yang sudah sama di kedua sisi menjadi dasar baru, supaya perubahan anggaran utama
    // sesudah ini tidak dikira perubahan uji coba saat diterapkan lagi.
    if let Some(mut dasar) = bahan.dasar.clone() {
        samakan(&mut dasar, DASAR, &bahan.uji, &p, |x| x.is_none() || dipilih(x));
        tx.execute("UPDATE uji_coba SET dasar_json = ?2 WHERE id = ?1", params![id, ke_json(&dasar)?])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(hasil)
}

/// Isi awal untuk uji coba baru yang dibuat dari sebuah rekam: isi anggaran utama
/// tempat cabangnya bermula, juga kalau dibuat dari dalam uji coba lain.
pub fn dasar_dari_rekam(conn: &Connection, rekam_id: i64) -> Hasil<Option<String>> {
    let (rekam, isi) = rk::rekam_by_id(conn, rekam_id)?;
    match rekam.uji_coba_id {
        None => ke_json(&isi).map(Some),
        Some(induk) => conn
            .query_row("SELECT dasar_json FROM uji_coba WHERE id = ?1", [induk], |r| r.get(0))
            .map_err(|e| e.to_string()),
    }
}
