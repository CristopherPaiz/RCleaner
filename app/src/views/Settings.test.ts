import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it } from "vitest";
import { app } from "../lib/app.svelte";
import { info, mode, resetApp, settle } from "../test/data";
import { tauri } from "../test/tauri";
import Settings from "./Settings.svelte";

let saved = app.settings;

beforeEach(() => {
  resetApp();
  saved = app.settings;
  tauri.handlers = {
    ...tauri.handlers,
    background_status: () => null,
    deletions_count: () => 5000,
    save_settings: (a) => void (saved = a!.settings as typeof saved),
    get_settings: () => saved,
    system_info: () => info(),
    trim_deletions: () => 0,
  };
});

/** El desplegable de cuántos borrados se guardan. */
const logSelect = (root: HTMLElement) =>
  [...root.querySelectorAll("select")].find((s) => [...s.options].some((o) => o.value === "100000"))!;

describe("Ajustes: tamaño del registro", () => {
  it("al cancelar, el desplegable vuelve a lo que está guardado", async () => {
    const { container } = render(Settings);
    const select = logSelect(container);
    expect(select.value).toBe("10000");
    await fireEvent.change(select, { target: { value: "100" } });
    await waitFor(() => expect(screen.getByRole("dialog")).toBeTruthy());
    await fireEvent.click(screen.getByText("Cancelar"));
    expect(select.value).toBe("10000");
    expect(app.settings.deletion_log).toBe(10000);
    expect(tauri.calls.mock.calls.some(([c]) => c === "trim_deletions" || c === "save_settings")).toBe(false);
  });

  it("al confirmar, enseña el tamaño nuevo", async () => {
    const { container } = render(Settings);
    const select = logSelect(container);
    await fireEvent.change(select, { target: { value: "100" } });
    await waitFor(() => expect(screen.getByRole("dialog")).toBeTruthy());
    await fireEvent.click(screen.getByRole("dialog").querySelector(".btn.danger")!);
    await waitFor(() => expect(app.settings.deletion_log).toBe(100));
    await settle();
    expect(select.value).toBe("100");
  });

  it("si no se pudo guardar, tampoco se queda con lo elegido", async () => {
    tauri.handlers.save_settings = () => {
      throw new Error("disco lleno");
    };
    const { container } = render(Settings);
    const select = logSelect(container);
    await fireEvent.change(select, { target: { value: "100000" } });
    await waitFor(() => expect(app.error).toContain("disco lleno"));
    expect(select.value).toBe("10000");
  });
});

describe("Ajustes: modos propios", () => {
  beforeEach(() => {
    app.modules = [
      { id: "system.temp", name: "Temporales", description: "", category: "system", risk: "safe", requires_admin: false, processes: [] },
    ];
    app.modes = [mode("rapido"), mode("mio", ["system.temp"], true)];
    tauri.handlers.save_mode = () => undefined;
    tauri.handlers.list_modes = () => ({ modes: app.modes, errors: [] });
  });
  const sent = () => tauri.calls.mock.calls.find(([c]) => c === "save_mode")?.[1];

  it("al editar manda el modo que se edita", async () => {
    render(Settings);
    await fireEvent.click(screen.getByTitle("Editar"));
    await fireEvent.click(screen.getByText("Guardar"));
    await waitFor(() => expect(sent()).toMatchObject({ editing: "mio", mode: { id: "mio" } }));
  });

  it("uno nuevo va sin id de edición: el backend no deja pisar otro", async () => {
    render(Settings);
    await fireEvent.click(screen.getByText(/Nuevo modo/i));
    await fireEvent.input(screen.getByLabelText(/^Nombre/), { target: { value: "mio" } });
    await fireEvent.click(screen.getByText("Temporales"));
    tauri.handlers.save_mode = () => {
      throw new Error("ya existe");
    };
    await fireEvent.click(screen.getByText("Guardar"));
    await waitFor(() => expect(sent()).toMatchObject({ editing: null }));
    // El editor sigue abierto con el error a la vista.
    await waitFor(() => expect(screen.getByRole("dialog").textContent).toContain("ya existe"));
  });
});
