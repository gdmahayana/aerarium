import { writable } from 'svelte/store';

interface ConfirmOptions {
  title?: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  onConfirm: () => void | Promise<void>;
  onCancel?: () => void;
}

function createConfirmStore() {
  const { subscribe, set } = writable<ConfirmOptions | null>(null);
  return {
    subscribe,
    show: (opts: ConfirmOptions) => set(opts),
    hide: () => set(null),
  };
}

export const confirmDialog = createConfirmStore();

// Helper mudah dipanggil
export function confirm(message: string, onConfirm: () => void | Promise<void>, opts?: Partial<ConfirmOptions>) {
  confirmDialog.show({ message, onConfirm, danger: true, ...opts });
}

/**
 * Pengganti window.confirm() yang memakai dialog aplikasi.
 *   if (!(await tanya("Hapus item ini?"))) return;
 */
export function tanya(
  message: string,
  opts?: Partial<Omit<ConfirmOptions, 'message' | 'onConfirm' | 'onCancel'>>,
): Promise<boolean> {
  return new Promise((resolve) => {
    confirmDialog.show({
      danger: true,
      confirmLabel: 'Hapus',
      ...opts,
      message,
      onConfirm: () => resolve(true),
      onCancel: () => resolve(false),
    });
  });
}
