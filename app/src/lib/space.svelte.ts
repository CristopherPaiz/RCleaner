// Estado del analizador de espacio. El árbol vive en Rust; aquí sólo la
// vista actual (nodo, anillos, lista) y la "bandeja" de lo que se va a borrar.

import { SvelteMap } from "svelte/reactivity";
import { icons } from "./icons.svelte";
import {
  api,
  type Crumb,
  type DeleteResult,
  type DiskEntry,
  type DiskFile,
  type DiskProgress,
  type DiskSummary,
  type Treemap,
  type ViewNode,
} from "./api";

export type SpacePhase = "idle" | "scanning" | "results";
export type SpaceTab = "folder" | "largest" | "types";
export type SpaceChart = "radial" | "map";

const CHART_KEY = "rcleaner.space.chart";

function savedChart(): SpaceChart {
  try {
    return localStorage.getItem(CHART_KEY) === "map" ? "map" : "radial";
  } catch {
    return "radial";
  }
}

const RINGS = 4;

export interface Pick {
  id: number;
  name: string;
  size: number;
  /** Archivo de Windows protegido (elegido bajo responsabilidad del usuario). */
  system?: boolean;
}

class SpaceStore {
  /** Análisis en curso: lo que devuelva uno anterior se ignora. */
  private run = 0;
  /** Última carpeta pedida: si tarda más que la siguiente, se ignora. */
  private nav = 0;
  /** El usuario cerró el resultado: no recuperarlo al volver a la vista. */
  private dismissed = false;

  phase = $state<SpacePhase>("idle");
  target = $state("");
  summary = $state<DiskSummary | null>(null);
  progress = $state<DiskProgress>({ files: 0, dirs: 0, bytes: 0, current: "" });

  node = $state(0);
  view = $state<ViewNode | null>(null);
  entries = $state<DiskEntry[]>([]);
  crumbs = $state<Crumb[]>([]);
  largest = $state<DiskFile[]>([]);
  tab = $state<SpaceTab>("folder");
  /** Pestaña Tipos: extensión elegida y sus archivos (de toda la unidad). */
  extFilter = $state<string | null>(null);
  extFiles = $state<DiskFile[]>([]);
  /** Mapa radial o de rectángulos (estilo WinDirStat). */
  chart = $state<SpaceChart>(savedChart());
  treemap = $state.raw<Treemap | null>(null);

  /** Elementos marcados para mover a la papelera. */
  readonly picks = new SvelteMap<number, Pick>();
  picksBytes = $derived([...this.picks.values()].reduce((s, p) => s + p.size, 0));

  error = $state<string | null>(null);
  lastDelete = $state<DeleteResult | null>(null);
  lastPermanent = $state(false);

  /** Recupera un análisis previo (al volver a la vista). */
  async restore() {
    if (this.phase !== "idle" || this.dismissed) return;
    const run = this.run;
    try {
      const s = await api.diskSummary();
      // Mientras tanto pudo empezar otro análisis.
      if (!s || run !== this.run || this.phase !== "idle") return;
      this.summary = s;
      await this.open(s.root);
      if (run === this.run) this.phase = "results";
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Abre el análisis de `path`: el que ya hay (o está en marcha) o uno nuevo. */
  async show(path: string) {
    const same = (a: string) => a.toLowerCase() === path.toLowerCase();
    if (this.phase === "scanning" && same(this.target)) return;
    if (this.phase === "results" && this.summary && same(this.summary.path)) return;
    await this.scan(path);
  }

  async scan(path: string) {
    const run = ++this.run;
    this.dismissed = false;
    this.error = null;
    this.target = path;
    this.phase = "scanning";
    this.progress = { files: 0, dirs: 0, bytes: 0, current: "" };
    this.picks.clear();
    this.lastDelete = null;
    try {
      const summary = await api.diskScan(path);
      if (run !== this.run) return;
      this.summary = summary;
      icons.forgetNodes();
      // Los ids son de cada análisis: lo marcado antes ya no vale.
      this.picks.clear();
      this.tab = "folder";
      this.extFilter = null;
      await this.open(summary.root);
      if (run === this.run) this.phase = "results";
    } catch (e) {
      if (run !== this.run) return;
      const msg = String(e);
      this.phase = this.summary ? "results" : "idle";
      if (!msg.includes("cancel")) this.error = msg;
    }
  }

  cancel() {
    void api.cancel("disk");
  }

  /** Navega a un nodo: anillos, lista y migas. */
  async open(id: number) {
    const nav = ++this.nav;
    const [view, entries, crumbs] = await Promise.all([
      api.diskView(id, RINGS),
      api.diskChildren(id),
      api.diskCrumbs(id),
    ]);
    if (!view || nav !== this.nav) return;
    const largest = this.tab === "largest" ? await api.diskLargest(id) : [];
    const treemap = this.chart === "map" ? await api.diskTreemap(id) : null;
    if (nav !== this.nav) return;
    this.node = id;
    this.view = view;
    this.entries = entries;
    this.crumbs = crumbs;
    this.largest = largest;
    this.treemap = treemap;
  }

  async setChart(chart: SpaceChart) {
    this.chart = chart;
    try {
      localStorage.setItem(CHART_KEY, chart);
    } catch {
      /* sin almacenamiento: sólo esta sesión */
    }
    try {
      const nav = this.nav;
      const treemap = chart === "map" ? await api.diskTreemap(this.node) : null;
      if (nav === this.nav && this.chart === chart) this.treemap = treemap;
    } catch (e) {
      this.error = String(e);
    }
  }

  async setTab(tab: SpaceTab) {
    this.tab = tab;
    this.extFilter = null;
    if (tab !== "largest") return;
    const nav = this.nav;
    const largest = await api.diskLargest(this.node);
    if (nav === this.nav) this.largest = largest;
  }

  up() {
    if (this.crumbs.length > 1) void this.open(this.crumbs[this.crumbs.length - 2].id);
  }

  togglePick(p: Pick) {
    if (this.picks.has(p.id)) this.picks.delete(p.id);
    else this.picks.set(p.id, p);
  }

  /** Elimina lo marcado (papelera o permanente). `null` si falló. */
  async deletePicks(permanent: boolean): Promise<DeleteResult | null> {
    const ids = [...this.picks.keys()];
    try {
      const r = await api.diskDelete(ids, permanent);
      this.lastDelete = r;
      this.lastPermanent = permanent;
      this.picks.clear();
      this.summary = await api.diskSummary();
      // El nodo actual pudo desaparecer: si no hay vista, volver a la raíz.
      const view = await api.diskView(this.node, RINGS);
      await this.open(view ? this.node : (this.summary?.root ?? 0));
      return r;
    } catch (e) {
      this.error = String(e);
      return null;
    }
  }

  /** Vuelve a pedir la carpeta actual (p. ej. tras cambiar exclusiones). */
  async refresh() {
    if (this.phase !== "results") return;
    await this.open(this.node);
    if (this.extFilter !== null) await this.showExt(this.extFilter);
  }

  /** Archivos de un tipo en toda la unidad analizada. */
  async showExt(ext: string) {
    if (!this.summary) return;
    this.extFilter = ext;
    try {
      const files = await api.diskLargest(this.summary.root, ext);
      if (this.extFilter === ext) this.extFiles = files;
    } catch (e) {
      this.error = String(e);
    }
  }

  clearExt() {
    this.extFilter = null;
    this.extFiles = [];
  }

  /** Vuelve a analizar lo mismo (p. ej. tras borrar algo a mano) y regresa
   *  a la carpeta en la que estabas si sigue existiendo. */
  async rescan() {
    if (!this.summary) return;
    const names = this.crumbs.slice(1).map((c) => c.name);
    const tab = this.tab;
    await this.scan(this.summary.path);
    if (this.phase !== "results") return;
    for (const name of names) {
      const next = this.entries.find((e) => e.kind === "dir" && e.name === name);
      if (!next) break;
      await this.open(next.id);
    }
    if (tab !== "folder") await this.setTab(tab);
  }

  /** Vuelve a la lista de unidades y olvida el resultado. */
  reset() {
    this.run++;
    this.nav++;
    this.dismissed = true;
    this.phase = "idle";
    this.summary = null;
    this.view = null;
    this.entries = [];
    this.crumbs = [];
    this.treemap = null;
    this.picks.clear();
    this.lastDelete = null;
  }
}

export const space = new SpaceStore();
