// The Agent panel's logic, without the DOM (tested in ui/test/unit/agent.test.ts). The core keeps
// each conversation (crates/ox-core/src/agent/): the panel holds a copy, changed by numbered
// events, and fetched whole again when it misses one.

import { diffLines } from "../../merge3";

export interface Diff {
  path: string;
  old?: string | null;
  new: string;
}

export interface PlanEntry {
  content: string;
  status?: string;
  priority?: string;
}

/** Something the panel shows (`Item` in the core). */
export interface Item {
  kind: "user" | "assistant" | "tool" | "plan" | "notice" | "error" | string;
  text?: string;
  thinking?: string;
  id?: string;
  name?: string;
  args?: Record<string, unknown>;
  /** A tool call's: pending, in_progress, completed or failed. */
  status?: string;
  result?: string;
  diffs?: Diff[];
  entries?: PlanEntry[];
  /** On a notice: why the turn ended (max_tokens, max_turn_requests, refusal, cancelled); on an error: auth. */
  reason?: string;
}

export interface PermOption {
  id: string;
  name: string;
  kind: string;
}

export interface Permission {
  id: number;
  title: string;
  tool: string;
  diffs: Diff[];
  text: string;
  options: PermOption[];
}

export interface Status {
  /** waiting, starting, thinking, writing, tool or approval. */
  phase: string;
  tool?: string;
  /** Milliseconds since 1970. */
  since: number;
}

export interface AgentOption {
  id: string;
  name: string;
  /** model, mode, or another of the agent's categories. */
  category: string;
  current: string;
  options: { value: string; name: string }[];
}

export interface ConvState {
  id: string;
  agent: string;
  title: string;
  model: string;
  running: boolean;
  status: Status | null;
  permission: Permission | null;
  options: AgentOption[];
  usage: { used: number; size?: number } | null;
  /** Why the conversation cannot go on, when it cannot. */
  readonly: string;
  /** "notes" when the agent sees only the conversation's notes (P21), else "vault". */
  access?: "vault" | "notes";
  /** A notes-only conversation's notes, by vault path. */
  notes?: string[];
}

export interface AgentSnapshot {
  state: ConvState;
  items: Item[];
  seq: number;
}

export interface AgentInfo {
  id: string;
  name: string;
  kind: "builtin" | "preset" | "custom";
  found: boolean;
  command: string;
  hint: string;
  /** Why it cannot have notes-only conversations here (no sandbox); absent when it can. */
  sandbox?: string;
}

export interface AgentSessionEntry {
  id: string;
  agent: string;
  model: string;
  title: string;
  created: number;
  updated: number;
  running: boolean;
  access?: string;
  notes?: string[];
}

/** An event's data (`data` of an `agent` event). */
export type AgentEvent =
  | { kind: "item"; index: number; item: Item }
  | { kind: "delta"; index: number; text: string }
  | { kind: "thinking"; index: number; text: string }
  | { kind: "state"; state: ConvState };

/** The panel's copy of a conversation. */
export interface Conv {
  state: ConvState | null;
  items: Item[];
  seq: number;
}

/** Whether an event is the next one ("next"), one already seen ("stale"), or comes after one
 * that was missed ("gap": fetch the conversation again). */
export function step(last: number, seq: number): "next" | "stale" | "gap" {
  if (seq <= last) return "stale";
  return seq === last + 1 ? "next" : "gap";
}

/** Apply an event to the copy, in place (inside a store's `produce`). */
export function applyEvent(c: Conv, seq: number, e: AgentEvent): void {
  c.seq = seq;
  switch (e.kind) {
    case "item":
      if (e.index <= c.items.length) c.items[e.index] = e.item;
      break;
    case "delta": {
      const it = c.items[e.index];
      if (it) it.text = (it.text ?? "") + e.text;
      break;
    }
    case "thinking": {
      const it = c.items[e.index];
      if (it) it.thinking = (it.thinking ?? "") + e.text;
      break;
    }
    case "state":
      c.state = e.state;
      break;
  }
}

/** `[[Note|alias]]` as links the panel can follow. */
export function linkify(md: string): string {
  return md.replace(/\[\[([^\]|#\n]*)(#[^\]|\n]*)?(?:\|([^\]\n]+))?\]\]/g, (_, t: string, sub: string | undefined, alias: string | undefined) => {
    const target = `${t}${sub ?? ""}`;
    return `[${(alias ?? target).replace(/[[\]]/g, "")}](ox-note:${encodeURIComponent(target)})`;
  });
}

/** A tool call's line: its name or title, and what it was for. */
export function toolLabel(it: Item): string {
  const a = it.args ?? {};
  const main = a.path ?? a.file_path ?? a.query ?? a.name ?? a.folder ?? a.tag ?? a.command ?? "";
  const name = it.name || "tool";
  const extra = main && !name.includes(String(main)) ? ` · ${String(main).slice(0, 60)}` : "";
  return `${name}${extra}`;
}

function seconds(since: number, now: number): string {
  const s = Math.max(0, Math.floor((now - since) / 1000));
  if (s < 2) return "";
  if (s < 60) return ` · ${s} s`;
  return ` · ${Math.floor(s / 60)} min ${String(s % 60).padStart(2, "0")} s`;
}

/** What the turn is doing, and for how long. */
export function statusText(st: Status | null, agent: string, now: number): string {
  if (!st) return "";
  const t = seconds(st.since, now);
  switch (st.phase) {
    case "waiting":
      return agent === "Ollama" ? `Waiting for Ollama (loading the model?)${t}` : `Waiting for ${agent}${t}`;
    case "starting":
      return `Starting ${agent}${t}`;
    case "thinking":
      return `Thinking${t}`;
    case "writing":
      return `Writing${t}`;
    case "tool":
      return `Running ${st.tool || "a tool"}${t}`;
    case "approval":
      return "Waiting for your approval";
    default:
      return `${st.phase}${t}`;
  }
}

/** How full the context window is, when the agent says. */
export function usageText(u: { used: number; size?: number } | null | undefined): string {
  if (!u || !u.used) return "";
  if (u.size) return `${Math.min(100, Math.round((u.used / u.size) * 100))}% of context`;
  return u.used >= 1000 ? `${(u.used / 1000).toFixed(1)}k tokens` : `${u.used} tokens`;
}

/** The options to Allow with Enter and to refuse with Escape. */
export function permissionKeys(options: PermOption[]): { allow: PermOption | null; reject: PermOption | null } {
  const allow = options.find((o) => o.kind === "allow_once") ?? options.find((o) => o.kind.startsWith("allow")) ?? null;
  const reject = options.find((o) => o.kind === "reject_once") ?? options.find((o) => o.kind.startsWith("reject")) ?? null;
  return { allow, reject };
}

export interface DiffLine {
  /** " " the same, "-" removed, "+" added, "…" lines left out. */
  op: " " | "-" | "+" | "…";
  text: string;
}

/** A change as a unified diff, with `context` unchanged lines around each part. */
export function diffView(old: string | null | undefined, next: string, context = 3): DiffLine[] {
  const split = (t: string) => (t.endsWith("\n") ? t.slice(0, -1) : t).split("\n");
  if (old == null || old === "") return next === "" ? [] : split(next).map((text) => ({ op: "+", text }));
  const a = split(old);
  const b = split(next);
  const hunks = diffLines(a, b);
  if (!hunks.length) return [];
  const out: DiffLine[] = [];
  let ai = 0;
  const same = (from: number, to: number, first: boolean, last: boolean) => {
    const lines = a.slice(from, to);
    const head = first ? 0 : context;
    const tail = last ? 0 : context;
    if (lines.length <= head + tail + 1) {
      for (const text of lines) out.push({ op: " ", text });
      return;
    }
    for (const text of lines.slice(0, head)) out.push({ op: " ", text });
    out.push({ op: "…", text: `${lines.length - head - tail} lines` });
    for (const text of lines.slice(lines.length - tail)) out.push({ op: " ", text });
  };
  hunks.forEach((h, k) => {
    same(ai, h.aStart, k === 0, false);
    for (const text of a.slice(h.aStart, h.aEnd)) out.push({ op: "-", text });
    for (const text of h.lines) out.push({ op: "+", text });
    ai = h.aEnd;
  });
  same(ai, a.length, false, true);
  return out;
}

/** A date for the history: the time today, else the day. */
export function when(ms: number, now: number): string {
  const d = new Date(ms);
  const n = new Date(now);
  const pad = (x: number) => String(x).padStart(2, "0");
  const time = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (d.toDateString() === n.toDateString()) return time;
  const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  const day = `${d.getDate()} ${months[d.getMonth()]}`;
  return d.getFullYear() === n.getFullYear() ? `${day} ${time}` : `${day} ${d.getFullYear()}`;
}

/** An agent's name by its ID. */
export function agentName(id: string, agents: AgentInfo[]): string {
  return agents.find((a) => a.id === id)?.name ?? (id === "ollama" ? "Ollama" : id);
}

/** A conversation's row in the history picker. */
export function historyRow(e: AgentSessionEntry, agents: AgentInfo[], now: number): { label: string; detail: string } {
  const only = e.access === "notes" ? notesCount(e.notes?.length ?? 0) : "";
  const parts = [agentName(e.agent, agents), only, e.model, when(e.updated || e.created, now)].filter(Boolean);
  return { label: e.title || "Conversation", detail: `${e.running ? "answering · " : ""}${parts.join(" · ")}` };
}

/** The model menu's choices: Ollama's models for Ox's own agent, the harness's own otherwise. */
export function modelChoices(state: ConvState | null, ollamaModels: string[], fallback: string): { value: string; name: string }[] {
  if (state && state.agent !== "ollama") return state.options.find((o) => o.category === "model")?.options ?? [];
  const current = state?.model || fallback;
  const list = ollamaModels.map((m) => ({ value: m, name: m }));
  if (current && !ollamaModels.includes(current)) list.unshift({ value: current, name: current });
  return list;
}

/** The agents that can be used here, the preferred one first. */
export function usableAgents(agents: AgentInfo[], preferred: string): AgentInfo[] {
  const found = agents.filter((a) => a.found);
  const first = found.find((a) => a.id === preferred);
  return first ? [first, ...found.filter((a) => a !== first)] : found;
}

// ---------------------------------------------------------------------------------------------
// Notes-only conversations (P21)

/** Whether the conversation's agent sees only its notes. */
export function notesOnly(st: ConvState | null | undefined): boolean {
  return st?.access === "notes";
}

/** "only 1 note", "only 3 notes". */
export function notesCount(n: number): string {
  return `only ${n} note${n === 1 ? "" : "s"}`;
}

/** A note's name for its chip: the file name, without .md. */
export function noteLabel(path: string): string {
  return path.replace(/^.*\//, "").replace(/\.md$/i, "");
}

/** The notes with `path` added at the end (once). */
export function withNote(notes: string[], path: string): string[] {
  return notes.includes(path) ? notes : [...notes, path];
}

/** The notes with `path` taken off. */
export function withoutNote(notes: string[], path: string): string[] {
  return notes.filter((n) => n !== path);
}

/** Whether the open note, its name and selection go along with a question: always in a conversation on
 * the vault, and in a notes-only one when the open note is one of its notes. */
export function sendsContext(st: ConvState | null | undefined, path: string | null | undefined): boolean {
  if (!path) return false;
  return !notesOnly(st) || (st?.notes ?? []).includes(path);
}

/** What an empty conversation says the agent gets. */
export function emptyText(st: ConvState | null | undefined, agent: string, builtin: boolean, allowWrites: boolean): string {
  if (notesOnly(st)) {
    const writes = builtin && !allowWrites ? "reads them with Ox's tools" : "reads them, and changes them when you allow it, with Ox's tools";
    const where = builtin ? "" : " It runs in a sandbox that hides the vault.";
    const n = st?.notes?.length ?? 0;
    const which = n ? "the notes below" : "no notes yet: add some below";
    return `${agent} sees ${which}, and nothing else of the vault. Their text goes with your question, and it ${writes}.${where}`;
  }
  if (builtin) return `Ask about your notes. The agent can search and read them${allowWrites ? ", and change them when you allow it" : ""}.`;
  return `Ask ${agent} about your notes. It works in the vault's folder with its own tools and Ox's, and asks before it changes anything.`;
}

/** A row of the picker that chooses a notes-only conversation's notes. */
export type NotePick = { kind: "start"; count: number } | { kind: "note"; path: string; chosen: boolean };

/** The picker's rows: Start first, once there are notes to start with (and the query is empty), then
 * the notes found, each once, the chosen ones marked. */
export function notePickRows(chosen: string[], found: string[], query: string): NotePick[] {
  const rows: NotePick[] = [];
  if (chosen.length && !query.trim()) rows.push({ kind: "start", count: chosen.length });
  const seen = new Set<string>();
  const list = query.trim() ? found : [...chosen, ...found];
  for (const path of list) {
    if (seen.has(path)) continue;
    seen.add(path);
    rows.push({ kind: "note", path, chosen: chosen.includes(path) });
  }
  return rows;
}
