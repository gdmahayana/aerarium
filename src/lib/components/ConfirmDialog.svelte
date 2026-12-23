<script lang="ts">
  import { confirmDialog } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";

  let loading = $state(false);

  function batal() {
    if (loading || !$confirmDialog) return;
    const onCancel = $confirmDialog.onCancel;
    confirmDialog.hide();
    onCancel?.();
  }

  function onKeydown(e: KeyboardEvent) {
    if (!$confirmDialog) return;
    // Enter dibiarkan ke tombol yang sedang terpilih, supaya Enter di "Batal" tidak menghapus
    if (e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); batal(); }
  }

  /** Tindakan yang menghapus dimulai dari "Batal", yang lain dari tombol lanjutnya. */
  function fokus(el: HTMLElement, ya: boolean) {
    if (ya) el.focus();
  }

  async function handleConfirm() {
    if (!$confirmDialog) return;
    loading = true;
    try {
      await $confirmDialog.onConfirm();
      confirmDialog.hide();
    } catch(e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  }
</script>

<svelte:window onkeydowncapture={onKeydown} />

{#if $confirmDialog}
  {@const opts = $confirmDialog}
  <div
    role="presentation"
    style="position:fixed; inset:0; background:#0008; z-index:9998; display:flex; align-items:center; justify-content:center;"
    onclick={(e) => { if (e.target === e.currentTarget) batal(); }}
  >
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="confirm-judul"
      style="background:var(--surface); border:1px solid var(--border); border-radius:12px; padding:24px; max-width:420px; width:90%; box-shadow:0 8px 32px #0006;"
    >
      <div id="confirm-judul" style="font-size:14px; font-weight:700; color:var(--text); margin-bottom:8px;">
        {opts.title || 'Konfirmasi'}
      </div>
      <div style="font-size:13px; color:var(--text-2); line-height:1.5; margin-bottom:20px;">
        {opts.message}
      </div>
      <div style="display:flex; gap:8px; justify-content:flex-end;">
        <button
          use:fokus={!!opts.danger}
          onclick={batal}
          disabled={loading}
          class="btn btn-ghost"
          style="font-size:12px;"
        >{opts.cancelLabel || 'Batal'}</button>
        <button
          use:fokus={!opts.danger}
          onclick={handleConfirm}
          disabled={loading}
          class="btn btn-primary"
          style="font-size:12px; {opts.danger ? 'background:#b91c1c; border-color:#b91c1c; color:#fff;' : ''}"
        >{loading ? '...' : (opts.confirmLabel || 'Ya, lanjutkan')}</button>
      </div>
    </div>
  </div>
{/if}
