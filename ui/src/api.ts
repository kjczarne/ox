// Transport to ox-core: Tauri IPC inside the desktop app, a WebSocket to `ox serve` otherwise.
// Both speak the same methods (crates/ox-core/src/rpc.rs).

import type { Conflict as SyncConflict, SyncStatus } from "./plugins/syncthing/model";
import type { GitStatus } from "./plugins/git/model";

/** What a Git operation says it did. */
export interface GitResult {
  summary: string;
}
import type { BaseResult, CellSpan, ConfigPayload, Diagnostic, FileInfo, GraphData, Hit, LintResult, McpStatus, MentionFile, NoteMeta, NotebookPayload, OxEvent, QueryResult, Reminder, SearchResult, TagCount, TagRegistryInfo, TaskFields, TasksResult, TimelineResult, VaultInfo } from "./types";

export class RpcError extends Error {
  constructor(
    public code: string,
    message: string,
    public data?: any,
  ) {
    super(message);
  }
}

type Handler = (e: OxEvent) => void;

interface Transport {
  call(method: string, params?: unknown): Promise<any>;
  onEvent(h: Handler): void;
}

class WsTransport implements Transport {
  private ws: WebSocket | null = null;
  private nextId = 1;
  private pending = new Map<number, { resolve: (v: any) => void; reject: (e: any) => void }>();
  private queue: string[] = [];
  private handlers: Handler[] = [];
  private everConnected = false;
  private retry = 250;

  constructor(private url: string) {
    this.connect();
  }

  private emit(e: OxEvent) {
    for (const h of this.handlers) h(e);
  }

  private connect() {
    const ws = new WebSocket(this.url);
    this.ws = ws;
    ws.onopen = () => {
      this.retry = 250;
      for (const m of this.queue.splice(0)) ws.send(m);
      if (this.everConnected) this.emit({ type: "resync" });
      this.everConnected = true;
      this.emit({ type: "connection", connected: true });
    };
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data);
      if (msg.event) {
        this.emit(msg.event);
        return;
      }
      const p = this.pending.get(msg.id);
      if (!p) return;
      this.pending.delete(msg.id);
      if (msg.error) p.reject(new RpcError(msg.error.code, msg.error.message, msg.error.data));
      else p.resolve(msg.result);
    };
    ws.onclose = () => {
      this.ws = null;
      for (const [, p] of this.pending) p.reject(new RpcError("disconnected", "Lost the connection to ox"));
      this.pending.clear();
      this.emit({ type: "connection", connected: false });
      setTimeout(() => this.connect(), this.retry);
      this.retry = Math.min(this.retry * 2, 5000);
    };
  }

  call(method: string, params?: unknown): Promise<any> {
    const id = this.nextId++;
    const msg = JSON.stringify({ id, method, params: params ?? {} });
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      if (this.ws && this.ws.readyState === WebSocket.OPEN) this.ws.send(msg);
      else this.queue.push(msg);
    });
  }

  onEvent(h: Handler) {
    this.handlers.push(h);
  }
}

class TauriTransport implements Transport {
  async call(method: string, params?: unknown): Promise<any> {
    const { invoke } = await import("@tauri-apps/api/core");
    try {
      return await invoke("rpc", { method, params: params ?? {} });
    } catch (e: any) {
      throw new RpcError(e?.code ?? "error", e?.message ?? String(e), e?.data);
    }
  }

  onEvent(h: Handler) {
    import("@tauri-apps/api/event").then(({ listen }) => listen<OxEvent>("ox-event", (e) => h(e.payload)));
  }
}

function tokenFromLocation(): string {
  const m = /token=([^&]+)/.exec(location.hash);
  if (m) {
    try {
      sessionStorage.setItem("ox-token", m[1]);
    } catch {}
    history.replaceState(null, "", location.pathname + location.search);
    return m[1];
  }
  try {
    return sessionStorage.getItem("ox-token") ?? "";
  } catch {
    return "";
  }
}

/** Running in the app (Tauri: the desktop app or Android), not in a browser. */
export const inApp = () => !!(window as any).__TAURI_INTERNALS__;

/** The app's state before and around a vault (desktop/src/lib.rs). */
export interface AppStatus {
  platform: string;
  mobile: boolean;
  /** The open vault's folder. */
  vault: string | null;
  /** The vault opened last. */
  remembered: string | null;
  /** Where choosing a vault starts. */
  start: string;
  /** Whether Ox may read shared storage (Android's All files access). */
  storage: boolean;
  /** Why the remembered vault did not open. */
  error: string | null;
}

function createTransport(): Transport {
  if ((window as any).__TAURI_INTERNALS__) return new TauriTransport();
  const proto = location.protocol === "https:" ? "wss" : "ws";
  return new WsTransport(`${proto}://${location.host}/ws?token=${encodeURIComponent(tokenFromLocation())}`);
}

const transport = createTransport();

export const call = (method: string, params?: unknown) => transport.call(method, params);
export const onEvent = (h: Handler) => transport.onEvent(h);

/** Where the reference library comes from, and what went wrong reading it. */
export interface CiteStatus {
  source: string | null;
  count: number;
  error: string | null;
  notes: string[];
  warnings: string[];
  style: string;
  style_error: string | null;
  notes_folder: string;
  note_name: string;
}
export interface CiteHit {
  key: string;
  title: string;
  authors: string[];
  year: string | null;
  container: string | null;
  kind: string;
  detail: string;
  note: string | null;
}
export interface CiteReference {
  key: string;
  missing?: boolean;
  kind?: string;
  title?: string;
  authors?: string[];
  author_string?: string;
  year?: string | null;
  container?: string | null;
  doi?: string | null;
  url?: string | null;
  abstract?: string | null;
  zotero?: string | null;
  generated_key?: boolean;
  note?: string | null;
  /** The formatted reference, as HTML (escaped). */
  entry?: string | null;
}
/** Something a Jinja template asks: a question, one of a list, or the clipboard. */
export interface TemplateQuestion {
  key: string;
  kind: "prompt" | "choose" | "clipboard";
  question: string;
  default: string;
  options?: string[];
}
export interface TemplateInputs {
  answers: Record<string, string>;
  selection?: string;
  clipboard?: string;
}
/** A rendered template: text (a Jinja template's with where the cursor goes), or questions to answer first. */
export interface RenderedTemplate {
  engine: "plain" | "jinja";
  text?: string;
  cursor?: number;
  questions?: TemplateQuestion[];
}
export interface ReadResult {
  path: string;
  content: string;
  hash: string;
  kind: string;
  /** For a notebook: the cells of `content` (its text view), with their outputs. */
  notebook?: NotebookPayload;
}
export interface WriteResult {
  path: string;
  hash: string;
  written: boolean;
  created: boolean;
  /** For a notebook: the cells as saved, and the text view when the save changed it. */
  notebook?: { cells: CellSpan[]; text?: string };
}
export interface RenameResult {
  moves: [string, string][];
  updated: string[];
  skipped: string[];
}

export const api = {
  info: (): Promise<VaultInfo> => call("vault.info"),
  config: (): Promise<ConfigPayload> => call("config.get"),
  /** Change settings in .ox/config.toml (dotted keys; null removes). Returns the new configuration. */
  configSet: (values: Record<string, unknown>): Promise<ConfigPayload> => call("config.set", { values }),
  files: (): Promise<{ files: FileInfo[]; folders: string[] }> => call("vault.files"),
  read: (path: string): Promise<ReadResult> => call("note.read", { path }),
  write: (path: string, content: string, base_hash?: string | null, force = false, cells?: CellSpan[]): Promise<WriteResult> =>
    call("note.write", { path, content, base_hash, force, cells }),
  create: (path: string, content = ""): Promise<WriteResult> => call("note.create", { path, content }),
  /** 3DMD: the depths a note (or text) uses, and its text at `depth`. */
  depthRender: (opts: { path?: string; text?: string; depth?: number | null }): Promise<{ levels: number[]; text: string | null }> => call("depth.render", opts),
  /** Jupyter kernels installed on this computer. */
  kernelList: (): Promise<{ kernels: { name: string; display_name: string; language: string; dir: string }[] }> => call("kernel.list"),
  /** Record the notebook's kernel (`metadata.kernelspec`). */
  kernelSelect: (path: string, name: string): Promise<unknown> => call("kernel.select", { path, name }),
  /** Run code cells (by key, as saved) in the notebook's kernel, starting it if needed. */
  kernelRun: (
    path: string,
    keys: string[],
    opts: { blocks?: number[]; on_existing?: "replace"; on_changed?: "copy" | "overwrite" } = {},
  ): Promise<{ queued: string[]; kernel: string; notebook?: NotebookPayload }> => call("kernel.run", { path, keys, ...opts }),
  /** Bring a paired note's sidecar up to date (when Ox wrote it). */
  notebookSync: (path: string): Promise<{ synced: boolean }> => call("notebook.sync", { path }),
  /** Make a sidecar a notebook of its own. */
  notebookUnpair: (path: string): Promise<WriteResult> => call("notebook.unpair", { path }),
  kernelStatus: (path: string): Promise<{ state: string; kernel?: string; queued?: string[]; running?: string | null }> => call("kernel.status", { path }),
  kernelInterrupt: (path: string): Promise<{ ok: boolean }> => call("kernel.interrupt", { path }),
  kernelRestart: (path: string): Promise<{ ok: boolean }> => call("kernel.restart", { path }),
  kernelShutdown: (path: string): Promise<{ ok: boolean }> => call("kernel.shutdown", { path }),
  /** Clear outputs (of `keys`, or every code cell). */
  kernelClear: (path: string, keys?: string[]): Promise<WriteResult> => call("kernel.clear", { path, keys }),
  /** A comm message (widgets) to the notebook's kernel; `ok` is false when none runs. */
  kernelComm: (m: { path: string; msg_id: string; msg_type: string; comm_id: string; target_name?: string; data: Record<string, unknown>; metadata?: Record<string, unknown>; buffers?: string[] }): Promise<{ ok: boolean }> => call("kernel.comm", m),
  /** The app's own state (only in the app). */
  /** Look for changes the watcher missed (Android). */
  rescan: (): Promise<{ changed: number }> => call("vault.rescan"),
  appStatus: (): Promise<AppStatus> => call("app.status"),
  /** A folder's subfolders, for choosing a vault. */
  appDirs: (path?: string): Promise<{ path: string; parent: string | null; dirs: string[]; vault_like: boolean }> => call("app.dirs", { path }),
  /** Open a folder as the vault, and remember it. */
  appOpen: (path: string): Promise<AppStatus> => call("app.open", { path }),
  /** Android: open the settings page that grants All files access. */
  appRequestStorage: (): Promise<unknown> => call("app.request_storage"),
  meta: (path: string): Promise<NoteMeta> => call("note.meta", { path }),
  createFolder: (path: string): Promise<void> => call("folder.create", { path }),
  rename: (from: string, to: string): Promise<RenameResult> => call("file.rename", { from, to }),
  trash: (path: string): Promise<{ trashed_to: string }> => call("file.trash", { path }),
  readBase64: (path: string): Promise<{ data: string; mime: string }> => call("file.read_base64", { path }),
  openExternal: (path: string): Promise<void> => call("file.open_external", { path }),
  /** Save a pasted file beside note `note` (in the attachment folder); returns its path and link. */
  attach: (note: string, ext: string, data: string): Promise<{ path: string; link: string }> => call("file.attach", { note, ext, data }),
  switcher: (q: string, opts: { recent?: string[]; limit?: number; headings?: boolean; notes_only?: boolean } = {}): Promise<{ hits: Hit[]; ms: number }> =>
    call("switcher.query", { q, ...opts }),
  resolve: (target: string, from: string, markdown = false): Promise<{ path: string | null }> => call("links.resolve", { target, from, markdown }),
  complete: (q: string, from: string): Promise<{ path: string | null; name: string; kind: string; alias: string | null; link: string; indices: number[]; detail?: string }[]> =>
    call("links.complete", { q, from }),
  dailyOpen: (date?: string, offset = 0): Promise<{ path: string; created: boolean }> => call("daily.open", { date, offset }),
  dailyPath: (date?: string, offset = 0): Promise<{ path: string }> => call("daily.path", { date, offset }),
  dailyList: (from: string, to: string): Promise<{ notes: { date: string; path: string; size: number }[]; today: string }> => call("daily.list", { from, to }),
  dailyAdjacent: (path: string | null, dir: number): Promise<{ path: string | null }> => call("daily.adjacent", { path, dir }),
  templates: (): Promise<string[]> => call("template.list"),
  renderTemplate: (template: string, title: string, path = "", interactive = true, inputs: TemplateInputs = { answers: {} }): Promise<RenderedTemplate> =>
    call("template.render", { template, title, path, interactive, ...inputs }),
  citeStatus: (): Promise<CiteStatus> => call("cite.status"),
  citeReload: (): Promise<CiteStatus> => call("cite.reload"),
  citeSearch: (q: string, limit = 50): Promise<CiteHit[]> => call("cite.search", { q, limit }),
  citeGet: (keys: string[]): Promise<CiteReference[]> => call("cite.get", { keys }),
  citeRender: (groups: string[]): Promise<{ citations: ({ text: string; html: string } | null)[]; unknown: string[]; library: boolean }> => call("cite.render", { groups }),
  citeNote: (key: string): Promise<{ path: string; created: boolean }> => call("cite.note", { key }),
  citeZotero: (key: string): Promise<{ uri: string }> => call("cite.zotero", { key }),
  importObsidianKeymap: (force = false): Promise<{ path: string; imported: number; skipped: string[] }> => call("keymap.import_obsidian", { force }),
  saveWorkspace: (workspace: unknown): Promise<void> => call("workspace.save", { workspace }),
  ensureConfig: (file: "config" | "keymap" | "vimrc"): Promise<{ path: string; created: boolean }> => call("config.ensure", { file }),
  tasksQuery: (query: string, path: string | null): Promise<TasksResult> => call("tasks.query", { query, path }),
  tasksToggle: (path: string, line: number, raw: string): Promise<WriteResult> => call("tasks.toggle", { path, line, raw }),
  tasksToggleText: (raw: string): Promise<{ lines: string[] }> => call("tasks.toggle_text", { raw }),
  tasksSetDate: (path: string, line: number, raw: string, field: string, date: string | null): Promise<WriteResult> =>
    call("tasks.set_date", { path, line, raw, field, date }),
  tasksUpdate: (path: string, line: number, raw: string, new_raw: string): Promise<WriteResult> => call("tasks.update", { path, line, raw, new_raw }),
  tasksDeleteLine: (path: string, line: number, raw: string): Promise<WriteResult> => call("tasks.update", { path, line, raw, delete: true }),
  tasksSetFields: (path: string, line: number, raw: string, fields: TaskFields): Promise<WriteResult & { line: number; lines: string[] }> =>
    call("tasks.set_fields", { path, line, raw, fields }),
  reminders: (): Promise<{ reminders: Reminder[] }> => call("reminders.list", {}),
  tasksPreviewFields: (raw: string, fields: TaskFields): Promise<{ lines: string[] }> => call("tasks.preview_fields", { raw, fields }),
  timeline: (source: string, path: string | null, range?: { from: string; to: string }): Promise<TimelineResult> =>
    call("timeline.query", { source, path, ...(range ?? {}) }),
  queryRun: (query: string, path: string | null): Promise<QueryResult> => call("query.run", { query, path }),
  search: (q: string, limit = 100): Promise<SearchResult> => call("search.query", { q, limit }),
  searchReplace: (q: string, find: string, replace: string, regex: boolean, case_sensitive: boolean, dry_run: boolean): Promise<{ files: { path: string; count: number }[]; total: number; written: boolean }> =>
    call("search.replace", { q, find, replace, regex, case_sensitive, dry_run }),
  backlinks: (path: string): Promise<MentionFile[]> => call("links.backlinks", { path }),
  unlinked: (path: string): Promise<MentionFile[]> => call("links.unlinked", { path }),
  graph: (path: string, opts: { depth: number; tag?: string; folder?: string; unresolved?: boolean }): Promise<GraphData> => call("graph.local", { path, ...opts }),
  tags: (): Promise<TagCount[]> => call("tags.list"),
  tagRegistry: (): Promise<TagRegistryInfo> => call("tags.registry"),
  initTagRegistry: (): Promise<{ path: string; created: boolean }> => call("tags.init_registry"),
  lint: (path: string, text?: string): Promise<LintResult> => call("lint.note", { path, text }),
  lintAll: (): Promise<{ path: string; diagnostics: Diagnostic[] }[]> => call("lint.all"),
  schema: (id: string): Promise<{ id: string; file: string; schema: any }> => call("schema.get", { id }),
  uiReply: (id: number, result: unknown, error?: string): Promise<{ accepted: boolean }> => call("ui.reply", error ? { id, error } : { id, result }),
  termOpen: (opts: { cols: number; rows: number; shell?: string; run?: string; title?: string }): Promise<{ id: number }> => call("term.open", opts),
  termWrite: (id: number, data: string): Promise<void> => call("term.write", { id, data }),
  termResize: (id: number, cols: number, rows: number): Promise<void> => call("term.resize", { id, cols, rows }),
  termAttach: (id: number): Promise<{ buffer: string; alive: boolean }> => call("term.attach", { id }),
  termClose: (id: number): Promise<{ closed: boolean }> => call("term.close", { id }),
  exportRender: (path: string, format: string, options: object, folder: string): Promise<{ title: string; text: string; needs_render: boolean; target: string; exists: boolean }> =>
    call("export.render", { path, format, options, folder }),
  exportTarget: (path: string, format: string, folder: string): Promise<{ target: string; exists: boolean; browser: string | null }> => call("export.target", { path, format, folder }),
  exportSave: (path: string, format: string, folder: string, content: string): Promise<{ path: string }> => call("export.save", { path, format, folder, content }),
  exportOpen: (path: string, folder = false): Promise<void> => call("export.open", { path, folder }),
  baseQuery: (q: { path?: string; source?: string; this?: string; view?: string }): Promise<BaseResult> => call("base.query", q),
  baseUpdate: (q: { path?: string; source?: string; view?: string; set: Record<string, unknown> }): Promise<{ source: string }> => call("base.update", q),
  setProperty: (path: string, key: string, value: unknown): Promise<{ written: boolean }> => call("note.set_property", { path, key, value }),
  baseProperties: (folder: string): Promise<string[]> => call("base.properties", { folder }),
  markdownHtml: (text: string): Promise<{ html: string }> => call("markdown.html", { text }),
  agentModels: (url: string): Promise<{ models: string[] }> => call("agent.models", { url }),
  agentChat: (req: { url: string; model: string; messages: unknown[]; context: string; allow_writes: boolean; num_ctx: number; temperature?: number }): Promise<{ run: number }> =>
    call("agent.chat", req),
  agentCancel: (run: number): Promise<{ cancelled: boolean }> => call("agent.cancel", { run }),
  /** Syncthing on this device: how the vault's folder is doing (problems are in `problem`). */
  syncthingStatus: (): Promise<SyncStatus> => call("syncthing.status"),
  /** Have Syncthing scan these notes now, or the whole vault. */
  syncthingScan: (paths?: string[]): Promise<{ folder: string; scanned: number | "all" }> => call("syncthing.scan", { paths }),
  /** Syncthing's conflict copies in the vault, with the notes they belong to. */
  syncthingConflicts: (): Promise<SyncConflict[]> => call("syncthing.conflicts"),
  /** Open Syncthing's web page in the system's browser (the app). */
  syncthingOpen: (): Promise<{ url: string }> => call("syncthing.open"),
  /** The vault's Git repository (problems are in `problem`). */
  gitStatus: (): Promise<GitStatus> => call("git.status"),
  /** The commit message the template gives now. */
  gitMessage: (): Promise<{ message: string }> => call("git.message"),
  /** Commit every change, pull (rebasing), push; stops at conflicts. */
  gitSync: (): Promise<GitResult & { committed: number; pulled: number; pushed: boolean; conflicts: string[] }> => call("git.sync"),
  gitCommit: (message?: string): Promise<GitResult & { committed: number }> => call("git.commit", { message }),
  gitPull: (): Promise<GitResult & { pulled: number; conflicts: string[] }> => call("git.pull"),
  gitPush: (): Promise<GitResult & { pushed: number }> => call("git.push"),
  /** A file as the last commit has it (`text` null: not in it, or binary). */
  gitShow: (path: string): Promise<{ text: string | null; binary: boolean }> => call("git.show", { path }),
  /** Settle a conflicted file: its resolved text, or deleted. */
  gitResolve: (path: string, content: string | null): Promise<GitResult & { remaining: string[]; finished: boolean; pushed: boolean }> =>
    call("git.resolve", content === null ? { path, delete: true } : { path, content }),
  gitAbort: (): Promise<GitResult> => call("git.abort"),
  /** A conflicted file's text with Git's markers (hidden settings files too). */
  gitConflict: (path: string): Promise<{ text: string | null; binary: boolean; exists: boolean }> => call("git.conflict", { path }),
  mcpStatus: (): Promise<McpStatus> => call("mcp.status"),
  mcpInstall: (scope = "local", name = "ox"): Promise<{ output: string }> => call("mcp.install", { scope, name }),
};
