// What is being dragged over the panes: a tab, a file from the file tree, or a panel from a
// sidebar (`draggingPanel` in sidebars.ts). HTML drag and drop hides the payload during dragover,
// so the drag sources record it here.

import { createSignal } from "solid-js";
import { setDraggingPanel } from "./sidebars";

export const [draggingTab, setDraggingTab] = createSignal<{ tabId: string; leafId: string } | null>(null);
export const [draggingPath, setDraggingPath] = createSignal<string | null>(null);

export function endPaneDrag() {
  setDraggingTab(null);
  setDraggingPath(null);
  setDraggingPanel(null);
}

/** Where a drop on a pane goes: one of its halves (a new pane there), or into it as a tab. */
export type DropZone = "left" | "right" | "top" | "bottom" | "center";

/** The zone under the pointer: the nearest edge within a quarter of the pane, else the centre. */
export function zoneAt(x: number, y: number, rect: { left: number; top: number; width: number; height: number }): DropZone {
  const fx = (x - rect.left) / Math.max(1, rect.width);
  const fy = (y - rect.top) / Math.max(1, rect.height);
  const edges: [DropZone, number][] = [
    ["left", fx],
    ["right", 1 - fx],
    ["top", fy],
    ["bottom", 1 - fy],
  ];
  edges.sort((a, b) => a[1] - b[1]);
  return edges[0][1] < 0.25 ? edges[0][0] : "center";
}

// A dragged tab's button can disappear mid-drag (it moves to another pane), so its own dragend
// may never fire: end every drag when the browser says the drag is over.
let installed = false;
export function installDragCleanup() {
  if (installed) return;
  installed = true;
  const end = () => setTimeout(endPaneDrag, 0);
  window.addEventListener("dragend", end, true);
  window.addEventListener("drop", end, true);
}
