// The Logbook's code blocks and its matrix view (OX-161). A `logbook` block shows a log in a
// note: an entity's (`id: VHH-…`), or a note's (`id: [[Alpha]]`). A `logbook-matrix` block, and
// the Matrix view, show entities by measures, each cell the latest sealed value.

import { createEffect, createSignal, on, onCleanup, Show } from "solid-js";
import { render } from "solid-js/web";
import { api } from "../../api";
import { onIndexChange } from "../../bus";
import { host } from "../../render/host";
import type { ViewContext } from "../../plugins";
import { notify } from "../../state";
import { logBlock, matrixBlock, type Book, type LogItem, type Matrix, type MatrixBlock, type NoteLogItem } from "./model";
import { LogList, MatrixGrid, NoteLogList } from "./views";

/** Reads `get` now and again when notes change, the newest answer winning. */
function live<T>(get: () => Promise<T>) {
  const [value, setValue] = createSignal<{ ok: T } | { error: string } | null>(null);
  // One question at a time: a large logbook's matrix takes seconds, and notes saved meanwhile
  // ask once more after it, not once each.
  let running = false;
  let again = false;
  const load = async () => {
    if (running) {
      again = true;
      return;
    }
    running = true;
    try {
      do {
        again = false;
        const v = await get().then(
          (ok) => ({ ok }),
          (e) => ({ error: (e as Error).message }),
        );
        if (!again) setValue(() => v);
      } while (again);
    } finally {
      running = false;
    }
  };
  let soon: number | undefined;
  onCleanup(
    onIndexChange(() => {
      clearTimeout(soon);
      soon = window.setTimeout(() => void load(), 250);
    }),
  );
  onCleanup(() => clearTimeout(soon));
  return { value, load };
}

type Log = { entity: LogItem[] } | { note: NoteLogItem[] };

function LogBlockView(props: { source: string; path: string }) {
  const b = logBlock(props.source);
  if ("error" in b) return <div class="lb-block-error">{b.error}</div>;
  const { value, load } = live<Log>(async () => {
    // A record's ID, or a note's name.
    if (host.byId(b.id)) return { entity: await api.logbook("log", { id: b.id, depth: b.depth, kinds: b.kinds, drafts: b.drafts }) };
    const { path } = await api.resolve(b.id, props.path);
    if (!path) throw new Error(`No record or note called ${b.id}`);
    const bar = await api.logbook("bar", { path });
    if (bar?.type === "entity") return { entity: await api.logbook("log", { id: bar.id, depth: b.depth, kinds: b.kinds, drafts: b.drafts }) };
    return { note: await api.logbook("note_log", { path, depth: b.depth }) };
  });
  void load();
  return (
    <div class="lb-block">
      <div class="lb-block-title">Log of {b.id}</div>
      {(() => {
        const v = value();
        if (!v) return <div class="lb-empty">…</div>;
        if ("error" in v) return <div class="lb-block-error">{v.error}</div>;
        return "entity" in v.ok ? <LogList items={v.ok.entity} limit={b.limit} /> : <NoteLogList items={v.ok.note} limit={b.limit} />;
      })()}
    </div>
  );
}

function MatrixBlockView(props: { query: MatrixBlock }) {
  const { value, load } = live<Matrix>(() => api.logbook("matrix", props.query));
  void load();
  return (
    <div class="lb-block">
      {(() => {
        const v = value();
        if (!v) return <div class="lb-empty">…</div>;
        if ("error" in v) return <div class="lb-block-error">{v.error}</div>;
        return <MatrixGrid matrix={v.ok} />;
      })()}
    </div>
  );
}

export function renderLogBlock(el: HTMLElement, source: string, path: string): () => void {
  el.classList.add("ox-logbook-block");
  return render(() => <LogBlockView source={source} path={path} />, el);
}

export function renderMatrixBlock(el: HTMLElement, source: string): () => void {
  el.classList.add("ox-logbook-block");
  return render(() => <MatrixBlockView query={matrixBlock(source)} />, el);
}

const list = (s: string) =>
  s
    .split(",")
    .map((x) => x.trim())
    .filter(Boolean);

/** The Matrix view (`ox:logbook-matrix`): which entities and measures, in fields kept with the
 * tab, and the CSV to copy. */
function MatrixView(props: { ctx: ViewContext }) {
  const st = props.ctx.state as Record<string, string | undefined>;
  const [at, setAt] = createSignal(st.at ?? "");
  const [kinds, setKinds] = createSignal(st.kinds ?? "");
  const [entries, setEntries] = createSignal(st.entries ?? "");
  const [measures, setMeasures] = createSignal(st.measures ?? "");
  const [tag, setTag] = createSignal(st.tag ?? "");
  const [books, setBooks] = createSignal<Book[]>([]);
  void api.logbook("list").then((b: Book[]) => {
    setBooks(b);
    if (!at() && b.length) setAt(b[0].dir);
  });
  const query = (): MatrixBlock => ({ at: at() || undefined, entity_kinds: list(kinds()), entry_kinds: list(entries()), measures: list(measures()), tag: tag().replace(/^#/, "") || undefined });
  const { value, load } = live<Matrix>(() => (books().length ? api.logbook("matrix", query()) : Promise.resolve({ columns: [], rows: [] })));
  createEffect(
    on([at, kinds, entries, measures, tag, books], () => {
      props.ctx.setState({ at: at(), kinds: kinds(), entries: entries(), measures: measures(), tag: tag() });
      void load();
    }),
  );
  const copyCsv = async () => {
    const v = value();
    if (!v || "error" in v || !v.ok.csv) return notify("Nothing to copy", "warn");
    await navigator.clipboard.writeText(v.ok.csv);
    notify(`Copied ${v.ok.rows.length} rows as CSV`);
  };
  const field = (label: string, get: () => string, set: (v: string) => void, placeholder: string) => (
    <label class="lb-field">
      <span>{label}</span>
      <input value={get()} placeholder={placeholder} spellcheck={false} onChange={(e) => set(e.currentTarget.value)} />
    </label>
  );
  return (
    <div class="lb-matrix-view">
      <div class="lb-matrix-tools">
        <Show when={books().length > 1}>
          <label class="lb-field">
            <span>Logbook</span>
            <select value={at()} onChange={(e) => setAt(e.currentTarget.value)}>
              {books().map((b) => (
                <option value={b.dir}>{b.dir || "/"}</option>
              ))}
            </select>
          </label>
        </Show>
        {field("Entities", kinds, setKinds, "vhh, antibody")}
        {field("Entries", entries, setEntries, "binding_bli")}
        {field("Measures", measures, setMeasures, "KD, Tm")}
        {field("Tag", tag, setTag, "campaign-a")}
        <button class="btn small" onClick={() => void copyCsv()}>
          Copy CSV
        </button>
      </div>
      {(() => {
        const v = value();
        if (!books().length) return <div class="empty-view">No logbook in this vault yet: run “Logbook: make a folder a logbook”.</div>;
        if (!v) return <div class="lb-empty">…</div>;
        if ("error" in v) return <div class="lb-block-error">{v.error}</div>;
        return <MatrixGrid matrix={v.ok} inView />;
      })()}
    </div>
  );
}

export function mountMatrixView(el: HTMLElement, ctx: ViewContext): () => void {
  return render(() => <MatrixView ctx={ctx} />, el);
}
