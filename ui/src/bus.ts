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

export function emitFileEvent(e: OxEvent) {
  if (e.path) for (const f of [...(fileSubs.get(e.path) ?? [])]) f();
  if (e.moves) for (const [a, b] of e.moves) for (const p of [a, b]) for (const f of [...(fileSubs.get(p) ?? [])]) f();
  emitIndexChange();
}
