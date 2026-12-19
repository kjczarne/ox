// A GitHub project as a board (`github:open-board`, the view `ox:github-board`): a list for each
// Status option, in the project's order, drawn with the Kanban board's styles. Moving a card
// changes its Status, ticking it marks it done, and a card is edited as a task; each edit
// changes the pulled copy at once and is pushed to GitHub after a moment (core github/). The
// lists themselves belong to the project's Status field, so they are not changed here.

import { createMemo, createResource, createSignal, For, onCleanup, Show } from "solid-js";
import { render } from "solid-js/web";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import { runCommand } from "../../commands";
import { colorOf, initials } from "../../people";
import type { ViewContext } from "../../plugins";
import { host } from "../../render/host";
import { inlineHtml } from "../../render/inline";
import { config, notify } from "../../state";
import { reportTaskError } from "../../taskedit";
import type { TaskOut } from "../../types";
import { dueLevel } from "../kanban/model";
import { shortDate, todayIso } from "../timeline/dates";
import { boardColumns, cardMatches, iterationsOf, moveSelection, type BoardFilter } from "./model";

/** Change a card's task (through the source, with Undo). */
async function edit(t: TaskOut, fields: Parameters<typeof api.sourceSetFields>[2], what: string) {
  try {
    const r = await api.sourceSetFields(t.source!, t.item!.id, fields);
    if (!r.written) return;
    notify(`${what} (sent to GitHub in a moment)`, "info", 6000, {
      label: "Undo",
      run: () => void api.sourceSetFields(t.source!, t.item!.id, r.undo).catch(reportTaskError),
    });
  } catch (e) {
    reportTaskError(e);
  }
}

function Board(props: { ctx: ViewContext }) {
  const source = () => String(props.ctx.state.source ?? "");
  const [tick, setTick] = createSignal(0);
  let timer: number | undefined;
  onCleanup(
    onIndexChange(() => {
      clearTimeout(timer);
      timer = window.setTimeout(() => setTick((n) => n + 1), 150);
    }),
  );
  onCleanup(() => clearTimeout(timer));
  const [data] = createResource(
    () => [source(), tick()] as const,
    async ([src]) => {
      if (!src) return null;
      const [st, q] = await Promise.all([api.githubStatus(), api.tasksQuery(`source is ${src}`, null)]);
      const info = st.sources.find((s) => s.name === src);
      const tasks = q.groups.flatMap((g) => g.tasks);
      return { info, tasks, error: q.errors[0] ?? null };
    },
  );
  const [people] = createResource(() => api.peopleList().catch(() => null));
  // The filter, kept with the tab.
  const [filter, setFilter] = createSignal<BoardFilter>({
    who: String(props.ctx.state.who ?? ""),
    iteration: String(props.ctx.state.iteration ?? ""),
    text: String(props.ctx.state.text ?? ""),
  });
  const columns = createMemo(() => {
    const d = data();
    if (!d) return [];
    const f = filter();
    return boardColumns(d.tasks, d.info?.statuses ?? []).map((c) => ({ ...c, cards: c.cards.filter((t) => cardMatches(t, f)) }));
  });
  const [sel, setSel] = createSignal({ col: 0, row: 0 });
  const [dragging, setDragging] = createSignal<TaskOut | null>(null);
  const [over, setOver] = createSignal<string | null>(null);
  const today = todayIso();
  let root!: HTMLDivElement;

  const selected = () => columns()[sel().col]?.cards[sel().row] ?? null;
  const moveTo = (t: TaskOut, name: string) => {
    if (!name || name.toLowerCase() === (t.status_name ?? "").toLowerCase()) return;
    void edit(t, { status_name: name }, `“${t.description}” moved to ${name}`);
  };
  const open = (t: TaskOut) => t.item?.url && window.open(t.item.url, "_blank", "noopener");
  const toggle = async (t: TaskOut) => {
    try {
      const r = await api.sourceToggle(t.source!, t.item!.id);
      if (r.written)
        notify(`“${t.description}” ${t.status_type === "DONE" ? "reopened" : "done"}`, "info", 6000, {
          label: "Undo",
          run: () => void api.sourceSetFields(t.source!, t.item!.id, r.undo).catch(reportTaskError),
        });
    } catch (e) {
      reportTaskError(e);
    }
  };
  const editCard = (t: TaskOut) => host.editTask({ ...t, recurrence: null });

  const onKey = (e: KeyboardEvent) => {
    if ((e.target as HTMLElement).closest("input, select, textarea")) return;
    const cols = columns();
    const t = selected();
    const k = e.key;
    if (["h", "j", "k", "l", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(k) && !e.shiftKey) {
      setSel(moveSelection(cols.map((c) => c.cards.length), sel(), k));
    } else if ((k === "H" || k === "L") && t) {
      // The card to the list on its left or right.
      const names = cols.map((c) => c.name);
      const to = names[sel().col + (k === "H" ? -1 : 1)];
      if (to) moveTo(t, to);
    } else if (k === "Enter" && t) editCard(t);
    else if (k === "o" && t) open(t);
    else if (k === "x" && t) void toggle(t);
    else if (k === "a" && t) void runCommand("task:assign", t);
    else if (k === "e" && t) void runCommand("task:estimate", t);
    else if (k === "/") root.querySelector<HTMLInputElement>(".kb-filter")?.focus();
    else return;
    e.preventDefault();
    queueMicrotask(() => root.querySelector<HTMLElement>(".kb-card.selected")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
  };

  const Card = (p: { t: TaskOut; col: number; row: number }) => {
    const t = () => p.t;
    const done = () => t().status_type === "DONE" || t().status_type === "CANCELLED";
    return (
      <div
        class="kb-card gh-card"
        classList={{ done: done(), selected: sel().col === p.col && sel().row === p.row }}
        draggable={true}
        onDragStart={(e) => {
          e.dataTransfer?.setData("text/plain", t().description);
          setDragging(t());
        }}
        onDragEnd={() => {
          setDragging(null);
          setOver(null);
        }}
        onClick={() => setSel({ col: p.col, row: p.row })}
        onDblClick={() => editCard(t())}
        onMouseDown={(e) => e.button === 1 && e.preventDefault()}
        onAuxClick={(e) => e.button === 1 && open(t())}
      >
        <div class="kb-card-main">
          <input type="checkbox" class="kb-check" checked={done()} aria-label={done() ? "Reopen" : "Mark as done"} onClick={(e) => (e.preventDefault(), void toggle(t()))} />
          <span class="kb-text" innerHTML={inlineHtml(t().description)} />
        </div>
        <div class="kb-meta">
          <For each={t().assignees ?? []}>
            {(a) => (
              <span class="kb-chip kb-who" title={a} style={{ "--person": colorOf(a, config()?.people) }}>
                {initials(a)}
              </span>
            )}
          </For>
          <Show when={t().priority && t().priority !== "normal" && t().priority !== "none"}>
            <span class={`kb-chip kb-prio p-${t().priority}`}>{t().priority}</span>
          </Show>
          <Show when={t().estimate}>
            <span class="kb-chip" title="Estimate">
              ⏱ {t().estimate}
            </span>
          </Show>
          <Show when={t().item?.iteration}>{(i) => <span class="kb-chip" title={`${i().start} to ${i().end}`}>↻ {i().title}</span>}</Show>
          <Show when={t().due}>
            {(d) => (
              <span class={`kb-chip kb-due lv-${done() ? "done" : dueLevel(d(), today, 3, 7)}`} title={`Due ${d()}`}>
                📅 {shortDate(d())}
              </span>
            )}
          </Show>
          <Show when={t().item?.reference}>
            {(r) => (
              <a class="kb-chip gh-ref" href={t().item!.url ?? "#"} target="_blank" rel="noopener" onClick={(e) => e.stopPropagation()}>
                {r()}
              </a>
            )}
          </Show>
        </div>
      </div>
    );
  };

  const set = (patch: Partial<BoardFilter>) => {
    setFilter((f) => ({ ...f, ...patch }));
    props.ctx.setState(patch);
  };
  const total = () => data()?.tasks.length ?? 0;

  return (
    <div class="kb-board gh-board" ref={root} tabIndex={0} onKeyDown={onKey}>
      <div class="kb-head">
        <span class="kb-title">{data()?.info?.title ?? source().replace(/^github:/, "")}</span>
        <span class="kb-count">
          {total()} item{total() === 1 ? "" : "s"}
        </span>
        <span class="spacer" />
        <select class="gh-who" aria-label="Whose items" value={filter().who} onChange={(e) => set({ who: e.currentTarget.value })}>
          <option value="">Everyone's</option>
          <option value="-">Nobody's</option>
          <For each={people()?.people ?? []}>{(m) => <option value={m.name}>{m.name}</option>}</For>
        </select>
        <select class="gh-iteration" aria-label="Iteration" value={filter().iteration} onChange={(e) => set({ iteration: e.currentTarget.value })}>
          <option value="">Any iteration</option>
          <option value="-">No iteration</option>
          <For each={iterationsOf(data()?.tasks ?? [])}>{(i) => <option value={i}>{i}</option>}</For>
        </select>
        <input class="kb-filter" type="search" placeholder="Filter items (/)" value={filter().text} onInput={(e) => set({ text: e.currentTarget.value })} aria-label="Filter items" spellcheck={false} />
        <button type="button" class="btn small" title="Pull and push now (github:sync)" onClick={() => void runCommand("github:sync")}>
          Sync
        </button>
        <Show when={data()?.info?.url}>
          {(u) => (
            <a class="btn small" href={u()} target="_blank" rel="noopener">
              On GitHub
            </a>
          )}
        </Show>
      </div>
      <Show when={!data.loading || data()} fallback={<div class="kb-loading">Loading…</div>}>
        <Show
          when={data()?.info}
          fallback={<div class="kb-loading">{source() ? `${source()} is not a project in the GitHub plugin's settings (github:add-project).` : "No project."}</div>}
        >
          <Show when={data()?.info?.items != null} fallback={<div class="kb-loading">Not pulled yet: github:sync pulls it.</div>}>
            <div class="kb-lanes">
              <For each={columns()}>
                {(col, ci) => (
                  <div
                    class="kb-lane"
                    classList={{ "drop-here": over() === col.name && !!col.name }}
                    onDragOver={(e) => {
                      if (dragging() && col.name) {
                        e.preventDefault();
                        setOver(col.name);
                      }
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      const t = dragging();
                      setDragging(null);
                      setOver(null);
                      if (t) moveTo(t, col.name);
                    }}
                  >
                    <div class="kb-lane-head">
                      <span class="kb-lane-title">{col.name || "No status"}</span>
                      <span class="kb-count">{col.cards.length}</span>
                    </div>
                    <div class="kb-cards">
                      <For each={col.cards}>{(t, ri) => <Card t={t} col={ci()} row={ri()} />}</For>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </Show>
      </Show>
      <div class="gh-keys">h j k l move · H L move the card · Enter edit · x done · a assign · e estimate · o open on GitHub · / filter</div>
    </div>
  );
}

/** Draw the board into a view's element. */
export function mountBoard(el: HTMLElement, ctx: ViewContext): () => void {
  return render(() => <Board ctx={ctx} />, el);
}
