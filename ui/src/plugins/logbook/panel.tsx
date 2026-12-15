// The Log panel (OX-155, OX-161): for an entity, its log: the entries about it and, to a depth,
// about what was derived from it, newest first; for any other note, the notes that link to it
// from their properties (`project: "[[Alpha]]"`), as a log of the project.

import { createEffect, createSignal, on, onCleanup, Show } from "solid-js";
import { api } from "../../api";
import { notePath } from "../../actions";
import { onIndexChange } from "../../bus";
import { DEPTHS, type Bar, type LogItem, type NoteLogItem } from "./model";
import { LogList, NoteLogList } from "./views";

const DEPTH_NAMES: Record<(typeof DEPTHS)[number], string> = {
  "0": "This one",
  "1": "And its children",
  "2": "And grandchildren",
  all: "And all descended",
};

type Shown = { kind: "entity"; bar: Bar; items: LogItem[] } | { kind: "entry"; bar: Bar } | { kind: "note"; items: NoteLogItem[] } | { kind: "none" } | { kind: "error"; message: string };

export function LogPanel() {
  /** Empty: the logbook's own (`[log] depth`); for a note, the note alone. */
  const [depth, setDepth] = createSignal<string>("");
  const [kinds, setKinds] = createSignal("");
  const [drafts, setDrafts] = createSignal(true);
  const [shown, setShown] = createSignal<Shown>({ kind: "none" });
  let seq = 0;
  const load = async () => {
    const my = ++seq;
    const path = notePath();
    const out = await (async (): Promise<Shown> => {
      if (!path || !/\.md$/i.test(path)) return { kind: "none" };
      const bar: Bar | null = await api.logbook("bar", { path });
      if (bar?.type === "entry") return { kind: "entry", bar };
      if (bar) {
        const list = kinds()
          .split(",")
          .map((k) => k.trim())
          .filter(Boolean);
        const items: LogItem[] = await api.logbook("log", { id: bar.id, depth: depth() || undefined, kinds: list, drafts: drafts() });
        return { kind: "entity", bar, items };
      }
      return { kind: "note", items: await api.logbook("note_log", { path, depth: depth() || undefined }) };
    })().catch((e): Shown => ({ kind: "error", message: (e as Error).message }));
    if (my === seq) setShown(out);
  };
  createEffect(on([notePath, depth, kinds, drafts], () => void load()));
  let soon: number | undefined;
  onCleanup(
    onIndexChange(() => {
      clearTimeout(soon);
      soon = window.setTimeout(() => void load(), 250);
    }),
  );
  onCleanup(() => clearTimeout(soon));
  const s = shown;
  return (
    <div class="lb-panel pane-scroll">
      <div class="lb-panel-tools">
        <select class="lb-depth" value={depth()} title="How far down what was derived from it" onChange={(e) => setDepth(e.currentTarget.value)}>
          <option value="">As deep as the logbook says</option>
          {DEPTHS.map((d) => (
            <option value={d}>{DEPTH_NAMES[d]}</option>
          ))}
        </select>
        <Show when={s().kind === "entity"}>
          <input class="lb-kinds" placeholder="Kinds: binding_bli, qc_sec" value={kinds()} spellcheck={false} onChange={(e) => setKinds(e.currentTarget.value)} />
          <label class="lb-drafts" title="Drafts, as well as sealed entries">
            <input type="checkbox" checked={drafts()} onChange={(e) => setDrafts(e.currentTarget.checked)} /> Drafts
          </label>
        </Show>
      </div>
      {(() => {
        const v = s();
        switch (v.kind) {
          case "entity":
            return (
              <>
                <div class="sidebar-title">
                  Log of {v.bar.label || v.bar.id} · {v.items.length}
                </div>
                <LogList items={v.items} />
              </>
            );
          case "entry":
            return <div class="sidebar-empty">An entry is in the logs of its subjects: open one to see its log.</div>;
          case "note":
            return (
              <>
                <div class="sidebar-title">Linked from properties · {v.items.length}</div>
                <NoteLogList items={v.items} />
              </>
            );
          case "error":
            return <div class="sidebar-empty lb-error">{v.message}</div>;
          default:
            return <div class="sidebar-empty">No note open</div>;
        }
      })()}
    </div>
  );
}
