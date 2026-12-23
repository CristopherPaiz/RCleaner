// Entorno de las pruebas: sin Tauri. `invoke` responde con `tauri.handlers`
// (por comando) y los eventos no llegan nunca.
import { afterEach, vi } from "vitest";
import { tauri } from "./tauri";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => tauri.invoke(cmd, args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

// APIs del navegador que jsdom no trae.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
globalThis.matchMedia ??= (media: string) =>
  ({ media, matches: false, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
// Las animaciones de Svelte acaban al momento.
Element.prototype.animate ??= function () {
  const a = { onfinish: null as null | (() => void), cancel() {}, currentTime: 0, startTime: 0, playState: "finished", effect: null };
  queueMicrotask(() => a.onfinish?.());
  return a as unknown as Animation;
};
Element.prototype.getAnimations ??= () => [];
Element.prototype.scrollIntoView ??= function () {};

afterEach(() => tauri.reset());
