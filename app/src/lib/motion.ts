// Animaciones de la interfaz. Todas pasan por `ms`: con las animaciones de
// Windows desactivadas (`prefers-reduced-motion`) no duran nada.
import { cubicOut } from "svelte/easing";
import { flip as svelteFlip, type FlipParams } from "svelte/animate";
import { prefersReducedMotion } from "svelte/motion";
import { fade as svelteFade, slide as svelteSlide, type FadeParams, type SlideParams } from "svelte/transition";

/** Duración en ms, o 0 si el usuario pidió menos movimiento. */
export const ms = (duration: number) => (prefersReducedMotion.current ? 0 : duration);

/** Cambio de icono o texto: el viejo se encoge y difumina, el nuevo crece desde el desenfoque. */
export function morph(_node: Element, { duration = 380, scale = 0.55, blur = 8, rotate = 0 } = {}) {
  return {
    duration: ms(duration),
    easing: cubicOut,
    css: (t: number, u: number) =>
      `opacity:${t};filter:blur(${u * blur}px);transform:scale(${scale + (1 - scale) * t}) rotate(${u * rotate}deg)`,
  };
}

export const fade = (node: Element, p: FadeParams = {}) =>
  svelteFade(node, { ...p, duration: ms(p.duration ?? 160), delay: ms(p.delay ?? 0) });

/** Desplegar y plegar. `rows`: con listas muy largas no se anima (mover miles de filas va a tirones). */
export function slide(node: Element, { rows = 0, ...p }: SlideParams & { rows?: number } = {}) {
  return svelteSlide(node, { easing: cubicOut, ...p, duration: rows > 80 ? 0 : ms((p.duration as number) ?? 220) });
}

/** Entrada y salida de diálogos y avisos flotantes. */
export function pop(_node: Element, { duration = 180, y = 8, scale = 0.97 } = {}) {
  return {
    duration: ms(duration),
    easing: cubicOut,
    css: (t: number, u: number) => `opacity:${t};transform:translateY(${u * y}px) scale(${scale + (1 - scale) * t})`,
  };
}

/** Las filas se deslizan a su sitio nuevo al reordenarse. */
export const flip = (node: Element, pos: { from: DOMRect; to: DOMRect }, p: FlipParams = {}) =>
  svelteFlip(node, pos, { easing: cubicOut, ...p, duration: ms((p.duration as number) ?? 260) });
