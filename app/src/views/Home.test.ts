import { render, screen, waitFor } from "@testing-library/svelte";
import { fireEvent } from "@testing-library/svelte";
import { beforeEach, describe, expect, it } from "vitest";
import { app } from "../lib/app.svelte";
import { finding, info, resetApp, settle } from "../test/data";
import { tauri } from "../test/tauri";
import Home from "./Home.svelte";

const GB = 1024 ** 3;
const count = (cmd: string) => tauri.calls.mock.calls.filter(([c]) => c === cmd).length;

beforeEach(() => {
  resetApp();
  tauri.handlers = {
    ...tauri.handlers,
    drives: () => [
      { root: "C:\\", label: "Datos", total_bytes: 100 * GB, free_bytes: 50 * GB },
      { root: "D:\\", label: "Windows", total_bytes: 100 * GB, free_bytes: 60 * GB },
    ],
    history: () => [],
    recycle_bin: () => ({ bytes: 0, items: 0 }),
    home_status: () => ({ previous_windows_bytes: 0, startup_apps: 0 }),
    scan: () => ({ findings: [finding("a", { bytes: 3 * GB })], errors: [], elapsed_ms: 1 }),
  };
});

describe("Resumen", () => {
  it("analiza solo al abrir, sin lo que tarda minutos", async () => {
    render(Home);
    await waitFor(() => expect(screen.getByText(/3 GB se pueden liberar/)).toBeTruthy());
    const [, args] = tauri.calls.mock.calls.find(([c]) => c === "scan")!;
    expect(args).toMatchObject({ quick: true });
  });

  it("el disco principal es el de Windows aunque no sea C:", async () => {
    app.info = info({ system_drive: "D:" });
    const { container } = render(Home);
    await waitFor(() => expect(container.querySelector(".d-title")?.textContent).toContain("Windows (D:)"));
  });

  it("tras limpiar no sigue ofreciendo lo que ya se borró", async () => {
    app.report = { findings: [finding("a", { bytes: 3 * GB })], errors: [], elapsed_ms: 1 };
    app.selected.add("a");
    app.phase = "done";
    app.estimated = true;
    tauri.handlers.scan = () => ({ findings: [], errors: [], elapsed_ms: 1 });
    render(Home);
    await waitFor(() => expect(count("scan")).toBe(1));
    await settle();
    expect(screen.queryByText(/se pueden liberar/)).toBeNull();
  });

  it("si la limpieza acaba estando aquí, lo dice y actualiza los discos", async () => {
    app.estimated = true;
    app.report = { findings: [finding("a", { bytes: 3 * GB })], errors: [], elapsed_ms: 1 };
    app.selected.add("a");
    app.phase = "cleaning";
    render(Home);
    await settle();
    const before = count("drives");
    app.cleanReport = {
      outcomes: [{ finding_id: "a", freed_bytes: 3 * GB, removed_items: 1, skipped_items: 0, errors: [] }],
      dry_run: false,
      elapsed_ms: 1,
    };
    app.phase = "done";
    await waitFor(() => expect(screen.getByText(/Limpieza terminada: 3 GB/)).toBeTruthy());
    expect(count("drives")).toBe(before + 1);
    expect(screen.queryByText(/se pueden liberar/)).toBeNull();
  });

  it("«Volver a comprobar» lo comprueba todo, no sólo el análisis", async () => {
    render(Home);
    await waitFor(() => expect(count("scan")).toBe(1));
    await settle();
    await fireEvent.click(screen.getByText(/Volver a comprobar/));
    await settle();
    for (const cmd of ["scan", "drives", "history", "recycle_bin", "home_status"]) expect(count(cmd), cmd).toBe(2);
  });
});
