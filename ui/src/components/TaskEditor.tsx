// The task editor: a task's description, status, priority, dates, recurrence and reminder as fields,
// with a preview of the exact line Ox will write (in the line's own format).

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { api } from "../api";
import { parseHours, splitNames } from "../plugins/team/model";
import { parseDateInput, parseWhen } from "../render/dateinput";
import type { EditableTask } from "../render/host";
import { closeModal, config, openModal } from "../state";
import { setTaskFields } from "../taskedit";
import type { TaskFields } from "../types";

const PRIORITIES = ["highest", "high", "medium", "none", "low", "lowest"];
type DateKey = "start" | "scheduled" | "due";
const DATES: [DateKey, string][] = [
  ["start", "Start"],
  ["scheduled", "Scheduled"],
  ["due", "Due"],
];

/** The changed fields, or an error for a date that does not parse. */
export function fieldChanges(
  t: EditableTask,
  v: { description: string; status: string; priority: string; recurrence: string; start: string; scheduled: string; due: string; remind?: string; assignees?: string; estimate?: string },
  now = new Date(),
): { fields: TaskFields; error: string | null } {
  const fields: TaskFields = {};
  let error: string | null = null;
  if (v.description.trim() !== t.description.trim()) fields.description = v.description;
  if (v.status !== t.status) fields.status = v.status;
  if (v.priority !== (t.priority || "none")) fields.priority = v.priority;
  if (v.recurrence.trim() !== (t.recurrence ?? "").trim()) fields.recurrence = v.recurrence.trim();
  for (const [k, label] of DATES) {
    const text = v[k].trim();
    const date = text ? parseDateInput(text, t[k] ?? null, now) : null;
    if (text && !date) error ??= `${label}: not a date (try 2026-12-01, tomorrow, +3d, fri)`;
    else if (date !== (t[k] ?? null)) fields[k] = date;
  }
  if (v.remind !== undefined) {
    const text = v.remind.trim();
    const value = text ? parseWhen(text, now) : null;
    if (text && !value) error ??= "Remind: not a time (try 2026-12-10 09:00, tomorrow 9am, fri, 2h)";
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

function TaskEditor(props: { task: EditableTask; focus?: DateKey; onSaved?: () => void }) {
  const t = props.task;
  const [desc, setDesc] = createSignal(t.description);
  const [status, setStatus] = createSignal(t.status);
  const [priority, setPriority] = createSignal(t.priority || "none");
  const [recurrence, setRecurrence] = createSignal(t.recurrence ?? "");
  const [dates, setDates] = createSignal<Record<DateKey, string>>({ start: t.start ?? "", scheduled: t.scheduled ?? "", due: t.due ?? "" });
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
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  let first!: HTMLInputElement;
  const dateInputs: Partial<Record<DateKey, HTMLInputElement>> = {};

  const statuses = () => {
    const list = config()?.tasks.statuses ?? [];
    return list.some((s) => s.symbol === t.status) ? list : [{ symbol: t.status, name: `[${t.status}]`, next: " ", type: "TODO" }, ...list];
  };
  const changes = () =>
    fieldChanges(t, { description: desc(), status: status(), priority: priority(), recurrence: recurrence(), ...dates(), remind: t.source ? undefined : remind(), assignees: assignees(), estimate: estimate() });

  let timer: number | undefined;
  let seq = 0;
  const refresh = () => {
    clearTimeout(timer);
    timer = window.setTimeout(async () => {
      const my = ++seq;
      const c = changes();
      if (c.error) {
        setError(c.error);
        return;
      }
      if (!Object.keys(c.fields).length) {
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

  const save = async () => {
    const c = changes();
    if (c.error) {
      setError(c.error);
      return;
    }
    if (!Object.keys(c.fields).length) {
      closeModal();
      return;
    }
    setSaving(true);
    const r = await setTaskFields(t, c.fields, "Saved");
    setSaving(false);
    if (r) {
      closeModal();
      props.onSaved?.();
    }
  };

  onMount(() => {
    const el = (props.focus && dateInputs[props.focus]) || first;
    el.focus();
    el.select();
  });

  const resolved = (k: DateKey) => {
    const text = dates()[k].trim();
    if (!text || /^\d{4}-\d{2}-\d{2}$/.test(text)) return "";
    const d = parseDateInput(text, t[k] ?? null);
    return d ? `→ ${d}` : "?";
  };

  const estimateHint = () => {
    const text = estimate().trim();
    if (!text) return "";
    const h = parseHours(text);
    return h == null ? "?" : `= ${Math.round(h * 100) / 100}h`;
  };

  const remindHint = () => {
    const text = remind().trim();
    if (!text || text === t.remind) return "";
    const v = parseWhen(text, new Date());
    return v ? `→ ${v}` : "?";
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
        }
      }}
    >
      <div class="prompt-title">Edit task</div>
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
                placeholder="YYYY-MM-DD, +3d, fri"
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
              Remind <em class="field-hint">{remindHint()}</em>
            </span>
            <input class="remind" value={remind()} placeholder="tomorrow 9am, 2h, fri" spellcheck={false} onFocus={(e) => e.currentTarget.select()} onInput={(e) => setRemind(e.currentTarget.value)} />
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
      </div>
      <div class="field wide task-editor-preview">
        <span>{t.source ? `Changes sent to ${t.path}` : `Line written to ${t.path}`}</span>
        <pre class="line-preview">{preview()}</pre>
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

export function openTaskEditor(task: EditableTask, opts: { focus?: DateKey; onSaved?: () => void } = {}) {
  openModal(() => <TaskEditor task={task} focus={opts.focus} onSaved={opts.onSaved} />);
}
