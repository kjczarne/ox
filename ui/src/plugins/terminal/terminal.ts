// Terminal views (OX-38): xterm.js on a pseudo-terminal in the core. Each tab owns one shell
// session; switching tabs keeps the terminal (and what runs in it) alive, closing the tab ends
// it, and after a reload a tab re-attaches to its session and replays the recent output.
// A `path:line` of a note in what it prints (a linter's report, say) is a link to that line.

import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { openPath } from "../../actions";
import { api } from "../../api";
import { onTermEvent } from "../../bus";
import { leafOfTab, leaves } from "../../layout";
import type { PluginContext, ViewContext } from "../../plugins";
import { fileMap } from "../../state";
import { fileLinks } from "./links";

export interface Live {
  id: number;
  term: Terminal;
  fit: FitAddon;
  host: HTMLDivElement;
  off: () => void;
  exited: boolean;
  /** Called when the tab's session changes (a new shell after the old one ended). */
  onSession?: (id: number) => void;
  /** The tab showing it. */
  tabId?: string;
}

/** Open a note a terminal links to, at its line: in another pane, so the terminal stays (in a
 * tab beside it when there is none, or with Ctrl). */
function openLinked(t: Live, path: string, line: number, newTab: boolean) {
  const own = t.tabId ? leafOfTab(t.tabId)?.id : undefined;
  const other = newTab ? undefined : leaves().find((l) => l.id !== own && !l.pinned);
  const target = { line: Math.max(0, line - 1) };
  void openPath(path, other ? { leafId: other.id, target } : { mode: "tab", leafId: own, target });
}

/** Terminals by session, kept while their tab exists (views come and go with tab switches). */
const live = new Map<number, Live>();
let lastFocused: number | null = null;
let pending: { run?: string; title?: string } | null = null;

/** The next terminal view to open starts with this (e.g. running `claude`). */
export function queueLaunch(opts: { run?: string; title?: string }) {
  pending = opts;
}

/** The terminal used last, if one is open. */
export function lastTerminal(): Live | undefined {
  if (lastFocused != null && live.has(lastFocused)) return live.get(lastFocused);
  return [...live.values()].pop();
}

function decode(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function themeFromCss() {
  const cs = getComputedStyle(document.documentElement);
  const v = (n: string) => cs.getPropertyValue(n).trim();
  return { background: v("--bg"), foreground: v("--text"), cursor: v("--accent"), cursorAccent: v("--bg"), selectionBackground: v("--selection") };
}

/** Type text into a terminal as a paste, so newlines do not submit it. */
export function pasteInto(t: Live, text: string) {
  void api.termWrite(t.id, `\x1b[200~${text}\x1b[201~`);
  t.term.focus();
}

function create(settings: Record<string, any>): Live {
  const host = document.createElement("div");
  host.className = "ox-terminal";
  const term = new Terminal({
    fontFamily: getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim() || "monospace",
    fontSize: settings.font_size ?? 13,
    scrollback: settings.scrollback ?? 5000,
    cursorBlink: true,
    theme: themeFromCss(),
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  const t: Live = { id: -1, term, fit, host, off: () => {}, exited: false };
  term.registerLinkProvider({
    provideLinks(y, callback) {
      const text = term.buffer.active.getLine(y - 1)?.translateToString(true) ?? "";
      const files = fileMap();
      const found = fileLinks(text, (p) => files.has(p));
      callback(
        found.length
          ? found.map((l) => ({
              range: { start: { x: l.start + 1, y }, end: { x: l.end, y } },
              text: text.slice(l.start, l.end),
              decorations: { underline: true, pointerCursor: true },
              activate: (e: MouseEvent) => openLinked(t, l.path, l.line, e.ctrlKey || e.metaKey || e.button === 1),
            }))
          : undefined,
      );
    },
  });
  term.onData((d) => {
    if (t.id < 0) return;
    if (t.exited) {
      if (d === "\r") void start(t, settings, {});
      return;
    }
    void api.termWrite(t.id, d);
  });
  term.onResize(({ cols, rows }) => {
    if (t.id >= 0 && !t.exited) void api.termResize(t.id, cols, rows).catch(() => {});
  });
  // Copy and paste with Ctrl+Shift+C and V, as in Linux terminals.
  term.attachCustomKeyEventHandler((e) => {
    if (e.type !== "keydown" || !e.ctrlKey || !e.shiftKey) return true;
    if (e.key === "C" || e.key === "c") {
      const sel = term.getSelection();
      if (sel) void navigator.clipboard.writeText(sel);
      return false;
    }
    // Chrome and WebKitGTK paste on Ctrl+Shift+V themselves, and xterm takes that paste event:
    // the terminal only must not send the key on as ^V. Reading the clipboard here as well
    // pasted the text twice (and WebKitGTK refuses that read unless Ox wrote the clipboard).
    if (e.key === "V" || e.key === "v") return false;
    return true;
  });
  return t;
}

/** Connect a terminal to session `id`. */
function bind(t: Live, id: number) {
  t.off();
  if (live.get(t.id) === t) live.delete(t.id);
  t.id = id;
  t.exited = false;
  live.set(id, t);
  t.off = onTermEvent(id, (e) => {
    if (e.type === "term" && e.data) t.term.write(decode(e.data));
    else if (e.type === "term_exit") {
      t.exited = true;
      t.term.write(`\r\n\x1b[2m[the shell ended${e.code != null ? ` with code ${e.code}` : ""}. Press Enter for a new one, or close the tab.]\x1b[0m\r\n`);
    }
  });
  t.onSession?.(id);
}

/** Start a shell for a terminal (first, or after the previous one ended). */
async function start(t: Live, settings: Record<string, any>, launch: { run?: string; title?: string }) {
  const r = await api.termOpen({ cols: t.term.cols, rows: t.term.rows, shell: settings.shell || undefined, run: launch.run, title: launch.title ?? "Terminal" });
  bind(t, r.id);
  lastFocused = r.id;
}

export function mountTerminal(el: HTMLElement, vctx: ViewContext, plugin: PluginContext): () => void {
  el.classList.add("ox-terminal-view");
  const settings = plugin.settings();
  let t: Live | undefined;
  let disposed = false;
  const fitSoon = () =>
    requestAnimationFrame(() => {
      if (disposed || !t || !el.isConnected || el.clientWidth === 0) return;
      try {
        t.fit.fit();
      } catch {}
    });
  const ro = new ResizeObserver(fitSoon);
  const mo = new MutationObserver(() => t && (t.term.options.theme = themeFromCss()));
  mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

  const show = (x: Live) => {
    t = x;
    x.tabId = vctx.tabId;
    x.onSession = (id) => vctx.setState({ session: id });
    el.replaceChildren(x.host);
    if (!x.term.element) {
      x.term.open(x.host);
      x.term.textarea?.addEventListener("focus", () => (lastFocused = x.id));
    }
    x.term.textarea?.setAttribute("data-autofocus", "");
    x.term.options.theme = themeFromCss();
    ro.observe(el);
    try {
      x.fit.fit();
    } catch {}
    x.term.refresh(0, x.term.rows - 1);
  };

  (async () => {
    const saved = typeof vctx.state.session === "number" ? (vctx.state.session as number) : null;
    if (saved != null && live.has(saved)) return show(live.get(saved)!);
    if (saved != null) {
      // After a reload: re-attach to the session if the core still has it.
      const r = await api.termAttach(saved).catch(() => null);
      if (disposed) return;
      if (r) {
        const x = create(settings);
        show(x);
        bind(x, saved);
        x.term.write(decode(r.buffer));
        if (!r.alive) {
          x.exited = true;
          x.term.write(`\r\n\x1b[2m[the shell ended. Press Enter for a new one.]\x1b[0m\r\n`);
        }
        return;
      }
    }
    const launch = pending ?? {};
    pending = null;
    const x = create(settings);
    show(x);
    await start(x, settings, launch);
    vctx.setState({ session: x.id, title: launch.title ?? "Terminal" });
    if (vctx.isActive()) x.term.focus();
  })().catch((e) => {
    el.textContent = `Could not start a terminal: ${(e as Error).message}`;
  });

  return () => {
    disposed = true;
    ro.disconnect();
    mo.disconnect();
    const x = t;
    if (!x) return;
    x.onSession = undefined;
    x.host.remove();
    // When the tab is gone (or shows something else now), end the session.
    setTimeout(() => {
      const tab = leafOfTab(vctx.tabId)?.tabs.find((tt) => tt.id === vctx.tabId);
      if (tab?.path === "ox:terminal") return;
      x.off();
      x.term.dispose();
      if (live.get(x.id) === x) live.delete(x.id);
      if (x.id >= 0) void api.termClose(x.id).catch(() => {});
    }, 0);
  };
}
