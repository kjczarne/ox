// The task editor: a task's description, status, priority, dates, recurrence and reminder as fields,
// with a preview of the exact line Ox will write (in the line's own format). For a task in a note,
// also what it waits for and what it holds up, its ID, and its graph (P20): a click on another
// task in the graph edits that one, and Back and Forward go through the tasks edited.

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { api } from "../api";
import { rank } from "../fuzzy";
import { parseHours, splitNames } from "../plugins/team/model";
import { labelText } from "../plugins/timeline/dates";
import { graphTask, TaskGraphView } from "../plugins/timeline/graph";
import { leadingTime, parseDateInput, parseDateRule, parseSlot, parseWhen, resolveDates, resolveRemind, ruleParts, timeText } from "../render/dateinput";
import type { EditableTask } from "../render/host";
import { closeModal, config, openModal } from "../state";
import { changeTask, pushMode, setTaskFields } from "../taskedit";
import type { GraphNode, GraphResult, LinkChange, TaskFields } from "../types";

const PRIORITIES = ["highest", "high", "medium", "none", "low", "lowest"];
type DateKey = "start" | "scheduled" | "due";
const DATES: [DateKey, string][] = [
  ["start", "Start"],
  ["scheduled", "Scheduled"],
  ["due", "Due"],
];

/** A date field's text as it would be written: a day, or (for a task in a note) a rule such as
 * `due-2d`; null if it is neither. */
function dateValue(t: EditableTask, k: DateKey, text: string, now = new Date()): string | null {
  return (t.source ? null : parseDateRule(k, text)) ?? parseDateInput(text, t[k] ?? null, now);
}

/** What a date field holds now, as written: the rule, if it is one. */
function dateWritten(t: EditableTask, k: DateKey): string | null {
  return (k === "start" ? t.start_rule : k === "scheduled" ? t.scheduled_rule : null) ?? t[k] ?? null;
}

/** A task's time as it is written on its line ("09:00 - 10:30"), "" for none; null if what was
 * typed is not one. */
function timeValue(text: string): string | null {
  if (!text.trim()) return "";
  const day = "2000-01-03";
  const s = parseSlot(text, { date: day, start: null, end: null });
  return s && s.date === day && s.start != null ? timeText(s.start, s.end) : null;
}

/** The changed fields, or an error for a date that does not parse. */
export function fieldChanges(
  t: EditableTask,
  v: { description: string; time?: string; status: string; priority: string; recurrence: string; start: string; scheduled: string; due: string; remind?: string; assignees?: string; estimate?: string },
  now = new Date(),
): { fields: TaskFields; error: string | null } {
  const fields: TaskFields = {};
  let error: string | null = null;
  if (v.time === undefined) {
    if (v.description.trim() !== t.description.trim()) fields.description = v.description;
  } else {
    // The time the line begins with is a field of its own here.
    const was = leadingTime(t.description);
    const time = timeValue(v.time);
    if (time === null) error ??= "Time: not a time of day (try 9-10:30, 14:00, 9am+1:30)";
    else if (v.description.trim() !== was.rest.trim()) fields.description = [time, v.description.trim()].filter(Boolean).join(" ");
    else if (time !== was.time) fields.time = time || null;
  }
  if (v.status !== t.status) fields.status = v.status;
  if (v.priority !== (t.priority || "none")) fields.priority = v.priority;
  if (v.recurrence.trim() !== (t.recurrence ?? "").trim()) fields.recurrence = v.recurrence.trim();
  for (const [k, label] of DATES) {
    const text = v[k].trim();
    const date = text ? dateValue(t, k, text, now) : null;
    if (text && !date) error ??= `${label}: not a date (try 2026-12-01, tomorrow, +3d, fri${k === "due" || t.source ? "" : ", due-2d"})`;
    else if (date !== dateWritten(t, k)) fields[k] = date;
  }
  if (v.remind !== undefined) {
    const text = v.remind.trim();
    const value = text ? parseWhen(text, now) : null;
    if (text && !value) error ??= "Remind: not a time (try 2026-12-10 09:00, tomorrow 9am, fri, 2h, due-2d)";
    else if (value !== (t.remind ?? null)) fields.remind = value;
  }
  if (v.assignees !== undefined) {
    const names = splitNames(v.assignees);
    const before = t.assignees ?? [];
    if (names.join("\n").toLowerCase() !== before.join("\n").toLowerCase()) fields.assignees = names;
  }
  if (v.estimate !== undefined) {
    const text = v.estimate.trim();
    if (text && parseHours(text) == null) error ??= "Estimate: not hours (try 4h, 90m, 1.5d)";
    else if (text !== (t.estimate ?? "").trim()) fields.estimate = text || null;
  }
  return { fields, error };
}

/** A task the edited one waits for, or holds up: by its place in a note, or (an ID no task has
 * yet) by the ID alone. */
export interface Link {
  key?: string;
  id?: string | null;
  label: string;
  path?: string;
  unknown?: boolean;
}

/** What the task waits for and holds up, from its graph: the edges into it and out of it, and
 * the IDs it names that no task has. */
export function linksOf(g: GraphResult, key: string): { node: GraphNode | null; waits: Link[]; blocks: Link[] } {
  const node = g.nodes.find((n) => n.key === key) ?? null;
  const by = new Map(g.nodes.map((n) => [n.key, n]));
  const link = (n: GraphNode): Link => ({ key: n.key, id: n.id, label: labelText(n.description) || n.description, path: n.path });
  const waits = g.edges.filter((e) => e.to === key && by.has(e.from)).map((e) => link(by.get(e.from)!));
  const blocks = g.edges.filter((e) => e.from === key && by.has(e.to)).map((e) => link(by.get(e.to)!));
  const known = new Set(waits.map((w) => w.id).filter(Boolean));
  for (const id of node?.depends_on ?? []) if (!known.has(id)) waits.push({ id, label: id, unknown: true });
  return { node, waits, blocks };
}

/** The same links, in the same order. */
export function sameLinks(a: Link[], b: Link[]): boolean {
  const k = (l: Link) => l.key ?? `#${l.id}`;
  return a.length === b.length && a.every((l, i) => k(l) === k(b[i]));
}

/** Open tasks to pick from, by description and ID; read once each time the editor opens. */
let candidates: Promise<Link[]> | null = null;
function loadCandidates(): Promise<Link[]> {
  candidates ??= api
    .tasksQuery("not done", null)
    .then((r) =>
      r.groups
        .flatMap((g) => g.tasks)
        .filter((t) => !t.source)
        .map((t) => ({ key: `${t.path}:${t.line}`, id: t.id ?? null, label: labelText(t.description) || t.description, path: t.path })),
    )
    .catch(() => []);
  return candidates;
}

function TaskPicker(props: { label: string; exclude: Set<string>; allowId: boolean; onPick: (l: Link) => void; onClose: () => void }) {
  const [q, setQ] = createSignal("");
  const [all, setAll] = createSignal<Link[]>([]);
  const [sel, setSel] = createSignal(0);
  void loadCandidates().then(setAll);
  const list = (): Link[] => {
    const items = all().filter((c) => !props.exclude.has(c.key!));
    const query = q().trim();
    const found = query ? rank(items, query, (c) => `${c.label} ${c.id ?? ""} ${c.path?.replace(/\.md$/, "") ?? ""}`).map((x) => x.item) : items;
    const out = found.slice(0, 8);
    // An ID no task has yet: waited for as it is, for the task that will have it.
    if (props.allowId && /^[\w-]+$/.test(query) && !all().some((c) => c.id === query) && !props.exclude.has(`#${query}`)) out.push({ id: query, label: `The ID "${query}"`, unknown: true });
    return out;
  };
  let input!: HTMLInputElement;
  onMount(() => input.focus());
  const pick = (l: Link | undefined) => {
    if (l) props.onPick(l);
  };
  return (
    <div class="task-picker">
      <input
        ref={input}
        class="task-picker-input"
        placeholder={props.label}
        aria-label={props.label}
        spellcheck={false}
        onInput={(e) => {
          setQ(e.currentTarget.value);
          setSel(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || (e.key === "n" && e.ctrlKey)) setSel((i) => Math.min(list().length - 1, i + 1));
          else if (e.key === "ArrowUp" || (e.key === "p" && e.ctrlKey)) setSel((i) => Math.max(0, i - 1));
          else if (e.key === "Enter") pick(list()[sel()]);
          else if (e.key === "Escape") props.onClose();
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
        onBlur={(e) => {
          if (!e.currentTarget.parentElement?.contains(e.relatedTarget as Node)) props.onClose();
        }}
      />
      <ul class="task-picker-list" role="listbox">
        <For each={list()} fallback={<li class="task-picker-none">{all().length ? "No open task matches" : "Loading…"}</li>}>
          {(l, i) => (
            <li role="option" aria-selected={i() === sel()} classList={{ sel: i() === sel() }} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(l)}>
              <span class="task-picker-label">{l.label}</span>
              <span class="task-picker-where">{[l.id, l.path?.replace(/\.md$/, "")].filter(Boolean).join(" · ")}</span>
            </li>
          )}
        </For>
      </ul>
    </div>
  );
}

function Links(props: { label: string; links: Link[]; picking: boolean; onAdd: () => void; onRemove: (i: number) => void; onOpen: (l: Link) => void; children?: unknown }) {
  return (
    <div class="field wide task-editor-links" role="group" aria-label={props.label}>
      <span>{props.label}</span>
      <div class="task-links">
        <For each={props.links}>
          {(l, i) => (
            <span class="task-link" classList={{ unknown: !!l.unknown }} title={l.unknown ? `No task has the ID "${l.id}" yet` : [l.label, l.id && `ID ${l.id}`, l.path].filter(Boolean).join("\n")}>
              <button type="button" class="task-link-name" disabled={!l.key} onClick={() => props.onOpen(l)}>
                {l.unknown ? `⚠ ${l.id}` : l.label}
              </button>
              <button type="button" class="task-link-x" aria-label={`Remove ${l.label}`} title="Remove" onClick={() => props.onRemove(i())}>
                ✕
              </button>
            </span>
          )}
        </For>
        <Show when={!props.picking}>
          <button type="button" class="task-link-add" title={`Add to ${props.label.toLowerCase()}`} aria-label={`Add to ${props.label.toLowerCase()}`} onClick={() => props.onAdd()}>
            +
          </button>
        </Show>
      </div>
      {props.children as never}
    </div>
  );
}

interface Nav {
  canBack: () => boolean;
  canForward: () => boolean;
  back: () => void;
  forward: () => void;
  /** Edit another task, after this one. */
  go: (t: EditableTask) => void;
  /** The task as it reads now, in place of this one (when it changed since it was opened). */
  replace: (t: EditableTask) => void;
  /** The editor's own: whether it has changes not saved, and how to save them. */
  register: (h: { dirty: () => boolean; persist: () => Promise<boolean> }) => void;
}

const GRAPH_OPEN = "ox.task-editor.graph";

function TaskEditor(props: { task: EditableTask; focus?: DateKey; onSaved?: () => void; nav: Nav }) {
  const t = props.task;
  // The time a line in a note begins with has a field of its own (P25).
  const written = t.source ? { time: "", rest: t.description } : leadingTime(t.description);
  const [desc, setDesc] = createSignal(written.rest);
  const [time, setTime] = createSignal(written.time);
  const [status, setStatus] = createSignal(t.status);
  const [priority, setPriority] = createSignal(t.priority || "none");
  const [recurrence, setRecurrence] = createSignal(t.recurrence ?? "");
  const [dates, setDates] = createSignal<Record<DateKey, string>>({ start: dateWritten(t, "start") ?? "", scheduled: dateWritten(t, "scheduled") ?? "", due: t.due ?? "" });
  const [remind, setRemind] = createSignal(t.remind ?? "");
  const [assignees, setAssignees] = createSignal((t.assignees ?? []).join(", "));
  const [estimate, setEstimate] = createSignal(t.estimate ?? "");
  const [people, setPeople] = createSignal<{ name: string; me: boolean }[]>([]);
  void api
    .peopleList()
    .then((l) => {
      const list = l.people.map((p) => ({ name: p.name, me: p.me }));
      if (l.me && !list.some((p) => p.name === l.me)) list.unshift({ name: l.me, me: true });
      list.sort((a, b) => Number(b.me) - Number(a.me) || a.name.localeCompare(b.name));
      setPeople(list);
    })
    .catch(() => {});
  const toggleAssignee = (name: string) => {
    const names = splitNames(assignees());
    const has = names.some((n) => n.toLowerCase() === name.toLowerCase());
    setAssignees((has ? names.filter((n) => n.toLowerCase() !== name.toLowerCase()) : [...names, name]).join(", "));
    refresh();
  };
  const [preview, setPreview] = createSignal(t.raw.trim());
  const [others, setOthers] = createSignal<{ where: string; text: string }[]>([]);
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  let first!: HTMLInputElement;
  const dateInputs: Partial<Record<DateKey, HTMLInputElement>> = {};

  // Dependencies (P20): for tasks in notes.
  const key = `${t.path}:${t.line}`;
  const linked = !t.source;
  const [graph, setGraph] = createSignal<GraphResult | null>(null);
  const [id, setId] = createSignal("");
  const [waits, setWaits] = createSignal<Link[]>([]);
  const [blocks, setBlocks] = createSignal<Link[]>([]);
  const [picking, setPicking] = createSignal<"waits" | "blocks" | null>(null);
  let start = { id: "", waits: [] as Link[], blocks: [] as Link[] };
  const stored = localStorage.getItem(GRAPH_OPEN);
  const [graphOpen, setGraphOpen] = createSignal(stored !== "closed");
  let graphBox: HTMLDivElement | undefined;
  let view: TaskGraphView | null = null;
  onCleanup(() => view?.destroy());
  const depsChanged = () => linked && graph() !== null && (id().trim() !== start.id || !sameLinks(waits(), start.waits) || !sameLinks(blocks(), start.blocks));
  if (linked) {
    candidates = null;
    void api
      .tasksGraph({ key, raw: t.raw })
      .then((g) => {
        const l = linksOf(g, g.focus ?? key);
        // The task changed since it was drawn (Back to one saved meanwhile): edit it as it reads now.
        if (l.node && l.node.raw !== t.raw && !dirty()) return props.nav.replace(graphTask(l.node));
        start = { id: l.node?.id ?? "", waits: l.waits, blocks: l.blocks };
        setId(start.id);
        setWaits(l.waits);
        setBlocks(l.blocks);
        setGraph(g);
        showGraph();
      })
      .catch(() => {});
  }
  const showGraph = () => {
    const g = graph();
    if (!g || !graphBox || !graphOpen() || !g.edges.length) return;
    view ??= new TaskGraphView(graphBox, {
      openMode: "tab",
      compact: true,
      onPick: (n) => {
        if (n.key !== (g.focus ?? key)) props.nav.go(graphTask(n));
      },
      onOpen: () => closeModal(false),
    });
    view.set(g);
  };
  const openLink = (l: Link) => {
    const n = graph()?.nodes.find((x) => x.key === l.key);
    if (n) props.nav.go(graphTask(n));
  };

  const statuses = () => {
    const list = config()?.tasks.statuses ?? [];
    return list.some((s) => s.symbol === t.status) ? list : [{ symbol: t.status, name: `[${t.status}]`, next: " ", type: "TODO" }, ...list];
  };
  const changes = () =>
    fieldChanges(t, { description: desc(), time: t.source ? undefined : time(), status: status(), priority: priority(), recurrence: recurrence(), ...dates(), remind: t.source ? undefined : remind(), assignees: assignees(), estimate: estimate() });
  const dirty = () => Object.keys(changes().fields).length > 0 || depsChanged();
  const idError = () => {
    const v = id().trim();
    return v && !/^[\w-]+$/.test(v) ? "ID: letters, digits, - and _ only" : null;
  };
  /** The change as `tasks.link` takes it, when it is more than the line's own fields: links, the
   * ID, or dates that push the tasks waiting. Null: the plain write does. */
  const linkChange = (fields: TaskFields): LinkChange | null => {
    if (!linked) return null;
    const dated = "start" in fields || "scheduled" in fields || "due" in fields;
    const mode = pushMode();
    if (!depsChanged() && !(dated && mode !== "off" && graph()?.edges.some((e) => e.from === (graph()!.focus ?? key)))) return null;
    const c: LinkChange = { fields: { ...fields } };
    if (id().trim() !== start.id) c.fields!.id = id().trim() || null;
    if (!sameLinks(waits(), start.waits)) c.waits_for = waits().map((w) => w.key ?? w.id!);
    if (!sameLinks(blocks(), start.blocks)) c.blocks = blocks().map((b) => b.key!);
    if (dated && mode !== "off") c.push = mode;
    return c;
  };

  let timer: number | undefined;
  let seq = 0;
  const refresh = () => {
    clearTimeout(timer);
    timer = window.setTimeout(async () => {
      const my = ++seq;
      const c = changes();
      const err = c.error ?? idError();
      if (err) {
        setError(err);
        return;
      }
      setOthers([]);
      if (!dirty()) {
        setError(null);
        setPreview(t.raw.trim());
        return;
      }
      if (t.source) {
        setError(null);
        setPreview(Object.keys(c.fields).join(", "));
        return;
      }
      try {
        const lc = linkChange(c.fields);
        if (lc) {
          // What the other lines would read: a dry run of the same change.
          const r = await api.tasksLink(t.path, t.line, t.raw, { ...lc, dry_run: true });
          if (my !== seq) return;
          setError(null);
          setPreview(r.lines.map((l) => l.trim()).join("\n"));
          const moved = new Map(r.moved.map((m) => [m.key, m.days]));
          setOthers(
            r.changes
              .filter((ch) => !(ch.path === r.path && ch.line === r.line))
              .map((ch) => {
                const days = moved.get(`${ch.path}:${ch.line}`);
                return { where: `${ch.path.replace(/\.md$/, "")}:${ch.line + 1}${days ? ` (+${days}d)` : ""}`, text: ch.lines.map((l) => l.trim()).join("\n") };
              }),
          );
          return;
        }
        const r = await api.tasksPreviewFields(t.raw, c.fields);
        if (my !== seq) return;
        setError(null);
        setPreview(r.lines.map((l) => l.trim()).join("\n"));
      } catch (e) {
        if (my === seq) setError((e as Error).message);
      }
    }, 120);
  };
  onCleanup(() => clearTimeout(timer));

  /** Write the changes; true when they are written (or there were none). */
  const persist = async (): Promise<boolean> => {
    const c = changes();
    const err = c.error ?? idError();
    if (err) {
      setError(err);
      return false;
    }
    if (!dirty()) return true;
    setSaving(true);
    const lc = linkChange(c.fields);
    const r = lc ? await changeTask(t, lc, "Saved") : await setTaskFields(t, c.fields, "Saved");
    setSaving(false);
    if (!r) return false;
    // Back to this task edits it as it is now.
    if (r.lines.length) Object.assign(t, { raw: r.lines[0], line: r.line });
    props.onSaved?.();
    return true;
  };
  props.nav.register({ dirty, persist });
  const save = async () => {
    if (await persist()) closeModal();
  };

  onMount(() => {
    const el = (props.focus && dateInputs[props.focus]) || first;
    el.focus();
    el.select();
  });

  /** The days the dates stand for as they are in the form, rules worked out. */
  const days = () => {
    const day = (k: DateKey) => dateValue(t, k, dates()[k].trim());
    return resolveDates({ due: day("due"), scheduled: day("scheduled"), start: day("start") });
  };

  const resolved = (k: DateKey) => {
    const text = dates()[k].trim();
    if (!text || /^\d{4}-\d{2}-\d{2}$/.test(text)) return "";
    const v = dateValue(t, k, text);
    if (!v) return "?";
    const d = days()[k];
    return d ? `→ ${d}` : `? no ${ruleParts(v)?.anchor} date`;
  };

  const estimateHint = () => {
    const text = estimate().trim();
    if (!text) return "";
    const h = parseHours(text);
    return h == null ? "?" : `= ${Math.round(h * 100) / 100}h`;
  };

  const timeHint = () => {
    const v = timeValue(time());
    if (v === null) return "?";
    if (v && !dates().scheduled.trim() && !written.time) return "needs a scheduled date";
    return v === time().trim() ? "" : `→ ${v}`;
  };

  const remindHint = () => {
    const text = remind().trim();
    if (!text) return "";
    const v = parseWhen(text, new Date());
    if (!v) return "?";
    // One relative to the task's date: when it comes, from the dates as they stand in the form.
    const rule = ruleParts(v);
    if (rule) {
      const at = resolveRemind(v, days());
      return at ? `→ ${at}` : `? no ${rule.anchor} date`;
    }
    return text === t.remind ? "" : `→ ${v}`;
  };

  return (
    <form
      class="task-editor"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onInput={refresh}
      onChange={refresh}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          closeModal();
        } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          void save();
        } else if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          if (e.key === "ArrowLeft") props.nav.back();
          else props.nav.forward();
        }
      }}
    >
      <div class="prompt-title task-editor-title">
        <Show when={props.nav.canBack() || props.nav.canForward()}>
          <span class="task-editor-nav">
            <button type="button" class="btn small" title="Back (Alt+←)" aria-label="Back" disabled={!props.nav.canBack()} onClick={() => props.nav.back()}>
              ‹
            </button>
            <button type="button" class="btn small" title="Forward (Alt+→)" aria-label="Forward" disabled={!props.nav.canForward()} onClick={() => props.nav.forward()}>
              ›
            </button>
          </span>
        </Show>
        Edit task
      </div>
      <div class="task-editor-fields">
        <label class="field wide">
          <span>Description</span>
          <input ref={first} value={desc()} onInput={(e) => setDesc(e.currentTarget.value)} spellcheck={false} />
        </label>
        <label class="field">
          <span>Status</span>
          <select value={status()} onChange={(e) => setStatus(e.currentTarget.value)}>
            <For each={statuses()}>{(s) => <option value={s.symbol}>{`[${s.symbol}] ${s.name}`}</option>}</For>
          </select>
        </label>
        <label class="field">
          <span>Priority</span>
          <select value={priority()} onChange={(e) => setPriority(e.currentTarget.value)}>
            <For each={PRIORITIES}>{(p) => <option value={p}>{p}</option>}</For>
          </select>
        </label>
        <label class="field">
          <span>Repeats</span>
          <input value={recurrence()} placeholder="every week" onInput={(e) => setRecurrence(e.currentTarget.value)} spellcheck={false} />
        </label>
        <For each={DATES}>
          {([k, label]) => (
            <label class="field">
              <span>
                {label} <em class="field-hint">{resolved(k)}</em>
              </span>
              <input
                ref={(el) => (dateInputs[k] = el)}
                class={`date-${k}`}
                value={dates()[k]}
                placeholder={k === "due" || t.source ? "YYYY-MM-DD, +3d, fri" : "YYYY-MM-DD, +3d, due-2d"}
                spellcheck={false}
                onFocus={(e) => e.currentTarget.select()}
                onInput={(e) => {
                  const v = e.currentTarget.value;
                  setDates((d) => ({ ...d, [k]: v }));
                }}
              />
            </label>
          )}
        </For>
        <Show when={!t.source}>
          <label class="field">
            <span>
              Time <em class="field-hint">{timeHint()}</em>
            </span>
            <input class="time" value={time()} placeholder="9-10:30, on its scheduled day" spellcheck={false} onFocus={(e) => e.currentTarget.select()} onInput={(e) => setTime(e.currentTarget.value)} />
          </label>
        </Show>
        <Show when={!t.source}>
          <label class="field">
            <span>
              Remind <em class="field-hint">{remindHint()}</em>
            </span>
            <input class="remind" value={remind()} placeholder="tomorrow 9am, 2h, due-2d" spellcheck={false} onFocus={(e) => e.currentTarget.select()} onInput={(e) => setRemind(e.currentTarget.value)} />
          </label>
        </Show>
        <label class="field">
          <span>
            Estimate <em class="field-hint">{estimateHint()}</em>
          </span>
          <input class="estimate" value={estimate()} placeholder="4h, 90m, 1.5d" spellcheck={false} onFocus={(e) => e.currentTarget.select()} onInput={(e) => setEstimate(e.currentTarget.value)} />
        </label>
        <label class="field wide">
          <span>Assignees</span>
          <input class="assignees" value={assignees()} placeholder="Names, separated by commas" spellcheck={false} onInput={(e) => setAssignees(e.currentTarget.value)} />
        </label>
        <Show when={people().length}>
          <div class="field wide task-editor-people" role="group" aria-label="People">
            <For each={people()}>
              {(p) => (
                <button
                  type="button"
                  class="chip"
                  classList={{ on: splitNames(assignees()).some((n) => n.toLowerCase() === p.name.toLowerCase()) }}
                  title={p.me ? "You" : p.name}
                  onClick={() => toggleAssignee(p.name)}
                >
                  {p.me ? `${p.name} (me)` : p.name}
                </button>
              )}
            </For>
          </div>
        </Show>
        <Show when={linked}>
          <Links
            label="Waits for"
            links={waits()}
            picking={picking() === "waits"}
            onAdd={() => setPicking("waits")}
            onOpen={openLink}
            onRemove={(i) => {
              setWaits((w) => w.filter((_, j) => j !== i));
              refresh();
            }}
          >
            <Show when={picking() === "waits"}>
              <TaskPicker
                label="Find the task it waits for"
                allowId
                exclude={new Set([key, ...waits().map((w) => w.key ?? `#${w.id}`)])}
                onClose={() => setPicking(null)}
                onPick={(l) => {
                  setWaits((w) => [...w, l]);
                  setPicking(null);
                  refresh();
                }}
              />
            </Show>
          </Links>
          <Links
            label="Blocks"
            links={blocks()}
            picking={picking() === "blocks"}
            onAdd={() => setPicking("blocks")}
            onOpen={openLink}
            onRemove={(i) => {
              setBlocks((b) => b.filter((_, j) => j !== i));
              refresh();
            }}
          >
            <Show when={picking() === "blocks"}>
              <TaskPicker
                label="Find the task that waits for this one"
                allowId={false}
                exclude={new Set([key, ...blocks().map((b) => b.key!)])}
                onClose={() => setPicking(null)}
                onPick={(l) => {
                  setBlocks((b) => [...b, l]);
                  setPicking(null);
                  refresh();
                }}
              />
            </Show>
          </Links>
          <label class="field">
            <span>ID</span>
            <input class="task-id" value={id()} placeholder={graph() ? "made when needed" : ""} spellcheck={false} onInput={(e) => setId(e.currentTarget.value)} />
          </label>
        </Show>
      </div>
      <Show when={linked && graph()?.edges.length}>
        <details
          class="task-editor-graph"
          open={graphOpen()}
          onToggle={(e) => {
            const open = e.currentTarget.open;
            setGraphOpen(open);
            localStorage.setItem(GRAPH_OPEN, open ? "open" : "closed");
            if (open) queueMicrotask(showGraph);
          }}
        >
          <summary>
            Graph <span class="task-editor-graph-n">{graph()!.nodes.length} tasks</span>
          </summary>
          <div class="task-editor-graph-box" ref={(el) => (graphBox = el)} />
        </details>
      </Show>
      <div class="field wide task-editor-preview">
        <span>{t.source ? `Changes sent to ${t.path}` : `Line written to ${t.path}`}</span>
        <pre class="line-preview">{preview()}</pre>
        <Show when={others().length}>
          <span class="task-editor-others-head">
            {others().length === 1 ? "And 1 other line" : `And ${others().length} other lines`}
          </span>
          <pre class="line-preview task-editor-others">{others().map((o) => `${o.where}\n  ${o.text}`).join("\n")}</pre>
        </Show>
      </div>
      <Show when={error()}>
        <div class="task-editor-error">{error()}</div>
      </Show>
      <div class="prompt-buttons">
        <span class="hint">Enter saves · Esc cancels</span>
        <button type="button" class="btn" onClick={() => closeModal()}>
          Cancel
        </button>
        <button type="submit" class="btn primary" disabled={saving() || !!error()}>
          Save
        </button>
      </div>
    </form>
  );
}

/** The editor, with the tasks gone through by the graph: Back and Forward, and a question before
 * changes not saved are left behind. */
function TaskEditorHost(props: { task: EditableTask; focus?: DateKey; onSaved?: () => void }) {
  const [history, setHistory] = createSignal<EditableTask[]>([props.task]);
  const [pos, setPos] = createSignal(0);
  const [asking, setAsking] = createSignal<(() => void) | null>(null);
  let editor: { dirty: () => boolean; persist: () => Promise<boolean> } | null = null;
  const leave = (then: () => void) => {
    if (editor?.dirty()) setAsking(() => then);
    else then();
  };
  const nav: Nav = {
    canBack: () => pos() > 0,
    canForward: () => pos() < history().length - 1,
    back: () => pos() > 0 && leave(() => setPos((p) => p - 1)),
    forward: () => pos() < history().length - 1 && leave(() => setPos((p) => p + 1)),
    go: (t) =>
      leave(() => {
        setHistory((h) => [...h.slice(0, pos() + 1), t]);
        setPos((p) => p + 1);
      }),
    replace: (t) => setHistory((h) => h.map((x, i) => (i === pos() ? t : x))),
    register: (h) => (editor = h),
  };
  const answer = async (how: "save" | "discard" | "stay") => {
    const then = asking();
    if (how === "save" && !(await editor?.persist())) return;
    setAsking(null);
    if (how !== "stay") then?.();
  };
  return (
    <div class="task-editor-host">
      <Show when={history()[pos()]} keyed>
        {(t) => <TaskEditor task={t} focus={pos() === 0 ? props.focus : undefined} onSaved={props.onSaved} nav={nav} />}
      </Show>
      <Show when={asking()}>
        <div
          class="task-editor-ask"
          role="alertdialog"
          aria-label="Changes not saved"
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Escape") {
              e.preventDefault();
              void answer("stay");
            }
          }}
        >
          <p>This task has changes that are not saved.</p>
          <div class="prompt-buttons">
            <button type="button" class="btn primary" ref={(el) => queueMicrotask(() => el.focus())} onClick={() => void answer("save")}>
              Save and go
            </button>
            <button type="button" class="btn" onClick={() => void answer("discard")}>
              Discard and go
            </button>
            <button type="button" class="btn" onClick={() => void answer("stay")}>
              Stay
            </button>
          </div>
        </div>
      </Show>
    </div>
  );
}

export function openTaskEditor(task: EditableTask, opts: { focus?: DateKey; onSaved?: () => void } = {}) {
  openModal(() => <TaskEditorHost task={task} focus={opts.focus} onSaved={opts.onSaved} />);
}
