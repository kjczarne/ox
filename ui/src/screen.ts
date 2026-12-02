// The screen's size class: a phone (or a desktop window as narrow as one) gets one pane, the
// sidebars as drawers and a bottom bar instead of the status bar. No DOM needed to import it.

import { createSignal } from "solid-js";

/** Below this width, Ox lays itself out for a phone. */
export const PHONE_WIDTH = 700;

const query = typeof matchMedia === "function" ? matchMedia(`(max-width: ${PHONE_WIDTH}px)`) : null;

/** Whether the window is phone-sized. */
export const [narrow, setNarrow] = createSignal(!!query?.matches);
query?.addEventListener("change", (e) => setNarrow(e.matches));

/** A touch screen as the main pointer (a phone or tablet): focusing the editor on its own would
 * bring up the on-screen keyboard, so Ox leaves focus to the user's taps. */
export function touchScreen(): boolean {
  return typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
}
