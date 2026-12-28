//! Usulan item SHS baru: pilih item yang harganya belum ada di SHS resmi, lengkapi kode
//! kelompok asetnya dan kertas kerja dasar harganya, lalu ekspor ke format Excel usulan
//! (`berkas_usulan`). Usulan yang sudah diajukan masuk ke SHS rencana.
//!
//! Kode kelompok tidak ditebak dari pola angkanya. Yang diisi otomatis hanya pasangan
//! kelompok dan rekening yang tertulis di daftar kodefikasi (`data/kelompok-aset.csv`);
//! pasangan dari SHS resmi dan usulan sebelumnya hanya menjadi saran.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::nomenklatur::kunci_kode;
use super::tautan_shs::{cocokkan_tahun, harga_sama, kelompok_sama, kunci, Kunci, ITEM_SAMPAI_SUB, REKENING_GAJI};

type Hasil<T> = rusqlite::Result<T>;

const DAFTAR: &str = include_str!("../data/kelompok-aset.csv");

/// Urutan jenis standar harga di kolom Kelompok: 1 SSH, 2 HSPK, 3 ASB, 4 SBU.
pub(super) const JENIS: [&str; 4] = ["SSH", "HSPK", "ASB", "SBU"];

// ── Daftar kelompok aset ─────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct KelompokAset {
    pub kode: String,
    pub uraian: String,
    /// SSH, HSPK, ASB, atau SBU; kosong bila tidak tertulis di daftar
    pub jenis: String,
    /// Rekening pasangannya tanpa nol di depan, karena daftar ini memakai format lama
    /// (5.1.02.02.02.0001) sedangkan SIPD memakai 5.1.02.02.002.00001
    pub kunci_rekening: String,
}

/// Kelompok yang bisa dipakai di usulan, yaitu yang kodenya lengkap 6 tingkat.
pub fn daftar_kelompok() -> &'static [KelompokAset] {
    static ISI: OnceLock<Vec<KelompokAset>> = OnceLock::new();
    ISI.get_or_init(|| {
        csv::Reader::from_reader(DAFTAR.as_bytes())
            .records()
            .filter_map(Result::ok)
            .filter(|r| r[0].split('.').count() == 6)
            .map(|r| KelompokAset {
                kode: r[0].to_string(),
                uraian: r[1].to_string(),
                jenis: r[2].to_string(),
                kunci_rekening: if r[3].is_empty() { String::new() } else { kunci_kode(&r[3]) },
            })
            .collect()
    })
}

/// Nama kode barang di semua tingkat (mis. 1.1.12 Persediaan) menurut daftar kodefikasi.
/// SHS hanya memuat nama tingkat keenam.
pub(super) fn nama_kode_barang() -> impl Iterator<Item = (String, String)> {
    csv::Reader::from_reader(DAFTAR.as_bytes())
        .into_records()
        .filter_map(Result::ok)
        .map(|r| (kunci_kode(&r[0]), r[1].to_string()))
}

/// Kelompok yang pernah dipasangkan dengan sebuah rekening.
#[derive(Debug, Serialize, PartialEq)]
pub struct Saran {
    pub kunci_rekening: String,
    pub kode: String,
    pub jenis: String,
    /// "shs" (SHS resmi tahun ini) atau "usulan" (usulan di Aerarium)
    pub sumber: &'static str,
    pub jumlah: i64,
}

pub fn saran(conn: &Connection, tahun_id: i64) -> Hasil<Vec<Saran>> {
    let mut hasil = Vec::new();
    for (sumber, sql) in [
        ("usulan", "SELECT rekening, kode, kelompok, COUNT(*) FROM usulan_shs_item
                    WHERE rekening <> '' AND kode <> '' AND ?1 > 0 GROUP BY 1, 2, 3 ORDER BY 4 DESC, 2"),
        ("shs", "SELECT sr.kode_rekening, s.kode_kelompok, s.jenis, COUNT(DISTINCT s.id) FROM shs s
                 JOIN shs_rekening sr ON sr.shs_id = s.id
                 WHERE s.tahun_anggaran_id = ?1 AND s.sumber = 'resmi' AND COALESCE(s.kode_kelompok, '') <> ''
                 GROUP BY 1, 2, 3 ORDER BY 4 DESC, 2"),
    ] {
        let mut stmt = conn.prepare(sql)?;
        let baris = stmt.query_map([tahun_id], |r| {
            Ok(Saran {
                kunci_rekening: kunci_kode(&r.get::<_, String>(0)?),
                kode: r.get(1)?,
                jenis: r.get(2)?,
                sumber,
                jumlah: r.get(3)?,
            })
        })?;
        hasil.extend(baris.collect::<Hasil<Vec<_>>>()?);
    }
    Ok(hasil)
}

// ── Usulan ───────────────────────────────────────────────────────────────────

/// Harga di satu penyedia.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Survei {
    pub harga: Option<f64>,
    /// Nama penyedia atau tautan katalog
    pub sumber: String,
}

/// Satu pengali dalam perhitungan tarif, mis. "Iuran" 4% atau "Jumlah orang" 25.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Faktor {
    pub uraian: String,
    pub nilai: Option<f64>,
    pub persen: bool,
}

/// Dasar harga satu item, dipilih per item:
/// - "survei": survei harga ke 3 penyedia (Perbup Karangasem 18/2025 Pasal 4 ayat 1)
/// - "tarif": tarifnya sudah ditetapkan peraturan
/// - "gelondongan": harga utuh yang sulit dirinci (Lampiran I dan IV huruf B perbup yang sama)
///
/// Perbup tidak menyebut tarif dan gelondongan bebas survei; itu tafsiran, jadi hanya saran.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KertasKerja {
    /// Kosong berarti belum ditentukan
    pub dasar: String,
    pub tkdn: String,
    pub survei: Vec<Survei>,
    /// Peraturan yang menetapkan tarif, atau alasan harganya gelondongan
    pub ketentuan: String,
    /// Asal angka gelondongan: "hitungan", "realisasi", atau "penjelasan"
    pub cara: String,
    pub faktor: Vec<Faktor>,
    pub realisasi: Option<f64>,
    pub realisasi_tahun: String,
    /// Perkiraan kenaikan dari realisasi, dalam persen
    pub kenaikan: Option<f64>,
    pub penjelasan: String,
}

pub const JUMLAH_SURVEI: usize = 3;

impl KertasKerja {
    pub fn rata_rata(&self) -> Option<f64> {
        let harga: Vec<f64> = self.survei.iter().filter_map(|s| s.harga).filter(|h| *h > 0.0).collect();
        (!harga.is_empty()).then(|| harga.iter().sum::<f64>() / harga.len() as f64)
    }

    /// Pengali yang dipakai cara ini, dan hasil kalinya. Kosong bila angkanya tidak dihitung.
    pub fn hitungan(&self) -> Vec<Faktor> {
        let faktor = |uraian: String, nilai, persen| Faktor { uraian, nilai, persen };
        match (self.dasar.as_str(), self.cara.as_str()) {
            ("tarif", _) | ("gelondongan", "" | "hitungan") => {
                self.faktor.iter().filter(|f| f.nilai.is_some()).cloned().collect()
            }
            ("gelondongan", "realisasi") if self.realisasi.is_some() => {
                let kenaikan = self.kenaikan.unwrap_or(0.0);
                vec![
                    faktor(format!("Realisasi {}", self.realisasi_tahun.trim()), self.realisasi, false),
                    faktor(format!("Dengan perkiraan kenaikan {}%", kenaikan.to_string().replace('.', ",")), Some(100.0 + kenaikan), true),
                ]
            }
            _ => Vec::new(),
        }
    }
}

/// Satu harga di SHS resmi, dengan kode kelompok asetnya (kosong bila tidak tercatat).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HargaResmi {
    pub id: i64,
    pub kode: String,
    pub harga: f64,
    pub kelompok: String,
    /// Belum ada saat usulannya diajukan
    pub baru: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Baris {
    /// Penanda tetap, dibuat oleh yang menambahkan barisnya
    pub unik: String,
    pub kode: String,
    pub uraian: String,
    pub spesifikasi: String,
    pub satuan: String,
    pub harga: Option<f64>,
    pub rekening: String,
    pub rekening2: String,
    /// SSH, HSPK, ASB, SBU, atau kosong
    pub kelompok: String,
    pub kertas_kerja: KertasKerja,
    /// Item dengan isi, harga, dan kelompok aset ini sudah ada di SHS resmi
    #[serde(default)]
    pub sudah_resmi: bool,
    /// Harga di SHS resmi untuk uraian, spesifikasi, dan satuan yang sama
    #[serde(default)]
    pub harga_resmi: Vec<HargaResmi>,
    /// SHS resmi yang dipasangkan sendiri dengan item ini
    #[serde(default)]
    pub pasangan: Option<Pasangan>,
    /// Harga dan kelompok di SHS resmi saat diajukan. Kosong bila belum diajukan.
    #[serde(skip)]
    pub harga_awal: Option<Vec<(f64, String)>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pasangan {
    pub id: i64,
    pub kode: String,
    pub kelompok: String,
    pub uraian: String,
    pub harga: f64,
}

impl Baris {
    /// Harga baru di kelompok yang diusulkan. Yang terbit di kelompok lain tidak dianggap
    /// jawabannya, karena bisa saja item lama yang salah kelompok; itu dipasangkan sendiri.
    fn terbit_berbeda(&self) -> Option<i64> {
        self.harga_resmi.iter().find(|h| h.baru && kelompok_sama(&h.kelompok, &self.kode)).map(|h| h.id)
    }

    /// SHS resmi yang menjawab usulan ini. Selama belum ada, itemnya tetap di SHS rencana.
    fn terbit(&self) -> Option<i64> {
        self.semua_terbit().first().copied()
    }

    /// Semua SHS resmi yang menjawab usulan ini. Item yang sama bisa terbit dengan lebih dari
    /// satu kode, misalnya bila rekeningnya dipisah.
    fn semua_terbit(&self) -> Vec<i64> {
        if let Some(p) = &self.pasangan {
            return vec![p.id];
        }
        let sekelompok = || self.harga_resmi.iter().filter(|h| kelompok_sama(&h.kelompok, &self.kode));
        let seharga: Vec<i64> =
            sekelompok().filter(|h| self.harga.is_some_and(|x| harga_sama(x, h.harga))).map(|h| h.id).collect();
        if seharga.is_empty() { sekelompok().filter(|h| h.baru).map(|h| h.id).collect() } else { seharga }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usulan {
    pub id: i64,
    pub nomor: String,
    pub judul: String,
    pub nama: String,
    pub jabatan: String,
    pub opd: String,
    /// Awalan nama berkas, mis. DPMD
    pub singkatan: String,
    pub diajukan: bool,
    /// Pengali justifikasi harga dan inflasi untuk harga hasil survei
    pub justifikasi: f64,
    pub inflasi: f64,
    pub baris: Vec<Baris>,
}

/// Harga di SHS resmi menurut uraian, spesifikasi, dan satuan.
fn harga_resmi(conn: &Connection, tahun_id: i64) -> Hasil<HashMap<Kunci, Vec<HargaResmi>>> {
    let mut peta = HashMap::<Kunci, Vec<HargaResmi>>::new();
    let mut stmt = conn.prepare(
        "SELECT uraian, COALESCE(spesifikasi, ''), satuan, harga, COALESCE(kode_kelompok, ''), id, kode FROM shs
         WHERE tahun_anggaran_id = ?1 AND sumber = 'resmi' AND harga > 0 ORDER BY id",
    )?;
    let mut baris = stmt.query([tahun_id])?;
    while let Some(r) = baris.next()? {
        let k = kunci(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?);
        peta.entry(k).or_default().push(HargaResmi {
            harga: r.get(3)?,
            kelompok: r.get(4)?,
            id: r.get(5)?,
            kode: r.get(6)?,
            baru: false,
        });
    }
    Ok(peta)
}

fn baca_baris(conn: &Connection, usulan_id: i64) -> Hasil<Vec<Baris>> {
    conn.prepare(
        "SELECT i.kode, i.uraian, i.spesifikasi, i.satuan, i.harga, i.rekening, i.kelompok, i.unik, i.rekening2,
                i.kertas_kerja, i.harga_awal, s.id, s.uraian, s.harga, s.kode, COALESCE(s.kode_kelompok, '')
         FROM usulan_shs_item i LEFT JOIN shs s ON s.id = i.resmi_id WHERE i.usulan_id = ?1 ORDER BY i.urutan",
    )?
    .query_map([usulan_id], |r| {
        let mut kertas_kerja: KertasKerja = serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default();
        kertas_kerja.survei.resize(JUMLAH_SURVEI.max(kertas_kerja.survei.len()), Survei::default());
        Ok(Baris {
            kode: r.get(0)?,
            uraian: r.get(1)?,
            spesifikasi: r.get(2)?,
            satuan: r.get(3)?,
            harga: r.get(4)?,
            rekening: r.get(5)?,
            kelompok: r.get(6)?,
            unik: r.get(7)?,
            rekening2: r.get(8)?,
            kertas_kerja,
            sudah_resmi: false,
            harga_resmi: Vec::new(),
            pasangan: match r.get(11)? {
                Some(id) => Some(Pasangan { id, uraian: r.get(12)?, harga: r.get(13)?, kode: r.get(14)?, kelompok: r.get(15)? }),
                None => None,
            },
            harga_awal: r.get::<_, Option<String>>(10)?.and_then(|s| serde_json::from_str(&s).ok()),
        })
    })?
    .collect()
}

pub(super) fn baca(conn: &Connection, id: i64) -> Hasil<Option<Usulan>> {
    let usulan = conn
        .query_row(
            "SELECT nomor, judul, nama, jabatan, opd, singkatan, diajukan, justifikasi, inflasi FROM usulan_shs WHERE id = ?1",
            [id],
            |r| {
                Ok(Usulan {
                    id,
                    nomor: r.get(0)?,
                    judul: r.get(1)?,
                    nama: r.get(2)?,
                    jabatan: r.get(3)?,
                    opd: r.get(4)?,
                    singkatan: r.get(5)?,
                    diajukan: r.get(6)?,
                    justifikasi: r.get(7)?,
                    inflasi: r.get(8)?,
                    baris: Vec::new(),
                })
            },
        )
        .optional()?;
    usulan.map(|u| Ok(Usulan { baris: baca_baris(conn, id)?, ..u })).transpose()
}

/// Usulan tahun itu, yang terbaru lebih dulu.
pub fn semua(conn: &Connection, tahun_id: i64) -> Hasil<Vec<Usulan>> {
    let resmi = harga_resmi(conn, tahun_id)?;
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM usulan_shs WHERE tahun_anggaran_id = ?1 ORDER BY id DESC")?
        .query_map([tahun_id], |r| r.get(0))?
        .collect::<Hasil<_>>()?;
    let mut hasil = Vec::new();
    for id in ids {
        let Some(mut u) = baca(conn, id)? else { continue };
        for b in &mut u.baris {
            b.harga_resmi = resmi.get(&kunci(&b.uraian, &b.spesifikasi, &b.satuan)).cloned().unwrap_or_default();
            b.sudah_resmi = b.harga.is_some_and(|h| {
                b.harga_resmi.iter().any(|x| harga_sama(x.harga, h) && kelompok_sama(&x.kelompok, &b.kode))
            });
            if let Some(awal) = b.harga_awal.as_ref().filter(|_| u.diajukan) {
                for x in &mut b.harga_resmi {
                    x.baru = !awal.iter().any(|(harga, kelompok)| harga_sama(*harga, x.harga) && kelompok_sama(kelompok, &x.kelompok));
                }
            }
        }
        hasil.push(u);
    }
    Ok(hasil)
}

/// Usulan kosong. Pengusul dan pengalinya mengikuti usulan terakhir, dari tahun mana pun.
/// Nama dan singkatan dinasnya dari Profil OPD.
pub fn buat(conn: &Connection, tahun_id: i64) -> Result<i64, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let n = conn.execute(
        "INSERT INTO usulan_shs (tahun_anggaran_id, nama, jabatan, opd, singkatan, justifikasi, inflasi)
         SELECT ?1, nama, jabatan, opd, singkatan, justifikasi, inflasi FROM usulan_shs ORDER BY id DESC LIMIT 1",
        [tahun_id],
    ).map_err(e)?;
    if n == 0 {
        conn.execute("INSERT INTO usulan_shs (tahun_anggaran_id) VALUES (?1)", [tahun_id]).map_err(e)?;
    }
    let id = conn.last_insert_rowid();
    if let Some(p) = super::profil::baca(conn)? {
        conn.execute("UPDATE usulan_shs SET opd = ?2, singkatan = ?3 WHERE id = ?1", params![id, p.nama, p.singkatan]).map_err(e)?;
    }
    Ok(id)
}

/// Simpan seluruh isi usulan, menggantikan yang lama, lalu samakan SHS rencananya.
pub fn simpan(conn: &Connection, u: &Usulan) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    simpan_dalam(&tx, u)?;
    tx.commit().map_err(|e| e.to_string())
}

/// Seperti `simpan`, di dalam transaksi pemanggilnya.
pub(super) fn simpan_dalam(tx: &Connection, u: &Usulan) -> Result<(), String> {
    let jalankan = || -> Hasil<bool> {
        let Some((tahun, sudah_diajukan)) = tx
            .query_row("SELECT tahun_anggaran_id, diajukan FROM usulan_shs WHERE id = ?1", [u.id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?))
            })
            .optional()?
        else {
            return Ok(false);
        };
        tx.execute(
            "UPDATE usulan_shs SET nomor = ?2, judul = ?3, nama = ?4, jabatan = ?5, opd = ?6, singkatan = ?7, diajukan = ?8,
                    justifikasi = ?9, inflasi = ?10
             WHERE id = ?1",
            params![u.id, u.nomor, u.judul, u.nama, u.jabatan, u.opd, u.singkatan, u.diajukan, u.justifikasi, u.inflasi],
        )?;
        // Keadaan pengajuan tetap melekat selama yang diajukan masih item dan kelompok yang sama
        let isi = |b: &Baris| (kunci(&b.uraian, &b.spesifikasi, &b.satuan), kunci_kode(&b.kode));
        let lama: HashMap<String, Baris> =
            baca_baris(tx, u.id)?.into_iter().map(|b| (b.unik.clone(), b)).collect();
        tx.execute("DELETE FROM usulan_shs_item WHERE usulan_id = ?1", [u.id])?;
        for (i, b) in u.baris.iter().enumerate() {
            let lama = lama.get(&b.unik).filter(|l| u.diajukan && isi(l) == isi(b));
            let harga_awal = lama.and_then(|l| l.harga_awal.as_ref()).and_then(|h| serde_json::to_string(h).ok());
            tx.execute(
                "INSERT INTO usulan_shs_item (usulan_id, urutan, kode, uraian, spesifikasi, satuan, harga, rekening, kelompok,
                    unik, rekening2, kertas_kerja, harga_awal, resmi_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    u.id, i as i64, b.kode, b.uraian, b.spesifikasi, b.satuan, b.harga, b.rekening, b.kelompok,
                    b.unik, b.rekening2, serde_json::to_string(&b.kertas_kerja).unwrap_or_default(),
                    harga_awal, lama.and_then(|l| l.pasangan.as_ref()).map(|p| p.id)
                ],
            )?;
        }
        catat_harga_awal(tx)?;
        sinkron(tx, tahun)?;
        // Item bisa sudah tertaut ke kelompok lama walau SHS rencananya tidak berubah
        if u.diajukan && !sudah_diajukan {
            cocokkan_tahun(tx, tahun)?;
        }
        Ok(true)
    };
    match jalankan().map_err(|e| e.to_string())? {
        false => Err("Usulan ini sudah dihapus".into()),
        true => Ok(()),
    }
}

/// Catat harga SHS resmi saat item diajukan. Tanpa ini, harga lama dari item yang diusulkan
/// naik harganya akan dikira hasil usulannya.
pub fn catat_harga_awal(conn: &Connection) -> Hasil<()> {
    type Belum = (i64, i64, Kunci);
    let belum: Vec<Belum> = conn
        .prepare(
            "SELECT i.id, u.tahun_anggaran_id, i.uraian, i.spesifikasi, i.satuan
             FROM usulan_shs_item i JOIN usulan_shs u ON u.id = i.usulan_id
             WHERE u.diajukan = 1 AND i.harga_awal IS NULL",
        )?
        .query_map([], |r| {
            let k = kunci(&r.get::<_, String>(2)?, &r.get::<_, String>(3)?, &r.get::<_, String>(4)?);
            Ok((r.get(0)?, r.get(1)?, k))
        })?
        .collect::<Hasil<_>>()?;
    let mut resmi = HashMap::new();
    for (id, tahun, k) in belum {
        if let std::collections::hash_map::Entry::Vacant(e) = resmi.entry(tahun) {
            e.insert(harga_resmi(conn, tahun)?);
        }
        let harga: Vec<(f64, &str)> =
            resmi[&tahun].get(&k).into_iter().flatten().map(|h| (h.harga, h.kelompok.as_str())).collect();
        conn.execute(
            "UPDATE usulan_shs_item SET harga_awal = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(&harga).unwrap_or_default()],
        )?;
    }
    Ok(())
}

/// Tandai usulan asal sebuah SHS rencana sebagai terbit di SHS resmi yang dipilih sendiri.
pub fn pasangkan(conn: &Connection, rencana_id: i64, resmi_id: i64) -> Hasil<()> {
    conn.execute(
        "UPDATE usulan_shs_item SET resmi_id = ?2 WHERE unik <> '' AND unik = (SELECT usulan_item FROM shs WHERE id = ?1)",
        [rencana_id, resmi_id],
    )?;
    Ok(())
}

/// Pakai SHS resmi yang dipilih sendiri sebagai jawaban satu item usulan, atau batalkan
/// pilihannya. Dipakai bila admin menerbitkannya di kelompok aset lain.
pub fn pilih_terbit(conn: &Connection, tahun_id: i64, unik: &str, resmi_id: Option<i64>) -> Hasil<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE usulan_shs_item SET resmi_id = ?3 WHERE unik = ?2
            AND usulan_id IN (SELECT id FROM usulan_shs WHERE tahun_anggaran_id = ?1 AND diajukan = 1)",
        params![tahun_id, unik, resmi_id],
    )?;
    sinkron(&tx, tahun_id)?;
    // Pilihan yang dibatalkan mengembalikan item ke SHS rencana
    cocokkan_tahun(&tx, tahun_id)?;
    tx.commit()
}

/// Jumlah item yang sudah diajukan menurut hasilnya di SHS resmi.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RingkasUsulan {
    pub disetujui: usize,
    pub harga_berbeda: usize,
    pub menunggu: usize,
}

pub fn ringkas(conn: &Connection, tahun_id: i64) -> Hasil<RingkasUsulan> {
    let mut n = RingkasUsulan::default();
    for b in semua(conn, tahun_id)?.into_iter().filter(|u| u.diajukan).flat_map(|u| u.baris) {
        if b.sudah_resmi || b.pasangan.is_some() {
            n.disetujui += 1;
        } else if b.terbit_berbeda().is_some() {
            n.harga_berbeda += 1;
        } else {
            n.menunggu += 1;
        }
    }
    Ok(n)
}

/// Satu kode SHS resmi hasil usulan, untuk dikirim ke bidang yang memerlukannya.
#[derive(Debug, PartialEq, Serialize)]
pub struct KodeTerbit {
    pub id: i64,
    pub usulan_id: Vec<i64>,
    pub kode: String,
    pub uraian: String,
    pub spesifikasi: String,
    pub satuan: String,
    pub harga: f64,
    pub rekening: Vec<String>,
    /// Harga yang diusulkan, bila terbitnya berbeda
    pub harga_usulan: Option<f64>,
    /// Bidang yang memakai item ini di rincian. Kosong bila belum dipakai atau sub kegiatannya
    /// belum diberi bidang.
    pub bidang: Vec<String>,
}

/// Kode SHS dari semua item yang sudah diajukan dan sudah terbit. Isinya diambil dari SHS resmi,
/// bukan dari usulan, supaya sama dengan yang dicari di SIPD.
pub fn kode_terbit(conn: &Connection, anggaran_id: i64) -> Result<Vec<KodeTerbit>, String> {
    let bidang = super::bidang::peta(conn)?;
    let jalankan = || -> Hasil<Vec<KodeTerbit>> {
        let tahun_id: i64 =
            conn.query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))?;
        let mut isi = conn.prepare("SELECT kode, uraian, COALESCE(spesifikasi, ''), satuan, harga FROM shs WHERE id = ?1")?;
        let mut rekening = conn.prepare("SELECT kode_rekening FROM shs_rekening WHERE shs_id = ?1 ORDER BY id")?;
        let mut pemakai = conn.prepare(&format!(
            "SELECT DISTINCT m.kode FROM {ITEM_SAMPAI_SUB}
             JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
             WHERE ask.anggaran_id = ?1 AND ri.shs_id = ?2 ORDER BY m.kode"
        ))?;
        let mut hasil = Vec::<KodeTerbit>::new();
        for u in semua(conn, tahun_id)?.into_iter().filter(|u| u.diajukan) {
            for b in &u.baris {
                for id in b.semua_terbit() {
                    if let Some(ada) = hasil.iter_mut().find(|k| k.id == id) {
                        if !ada.usulan_id.contains(&u.id) {
                            ada.usulan_id.push(u.id);
                        }
                        continue;
                    }
                    let mut nama = Vec::new();
                    for sub in pemakai.query_map([anggaran_id, id], |r| r.get::<_, String>(0))? {
                        if let Some(x) = bidang.cari(&sub?).filter(|x| !nama.contains(&x.nama)) {
                            nama.push(x.nama.clone());
                        }
                    }
                    let rekening = rekening.query_map([id], |r| r.get(0))?.collect::<Hasil<_>>()?;
                    hasil.push(isi.query_row([id], |r| {
                        let harga = r.get(4)?;
                        Ok(KodeTerbit {
                            id,
                            usulan_id: vec![u.id],
                            kode: r.get(0)?,
                            uraian: r.get(1)?,
                            spesifikasi: r.get(2)?,
                            satuan: r.get(3)?,
                            harga,
                            rekening,
                            harga_usulan: b.harga.filter(|h| !harga_sama(*h, harga)),
                            bidang: nama,
                        })
                    })?);
                }
            }
        }
        Ok(hasil)
    };
    jalankan().map_err(|e| e.to_string())
}

/// Harga di SHS resmi untuk item yang sedang diisi, yang mungkin belum tersimpan.
pub fn cari_harga_resmi(conn: &Connection, tahun_id: i64, uraian: &str, spesifikasi: &str, satuan: &str) -> Hasil<Vec<HargaResmi>> {
    Ok(harga_resmi(conn, tahun_id)?.remove(&kunci(uraian, spesifikasi, satuan)).unwrap_or_default())
}

pub fn hapus(conn: &Connection, id: i64) -> Hasil<()> {
    let tx = conn.unchecked_transaction()?;
    let tahun: Option<i64> =
        tx.query_row("SELECT tahun_anggaran_id FROM usulan_shs WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    tx.execute("DELETE FROM usulan_shs WHERE id = ?1", [id])?;
    if let Some(tahun) = tahun {
        sinkron(&tx, tahun)?;
    }
    tx.commit()
}

// ── SHS rencana dari usulan ──────────────────────────────────────────────────

/// Samakan SHS rencana dengan usulan yang sudah diajukan. Item usulan yang sudah terbit di
/// SHS resmi, juga dengan harga lain, atau yang batal diajukan, dikeluarkan dari SHS rencana.
/// Item rincian yang memakainya pindah ke SHS resmi yang terbit.
/// SHS rencana yang ditambah sendiri tidak disentuh, begitu juga harga di rincian.
pub fn sinkron(conn: &Connection, tahun_id: i64) -> Hasil<()> {
    type Isi = (String, String, String, String, String, f64, String);
    let mut lama = HashMap::<String, (i64, Isi)>::new();
    let mut stmt = conn.prepare(
        "SELECT s.id, s.usulan_item, s.jenis, s.kode, s.uraian, COALESCE(s.spesifikasi, ''), s.satuan, s.harga,
                COALESCE((SELECT GROUP_CONCAT(kode_rekening) FROM
                    (SELECT kode_rekening FROM shs_rekening WHERE shs_id = s.id ORDER BY id)), '')
         FROM shs s WHERE s.tahun_anggaran_id = ?1 AND s.sumber = 'rencana' AND s.usulan_item IS NOT NULL",
    )?;
    let mut baris = stmt.query([tahun_id])?;
    while let Some(r) = baris.next()? {
        let isi = (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?);
        lama.insert(r.get(1)?, (r.get(0)?, isi));
    }
    let ada_diajukan: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM usulan_shs WHERE tahun_anggaran_id = ?1 AND diajukan = 1)", [tahun_id], |r| r.get(0),
    )?;
    if lama.is_empty() && !ada_diajukan {
        return Ok(());
    }

    let mut berubah = false;
    let mut pengganti = HashMap::new();
    for b in semua(conn, tahun_id)?.into_iter().filter(|u| u.diajukan).flat_map(|u| u.baris) {
        if let Some(resmi) = b.terbit() {
            pengganti.insert(b.unik, resmi);
            continue;
        }
        let Some(harga) = b.harga.filter(|h| *h > 0.0) else { continue };
        let (uraian, satuan) = (b.uraian.trim(), b.satuan.trim());
        if uraian.is_empty() || satuan.is_empty() {
            continue;
        }
        let rekening: Vec<&str> = [b.rekening.trim(), b.rekening2.trim()].into_iter().filter(|r| !r.is_empty()).collect();
        let jenis = if b.kelompok.is_empty() { "SSH" } else { &b.kelompok };
        let isi: Isi = (
            jenis.into(), b.kode.trim().into(), uraian.into(), b.spesifikasi.trim().into(), satuan.into(), harga, rekening.join(","),
        );
        let id = match lama.remove(&b.unik) {
            Some((_, sama)) if sama == isi => continue,
            Some((id, _)) => id,
            None => {
                conn.execute(
                    "INSERT INTO shs (tahun_anggaran_id, sumber, kode, uraian, satuan, usulan_item) VALUES (?1, 'rencana', '', '', '', ?2)",
                    params![tahun_id, b.unik],
                )?;
                conn.last_insert_rowid()
            }
        };
        berubah = true;
        let nama_kelompok = daftar_kelompok().iter().find(|d| d.kode == isi.1).map(|d| d.uraian.as_str());
        conn.execute(
            "UPDATE shs SET jenis = ?2, kode = ?3, kode_kelompok = NULLIF(?3, ''), uraian_kelompok = ?4, uraian = ?5,
                    spesifikasi = NULLIF(?6, ''), satuan = ?7, harga = ?8, kode_rekening = ?9 WHERE id = ?1",
            params![id, isi.0, isi.1, nama_kelompok, isi.2, isi.3, isi.4, isi.5, rekening.first()],
        )?;
        conn.execute("DELETE FROM shs_rekening WHERE shs_id = ?1", [id])?;
        for r in &rekening {
            conn.execute("INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (?1, ?2)", params![id, r])?;
        }
    }
    for (unik, (id, _)) in lama {
        berubah = true;
        conn.execute("UPDATE rincian_item SET shs_id = ?2 WHERE shs_id = ?1", params![id, pengganti.get(&unik)])?;
        conn.execute("DELETE FROM shs WHERE id = ?1", [id])?;
    }
    if berubah {
        cocokkan_tahun(conn, tahun_id)?;
    }
    Ok(())
}

// ── Item yang harganya belum ada ─────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct Calon {
    pub uraian: String,
    pub spesifikasi: String,
    pub satuan: String,
    pub harga: f64,
    pub rekening: String,
    /// Harga di SHS resmi untuk item yang sama. Kosong berarti itemnya belum ada.
    pub harga_resmi: Vec<HargaResmi>,
    /// Kode sub kegiatan yang memakainya
    pub sub: Vec<String>,
    pub sudah_diusulkan: bool,
}

#[derive(Debug, Serialize)]
pub struct DaftarCalon {
    /// Tahun ini punya SHS resmi. Tanpa itu semua item tampak belum ada harganya.
    pub ada_resmi: bool,
    pub calon: Vec<Calon>,
}

/// Item rincian yang harganya tidak ada di SHS resmi. Item yang sama di beberapa sub
/// kegiatan menjadi satu calon. Gaji dan sub kegiatan bebas SHS tidak ikut.
pub fn calon(conn: &Connection, anggaran_id: i64) -> Hasil<DaftarCalon> {
    let tahun_id: i64 =
        conn.query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))?;
    let resmi = harga_resmi(conn, tahun_id)?;
    // Harga di usulan boleh sudah diperbarui, jadi yang dicocokkan hanya itemnya
    let diusulkan: HashSet<Kunci> = semua(conn, tahun_id)?
        .iter()
        .flat_map(|u| &u.baris)
        .map(|b| kunci(&b.uraian, &b.spesifikasi, &b.satuan))
        .collect();

    let mut hasil = Vec::<Calon>::new();
    let mut letak = HashMap::<(Kunci, i64, String), usize>::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT ri.uraian, COALESCE(ri.spesifikasi, ''), ri.satuan, COALESCE(ri.satuan2, ''),
                COALESCE(ri.satuan3, ''), COALESCE(ri.satuan4, ''), ri.harga, r.kode, m.kode, s.harga, s.satuan, COALESCE(s.kode_kelompok, '')
         FROM {ITEM_SAMPAI_SUB}
         JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
         LEFT JOIN shs s ON s.id = ri.shs_id AND s.sumber = 'resmi'
         WHERE ask.anggaran_id = ?1 AND ask.bebas_shs = 0 AND ri.harga > 0 AND NOT ({REKENING_GAJI})
         ORDER BY r.kode, ri.uraian, ri.spesifikasi, m.kode, ri.id"
    ))?;
    let mut baris = stmt.query([anggaran_id])?;
    while let Some(r) = baris.next()? {
        let (uraian, spesifikasi): (String, String) = (r.get(0)?, r.get(1)?);
        let (harga, rekening, sub): (f64, String, String) = (r.get(6)?, r.get(7)?, r.get(8)?);
        let (tertaut, satuan_shs): (Option<f64>, Option<String>) = (r.get(9)?, r.get(10)?);

        // Harga satuan bisa menempel di koefisien mana pun, sama seperti saat mencocokkan SHS
        let kelompok: String = r.get(11)?;
        let mut harga_resmi: Vec<HargaResmi> = tertaut.into_iter().map(|harga| HargaResmi { harga, kelompok: kelompok.clone(), ..HargaResmi::default() }).collect();
        for i in 2..6 {
            let satuan: String = r.get(i)?;
            harga_resmi.extend(resmi.get(&kunci(&uraian, &spesifikasi, &satuan)).into_iter().flatten().cloned());
        }
        if harga_resmi.iter().any(|h| harga_sama(h.harga, harga)) {
            continue;
        }
        harga_resmi.sort_by(|a, b| a.harga.total_cmp(&b.harga).then_with(|| a.kelompok.cmp(&b.kelompok)));
        harga_resmi.dedup_by(|a, b| harga_sama(a.harga, b.harga) && a.kelompok == b.kelompok);

        let satuan = satuan_shs.map_or_else(|| r.get(2), Ok)?;
        let k = kunci(&uraian, &spesifikasi, &satuan);
        let i = *letak.entry((k.clone(), (harga * 100.0).round() as i64, rekening.clone())).or_insert_with(|| {
            hasil.push(Calon {
                sudah_diusulkan: diusulkan.contains(&k),
                uraian,
                spesifikasi,
                satuan,
                harga,
                rekening,
                harga_resmi,
                sub: Vec::new(),
            });
            hasil.len() - 1
        });
        if !hasil[i].sub.contains(&sub) {
            hasil[i].sub.push(sub);
        }
    }
    Ok(DaftarCalon { ada_resmi: !resmi.is_empty(), calon: hasil })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027), (2, 2028);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
             INSERT INTO rekening (id, kode, uraian, level) VALUES
                (901, '5.1.02.02.002.90001', 'Iuran', 6), (902, '5.1.01.01.001.90001', 'Gaji', 6);
             INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, kode_kelompok, uraian, satuan, harga) VALUES
                (1, 1, 'SSH', 'resmi', 'a', '1.1.12.01.03.0001', 'Pensil', 'Buah', 1000),
                (2, 1, 'SBU', 'resmi', 'b', '8.1.02.02.01.0033', 'Iuran JKK', 'Orang / Bulan', 4000),
                (3, 1, 'SSH', 'rencana', 'c', NULL, 'Meja', 'Buah', 500);
             INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (2, '5.1.02.02.002.90001');
             INSERT INTO master_program (id, kode, uraian) VALUES (901, '1', 'P');
             INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (901, 901, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES
                (901, 901, '1.1.1', 'S1'), (902, 901, '1.1.2', 'S2'), (903, 901, '1.1.3', 'Bebas');
             INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, bebas_shs) VALUES
                (1, 1, 901, 0), (2, 1, 902, 0), (3, 1, 903, 1);
             INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES
                (1, 1, 901), (2, 2, 901), (3, 1, 902), (4, 3, 901);
             INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x'), (4, 4, 'x');
             INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x'), (4, 4, 'x');",
        )
        .unwrap();
        conn
    }

    fn item(conn: &Connection, ket: i64, shs: Option<i64>, uraian: &str, satuan: &str, harga: f64) {
        conn.execute(
            "INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, volume, satuan, harga) VALUES (?1, ?2, ?3, 1, ?4, ?5)",
            params![ket, shs, uraian, satuan, harga],
        )
        .unwrap();
    }

    fn baris(kode: &str, uraian: &str, satuan: &str, harga: f64, rekening: &str) -> Baris {
        Baris {
            kode: kode.into(),
            uraian: uraian.into(),
            satuan: satuan.into(),
            harga: Some(harga),
            rekening: rekening.into(),
            kelompok: "SBU".into(),
            unik: uraian.into(),
            ..Baris::default()
        }
    }

    #[test]
    fn hanya_item_yang_harganya_belum_ada() {
        let conn = db();
        item(&conn, 1, None, "pensil ", "buah", 1000.0); // ada di SHS walau belum tertaut
        item(&conn, 1, Some(2), "Iuran JKK", "Orang / Bulan", 4046.0); // harganya lain
        item(&conn, 1, Some(3), "Meja", "Buah", 500.0); // baru SHS rencana
        item(&conn, 2, None, "Meja", "Buah", 500.0); // sama, di sub kegiatan lain
        item(&conn, 3, None, "Gaji pokok", "Tahun", 9.0);
        item(&conn, 4, None, "Bebas", "Buah", 9.0);

        let d = calon(&conn, 1).unwrap();
        assert!(d.ada_resmi);
        let ringkas: Vec<_> =
            d.calon.iter().map(|c| (c.uraian.as_str(), c.harga_resmi.iter().map(|h| h.harga).collect::<Vec<_>>(), c.sub.len(), c.sudah_diusulkan)).collect();
        assert_eq!(ringkas, [("Iuran JKK", vec![4000.0], 1, false), ("Meja", vec![], 2, false)]);

        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.baris = vec![baris("", "Meja", "Buah", 600.0, "")];
        simpan(&conn, &u).unwrap();
        assert!(calon(&conn, 1).unwrap().calon[1].sudah_diusulkan);
        u.baris[0].harga = Some(500.0);
        simpan(&conn, &u).unwrap();

        // Begitu SHS resminya terbit, item hilang dari calon dan baris usulan menandainya
        conn.execute("UPDATE shs SET sumber = 'resmi' WHERE id = 3", []).unwrap();
        assert_eq!(calon(&conn, 1).unwrap().calon.len(), 1);
        assert!(semua(&conn, 1).unwrap()[0].baris[0].sudah_resmi);
    }

    #[test]
    fn pasangan_rekening_dibaca_dari_daftar() {
        let cari = |rekening: &str| -> Vec<&str> {
            let k = kunci_kode(rekening);
            daftar_kelompok().iter().filter(|d| d.kunci_rekening == k).map(|d| d.kode.as_str()).collect()
        };
        assert_eq!(cari("5.1.02.02.002.00001"), ["8.1.02.02.02.0001"]);
        // Nomornya tidak berpola: rekening .00024 berpasangan dengan .0001
        assert_eq!(cari("5.1.02.01.001.00024"), ["1.1.12.01.03.0001"]);
        // Iuran PPPK paruh waktu tidak ada di daftar, jadi tidak boleh ada tebakan
        assert!(cari("5.1.02.02.002.00021").is_empty());
        assert!(daftar_kelompok().iter().all(|d| d.jenis.is_empty() || JENIS.contains(&d.jenis.as_str())));
    }

    #[test]
    fn saran_dari_shs_dan_usulan() {
        let conn = db();
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.nama = "Perencana".into();
        u.baris = vec![baris("8.1.02.02.01.0030", "JKN", "Orang / Bulan", 1.0, "5.1.02.02.002.90001")];
        simpan(&conn, &u).unwrap();
        let s = saran(&conn, 1).unwrap();
        let ringkas: Vec<_> = s.iter().map(|s| (s.sumber, s.kode.as_str(), s.jenis.as_str(), s.jumlah)).collect();
        assert_eq!(ringkas, [("usulan", "8.1.02.02.01.0030", "SBU", 1), ("shs", "8.1.02.02.01.0033", "SBU", 1)]);

        // Pengusul diteruskan ke usulan berikutnya, juga di tahun lain
        let profil = r#"{"nama":"Dinas Contoh","singkatan":"DC","daerah":"","bidang_urusan":"1.02"}"#;
        conn.execute("INSERT INTO pengaturan (kunci, nilai) VALUES ('profil_opd', ?1)", [profil]).unwrap();
        let baru = buat(&conn, 2).unwrap();
        let dinas = conn.query_row("SELECT opd || '/' || singkatan FROM usulan_shs WHERE id = ?1", [baru], |r| r.get::<_, String>(0));
        assert_eq!(dinas.unwrap(), "Dinas Contoh/DC");
        assert_eq!(baca(&conn, baru).unwrap().unwrap().nama, "Perencana");
        hapus(&conn, id).unwrap();
        assert!(simpan(&conn, &u).is_err());
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM usulan_shs_item", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn usulan_yang_diajukan_masuk_shs_rencana() {
        let conn = db();
        item(&conn, 1, None, "Rompi Posyandu", "Buah", 200_000.0);
        let rencana = || -> Vec<(i64, f64, String)> {
            conn.prepare(
                "SELECT s.id, s.harga, COALESCE((SELECT GROUP_CONCAT(kode_rekening) FROM shs_rekening WHERE shs_id = s.id), '')
                 FROM shs s WHERE s.usulan_item IS NOT NULL ORDER BY s.id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Hasil<_>>()
            .unwrap()
        };
        let tautan = || -> (Option<i64>, f64) {
            conn.query_row("SELECT shs_id, harga FROM rincian_item", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.baris = vec![
            Baris { rekening2: "5.1.02.01.001.00064".into(), ..baris("1.1.12.01.03.0009", "Rompi Posyandu", "Buah", 235_000.0, "5.1.02.01.001.00032") },
            Baris { harga: None, ..baris("", "Belum ada harga", "Buah", 0.0, "") },
        ];
        simpan(&conn, &u).unwrap();
        assert!(rencana().is_empty());

        u.diajukan = true;
        simpan(&conn, &u).unwrap();
        let r = rencana();
        assert_eq!((r.len(), r[0].1, r[0].2.as_str()), (1, 235_000.0, "5.1.02.01.001.00032,5.1.02.01.001.00064"));
        // Item tertaut, tetapi harganya tidak berubah tanpa diminta
        assert_eq!(tautan(), (Some(r[0].0), 200_000.0));

        // Uraian dan harga yang diperbaiki mengubah SHS yang sama
        u.baris[0].uraian = "Rompi kader Posyandu".into();
        u.baris[0].harga = Some(236_000.0);
        simpan(&conn, &u).unwrap();
        assert_eq!((rencana()[0].0, rencana()[0].1), (r[0].0, 236_000.0));
        assert_eq!(tautan().0, Some(r[0].0));

        // Setelah terbit resmi, SHS rencananya hilang dan item pindah ke yang resmi
        u.baris[0].uraian = "Rompi Posyandu".into();
        simpan(&conn, &u).unwrap();
        conn.execute(
            "INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, uraian, satuan, harga) VALUES (99, 1, 'resmi', 'r', 'Rompi Posyandu', 'Buah', 236000)", [],
        )
        .unwrap();
        sinkron(&conn, 1).unwrap();
        assert!(rencana().is_empty());
        assert_eq!(tautan().0, Some(99));

        hapus(&conn, id).unwrap();
        assert!(rencana().is_empty());
        // SHS rencana yang ditambah sendiri tetap ada
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM shs WHERE id = 3", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn kode_yang_terbit_dikirim_ke_bidang_pemakainya() {
        let conn = db();
        let pemdes = super::super::bidang::simpan(&conn, None, "Pemdes").unwrap();
        super::super::bidang::pasang(&conn, &["1.1.1".into(), "1.1.2".into()], Some(pemdes)).unwrap();
        item(&conn, 1, None, "Rompi", "Buah", 200.0);
        item(&conn, 2, None, "Rompi", "Buah", 200.0);
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.diajukan = true;
        u.baris = vec![
            baris("1.1.12.01.03.0009", "Rompi", "Buah", 235.0, "5.1.02.01.001.00032"),
            baris("1.1.12.01.03.0009", "Topi", "Buah", 50.0, "5.1.02.01.001.00032"),
            baris("1.1.12.01.03.0009", "Kaos", "Buah", 90.0, "5.1.02.01.001.00032"),
        ];
        simpan(&conn, &u).unwrap();
        assert!(kode_terbit(&conn, 1).unwrap().is_empty());

        conn.execute_batch(
            "INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, kode_kelompok, uraian, spesifikasi, satuan, harga) VALUES
                (91, 1, 'resmi', '1.1.12.01.03.0009.00012', '1.1.12.01.03.0009', 'Rompi', NULL, 'Buah', 235),
                (92, 1, 'resmi', '1.1.12.01.03.0009.00013', '1.1.12.01.03.0009', 'Rompi', NULL, 'Buah', 235),
                (93, 1, 'resmi', '1.1.12.01.03.0009.00014', '1.1.12.01.03.0009', 'Topi', NULL, 'Buah', 45),
                (94, 1, 'resmi', '1.1.12.01.03.0010.00001', '1.1.12.01.03.0010', 'Kaos', NULL, 'Buah', 90);
             INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (91, '5.1.02.01.001.00032'), (91, '5.1.02.01.001.00064');",
        )
        .unwrap();
        sinkron(&conn, 1).unwrap();
        // Kaos terbit di kelompok lain, jadi menunggu dipilih sendiri
        let k = kode_terbit(&conn, 1).unwrap();
        let ringkas: Vec<_> = k.iter().map(|k| (k.kode.as_str(), k.harga, k.harga_usulan, k.rekening.len(), k.bidang.join(","))).collect();
        assert_eq!(ringkas, [
            ("1.1.12.01.03.0009.00012", 235.0, None, 2, "Pemdes".into()),
            ("1.1.12.01.03.0009.00013", 235.0, None, 0, String::new()),
            ("1.1.12.01.03.0009.00014", 45.0, Some(50.0), 0, String::new()),
        ]);

        // Usulan lain dengan item yang sama tidak menggandakan kodenya
        let lain = buat(&conn, 1).unwrap();
        let mut v = baca(&conn, lain).unwrap().unwrap();
        v.diajukan = true;
        v.baris = vec![Baris { unik: "lain".into(), ..u.baris[0].clone() }];
        simpan(&conn, &v).unwrap();
        let k = kode_terbit(&conn, 1).unwrap();
        assert_eq!((k.len(), k.iter().find(|k| k.id == 91).unwrap().usulan_id.len()), (3, 2));
    }

    /// JKK sudah terbit di kelompok .0033, tetapi diusulkan ulang di kelompok .0030.
    #[test]
    fn harga_resmi_di_kelompok_lain_tetap_diusulkan() {
        let conn = db();
        item(&conn, 1, Some(2), "Iuran JKK", "Orang / Bulan", 4000.0);
        let tautan = || -> (Option<i64>, String, f64) {
            conn.query_row(
                "SELECT ri.shs_id, COALESCE(s.kode_kelompok, ''), ri.harga FROM rincian_item ri LEFT JOIN shs s ON s.id = ri.shs_id", [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
        };
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.baris = vec![baris("8.1.02.02.01.0030", "Iuran JKK", "Orang / Bulan", 4000.0, "5.1.02.02.002.90001")];
        simpan(&conn, &u).unwrap();
        let b = semua(&conn, 1).unwrap().remove(0).baris.remove(0);
        assert!(!b.sudah_resmi);
        assert_eq!((b.harga_resmi[0].id, b.harga_resmi[0].kelompok.as_str()), (2, "8.1.02.02.01.0033"));
        assert_eq!(tautan().0, Some(2));

        // Setelah diajukan, item pindah dari kelompok lama ke SHS rencana di kelompok baru
        u.diajukan = true;
        simpan(&conn, &u).unwrap();
        let (rencana, kelompok, harga) = tautan();
        assert_eq!((kelompok.as_str(), harga), ("8.1.02.02.01.0030", 4000.0));
        // Impor SHS berikutnya tidak menariknya kembali ke kelompok lama
        cocokkan_tahun(&conn, 1).unwrap();
        assert_eq!(tautan().0, rencana);

        // Tidak otomatis disetujui, sampai yang terbit di kelompok lain itu dipilih sendiri
        assert_eq!(ringkasan(&conn), (0, 0, 1));
        let tanda = u.baris[0].unik.clone();
        pilih_terbit(&conn, 1, &tanda, Some(2)).unwrap();
        assert_eq!((ringkasan(&conn), tautan().0), ((1, 0, 0), Some(2)));
        pilih_terbit(&conn, 1, &tanda, None).unwrap();
        assert_eq!((ringkasan(&conn), tautan().1), ((0, 0, 1), "8.1.02.02.01.0030".to_string()));

        // Batal diajukan: kembali seperti semula
        u.diajukan = false;
        simpan(&conn, &u).unwrap();
        assert_eq!(tautan().0, Some(2));

        // Terbit resmi di kelompok yang benar, walau kelompok lama masih ada
        conn.execute(
            "INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, kode_kelompok, uraian, satuan, harga)
             VALUES (50, 1, 'SBU', 'resmi', 'd', '8.1.02.02.01.0030', 'Iuran JKK', 'Orang / Bulan', 4000)", [],
        )
        .unwrap();
        u.diajukan = true;
        simpan(&conn, &u).unwrap();
        assert!(semua(&conn, 1).unwrap()[0].baris[0].sudah_resmi);
        assert_eq!(tautan().0, Some(50));
    }

    fn rencana(conn: &Connection) -> Vec<i64> {
        conn.prepare("SELECT id FROM shs WHERE usulan_item IS NOT NULL").unwrap()
            .query_map([], |r| r.get(0)).unwrap().collect::<Hasil<_>>().unwrap()
    }

    /// (shs_id, harga) tiap item rincian
    fn tautan(conn: &Connection) -> Vec<(Option<i64>, f64)> {
        conn.prepare("SELECT shs_id, harga FROM rincian_item ORDER BY id").unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Hasil<_>>().unwrap()
    }

    fn ringkasan(conn: &Connection) -> (usize, usize, usize) {
        let r = ringkas(conn, 1).unwrap();
        (r.disetujui, r.harga_berbeda, r.menunggu)
    }

    /// Kenaikan harga yang diajukan di tengah tahun, mis. untuk pergeseran DPA.
    #[test]
    fn harga_resmi_lama_bukan_jawaban_usulan() {
        let conn = db();
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.baris = vec![baris("1.1.12.01.03.0001", "Pensil", "Buah", 1500.0, "5.1.02.02.002.90001")];
        u.diajukan = true;
        simpan(&conn, &u).unwrap();
        // Disimpan lagi oleh layar, yang tidak tahu harga saat diajukan
        simpan(&conn, &u).unwrap();
        assert_eq!(ringkasan(&conn), (0, 0, 1));
        let r = rencana(&conn)[0];
        item(&conn, 1, Some(r), "Pensil", "Buah", 1500.0);
        item(&conn, 1, None, "Pensil", "Buah", 1500.0);
        item(&conn, 2, None, "Pensil", "Buah", 1000.0);
        cocokkan_tahun(&conn, 1).unwrap();
        assert_eq!(tautan(&conn), [(Some(r), 1500.0), (Some(r), 1500.0), (Some(1), 1000.0)]);

        // Terbit dengan harga lain: tautannya pindah, harga rincian menunggu diterapkan
        conn.execute("UPDATE shs SET harga = 1400 WHERE id = 1", []).unwrap();
        sinkron(&conn, 1).unwrap();
        assert_eq!(ringkasan(&conn), (0, 1, 0));
        assert!(rencana(&conn).is_empty());
        assert_eq!(tautan(&conn), [(Some(1), 1500.0), (Some(1), 1500.0), (Some(1), 1000.0)]);

        conn.execute("UPDATE shs SET harga = 1500 WHERE id = 1", []).unwrap();
        sinkron(&conn, 1).unwrap();
        assert_eq!(ringkasan(&conn), (1, 0, 0));
    }

    /// Uraiannya berubah saat terbit, jadi tidak ditebak dan dipasangkan sendiri.
    #[test]
    fn usulan_yang_uraiannya_berubah_dipasangkan_sendiri() {
        let conn = db();
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.baris = vec![baris("8.1.02.02.01.0030", "Iuran JKN", "Orang / Bulan", 9.0, "5.1.02.02.002.90001")];
        u.diajukan = true;
        simpan(&conn, &u).unwrap();
        item(&conn, 1, None, "Iuran JKN", "Orang / Bulan", 9.0);
        cocokkan_tahun(&conn, 1).unwrap();
        assert_eq!(ringkasan(&conn), (0, 0, 1));

        super::super::rincian::terapkan_pemetaan_shs(&conn, 1, vec![(rencana(&conn)[0], 2)]).unwrap();
        assert_eq!(ringkasan(&conn), (1, 0, 0));
        assert!(rencana(&conn).is_empty());
        simpan(&conn, &u).unwrap();
        cocokkan_tahun(&conn, 1).unwrap();
        assert_eq!(ringkasan(&conn), (1, 0, 0));
        assert_eq!(tautan(&conn), [(Some(2), 4000.0)]);

        // SHS resminya dihapus: kembali menunggu
        crate::commands::tautan_shs::hapus_shs(&conn, &[2]).unwrap();
        sinkron(&conn, 1).unwrap();
        assert_eq!((ringkasan(&conn), rencana(&conn).len()), ((0, 0, 1), 1));
    }

    #[test]
    fn migrasi_usulan_lama() {
        let conn = db();
        let id = buat(&conn, 1).unwrap();
        conn.execute_batch(&format!(
            "ALTER TABLE shs DROP COLUMN usulan_item;
             ALTER TABLE usulan_shs DROP COLUMN justifikasi; ALTER TABLE usulan_shs DROP COLUMN inflasi;
             ALTER TABLE usulan_shs_item DROP COLUMN unik; ALTER TABLE usulan_shs_item DROP COLUMN rekening2;
             ALTER TABLE usulan_shs_item DROP COLUMN kertas_kerja;
             INSERT INTO usulan_shs_item (usulan_id, urutan, kode, uraian, spesifikasi, satuan, harga, rekening, kelompok)
                VALUES ({id}, 0, '', 'JKN', '', 'Tahun', 5, '', 'SBU'), ({id}, 1, '', 'JKK', '', 'Tahun', 5, '', 'SBU');
             ALTER TABLE usulan_shs_item DROP COLUMN harga_awal; ALTER TABLE usulan_shs_item DROP COLUMN resmi_id;
             UPDATE usulan_shs SET diajukan = 1;
             DELETE FROM migrasi WHERE versi >= 34;"
        ))
        .unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        let u = baca(&conn, id).unwrap().unwrap();
        assert_eq!((u.justifikasi, u.inflasi), (1.1, 1.012));
        assert_eq!(u.baris[0].harga_awal, Some(Vec::new()));
        assert!(u.baris[0].unik.starts_with("lama-") && u.baris[0].unik != u.baris[1].unik);
        assert_eq!(u.baris[0].kertas_kerja.survei.len(), JUMLAH_SURVEI);
    }
}
