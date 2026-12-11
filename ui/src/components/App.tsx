import { createEffect, For, Show } from "solid-js";
import { getDoc } from "../docs";
import { layout, panelOf, zoomedLeafId } from "../layout";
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
  setLeftOpen,
  setRightOpen,
  vault,
  vimMode,
} from "../state";
import { narrow } from "../screen";
import { currentPath, runCommand, scheduleSaveWorkspace, workspaceSnapshot } from "../actions";
import { problemCounts } from "../editor/notecheck";
import { NodeView } from "./PaneTree";
import { StatusItems, statusAttention } from "./StatusItems";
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
      <StatusItems />
      {/* A panel's tab has no file to show. */}
      <Show when={currentPath() && !panelOf(currentPath())}>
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

/** A phone's bar along the bottom: the sidebars as drawers, and the ways to a note. */
function PhoneBar() {
  const doc = () => {
    editorTick();
    const p = currentPath();
    return p ? getDoc(p) : undefined;
  };
  const icon = (d: string) => (
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
      <path d={d} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  );
  const button = (label: string, command: string, path: string, on = false, run: () => void = () => void runCommand(command), mark = false) => (
    <button type="button" class="phone-btn" classList={{ on }} aria-label={label} onClick={run}>
      {icon(path)}
      <span class="phone-label">{label}</span>
      <Show when={mark}>
        <span class="phone-mark" title="A status item at the foot of the drawer asks for attention" />
      </Show>
    </button>
  );
  return (
    <nav class="phonebar" classList={{ dirty: !!doc()?.dirty(), conflict: !!doc()?.conflict() }}>
      {/* The file tree, whichever panel its drawer showed last; again, the drawer closes. */}
      {/* Marked when a plugin's status item (shown at the foot of that drawer) asks for attention. */}
      {button("Files", "filetree:focus", "M3 6.5h6l2 2h10v10H3z", leftOpen(), () => (leftOpen() ? setLeftOpen(false) : void runCommand("filetree:focus")), statusAttention())}
      {button("Open", "switcher:open", "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5 21 21")}
      {button("Today", "daily:today", "M4 6h16v14H4zM4 10h16M8 3v5M16 3v5")}
      {button("Search", "search:open", "M4 6h12M4 11h9M4 16h6M17.5 19a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM20 18.5l1.5 1.5")}
      {button("Commands", "palette:open", "M5 7l5 5-5 5M12 17h7")}
      {button("Panels", "sidebar:toggle-right", "M3 5h18v14H3zM15 5v14", rightOpen())}
    </nav>
  );
}

export function App() {
  createEffect(() => scheduleSaveWorkspace(workspaceSnapshot()));
  // A phone starts with the note, the drawers closed.
  createEffect(() => {
    if (narrow()) {
      setLeftOpen(false);
      setRightOpen(false);
    }
  });
  return (
    <div class="app" classList={{ phone: narrow() }}>
      <div class="main">
        <Sidebar side="left" />
        <div class="workspace" classList={{ zoomed: !!zoomedLeafId() && !narrow() }}>
          <NodeView node={layout.root} />
        </div>
        <Sidebar side="right" />
      </div>
      <Show when={narrow() && (leftOpen() || rightOpen())}>
        <div
          class="drawer-backdrop"
          onClick={() => {
            setLeftOpen(false);
            setRightOpen(false);
          }}
        />
      </Show>
      <Show when={narrow()} fallback={<StatusBar />}>
        <PhoneBar />
      </Show>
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
            <div class={`notice ${n.kind} ${n.cls ?? ""}`} classList={{ "has-action": n.actions.length > 0 }} onClick={() => dismissNotice(n.id)}>
              <span class="notice-text">{n.text}</span>
              <For each={n.actions}>
                {(a) => (
                  <button
                    class="btn small"
                    onClick={(e) => {
                      e.stopPropagation();
                      dismissNotice(n.id);
                      a.run();
                    }}
                  >
                    {a.label}
                  </button>
                )}
              </For>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
