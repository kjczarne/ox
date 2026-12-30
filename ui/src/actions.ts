// What commands do: opening notes (respecting pinned panes), file operations, daily notes,
// templates, links, workspace persistence and core events. Every user-facing action is
// registered as a command at the bottom of this file.

import { syncExtensions } from "./extensions";
import { isMarkdownPath, linkNameResolves } from "./notekind";
import { foldAll, toggleFold, unfoldAll } from "@codemirror/language";
import { startCompletion } from "@codemirror/autocomplete";
import { EditorView } from "@codemirror/view";
import { narrow, touchScreen } from "./screen";
import { api, RpcError } from "./api";
import { register, runCommand } from "./commands";
import { flushAll, getDoc, handleFileEvent, handleKernelEvent, moveDocs, openDocs } from "./docs";
import { linkAt } from "./editor/links";
import { checklistAction, lineChanges, type Change } from "./editor/checklist";
import { docKind, markdownLike, type EditorEnv, type EditorMode, type FollowMode } from "./editor/setup";
import { linkHandlersList, urlHandlerFor } from "./editor/pluginext";
import { emitAgentEvent, emitAgentResync, emitFileEvent, emitFlashcards, emitIndexChange, emitLibraryChange, emitSourcesEvent, emitTermEvent } from "./bus";
import { handleUiRequest, noteFocused } from "./bridge";
import { editMeta } from "./editor/metablock";
import { insertRequiredKeys, refreshNoteChecks } from "./editor/notecheck";
import { currentHeading, headingsOf, noteNameFrom } from "./editor/outline";
import { openLintPanel } from "@codemirror/lint";
import { host } from "./render/host";
import { allEditors, configureEditors, destroyEditor, editorFor, existingEditor, TabEditor, type Target } from "./editor/tabeditor";
import { editTableAtCursor, insertTable, refocusTable, tableCommand, tableTabCommand } from "./editor/tablegrid";
import type { TableOp } from "./editor/tablemodel";
import { applyVimrc } from "./editor/vimrc";
import { conflicts, setUserBindings } from "./keymap";
import {
  activeLeaf,
  activeLeafId,
  activeTab,
  addTab,
  applyMoves,
  closeLeaf,
  closeOtherTabs,
  closeTab,
  findLeaf,
  historyStep,
  reopenClosedTab,
  layout,
  leafOfTab,
  leaves,
  markActive,
  moveTab,
  moveTabToSplit,
  navigateTab,
  navTarget,
  neighbour,
  newLeaf,
  newTab,
  noteTab,
  panelOf,
  panelsIn,
  replaceLayout,
  selectTab,
  setTab,
  setZoom,
  splitLeaf,
  togglePin,
  toggleZoom,
  zoomedLeafId,
  type LayoutNode,
  type Leaf,
} from "./layout";
import {
  config,
  currentWorkspace,
  expanded,
  linkNames,
  filesById,
  namedWorkspaces,
  setCurrentWorkspace,
  setNamedWorkspaces,
  setSearchQuery,
  fileMap,
  modal,
  notify,
  pushRecent,
  recent,
  setConfig,
  setConnected,
  setCursorInfo,
  setDocTick,
  setEditorTick,
  setExpanded,
  setFiles,
  leftOpen,
  rightOpen,
  setFolders,
  setLeftOpen,
  setRecent,
  setRightOpen,
  setTheme,
  setVimMode,
  theme,
  vault,
} from "./state";
import type { ConfigPayload, FileKind, OxEvent } from "./types";
import { confirmModal, pickFolder, pickFrom, pickHeading, promptModal, showCommandHelp, showHelpPicker, showPalette, showSwitcher, showAgentChanges, showVaultProblems } from "./components/modals";
import { showSettings } from "./components/Settings";
import { openTaskEditor } from "./components/TaskEditor";
import { fileViewFor, isViewPath, panelPlugin, showFileViewLine, syncPlugins } from "./plugins";
import { applyAppearance } from "./appearance";
import { activePanelTab, getPanel, movePanelToSidebar, movePanelToTab, placeMissing, resetSides, restoreSide, showPanel, sideSnapshot, sidebarPanels } from "./sidebars";

// ---------------------------------------------------------------------------------------------
// Basics

export const basename = (p: string) => p.slice(p.lastIndexOf("/") + 1);
export const dirname = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");
export const stem = (p: string) => basename(p).replace(/\.md$/i, "");
export const joinPath = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

export function fileKindOf(path: string): FileKind {
  const f = fileMap().get(path);
  if (f) return f.kind;
  const ext = path.toLowerCase().split(".").pop() ?? "";
  if (isMarkdownPath(path)) return "markdown";
  if (ext === "html" || ext === "htm") return "html";
  if (ext === "ipynb") return "notebook";
  if (["png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "avif", "ico"].includes(ext)) return "image";
  if (ext === "pdf") return "pdf";
  return "other";
}

/** How a tab shows its file. */
export type TabMode = "rendered" | "source" | "live" | "reading";

/** The editor mode for a Markdown or text tab. */
export function editorMode(path: string | null, mode?: TabMode): EditorMode {
  if (!path || !markdownLike(docKind(path))) return "source";
  return mode === "source" || mode === "reading" ? mode : "live";
}

export function tabView(path: string | null, mode?: TabMode): "empty" | "editor" | "html" | "image" | "external" | "view" | "panel" | "fileview" {
  if (!path) return "empty";
  if (panelOf(path)) return "panel";
  if (isViewPath(path)) return "view";
  // A board or a database, unless the tab was switched to the file's text.
  if (!mode && hasFileView(path)) return "fileview";
  const k = fileKindOf(path);
  if (k === "image") return "image";
  if (k === "pdf") return "external";
  if (k === "html") return mode === "source" ? "editor" : "html";
  return "editor";
}

/** Whether a plugin shows this file as something other than text (a board, a database). */
export function hasFileView(path: string | null | undefined): boolean {
  return !!path && !!fileViewFor(fileMap().get(path)?.view, path);
}

export function currentEditor(): TabEditor | undefined {
  const t = activeTab();
  return t ? existingEditor(t.id) : undefined;
}

export function currentView(): EditorView | undefined {
  const ed = currentEditor();
  return ed && document.contains(ed.view.dom) ? ed.view : undefined;
}

export function currentPath(): string | null {
  return activeTab()?.path ?? null;
}

/** The path of the note panels show things about: the active tab's, or while a panel's own tab
 * is active, the note's beside it (see `noteTab`). */
export function notePath(): string | null {
  return noteTab()?.path ?? null;
}

/** The editor of the note panels show things about (see `notePath`). */
export function noteEditor(): TabEditor | undefined {
  const t = noteTab();
  return t ? existingEditor(t.id) : undefined;
}

/** While a panel's own tab is active, make the note beside it active (its pane, and its tab if
 * the panel hid it), so that what a panel does to the note happens where it can be seen. */
export function bringNoteForward() {
  if (!panelOf(activeTab()?.path)) return;
  const t = noteTab();
  const l = t && leafOfTab(t.id);
  if (!t || !l) return;
  markActive(l.id);
  selectTab(l.id, l.tabs.findIndex((x) => x.id === t.id));
}

export function focusActive() {
  // On a phone, the keyboard comes up when the user taps into a note, not on its own.
  if (touchScreen()) return;
  const before = document.activeElement;
  requestAnimationFrame(() => {
    // Never pull focus out of a picker or prompt that opened in the meantime, nor out of an
    // input or pane the user moved to since (e.g. the search box).
    if (modal()) return;
    const now = document.activeElement as HTMLElement | null;
    if (now && now !== before && now !== document.body && !now.closest(".cm-editor") && (now.matches("input, textarea") || now.closest(".sidebar"))) return;
    const leaf = activeLeaf();
    if (!leaf) return;
    const v = currentView();
    const kind = tabView(activeTab(leaf)?.path ?? null, activeTab(leaf)?.mode);
    // Back into the table cell being edited, if there is one.
    if (v && kind === "editor") refocusTable(v) || v.focus();
    else {
      const target =
        document.querySelector<HTMLElement>(`[data-leaf="${leaf.id}"] .pane-body [data-autofocus]`) ??
        document.querySelector<HTMLElement>(`[data-leaf="${leaf.id}"] .pane-body`);
      // Already in the view, on a field of its own (a table tab's cell, say): it stays there.
      if (target && now && now !== target && target.contains(now)) return;
      target?.focus();
    }
  });
}

function destroyTabs(ids: string[]) {
  for (const id of ids) destroyEditor(id);
}

// ---------------------------------------------------------------------------------------------
// Opening notes

export type OpenMode = "current" | "tab" | "split-right" | "split-down";

export interface OpenOpts {
  mode?: OpenMode;
  target?: Target;
  /** Open in this pane, even if it is pinned. */
  leafId?: string;
  record?: boolean;
  focus?: boolean;
}

export async function openPath(path: string, opts: OpenOpts = {}) {
  // On a phone the drawers close to show the note.
  if (narrow()) {
    setLeftOpen(false);
    setRightOpen(false);
  }
  const mode = opts.mode ?? "current";
  let leafId: string;
  let tabId: string;
  if (mode === "split-right" || mode === "split-down") {
    const base = opts.leafId ?? activeLeaf()!.id;
    const leaf = splitLeaf(base, mode === "split-right" ? "row" : "column", path);
    leafId = leaf.id;
    tabId = leaf.tabs[0].id;
  } else {
    leafId = opts.leafId ?? navTarget().leafId;
    const leaf = findLeaf(leafId)!;
    const cur = leaf.tabs[leaf.active];
    // A panel's tab is never replaced: the note goes in a new tab beside it.
    if (mode === "tab" || !cur || panelOf(cur.path)) tabId = addTab(leafId, path).id;
    else {
      tabId = cur.id;
      navigateTab(leafId, cur.id, path, opts.record ?? true);
    }
  }
  markActive(leafId);
  if (!isViewPath(path)) pushRecent(path);
  const tab = findLeaf(leafId)?.tabs.find((t) => t.id === tabId);
  if (tab && tabView(path, tab.mode) === "fileview" && opts.target?.line != null) showFileViewLine(tabId, opts.target.line);
  if (tab && tabView(path, tab.mode) === "editor") {
    try {
      const ed = editorFor(tabId);
      ed.mode = editorMode(path, tab.mode);
      await ed.open(path, opts.target);
    } catch (e) {
      handleOpenError(path, e);
    }
  }
  if (opts.focus !== false) focusActive();
}

export function handleOpenError(path: string, e: unknown) {
  if (e instanceof RpcError && e.code === "not_text") notify(`${path} is not a text file`, "warn");
  else if (e instanceof RpcError && e.code === "not_found") notify(`${path} does not exist`, "warn");
  else notify(`Could not open ${path}: ${(e as Error)?.message ?? e}`, "error");
}

function newNoteFolder(): string {
  const cfg = config()!;
  const loc = cfg.files.new_file_location;
  if (loc === "root") return "";
  if (loc === "folder") return cfg.files.new_file_folder;
  const cur = currentPath();
  return cur && !cur.startsWith(".") ? dirname(cur) : "";
}

/** Turn a typed name into a note path: folder rules, `.md` added when there is no extension. */
export function notePathFor(name: string, folder = newNoteFolder()): string {
  let n = name.trim().replace(/^\/+/, "");
  if (!/\.[a-z0-9]{1,6}$/i.test(n)) n += ".md";
  return n.includes("/") ? n : joinPath(folder, n);
}

/** What a new, empty note starts with (the templates plugin's folder templates), if anything. */
type NewNoteContent = (path: string) => Promise<{ text: string; cursor: number | null } | null>;
let newNoteContent: NewNoteContent | null = null;
export function setNewNoteContent(fn: NewNoteContent | null) {
  newNoteContent = fn;
}

export async function createAndOpen(path: string, opts: OpenOpts = {}, content = "") {
  let cursor: number | null = null;
  if (!fileMap().has(path)) {
    if (!content && newNoteContent && isMarkdownPath(path)) {
      const r = await newNoteContent(path).catch((e) => {
        notify(`Folder template not applied: ${(e as Error)?.message ?? e}`, "warn");
        return null;
      });
      if (r) {
        content = r.text;
        cursor = r.cursor;
      }
    }
    try {
      await api.create(path, content);
      await refreshFiles();
    } catch (e) {
      if (!(e instanceof RpcError && e.code === "exists")) throw e;
    }
  }
  await openPath(path, opts);
  if (cursor != null) {
    const v = currentView();
    if (v) v.dispatch({ selection: { anchor: Math.min(cursor, v.state.doc.length) }, scrollIntoView: true });
  }
}

export async function openByName(name: string, opts: OpenOpts = {}) {
  const r = await api.resolve(name, currentPath() ?? "");
  if (r.path) await openPath(r.path, opts);
  else await createAndOpen(notePathFor(name), opts);
}

export async function followLinkAt(view: EditorView, pos: number, mode: FollowMode | OpenMode = "current") {
  const link = linkAt(view.state, pos);
  if (!link) return false;
  const from = TabEditor.of(view)?.path ?? currentPath() ?? "";
  if (link.kind === "url") {
    // A scheme a plugin opens (the Logbook's `sha256:`), else the browser.
    const handler = urlHandlerFor(link.target);
    if (handler) void handler(link.target, from);
    else window.open(link.target, "_blank", "noopener");
    return true;
  }
  const target: Target | undefined = link.subpath ? { subpath: link.subpath } : undefined;
  if (!link.target) {
    if (target && from && mode !== "current") await openPath(from, { mode, target });
    else if (target) TabEditor.of(view)?.jump(target);
    return true;
  }
  const r = await api.resolve(link.target, from, link.kind === "markdown");
  const leaf = leafOfTab(TabEditor.of(view)?.tabId ?? "");
  if (leaf) markActive(leaf.id);
  if (r.path) await openPath(r.path, { mode, target });
  else if (link.kind === "wiki") await openUnresolved(link.target, from, mode);
  else notify(`No file at ${link.target}`, "warn");
  return true;
}

/** Follow a wikilink to a note that does not exist: a plugin may make it (a literature note
 * from its template); otherwise an empty note next to the linking one. */
async function openUnresolved(target: string, from: string, mode: FollowMode | OpenMode | undefined) {
  for (const h of linkHandlersList()) {
    let p: string | null = null;
    try {
      p = await h(target, from);
    } catch (e) {
      notify(`${(e as Error)?.message ?? e}`, "error");
      return;
    }
    if (p) {
      await refreshFiles();
      await openPath(p, { mode });
      return;
    }
  }
  await createAndOpen(notePathFor(target, from ? dirname(from) : ""), { mode });
}

// ---------------------------------------------------------------------------------------------
// Files

let filesTimer: number | undefined;
export async function refreshFiles() {
  const f = await api.files();
  setFiles(f.files);
  setFolders(f.folders);
}
function scheduleFilesRefresh() {
  clearTimeout(filesTimer);
  filesTimer = window.setTimeout(() => void refreshFiles(), 120);
}

export async function newNote() {
  const folder = newNoteFolder();
  const name = await promptModal({ title: "New note", value: "", placeholder: folder ? `Name (in ${folder}/), or a path` : "Name, or a path" });
  if (!name) return;
  await createAndOpen(notePathFor(name, folder));
}

export async function newNoteIn(folder: string) {
  const name = await promptModal({ title: `New note in ${folder || "/"}`, value: "" });
  if (name) await createAndOpen(notePathFor(name, folder));
}

export async function newFolder(parent = "") {
  // The caret after the parent folder, so the name typed goes in it (selecting the prefix, as
  // prompts do, made a typed name replace it and the folder land at the top of the vault).
  const value = parent ? `${parent}/` : "";
  const name = await promptModal({ title: "New folder", value, select: [value.length, value.length] });
  if (!name) return;
  await api.createFolder(name.replace(/^\/+|\/+$/g, ""));
  await refreshFiles();
}

/** Add `alias` to a note's `aliases`, through the property writer. */
export async function addAlias(path: string, alias: string) {
  const meta = await api.meta(path);
  const aliases = meta.aliases ?? [];
  if (!aliases.includes(alias)) await api.setProperty(path, "aliases", [...aliases, alias]);
  notify(`"${alias}" is now an alias of ${basename(path).replace(/\.md$/i, "")}.`);
}

/** A rename, move or trash a check refused: a link in a sealed entry would change (`sealed`,
 * with the `path` asked about), or a guard keeps its file where it is, as a logbook keeps a
 * sealed entry (`problems`). An error notice that stays, with a button to add the name asked
 * for as an alias where that helps. True when `e` was such a refusal. */
export function refusalNotice(e: unknown): boolean {
  if (!(e instanceof RpcError) || !e.data) return false;
  const { path, alias, sealed, problems } = e.data as { path?: string; alias?: string; sealed?: unknown; problems?: unknown };
  if (!Array.isArray(sealed) && !Array.isArray(problems)) return false;
  const button = alias && typeof path === "string" ? { label: `Add "${alias}" as an alias`, run: () => void addAlias(path, alias) } : undefined;
  notify(e.message, "error", 0, button);
  return true;
}

export async function renamePath(path: string, to: string) {
  if (path === to) return;
  await flushAll();
  let r;
  try {
    r = await api.rename(path, to);
  } catch (e) {
    if (refusalNotice(e)) return;
    throw e;
  }
  applyMoves(r.moves);
  moveDocs(r.moves);
  setRecent((rs) => rs.map((p) => r.moves.find(([a]) => a === p)?.[1] ?? p));
  await refreshFiles();
  const n = r.updated.length;
  notify(n ? `Renamed. Updated links in ${n} note${n === 1 ? "" : "s"}.` : "Renamed.");
  if (r.skipped.length) notify(`Not updated (changed during the rename): ${r.skipped.join(", ")}`, "warn");
}

export async function renameInteractive(path = currentPath()) {
  if (!path) return;
  const isFolder = !fileMap().has(path);
  const ext = isFolder ? "" : (/\.[^./]+$/.exec(path)?.[0] ?? "");
  const shown = ext === ".md" ? path.slice(0, -3) : path;
  const nameStart = shown.lastIndexOf("/") + 1;
  // The name is selected without its extension (`Talk` of `Talk.qmd`), so typing keeps it.
  const nameEnd = ext && ext !== ".md" && shown.length - ext.length > nameStart ? shown.length - ext.length : shown.length;
  const value = await promptModal({ title: isFolder ? "Rename folder" : "Rename", value: shown, select: [nameStart, nameEnd] });
  if (!value || value === shown) return;
  let to = value.trim().replace(/^\/+/, "");
  if (ext === ".md" && !/\.md$/i.test(to)) to += ".md";
  await renamePath(path, to);
}

export async function moveInteractive(path = currentPath()) {
  if (!path) return;
  const folder = await pickFolder(`Move ${basename(path)} to…`);
  if (folder == null) return;
  await renamePath(path, joinPath(folder, basename(path)));
}

export async function trashPath(path: string) {
  const isFolder = !fileMap().has(path);
  if (isFolder && !(await confirmModal(`Move the folder ${path} and everything in it to .trash?`))) return;
  const under = (p: string | null) => !!p && (p === path || p.startsWith(path + "/"));
  await flushAll();
  let r;
  try {
    r = await api.trash(path);
  } catch (e) {
    if (refusalNotice(e)) return;
    throw e;
  }
  for (const leaf of leaves()) {
    for (const t of [...leaf.tabs]) if (under(t.path)) destroyTabs(closeTab(leaf.id, t.id));
  }
  await refreshFiles();
  notify(`Moved to ${r.trashed_to}`);
}

// ---------------------------------------------------------------------------------------------
// Daily notes and templates

function dailyConfigured(): boolean {
  const d = config()?.daily;
  return !!d && (!!d.folder || !!d.template);
}

/** Daily commands act on a pinned daily pane in place; otherwise they navigate normally. */
/** Daily notes open in the active pane, in its current tab. In a pinned pane whose tab shows
 * some other note, they open in a new tab there, so the pinned note stays. */
async function openDaily(path: string) {
  const leaf = activeLeaf();
  if (!leaf) return openPath(path);
  const tab = activeTab(leaf);
  if (leaf.pinned && tab?.path && tab.path !== path) {
    const meta = await api.meta(tab.path).catch(() => null);
    if (!meta?.daily_date) return openPath(path, { leafId: leaf.id, mode: "tab" });
  }
  await openPath(path, { leafId: leaf.id });
}

export async function dailyToday() {
  const r = await api.dailyOpen();
  if (r.created) await refreshFiles();
  await openDaily(r.path);
}

export async function dailyStep(dir: -1 | 1) {
  const r = await api.dailyAdjacent(currentPath(), dir);
  if (!r.path) {
    notify(dir < 0 ? "No earlier daily note" : "No later daily note");
    return;
  }
  await openDaily(r.path);
}

// ---------------------------------------------------------------------------------------------
// Config, keymap, vimrc

export function applyConfigPayload(p: ConfigPayload, initial = false) {
  const prev = config();
  setConfig(p.config);
  setUserBindings(p.keymap.bindings);
  const vr = applyVimrc(p.vimrc?.text ?? null, p.obsidian_commands);
  const issues = [...p.warnings, ...p.keymap.errors, ...vr.errors];
  for (const w of issues.slice(0, 5)) notify(w, "warn");
  if (issues.length > 5) notify(`… and ${issues.length - 5} more configuration problems`, "warn");
  const c = conflicts();
  if (c.length) {
    notify(`Hotkey conflicts: ${c.map((x) => `${x.binding} → ${x.commands.join(", ")}`).join("; ")}`, "warn");
  }
  applyAppearance(p.config.appearance);
  document.documentElement.style.setProperty(
    "--readable-width",
    p.config.editor.readable_line_length > 0 ? `calc(${p.config.editor.readable_line_length}ch + 56px)` : "none",
  );
  if (!initial && prev && JSON.stringify(prev.editor) !== JSON.stringify(p.config.editor)) {
    for (const ed of allEditors()) ed.rebuild();
  }
  syncPlugins();
}

// Settings changed from Settings are applied at once; the file watcher's reload that follows
// should not announce itself.
let quietConfigUntil = 0;

/** Write settings (dotted keys; null restores the default) and apply the result. */
export async function saveSettings(values: Record<string, unknown>) {
  quietConfigUntil = Date.now() + 3000;
  try {
    applyConfigPayload(await api.configSet(values));
  } catch (e) {
    notify(`Setting not saved: ${(e as Error)?.message ?? e}`, "error");
  }
}

/** Add, change, rename or remove someone in `[people."Name"]` (P14). Returns whether
 * it was saved. */
export async function savePerson(name: string, values: Record<string, unknown>, opts: { rename?: string; remove?: boolean } = {}): Promise<boolean> {
  quietConfigUntil = Date.now() + 3000;
  try {
    applyConfigPayload(await api.peopleSet(name, values, opts));
    return true;
  } catch (e) {
    notify(`Not saved: ${(e as Error)?.message ?? e}`, "error");
    return false;
  }
}

/** Open a plugin view (`ox:<id>`), or switch to it if a tab already shows it. */
export async function openView(id: string, mode: OpenMode = "tab") {
  const path = `ox:${id}`;
  for (const l of leaves()) {
    const i = l.tabs.findIndex((t) => t.path === path);
    if (i >= 0) {
      markActive(l.id);
      selectTab(l.id, i);
      focusActive();
      return;
    }
  }
  const cur = activeTab();
  await openPath(path, { mode: cur?.path ? mode : "current" });
}

/** Open a plugin view in a new tab with a starting state (a filter, say), beside the active pane. */
export function openViewWith(id: string, state: Record<string, unknown>, where: "split-right" | "tab" = "split-right") {
  const base = activeLeaf();
  if (!base) return;
  const leafId = where === "split-right" && activeTab(base)?.path ? splitLeaf(base.id, "row", null).id : navTarget().leafId;
  addTab(leafId, `ox:${id}`, undefined, state);
  markActive(leafId);
  focusActive();
}

async function reloadConfig(quiet = false) {
  applyConfigPayload(await api.config());
  if (!quiet) notify("Configuration reloaded");
}

async function openConfigFile(file: "config" | "keymap" | "vimrc") {
  if (file === "vimrc" && vault()?.vimrc) {
    const p = (await api.config()).vimrc?.path;
    if (p) return openPath(p);
  }
  const r = await api.ensureConfig(file);
  await openPath(r.path);
}

// ---------------------------------------------------------------------------------------------
// Workspace

interface SavedTab {
  path: string | null;
  mode?: TabMode;
  /** A plugin view's own state. */
  view?: Record<string, unknown>;
}
type SavedNode =
  | { type: "leaf"; pinned: boolean; active: number; tabs: SavedTab[] }
  | { type: "split"; dir: "row" | "column"; sizes: number[]; children: SavedNode[] };

function serializeNode(n: LayoutNode): SavedNode {
  if (n.type === "leaf") return { type: "leaf", pinned: n.pinned, active: n.active, tabs: n.tabs.map((t) => ({ path: t.path, mode: t.mode, ...(t.view ? { view: t.view } : {}) })) };
  return { type: "split", dir: n.dir, sizes: [...n.sizes], children: n.children.map(serializeNode) };
}

function exists(path: string | null) {
  if (!path) return false;
  // A panel's tab, while the panel is there (its plugin on).
  const panel = panelOf(path);
  if (panel != null) return !!getPanel(panel);
  return fileMap().has(path) || path.startsWith(".ox/") || isViewPath(path);
}

function deserializeNode(n: SavedNode, seen = new Set<string>()): LayoutNode | null {
  if (n.type === "leaf") {
    // A panel is in one tab at most.
    const once = (p: string | null) => !panelOf(p) || (!seen.has(p!) && !!seen.add(p!));
    const tabs = n.tabs.filter((t) => exists(t.path) && once(t.path)).map((t) => ({ ...newTab(t.path), mode: t.mode, view: t.view }));
    const leaf = newLeaf(tabs, n.pinned);
    leaf.active = Math.min(n.active, Math.max(0, tabs.length - 1));
    return leaf;
  }
  const built = n.children.map((c) => deserializeNode(c, seen));
  const children = built.filter((c): c is LayoutNode => !!c);
  if (!children.length) return null;
  if (children.length === 1) return children[0];
  const sizes = built.map((c, i) => (c ? n.sizes[i] ?? 1 : null)).filter((s): s is number => s != null);
  return { type: "split", id: `s${Math.random().toString(36).slice(2)}`, dir: n.dir, children, sizes: sizes.length === children.length ? sizes : children.map(() => 1) };
}

export function workspaceSnapshot() {
  const ls = leaves();
  return {
    version: 1,
    layout: serializeNode(layout.root),
    active: Math.max(0, ls.findIndex((l) => l.id === activeLeafId())),
    // Only ever the active pane is zoomed.
    ...(zoomedLeafId() ? { zoomed: true } : {}),
    left: sideSnapshot("left"),
    right: sideSnapshot("right"),
    expanded: [...expanded()],
    recent: recent().slice(0, 30),
    theme: theme(),
    named: namedWorkspaces(),
    current: currentWorkspace(),
  };
}

let lastSaved = "";
let wsTimer: number | undefined;
let wsPending: (() => void) | null = null;
export function scheduleSaveWorkspace(snapshot: ReturnType<typeof workspaceSnapshot>) {
  const json = JSON.stringify(snapshot);
  // Back to what was saved last: a save still waiting (of a layout in between, such as a tab
  // opened and closed again) must not happen.
  clearTimeout(wsTimer);
  wsPending = null;
  if (json === lastSaved) return;
  const save = () => {
    wsPending = null;
    lastSaved = json;
    api.saveWorkspace(snapshot).catch((e) => console.warn("workspace not saved", e));
  };
  wsPending = save;
  wsTimer = window.setTimeout(save, 1500);
}

/** Make a save still waiting now: the page is going away (a reload, the window closing, the
 * app sent to the background), and a layout changed just before must not be lost. */
export function flushWorkspaceSave() {
  clearTimeout(wsTimer);
  wsPending?.();
}

/** Restore a saved layout. `full` also restores saved workspaces and the current name. */
export function restoreWorkspace(ws: any, full = true): boolean {
  if (!ws || ws.version !== 1 || !ws.layout) return false;
  const root = deserializeNode(ws.layout);
  if (!root) return false;
  replaceLayout(root);
  const ls = leaves();
  markActive(ls[Math.min(ws.active ?? 0, ls.length - 1)].id);
  if (ws.zoomed === true && !narrow()) toggleZoom(activeLeafId());
  if (ws.left) restoreSide("left", ws.left);
  if (ws.right) restoreSide("right", ws.right);
  placeMissing();
  if (full && ws.named && typeof ws.named === "object") setNamedWorkspaces(ws.named);
  if (full && typeof ws.current === "string") setCurrentWorkspace(ws.current);
  if (Array.isArray(ws.expanded)) setExpanded(new Set<string>(ws.expanded));
  if (Array.isArray(ws.recent)) setRecent(ws.recent.filter((p: string) => fileMap().has(p)));
  if (ws.theme === "light" || ws.theme === "dark") setTheme(ws.theme);
  lastSaved = JSON.stringify(workspaceSnapshot());
  return true;
}

/** Today's daily note pinned on the left, an empty pane on the right. */
export async function defaultLayout() {
  if (!dailyConfigured() || !config()!.daily.open_on_startup) return;
  const r = await api.dailyOpen();
  if (r.created) await refreshFiles();
  if (narrow()) {
    // A phone: today's note in the one pane.
    replaceLayout(newLeaf([newTab(r.path)]));
    pushRecent(r.path);
    return;
  }
  const left = newLeaf([newTab(r.path)], true);
  const right = newLeaf();
  replaceLayout({ type: "split", id: "s-root", dir: "row", children: [left, right], sizes: [1, 1.4] });
  markActive(right.id);
  pushRecent(r.path);
}

/** On startup, move a pinned daily note forward to today. */
export async function advancePinnedDaily() {
  if (!dailyConfigured() || !config()!.daily.open_on_startup) return;
  const pinned = leaves().find((l) => l.pinned && activeTab(l)?.path);
  if (!pinned) return;
  const tab = activeTab(pinned)!;
  const meta = await api.meta(tab.path!).catch(() => null);
  if (!meta?.daily_date || meta.daily_date === vault()!.today) return;
  const r = await api.dailyOpen();
  if (r.created) await refreshFiles();
  navigateTab(pinned.id, tab.id, r.path);
}

// ---------------------------------------------------------------------------------------------
// Events from the core

export async function handleEvent(e: OxEvent) {
  switch (e.type) {
    case "file":
      if (e.change !== "modified") scheduleFilesRefresh();
      await handleFileEvent(e);
      emitFileEvent(e);
      break;
    case "renamed":
      if (e.moves) {
        applyMoves(e.moves);
        moveDocs(e.moves);
      }
      scheduleFilesRefresh();
      emitFileEvent(e);
      break;
    case "tree":
      scheduleFilesRefresh();
      emitIndexChange();
      break;
    case "config":
      if (e.file === "tags" || e.file === "schemas") {
        refreshNoteChecks();
        break;
      }
      if (e.file === "extensions") {
        await syncExtensions();
        break;
      }
      if (e.file === "flashcards") {
        emitFlashcards();
        break;
      }
      await reloadConfig(true);
      if (e.file === "config" && Date.now() < quietConfigUntil) break;
      notify(`Reloaded ${e.file === "vimrc" ? "vimrc" : e.file === "keymap" ? "keymap" : "configuration"}`);
      break;
    case "resync":
      scheduleFilesRefresh();
      for (const d of openDocs()) d.refresh().catch(() => {});
      emitAgentResync();
      break;
    case "connection":
      setConnected(!!e.connected);
      if (e.connected) emitAgentResync();
      break;
    case "ui_request":
      void handleUiRequest(e);
      break;
    case "term":
    case "term_exit":
      emitTermEvent(e);
      break;
    case "agent":
      emitAgentEvent(e);
      break;
    case "kernel":
      handleKernelEvent(e);
      break;
    case "library":
      emitLibraryChange();
      break;
    case "sources":
      emitIndexChange();
      emitSourcesEvent(e);
      break;
  }
}

// ---------------------------------------------------------------------------------------------
// Editor environment (callbacks from CodeMirror)

const vimModes = new WeakMap<EditorView, string>();

function countWords(view: EditorView): number {
  const text = view.state.doc.toString();
  const m = text.match(/[\p{L}\p{N}][\p{L}\p{N}'’-]*/gu);
  return m ? m.length : 0;
}
let wordTimer: number | undefined;
let docTimer: number | undefined;

export const editorEnv: EditorEnv = {
  pathOf: (view) => TabEditor.of(view)?.path ?? null,
  follow: (view, pos, mode) => void followLinkAt(view, pos, mode),
  update: (view, u) => {
    if (!view.hasFocus && !u.docChanged) return;
    if (u.docChanged || u.selectionSet || u.focusChanged) setEditorTick((n) => n + 1);
    if (u.docChanged) {
      clearTimeout(docTimer);
      docTimer = window.setTimeout(() => setDocTick((n) => n + 1), 150);
    }
    if (view.hasFocus && (u.selectionSet || u.docChanged || u.focusChanged)) {
      const head = view.state.selection.main.head;
      const line = view.state.doc.lineAt(head);
      setCursorInfo((c) => ({ line: line.number, col: head - line.from + 1, words: c?.words ?? 0 }));
      clearTimeout(wordTimer);
      wordTimer = window.setTimeout(() => setCursorInfo((c) => (c ? { ...c, words: countWords(view) } : c)), 300);
    }
  },
  focus: (view) => {
    const ed = TabEditor.of(view);
    if (ed) noteFocused(ed.tabId);
    const leaf = ed && leafOfTab(ed.tabId);
    if (leaf && leaf.id !== activeLeafId()) markActive(leaf.id);
    setVimMode(vimModes.get(view) ?? "normal");
    setEditorTick((n) => n + 1);
  },
  vimMode: (view, mode) => {
    vimModes.set(view, mode);
    if (view.hasFocus) setVimMode(mode);
  },
};
configureEditors(editorEnv);

host.open = (path, opts = {}) => void openPath(path, { mode: opts.mode, target: opts.line != null ? { line: opts.line } : undefined });
host.follow = (target, from, opts = {}) => void followTarget(target, from, opts);
host.search = (q) => openSearch(q);
host.reveal = (path) => revealInTree(path);
host.prompt = (title, value) => promptModal({ title, value });
host.notify = (text, kind) => void notify(text, kind);
host.command = (id, arg) => void runCommand(id, arg);
host.exists = (name) => linkNameResolves(name, linkNames());
host.byId = (id) => filesById().get(id);
host.editTask = (t, focus) => openTaskEditor(t, { focus });

/** Follow a link given as text (from rendered previews, task lists, query results). */
export async function followTarget(target: string, from: string, opts: { markdown?: boolean; mode?: OpenMode; subpath?: string } = {}) {
  let t = target;
  let subpath = opts.subpath;
  const hashAt = t.indexOf("#");
  if (hashAt >= 0 && !opts.markdown) {
    subpath = t.slice(hashAt);
    t = t.slice(0, hashAt);
  }
  if (opts.markdown && hashAt >= 0) {
    subpath = decodeURIComponent(t.slice(hashAt));
    t = t.slice(0, hashAt);
  }
  if (opts.markdown) t = decodeURIComponent(t);
  const target_: Target | undefined = subpath ? { subpath } : undefined;
  if (!t) {
    if (target_ && from && opts.mode && opts.mode !== "current") return openPath(from, { mode: opts.mode, target: target_ });
    const ed = currentEditor();
    if (ed && target_) ed.jump(target_);
    return;
  }
  const r = await api.resolve(t, from, !!opts.markdown);
  if (r.path) await openPath(r.path, { mode: opts.mode, target: target_ });
  else if (!opts.markdown) await openUnresolved(t, from, opts.mode);
  else notify(`No file at ${t}`, "warn");
}

// ---------------------------------------------------------------------------------------------
// Commands

function onActive<T>(fn: (leaf: Leaf) => T): T | undefined {
  const leaf = activeLeaf();
  return leaf ? fn(leaf) : undefined;
}

function focusLeaf(id: string | null) {
  if (!id) return;
  markActive(id);
  focusActive();
}

/** Move to the pane beside the active one. A zoomed pane unzooms first, as in tmux, so the
 * panes are where they show; with no pane that way, it stays zoomed. */
function focusDir(dir: "left" | "right" | "up" | "down") {
  const zoomed = zoomedLeafId();
  if (zoomed) setZoom(null);
  const id = neighbour(dir);
  if (!id && zoomed) setZoom(zoomed);
  focusLeaf(id);
}

function zoomActive() {
  onActive((l) => {
    if (narrow()) return void notify("On a phone the pane already fills the screen");
    if (zoomedLeafId() !== l.id && leaves().length < 2) return void notify("There is only one pane");
    toggleZoom(l.id);
    focusActive();
  });
}

function stepTab(dir: 1 | -1) {
  onActive((l) => {
    if (l.tabs.length > 1) selectTab(l.id, l.active + dir);
    focusActive();
  });
}

function closeActiveTab() {
  onActive((l) => {
    const t = activeTab(l);
    if (!t) {
      if (leaves().length > 1) destroyTabs(closeLeaf(l.id));
      focusActive();
      return;
    }
    const panel = panelOf(t.path);
    if (panel) return notify(`${panelStays(panel)}.`, "info", 6000);
    destroyTabs(closeTab(l.id, t.id));
    focusActive();
  });
}

function panelName(id: string): string {
  return getPanel(id)?.title ?? id;
}

/** Why a panel's tab stays open, and how it goes. */
function panelStays(id: string): string {
  const plugin = panelPlugin(id);
  return `The ${panelName(id)} panel stays open: “Move panel back to the sidebar” puts it back${plugin ? `, and turning off the ${plugin.name} plugin closes it` : ""}`;
}

/** Close a pane, unless it holds a panel's tab. */
function closePane(l: Leaf, quiet = false): boolean {
  const held = panelsIn(l);
  if (held.length) {
    if (!quiet) notify(`This pane holds the ${held.map(panelName).join(" and ")} panel${held.length > 1 ? "s" : ""}, so it stays. ${panelStays(held[0])}.`, "info", 6000);
    return false;
  }
  destroyTabs(closeLeaf(l.id));
  return true;
}

/** Move a panel from a sidebar into a tab of the active pane: the one named, or one picked. */
async function panelToTab(id?: unknown) {
  let panel = typeof id === "string" && id ? id : null;
  if (!panel) {
    const choices = sidebarPanels();
    if (!choices.length) return notify("Every panel is in a tab already", "info", 2000);
    const title = await pickFrom("Move which panel to a tab?", choices.map((p) => p.title));
    panel = choices.find((p) => p.title === title)?.id ?? null;
    if (!panel) return focusActive();
  }
  if (!getPanel(panel)) return notify(`No panel “${panel}”`, "warn");
  const leaf = activeLeaf() ?? findLeaf(navTarget().leafId);
  if (leaf) movePanelToTab(panel, leaf.id);
  focusActive();
}

/** Send the active tab's panel (or the one named, or one picked) back to its sidebar. */
async function panelToSidebar(id?: unknown) {
  let panel = typeof id === "string" && id ? id : activePanelTab();
  if (!panel) {
    const inTabs = leaves().flatMap((l) => panelsIn(l));
    if (!inTabs.length) return notify("No panel is in a tab", "info", 2000);
    const title = inTabs.length === 1 ? panelName(inTabs[0]) : await pickFrom("Move which panel back to the sidebar?", inTabs.map(panelName));
    panel = inTabs.find((p) => panelName(p) === title) ?? null;
    if (!panel) return focusActive();
  }
  if (!movePanelToSidebar(panel)) notify(`The ${panelName(panel)} panel is not in a tab`, "info", 2000);
  focusActive();
}

/** The last closed tab, back in its pane at its place (or in the pane notes open in), showing
 * what it showed: a note at the place it was left, with its history, or a view as it was. A note
 * since deleted is passed over. */
function reopenTab() {
  const r = reopenClosedTab(
    (path) => isViewPath(path) || fileMap().has(path),
    () => navTarget().leafId,
  );
  if (!r) return notify("No closed tab to reopen", "info", 2000);
  markActive(r.leafId);
  if (r.tab.path && !isViewPath(r.tab.path)) pushRecent(r.tab.path);
  focusActive();
}

async function navStep(dir: -1 | 1) {
  const l = activeLeaf();
  const t = activeTab(l);
  if (!l || !t) return;
  const path = historyStep(l.id, t.id, dir);
  if (!path) return;
  if (tabView(path) === "editor") await editorFor(t.id).open(path).catch((e) => handleOpenError(path, e));
  focusActive();
}

export function splitActive(dir: "split-right" | "split-down") {
  const path = currentPath();
  if (path) void openPath(path, { mode: dir });
  else {
    const leaf = splitLeaf(activeLeaf()!.id, dir === "split-right" ? "row" : "column", null);
    focusLeaf(leaf.id);
  }
}

function withView(fn: (v: EditorView) => void) {
  const v = currentView();
  if (v) fn(v);
  else notify("No editor is focused", "warn");
}

/** The section the cursor is in, made a note of its own with a link in its place. */
async function extractHeading(v: EditorView) {
  const path = TabEditor.of(v)?.path;
  if (!path || !isMarkdownPath(path)) return notify("Open a Markdown note first", "warn");
  const doc = v.state.doc;
  const all = headingsOf(v.state);
  const h = all[currentHeading(all, doc.lineAt(v.state.selection.main.head).to)];
  if (!h) return notify("The cursor is not under a heading", "warn");
  const raw = doc.line(h.line + 1).text;
  const folder = newNoteFolder();
  const name = await promptModal({
    title: `Extract "${h.text}" into a note`,
    value: noteNameFrom(h.text),
    placeholder: folder ? `Name (in ${folder}/), or a path` : "Name, or a path",
  });
  if (!name?.trim()) return;
  // A heading may end like a file name ("Ox 1.16"): the new file is a note all the same.
  const typed = notePathFor(name, folder);
  const to = isMarkdownPath(typed) ? typed : `${typed}.md`;
  try {
    // From what is on the screen; the core checks that the heading is still there.
    await flushAll();
    const d = await api.extractSection(path, h.line, raw, to);
    await refreshFiles();
    const undo = async () => {
      try {
        // The text is back before the note goes.
        await flushAll();
        await api.tasksUpdateMany(d.undo);
        await api.trash(to);
        await refreshFiles();
        notify("Undone");
      } catch (e) {
        notify(`Not undone: ${(e as Error)?.message ?? e}`, "error");
      }
    };
    notify(`Extracted into ${to}`, "info", 9000, { label: "Undo", run: () => void undo() });
    if (d.skipped?.length) notify(`Links to this section in ${d.skipped.join(", ")} were left as they are: a logbook looks after them.`, "warn");
  } catch (e) {
    if (e instanceof RpcError && e.code === "exists") notify(`${to} exists already: choose another name`, "warn");
    else notify(`Not extracted: ${(e as Error)?.message ?? e}`, "error");
  }
}

/** To the metadata of the section the cursor is in (P26), made if there is none. */
function editSectionMeta(v: EditorView) {
  const doc = v.state.doc;
  const all = headingsOf(v.state);
  const h = all[currentHeading(all, doc.lineAt(v.state.selection.main.head).to)];
  if (!h) return notify("The cursor is not under a heading", "warn");
  const line = (n: number) => doc.line(n + 1).text;
  const setext = !/^\s{0,3}#/.test(line(h.line));
  const e = editMeta(line, doc.lines, h.line + (setext ? 1 : 0));
  if ("goto" in e) v.dispatch({ selection: { anchor: doc.line(e.goto + 1).from }, scrollIntoView: true });
  else {
    const at = doc.line(e.after + 1).to;
    const cursor = at + e.insert.split("\n").slice(0, e.cursor).join("\n").length + 1;
    v.dispatch({ changes: { from: at, insert: e.insert }, selection: { anchor: cursor }, scrollIntoView: true });
  }
  v.focus();
}

/** A table command on the cell being edited, or the table the cursor is in. */
function tableOp(op: TableOp) {
  if (tableTabCommand(op)) return;
  withView((v) => {
    if (v.state.readOnly || currentEditor()?.mode === "reading") return;
    if (!tableCommand(v, op)) notify("The cursor is not in a table", "warn");
  });
}

function editTableCells(v: EditorView) {
  if (tableTabCommand("edit")) return;
  if (currentEditor()?.mode !== "live") return notify("Table cells are edited in place in live preview", "warn");
  if (!editTableAtCursor(v)) notify("The cursor is not in a table", "warn");
}

/** Toggle checkbox (Ctrl+L) on every line the selection touches: plain lines and list items
 * become tasks, and tasks are completed or reopened as clicking their checkbox does. */
async function toggleChecklist(v: EditorView) {
  if (v.state.readOnly) return;
  const doc = v.state.doc;
  const numbers = new Set<number>();
  for (const r of v.state.selection.ranges) {
    const first = doc.lineAt(r.from).number;
    // A selection ending at the start of a line does not take that line.
    const last = r.to > r.from && doc.lineAt(r.to).from === r.to ? doc.lineAt(r.to).number - 1 : doc.lineAt(r.to).number;
    for (let n = first; n <= Math.max(first, last); n++) numbers.add(n);
  }
  const lines = [...numbers].map((n) => ({ n, text: doc.line(n).text }));
  let toggled: (string[] | null)[];
  try {
    toggled = await Promise.all(lines.map((l) => (checklistAction(l.text).kind === "toggle" ? api.tasksToggleText(l.text).then((r) => r.lines) : null)));
  } catch (e) {
    notify(`Could not toggle the task: ${(e as Error)?.message ?? e}`, "error");
    return;
  }
  // The note may have changed while the core worked: only lines still as they were change.
  const now = v.state.doc;
  const changes: Change[] = [];
  lines.forEach((l, i) => {
    if (l.n > now.lines || now.line(l.n).text !== l.text) return;
    const at = now.line(l.n).from;
    const act = checklistAction(l.text);
    if (act.kind === "insert") changes.push({ from: at + act.at, to: at + act.at, insert: act.text });
    else if (toggled[i]) changes.push(...lineChanges(at, l.text, toggled[i]!.join("\n")));
  });
  if (!changes.length) return;
  const set = v.state.changes(changes);
  // A cursor where a checkbox goes in ends up after it.
  v.dispatch({ changes: set, selection: v.state.selection.map(set, 1), userEvent: "input.checklist", scrollIntoView: true });
}

/** Toggle the active tab between live preview and `target` ("source" or "reading"). */
function toggleMode(target: "source" | "reading") {
  onActive((l) => {
    const t = activeTab(l);
    if (!t?.path) return;
    // A board or a database: between it and its text.
    if (hasFileView(t.path)) {
      const next: TabMode | undefined = t.mode ? undefined : markdownLike(docKind(t.path)) ? target : "source";
      setTab(l.id, t.id, { mode: next });
      if (next && markdownLike(docKind(t.path))) existingEditor(t.id)?.setMode(editorMode(t.path, next));
      focusActive();
      return;
    }
    const kind = docKind(t.path);
    let next: TabMode;
    if (kind === "html") next = target === "source" && t.mode !== "source" ? "source" : "rendered";
    else if (markdownLike(kind)) next = editorMode(t.path, t.mode) === target ? "live" : target;
    else return;
    setTab(l.id, t.id, { mode: next });
    if (markdownLike(kind)) existingEditor(t.id)?.setMode(editorMode(t.path, next));
    else if (next === "source") void editorFor(t.id).open(t.path).catch((e) => handleOpenError(t.path!, e)).then(focusActive);
    focusActive();
  });
}

function selectionText(): string {
  const v = currentView();
  if (!v) return "";
  const { from, to } = v.state.selection.main;
  return v.state.sliceDoc(from, to).split("\n")[0].slice(0, 200);
}

export function openSearch(q?: string) {
  showPanel("search");
  if (q) setSearchQuery(q);
  // The pane renders synchronously, so focus now: keys typed right away must not be lost.
  const focus = () => {
    const input = document.querySelector<HTMLInputElement>(".search-pane .search-input");
    input?.focus();
    input?.select();
    return !!input;
  };
  if (!focus()) requestAnimationFrame(focus);
}

function showRight(id: string) {
  showPanel(id);
  if (id === "outline") requestAnimationFrame(() => document.querySelector<HTMLElement>(".outline input")?.focus());
}

// Named workspaces

async function saveWorkspaceAs() {
  const name = await promptModal({ title: "Save workspace as", value: currentWorkspace() ?? "" });
  if (!name?.trim()) return;
  const snap = workspaceSnapshot();
  setNamedWorkspaces((w) => ({ ...w, [name.trim()]: { layout: snap.layout, active: snap.active, left: snap.left, right: snap.right } }));
  setCurrentWorkspace(name.trim());
  notify(`Saved workspace "${name.trim()}"`);
}

async function pickWorkspace(title: string): Promise<string | null> {
  const names = Object.keys(namedWorkspaces()).sort();
  if (!names.length) {
    notify("No saved workspaces yet. Use \"Save workspace as…\" first.");
    return null;
  }
  return pickFrom(title, names);
}

async function loadWorkspace() {
  const name = await pickWorkspace("Load workspace");
  if (!name) return;
  // Keep the workspace we leave up to date, as Obsidian's "save and load" does.
  const cur = currentWorkspace();
  if (cur && cur !== name) {
    const snap = workspaceSnapshot();
    setNamedWorkspaces((w) => ({ ...w, [cur]: { layout: snap.layout, active: snap.active, left: snap.left, right: snap.right } }));
  }
  const ws = namedWorkspaces()[name] as any;
  for (const l of leaves()) for (const t of l.tabs) destroyEditor(t.id);
  if (restoreWorkspace({ version: 1, ...ws, expanded: [...expanded()], recent: recent(), theme: theme() }, false)) {
    setCurrentWorkspace(name);
    notify(`Loaded workspace "${name}"`);
    focusActive();
  }
}

async function deleteWorkspace() {
  const name = await pickWorkspace("Delete workspace");
  if (!name) return;
  setNamedWorkspaces((w) => {
    const n = { ...w };
    delete n[name];
    return n;
  });
  if (currentWorkspace() === name) setCurrentWorkspace(null);
  notify(`Deleted workspace "${name}"`);
}

export function registerCommands() {
  register(
    { id: "palette:open", title: "Open command palette", run: () => showPalette() },
    { id: "help:command", title: "Help: explain a command", run: (id?: string) => (typeof id === "string" && id ? showCommandHelp(id) : showHelpPicker()) },
    { id: "switcher:open", title: "Quick switcher: open a note", run: () => showSwitcher() },
    { id: "outline:jump", title: "Jump to heading in this note", run: () => pickHeading() },

    { id: "file:new", title: "New note", run: newNote },
    { id: "file:new-folder", title: "New folder", run: () => newFolder(dirname(currentPath() ?? "")) },
    { id: "file:rename", title: "Rename note", run: () => renameInteractive() },
    { id: "file:move", title: "Move note to folder", run: () => moveInteractive() },
    { id: "file:delete", title: "Move note to trash", run: () => currentPath() && trashPath(currentPath()!) },
    { id: "file:save", title: "Save", run: () => currentPath() && getDoc(currentPath()!)?.save() },
    { id: "file:save-all", title: "Save all", run: flushAll },
    { id: "file:reload", title: "Reload from disk (discard unsaved edits)", run: () => currentPath() && getDoc(currentPath()!)?.reload() },
    { id: "file:keep-mine", title: "Keep my version (overwrite the file on disk)", run: () => currentPath() && getDoc(currentPath()!)?.save(true) },
    {
      id: "file:compare",
      title: "Compare my unsaved version with the file on disk",
      run: async () => {
        const d = currentPath() ? getDoc(currentPath()!) : undefined;
        if (!d) return notify("Open a note first", "warn");
        const { openMergeDialog } = await import("./components/MergeDialog");
        await openMergeDialog(d);
      },
    },
    {
      id: "file:copy-path",
      title: "Copy file path",
      run: async () => {
        const p = currentPath();
        if (!p) return;
        await navigator.clipboard.writeText(p);
        notify(`Copied ${p}`);
      },
    },
    { id: "file:reveal", title: "Reveal in file tree", run: () => currentPath() && revealInTree(currentPath()!) },
    { id: "file:open-external", title: "Open with default app", run: () => currentPath() && api.openExternal(currentPath()!) },
    { id: "file:open-by-name", title: "Open note by name", hidden: true, run: (name: string) => name && openByName(name) },

    { id: "pane:split-right", title: "Split right", run: () => splitActive("split-right") },
    { id: "pane:split-down", title: "Split down", run: () => splitActive("split-down") },
    {
      id: "pane:close",
      title: "Close pane",
      run: () =>
        onActive((l) => {
          closePane(l);
          focusActive();
        }),
    },
    {
      id: "pane:close-others",
      title: "Close other panes",
      run: () =>
        onActive((l) => {
          const stay = leaves().filter((other) => other.id !== l.id && !closePane(other, true));
          if (stay.length) {
            const held = stay.flatMap((x) => panelsIn(x)).map(panelName);
            notify(`The pane${stay.length > 1 ? "s" : ""} holding the ${held.join(" and ")} panel${held.length > 1 ? "s" : ""} stay${stay.length > 1 ? "" : "s"}`, "info", 4000);
          }
          focusLeaf(l.id);
        }),
    },
    { id: "pane:toggle-pin", title: "Pin or unpin pane", run: () => onActive((l) => togglePin(l.id)) },
    { id: "pane:toggle-zoom", title: "Zoom or unzoom pane", run: zoomActive },
    { id: "pane:focus-left", title: "Focus pane to the left", run: () => focusDir("left") },
    { id: "pane:focus-right", title: "Focus pane to the right", run: () => focusDir("right") },
    { id: "pane:focus-up", title: "Focus pane above", run: () => focusDir("up") },
    { id: "pane:focus-down", title: "Focus pane below", run: () => focusDir("down") },
    {
      id: "pane:focus-next",
      title: "Focus next pane",
      run: () => {
        const ls = leaves();
        const i = ls.findIndex((l) => l.id === activeLeafId());
        focusLeaf(ls[(i + 1) % ls.length].id);
      },
    },

    {
      id: "tab:new",
      title: "New tab",
      run: () => {
        // In the active pane, pinned or not.
        const leaf = activeLeaf() ?? findLeaf(navTarget().leafId);
        if (!leaf) return;
        addTab(leaf.id, null);
        focusLeaf(leaf.id);
      },
    },
    { id: "tab:close", title: "Close tab", run: closeActiveTab },
    { id: "tab:reopen", title: "Reopen closed tab", run: reopenTab },
    {
      id: "tab:close-others",
      title: "Close other tabs in this pane",
      run: () => onActive((l) => destroyTabs(closeOtherTabs(l.id))),
    },
    {
      id: "tab:move-left",
      title: "Move tab left",
      run: () => onActive((l) => l.tabs[l.active] && l.active > 0 && moveTab(l.tabs[l.active].id, l.id, l.active - 1)),
    },
    {
      id: "tab:move-right",
      title: "Move tab right",
      run: () => onActive((l) => l.tabs[l.active] && l.active < l.tabs.length - 1 && moveTab(l.tabs[l.active].id, l.id, l.active + 2)),
    },
    {
      id: "tab:split-right",
      title: "Move tab to a new pane on the right",
      run: () =>
        onActive((l) => {
          const t = l.tabs[l.active];
          if (!t) return;
          if (!moveTabToSplit(t.id, l.id, "right")) notify("The pane has only this tab; use Split right to show the note twice", "warn");
          focusActive();
        }),
    },
    {
      id: "tab:split-down",
      title: "Move tab to a new pane below",
      run: () =>
        onActive((l) => {
          const t = l.tabs[l.active];
          if (!t) return;
          if (!moveTabToSplit(t.id, l.id, "bottom")) notify("The pane has only this tab; use Split down to show the note twice", "warn");
          focusActive();
        }),
    },
    { id: "tab:next", title: "Next tab", run: () => stepTab(1) },
    { id: "tab:prev", title: "Previous tab", run: () => stepTab(-1) },
    { id: "nav:back", title: "Navigate back", run: () => navStep(-1) },
    { id: "nav:forward", title: "Navigate forward", run: () => navStep(1) },

    { id: "sidebar:toggle-left", title: "Toggle left sidebar", run: () => setLeftOpen((o) => !o) },
    { id: "sidebar:toggle-right", title: "Toggle right sidebar", run: () => setRightOpen((o) => !o) },
    { id: "sidebar:show-left", title: "Show left sidebar", run: () => setLeftOpen(true) },
    { id: "sidebar:hide-left", title: "Hide left sidebar", run: () => setLeftOpen(false) },
    { id: "sidebar:show-right", title: "Show right sidebar", run: () => setRightOpen(true) },
    { id: "sidebar:hide-right", title: "Hide right sidebar", run: () => setRightOpen(false) },
    {
      id: "sidebar:toggle-both",
      title: "Toggle both sidebars",
      run: () => {
        const open = !(leftOpen() || rightOpen());
        setLeftOpen(open);
        setRightOpen(open);
      },
    },
    { id: "sidebar:reset", title: "Reset sidebar layout", run: () => resetSides() },
    { id: "panel:move-to-tab", title: "Move a panel to a tab", run: panelToTab },
    { id: "panel:move-to-sidebar", title: "Move panel back to the sidebar", run: panelToSidebar },
    {
      id: "filetree:focus",
      title: "Focus file tree",
      run: () => {
        showPanel("files");
        requestAnimationFrame(() => document.querySelector<HTMLElement>(".filetree")?.focus());
      },
    },
    {
      id: "outline:focus",
      title: "Focus outline",
      run: () => {
        showPanel("outline");
        requestAnimationFrame(() => document.querySelector<HTMLElement>(".outline input")?.focus());
      },
    },

    { id: "editor:follow-link", title: "Follow link under cursor", run: () => withView((v) => void followLinkAt(v, v.state.selection.main.head, "current")) },
    { id: "editor:follow-link-tab", title: "Follow link under cursor in a new tab", run: () => withView((v) => void followLinkAt(v, v.state.selection.main.head, "tab")) },
    { id: "editor:follow-link-split", title: "Follow link under cursor in a split", run: () => withView((v) => void followLinkAt(v, v.state.selection.main.head, "split-right")) },
    {
      id: "editor:insert-wikilink",
      title: "Insert wikilink",
      run: () =>
        withView((v) => {
          const { from, to } = v.state.selection.main;
          const sel = v.state.sliceDoc(from, to);
          v.dispatch({ changes: { from, to, insert: `[[${sel}]]` }, selection: { anchor: from + 2 + sel.length } });
          v.focus();
          startCompletion(v);
        }),
    },
    {
      id: "editor:go-to-line",
      title: "Go to line",
      run: async () => {
        const ed = currentEditor();
        if (!ed) return;
        const v = await promptModal({ title: "Go to line", value: "", placeholder: `1–${ed.view.state.doc.lines}` });
        const n = parseInt(v ?? "", 10);
        if (n > 0) ed.jump({ line: n - 1 });
        focusActive();
      },
    },
    { id: "editor:toggle-checkbox", title: "Toggle checkbox", run: () => withView((v) => void toggleChecklist(v)) },

    {
      id: "table:insert",
      title: "Insert table",
      run: () =>
        withView((v) => {
          const mode = currentEditor()?.mode;
          if (!v.state.readOnly && mode !== "reading") insertTable(v, mode === "live");
        }),
    },
    { id: "table:edit", title: "Edit table cells", run: () => (tableTabCommand("edit") ? undefined : withView(editTableCells)) },
    { id: "table:format", title: "Format table (line up its columns)", run: () => tableOp("format") },
    { id: "table:row-above", title: "Table: insert row above", run: () => tableOp("row-above") },
    { id: "table:row-below", title: "Table: insert row below", run: () => tableOp("row-below") },
    { id: "table:delete-row", title: "Table: delete row", run: () => tableOp("delete-row") },
    { id: "table:move-row-up", title: "Table: move row up", run: () => tableOp("move-row-up") },
    { id: "table:move-row-down", title: "Table: move row down", run: () => tableOp("move-row-down") },
    { id: "table:column-left", title: "Table: insert column left", run: () => tableOp("column-left") },
    { id: "table:column-right", title: "Table: insert column right", run: () => tableOp("column-right") },
    { id: "table:delete-column", title: "Table: delete column", run: () => tableOp("delete-column") },
    { id: "table:move-column-left", title: "Table: move column left", run: () => tableOp("move-column-left") },
    { id: "table:move-column-right", title: "Table: move column right", run: () => tableOp("move-column-right") },
    { id: "table:align-left", title: "Table: align column left", run: () => tableOp("align-left") },
    { id: "table:align-center", title: "Table: align column center", run: () => tableOp("align-center") },
    { id: "table:align-right", title: "Table: align column right", run: () => tableOp("align-right") },
    { id: "table:align-none", title: "Table: remove column alignment", run: () => tableOp("align-none") },
    { id: "fold:toggle", title: "Toggle fold", run: () => withView((v) => toggleFold(v)) },
    { id: "fold:all", title: "Fold all", run: () => withView((v) => foldAll(v)) },
    { id: "fold:unfold-all", title: "Unfold all", run: () => withView((v) => unfoldAll(v)) },
    { id: "view:toggle-source", title: "Toggle source view (live preview ↔ Markdown source)", run: () => toggleMode("source") },
    { id: "view:toggle-reading", title: "Toggle reading view", run: () => toggleMode("reading") },

    { id: "search:open", title: "Search in all notes", run: () => openSearch(selectionText()) },
    { id: "backlinks:focus", title: "Show backlinks", run: () => showRight("backlinks") },
    { id: "graph:focus", title: "Show local graph", run: () => showRight("graph") },
    { id: "tags:focus", title: "Show tags", run: () => showRight("tags") },
    { id: "workspace:save", title: "Save workspace as…", run: saveWorkspaceAs },
    { id: "workspace:load", title: "Load workspace", run: loadWorkspace },
    { id: "workspace:delete", title: "Delete workspace", run: deleteWorkspace },

    { id: "daily:today", title: "Open today's daily note", run: dailyToday },
    { id: "daily:prev", title: "Previous daily note", run: () => dailyStep(-1) },
    { id: "daily:next", title: "Next daily note", run: () => dailyStep(1) },

    { id: "theme:toggle", title: "Toggle light and dark theme", run: () => setTheme(theme() === "dark" ? "light" : "dark") },
    { id: "theme:light", title: "Use light theme", run: () => setTheme("light") },
    { id: "theme:dark", title: "Use dark theme", run: () => setTheme("dark") },

    { id: "settings:open", title: "Open settings", run: (section?: string) => showSettings(typeof section === "string" ? section : undefined) },
    {
      id: "frontmatter:insert-required",
      title: "Insert the schema's required frontmatter keys",
      run: async () => {
        const ed = currentEditor();
        if (!ed?.path) return notify("Open a note first", "warn");
        notify(await insertRequiredKeys(ed.view, ed.path));
      },
    },
    { id: "editor:extract-heading", title: "Extract this heading into a new note", run: () => withView((v) => void extractHeading(v)) },
    {
      id: "section:edit-metadata",
      title: "Edit this section's metadata",
      run: () => withView((v) => editSectionMeta(v)),
    },
    { id: "problems:note", title: "Show problems in this note", run: () => withView((v) => openLintPanel(v)) },
    { id: "problems:vault", title: "Show problems in every note", run: () => showVaultProblems() },
    { id: "agents:changes", title: "Notes agents changed (not committed yet)", run: () => showAgentChanges() },
    {
      id: "tags:init-registry",
      title: "Create the tag registry (.ox/tags.yaml) from the tags in use",
      run: async () => {
        const r = await api.initTagRegistry();
        if (!r.created) notify(`${r.path} exists already`);
        await openPath(r.path);
      },
    },
    { id: "settings:plugins", title: "Open settings: plugins", run: () => showSettings("plugins") },
    { id: "config:reload", title: "Reload configuration, keymap and vimrc", run: () => reloadConfig() },
    { id: "config:open-config", title: "Edit configuration (.ox/config.toml)", run: () => openConfigFile("config") },
    { id: "config:open-keymap", title: "Edit hotkeys (.ox/keymap.toml)", run: () => openConfigFile("keymap") },
    { id: "config:open-vimrc", title: "Edit vimrc", run: () => openConfigFile("vimrc") },
    {
      id: "keymap:import-obsidian",
      title: "Import hotkeys from Obsidian",
      run: async () => {
        let force = false;
        try {
          const r = await api.importObsidianKeymap(false);
          notify(`Imported ${r.imported} hotkeys into ${r.path}`);
        } catch (e) {
          if (!(e instanceof RpcError && e.code === "exists")) throw e;
          force = await confirmModal(".ox/keymap.toml exists. Replace it with Obsidian's hotkeys?");
          if (force) {
            const r = await api.importObsidianKeymap(true);
            notify(`Imported ${r.imported} hotkeys into ${r.path}`);
          }
        }
      },
    },
    {
      id: "keymap:show-conflicts",
      title: "Show hotkey conflicts",
      run: () => {
        const c = conflicts();
        notify(c.length ? c.map((x) => `${x.binding}: ${x.commands.join(", ")}`).join("\n") : "No hotkey conflicts", c.length ? "warn" : "info", 10000);
      },
    },
  );
}

// The file tree registers how to reveal a path.
let revealHandler: ((path: string) => void) | null = null;
export function onReveal(h: (path: string) => void) {
  revealHandler = h;
}
export function revealInTree(path: string) {
  showPanel("files");
  revealHandler?.(path);
}

export { runCommand };
