import { render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ModuleMeta } from "../lib/api";
import { activity } from "../lib/activity.svelte";
import { app } from "../lib/app.svelte";
import { deferred, resetApp } from "../test/data";
import { tauri } from "../test/tauri";
import Clean from "./Clean.svelte";

const names: Record<string, string> = { "dev.pnpm": "Almacén de pnpm", "dev.projects": "Proyectos", "system.temp": "Temporales" };

beforeEach(() => {
  resetApp();
  vi.useFakeTimers();
  app.modules = Object.entries(names).map(([id, name]) => ({ id, name }) as ModuleMeta);
});
afterEach(() => vi.useRealTimers());

describe("Limpieza: análisis en curso", () => {
  it("dice qué se está analizando, no lo último que terminó, y que sigue vivo", async () => {
    tauri.handlers.scan = () => deferred().promise;
    void app.scan();
    render(Clean);
    app.onProgress({ type: "scan_started", total: 3 });
    for (const module_id of Object.keys(names)) app.onProgress({ type: "module_started", module_id });
    app.onProgress({ type: "module_finished", module_id: "system.temp", done: 1, total: 3, findings: 0, bytes: 0 });
    activity.onNow({ path: "C:\\web\\node_modules\\index.js", files: 12345 });
    await tick();
    expect(screen.getByText("Almacén de pnpm · Proyectos")).toBeTruthy();
    expect(screen.getByText("index.js")).toBeTruthy();
    expect(screen.getByText(/1 de 3 limpiadores · 12\.345 archivos revisados · 0:00/)).toBeTruthy();
    expect(screen.queryByText(/Sigue trabajando/)).toBeNull();

    // Sin avanzar el porcentaje, el reloj corre y se explica la espera.
    vi.advanceTimersByTime(7000);
    await tick();
    expect(screen.getByText(/· 0:07/)).toBeTruthy();
    expect(screen.getByText(/Sigue trabajando/)).toBeTruthy();
  });

  it("el porcentaje no retrocede si los avisos llegan desordenados", () => {
    app.onProgress({ type: "scan_started", total: 3 });
    const end = (module_id: string, done: number) =>
      app.onProgress({ type: "module_finished", module_id, done, total: 3, findings: 0, bytes: 0 });
    end("dev.pnpm", 2);
    end("system.temp", 1);
    expect(app.progress.done).toBe(2);
  });
});
