// The window has no Windows title bar: the top bar drags it, and
// WindowButtons.svelte minimizes, maximizes and closes it.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauri } from "./backend";

/** The app's own window; null in the browser preview, which has none. */
export const appWindow = isTauri ? getCurrentWindow() : null;

/** What a press on the bar is meant for, rather than for moving the window. */
const CONTROLS = "button, input, select, textarea, a, label, summary, .menu, [role='alert']";

/** For a bar's mousedown: drags the window by the bar's empty parts, and
 *  maximizes or restores it on a double click, as a title bar does. */
export function dragWindow(e: MouseEvent) {
  if (!appWindow || e.button !== 0) return;
  if ((e.target as Element).closest(CONTROLS)) return;
  e.preventDefault();
  if (e.detail === 2) {
    appWindow.toggleMaximize().catch(console.error);
    return;
  }
  // Windows takes over the press, so no click would come to close open menus.
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  (e.currentTarget as HTMLElement).click();
  appWindow.startDragging().catch(console.error);
}
