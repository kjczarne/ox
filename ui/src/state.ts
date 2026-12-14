// Global UI state that is not part of the pane layout.

import { linkNameOf } from "./notekind";
import { createMemo, createSignal, type JSX } from "solid-js";
import { setOpen, sides } from "./sidebars";
import type { Config, FileInfo, VaultInfo, Features } from "./types";

export const [vault, setVault] = createSignal<VaultInfo | null>(null);

/** What works here (a desktop has everything; Android has no terminal, kernels or PDF). */
export function features(): Features {
  return vault()?.features ?? { platform: "", terminal: true, kernels: true, open_external: true, pdf: true, zotero: true, rescan: false };
}
export const [config, setConfig] = createSignal<Config | null>(null);
export const [files, setFiles] = createSignal<FileInfo[]>([]);
export const [folders, setFolders] = createSignal<string[]>([]);
export const fileMap = createMemo(() => new Map(files().map((f) => [f.path, f])));
/** Lowercase link names (basename, without .md) of every file. */
export const linkNames = createMemo(() => new Set(files().map((f) => linkNameOf(f.path))));
/** Notes by their IDs (`[links] id_key`). */
export const filesById = createMemo(() => new Map(files().flatMap((f) => (f.id ? [[f.id, f] as const] : []))));

export const [searchQuery, setSearchQuery] = createSignal("");
/** Named workspaces (layouts) saved in .ox/workspace.json. */
export const [namedWorkspaces, setNamedWorkspaces] = createSignal<Record<string, unknown>>({});
export const [currentWorkspace, setCurrentWorkspace] = createSignal<string | null>(null);

export type Theme = "light" | "dark";
export const [theme, setThemeSignal] = createSignal<Theme>(
  window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light",
);
export function setTheme(t: Theme) {
  setThemeSignal(t);
  document.documentElement.dataset.theme = t;
}

// The sidebars' state lives in sidebars.ts; these are shorthands.
export const leftOpen = () => sides.left.open;
export const rightOpen = () => sides.right.open;
export const setLeftOpen = (v: boolean | ((o: boolean) => boolean)) => setOpen("left", v);
export const setRightOpen = (v: boolean | ((o: boolean) => boolean)) => setOpen("right", v);
export const [expanded, setExpanded] = createSignal<Set<string>>(new Set());

export const [vimMode, setVimMode] = createSignal("normal");
export const [pendingKeys, setPendingKeys] = createSignal("");
export const [connected, setConnected] = createSignal(true);
export const [cursorInfo, setCursorInfo] = createSignal<{ line: number; col: number; words: number } | null>(null);
/** Bumped on every editor update so views of editor state (status, tabs) recompute. */
export const [editorTick, setEditorTick] = createSignal(0);
/** Bumped shortly after the text stops changing, for derived views that parse the whole note. */
export const [docTick, setDocTick] = createSignal(0);

/** Recently opened notes, most recent first. */
export const [recent, setRecent] = createSignal<string[]>([]);
export function pushRecent(path: string) {
  setRecent((r) => [path, ...r.filter((p) => p !== path)].slice(0, 50));
}

// Modals: at most one at a time.
export interface ModalSpec {
  render: () => JSX.Element;
  /** Extra class on the modal box (e.g. "wide"). */
  cls?: string;
  /** Element to refocus when the modal closes. */
  restoreFocus?: HTMLElement | null;
  onClose?: () => void;
}
export const [modal, setModalSignal] = createSignal<ModalSpec | null>(null);
export function openModal(render: () => JSX.Element, onClose?: () => void, opts: { cls?: string } = {}) {
  const active = document.activeElement as HTMLElement | null;
  modal()?.onClose?.();
  setModalSignal({ render, restoreFocus: active, onClose, cls: opts.cls });
}
let focusFallback: (() => void) | null = null;
/** Where focus goes when a modal closes and the element it came from is gone (an editor whose
 * note finished loading meanwhile gets a fresh view): the active pane. */
export function setModalFocusFallback(f: () => void) {
  focusFallback = f;
}

/** Close the modal; `restore` returns focus to where it was (false when the modal's action
 * moves focus itself, e.g. by opening a note). */
export function closeModal(restore = true) {
  const m = modal();
  setModalSignal(null);
  m?.onClose?.();
  const el = m?.restoreFocus;
  // Synchronously: a deferred focus could steal focus from a modal opened right after.
  if (!restore || !el || modal()) return;
  if (document.contains(el)) el.focus();
  else focusFallback?.();
}

// Notices
export interface NoticeAction {
  label: string;
  run: () => void;
}
export interface Notice {
  id: number;
  text: string;
  kind: "info" | "warn" | "error";
  /** Buttons on the notice, e.g. Undo. */
  actions: NoticeAction[];
  /** A class for the notice's look (e.g. "reminder"). */
  cls?: string;
}
let noticeId = 1;
export const [notices, setNotices] = createSignal<Notice[]>([]);
/** Show a notice for `ms` (0: until dismissed), with buttons. Returns its id. */
export function notify(text: string, kind: Notice["kind"] = "info", ms?: number, action?: NoticeAction | NoticeAction[], cls?: string) {
  const id = noticeId++;
  const actions = action ? (Array.isArray(action) ? action : [action]) : [];
  setNotices((n) => [...n, { id, text, kind, actions, cls }].slice(-6));
  const timeout = ms ?? (kind === "info" ? 3500 : 9000);
  if (timeout > 0) setTimeout(() => dismissNotice(id), timeout);
  return id;
}
export function dismissNotice(id: number) {
  setNotices((n) => n.filter((x) => x.id !== id));
}

export const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
