// Hotkeys: defaults, `.ox/keymap.toml` overrides, chord sequences and conflict reporting.
// Parsing and resolution live in chords.ts.

import { completionStatus } from "@codemirror/autocomplete";
import { EditorView } from "@codemirror/view";
import { runCommand } from "./commands";
import { eventChord, isReplayedKey, resolveBindings, unnamedKey } from "./chords";
import { closeModal, isMac, modal, setPendingKeys } from "./state";

export { eventChord, normBinding, normChord } from "./chords";

export const DEFAULT_BINDINGS: Record<string, string[]> = {
  "palette:open": ["Mod+P", "F1"],
  "switcher:open": ["Mod+O"],
  "file:new": ["Mod+N"],
  "file:save": ["Mod+S"],
  "file:rename": ["F2"],
  "tab:new": ["Mod+T"],
  "tab:close": ["Mod+W"],
  // As in Obsidian and browsers.
  "tab:reopen": ["Mod+Shift+T"],
  "tab:next": ["Ctrl+Tab", "Ctrl+PageDown"],
  "tab:prev": ["Ctrl+Shift+Tab", "Ctrl+PageUp"],
  // Alt+arrows as in browsers (Ctrl+Alt+arrows often switch desktops on Linux); on macOS,
  // Option+arrows move by word, so ⌘[ and ⌘] instead.
  "nav:back": ["Mod+Alt+ArrowLeft", isMac ? "Mod+[" : "Alt+ArrowLeft"],
  "nav:forward": ["Mod+Alt+ArrowRight", isMac ? "Mod+]" : "Alt+ArrowRight"],
  "pane:split-right": ["Mod+\\"],
  "pane:split-down": ["Mod+Shift+\\"],
  // tmux zooms a pane with its prefix and z.
  "pane:toggle-zoom": ["Alt+Z"],
  "editor:follow-link": ["Alt+Enter"],
  "editor:toggle-checkbox": ["Mod+L"],
  // 3DMD (the threedmd plugin): as the user had it in Obsidian.
  "depth:set": ["Alt+D"],
  "editor:follow-link-split": ["Mod+Alt+Enter"],
  "outline:jump": ["Mod+Shift+O"],
  "filetree:focus": ["Mod+Shift+E"],
  "search:open": ["Mod+Shift+F"],
  "view:toggle-source": ["Mod+E"],
  "settings:open": ["Mod+,"],
  "capture:quick": ["Alt+C"],
};

/** Display form for a binding. */
export function displayBinding(b: string): string {
  if (!isMac) return b;
  return b.replace(/Meta\+/g, "⌘").replace(/Ctrl\+/g, "⌃").replace(/Alt\+/g, "⌥").replace(/Shift\+/g, "⇧");
}

// Effective bindings: command → normalised bindings; binding → commands.
let byCommand = new Map<string, string[]>();
let byBinding = new Map<string, string[]>();
let prefixes = new Set<string>();

export function setUserBindings(user: Record<string, string[]>) {
  ({ byCommand, byBinding, prefixes } = resolveBindings(DEFAULT_BINDINGS, user, isMac));
}

export function bindingsFor(id: string): string[] {
  return byCommand.get(id) ?? [];
}

/** Bindings that more than one command claims. */
export function conflicts(): { binding: string; commands: string[] }[] {
  return [...byBinding.entries()].filter(([, ids]) => ids.length > 1).map(([binding, commands]) => ({ binding, commands }));
}

let pending = "";
let pendingTimer: number | undefined;

function setPending(p: string) {
  pending = p;
  setPendingKeys(p);
  clearTimeout(pendingTimer);
  if (p) pendingTimer = window.setTimeout(() => setPending(""), 1500);
}

function isEditable(el: Element | null): boolean {
  if (!el) return false;
  if (el.closest(".cm-editor")) return true;
  const tag = el.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || (el as HTMLElement).isContentEditable;
}

const COMPLETION_KEYS = new Set(["Ctrl+N", "Ctrl+P", "Ctrl+J", "Ctrl+K", "Ctrl+Y"]);

/** Name a key the browser left unnamed (Shift+Tab in the desktop app), for this handler and
 * every one after it: the editor's keymap and Vim read `key` too. */
function nameKey(e: KeyboardEvent) {
  const k = unnamedKey(e);
  if (!k) return;
  try {
    Object.defineProperty(e, "key", { value: k });
  } catch {
    // eventChord falls back on its own.
  }
}

function handleKeydown(e: KeyboardEvent) {
  nameKey(e);
  if (e.isComposing || isReplayedKey(e)) return;
  if (modal()) {
    // The modal handles its own keys; Escape closes it even if focus wandered off.
    if (e.key === "Escape" && !(e.target as Element | null)?.closest?.(".modal")) {
      e.preventDefault();
      e.stopPropagation();
      closeModal();
    }
    return;
  }
  const chord = eventChord(e);
  if (!chord) return;
  const hasMod = e.ctrlKey || e.altKey || e.metaKey;
  const fnKey = /^F\d{1,2}$/.test(chord.split("+").pop()!);
  const target = e.target as Element | null;
  // In a terminal, Ctrl+letter belongs to the shell (Ctrl+C, Ctrl+W, Ctrl+P…); Ox keeps chords
  // with Alt, Shift or function keys.
  if (!pending && target?.closest?.(".ox-terminal") && /^Ctrl\+([A-Za-z]|\[|\]|\\|@|\^|_|Space)$/.test(chord)) return;
  if (!pending && !hasMod && !fnKey && isEditable(target)) return;
  if (COMPLETION_KEYS.has(chord) && target?.closest(".cm-editor")) {
    const view = EditorView.findFromDOM(target.closest(".cm-editor") as HTMLElement);
    if (view && completionStatus(view.state) === "active") return;
  }
  const candidate = pending ? `${pending} ${chord}` : chord;
  const ids = byBinding.get(candidate);
  if (ids?.length) {
    e.preventDefault();
    e.stopPropagation();
    setPending("");
    runCommand(ids[0]);
    return;
  }
  if (prefixes.has(candidate)) {
    e.preventDefault();
    e.stopPropagation();
    setPending(candidate);
    return;
  }
  if (pending) {
    setPending("");
    // A fresh chord may still start a new sequence or be a binding of its own.
    if (candidate !== chord) {
      const own = byBinding.get(chord);
      if (own?.length) {
        e.preventDefault();
        e.stopPropagation();
        runCommand(own[0]);
      }
    }
  }
}

export function installKeymap() {
  window.addEventListener("keydown", handleKeydown, true);
  window.addEventListener("keyup", nameKey, true);
  // The mouse's back and forward buttons go through the tab's history (and never make the
  // browser leave Ox).
  const nav = (e: MouseEvent) => {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    if (e.type === "mouseup" && !modal()) void runCommand(e.button === 3 ? "nav:back" : "nav:forward");
  };
  window.addEventListener("mousedown", nav, true);
  window.addEventListener("mouseup", nav, true);
}
