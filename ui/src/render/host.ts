// What rendered content (widgets, panes) can ask the app to do. Filled in by actions.ts, so
// rendering code does not import the app's command layer.

export type OpenMode = "current" | "tab" | "split-right";

export interface Host {
  /** Open a vault path, optionally at a zero-based line. */
  open(path: string, opts?: { line?: number; mode?: OpenMode }): void;
  /** Follow a link as written in note `from` (wikilink target or Markdown path). */
  follow(target: string, from: string, opts?: { markdown?: boolean; mode?: OpenMode; subpath?: string }): void;
  /** Open the search pane with a query. */
  search(q: string): void;
  /** Show a path in the file tree. */
  reveal(path: string): void;
  prompt(title: string, value: string): Promise<string | null>;
  notify(text: string, kind?: "info" | "warn" | "error"): void;
  /** Note names that exist (lowercase link names), to style unresolved links. */
  exists(name: string): boolean;
  /** The note with an ID (`[links] id_key`): its path and frontmatter title. */
  byId(id: string): { path: string; title?: string | null } | undefined;
  /** Open the task editor for a task line, optionally with a date field focused. */
  editTask(task: EditableTask, focus?: "start" | "scheduled" | "due"): void;
  /** Run a command by its ID, if there is one (a plugin's may be switched off). */
  command(id: string, arg?: unknown): void;
}

/** What the task editor needs: where the line is and its parsed fields. */
export interface EditableTask {
  path: string;
  line: number;
  raw: string;
  description: string;
  status: string;
  priority: string;
  start: string | null;
  scheduled: string | null;
  due: string | null;
  /** Those two as written when counted from another date (`due-2d`). */
  start_rule?: string | null;
  scheduled_rule?: string | null;
  recurrence: string | null;
  /** `[remind:: …]`, where the caller knows it. */
  remind?: string | null;
  /** `[assignee:: …]` (as the roster names them) and `[estimate:: …]`, where the caller knows. */
  assignees?: string[];
  estimate?: string | null;
  /** A task from a source (a GitHub project): its source and item, and no line. */
  source?: string;
  item?: { id: string; url?: string | null } | null;
}

export const host: Host = {
  open: () => {},
  follow: () => {},
  search: () => {},
  reveal: () => {},
  prompt: async () => null,
  notify: () => {},
  exists: () => true,
  byId: () => undefined,
  editTask: () => {},
  command: () => {},
};
