// The Plate import view (OX-165): a plate export, a CSV or a spreadsheet, made into a draft entry with
// its result table. The core reads the file and guesses which column is what; the view shows
// each column with its first values and what it is taken as, the problems by row and column,
// and the rows as they would be imported, and makes the entry when nothing stops it.

import { batch, createEffect, createSignal, For, on, Show } from "solid-js";
import { render } from "solid-js/web";
import { api } from "../../api";
import { openPath, refusalNotice } from "../../actions";
import { toBase64 } from "../../editor/attach";
import { pickFrom } from "../../components/modals";
import type { ViewContext } from "../../plugins";
import { notify } from "../../state";
import { chooseFile } from "./commands";
import { importAction, importColumns, importKinds, importable, importNotice, importProblemText, importRowCells, importSummary, kindLabel, targetOf, withTarget, type Book, type ImportMapping, type ImportPreview, type Imported, type KindInfo } from "./model";

/** The file: a path in the vault (kept with the tab), or the bytes of one chosen from the disk
 * (kept only while the tab is open). */
type Source = { path: string } | { name: string; data: string };

const emptyMapping = (): ImportMapping => ({ measures: {}, columns: {} });
const SHOWN_ROWS = 20;
const SHOWN_PROBLEMS = 50;

function ImportView(props: { ctx: ViewContext }) {
  const st = props.ctx.state as { at?: string; kind?: string; path?: string; mapping?: ImportMapping; skip?: boolean };
  const [books, setBooks] = createSignal<Book[] | null>(null);
  const [at, setAt] = createSignal(st.at ?? "");
  const [kinds, setKinds] = createSignal<KindInfo[] | null>(null);
  const [kind, setKind] = createSignal(st.kind ?? "");
  const [source, setSource] = createSignal<Source | null>(st.path ? { path: st.path } : null);
  const [mapping, setMapping] = createSignal<ImportMapping>(st.mapping ?? emptyMapping());
  const [skip, setSkip] = createSignal(st.skip ?? false);
  const [label, setLabel] = createSignal("");
  const [preview, setPreview] = createSignal<{ ok: ImportPreview } | { error: string } | null>(null);
  const [busy, setBusy] = createSignal(false);

  void api.logbook("list").then((b: Book[]) => {
    setBooks(b);
    if (!b.some((x) => x.dir === at()) && b.length) setAt(b[0].dir);
  });
  createEffect(
    on([at, books], ([dir]) => {
      if (!books()?.length) return;
      void api.logbook("describe", { at: dir, json: true }).then(
        (d: { kinds: KindInfo[] }) => {
          const ks = importKinds(d.kinds);
          setKinds(ks);
          if (!ks.some((k) => k.kind === kind())) setKind(ks[0]?.kind ?? "");
        },
        () => setKinds([]),
      );
    }),
  );

  const file = () => {
    const s = source();
    return s ? ("path" in s ? { path: s.path } : { name: s.name, data: s.data }) : null;
  };
  const fileName = () => {
    const s = source();
    return s ? ("path" in s ? s.path : s.name) : "";
  };

  // The newest answer wins: a preview asked for while another runs replaces it.
  let asked = 0;
  createEffect(
    on([at, kind, source, mapping, skip], () => {
      const s = source();
      props.ctx.setState({ at: at(), kind: kind(), path: s && "path" in s ? s.path : undefined, mapping: mapping(), skip: skip() });
      const f = file();
      if (!f || !kind()) return setPreview(null);
      const n = ++asked;
      void api.logbook("import_preview", { at: at(), kind: kind(), ...f, mapping: mapping(), skip: skip() }).then(
        (ok: ImportPreview) => n === asked && setPreview({ ok }),
        (e) => n === asked && setPreview({ error: (e as Error).message }),
      );
    }),
  );

  /** A new file, kind or sheet starts the mapping over: its columns are other columns. */
  const restart = (keep: Partial<ImportMapping> = {}) => setMapping({ ...emptyMapping(), ...keep });

  const fromDisk = async () => {
    const f = await chooseFile();
    if (!f) return;
    const data = toBase64(new Uint8Array(await f.arrayBuffer()));
    batch(() => {
      setSource({ name: f.name, data });
      restart();
    });
  };
  const fromVault = async () => {
    const files = (await api.files()).files.map((f) => f.path).filter(importable);
    if (!files.length) return notify("No CSV or spreadsheet in this vault", "warn");
    const picked = await pickFrom("Import which file?", files);
    if (picked == null) return;
    batch(() => {
      setSource({ path: picked });
      restart();
    });
  };

  const make = async () => {
    const f = file();
    if (!f || busy()) return;
    setBusy(true);
    try {
      const w: Imported = await api.logbook("import", { at: at(), kind: kind(), ...f, mapping: mapping(), skip: skip(), label: label().trim() || undefined });
      await openPath(w.path);
      const errors = w.problems.filter((p) => p.severity === "error");
      if (errors.length) notify(`${importNotice(w)}; to fix: ${errors.map((p) => p.message).join("; ")}`, "warn", 0);
      else notify(importNotice(w));
    } catch (e) {
      if (!refusalNotice(e)) notify(`Not imported: ${(e as Error).message}`, "error", 0);
    } finally {
      setBusy(false);
    }
  };

  const ok = () => {
    const p = preview();
    return p && "ok" in p ? p.ok : null;
  };

  return (
    <div class="lb-import-view">
      <div class="lb-matrix-tools">
        <label class="lb-field lb-import-file">
          <span>File</span>
          <span class="lb-import-name">{fileName() || "None yet"}</span>
        </label>
        <button class="btn small" onClick={() => void fromDisk()}>
          Choose a file…
        </button>
        <button class="btn small" onClick={() => void fromVault()}>
          A file of the vault…
        </button>
        <Show when={(books()?.length ?? 0) > 1}>
          <label class="lb-field">
            <span>Logbook</span>
            <select class="lb-import-book" value={at()} onChange={(e) => setAt(e.currentTarget.value)}>
              <For each={books()!}>{(b) => <option value={b.dir} selected={b.dir === at()}>{b.dir || "/"}</option>}</For>
            </select>
          </label>
        </Show>
        <Show when={(kinds()?.length ?? 0) > 0}>
          <label class="lb-field">
            <span>Kind of entry</span>
            <select
              class="lb-import-kind"
              value={kind()}
              onChange={(e) => {
                const k = e.currentTarget.value;
                batch(() => {
                  setKind(k);
                  restart({ sheet: mapping().sheet, header: mapping().header });
                });
              }}
            >
              <For each={kinds()!}>{(k) => <option value={k.kind} selected={k.kind === kind()}>{kindLabel(k)}</option>}</For>
            </select>
          </label>
        </Show>
        <Show when={(ok()?.sheets.length ?? 0) > 1}>
          <label class="lb-field">
            <span>Sheet</span>
            <select class="lb-import-sheet" value={ok()!.sheet} onChange={(e) => restart({ sheet: e.currentTarget.value })}>
              <For each={ok()!.sheets}>{(s) => <option value={s} selected={s === ok()!.sheet}>{s}</option>}</For>
            </select>
          </label>
        </Show>
        <Show when={ok()}>
          <label class="lb-field">
            <span>Header row</span>
            <input
              class="lb-import-header"
              type="number"
              min="1"
              value={ok()!.header}
              onChange={(e) => {
                const n = Number(e.currentTarget.value);
                if (Number.isInteger(n) && n > 0) restart({ sheet: mapping().sheet, header: n });
              }}
            />
          </label>
        </Show>
        <Show when={ok() && !ok()!.mapping.role_column && ok()!.roles.length > 1}>
          <label class="lb-field">
            <span>Subjects' role</span>
            <select class="lb-import-role" value={ok()!.mapping.role ?? ok()!.roles[0]} onChange={(e) => setMapping({ ...ok()!.mapping, role: e.currentTarget.value })}>
              <For each={ok()!.roles}>{(r) => <option value={r} selected={r === (ok()!.mapping.role ?? ok()!.roles[0])}>{r}</option>}</For>
            </select>
          </label>
        </Show>
      </div>
      {(() => {
        const b = books();
        if (b && !b.length) return <div class="empty-view">No logbook in this vault yet: run “Logbook: make a folder a logbook”.</div>;
        const ks = kinds();
        if (ks && !ks.length) return <div class="empty-view">This logbook has no kind of entry with a result table to import into: add one under .logbook/schemas/, or start the logbook with the biologics kinds.</div>;
        if (!source()) return <div class="empty-view">Choose a plate export to import: a CSV or TSV file, or a spreadsheet (XLSX, XLS, ODS).</div>;
        const p = preview();
        if (!p) return <div class="lb-empty">…</div>;
        if ("error" in p) return <div class="lb-block-error">{p.error}</div>;
        return <PreviewShown p={p.ok} set={(column, target) => setMapping(withTarget(p.ok.mapping, column, target))} />;
      })()}
      <Show when={ok()}>
        <div class="lb-import-make">
          <label class="lb-field">
            <span>Title</span>
            <input class="lb-import-label" value={label()} placeholder="From the kind and the file's name" spellcheck={false} onInput={(e) => setLabel(e.currentTarget.value)} />
          </label>
          <label class="lb-import-skip">
            <input type="checkbox" checked={skip()} onChange={(e) => setSkip(e.currentTarget.checked)} /> Leave out the rows with problems
          </label>
          <button class="btn primary small lb-import-go" disabled={!importAction(ok()!, skip()).enabled || busy()} onClick={() => void make()}>
            {importAction(ok()!, skip()).label}
          </button>
        </div>
      </Show>
    </div>
  );
}

/** The columns with their uses, then what the file would give. */
function PreviewShown(props: { p: ImportPreview; set: (column: string, target: string) => void }) {
  const cols = () => importColumns(props.p);
  return (
    <>
      <table class="lb-matrix lb-import-columns">
        <thead>
          <tr>
            <th>Column</th>
            <th>First values</th>
            <th>Taken as</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.p.columns}>
            {(c, i) => (
              <tr classList={{ unused: !targetOf(props.p.mapping, c) }}>
                <td>{c}</td>
                <td class="lb-import-samples">{(props.p.samples[i()] ?? []).join(", ")}</td>
                <td>
                  <select aria-label={`${c} is taken as`} value={targetOf(props.p.mapping, c)} onChange={(e) => props.set(c, e.currentTarget.value)}>
                    <option value="" selected={!targetOf(props.p.mapping, c)}>
                      Not used
                    </option>
                    <For each={props.p.targets}>
                      {(t) => (
                        <option value={t.value} selected={t.value === targetOf(props.p.mapping, c)}>
                          {t.label}
                        </option>
                      )}
                    </For>
                  </select>
                </td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <div class="lb-import-summary">{importSummary(props.p)}</div>
      <Show when={props.p.notes.length}>
        <ul class="lb-import-notes">
          <For each={props.p.notes}>{(n) => <li>{n}</li>}</For>
        </ul>
      </Show>
      <Show when={props.p.problems.length}>
        <ul class="lb-import-problems">
          <For each={props.p.problems.slice(0, SHOWN_PROBLEMS)}>{(x) => <li>{importProblemText(x)}</li>}</For>
          <Show when={props.p.problems.length > SHOWN_PROBLEMS}>
            <li class="lb-more">and {props.p.problems.length - SHOWN_PROBLEMS} more</li>
          </Show>
        </ul>
      </Show>
      <Show when={props.p.rows.length}>
        <div class="lb-matrix-wrap">
          <table class="lb-matrix lb-import-rows">
            <thead>
              <tr>
                <th>Row</th>
                <For each={cols()}>{(c) => <th>{c}</th>}</For>
              </tr>
            </thead>
            <tbody>
              <For each={importRowCells(props.p, cols()).slice(0, SHOWN_ROWS)}>
                {(cells, i) => (
                  <tr>
                    <td>{props.p.rows[i()].row}</td>
                    <For each={cells}>{(v) => <td>{v}</td>}</For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
        <Show when={props.p.table_rows > SHOWN_ROWS}>
          <div class="lb-more">and {props.p.table_rows - SHOWN_ROWS} more rows</div>
        </Show>
      </Show>
    </>
  );
}

export function mountImportView(el: HTMLElement, ctx: ViewContext): () => void {
  return render(() => <ImportView ctx={ctx} />, el);
}
