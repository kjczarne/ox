// Plugins: optional features that can be switched on and off and configured in Settings →
// Plugins. A plugin's switch and settings are `[plugins.<id>]` in .ox/config.toml (`enabled`
// plus the plugin's keys), so they travel with the vault. When on, a plugin can add code-block
// renderers, commands and views (tabs that are not files, opened as `ox:<view-id>`); switching
// it off removes them again.

import type { CompletionSource } from "@codemirror/autocomplete";
import {
  addCompletionSource,
  addEditorExtension,
  addLinkHandler,
  addUrlHandler,
  pluginExtensions,
  pluginSlot,
  removeCompletionSource,
  removeEditorExtension,
  removeLinkHandler,
  removeUrlHandler,
  type EditorExtensionFactory,
  type LinkHandler,
  type UrlHandler,
} from "./editor/pluginext";
import { createSignal } from "solid-js";
import { register, unregister, type Command } from "./commands";
import { refreshBlocks } from "./editor/livepreview";
import { allEditors } from "./editor/tabeditor";
import {
  registerDivRenderer,
  registerRenderer,
  registerShortcode,
  unregisterDivRenderer,
  unregisterRenderer,
  unregisterShortcode,
  type DivRenderer,
  type Renderer,
  type ShortcodeRenderer,
} from "./render/renderers";
import { registerPanel, unregisterPanel, type PanelSpec } from "./sidebars";
import { config } from "./state";

export type SettingSpec = {
  key: string;
  name: string;
  desc?: string;
  /** Kept on this device only, never in the vault (the core's `config::DEVICE_KEYS`): how to
   * reach a program on the device, such as Syncthing's address and API key. */
  device?: boolean;
} & (
  | { type: "toggle"; default: boolean }
  | { type: "number"; default: number; min?: number; max?: number; unit?: string }
  /** `secret`: shown as dots, as a password. */
  | { type: "text"; default: string; placeholder?: string; multiline?: boolean; secret?: boolean }
  | { type: "select"; default: string; options: { value: string; label: string }[] }
);

export interface ViewContext {
  /** The tab showing the view. */
  tabId: string;
  /** Saved per tab (in the workspace). */
  state: Record<string, unknown>;
  setState(patch: Record<string, unknown>): void;
  /** True while the view's tab is the active one in the active pane. */
  isActive(): boolean;
}

export interface ViewSpec {
  /** Opened as the path `ox:<id>`. */
  id: string;
  title: string;
  /** Draw into `el`; return a disposer. */
  mount(el: HTMLElement, ctx: ViewContext): () => void;
}

export interface FileViewContext extends ViewContext {
  /** The file shown. */
  path: string;
  /** Called with a line to show when the file is opened at one (a task's line, say). */
  onTarget(fn: (line: number) => void): void;
}

/** A plugin's way of showing whole files: Kanban boards, databases. */
export interface FileViewSpec {
  /** Files whose `view` hint (from the core) is this ("kanban", "base"), or, for an outside
   * plugin, whose extension is (".csv"). */
  hint: string;
  title: string;
  mount(el: HTMLElement, ctx: FileViewContext): () => void;
}

export interface PluginContext {
  id: string;
  /** Current settings: defaults overlaid with the vault's values. */
  settings(): Record<string, any>;
  /** Called after the plugin's settings change (not on enable). Returns an unsubscribe. */
  onSettingsChange(fn: () => void): () => void;
  registerRenderer(lang: string, r: Renderer): void;
  /** Draw fenced divs of a class (`::: {.panel-tabset}`) from their Markdown, in place of the
   * div, as `registerRenderer` draws code blocks. */
  registerDivRenderer(cls: string, r: DivRenderer): void;
  /** Draw a shortcode (`{{< var site.name >}}`) inline, in notes and in HTML exports. */
  registerShortcode(name: string, r: ShortcodeRenderer): void;
  registerCommand(...cmds: Command[]): void;
  registerView(view: ViewSpec): void;
  /** A sidebar panel (a tab in a sidebar section); `home` is where it first appears. The user can
   * move it into a pane as a tab, where it stays until moved back or the plugin is turned off.
   * A panel about the note should read `notePath()` or `noteEditor()` (actions.ts), not the
   * active tab, which is the panel's own while it is in a tab. */
  registerPanel(panel: PanelSpec): void;
  /** Show files of a kind as something other than text (Ctrl+E still shows their source). */
  registerFileView(view: FileViewSpec): void;
  /** A CodeMirror extension for every editor (made per editor, from its path and tab). It is
   * removed from the editors when the plugin is switched off. */
  registerEditorExtension(f: EditorExtensionFactory): void;
  /** Completions in Markdown editors (offered when no earlier source applies). */
  registerCompletionSource(source: CompletionSource): void;
  /** Make the note a wikilink names when it does not exist yet (return its path, or null to
   * leave it to Ox). */
  registerLinkHandler(handler: LinkHandler): void;
  /** Open links of a scheme (`sha256:`) in the plugin, rather than in the browser. */
  registerUrlHandler(scheme: string, handler: UrlHandler): void;
  /** An item in the status bar, shown while `render` returns something (it may read signals). */
  registerStatusItem(item: StatusItem): void;
  /** Run when the plugin is switched off. */
  onDisable(fn: () => void): void;
}

export interface StatusItem {
  id: string;
  /** `level` "warn" or "error" colours the item, and on a phone marks the Files button. */
  render(): { text: string; title?: string; level?: StatusLevel } | null;
  onClick?(): void;
}

export type StatusLevel = "ok" | "busy" | "warn" | "error";

export interface PluginSpec {
  id: string;
  name: string;
  description: string;
  defaultEnabled: boolean;
  settings: SettingSpec[];
  /** Views the plugin adds, so a saved tab can name its plugin while the plugin is off. */
  views?: { id: string; title: string }[];
  /** Works only where the platform and the core have this (`features()`). */
  needs?: "terminal" | "send_to";
  /** What other plugins may use of this one, through `pluginApi`. */
  shared?: object;
  /** From the vault (P22, extensions.ts), not built in. */
  outside?: boolean;
  activate(ctx: PluginContext): void;
}

/** A plugin left out of this build (ui/plugins.mjs), known by name so Ox can say so. */
export type AbsentPlugin = Pick<PluginSpec, "id" | "name" | "description"> & { views: { id: string; title: string }[] };

/** A plugin's plugin.json. `requires`, `uses`, `cargo` and `libraries` are for the build
 * (ui/plugins.mjs): plugins it cannot work without, plugins it uses when they are there, and
 * the core's features and the libraries that only it needs. */
interface Manifest {
  id: string;
  name: string;
  description: string;
  defaultEnabled: boolean;
  needs?: string;
  contributes: { settings: object[]; views?: { id: string; title: string }[] };
}

/** A built-in plugin: its plugin.json and its code. */
export function definePlugin(m: Manifest, code: Pick<PluginSpec, "activate" | "shared">): PluginSpec {
  return {
    id: m.id,
    name: m.name,
    description: m.description,
    defaultEnabled: m.defaultEnabled,
    needs: m.needs as PluginSpec["needs"],
    settings: m.contributes.settings as SettingSpec[],
    views: m.contributes.views,
    ...code,
  };
}

interface Active {
  ctx: PluginContext;
  disposers: (() => void)[];
  listeners: Set<() => void>;
  lastSettings: string;
}

const specs = new Map<string, PluginSpec>();
let absent: AbsentPlugin[] = [];
const active = new Map<string, Active>();
const views = new Map<string, { view: ViewSpec; plugin: string }>();
const fileViews = new Map<string, FileViewSpec>();
/** Which plugin each plugin panel comes from. */
const panelPlugins = new Map<string, string>();
/** Bumped when plugins or views change, for reactive readers. */
const [version, setVersion] = createSignal(0);

export function registerPlugin(spec: PluginSpec) {
  specs.set(spec.id, spec);
}

/** Take an outside plugin out: it changed, or may no longer run. */
export function removePlugin(id: string) {
  deactivate(id);
  specs.delete(id);
  pluginsChanged();
}

/** Views, renderers or plugins came or went: whatever shows them looks again. */
export function pluginsChanged() {
  setVersion((v) => v + 1);
  refreshRenderedBlocks();
}

export function allPlugins(): PluginSpec[] {
  version();
  return [...specs.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** The plugins left out of this build. */
export function setAbsentPlugins(list: AbsentPlugin[]) {
  absent = list;
}

export function absentPlugins(): AbsentPlugin[] {
  return [...absent].sort((a, b) => a.name.localeCompare(b.name));
}

/** What another plugin shares, or undefined when it is not in this build (or not for this platform).
 * It may be switched off: ask `pluginEnabled` where that matters. Plugins never import each
 * other's index (its types aside): that would put a plugin left out back in. */
export function pluginApi<T extends object>(id: string): T | undefined {
  return specs.get(id)?.shared as T | undefined;
}

export function getPlugin(id: string): PluginSpec | undefined {
  return specs.get(id);
}

/** The plugin a panel comes from (none for Ox's own panels). */
export function panelPlugin(panelId: string): PluginSpec | undefined {
  const id = panelPlugins.get(panelId);
  return id ? specs.get(id) : undefined;
}

function rawSettings(id: string): Record<string, unknown> {
  return (config()?.plugins?.[id] as Record<string, unknown> | undefined) ?? {};
}

export function pluginEnabled(id: string): boolean {
  version();
  if (!specs.has(id)) return false;
  const v = rawSettings(id).enabled;
  return typeof v === "boolean" ? v : (specs.get(id)?.defaultEnabled ?? false);
}

/** A plugin's settings: its defaults overlaid with values of the right type from the vault. */
export function pluginSettings(id: string): Record<string, any> {
  const spec = specs.get(id);
  const raw = rawSettings(id);
  const out: Record<string, any> = {};
  for (const s of spec?.settings ?? []) {
    const v = raw[s.key];
    const ok =
      (s.type === "toggle" && typeof v === "boolean") ||
      (s.type === "number" && typeof v === "number" && Number.isFinite(v)) ||
      ((s.type === "text" || s.type === "select") && typeof v === "string");
    out[s.key] = ok && (s.type !== "select" || s.options.some((o) => o.value === v)) ? v : s.default;
  }
  return out;
}

function activate(spec: PluginSpec) {
  const a: Active = { disposers: [], listeners: new Set(), lastSettings: JSON.stringify(pluginSettings(spec.id)), ctx: null! };
  a.ctx = {
    id: spec.id,
    settings: () => pluginSettings(spec.id),
    onSettingsChange: (fn) => {
      a.listeners.add(fn);
      return () => a.listeners.delete(fn);
    },
    registerRenderer: (lang, r) => {
      registerRenderer(lang, r);
      a.disposers.push(() => unregisterRenderer(lang, r));
    },
    registerDivRenderer: (cls, r) => {
      registerDivRenderer(cls, r);
      a.disposers.push(() => unregisterDivRenderer(cls, r));
    },
    registerShortcode: (name, r) => {
      registerShortcode(name, r);
      a.disposers.push(() => unregisterShortcode(name, r));
    },
    registerCommand: (...cmds) => {
      register(...cmds);
      a.disposers.push(() => unregister(...cmds.map((c) => c.id)));
    },
    registerView: (view) => {
      views.set(view.id, { view, plugin: spec.id });
      a.disposers.push(() => views.delete(view.id));
    },
    registerPanel: (panel) => {
      panelPlugins.set(panel.id, spec.id);
      registerPanel(panel);
      a.disposers.push(() => unregisterPanel(panel.id));
    },
    registerFileView: (view) => {
      fileViews.set(view.hint, view);
      setVersion((v) => v + 1);
      a.disposers.push(() => {
        fileViews.delete(view.hint);
        setVersion((v) => v + 1);
      });
    },
    registerEditorExtension: (f) => {
      addEditorExtension(spec.id, f);
      refreshEditorExtensions();
      a.disposers.push(() => {
        removeEditorExtension(spec.id, f);
        refreshEditorExtensions();
      });
    },
    registerCompletionSource: (source) => {
      addCompletionSource(spec.id, source);
      a.disposers.push(() => removeCompletionSource(spec.id, source));
    },
    registerUrlHandler: (scheme, handler) => {
      addUrlHandler(scheme, handler);
      a.disposers.push(() => removeUrlHandler(scheme, handler));
    },
    registerLinkHandler: (handler) => {
      addLinkHandler(spec.id, handler);
      a.disposers.push(() => removeLinkHandler(spec.id, handler));
    },
    registerStatusItem: (item) => {
      setStatusItems((s) => [...s.filter((x) => x.id !== item.id), item]);
      a.disposers.push(() => setStatusItems((s) => s.filter((x) => x !== item)));
    },
    onDisable: (fn) => a.disposers.push(fn),
  };
  active.set(spec.id, a);
  try {
    spec.activate(a.ctx);
  } catch (e) {
    console.error(`plugin ${spec.id} failed to start`, e);
  }
}

function deactivate(id: string) {
  const a = active.get(id);
  if (!a) return;
  active.delete(id);
  for (const d of a.disposers.reverse()) {
    try {
      d();
    } catch (e) {
      console.error(`plugin ${id} failed to stop cleanly`, e);
    }
  }
}

const [statusItems, setStatusItems] = createSignal<StatusItem[]>([]);
/** Plugins' status bar items. */
export { statusItems };

/** Give every open editor the plugins' editor extensions as they are now. */
export function refreshEditorExtensions() {
  for (const ed of allEditors()) {
    if (ed.path) ed.view.dispatch({ effects: pluginSlot.reconfigure(pluginExtensions({ path: ed.path, tabId: ed.tabId })) });
  }
}

/** Redraw rendered code blocks in open editors (renderers came or went). */
export function refreshRenderedBlocks() {
  for (const ed of allEditors()) ed.view.dispatch({ effects: refreshBlocks.of(null) });
}

/** Match running plugins to the configuration. Called whenever the configuration loads. */
export function syncPlugins() {
  let changed = false;
  for (const spec of specs.values()) {
    const on = pluginEnabled(spec.id);
    const a = active.get(spec.id);
    if (on && !a) {
      activate(spec);
      changed = true;
    } else if (!on && a) {
      deactivate(spec.id);
      changed = true;
    } else if (on && a) {
      const now = JSON.stringify(pluginSettings(spec.id));
      if (now !== a.lastSettings) {
        a.lastSettings = now;
        for (const f of [...a.listeners]) f();
      }
    }
  }
  if (changed) {
    setVersion((v) => v + 1);
    refreshRenderedBlocks();
  }
}

// Views

// Lines to show in file views (opening a board at a card), by tab: the view takes them when it
// mounts, or at once if it is showing.
const targetFns = new Map<string, (line: number) => void>();
const pendingTargets = new Map<string, number>();

export function showFileViewLine(tabId: string, line: number) {
  const fn = targetFns.get(tabId);
  if (fn) fn(line);
  else pendingTargets.set(tabId, line);
}

export function onFileViewLine(tabId: string, fn: (line: number) => void): () => void {
  targetFns.set(tabId, fn);
  const pending = pendingTargets.get(tabId);
  pendingTargets.delete(tabId);
  if (pending != null) queueMicrotask(() => fn(pending));
  return () => {
    if (targetFns.get(tabId) === fn) targetFns.delete(tabId);
  };
}

/** The plugin view for a file, if a plugin that is on shows files of its kind. */
export function fileViewFor(hint: string | null | undefined, path?: string | null): FileViewSpec | undefined {
  version();
  if (hint) return fileViews.get(hint);
  // An outside plugin's, by the file's extension.
  const ext = path && !isViewPath(path) ? /\.([a-z0-9]+)$/i.exec(path)?.[1] : undefined;
  return ext ? fileViews.get(`.${ext.toLowerCase()}`) : undefined;
}

export const VIEW_PREFIX = "ox:";

export function isViewPath(path: string | null | undefined): path is string {
  return !!path && path.startsWith(VIEW_PREFIX);
}

/** The view a path opens, if its plugin is on. */
export function viewFor(path: string): ViewSpec | undefined {
  version();
  return views.get(path.slice(VIEW_PREFIX.length))?.view;
}

/** The plugin that provides a view, whether or not it is on. */
export function viewOwner(path: string): PluginSpec | undefined {
  const id = path.slice(VIEW_PREFIX.length);
  return [...specs.values()].find((s) => s.views?.some((v) => v.id === id));
}

/** The plugin that provides a view, when it was left out of this build. */
export function absentViewOwner(path: string): AbsentPlugin | undefined {
  const id = path.slice(VIEW_PREFIX.length);
  return absent.find((s) => s.views.some((v) => v.id === id));
}

export function viewTitle(path: string): string {
  const id = path.slice(VIEW_PREFIX.length);
  return viewFor(path)?.title ?? (viewOwner(path) ?? absentViewOwner(path))?.views?.find((v) => v.id === id)?.title ?? id;
}
