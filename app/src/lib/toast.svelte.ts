// Avisos breves ("Copiado"…): confirman algo que no se ve en pantalla y se van solos.

export interface Toast {
  id: number;
  text: string;
  icon: string;
  action?: { label: string; run: () => void };
}

/** Como mucho estos a la vez: el más viejo deja su sitio. */
const MAX = 3;

class Toasts {
  list = $state<Toast[]>([]);
  private next = 1;

  show(text: string, { icon = "check", action }: Partial<Pick<Toast, "icon" | "action">> = {}) {
    const id = this.next++;
    this.list = [...this.list.filter((x) => x.text !== text), { id, text, icon, action }].slice(-MAX);
    // Con una acción que pulsar, más tiempo para llegar a ella.
    setTimeout(() => this.dismiss(id), action ? 6000 : 2200);
  }

  dismiss(id: number) {
    this.list = this.list.filter((x) => x.id !== id);
  }
}

export const toasts = new Toasts();
