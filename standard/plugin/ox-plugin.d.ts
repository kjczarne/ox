// Types of the Ox plugin standard, version 1. A plugin's main.js can use them for checking and
// completion, without a build:
//
//   /** @param {import("./ox-plugin").Ox} ox */
//   export default function activate(ox) { … }
//
// The guide's page "The plugin standard" explains them. MIT licence.

/** What `main.js` exports by default. It runs each time the plugin starts. */
export type Activate = (ox: Ox) => void | Promise<void>;

/** Stops what was started: timers, listeners, observers. */
export type Dispose = () => void;

/** The end of a drawing: nothing, or how to clean up after it. */
export type Drawn = void | Dispose | Promise<void | Dispose>;

export interface Ox {
  /** The version of the standard this Ox supports. */
  readonly standard: 1;
  /** Ox's version, such as "1.13.0". */
  readonly version: string;
  /** The plugin's ID. */
  readonly id: string;

  // Registering. Everything with a name must be in plugin.json's `contributes`.

  /** The plugin's settings as they are now, defaults included. */
  settings(): Record<string, any>;
  /** Called after a setting changes. Drawn blocks are drawn again by themselves. */
  onSettingsChange(fn: () => void): Dispose;
  /** Draw code blocks of a language in place of their text. */
  registerRenderer(lang: string, draw: (el: HTMLElement, source: string, ctx: BlockContext) => Drawn): void;
  /** Draw fenced divs of a class (`::: {.name key=value}`) from the Markdown between the fences. */
  registerDiv(cls: string, draw: (el: HTMLElement, source: string, ctx: BlockContext & { attrs: Record<string, string> }) => Drawn): void;
  /** Draw a shortcode (`{{< name arg key=value >}}`) within its line. */
  registerShortcode(name: string, draw: (el: HTMLElement, call: { args: string[]; named: Record<string, string> }, ctx: BlockContext) => Drawn): void;
  /** What a command does. Its title and help are in plugin.json. */
  registerCommand(id: string, run: () => unknown): void;
  /** A tab that is not a file. Open it with `ox.ui.openView(id)`. */
  registerView(id: string, mount: (el: HTMLElement, ctx: ViewContext) => Drawn): void;
  /** A panel in a sidebar. The user can move it to a tab. */
  registerPanel(id: string, mount: (el: HTMLElement) => Drawn): void;
  /** Show files by their extension, in place of their text (Ctrl+E shows the text). */
  registerFileView(extension: string, mount: (el: HTMLElement, ctx: ViewContext & { path: string }) => Drawn): void;
  /** An item in the status bar, asked again after every edit, after files and settings
   * change, after `ox.storage.set`, and after `ox.redraw()`. */
  registerStatusItem(name: string, item: { render(): { text: string; title?: string } | null; onClick?(): void }): void;
  /** Open links of a scheme (`isbn:978…`). */
  registerUrlHandler(scheme: string, open: (href: string, from: string) => unknown): void;
  /** Completions in Markdown: a CodeMirror completion source. */
  registerCompletionSource(source: (ctx: any) => any): void;
  /** A CodeMirror extension for every editor, made for each from its path. Use the modules in
   * `ox.codemirror`. */
  registerEditorExtension(make: (ctx: { path: string; tabId: string | null }) => any): void;
  /** Run when the plugin stops: it is switched off, changed, or no longer allowed. */
  onDisable(fn: Dispose): void;
  /** Draw the plugin's blocks in open notes again, and ask its status items again, when what they
   * show has changed. */
  redraw(): void;

  // Doing.

  readonly notes: Notes;
  /** Run a query, in the language of `query` blocks. */
  query(text: string, path?: string): Promise<QueryResult>;
  readonly tasks: Tasks;
  readonly editor: Editor;
  readonly ui: Ui;
  readonly storage: Storage;
  /** Like the browser's `fetch`, made by Ox itself, so a site's CORS rules do not apply. The
   * body is text or bytes, and the response comes whole. */
  fetch(url: string, init?: { method?: string; headers?: Record<string, string>; body?: string | Uint8Array | ArrayBuffer }): Promise<Response>;
  /** Draw Markdown in `el` as Ox shows a note: links, embeds, images, maths and blocks work.
   * `path` is the note it is from, or is to be read as: links start there. */
  render(el: HTMLElement, text: string, path: string): Dispose;
  /** Markdown as plain HTML, with any HTML in it shown as text: safe to put in `innerHTML`. Links
   * to notes, embeds, images and maths stay as text: `render` draws those. */
  markdown(text: string): Promise<string>;
  /** Text with `& < > " '` escaped for HTML. */
  escape(text: string): string;
  /** Ox's own CodeMirror modules: `state` is `@codemirror/state`, and so on. A plugin that
   * brings its own copy of them does not work. */
  readonly codemirror: { state: any; view: any; language: any; commands: any; autocomplete: any; search: any; lezerHighlight: any };
  /** Experimental, and not part of the standard: a method of Ox's core. It may change in any
   * release. */
  rpc(method: string, params?: unknown): Promise<any>;
}

export interface BlockContext {
  /** The note the block is in. */
  path: string;
}

export interface ViewContext {
  tabId: string;
  /** Kept with the tab, also when Ox is closed. */
  state: Record<string, unknown>;
  setState(patch: Record<string, unknown>): void;
  /** Whether its tab is the active one. */
  isActive(): boolean;
}

export interface NoteFile {
  /** From the vault's folder: "Projects/Alpha.md". */
  path: string;
  /** "markdown", "html", "notebook", "image", "pdf" or "other". */
  kind: string;
  title: string | null;
  size: number;
  /** When it last changed on this disk, in milliseconds since 1970. Syncing can reset it. */
  mtime: number;
}

export interface Notes {
  /** The vault's files. */
  list(): NoteFile[];
  /** A file's text, with edits not saved yet. Fails when there is no such file. */
  read(path: string): Promise<{ path: string; text: string; hash: string }>;
  /** Save a file read before: `hash` is the one `read` gave. Fails, with `code` "conflict", when
   * the file changed since: read it again, make the change again, and write. */
  write(path: string, text: string, hash: string): Promise<{ path: string; hash: string }>;
  /** Change a file safely, open or not: `change` gets its text as it is at that moment, typing not
   * saved yet included, with "\n" line endings, and returns the new text (or nothing, to leave
   * it). It must not be async, and can be called again when another program changed the file.
   * The promise ends once the change is on disk. Prefer this to `read` and `write`. */
  edit(path: string, change: (text: string) => string | null | undefined): Promise<{ path: string; hash: string }>;
  /** Make a new file, and its folders. Fails when there is one. */
  create(path: string, text: string): Promise<{ path: string; hash: string }>;
  /** A file's bytes, such as a picture's: `URL.createObjectURL(await ox.notes.blob(path))`. */
  blob(path: string): Promise<Blob>;
  /** Called when files are made, changed, moved or removed on disk, by Ox or by another program.
   * Typing in a note counts once Ox has saved it, about a second later. */
  onChange(fn: (change: { type: "created" | "modified" | "removed" | "renamed"; path: string; from?: string }) => void): Dispose;
}

export interface QueryResult {
  kind: "table" | "list" | "task" | null;
  columns: string[];
  groups: { key: unknown; rows: { path: string; line?: number; cells: unknown[] }[] }[];
  /** What is wrong with the query. */
  errors: string[];
}

export interface Task {
  path: string;
  /** Counted from 0. */
  line: number;
  /** The line as written. */
  raw: string;
  /** What is between the brackets: " ", "x", "/". */
  status: string;
  /** What the task says, without its dates and other fields. */
  description: string;
  /** YYYY-MM-DD */
  due: string | null;
  scheduled: string | null;
  start: string | null;
  done: string | null;
  priority: string;
  tags: string[];
  heading: string | null;
}

export interface Tasks {
  /** The tasks a query in the language of `tasks` blocks finds ("not done\ndue before today"). */
  query(text: string, path?: string): Promise<Task[]>;
  /** Complete a task, or open it again, as a click on its box does. Completing one can add the date
   * to its line, and makes the next one of a task that repeats. */
  toggle(task: Pick<Task, "path" | "line" | "raw">): Promise<void>;
  /** Set a date, or remove it with null. */
  setDate(task: Pick<Task, "path" | "line" | "raw">, field: "due" | "scheduled" | "start", date: string | null): Promise<void>;
}

/** The editor of the note in front. */
export interface Editor {
  /** The note in front, or null. */
  path(): string | null;
  /** Its text, with edits not saved yet, or null when no editor shows it. */
  text(): string | null;
  /** Positions count characters with "\n" line endings, whatever the file has. It is still there
   * when a command runs from the palette. */
  selection(): { from: number; to: number; text: string } | null;
  /** Put text in place of the selection, or at the cursor. False when there is no editor. */
  insert(text: string): boolean;
  /** Put text in place of a part of the note. */
  replace(from: number, to: number, text: string): boolean;
}

export interface Ui {
  notice(text: string, kind?: "info" | "warn" | "error"): void;
  /** Choose one from a list. Null when the user closes it. */
  pick(title: string, items: string[]): Promise<string | null>;
  /** Ask for a line of text. Null when the user closes it. */
  ask(question: string, opts?: { value?: string; placeholder?: string }): Promise<string | null>;
  /** Ask yes or no. */
  confirm(question: string, yes?: string): Promise<boolean>;
  /** Open a file. `line` counts from 0. */
  open(path: string, opts?: { where?: "current" | "tab" | "split"; line?: number }): Promise<void>;
  /** Open a web, mail or Zotero address in the system's program for it. */
  openUrl(url: string): void;
  /** Open one of the plugin's views. When a tab shows it already, go there: it is not mounted
   * again if that tab is in front. */
  openView(id: string): Promise<void>;
  theme(): "light" | "dark";
}

/** The plugin's own data: JSON in `.ox/extensions/<id>/data.json`, so it goes with the vault. */
export interface Storage {
  get(key: string): any;
  /** Undefined removes the key. */
  set(key: string, value: unknown): Promise<void>;
}
