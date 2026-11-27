import { createEffect, createMemo, createSignal, For, Match, on, onCleanup, onMount, Show, Switch } from "solid-js";
import { api } from "../api";
import { acquireDoc, getDoc, releaseDoc, type Doc } from "../docs";
import { editorFor } from "../editor/tabeditor";
import { bindingsFor, displayBinding } from "../keymap";
import { activeLeaf, activeLeafId, closeTab, leafOfTab, markActive, selectTab, setTab, togglePin, type Leaf, type Tab } from "../layout";
import { editorTick } from "../state";
import { basename, editorMode, focusActive, handleOpenError, runCommand, saveSettings, stem, tabView } from "../actions";
import { isViewPath, viewFor, viewOwner, viewTitle, type ViewSpec } from "../plugins";
import { openMergeDialog } from "./MergeDialog";
import { destroyEditor } from "../editor/tabeditor";

function tabTitle(path: string | null, view?: Record<string, unknown>) {
  if (!path) return "New tab";
  if (isViewPath(path)) return typeof view?.title === "string" && view.title ? view.title : viewTitle(path);
  return /\.md$/i.test(path) ? stem(path) : basename(path);
}

function docOf(path: string | null): Doc | undefined {
  editorTick();
  return path ? getDoc(path) : undefined;
}

function TabButton(props: { leaf: Leaf; tab: Tab; index: number }) {
  const active = () => props.leaf.active === props.index;
  const doc = () => docOf(props.tab.path);
  const close = (e: MouseEvent) => {
    e.stopPropagation();
    for (const id of closeTab(props.leaf.id, props.tab.id)) destroyEditor(id);
    focusActive();
  };
  return (
    <div
      class="tab"
      classList={{ active: active(), dirty: !!doc()?.dirty(), conflict: !!doc()?.conflict(), deleted: !!doc()?.deleted() }}
      title={props.tab.path ?? ""}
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
      <span class="tab-close" onMouseDown={(e) => e.stopPropagation()} onClick={close} title="Close tab">
        <span class="tab-dot" />
        <span class="tab-x">×</span>
      </span>
    </div>
  );
}

function EditorHost(props: { tab: Tab }) {
  let host!: HTMLDivElement;
  const ed = editorFor(props.tab.id);
  onMount(() => {
    host.appendChild(ed.view.dom);
    ed.view.requestMeasure();
  });
  createEffect(() => {
    const p = props.tab.path;
    const mode = editorMode(p, props.tab.mode);
    if (p && ed.path !== p) {
      ed.mode = mode;
      ed.open(p).catch((e) => handleOpenError(p, e));
    } else ed.setMode(mode);
  });
  onCleanup(() => {
    if (ed.view.dom.parentNode === host) host.removeChild(ed.view.dom);
  });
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
  return (
    <div class="image-view">
      <Show when={url()}>
        <img src={url()!} alt={props.path} />
      </Show>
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
      setState: (patch) => {
        const l = leafOfTab(props.tab.id);
        if (l) setTab(l.id, props.tab.id, { view: { ...(props.tab.view ?? {}), ...patch } });
      },
      isActive: () => {
        const l = activeLeaf();
        return !!l && l.tabs[l.active]?.id === props.tab.id;
      },
    });
    onCleanup(dispose);
  });
  return <div class="plugin-view" ref={el} />;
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
            {owner() ? `“${viewTitle(props.tab.path!)}” comes from the ${owner()!.name} plugin, which is off.` : `No plugin provides ${props.tab.path}.`}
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
      <Match when={kind() === "empty"}>
        <EmptyView />
      </Match>
    </Switch>
  );
}

export function PaneView(props: { leaf: Leaf }) {
  const active = () => activeLeafId() === props.leaf.id;
  const tab = () => props.leaf.tabs[props.leaf.active];
  return (
    <div class="pane" classList={{ active: active(), pinned: props.leaf.pinned }} data-leaf={props.leaf.id} onMouseDown={() => markActive(props.leaf.id)}>
      <div class="tabbar">
        <div class="tabs">
          <For each={props.leaf.tabs}>{(t, i) => <TabButton leaf={props.leaf} tab={t} index={i()} />}</For>
        </div>
        <button
          class="pin-btn"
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
      </div>
    </div>
  );
}
