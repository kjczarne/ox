// Chord parsing and binding resolution, kept free of DOM and app imports so it can be unit
// tested (test/unit/chords.test.ts).
//
// A chord is modifiers + key ("Mod+Shift+O"); a binding is one or more chords separated by
// spaces ("Mod+K Mod+S"). Mod means Cmd on macOS and Ctrl elsewhere.

const KEY_ALIASES: Record<string, string> = {
  esc: "Escape",
  escape: "Escape",
  return: "Enter",
  enter: "Enter",
  space: "Space",
  spacebar: "Space",
  left: "ArrowLeft",
  right: "ArrowRight",
  up: "ArrowUp",
  down: "ArrowDown",
  del: "Delete",
  delete: "Delete",
  backspace: "Backspace",
  tab: "Tab",
  pgup: "PageUp",
  pageup: "PageUp",
  pgdn: "PageDown",
  pagedown: "PageDown",
  home: "Home",
  end: "End",
  insert: "Insert",
  plus: "=",
  minus: "-",
  backslash: "\\",
  slash: "/",
  comma: ",",
  period: ".",
  semicolon: ";",
  quote: "'",
  backquote: "`",
};

function normKey(k: string): string {
  if (k.length === 1) return k.toUpperCase();
  const alias = KEY_ALIASES[k.toLowerCase()];
  if (alias) return alias;
  if (/^f\d{1,2}$/i.test(k)) return k.toUpperCase();
  if (/^arrow/i.test(k)) return "Arrow" + k.slice(5, 6).toUpperCase() + k.slice(6).toLowerCase();
  return k;
}

const MOD_ORDER = ["Ctrl", "Alt", "Shift", "Meta"] as const;

/** Normalise one chord ("mod+shift+o" → "Ctrl+Shift+O" on Linux). */
export function normChord(chord: string, mac = false): string {
  return chordInfo(chord, mac).chord;
}

/** Like normChord, also reporting whether Mod and Ctrl collapsed into one key (Obsidian
 * hotkeys written on macOS as Ctrl+Cmd become plain Ctrl elsewhere). */
export function chordInfo(chord: string, isMac = false): { chord: string; collapsed: boolean } {
  const raw = chord.trim();
  // The key is whatever follows the last "+", unless the chord ends in "+" (the plus key).
  let parts: string[];
  if (raw.endsWith("++")) parts = [...raw.slice(0, -2).split("+"), "+"];
  else parts = raw.split("+");
  const key = normKey(parts.pop() ?? "");
  const mods = new Set<string>();
  const lower = parts.map((p) => p.trim().toLowerCase());
  const collapsed = !isMac && lower.includes("mod") && (lower.includes("ctrl") || lower.includes("control"));
  for (const m of lower) {
    if (m === "mod" || m === "cmdorctrl") mods.add(isMac ? "Meta" : "Ctrl");
    else if (m === "ctrl" || m === "control") mods.add("Ctrl");
    else if (m === "alt" || m === "option" || m === "opt") mods.add("Alt");
    else if (m === "shift") mods.add("Shift");
    else if (m === "meta" || m === "cmd" || m === "super" || m === "win") mods.add("Meta");
  }
  return { chord: [...MOD_ORDER.filter((m) => mods.has(m)), key].join("+"), collapsed };
}

export function normBinding(b: string, mac = false): string {
  return b
    .trim()
    .split(/\s+/)
    .map((c) => normChord(c, mac))
    .join(" ");
}

function bindingInfo(b: string, mac: boolean): { binding: string; collapsed: boolean } {
  const parts = b
    .trim()
    .split(/\s+/)
    .map((c) => chordInfo(c, mac));
  return { binding: parts.map((p) => p.chord).join(" "), collapsed: parts.some((p) => p.collapsed) };
}

const CODE_KEYS: Record<string, string> = {
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  BracketLeft: "[",
  BracketRight: "]",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
  Space: "Space",
  IntlBackslash: "\\",
};

// Keys an engine can leave unnamed: WebKitGTK (the desktop app) reports Shift+Tab, which GTK
// calls ISO_Left_Tab, as "Unidentified", though its `code` is "Tab".
const NAMED_CODES = new Set(["Tab", "Enter", "Escape", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"]);

/** The name of a key the event leaves unnamed, from its physical key; null when it has one. */
export function unnamedKey(e: Pick<KeyboardEvent, "key" | "code">): string | null {
  if (e.key && e.key !== "Unidentified") return null;
  if (NAMED_CODES.has(e.code) || /^F\d{1,2}$/.test(e.code)) return e.code;
  if (e.code === "NumpadEnter") return "Enter";
  return null;
}

/** The chord for a keyboard event, using the physical key for letters, digits and punctuation
 * so Shift and Alt combinations match regardless of what character they produce. */
export function eventChord(e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | null {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "CapsLock", "Dead"].includes(e.key)) return null;
  let key: string;
  if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
  else if (/^Digit\d$/.test(e.code)) key = e.code.slice(5);
  else if (CODE_KEYS[e.code]) key = CODE_KEYS[e.code];
  else if (unnamedKey(e)) key = unnamedKey(e)!;
  else key = normKey(e.key === " " ? "Space" : e.key);
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Meta");
  return [...mods, key].join("+");
}

export interface Resolved {
  byCommand: Map<string, string[]>;
  byBinding: Map<string, string[]>;
  /** Proper prefixes of multi-chord bindings. */
  prefixes: Set<string>;
}

/** Merge user bindings over defaults (a user entry replaces the default list; an empty list
 * unbinds) and index them. When several commands claim a binding, one written for this
 * platform beats one that only exists because Mod and Ctrl collapsed into the same key. */
export function resolveBindings(defaults: Record<string, string[]>, user: Record<string, string[]>, mac = false): Resolved {
  const merged: Record<string, string[]> = { ...defaults, ...user };
  const byCommand = new Map<string, string[]>();
  const byBinding = new Map<string, string[]>();
  const prefixes = new Set<string>();
  const claims = new Map<string, { id: string; collapsed: boolean }[]>();
  for (const [id, bs] of Object.entries(merged)) {
    for (const raw of bs) {
      const { binding, collapsed } = bindingInfo(raw, mac);
      if (!binding) continue;
      const list = claims.get(binding) ?? [];
      if (!list.some((c) => c.id === id)) list.push({ id, collapsed });
      claims.set(binding, list);
    }
  }
  for (const [binding, list] of claims) {
    const native = list.filter((c) => !c.collapsed);
    const winners = (native.length ? native : list).map((c) => c.id);
    byBinding.set(binding, winners);
    for (const id of winners) byCommand.set(id, [...(byCommand.get(id) ?? []), binding]);
    const chords = binding.split(" ");
    for (let i = 1; i < chords.length; i++) prefixes.add(chords.slice(0, i).join(" "));
  }
  return { byCommand, byBinding, prefixes };
}

/** Keys an editor held while its note loaded, pressed again once the note shows
 * (`editor/tabeditor.ts`). The window's keymap saw each one when it was pressed and let it
 * through, so it lets the replay through too: a held Escape must not close a palette opened
 * since. */
const replayedKeys = new WeakSet<object>();
export function markReplayedKey(e: object) {
  replayedKeys.add(e);
}
export function isReplayedKey(e: object): boolean {
  return replayedKeys.has(e);
}
