// The Kanban plugin: notes with `kanban-plugin` in their frontmatter (the Obsidian Kanban
// plugin's boards) open as boards. Cards are tasks, so their dates are on the timeline, and a
// board can open the timeline with one lane per list.

import { render } from "solid-js/web";
import { currentPath, hasFileView, openViewWith } from "../../actions";
import type { PluginSpec } from "../../plugins";
import { notify } from "../../state";
import { BoardView, newBoard } from "./board";
import { emptyBoard } from "./model";

export const kanbanPlugin: PluginSpec = {
  id: "kanban",
  name: "Kanban",
  description: "Boards of cards in lists, in the Obsidian Kanban plugin's format. Cards are tasks: their dates show on the deadline timeline, and a board opens the timeline with one lane per list.",
  defaultEnabled: true,
  settings: [
    { key: "lane_width", type: "number", name: "List width", desc: "The width of each list.", default: 272, min: 180, max: 600, unit: "px" },
    { key: "show_archive", type: "toggle", name: "Show the archive", desc: "Show archived cards as a last list.", default: false },
  ],
  activate(ctx) {
    ctx.registerFileView({ hint: "kanban", title: "Board", mount: (el, vctx) => render(() => <BoardView ctx={vctx} plugin={ctx} />, el) });
    ctx.registerCommand(
      { id: "kanban:new", title: "New Kanban board", run: () => newBoard(emptyBoard) },
      {
        id: "kanban:timeline",
        title: "Show this board on the timeline",
        run: () => {
          const p = currentPath();
          if (!p || !hasFileView(p)) return notify("Open a Kanban board first", "warn");
          openViewWith("timeline", { filter: `path includes ${p.replace(/\.md$/i, "")}`, lanes: "column", done: false });
        },
      },
    );
  },
};
