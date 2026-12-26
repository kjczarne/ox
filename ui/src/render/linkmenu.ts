// The right-click menu of a link, in the editor and in rendered content: open it here, in a new
// tab or in a split, or copy it.

import { host, type OpenMode } from "./host";
import type { MenuItem } from "./menu";

export interface MenuLink {
  /** Follow the link. */
  open: (mode: OpenMode) => void;
  /** What Copy puts on the clipboard. */
  copy: string;
  /** What `copy` is: a link as notes write it, a web address, or a note's path. */
  kind: "link" | "url" | "path";
}

const COPY = { link: "Copy link", url: "Copy address", path: "Copy path" };

/** A web address opens in the browser, so it has no tab or split to choose. */
export function linkMenuItems(l: MenuLink): MenuItem[] {
  const items: MenuItem[] =
    l.kind === "url"
      ? [{ label: "Open", run: () => l.open("current") }]
      : [
          { label: "Open", run: () => l.open("current") },
          { label: "Open in new tab", run: () => l.open("tab") },
          { label: "Open in split", run: () => l.open("split-right") },
        ];
  items.push({
    label: COPY[l.kind],
    run: () =>
      void navigator.clipboard.writeText(l.copy).then(
        () => host.notify(`Copied ${l.copy}`),
        () => host.notify("The clipboard could not be written", "error"),
      ),
  });
  return items;
}
