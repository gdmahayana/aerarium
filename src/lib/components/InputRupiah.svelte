<script lang="ts">
  import { tick } from "svelte";
  import type { HTMLInputAttributes } from "svelte/elements";
  import { bacaAngka, bacaTempelan, rapikanKetikan, tulisAngka } from "$lib/angka";

  /** Isian nominal dengan titik ribuan. `value` berisi angka biasa, mis. "12500000.5".
      `awalan` dikosongkan untuk persen atau jumlah kali. */
  let { value = $bindable(""), awalan = "Rp", ...sisa }: { value?: string; awalan?: string } & Omit<HTMLInputAttributes, "value" | "type"> = $props();

  let teks = $state("");
  // Hanya ikut berubah bila nilainya diisi dari luar, supaya ketikan tidak terganggu
  $effect.pre(() => {
    if (value === "" ? teks !== "" : Number(value) !== Number(bacaAngka(teks) || NaN)) teks = tulisAngka(value);
  });

  async function ketik(e: Event & { currentTarget: HTMLInputElement }) {
    const el = e.currentTarget;
    // Kursor tetap di belakang angka yang sama walaupun titiknya bertambah
    const sesudah = el.value.slice(el.selectionStart ?? el.value.length).replace(/[^\d,]/g, "").length;
    teks = rapikanKetikan(el.value);
    el.value = teks;
    value = bacaAngka(teks);
    await tick();
    let posisi = teks.length;
    for (let n = sesudah; n > 0 && posisi > 0; posisi--) if (teks[posisi - 1] !== ".") n--;
    el.setSelectionRange(posisi, posisi);
  }

  function tempel(e: ClipboardEvent & { currentTarget: HTMLInputElement }) {
    const el = e.currentTarget;
    // Menempel di tengah angka diperlakukan seperti mengetik
    if (el.selectionStart !== 0 || el.selectionEnd !== el.value.length) return;
    const angka = bacaTempelan(e.clipboardData?.getData("text") ?? "");
    if (!angka) return;
    e.preventDefault();
    value = angka;
    teks = tulisAngka(angka);
  }
</script>

<div class="rupiah">
  <span aria-hidden="true">{awalan}</span>
  <input {...sisa} class="input" type="text" inputmode="decimal" autocomplete="off" value={teks} oninput={ketik} onpaste={tempel} />
</div>

<style>
  .rupiah { position: relative; width: 100%; }
  span { position: absolute; left: 12px; top: 50%; transform: translateY(-50%); font-size: 12px; color: var(--text-3); pointer-events: none; }
  input { padding-left: 34px; text-align: right; font-variant-numeric: tabular-nums; }
</style>
