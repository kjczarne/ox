// The terminal plugin: shells in tabs, and Claude Code beside your notes.

import { openPath } from "../../actions";
import { activeNoteEditor } from "../../bridge";
import { activeTab, leaves, markActive, selectTab } from "../../layout";
import { definePlugin } from "../../plugins";
import manifest from "./plugin.json";
import { notify } from "../../state";
import { lastTerminal, mountTerminal, pasteInto, queueLaunch } from "./terminal";

/** Open a terminal tab, split beside the current pane unless asked for a plain tab. */
async function openTerminal(where: string, launch: { run?: string; title?: string }) {
  queueLaunch(launch);
  const cur = activeTab();
  const mode = !cur?.path ? "current" : where === "down" ? "split-down" : where === "tab" ? "tab" : "split-right";
  await openPath("ox:terminal", { mode });
}

function focusTerminal(): boolean {
  for (const l of leaves()) {
    const i = l.tabs.findIndex((t) => t.path === "ox:terminal");
    if (i >= 0) {
      markActive(l.id);
      selectTab(l.id, i);
      requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-leaf="${l.id}"] .ox-terminal textarea`)?.focus());
      return true;
    }
  }
  return false;
}

export const shared = { queueLaunch };

export const terminalPlugin = definePlugin(manifest, {
  shared,
  activate(ctx) {
    ctx.registerView({ id: "terminal", title: "Terminal", mount: (el, vctx) => mountTerminal(el, vctx, ctx) });
    ctx.registerCommand(
      { id: "terminal:open", title: "Open a terminal", run: () => openTerminal(ctx.settings().placement, {}) },
      {
        id: "terminal:claude",
        title: "Start Claude Code in a terminal",
        run: () => openTerminal(ctx.settings().placement, { run: ctx.settings().claude_command || "claude", title: "Claude Code" }),
      },
      {
        id: "terminal:focus",
        title: "Focus the terminal",
        run: () => {
          if (!focusTerminal()) void openTerminal(ctx.settings().placement, {});
        },
      },
      {
        id: "terminal:send-context",
        title: "Send the note and selection to the terminal",
        run: () => {
          const ed = activeNoteEditor();
          const t = lastTerminal();
          if (!t) return notify("Open a terminal first (Start Claude Code in a terminal)", "warn");
          if (!ed?.path) return notify("Open a note first", "warn");
          const s = ed.view.state;
          const { from, to } = s.selection.main;
          let text = `@${ed.path} `;
          if (to > from) {
            const a = s.doc.lineAt(from).number;
            const b = s.doc.lineAt(to).number;
            const quoted = s
              .sliceDoc(from, to)
              .split("\n")
              .map((l) => `> ${l}`)
              .join("\n");
            text = `In @${ed.path}, lines ${a}–${b}:\n${quoted}\n`;
          }
          pasteInto(t, text);
          focusTerminal();
        },
      },
    );
  },
});
