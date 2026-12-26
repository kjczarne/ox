import { extensionOf } from "../extensions";
import { isMarkdownPath } from "../notekind";
import { createEffect, createMemo, createSignal, For, Match, on, onCleanup, onMount, Show, Switch, untrack } from "solid-js";
import { api } from "../api";
import { acquireDoc, getDoc, releaseDoc, type Doc } from "../docs";
import { editorFor } from "../editor/tabeditor";
import { bindingsFor, displayBinding } from "../keymap";
import { activeLeaf, activeLeafId, closeTab, findLeaf, leafOfTab, leaves, markActive, moveTab, moveTabToSplit, panelOf, selectTab, setTab, togglePin, toggleZoom, zoomedLeafId, type Leaf, type Tab } from "../layout";
import { draggingPanel, getPanel, movePanelToSplit, movePanelToTab, setDraggingPanel } from "../sidebars";
import { draggingPath, draggingTab, endPaneDrag, setDraggingTab, zoneAt, type DropZone } from "../dnd";
import { editorTick, features, fileMap } from "../state";
import { imageAuxClick, imageContextMenu, imageMouseDown, openExternal } from "../render/imagemenu";
import { basename, editorMode, focusActive, handleOpenError, openPath, runCommand, saveSettings, stem, tabView } from "../actions";
import { absentViewOwner, fileViewFor, isViewPath, onFileViewLine, viewFor, viewOwner, viewTitle, type FileViewSpec, type ViewSpec } from "../plugins";
import { openMergeDialog } from "./MergeDialog";
import { keepScroll } from "../viewscroll";
import { narrow } from "../screen";
import { destroyEditor } from "../editor/tabeditor";
import { sealedReason } from "../editor/protect";

function navKey(id: string): string {
  const b = bindingsFor(id)[0];
  return b ? ` (${displayBinding(b)})` : "";
}

function tabTitle(path: string | null, view?: Record<string, unknown>) {
  if (!path) return "New tab";
  const panel = panelOf(path);
  if (panel) return getPanel(panel)?.title ?? panel;
  if (isViewPath(path)) return typeof view?.title === "string" && view.title ? view.title : viewTitle(path);
  return isMarkdownPath(path) ? stem(path) : basename(path);
}

function docOf(path: string | null): Doc | undefined {
  editorTick();
  return path ? getDoc(path) : undefined;
}

/** Where a dragged tab would land in a tab bar: before tab `at` of pane `leafId`. */
const [tabDrop, setTabDrop] = createSignal<{ leafId: string; at: number } | null>(null);

function TabButton(props: { leaf: Leaf; tab: Tab; index: number }) {
  const active = () => props.leaf.active === props.index;
  const doc = () => docOf(props.tab.path);
  // A panel's tab does not close (see layout.ts).
  const panel = () => panelOf(props.tab.path);
  const close = (e: MouseEvent) => {
    e.stopPropagation();
    if (panel()) return;
    for (const id of closeTab(props.leaf.id, props.tab.id)) destroyEditor(id);
    focusActive();
  };
  return (
    <div
      class="tab"
      classList={{
        active: active(),
        dirty: !!doc()?.dirty(),
        conflict: !!doc()?.conflict(),
        deleted: !!doc()?.deleted(),
        "drop-before": tabDrop()?.leafId === props.leaf.id && tabDrop()?.at === props.index,
        dragging: draggingTab()?.tabId === props.tab.id,
        "panel-tab": !!panel(),
      }}
      data-panel-tab={panel() ?? undefined}
      title={panel() ? `${tabTitle(props.tab.path)} panel · drag it onto a sidebar to put it back` : (props.tab.path ?? "")}
      draggable={true}
      onDragStart={(e) => {
        e.dataTransfer?.setData("text/x-ox-tab", props.tab.id);
        if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
        setDraggingTab({ tabId: props.tab.id, leafId: props.leaf.id });
        // A panel's tab can also be dropped on a sidebar.
        if (panel()) setDraggingPanel(panel());
      }}
      onDragEnd={() => {
        setTabDrop(null);
        endPaneDrag();
      }}
      onMouseDown={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          close(e);
          return;
        }
        markActive(props.leaf.id);
        selectTab(props.leaf.id, props.index);
        focusActive();
      }}
    >
      <span class="tab-title">{tabTitle(props.tab.path, props.tab.view)}</span>
      <Show when={!panel()}>
        <span class="tab-close" onMouseDown={(e) => e.stopPropagation()} onClick={close} title="Close tab">
          <span class="tab-dot" />
          <span class="tab-x">×</span>
        </span>
      </Show>
    </div>
  );
}

function EditorHost(props: { tab: Tab }) {
  let host!: HTMLDivElement;
  const ed = editorFor(props.tab.id);
  onMount(() => ed.attach(host));
  createEffect(() => {
    const p = props.tab.path;
    const mode = editorMode(p, props.tab.mode);
    if (p && ed.path !== p) {
      ed.mode = mode;
      ed.open(p).catch((e) => handleOpenError(p, e));
    } else ed.setMode(mode);
  });
  onCleanup(() => ed.detach(host));
  const doc = () => docOf(props.tab.path);
  return (
    <div class="editor-wrap">
      <Show when={doc()?.conflict()}>
        <div class="banner warn">
          <span>This note changed on disk where you were editing.</span>
          <button class="btn primary" onClick={() => void openMergeDialog(doc()!)}>
            Compare
          </button>
          <button class="btn" onClick={() => runCommand("file:keep-mine")}>
            Keep my version
          </button>
          <button class="btn" onClick={() => runCommand("file:reload")}>
            Reload from disk
          </button>
        </div>
      </Show>
      <Show when={doc()?.deleted()}>
        <div class="banner warn">
          <span>This note was deleted on disk. Saving recreates it.</span>
        </div>
      </Show>
      <Show when={sealedReason(props.tab.path)}>
        <div class="banner sealed" title="Read-only: a sealed note does not change">
          <span>{sealedReason(props.tab.path)}</span>
        </div>
      </Show>
      <div class="editor-host" ref={host} />
    </div>
  );
}

/** Opt in to scripts with `<!-- ox:scripts -->` or `scripts: true` in the frontmatter block. */
function allowsScripts(html: string): boolean {
  if (/<!--\s*ox:scripts\s*-->/i.test(html)) return true;
  const fm = /<script\b[^>]*id=["']?frontmatter["']?[^>]*>([\s\S]*?)<\/script>/i.exec(html);
  return !!fm && /^\s*(ox_scripts|scripts)\s*:\s*true\s*$/m.test(fm[1]);
}

function withBaseTarget(html: string): string {
  const base = '<base target="_blank">';
  if (/<head[^>]*>/i.test(html)) return html.replace(/<head[^>]*>/i, (m) => m + base);
  return base + html;
}

function HtmlView(props: { path: string }) {
  const [doc, setDoc] = createSignal<Doc | null>(null);
  const owner = {};
  createEffect(
    on(
      () => props.path,
      async (p) => {
        const prev = doc();
        try {
          const d = await acquireDoc(p, owner);
          setDoc(d);
        } catch (e) {
          handleOpenError(p, e);
        }
        if (prev && prev.path !== p) releaseDoc(prev, owner);
      },
    ),
  );
  onCleanup(() => {
    const d = doc();
    if (d) releaseDoc(d, owner);
  });
  const html = createMemo(() => {
    const d = doc();
    if (!d) return "";
    d.version();
    return d.text();
  });
  return (
    <div class="html-view">
      <div class="html-view-bar">
        <span>{allowsScripts(html()) ? "Scripts on (opted in)" : "Scripts off"} · sandboxed</span>
        <button class="btn small" onClick={() => runCommand("view:toggle-source")}>
          Source {displayBinding(bindingsFor("view:toggle-source")[0] ?? "")}
        </button>
      </div>
      <Show when={doc()}>
        <iframe
          class="html-frame"
          sandbox={allowsScripts(html()) ? "allow-scripts allow-popups allow-popups-to-escape-sandbox" : "allow-popups allow-popups-to-escape-sandbox"}
          srcdoc={withBaseTarget(html())}
          title={props.path}
        />
      </Show>
    </div>
  );
}

function ImageView(props: { path: string }) {
  const [url, setUrl] = createSignal<string | null>(null);
  createEffect(
    on(
      () => props.path,
      async (p) => {
        const r = await api.readBase64(p);
        const bytes = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
        const prev = url();
        setUrl(URL.createObjectURL(new Blob([bytes], { type: r.mime })));
        if (prev) URL.revokeObjectURL(prev);
      },
    ),
  );
  onCleanup(() => {
    const u = url();
    if (u) URL.revokeObjectURL(u);
  });
  const [size, setSize] = createSignal("");
  return (
    <div class="image-pane">
      <div class="image-view-bar">
        <span>{size()}</span>
        <Show when={features().open_external}>
          <button class="btn small" onClick={() => void openExternal(props.path)}>
            Open with default app {displayBinding(bindingsFor("file:open-external")[0] ?? "")}
          </button>
        </Show>
      </div>
      <div class="image-view">
        <Show when={url()}>
          <img
            src={url()!}
            alt={props.path}
            onLoad={(e) => setSize(`${e.currentTarget.naturalWidth} × ${e.currentTarget.naturalHeight}`)}
            onMouseDown={(e) => imageMouseDown(e, props.path)}
            onAuxClick={imageAuxClick}
            onContextMenu={(e) => imageContextMenu(e, props.path)}
          />
        </Show>
      </div>
    </div>
  );
}

function ExternalView(props: { path: string }) {
  return (
    <div class="empty-view">
      <p>{basename(props.path)}</p>
      <button class="btn" onClick={() => api.openExternal(props.path)}>
        Open with default app
      </button>
    </div>
  );
}

function EmptyView() {
  const hint = (id: string, text: string) => {
    const b = bindingsFor(id)[0];
    return (
      <div class="hint-row">
        <span>{text}</span>
        <kbd>{b ? displayBinding(b) : id}</kbd>
      </div>
    );
  };
  return (
    <div class="empty-view">
      <div class="hints">
        {hint("switcher:open", "Open a note")}
        {hint("palette:open", "Run a command")}
        {hint("daily:today", "Today's daily note")}
        {hint("file:new", "New note")}
      </div>
    </div>
  );
}

function ViewHost(props: { tab: Tab; view: ViewSpec }) {
  let el!: HTMLDivElement;
  onMount(() => {
    const dispose = props.view.mount(el, {
      tabId: props.tab.id,
      state: { ...(props.tab.view ?? {}) },
      // Untracked: a view that saves its state from an effect must not come to depend on the
      // tab it writes, or the effect would run itself again without end.
      setState: (patch) =>
        untrack(() => {
          const l = leafOfTab(props.tab.id);
          if (l) setTab(l.id, props.tab.id, { view: { ...(props.tab.view ?? {}), ...patch } });
        }),
      isActive: () => {
        const l = activeLeaf();
        return !!l && l.tabs[l.active]?.id === props.tab.id;
      },
    });
    onCleanup(dispose);
  });
  return <div class="plugin-view" ref={el} />;
}

/** A file shown by a plugin (a board, a database). */
function FileViewHost(props: { tab: Tab; view: FileViewSpec; path: string }) {
  let el!: HTMLDivElement;
  onMount(() => {
    let offTarget = () => {};
    const dispose = props.view.mount(el, {
      tabId: props.tab.id,
      path: props.path,
      state: { ...(props.tab.view ?? {}) },
      // Untracked: a view that saves its state from an effect must not come to depend on the
      // tab it writes, or the effect would run itself again without end.
      setState: (patch) =>
        untrack(() => {
          const l = leafOfTab(props.tab.id);
          if (l) setTab(l.id, props.tab.id, { view: { ...(props.tab.view ?? {}), ...patch } });
        }),
      isActive: () => {
        const l = activeLeaf();
        return !!l && l.tabs[l.active]?.id === props.tab.id;
      },
      onTarget: (fn) => {
        offTarget = onFileViewLine(props.tab.id, fn);
      },
    });
    // Built afresh each time the tab shows: scrolled back to where it was. (Views that are not
    // files keep their own place: the terminal follows its output, the deadlines open at today.)
    const unkeep = keepScroll(props.tab.id, props.path, el);
    onCleanup(() => {
      unkeep();
      offTarget();
      dispose();
    });
  });
  return <div class="plugin-view file-view" ref={el} />;
}

function PluginView(props: { tab: Tab }) {
  const owner = () => viewOwner(props.tab.path!);
  return (
    <Show
      when={viewFor(props.tab.path!)}
      keyed
      fallback={
        <div class="empty-view">
          <p>
            {owner() ? `“${viewTitle(props.tab.path!)}” comes from the ${owner()!.name} plugin, which is off.` : absentViewOwner(props.tab.path!) ? `“${viewTitle(props.tab.path!)}” comes from the ${absentViewOwner(props.tab.path!)!.name} plugin, which is not in this build of Ox.` : extensionOf(props.tab.path!) ? `“${viewTitle(props.tab.path!)}” comes from the plugin ${extensionOf(props.tab.path!)!.manifest?.name ?? extensionOf(props.tab.path!)!.id}, which may not run on this device. Settings → Plugins says why.` : `No plugin provides ${props.tab.path}.`}
          </p>
          <Show when={owner()}>
            <button class="btn" onClick={() => void saveSettings({ [`plugins.${owner()!.id}.enabled`]: true })}>
              Turn on {owner()!.name}
            </button>
          </Show>
        </div>
      }
    >
      {(v) => <ViewHost tab={props.tab} view={v} />}
    </Show>
  );
}

/** A sidebar panel shown in a tab: the same panel, drawn as in its sidebar. */
function PanelHost(props: { id: string }) {
  return (
    <div class="panel-in-tab" data-panel-host={props.id}>
      <Show when={getPanel(props.id)} keyed fallback={<div class="empty-view"><p>No panel “{props.id}”.</p></div>}>
        {(p) => p.render()}
      </Show>
    </div>
  );
}

function TabBody(props: { tab: Tab }) {
  const kind = () => tabView(props.tab.path, props.tab.mode);
  return (
    <Switch>
      <Match when={kind() === "editor"}>
        <EditorHost tab={props.tab} />
      </Match>
      <Match when={kind() === "html"}>
        <HtmlView path={props.tab.path!} />
      </Match>
      <Match when={kind() === "image"}>
        <ImageView path={props.tab.path!} />
      </Match>
      <Match when={kind() === "external"}>
        <ExternalView path={props.tab.path!} />
      </Match>
      <Match when={kind() === "view"}>
        <PluginView tab={props.tab} />
      </Match>
      <Match when={kind() === "panel" && panelOf(props.tab.path)} keyed>
        {(id) => <PanelHost id={id} />}
      </Match>
      <Match when={kind() === "fileview" && fileViewFor(fileMap().get(props.tab.path!)?.view, props.tab.path)} keyed>
        {(v) => (
          <Show when={props.tab.path} keyed>
            {(p) => <FileViewHost tab={props.tab} view={v} path={p} />}
          </Show>
        )}
      </Match>
      <Match when={kind() === "empty"}>
        <EmptyView />
      </Match>
    </Switch>
  );
}

const HINT: Record<DropZone, Record<string, string>> = {
  left: { left: "0", top: "0", width: "50%", height: "100%" },
  right: { left: "50%", top: "0", width: "50%", height: "100%" },
  top: { left: "0", top: "0", width: "100%", height: "50%" },
  bottom: { left: "0", top: "50%", width: "100%", height: "50%" },
  center: { left: "0", top: "0", width: "100%", height: "100%" },
};

/** The overlay that shows where a dragged tab or file would go: a half of the pane, or the pane. */
function PaneDrop(props: { leaf: Leaf }) {
  const [zone, setZone] = createSignal<DropZone | null>(null);
  // Nothing happens when a pane's only tab is dropped on that pane, or a tab on its own pane's middle.
  const useful = (z: DropZone) => {
    const t = draggingTab();
    if (!t || t.leafId !== props.leaf.id) return true;
    return z !== "center" && props.leaf.tabs.length > 1;
  };
  const over = (e: DragEvent) => {
    if (!draggingTab() && !draggingPath() && !draggingPanel()) return;
    const z = zoneAt(e.clientX, e.clientY, (e.currentTarget as HTMLElement).getBoundingClientRect());
    if (!useful(z)) {
      setZone(null);
      return;
    }
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    if (zone() !== z) setZone(z);
  };
  const drop = async (e: DragEvent) => {
    const z = zone();
    const t = draggingTab();
    const path = draggingPath();
    const panel = draggingPanel();
    setZone(null);
    endPaneDrag();
    if (!z) return;
    e.preventDefault();
    if (!t && panel) {
      // A panel from a sidebar: a tab in this pane, or a new pane on that side.
      if (z === "center") movePanelToTab(panel, props.leaf.id, props.leaf.tabs.length);
      else movePanelToSplit(panel, props.leaf.id, z);
      focusActive();
    } else if (t) {
      if (z === "center") moveTab(t.tabId, props.leaf.id, props.leaf.tabs.length);
      else moveTabToSplit(t.tabId, props.leaf.id, z);
      focusActive();
    } else if (path) {
      // A file from the tree: open it in this pane, or in a new pane on that side.
      await openPath(path, { leafId: props.leaf.id, mode: props.leaf.tabs.length ? "tab" : "current" });
      const leaf = findLeaf(props.leaf.id);
      const opened = leaf?.tabs[leaf.active];
      if (z !== "center" && opened) moveTabToSplit(opened.id, props.leaf.id, z);
      focusActive();
    }
  };
  return (
    <div class="pane-drop" onDragOver={over} onDragLeave={() => setZone(null)} onDrop={(e) => void drop(e)}>
      <Show when={zone()}>{(z) => <div class={`pane-drop-hint ${z()}`} style={HINT[z()]} />}</Show>
    </div>
  );
}

export function PaneView(props: { leaf: Leaf }) {
  const active = () => activeLeafId() === props.leaf.id;
  const zoomed = () => zoomedLeafId() === props.leaf.id;
  const tab = () => props.leaf.tabs[props.leaf.active];
  let strip!: HTMLDivElement;
  // The active tab stays in sight in its tab bar: switching to a tab scrolled out of view (with
  // Ctrl+Tab, from the switcher, or when the workspace is restored) scrolls the bar to it.
  const revealActive = () => {
    const t = strip?.querySelectorAll<HTMLElement>(":scope > .tab")[props.leaf.active];
    if (!t) return;
    const s = strip.getBoundingClientRect();
    const r = t.getBoundingClientRect();
    if (r.left < s.left) strip.scrollLeft -= s.left - r.left;
    else if (r.right > s.right) strip.scrollLeft += Math.min(r.right - s.right, r.left - s.left);
  };
  createEffect(on(() => [props.leaf.active, props.leaf.tabs.length, tab()?.id], () => requestAnimationFrame(revealActive)));
  onMount(() => {
    // And when the bar narrows (the window, a split, a zoom).
    const ro = new ResizeObserver(() => revealActive());
    ro.observe(strip);
    onCleanup(() => ro.disconnect());
  });
  // The bar has no scrollbar: the mouse wheel scrolls it sideways.
  const stripWheel = (e: WheelEvent) => {
    if (Math.abs(e.deltaY) <= Math.abs(e.deltaX) || strip.scrollWidth <= strip.clientWidth) return;
    e.preventDefault();
    strip.scrollLeft += e.deltaY;
  };
  // Insert position from the pointer: before the first tab whose middle is right of it.
  const insertAt = (x: number) => {
    const tabs = [...strip.querySelectorAll<HTMLElement>(".tab")];
    const i = tabs.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return x < r.left + r.width / 2;
    });
    return i < 0 ? tabs.length : i;
  };
  const stripOver = (e: DragEvent) => {
    if (!draggingTab() && !draggingPanel()) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const at = insertAt(e.clientX);
    const d = tabDrop();
    if (!d || d.leafId !== props.leaf.id || d.at !== at) setTabDrop({ leafId: props.leaf.id, at });
  };
  const stripDrop = (e: DragEvent) => {
    const t = draggingTab();
    const panel = draggingPanel();
    const at = insertAt(e.clientX);
    setTabDrop(null);
    endPaneDrag();
    if (!t && !panel) return;
    e.preventDefault();
    if (t) moveTab(t.tabId, props.leaf.id, at);
    else movePanelToTab(panel!, props.leaf.id, at);
    focusActive();
  };
  return (
    <div class="pane" classList={{ active: active(), pinned: props.leaf.pinned, zoomed: zoomed() }} data-leaf={props.leaf.id} onMouseDown={() => markActive(props.leaf.id)}>
      <div class="tabbar">
        <div class="nav-btns">
          <button
            type="button"
            class="nav-btn"
            disabled={!tab()?.back.length}
            title={`Back${navKey("nav:back")}`}
            onMouseDown={(e) => e.stopPropagation()}
            onClick={() => {
              markActive(props.leaf.id);
              void runCommand("nav:back");
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <button
            type="button"
            class="nav-btn"
            disabled={!tab()?.fwd.length}
            title={`Forward${navKey("nav:forward")}`}
            onMouseDown={(e) => e.stopPropagation()}
            onClick={() => {
              markActive(props.leaf.id);
              void runCommand("nav:forward");
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="m6 3 5 5-5 5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </div>
        <div
          class="tabs"
          ref={strip}
          onWheel={stripWheel}
          onDragOver={stripOver}
          onDragLeave={(e) => !strip.contains(e.relatedTarget as Node) && setTabDrop(null)}
          onDrop={stripDrop}
        >
          <For each={props.leaf.tabs}>{(t, i) => <TabButton leaf={props.leaf} tab={t} index={i()} />}</For>
          <span class="tabs-end" classList={{ "drop-before": tabDrop()?.leafId === props.leaf.id && tabDrop()?.at === props.leaf.tabs.length }} />
        </div>
        <Show when={!narrow() && (zoomed() || leaves().length > 1)}>
          <button
            type="button"
            class="pane-btn zoom-btn"
            classList={{ on: zoomed() }}
            aria-pressed={zoomed()}
            title={zoomed() ? `Zoomed: the other panes are hidden. Click to show them again${navKey("pane:toggle-zoom")}` : `Zoom this pane to fill the window${navKey("pane:toggle-zoom")}`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              toggleZoom(props.leaf.id);
              focusActive();
            }}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path
                d={zoomed() ? "M5.5 2v3.5H2M10.5 2v3.5H14M14 10.5h-3.5V14M2 10.5h3.5V14" : "M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10"}
                fill="none"
                stroke="currentColor"
                stroke-width="1.6"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
        </Show>
        <button
          class="pane-btn pin-btn"
          classList={{ on: props.leaf.pinned }}
          title={props.leaf.pinned ? "Pinned: notes you open go to another pane. Click to unpin." : "Pin this pane"}
          onClick={() => togglePin(props.leaf.id)}
        >
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
            <path d="M9.5 1.5 14.5 6.5 12.6 7.1 10 9.7 10.4 13 9 14.4 6.4 11.8 2.6 15.6 1.4 15.6 1.4 14.4 5.2 10.6 2.6 8 4 6.6 7.3 7 9.9 4.4z" fill="currentColor" />
          </svg>
        </button>
      </div>
      <div class="pane-body" tabIndex={-1}>
        <Show when={tab()} keyed fallback={<EmptyView />}>
          {(t) => <TabBody tab={t} />}
        </Show>
        <Show when={draggingTab() || draggingPath() || draggingPanel()}>
          <PaneDrop leaf={props.leaf} />
        </Show>
      </div>
    </div>
  );
}
