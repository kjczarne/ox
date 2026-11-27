// The terminal plugin: shells in tabs, and Claude Code beside your notes.

import { openPath } from "../../actions";
import { activeNoteEditor } from "../../bridge";
import { activeTab, leaves, markActive, selectTab } from "../../layout";
import type { PluginSpec } from "../../plugins";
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

export const terminalPlugin: PluginSpec = {
  id: "terminal",
  name: "Terminal",
  description: "Shells in tabs, in the vault folder, for running Claude Code next to your notes. Claude Code reaches Ox through its MCP server.",
  defaultEnabled: true,
  views: [{ id: "terminal", title: "Terminal" }],
  settings: [
    { key: "shell", type: "text", name: "Shell", desc: "The command a terminal runs. Empty: your login shell ($SHELL).", default: "", placeholder: "/bin/bash" },
    { key: "claude_command", type: "text", name: "Claude Code command", desc: "What “Start Claude Code” types into a new terminal.", default: "claude" },
    {
      key: "placement",
      type: "select",
      name: "New terminals open",
      default: "right",
      options: [
        { value: "right", label: "In a split to the right" },
        { value: "down", label: "In a split below" },
        { value: "tab", label: "In a new tab" },
      ],
    },
    { key: "font_size", type: "number", name: "Font size", default: 13, min: 8, max: 32, unit: "px" },
    { key: "scrollback", type: "number", name: "Scrollback", desc: "Lines kept above the screen.", default: 5000, min: 100, max: 100000, unit: "lines" },
  ],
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
};
