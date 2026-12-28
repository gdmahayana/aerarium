<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { tulisAngka } from "$lib/angka";
  import { lupakanSatuan } from "./DaftarSatuan.svelte";

  interface Hasil {
    path: string;
    nama: string;
    galat: string | null;
    jenis: "nomenklatur" | "akun" | "sumber_dana" | "satuan" | null;
    tahun: number | null;
    program_baru: number;
    kegiatan_baru: number;
    baru: number;
    dilengkapi: number;
    sama: number;
    dilewati: number;
    perbedaan: { kode: string; kolom: string; lama: string; baru: string }[];
    pasangan: { id: number; kode: string; nama: string; calon: { kode: string; nama: string; akun: string }[]; pilihan: string | null }[];
    hilang: string[];
  }
  interface Opsi { path: string; timpa: boolean; semua: boolean; pasangan: Record<number, string | null> }

  let { tahunId, tahun, onselesai }: { tahunId: number; tahun: number; onselesai: () => Promise<void> } = $props();

  const JUDUL = { nomenklatur: "Nomenklatur", akun: "Akun (rekening)", sumber_dana: "Sumber dana", satuan: "Daftar satuan" };
  const BENDA = { nomenklatur: "sub kegiatan", akun: "rekening", sumber_dana: "sumber dana", satuan: "satuan" };

  let opsi = $state<Opsi[]>([]);
  let hasil = $state.raw<Hasil[]>([]);
  let sibuk = $state(false);

  const bisaDiimpor = $derived(hasil.some(h => !h.galat));

  async function pilih() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({ multiple: true, filters: [{ name: "Excel", extensions: ["xlsx"] }] });
      if (!path?.length) return;
      opsi = path.map(p => ({ path: p, timpa: false, semua: false, pasangan: {} }));
      await periksa();
    } catch (e) { toast.error(String(e)); }
  }

  async function periksa() {
    sibuk = true;
    try { hasil = await invoke<Hasil[]>("periksa_referensi_sipd", { tahunAnggaranId: tahunId, berkas: opsi }); }
    catch (e) { toast.error(String(e)); batal(); }
    finally { sibuk = false; }
  }

  function batal() { hasil = []; opsi = []; }

  async function impor() {
    sibuk = true;
    try {
      const h = (await invoke<Hasil[]>("impor_referensi_sipd", { tahunAnggaranId: tahunId, berkas: opsi })).filter(x => x.jenis);
      batal();
      lupakanSatuan();
      await onselesai();
      const baru = new Map<string, number>();
      for (const x of h) baru.set(BENDA[x.jenis!], (baru.get(BENDA[x.jenis!]) ?? 0) + x.baru);
      toast.success("Impor selesai: " + [...baru].map(([benda, n]) => `${tulisAngka(n)} ${benda} baru`).join(", "), 8000);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }
</script>

<div class="card" style="padding:16px; margin-bottom:24px; display:flex; justify-content:space-between; align-items:center; gap:24px;">
  <div>
    <div style="font-size:13px; font-weight:600;">Impor dari SIPD</div>
    <div class="ket" style="margin-top:2px;">
      Pilih hasil Unduh Excel dari menu Referensi (Perencanaan Pembangunan Daerah, Pendapatan Belanja dan Pembiayaan, Sumber Dana)
      dan Daftar Satuan di Standar Harga Satuan. Bisa beberapa berkas sekaligus.
    </div>
  </div>
  <button class="btn btn-primary" style="white-space:nowrap;" disabled={sibuk || !tahunId} onclick={pilih}>Pilih Excel SIPD</button>
</div>

{#if hasil.length > 0}
  <div class="card" style="padding:16px; margin-bottom:24px; border-color:var(--accent); font-size:13px;">
    <div style="font-weight:600;">Hasil pemeriksaan, belum ada yang disimpan</div>
    <div class="ket" style="margin-top:2px;">Data yang tidak ada di berkas tetap disimpan, dan rincian belanja tidak berubah.</div>

    {#each hasil as h, i (h.path)}
      <section>
        <div style="display:flex; gap:10px; align-items:baseline; flex-wrap:wrap;">
          <strong>{h.jenis ? JUDUL[h.jenis] : "Tidak bisa diimpor"}</strong>
          <span class="ket">{h.nama}</span>
        </div>
        {#if h.galat}
          <p style="color:var(--danger); margin-top:4px;">{h.galat}. Berkas ini dilewati.</p>
        {:else if h.jenis}
          {@const benda = BENDA[h.jenis]}
          {#if h.tahun && h.tahun !== tahun}
            <p style="color:var(--warning); margin-top:4px;">Berkas ini untuk tahun {h.tahun}, sedangkan tahun anggaran yang aktif {tahun}.{#if h.jenis !== "satuan"}{" "}Nama yang berbeda akan diganti untuk {tahun}. Ganti tahun aktif dulu bila maksudnya untuk {h.tahun}.{/if}</p>
          {/if}
          <p style="margin-top:4px; color:var(--text-2);">
            <b>{tulisAngka(h.baru)}</b> {benda} baru{#if h.kegiatan_baru || h.program_baru}{" "}(dengan {h.program_baru} program dan {h.kegiatan_baru} kegiatan baru){/if},
            {tulisAngka(h.sama)} sudah sama{#if h.dilengkapi}, {tulisAngka(h.dilengkapi)} dilengkapi{/if}{#if h.perbedaan.length}, {tulisAngka(h.perbedaan.length)} isian berbeda{/if}.
            {#if h.hilang.length}{tulisAngka(h.hilang.length)} satuan tidak ada lagi di SIPD dan dihapus dari saran isian.{/if}
          </p>

          {#if h.jenis === "nomenklatur" && (h.dilewati || opsi[i].semua)}
            <label class="centang">
              <input type="checkbox" bind:checked={opsi[i].semua} disabled={sibuk} onchange={periksa} />
              Ikutkan sub kegiatan otonomi khusus Papua dan Aceh{h.dilewati ? ` (${tulisAngka(h.dilewati)}, kode kegiatannya bukan 2.xx)` : ""}
            </label>
          {:else if h.jenis === "akun" && (h.dilewati || opsi[i].semua)}
            <label class="centang">
              <input type="checkbox" bind:checked={opsi[i].semua} disabled={sibuk} onchange={periksa} />
              Ikutkan akun pendapatan dan pembiayaan{h.dilewati ? ` (${tulisAngka(h.dilewati)})` : ""}
            </label>
          {/if}

          {#if h.pasangan.length}
            <p style="margin-top:10px;">Sumber dana yang sudah ada mendapat kode SIPD berikut. Periksa yang pilihannya lebih dari satu.</p>
            <div class="tabel" style="max-height:none;">
              <table>
                <thead><tr><th>Di Aerarium</th><th>Di SIPD</th></tr></thead>
                <tbody>
                  {#each h.pasangan as p (p.id)}
                    <tr>
                      <td>{p.nama}</td>
                      <td>
                        {#if p.calon.length}
                          <select class="input" style="font-size:12px;" aria-label="Kode SIPD untuk {p.nama}" disabled={sibuk} value={p.pilihan ?? ""}
                            onchange={(e) => { opsi[i].pasangan[p.id] = e.currentTarget.value || null; periksa(); }}>
                            {#each p.calon as c (c.kode)}<option value={c.kode}>{c.kode} {c.nama} · {c.akun}</option>{/each}
                            <option value="">Biarkan, jangan dipasangkan</option>
                          </select>
                          {#if p.calon.length > 1}<div style="font-size:12px; color:var(--warning); margin-top:4px;">Ada {p.calon.length} kode bernama sama di SIPD</div>{/if}
                        {:else}
                          <span class="ket">Tidak ada nama yang cocok, jadi dibiarkan</span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}

          {#if h.perbedaan.length}
            <div class="tabel">
              <table>
                <thead><tr><th>Kode</th><th>Kolom</th><th>Di Aerarium</th><th>Di berkas</th></tr></thead>
                <tbody>
                  {#each h.perbedaan.slice(0, 200) as p}
                    <tr><td style="white-space:nowrap;">{p.kode}</td><td>{p.kolom}</td><td>{p.lama}</td><td>{p.baru}</td></tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if h.perbedaan.length > 200}<p class="ket" style="margin-top:4px;">Tampil 200 dari {tulisAngka(h.perbedaan.length)}.</p>{/if}
            <label class="centang"><input type="checkbox" bind:checked={opsi[i].timpa} disabled={sibuk} /> Ganti isian yang berbeda dengan isi berkas, untuk tahun {tahun} saja</label>
          {/if}
        {/if}
      </section>
    {/each}

    <div style="display:flex; gap:8px; margin-top:16px;">
      <button class="btn btn-primary" disabled={sibuk || !bisaDiimpor} onclick={impor}>{sibuk ? "Memproses..." : "Impor"}</button>
      <button class="btn btn-ghost" disabled={sibuk} onclick={batal}>Batal</button>
    </div>
  </div>
{/if}

<style>
  .ket { font-size: 12px; color: var(--text-2); }
  section { margin-top: 14px; padding-top: 14px; border-top: 1px solid var(--border); }
  .centang { display: flex; gap: 8px; align-items: center; margin-top: 8px; cursor: pointer; }
  .tabel { max-height: 260px; overflow: auto; border: 1px solid var(--border); border-radius: 6px; margin-top: 8px; }
  table { width: 100%; border-collapse: collapse; font-size: 12px; }
  th { text-align: left; color: var(--text-3); }
  th, td { padding: 6px 10px; }
  tbody tr { border-top: 1px solid var(--border); }
</style>
