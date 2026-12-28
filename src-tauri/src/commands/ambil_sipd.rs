//! Ambil isi SIPD ke rencana, per item yang dipilih.
//!
//! Kebalikan dari lembar input: dipakai saat orang lain sudah mengubahnya langsung di SIPD.
//! Hanya isian yang berbeda yang diganti, sehingga id item, realisasi, dan jenis kelompoknya
//! tetap. Keadaan sebelum dan sesudahnya direkam. Pagu tidak ikut diubah.

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::anggap_sama::rapat as kunci;
use super::bandingkan::Sumber;
use super::cocokkan_sipd::{cocokkan, Baris, ItemCocok, Status};
use super::impor_rincian::{sumber_dana_id, HasilImporRincian};
use super::nomenklatur::kunci_kode;
use super::tautan_shs::{self, DaftarShs};
use super::{rekening, ruang_kerja};

type Hasil<T> = Result<T, String>;

fn e(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug, Default, Serialize)]
pub struct HasilAmbil {
    pub diubah: usize,
    pub ditambah: usize,
    pub dihapus: usize,
    /// Rekam sebelum dan sesudahnya, untuk dibandingkan
    pub rekam_sebelum: i64,
    pub rekam_sesudah: i64,
    pub pagu: f64,
    pub total: f64,
}

/// Samakan item rencana yang dipilih dengan ekspor SIPD `unggahan_id`. `pilihan` berisi kunci
/// dari hasil pencocokan. Semuanya masuk, atau tidak satu pun.
pub fn ambil(conn: &Connection, anggaran_id: i64, unggahan_id: i64, pilihan: &[String]) -> Hasil<HasilAmbil> {
    if pilihan.is_empty() {
        return Err("Belum ada item yang dipilih".into());
    }
    let tx = conn.unchecked_transaction().map_err(e)?;
    let cocok = cocokkan(&tx, &Sumber::Sekarang { anggaran_id }, None)?;
    let berubah = || "Rencana atau ekspornya sudah berubah sejak daftar ini dibuka. Buka ulang halaman ini.".to_string();
    let sub = cocok
        .sub_kegiatan
        .iter()
        .find(|s| s.unggahan.as_ref().is_some_and(|u| u.id == unggahan_id))
        .ok_or_else(berubah)?;
    let pilihan: HashSet<&str> = pilihan.iter().map(String::as_str).collect();
    let item: Vec<&ItemCocok> =
        sub.item.iter().filter(|i| i.status != Status::Selesai && pilihan.contains(i.kunci.as_str())).collect();
    if item.len() != pilihan.len() {
        return Err(berubah());
    }
    let ask_id = cari_sub(&tx, anggaran_id, &sub.kode)?
        .ok_or_else(|| format!("Sub kegiatan {} belum ada di rencana. Tambahkan dulu di halaman Anggaran.", sub.kode))?;
    let tahun_id: i64 = tx
        .query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))
        .map_err(e)?;

    let mut hasil = HasilAmbil {
        rekam_sebelum: ruang_kerja::amankan(&tx, anggaran_id, &format!("Sebelum mengambil dari SIPD: {}", sub.kode))?,
        ..Default::default()
    };
    let penulis = Penulis { conn: &tx, ask_id, tahun_id, shs: DaftarShs::muat(&tx, tahun_id).map_err(e)? };
    for i in item {
        match (i.id_rencana, &i.isi_sipd) {
            (Some(id), Some(s)) => {
                penulis.ubah(id, i, s)?;
                hasil.diubah += 1;
            }
            (Some(id), None) => {
                penulis.hapus(id, &i.uraian)?;
                hasil.dihapus += 1;
            }
            (None, Some(s)) => {
                penulis.tambah(s)?;
                hasil.ditambah += 1;
            }
            (None, None) => return Err(berubah()),
        }
    }
    tautan_shs::cocokkan(&tx, anggaran_id).map_err(e)?;

    let jumlah: Vec<String> = [(hasil.diubah, "diubah"), (hasil.ditambah, "ditambah"), (hasil.dihapus, "dihapus")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, kata)| format!("{n} {kata}"))
        .collect();
    let waktu = sub.unggahan.as_ref().map(|u| u.waktu_ekspor.replace('T', " ")).unwrap_or_default();
    let pesan = format!("Ambil dari SIPD: {} (ekspor {waktu}), {}", sub.kode, jumlah.join(", "));
    hasil.rekam_sesudah = ruang_kerja::amankan(&tx, anggaran_id, &pesan)?;
    let isi = ruang_kerja::baca_isi(&tx, anggaran_id)?;
    if let Some(s) = isi.sub_kegiatan.iter().find(|s| s.id == ask_id) {
        (hasil.pagu, hasil.total) = (s.pagu, s.total_rincian);
    }
    tx.commit().map_err(e)?;
    Ok(hasil)
}

/// Kode di SIPD bisa berbeda penulisannya (0001 dan 01).
fn cari_sub(conn: &Connection, anggaran_id: i64, kode: &str) -> Hasil<Option<i64>> {
    let daftar = conn
        .prepare("SELECT ask.id, m.kode FROM anggaran_sub_kegiatan ask
                  JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id WHERE ask.anggaran_id = ?1")
        .and_then(|mut s| s.query_map([anggaran_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, String)>>>())
        .map_err(e)?;
    Ok(daftar.into_iter().find(|(_, k)| kunci_kode(k) == kunci_kode(kode)).map(|(id, _)| id))
}

/// Tempat sebuah item, dari keterangan sampai rekeningnya.
struct Letak {
    keterangan: i64,
    kelompok: i64,
    rekening: i64,
    jenis: String,
    sumber_dana: Option<i64>,
    label_kelompok: String,
    label_keterangan: String,
}

struct Penulis<'a> {
    conn: &'a Connection,
    ask_id: i64,
    tahun_id: i64,
    shs: DaftarShs,
}

impl Penulis<'_> {
    fn sumber_dana(&self, nama: &str) -> Hasil<Option<i64>> {
        sumber_dana_id(self.conn, self.tahun_id, nama, &mut HasilImporRincian::default()).map_err(e)
    }

    fn cari_shs(&self, s: &Baris, uraian: &str, spesifikasi: &str) -> Option<i64> {
        let satuan: Vec<&str> = s.koef.iter().map(|k| k.1.as_str()).collect();
        self.shs.cari(uraian, spesifikasi, &satuan, s.harga, &s.kode_rekening, false)
    }

    fn letak(&self, item_id: i64) -> Hasil<Letak> {
        self.conn
            .query_row(
                "SELECT rk.id, rp.id, rp.rincian_rekening_id, rp.jenis, rp.sumber_dana_id, rp.label, rk.label
                 FROM rincian_item ri JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
                 JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id WHERE ri.id = ?1",
                [item_id],
                |r| Ok(Letak {
                    keterangan: r.get(0)?, kelompok: r.get(1)?, rekening: r.get(2)?, jenis: r.get(3)?,
                    sumber_dana: r.get(4)?, label_kelompok: r.get(5)?, label_keterangan: r.get(6)?,
                }),
            )
            .map_err(e)
    }

    /// Realisasi adalah kejadian nyata, jadi rencananya tidak boleh lebih kecil.
    fn periksa_boleh(&self, id: i64, uraian: &str, total_baru: f64) -> Hasil<()> {
        let (realisasi, dikunci): (f64, bool) = self.conn
            .query_row("SELECT realisasi, dikunci FROM rincian_item WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(e)?;
        if dikunci {
            return Err(format!("\"{uraian}\" terkunci. Lepas centangnya, lalu ulangi."));
        }
        if realisasi > 0.0 && total_baru + 0.5 < realisasi {
            return Err(format!("\"{uraian}\" sudah punya realisasi yang lebih besar dari isi SIPD. Lepas centangnya, lalu ulangi."));
        }
        Ok(())
    }

    fn ubah(&self, id: i64, i: &ItemCocok, s: &Baris) -> Hasil<()> {
        self.periksa_boleh(id, &i.uraian, s.total)?;
        let beda = |isian: &str| i.beda.iter().any(|b| b.isian == isian);
        if beda("Koefisien") {
            let koef = |n: usize| s.koef.get(n).map(|k| k.0);
            let satuan = |n: usize| s.koef.get(n).map(|k| k.1.as_str());
            self.conn.execute(
                "UPDATE rincian_item SET volume = ?2, satuan = ?3, koef2 = ?4, satuan2 = ?5, koef3 = ?6, satuan3 = ?7,
                    koef4 = ?8, satuan4 = ?9 WHERE id = ?1",
                params![id, koef(0), satuan(0), koef(1), satuan(1), koef(2), satuan(2), koef(3), satuan(3)],
            ).map_err(e)?;
        }
        if beda("Harga") || beda("PPN") {
            self.conn.execute("UPDATE rincian_item SET harga = ?2, ppn = ?3 WHERE id = ?1", params![id, s.harga, s.ppn]).map_err(e)?;
        }
        let uraian = if beda("Uraian") { &s.uraian } else { &i.uraian };
        let spesifikasi = if beda("Spesifikasi") { &s.spesifikasi } else { &i.spesifikasi };
        let ganti_barang = beda("Uraian") || beda("Spesifikasi");
        if ganti_barang {
            self.conn.execute(
                "UPDATE rincian_item SET uraian = ?2, spesifikasi = NULLIF(?3, '') WHERE id = ?1",
                params![id, uraian, spesifikasi],
            ).map_err(e)?;
        }
        if ganti_barang || beda("Harga") {
            // Barang lain tidak boleh tetap tertaut ke SHS lama. Bila hanya harganya yang berganti,
            // tautan lama dipertahankan selama tidak ada SHS yang lebih tepat
            self.conn.execute(
                "UPDATE rincian_item SET shs_id = CASE WHEN ?3 THEN ?2 ELSE COALESCE(?2, shs_id) END WHERE id = ?1",
                params![id, self.cari_shs(s, uraian, spesifikasi), ganti_barang],
            ).map_err(e)?;
        }
        if beda("Sumber dana") || beda("Kelompok") || beda("Keterangan") {
            let asal = self.letak(id)?;
            let dana = if beda("Sumber dana") { self.sumber_dana(&s.sumber_dana)? } else { asal.sumber_dana };
            let kelompok = if beda("Kelompok") { &s.kelompok } else { &asal.label_kelompok };
            let keterangan = if beda("Keterangan") { &s.keterangan } else { &asal.label_keterangan };
            let tujuan = self.tempat(asal.rekening, kelompok, Some(&asal.jenis), dana, keterangan)?;
            self.conn.execute(
                "UPDATE rincian_item SET rincian_keterangan_id = ?2,
                    urutan = (SELECT COALESCE(MAX(urutan), -1) + 1 FROM rincian_item WHERE rincian_keterangan_id = ?2) WHERE id = ?1",
                [id, tujuan],
            ).map_err(e)?;
            self.buang_yang_kosong(&asal)?;
        }
        Ok(())
    }

    fn hapus(&self, id: i64, uraian: &str) -> Hasil<()> {
        self.periksa_boleh(id, uraian, 0.0)?;
        let asal = self.letak(id)?;
        self.conn.execute("DELETE FROM rincian_item WHERE id = ?1", [id]).map_err(e)?;
        self.buang_yang_kosong(&asal)
    }

    fn tambah(&self, s: &Baris) -> Hasil<()> {
        let (rekening_id, _, _) = rekening::simpan(self.conn, &s.kode_rekening, &s.uraian_rekening).map_err(e)?;
        let ada = self.conn
            .query_row(
                "SELECT id FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1 AND rekening_id = ?2 ORDER BY id LIMIT 1",
                [self.ask_id, rekening_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(e)?;
        let rr_id = match ada {
            Some(id) => id,
            None => self.sisip(
                "INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id, urutan)
                 SELECT ?1, ?2, COALESCE(MAX(urutan), -1) + 1 FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1",
                params![self.ask_id, rekening_id],
            )?,
        };
        let tujuan = self.tempat(rr_id, &s.kelompok, None, self.sumber_dana(&s.sumber_dana)?, &s.keterangan)?;
        let koef = |n: usize| s.koef.get(n).map(|k| k.0);
        let satuan = |n: usize| s.koef.get(n).map(|k| k.1.as_str());
        self.sisip(
            "INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, spesifikasi, volume, satuan,
                koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, urutan)
             SELECT ?1, ?2, ?3, NULLIF(?4, ''), ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, COALESCE(MAX(urutan), -1) + 1
             FROM rincian_item WHERE rincian_keterangan_id = ?1",
            params![
                tujuan, self.cari_shs(s, &s.uraian, &s.spesifikasi), s.uraian, s.spesifikasi, koef(0), satuan(0),
                koef(1), satuan(1), koef(2), satuan(2), koef(3), satuan(3), s.harga, s.ppn
            ],
        )?;
        Ok(())
    }

    fn sisip(&self, sql: &str, isian: impl rusqlite::Params) -> Hasil<i64> {
        self.conn.execute(sql, isian).map_err(e)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Keterangan di kelompok bernama dan bersumber dana sama, dibuat bila belum ada. `jenis`:
    /// jenis kelompok asalnya, karena ekspor SIPD tidak menyebutkannya.
    fn tempat(&self, rr_id: i64, kelompok: &str, jenis: Option<&str>, dana: Option<i64>, keterangan: &str) -> Hasil<i64> {
        let cari = |sql: &str, induk: i64, label: &str, dana: Option<i64>| -> Hasil<Option<i64>> {
            let daftar = self.conn
                .prepare(sql)
                .and_then(|mut s| {
                    s.query_map([induk], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                        .collect::<rusqlite::Result<Vec<(i64, String, Option<i64>)>>>()
                })
                .map_err(e)?;
            Ok(daftar.into_iter().find(|(_, l, d)| kunci(l) == kunci(label) && *d == dana).map(|d| d.0))
        };
        let rp_id = match cari("SELECT id, label, sumber_dana_id FROM rincian_pengelompokan WHERE rincian_rekening_id = ?1 ORDER BY urutan, id", rr_id, kelompok, dana)? {
            Some(id) => id,
            None => self.sisip(
                "INSERT INTO rincian_pengelompokan (rincian_rekening_id, label, jenis, sumber_dana_id, urutan)
                 SELECT ?1, ?2, ?3, ?4, COALESCE(MAX(urutan), -1) + 1 FROM rincian_pengelompokan WHERE rincian_rekening_id = ?1",
                params![rr_id, kelompok, jenis.unwrap_or("pengelompokan"), dana],
            )?,
        };
        match cari("SELECT id, label, NULL FROM rincian_keterangan WHERE rincian_pengelompokan_id = ?1 ORDER BY urutan, id", rp_id, keterangan, None)? {
            Some(id) => Ok(id),
            None => self.sisip(
                "INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label, urutan)
                 SELECT ?1, ?2, COALESCE(MAX(urutan), -1) + 1 FROM rincian_keterangan WHERE rincian_pengelompokan_id = ?1",
                params![rp_id, keterangan],
            ),
        }
    }

    fn buang_yang_kosong(&self, asal: &Letak) -> Hasil<()> {
        for (tabel, anak, induk, id) in [
            ("rincian_keterangan", "rincian_item", "rincian_keterangan_id", asal.keterangan),
            ("rincian_pengelompokan", "rincian_keterangan", "rincian_pengelompokan_id", asal.kelompok),
            ("rincian_rekening", "rincian_pengelompokan", "rincian_rekening_id", asal.rekening),
        ] {
            self.conn
                .execute(&format!("DELETE FROM {tabel} WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM {anak} WHERE {induk} = ?1)"), [id])
                .map_err(e)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::cocokkan_sipd::tests::{cocok, db, unggah};
    use super::super::ekspor_sipd::tests::contoh;
    use super::super::terapkan;
    use super::*;

    /// Kunci item yang belum sama di sub A, disaring menurut uraiannya.
    fn perlu(conn: &Connection, uraian: &[&str]) -> (i64, Vec<String>) {
        let sub = cocok(conn).sub_kegiatan.remove(0);
        let kunci = sub.item.iter()
            .filter(|i| i.status != Status::Selesai && (uraian.is_empty() || uraian.contains(&i.uraian.as_str())))
            .map(|i| i.kunci.clone())
            .collect();
        (sub.unggahan.unwrap().id, kunci)
    }

    fn sisa(conn: &Connection) -> usize {
        perlu(conn, &[]).1.len()
    }

    /// Lima macam perbedaan: koefisien, letak, uraian, hanya di rencana, dan hanya di SIPD.
    fn berbeda(conn: &Connection) {
        unggah(conn, &format!("ambil-{:?}", std::thread::current().id()), "2030-01-02T10:00", &contoh()).unwrap();
        conn.execute_batch("
            UPDATE rincian_item SET volume = 9 WHERE id = 3;
            UPDATE rincian_pengelompokan SET sumber_dana_id = 2, jenis = 'pemaketan' WHERE id = 1;
            UPDATE rincian_item SET uraian = 'Pelatih senam' WHERE id = 5;
            DELETE FROM rincian_item WHERE id = 2;
            INSERT INTO rekening (id, kode, uraian, level) VALUES (9, '5.1.03', 'Lain', 3);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (9, 1, 9);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (9, 9, 'x');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (9, 9, 'x');
            INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, harga) VALUES (9, 9, 'Map', 'Buah', 1, 10);
        ").unwrap();
    }

    #[test]
    fn semua_diambil_menjadi_sama_dengan_sipd_dan_tercatat() {
        let conn = db();
        berbeda(&conn);
        let (unggahan, kunci) = perlu(&conn, &[]);
        assert_eq!(kunci.len(), 5);
        let h = ambil(&conn, 1, unggahan, &kunci).unwrap();
        assert_eq!((h.diubah, h.ditambah, h.dihapus, h.total), (3, 1, 1, 10_775.0));
        assert_eq!(sisa(&conn), 0);

        let sub = ruang_kerja::baca_isi(&conn, 1).unwrap().sub_kegiatan.remove(0);
        // Id dan jenis kelompok tetap, rekening yang menjadi kosong dibuang
        assert!([1, 3, 4, 5].iter().all(|id| sub.semua_item().any(|i| i.id == *id)));
        assert_eq!(sub.rekening[0].pengelompokan[0].jenis, "pemaketan");
        assert_eq!(sub.rekening[0].pengelompokan.len(), 1);
        assert_eq!(sub.rekening.len(), 2);

        let pesan = |id| ruang_kerja::rekam_by_id(&conn, id).unwrap().0.pesan.unwrap();
        assert!(pesan(h.rekam_sebelum).starts_with("Sebelum mengambil dari SIPD"));
        assert!(pesan(h.rekam_sesudah).ends_with("(ekspor 2030-01-02 10:00), 3 diubah, 1 ditambah, 1 dihapus"));
        ruang_kerja::pulihkan_rekam(&conn, h.rekam_sebelum).unwrap();
        assert_eq!(sisa(&conn), 5);
    }

    #[test]
    fn yang_tidak_dipilih_tetap() {
        let conn = db();
        berbeda(&conn);
        let (unggahan, kunci) = perlu(&conn, &["Pena"]);
        let h = ambil(&conn, 1, unggahan, &kunci).unwrap();
        assert_eq!((h.diubah, h.ditambah, h.dihapus, sisa(&conn)), (1, 0, 0, 4));
        // Daftar lama tidak bisa dipakai lagi
        assert!(ambil(&conn, 1, unggahan, &kunci).unwrap_err().contains("Buka ulang"));
        assert!(ambil(&conn, 1, unggahan, &[]).is_err());
    }

    #[test]
    fn realisasi_dan_kunci_menahan_semuanya() {
        let conn = db();
        berbeda(&conn);
        let (unggahan, kunci) = perlu(&conn, &[]);
        let sebelum = ruang_kerja::baca_isi(&conn, 1).unwrap();
        conn.execute("UPDATE rincian_item SET realisasi = 5 WHERE id = 9", []).unwrap();
        assert!(ambil(&conn, 1, unggahan, &kunci).unwrap_err().contains("realisasi"));
        conn.execute("UPDATE rincian_item SET realisasi = 0, dikunci = 1 WHERE id = 9", []).unwrap();
        assert!(ambil(&conn, 1, unggahan, &kunci).unwrap_err().contains("terkunci"));
        conn.execute("UPDATE rincian_item SET dikunci = 0 WHERE id = 9", []).unwrap();
        assert_eq!(ruang_kerja::baca_isi(&conn, 1).unwrap(), sebelum);
    }

    #[test]
    fn perbedaan_yang_dianggap_sama_tidak_ikut_diambil() {
        let conn = db();
        unggah(&conn, "ambil-anggap", "2030-01-02T10:00", &contoh()).unwrap();
        conn.execute_batch("
            UPDATE rincian_keterangan SET label = 'Honor' WHERE id = 4;
            UPDATE rincian_item SET harga = 1 WHERE id = 5;
        ").unwrap();
        let kecil = cocok(&conn).sub_kegiatan[0].item.iter().flat_map(|i| &i.beda).find_map(|b| b.kecil.clone()).unwrap();
        super::super::anggap_sama::atur(&conn, 1, &[kecil.kunci], true).unwrap();
        let (unggahan, kunci) = perlu(&conn, &[]);
        ambil(&conn, 1, unggahan, &kunci).unwrap();
        let (label, harga): (String, f64) = conn
            .query_row("SELECT k.label, i.harga FROM rincian_item i JOIN rincian_keterangan k ON k.id = i.rincian_keterangan_id WHERE i.id = 5",
                [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((label.as_str(), harga), ("Honor", 200.0));
    }

    /// Yang diambil di uji coba harus bisa sampai ke anggaran utama, juga perpindahan kelompoknya.
    #[test]
    fn hasil_di_uji_coba_bisa_diterapkan_ke_utama() {
        let conn = db();
        berbeda(&conn);
        conn.execute("UPDATE rincian_keterangan SET label = 'Honor' WHERE id = 3", []).unwrap();
        let semula = sisa(&conn);
        let uji = ruang_kerja::buat_uji_coba(&conn, 1, "SIPD", None).unwrap();
        let (unggahan, kunci) = perlu(&conn, &[]);
        ambil(&conn, 1, unggahan, &kunci).unwrap();
        assert_eq!(sisa(&conn), 0);
        ruang_kerja::pindah_uji_coba(&conn, 1, None).unwrap();
        assert_eq!(sisa(&conn), semula);

        let pilih: Vec<String> = terapkan::get_perubahan(&conn, uji).unwrap().semua().filter(|p| p.disarankan).map(|p| p.kunci.clone()).collect();
        terapkan::terapkan(&conn, uji, &pilih).unwrap();
        assert_eq!(sisa(&conn), 0);
        assert_eq!(terapkan::get_perubahan(&conn, uji).unwrap().semua().count(), 0);
    }
}
