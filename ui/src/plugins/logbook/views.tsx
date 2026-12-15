// What the Logbook plugin draws in more than one place: an entity's log, the log of a note
// outside a logbook, the matrix, the record bar above a record, and a blob shown in a modal.

import { createMemo, For, onMount, Show, type JSX } from "solid-js";
import { api } from "../../api";
import { host, type OpenMode } from "../../render/host";
import { closeModal, notify, openModal } from "../../state";
import { barParts, blobSummary, csvRows, isTable, logLines, matrixMore, matrixTable, noteLines, type Bar, type Blob, type LogItem, type Matrix, type NoteLogItem } from "./model";

const modeOf = (e: MouseEvent): OpenMode => (e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : e.altKey ? "split-right" : "current");

/** A link to a note: a click opens it, a middle-click or Ctrl+click in a new tab. */
export function Open(props: { path: string; title?: string; class?: string; children: JSX.Element }) {
  return (
    <a
      class={`ox-link lb-open ${props.class ?? ""}`}
      title={props.title ?? `${props.path} · middle-click or Ctrl+click for a new tab`}
      onMouseDown={(e) => e.button === 1 && e.preventDefault()}
      onClick={(e) => {
        e.preventDefault();
        host.open(props.path, { mode: modeOf(e) });
      }}
      onAuxClick={(e) => {
        if (e.button !== 1) return;
        e.preventDefault();
        host.open(props.path, { mode: "tab" });
      }}
    >
      {props.children}
    </a>
  );
}

/** Open the record with an ID (a link by ID, as `[[EXP-…]]` is). */
function openId(id: string, e: MouseEvent) {
  const p = host.byId(id)?.path;
  if (p) host.open(p, { mode: modeOf(e) });
  else host.notify(`${id} is not in the index yet`, "warn");
}

/** An entity's log: its entries, newest first. */
export function LogList(props: { items: LogItem[]; limit?: number }) {
  const lines = () => logLines(props.items).slice(0, props.limit ?? Infinity);
  return (
    <Show when={lines().length} fallback={<div class="lb-empty">No entries yet</div>}>
      <ol class="lb-log">
        <For each={lines()}>
          {(l) => (
            <li class="lb-log-item" classList={{ draft: l.draft, superseded: !!l.supersededBy }} data-id={l.id}>
              <div class="lb-log-head">
                <span class="lb-date">{l.date}</span>
                <span class="lb-kind">{l.kind}</span>
                <Open path={l.path} title={`${l.id} · ${l.path}`}>
                  {l.label || l.id}
                </Open>
                <Show when={l.draft}>
                  <span class="lb-badge draft">draft</span>
                </Show>
                <Show when={l.supersededBy}>
                  <span class="lb-badge superseded clickable" title={`Superseded by ${l.supersededBy}`} onClick={(e) => openId(l.supersededBy!, e)}>
                    superseded
                  </span>
                </Show>
              </div>
              <Show when={l.results}>
                <div class="lb-results">{l.results}</div>
              </Show>
              <Show when={l.who || l.via}>
                <div class="lb-meta">
                  {l.who}
                  <Show when={l.via}>
                    {l.who ? " · " : ""}of {l.via}
                    {l.generation > 1 ? ` (${l.generation} down)` : ""}
                  </Show>
                </div>
              </Show>
            </li>
          )}
        </For>
      </ol>
    </Show>
  );
}

/** The log of a note outside a logbook: the notes that link to it from their frontmatter. */
export function NoteLogList(props: { items: NoteLogItem[]; limit?: number }) {
  const lines = () => noteLines(props.items).slice(0, props.limit ?? Infinity);
  return (
    <Show when={lines().length} fallback={<div class="lb-empty">No notes link here from their properties</div>}>
      <ol class="lb-log">
        <For each={lines()}>
          {(l) => (
            <li class="lb-log-item">
              <div class="lb-log-head">
                <span class="lb-date">{l.date}</span>
                <Open path={l.path}>{l.name}</Open>
                <span class="lb-key" title="The property that links">
                  {l.key}
                </span>
              </div>
              <Show when={l.via}>
                <div class="lb-meta">of {l.via}</div>
              </Show>
            </li>
          )}
        </For>
      </ol>
    </Show>
  );
}

/** Entities by measures: each cell the latest sealed value, its entry a click away. */
export function MatrixGrid(props: { matrix: Matrix; inView?: boolean }) {
  const t = createMemo(() => matrixTable(props.matrix));
  return (
    <Show when={t().rows.length} fallback={<div class="lb-empty">No entities with these results</div>}>
      <div class="lb-matrix-wrap">
        <table class="lb-matrix">
          <thead>
            <tr>
              <For each={t().head}>{(h) => <th>{h}</th>}</For>
            </tr>
          </thead>
          <tbody>
            <For each={t().rows}>
              {(r) => (
                <tr>
                  <th>
                    <Open path={r.path} title={`${r.id} · ${r.path}`}>
                      {r.name}
                    </Open>
                  </th>
                  <For each={r.cells}>
                    {(c) => (
                      <td
                        classList={{ clickable: !!c.entry }}
                        title={c.entry ? `${c.entry}${c.date ? ` · ${c.date}` : ""}` : undefined}
                        onClick={(e) => c.entry && openId(c.entry, e)}
                      >
                        {c.text}
                      </td>
                    )}
                  </For>
                </tr>
              )}
            </For>
          </tbody>
        </table>
        <Show when={matrixMore(t(), !!props.inView)}>{(m) => <div class="lb-more">{m()}</div>}</Show>
      </div>
    </Show>
  );
}

export async function copyId(id: string) {
  try {
    await navigator.clipboard.writeText(id);
    notify(`Copied ${id}`);
  } catch {
    notify(`Could not copy ${id}`, "warn");
  }
}

/** The bar above a record: its kind, name and ID, its status, its problems and its files. */
export function BarView(props: { bar: Bar; path: string }) {
  const p = () => barParts(props.bar);
  return (
    <div class="lb-bar" classList={{ [`lb-${props.bar.type}`]: true }}>
      <span class="lb-bar-kind">{p().kind}</span>
      <Show when={props.bar.label}>
        <span class="lb-bar-name">{p().name}</span>
      </Show>
      <button class="lb-bar-id" title="Copy the ID (Logbook: copy the record's ID)" onClick={() => void copyId(p().id)}>
        {p().id}
      </button>
      <Show when={p().status}>
        <span
          class={`lb-bar-status ${p().statusClass}`}
          classList={{ clickable: !!props.bar.superseded_by }}
          title={props.bar.superseded_by ? `Open ${props.bar.superseded_by.path}` : undefined}
          onClick={(e) => props.bar.superseded_by && host.open(props.bar.superseded_by.path, { mode: modeOf(e) })}
        >
          {p().status}
        </span>
      </Show>
      <Show when={p().stamp}>
        <span class={`lb-bar-stamp ${p().stampClass}`} title={p().stampTitle ?? undefined}>
          {p().stamp}
        </span>
      </Show>
      <Show when={props.bar.supersedes}>
        <span class="lb-bar-supersedes clickable" title="The entry this one corrects" onClick={(e) => openId(props.bar.supersedes!, e)}>
          corrects {props.bar.supersedes}
        </span>
      </Show>
      <Show when={p().problems}>
        <span class="lb-bar-problems" classList={{ error: props.bar.errors > 0 }} title="Under the lines they are about, and in `ox logbook check`">
          {p().problems}
        </span>
      </Show>
      <For each={props.bar.blobs ?? []}>
        {(b) => (
          <button class="lb-bar-blob" title={b.address} onClick={() => void showBlob(b.address, props.path)}>
            {b.name}
          </button>
        )}
      </For>
      <span class="lb-bar-book" title="The logbook">
        {props.bar.logbook || "/"}
      </span>
    </div>
  );
}

/** At most this many rows of a CSV file are shown. */
const ROWS_SHOWN = 500;

/** A blob from the logbook's store, in a modal: a CSV file as a table, other text as text. */
export async function showBlob(address: string, from: string) {
  let b: Blob;
  try {
    b = await api.logbook("blob", { address, from });
  } catch (e) {
    notify(`${address}: ${(e as Error).message}`, "error");
    return;
  }
  openModal(() => <BlobView blob={b} />, undefined, { cls: "wide lb-blob-modal" });
}

function BlobView(props: { blob: Blob }) {
  let el!: HTMLDivElement;
  onMount(() => el.focus());
  const b = props.blob;
  const rows = isTable(b) ? csvRows(b.text!) : null;
  return (
    <div
      ref={el}
      class="prompt lb-blob"
      tabIndex={-1}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          closeModal();
        }
      }}
    >
      <div class="prompt-title">{b.name ?? "A file in the blob store"}</div>
      <div class="lb-blob-summary" classList={{ missing: !b.exists }}>
        {blobSummary(b)}
      </div>
      <div class="lb-blob-address">
        <code>{b.address}</code>
        <button class="btn small" onClick={() => void copyId(b.address)}>
          Copy
        </button>
      </div>
      <Show when={rows}>
        <div class="lb-matrix-wrap lb-blob-body">
          <table class="lb-matrix">
            <Show when={rows!.length}>
              <thead>
                <tr>
                  <For each={rows![0]}>{(h) => <th>{h}</th>}</For>
                </tr>
              </thead>
            </Show>
            <tbody>
              <For each={rows!.slice(1, ROWS_SHOWN + 1)}>
                {(r) => (
                  <tr>
                    <For each={r}>{(c) => <td>{c}</td>}</For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <Show when={rows!.length > ROWS_SHOWN + 1}>
            <div class="lb-empty">and {rows!.length - ROWS_SHOWN - 1} rows more</div>
          </Show>
        </div>
      </Show>
      <Show when={!rows && b.text != null}>
        <pre class="lb-blob-body lb-blob-text">{b.text}</pre>
      </Show>
    </div>
  );
}
