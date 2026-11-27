export type FileKind = "markdown" | "html" | "image" | "pdf" | "other";

export interface FileInfo {
  path: string;
  kind: FileKind;
  size: number;
  mtime: number;
  title?: string | null;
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
  files: { new_file_location: string; new_file_folder: string };
  tasks: {
    format: string;
    set_done_date: boolean;
    statuses: { symbol: string; name: string; next: string; type: string }[];
    presets: Record<string, string>;
  };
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
}

export interface Hit {
  kind: "file" | "alias" | "heading";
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
  type: "file" | "renamed" | "tree" | "config" | "resync" | "connection";
  path?: string;
  change?: "created" | "modified" | "removed";
  hash?: string | null;
  origin?: "ox" | "external";
  moves?: [string, string][];
  file?: "config" | "keymap" | "vimrc";
  connected?: boolean;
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
  scheduled: string | null;
  start: string | null;
  created: string | null;
  done: string | null;
  cancelled: string | null;
  priority: string;
  recurrence: string | null;
  tags: string[];
  heading: string | null;
  urgency: number;
  children: ChildOut[];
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
}

export interface GraphData {
  nodes: { id: string; name: string; depth: number; exists: boolean; kind: FileKind | null }[];
  edges: { source: string; target: string }[];
}

export interface TagCount {
  tag: string;
  count: number;
  direct: number;
}
