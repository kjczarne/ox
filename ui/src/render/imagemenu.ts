// What an image from the vault does under the mouse, in a note or in its own tab: the middle
// button or Ctrl+click opens it in a new tab, Alt+click to the right, and right-click offers
// those, the default app, the file tree and its path.

import { api } from "../api";
import { features } from "../state";
import { host, type OpenMode } from "./host";
import { popupMenu, type MenuItem } from "./menu";

/** The menu for an image at vault path `path`. */
export function imageMenuItems(path: string): MenuItem[] {
  const items: MenuItem[] = [
    { label: "Open in new tab", run: () => host.open(path, { mode: "tab" }) },
    { label: "Open in split", run: () => host.open(path, { mode: "split-right" }) },
  ];
  if (features().open_external) {
    items.push({ label: "Open with default app", run: () => void openExternal(path) });
  }
  items.push(
    { label: "Reveal in file tree", run: () => host.reveal(path) },
    {
      label: "Copy path",
      run: () =>
        void navigator.clipboard.writeText(path).then(
          () => host.notify(`Copied ${path}`),
          () => host.notify("The clipboard could not be written", "error"),
        ),
    },
  );
  return items;
}

export function openExternal(path: string): Promise<void> {
  return api.openExternal(path).catch((e) => host.notify(`${path} could not be opened: ${e?.message ?? e}`, "error"));
}

/** How a click opens the image: a new tab for the middle button or Ctrl/Cmd, to the right
 * with Alt; a plain click does nothing. */
function clickMode(e: MouseEvent): OpenMode | null {
  if (e.button === 1 || (e.button === 0 && (e.ctrlKey || e.metaKey))) return "tab";
  if (e.button === 0 && e.altKey) return "split-right";
  return null;
}

/** A mouse button pressed on the image at `path`. */
export function imageMouseDown(e: MouseEvent, path: string) {
  const mode = clickMode(e);
  if (!mode) return;
  e.preventDefault();
  e.stopPropagation();
  host.open(path, { mode });
}

/** No middle-click paste or autoscroll. */
export function imageAuxClick(e: MouseEvent) {
  if (e.button === 1) e.preventDefault();
}

export function imageContextMenu(e: MouseEvent, path: string) {
  e.preventDefault();
  e.stopPropagation();
  popupMenu(imageMenuItems(path), { x: e.clientX, y: e.clientY });
}

/** Give an image element the clicks and the menu above. */
export function wireImage(img: HTMLElement, path: string) {
  img.dataset.path = path;
  img.addEventListener("mousedown", (e) => imageMouseDown(e, path));
  img.addEventListener("auxclick", imageAuxClick);
  img.addEventListener("contextmenu", (e) => imageContextMenu(e, path));
}
