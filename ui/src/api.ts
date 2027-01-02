// Transport to ox-core: Tauri IPC inside the desktop app, a WebSocket to `ox serve` otherwise.
// Both speak the same methods (crates/ox-core/src/rpc.rs).

import type { CloneProgress, SharedFolder, SshServer } from "./setup";
import type { Conflict as SyncConflict, SyncStatus } from "./plugins/syncthing/model";
import type { BlameData, Commit, GitOverview, GitRepoList, GitStatus, Person } from "./plugins/git/model";
import type { Acted, Action, ReviewItem, ReviewStatus, Step } from "./plugins/inbox/model";
import type { Asked, CardRef, CardsStatus, DeckList, Next, NoteCard, Stats } from "./plugins/flashcards/model";
import type { ListedThread, Thread } from "./comments";
import type { Listing as SendToListing, Outcome as SendToOutcome } from "./plugins/sendto/model";
import type { AgentInfo, AgentSessionEntry, AgentSnapshot } from "./plugins/agent/model";
import type { GhStatus, ProjectConfig, ProjectMeta } from "./plugins/github/model";
import type { ForecastResult, TeamLoad } from "./plugins/team/model";

/** An item from GitHub as the core holds it (`sources::ExternalTask`). */
export interface GhItem {
  source: string;
  id: string;
  url: string | null;
  updated: string | null;
  status_name: string;
  status_type: string;
  iteration: { id: string; title: string; start: string; end: string } | null;
  reference: string | null;
  task: { description: string; assignees: string[]; due: string | null; start: string | null; priority: string; estimate: string | null };
}

/** A note an agent changed, recorded on this device until a commit names the agent. */
export interface AgentChange {
  agent: string;
  path: string;
  /** Seconds since 1970. */
  time: number;
}

/** What a Git operation says it did. */
export interface GitResult {
  summary: string;
}
import type { BaseResult, CalendarEvent, CalendarInfo, CalendarSet, IcsPreview, EventCreate, EventDone, EventFields, EventRef, EventScope, CellSpan, CellThread, ConfigPayload, Diagnostic, FileInfo, GraphData, Hit, LintResult, McpStatus, Member, PeopleList, SourceEdit, MentionFile, NbOutput, NoteMeta, NotebookPayload, OxEvent, QueryResult, Reminder, SearchResult, TagCount, TagRegistryInfo, GraphResult, LineChange, LineEdit, LinkChange, LinkResult, TaskFields, TasksResult, TimelineResult, VaultInfo } from "./types";

/** What `comments.edit` does (crates/ox-core/src/comments.rs `Op`). */
export type CommentOp =
  | { op: "add"; from: number; to: number; text: string; defs_at?: number }
  | { op: "reply"; id: string; text: string }
  | { op: "edit"; id: string; reply?: number; text: string }
  | { op: "resolve"; id: string };

/** What `comments.cell` does to a thread on code (crates/ox-core/src/comments/cells.rs). */
export type CellCommentOp =
  | { op: "add"; line: number; anchor?: string; text: string }
  | { op: "reply"; id: string; text: string }
  | { op: "edit"; id: string; reply?: number; text: string }
  | { op: "resolve"; id: string };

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
  notebook?: { cells: CellSpan[]; text?: string; comments?: Record<string, CellThread[]> };
  /** The text written, when a check on save gave other text than was sent (a formatter's). */
  content?: string;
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
  ): Promise<{ queued: string[]; kernel: string; notebook?: NotebookPayload; skipped?: number }> => call("kernel.run", { path, keys, ...opts }),
  /** Bring a paired note's sidecar up to date (when Ox wrote it). */
  notebookSync: (path: string): Promise<{ synced: boolean }> => call("notebook.sync", { path }),
  /** Make a sidecar a notebook of its own. */
  notebookUnpair: (path: string): Promise<WriteResult> => call("notebook.unpair", { path }),
  /** The cell labelled `label` in a notebook, or in a note's sidecar (null if there is none). */
  notebookCell: (
    path: string,
    label: string,
  ): Promise<{ notebook: string; language: string; source: string; outputs: NbOutput[]; widgets: unknown } | null> =>
    call("notebook.cell", { path, label }),
  /** A notebook made a note, its outputs in a notebook beside it; returns the note. */
  notebookToNote: (path: string): Promise<{ path: string }> => call("notebook.to_note", { path }),
  /** A note that runs made a notebook of its own; returns the notebook. */
  notebookToNotebook: (path: string): Promise<{ path: string }> => call("notebook.to_notebook", { path }),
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
  /** Close the app (its capture window, `ox-desktop --capture`). */
  appClose: (): Promise<unknown> => call("app.close"),
  /** What other apps shared into Ox, and whether the launcher's capture shortcut or the review
   * notification opened it, since last asked (Android). */
  appPendingCapture: (): Promise<{ shared: { text?: string; ext?: string; data?: string; mime?: string; name?: string }[]; open: boolean; review: boolean }> =>
    call("app.pending_capture"),
  /** The system's notification that a review is due, at `at` (ms since 1970; null: none). */
  appScheduleReview: (p: { at: number | null; title: string; text: string }): Promise<unknown> => call("app.schedule_review", p),
  /** The system's notifications of flashcards due, one a day (Android). */
  appScheduleCards: (items: { at: number; title: string; text: string }[]): Promise<unknown> => call("app.schedule_cards", { items }),
  /** Whether the flashcards' notification opened Ox, since last asked (Android). */
  appPendingCards: (): Promise<{ cards: boolean }> => call("app.pending_cards"),
  // Setting up Git or Syncthing with no vault open (the app only; P27).
  setupGit: (): Promise<{ program: boolean; library: boolean }> => call("setup.git"),
  clone: (p: { url: string; parent: string; name: string; username?: string; token?: string }): Promise<{ path: string }> => call("setup.clone", p),
  cloneProgress: (): Promise<CloneProgress | null> => call("setup.clone_progress"),
  cloneCancel: (): Promise<unknown> => call("setup.clone_cancel"),
  setupSyncthing: (address: string, api_key: string): Promise<{ address: string; folders: SharedFolder[] }> => call("setup.syncthing", { address, api_key }),
  /** This device's SSH key for Ox's own Git (made the first time), and the servers it knows; in
   * an open vault too. */
  sshKey: (): Promise<{ public: string }> => call("setup.ssh_key"),
  sshServer: (url: string): Promise<SshServer> => call("setup.ssh_server", { url }),
  sshTrust: (url: string, fingerprint: string): Promise<unknown> => call("setup.ssh_trust", { url, fingerprint }),
  sshForget: (url: string): Promise<unknown> => call("setup.ssh_forget", { url }),
  /** Android: open the settings page that grants All files access. */
  appRequestStorage: (): Promise<unknown> => call("app.request_storage"),
  /** The desktop app: save the image files on the clipboard (a file manager's copy, which
   * WebKitGTK keeps from the page) beside note `note`; the names of other files left out. */
  appPasteFiles: (note: string): Promise<{ saved: { path: string; link: string }[]; skipped: string[] }> => call("app.paste_files", { note }),
  /** The desktop app: the first file on the clipboard (a file manager's copy), for the capture
   * box: its name and bytes in base64; null if there is none. */
  appCopiedFile: (): Promise<{ name: string; data: string } | null> => call("app.copied_file"),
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
  /** One change to a task and its links (P20), with the tasks a push moves, and one undo. */
  tasksLink: (path: string, line: number, raw: string, change: LinkChange): Promise<LinkResult> => call("tasks.link", { path, line, raw, ...change }),
  tasksUpdateMany: (edits: LineEdit[]): Promise<{ changes: LineChange[] }> => call("tasks.update_many", { edits }),
  /** A task's neighbours (`key`), or a query's graph (`source`), optionally focused on a task. */
  tasksGraph: (p: { key?: string; raw?: string; source?: string; path?: string | null; focus?: string | null; before?: number; after?: number }): Promise<GraphResult> => call("tasks.graph", p),
  tasksSetFields: (path: string, line: number, raw: string, fields: TaskFields): Promise<WriteResult & { line: number; lines: string[] }> =>
    call("tasks.set_fields", { path, line, raw, fields }),
  /** Complete or reopen a task from a source (P14). */
  sourceToggle: (source: string, id: string): Promise<SourceEdit> => call("tasks.toggle", { source, id }),
  /** Change a task from a source: its source updates it at once and sends the change on. */
  sourceSetFields: (source: string, id: string, fields: TaskFields): Promise<SourceEdit> => call("tasks.set_fields", { source, id, fields }),
  reminders: (): Promise<{ reminders: Reminder[] }> => call("reminders.list", {}),
  tasksPreviewFields: (raw: string, fields: TaskFields): Promise<{ lines: string[] }> => call("tasks.preview_fields", { raw, fields }),
  timeline: (source: string, path: string | null, range?: { from: string; to: string }): Promise<TimelineResult> =>
    call("timeline.query", { source, path, ...(range ?? {}) }),
  /** The same for the calendar: with events, times, and what is late (P25). */
  calendar: (source: string, path: string | null, range: { from: string; to: string }): Promise<TimelineResult> => call("calendar.query", { source, path, ...range }),
  /** The events of some days; with a path alone, of the day that daily note is for. */
  eventsList: (q: { from: string; to?: string } | { path: string }): Promise<CalendarEvent[]> => call("events.list", q),
  eventsCreate: (e: EventCreate): Promise<EventDone> => call("events.create", e),
  eventsUpdate: (e: EventRef, change: { scope?: EventScope; set?: EventFields; delete?: boolean }): Promise<EventDone> =>
    call("events.update", { path: e.path, line: e.line, raw: e.raw, kind: e.kind, day: e.day, ...change }),
  eventsToNote: (e: EventRef): Promise<EventDone> => call("events.to_note", { path: e.path, line: e.line, raw: e.raw, kind: e.kind, day: e.day }),
  eventsTakeNotes: (e: EventRef): Promise<EventDone> => call("events.take_notes", { path: e.path, line: e.line, raw: e.raw, kind: e.kind, day: e.day }),
  /** The section under a heading, moved to a new note with a link in its place. */
  extractSection: (path: string, line: number, raw: string, to: string): Promise<EventDone> => call("note.extract", { path, line, raw, to }),
  /** An event note for a meeting of a calendar elsewhere. */
  eventsFromCalendar: (e: EventRef): Promise<EventDone> => call("events.from_calendar", { path: e.path, line: e.line, raw: e.raw, kind: e.kind, day: e.day }),
  /** Calendars from elsewhere (P25): fetched by the core, kept on this device. */
  calendarsList: (): Promise<CalendarInfo[]> => call("calendars.list", {}),
  calendarsSync: (force: boolean): Promise<CalendarInfo[]> => call("calendars.sync", { force }),
  calendarsSet: (c: CalendarSet): Promise<{ id: string; calendars: CalendarInfo[] }> => call("calendars.set", c),
  calendarsRemove: (id: string): Promise<CalendarInfo[]> => call("calendars.remove", { id }),
  icsPreview: (text: string): Promise<IcsPreview> => call("calendars.import", { text, dry_run: true }),
  icsImport: (text: string, note: string | null): Promise<EventDone & { counts: IcsPreview }> => call("calendars.import", { text, note }),
  icsExport: (path: string | null, folder: string): Promise<{ path: string; events: number }> => call("calendars.export", { path, folder }),
  /** Headings in a day's daily note for its meetings that have none. */
  eventsAddSections: (day: string): Promise<EventDone> => call("events.add_sections", { from: day }),
  /** Change keys of a section's metadata (P26); null takes one away. */
  sectionSet: (path: string, line: number, raw: string, values: Record<string, unknown>): Promise<unknown> => call("section.set", { path, line, raw, values }),
  queryRun: (query: string, path: string | null): Promise<QueryResult> => call("query.run", { query, path }),
  search: (q: string, limit = 100): Promise<SearchResult> => call("search.query", { q, limit }),
  searchReplace: (q: string, find: string, replace: string, regex: boolean, case_sensitive: boolean, dry_run: boolean): Promise<{ files: { path: string; count: number }[]; total: number; written: boolean }> =>
    call("search.replace", { q, find, replace, regex, case_sensitive, dry_run }),
  backlinks: (path: string): Promise<MentionFile[]> => call("links.backlinks", { path }),
  unlinked: (path: string): Promise<MentionFile[]> => call("links.unlinked", { path }),
  graph: (path: string, opts: { depth: number; tag?: string; folder?: string; unresolved?: boolean; types?: string[] }): Promise<GraphData> => call("graph.local", { path, ...opts }),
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
  sendtoPrograms: (path: string): Promise<SendToListing> => call("sendto.programs", { path }),
  sendtoRun: (path: string, program: string, approve = false, project = false): Promise<SendToOutcome> => call("sendto.run", { path, program, approve, project }),
  /** The command line that runs `program` (the linter) on a folder's notes ("" the vault), for a terminal. */
  sendtoPlanFolder: (program: string, folder: string, approve = false): Promise<{ line: string; cwd: string }> => call("sendto.plan_folder", { program, folder, approve }),
  /** The linter config at the vault's root, if any (the Lint plugin). */
  linterConfig: (): Promise<{ file: string | null }> => call("linter.config", {}),
  linterWriteConfig: (): Promise<{ file: string }> => call("linter.write_config", {}),
  baseQuery: (q: { path?: string; source?: string; this?: string; view?: string }): Promise<BaseResult> => call("base.query", q),
  baseUpdate: (q: { path?: string; source?: string; view?: string; set: Record<string, unknown> }): Promise<{ source: string }> => call("base.update", q),
  setProperty: (path: string, key: string, value: unknown): Promise<{ written: boolean }> => call("note.set_property", { path, key, value }),
  /** A `logbook.*` method (the Logbook plugin types its answers). */
  logbook: (method: string, params: object = {}): Promise<any> => call(`logbook.${method}`, params),
  baseProperties: (folder: string): Promise<string[]> => call("base.properties", { folder }),
  markdownHtml: (text: string): Promise<{ html: string }> => call("markdown.html", { text }),
  agentModels: (url: string): Promise<{ models: string[] }> => call("agent.models", { url }),
  /** Ox's own agent and the harnesses (presets found or not, and this computer's own). */
  agentAgents: (): Promise<{ agents: AgentInfo[] }> => call("agent.agents"),
  /** The saved conversations, newest first. */
  agentSessions: (): Promise<{ sessions: AgentSessionEntry[] }> => call("agent.sessions"),
  agentOpen: (session: string): Promise<AgentSnapshot> => call("agent.open", { session }),
  agentNew: (agent: string, model = "", access = "", notes: string[] = []): Promise<AgentSnapshot> => call("agent.new", { agent, model, access, notes }),
  /** A notes-only conversation's notes, changed (P21). */
  agentSetNotes: (session: string, notes: string[]): Promise<AgentSnapshot> => call("agent.set_notes", { session, notes }),
  /** Ask a question; the answer comes as `agent` events for the conversation. */
  /** `contextNote`: the note the context is about (a notes-only conversation gets it only when it is one of its notes). */
  agentPrompt: (session: string, text: string, context: string, settings: Record<string, unknown>, contextNote = ""): Promise<{ started: boolean }> =>
    call("agent.prompt", { session, text, context, context_note: contextNote, settings }),
  agentCancel: (session: string): Promise<{ cancelled: boolean }> => call("agent.cancel", { session }),
  /** The answer to a request for permission: an option's ID, or null to refuse. */
  agentPermission: (session: string, request: number, option: string | null): Promise<{ answered: boolean }> =>
    call("agent.permission", { session, request, option }),
  agentSetOption: (session: string, option: string, value: string): Promise<AgentSnapshot> => call("agent.set_option", { session, option, value }),
  agentRename: (session: string, title: string): Promise<AgentSnapshot> => call("agent.rename", { session, title }),
  agentDelete: (session: string): Promise<{ deleted: boolean }> => call("agent.delete", { session }),
  /** Start a harness and say what it is. */
  agentCheck: (agent: string): Promise<{ name: string; version?: string; protocol?: number; auth?: unknown[]; load: boolean; resume: boolean; command: string }> =>
    call("agent.check", { agent }),
  /** Stop every harness (the plugin was turned off). */
  agentShutdown: (): Promise<unknown> => call("agent.shutdown"),
  /** Syncthing on this device: how the vault's folder is doing (problems are in `problem`). */
  syncthingStatus: (): Promise<SyncStatus> => call("syncthing.status"),
  /** Have Syncthing scan these notes now, or the whole vault. */
  syncthingScan: (paths?: string[]): Promise<{ folder: string; scanned: number | "all" }> => call("syncthing.scan", { paths }),
  /** Syncthing's conflict copies in the vault, with the notes they belong to. */
  syncthingConflicts: (): Promise<SyncConflict[]> => call("syncthing.conflicts"),
  /** Open Syncthing's web page in the system's browser (the app). */
  syncthingOpen: (): Promise<{ url: string }> => call("syncthing.open"),
  /** Every repository the Git plugin syncs (problems are in each one's `problem`). */
  gitStatus: (): Promise<GitOverview> => call("git.status"),
  /** One repository, by its folder. */
  gitRepoStatus: (repo: string): Promise<GitStatus> => call("git.status", { repo }),
  /** The commit message the template gives now. `repo`: a repository's folder (needed only
   * when there are several, as for every call below that takes it). */
  gitMessage: (repo?: string): Promise<{ message: string }> => call("git.message", { repo }),
  /** Commit every change, pull (rebasing), push; stops at conflicts. */
  gitSync: (repo?: string): Promise<GitResult & { committed: number; pulled: number; pushed: boolean; conflicts: string[] }> => call("git.sync", { repo }),
  gitCommit: (message?: string, repo?: string): Promise<GitResult & { committed: number }> => call("git.commit", { message, repo }),
  gitPull: (repo?: string): Promise<GitResult & { pulled: number; conflicts: string[] }> => call("git.pull", { repo }),
  gitPush: (repo?: string): Promise<GitResult & { pushed: number }> => call("git.push", { repo }),
  /** A file as its repository's last commit has it (`text` null: not in it, or binary). */
  gitShow: (path: string): Promise<{ text: string | null; binary: boolean }> => call("git.show", { path }),
  /** Settle a conflicted file: its resolved text, or deleted. */
  gitResolve: (path: string, content: string | null): Promise<GitResult & { remaining: string[]; finished: boolean; pushed: boolean }> =>
    call("git.resolve", content === null ? { path, delete: true } : { path, content }),
  gitAbort: (repo?: string): Promise<GitResult> => call("git.abort", { repo }),
  /** A conflicted file's text with Git's markers (hidden settings files too). */
  gitConflict: (path: string): Promise<{ text: string | null; binary: boolean; exists: boolean }> => call("git.conflict", { path }),
  /** A repository's last commits, or a file's (its repository found from the path). */
  gitLog: (opts: { repo?: string; path?: string; limit?: number }): Promise<{ repo: string; commits: Commit[] }> => call("git.log", opts),
  /** A note as a commit left it, and before it (null: not there). */
  gitVersion: (path: string, id: string): Promise<{ before: string | null; after: string | null; binary: boolean }> => call("git.version", { path, id }),
  /** Who wrote each line of a note as its last commit has it. */
  gitBlame: (path: string): Promise<BlameData> => call("git.blame", { path }),
  /** Who you are: for a note (its repository's Git settings), or for the vault. */
  peopleMe: (path?: string): Promise<Person> => call("people.me", path ? { path } : {}),
  peopleList: (): Promise<PeopleList> => call("people.list", {}),
  peopleResolve: (name: string): Promise<{ name: string; person: Member | null }> => call("people.resolve", { name }),
  peopleSet: (name: string, values: Record<string, unknown>, opts: { rename?: string; remove?: boolean } = {}): Promise<ConfigPayload> =>
    call("people.set", { name, values, ...opts }),
  /** People × weeks (or a project's iterations): capacity, load and the tasks counted. */
  teamLoad: (q: { team?: string; from?: string; weeks?: number; source?: string }): Promise<TeamLoad> => call("team.load", q),
  /** One person's open tasks, ranked as they would be worked, with forecast finishes. */
  teamForecast: (person: string, source?: string): Promise<ForecastResult> => call("team.forecast", { person, source }),
  /** Every task's forecast finish, by its key (`path:line`, `source:id`). */
  teamForecasts: (): Promise<{ today: string; finishes: Record<string, { finish: string | null; at_risk: boolean }> }> => call("team.forecasts"),
  /** Each person's free hours this week. */
  teamFree: (): Promise<{ free: Record<string, number> }> => call("team.free"),
  githubStatus: (): Promise<GhStatus> => call("github.status"),
  /** Pull (not within a minute of the last, unless `force`), then push what waits. */
  githubSync: (force: boolean): Promise<GhStatus> => call("github.sync", { force }),
  githubPush: (): Promise<GhStatus> => call("github.push"),
  githubProjects: (owner: string): Promise<{ number: number; title: string; url: string }[]> => call("github.projects", { owner }),
  githubFields: (owner: string, number: number): Promise<{ meta: ProjectMeta; proposed: ProjectConfig }> => call("github.fields", { owner, number }),
  githubSetProject: (owner: string, number: number, project: ProjectConfig | null): Promise<ConfigPayload> =>
    call("github.set_project", project ? { owner, number, project } : { owner, number, remove: true }),
  githubSetSearch: (name: string, search: { name: string; query: string } | null): Promise<ConfigPayload> =>
    call("github.set_search", search ? { name, search } : { name, remove: true }),
  githubDrop: (id: number): Promise<{ dropped: boolean }> => call("github.drop", { id }),
  githubPushMine: (id: number): Promise<GhStatus> => call("github.push_mine", { id }),
  /** A draft in a project, with its fields. */
  githubNewDraft: (source: string, title: string, fields: TaskFields): Promise<{ id: string; reference: string | null; url: string | null; skipped: string[]; error: string | null }> =>
    call("github.new_item", { source, title, draft: true, fields }),
  /** An item made from a task line: its text, dates, priority, estimate and assignees. */
  githubItemFromLine: (source: string, line: string): Promise<{ id: string; reference: string | null; url: string | null; skipped: string[]; error: string | null }> =>
    call("github.new_item", { source, line }),
  /** The item a ticket names (or a note's `gh_ticket`), and the notes and tasks tied to it. */
  githubItem: (q: { ticket?: string; path?: string }): Promise<{ ticket: string | null; key?: string | null; item: GhItem | null; source_title?: string | null; companions: { path: string; line?: number; text: string }[] }> =>
    call("github.item", q),
  /** The notes agents changed (through MCP or the agent chat) that are not committed yet. */
  agentsChanges: (): Promise<{ changes: AgentChange[] }> => call("agents.changes"),
  /** Into the inbox: text, and a picture or file (base64, with its extension). */
  captureAdd: (p: { text: string; source?: string; ext?: string; data?: string }): Promise<{ path: string; attachment?: string }> => call("capture.add", p),
  /** What the review goes through, in order. */
  /** Every deck, with what is left in each today, and the cards set aside. */
  cardDecks: (): Promise<DeckList> => call("flashcards.decks"),
  /** The card to ask now of these decks (none: all); `keep`: the card on screen again. */
  cardNext: (decks: string[], keep?: string): Promise<Next> => call("flashcards.next", { decks, keep }),
  cardAnswer: (p: { card: CardRef; ask: string; grade: number; decks: string[] }): Promise<Next> => call("flashcards.answer", p),
  /** Set a card aside or bring it back; without `ask`, all that it asks. */
  cardAct: (p: { card: CardRef; ask?: string; op: "suspend" | "resume" | "bury" | "reset"; decks: string[] }): Promise<Next> => call("flashcards.act", p),
  cardUndo: (lines: [number, string][], decks: string[]): Promise<Next> => call("flashcards.undo", { lines, decks }),
  cardCram: (decks: string[]): Promise<{ cards: Asked[] }> => call("flashcards.cram", { decks }),
  cardStats: (): Promise<Stats> => call("flashcards.stats"),
  cardStatus: (): Promise<CardsStatus> => call("flashcards.status"),
  cardsOfNote: (path: string): Promise<{ cards: NoteCard[] }> => call("flashcards.note", { path }),
  /** An ID no card has. */
  cardNewId: (): Promise<{ id: string }> => call("flashcards.new_id"),
  reviewItems: (): Promise<{ items: ReviewItem[] }> => call("review.items"),
  /** How many items wait, and when the review is due. */
  reviewStatus: (): Promise<ReviewStatus> => call("review.status"),
  /** Do something with an item; the steps undo it. */
  reviewAct: (p: { path: string; hash?: string; line?: number; raw?: string; part?: string; nth?: number; action: Action; target?: string; heading?: string; scheduled?: string; due?: string; template?: string }): Promise<Acted> =>
    call("review.act", p),
  reviewUndo: (steps: Step[]): Promise<Record<string, never>> => call("review.undo", { steps }),
  /** The review is done: its date is kept for every device. */
  reviewFinish: (): Promise<{ last: string }> => call("review.finish"),
  /** An edit to the comments in an open note's text: the changes to make (editor offsets). */
  commentsEdit: (path: string, text: string, op: CommentOp): Promise<{ id: string; changes: { from: number; to: number; insert: string }[]; who: string }> =>
    call("comments.edit", { path, text, op }),
  commentsList: (path: string): Promise<Thread[]> => call("comments.list", { path }),
  /** An edit to a thread on code, kept in the cell's metadata: a new one names the notebook's
   * cell (`key`) or the paired note's code block (`block`, from 0). Save the note first. */
  commentsCell: (path: string, at: { key?: string; block?: number }, op: CellCommentOp): Promise<{ id: string; who: string }> =>
    call("comments.cell", { path, ...at, op }),
  commentsAll: (): Promise<ListedThread[]> => call("comments.all"),
  /** The repositories on the list, each one's own settings, and folders with a `.git` not on it. */
  gitRepos: (): Promise<GitRepoList> => call("git.repos"),
  /** Add a repository to the list, change its settings (`values` in the vault, `device` on this
   * device), or take it off. */
  gitReposSet: (folder: string, change: { values?: Record<string, unknown>; device?: Record<string, string | null>; remove?: boolean }): Promise<GitRepoList> =>
    call("git.repos.set", { folder, ...change }),
  mcpStatus: (): Promise<McpStatus> => call("mcp.status"),
  mcpInstall: (scope = "local", name = "ox"): Promise<{ output: string }> => call("mcp.install", { scope, name }),
};
