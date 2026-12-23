import { beforeEach, describe, expect, it } from "vitest";
import { deferred, settle } from "../test/data";
import { tauri } from "../test/tauri";
import type { DiskSummary } from "./api";
import { dupes } from "./dupes.svelte";
import { space } from "./space.svelte";

const summary = (path: string, root: number): DiskSummary => ({
  root,
  path,
  bytes: 1,
  files: 1,
  dirs: 1,
  unreadable: 0,
  cloud_files: 0,
  elapsed_ms: 1,
  extensions: [],
});

beforeEach(() => {
  space.reset();
  tauri.handlers = {
    ...tauri.handlers,
    disk_view: (a) => ({ id: a!.id, name: `n${a!.id}`, size: 1, items: 1, kind: "dir", children: [] }),
    disk_children: () => [],
    disk_crumbs: (a) => [{ id: a!.id, name: "x" }],
    disk_largest: () => [],
    disk_treemap: () => null,
  };
});

describe("Espacio: análisis que se solapan", () => {
  it("el resultado del análisis anterior no pisa al nuevo", async () => {
    const runs: Record<string, ReturnType<typeof deferred<DiskSummary>>> = { "C:\\": deferred(), "D:\\": deferred() };
    tauri.handlers.disk_scan = (a) => runs[a!.path as string].promise;
    const first = space.scan("C:\\");
    const second = space.scan("D:\\");
    // El primero se cancela en el backend y contesta tarde.
    runs["C:\\"].reject("operación cancelada");
    await first;
    expect(space.phase).toBe("scanning");
    runs["D:\\"].resolve(summary("D:\\", 7));
    await second;
    expect(space.phase).toBe("results");
    expect(space.summary?.path).toBe("D:\\");
    expect(space.node).toBe(7);
  });

  it("un análisis viejo que sí termina tampoco lo sustituye", async () => {
    const old = deferred<DiskSummary>();
    tauri.handlers.disk_scan = (a) => (a!.path === "C:\\" ? old.promise : summary("D:\\", 7));
    const first = space.scan("C:\\");
    await space.scan("D:\\");
    old.resolve(summary("C:\\", 3));
    await first;
    expect(space.summary?.path).toBe("D:\\");
  });

  it("recuperar el resultado guardado no interrumpe un análisis en marcha", async () => {
    // `reset` impide recuperar: hace falta un análisis para volver a permitirlo.
    tauri.handlers.disk_scan = () => summary("C:\\", 1);
    await space.scan("C:\\");
    space.phase = "idle";
    const saved = deferred<DiskSummary>();
    tauri.handlers.disk_summary = () => saved.promise;
    const restoring = space.restore();
    const running = deferred<DiskSummary>();
    tauri.handlers.disk_scan = () => running.promise;
    const scan = space.scan("D:\\");
    saved.resolve(summary("C:\\", 1));
    await restoring;
    expect(space.phase).toBe("scanning");
    running.resolve(summary("D:\\", 2));
    await scan;
    expect(space.summary?.path).toBe("D:\\");
  });

  it("lo marcado durante el análisis no sobrevive: sus ids son de otro árbol", async () => {
    const run = deferred<DiskSummary>();
    tauri.handlers.disk_scan = () => run.promise;
    const scan = space.scan("C:\\");
    space.picks.set(5, { id: 5, name: "viejo", size: 1 });
    run.resolve(summary("C:\\", 1));
    await scan;
    expect(space.picks.size).toBe(0);
  });

  it("gana la última carpeta abierta aunque conteste antes", async () => {
    tauri.handlers.disk_scan = () => summary("C:\\", 1);
    await space.scan("C:\\");
    const slow = deferred<unknown>();
    const view = tauri.handlers.disk_view;
    tauri.handlers.disk_view = (a) => (a!.id === 2 ? slow.promise : view(a));
    const a = space.open(2);
    await space.open(3);
    slow.resolve(view({ id: 2 }));
    await a;
    expect(space.node).toBe(3);
  });

  it("«Ver todas las unidades» no recupera después el resultado viejo", async () => {
    tauri.handlers.disk_scan = () => summary("C:\\", 1);
    tauri.handlers.disk_summary = () => summary("C:\\", 1);
    await space.scan("C:\\");
    space.reset();
    await space.restore();
    expect(space.phase).toBe("idle");
  });

  it("abrir desde el Resumen la unidad ya analizada no la analiza otra vez", async () => {
    tauri.handlers.disk_scan = () => summary("C:\\", 1);
    await space.show("C:\\");
    await space.show("c:\\");
    expect(tauri.calls.mock.calls.filter(([c]) => c === "disk_scan")).toHaveLength(1);
  });
});

describe("Duplicados", () => {
  it("«Nueva búsqueda» no recupera después el resultado viejo", async () => {
    const report = { groups: [], files_scanned: 1, wasted_bytes: 0, unreadable: 0, cloud_skipped: 0, elapsed_ms: 1 };
    tauri.handlers.dupes_scan = () => report;
    tauri.handlers.dupes_report = () => report;
    await dupes.scan();
    expect(dupes.phase).toBe("results");
    dupes.reset();
    await dupes.restore();
    await settle();
    expect(dupes.phase).toBe("idle");
  });
});
