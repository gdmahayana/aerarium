<script lang="ts">
  import JalurKegiatan from "$lib/components/JalurKegiatan.svelte";
  import { barisInduk, type Jenjang } from "$lib/rekening";
  import Modal from "$lib/components/Modal.svelte";
  import DaftarSatuan from "$lib/components/DaftarSatuan.svelte";
  import KodeShs from "$lib/components/KodeShs.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";
  import PilihKode from "$lib/components/PilihKode.svelte";
  import PilihShs from "$lib/components/PilihShs.svelte";
  import { isiDariShs, type KodeShs as Kode, type Shs, type ShsDipakai } from "$lib/shs";
  import { tanya } from "$lib/stores/confirm";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { tick, untrack } from "svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import { daftarSub } from "$lib/stores/daftar-sub.svelte";
  import { page } from "$app/stores";
  import { afterNavigate } from "$app/navigation";
  import { melebihi, terpakai, tulisPersen, type DaftarAncer } from "$lib/ancer";

  interface RincianItem {
    id: number;
    rincian_keterangan_id: number;
    uraian: string;
    spesifikasi: string | null;
    volume: number;
    satuan: string;
    koef2: number | null;
    satuan2: string | null;
    koef3: number | null;
    satuan3: string | null;
    koef4: number | null;
    satuan4: string | null;
    harga: number;
    ppn: number;
    realisasi: number;
    dikunci: boolean;
    shs_id: number | null;
    shs_kode: string | null;
    shs_uraian: string | null;
    shs_satuan: string | null;
    shs_harga: number | null;
    shs_sumber: string | null;
  }

  interface RincianKeterangan {
    id: number;
    label: string;
    items: RincianItem[];
  }

  interface RincianPengelompokan {
    id: number;
    label: string;
    jenis: string;
    sumber_dana_id: number | null;
    sumber_dana_nama: string | null;
    keteranganList: RincianKeterangan[];
  }

  interface RincianRekening {
    id: number;
    rekening_kode: string | null;
    rekening_uraian: string | null;
    jenjang: Jenjang[];
    gaji: boolean;
    pengelompokanList: RincianPengelompokan[];
  }

  const subId = $derived(Number($page.params.sid));

  // Yang datang dari halaman lain dikembalikan ke sana, juga setelah menekan Sebelumnya atau Berikutnya
  const PEMBUKA: Record<string, string> = {
    "/anggaran/kas": "Anggaran Kas",
    "/anggaran/sub/ancer-ancer": "Ancer-ancer pagu",
    "/alat/prakiraan-maju": "Prakiraan Maju",
    "/kode": "Rujukan Kode",
  };
  let pembuka = $state({ href: "/anggaran/sub", label: "Daftar sub kegiatan" });
  afterNavigate(({ from }) => {
    const label = from?.url && PEMBUKA[from.url.pathname];
    if (label) pembuka = { href: from.url.pathname + from.url.search, label };
  });

  let rekeningList = $state<RincianRekening[]>([]);
  let kodeShs = $state<Record<number, Kode>>({});
  let loading = $state(true);
  let submitting = $state(false);

  // Form rekening
  let showFormRekening = $state(false);
  let rekeningHasil = $state<[number, string, string][]>([]);
  let showRekeningAC = $state(false);
  let fRekKode = $state("");
  let fRekUraian = $state("");

  // Form pengelompokan
  let activeRekId = $state<number | null>(null);
  let showFormPg = $state(false);
  let fPgLabel = $state("");
  let fPgJenis = $state("pengelompokan");
  /** "" berarti belum diisi */
  let fPgDana = $state("");
  let editPgId = $state<number | null>(null);
  let sumberDana = $state.raw<{ id: number; kode: string; nama: string; dipakai: boolean }[]>([]);
  let cariDana = $state(false);
  // Daftar SIPD berisi ratusan sumber dana, jadi pilihannya cukup yang sudah dipakai; sisanya lewat pencarian
  const pilihanDana = $derived(
    sumberDana.length <= 20 ? sumberDana : sumberDana.filter(d => d.dipakai || String(d.id) === fPgDana),
  );

  // Form keterangan
  let activePgId = $state<number | null>(null);
  let showFormKet = $state(false);
  let fKetLabel = $state("");

  // Form item (modal)
  let showModalItem = $state(false);
  let showModalEdit = $state(false);
  let editItemId = $state<number | null>(null);
  let fEdit = $state({
    uraian: "", spesifikasi: "",
    volume: "1", satuan: "",
    koef2: "", satuan2: "",
    koef3: "", satuan3: "",
    koef4: "", satuan4: "",
    harga: "", ppn: false,
  });
  let editItemRealisasi = $state(0);
  let koefCountEdit = $state(1);
  let editRealisasiId = $state<number | null>(null);
  let fRealisasi = $state("");
  let activeKetId = $state<number | null>(null);
  let koefCount = $state(1);
  // Rekening tempat item yang sedang diisi, untuk mengurutkan SHS
  let rekeningItem = $state<RincianRekening | null>(null);
  let shsItem = $state<ShsDipakai | null>(null);
  let shsEdit = $state<ShsDipakai | null>(null);
  /** Isian yang tertimpa saat memilih SHS, belum disimpan */
  let tertimpaShs = $state<string[]>([]);
  let totalSebelumEdit = $state(0);
  let tahunAktifId = $state(0);
  let bebasShs = $state(false);
  let tahapAnggaran = $state("");
  let adaPenetapan = $state(false);
  let anggaranId = $state<number | null>(null);
  /** Hanya terisi bila perencana memakai ancer-ancer belum masuk RKA, dan sub kegiatan ini terkena */
  let ancer = $state<DaftarAncer | null>(null);
  let ancerTerpakai = $derived(terpakai(ancer?.belanja ?? []));
  let paguSub = $state(0);
  let keluaran = $state("");
  let urutanSub = $state<{ id: number; kode: string; uraian: string }[]>([]);
  let namaSub = $derived(urutanSub.find(s => s.id === subId) ?? null);
  /** Saringan di daftar sub kegiatan, selama sub kegiatan ini termasuk di dalamnya */
  let saringan = $derived(daftarSub.saringan?.kode.includes(namaSub?.kode ?? "") ? daftarSub.saringan : null);
  let urutanTampil = $derived(saringan ? urutanSub.filter(s => saringan!.kode.includes(s.kode)) : urutanSub);
  let posisiSub = $derived(urutanTampil.findIndex(s => s.id === subId));
  /** Rekening yang isinya sedang diringkas */
  let tutup = $state<Record<number, boolean>>({});
  let semuaTutup = $derived(rekeningList.length > 0 && rekeningList.every(r => tutup[r.id]));
  /** Item yang spesifikasi, kode, dan tombolnya sedang ditampilkan */
  let detail = $state<Record<number, boolean>>({});
  let semuaItem = $derived(rekeningList.flatMap(rek => rek.pengelompokanList.flatMap(p => p.keteranganList.flatMap(k => k.items.map(item => ({ item, rek }))))));
  let semuaDetail = $derived(semuaItem.length > 0 && semuaItem.every(({ item }) => detail[item.id]));
  let perluDilihat = $derived(semuaItem.filter(({ item, rek }) => catatanShs(item, rek)));
  /** Sumber dana cukup disebut sekali di atas bila semua pengelompokan memakai yang sama */
  let danaBersama = $derived.by(() => {
    const nama = new Set(rekeningList.flatMap(r => r.pengelompokanList.map(p => p.sumber_dana_nama)));
    return nama.size === 1 ? [...nama][0] : null;
  });
  let total = $derived(totalSemua());
  let lebih = $derived(total > paguSub + 0.5);
  // Realisasi berjalan sejak DPA ditetapkan, bukan baru di tahap perubahan
  let realisasiAktif = $derived(adaPenetapan || tahapAnggaran === "perubahan");
  let fItem = $state({
    uraian: "", spesifikasi: "",
    volume: "1", satuan: "",
    koef2: "", satuan2: "",
    koef3: "", satuan3: "",
    koef4: "", satuan4: "",
    harga: "", ppn: false,
  });



  function totalIsian(f: typeof fItem) {
    const v1 = parseFloat(f.volume) || 0;
    const v2 = f.koef2 ? (parseFloat(f.koef2) || 1) : 1;
    const v3 = f.koef3 ? (parseFloat(f.koef3) || 1) : 1;
    const v4 = f.koef4 ? (parseFloat(f.koef4) || 1) : 1;
    const h = parseFloat(f.harga) || 0;
    const total = v1 * v2 * v3 * v4 * h;
    return f.ppn ? total * 1.11 : total;
  }

  function koefString(item: RincianItem) {
    let parts = [item.volume + " " + item.satuan];
    if (item.koef2 && item.satuan2) parts.push(item.koef2 + " " + item.satuan2);
    if (item.koef3 && item.satuan3) parts.push(item.koef3 + " " + item.satuan3);
    if (item.koef4 && item.satuan4) parts.push(item.koef4 + " " + item.satuan4);
    return parts.join(" × ");
  }

  function totalItemCalc(item: RincianItem) {
    const v1 = item.volume;
    const v2 = item.koef2 || 1;
    const v3 = item.koef3 || 1;
    const v4 = item.koef4 || 1;
    const total = v1 * v2 * v3 * v4 * item.harga;
    return item.ppn > 0 ? total * 1.11 : total;
  }

  function totalKeterangan(ket: RincianKeterangan) {
    return ket.items.reduce((s, i) => s + totalItemCalc(i), 0);
  }

  function totalPengelompokan(pg: RincianPengelompokan) {
    return pg.keteranganList.reduce((s, k) => s + totalKeterangan(k), 0);
  }

  function totalRekening(rek: RincianRekening) {
    return rek.pengelompokanList.reduce((s, p) => s + totalPengelompokan(p), 0);
  }

  const jumlahItem = (rek: RincianRekening) =>
    rek.pengelompokanList.reduce((s, p) => s + p.keteranganList.reduce((n, k) => n + k.items.length, 0), 0);

  /** Yang perlu diperiksa pada tautan SHS sebuah item; null berarti tidak ada */
  function catatanShs(item: RincianItem, rek: RincianRekening): string | null {
    if (item.shs_id !== null && kodeShs[item.shs_id]?.resmi === false) return "SHS rencana, kodenya belum ada di SIPD";
    if (rek.gaji || bebasShs) return null;
    if (item.shs_id === null) return "Belum terhubung ke SHS";
    if (item.shs_harga && Math.abs(item.shs_harga - item.harga) >= 0.005) return "Harga berbeda dari SHS";
    return null;
  }

  /** Keterangan tunggal yang namanya sama dengan pengelompokannya digabung ke satu baris */
  const satuBaris = (pg: RincianPengelompokan) =>
    pg.keteranganList.length === 1 && pg.keteranganList[0].label.trim().toLowerCase() === pg.label.trim().toLowerCase();

  async function bukaPerluDilihat() {
    tutup = {};
    for (const { item } of perluDilihat) detail[item.id] = true;
    await tick();
    document.getElementById(`item-${perluDilihat[0]?.item.id}`)?.scrollIntoView({ block: "center" });
  }

  function totalSemua() {
    return rekeningList.reduce((s, r) => s + r.pengelompokanList.reduce((s2, p) => s2 + totalPengelompokan(p), 0), 0);
  }

  function totalRealisasiSemua() {
    return rekeningList.reduce((s, r) =>
      s + r.pengelompokanList.reduce((s2, p) =>
        s2 + p.keteranganList.reduce((s3, k) =>
          s3 + k.items.reduce((s4, i) => s4 + (i.realisasi || 0), 0), 0), 0), 0);
  }

  function persen(realisasi: number, anggaran: number) {
    if (anggaran === 0) return 0;
    return Math.min(100, Math.round((realisasi / anggaran) * 100));
  }

  function formatRp(n: number) {
    return new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0 }).format(n);
  }

  async function muat() {
    try {
      const untuk = subId;
      const h = await invoke<{ rekening: RincianRekening[]; kode_shs: Record<number, Kode> }>("get_rincian_sub", { anggaranSubKegiatanId: subId });
      if (untuk !== subId) return;
      kodeShs = h.kode_shs;
      rekeningList = h.rekening;
      await muatAncer();
    } catch(e) { toast.error(String(e)); }
  }

  async function muatAncer() {
    if (anggaranId === null) return;
    const d = await invoke<DaftarAncer>("get_ancer_ancer", { anggaranId });
    ancer = d.tahap_awal && d.pakai && d.ancer.length && d.sub.some(s => s.id === subId && s.ikut) ? d : null;
  }

  /** Ancer-ancer yang dipakai item di satu rekening; null berarti ada yang belum ditandai */
  const ancerRekening = (rek: RincianRekening) =>
    [...new Set(ancer?.belanja.find(b => b.rincian_rekening_id === rek.id)?.item.map(i => i.ancer_id) ?? [])];

  async function tandaiRekening(rek: RincianRekening, nilai: string) {
    try {
      const itemIds = rek.pengelompokanList.flatMap(p => p.keteranganList.flatMap(k => k.items.map(i => i.id)));
      await invoke("tandai_ancer_ancer", { anggaranId, itemIds, ancerId: nilai ? Number(nilai) : null });
    } catch(e) { toast.error(String(e)); }
    await muatAncer();
  }

  /** Pagu, nama, dan urutan sub kegiatan ini di anggaran. */
  async function muatInfo() {
    const ta = (await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
    if (!ta) return;
    tahunAktifId = ta.id;
    const ang = await invoke<{ id: number; tahap: string }>("get_anggaran", { tahunAnggaranId: ta.id });
    tahapAnggaran = ang.tahap;
    anggaranId = ang.id;
    sumberDana = await invoke<typeof sumberDana>("get_sumber_dana", { tahunAnggaranId: ta.id });
    await muatAncer();
    const [askList, ringk, penetapan] = await Promise.all([
      invoke<{ id: number; bebas_shs: boolean; pagu: number; keluaran: string | null; target_keluaran: string | null }[]>("get_anggaran_sub_kegiatan", { anggaranId: ang.id }),
      invoke<{ anggaran_sub_kegiatan_id: number; kode: string; uraian: string }[]>("get_ringkasan_sub_kegiatan", { anggaranId: ang.id }),
      invoke<{ jenis: string }[]>("get_penetapan", { anggaranId: ang.id }),
    ]);
    const ini = askList.find(a => a.id === subId);
    if (ini) { bebasShs = ini.bebas_shs; paguSub = ini.pagu; keluaran = [ini.keluaran, ini.target_keluaran].filter(Boolean).join(": "); }
    urutanSub = ringk.toSorted((a, b) => a.kode.localeCompare(b.kode)).map(r => ({ id: r.anggaran_sub_kegiatan_id, kode: r.kode, uraian: r.uraian }));
    adaPenetapan = penetapan.some(p => p.jenis === "DPA" || p.jenis === "DPPA");
  }

  // Tombol sebelumnya dan berikutnya memakai halaman yang sama, jadi muat ulang saat sub kegiatannya berganti
  $effect(() => {
    const id = subId;
    untrack(() => {
      loading = true;
      showFormRekening = showFormPg = showFormKet = false;
      editRealisasiId = editPgId = null;
      tutup = {};
      detail = {};
      daftarSub.terakhir = id;
      Promise.all([muat(), muatInfo()])
        .catch(e => toast.error(String(e)))
        .finally(() => { if (id === subId) loading = false; });
    });
  });

  function pilihShsItem(shs: Shs) {
    isiDariShs(fItem, shs, shsItem);
    shsItem = shs;
  }

  function pilihShsEdit(shs: Shs) {
    tertimpaShs = isiDariShs(fEdit, shs, shsEdit);
    shsEdit = shs;
  }

  async function tambahRekening() {
    if (!fRekKode || !fRekUraian) return;
    submitting = true;
    try {
      const rekId = await invoke<number>("cari_atau_buat_rekening", { kode: fRekKode, uraian: fRekUraian });
      const id = await invoke<number>("tambah_rincian_rekening", { input: { anggaran_sub_kegiatan_id: subId, rekening_id: rekId } });
      fPgLabel = fRekUraian; fRekKode = ""; fRekUraian = ""; showFormRekening = false;
      await muat();
      // Item baru bisa diisi setelah ada pengelompokan dan keterangan, jadi langsung lanjut ke sana
      bukaFormPg(id);
    } catch(e) { toast.error(String(e)); } finally { submitting = false; }
  }

  function bukaFormPg(rekId: number) {
    activeRekId = rekId; showFormPg = true; activePgId = null; showFormKet = false; editPgId = null;
    fPgJenis = "pengelompokan";
    // Satu sub kegiatan biasanya memakai satu sumber dana, jadi mulai dari yang terakhir dipakai
    const semua = rekeningList.flatMap(r => r.pengelompokanList);
    const dana = rekeningList.find(r => r.id === rekId)?.pengelompokanList.findLast(p => p.sumber_dana_id)
      ?? semua.findLast(p => p.sumber_dana_id);
    fPgDana = String(dana?.sumber_dana_id ?? (pilihanDana.length === 1 ? pilihanDana[0].id : ""));
    tutup[rekId] = false;
  }

  function bukaFormKet(pgId: number) {
    activePgId = pgId; showFormKet = true; activeRekId = null; showFormPg = false; editPgId = null;
  }

  function bukaUbahPg(pg: RincianPengelompokan) {
    editPgId = pg.id; showFormPg = showFormKet = false;
    fPgLabel = pg.label; fPgJenis = pg.jenis; fPgDana = String(pg.sumber_dana_id ?? "");
  }

  async function simpanUbahPg() {
    if (!fPgLabel.trim() || editPgId === null) return;
    submitting = true;
    try {
      await invoke("ubah_rincian_pengelompokan", { id: editPgId, label: fPgLabel, jenis: fPgJenis, sumberDanaId: fPgDana ? Number(fPgDana) : null });
      editPgId = null; fPgLabel = "";
      await muat();
    } catch(e) { toast.error(String(e)); } finally { submitting = false; }
  }

  async function cariRekening(q: string) {
    if (q.length < 2) { rekeningHasil = []; showRekeningAC = false; return; }
    try {
      rekeningHasil = await invoke<[number, string, string][]>("cari_rekening", { query: q });
      showRekeningAC = rekeningHasil.length > 0;
    } catch(e) {}
  }

  function pilihRekening(kode: string, uraian: string) {
    fRekKode = kode;
    fRekUraian = uraian;
    showRekeningAC = false;
  }

  async function tambahPengelompokan() {
    if (!fPgLabel || !activeRekId) return;
    submitting = true;
    try {
      const id = await invoke<number>("tambah_rincian_pengelompokan", { input: { rincian_rekening_id: activeRekId, label: fPgLabel, jenis: fPgJenis, sumber_dana_id: fPgDana ? Number(fPgDana) : null } });
      fKetLabel = fPgLabel; fPgLabel = ""; showFormPg = false;
      await muat();
      bukaFormKet(id);
    } catch(e) { toast.error(String(e)); } finally { submitting = false; }
  }

  async function tambahKeterangan() {
    if (!fKetLabel || !activePgId) return;
    submitting = true;
    try {
      const id = await invoke<number>("tambah_rincian_keterangan", { input: { rincian_pengelompokan_id: activePgId, label: fKetLabel } });
      fKetLabel = ""; showFormKet = false;
      await muat();
      const rek = rekeningList.find(r => r.pengelompokanList.some(p => p.keteranganList.some(k => k.id === id)));
      if (rek) bukaModalItem(id, rek);
    } catch(e) { toast.error(String(e)); } finally { submitting = false; }
  }

  function bukaModalItem(ketId: number, rek: RincianRekening) {
    activeKetId = ketId;
    rekeningItem = rek;
    koefCount = 1;
    shsItem = null;
    fItem = { uraian: "", spesifikasi: "", volume: "1", satuan: "", koef2: "", satuan2: "", koef3: "", satuan3: "", koef4: "", satuan4: "", harga: "", ppn: false };
    showModalItem = true;
  }

  async function simpanItem() {
    if (!fItem.uraian || !fItem.satuan || !fItem.harga || !activeKetId) return;
    submitting = true;
    try {
      await invoke("tambah_rincian_item", {
        input: {
          rincian_keterangan_id: activeKetId,
          shs_id: shsItem?.id ?? null,
          uraian: fItem.uraian,
          spesifikasi: fItem.spesifikasi || null,
          volume: Number.isFinite(parseFloat(fItem.volume)) ? parseFloat(fItem.volume) : 1,
          satuan: fItem.satuan,
          koef2: fItem.koef2 ? parseFloat(fItem.koef2) : null,
          satuan2: fItem.satuan2 || null,
          koef3: fItem.koef3 ? parseFloat(fItem.koef3) : null,
          satuan3: fItem.satuan3 || null,
          koef4: fItem.koef4 ? parseFloat(fItem.koef4) : null,
          satuan4: fItem.satuan4 || null,
          harga: parseFloat(fItem.harga),
          ppn: fItem.ppn ? 11 : 0,
        }
      });
      showModalItem = false;
      await muat();
    } catch(e) { toast.error(String(e)); } finally { submitting = false; }
  }

  function shsDari(item: RincianItem): ShsDipakai | null {
    if (item.shs_id === null) return null;
    return {
      id: item.shs_id, kode: item.shs_kode ?? "", uraian: item.shs_uraian ?? "",
      satuan: item.shs_satuan ?? "", harga: item.shs_harga ?? 0, sumber: item.shs_sumber ?? "",
    };
  }

  function bukaEditItem(item: RincianItem, rek: RincianRekening) {
    editItemId = item.id;
    rekeningItem = rek;
    shsEdit = shsDari(item);
    tertimpaShs = [];
    totalSebelumEdit = totalItemCalc(item);
    koefCountEdit = item.koef4 ? 4 : item.koef3 ? 3 : item.koef2 ? 2 : 1;
    fEdit = {
      uraian: item.uraian,
      spesifikasi: item.spesifikasi || "",
      volume: String(item.volume),
      satuan: item.satuan,
      koef2: item.koef2 ? String(item.koef2) : "",
      satuan2: item.satuan2 || "",
      koef3: item.koef3 ? String(item.koef3) : "",
      satuan3: item.satuan3 || "",
      koef4: item.koef4 ? String(item.koef4) : "",
      satuan4: item.satuan4 || "",
      harga: String(item.harga),
      ppn: item.ppn > 0,
    };
    editItemRealisasi = item.realisasi || 0;
    showModalEdit = true;
  }

  async function simpanEditItem() {
    if (!fEdit.uraian || !fEdit.satuan || !fEdit.harga || !editItemId) return;
    submitting = true;
    try {
      await invoke("update_rincian_item", {
        id: editItemId,
        shsId: shsEdit?.id ?? null,
        uraian: fEdit.uraian,
        spesifikasi: fEdit.spesifikasi || null,
        volume: Number.isFinite(parseFloat(fEdit.volume)) ? parseFloat(fEdit.volume) : 1,
        satuan: fEdit.satuan,
        koef2: fEdit.koef2 ? parseFloat(fEdit.koef2) : null,
        satuan2: fEdit.satuan2 || null,
        koef3: fEdit.koef3 ? parseFloat(fEdit.koef3) : null,
        satuan3: fEdit.satuan3 || null,
        koef4: fEdit.koef4 ? parseFloat(fEdit.koef4) : null,
        satuan4: fEdit.satuan4 || null,
        harga: parseFloat(fEdit.harga),
        ppn: fEdit.ppn ? 11 : 0,
      });
      showModalEdit = false;
      await muat();
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function hapusRekening(id: number) {
    if (!(await tanya("Hapus rekening ini beserta semua pengelompokan, keterangan, dan item di dalamnya?"))) return;
    try { await invoke("hapus_rincian_rekening", { id }); await muat(); }
    catch(e) { toast.error(String(e)); }
  }

  async function hapusPengelompokan(id: number) {
    if (!(await tanya("Hapus pengelompokan ini beserta semua keterangan dan item di dalamnya?"))) return;
    try { await invoke("hapus_rincian_pengelompokan", { id }); await muat(); }
    catch(e) { toast.error(String(e)); }
  }

  async function hapusKeterangan(id: number) {
    if (!(await tanya("Hapus keterangan ini beserta semua itemnya?"))) return;
    try { await invoke("hapus_rincian_keterangan", { id }); await muat(); }
    catch(e) { toast.error(String(e)); }
  }

  async function hapusItem(id: number, realisasi: number) {
    if (realisasi > 0) {
      if (!(await tanya("Item ini sudah memiliki realisasi " + formatRp(realisasi) + ". Yakin ingin menghapus?", { title: "Item sudah berealisasi" }))) return;
    } else {
      if (!(await tanya("Hapus item ini?"))) return;
    }
    try { await invoke("hapus_rincian_item", { id }); await muat(); }
    catch(e) { toast.error(String(e)); }
  }

  async function simpanRealisasi(id: number) {
    try {
      await invoke("update_realisasi_item", { id, realisasi: parseFloat(fRealisasi) || 0 });
      editRealisasiId = null;
      await muat();
    } catch(e) { toast.error(String(e)); }
  }
</script>

<DaftarSatuan />

<!-- Modal Item -->
<Modal open={showModalItem} judul="Tambah Item Belanja" onclose={() => showModalItem = false}>

      <div style="display:flex; flex-direction:column; gap:14px;">
        {#if rekeningItem?.gaji}
          <div style="font-size:12px; color:var(--text-2);">Rekening gaji dan tunjangan diisi langsung, tanpa SHS.</div>
        {:else if bebasShs}
          <div style="font-size:12px; color:var(--text-2);">Sub kegiatan ini bebas SHS, jadi harganya diisi langsung.</div>
        {:else}
          <PilihShs tahunId={tahunAktifId} rekening={rekeningItem?.rekening_kode ?? null} dipakai={shsItem} onpilih={pilihShsItem} onlepas={() => shsItem = null} />
        {/if}
        <div style="border-top:1px solid var(--border); padding-top:14px;">
          <div style="font-size:12px; color:var(--text-3); margin-bottom:10px;">Terisi otomatis dari SHS, atau isi sendiri</div>
        </div>

        <!-- Komponen -->
        <div>
          <div class="label" style="margin-bottom:6px;">Komponen <span style="color:var(--accent);">*</span></div>
          <input class="input" bind:value={fItem.uraian} placeholder="Nama barang / jasa..." />
        </div>
        <div>
          <div class="label" style="margin-bottom:6px;">Spesifikasi</div>
          <input class="input" bind:value={fItem.spesifikasi} placeholder="Deskripsi teknis..." />
        </div>

        <!-- Koefisien -->
        <div style="background:var(--surface-2); border-radius:8px; padding:14px;">
          <div class="label" style="margin-bottom:10px;">Koefisien (Volume)</div>

          <!-- Koef 1 -->
          <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
            <span style="font-size:12px; color:var(--text-3); width:16px;">1</span>
            <input class="input" style="flex:1;" type="number" bind:value={fItem.volume} placeholder="Volume" />
            <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fItem.satuan} placeholder="Satuan (Kotak, Lembar...)" />
          </div>

          <!-- Koef 2 -->
          {#if koefCount >= 2}
            <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
              <span style="font-size:12px; color:var(--text-3); width:16px;">×</span>
              <input class="input" style="flex:1;" type="number" bind:value={fItem.koef2} placeholder="Volume 2" />
              <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fItem.satuan2} placeholder="Satuan 2" />
            </div>
          {/if}

          <!-- Koef 3 -->
          {#if koefCount >= 3}
            <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
              <span style="font-size:12px; color:var(--text-3); width:16px;">×</span>
              <input class="input" style="flex:1;" type="number" bind:value={fItem.koef3} placeholder="Volume 3" />
              <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fItem.satuan3} placeholder="Satuan 3" />
            </div>
          {/if}

          <!-- Koef 4 -->
          {#if koefCount >= 4}
            <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
              <span style="font-size:12px; color:var(--text-3); width:16px;">×</span>
              <input class="input" style="flex:1;" type="number" bind:value={fItem.koef4} placeholder="Volume 4" />
              <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fItem.satuan4} placeholder="Satuan 4" />
            </div>
          {/if}

          {#if koefCount < 4}
            <button class="btn btn-ghost" style="font-size:12px; margin-top:4px;" onclick={() => koefCount++}>+ Koefisien</button>
          {/if}
        </div>

        <!-- Harga -->
        <div style="display:flex; gap:12px; align-items:flex-end;">
          <div style="flex:1;">
            <div class="label" style="margin-bottom:6px;">Harga Satuan <span style="color:var(--accent);">*</span></div>
            <InputRupiah aria-label="Harga satuan" bind:value={fItem.harga} placeholder="0" />
          </div>
          <div style="padding-bottom:8px;">
            <label style="display:flex; align-items:center; gap:8px; font-size:12px; color:var(--text-2); cursor:pointer;">
              <input type="checkbox" bind:checked={fItem.ppn} />
              PPN 11%
            </label>
          </div>
        </div>

        <!-- Preview total -->
        {#if fItem.harga}
          <div style="background:var(--surface-2); border-radius:6px; padding:12px; display:flex; justify-content:space-between; align-items:center;">
            <div style="font-size:12px; color:var(--text-3);">
              {fItem.volume || 0} {fItem.satuan}
              {#if fItem.koef2} × {fItem.koef2} {fItem.satuan2}{/if}
              {#if fItem.koef3} × {fItem.koef3} {fItem.satuan3}{/if}
              {#if fItem.koef4} × {fItem.koef4} {fItem.satuan4}{/if}
              × {formatRp(parseFloat(fItem.harga) || 0)}
              {#if fItem.ppn} + PPN{/if}
            </div>
            <div style="font-size:15px; font-weight:700; color:var(--text);">
              {formatRp(totalIsian(fItem))}
            </div>
          </div>
        {/if}

        <div style="display:flex; gap:10px; padding-top:4px;">
          <button onclick={simpanItem} disabled={submitting || !fItem.uraian || !fItem.satuan || !fItem.harga} class="btn btn-primary">
            {submitting ? "Menyimpan..." : "Simpan"}
          </button>
          <button onclick={() => showModalItem = false} class="btn btn-ghost">Batal</button>
        </div>
      </div>
</Modal>

<!-- Modal Edit Item -->
<Modal open={showModalEdit} judul="Ubah Item Belanja" onclose={() => showModalEdit = false}>
      <div style="display:flex; flex-direction:column; gap:14px;">
        {#if !rekeningItem?.gaji && !bebasShs}
          <PilihShs tahunId={tahunAktifId} rekening={rekeningItem?.rekening_kode ?? null} dipakai={shsEdit} usulan={fEdit.uraian} onpilih={pilihShsEdit} onlepas={() => shsEdit = null} />
          {#if tertimpaShs.length}
            <div style="font-size:12px; color:var(--warning);">
              Mengikuti SHS yang dipilih: {tertimpaShs.join(", ")}. Batalkan bila item ini seharusnya tetap seperti semula.
            </div>
          {/if}
        {/if}
        <div>
          <div class="label" style="margin-bottom:6px;">Komponen <span style="color:var(--accent);">*</span></div>
          <input class="input" bind:value={fEdit.uraian} />
        </div>
        <div>
          <div class="label" style="margin-bottom:6px;">Spesifikasi</div>
          <input class="input" bind:value={fEdit.spesifikasi} />
        </div>
        <div style="background:var(--surface-2); border-radius:8px; padding:14px;">
          <div class="label" style="margin-bottom:10px;">Koefisien (Volume)</div>
          <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
            <span style="font-size:12px; color:var(--text-3); width:16px;">1</span>
            <input class="input" style="flex:1;" type="number" bind:value={fEdit.volume} />
            <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fEdit.satuan} />
          </div>
          {#if koefCountEdit >= 2}
            <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
              <span style="font-size:12px; color:var(--text-3); width:16px;">×</span>
              <input class="input" style="flex:1;" type="number" bind:value={fEdit.koef2} />
              <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fEdit.satuan2} />
            </div>
          {/if}
          {#if koefCountEdit >= 3}
            <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
              <span style="font-size:12px; color:var(--text-3); width:16px;">×</span>
              <input class="input" style="flex:1;" type="number" bind:value={fEdit.koef3} />
              <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fEdit.satuan3} />
            </div>
          {/if}
          {#if koefCountEdit >= 4}
            <div style="display:flex; gap:8px; margin-bottom:8px; align-items:center;">
              <span style="font-size:12px; color:var(--text-3); width:16px;">×</span>
              <input class="input" style="flex:1;" type="number" bind:value={fEdit.koef4} />
              <input class="input" style="flex:1;" list="daftar-satuan" bind:value={fEdit.satuan4} />
            </div>
          {/if}
          {#if koefCountEdit < 4}
            <button class="btn btn-ghost" style="font-size:12px; margin-top:4px;" onclick={() => koefCountEdit++}>+ Koefisien</button>
          {/if}
        </div>
        <div style="display:flex; gap:12px; align-items:flex-end;">
          <div style="flex:1;">
            <div class="label" style="margin-bottom:6px;">Harga Satuan <span style="color:var(--accent);">*</span></div>
            <InputRupiah aria-label="Harga satuan" bind:value={fEdit.harga} />
          </div>
          <div style="padding-bottom:8px;">
            <label style="display:flex; align-items:center; gap:8px; font-size:12px; color:var(--text-2); cursor:pointer;">
              <input type="checkbox" bind:checked={fEdit.ppn} />
              PPN 11%
            </label>
          </div>
        </div>
        {#if realisasiAktif && editItemRealisasi > 0}
          {@const anggaranBaru = (Number.isFinite(parseFloat(fEdit.volume)) ? parseFloat(fEdit.volume) : 1) * (parseFloat(fEdit.koef2) || 1) * (parseFloat(fEdit.koef3) || 1) * (parseFloat(fEdit.koef4) || 1) * (parseFloat(fEdit.harga) || 0) * (fEdit.ppn ? 1.11 : 1)}
          <div style="padding:10px 14px; border-radius:6px; border:1px solid {anggaranBaru < editItemRealisasi ? 'var(--warning)' : 'var(--success)'};">
            <div style="font-size:12px; font-weight:600; color:{anggaranBaru < editItemRealisasi ? 'var(--warning)' : 'var(--success)'}; margin-bottom:2px;">
              {anggaranBaru < editItemRealisasi ? 'Anggaran baru di bawah realisasi' : 'Anggaran mencukupi realisasi'}
            </div>
            <div style="font-size:12px; color:var(--text-3);">Realisasi: {formatRp(editItemRealisasi)}</div>
          </div>
        {/if}

        <div style="background:var(--surface-2); border-radius:6px; padding:12px; display:flex; justify-content:space-between; align-items:center;">
          <span style="font-size:12px; color:var(--text-2);">
            Total{#if Math.abs(totalIsian(fEdit) - totalSebelumEdit) >= 0.5}, sebelumnya {formatRp(totalSebelumEdit)}{/if}
          </span>
          <span style="font-size:15px; font-weight:700; color:var(--text);">{formatRp(totalIsian(fEdit))}</span>
        </div>

        <div style="display:flex; gap:10px; padding-top:4px;">
          <button onclick={simpanEditItem} disabled={submitting || !fEdit.uraian || !fEdit.satuan || !fEdit.harga} class="btn btn-primary">
            {submitting ? "Menyimpan..." : "Simpan perubahan"}
          </button>
          <button onclick={() => showModalEdit = false} class="btn btn-ghost">Batal</button>
        </div>
      </div>
</Modal>

<!-- Header -->
<div class="page-header">
  <div style="display:flex; justify-content:space-between; align-items:center; gap:12px;">
    <a href={pembuka.href} style="font-size:12px; color:var(--text-2); text-decoration:none;">← {pembuka.label}</a>
    {#if posisiSub >= 0}
      {@const sebelum = urutanTampil[posisiSub - 1]}
      {@const sesudah = urutanTampil[posisiSub + 1]}
      <div style="display:flex; align-items:center; gap:8px; font-size:12px; color:var(--text-2);">
        {#if sebelum}<a href="/anggaran/sub/{sebelum.id}" class="btn btn-ghost" style="font-size:12px;" title="{sebelum.kode} {sebelum.uraian}">Sebelumnya</a>{/if}
        <span>{posisiSub + 1} dari {urutanTampil.length}{saringan ? `, ${saringan.label}` : ""}</span>
        {#if sesudah}<a href="/anggaran/sub/{sesudah.id}" class="btn btn-ghost" style="font-size:12px;" title="{sesudah.kode} {sesudah.uraian}">Berikutnya</a>{/if}
      </div>
    {/if}
  </div>
  {#if namaSub}
    <JalurKegiatan kode={namaSub.kode} />
    <h2>{namaSub.uraian}</h2>
    <p style="font-size:12px;">{namaSub.kode}{keluaran ? ` · ${keluaran}` : ""}</p>
  {:else}
    <h2>Rincian Belanja</h2>
  {/if}
</div>

{#if !loading}
<div class="card ringkasan">
  <div class="isi-pagu">
    <div class="angka">
      <strong class:lebih>{formatRp(total)}</strong>
      <span>dari pagu {formatRp(paguSub)}</span>
      <span class="sisa" class:lebih>{lebih ? "melebihi" : "sisa"} {formatRp(Math.abs(paguSub - total))}</span>
      {#if realisasiAktif && totalRealisasiSemua() > 0}
        <span class="sisa">realisasi {formatRp(totalRealisasiSemua())} ({persen(totalRealisasiSemua(), total)}%)</span>
      {/if}
    </div>
    <div class="batang"><div class:lebih style="width:{paguSub > 0 ? Math.min(100, total / paguSub * 100) : 0}%;"></div></div>
  </div>
  <MenuTombol label="Buka di">
    <a href="/anggaran/sub/{subId}/sipd" class="pilihan-menu">Lihat untuk SIPD</a>
    {#if namaSub}<a href="/anggaran/kas?sub={namaSub.kode}" class="pilihan-menu">Anggaran kas</a>{/if}
    {#if rekeningList.some(r => r.gaji) || /\bgaji\b/i.test(namaSub?.uraian ?? "")}
      <a href="/alat/gaji?sub={subId}" class="pilihan-menu">Hitung gaji</a>
    {/if}
  </MenuTombol>
  <button onclick={() => { showFormRekening = !showFormRekening; }} class="btn btn-primary" style="font-size:12px;">+ Rekening</button>
</div>
{/if}


{#snippet formPg(simpan: () => void, batal: () => void)}
  <form style="display:flex; flex-wrap:wrap; gap:8px; align-items:flex-end;" onsubmit={(e) => { e.preventDefault(); simpan(); }}>
    <div style="flex:1; min-width:220px;">
      <label class="label" for="pg-label" style="display:block; margin-bottom:4px;">Pengelompokan, tanda [#] di SIPD</label>
      <input id="pg-label" class="input" bind:value={fPgLabel} placeholder="Belanja ATK, Fotocopy, dst..." autofocus />
    </div>
    <div style="width:190px;">
      <label class="label" for="pg-jenis" style="display:block; margin-bottom:4px;">Jenis</label>
      <select id="pg-jenis" class="input" bind:value={fPgJenis}>
        <option value="pengelompokan">Pengelompokan belanja</option>
        <option value="pemaketan">Paket pekerjaan</option>
      </select>
    </div>
    <div style="width:240px;">
      <label class="label" for="pg-dana" style="display:block; margin-bottom:4px;">Sumber dana</label>
      <select id="pg-dana" class="input" bind:value={() => fPgDana, (v) => { if (v === "cari") cariDana = true; else fPgDana = v; }}>
        <option value="">Belum diisi</option>
        {#each pilihanDana as d (d.id)}<option value={String(d.id)}>{d.kode === d.nama ? "" : d.kode + " "}{d.nama}</option>{/each}
        {#if pilihanDana.length < sumberDana.length}<option value="cari">Cari sumber dana lain...</option>{/if}
      </select>
    </div>
    <button disabled={submitting || !fPgLabel.trim()} class="btn btn-primary">Simpan</button>
    <button type="button" onclick={batal} class="btn btn-ghost">Batal</button>
  </form>
  {#if sumberDana.length === 0}
    <p style="font-size:12px; color:var(--text-2); margin-top:8px;">Daftar sumber dana tahun ini masih kosong. Impor dari SIPD atau tambahkan di <a href="/master-data" style="color:var(--accent);">Master Data</a>.</p>
  {/if}
{/snippet}

<PilihKode open={cariDana} judul="Pilih sumber dana" daftar={sumberDana.map(d => ({ kode: d.kode, uraian: d.nama }))}
  onpilih={(kode) => { fPgDana = String(sumberDana.find(d => d.kode === kode)?.id ?? ""); cariDana = false; }}
  onclose={() => cariDana = false} />

<!-- Form Rekening -->
{#if showFormRekening}
  <div class="card" style="padding:16px; margin-bottom:16px; max-width:900px;">
    <form style="display:flex; gap:10px; align-items:flex-end;" onsubmit={(e) => { e.preventDefault(); tambahRekening(); }}>
      <div style="flex:1; position:relative;">
        <div class="label" style="margin-bottom:6px;">Cari kode atau nama</div>
        <input class="input" aria-label="Kode rekening" bind:value={fRekKode}
          oninput={() => cariRekening(fRekKode)}
          onfocus={() => cariRekening(fRekKode)}
          onblur={() => setTimeout(() => showRekeningAC = false, 150)}
          placeholder="mis. 5.1.02 atau alat tulis" />
        {#if showRekeningAC}
          <div style="position:absolute; top:100%; left:0; width:560px; z-index:200; background:var(--surface); border:1px solid var(--border); border-radius:6px; margin-top:2px; box-shadow:0 4px 16px rgba(0,0,0,0.3); max-height:280px; overflow-y:auto;">
            {#each rekeningHasil as [, kode, uraian]}
              <button
                type="button"
                style="width:100%; text-align:left; padding:8px 12px; background:transparent; border:none; border-bottom:1px solid var(--border); cursor:pointer; display:flex; gap:12px; align-items:baseline;"
                onmousedown={() => pilihRekening(kode, uraian)}
              >
                <span style="font-size:12px; font-family:monospace; color:var(--text-3); min-width:120px;">{kode}</span>
                <span style="font-size:12px; color:var(--text);">{uraian === kode ? "(nama belum ada)" : uraian}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
      <div style="flex:1;">
        <div class="label" style="margin-bottom:6px;">Nama rekening</div>
        <input class="input" aria-label="Nama rekening" bind:value={fRekUraian} placeholder="Belanja Bahan Habis Pakai..." />
      </div>
      <button disabled={submitting || !fRekKode.trim() || !fRekUraian.trim()} class="btn btn-primary">Simpan</button>
      <button type="button" onclick={() => showFormRekening = false} class="btn btn-ghost">Batal</button>
    </form>
  </div>
{/if}

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if rekeningList.length === 0}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3); margin-bottom:8px;">Belum ada rincian belanja.</p>
    <p style="font-size:12px; color:var(--text-2); margin-bottom:16px;">Urutannya rekening, pengelompokan, keterangan, lalu item. Isian berikutnya terbuka sendiri setelah Anda menyimpan.</p>
    {#if !showFormRekening}<button class="btn btn-primary" onclick={() => showFormRekening = true}>+ Rekening</button>{/if}
  </div>
{:else}
  <div class="alat">
    <span>{rekeningList.length} rekening, {semuaItem.length} item{danaBersama ? `, ${danaBersama}` : ""}</span>
    {#if perluDilihat.length}
      <button class="teks" onclick={bukaPerluDilihat}><span class="titik"></span>{perluDilihat.length} item perlu dilihat</button>
    {/if}
    <span style="flex:1;"></span>
    <button class="teks" onclick={() => detail = semuaDetail ? {} : Object.fromEntries(semuaItem.map(({ item }) => [item.id, true]))}>{semuaDetail ? "Tutup detail item" : "Buka detail item"}</button>
    <button class="teks" onclick={() => tutup = semuaTutup ? {} : Object.fromEntries(rekeningList.map(r => [r.id, true]))}>{semuaTutup ? "Buka semua rekening" : "Ringkas rekening"}</button>
  </div>
  {#each rekeningList as rek (rek.id)}
    <div class="card" style="margin-bottom:16px;">

      <!-- Header Rekening -->
      <div class="rekening" class:tutup={tutup[rek.id]}>
        <button class="lipat" aria-expanded={!tutup[rek.id]} onclick={() => tutup[rek.id] = !tutup[rek.id]} title={barisInduk(rek.jenjang.slice(0, -1))}>
          <span aria-hidden="true" class="panah">{tutup[rek.id] ? "▸" : "▾"}</span>
          <span style="min-width:0;">
            <strong>{rek.rekening_uraian}</strong>
            <span class="kode">{rek.rekening_kode}{tutup[rek.id] ? ` · ${jumlahItem(rek)} item` : ""}</span>
          </span>
        </button>
        <strong class="jumlah">{formatRp(totalRekening(rek))}</strong>
        <MenuTombol ringkas label="Tindakan rekening {rek.rekening_uraian}">
          <button class="pilihan-menu" onclick={() => { fPgLabel = ""; bukaFormPg(rek.id); }}>Tambah pengelompokan</button>
          <button class="pilihan-menu bahaya" onclick={() => hapusRekening(rek.id)}>Hapus rekening</button>
        </MenuTombol>
      </div>

      {#if ancer && jumlahItem(rek) > 0}
        {@const dipakai = ancerRekening(rek)}
        <div class="ancer">
          <label for="ancer-{rek.id}">Ancer-ancer</label>
          <select id="ancer-{rek.id}" class="input" value={dipakai.length > 1 ? "campur" : String(dipakai[0] ?? "")}
            onchange={(e) => tandaiRekening(rek, e.currentTarget.value)}>
            <option value="">Belum ditandai</option>
            {#if dipakai.length > 1}<option value="campur" disabled>Berbeda tiap item</option>{/if}
            {#each ancer.ancer as a (a.id)}<option value={String(a.id)}>{a.uraian}</option>{/each}
          </select>
          {#each ancer.ancer.filter(a => dipakai.includes(a.id)) as a (a.id)}
            {@const n = ancerTerpakai.get(a.id) ?? 0}
            <a href="/anggaran/sub/ancer-ancer" class:lebih={melebihi(n, a.pagu)}>{dipakai.length > 1 ? `${a.uraian} ` : ""}terpakai {tulisPersen(n, a.pagu)} dari {formatRp(a.pagu)}</a>
          {/each}
        </div>
      {/if}

      <!-- Form Pengelompokan -->
      {#if showFormPg && activeRekId === rek.id}
        <div style="padding:12px 20px; border-bottom:1px solid var(--border); background:var(--surface-2);">
          {@render formPg(tambahPengelompokan, () => showFormPg = false)}
        </div>
      {/if}

      {#if !tutup[rek.id]}
      {#each rek.pengelompokanList as pg (pg.id)}
        {@const gabung = satuBaris(pg)}
        <!-- Header Pengelompokan -->
        <div class="kelompok">
          <div class="nama">
            <span class="tanda" title={gabung ? "Pengelompokan dan keterangannya bernama sama" : "Pengelompokan"}>{gabung ? "[#] [-]" : "[#]"}</span>
            <strong>{pg.label}</strong>
            {#if pg.jenis === "pemaketan"}<span class="redup">Paket pekerjaan</span>{/if}
            {#if !danaBersama}<span class="redup">{pg.sumber_dana_nama ?? "sumber dana belum diisi"}</span>{/if}
          </div>
          {#if gabung}<button class="teks" onclick={() => bukaModalItem(pg.keteranganList[0].id, rek)}>+ Item</button>{/if}
          {#if rek.pengelompokanList.length > 1}<span class="jumlah redup">{formatRp(totalPengelompokan(pg))}</span>{/if}
          <MenuTombol ringkas label="Tindakan pengelompokan {pg.label}">
            <button class="pilihan-menu" onclick={() => { fKetLabel = ""; bukaFormKet(pg.id); }}>Tambah keterangan</button>
            <button class="pilihan-menu" onclick={() => bukaUbahPg(pg)}>Ubah nama atau sumber dana</button>
            <button class="pilihan-menu bahaya" onclick={() => hapusPengelompokan(pg.id)}>Hapus pengelompokan</button>
          </MenuTombol>
        </div>

        {#if editPgId === pg.id}
          <div style="padding:12px 20px; border-bottom:1px solid var(--border); background:var(--surface-2);">
            {@render formPg(simpanUbahPg, () => editPgId = null)}
          </div>
        {/if}

        <!-- Form Keterangan -->
        {#if showFormKet && activePgId === pg.id}
          <div style="padding:10px 20px 10px 44px; border-bottom:1px solid var(--border); background:var(--surface-2);">
            <form style="display:flex; gap:8px; align-items:flex-end;" onsubmit={(e) => { e.preventDefault(); tambahKeterangan(); }}>
              <div style="flex:1;">
                <div class="label" style="margin-bottom:4px;">Keterangan, tanda [-] di SIPD</div>
                <input class="input" aria-label="Keterangan" bind:value={fKetLabel} placeholder="Alat Tulis Kantor, Transport, dst..." autofocus />
              </div>
              <button disabled={submitting || !fKetLabel.trim()} class="btn btn-primary">Simpan</button>
              <button type="button" onclick={() => showFormKet = false} class="btn btn-ghost">Batal</button>
            </form>
          </div>
        {/if}

        {#each pg.keteranganList as ket}
          <!-- Header Keterangan -->
          {#if !gabung}
            <div class="kelompok keterangan">
              <div class="nama"><span class="tanda" title="Keterangan">[-]</span><span>{ket.label}</span></div>
              <button class="teks" onclick={() => bukaModalItem(ket.id, rek)}>+ Item</button>
              {#if pg.keteranganList.length > 1}<span class="jumlah redup">{formatRp(totalKeterangan(ket))}</span>{/if}
              <MenuTombol ringkas label="Tindakan keterangan {ket.label}">
                <button class="pilihan-menu bahaya" onclick={() => hapusKeterangan(ket.id)}>Hapus keterangan</button>
              </MenuTombol>
            </div>
          {/if}

          <!-- Item List -->
          {#each ket.items as item (item.id)}
            {@const catatan = catatanShs(item, rek)}
            {@const spesifikasi = item.spesifikasi && item.spesifikasi !== "-" ? item.spesifikasi : ""}
            <div class="item" class:buka={detail[item.id]} id="item-{item.id}">
              <div class="baris">
                <button class="utama" aria-expanded={!!detail[item.id]} onclick={() => detail[item.id] = !detail[item.id]}>
                  <span class="uraian">
                    {#if catatan}<span class="titik" role="img" aria-label={catatan} title={catatan}></span>{/if}{item.uraian}
                    {#if spesifikasi && !detail[item.id]}<span class="redup">{spesifikasi}</span>{/if}
                  </span>
                  <span class="hitungan">{koefString(item)} × {formatRp(item.harga)}{item.ppn > 0 ? " + PPN" : ""}</span>
                  <span class="jumlah">{formatRp(totalItemCalc(item))}</span>
                </button>
                <!-- Realisasi — hanya DPA/DPPA -->
                {#if realisasiAktif}
                  {#if editRealisasiId === item.id}
                    <InputRupiah
                      aria-label="Realisasi" style="width:170px; font-size:12px;"
                      bind:value={fRealisasi}
                      onkeydown={(e) => { if (e.key === 'Enter') simpanRealisasi(item.id); if (e.key === 'Escape') editRealisasiId = null; }}
                      autofocus
                    />
                    <button onclick={() => simpanRealisasi(item.id)} class="btn btn-primary" style="font-size:12px;">Simpan</button>
                    <button onclick={() => editRealisasiId = null} class="btn btn-ghost" style="font-size:12px;">Batal</button>
                  {:else}
                    <button class="teks realisasi" class:terisi={item.realisasi > 0} title="Klik untuk mengisi realisasi"
                      onclick={() => { editRealisasiId = item.id; fRealisasi = String(item.realisasi || 0); }}
                    >{item.realisasi > 0 ? `Realisasi ${formatRp(item.realisasi)}` : "Isi realisasi"}</button>
                  {/if}
                {/if}
              </div>
              {#if detail[item.id]}
                <div class="detail">
                  <div style="flex:1; min-width:0;">
                    {#if spesifikasi}<div>{spesifikasi}</div>{/if}
                    {#if item.shs_id !== null && kodeShs[item.shs_id]}<KodeShs shs={kodeShs[item.shs_id]} />{/if}
                    {#if catatan && kodeShs[item.shs_id ?? -1]?.resmi !== false}
                      <div style="color:var(--warning);">{catatan}{item.shs_id !== null ? `: ${formatRp(item.shs_harga ?? 0)} / ${item.shs_satuan}` : ""}</div>
                    {/if}
                  </div>
                  <button onclick={() => bukaEditItem(item, rek)} class="btn btn-ghost" style="font-size:12px;">{rek.gaji || bebasShs ? "Ubah" : item.shs_id === null ? "Ubah / pilih SHS" : "Ubah / ganti SHS"}</button>
                  <button onclick={() => hapusItem(item.id, item.realisasi)} class="btn btn-ghost" style="font-size:12px;">Hapus</button>
                </div>
              {/if}
            </div>
          {/each}
        {:else}
          {#if !(showFormKet && activePgId === pg.id)}<p class="kosong">Belum ada keterangan. Pilih "Tambah keterangan" di menu ⋯ untuk mulai mengisi item.</p>{/if}
        {/each}
      {:else}
        {#if !(showFormPg && activeRekId === rek.id)}<p class="kosong">Belum ada pengelompokan. Pilih "Tambah pengelompokan" di menu ⋯ untuk mulai mengisi item.</p>{/if}
      {/each}
      {/if}
    </div>
  {/each}
{/if}

<style>
  .ringkasan {
    /* <main> berjarak atas 24px */
    position: sticky; top: -24px; z-index: 10; display: flex; flex-wrap: wrap; align-items: center; gap: 24px;
    margin-bottom: 16px; padding: 14px 16px; box-shadow: 0 6px 16px #0002;
  }
  .lipat {
    display: flex; flex: 1; align-items: baseline; gap: 10px; min-width: 0; padding: 0; border: none;
    background: none; color: inherit; font: inherit; text-align: left; cursor: pointer;
  }
  .lebih { color: var(--danger) !important; }
  .isi-pagu { flex: 1; min-width: 280px; }
  .angka { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 10px; font-size: 13px; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .angka strong { font-size: 17px; color: var(--text); }
  .angka .sisa { margin-left: auto; }
  .batang { height: 4px; margin-top: 8px; border-radius: 2px; background: var(--surface-2); overflow: hidden; }
  .batang div { height: 100%; border-radius: 2px; background: var(--accent); }
  .batang .lebih { background: var(--danger); }

  .alat { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 18px; margin-bottom: 12px; font-size: 12px; color: var(--text-2); }
  .teks {
    padding: 2px 0; border: none; background: none; color: var(--accent); white-space: nowrap;
    font: inherit; font-size: 12px; font-weight: 600; cursor: pointer;
  }
  .teks:hover { text-decoration: underline; }
  .titik { display: inline-block; width: 7px; height: 7px; margin-right: 8px; border-radius: 50%; background: var(--warning); vertical-align: 1px; }
  .redup { color: var(--text-2); font-weight: 400; }
  .jumlah { white-space: nowrap; text-align: right; font-variant-numeric: tabular-nums; }

  .rekening { display: flex; align-items: center; gap: 14px; padding: 12px 12px 12px 20px; border-radius: 8px 8px 0 0; background: var(--surface-2); font-size: 14px; }
  .rekening.tutup { border-radius: 8px; }
  .rekening .panah { color: var(--text-2); }
  .rekening .kode { margin-left: 8px; font-size: 12px; color: var(--text-2); white-space: nowrap; }
  .kelompok { display: flex; align-items: center; gap: 14px; padding: 12px 12px 4px 20px; font-size: 12px; }
  .kelompok .nama { display: flex; flex: 1; flex-wrap: wrap; align-items: baseline; gap: 2px 8px; min-width: 0; }
  .kelompok.keterangan { padding-top: 6px; padding-left: 40px; color: var(--text-2); }
  .tanda { font-size:12px; color: var(--text-3); }

  .item { margin: 0 8px; border-radius: 6px; }
  .item:last-child { margin-bottom: 8px; }
  .item:hover, .item.buka { background: var(--surface-2); }
  .baris { display: flex; align-items: center; gap: 10px; padding-right: 48px; }
  .utama {
    display: grid; flex: 1; grid-template-columns: minmax(0, 1fr) minmax(0, 300px) 120px; align-items: baseline; gap: 16px;
    min-width: 0; padding: 8px 0 8px 32px; border: none; background: none; color: var(--text); font: inherit; font-size: 13px; text-align: left; cursor: pointer;
  }
  .uraian { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .uraian .redup { margin-left: 8px; font-size: 12px; }
  .buka .uraian { white-space: normal; }
  .hitungan { font-size: 12px; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .realisasi { min-width: 130px; text-align: right; }
  .realisasi.terisi { color: var(--success); }
  .detail { display: flex; align-items: flex-end; gap: 8px; padding: 0 48px 12px 32px; font-size: 12px; color: var(--text-2); }
  .ancer { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; padding: 8px 20px; border-bottom: 1px solid var(--border); font-size: 12px; color: var(--text-2); }
  .ancer .input { width: 300px; padding-top: 4px; padding-bottom: 4px; font-size: 12px; }
  .ancer .lebih { color: var(--warning); }
  .kosong { padding: 12px 20px; font-size: 12px; color: var(--text-2); }
</style>
