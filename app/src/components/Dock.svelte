<script lang="ts">
  // Barra inferior: acción secundaria a la izquierda, botón circular al
  // centro y un resumen a la derecha. Siempre en el mismo sitio.
  import type { Snippet } from "svelte";

  interface Props {
    left?: Snippet;
    center?: Snippet;
    right?: Snippet;
  }
  let { left, center, right }: Props = $props();
</script>

<div class="dock">
  <div class="side">{@render left?.()}</div>
  <div class="center">{@render center?.()}</div>
  <div class="side right">{@render right?.()}</div>
</div>

<style>
  .dock {
    display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 20px;
    padding: 14px var(--gutter) 22px; flex-shrink: 0; position: relative;
  }
  .side { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .right { justify-content: flex-end; text-align: right; }
  .center { display: grid; place-items: center; min-height: var(--action, 92px); }
  /* Ventana baja: botón más pequeño para dejar sitio a la lista. */
  @media (max-height: 680px) {
    .dock { --action: 74px; padding-top: 12px; padding-bottom: 14px; }
  }
  @media (max-height: 540px), (max-width: 680px) {
    .dock { --action: 46px; gap: 14px; padding-top: 10px; padding-bottom: 14px; }
  }
</style>
