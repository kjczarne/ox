// Answers the core's questions about the editor, which agents ask through MCP: the active note
// (with unsaved edits), the selection, and requests to open a note. "Active" is the last note
// the user was in, so asking from the terminal pane still gives the note beside it.

import { api } from "./api";
import { getDoc } from "./docs";
import { existingEditor, type TabEditor } from "./editor/tabeditor";
import { activeLeaf, activeTab, findLeaf, leafOfTab, leaves, navTarget, noteTab, panelOf } from "./layout";
import { isViewPath } from "./plugins";
import { approveRun } from "./plugins/sendto/approve";
import type { OxEvent } from "./types";

let lastNoteTab: string | null = null;

/** An editor for a note took focus. */
export function noteFocused(tabId: string) {
  lastNoteTab = tabId;
}

const MAX_TEXT = 400_000;

/** The note editor agents and commands mean by "the active note". */
export function activeNoteEditor(): TabEditor | undefined {
  return noteEditor();
}

function noteEditor(): TabEditor | undefined {
  const cur = activeTab();
  if (cur?.path && !isViewPath(cur.path)) {
    const ed = existingEditor(cur.id);
    if (ed?.path) return ed;
  }
  // A panel's own tab (the Agent chat moved into a pane): the note the panels show.
  if (panelOf(cur?.path)) {
    const t = noteTab();
    const ed = t && existingEditor(t.id);
    if (ed?.path) return ed;
  }
  if (lastNoteTab && leafOfTab(lastNoteTab)) {
    const ed = existingEditor(lastNoteTab);
    if (ed?.path) return ed;
  }
  // Any visible note.
  for (const l of leaves()) {
    const t = l.tabs[l.active];
    const ed = t && existingEditor(t.id);
    if (ed?.path) return ed;
  }
  return undefined;
}

function selectionOf(ed: TabEditor) {
  const s = ed.view.state;
  const { from, to, head } = s.selection.main;
  const text = s.sliceDoc(from, to);
  return {
    path: ed.path,
    text: text.length > MAX_TEXT ? text.slice(0, MAX_TEXT) : text,
    truncated: text.length > MAX_TEXT,
    from_line: s.doc.lineAt(from).number - 1,
    to_line: s.doc.lineAt(to).number - 1,
    cursor_line: s.doc.lineAt(head).number - 1,
  };
}

async function answer(method: string, params: any): Promise<unknown> {
  switch (method) {
    case "editor.active": {
      const ed = noteEditor();
      const open = [...new Set(leaves().flatMap((l) => l.tabs.map((t) => t.path).filter((p): p is string => !!p && !isViewPath(p))))];
      const pinned = leaves()
        .filter((l) => l.pinned)
        .map((l) => l.tabs[l.active]?.path)
        .filter((p): p is string => !!p && !isViewPath(p));
      if (!ed?.path) return { path: null, open, pinned };
      const s = ed.view.state;
      const content = s.doc.toString();
      const sel = selectionOf(ed);
      return {
        path: ed.path,
        dirty: !!getDoc(ed.path)?.dirty(),
        focused: document.hasFocus() && ed.view.hasFocus,
        cursor: { line: sel.cursor_line },
        selection: { text: sel.text, from_line: sel.from_line, to_line: sel.to_line },
        content: params?.include_content === false ? undefined : content.length > MAX_TEXT ? content.slice(0, MAX_TEXT) : content,
        truncated: content.length > MAX_TEXT,
        open,
        pinned,
      };
    }
    case "editor.selection": {
      const ed = noteEditor();
      return ed?.path ? selectionOf(ed) : { path: null };
    }
    case "editor.open": {
      const path = String(params?.path ?? "");
      if (!path) throw new Error("no path");
      // Open beside the note the user was in, never over a terminal or other view, and leave
      // focus where it is (they may be typing to the agent).
      const { openPath } = await import("./actions");
      const last = lastNoteTab ? leafOfTab(lastNoteTab) : undefined;
      const leafId = last && !last.pinned ? last.id : navTarget().leafId;
      const leaf = findLeaf(leafId) ?? activeLeaf();
      const cur = leaf?.tabs[leaf.active];
      const mode = params?.new_tab || (cur && isViewPath(cur.path)) ? "tab" : "current";
      await openPath(path, { leafId: leaf?.id, mode, target: typeof params?.line === "number" ? { line: params.line } : undefined, focus: false });
      return { opened: path };
    }
    case "sendto.approve": {
      // An agent wants to run a command line this device has not run (Send to): the user decides.
      const p = params ?? {};
      return {
        approved: await approveRun({ program: String(p.program ?? ""), path: String(p.path ?? ""), line: String(p.line ?? ""), cwd: String(p.cwd ?? ""), agent: String(p.agent || "An agent") }),
      };
    }
    case "agent.approve": {
      // The chat agent wants to change a note: the user decides.
      const { approveAgentChange } = await import("./plugins/agent/approve");
      return { approved: await approveAgentChange(params?.tool ?? "", params?.args ?? {}) };
    }
    default:
      throw new Error(`unknown request ${method}`);
  }
}

export async function handleUiRequest(e: OxEvent) {
  if (e.id == null) return;
  try {
    await api.uiReply(e.id, await answer(e.method ?? "", e.params));
  } catch (err) {
    await api.uiReply(e.id, null, (err as Error)?.message ?? String(err)).catch(() => {});
  }
}
