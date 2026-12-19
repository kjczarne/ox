// The GitHub plugin's dialogs: the edits waiting to be pushed (with Push, Drop and, for
// conflicts, Push mine), and the mapping of a project's fields to Ox's, when one is added.

import { createSignal, For, onMount, Show } from "solid-js";
import { api } from "../../api";
import { closeModal, notify, openModal } from "../../state";
import {
  conflictRow,
  errorText,
  fieldsOf,
  LEVELS,
  mappingProblems,
  pendingRow,
  statusTypes,
  withStatusType,
  type GhStatus,
  type ProjectConfig,
  type ProjectMeta,
} from "./model";

/** The queue and the conflicts. `after` is called with the status once something changed. */
export function showPending(initial: GhStatus, after: (s: GhStatus) => void) {
  const [st, setSt] = createSignal(initial);
  const [busy, setBusy] = createSignal(false);
  const run = async (f: () => Promise<GhStatus | unknown>) => {
    setBusy(true);
    try {
      await f();
    } catch (e) {
      notify(`GitHub: ${errorText(e)}`, "warn", 8000);
    }
    const s = await api.githubStatus().catch(() => null);
    setBusy(false);
    if (s) {
      setSt(s);
      after(s);
    }
  };
  openModal(() => {
    let first!: HTMLButtonElement;
    onMount(() => first?.focus());
    return (
      <div
        class="prompt gh-pending"
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") {
            e.preventDefault();
            closeModal();
          }
        }}
      >
        <div class="prompt-title">GitHub: edits not pushed yet</div>
        <Show when={st().conflicts.length}>
          <div class="gh-section">Conflicts: GitHub's value had changed since your edit, so GitHub's was kept.</div>
          <For each={st().conflicts}>
            {(c) => (
              <div class="gh-row conflict">
                <div class="gh-row-text">
                  <div>{conflictRow(c).label}</div>
                  <div class="gh-row-detail">{conflictRow(c).detail}</div>
                </div>
                <button class="btn small" disabled={busy()} onClick={() => void run(() => api.githubPushMine(c.id))}>
                  Push mine
                </button>
                <button class="btn small" disabled={busy()} onClick={() => void run(() => api.githubDrop(c.id))}>
                  Keep GitHub's
                </button>
              </div>
            )}
          </For>
        </Show>
        <Show when={st().pending.length} fallback={<Show when={!st().conflicts.length}><div class="gh-row-detail">Nothing waits: every edit is on GitHub.</div></Show>}>
          <div class="gh-section">Waiting to be pushed</div>
          <For each={st().pending}>
            {(p) => (
              <div class="gh-row" classList={{ failed: !!p.error }}>
                <div class="gh-row-text">
                  <div>{pendingRow(p).label}</div>
                  <div class="gh-row-detail">{pendingRow(p).detail}</div>
                </div>
                <button class="btn small" disabled={busy()} onClick={() => void run(() => api.githubDrop(p.id))}>
                  Drop
                </button>
              </div>
            )}
          </For>
        </Show>
        <Show when={st().offline || st().error}>
          <div class="gh-row-detail gh-error">{st().error}</div>
        </Show>
        <div class="prompt-buttons">
          <button ref={first} class="btn primary" disabled={busy() || !st().pending.length} onClick={() => void run(() => api.githubPush())}>
            Push now
          </button>
          <button class="btn" disabled={busy()} onClick={() => void run(() => api.githubSync(true))}>
            Pull and push
          </button>
          <button class="btn" onClick={() => closeModal()}>
            Close
          </button>
        </div>
      </div>
    );
  });
}

/** Edit a project's mapping; resolves with it, or null when cancelled. */
export function editMapping(meta: ProjectMeta, proposed: ProjectConfig): Promise<ProjectConfig | null> {
  return new Promise((resolve) => {
    const [p, setP] = createSignal<ProjectConfig>(proposed);
    const set = (patch: Partial<ProjectConfig>) => setP((x) => ({ ...x, ...patch }));
    const done = (v: ProjectConfig | null) => {
      resolve(v);
      closeModal();
    };
    const selects = fieldsOf(meta, "SINGLE_SELECT");
    const dates = fieldsOf(meta, "DATE");
    const field = (name: string) => meta.fields.find((f) => f.name.toLowerCase() === name.toLowerCase());
    const optionsOf = (name: string) => field(name)?.options.map(([n]) => n) ?? [];
    const save = () => {
      const problems = mappingProblems(p(), meta);
      if (problems.length) return notify(problems.join(" "), "warn", 8000);
      done(p());
    };
    openModal(
      () => (
        <div
          class="prompt gh-mapping"
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Escape") {
              e.preventDefault();
              done(null);
            } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              save();
            }
          }}
        >
          <div class="prompt-title">
            {meta.title}: how its fields read in Ox
          </div>
          <label class="gh-field">
            <span>Statuses</span>
            <select value={p().status} onChange={(e) => set({ status: e.currentTarget.value })}>
              <For each={selects}>{(f) => <option value={f.name}>{f.name}</option>}</For>
            </select>
          </label>
          <div class="gh-statuses">
            <For each={statusTypes(p(), meta)}>
              {(o) => (
                <label class="gh-field sub">
                  <span>{o.name}</span>
                  <select value={o.type} onChange={(e) => setP(withStatusType(p(), o.name, e.currentTarget.value as "todo"))}>
                    <option value="todo">to do</option>
                    <option value="in_progress">in progress</option>
                    <option value="done">done</option>
                    <option value="cancelled">cancelled</option>
                  </select>
                </label>
              )}
            </For>
          </div>
          <label class="gh-field">
            <span>Priority</span>
            <select
              value={p().priority?.field ?? ""}
              onChange={(e) => {
                const name = e.currentTarget.value;
                if (!name) return set({ priority: null });
                const opts = optionsOf(name);
                const map: Record<string, string> = { field: name };
                opts.forEach((o, i) => (map[o] = LEVELS[Math.min(4, Math.floor((i * 5) / Math.max(1, opts.length)))]));
                set({ priority: map as ProjectConfig["priority"] });
              }}
            >
              <option value="">none</option>
              <For each={selects}>{(f) => <option value={f.name}>{f.name}</option>}</For>
            </select>
          </label>
          <Show when={p().priority}>
            {(pm) => (
              <div class="gh-statuses">
                <For each={optionsOf(pm().field)}>
                  {(o) => (
                    <label class="gh-field sub">
                      <span>{o}</span>
                      <select value={pm()[o] ?? ""} onChange={(e) => set({ priority: { ...pm(), [o]: e.currentTarget.value } })}>
                        <option value="">none</option>
                        <For each={LEVELS}>{(l) => <option value={l}>{l}</option>}</For>
                      </select>
                    </label>
                  )}
                </For>
              </div>
            )}
          </Show>
          <label class="gh-field">
            <span>Estimate</span>
            <select
              value={p().estimate?.field ?? ""}
              onChange={(e) => {
                const name = e.currentTarget.value;
                set({ estimate: name ? ({ field: name } as ProjectConfig["estimate"]) : null });
              }}
            >
              <option value="">none</option>
              <For each={fieldsOf(meta, "NUMBER", "SINGLE_SELECT")}>{(f) => <option value={f.name}>{f.name}{f.kind === "NUMBER" ? " (hours)" : " (sizes)"}</option>}</For>
            </select>
          </label>
          <Show when={p().estimate && field(p().estimate!.field)?.kind === "SINGLE_SELECT"}>
            <div class="gh-statuses">
              <For each={optionsOf(p().estimate!.field)}>
                {(o) => (
                  <label class="gh-field sub">
                    <span>{o}</span>
                    <input value={p().estimate![o] ?? ""} placeholder="4h, 1d" spellcheck={false} onChange={(e) => set({ estimate: { ...p().estimate!, [o]: e.currentTarget.value.trim() } })} />
                  </label>
                )}
              </For>
            </div>
          </Show>
          <For each={[["start", "Start date"], ["due", "Due date"], ["scheduled", "Scheduled date"]] as const}>
            {([k, label]) => (
              <label class="gh-field">
                <span>{label}</span>
                <select value={p()[k]} onChange={(e) => set({ [k]: e.currentTarget.value })}>
                  <option value="">none</option>
                  <For each={dates}>{(f) => <option value={f.name}>{f.name}</option>}</For>
                </select>
              </label>
            )}
          </For>
          <label class="gh-field">
            <span>Iteration</span>
            <select value={p().iteration} onChange={(e) => set({ iteration: e.currentTarget.value })}>
              <option value="">none</option>
              <For each={fieldsOf(meta, "ITERATION")}>{(f) => <option value={f.name}>{f.name}</option>}</For>
            </select>
          </label>
          <label class="gh-field">
            <span>New issues in</span>
            <input value={p().repository} placeholder="owner/repository (empty: drafts)" spellcheck={false} onInput={(e) => set({ repository: e.currentTarget.value.trim() })} />
          </label>
          <div class="prompt-buttons">
            <button class="btn primary" onClick={save}>
              Add <kbd>Ctrl+↵</kbd>
            </button>
            <button class="btn" onClick={() => done(null)}>
              Cancel <kbd>Esc</kbd>
            </button>
          </div>
        </div>
      ),
      () => resolve(null),
    );
  });
}
