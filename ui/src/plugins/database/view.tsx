// A database view: one view (table or cards) of an Obsidian base, from a `.base` file, a `base`
// block or an embed. The core picks the files, sorts and groups them and works out the columns
// (crates/ox-core/src/bases.rs). Here they are drawn and filtered by text; a click on a column
// sorts by it, the Group menu groups rows and the Freeze menu keeps columns in view as the table
// scrolls sideways, all saved into the base; and note properties are edited in their cells, saved
// into each note's frontmatter.

import { createEffect, createMemo, createSignal, For, Index, on, onCleanup, onMount, Show, type JSX } from "solid-js";
import { api, RpcError } from "../../api";
import { onIndexChange } from "../../bus";
import { acquireDoc, releaseDoc } from "../../docs";
import { host } from "../../render/host";
import { notify } from "../../state";
import type { BaseResult } from "../../types";
import { cellText, editText, frozenColumns, frozenLayout, nextSort, parseEdit, sameProp, withFrozen, type SortKey } from "./cells";

type Row = BaseResult["groups"][number]["rows"][number];

const basename = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");

// Images from the vault, loaded once per view session.
const imageUrls = new Map<string, Promise<string>>();
function imageUrl(src: string): Promise<string> {
  if (/^https?:\/\//.test(src)) return Promise.resolve(src);
  let p = imageUrls.get(src);
  if (!p) {
    p = api.readBase64(src).then((r) => {
      const bytes = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
      return URL.createObjectURL(new Blob([bytes], { type: r.mime }));
    });
    imageUrls.set(src, p);
    if (imageUrls.size > 400) imageUrls.delete(imageUrls.keys().next().value!);
  }
  return p;
}

function Img(props: { src: string; class?: string }) {
  const [url, setUrl] = createSignal<string | null>(null);
  createEffect(on(() => props.src, (s) => void imageUrl(s).then(setUrl).catch(() => setUrl(null))));
  return (
    <Show when={url()} fallback={<span class={`${props.class ?? ""} db-img-missing`} />}>
      <img class={props.class} src={url()!} alt="" loading="lazy" />
    </Show>
  );
}

/** Open a note from a click: Ctrl/Cmd or the middle button for a new tab, Alt to the right. */
function open(path: string, e: MouseEvent) {
  e.preventDefault();
  e.stopPropagation();
  host.open(path, { mode: e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : e.altKey ? "split-right" : "current" });
}

/** Handlers that make an element open `path` on a click or a middle click. */
function opens(path: () => string) {
  return {
    onClick: (e: MouseEvent) => open(path(), e),
    onAuxClick: (e: MouseEvent) => e.button === 1 && open(path(), e),
    // No autoscroll (or pasting, on Linux) from the middle button.
    onMouseDown: (e: MouseEvent) => e.button === 1 && e.preventDefault(),
  };
}

/** Put a `base` block's new YAML into the note it is in. */
async function replaceBlock(note: string, oldSrc: string, newSrc: string) {
  const owner = {};
  const doc = await acquireDoc(note, owner);
  try {
    const text = doc.text();
    const nl = text.includes("\r\n") ? "\r\n" : "\n";
    const lines = text.split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
      const open = /^\s*(`{3,}|~{3,})\s*base\b/.exec(lines[i]);
      if (!open) continue;
      let j = i + 1;
      while (j < lines.length && !new RegExp(`^\\s*${open[1][0]}{${open[1].length},}\\s*$`).test(lines[j])) j++;
      if (lines.slice(i + 1, j).join("\n").trimEnd() === oldSrc.replace(/\r\n/g, "\n").trimEnd()) {
        const body = newSrc.replace(/\n$/, "").split("\n");
        lines.splice(i + 1, j - i - 1, ...body);
        doc.setText(lines.join(nl));
        return;
      }
      i = j;
    }
    notify("The base block changed meanwhile; not saved", "warn");
  } finally {
    releaseDoc(doc, owner);
  }
}

/** The editor for one cell, by the property's type. */
function CellEditor(props: { value: unknown; kind: string; onSave: (text: string) => void; onCancel: () => void }) {
  let input!: HTMLInputElement;
  let done = false;
  onMount(() => {
    input.focus();
    if (input.type === "text") input.select();
  });
  const finish = (save: boolean) => {
    if (done) return;
    done = true;
    if (save) props.onSave(input.value);
    else props.onCancel();
  };
  const type = props.kind === "number" ? "number" : props.kind === "date" ? "date" : props.kind === "datetime" ? "datetime-local" : "text";
  return (
    <input
      ref={input}
      class="db-cell-input"
      type={type}
      value={editText(props.value, props.kind)}
      placeholder={props.kind === "list" ? "a, b, [[Note]]" : ""}
      spellcheck={false}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(true);
        else if (e.key === "Escape") finish(false);
      }}
      onBlur={() => finish(true)}
    />
  );
}

/** One value, drawn by its kind. */
function Cell(props: { v: unknown; col: string; row: string }): JSX.Element {
  const v = props.v;
  if (props.col === "file.name" || props.col === "file.basename")
    return (
      <a class="db-link db-title-link" href="#" title={`${props.row} · middle-click or Ctrl+click for a new tab`} {...opens(() => props.row)}>
        {basename(props.row)}
      </a>
    );
  if (v == null || v === "") return <span class="db-empty" />;
  if (typeof v === "boolean") return <input type="checkbox" checked={v} disabled aria-label={String(v)} />;
  if (typeof v === "number") return <span class="db-num">{Number.isInteger(v) ? v : Math.round(v * 1000) / 1000}</span>;
  if (typeof v === "string") return <>{v}</>;
  if (Array.isArray(v))
    return (
      <span class="db-list">
        <For each={v}>{(x) => <span class="db-chip">{<Cell v={x} col="" row={props.row} />}</span>}</For>
      </span>
    );
  const o = v as Record<string, any>;
  if ("$link" in o)
    return (
      <a class="db-link" href="#" {...opens(() => o.$link)} title={o.$link}>
        {o.display ?? basename(o.$link)}
      </a>
    );
  if ("$missing" in o) return <span class="db-missing" title="No such note">{String(o.$missing).split("|").pop()}</span>;
  if ("$url" in o)
    return (
      <a class="db-link" href={o.$url} target="_blank" rel="noopener">
        {o.$url}
      </a>
    );
  if ("$image" in o) return <Img src={o.$image} class="db-thumb" />;
  return <>{cellText(v)}</>;
}

/** The Freeze menu: a checkbox per column. Escape or a click elsewhere closes it. */
function FreezeMenu(props: { columns: BaseResult["columns"]; frozen: Set<number>; onToggle: (i: number, on: boolean) => void; onClose: () => void }) {
  let el!: HTMLDivElement;
  const away = (e: MouseEvent) => {
    if (!el.parentElement?.contains(e.target as Node)) props.onClose();
  };
  // Escape closes it wherever the focus is (a toggle reloads the view).
  const escape = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    props.onClose();
    (el.parentElement?.querySelector(".db-freeze-btn") as HTMLElement | null)?.focus();
  };
  onMount(() => {
    el.querySelector("input")?.focus();
    document.addEventListener("mousedown", away, true);
    document.addEventListener("keydown", escape, true);
  });
  onCleanup(() => {
    document.removeEventListener("mousedown", away, true);
    document.removeEventListener("keydown", escape, true);
  });
  return (
    <div
      ref={el}
      class="db-freeze-menu"
      role="group"
      aria-label="Frozen columns"
      onKeyDown={(e) => e.stopPropagation()}
    >
      <div class="db-freeze-note">Stay in view as the table scrolls sideways, first in the table:</div>
      {/* By place, so the checkboxes (and the focus) stay when a toggle reloads the columns. */}
      <Index each={props.columns}>
        {(c, i) => (
          <label class="db-freeze-row">
            <input type="checkbox" checked={props.frozen.has(i)} onChange={(e) => props.onToggle(i, e.currentTarget.checked)} />
            {c().name}
          </label>
        )}
      </Index>
    </div>
  );
}

export interface BaseViewProps {
  /** The `.base` file, when the view shows one. */
  path?: string;
  /** The base's YAML, for a `base` block or an embedded `.base` file. */
  source?: string;
  /** An embedded `.base` file: where sorting and grouping are saved. */
  file?: string;
  /** A `base` block: the note it is in, where sorting and grouping are saved. */
  blockNote?: string;
  /** The note it is shown for (`this`). */
  this?: string;
  initialView?: string;
  onView?: (name: string) => void;
  /** Inside a note: no filter box, a quieter header. */
  embedded?: boolean;
  /** Switch the tab to the base's YAML. */
  onEdit?: () => void;
}

export function BaseView(props: BaseViewProps) {
  const [viewName, setViewName] = createSignal<string | undefined>(props.initialView);
  const [data, setData] = createSignal<BaseResult | null>(null);
  const [error, setError] = createSignal("");
  const [filter, setFilter] = createSignal("");
  const [editing, setEditing] = createSignal<{ path: string; col: number } | null>(null);

  let seq = 0;
  const load = async () => {
    const my = ++seq;
    try {
      const r = await api.baseQuery({ path: props.path, source: props.source, this: props.this, view: viewName() });
      if (my !== seq) return;
      setData(r);
      setError("");
    } catch (e) {
      if (my === seq) setError(String((e as Error)?.message ?? e));
    }
  };
  createEffect(on(viewName, () => void load()));
  onCleanup(onIndexChange(() => void load()));

  const choose = (name: string) => {
    setViewName(name);
    props.onView?.(name);
  };

  // Rows after the filter box, per group (the core has sorted and grouped them).
  const groups = createMemo(() => {
    const d = data();
    if (!d) return [];
    const q = filter().trim().toLowerCase();
    return d.groups
      .map((g) => ({ key: g.key, rows: q ? g.rows.filter((r) => r.path.toLowerCase().includes(q) || r.cells.some((c) => cellText(c).toLowerCase().includes(q))) : g.rows }))
      .filter((g) => g.rows.length);
  });
  const shown = () => groups().reduce((n, g) => n + g.rows.length, 0);
  const grouped = () => !!data()?.options?.groupBy?.property;
  const sorts = (): SortKey[] => (Array.isArray(data()?.options?.sort) ? data()!.options.sort : []);
  const sortOf = (key: string) => sorts().findIndex((s) => sameProp(s.property, key));
  const viewNow = () => data()?.views[data()!.view]?.name;

  /** Save keys of this view (sort, groupBy) into the base: its file, or the note's block. */
  const save = async (set: Record<string, unknown>) => {
    try {
      const file = props.path ?? props.file;
      if (file) {
        await api.baseUpdate({ path: file, view: viewNow(), set });
        await load();
      } else if (props.blockNote && props.source != null) {
        const r = await api.baseUpdate({ source: props.source, view: viewNow(), set });
        await replaceBlock(props.blockNote, props.source, r.source);
      }
    } catch (e) {
      notify(e instanceof RpcError && e.code === "conflict" ? "The base changed on disk; try again." : `Not saved: ${(e as Error)?.message ?? e}`, "warn");
    }
  };
  const sortBy = (key: string, add: boolean) => {
    const next = nextSort(sorts(), key, add);
    void save({ sort: next.length ? next : null });
  };
  const groupBy = (key: string | null, direction = "ASC") => void save({ groupBy: key ? { property: key, direction } : null });
  /** Columns that stay in view as the table scrolls sideways (`frozenColumns` in the base). */
  const frozen = createMemo(() => (data() ? frozenColumns(data()!.options?.frozenColumns, data()!.columns) : new Set<number>()));
  const freeze = (i: number, on: boolean) => void save({ frozenColumns: withFrozen(data()!.columns, frozen(), i, on) });
  const [freezeOpen, setFreezeOpen] = createSignal(false);

  /** Write a cell's new value into the note's frontmatter. */
  const saveCell = async (path: string, col: number, raw: string | boolean) => {
    const c = data()!.columns[col];
    setEditing(null);
    const value = typeof raw === "boolean" ? raw : parseEdit(raw, c.edit ?? "text");
    try {
      await api.setProperty(path, c.key.replace(/^note\./, ""), value);
      await load();
    } catch (e) {
      notify(e instanceof RpcError && e.code === "conflict" ? `${basename(path)} changed meanwhile; try again.` : `Not saved: ${(e as Error)?.message ?? e}`, "warn");
    }
  };

  const table = () => {
    const d = data()!;
    // The base's column widths, or room for a name and a few words.
    const widths = () => d.columns.map((c) => c.width ?? (c.id === "file.name" || c.id === "file.basename" ? 220 : 150));
    // Frozen columns first, each sticking where the ones before it end.
    const layout = createMemo(() => frozenLayout(widths(), frozen()));
    const stick = (i: number) => {
      const left = layout().left.get(i);
      return left == null ? undefined : { left: `${left}px` };
    };
    const frozenClass = (i: number) => ({ frozen: layout().left.has(i), "frozen-edge": layout().edge === i });
    return (
      <div class="db-table-wrap">
        <table class="db-table" style={{ width: `${widths().reduce((a, b) => a + b, 0)}px` }}>
          <colgroup>
            <For each={layout().order}>{(i) => <col style={{ width: `${widths()[i]}px` }} />}</For>
          </colgroup>
          <thead>
            <tr>
              <For each={layout().order}>
                {(ci) => {
                  const c = d.columns[ci];
                  const at = () => sortOf(c.key);
                  const dir = () => (at() >= 0 ? String(sorts()[at()].direction).toUpperCase() : "");
                  return (
                    <th
                      classList={{ sorted: at() >= 0, ...frozenClass(ci) }}
                      style={stick(ci)}
                      title={`${c.key} · click to sort (saved in the base), Shift+click to sort by it too${layout().left.has(ci) ? " · frozen" : ""}`}
                      onClick={(e) => sortBy(c.key, e.shiftKey)}
                      aria-sort={at() >= 0 ? (dir() === "DESC" ? "descending" : "ascending") : undefined}
                    >
                      {c.name}
                      <Show when={at() >= 0}>
                        <span class="db-sort">
                          {dir() === "DESC" ? " ↓" : " ↑"}
                          {sorts().length > 1 ? at() + 1 : ""}
                        </span>
                      </Show>
                    </th>
                  );
                }}
              </For>
            </tr>
          </thead>
          <For each={groups()}>
            {(g) => (
              <tbody>
                <Show when={grouped()}>
                  <tr class="db-group">
                    <td colSpan={d.columns.length}>
                      <span class="db-group-label">
                        <Cell v={g.key} col="" row="" /> <span class="db-count">{g.rows.length}</span>
                      </span>
                    </td>
                  </tr>
                </Show>
                <For each={g.rows}>
                  {(r: Row) => (
                    <tr data-path={r.path}>
                      <For each={layout().order}>
                        {(ci) => {
                          const i = () => ci;
                          const c = r.cells[ci];
                          const col = () => d.columns[i()];
                          const isEditing = () => editing()?.path === r.path && editing()?.col === i();
                          const edit = () => col()?.edit;
                          return (
                            <td
                              classList={{ num: typeof c === "number", editable: !!edit(), ...frozenClass(ci) }}
                              style={stick(ci)}
                              onDblClick={(e) => {
                                if (!edit() || edit() === "checkbox" || (e.target as HTMLElement).closest("a")) return;
                                setEditing({ path: r.path, col: i() });
                              }}
                            >
                              <Show
                                when={isEditing()}
                                fallback={
                                  <Show
                                    when={edit() === "checkbox"}
                                    fallback={
                                      <>
                                        <Cell v={c} col={col()?.id ?? ""} row={r.path} />
                                        <Show when={edit()}>
                                          <button type="button" class="db-edit-btn" title="Edit (or double-click the cell)" aria-label={`Edit ${col()?.name}`} onClick={() => setEditing({ path: r.path, col: i() })}>
                                            ✎
                                          </button>
                                        </Show>
                                      </>
                                    }
                                  >
                                    <input type="checkbox" checked={c === true} aria-label={col()?.name} onChange={(e) => void saveCell(r.path, i(), e.currentTarget.checked)} />
                                  </Show>
                                }
                              >
                                <CellEditor value={c} kind={edit() ?? "text"} onSave={(v) => void saveCell(r.path, i(), v)} onCancel={() => setEditing(null)} />
                              </Show>
                            </td>
                          );
                        }}
                      </For>
                    </tr>
                  )}
                </For>
              </tbody>
            )}
          </For>
        </table>
      </div>
    );
  };

  const cards = () => {
    const d = data()!;
    const o = d.options ?? {};
    const size = typeof o.cardSize === "number" ? o.cardSize : 200;
    const ratio = typeof o.imageAspectRatio === "number" ? o.imageAspectRatio : 0.6;
    const fit = o.imageFit === "contain" ? "contain" : "cover";
    const withImages = () => d.groups.some((g) => g.rows.some((r) => r.image));
    // The title is the file; other columns are listed under it.
    const fields = () => d.columns.map((c, i) => ({ c, i })).filter(({ c }) => c.id !== "file.name" && c.id !== "file.basename");
    return (
      <div class="db-cards-wrap">
        <For each={groups()}>
          {(g) => (
            <>
              <Show when={grouped()}>
                <div class="db-group-head">
                  <Cell v={g.key} col="" row="" /> <span class="db-count">{g.rows.length}</span>
                </div>
              </Show>
              <div class="db-cards" style={{ "grid-template-columns": `repeat(auto-fill, minmax(${size}px, 1fr))` }}>
                <For each={g.rows}>
                  {(r) => (
                    <div class="db-card" data-path={r.path} {...opens(() => r.path)} role="link" tabIndex={0} title="Middle-click or Ctrl+click for a new tab" onKeyDown={(e) => e.key === "Enter" && host.open(r.path, { mode: e.ctrlKey || e.metaKey ? "tab" : "current" })}>
                      <Show when={withImages()}>
                        <div class="db-card-img" style={{ "padding-top": `${ratio * 100}%` }}>
                          <Show when={r.image}>{(src) => <Img src={src()} class={`fit-${fit}`} />}</Show>
                        </div>
                      </Show>
                      <div class="db-card-body">
                        <div class="db-card-title">{basename(r.path)}</div>
                        <For each={fields()}>
                          {({ c, i }) => (
                            <Show when={cellText(r.cells[i]) !== ""}>
                              <div class="db-card-field">
                                <span class="db-card-key">{c.name}</span>
                                <span class="db-card-value">
                                  <Cell v={r.cells[i]} col={c.id} row={r.path} />
                                </span>
                              </div>
                            </Show>
                          )}
                        </For>
                      </div>
                    </div>
                  )}
                </For>
              </div>
            </>
          )}
        </For>
      </div>
    );
  };

  return (
    <div class="db-view" classList={{ embedded: !!props.embedded }}>
      <div class="db-head">
        <Show when={(data()?.views.length ?? 0) > 1} fallback={<span class="db-title">{data()?.views[0]?.name ?? ""}</span>}>
          <span class="db-views" role="tablist">
            <For each={data()!.views}>
              {(v, i) => (
                <button type="button" role="tab" aria-selected={data()!.view === i()} classList={{ on: data()!.view === i() }} onClick={() => choose(v.name)}>
                  {v.name}
                </button>
              )}
            </For>
          </span>
        </Show>
        <span class="db-total">
          {shown() === (data()?.total ?? 0) ? `${data()?.total ?? 0}` : `${shown()} of ${data()?.total ?? 0}`} result{(data()?.total ?? 0) === 1 ? "" : "s"}
        </span>
        <span class="spacer" />
        <Show when={data()}>
          <label class="db-group-by" title="Group rows by a property (saved in the base)">
            Group
            <select
              value={data()!.columns.find((c) => sameProp(data()!.options?.groupBy?.property ?? "", c.key))?.key ?? (data()!.options?.groupBy?.property ?? "")}
              onChange={(e) => groupBy(e.currentTarget.value || null, data()!.options?.groupBy?.direction ?? "ASC")}
              aria-label="Group by"
            >
              <option value="">None</option>
              <Show when={data()!.options?.groupBy?.property && !data()!.columns.some((c) => sameProp(data()!.options.groupBy.property, c.key))}>
                <option value={data()!.options.groupBy.property}>{data()!.options.groupBy.property}</option>
              </Show>
              <For each={data()!.columns}>{(c) => <option value={c.key}>{c.name}</option>}</For>
            </select>
            <Show when={grouped()}>
              <button
                type="button"
                class="btn small db-group-dir"
                title="Group order"
                onClick={() => groupBy(data()!.options.groupBy.property, String(data()!.options.groupBy.direction ?? "ASC").toUpperCase() === "DESC" ? "ASC" : "DESC")}
              >
                {String(data()!.options.groupBy.direction ?? "ASC").toUpperCase() === "DESC" ? "↓" : "↑"}
              </button>
            </Show>
          </label>
        </Show>
        <Show when={data() && data()!.type !== "cards"}>
          <span class="db-freeze">
            <button
              type="button"
              class="btn small db-freeze-btn"
              aria-haspopup="true"
              aria-expanded={freezeOpen()}
              title="Columns that stay in view as the table scrolls sideways (saved in the base)"
              onClick={() => setFreezeOpen(!freezeOpen())}
            >
              Freeze{frozen().size ? ` (${frozen().size})` : ""}
            </button>
            <Show when={freezeOpen()}>
              <FreezeMenu columns={data()!.columns} frozen={frozen()} onToggle={freeze} onClose={() => setFreezeOpen(false)} />
            </Show>
          </span>
        </Show>
        <Show when={!props.embedded}>
          <input class="db-filter" type="search" placeholder="Filter" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} aria-label="Filter rows" spellcheck={false} />
        </Show>
        <Show when={props.onEdit}>
          <button type="button" class="btn small" title="Edit the base's filters, properties and views as YAML (view:toggle-source)" onClick={() => props.onEdit?.()}>
            Edit
          </button>
        </Show>
      </div>
      <Show when={error()}>
        <div class="ox-query-error">{error()}</div>
      </Show>
      <For each={data()?.errors ?? []}>{(e) => <div class="db-warning">{e}</div>}</For>
      <Show when={data()} fallback={<div class="db-loading">Loading…</div>}>
        <Show when={shown()} fallback={<div class="db-none">{filter() ? "No rows match the filter." : "No files match this view's filters."}</div>}>
          {data()!.type === "cards" ? cards() : table()}
        </Show>
      </Show>
    </div>
  );
}
