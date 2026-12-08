// The Table tab plugin: a note's table in a tab of its own, every row and depth tag as written,
// edited cell by cell. For a table that is not edited in place (one with depth tags in it, which
// live preview draws at the tab's depth), and for a long or wide one. Rendered tables get a
// button for it beside "Edit source"; `table:tab` opens the table the cursor is in.

import { isMarkdownPath } from "../../notekind";
import type { EditorView } from "@codemirror/view";
import { currentEditor, focusActive, openViewWith, stem } from "../../actions";
import { setTableTabCommand, setTableTabOpener } from "../../editor/tablegrid";
import { leaves, markActive, selectTab } from "../../layout";
import type { PluginSpec } from "../../plugins";
import { refreshRenderedBlocks } from "../../plugins";
import { notify } from "../../state";
import { findTables, tableAtLine, tabTitle } from "./model";
import { mountTableTab, tableTabCommand } from "./view";

/** Open the table at a line of a note (counted from 0) in a tab, or go to its tab. */
function openTable(path: string, text: string, line: number) {
  const spots = findTables(text);
  const i = tableAtLine(spots, text, line);
  if (i < 0) return notify("No table here to open in a tab (one in a quote or a list is edited in the note)", "warn");
  for (const l of leaves()) {
    const k = l.tabs.findIndex((t) => t.path === "ox:table" && t.view?.path === path && t.view?.index === i);
    if (k >= 0) {
      markActive(l.id);
      selectTab(l.id, k);
      focusActive();
      return;
    }
  }
  openViewWith("table", { path, index: i, header: spots[i].header, title: tabTitle(stem(path), i, spots.length) }, "tab");
}

/** The table the cursor (or the cell being edited in place) is in, in the note shown. */
function openAtCursor() {
  const ed = currentEditor();
  if (!ed?.path || !isMarkdownPath(ed.path)) return notify("Open a note with a table first", "warn");
  const v: EditorView = ed.view;
  const block = (document.activeElement as HTMLElement | null)?.closest?.(".cm-ox-block");
  let pos = v.state.selection.main.head;
  if (block && v.contentDOM.contains(block)) {
    try {
      pos = v.posAtDOM(block);
    } catch {
      // The cursor's place, then.
    }
  }
  openTable(ed.path, v.state.doc.toString(), v.state.doc.lineAt(pos).number - 1);
}

export const tableTabPlugin: PluginSpec = {
  id: "tabletab",
  name: "Table tab",
  description:
    "A note's table in a tab of its own: every row, and the depth tags (3DMD) as written, in a grid edited cell by cell, the note following as you type. For a table with depth tags, which is not edited in place, or a long or wide one. A button on rendered tables, or table:tab.",
  defaultEnabled: true,
  settings: [],
  views: [{ id: "table", title: "Table" }],
  activate(ctx) {
    ctx.registerView({ id: "table", title: "Table", mount: (el, vctx) => mountTableTab(el, vctx) });
    ctx.registerCommand({ id: "table:tab", title: "Table: edit in a tab of its own", run: () => openAtCursor() });
    setTableTabOpener((view, from, path) => openTable(path, view.state.doc.toString(), view.state.doc.lineAt(from).number - 1));
    setTableTabCommand(tableTabCommand);
    refreshRenderedBlocks();
    ctx.onDisable(() => {
      setTableTabOpener(null);
      setTableTabCommand(null);
      refreshRenderedBlocks();
    });
  },
};
