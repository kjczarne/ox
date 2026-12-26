// The Kanban board view. The note stays the source of truth: every change rewrites it in the
// Kanban plugin's format (model.ts) and saves at once, so the board, the note's text, the task
// index and the timeline always agree.

import { createMemo, createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import { api, RpcError } from "../../api";
import { onIndexChange } from "../../bus";
import { acquireDoc, releaseDoc, type Doc } from "../../docs";
import { createAndOpen, currentPath, openPath, openViewWith, refreshFiles, runCommand } from "../../actions";
import { confirmModal, promptModal } from "../../components/modals";
import type { FileViewContext, PluginContext } from "../../plugins";
import { pluginEnabled, pluginSettings } from "../../plugins";
import { parseDateInput } from "../../render/dateinput";
import { inlineHtml } from "../../render/inline";
import { wireLinks } from "../../render/tasks";
import { config, notify } from "../../state";
import { colorOf, initials } from "../../people";
import { afterPick, pickPerson } from "../team/people";
import { diffDays, labelText, shortDate, todayIso } from "../timeline/dates";
import { lineIds } from "../timeline/deps-model";
import {
  addCard,
  addLane,
  archiveCard,
  cardInfo,
  cardLabel,
  cardStatus,
  cardTitle,
  dueLevel,
  isCollapsed,
  moveCard,
  moveLane,
  newCard,
  parseBoard,
  removeCard,
  removeLane,
  serializeBoard,
  setCardText,
  setCollapsed,
  textLabel,
  updateCard,
  updateLane,
  type At,
  type Board,
  type Card,
} from "./model";

const DONE = new Set(["x", "X", "-"]);

function dueText(due: string, today: string): string {
  const n = diffDays(today, due);
  if (n === 0) return "today";
  if (n === 1) return "tomorrow";
  if (n === -1) return "yesterday";
  if (n < 0) return `${-n}d late`;
  if (n < 7) return `in ${n}d`;
  return shortDate(due);
}

/** The lines Ox's task rules give a card ticked or unticked (done date, next recurrence). */
async function toggled(card: Card): Promise<Card[]> {
  const r = await api.tasksToggleText(card.lines[0]);
  const rest = card.lines.slice(1);
  // A recurring task gives two lines: the next one (open) and this one (done, keeping its sub-lines).
  return r.lines.map((l) => ({ lines: DONE.has(/\[(.)\]/.exec(l)?.[1] ?? "") ? [l, ...rest] : [l] }));
}

/** A card with its assignees set (on its first line, as the task editor writes them). */
async function assigned(card: Card, names: string[]): Promise<Card> {
  const r = await api.tasksPreviewFields(card.lines[0], { assignees: names });
  return { ...card, lines: [r.lines[0], ...card.lines.slice(1)] };
}

/** Whether a list is the Team plugin's Delegated list, where a card that arrives asks who it is for. */
function isDelegated(title: string | undefined): boolean {
  if (!title || !pluginEnabled("team")) return false;
  const name = String(pluginSettings("team").delegated ?? "").trim();
  return !!name && title.trim().toLowerCase() === name.toLowerCase();
}

type Drag = { kind: "card"; from: At } | { kind: "lane"; from: number };

interface Menu {
  x: number;
  y: number;
  items: ({ label: string; run: () => void; danger?: boolean } | "-")[];
}

export function BoardView(props: { ctx: FileViewContext; plugin: PluginContext }) {
  const path = props.ctx.path;
  const owner = {};
  const [doc, setDoc] = createSignal<Doc | null>(null);
  const [filter, setFilter] = createSignal("");
  const [editing, setEditing] = createSignal<string | null>(null);
  const [adding, setAdding] = createSignal<number | null>(null);
  const [drag, setDrag] = createSignal<Drag | null>(null);
  const [dropAt, setDropAt] = createSignal<{ lane: number; index: number } | null>(null);
  const [laneDrop, setLaneDrop] = createSignal<number | null>(null);
  const [menu, setMenu] = createSignal<Menu | null>(null);
  const [flash, setFlash] = createSignal<number | null>(null);
  const [today, setToday] = createSignal(todayIso());
  let root!: HTMLDivElement;

  onMount(async () => {
    try {
      setDoc(await acquireDoc(path, owner));
    } catch (e) {
      notify(`Could not open the board: ${(e as Error).message}`, "error");
    }
  });
  onCleanup(() => {
    const d = doc();
    if (d) releaseDoc(d, owner);
  });
  const tick = window.setInterval(() => setToday(todayIso()), 60_000);
  onCleanup(() => clearInterval(tick));

  const board = createMemo<Board | null>(() => {
    const d = doc();
    if (!d) return null;
    d.version();
    return parseBoard(d.text());
  });
  const commit = (b: Board) => doc()?.setText(serializeBoard(b));
  const tl = () => (pluginEnabled("timeline") ? pluginSettings("timeline") : { soon_days: 3, week_days: 7 });
  const settings = () => props.plugin.settings();

  // A line to show: the timeline (Ctrl+click on a bar) opens the board at a card.
  props.ctx.onTarget((line) => {
    const tryShow = (left: number) => {
      const el = root?.querySelector<HTMLElement>(`[data-line="${line}"]`);
      if (!el) {
        if (left > 0) setTimeout(() => tryShow(left - 1), 100);
        return;
      }
      el.scrollIntoView({ block: "center", inline: "center", behavior: "smooth" });
      setFlash(line);
      setTimeout(() => setFlash(null), 1800);
    };
    tryShow(20);
  });

  // Notes linked from cards: their properties, for the board's "metadata keys".
  const [meta, setMeta] = createSignal<Map<string, Record<string, unknown>>>(new Map());
  const loadMeta = async () => {
    const b = board();
    const keys: { metadataKey: string }[] = b?.settings?.["metadata-keys"] ?? [];
    if (!b || !keys.length) return;
    const links = new Set<string>();
    for (const l of b.lanes) for (const c of l.cards) {
      const t = cardInfo(c).link;
      if (t) links.add(t);
    }
    const out = new Map<string, Record<string, unknown>>();
    await Promise.all(
      [...links].map(async (t) => {
        const r = await api.resolve(t, path).catch(() => ({ path: null }));
        if (!r.path) return;
        const m = await api.meta(r.path).catch(() => null);
        if (m?.frontmatter) out.set(t, m.frontmatter);
      }),
    );
    setMeta(out);
  };
  onMount(() => setTimeout(() => void loadMeta(), 50));
  onCleanup(onIndexChange(() => void loadMeta()));

  // What cards wait for and hold up (P20): the open tasks by ID, and how many wait for each ID.
  const [deps, setDeps] = createSignal<{ open: Map<string, string[]>; waiting: Map<string, number> }>({ open: new Map(), waiting: new Map() });
  const loadDeps = async () => {
    const b = board();
    if (!b || !b.lanes.some((l) => l.cards.some((c) => /🆔|⛔|\[(?:id|dependsOn)::/i.test(c.lines[0] ?? "")))) return;
    const g = await api.tasksGraph({ source: "not done" }).catch(() => null);
    if (!g) return;
    const open = new Map<string, string[]>();
    const waiting = new Map<string, number>();
    for (const n of g.nodes) {
      if (n.outside) continue;
      if (n.id) open.set(n.id, [...(open.get(n.id) ?? []), labelText(n.description) || n.description]);
      for (const d of n.depends_on) waiting.set(d, (waiting.get(d) ?? 0) + 1);
    }
    setDeps({ open, waiting });
  };
  onMount(() => setTimeout(() => void loadDeps(), 60));
  onCleanup(onIndexChange(() => void loadDeps()));

  const matches = (c: Card) => {
    const q = filter().trim().toLowerCase();
    return !q || c.lines.join("\n").toLowerCase().includes(q);
  };

  // ---------------------------------------------------------------------------------------
  // Changes

  const setCards = (at: At, cards: Card[]) => {
    const b = board();
    if (b) commit(updateCard(b, at, cards));
  };

  const toggle = async (at: At, card: Card) => {
    try {
      setCards(at, await toggled(card));
    } catch (e) {
      notify(`Not changed: ${(e as Error).message}`, "warn");
    }
  };

  /** Move a card; into a lane that completes cards it is ticked, out of one it is unticked. */
  const move = async (from: At, to: At) => {
    const b = board();
    if (!b) return;
    let next = moveCard(b, from, to);
    const fromDone = from.lane >= 0 && b.lanes[from.lane]?.complete;
    const toDone = to.lane >= 0 && b.lanes[to.lane]?.complete;
    if (fromDone !== toDone && from.lane !== to.lane) {
      const card = (from.lane < 0 ? b.archive! : b.lanes[from.lane].cards)[from.index];
      const status = cardStatus(card);
      const done = status != null && DONE.has(status);
      if (status != null && done !== toDone) {
        const at = from.lane === to.lane && from.index < to.index ? to.index - 1 : to.index;
        const dest = next.lanes[to.lane].cards;
        const idx = Math.min(at, dest.length - 1);
        try {
          next = updateCard(next, { lane: to.lane, index: idx }, await toggled(dest[idx]));
        } catch {
          /* move without ticking */
        }
      }
    }
    // Into the Delegated list: who is it for?
    if (from.lane !== to.lane && to.lane >= 0 && isDelegated(b.lanes[to.lane]?.title)) {
      const card = (from.lane < 0 ? b.archive! : b.lanes[from.lane].cards)[from.index];
      if (cardStatus(card) != null) {
        const current = cardInfo(card).assignees;
        const p = await pickPerson(`Delegated: who is “${cardLabel(card)}” for?`, { current });
        const dest = next.lanes[to.lane].cards;
        const idx = Math.min(to.index, dest.length - 1);
        if (p && idx >= 0) {
          try {
            next = updateCard(next, { lane: to.lane, index: idx }, await assigned(dest[idx], afterPick(current, p)));
          } catch (e) {
            notify(`Not assigned: ${(e as Error).message}`, "warn");
          }
        }
      }
    }
    commit(next);
  };

  const setDue = async (at: At, card: Card) => {
    const info = cardInfo(card);
    const v = await promptModal({ title: "Due date", value: info.due ?? "", placeholder: "2026-12-01, tomorrow, fri, +3d, or empty to clear" });
    if (v == null) return;
    const date = v.trim() ? parseDateInput(v, info.due) : null;
    if (v.trim() && !date) return notify(`"${v}" is not a date`, "warn");
    try {
      const r = await api.tasksPreviewFields(card.lines[0], { due: date });
      setCards(at, [{ lines: [...r.lines.slice(0, 1), ...card.lines.slice(1)] }, ...r.lines.slice(1).map((l) => ({ lines: [l] }))]);
    } catch (e) {
      if (e instanceof RpcError) notify(e.message, "warn");
    }
  };

  const noteFromCard = async (at: At, card: Card) => {
    const b = board()!;
    const s = b.settings ?? {};
    const name = cardLabel(card).replace(/[\\/:*?"<>|#^[\]]/g, "-").trim() || "Untitled";
    const folder = (s["new-note-folder"] as string | undefined)?.replace(/^\/+|\/+$/g, "") ?? (path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "");
    const target = `${folder ? `${folder}/` : ""}${name}.md`;
    let content = "";
    const tpl = s["new-note-template"] as string | undefined;
    if (tpl) {
      try {
        content = (await api.renderTemplate(tpl, name, target, false)).text ?? "";
      } catch (e) {
        notify(`Template ${tpl} not used (${(e as Error).message}); the note starts empty`, "warn");
      }
    }
    try {
      await api.create(target, content);
      await refreshFiles();
    } catch (e) {
      if (!(e instanceof RpcError && e.code === "exists")) return notify(`Could not create ${target}: ${(e as Error).message}`, "error");
    }
    const title = cardTitle(card);
    const label = cardLabel(card);
    const linked = title.startsWith(label) ? `[[${name}]]${title.slice(label.length)}` : `[[${name}]] ${title}`;
    setCards(at, [setCardText(card, linked)]);
    await openPath(target, { mode: "tab" });
  };

  const openMenu = (e: MouseEvent, items: Menu["items"]) => {
    e.preventDefault();
    e.stopPropagation();
    const r = root.getBoundingClientRect();
    setMenu({ x: Math.min(e.clientX - r.left, r.width - 230), y: e.clientY - r.top, items });
  };

  const cardMenu = (e: MouseEvent, at: At, card: Card) => {
    const b = board()!;
    const info = cardInfo(card);
    openMenu(e, [
      ...(info.link
        ? [
            { label: `Open ${info.link}`, run: () => void runCommand("file:open-by-name", info.link!) },
            { label: "Open in new tab", run: () => void openLinked(info.link!, "tab") },
            { label: "Open to the right", run: () => void openLinked(info.link!, "split-right") },
          ]
        : [{ label: "New note from this card", run: () => void noteFromCard(at, card) }]),
      { label: info.due ? "Change due date…" : "Set due date…", run: () => void setDue(at, card) },
      ...(info.due ? [{ label: "Clear due date", run: () => void api.tasksPreviewFields(card.lines[0], { due: null }).then((r) => setCards(at, [{ lines: [r.lines[0], ...card.lines.slice(1)] }])) }] : []),
      { label: "Edit", run: () => setEditing(`${at.lane}:${at.index}`) },
      ...(cardStatus(card) != null && pluginEnabled("team")
        ? [
            {
              label: info.assignees.length ? `Assigned to ${info.assignees.join(", ")}: change…` : "Assign to…",
              run: async () => {
                const p = await pickPerson("Who is this card for?", { current: info.assignees });
                if (p) setCards(at, [await assigned(card, afterPick(info.assignees, p))]);
              },
            },
          ]
        : []),
      "-",
      ...b.lanes.map((l, i) => ({ label: `Move to ${l.title}`, run: () => void move(at, { lane: i, index: l.cards.length }) })).filter((_, i) => i !== at.lane),
      "-",
      ...(at.lane >= 0 ? [{ label: "Archive", run: () => commit(archiveCard(b, at)) }] : []),
      ...(card.line != null ? [{ label: "Show in the note's text", run: () => showSource(card.line!) }] : []),
      { label: "Delete card", danger: true, run: () => commit(removeCard(b, at)) },
    ]);
  };

  /** The note a card links to, in a new tab or to the right. */
  const openLinked = async (link: string, mode: "tab" | "split-right") => {
    const r = await api.resolve(link, path).catch(() => ({ path: null }));
    if (r.path) await openPath(r.path, { mode });
    else notify(`${link} does not exist yet`, "warn");
  };

  const laneMenu = (e: MouseEvent, i: number) => {
    const b = board()!;
    const lane = b.lanes[i];
    openMenu(e, [
      { label: "Rename…", run: () => void renameLane(i) },
      { label: lane.complete ? "Stop marking cards here complete" : "Mark cards here complete", run: () => commit(updateLane(b, i, { complete: !lane.complete })) },
      { label: isCollapsed(b, i) ? "Expand" : "Collapse", run: () => commit(setCollapsed(b, i, !isCollapsed(b, i))) },
      { label: "Add a card at the top", run: () => void addTop(i) },
      ...(i > 0 ? [{ label: "Move left", run: () => commit(moveLane(b, i, i - 1)) }] : []),
      ...(i < b.lanes.length - 1 ? [{ label: "Move right", run: () => commit(moveLane(b, i, i + 2)) }] : []),
      "-",
      {
        label: "Delete list",
        danger: true,
        run: async () => {
          if (lane.cards.length && !(await confirmModal(`Delete "${lane.title}" and its ${lane.cards.length} card${lane.cards.length === 1 ? "" : "s"}?`))) return;
          commit(removeLane(board()!, i));
        },
      },
    ]);
  };

  const renameLane = async (i: number) => {
    const b = board()!;
    const t = await promptModal({ title: "List name", value: b.lanes[i].title });
    if (t?.trim()) commit(updateLane(board()!, i, { title: t.trim() }));
  };

  const addTop = async (i: number) => {
    const t = await promptModal({ title: `New card in ${board()!.lanes[i].title}`, value: "" });
    if (t?.trim()) commit(addCard(board()!, i, newCard(t.trim()), true));
  };

  const showSource = (line: number) => {
    void runCommand("view:toggle-source");
    setTimeout(() => void openPath(path, { target: { line } }), 50);
  };

  // ---------------------------------------------------------------------------------------
  // Dragging cards and lists

  const cardOver = (e: DragEvent, lane: number, el: HTMLElement) => {
    const d = drag();
    if (!d || d.kind !== "card") return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const cards = [...el.querySelectorAll<HTMLElement>(":scope > .kb-card")];
    const i = cards.findIndex((c) => {
      const r = c.getBoundingClientRect();
      return e.clientY < r.top + r.height / 2;
    });
    const index = i < 0 ? cards.length : +cards[i].dataset.index!;
    const cur = dropAt();
    if (!cur || cur.lane !== lane || cur.index !== index) setDropAt({ lane, index });
  };
  const cardDrop = (e: DragEvent) => {
    const d = drag();
    const at = dropAt();
    endDrag();
    if (!d || d.kind !== "card" || !at) return;
    e.preventDefault();
    void move(d.from, at);
  };
  const laneOver = (e: DragEvent, i: number, el: HTMLElement) => {
    const d = drag();
    if (!d || d.kind !== "lane") return;
    e.preventDefault();
    const r = el.getBoundingClientRect();
    const at = e.clientX < r.left + r.width / 2 ? i : i + 1;
    if (laneDrop() !== at) setLaneDrop(at);
  };
  const laneDropped = (e: DragEvent) => {
    const d = drag();
    const at = laneDrop();
    endDrag();
    if (!d || d.kind !== "lane" || at == null) return;
    e.preventDefault();
    commit(moveLane(board()!, d.from, at));
  };
  const endDrag = () => {
    setDrag(null);
    setDropAt(null);
    setLaneDrop(null);
  };

  // ---------------------------------------------------------------------------------------
  // Drawing

  const CardView = (p: { card: Card; at: At; done: boolean }): JSX.Element => {
    const key = () => `${p.at.lane}:${p.at.index}`;
    const info = () => cardInfo(p.card);
    const status = () => cardStatus(p.card);
    const checked = () => status() != null && DONE.has(status()!);
    const ids = () => lineIds(p.card.lines[0] ?? "");
    const waitsFor = () => (checked() ? [] : ids().deps.flatMap((d) => deps().open.get(d) ?? []));
    const blocks = () => (ids().id && !checked() ? (deps().waiting.get(ids().id!) ?? 0) : 0);
    const linkMeta = () => {
      const keys: { metadataKey: string; label?: string; shouldHideLabel?: boolean }[] = board()?.settings?.["metadata-keys"] ?? [];
      const fm = info().link ? meta().get(info().link!) : undefined;
      return fm ? keys.filter((k) => fm[k.metadataKey] != null && fm[k.metadataKey] !== "").map((k) => [k.shouldHideLabel ? "" : k.label || k.metadataKey, String(fm[k.metadataKey])]) : [];
    };
    const subs = () =>
      p.card.lines
        .slice(1)
        .filter((l) => l.trim())
        .map((l) => {
          const m = /^\s*[-*+] \[(.)\] ?(.*)$/.exec(l) ?? /^\s*[-*+] ?(.*)$/.exec(l);
          return m && m.length === 3 ? { done: DONE.has(m[1]), text: textLabel(m[2]) } : { done: null as boolean | null, text: textLabel((m?.[1] ?? l).trim()) };
        });
    let editor!: HTMLTextAreaElement;
    let cancelled = false;
    const save = () => {
      if (cancelled || editing() !== key()) return;
      const t = editor.value.trim();
      setEditing(null);
      if (!t) return;
      if (t !== cardTitle(p.card)) setCards(p.at, [setCardText(p.card, t)]);
    };
    return (
      <div
        class="kb-card"
        classList={{
          done: checked(),
          flash: p.card.line != null && flash() === p.card.line,
          dragging: drag()?.kind === "card" && (drag() as any).from.lane === p.at.lane && (drag() as any).from.index === p.at.index,
          "drop-before": dropAt()?.lane === p.at.lane && dropAt()?.index === p.at.index,
        }}
        data-index={p.at.index}
        data-line={p.card.line}
        draggable={editing() !== key()}
        onDragStart={(e) => {
          e.dataTransfer?.setData("text/plain", cardLabel(p.card));
          if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
          setDrag({ kind: "card", from: p.at });
        }}
        onDragEnd={endDrag}
        onDblClick={() => setEditing(key())}
        onContextMenu={(e) => cardMenu(e, p.at, p.card)}
        onMouseDown={(e) => e.button === 1 && e.preventDefault()}
        onAuxClick={(e) => {
          // The middle button on a card: the note it links to, in a new tab.
          if (e.button !== 1 || (e.target as HTMLElement).closest("a")) return;
          const link = info().link;
          if (link) {
            e.preventDefault();
            void openLinked(link, "tab");
          }
        }}
      >
        <Show
          when={editing() === key()}
          fallback={
            <>
              <div class="kb-card-main">
                <Show when={status() != null}>
                  <input type="checkbox" class="kb-check" checked={checked()} aria-label={checked() ? "Mark as not done" : "Mark as done"} onClick={(e) => (e.preventDefault(), void toggle(p.at, p.card))} />
                </Show>
                <span class="kb-text" innerHTML={inlineHtml(cardLabel(p.card) || cardTitle(p.card))} />
                <button type="button" class="kb-more" title="Card menu" aria-label="Card menu" onClick={(e) => cardMenu(e, p.at, p.card)}>
                  ⋯
                </button>
              </div>
              <Show when={info().due || info().scheduled || info().start || info().priority || info().fields.length || info().tags.length || linkMeta().length || info().assignees.length || info().estimate || waitsFor().length || blocks()}>
                <div class="kb-meta">
                  <Show when={waitsFor().length}>
                    <span class="kb-chip kb-blocked" title={`Waiting for: ${waitsFor().join(", ")}`}>
                      ⛔ waiting
                    </span>
                  </Show>
                  <Show when={blocks()}>
                    <span class="kb-chip kb-blocks" title={`${blocks()} open task${blocks() === 1 ? "" : "s"} wait${blocks() === 1 ? "s" : ""} for this one`}>
                      blocks {blocks()}
                    </span>
                  </Show>
                  <For each={info().assignees}>
                    {(a) => (
                      <span class="kb-chip kb-who" title={a} style={{ "--person": colorOf(a.replace(/^\[\[|\]\]$/g, ""), config()?.people) }}>
                        {initials(a.replace(/^\[\[|\]\]$/g, ""))}
                      </span>
                    )}
                  </For>
                  <Show when={info().estimate}>
                    <span class="kb-chip" title="Estimate">
                      ⏱ {info().estimate}
                    </span>
                  </Show>
                  <Show when={info().due}>
                    {(d) => (
                      <span class={`kb-chip kb-due lv-${checked() ? "done" : dueLevel(d(), today(), tl().soon_days, tl().week_days)}`} title={`Due ${d()}`}>
                        📅 {checked() ? shortDate(d()) : dueText(d(), today())}
                      </span>
                    )}
                  </Show>
                  <Show when={info().scheduled}>
                    {(d) => (
                      <span class="kb-chip" title={`Scheduled ${d()}`}>
                        ⏳ {shortDate(d())}
                      </span>
                    )}
                  </Show>
                  <Show when={info().start}>
                    {(d) => (
                      <span class="kb-chip" title={`Starts ${d()}`}>
                        🛫 {shortDate(d())}
                      </span>
                    )}
                  </Show>
                  <Show when={info().priority && info().priority !== "normal" && info().priority !== "none"}>
                    <span class={`kb-chip kb-prio p-${info().priority}`}>{info().priority}</span>
                  </Show>
                  <For each={info().fields.filter(([k]) => !/^(id|dependsOn|completion|cancelled|created|repeat|onCompletion)$/i.test(k))}>
                    {([k, v]) => (
                      <span class="kb-chip" title={k}>
                        {k}: {v}
                      </span>
                    )}
                  </For>
                  <For each={linkMeta()}>
                    {([k, v]) => (
                      <span class="kb-chip kb-linkmeta">
                        {k ? `${k}: ` : ""}
                        {v}
                      </span>
                    )}
                  </For>
                  <For each={info().tags}>{(t) => <span class="kb-tag">#{t}</span>}</For>
                </div>
              </Show>
              <Show when={subs().length}>
                <ul class="kb-subs">
                  <For each={subs()}>
                    {(s) => (
                      <li classList={{ done: s.done === true }}>
                        <Show when={s.done != null}>
                          <span class="kb-subbox">{s.done ? "☑" : "☐"}</span>
                        </Show>
                        <span innerHTML={inlineHtml(s.text)} />
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
            </>
          }
        >
          <textarea
            ref={(el) => {
              editor = el;
              queueMicrotask(() => {
                el.focus();
                el.setSelectionRange(el.value.length, el.value.length);
              });
            }}
            class="kb-edit"
            value={cardTitle(p.card)}
            rows={3}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                save();
              } else if (e.key === "Escape") {
                cancelled = true;
                setEditing(null);
              }
            }}
            onBlur={save}
          />
        </Show>
      </div>
    );
  };

  const total = () => board()?.lanes.reduce((n, l) => n + l.cards.length, 0) ?? 0;
  const showOnTimeline = () =>
    openViewWith("timeline", { filter: `path includes ${path.replace(/\.md$/i, "")}`, lanes: "column", done: false });

  return (
    <div
      class="kb-board"
      ref={(el) => {
        root = el;
        wireLinks(el, () => path, { menu: false }); // cards have a menu
      }}
      onClick={() => setMenu(null)}
      onKeyDown={(e) => e.key === "Escape" && setMenu(null)}
    >
      <div class="kb-head">
        <span class="kb-title">{path.slice(path.lastIndexOf("/") + 1).replace(/\.md$/i, "")}</span>
        <span class="kb-count">
          {total()} card{total() === 1 ? "" : "s"}
        </span>
        <span class="spacer" />
        <input class="kb-filter" type="search" placeholder="Filter cards" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} aria-label="Filter cards" spellcheck={false} />
        <button type="button" class="btn small" onClick={() => void addLaneAsk()}>
          + List
        </button>
        <Show when={pluginEnabled("timeline")}>
          <button type="button" class="btn small" title="The board's cards with dates on a timeline, one lane per list (kanban:timeline)" onClick={showOnTimeline}>
            Timeline
          </button>
        </Show>
        <button type="button" class="btn small" title="The note as Markdown (view:toggle-source)" onClick={() => void runCommand("view:toggle-source")}>
          Markdown
        </button>
      </div>
      <Show when={board()} fallback={<div class="kb-loading">Loading…</div>}>
        {(b) => (
          <div class="kb-lanes" style={{ "--kb-lane-w": `${settings().lane_width ?? 272}px` }} onDragOver={(e) => drag()?.kind === "lane" && e.preventDefault()} onDrop={laneDropped}>
            <For each={b().lanes}>
              {(lane, li) => (
                <Show
                  when={!isCollapsed(b(), li())}
                  fallback={
                    <div class="kb-lane collapsed" onClick={() => commit(setCollapsed(b(), li(), false))} title={`${lane.title}: expand`}>
                      <span class="kb-lane-vtitle">{lane.title}</span>
                      <span class="kb-count">{lane.cards.length}</span>
                    </div>
                  }
                >
                  <div
                    class="kb-lane"
                    classList={{ "drop-left": laneDrop() === li(), "drop-right": laneDrop() === li() + 1 && li() === b().lanes.length - 1, complete: lane.complete }}
                    onDragOver={(e) => laneOver(e, li(), e.currentTarget)}
                  >
                    <div
                      class="kb-lane-head"
                      draggable={true}
                      onDragStart={(e) => {
                        e.dataTransfer?.setData("text/plain", lane.title);
                        setDrag({ kind: "lane", from: li() });
                      }}
                      onDragEnd={endDrag}
                      onDblClick={() => void renameLane(li())}
                      onContextMenu={(e) => laneMenu(e, li())}
                    >
                      <span class="kb-lane-title">{lane.title}</span>
                      <span class="kb-count">{lane.cards.filter(matches).length}</span>
                      <Show when={lane.complete}>
                        <span class="kb-complete" title="Cards moved here are marked complete">
                          ✓
                        </span>
                      </Show>
                      <span class="spacer" />
                      <button type="button" class="kb-more" title="List menu" aria-label="List menu" onClick={(e) => laneMenu(e, li())}>
                        ⋯
                      </button>
                    </div>
                    <div class="kb-cards" onDragOver={(e) => cardOver(e, li(), e.currentTarget)} onDrop={cardDrop}>
                      <For each={lane.cards}>{(card, ci) => <Show when={matches(card)}>{<CardView card={card} at={{ lane: li(), index: ci() }} done={lane.complete} />}</Show>}</For>
                      <div class="kb-drop-end" classList={{ "drop-before": dropAt()?.lane === li() && dropAt()?.index === lane.cards.length }} />
                    </div>
                    <Show
                      when={adding() === li()}
                      fallback={
                        <button type="button" class="kb-add" onClick={() => setAdding(li())}>
                          + Add a card
                        </button>
                      }
                    >
                      <textarea
                        class="kb-edit kb-new"
                        placeholder="Card text (Enter adds, Esc cancels)"
                        rows={2}
                        ref={(el) => queueMicrotask(() => el.focus())}
                        onKeyDown={(e) => {
                          e.stopPropagation();
                          const t = e.currentTarget.value.trim();
                          if (e.key === "Enter" && !e.shiftKey) {
                            e.preventDefault();
                            if (t) commit(addCard(board()!, li(), newCard(t)));
                            e.currentTarget.value = "";
                          } else if (e.key === "Escape") {
                            // Leaving with Esc adds nothing (the blur that follows would).
                            e.currentTarget.value = "";
                            setAdding(null);
                          }
                        }}
                        onBlur={(e) => {
                          const t = e.currentTarget.value.trim();
                          if (t) commit(addCard(board()!, li(), newCard(t)));
                          setAdding(null);
                        }}
                      />
                    </Show>
                  </div>
                </Show>
              )}
            </For>
            <Show when={settings().show_archive && b().archive?.length}>
              <div class="kb-lane kb-archive">
                <div class="kb-lane-head">
                  <span class="kb-lane-title">Archive</span>
                  <span class="kb-count">{b().archive!.length}</span>
                </div>
                <div class="kb-cards">
                  <For each={b().archive!}>{(card, ci) => <Show when={matches(card)}>{<CardView card={card} at={{ lane: -1, index: ci() }} done />}</Show>}</For>
                </div>
              </div>
            </Show>
          </div>
        )}
      </Show>
      <Show when={menu()}>
        {(m) => (
          <div class="kb-menu" style={{ left: `${m().x}px`, top: `${m().y}px` }} role="menu" onClick={(e) => e.stopPropagation()}>
            <For each={m().items}>
              {(it) =>
                it === "-" ? (
                  <div class="kb-menu-sep" />
                ) : (
                  <button
                    type="button"
                    role="menuitem"
                    classList={{ danger: !!it.danger }}
                    onClick={() => {
                      setMenu(null);
                      it.run();
                    }}
                  >
                    {it.label}
                  </button>
                )
              }
            </For>
          </div>
        )}
      </Show>
    </div>
  );

  async function addLaneAsk() {
    const t = await promptModal({ title: "New list", value: "" });
    if (t?.trim()) commit(addLane(board()!, t.trim()));
  }
}

/** Create a board and open it. */
export async function newBoard(emptyBoard: () => string) {
  const name = await promptModal({ title: "New board", value: "", placeholder: "Name, or a path" });
  if (!name?.trim()) return;
  const folder = currentPath()?.includes("/") ? currentPath()!.slice(0, currentPath()!.lastIndexOf("/")) : "";
  let p = name.trim().replace(/^\/+/, "");
  if (!/\.md$/i.test(p)) p += ".md";
  if (!p.includes("/") && folder) p = `${folder}/${p}`;
  await createAndOpen(p, {}, emptyBoard());
}
