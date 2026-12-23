<script lang="ts">
  // Avisos breves, abajo en el centro (ver lib/toast.svelte.ts).
  import { flip, pop } from "../lib/motion";
  import { toasts } from "../lib/toast.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="toasts" role="status" aria-live="polite">
  {#each toasts.list as x (x.id)}
    <div class="toast" transition:pop={{ y: 14 }} animate:flip={{ duration: 200 }}>
      <span class="ic"><Icon name={x.icon} size={15} /></span>
      <span>{x.text}</span>
      {#if x.action}
        {@const act = x.action}
        <button
          class="link"
          onclick={() => {
            toasts.dismiss(x.id);
            act.run();
          }}>{act.label}</button
        >
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed; left: 0; right: 0; bottom: 22px; z-index: 50; pointer-events: none;
    display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 0 var(--pad);
  }
  .toast {
    pointer-events: auto; display: flex; align-items: center; gap: 10px; max-width: 100%; padding: 9px 16px 9px 12px;
    border-radius: 99px; font-size: 13px; background: color-mix(in srgb, var(--raise-2) 94%, transparent); backdrop-filter: blur(16px);
    border: 1px solid var(--line-2); box-shadow: 0 16px 40px -12px rgb(0 0 0 / 0.5);
  }
  .ic { color: var(--ok); display: grid; }
  .link { font-weight: 600; margin-left: 4px; }
</style>
