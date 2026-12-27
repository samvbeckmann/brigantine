const CONTROL = "button, summary, a, input";

/** Keeps a tap in a list on what the finger went down on. Safari on phones
 *  can hand the click to a neighbor: when the finger is on something not
 *  clickable, like an opened row's details, or when rows move during the
 *  tap. Such a click goes back to the control touched, or nowhere if there
 *  was none. */
export function ownTaps(node: HTMLElement) {
  /** The control under the finger; undefined when no press is under way. */
  let pressed: Element | null | undefined;
  const control = (e: Event) => (e.target instanceof Element ? e.target.closest(CONTROL) : null);

  const down = (e: PointerEvent) => (pressed = control(e));
  const cancel = () => (pressed = undefined);
  const click = (e: MouseEvent) => {
    const from = pressed;
    pressed = undefined;
    const to = control(e);
    // Without a press it came from the keyboard, a screen reader or code.
    if (from === undefined || e.detail === 0 || !to || to === from) return;
    e.preventDefault();
    e.stopPropagation();
    if (from instanceof HTMLElement && from.isConnected) from.click();
  };

  node.addEventListener("pointerdown", down, true);
  node.addEventListener("pointercancel", cancel, true);
  node.addEventListener("click", click, true);
  return {
    destroy() {
      node.removeEventListener("pointerdown", down, true);
      node.removeEventListener("pointercancel", cancel, true);
      node.removeEventListener("click", click, true);
    },
  };
}
