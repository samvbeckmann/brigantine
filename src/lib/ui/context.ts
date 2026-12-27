// What a right-click offers on things that have more to it than text. Give an
// element its entries with `use:context`; ContextMenu.svelte shows them, in
// the desktop app only: the players' page keeps the browser's own menu.
import type { Component } from "svelte";

export interface ContextItem {
  label: string;
  icon?: Component<{ size?: number }>;
  /** The keys that do the same. */
  keys?: string;
  disabled?: boolean;
  run: () => void;
}

export type ContextItems = (el: HTMLElement) => ContextItem[];

const offers = new WeakMap<Element, ContextItems>();

export function context(el: HTMLElement, items: ContextItems) {
  offers.set(el, items);
  return {
    update: (items: ContextItems) => void offers.set(el, items),
    destroy: () => void offers.delete(el),
  };
}

/** The entries of the nearest thing around `el` that has some. */
export function offered(el: Element | null): ContextItem[] {
  for (; el; el = el.parentElement) {
    const items = offers.get(el);
    if (items) return items(el as HTMLElement);
  }
  return [];
}

export function copyText(text: string) {
  navigator.clipboard.writeText(text).catch(console.error);
}
