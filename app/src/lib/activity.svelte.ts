// Lo que el backend está analizando o eliminando ahora mismo (Limpieza,
// Espacio y Duplicados). Se alimenta de los eventos `crp://now` y `crp://delete`.

import type { DeleteProgress } from "./api";
import { t } from "./i18n.svelte";
import { toasts } from "./toast.svelte";

class Activity {
  /** Ruta que se está analizando o eliminando (o `null`). */
  now = $state<string | null>(null);
  /** Archivos y carpetas revisados en el análisis en curso. */
  files = $state(0);
  /** Progreso del borrado de Espacio/Duplicados. */
  del = $state<DeleteProgress>({ done: 0, total: 0, current: null });

  onNow(e: { path: string | null; files: number }) {
    this.now = e.path;
    this.files = e.files;
  }

  onDelete(p: DeleteProgress) {
    this.del = p;
    if (p.current) this.now = p.current;
  }

  reset() {
    this.now = null;
    this.files = 0;
    this.del = { done: 0, total: 0, current: null };
  }
}

export const activity = new Activity();

/** Copia texto al portapapeles (sin fallar si no se puede). */
export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toasts.show(t("ui.toast.copied"), { icon: "copy" });
  } catch {
    /* sin portapapeles: nada que hacer */
  }
}
