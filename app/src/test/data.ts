// Datos de ejemplo para las pruebas de la interfaz.
import type { Finding, Mode, SystemInfo } from "../lib/api";
import { app } from "../lib/app.svelte";
import { i18n } from "../lib/i18n.svelte";

export const info = (over: Partial<SystemInfo> = {}): SystemInfo => ({
  is_admin: false,
  home: "C:\\Users\\ana",
  system_drive: "C:",
  dev_roots: [],
  auto_dev_roots: [],
  config_dir: "C:\\cfg",
  version: "1.0.0",
  language: "es",
  ...over,
});

export const mode = (id: string, modules: string[] = ["system.temp"], custom = false): Mode => ({
  id,
  name: id,
  description: "",
  icon: "zap",
  modules,
  custom,
});

export const finding = (id: string, over: Partial<Finding> = {}): Finding => ({
  id,
  module_id: "system.temp",
  category: "system",
  label: id,
  bytes: 1024 ** 3,
  items: 1,
  risk: "safe",
  requires_admin: false,
  selected: true,
  ...over,
});

/** Promesa que se resuelve cuando la prueba quiera. */
export function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((a, b) => ((resolve = a), (reject = b)));
  return { promise, resolve, reject };
}

/** Deja que terminen las promesas pendientes. */
export const settle = () => new Promise((r) => setTimeout(r, 0));

/** Estado de la app como recién abierta (con el asistente ya hecho). */
export function resetApp() {
  i18n.lang = "es";
  app.reset();
  app.estimated = false;
  app.quick = false;
  app.error = null;
  app.notice = null;
  app.view = "home";
  app.info = info();
  app.modules = [];
  app.modes = [mode("rapido")];
  app.mode = app.modes[0];
  app.settings = { ...app.settings, onboarded: true, exclusions: [], deletion_log: 10000, component_store: false };
}
