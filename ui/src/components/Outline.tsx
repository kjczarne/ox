// Outline of the active note: follows the cursor, filters by text, jumps on click or Enter.

import type { EditorState, Text } from "@codemirror/state";
import { createMemo, createSignal, For, Show } from "solid-js";
import { currentHeading, headingsOf, type OutlineHeading } from "../editor/outline";
import { rank } from "../fuzzy";
import { activeTab } from "../layout";
import { docTick, editorTick } from "../state";
import { bringNoteForward, focusActive, noteEditor } from "../actions";
import { Highlighted } from "./modals";

let cacheDoc: Text | null = null;
let cacheKind = "";
let cacheView: unknown = null;
let cacheHeadings: OutlineHeading[] = [];

/** Headings, recomputed when the note changes but not on every keystroke (docTick is
 * debounced), so typing never waits for a full parse. */
function cachedHeadings(view: unknown, state: EditorState, kind: string, fresh: boolean) {
  if (view !== cacheView || kind !== cacheKind || (fresh && state.doc !== cacheDoc)) {
    cacheView = view;
    cacheDoc = state.doc;
    cacheKind = kind;
    cacheHeadings = headingsOf(state, kind);
  }
  return cacheHeadings;
}

export function Outline() {
  const [filter, setFilter] = createSignal("");
  const [sel, setSel] = createSignal(0);
  let list!: HTMLDivElement;

  const editor = createMemo(() => {
    editorTick();
    activeTab();
    // The note's, also while the outline is in a tab of its own.
    return noteEditor();
  });
  let lastDocTick = -1;
  const headings = createMemo(() => {
    const t = docTick();
    // Cheap re-check on every editor update: a tab gets a new view when it opens another note.
    editorTick();
    activeTab();
    const ed = noteEditor();
    if (!ed?.path) return [];
    const fresh = t !== lastDocTick;
    lastDocTick = t;
    return cachedHeadings(ed.view, ed.view.state, ed.kind, fresh);
  });
  const current = createMemo(() => {
    editorTick();
    const ed = editor();
    if (!ed) return -1;
    return currentHeading(headings(), ed.view.state.selection.main.head);
  });
  const shown = createMemo(() => {
    const hs = headings();
    if (!filter().trim()) return hs.map((h, i) => ({ h, i, idx: [] as number[] }));
    return rank(
      hs.map((h, i) => ({ h, i })),
      filter(),
      (x) => x.h.text,
    ).map((r) => ({ ...r.item, idx: r.indices }));
  });
  const minLevel = createMemo(() => Math.min(6, ...headings().map((h) => h.level)));

  const jump = (h: OutlineHeading) => {
    bringNoteForward();
    editor()?.jump({ line: h.line });
    focusActive();
  };

  return (
    <div class="outline">
      <div class="tree-filter">
        <input
          placeholder="Filter headings"
          value={filter()}
          spellcheck={false}
          onInput={(e) => {
            setFilter(e.currentTarget.value);
            setSel(0);
          }}
          onKeyDown={(e) => {
            const n = shown().length;
            if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) {
              e.preventDefault();
              setSel((s) => Math.min(n - 1, s + 1));
              list.querySelector(".outline-row.sel")?.scrollIntoView({ block: "nearest" });
            } else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) {
              e.preventDefault();
              setSel((s) => Math.max(0, s - 1));
              list.querySelector(".outline-row.sel")?.scrollIntoView({ block: "nearest" });
            } else if (e.key === "Enter") {
              e.preventDefault();
              const item = shown()[sel()];
              if (item) jump(item.h);
            } else if (e.key === "Escape") {
              e.preventDefault();
              setFilter("");
              focusActive();
            }
          }}
        />
      </div>
      <div class="outline-list" ref={list}>
        <For each={shown()}>
          {(x, k) => (
            <div
              class="outline-row"
              classList={{ current: x.i === current(), sel: filter().trim() !== "" && k() === sel() }}
              style={{ "padding-left": `${10 + (x.h.level - minLevel()) * 14}px` }}
              onClick={() => jump(x.h)}
              title={x.h.text}
            >
              <Highlighted text={x.h.text} indices={x.idx} />
            </div>
          )}
        </For>
        <Show when={!headings().length}>
          <div class="sidebar-empty">{editor()?.path ? "No headings" : "No note open"}</div>
        </Show>
      </div>
    </div>
  );
}
