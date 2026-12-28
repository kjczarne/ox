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

// The progress of flashcards changed: reviews here, or another device's that synced (P24).
const flashcardSubs = new Set<Fn>();

export function onFlashcards(f: Fn): () => void {
  flashcardSubs.add(f);
  return () => flashcardSubs.delete(f);
}

export function emitFlashcards() {
  for (const f of [...flashcardSubs]) f();
}

// Tasks from sources (a GitHub project) changed, or the edits waiting to be sent did.
const sourcesSubs = new Set<(e: OxEvent) => void>();

export function onSourcesEvent(f: (e: OxEvent) => void): () => void {
  sourcesSubs.add(f);
  return () => sourcesSubs.delete(f);
}

export function emitSourcesEvent(e: OxEvent) {
  for (const f of [...sourcesSubs]) f(e);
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

const anyFile = new Set<(e: OxEvent) => void>();
/** Called for every file made, changed, moved or removed. */
export function onAnyFile(f: (e: OxEvent) => void): () => void {
  anyFile.add(f);
  return () => anyFile.delete(f);
}

export function emitFileEvent(e: OxEvent) {
  for (const f of [...anyFile]) {
    try {
      f(e);
    } catch (err) {
      console.error(err);
    }
  }
  if (e.path) for (const f of [...(fileSubs.get(e.path) ?? [])]) f();
  if (e.moves) for (const [a, b] of e.moves) for (const p of [a, b]) for (const f of [...(fileSubs.get(p) ?? [])]) f();
  emitIndexChange();
}

// Agent conversations: every change to one, numbered (agent/mod.rs in the core); and a call to
// fetch the conversation again after a reconnect or resync, when events may have been missed.
const agentSubs = new Set<(session: string, seq: number, data: any) => void>();
const agentResyncs = new Set<() => void>();

export function onAgentEvent(f: (session: string, seq: number, data: any) => void): () => void {
  agentSubs.add(f);
  return () => agentSubs.delete(f);
}

export function emitAgentEvent(e: OxEvent) {
  if (e.session == null || e.seq == null) return;
  for (const f of [...agentSubs]) f(e.session, e.seq, e.data);
}

export function onAgentResync(f: () => void): () => void {
  agentResyncs.add(f);
  return () => agentResyncs.delete(f);
}

export function emitAgentResync() {
  for (const f of [...agentResyncs]) f();
}

let markStarted: () => void;
/** Ox has started: the tabs of last time are back. What a plugin opens before that, as for a
 * notification that started Ox, would be replaced by them. */
export const started = new Promise<void>((done) => (markStarted = done));
export const emitStarted = () => markStarted();
