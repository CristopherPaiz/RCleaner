<script lang="ts">
  // Cifra grande de bytes con la unidad en pequeño. Al cambiar, cuenta hasta
  // el valor nuevo (con `from`, también al aparecer).
  import { untrack } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { Tween } from "svelte/motion";
  import { splitBytes } from "../lib/format";
  import { ms } from "../lib/motion";

  interface Props {
    bytes: number;
    from?: number;
    duration?: number;
  }
  let { bytes, from, duration = 420 }: Props = $props();

  const shown = new Tween(untrack(() => from ?? bytes), { easing: cubicOut });
  $effect(() => {
    // Hacia cero no se cuenta: pasaría por todas las unidades.
    void shown.set(bytes, { duration: bytes === 0 ? 0 : ms(duration) });
  });
  const parts = $derived(splitBytes(shown.current, bytes));
</script>

<span class="amount num">{parts[0]}<span class="unit">{parts[1]}</span></span>

<style>
  .amount { white-space: nowrap; }
  .unit { font-size: 0.45em; font-weight: 500; color: var(--text-2); margin-left: 0.32em; letter-spacing: 0; }
</style>
