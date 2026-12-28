// Checks and hints for a note (OX-32 to OX-34): inline diagnostics from the core (YAML, dates,
// tags, schema), completion for tags and for frontmatter keys and values from the note's
// schema, hover docs for frontmatter keys, and inserting a schema's required keys.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import { forceLinting, linter, type Diagnostic as CmDiagnostic } from "@codemirror/lint";
import type { EditorState, Extension } from "@codemirror/state";
import { EditorView, hoverTooltip, ViewPlugin } from "@codemirror/view";
import { createSignal } from "solid-js";
import { api } from "../api";
import type { LintResult, TagCount, TagRegistryInfo } from "../types";
import type { PathOf } from "./complete";
import { metaBlockAt } from "./metablock";
import { applyProtection, protection } from "./protect";

// ---------------------------------------------------------------------------------------------
// Shared state: the last check of each note, schemas, tags

const lastLint = new Map<string, LintResult>();
const schemaCache = new Map<string, Promise<any>>();
/** Problems per note path, for the status bar. */
export const [problemCounts, setProblemCounts] = createSignal<Record<string, { errors: number; warnings: number }>>({});

export function schemaJson(id: string): Promise<any> {
  let p = schemaCache.get(id);
  if (!p) {
    p = api.schema(id).then((r) => r.schema).catch(() => null);
    schemaCache.set(id, p);
  }
  return p;
}

let tagCache: { at: number; registry: TagRegistryInfo | null; counts: TagCount[] } = { at: 0, registry: null, counts: [] };
async function tagData() {
  if (Date.now() - tagCache.at > 15_000) {
    const [registry, counts] = await Promise.all([api.tagRegistry().catch(() => null), api.tags().catch(() => [] as TagCount[])]);
    tagCache = { at: Date.now(), registry, counts };
  }
  return tagCache;
}

const views = new Set<EditorView>();

/** Re-check open notes and forget cached schemas and tags (after `.ox/tags.yaml`, a schema or
 * the configuration changed). */
export function refreshNoteChecks() {
  schemaCache.clear();
  tagCache.at = 0;
  for (const v of views) forceLinting(v);
}

/** The schema (JSON) the note was last checked against. */
export async function schemaForPath(path: string): Promise<{ id: string; schema: any } | null> {
  const id = lastLint.get(path)?.schema?.id;
  if (!id) return null;
  const schema = await schemaJson(id);
  return schema ? { id, schema } : null;
}

// ---------------------------------------------------------------------------------------------
// Diagnostics

/** Fixes for problems a plugin knows about, by the problem's source: buttons in its tooltip. */
type Fixes = (d: LintResult["diagnostics"][number]) => { name: string; apply(view: EditorView, from: number): void }[];
const fixes = new Map<string, Fixes>();
export function registerFixes(source: string, f: Fixes): () => void {
  fixes.set(source, f);
  return () => fixes.delete(source);
}

function toCm(state: EditorState, r: LintResult): CmDiagnostic[] {
  const doc = state.doc;
  const pos = (line: number, col: number) => {
    const l = doc.line(Math.min(doc.lines, Math.max(1, line + 1)));
    return l.from + Math.min(col, l.length);
  };
  return r.diagnostics.map((d) => {
    const from = pos(d.line, d.col);
    let to = pos(d.end_line, d.end_col);
    if (to <= from) to = Math.min(doc.lineAt(from).to, from + 1);
    const source = d.source === "schema" && r.schema ? `schema ${r.schema.id}` : d.code ? `${d.source} ${d.code}` : d.source;
    return { from, to, severity: d.severity, message: d.message, source, actions: fixes.get(d.source)?.(d) };
  });
}

function lintSource(pathOf: PathOf) {
  return async (view: EditorView): Promise<CmDiagnostic[]> => {
    const path = pathOf(view);
    if (!path) return [];
    const text = view.state.doc.toString();
    try {
      const r = await api.lint(path, text);
      if (view.state.doc.toString() !== text) return []; // a newer check follows
      lastLint.set(path, r);
      applyProtection(view, path, r);
      const errors = r.diagnostics.filter((d) => d.severity === "error").length;
      setProblemCounts((c) => ({ ...c, [path]: { errors, warnings: r.diagnostics.length - errors } }));
      return toCm(view.state, r);
    } catch {
      return [];
    }
  };
}

// ---------------------------------------------------------------------------------------------
// Frontmatter structure

interface FmPos {
  /** Line numbers (1-based) of the opening and closing `---`. */
  open: number;
  close: number;
}

function frontmatterOf(state: EditorState): FmPos | null {
  const doc = state.doc;
  if (doc.lines < 2 || doc.line(1).text.trim() !== "---") return null;
  for (let n = 2; n <= Math.min(doc.lines, 400); n++) {
    const t = doc.line(n).text.trim();
    if (t === "---" || t === "...") return { open: 1, close: n };
  }
  return null;
}

/** The metadata a line is in: the note's frontmatter, or its section's `meta` block (P26), with
 * the schema that block names. */
function metadataAt(state: EditorState, lineNo: number): (FmPos & { section?: { kind: string | null } }) | null {
  const doc = state.doc;
  const fm = frontmatterOf(state);
  if (fm && lineNo <= fm.close) return lineNo > fm.open && lineNo < fm.close ? fm : null;
  const b = metaBlockAt((n) => doc.line(n + 1).text, doc.lines, lineNo - 1);
  if (!b || lineNo - 1 <= b.open || lineNo - 1 >= b.close) return null;
  let kind: string | null = null;
  for (let n = b.open + 2; n <= b.close; n++) kind ??= /^kind\s*:\s*["']?([\w./-]+)/.exec(doc.line(n).text)?.[1] ?? null;
  return { open: b.open + 1, close: b.close + 1, section: { kind } };
}

async function schemaFor(path: string | null, at: { section?: { kind: string | null } }): Promise<{ id: string; schema: any } | null> {
  if (!at.section) return path ? await schemaForPath(path) : null;
  const id = at.section.kind;
  const schema = id ? await schemaJson(id) : null;
  return schema ? { id: id!, schema } : null;
}

/** Keys offered in a section's block besides its schema's: those the calendar reads (P25). */
const SECTION_KEYS: [string, string][] = [
  ["startTime", "14:00"],
  ["endTime", "15:00"],
  ["date", "the day, if not the note's"],
  ["endDate", "the last day"],
  ["allDay", "true"],
  ["event", "the meeting these notes are for"],
  ["remind", "start-15m"],
  ["color", ""],
];

/** The top-level key a frontmatter line belongs to (the line itself, or the key above a list). */
function keyAbove(state: EditorState, lineNo: number, fm: FmPos): string | null {
  for (let n = lineNo; n > fm.open; n--) {
    const t = state.doc.line(n).text;
    const m = /^([A-Za-z_][\w-]*)\s*:/.exec(t);
    if (m) return m[1];
    if (n < lineNo && /^\S/.test(t)) return null;
  }
  return null;
}

function resolveRef(root: any, s: any, depth = 0): any {
  if (!s || typeof s !== "object" || depth > 8) return s;
  if (typeof s.$ref === "string" && s.$ref.startsWith("#/")) {
    let node = root;
    for (const part of s.$ref.slice(2).split("/")) node = node?.[part.replace(/~1/g, "/").replace(/~0/g, "~")];
    return resolveRef(root, { ...node, ...s, $ref: undefined }, depth + 1);
  }
  return s;
}

/** Properties of an object schema, merging `allOf`. */
export function schemaProps(root: any): Record<string, any> {
  const out: Record<string, any> = {};
  const add = (s: any) => {
    s = resolveRef(root, s);
    if (!s || typeof s !== "object") return;
    for (const [k, v] of Object.entries(s.properties ?? {})) out[k] = resolveRef(root, v);
    for (const sub of s.allOf ?? []) add(sub);
  };
  add(root);
  return out;
}

export function schemaRequired(root: any): string[] {
  const out = new Set<string>();
  const add = (s: any) => {
    s = resolveRef(root, s);
    for (const k of s?.required ?? []) out.add(k);
    for (const sub of s?.allOf ?? []) add(sub);
  };
  add(root);
  return [...out];
}

function typeLabel(p: any): string {
  if (!p) return "";
  if (p.enum) return p.enum.map((x: unknown) => JSON.stringify(x)).join(" | ");
  if (p.const !== undefined) return JSON.stringify(p.const);
  const t = Array.isArray(p.type) ? p.type.join(" | ") : p.type;
  if (t === "array" && p.items) return `array of ${typeLabel(resolveRef({}, p.items)) || "items"}`;
  return [t, p.format].filter(Boolean).join(", ");
}

function valueChoices(p: any): unknown[] {
  if (!p) return [];
  if (p.enum) return p.enum;
  if (p.const !== undefined) return [p.const];
  const t = Array.isArray(p.type) ? p.type : [p.type];
  if (t.includes("boolean")) return [true, false];
  if (p.examples) return p.examples;
  return [];
}

function yamlScalar(v: unknown): string {
  if (typeof v === "string") return /^[\w./@+-][\w ./@+-]*$/.test(v) && !/^(true|false|null|yes|no|~)$/i.test(v) && !/^\d/.test(v) ? v : JSON.stringify(v);
  return JSON.stringify(v);
}

// ---------------------------------------------------------------------------------------------
// Completion

function inCode(state: EditorState, pos: number): boolean {
  let node: any = syntaxTree(state).resolveInner(pos, -1);
  for (; node; node = node.parent) if (/Code|Comment/.test(node.name)) return true;
  return false;
}

async function tagOptions(withHash: boolean): Promise<Completion[]> {
  const { registry, counts } = await tagData();
  const seen = new Set<string>();
  const out: Completion[] = [];
  for (const t of registry?.tags ?? []) {
    const key = t.tag.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const n = counts.find((c) => c.tag.toLowerCase() === key)?.count;
    out.push({ label: (withHash ? "#" : "") + t.tag, detail: n ? `${n}` : "registered", info: t.description || undefined, boost: 50, type: "keyword" });
  }
  for (const c of [...counts].sort((a, b) => b.count - a.count)) {
    const key = c.tag.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const undeclared = registry?.present && !registry.namespaces.includes(key.split("/")[0]);
    out.push({ label: (withHash ? "#" : "") + c.tag, detail: `${c.count}${undeclared ? " · not in registry" : ""}`, boost: undeclared ? -50 : Math.min(30, Math.log2(c.count + 1) * 4) });
  }
  return out;
}

export function noteCompletionSource(pathOf: PathOf) {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    const state = ctx.state;
    const line = state.doc.lineAt(ctx.pos);
    const before = line.text.slice(0, ctx.pos - line.from);
    const fm = metadataAt(state, line.number);

    if (!fm) {
      // #tags in the body
      const m = /(?:^|[\s(,;])(#[\p{L}\p{N}_\-/]*)$/u.exec(before);
      // A lone "#" may be a heading being typed: wait for a letter unless asked.
      if (!m || (m[1] === "#" && !ctx.explicit) || inCode(state, ctx.pos)) return null;
      const from = ctx.pos - m[1].length;
      const options = await tagOptions(true);
      return ctx.aborted ? null : { from, options, validFor: /^#[\p{L}\p{N}_\-/]*$/u };
    }

    const sch = await schemaFor(pathOf(ctx.view!) ?? null, fm);
    const props = sch ? schemaProps(sch.schema) : {};

    // A key at the start of a line
    const keyM = /^([A-Za-z_][\w-]*)?$/.exec(before);
    if (keyM && (keyM[1] || ctx.explicit)) {
      const present = new Set<string>();
      for (let n = fm!.open + 1; n < fm!.close; n++) {
        const k = /^([A-Za-z_][\w-]*)\s*:/.exec(state.doc.line(n).text);
        if (k && n !== line.number) present.add(k[1]);
      }
      const required = new Set(sch ? schemaRequired(sch.schema) : []);
      const options: Completion[] = Object.entries(props)
        .filter(([k]) => !present.has(k))
        .map(([k, p]) => ({
          label: k,
          detail: `${required.has(k) ? "required · " : ""}${typeLabel(p)}`,
          info: p?.description,
          apply: `${k}: `,
          boost: required.has(k) ? 20 : 0,
          type: "property",
        }));
      if (fm.section) for (const [k, detail] of SECTION_KEYS) if (!present.has(k) && !props[k]) options.push({ label: k, detail, apply: `${k}: `, type: "property" });
      for (const k of fm.section ? ["tags", "kind"] : ["tags", "aliases", "kind"]) if (!present.has(k) && !props[k]) options.push({ label: k, apply: `${k}: `, type: "property", boost: -10 });
      return { from: line.from, options, validFor: /^[\w-]*$/ };
    }

    // A value after `key: `
    const valM = /^([A-Za-z_][\w-]*)\s*:\s*(\[?[^,\]]*,\s*)*([^\s,\[\]]*)$/.exec(before);
    const itemM = /^\s+-\s*(\S*)$/.exec(before);
    const key = valM ? valM[1] : itemM ? keyAbove(state, line.number, fm!) : null;
    if (!key) return null;
    const word = (valM ? valM[3] : itemM![1]) ?? "";
    const from = ctx.pos - word.length;
    if (key === "tags" || key === "tag") return { from, options: await tagOptions(false), validFor: /^[\p{L}\p{N}_\-/]*$/u };
    if (key === "kind") {
      const schemas = await fetchSchemaIds();
      return { from, options: schemas.map((id) => ({ label: id, type: "constant" })) };
    }
    let p = props[key];
    if (itemM && p?.items) p = resolveRef(sch!.schema, p.items);
    const choices = valueChoices(p);
    if (!choices.length) return null;
    return { from, options: choices.map((v) => ({ label: yamlScalar(v), type: "constant" })) };
  };
}

let schemaIds: { at: number; ids: string[] } = { at: 0, ids: [] };
async function fetchSchemaIds(): Promise<string[]> {
  if (Date.now() - schemaIds.at > 15_000) {
    const { call } = await import("../api");
    const r = await call("schema.list").catch(() => ({ schemas: [] }));
    schemaIds = { at: Date.now(), ids: r.schemas.map((s: any) => s.id) };
  }
  return schemaIds.ids;
}

// ---------------------------------------------------------------------------------------------
// Hover docs for frontmatter keys

function keyHover(pathOf: PathOf) {
  return hoverTooltip(async (view, pos) => {
    const line = view.state.doc.lineAt(pos);
    const fm = metadataAt(view.state, line.number);
    if (!fm) return null;
    const m = /^([A-Za-z_][\w-]*)\s*:/.exec(line.text);
    if (!m || pos > line.from + m[1].length) return null;
    const sch = await schemaFor(pathOf(view) ?? null, fm);
    if (!sch) return null;
    const p = schemaProps(sch.schema)[m[1]];
    if (!p) return null;
    const required = schemaRequired(sch.schema).includes(m[1]);
    return {
      pos: line.from,
      end: line.from + m[1].length,
      above: true,
      create: () => {
        const dom = document.createElement("div");
        dom.className = "cm-ox-schema-hover";
        const head = document.createElement("div");
        head.className = "cm-ox-schema-head";
        head.textContent = `${m[1]}${required ? " (required)" : ""} · ${typeLabel(p) || "any"}`;
        dom.append(head);
        if (p.description) {
          const d = document.createElement("div");
          d.textContent = p.description;
          dom.append(d);
        }
        if (p.default !== undefined) {
          const d = document.createElement("div");
          d.className = "cm-ox-schema-meta";
          d.textContent = `Default: ${JSON.stringify(p.default)}`;
          dom.append(d);
        }
        const src = document.createElement("div");
        src.className = "cm-ox-schema-meta";
        src.textContent = `Schema ${sch.id}`;
        dom.append(src);
        return { dom };
      },
    };
  });
}

// ---------------------------------------------------------------------------------------------
// Insert required keys

function placeholder(p: any): string {
  if (p?.default !== undefined) return ` ${typeof p.default === "string" ? yamlScalar(p.default) : JSON.stringify(p.default)}`;
  const t = Array.isArray(p?.type) ? p.type[0] : p?.type;
  if (t === "array") return " []";
  return "";
}

/** Add the note's missing required frontmatter keys (with defaults where the schema has them).
 * Returns how many were added, or an explanation. */
export async function insertRequiredKeys(view: EditorView, path: string): Promise<string> {
  const r = await api.lint(path, view.state.doc.toString());
  lastLint.set(path, r);
  if (!r.schema) return "This note has no schema (set `kind`, or add a rule in .ox/config.toml).";
  const schema = await schemaJson(r.schema.id);
  if (!schema) return `Schema ${r.schema.id} could not be read.`;
  const props = schemaProps(schema);
  const present = new Set(Object.keys(r.frontmatter ?? {}));
  const missing = schemaRequired(schema).filter((k) => !present.has(k));
  if (!missing.length) return `All required keys of ${r.schema.id} are present.`;
  const lines = missing.map((k) => `${k}:${placeholder(props[k])}`);
  const fm = frontmatterOf(view.state);
  let at: number;
  let insert: string;
  if (fm) {
    at = view.state.doc.line(fm.close).from;
    insert = lines.join("\n") + "\n";
  } else {
    at = 0;
    insert = `---\n${lines.join("\n")}\n---\n`;
  }
  const firstKeyEnd = at + (fm ? 0 : 4) + lines[0].length;
  view.dispatch({ changes: { from: at, insert }, selection: { anchor: firstKeyEnd }, scrollIntoView: true });
  view.focus();
  return `Added ${missing.length} required key${missing.length === 1 ? "" : "s"} from ${r.schema.id}: ${missing.join(", ")}`;
}

// ---------------------------------------------------------------------------------------------

/** Keeps the set of checked views, for `refreshNoteChecks`. */
const tracker = ViewPlugin.define((view) => {
  views.add(view);
  return { destroy: () => void views.delete(view) };
});

export function noteChecks(pathOf: PathOf): Extension {
  return [linter(lintSource(pathOf), { delay: 400 }), keyHover(pathOf), tracker, protection];
}
