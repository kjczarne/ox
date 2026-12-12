// Change notifications for things rendered from the index (task and query blocks, embeds,
// panes): "the index changed" (debounced) and "this file changed".

import type { OxEvent } from "./types";

type Fn = () => void;
const indexSubs = new Set<Fn>();
const fileSubs = new Map<string, Set<Fn>>();
let timer: number | undefined;

export function onIndexChange(f: Fn): () => void {
  indexSubs.add(f);
  return () => indexSubs.delete(f);
}

export function onFileChange(path: string, f: Fn): () => void {
  let s = fileSubs.get(path);
  if (!s) fileSubs.set(path, (s = new Set()));
  s.add(f);
  return () => s!.delete(f);
}

export function emitIndexChange() {
  clearTimeout(timer);
  timer = window.setTimeout(() => {
    for (const f of [...indexSubs]) f();
  }, 250);
}

// A note's text was saved from Ox (lint on save).
const savedSubs = new Set<(path: string) => void>();

export function onSaved(f: (path: string) => void): () => void {
  savedSubs.add(f);
  return () => savedSubs.delete(f);
}

export function emitSaved(path: string) {
  for (const f of [...savedSubs]) f(path);
}

// The reference library was read again (citations redraw).
const librarySubs = new Set<Fn>();

export function onLibraryChange(f: Fn): () => void {
  librarySubs.add(f);
  return () => librarySubs.delete(f);
}

export function emitLibraryChange() {
  for (const f of [...librarySubs]) f();
}

// Terminal output and exits, by session.
const termSubs = new Map<number, (e: OxEvent) => void>();

export function onTermEvent(id: number, f: (e: OxEvent) => void): () => void {
  termSubs.set(id, f);
  return () => {
    if (termSubs.get(id) === f) termSubs.delete(id);
  };
}

export function emitTermEvent(e: OxEvent) {
  if (e.id != null) termSubs.get(e.id)?.(e);
}

export function emitFileEvent(e: OxEvent) {
  if (e.path) for (const f of [...(fileSubs.get(e.path) ?? [])]) f();
  if (e.moves) for (const [a, b] of e.moves) for (const p of [a, b]) for (const f of [...(fileSubs.get(p) ?? [])]) f();
  emitIndexChange();
}

// Agent chat turns, by run. Events that come before anyone listens (the turn starts before the
// call that started it returns) wait briefly.
const agentSubs = new Map<number, (data: any) => void>();
const agentEarly = new Map<number, any[]>();

export function onAgentEvent(run: number, f: (data: any) => void): () => void {
  agentSubs.set(run, f);
  const early = agentEarly.get(run);
  agentEarly.delete(run);
  for (const d of early ?? []) f(d);
  return () => {
    if (agentSubs.get(run) === f) agentSubs.delete(run);
  };
}

export function emitAgentEvent(e: OxEvent) {
  if (e.run == null) return;
  const f = agentSubs.get(e.run);
  if (f) return f(e.data);
  const list = agentEarly.get(e.run) ?? [];
  if (!list.length) setTimeout(() => agentEarly.delete(e.run!), 10_000);
  list.push(e.data);
  agentEarly.set(e.run, list);
}
