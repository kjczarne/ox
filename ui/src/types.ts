export type FileKind = "markdown" | "html" | "notebook" | "image" | "pdf" | "other";

/** A cell of a notebook's text view (crates/ox-core/src/notebook.rs). */
export type CellKind = "markdown" | "code" | "raw";
export interface CellSpan {
  kind: CellKind;
  /** First line, zero-based. */
  start: number;
  /** The cell's nbformat id (or "#index"); null for a cell not saved yet. */
  key: string | null;
}
/** One output of a code cell, as nbformat stores it. */
export interface NbOutput {
  output_type: "stream" | "execute_result" | "display_data" | "error" | string;
  name?: string;
  text?: string | string[];
  data?: Record<string, unknown>;
  metadata?: Record<string, unknown>;
  execution_count?: number | null;
  ename?: string;
  evalue?: string;
  traceback?: string[];
}
/** A thread on a code cell, kept in its metadata (crates/ox-core/src/comments/cells.rs). */
export interface CellThread {
  id: string;
  /** The line of the cell's code (from 0). */
  line: number;
  /** The words it is on; none for a comment on the line. */
  anchor?: string | null;
  comment: { author: string; time: string; text: string };
  replies?: { author: string; time: string; text: string }[];
}
export interface NotebookCell extends CellSpan {
  execution_count?: number | null;
  outputs?: NbOutput[];
  /** Comments on the cell's code. */
  comments?: CellThread[];
  /** A paired note's block: a hash of the code that made its outputs, and whether it changed. */
  ran?: string | null;
  stale?: boolean;
}
export interface NotebookPayload {
  language: string;
  kernel: { name?: string; display_name?: string; language?: string } | null;
  cells: NotebookCell[];
  /** A paired note (Markdown with `jupyter:`): its sidecar, and whether that is there and its. */
  paired?: string;
  sidecar?: "none" | "ours" | "other";
  /** The widget state saved in the notebook (or the sidecar). */
  widgets?: import("./render/widgethost").WidgetState | null;
}

export interface FileInfo {
  path: string;
  kind: FileKind;
  size: number;
  mtime: number;
  title?: string | null;
  /** A plugin shows the file as something other than text: "kanban" boards, "base" databases. */
  view?: string | null;
  /** A sidecar: the note whose outputs this notebook holds. */
  paired_with?: string | null;
  /** Its ID, under `[links] id_key`: `[[ID]]` links to it wherever it is. */
  id?: string | null;
}

/** One view of a database (an Obsidian base). */
export interface BaseResult {
  views: { name: string; type: string }[];
  view: number;
  type: "table" | "cards";
  /** `key`: the property as the view names it; `edit`: how its cells are edited (none: read-only). */
  columns: { id: string; key: string; name: string; width: number | null; edit: "text" | "number" | "checkbox" | "date" | "datetime" | "list" | null }[];
  groups: { key: unknown; rows: { path: string; cells: unknown[]; image?: string }[] }[];
  total: number;
  errors: string[];
  options: Record<string, any>;
  ms: number;
}

export interface Config {
  daily: { folder: string; format: string; template: string; open_on_startup: boolean };
  templates: { folder: string; date_format: string; time_format: string };
  editor: {
    vim: boolean;
    line_numbers: boolean;
    tab_size: number;
    line_wrap: boolean;
    autosave_ms: number;
    readable_line_length: number;
  };
  files: { new_file_location: string; new_file_folder: string; attachment_folder: string };
  appearance: {
    interface_font: string;
    text_font: string;
    mono_font: string;
    text_size: number;
    /** Heading sizes such as "1.6em" or "26px"; empty for the built-in size. */
    heading_size: Record<"h1" | "h2" | "h3" | "h4" | "h5" | "h6", string>;
    light: Record<"background" | "sidebar" | "text" | "accent" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6", string>;
    dark: Record<"background" | "sidebar" | "text" | "accent" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6", string>;
  };
  tasks: {
    format: string;
    set_done_date: boolean;
    statuses: { symbol: string; name: string; next: string; type: string }[];
    presets: Record<string, string>;
    /** What a task moving later does to the tasks waiting for it (P20). */
    push_waiting?: PushMode;
    /** Levels of the task editor's graph, before and after the task (0: all). */
    graph_depth_before?: number;
    graph_depth_after?: number;
  };
  schemas?: { dirs: string[]; rules: { folder?: string; tag?: string; schema: string }[] };
  /** `[plugins.<id>]`: `enabled` and the plugin's settings. */
  plugins: Record<string, Record<string, unknown>>;
  /** `[people."Name"]`: a person's colour, for their lines and comments. */
  people?: Record<string, { color: string; aliases?: string[]; github?: string; email?: string; team?: string; capacity?: string; away?: string[] }>;
}

export interface KeymapFile {
  source: "ox" | "obsidian" | "none";
  bindings: Record<string, string[]>;
  errors: string[];
}

export interface ConfigPayload {
  config: Config;
  warnings: string[];
  keymap: KeymapFile;
  vimrc: { path: string; text: string } | null;
  obsidian_commands: Record<string, string>;
}

export interface VaultInfo extends ConfigPayload {
  root: string;
  name: string;
  version: string;
  today: string;
  workspace: unknown;
  stats: { files: number; notes: number; folders: number; scan_ms: number };
  /** What this build of the core can do here (crates/ox-core/src/rpc.rs, `features`). */
  features?: Features;
}

export interface Features {
  platform: string;
  terminal: boolean;
  /** Running notebook cells in Jupyter kernels. */
  kernels: boolean;
  /** Opening files and links in other apps. */
  open_external: boolean;
  pdf: boolean;
  zotero: boolean;
  /** Changes by other apps may not reach the watcher: rescan now and then. */
  rescan: boolean;
  /** Sending a note to another program (Pandoc…); not on Android. */
  send_to?: boolean;
  /** Agent harnesses over ACP (Hermes, Claude Code…); not on Android. */
  harnesses?: boolean;
}

export interface Hit {
  /** "title": the frontmatter's; "id": the note's ID (`[links] id_key`), its first characters. */
  kind: "file" | "alias" | "heading" | "title" | "id";
  path: string;
  file_kind: FileKind;
  name: string;
  detail?: string;
  level?: number;
  line?: number;
  score: number;
  indices: number[];
  path_indices?: number[];
}

export interface Heading {
  level: number;
  text: string;
  line: number;
}

export interface NoteMeta {
  path: string;
  kind: FileKind;
  hash: string | null;
  headings: Heading[] | null;
  blocks: { id: string; line: number }[] | null;
  aliases: string[] | null;
  tags: string[] | null;
  frontmatter: Record<string, unknown> | null;
  daily_date: string | null;
}

export interface OxEvent {
  type: "file" | "renamed" | "tree" | "config" | "resync" | "connection" | "ui_request" | "term" | "term_exit" | "agent" | "kernel" | "library" | "sources";
  path?: string;
  change?: "created" | "modified" | "removed";
  hash?: string | null;
  origin?: "ox" | "external";
  moves?: [string, string][];
  file?: "config" | "keymap" | "vimrc" | "tags" | "schemas" | "extensions" | "flashcards";
  connected?: boolean;
  /** ui_request, term, term_exit */
  id?: number;
  method?: string;
  params?: any;
  /** term: output, base64; agent: what happened (`kind` and its fields) */
  data?: any;
  code?: number | null;
  /** library: how many references it has now */
  count?: number;
  /** agent: the conversation, and the event's number in it (one more than the last) */
  session?: string;
  seq?: number;
  /** sources: the source whose tasks or queue changed, and how many edits wait to be sent */
  source?: string;
  pending?: number;
}

export interface Diagnostic {
  line: number;
  col: number;
  end_line: number;
  end_col: number;
  severity: "error" | "warning";
  message: string;
  /** Ox's own checks, or a guard's (the Logbook's). */
  source: "yaml" | "frontmatter" | "schema" | "tags" | string;
  key?: string;
  /** A guard's rule code (`LB204`). */
  code?: string;
}

export interface LintResult {
  diagnostics: Diagnostic[];
  schema: { id: string; file: string; reason: string } | null;
  frontmatter: Record<string, unknown> | null;
  frontmatter_lines: [number, number] | null;
  /** The note is read-only (a sealed entry): why. */
  sealed?: string;
  /** Frontmatter keys that may not change, and what to say on them. */
  locked?: string[];
  locked_hint?: string;
}

export interface TagRegistryInfo {
  present: boolean;
  path: string;
  tags: { tag: string; description: string }[];
  namespaces: string[];
  error: string | null;
}

export interface McpStatus {
  url: string | null;
  command: string;
  claude: string | null;
  tools: string[];
}

export interface ChildOut {
  line: number;
  raw: string;
  text: string;
  status?: string;
  status_type?: string;
  children: ChildOut[];
}

export interface TaskOut {
  path: string;
  line: number;
  raw: string;
  status: string;
  status_type: string;
  status_name: string;
  description: string;
  due: string | null;
  /** The start and scheduled dates as written when counted from another date (`due-2d`). */
  start_rule?: string | null;
  scheduled_rule?: string | null;
  scheduled: string | null;
  start: string | null;
  created: string | null;
  done: string | null;
  cancelled: string | null;
  priority: string;
  recurrence: string | null;
  /** `[remind:: …]` as written: YYYY-MM-DD, YYYY-MM-DD HH:MM, or relative to the task's date
   * (`due-2d`, `scheduled-1d 17:00`). */
  remind?: string | null;
  /** When that reminder comes (YYYY-MM-DD or YYYY-MM-DD HH:MM); null for one relative to a date
   * the task does not have. */
  remind_at?: string | null;
  tags: string[];
  heading: string | null;
  urgency: number;
  children: ChildOut[];
  /** Who it is for, by the names the roster gives them. */
  assignees?: string[];
  /** `[estimate:: …]` as written, and in hours. */
  estimate?: string | null;
  hours?: number | null;
  /** Other `[key:: value]` fields on the line, in order. */
  fields?: TaskField[];
  /** `🆔`/`[id:: …]`, and the IDs of the tasks it waits for (`⛔`/`[dependsOn:: …]`). */
  id?: string | null;
  depends_on?: string[];
  /** A task from a source (a GitHub project): its source, and the item. `path` is then the
   * source's title, and `line` is 0. */
  source?: string;
  item?: SourceItem;
}

export interface TaskField {
  key: string;
  value: string;
}

/** What a task from a source adds: the item's ID, where it is, its iteration. */
export interface SourceItem {
  id: string;
  url: string | null;
  updated: string | null;
  /** `owner/repo#12`; null for a draft. */
  reference: string | null;
  iteration: { id: string; title: string; start: string; end: string } | null;
}

/** What an edit to a task from a source did: whether anything changed, the edits that undo it,
 * and how many edits wait to be sent. */
export interface SourceEdit {
  written: boolean;
  undo: TaskFields;
  pending: number;
}

/** Someone in `[people."Name"]`. */
export interface Member {
  name: string;
  color: string;
  aliases: string[];
  github: string;
  email: string;
  team: string;
  capacity: string;
  away: string[];
  me: boolean;
}

/** `[plugins.team]`. */
export interface TeamSettings {
  capacity: string;
  day_hours: number;
  work_days: string;
  default_estimate: string;
  my_work: string;
  team: string;
  delegated: string;
}

export interface PeopleList {
  people: Member[];
  /** Your name, as the roster has it; "" when unknown. */
  me: string;
  teams: string[];
  settings: TeamSettings;
}

export interface TasksResult {
  groups: { names: string[]; tasks: TaskOut[] }[];
  total: number;
  errors: string[];
  hide: string[];
  tree: boolean;
  short: boolean;
  explain?: string;
  ms: number;
}

export interface QueryRow {
  path: string;
  line?: number;
  cells: unknown[];
  task?: TaskOut;
}

export interface QueryResult {
  kind: "table" | "list" | "task" | null;
  columns: string[];
  groups: { key: unknown; rows: QueryRow[] }[];
  count: number;
  errors: string[];
  view: string | null;
  this: unknown;
  ms: number;
}

export interface LineMatch {
  line: number;
  text: string;
  ranges: [number, number][];
  /** In a notebook cell's output (`line` is the cell's last line). */
  output?: boolean;
}

export interface SearchResult {
  hits: { path: string; matches: LineMatch[]; total_matches: number }[];
  total: number;
  indexed: boolean;
  ms: number;
}

export interface MentionFile {
  path: string;
  items: LineMatch[];
  /** For backlinks: the types of its links to the note, frontmatter keys, "" for the body. */
  types?: string[];
}

export interface GraphData {
  nodes: { id: string; name: string; depth: number; exists: boolean; kind: FileKind | null }[];
  /** `types`: the links' types, frontmatter keys, "" for the body. */
  edges: { source: string; target: string; types?: string[] }[];
}

export interface TagCount {
  tag: string;
  count: number;
  direct: number;
}

/** Field changes for `tasks.set_fields`: absent fields stay; null or "" removes a date. */
/** An open task with a reminder (`reminders.list`). */
export interface Reminder {
  path: string;
  line: number;
  raw: string;
  description: string;
  status: string;
  /** When it comes: YYYY-MM-DD, or YYYY-MM-DD HH:MM. */
  remind: string;
  /** The field as written when it is relative to the task's date (`due-2d`). */
  rule?: string | null;
  due: string | null;
  scheduled: string | null;
  start?: string | null;
  priority: string;
  recurrence: string | null;
  /** An event's (P25): when it is. Its `raw` may be a heading's line, or empty for a note. */
  event?: { date: string; start: string | null; end: string | null } | null;
}

export interface TaskFields {
  description?: string;
  status?: string;
  /** A source's own status by name (a GitHub project's `Backlog`): tasks from sources only. */
  status_name?: string;
  /** A source's iteration by title (null: none): tasks from sources only. */
  iteration?: string | null;
  priority?: string;
  recurrence?: string;
  /** YYYY-MM-DD, YYYY-MM-DD HH:MM, or relative to the task's date (`due-2d`); null or ""
   * removes the reminder. */
  remind?: string | null;
  /** Dates: YYYY-MM-DD; start and scheduled also take one counted from another (`due-2d`). */
  start?: string | null;
  scheduled?: string | null;
  due?: string | null;
  /** Who it is for; an empty list removes the field. */
  assignees?: string[];
  /** `4h`, `90m`, `1.5d`; null or "" removes it. */
  estimate?: string | null;
  /** Other fields by key: a value sets one, null or "" removes it. */
  fields?: Record<string, string | null>;
  /** The task's ID (`🆔`, `[id:: …]`); null or "" removes it. */
  id?: string | null;
  /** The IDs it waits for (`⛔`, `[dependsOn:: …]`); an empty list removes the field. */
  depends_on?: string[];
  /** The time the line begins with (`09:00 - 10:30`, or `09:00`); null or "" removes it. */
  time?: string | null;
}

/** `[tasks] push_waiting`: off, or how waiting tasks move when one moves later. */
export type PushMode = "off" | "keep_gaps" | "use_slack";

/** Lines of a note to change: what they read now, near `line`, and what replaces them. */
export interface LineEdit {
  path: string;
  line: number;
  expect: string[];
  new: string[];
}

export interface LineChange {
  path: string;
  line: number;
  lines: string[];
  before: string[];
}

/** `tasks.link`: a change to a task, its links and the tasks a push moves, with one undo. */
export interface LinkResult {
  path: string;
  line: number;
  lines: string[];
  changes: LineChange[];
  moved: { key: string; path: string; description: string; days: number }[];
  linked: string[];
  undo: LineEdit[];
  written: boolean;
}

export interface LinkChange {
  fields?: TaskFields;
  /** Tasks by `path:line`, or IDs kept as they are. */
  waits_for?: string[];
  /** Tasks by `path:line`. */
  blocks?: string[];
  push?: PushMode;
  dry_run?: boolean;
}

/** A task in a dependency graph (`tasks.graph`). */
export interface GraphNode {
  key: string;
  path: string;
  line: number;
  raw: string;
  heading: string | null;
  status: string;
  status_type: string;
  description: string;
  priority: string;
  start: string | null;
  scheduled: string | null;
  due: string | null;
  /** The start and scheduled dates as written when counted from another date (`due-2d`). */
  start_rule?: string | null;
  scheduled_rule?: string | null;
  done: string | null;
  recurrence: string | null;
  remind: string | null;
  assignees: string[];
  estimate: string | null;
  id: string | null;
  depends_on: string[];
  tags: string[];
  level: "over" | "today" | "soon" | "week" | "later" | "done" | "none";
  days_left: number | null;
  blocked: boolean;
  critical: boolean;
  in_loop: boolean;
  outside: boolean;
  problems: string[];
}

export interface GraphEdge {
  from: string;
  to: string;
  conflict: boolean;
  done: boolean;
  critical: boolean;
  in_loop: boolean;
}

export interface GraphResult {
  nodes: GraphNode[];
  edges: GraphEdge[];
  focus: string | null;
  hidden: number;
  before: number;
  after: number;
  show_critical: boolean;
  errors: string[];
  ms: number;
}

export interface TimelineRow {
  key: string;
  path: string;
  line: number;
  /** For a card on a Kanban board: its column. */
  board_lane?: string | null;
  raw: string;
  description: string;
  status: string;
  status_type: string;
  heading: string | null;
  priority: string;
  tags: string[];
  start: string | null;
  scheduled: string | null;
  due: string | null;
  /** The start and scheduled dates as written when counted from another date (`due-2d`). */
  start_rule?: string | null;
  scheduled_rule?: string | null;
  done: string | null;
  recurrence: string | null;
  remind?: string | null;
  from: string;
  to: string;
  scheduled_only: boolean;
  days_left: number;
  level: "over" | "today" | "soon" | "week" | "later" | "done";
  done_late: number | null;
  occurrences: string[];
  id: string | null;
  depends_on: string[];
  blocked_by: string[];
  /** On a critical path (shown with `show critical path`). */
  critical?: boolean;
  /** Who it is for, by the names the roster gives them. */
  assignees?: string[];
  estimate?: string | null;
  hours?: number | null;
  /** A task from a source: its key is `source:id`, and it has no line. */
  source?: string;
  item?: SourceItem;
  /** The time its line begins with (`HH:MM`), the day that is for, and the text without it. */
  time?: { date: string; start: string; end: string | null; title: string };
}

/** "calendar": from a calendar elsewhere, only read. */
export type EventKind = "inline" | "note" | "section" | "calendar";

/** An event on one of its days (P25). */
export interface CalendarEvent {
  key: string;
  path: string;
  line: number;
  raw: string;
  kind: EventKind;
  title: string;
  /** Its day by the rule: what a change to one day of a repeating event names. */
  day: string;
  date: string;
  end_date: string;
  /** `HH:MM`; no end: the default length. */
  start: string | null;
  end: string | null;
  all_day: boolean;
  repeat: string | null;
  first: string;
  until: string | null;
  remind: string | null;
  color: string | null;
  location?: string | null;
  wants_notes: boolean;
  tags: string[];
  /** The section with its notes in that day's daily note. */
  notes: { path: string; line: number; raw: string; written: boolean; times: boolean } | null;
  /** The task this is time for. */
  task: { line: number; raw: string; done: boolean } | null;
  warning: string | null;
  /** The calendar elsewhere it is from. */
  calendar?: { id: string; name: string; uid: string; of_day: string | null; url: string | null; description: string | null };
}

/** A calendar from elsewhere (never with its address, which is a secret). */
export interface CalendarInfo {
  id: string;
  name: string;
  color: string;
  /** Its meetings count for the headings of a day's meetings. */
  meetings: boolean;
  on: boolean;
  /** How many it has; null: not fetched yet. */
  events: number | null;
  fetched: string | null;
  error: string | null;
  unknown_zones: string[];
}

export interface CalendarSet {
  /** None: a new one. */
  id?: string;
  name: string;
  /** None: the one it has. */
  address?: string;
  color: string;
  meetings: boolean;
  on: boolean;
}

/** What an `.ics` file has. */
export interface IcsPreview {
  name: string | null;
  /** New here, and those the vault has already. */
  events: number;
  there: number;
  need_notes: number;
  unknown_zones: string[];
  sample: { title: string; date: string; start: string | null; repeat: string | null }[];
}

export interface EventFields {
  title?: string;
  date?: string;
  end_date?: string | null;
  start?: string | null;
  end?: string | null;
  all_day?: boolean;
  repeat?: string | null;
  until?: string | null;
  remind?: string | null;
  color?: string | null;
  notes?: boolean;
}

export type EventScope = "this" | "later" | "all";

/** Which event, on which of its days. */
export interface EventRef {
  path: string;
  line: number;
  raw: string;
  kind: EventKind;
  day: string;
}

export interface EventCreate {
  what: "event" | "task" | "section" | "repeat" | "note";
  title: string;
  date: string;
  end_date?: string | null;
  start?: string | null;
  end?: string | null;
  all_day?: boolean;
  repeat?: string | null;
  remind?: string | null;
  /** The note for repeating events, when the setting names none. */
  note?: string | null;
}

/** A change to events: where, and what takes it back. */
export interface EventDone {
  path: string;
  line: number;
  written: boolean;
  undo: LineEdit[];
  created?: string;
  also_created?: string[];
  /** From, to. */
  renamed?: [string, string];
  /** Where a deleted note went. */
  trashed?: string;
  /** Notes whose links to an extracted section stay as they were (a logbook's). */
  skipped?: string[];
}

export interface TimelineResult {
  from: string;
  to: string;
  today: string;
  reference: string;
  lanes: { name: string; rows: TimelineRow[] }[];
  later: TimelineRow[];
  later_total: number;
  edges: { from: string; to: string; conflict: boolean; critical?: boolean }[];
  total: number;
  errors: string[];
  /** The calendars from elsewhere, shown or not. */
  calendars?: { id: string; name: string; color: string }[];
  options: {
    before: number;
    after: number;
    bar_from: string;
    show_done: boolean;
    show_scheduled: boolean;
    show_recurrences: boolean;
    show_dependencies: boolean;
    show_critical?: boolean;
    /** "graph": a block drawn as a dependency graph. */
    layout?: string;
    /** The calendar's span: "day", "3", "5", "week", "month" or "list". */
    span?: string;
    show_events?: boolean;
    show_calendars?: boolean;
    show_late?: boolean;
    later_chips: number;
    soon_days: number;
    week_days: number;
  };
  /** What each layer has in the range, shown or not. */
  layers: { done: number; scheduled: number; recurrences: number; dependencies: number; critical?: number; events?: number; late?: number };
  /** For the calendar: the events of these days, and the open tasks that are late or due soon. */
  events?: CalendarEvent[];
  late?: TimelineRow[];
  soon?: TimelineRow[];
  /** For a calendar in a note: the day the note is about. */
  note_date?: string | null;
  /** Sources of tasks from outside the vault, for the view's toggles. */
  sources?: { name: string; title: string; tasks: number; iterations?: { id: string; title: string; start: string; end: string }[] }[];
  ms: number;
}
