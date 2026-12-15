// The Logbook plugin's DOM-free logic (OX-161): what the core's `logbook.*` methods return, and
// how the record bar, the log, the matrix, the code blocks and blob links show it.

/** Who recorded a record, as its frontmatter says. */
export type RecordedBy = { type?: string; user?: string; agent?: string; model?: string; on_behalf_of?: string };

export interface Row {
  id: string;
  path: string;
  kind: string;
  status?: string;
  date?: string;
  label?: string;
  tags?: string[];
  recorded_by?: RecordedBy;
}

export interface ResultValue {
  entry: string;
  subject: string;
  measure: string;
  value: unknown;
  unit?: string;
  qualifier?: string;
  table?: boolean;
}

export interface LogItem {
  entry: Row;
  via: string;
  generation: number;
  superseded_by?: string;
  results: ResultValue[];
}

export interface NoteLogItem {
  path: string;
  date?: string;
  key: string;
  via: string;
  generation: number;
}

export interface Bar {
  id: string;
  kind: string;
  title: string;
  type: "entity" | "entry";
  label?: string;
  status?: string;
  superseded_by?: { id: string; path: string };
  supersedes?: string;
  logbook: string;
  errors: number;
  warnings: number;
  /** The record's blobs: its result table, then its attachments. */
  blobs?: { address: string; name: string }[];
  /** An entity's identity (without its hash). */
  identity?: unknown;
  /** A sealed entry's timestamp token (OX-164); none when its logbook names no authority. */
  stamp?: Stamp;
}

/** A sealed entry's timestamp token: when an authority saw it, or that it waits for one. */
export interface Stamp {
  /** RFC 3339, in UTC. */
  time?: string;
  authority?: string;
  waiting: boolean;
  /** Why asking for it just now failed (`logbook.seal`). */
  error?: string;
}

/** What `logbook.timestamp` did. */
export interface Stamping {
  stamped: { id: string; path: string; time: string }[];
  waiting: string[];
  error?: string;
}

/** A logbook, as `logbook.list` gives it. */
export interface Book {
  dir: string;
  kinds: { kind: string; type: "entity" | "entry"; title?: string }[];
}

/** A starter pack of kinds, as `logbook.packs` gives it. */
export interface Pack {
  name: string;
  description: string;
}

export interface Cell {
  value: unknown;
  unit?: string;
  qualifier?: string;
  entry: string;
  date?: string;
}

export interface Matrix {
  columns: { measure: string; unit?: string }[];
  rows: { entity: Row; cells: (Cell | null)[] }[];
  csv?: string;
}

export interface Blob {
  address: string;
  exists: boolean;
  size?: number;
  name?: string;
  text?: string;
}

/** A kind as `logbook.describe` (JSON) gives it. */
export interface KindInfo {
  kind: string;
  type: "entity" | "entry";
  title?: string;
  description?: string;
  relations?: string[];
  identity?: { required?: string[]; properties?: Record<string, unknown> };
  subjects?: { kinds?: string[]; roles?: string[]; min?: number };
  measures?: Record<string, { unit?: string }>;
  /** The columns of a row of its result table (a JSON Schema), if it has one. */
  results_row?: unknown;
}

/** `binding_bli@1` → `binding_bli`. */
export const kindName = (kind: string) => kind.split("@")[0];

/** Who recorded it, in a few words: `Ana`, or `claude-code (claude-opus-5-5) for Ana`. */
export function who(by: RecordedBy | undefined): string {
  if (!by) return "";
  if (by.type === "agent") {
    const agent = by.agent || "an agent";
    const model = by.model && by.model !== "unknown" ? ` (${by.model})` : "";
    return by.on_behalf_of ? `${agent}${model} for ${by.on_behalf_of}` : `${agent}${model}`;
  }
  return by.user ?? "";
}

/** A value with its unit and qualifier: `4.2 nM`, `< 0.1 nM`, `12.5 mg/L`. `=` is not shown. */
export function valueText(v: { value: unknown; unit?: string; qualifier?: string }): string {
  const q = v.qualifier && v.qualifier !== "=" ? `${v.qualifier} ` : "";
  const value = typeof v.value === "string" ? v.value : JSON.stringify(v.value);
  const unit = v.unit && v.unit !== "1" ? ` ${v.unit}` : "";
  return `${q}${value}${unit}`;
}

/** An entry's results in a line: `KD 4.2 nM · kon 1.5e5 1/(M.s)`, the subject named when an
 * entry has results about more than one. The rows of its result table are counted, not listed. */
export function resultsLine(results: ResultValue[], name: (id: string) => string = (id) => id): string {
  const own = results.filter((r) => !r.table);
  const rows = results.length - own.length;
  const subjects = new Set(own.map((r) => r.subject));
  const parts = own.map((r) => `${r.measure} ${valueText(r)}${subjects.size > 1 ? ` (${name(r.subject)})` : ""}`);
  if (rows) parts.push(`${rows} ${rows === 1 ? "row" : "rows"} in its table`);
  return parts.join(" · ");
}

/** A date as the log shows it: `2026-11-20 14:30`, or the day alone when there is no time. */
export function dateShown(date: string | undefined): string {
  if (!date) return "";
  const m = /^(\d{4}-\d{2}-\d{2})(?:[T ](\d{2}:\d{2}))?/.exec(date);
  if (!m) return date;
  return m[2] ? `${m[1]} ${m[2]}` : m[1];
}

/** A line of an entity's log. */
export interface LogLine {
  id: string;
  path: string;
  kind: string;
  label: string;
  date: string;
  who: string;
  results: string;
  draft: boolean;
  supersededBy?: string;
  /** About a descendant, `generation` steps down, rather than the entity itself. */
  via?: string;
  generation: number;
}

export function logLines(items: LogItem[]): LogLine[] {
  return items.map((i) => ({
    id: i.entry.id,
    path: i.entry.path,
    kind: kindName(i.entry.kind),
    label: i.entry.label ?? "",
    date: dateShown(i.entry.date),
    who: who(i.entry.recorded_by),
    results: resultsLine(i.results),
    draft: i.entry.status !== "sealed",
    supersededBy: i.superseded_by,
    via: i.generation > 0 ? i.via : undefined,
    generation: i.generation,
  }));
}

/** A line of the log of a note outside a logbook. */
export interface NoteLine {
  path: string;
  name: string;
  date: string;
  key: string;
  via?: string;
}

const noteName = (path: string) => path.replace(/^.*\//, "").replace(/\.md$/i, "");

export function noteLines(items: NoteLogItem[]): NoteLine[] {
  return items.map((i) => ({
    path: i.path,
    name: noteName(i.path),
    date: dateShown(i.date),
    key: i.key,
    via: i.generation > 0 ? noteName(i.via) : undefined,
  }));
}

/** The record bar's parts. */
export interface BarParts {
  /** `VHH`, `Binding by BLI`. */
  kind: string;
  /** The label, else the ID. */
  name: string;
  id: string;
  /** `Draft`, `Sealed`, `Superseded by EXP-…`; none for an entity. */
  status: string | null;
  statusClass: "draft" | "sealed" | "superseded" | null;
  /** `2 errors, 1 warning`; none without problems. */
  problems: string | null;
  /** `Timestamped 2026-12-15 10:31 UTC`, `Not yet timestamped`; none without a token or an
   * authority to ask. */
  stamp: string | null;
  /** The stamp's tooltip: by whom, or when it is asked for. */
  stampTitle: string | null;
  stampClass: "stamped" | "waiting" | null;
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

export function barParts(b: Bar): BarParts {
  let status: string | null = null;
  let statusClass: BarParts["statusClass"] = null;
  if (b.type === "entry") {
    if (b.superseded_by) {
      status = `Superseded by ${b.superseded_by.id}`;
      statusClass = "superseded";
    } else if (b.status === "sealed") {
      status = "Sealed";
      statusClass = "sealed";
    } else {
      status = "Draft";
      statusClass = "draft";
    }
  }
  const parts = [b.errors ? plural(b.errors, "error") : "", b.warnings ? plural(b.warnings, "warning") : ""].filter(Boolean);
  let stamp: string | null = null;
  let stampTitle: string | null = null;
  let stampClass: BarParts["stampClass"] = null;
  if (b.type === "entry" && b.stamp?.time) {
    stamp = `Timestamped ${stampTime(b.stamp.time)}`;
    stampTitle = `A trusted timestamp${b.stamp.authority ? ` by ${b.stamp.authority}` : ""} shows this entry existed, as sealed, at ${b.stamp.time}`;
    stampClass = "stamped";
  } else if (b.type === "entry" && b.stamp?.waiting) {
    stamp = "Not yet timestamped";
    stampTitle = "Its token is asked for at the next commit, or with “Logbook: timestamp the sealed entries waiting for a token”";
    stampClass = "waiting";
  }
  return {
    kind: b.title || kindName(b.kind),
    name: b.label || b.id,
    id: b.id,
    status,
    statusClass,
    problems: parts.length ? parts.join(", ") : null,
    stamp,
    stampTitle,
    stampClass,
  };
}

/** A token's time, `2026-12-15T10:31:02Z`, as `2026-12-15 10:31 UTC`. */
export function stampTime(time: string): string {
  return /Z$/.test(time) ? `${dateShown(time)} UTC` : dateShown(time);
}

const entries = (n: number) => `${n} sealed ${n === 1 ? "entry" : "entries"}`;

/** The notice after sealing an entry: and its token, or why it waits for one. */
export function sealNotice(id: string, stamp: Stamp | undefined): { text: string; level: "info" | "warn" } {
  if (stamp?.time) return { text: `Sealed ${id}, timestamped ${stampTime(stamp.time)}`, level: "info" };
  if (stamp?.waiting)
    return { text: `Sealed ${id}; not yet timestamped${stamp.error ? `: ${stamp.error}` : ""}. Its token is asked for at the next commit.`, level: "warn" };
  return { text: `Sealed ${id}`, level: "info" };
}

/** The notice after asking for the tokens of the sealed entries waiting for one. */
export function stampingNotice(s: Stamping): { text: string; level: "info" | "warn" } {
  const done = s.stamped.length ? `Timestamped ${s.stamped.length === 1 ? s.stamped[0].id : entries(s.stamped.length)}` : "";
  if (!s.waiting.length) return { text: done || "No sealed entry is waiting for a timestamp", level: "info" };
  const left = `${entries(s.waiting.length)} not yet timestamped${s.error ? `: ${s.error}` : ""}`;
  return { text: done ? `${done}; ${left}` : left[0].toUpperCase() + left.slice(1), level: "warn" };
}

/** A code block's options, one `key: value` a line; a value with commas is a list. Lines
 * starting with `#` are comments. */
export function blockOptions(src: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const raw of src.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const at = line.indexOf(":");
    if (at <= 0) continue;
    out[line.slice(0, at).trim().toLowerCase()] = line.slice(at + 1).trim();
  }
  return out;
}

const list = (s: string | undefined) =>
  (s ?? "")
    .split(",")
    .map((x) => x.trim())
    .filter(Boolean);

/** The depths a log offers: the entity alone, its children, its grandchildren, or all. */
export const DEPTHS = ["0", "1", "2", "all"] as const;

export const isDepth = (s: string) => s === "all" || /^\d+$/.test(s);

/** A `logbook` block: the log of `id` (an ID, or a note's name for the log of a note outside
 * a logbook), to `depth`, of some kinds. */
export interface LogBlock {
  id: string;
  depth?: string;
  kinds: string[];
  drafts: boolean;
  limit?: number;
}

export function logBlock(src: string): LogBlock | { error: string } {
  const o = blockOptions(src);
  const id = o.id ?? o.of ?? "";
  if (!id) return { error: "A logbook block names a record: `id: VHH-…`, or a note: `id: [[Alpha]]`" };
  if (o.depth && !isDepth(o.depth)) return { error: `depth: ${o.depth}: 0, a number or all` };
  const limit = o.limit ? Number(o.limit) : undefined;
  if (limit !== undefined && !(limit > 0)) return { error: `limit: ${o.limit}: a number above 0` };
  return { id: id.replace(/^\[\[|\]\]$/g, ""), depth: o.depth, kinds: list(o.kinds ?? o.kind), drafts: /^(yes|true)$/i.test(o.drafts ?? ""), limit };
}

/** A `logbook-matrix` block: entities by measures. */
export interface MatrixBlock {
  entity_kinds: string[];
  entry_kinds: string[];
  measures: string[];
  tag?: string;
  at?: string;
}

export function matrixBlock(src: string): MatrixBlock {
  const o = blockOptions(src);
  return {
    entity_kinds: list(o.kinds ?? o.kind ?? o.entities),
    entry_kinds: list(o.entries ?? o.entry_kinds),
    measures: list(o.measures ?? o.measure),
    tag: o.tag ? o.tag.replace(/^#/, "") : undefined,
    at: o.at || undefined,
  };
}

/** The matrix as a table: a header, and per entity its name and each cell's text and entry. */
/** The most rows the matrix draws: a page of a large logbook's matrix (80,000 lots, say) would
 * take minutes to lay out. Its CSV has them all. */
export const MATRIX_ROWS = 500;

export interface MatrixTable {
  head: string[];
  rows: { id: string; path: string; name: string; cells: { text: string; entry?: string; date?: string }[] }[];
  /** The matrix's rows, drawn or not. */
  total: number;
}

export function matrixTable(m: Matrix, limit = MATRIX_ROWS): MatrixTable {
  return {
    head: ["Entity", ...m.columns.map((c) => (c.unit && c.unit !== "1" ? `${c.measure} (${c.unit})` : c.measure))],
    total: m.rows.length,
    rows: m.rows.slice(0, limit).map((r) => ({
      id: r.entity.id,
      path: r.entity.path,
      name: r.entity.label || r.entity.id,
      cells: r.cells.map((c, i) => {
        if (!c) return { text: "" };
        // The unit is in the column's head when it is the column's.
        const unit = c.unit && c.unit !== m.columns[i]?.unit ? c.unit : undefined;
        return { text: valueText({ value: c.value, qualifier: c.qualifier, unit }), entry: c.entry, date: dateShown(c.date) };
      }),
    })),
  };
}

/** What the matrix says under its rows when it draws only some; in the matrix view, which has
 * Copy CSV, or in a block. */
export function matrixMore(t: MatrixTable, inView: boolean): string | null {
  if (t.total <= t.rows.length) return null;
  const n = (x: number) => x.toLocaleString("en-US");
  const all = inView ? "Copy CSV copies them all" : "the matrix view (Logbook: open the matrix) copies them all as CSV";
  return `The first ${n(t.rows.length)} of ${n(t.total)} entities. Narrow them by kind, entry, measure or tag; ${all}.`;
}

/** A blob's name in a link: `sha256:` and 64 hex digits. */
export function blobAddress(href: string): string | null {
  const m = /^sha256:([0-9a-f]{64})$/.exec(href.trim());
  return m ? `sha256:${m[1]}` : null;
}

/** A size in words: `512 B`, `12.4 kB`, `3.1 MB`. */
export function sizeText(n: number): string {
  if (n < 1000) return `${n} B`;
  if (n < 1_000_000) return `${(n / 1000).toFixed(1)} kB`;
  return `${(n / 1_000_000).toFixed(1)} MB`;
}

/** Whether a blob is shown as a table: a CSV file, or an entry's result table (CSV). */
export const isTable = (b: Blob) => b.text != null && (/\.csv$/i.test(b.name ?? "") || b.name === "results table");

/** What a blob link shows under the file's name: its size, or why it is missing. */
export function blobSummary(b: Blob): string {
  if (!b.exists) return `${b.address} is not in this logbook's blob store. A clone without blobs has the records, not their files: copy the store from one that has it.`;
  return `${sizeText(b.size ?? 0)}${b.text == null ? ", not text" : ""}`;
}

/** Rows of a CSV file, for showing a result table: quoted fields as RFC 4180 writes them. */
export function csvRows(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') {
        field += '"';
        i++;
      } else if (c === '"') quoted = false;
      else field += c;
    } else if (c === '"' && field === "") quoted = true;
    else if (c === ",") {
      row.push(field);
      field = "";
    } else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
    } else field += c;
  }
  if (field !== "" || row.length) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

/** The identity a new entity of a kind asks for, as a YAML mapping to fill in: `{batch: }`. */
export function identitySkeleton(k: KindInfo): string {
  const req = k.identity?.required ?? Object.keys(k.identity?.properties ?? {});
  return `{${req.map((key) => `${key}: `).join(", ")}}`;
}

/** The entry kinds whose subjects may be an entity of `entityKind`, entities' kinds by name. */
export function entryKindsFor(kinds: KindInfo[], entityKind: string | null): KindInfo[] {
  const name = entityKind ? kindName(entityKind) : null;
  return kinds.filter((k) => k.type === "entry" && (!name || !k.subjects?.kinds?.length || k.subjects.kinds.includes(name)));
}

/** The subjects of a new entry: each ID with the kind's first role. */
export function subjectsField(ids: string[], k: KindInfo): string | null {
  if (!ids.length) return null;
  const role = k.subjects?.roles?.[0];
  return `subjects=[${ids.map((id) => (role ? `{ref: ${id}, role: ${role}}` : `{ref: ${id}}`)).join(", ")}]`;
}

/** The logbook a note is in: the deepest whose folder holds it. */
export function bookOf<B extends { dir: string }>(books: B[], path: string | null): B | null {
  if (!path) return null;
  let best: B | null = null;
  for (const b of books) {
    const inside = b.dir === "" || path === b.dir || path.startsWith(`${b.dir}/`);
    if (inside && (!best || b.dir.length > best.dir.length)) best = b;
  }
  return best;
}

/** A kind as a picker shows it: `VHH (vhh@1)`. */
export const kindLabel = (k: { kind: string; title?: string | null }) => (k.title ? `${k.title} (${k.kind})` : k.kind);

const PLAIN = /^[A-Za-z_][A-Za-z0-9_.\-/ ]*$/;
const RESERVED = /^(true|false|yes|no|on|off|null|~)$/i;

/** A value as YAML on one line (flow style), for a prompt to edit: `{chains: [{name: H}]}`.
 * Strings are bare where YAML reads them back as the same string, else quoted as JSON. */
export function flowYaml(v: unknown): string {
  if (v === null || v === undefined) return "";
  if (Array.isArray(v)) return `[${v.map(flowYaml).join(", ")}]`;
  if (typeof v === "object") {
    return `{${Object.entries(v as Record<string, unknown>)
      .map(([k, x]) => `${PLAIN.test(k) && !RESERVED.test(k) ? k : JSON.stringify(k)}: ${flowYaml(x)}`)
      .join(", ")}}`;
  }
  if (typeof v === "string") return PLAIN.test(v) && !RESERVED.test(v) && v.trim() === v ? v : JSON.stringify(v);
  return String(v);
}

// ---- Plate import (OX-165) -------------------------------------------------------------------

/** Which column of a file is what, as `logbook.import_preview` takes and gives it. */
export interface ImportMapping {
  sheet?: string;
  header?: number;
  subject?: string;
  role?: string;
  role_column?: string;
  measures: Record<string, string>;
  columns: Record<string, string>;
  ignore?: string[];
}

export interface ImportProblem {
  row: number;
  column?: string;
  whole_row: boolean;
  message: string;
}

/** What `logbook.import_preview` answers. */
export interface ImportPreview {
  kind: string;
  sheets: string[];
  sheet: string;
  header: number;
  columns: string[];
  samples: string[][];
  mapping: ImportMapping;
  targets: { value: string; label: string }[];
  roles: string[];
  subjects: { id: string; label?: string; kind: string; role?: string; rows: number }[];
  rows: { row: number; column: string; values: Record<string, unknown> }[];
  read: number;
  empty: number;
  table_rows: number;
  kept: number;
  problems: ImportProblem[];
  notes: string[];
}

/** What a column is in a mapping: `subject`, `role`, `measure:KD`, `column:well`, or "" (not
 * used). */
export function targetOf(m: ImportMapping, column: string): string {
  if (m.subject === column) return "subject";
  if (m.role_column === column) return "role";
  for (const [k, c] of Object.entries(m.measures)) if (c === column) return `measure:${k}`;
  for (const [k, c] of Object.entries(m.columns)) if (c === column) return `column:${k}`;
  return "";
}

/** The mapping with `column` as `target` ("" for not used). The column stops being anything
 * else, and a column that had the target before is left unused: either way, the core does not
 * guess a use for a column the user has set aside. */
export function withTarget(m: ImportMapping, column: string, target: string): ImportMapping {
  const n: ImportMapping = { ...m, measures: { ...m.measures }, columns: { ...m.columns }, ignore: (m.ignore ?? []).filter((c) => c !== column) };
  const setAside = (c: string | undefined) => {
    if (c && c !== column && !n.ignore!.includes(c)) n.ignore!.push(c);
  };
  if (n.subject === column) delete n.subject;
  if (n.role_column === column) delete n.role_column;
  for (const [k, c] of Object.entries(n.measures)) if (c === column) delete n.measures[k];
  for (const [k, c] of Object.entries(n.columns)) if (c === column) delete n.columns[k];
  const [what, key] = target.includes(":") ? [target.slice(0, target.indexOf(":")), target.slice(target.indexOf(":") + 1)] : [target, ""];
  if (what === "") n.ignore!.push(column);
  else if (what === "subject") {
    setAside(n.subject);
    n.subject = column;
  } else if (what === "role") {
    setAside(n.role_column);
    n.role_column = column;
    delete n.role;
  } else if (what === "measure") {
    setAside(n.measures[key]);
    n.measures[key] = column;
  } else if (what === "column") {
    setAside(n.columns[key]);
    n.columns[key] = column;
  }
  return n;
}

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** The preview in a line: `4 rows read (1 empty) · 2 subjects · 4 rows of results`. */
export function importSummary(p: ImportPreview): string {
  const read = `${count(p.read, "row")} read${p.empty ? ` (${p.empty} empty)` : ""}`;
  return [read, count(p.subjects.length, "subject"), `${count(p.table_rows, "row")} of results`].join(" · ");
}

/** A problem, where it is: `Row 7, Sample: …`, or the mapping's own. */
export function importProblemText(p: ImportProblem): string {
  if (p.row === 0) return p.message;
  return `Row ${p.row}${p.column ? `, ${p.column}` : ""}: ${p.message}`;
}

/** What the Import button does, and whether it can: nothing while the mapping is wrong, or a
 * row has a problem and its rows are not to be left out. */
export function importAction(p: ImportPreview, skip: boolean): { label: string; enabled: boolean } {
  const mapping = p.problems.some((x) => x.row === 0);
  if (mapping) return { label: "Fix the mapping first", enabled: false };
  if (p.problems.length && !skip) return { label: `${count(p.problems.length, "problem")}: leave out their rows, or fix the file`, enabled: false };
  if (!p.kept) return { label: "Nothing to import", enabled: false };
  return { label: `Make the entry, with ${count(p.kept, "row")} of results`, enabled: true };
}

/** The table's rows as the preview shows them: each subject by its label where it has one. */
export function importRowCells(p: ImportPreview, columns: string[]): string[][] {
  const names = new Map(p.subjects.map((s) => [s.id, s.label || s.id]));
  return p.rows.map((r) =>
    columns.map((c) => {
      const v = r.values[c];
      if (v === undefined || v === null) return "";
      if (c === "subject" && typeof v === "string") return names.get(v) ?? v;
      return typeof v === "string" ? v : JSON.stringify(v);
    }),
  );
}

/** The columns of the table the preview shows: the result's own first, then the rest. */
export function importColumns(p: ImportPreview): string[] {
  const first = ["subject", "measure", "value", "unit", "qualifier"];
  const all = new Set<string>();
  for (const r of p.rows) for (const k of Object.keys(r.values)) all.add(k);
  return [...first.filter((c) => all.has(c)), ...[...all].filter((c) => !first.includes(c)).sort()];
}

/** What an import made, as `logbook.import` answers. */
export interface Imported {
  id: string;
  path: string;
  problems: { severity: "error" | "warning"; message: string }[];
  blob?: string;
  rows: number;
  left_out: number[];
  source: string;
}

/** The notice after an import: `Made BLI-… with 4 rows of results; row 7 of the file left out
 * for its problems`. */
export function importNotice(w: Imported): string {
  const made = `Made ${w.id} with ${count(w.rows, "row")} of results`;
  if (!w.left_out.length) return made;
  const rows = w.left_out.length === 1 ? `row ${w.left_out[0]} of the file left out for its problems` : `rows ${w.left_out.join(", ")} of the file left out for their problems`;
  return `${made}; ${rows}`;
}

/** The entry kinds an import can make: those with a result table. */
export const importKinds = (kinds: KindInfo[]) => kinds.filter((k) => k.type === "entry" && k.results_row != null);

/** The files of a vault an import reads: CSV and TSV, and spreadsheets. */
export const importable = (path: string) => /\.(csv|tsv|txt|xlsx|xlsm|xlsb|xls|ods)$/i.test(path);
