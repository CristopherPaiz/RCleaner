// Teclado dentro de un diálogo: el foco entra al abrirlo, Tab no se sale de él
// y al cerrarlo vuelve a donde estaba.

const FOCUSABLE = "a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled)";

export function trap(node: HTMLElement) {
  const before = document.activeElement as HTMLElement | null;
  if (!node.contains(before)) node.focus({ preventScroll: true });

  function key(e: KeyboardEvent) {
    if (e.key !== "Tab") return;
    const all = [...node.querySelectorAll<HTMLElement>(FOCUSABLE)];
    if (all.length === 0) return e.preventDefault();
    const first = all[0];
    const last = all[all.length - 1];
    const at = document.activeElement;
    if (e.shiftKey && (at === first || at === node)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && at === last) {
      e.preventDefault();
      first.focus();
    }
  }
  node.addEventListener("keydown", key);
  return {
    destroy() {
      node.removeEventListener("keydown", key);
      if (before?.isConnected) before.focus({ preventScroll: true });
    },
  };
}
