// The Logbook's commands (OX-161): each one asks for what it needs, has the core write the record
// (with the Logbook's own writer and rules), and opens what was written.

import { api } from "../../api";
import { emitIndexChange } from "../../bus";
import { noteEditor, notePath, openPath, openView, refusalNotice } from "../../actions";
import { toBase64 } from "../../editor/attach";
import { confirmModal, pickFolder, pickFrom, promptModal } from "../../components/modals";
import { setGraphTypes } from "../../components/Panes";
import { showPanel } from "../../sidebars";
import { notify } from "../../state";
import { barOf } from "./bar";
import { bookOf, dateShown, entryKindsFor, flowYaml, identitySkeleton, kindLabel, kindName, sealNotice, stampingNotice, subjectsField, type Bar, type Book, type KindInfo, type Pack, type Row, type Stamp, type Stamping } from "./model";
import { copyId } from "./views";

interface Written {
  id: string;
  path: string;
  problems: { severity: "error" | "warning"; message: string }[];
  blob?: string;
  /** A sealed entry's token, by `logbook.seal`. */
  stamp?: Stamp;
}

function failed(e: unknown, what: string) {
  if (refusalNotice(e)) return;
  notify(`${what}: ${(e as Error).message}`, "error", 0);
}

/** The record open in the editor, with its bar. */
async function openRecord(): Promise<{ path: string; bar: Bar } | null> {
  const path = notePath();
  if (!path) {
    notify("Open a record first", "warn");
    return null;
  }
  const bar: Bar | null = barOf(noteEditor()?.view) ?? (await api.logbook("bar", { path }).catch(() => null));
  if (!bar) {
    notify(`${path} is not a record of a logbook`, "warn");
    return null;
  }
  return { path, bar };
}

/** The logbook to write in: the open note's, the only one, or one picked. */
async function chooseBook(): Promise<Book | null> {
  const books: Book[] = await api.logbook("list");
  if (!books.length) {
    notify("No logbook in this vault yet: run “Logbook: make a folder a logbook” first", "warn");
    return null;
  }
  const here = bookOf(books, notePath());
  if (here) return here;
  if (books.length === 1) return books[0];
  const name = (b: Book) => b.dir || "/";
  const picked = await pickFrom("In which logbook?", books.map(name));
  return books.find((b) => name(b) === picked) ?? null;
}

async function kindsOf(dir: string): Promise<KindInfo[]> {
  return (await api.logbook("describe", { at: dir, json: true })).kinds;
}

async function chooseKind(title: string, kinds: KindInfo[]): Promise<KindInfo | null> {
  if (!kinds.length) {
    notify("The logbook has no kind for that: add one under .logbook/schemas/", "warn");
    return null;
  }
  if (kinds.length === 1) return kinds[0];
  const labels = kinds.map(kindLabel);
  const picked = await pickFrom(title, labels);
  return picked == null ? null : kinds[labels.indexOf(picked)];
}

/** After a write: open the record, and say what is still wrong with it. */
async function opened(w: Written, done: string) {
  await openPath(w.path);
  const errors = w.problems.filter((p) => p.severity === "error");
  if (errors.length) notify(`${done} ${w.id}; to fix: ${errors.map((p) => p.message).join("; ")}`, "warn", 0);
  else notify(`${done} ${w.id}`);
}

/** Edits not saved yet first: the core writes from the file. */
async function saveFirst(): Promise<boolean> {
  return (await noteEditor()?.doc?.save()) ?? true;
}

async function init() {
  const dir = await pickFolder("Make which folder a logbook?");
  if (dir == null) return;
  const packs: Pack[] = await api.logbook("packs");
  const none = "No kinds yet (write your own under .logbook/schemas/)";
  const labels = [...packs.map((p) => `${p.name}: ${p.description}`), none];
  const picked = await pickFrom("Start with which kinds?", labels);
  if (picked == null) return;
  const pack = packs[labels.indexOf(picked)];
  try {
    await api.logbook("init", { dir, packs: pack ? [pack.name] : [] });
    notify(`${dir || "The vault"} is a logbook${pack ? `, with the ${pack.name} kinds` : ""}. “Logbook: new entity” makes its first record.`);
  } catch (e) {
    failed(e, "Not made a logbook");
  }
}

/** The identity of a new entity, as YAML on one line: a skeleton to fill in (the cursor at its
 * first value), or a parent's to change (all of it selected). */
async function askIdentity(kind: KindInfo, start: string, fill: boolean): Promise<string | null> {
  const required = kind.identity?.required ?? [];
  const what = required.length ? `: ${required.join(", ")}` : "";
  const at = start.indexOf(": ") + 2;
  const v = await promptModal({ title: `${kindLabel(kind)}: what makes it what it is${what} (YAML; it never changes)`, value: start, select: fill && at > 1 ? [at, at] : undefined });
  return v == null ? null : v.trim();
}

async function newEntity() {
  const book = await chooseBook();
  if (!book) return;
  const kind = await chooseKind("New entity of which kind?", (await kindsOf(book.dir)).filter((k) => k.type === "entity"));
  if (!kind) return;
  const identity = await askIdentity(kind, identitySkeleton(kind), true);
  if (identity == null) return;
  const label = await promptModal({ title: "Its name (optional)", value: "" });
  if (label == null) return;
  try {
    const w: Written = await api.logbook("new", { at: book.dir, kind: kind.kind, label: label.trim() || undefined, fields: identity ? [`identity=${identity}`] : [] });
    await opened(w, "Made");
  } catch (e) {
    failed(e, "Not made");
  }
}

async function newEntry() {
  const book = await chooseBook();
  if (!book) return;
  // About the entity open, if one is.
  const path = notePath();
  const bar: Bar | null = path ? await api.logbook("bar", { path }).catch(() => null) : null;
  const about = bar?.type === "entity" && bar.logbook === book.dir ? bar : null;
  const kinds = entryKindsFor(await kindsOf(book.dir), about?.kind ?? null);
  const kind = await chooseKind(about ? `New entry about ${about.label || about.id}: which kind?` : "New entry of which kind?", kinds);
  if (!kind) return;
  // The way the last one of the kind was done, if you like (FR-14).
  const last: Row | null = await api.logbook("last", { at: book.dir, kind: kind.kind }).catch(() => null);
  const from = last && (await confirmModal(`Start from ${last.label || last.id} (${dateShown(last.date)}): its parameters and protocol?`, "Start from it")) ? last.id : undefined;
  const label = await promptModal({ title: `${kindLabel(kind)}: a title (optional)`, value: "" });
  if (label == null) return;
  const subjects = about ? subjectsField([about.id], kind) : null;
  try {
    const w: Written = await api.logbook("new", { at: book.dir, kind: kind.kind, from, label: label.trim() || undefined, fields: subjects ? [subjects] : [] });
    await opened(w, "Made the draft");
  } catch (e) {
    failed(e, "Not made");
  }
}

async function derive() {
  const r = await openRecord();
  if (!r) return;
  if (r.bar.type !== "entity") return notify("Derive from an entity: open one first", "warn");
  const kind = (await kindsOf(r.bar.logbook)).find((k) => k.kind === r.bar.kind || kindName(k.kind) === kindName(r.bar.kind));
  if (!kind) return notify(`The logbook has no kind ${r.bar.kind}`, "warn");
  const relations = kind.relations ?? [];
  const relation = relations.length > 1 ? await pickFrom(`Derived from ${r.bar.label || r.bar.id} how?`, relations) : (relations[0] ?? null);
  if (relations.length > 1 && relation == null) return;
  const identity = await askIdentity(kind, flowYaml(r.bar.identity ?? {}), false);
  if (identity == null) return;
  const label = await promptModal({ title: "Its name (optional)", value: "" });
  if (label == null) return;
  try {
    const w: Written = await api.logbook("derive", { parent: r.bar.id, relation: relation ?? undefined, label: label.trim() || undefined, fields: identity ? [`identity=${identity}`] : [] });
    await opened(w, "Derived");
  } catch (e) {
    failed(e, "Not derived");
  }
}

async function seal() {
  const r = await openRecord();
  if (!r) return;
  if (r.bar.type !== "entry") return notify("Only an entry is sealed", "warn");
  if (r.bar.status !== "draft") return notify(`${r.bar.id} is sealed already`, "warn");
  if (!(await confirmModal(`Seal ${r.bar.label || r.bar.id}? A sealed entry never changes again: a correction is a new entry that supersedes it.`, "Seal"))) return;
  if (!(await saveFirst())) return;
  try {
    const w: Written = await api.logbook("seal", { id: r.bar.id });
    const n = sealNotice(r.bar.id, w.stamp);
    notify(n.text, n.level);
  } catch (e) {
    failed(e, `Not sealed`);
  }
}

/** Ask the logbooks' timestamp authorities for the tokens of the sealed entries waiting for one
 * (OX-164): those sealed offline, or while an authority was down. */
async function timestamp() {
  try {
    const s: Stamping = await api.logbook("timestamp");
    const n = stampingNotice(s);
    notify(n.text, n.level);
    if (s.stamped.length) emitIndexChange();
  } catch (e) {
    failed(e, "Not timestamped");
  }
}

async function supersede() {
  const r = await openRecord();
  if (!r) return;
  if (r.bar.type !== "entry" || r.bar.status === "draft") return notify("A sealed entry is corrected by a new one; a draft is edited", "warn");
  const reason = await promptModal({ title: `Why does ${r.bar.id} need correcting?`, value: "" });
  if (!reason?.trim()) return;
  try {
    const w: Written = await api.logbook("supersede", { id: r.bar.id, reason: reason.trim() });
    await opened(w, "Made the correction");
  } catch (e) {
    failed(e, "Not made");
  }
}

export function chooseFile(): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.hidden = true;
    document.body.append(input);
    let done = false;
    const finish = (f: File | null) => {
      if (done) return;
      done = true;
      input.remove();
      resolve(f);
    };
    input.addEventListener("change", () => finish(input.files?.[0] ?? null));
    input.addEventListener("cancel", () => finish(null));
    input.click();
  });
}

async function attach() {
  const r = await openRecord();
  if (!r) return;
  if (r.bar.type !== "entry" || r.bar.status !== "draft") return notify("Files are attached to a draft entry", "warn");
  const file = await chooseFile();
  if (!file) return;
  const table = /\.csv$/i.test(file.name) && !r.bar.blobs?.some((b) => b.name === "results table") ? await confirmModal(`Is ${file.name} the entry's result table (one row per result)?`, "Result table") : false;
  if (!(await saveFirst())) return;
  try {
    const data = toBase64(new Uint8Array(await file.arrayBuffer()));
    const w: Written = await api.logbook("attach", { id: r.bar.id, data, name: file.name, table });
    notify(`Attached ${file.name}${table ? " as the result table" : ""} (${w.blob?.slice(0, 19)}…)`);
  } catch (e) {
    failed(e, `${file.name} not attached`);
  }
}

async function copy() {
  const r = await openRecord();
  if (r) await copyId(r.bar.id);
}

function lineage() {
  setGraphTypes("derived_from, produced_by");
  showPanel("graph");
}

export const commands = [
  { id: "logbook:init", title: "Logbook: make a folder a logbook…", run: init },
  { id: "logbook:new-entity", title: "Logbook: new entity…", run: newEntity },
  { id: "logbook:new-entry", title: "Logbook: new entry…", run: newEntry },
  { id: "logbook:derive", title: "Logbook: derive a new entity from this one…", run: derive },
  { id: "logbook:seal", title: "Logbook: seal this entry", run: seal },
  { id: "logbook:supersede", title: "Logbook: correct this sealed entry…", run: supersede },
  { id: "logbook:timestamp", title: "Logbook: timestamp the sealed entries waiting for a token", run: timestamp },
  { id: "logbook:attach", title: "Logbook: attach a file to this entry…", run: attach },
  { id: "logbook:copy-id", title: "Logbook: copy the record's ID", run: copy },
  { id: "logbook:log", title: "Logbook: show the log", run: () => void showPanel("logbook") },
  { id: "logbook:lineage", title: "Logbook: show the lineage (the graph of derived_from and produced_by)", run: lineage },
  { id: "logbook:matrix", title: "Logbook: open the matrix", run: () => openView("logbook-matrix") },
  { id: "logbook:import", title: "Logbook: import a plate export (CSV or spreadsheet)…", run: () => openView("logbook-import") },
];
