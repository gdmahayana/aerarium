<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";

  // Halaman ini dibuka dari Anggaran atau dari Rincian Belanja
  const kembali = $page.url.searchParams.get("dari") === "sub"
    ? { href: "/anggaran/sub", label: "Rincian Belanja" }
    : { href: "/anggaran", label: "Anggaran" };

  interface ShsRencana {
    id: number;
    jenis: string;
    kode: string;
    uraian: string;
    harga: number;
  }

  interface ShsResmi {
    id: number;
    jenis: string;
    kode: string;
    uraian: string;
    spesifikasi: string | null;
    satuan: string;
    harga: number;
  }

  let loading = $state(true);
  let submitting = $state(false);

  let shsRencanaList = $state<ShsRencana[]>([]);
  let tahunAktifId = $state<number | null>(null);
  let anggaranId = $state<number | null>(null);

  let pemetaan = $state<Record<number, number>>({});
  let cari = $state<Record<number, string>>({});
  let shsResults = $state<Record<number, ShsResmi[]>>({});
  let dipilihMap = $state<Record<number, ShsResmi>>({});
  let searchTimers = $state<Record<number, ReturnType<typeof setTimeout>>>({});

  async function searchShs(rencanaId: number, query: string) {
    if (query.length < 2) { shsResults = { ...shsResults, [rencanaId]: [] }; return; }
    if (searchTimers[rencanaId]) clearTimeout(searchTimers[rencanaId]);
    searchTimers = { ...searchTimers, [rencanaId]: setTimeout(async () => {
      try {
        const results = await invoke<ShsResmi[]>("search_shs", {
          tahunAnggaranId: tahunAktifId,
          query,
          sumber: "resmi",
          limit: 10,
        });
        shsResults = { ...shsResults, [rencanaId]: results };
      } catch(e) { console.error(e); }
    }, 250)};
  }

  function formatRp(n: number) {
    return new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0 }).format(n);
  }

  onMount(async () => {
    try {
      const taList = await invoke<any[]>("get_tahun_anggaran");
      const taAktif = taList.find((t: any) => t.aktif);
      if (!taAktif) return;
      tahunAktifId = taAktif.id;
      anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: taAktif.id })).id;

      // Ambil semua SHS Rencana yang dipakai di seluruh anggaran tahun aktif
      const rencana = await invoke<[number, string, string, string, number][]>(
        "get_shs_rencana_dipakai", { anggaranId }
      );
      shsRencanaList = rencana.map(([id, jenis, kode, uraian, harga]) =>
        ({ id, jenis, kode, uraian, harga })
      );

      // Auto-match berdasarkan kode
      for (const r of shsRencanaList) {
        try {
          const matches = await invoke<ShsResmi[]>("search_shs", {
            tahunAnggaranId: tahunAktifId,
            query: r.kode,
            sumber: "resmi",
            limit: 1,
          });
          if (matches.length > 0 && matches[0].kode === r.kode) {
            pemetaan = { ...pemetaan, [r.id]: matches[0].id };
            dipilihMap = { ...dipilihMap, [r.id]: matches[0] };
          }
        } catch(e) {}
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function terapkan() {
    const entries = Object.entries(pemetaan)
      .filter(([, v]) => v > 0)
      .map(([k, v]) => [Number(k), Number(v)]);

    if (entries.length === 0) {
      toast.warning("Belum ada pemetaan yang dipilih.");
      return;
    }

    submitting = true;
    try {
      const n = await invoke<number>("terapkan_pemetaan_shs", {
        anggaranId,
        pemetaan: entries,
      });
      toast.success(`${n} item sekarang memakai SHS resmi`);
      await goto(kembali.href);
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  function gantiPilihan(rencanaId: number) {
    pemetaan = { ...pemetaan, [rencanaId]: 0 };
    const dm = { ...dipilihMap };
    delete dm[rencanaId];
    dipilihMap = dm;
    cari = { ...cari, [rencanaId]: "" };
  }
</script>

<div class="page-header">
  <div><a href={kembali.href} style="font-size:12px; color:var(--text-2);">← {kembali.label}</a></div>
  <h2>Ganti SHS rencana ke SHS resmi</h2>
  <p>Setelah SHS resmi terbit, pilih padanan tiap SHS rencana supaya harga itemnya ikut harga resmi</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if shsRencanaList.length === 0}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3);">Tidak ada item yang memakai SHS rencana, jadi tidak ada yang perlu diganti.</p>
  </div>
{:else}
  <div style="font-size:12px; color:var(--text-3); margin-bottom:16px;">
    Ditemukan <strong>{shsRencanaList.length}</strong> SHS Rencana dipakai. Pilih padanannya dari SHS Resmi, lalu klik Terapkan.
  </div>

  <div class="card" style="overflow:hidden; margin-bottom:20px;">
    <div style="display:grid; grid-template-columns:1fr 24px 1fr; gap:0; padding:10px 20px; background:var(--surface-2); border-bottom:1px solid var(--border);">
      <span class="label">SHS Rencana</span>
      <span></span>
      <span class="label">SHS Resmi (pilih padanan)</span>
    </div>

    {#each shsRencanaList as r}
      {@const dipilih = pemetaan[r.id] ? (dipilihMap[r.id] || null) : null}
      <div style="display:grid; grid-template-columns:1fr 24px 1fr; gap:0; padding:16px 20px; border-bottom:1px solid var(--border); align-items:start;">
        <div>
          <div style="font-size:11px; font-family:monospace; color:var(--text-3);">[{r.jenis}] {r.kode}</div>
          <div style="font-size:13px; font-weight:600; color:var(--text); margin-top:2px;">{r.uraian}</div>
          <div style="font-size:12px; color:var(--text-3); margin-top:2px;">{formatRp(r.harga)}</div>
        </div>

        <div style="text-align:center; padding-top:14px; color:var(--text-3);">→</div>

        <div>
          {#if dipilih}
            <div style="padding:8px 12px; background:var(--surface-2); border:1px solid var(--accent); border-radius:6px; margin-bottom:8px; display:flex; justify-content:space-between; align-items:start;">
              <div>
                <div style="font-size:11px; font-family:monospace; color:var(--text-3);">[{dipilih.jenis}] {dipilih.kode}</div>
                <div style="font-size:13px; font-weight:600; color:var(--text);">{dipilih.uraian}</div>
                <div style="font-size:12px; color:{dipilih.harga !== r.harga ? 'var(--warning)' : 'var(--text-3)'};">
                  {formatRp(dipilih.harga)}
                  {#if dipilih.harga !== r.harga}
                    ({dipilih.harga > r.harga ? "+" : ""}{formatRp(dipilih.harga - r.harga)})
                  {/if}
                </div>
              </div>
              <button class="btn btn-ghost" style="font-size:11px;" onclick={() => gantiPilihan(r.id)}>Ganti</button>
            </div>
          {:else}
            <input
              class="input"
              style="margin-bottom:8px; font-size:12px;"
              placeholder="Cari SHS Resmi..."
              bind:value={cari[r.id]}
              oninput={() => searchShs(r.id, cari[r.id] || "")}
            />
            <div style="border:1px solid var(--border); border-radius:6px; max-height:180px; overflow-y:auto;">
              {#if (cari[r.id] || "").length === 0}
                <div style="padding:12px; font-size:12px; color:var(--text-3); text-align:center;">Ketik untuk mencari...</div>
              {:else if (shsResults[r.id] || []).length === 0}
                <div style="padding:12px; font-size:12px; color:var(--text-3); text-align:center;">Tidak ditemukan</div>
              {:else}
                {#each (shsResults[r.id] || []) as resmi}
                  <button
                    style="width:100%; text-align:left; padding:10px 12px; background:transparent; border:none; border-bottom:1px solid var(--border); cursor:pointer; display:flex; flex-direction:column; gap:2px;"
                    onclick={() => { pemetaan = { ...pemetaan, [r.id]: resmi.id }; dipilihMap = { ...dipilihMap, [r.id]: resmi }; cari = { ...cari, [r.id]: "" }; shsResults = { ...shsResults, [r.id]: [] }; }}
                  >
                    <span style="font-size:11px; font-family:monospace; color:var(--text-3);">[{resmi.jenis}] {resmi.kode}</span>
                    <span style="font-size:12px; color:var(--text);">{resmi.uraian}</span>
                    <span style="font-size:11px; color:var(--text-3);">{formatRp(resmi.harga)} / {resmi.satuan}</span>
                  </button>
                {/each}
              {/if}
            </div>
          {/if}
        </div>
      </div>
    {/each}
  </div>

  <div style="display:flex; gap:10px; align-items:center;">
    <button
      onclick={terapkan}
      disabled={submitting || Object.values(pemetaan).filter(v => v > 0).length === 0}
      class="btn btn-primary"
    >
      {submitting ? "Menerapkan..." : "Terapkan (" + Object.values(pemetaan).filter(v => v > 0).length + ")"}
    </button>
    <a href={kembali.href} class="btn btn-ghost">Batal</a>
    <span style="font-size:12px; color:var(--text-3); margin-left:8px;">
      {Object.values(pemetaan).filter(v => v > 0).length} dari {shsRencanaList.length} dipetakan
    </span>
  </div>
{/if}