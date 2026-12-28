import { get, writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

export interface Profil { nama: string; singkatan: string; daerah: string; bidang_urusan: string; }

/** null bila belum pernah diisi, undefined selama belum dimuat */
export const profilOpd = writable<Profil | null | undefined>(undefined);
/** Isian yang sedang dibuka. Dialognya ada di +layout.svelte, jadi bisa dibuka dari halaman mana pun. */
export const isianProfil = writable<Profil | null>(null);

export async function segarkanProfil(): Promise<Profil> {
  const { profil, saran } = await invoke<{ profil: Profil | null; saran: Profil }>("get_profil_opd");
  profilOpd.set(profil);
  return profil ?? saran;
}

export async function bukaProfil() {
  isianProfil.set({ ...(await segarkanProfil()) });
}

/** Saat aplikasi dibuka: tanyakan profil bila belum diisi. */
export async function mulaiProfil() {
  const isian = await segarkanProfil();
  if (!get(profilOpd)) isianProfil.set({ ...isian });
}

/** "Dinas Contoh Kabupaten Contoh" */
export const namaLengkap = (p: Profil) => [p.nama, p.daerah].filter(Boolean).join(" ");
