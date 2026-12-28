//! Perbedaan kecil yang sudah dikonfirmasi "anggap sama", dipakai bersama oleh Bandingkan,
//! Cocokkan SIPD, dan lembar input.
//!
//! Hanya isian teks yang bisa dianggap sama: uraian, spesifikasi, satuan, nama kelompok, dan
//! keterangan. Konfirmasinya berlaku untuk sepasang nilai di satu rekening pada satu sub
//! kegiatan, jadi perbedaannya muncul lagi begitu salah satu nilainya berubah.

use std::collections::HashSet;

use rusqlite::{params, Connection};
use serde::Serialize;

use super::nomenklatur::kunci_kode;

/// Teks tanpa spasi dan huruf besar. SIPD menulis "-" untuk isian kosong. Spasi diabaikan
/// karena RKA PDF, asal rencana yang diimpor, bisa menambah spasi di tempat barisnya terpotong,
/// dan satuan SIPD memakai "Orang / Hari".
pub fn rapat(s: &str) -> String {
    Some(s.split_whitespace().collect::<String>().to_lowercase()).filter(|s| s != "-").unwrap_or_default()
}

/// Uraian dan spesifikasi sebagai satu teks tanpa spasi. SIPD menulis keduanya di satu sel,
/// jadi "Spesifikasi :" yang ikut di dalam uraian bisa terpotong di tempat yang berbeda.
pub fn teks_barang(uraian: &str, spesifikasi: &str) -> String {
    const PEMISAH: &str = "Spesifikasi:";
    let gabung: String = [uraian, PEMISAH, spesifikasi].iter().flat_map(|s| s.split_whitespace()).collect();
    let mut sisa = gabung.as_str();
    while let Some(depan) = sisa.strip_suffix('-').unwrap_or(sisa).strip_suffix(PEMISAH) {
        sisa = depan;
    }
    sisa.to_string()
}

/// Satu perbedaan kecil yang bisa dianggap sama.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Kecil {
    pub kunci: String,
    /// Sama untuk perbedaan sejenis di rekening atau sub kegiatan lain
    pub jenis: String,
    pub teks: String,
}

impl Kecil {
    /// `x` dan `y` boleh tertukar, supaya konfirmasinya berlaku dari arah mana pun.
    pub fn baru(kode_sub: &str, kode_rekening: &str, isian: &str, x: &str, y: &str, teks: String) -> Self {
        let mut nilai = [rapat(x), rapat(y)];
        nilai.sort();
        let jenis = [isian, &nilai[0], &nilai[1]].join("\u{1}");
        Self { kunci: [&kunci_kode(kode_sub), &kunci_kode(kode_rekening), jenis.as_str()].join("\u{1}"), jenis, teks }
    }
}

#[derive(Default)]
pub struct AnggapSama(HashSet<String>);

impl AnggapSama {
    pub fn muat(conn: &Connection, anggaran_id: i64) -> rusqlite::Result<Self> {
        conn.prepare("SELECT kunci FROM anggap_sama WHERE anggaran_id = ?1")?
            .query_map([anggaran_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()
            .map(Self)
    }

    pub fn berlaku(&self, k: &Kecil) -> bool {
        self.0.contains(&k.kunci)
    }
}

/// Anggap sama, atau batalkan bila `sama` false.
pub fn atur(conn: &Connection, anggaran_id: i64, kunci: &[String], sama: bool) -> Result<(), String> {
    let sql = if sama {
        "INSERT OR IGNORE INTO anggap_sama (anggaran_id, kunci) VALUES (?1, ?2)"
    } else {
        "DELETE FROM anggap_sama WHERE anggaran_id = ?1 AND kunci = ?2"
    };
    let simpan = || -> rusqlite::Result<()> {
        let tx = conn.unchecked_transaction()?;
        for k in kunci {
            tx.execute(sql, params![anggaran_id, k])?;
        }
        tx.commit()
    };
    simpan().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uraian_dan_spesifikasi_yang_terpotong_beda_tetap_sama() {
        let a = teks_barang("PDU Perbekel", "Pakaian lengkap, kaos kaki Spesifikasi : -");
        assert_eq!(a, teks_barang("PDU Perbekel Spesifikasi : Pakaian lengkap, kaos kaki", ""));
        assert_eq!(a, teks_barang("PDU Perbekel Spesifikasi : Pakaian lengkap, kaos kaki", "-"));
        assert_ne!(a, teks_barang("PDU Perbekel", "Pakaian lengkap"));
        assert_ne!(teks_barang("Pena Biru", ""), teks_barang("Pena", "Biru"));
    }

    #[test]
    fn kunci_tidak_bergantung_arah_tetapi_bergantung_nilai_dan_tempat() {
        let k = |sub, x, y| Kecil::baru(sub, "5.1.02", "satuan", x, y, String::new()).kunci;
        assert_eq!(k("1.1", "Eksemplar", "Exemplar"), k("1.1", "exemplar", "Eksemplar"));
        assert_ne!(k("1.1", "Eksemplar", "Exemplar"), k("1.1", "Eksemplar", "Buah"));
        assert_ne!(k("1.1", "Eksemplar", "Exemplar"), k("1.2", "Eksemplar", "Exemplar"));
    }
}
