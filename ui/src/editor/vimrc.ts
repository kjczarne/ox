// Vim integration: Ox's own Vim keys and ex commands, and the user's vimrc (`.ox/vimrc`, else
// `.obsidian.vimrc`). Supports map/nmap/imap/vmap and their noremap forms, unmap,
// `let mapleader`, `set clipboard=unnamed[plus]`, other `set` options, and
// `exmap <name> <command-id>` (or `exmap <name> obcommand <obsidian-id>`).

import { foldAll, foldCode, toggleFold, unfoldAll, unfoldCode } from "@codemirror/language";
import type { EditorView } from "@codemirror/view";
import { Vim } from "@replit/codemirror-vim";
import { getCommand, runCommand } from "../commands";

const cmView = (cm: any): EditorView => cm.cm6 as EditorView;

let clipboardSync = false;
let obsidianIds: Record<string, string> = {};

function exCommand(id: string) {
  return () => {
    void runCommand(id);
  };
}

function defineBuiltins() {
  const action = (name: string, keys: string, fn: (cm: any) => void, context = "normal") => {
    Vim.defineAction(name, (cm: any) => fn(cm));
    Vim.mapCommand(keys, "action", name, {}, { context });
  };
  action("oxFollowLink", "gf", () => void runCommand("editor:follow-link"));
  // `<C-w>gf` is Vim's own; it needs Ctrl+W free, which closes the tab by default.
  for (const [name, keys] of [["oxFollowLinkTab", "gF"], ["oxFollowLinkTabWin", "<C-w>gf"]]) action(name, keys, () => void runCommand("editor:follow-link-tab"));
  action("oxTabNext", "gt", () => void runCommand("tab:next"));
  action("oxTabPrev", "gT", () => void runCommand("tab:prev"));
  action("oxFoldToggle", "za", (cm) => toggleFold(cmView(cm)));
  action("oxFoldClose", "zc", (cm) => foldCode(cmView(cm)));
  action("oxFoldOpen", "zo", (cm) => unfoldCode(cmView(cm)));
  action("oxFoldAll", "zM", (cm) => foldAll(cmView(cm)));
  action("oxUnfoldAll", "zR", (cm) => unfoldAll(cmView(cm)));
  const win: [string, string][] = [
    ["h", "pane:focus-left"],
    ["j", "pane:focus-down"],
    ["k", "pane:focus-up"],
    ["l", "pane:focus-right"],
    ["v", "pane:split-right"],
    ["s", "pane:split-down"],
    ["q", "pane:close"],
    ["c", "pane:close"],
    ["w", "pane:focus-next"],
    ["o", "pane:close-others"],
    ["z", "pane:toggle-zoom"],
  ];
  for (const [k, id] of win) action(`oxWin_${k}`, `<C-w>${k}`, () => void runCommand(id));

  Vim.defineEx("write", "w", exCommand("file:save"));
  Vim.defineEx("wall", "wa", exCommand("file:save-all"));
  Vim.defineEx("quit", "q", exCommand("tab:close"));
  Vim.defineEx("wq", "wq", async () => {
    await runCommand("file:save");
    await runCommand("tab:close");
  });
  Vim.defineEx("xit", "x", async () => {
    await runCommand("file:save");
    await runCommand("tab:close");
  });
  Vim.defineEx("edit", "e", (_cm: any, p: any) => {
    const arg = (p.argString ?? "").trim();
    if (arg) void runCommand("file:open-by-name", arg);
    else void runCommand("file:reload");
  });
  Vim.defineEx("split", "sp", exCommand("pane:split-down"));
  Vim.defineEx("vsplit", "vs", exCommand("pane:split-right"));
  Vim.defineEx("tabnew", "tabnew", exCommand("tab:new"));
  Vim.defineEx("tabnext", "tabn", exCommand("tab:next"));
  Vim.defineEx("tabprevious", "tabp", exCommand("tab:prev"));
  Vim.defineEx("bnext", "bn", exCommand("tab:next"));
  Vim.defineEx("bprevious", "bp", exCommand("tab:prev"));
  Vim.defineEx("only", "on", exCommand("pane:close-others"));
  Vim.defineEx("ox", "ox", (_cm: any, p: any) => void runCommand((p.argString ?? "").trim()));
  Vim.defineEx("obcommand", "obcommand", (_cm: any, p: any) => {
    const id = (p.argString ?? "").trim();
    void runCommand(obsidianIds[id] ?? id);
  });
}

function installClipboardSync() {
  const rc: any = Vim.getRegisterController();
  if (rc.__oxPatched) return;
  rc.__oxPatched = true;
  const push = rc.pushText.bind(rc);
  rc.pushText = (name: string | null | undefined, operator: string, text: string, linewise?: boolean, blockwise?: boolean) => {
    push(name, operator, text, linewise, blockwise);
    if (clipboardSync && (!name || name === '"' || name === "+" || name === "*") && operator === "yank") {
      navigator.clipboard?.writeText(text).catch(() => {});
    }
  };
  // With `set clipboard=unnamed[plus]`, `p` pastes what other apps copied: the registers are
  // refreshed from the system clipboard when the window gains focus.
  const refresh = () => {
    if (!clipboardSync) return;
    navigator.clipboard
      ?.readText()
      .then((t) => {
        if (!t) return;
        for (const r of ["+", "*"]) rc.getRegister(r)?.setText(t);
        if (rc.unnamedRegister?.toString() !== t) rc.unnamedRegister.setText(t, t.endsWith("\n"));
      })
      .catch(() => {});
  };
  window.addEventListener("focus", refresh);
}

function unquote(s: string): string {
  const t = s.trim();
  if ((t.startsWith('"') && t.endsWith('"')) || (t.startsWith("'") && t.endsWith("'"))) return t.slice(1, -1);
  return t;
}

const MAP = /^(n|v|x|i|o|s|c)?(nore)?map!?\s+(.+)$/;
const UNMAP = /^(n|v|x|i|o|s|c)?unmap!?\s+(\S+)$/;
const CONTEXT: Record<string, string | undefined> = { n: "normal", v: "visual", x: "visual", i: "insert", s: "visual" };

export interface VimrcResult {
  errors: string[];
  mappings: number;
}

/** Reset Vim mappings to Ox's defaults and apply a vimrc. Safe to call again on reload. */
export function applyVimrc(text: string | null, obsidian: Record<string, string>): VimrcResult {
  obsidianIds = obsidian;
  Vim.mapclear();
  defineBuiltins();
  installClipboardSync();
  clipboardSync = false;
  const errors: string[] = [];
  let leader = "\\";
  let mappings = 0;
  const lines = (text ?? "").split(/\r?\n/);
  lines.forEach((raw, i) => {
    const line = raw.trim();
    const where = `vimrc line ${i + 1}`;
    if (!line || line.startsWith('"')) return;
    const withLeader = (s: string) => s.replace(/<leader>/gi, leader);
    try {
      let m: RegExpExecArray | null;
      if ((m = /^let\s+mapleader\s*=\s*(.+)$/.exec(line))) {
        const v = unquote(m[1]);
        leader = v === " " || /^(\\<space>|<space>)$/i.test(v) ? "<Space>" : v.replace(/^\\</, "<");
        return;
      }
      if ((m = /^set\s+(.+)$/.exec(line))) {
        for (const opt of m[1].split(/\s+/)) {
          const [name, value] = opt.split("=");
          if (name === "clipboard") {
            clipboardSync = /unnamed/.test(value ?? "");
            continue;
          }
          if (value !== undefined) Vim.setOption(name, value);
          else if (name.startsWith("no")) Vim.setOption(name.slice(2), false);
          else Vim.setOption(name, true);
        }
        return;
      }
      if ((m = /^exmap\s+(\S+)\s+(.+)$/.exec(line))) {
        const name = m[1];
        let rest = m[2].trim();
        let id: string | undefined;
        if (rest.startsWith("obcommand ")) {
          const ob = rest.slice(10).trim();
          id = obsidian[ob];
          if (!id) {
            errors.push(`${where}: no Ox equivalent for Obsidian command ${ob}`);
            return;
          }
        } else {
          rest = rest.replace(/^(oxcommand|ox)\s+/, "");
          id = rest;
        }
        if (!getCommand(id)) {
          errors.push(`${where}: unknown command ${id}`);
          return;
        }
        const cmd = id;
        Vim.defineEx(name, "", () => void runCommand(cmd));
        return;
      }
      if ((m = UNMAP.exec(line))) {
        Vim.unmap(withLeader(m[2]), CONTEXT[m[1] ?? ""] as string);
        return;
      }
      if ((m = MAP.exec(line))) {
        const ctx = m[1] ? CONTEXT[m[1]] : undefined;
        if (m[1] && !ctx) {
          errors.push(`${where}: ${m[1]}map is not supported`);
          return;
        }
        let args = m[3].trim();
        while (/^<(silent|buffer|nowait|expr|unique)>\s*/i.test(args)) args = args.replace(/^<[^>]+>\s*/, "");
        const sp = args.search(/\s/);
        if (sp < 0) {
          errors.push(`${where}: mapping needs a left and a right side`);
          return;
        }
        const lhs = withLeader(args.slice(0, sp));
        const rhs = withLeader(args.slice(sp).trim());
        if (m[2]) Vim.noremap(lhs, rhs, ctx as string);
        else Vim.map(lhs, rhs, ctx as string);
        mappings++;
        return;
      }
      errors.push(`${where}: unsupported: ${line}`);
    } catch (e: any) {
      errors.push(`${where}: ${e?.message ?? e}`);
    }
  });
  return { errors, mappings };
}
