import { createEffect, For, Show } from "solid-js";
import { getDoc } from "../docs";
import { layout } from "../layout";
import {
  closeModal,
  connected,
  cursorInfo,
  dismissNotice,
  editorTick,
  leftOpen,
  modal,
  notices,
  pendingKeys,
  rightOpen,
  vault,
  vimMode,
} from "../state";
import { currentPath, runCommand, scheduleSaveWorkspace, workspaceSnapshot } from "../actions";
import { problemCounts } from "../editor/notecheck";
import { NodeView } from "./PaneTree";
import { statusItems } from "../plugins";
import { Sidebar, SidebarIcon } from "./Sidebar";

function StatusBar() {
  const doc = () => {
    editorTick();
    const p = currentPath();
    return p ? getDoc(p) : undefined;
  };
  const mode = () => vimMode().split("-")[0];
  return (
    <div class="statusbar">
      <button
        type="button"
        class="status-side-toggle"
        classList={{ on: leftOpen() }}
        title={`${leftOpen() ? "Hide" : "Show"} the left sidebar (sidebar:toggle-left)`}
        onClick={() => void runCommand("sidebar:toggle-left")}
      >
        <SidebarIcon side="left" />
      </button>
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
      <For each={statusItems()}>
        {(item) => (
          <Show when={item.render()}>
            {(r) => (
              <button type="button" class="status-item" title={r().title} onClick={() => item.onClick?.()}>
                {r().text}
              </button>
            )}
          </Show>
        )}
      </For>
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
      <button
        type="button"
        class="status-side-toggle"
        classList={{ on: rightOpen() }}
        title={`${rightOpen() ? "Hide" : "Show"} the right sidebar (sidebar:toggle-right)`}
        onClick={() => void runCommand("sidebar:toggle-right")}
      >
        <SidebarIcon side="right" />
      </button>
    </div>
  );
}

export function App() {
  createEffect(() => scheduleSaveWorkspace(workspaceSnapshot()));
  return (
    <div class="app">
      <div class="main">
        <Sidebar side="left" />
        <div class="workspace">
          <NodeView node={layout.root} />
        </div>
        <Sidebar side="right" />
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
