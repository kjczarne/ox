// File tree: keyboard first (j/k, h/l, Enter, n/N new, r rename, m move, d trash, y copy
// path, / filter), with mouse, a context menu and drag-to-move.

import { createMemo, createSignal, For, onMount, Show } from "solid-js";
import { rank } from "../fuzzy";
import { expanded, features, files, folders, notify, setExpanded } from "../state";
import { openExternal } from "../render/imagemenu";
import { endPaneDrag, setDraggingPath } from "../dnd";
import type { FileInfo } from "../types";
import { basename, currentPath, dirname, focusActive, joinPath, moveInteractive, newFolder, newNoteIn, onReveal, openPath, renameInteractive, renamePath, stem, trashPath } from "../actions";
import { Highlighted } from "./modals";
import { api } from "../api";

interface Row {
  path: string;
  name: string;
  depth: number;
  folder: boolean;
  kind?: FileInfo["kind"];
  idx?: number[];
  /** A sidecar: the note whose outputs it holds. */
  pairedWith?: string | null;
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export function FileTree() {
  const [cursor, setCursor] = createSignal<string | null>(null);
  const [filter, setFilter] = createSignal("");
  const [menu, setMenu] = createSignal<{ x: number; y: number; path: string; folder: boolean } | null>(null);
  const [dropTarget, setDropTarget] = createSignal<string | null>(null);
  let el!: HTMLDivElement;
  let filterInput!: HTMLInputElement;

  const tree = createMemo(() => {
    const children = new Map<string, { folders: string[]; files: FileInfo[] }>();
    const get = (p: string) => {
      let c = children.get(p);
      if (!c) children.set(p, (c = { folders: [], files: [] }));
      return c;
    };
    get("");
    for (const f of folders()) get(dirname(f)).folders.push(f);
    for (const f of files()) get(dirname(f.path)).files.push(f);
    for (const c of children.values()) {
      c.folders.sort((a, b) => collator.compare(basename(a), basename(b)));
      // A sidecar right after its note.
      const key = (f: FileInfo) => basename(f.paired_with ?? f.path);
      c.files.sort((a, b) => collator.compare(key(a), key(b)) || Number(!!a.paired_with) - Number(!!b.paired_with));
    }
    return children;
  });

  const rows = createMemo<Row[]>(() => {
    const q = filter().trim();
    if (q) {
      return rank(files(), q, (f) => f.path)
        .slice(0, 300)
        .map((r) => ({ path: r.item.path, name: r.item.path, depth: 0, folder: false, kind: r.item.kind, idx: r.indices }));
    }
    const out: Row[] = [];
    const open = expanded();
    const walk = (dir: string, depth: number) => {
      const c = tree().get(dir);
      if (!c) return;
      for (const f of c.folders) {
        out.push({ path: f, name: basename(f), depth, folder: true });
        if (open.has(f)) walk(f, depth + 1);
      }
      for (const f of c.files) out.push({ path: f.path, name: f.kind === "markdown" ? stem(f.path) : basename(f.path), depth, folder: false, kind: f.kind, pairedWith: f.paired_with });
    };
    walk("", 0);
    return out;
  });

  const toggle = (p: string, open?: boolean) =>
    setExpanded((s) => {
      const n = new Set(s);
      if (open ?? !n.has(p)) n.add(p);
      else n.delete(p);
      return n;
    });

  const scrollToCursor = () => requestAnimationFrame(() => el.querySelector(".tree-row.cursor")?.scrollIntoView({ block: "nearest" }));

  onMount(() =>
    onReveal((path) => {
      setFilter("");
      const parts = path.split("/");
      setExpanded((s) => {
        const n = new Set(s);
        for (let i = 1; i < parts.length; i++) n.add(parts.slice(0, i).join("/"));
        return n;
      });
      setCursor(path);
      scrollToCursor();
      el.focus();
    }),
  );

  const activate = (r: Row, mode: "current" | "tab" | "split-right" = "current") => {
    if (r.folder) toggle(r.path);
    // A sidecar opens its note: that is where its outputs are made and shown.
    else void openPath(r.pairedWith ?? r.path, { mode });
  };
  const pairedWith = (path: string) => files().find((f) => f.path === path)?.paired_with ?? null;

  const folderOf = (r: Row | undefined) => (!r ? "" : r.folder ? r.path : dirname(r.path));

  let lastG = 0;
  const onKey = (e: KeyboardEvent) => {
    if (e.target === filterInput) {
      if (e.key === "Escape") {
        setFilter("");
        el.focus();
      } else if (e.key === "ArrowDown" || e.key === "Enter") {
        e.preventDefault();
        setCursor(rows()[0]?.path ?? null);
        if (e.key === "Enter" && rows()[0]) activate(rows()[0]);
        else el.focus();
      }
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) {
      if (e.key === "Enter") {
        const r = rows().find((x) => x.path === cursor());
        if (r) activate(r, e.altKey ? "split-right" : "tab");
        e.preventDefault();
      }
      return;
    }
    const list = rows();
    let i = list.findIndex((r) => r.path === cursor());
    const r = list[i];
    const go = (n: number) => {
      i = Math.max(0, Math.min(list.length - 1, n));
      setCursor(list[i]?.path ?? null);
      scrollToCursor();
    };
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    switch (e.key) {
      case "j":
      case "ArrowDown":
        handled();
        go(i + 1);
        break;
      case "k":
      case "ArrowUp":
        handled();
        go(i - 1);
        break;
      case "g":
        handled();
        if (Date.now() - lastG < 500) go(0);
        lastG = Date.now();
        break;
      case "G":
        handled();
        go(list.length - 1);
        break;
      case "l":
      case "ArrowRight":
        handled();
        if (r?.folder) {
          if (!expanded().has(r.path)) toggle(r.path, true);
          else go(i + 1);
        } else if (r) activate(r);
        break;
      case "h":
      case "ArrowLeft":
        handled();
        if (r?.folder && expanded().has(r.path)) toggle(r.path, false);
        else if (r) {
          const parent = dirname(r.path);
          if (parent) setCursor(parent);
          scrollToCursor();
        }
        break;
      case "Enter":
      case "o":
        handled();
        if (r) activate(r);
        break;
      case "s":
        handled();
        if (r && !r.folder) activate(r, "split-right");
        break;
      case "t":
        handled();
        if (r && !r.folder) activate(r, "tab");
        break;
      case "n":
        handled();
        void newNoteIn(folderOf(r));
        break;
      case "N":
        handled();
        void newFolder(folderOf(r));
        break;
      case "r":
      case "F2":
        handled();
        if (r) void renameInteractive(r.path);
        break;
      case "m":
        handled();
        if (r) void moveInteractive(r.path);
        break;
      case "d":
      case "Delete":
        handled();
        if (r) void trashPath(r.path);
        break;
      case "y":
        handled();
        if (r) navigator.clipboard.writeText(r.path).then(() => notify(`Copied ${r.path}`));
        break;
      case "/":
        handled();
        filterInput.focus();
        break;
      case "Escape":
        handled();
        focusActive();
        break;
    }
  };

  const onDrop = async (e: DragEvent, folder: string) => {
    e.preventDefault();
    setDropTarget(null);
    const src = e.dataTransfer?.getData("text/x-ox-path");
    if (!src || src === folder || folder.startsWith(src + "/")) return;
    if (dirname(src) === folder) return;
    await renamePath(src, joinPath(folder, basename(src)));
  };

  // The menu's file is read before the menu closes: once it is closed, Solid refuses reads of
  // the accessors inside it (a "stale read"), which silently stopped every item.
  const menuAction = (fn: (m: { path: string; folder: boolean }) => unknown) => () => {
    const m = menu();
    setMenu(null);
    if (m) void fn(m);
  };

  return (
    <div
      class="filetree"
      ref={el}
      tabIndex={0}
      onKeyDown={onKey}
      onFocus={() => {
        if (!cursor()) setCursor(currentPath() ?? rows()[0]?.path ?? null);
      }}
      onDragOver={(e) => {
        e.preventDefault();
        if (e.target === el) setDropTarget("");
      }}
      onDrop={(e) => e.target === el && onDrop(e, "")}
      onClick={() => setMenu(null)}
    >
      <div class="tree-filter">
        <input ref={filterInput} placeholder="Filter files  /" value={filter()} spellcheck={false} onInput={(e) => setFilter(e.currentTarget.value)} />
      </div>
      <For each={rows()}>
        {(r) => (
          <div
            class="tree-row"
            classList={{ folder: r.folder, cursor: cursor() === r.path, current: currentPath() === r.path, drop: dropTarget() === r.path, [`kind-${r.kind}`]: !!r.kind, sidecar: !!r.pairedWith }}
            style={{ "padding-left": `${8 + r.depth * 14}px` }}
            title={r.pairedWith ? `The outputs of ${basename(r.pairedWith)}, kept by Ox. Click to open the note.` : undefined}
            draggable={true}
            onDragStart={(e) => {
              e.dataTransfer?.setData("text/x-ox-path", r.path);
              // Files (not folders) can also be dropped on a pane to open them there.
              if (!r.folder) setDraggingPath(r.path);
            }}
            onDragEnd={() => endPaneDrag()}
            onDragOver={(e) => {
              e.preventDefault();
              e.stopPropagation();
              setDropTarget(r.folder ? r.path : dirname(r.path));
            }}
            onDrop={(e) => {
              e.stopPropagation();
              void onDrop(e, r.folder ? r.path : dirname(r.path));
            }}
            onMouseDown={(e) => {
              setCursor(r.path);
              if (e.button === 1 && !r.folder) {
                e.preventDefault();
                activate(r, "tab");
              }
            }}
            onClick={(e) => activate(r, e.ctrlKey || e.metaKey ? "tab" : "current")}
            onContextMenu={(e) => {
              e.preventDefault();
              setCursor(r.path);
              setMenu({ x: e.clientX, y: e.clientY, path: r.path, folder: r.folder });
            }}
          >
            <span class="tree-icon" classList={{ "tree-sidecar-icon": !!r.pairedWith }}>{r.folder ? (expanded().has(r.path) ? "▾" : "▸") : r.pairedWith ? "↳" : ""}</span>
            <span class="tree-name">
              <Highlighted text={r.name} indices={r.idx} />
            </span>
            <Show when={r.kind && r.kind !== "markdown"}>
              <span class="tree-ext">{r.path.split(".").pop()}</span>
            </Show>
          </div>
        )}
      </For>
      <Show when={menu()}>
        {(m) => (
          <div class="context-menu" style={{ left: `${m().x}px`, top: `${m().y}px` }} onMouseDown={(e) => e.stopPropagation()}>
            <Show when={pairedWith(m().path)}>
              {(note) => (
                <>
                  <button onClick={menuAction((x) => openPath(pairedWith(x.path) ?? x.path, { mode: "current" }))}>Open {stem(note())}</button>
                  <button onClick={menuAction((x) => openPath(x.path, { mode: "tab" }))}>Show the notebook (read-only)</button>
                  <button
                    onClick={menuAction((x) =>
                      api
                        .notebookUnpair(x.path)
                        .then(() => notify(`${basename(x.path)} is a notebook of its own now`))
                        .catch((e) => notify(String(e?.message ?? e), "error")),
                    )}
                  >
                    Make it a notebook of its own
                  </button>
                </>
              )}
            </Show>
            <Show when={!m().folder && !pairedWith(m().path)}>
              <button onClick={menuAction((x) => openPath(x.path, { mode: "tab" }))}>Open in new tab</button>
              <button onClick={menuAction((x) => openPath(x.path, { mode: "split-right" }))}>Open in split</button>
            </Show>
            <Show when={!m().folder && features().open_external}>
              <button onClick={menuAction((x) => void openExternal(x.path))}>Open with default app</button>
            </Show>
            <button onClick={menuAction((x) => newNoteIn(x.folder ? x.path : dirname(x.path)))}>New note here</button>
            <button onClick={menuAction((x) => newFolder(x.folder ? x.path : dirname(x.path)))}>New folder here</button>
            <button onClick={menuAction((x) => renameInteractive(x.path))}>Rename…</button>
            <button onClick={menuAction((x) => moveInteractive(x.path))}>Move to…</button>
            <button onClick={menuAction((x) => navigator.clipboard.writeText(x.path))}>Copy path</button>
            <button class="danger" onClick={menuAction((x) => trashPath(x.path))}>
              Move to trash
            </button>
          </div>
        )}
      </Show>
    </div>
  );
}
