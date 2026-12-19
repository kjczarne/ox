// The Team tab (`team:open`, the view `ox:team`): each person's load against their hours, week by
// week (or a project's iterations); one person's queue in the order the forecast works it; and
// triage, the tasks that lack an assignee, a priority, an estimate or a due date. Every change
// goes through the task edit path with an Undo notice: a line edit for a note's task, a pushed
// edit for a GitHub item. The numbers come from the core (team/plan.rs).

import { createEffect, createMemo, createResource, createSignal, For, onCleanup, Show } from "solid-js";
import { render } from "solid-js/web";
import { openPath } from "../../actions";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import { runCommand } from "../../commands";
import { pickFrom, promptModal } from "../../components/modals";
import { colorOf, initials } from "../../people";
import { pluginEnabled, type ViewContext } from "../../plugins";
import { parseDateInput } from "../../render/dateinput";
import { host } from "../../render/host";
import { inlineHtml } from "../../render/inline";
import { config, notify } from "../../state";
import { setTaskFields } from "../../taskedit";
import type { TaskOut } from "../../types";
import { lineTicket, ticketUrl } from "../github/model";
import { shortDate, todayIso } from "../timeline/dates";
import {
  addDays,
  byTeam,
  cellTasks,
  forecastLine,
  hoursText,
  loadLevel,
  loadPercent,
  stepPriority,
  triage,
  withoutFields,
  type Missing,
  type PlanRow,
} from "./model";

type Layout = "load" | "queue" | "triage";

const label = (t: TaskOut) => withoutFields(t.description, t.fields);

/** The actions every layout shares, on one task. */
async function act(key: string, t: TaskOut, iterations: (source: string) => { title: string }[]): Promise<boolean> {
  const what = `“${label(t)}”`;
  switch (key) {
    case "a":
      await runCommand("task:assign", t);
      return true;
    case "e":
      await runCommand("task:estimate", t);
      return true;
    case "+":
    case "=":
    case "-": {
      const p = stepPriority(t.priority, key === "-" ? -1 : 1);
      if (p !== t.priority) await setTaskFields(t, { priority: p }, `${what}: priority ${p}`);
      return true;
    }
    case "h":
    case "l": {
      const due = addDays(t.due ?? todayIso(), key === "h" ? -1 : 1);
      await setTaskFields(t, { due }, `${what}: due ${shortDate(due)}`);
      return true;
    }
    case "d": {
      const v = await promptModal({ title: `Due date of ${what}`, value: t.due ?? "", placeholder: "2026-12-01, fri, +3d, or empty to clear" });
      if (v == null) return true;
      const due = v.trim() ? parseDateInput(v, t.due) : null;
      if (v.trim() && !due) notify(`"${v}" is not a date`, "warn");
      else await setTaskFields(t, { due }, due ? `${what}: due ${shortDate(due)}` : `${what}: no due date`);
      return true;
    }
    case "i": {
      const list = t.source ? iterations(t.source) : [];
      if (!list.length) {
        notify(t.source ? "This project has no iterations (or no iteration field is mapped)" : "Only GitHub items have iterations", "warn");
        return true;
      }
      const picked = await pickFrom(`Iteration of ${what}`, ["(none)", ...list.map((i) => i.title)]);
      if (picked != null) await setTaskFields(t, { iteration: picked === "(none)" ? null : picked }, picked === "(none)" ? `${what}: no iteration` : `${what}: ${picked}`);
      return true;
    }
    case "Enter":
      host.editTask({ ...t, recurrence: t.recurrence ?? null });
      return true;
    case "o": {
      if (!t.source) {
        await openPath(t.path, { mode: "tab", target: { line: t.line } });
        return true;
      }
      // A GitHub item: its companion note, if it has one.
      const ticket = t.item?.reference ?? t.item?.id;
      const r = ticket ? await api.githubItem({ ticket }).catch(() => null) : null;
      const c = r?.companions[0];
      if (c) await openPath(c.path, { mode: "tab", target: c.line != null ? { line: c.line } : undefined });
      else notify("No note is tied to this item (github:link-note, or [gh_ticket:: …] on a task)", "warn");
      return true;
    }
    case "g": {
      const url = t.item?.url ?? (lineTicket(t.raw) ? ticketUrl(lineTicket(t.raw)!) : null);
      if (url) window.open(url, "_blank", "noopener");
      else notify("Not tied to anything on GitHub", "warn");
      return true;
    }
  }
  return false;
}

function TeamView(props: { ctx: ViewContext; plugin: { settings(): Record<string, any> } }) {
  const st = props.ctx.state;
  const [layout, setLayout] = createSignal<Layout>((st.layout as Layout) ?? "load");
  const [team, setTeam] = createSignal(String(st.team ?? props.plugin.settings().team ?? ""));
  const [source, setSource] = createSignal(String(st.source ?? ""));
  const [from, setFrom] = createSignal(String(st.from ?? todayIso()));
  const [weeks] = createSignal(Number(st.weeks ?? 6));
  const [person, setPerson] = createSignal(String(st.person ?? ""));
  const [sel, setSel] = createSignal({ row: 0, col: 0 });
  const [qsel, setQsel] = createSignal(0);
  const [narrow, setNarrow] = createSignal(window.matchMedia("(max-width: 700px)").matches);
  const mq = window.matchMedia("(max-width: 700px)");
  const onMq = () => setNarrow(mq.matches);
  mq.addEventListener("change", onMq);
  onCleanup(() => mq.removeEventListener("change", onMq));
  createEffect(() => props.ctx.setState({ layout: layout(), team: team(), source: source(), from: from(), weeks: weeks(), person: person() }));

  const [tick, setTick] = createSignal(0);
  let timer: number | undefined;
  onCleanup(
    onIndexChange(() => {
      clearTimeout(timer);
      timer = window.setTimeout(() => setTick((n) => n + 1), 250);
    }),
  );
  onCleanup(() => clearTimeout(timer));
  const [load] = createResource(
    () => ({ team: team(), from: from(), weeks: weeks(), source: source(), t: tick() }),
    (q) => api.teamLoad({ team: q.team, from: q.from, weeks: q.weeks, source: q.source || undefined }),
  );
  const [gh] = createResource(
    () => tick() + (pluginEnabled("github") ? 0 : -1e9),
    (n) => (n < 0 ? null : api.githubStatus().catch(() => null)),
  );
  const iterations = (src: string) => gh()?.sources.find((s) => s.name === src)?.iterations ?? [];
  const who = () => person() || load()?.me || load()?.rows[0]?.name || "";
  const [forecast] = createResource(
    () => (layout() === "queue" && who() ? { p: who(), s: source(), t: tick() } : null),
    (q) => api.teamForecast(q.p, q.s || undefined),
  );
  const triaged = createMemo(() => triage(Object.values(load()?.tasks ?? {})));
  const rows = createMemo<PlanRow[]>(() => {
    const l = load();
    if (!l) return [];
    return l.unassigned.cells.some((c) => c.load > 0) || l.unassigned.backlog > 0 ? [...l.rows, { ...l.unassigned, name: "" }] : l.rows;
  });
  let root!: HTMLDivElement;

  /** The task under the selection, in Queue or Triage. */
  const current = (): TaskOut | null => {
    if (layout() === "queue") return forecast()?.tasks[qsel()]?.task ?? null;
    if (layout() === "triage") return triaged()[qsel()]?.task ?? null;
    return null;
  };

  const step = (n: number) => {
    const l = load();
    if (!l) return;
    const days = l.by === "weeks" ? 7 * n : 0;
    if (days) setFrom(addDays(from(), days));
    else {
      // Iterations: from the start of the one before or after.
      const cols = l.columns;
      const to = n > 0 ? cols[1] ?? cols[0] : null;
      if (to) setFrom(to.start);
      else if (cols[0]) setFrom(addDays(cols[0].start, -1));
    }
  };

  const openQueue = (name: string) => {
    setPerson(name);
    setLayout("queue");
    setQsel(0);
  };

  const onKey = async (e: KeyboardEvent) => {
    if ((e.target as HTMLElement).closest("input, select, textarea")) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key;
    if (k === "1" || k === "2" || k === "3") {
      setLayout((["load", "queue", "triage"] as Layout[])[Number(k) - 1]);
      setQsel(0);
    } else if (k === "[" || k === "]") step(k === "[" ? -1 : 1);
    else if (layout() === "load") {
      const r = rows();
      const cols = load()?.columns.length ?? 0;
      const s = sel();
      if (k === "j" || k === "ArrowDown") setSel({ ...s, row: Math.min(r.length - 1, s.row + 1) });
      else if (k === "k" || k === "ArrowUp") setSel({ ...s, row: Math.max(0, s.row - 1) });
      else if (k === "l" || k === "ArrowRight") setSel({ ...s, col: Math.min(cols - 1, s.col + 1) });
      else if (k === "h" || k === "ArrowLeft") setSel({ ...s, col: Math.max(0, s.col - 1) });
      else if (k === "Enter" && r[s.row]?.name) openQueue(r[s.row].name);
      else return;
    } else {
      const n = layout() === "queue" ? forecast()?.tasks.length ?? 0 : triaged().length;
      if (k === "j" || k === "ArrowDown") setQsel(Math.min(n - 1, qsel() + 1));
      else if (k === "k" || k === "ArrowUp") setQsel(Math.max(0, qsel() - 1));
      else {
        const t = current();
        if (!t) return;
        e.preventDefault();
        if (!(await act(k === "p" ? "+" : k, t, iterations))) return;
      }
    }
    e.preventDefault();
    queueMicrotask(() => root.querySelector<HTMLElement>(".selected")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
  };

  const Cell = (p: { row: PlanRow; ci: number; ri: number }) => {
    const c = () => p.row.cells[p.ci];
    const level = () => (p.row.name ? loadLevel(c()) : "none");
    return (
      <td
        class={`team-cell lv-${level()}`}
        classList={{ selected: sel().row === p.ri && sel().col === p.ci }}
        title={`${hoursText(c().load)}h of ${hoursText(c().capacity)}h${c().unestimated ? `; ${c().unestimated} not estimated (counted at the default)` : ""}\n${cellTasks(load()!, c())
          .map((t) => `• ${label(t)}`)
          .join("\n")}`}
        onClick={() => setSel({ row: p.ri, col: p.ci })}
        onDblClick={() => p.row.name && openQueue(p.row.name)}
      >
        <Show when={p.row.name} fallback={<span class="team-hours">{c().load ? `${hoursText(c().load)}h` : ""}</span>}>
          <div class="team-bar">
            <div class="team-fill" style={{ width: `${loadPercent(c())}%` }} />
          </div>
          <span class="team-hours">
            {hoursText(c().load)}/{hoursText(c().capacity)}h
          </span>
        </Show>
        <Show when={c().unestimated}>
          <span class="team-unest" title="Tasks without an estimate">
            +{c().unestimated}?
          </span>
        </Show>
      </td>
    );
  };

  const Who = (p: { name: string }) => (
    <Show when={p.name} fallback={<span class="team-nobody">Nobody</span>}>
      <span class="ox-assignee" style={{ "--person": colorOf(p.name, config()?.people) }}>
        {initials(p.name)}
      </span>{" "}
      {p.name}
    </Show>
  );

  const TaskRow = (p: { t: TaskOut; i: number; extra?: any }) => (
    <div class="team-task" classList={{ selected: qsel() === p.i }} onClick={() => setQsel(p.i)} onDblClick={() => void act("Enter", p.t, iterations)}>
      <span class={`team-prio p-${p.t.priority}`} title={`Priority: ${p.t.priority}`}>
        {p.t.priority === "none" ? "·" : p.t.priority[0].toUpperCase()}
      </span>
      <span class="team-desc" innerHTML={inlineHtml(label(p.t))} />
      {p.extra}
      <span class="team-src" title={p.t.source ? p.t.item?.reference ?? p.t.path : `${p.t.path}:${p.t.line + 1}`}>
        {p.t.source ? (p.t.item?.reference ?? p.t.path) : p.t.path.replace(/\.md$/i, "").split("/").pop()}
      </span>
    </div>
  );

  const narrowRow = () => rows()[sel().row] ?? rows()[0];

  return (
    <div class="team-view" ref={root} tabIndex={0} onKeyDown={(e) => void onKey(e)}>
      <div class="team-head">
        <div class="team-layouts" role="tablist">
          <For each={[["load", "Load"], ["queue", "Queue"], ["triage", "Triage"]] as const}>
            {([id, name], i) => (
              <button type="button" role="tab" class="btn small" classList={{ primary: layout() === id }} aria-selected={layout() === id} title={`${name} (${i() + 1})`} onClick={() => setLayout(id)}>
                {name}
                <Show when={id === "triage" && triaged().length}> {triaged().length}</Show>
              </button>
            )}
          </For>
        </div>
        <select aria-label="Team" value={team()} onChange={(e) => setTeam(e.currentTarget.value)}>
          <option value="">Everyone</option>
          <For each={load()?.teams ?? []}>{(t) => <option value={t}>{t}</option>}</For>
        </select>
        <Show when={gh()?.sources.some((s) => s.kind === "project")}>
          <select aria-label="Source" value={source()} onChange={(e) => setSource(e.currentTarget.value)}>
            <option value="">Every note and source</option>
            <For each={gh()!.sources.filter((s) => s.kind === "project")}>{(s) => <option value={s.name}>{s.title}</option>}</For>
          </select>
        </Show>
        <Show when={layout() === "queue"}>
          <select aria-label="Whose queue" value={who()} onChange={(e) => setPerson(e.currentTarget.value)}>
            <For each={load()?.rows ?? []}>{(r) => <option value={r.name}>{r.name}</option>}</For>
          </select>
        </Show>
        <span class="spacer" />
        <Show when={layout() === "load"}>
          <button type="button" class="btn small" title="Earlier ([)" onClick={() => step(-1)}>
            ‹
          </button>
          <button type="button" class="btn small" title="This week" onClick={() => setFrom(todayIso())}>
            Today
          </button>
          <button type="button" class="btn small" title="Later (])" onClick={() => step(1)}>
            ›
          </button>
        </Show>
      </div>
      <Show when={load.error}>
        <div class="team-empty">The Team tab could not load: {String((load.error as Error)?.message ?? load.error)}</div>
      </Show>
      <Show when={layout() === "load" && load()}>
        {(l) => (
          <Show
            when={l().rows.length}
            fallback={
              <div class="team-empty">
                Nobody to plan for yet: add people under Settings → People (with a team, to see one team at a time), and write [assignee:: Name] and [estimate:: 4h] on tasks.
              </div>
            }
          >
            <Show
              when={!narrow()}
              fallback={
                <div class="team-narrow">
                  <select aria-label="Person" value={String(sel().row)} onChange={(e) => setSel({ row: Number(e.currentTarget.value), col: 0 })}>
                    <For each={rows()}>{(r, i) => <option value={String(i())}>{r.name || "Nobody"}</option>}</For>
                  </select>
                  <Show when={narrowRow()}>
                    {(r) => (
                      <table class="team-grid">
                        <tbody>
                          <For each={l().columns}>
                            {(c, ci) => (
                              <tr>
                                <th>{c.title}</th>
                                <Cell row={r()} ci={ci()} ri={sel().row} />
                              </tr>
                            )}
                          </For>
                        </tbody>
                      </table>
                    )}
                  </Show>
                </div>
              }
            >
              <table class="team-grid">
                <thead>
                  <tr>
                    <th />
                    <For each={l().columns}>{(c) => <th title={`${c.start} to ${c.end}`}>{c.title}</th>}</For>
                    <th title="Tasks without a due date or iteration">No end</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={byTeam(rows())}>
                    {(g) => (
                      <>
                        <Show when={g.team && byTeam(rows()).length > 1}>
                          <tr class="team-group">
                            <th colSpan={l().columns.length + 2}>{g.team}</th>
                          </tr>
                        </Show>
                        <For each={g.rows}>
                          {(r) => {
                            const ri = () => rows().indexOf(r);
                            return (
                              <tr classList={{ me: r.me }}>
                                <th class="team-person" onClick={() => r.name && openQueue(r.name)} title={r.name ? "Their queue (Enter)" : "Tasks from sources that nobody has"}>
                                  <Who name={r.name} />
                                </th>
                                <For each={l().columns}>{(_, ci) => <Cell row={r} ci={ci()} ri={ri()} />}</For>
                                <td class="team-backlog">{r.backlog ? `${hoursText(r.backlog)}h` : ""}</td>
                              </tr>
                            );
                          }}
                        </For>
                      </>
                    )}
                  </For>
                </tbody>
              </table>
            </Show>
            <div class="team-keys">hjkl move · Enter their queue · [ ] earlier, later · 1 2 3 Load, Queue, Triage</div>
          </Show>
        )}
      </Show>
      <Show when={layout() === "queue"}>
        <Show when={forecast()} fallback={<div class="team-empty">{who() ? "Loading…" : "Nobody to show."}</div>}>
          {(f) => (
            <div class="team-list">
              <div class="team-sub">
                {f().person}: {hoursText(f().week_hours)} hours a week · {f().tasks.length} open task{f().tasks.length === 1 ? "" : "s"}, in the order the forecast works them
              </div>
              <For each={f().tasks}>
                {(x, i) => (
                  <TaskRow
                    t={x.task}
                    i={i()}
                    extra={
                      <>
                        <span class="team-est" classList={{ guess: !x.estimated }} title={x.estimated ? "Estimate" : "No estimate: counted at the default"}>
                          {hoursText(x.hours)}h
                        </span>
                        <span class="team-due">{forecastLine(x).due ? `due ${shortDate(forecastLine(x).due)}` : ""}</span>
                        <span class="team-finish" classList={{ risk: x.at_risk }} title={x.at_risk ? "Forecast after its due date" : "Forecast finish"}>
                          {x.finish ? `done ${shortDate(x.finish)}` : "not in sight"}
                          {x.at_risk ? " ⚠" : ""}
                        </span>
                      </>
                    }
                  />
                )}
              </For>
              <div class="team-keys">j k move · + - priority · a assign · e estimate · h l due date · i iteration · Enter edit · o open · g GitHub</div>
            </div>
          )}
        </Show>
      </Show>
      <Show when={layout() === "triage"}>
        <div class="team-list">
          <Show when={triaged().length} fallback={<div class="team-empty">Nothing to triage: every task in scope has an assignee, a priority, an estimate and a due date.</div>}>
            <For each={triaged()}>
              {(x, i) => (
                <TaskRow
                  t={x.task}
                  i={i()}
                  extra={
                    <span class="team-missing">
                      <For each={x.missing}>{(m: Missing) => <span class={`team-lacks m-${m}`}>{m === "assignee" ? "a: who?" : m === "priority" ? "+: priority?" : m === "estimate" ? "e: estimate?" : "d: due?"}</span>}</For>
                    </span>
                  }
                />
              )}
            </For>
          </Show>
          <div class="team-keys">j k move · a assign · + priority · e estimate · d due date · Enter edit · o open · g GitHub</div>
        </div>
      </Show>
    </div>
  );
}

/** Draw the Team tab into a view's element. */
export function mountTeam(el: HTMLElement, ctx: ViewContext, plugin: { settings(): Record<string, any> }): () => void {
  return render(() => <TeamView ctx={ctx} plugin={plugin} />, el);
}
