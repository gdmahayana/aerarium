<script lang="ts">
  import { toast, type ToastType } from "$lib/stores/toast";

  const icons: Record<ToastType, string> = {
    success: '✓', error: '✕', warning: '⚠', info: 'ℹ',
  };

  const warna: Record<ToastType, string> = {
    success: 'var(--success)', error: 'var(--danger)', warning: 'var(--warning)', info: 'var(--accent)',
  };
</script>

{#if $toast.length > 0}
  <div style="
    position:fixed; bottom:24px; right:24px;
    display:flex; flex-direction:column; gap:8px;
    z-index:9999; pointer-events:none;
  ">
    {#each $toast as t (t.id)}
      <div role={t.type === "error" ? "alert" : "status"} style="
        display:flex; align-items:center; gap:10px;
        padding:10px 14px; border-radius:8px;
        background:var(--surface); border:1px solid {warna[t.type]}; border-left-width:4px;
        box-shadow:0 8px 24px #0004;
        pointer-events:all; min-width:240px; max-width:420px;
        animation:slideIn 0.15s ease;
      ">
        <span style="color:{warna[t.type]}; font-size:13px; font-weight:700; flex-shrink:0;">{icons[t.type]}</span>
        <span style="font-size:13px; color:var(--text); flex:1; overflow-wrap:anywhere; line-height:1.4;">{t.message}</span>
        <button
          onclick={() => toast.dismiss(t.id)}
          aria-label="Tutup pesan"
          style="background:none; border:none; color:var(--text-3); cursor:pointer; font-size:14px; flex-shrink:0; padding:0 2px; font-family:inherit;"
        >✕</button>
      </div>
    {/each}
  </div>
{/if}

<style>
  @keyframes slideIn {
    from { opacity: 0; transform: translateX(16px); }
    to   { opacity: 1; transform: translateX(0); }
  }
</style>
