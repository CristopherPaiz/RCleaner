import { beforeEach, describe, expect, it } from "vitest";
import { finding, info, mode, resetApp } from "../test/data";
import { tauri } from "../test/tauri";
import { app } from "./app.svelte";

beforeEach(resetApp);

describe("estado de la app", () => {
  it("excluir una carpeta desmarca todo lo que hay dentro", async () => {
    app.report = {
      findings: [finding("a", { path: "C:\\datos\\cache" }), finding("b", { path: "C:\\otra" })],
      errors: [],
      elapsed_ms: 1,
    };
    app.selected.add("a").add("b");
    let saved = app.settings;
    tauri.handlers.save_settings = (a) => void (saved = a!.settings as typeof saved);
    tauri.handlers.get_settings = () => saved;
    tauri.handlers.system_info = () => info();
    await app.addExclusion("C:\\Datos");
    expect([...app.selected]).toEqual(["b"]);
    expect(app.selectable(app.report.findings[0])).toBe(false);
  });

  it("editar el modo elegido descarta el análisis hecho con sus módulos de antes", async () => {
    app.report = { findings: [finding("a")], errors: [], elapsed_ms: 1 };
    app.phase = "results";
    tauri.handlers.list_modes = () => ({ modes: [mode("rapido", ["system.temp", "dev.npm"])], errors: [] });
    await app.reloadModes();
    expect(app.report).toBeNull();
    expect(app.phase).toBe("idle");
  });

  it("muestra una vez el aviso del arranque (ajustes dañados)", async () => {
    tauri.handlers = {
      ...tauri.handlers,
      system_info: () => info(),
      list_modes: () => ({ modes: [mode("rapido")], errors: [] }),
      list_modules: () => [],
      get_settings: () => app.settings,
      startup_notice: () => "Los ajustes estaban dañados",
    };
    await app.load();
    expect(app.notice).toBe("Los ajustes estaban dañados");
    expect(app.error).toBeNull();
  });
});
