import { createEffect, For, Match, Show, Switch } from "solid-js";
import { getDoc } from "../docs";
import { layout } from "../layout";
import {
  closeModal,
  connected,
  cursorInfo,
  dismissNotice,
  editorTick,
  leftOpen,
  leftTab,
  rightTab,
  setLeftTab,
  setRightTab,
  leftWidth,
  modal,
  notices,
  pendingKeys,
  rightOpen,
  rightWidth,
  setLeftWidth,
  setRightWidth,
  vault,
  vimMode,
} from "../state";
import { currentPath, runCommand, scheduleSaveWorkspace, workspaceSnapshot } from "../actions";
import { problemCounts } from "../editor/notecheck";
import { FileTree } from "./FileTree";
import { Outline } from "./Outline";
import { BacklinksPane, GraphPane, SearchPane, TagsPane } from "./Panes";
import { NodeView } from "./PaneTree";

function SideResizer(props: { side: "left" | "right" }) {
  const onDown = (e: MouseEvent) => {
    e.preventDefault();
    const start = e.clientX;
    const w0 = props.side === "left" ? leftWidth() : rightWidth();
    document.body.classList.add("resizing-col");
    const move = (ev: MouseEvent) => {
      const d = ev.clientX - start;
      const w = Math.max(160, Math.min(600, props.side === "left" ? w0 + d : w0 - d));
      (props.side === "left" ? setLeftWidth : setRightWidth)(w);
    };
    const up = () => {
      document.body.classList.remove("resizing-col");
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return <div class="side-resizer" onMouseDown={onDown} />;
}

function StatusBar() {
  const doc = () => {
    editorTick();
    const p = currentPath();
    return p ? getDoc(p) : undefined;
  };
  const mode = () => vimMode().split("-")[0];
  return (
    <div class="statusbar">
      <span class={`vim-mode ${mode()}`}>{mode().toUpperCase()}</span>
      <Show when={pendingKeys()}>
        <span class="pending">{pendingKeys()} …</span>
      </Show>
      <Show when={!connected()}>
        <span class="status-warn">Disconnected from ox, reconnecting…</span>
      </Show>
      <span class="spacer" />
      <Show when={(currentPath() && problemCounts()[currentPath()!]) || undefined}>
        {(c) => (
          <Show when={c().errors + c().warnings > 0}>
            <button class="status-problems" title="Problems in this note (frontmatter, schema, tags)" onClick={() => void runCommand("problems:note")}>
              <Show when={c().errors}>
                <span class="err">● {c().errors}</span>
              </Show>
              <Show when={c().warnings}>
                <span class="warn">▲ {c().warnings}</span>
              </Show>
            </button>
          </Show>
        )}
      </Show>
      <Show when={currentPath()}>
        <span class="status-path">{currentPath()}</span>
        <span class="status-save" classList={{ dirty: !!doc()?.dirty(), conflict: !!doc()?.conflict() }}>
          {doc()?.conflict() ? "conflict" : doc()?.dirty() ? "unsaved" : "saved"}
        </span>
      </Show>
      <Show when={cursorInfo()}>
        {(c) => (
          <>
            <span>
              {c().line}:{c().col}
            </span>
            <span>{c().words.toLocaleString()} words</span>
          </>
        )}
      </Show>
      <span class="status-vault">{vault()?.name}</span>
    </div>
  );
}

export function App() {
  createEffect(() => scheduleSaveWorkspace(workspaceSnapshot()));
  return (
    <div class="app">
      <div class="main">
        <Show when={leftOpen()}>
          <aside class="sidebar left" style={{ width: `${leftWidth()}px` }}>
            <div class="side-tabs">
              <button classList={{ on: leftTab() === "files" }} onClick={() => setLeftTab("files")}>
                Files
              </button>
              <button classList={{ on: leftTab() === "search" }} onClick={() => setLeftTab("search")}>
                Search
              </button>
            </div>
            <Show when={leftTab() === "files"} fallback={<SearchPane />}>
              <FileTree />
            </Show>
          </aside>
          <SideResizer side="left" />
        </Show>
        <div class="workspace">
          <NodeView node={layout.root} />
        </div>
        <Show when={rightOpen()}>
          <SideResizer side="right" />
          <aside class="sidebar right" style={{ width: `${rightWidth()}px` }}>
            <div class="side-tabs">
              <For each={["outline", "backlinks", "graph", "tags"] as const}>
                {(t) => (
                  <button classList={{ on: rightTab() === t }} onClick={() => setRightTab(t)}>
                    {t[0].toUpperCase() + t.slice(1)}
                  </button>
                )}
              </For>
            </div>
            <Switch>
              <Match when={rightTab() === "outline"}>
                <Outline />
              </Match>
              <Match when={rightTab() === "backlinks"}>
                <BacklinksPane />
              </Match>
              <Match when={rightTab() === "graph"}>
                <GraphPane />
              </Match>
              <Match when={rightTab() === "tags"}>
                <TagsPane />
              </Match>
            </Switch>
          </aside>
        </Show>
      </div>
      <StatusBar />
      <Show when={modal()} keyed>
        {(m) => (
          <div class="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && closeModal()}>
            <div class={`modal ${m.cls ?? ""}`}>{m.render()}</div>
          </div>
        )}
      </Show>
      <div class="notices">
        <For each={notices()}>
          {(n) => (
            <div class={`notice ${n.kind}`} classList={{ "has-action": !!n.action }} onClick={() => dismissNotice(n.id)}>
              <span class="notice-text">{n.text}</span>
              <Show when={n.action}>
                {(a) => (
                  <button
                    class="btn small"
                    onClick={(e) => {
                      e.stopPropagation();
                      dismissNotice(n.id);
                      a().run();
                    }}
                  >
                    {a().label}
                  </button>
                )}
              </Show>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
