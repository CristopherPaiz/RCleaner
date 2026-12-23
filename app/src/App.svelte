<script lang="ts">
  import logo from "./assets/logo.png";
  import { onMount } from "svelte";
  import { api } from "./lib/api";
  import { app, type View } from "./lib/app.svelte";
  import { space } from "./lib/space.svelte";
  import { dupes } from "./lib/dupes.svelte";
  import Icon from "./components/Icon.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import { modeColors } from "./lib/format";
  import { i18n, t } from "./lib/i18n.svelte";
  import Home from "./views/Home.svelte";
  import Clean from "./views/Clean.svelte";
  import Space from "./views/Space.svelte";
  import Dupes from "./views/Dupes.svelte";
  import SettingsView from "./views/Settings.svelte";
  import About from "./views/About.svelte";
  import Exclusions from "./views/Exclusions.svelte";
  import Startup from "./views/Startup.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import Wizard from "./components/Wizard.svelte";
  import { menu, textMenu } from "./lib/menu.svelte";
  import { nav } from "./lib/nav.svelte";
  import { activity } from "./lib/activity.svelte";
  import { update } from "./lib/update.svelte";
  import UpdateDialog from "./components/UpdateDialog.svelte";
  import Toaster from "./components/Toaster.svelte";
  import { fade, slide } from "./lib/motion";

  let elevating = $state(false);

  onMount(() => {
    const subs = [
      api.onProgress((e) => app.onProgress(e)),
      api.onDiskProgress((p) => (space.progress = p)),
      api.onDupesProgress((p) => (dupes.progress = p)),
      api.onNow((p) => (activity.now = p)),
      api.onDelete((p) => activity.onDelete(p)),
      api.onUpdateProgress((p) => update.onProgress(p)),
    ];
    void app.load().then(() => {
      if (app.settings.check_updates) void update.check(true);
    });
    return () => subs.forEach((s) => void s.then((u) => u()));
  });

  // Pantalla de carga (index.html): se va al tener los datos.
  $effect(() => {
    if (!app.loaded) return;
    const splash = document.getElementById("splash");
    if (!splash) return;
    splash.classList.add("gone");
    setTimeout(() => splash.remove(), 300);
  });

  // Historial para Atrás/Adelante.
  $effect(() => {
    nav.record({ view: app.view, node: app.view === "space" && space.phase === "results" ? space.node : undefined });
  });

  /** Sin el menú de WebView2: campos de texto con el suyo; lo demás, el de cada zona. */
  function contextMenu(e: MouseEvent) {
    if (e.defaultPrevented) return;
    e.preventDefault();
    const el = e.target as HTMLElement | null;
    if (el instanceof HTMLInputElement && !["checkbox", "radio", "range"].includes(el.type)) menu.show(e, textMenu(el, t));
    else if (el instanceof HTMLTextAreaElement) menu.show(e, textMenu(el, t));
  }

  /** Botones laterales del ratón (3 = atrás, 4 = adelante). */
  function mouseNav(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    if (e.type === "mouseup") void nav.go(e.button === 3 ? -1 : 1);
  }

  function keys(e: KeyboardEvent) {
    if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      e.preventDefault();
      void nav.go(e.key === "ArrowLeft" ? -1 : 1);
      return;
    }
    const ctrl = e.ctrlKey && !e.altKey;
    const key = e.key.toLowerCase();
    // Atajos del navegador que aquí estorban: recargar perdería lo que hay en
    // pantalla, e imprimir, guardar o buscar no tienen sentido.
    if (e.key === "F5" || e.key === "F3" || e.key === "F7" || (ctrl && ["r", "p", "s", "u", "j", "g", "f"].includes(key))) e.preventDefault();
    if (!app.settings.onboarded || document.querySelector('[role="dialog"]')) return;
    if (ctrl && key === "f") document.querySelector<HTMLInputElement>("main input[placeholder]")?.focus();
    // Ctrl+1…6: ir a una sección.
    const section = ctrl ? NAV[Number(e.key) - 1] : undefined;
    if (section) {
      e.preventDefault();
      app.view = section.view;
    }
  }

  const NAV: { view: View; label: string; icon: string }[] = [
    { view: "home", label: "ui.nav.home", icon: "home" },
    { view: "clean", label: "ui.nav.clean", icon: "sparkles" },
    { view: "space", label: "ui.nav.space", icon: "pie" },
    { view: "dupes", label: "ui.nav.dupes", icon: "copy" },
    { view: "startup", label: "ui.nav.startup", icon: "rocket" },
    { view: "exclusions", label: "ui.nav.exclusions", icon: "shield" },
  ];

  /** Indicador de trabajo en curso en el riel. */
  function working(v: View) {
    if (v === "clean") return app.busy;
    if (v === "space") return space.phase === "scanning";
    if (v === "dupes") return dupes.phase === "scanning";
    return false;
  }

  // Baldosa de la sección actual: una sola que se desliza de un icono a otro.
  let rail = $state<HTMLElement>();
  let marker = $state<{ x: number; y: number; w: number; h: number } | null>(null);
  let markerReady = $state(false);
  function placeMarker() {
    const on = rail?.querySelector<HTMLElement>(".item.on .ic");
    marker = on ? { x: on.offsetLeft, y: on.offsetTop, w: on.offsetWidth, h: on.offsetHeight } : null;
  }
  $effect(() => {
    // Lo que mueve los iconos: la sección, el idioma y los botones que aparecen.
    void [app.view, app.info, update.info, i18n.lang];
    if (!rail) return;
    placeMarker();
    const ro = new ResizeObserver(placeMarker);
    ro.observe(rail);
    requestAnimationFrame(() => (markerReady = true));
    return () => ro.disconnect();
  });

  // En Limpieza, toda la interfaz toma el color del modo elegido.
  const tint = $derived(app.view === "clean" && app.mode ? modeColors(app.mode.icon) : null);

  async function elevate() {
    if (!confirm(t("ui.admin.confirm"))) return;
    elevating = true;
    try {
      await api.restartAsAdmin();
    } catch (e) {
      app.error = String(e);
      elevating = false;
    }
  }
</script>

<svelte:window oncontextmenu={contextMenu} onmousedown={mouseNav} onmouseup={mouseNav} onkeydown={keys} />

<div class="shell" data-section={app.view} style:--a={tint?.[0]} style:--b={tint?.[1]}>
  <nav class="rail" aria-label={t("ui.nav.aria")} data-tauri-drag-region bind:this={rail}>
    {#if marker}
      <span
        class="marker"
        class:ready={markerReady}
        style:transform="translate({marker.x}px, {marker.y}px)"
        style:width="{marker.w}px"
        style:height="{marker.h}px"
        aria-hidden="true"
      ></span>
    {/if}
    <div class="logo" title="RCleaner v{app.info?.version ?? ''}" aria-hidden="true">
      <img src={logo} width="34" height="34" alt="" />
    </div>

    {#each NAV as item (item.view)}
      <button
        class="item"
        class:on={app.view === item.view}
        data-section={item.view}
        style:--a={item.view === "clean" && tint ? tint[0] : undefined}
        style:--b={item.view === "clean" && tint ? tint[1] : undefined}
        onclick={() => (app.view = item.view)}
        title={t(item.label)}
        aria-current={app.view === item.view ? "page" : undefined}
      >
        <span class="ic">
          <Icon name={item.icon} size={20} />
          {#if working(item.view)}<span class="pulse" aria-label={t("ui.common.working")}></span>{/if}
        </span>
        <span class="lbl">{t(item.label)}</span>
      </button>
    {/each}

    <span class="grow"></span>

    {#if update.info}
      <button class="item update" title={t("ui.update.title", { v: update.info.version })} onclick={() => (update.open = true)}>
        <span class="ic"><Icon name="up" size={18} /><span class="dot" aria-hidden="true"></span></span>
        <span class="lbl">{t("ui.update.label")}</span>
      </button>
    {/if}

    {#if app.info && !app.info.is_admin}
      <button class="admin" title={t("ui.admin.restart")} disabled={elevating || app.busy} onclick={elevate}>
        <Icon name="shield" size={16} />
        <span>{elevating ? "…" : t("ui.admin.label")}</span>
      </button>
    {:else if app.info?.is_admin}
      <span class="admin on" title={t("ui.admin.running")}><Icon name="shield" size={16} /></span>
    {/if}

    <button
      class="item small"
      class:on={app.view === "about"}
      data-section="about"
      title={t("ui.about.title")}
      aria-label={t("ui.about.title")}
      aria-current={app.view === "about" ? "page" : undefined}
      onclick={() => (app.view = "about")}
    >
      <span class="ic"><Icon name="info" size={18} /></span>
    </button>
    <button
      class="item"
      class:on={app.view === "settings"}
      data-section="settings"
      title={t("ui.nav.settings")}
      aria-current={app.view === "settings" ? "page" : undefined}
      onclick={() => (app.view = "settings")}
    >
      <span class="ic"><Icon name="settings" size={20} /></span>
      <span class="lbl">{t("ui.nav.settings")}</span>
    </button>
  </nav>

  <main>
    <div class="glow" aria-hidden="true"></div>
    <TitleBar />
    {#if app.error}
      <div class="banner" role="alert" transition:slide>
        <Icon name="alert" size={16} />
        <span>{app.error}</span>
        <button class="icon-btn" onclick={() => (app.error = null)} aria-label={t("ui.common.close")}><Icon name="x" size={14} /></button>
      </div>
    {/if}
    {#if app.notice}
      <div class="banner notice" role="status" transition:slide>
        <Icon name="info" size={16} />
        <span>{app.notice}</span>
        <button class="icon-btn" onclick={() => (app.notice = null)} aria-label={t("ui.common.close")}><Icon name="x" size={14} /></button>
      </div>
    {/if}
    {#key app.view}
      <div class="page">
        {#if app.view === "home"}
          <Home />
        {:else if app.view === "clean"}
          <Clean />
        {:else if app.view === "space"}
          <Space />
        {:else if app.view === "dupes"}
          <Dupes />
        {:else if app.view === "startup"}
          <Startup />
        {:else if app.view === "exclusions"}
          <Exclusions />
        {:else if app.view === "about"}
          <About />
        {:else}
          <SettingsView />
        {/if}
      </div>
    {/key}
  </main>
</div>

{#if app.loaded && !app.settings.onboarded}
  <div out:fade={{ duration: 260 }}><Wizard /></div>
{/if}

<ContextMenu />
<Toaster />

{#if update.open}
  <UpdateDialog />
{/if}

<style>
  .shell { display: grid; grid-template-columns: 84px minmax(0, 1fr); height: 100vh; }
  .rail {
    position: relative; overflow-y: auto; overflow-x: hidden; scrollbar-width: none;
    background: var(--bg-rail); border-right: 1px solid var(--line);
    display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 16px 0 12px;
  }
  .logo { margin: 4px 0 18px; pointer-events: none; filter: drop-shadow(0 6px 14px rgb(37 99 235 / 0.35)); }
  .item {
    width: 72px; padding: 6px 0 7px; border: 0; background: none; cursor: pointer;
    display: flex; flex-direction: column; align-items: center; gap: 5px; color: var(--text-3);
    border-radius: 12px; flex-shrink: 0;
  }
  .item, .item .ic { transition: color 0.2s, background 0.15s; }
  .ic { position: relative; z-index: 1; width: 40px; height: 40px; border-radius: 12px; display: grid; place-items: center; }
  .ic :global(svg) { transition: transform 0.25s var(--ease); }
  .item:hover .ic :global(svg) { transform: scale(1.08); }
  .item:active .ic :global(svg) { transform: scale(0.9); }
  .lbl { font-size: 11px; font-weight: 500; letter-spacing: 0.01em; }
  .update { color: #22c55e; }
  .update .ic { background: rgb(34 197 94 / 0.12); }
  .dot { position: absolute; top: 6px; right: 6px; width: 8px; height: 8px; border-radius: 50%; background: #22c55e; box-shadow: 0 0 0 2px var(--bg-rail); }
  .item.small { padding: 2px 0; }
  .item.small .ic { width: 34px; height: 34px; border-radius: 10px; }
  .item:hover .ic { background: var(--hover); color: var(--text); }
  .item:hover { color: var(--text-2); }
  .item.on { color: var(--text); }
  .item.on .ic { color: #fff; background: none; }
  .marker {
    position: absolute; left: 0; top: 0; border-radius: 12px; pointer-events: none;
    background: radial-gradient(100% 80% at 30% 10%, rgb(255 255 255 / 0.28), transparent 60%), linear-gradient(145deg, var(--a), var(--b));
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.35), 0 8px 20px -8px color-mix(in srgb, var(--a) 80%, transparent);
  }
  .marker.ready { transition: transform 0.36s var(--ease), width 0.36s var(--ease), height 0.36s var(--ease); }
  .pulse {
    position: absolute; top: 3px; right: 3px; width: 8px; height: 8px; border-radius: 50%;
    background: var(--b); box-shadow: 0 0 0 2px var(--bg-rail); animation: blink 1.2s ease-in-out infinite;
  }
  @keyframes blink { 50% { opacity: 0.3; } }
  .grow { flex: 1; }
  .admin {
    display: flex; flex-direction: column; align-items: center; gap: 3px; margin-bottom: 6px;
    border: 0; background: none; color: var(--warn); font-size: 10px; font-weight: 600; cursor: pointer;
    padding: 6px 8px; border-radius: 10px;
  }
  .admin:hover:not(:disabled) { background: var(--hover); }
  .admin.on { color: var(--ok); cursor: default; }

  main { position: relative; display: flex; flex-direction: column; min-width: 0; overflow: hidden; }
  .glow {
    position: absolute; inset: 0; pointer-events: none;
    background:
      radial-gradient(700px 380px at 50% -8%, color-mix(in srgb, var(--a) 20%, transparent), transparent 70%),
      radial-gradient(500px 300px at 85% 0%, color-mix(in srgb, var(--b) 10%, transparent), transparent 70%);
    transition: background 0.4s;
  }
  .page { position: relative; flex: 1; display: flex; flex-direction: column; min-height: 0; animation: enter 0.28s var(--ease); }
  @keyframes enter { from { opacity: 0; transform: translateY(8px); } }
  .banner {
    position: relative; z-index: 5; display: flex; align-items: center; gap: 10px; margin: 0 var(--gutter) 6px; padding: 8px 8px 8px 14px;
    border-radius: 10px; background: color-mix(in srgb, var(--bad) 14%, var(--raise)); color: var(--bad);
    border: 1px solid color-mix(in srgb, var(--bad) 30%, transparent);
  }
  .banner span { flex: 1; min-width: 0; overflow-wrap: anywhere; max-height: 5.8em; overflow: auto; user-select: text; }
  .banner.notice { background: color-mix(in srgb, var(--warn) 12%, var(--raise)); color: var(--warn); border-color: color-mix(in srgb, var(--warn) 30%, transparent); }

  /* Ventana baja: primero se juntan los botones; luego sólo quedan los iconos. */
  @media (max-height: 799px) {
    .rail { gap: 2px; padding: 10px 0 8px; }
    .logo { margin: 2px 0 8px; }
    .item { padding: 3px 0 4px; gap: 2px; }
    .ic { width: 36px; height: 36px; border-radius: 11px; }
    .admin { margin-bottom: 0; padding: 4px 8px; }
  }
  @media (max-height: 659px), (max-width: 760px) {
    .shell { grid-template-columns: 60px minmax(0, 1fr); }
    .item { width: 52px; padding: 2px 0; }
    .lbl, .admin span { display: none; }
  }
  @media (max-height: 500px) { .logo { display: none; } }
</style>
