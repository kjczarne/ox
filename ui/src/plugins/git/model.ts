// The Git plugin's model: what the core says about the repositories it syncs
// (crates/ox-core/src/git/), put as the status bar and the panel show it, which repository holds
// a note, and conflicted files split into the two sides of their conflict markers. No DOM, so it
// is tested in node (test/unit/git.test.ts).

export interface FileChange {
  path: string;
  /** modified, added, deleted, renamed, untracked or typechange. */
  kind: string;
  from?: string;
}

/** When a repository syncs on its own: its own settings, else the plugin's. */
export interface Auto {
  /** Minutes; 0: never. */
  every: number;
  on_start: boolean;
  when_hidden: boolean;
}

/** One repository in `git.status`. Problems reaching it are in `problem`, not errors. */
export interface GitStatus {
  /** Its folder in the vault ("" for the root), which names it to the core. */
  folder: string;
  name: string;
  /** In the vault's list (false: the vault's root, with no list). */
  listed: boolean;
  auto: Auto;
  /** The operation running now (sync, commit, pull, push, resolve, abort). */
  running: string | null;
  last: { at: number; action: string; ok: boolean; message: string; problems?: GateProblem[] } | null;
  /** A sync stopped at conflicts: resolving them pushes. */
  pending_push: boolean;
  problem: { code: string; message: string } | null;
  /** "git" (the program) or "library". */
  backend?: string;
  /** The repository's folder, and where the vault is in it. */
  top?: string;
  prefix?: string;
  /** Syncthing syncs this vault too, `.git` and all. */
  syncthing?: boolean;
  branch?: string | null;
  upstream?: string | null;
  ahead?: number;
  behind?: number;
  changes?: FileChange[];
  conflicts?: string[];
  operation?: "rebase" | "merge" | null;
  has_remote?: boolean;
  /** The remote's address, when Ox's own Git reaches it over SSH. */
  ssh?: string | null;
  /** Changed notes an agent wrote, and which agents: the next commit names them. */
  agents?: Record<string, string[]>;
}

/** One of the Logbook's gate's problems, when it refused a commit or a push (Ox's gate, a
 * Git hook's or the remote's), with its path in the vault. */
export interface GateProblem {
  /** `LB402`. */
  rule: string;
  /** `sealed-changed`. */
  name: string;
  severity: "error" | "warning";
  path: string;
  message: string;
  /** Zero-based. */
  line?: number;
}

/** A row of the panel's list of the gate's problems. */
export interface GateRow {
  path: string;
  line?: number;
  rule: string;
  error: boolean;
  /** `entries/x.md:5`. */
  place: string;
  message: string;
  title: string;
}

/** The gate's problems as the panel lists them: errors first, then by place. */
export function gateRows(problems: GateProblem[] | undefined): GateRow[] {
  return (problems ?? [])
    .map((p) => {
      const place = p.line == null ? p.path : `${p.path}:${p.line + 1}`;
      return {
        path: p.path,
        line: p.line,
        rule: p.rule,
        error: p.severity === "error",
        place,
        message: p.message,
        title: `${place}: ${p.severity} ${p.rule} ${p.name}: ${p.message}`,
      };
    })
    .sort((a, b) => Number(b.error) - Number(a.error) || a.path.localeCompare(b.path) || (a.line ?? -1) - (b.line ?? -1));
}

/** `git.status`: every repository the plugin syncs. */
export interface GitOverview {
  enabled: boolean;
  repos: GitStatus[];
}

/** A repository on the list (`git.repos`), with what it sets for itself. */
export interface GitRepo {
  folder: string;
  name: string;
  listed: boolean;
  auto: Auto;
  /** Its own settings: in the vault (commit_message, name, backend, auto_sync…) and on this
   * device (username, author_name, author_email; the token only as whether it is set). */
  own: { vault: Record<string, unknown>; device: Record<string, string | boolean> };
}

/** `git.repos`. `has_list`: the vault lists its repositories (else the root is the one). */
export interface GitRepoList {
  repos: GitRepo[];
  candidates: string[];
  has_list: boolean;
}

/** A commit in `git.log`. */
export interface Commit {
  id: string;
  /** Seconds since 1970. */
  time: number;
  author: string;
  email: string;
  summary: string;
  /** Its `Co-authored-by:` trailers, as `Name <email>`. */
  coauthors?: string[];
}

/** Who wrote each line of a note as its last commit has it (`git.blame`). */
export interface BlameData {
  commits: Commit[];
  /** For each line of `text`, an index into `commits`. */
  lines: number[];
  /** The note as the last commit has it (null: not committed, or not text). */
  text: string | null;
  binary: boolean;
  me: Person;
}

/** Someone as Ox shows them; `from` says where your own name came from ("" unknown). */
export interface Person {
  name: string;
  email: string;
  from: "git" | "ox" | "";
}

export type Level = "ok" | "busy" | "warn" | "error";

export interface StatusView {
  text: string;
  title: string;
  level: Level;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

const RUNNING: Record<string, string> = {
  sync: "syncing",
  commit: "committing",
  pull: "pulling",
  push: "pushing",
  resolve: "resolving",
  abort: "giving up the pull",
};

const worse = (a: Level, b: Level): Level => {
  const order: Level[] = ["ok", "busy", "warn", "error"];
  return order.indexOf(a) >= order.indexOf(b) ? a : b;
};

/** The status item (null: not asked yet; `failed`: the call to the core failed; `running`: an
 * operation this window started and is waiting for). */
export function describe(s: GitStatus | null, failed?: string | null, running?: string | null): StatusView {
  if (failed) return { text: "Git: ?", title: `Ox could not ask the core about Git: ${failed}`, level: "warn" };
  if (!s) return { text: "Git: …", title: "Asking Git", level: "ok" };
  const busy = running ?? s.running;
  if (busy) return { text: `Git: ${RUNNING[busy] ?? busy}…`, title: "Git is at work; the status comes back when it is done", level: "busy" };
  const title: string[] = [];
  let level: Level = "ok";
  let text: string;
  if (s.problem) {
    const words: Record<string, [string, Level]> = {
      no_repo: ["no repository", "warn"],
      not_installed: ["not installed", "error"],
    };
    const [w, l] = words[s.problem.code] ?? ["error", "error"];
    text = w;
    level = l;
    title.push(s.problem.message);
  } else {
    const changed = s.changes?.length ?? 0;
    const conflicts = s.conflicts?.length ?? 0;
    const parts = [s.branch ?? "detached"];
    if (conflicts) parts.push(plural(conflicts, "conflict"));
    if (changed) parts.push(`${changed} changed`);
    // While a pull is stopped at conflicts, the branch is mid-way: no counts against the remote.
    const arrows = s.operation ? "" : [(s.ahead ?? 0) > 0 ? `↑${s.ahead}` : "", (s.behind ?? 0) > 0 ? `↓${s.behind}` : ""].filter(Boolean).join(" ");
    if (arrows) parts.push(arrows);
    if (!s.has_remote) parts.push("no remote");
    else if (!s.upstream && s.branch && !s.operation) parts.push("not pushed yet");
    if (s.branch && !conflicts && !changed && !arrows && s.has_remote && s.upstream) parts[0] += " ✓";
    text = parts.join(" · ");
    if (conflicts) level = "error";
    title.push(s.branch ? `Branch ${s.branch}${s.upstream ? `, following ${s.upstream}` : ""}` : "HEAD is detached: not on a branch");
    if (s.operation) title.push(`A ${s.operation === "merge" ? "merge" : "pull (rebase)"} is under way: ${plural(conflicts, "file")} in conflict. Resolve them (git:conflicts), or give up the pull (git:abort)`);
    if (changed) title.push(`${plural(changed, "file")} changed since the last commit`);
    if (s.ahead) title.push(`${plural(s.ahead, "commit")} to push`);
    if (s.behind) title.push(`${plural(s.behind, "commit")} to pull (as of the last fetch)`);
    if (s.pending_push && conflicts) title.push("The sync that stopped here pushes once the conflicts are resolved");
    if (s.prefix) title.push(`The repository is ${s.top}; ${s.folder ? "this folder" : "the vault"} is ${s.prefix.replace(/\/$/, "")} in it`);
    if (s.backend === "library") title.push("Through Ox's own Git (libgit2): HTTPS remotes, with the token in the plugin's options");
  }
  if (s.syncthing) {
    level = worse(level, "warn");
    title.push("Syncthing syncs this vault too, .git and all: the two fight over it. Add .git to Syncthing's ignore patterns (.stignore), or sync with one of them.");
  }
  if (s.last && !s.last.ok) {
    level = worse(level, "warn");
    title.push(`The last ${s.last.action} failed: ${s.last.message}`);
  } else if (s.last) {
    title.push(`Last ${s.last.action}: ${new Date(s.last.at).toLocaleTimeString()}${s.last.message ? ` (${s.last.message})` : ""}`);
  }
  return { text: `Git: ${text}`, title: title.join("\n"), level };
}

const CLICK = "Click for the Git panel";

/** The status item for every repository: one reads as before; several are summed up, the worst
 * first, each on its own line on hover. `running`: operations this window started, by folder. */
export function describeAll(o: GitOverview | null, failed?: string | null, running: Record<string, string> = {}): StatusView {
  if (failed) return describe(null, failed);
  if (!o) return describe(null);
  const repos = o.repos;
  if (!repos.length) return { text: "Git: no repositories", title: `The Git plugin syncs no repository in this vault.\n${CLICK}, to add one`, level: "ok" };
  if (repos.length === 1) {
    const v = describe(repos[0], null, running[repos[0].folder]);
    return { ...v, title: `${v.title}\n${CLICK}` };
  }
  const views = repos.map((r) => ({ r, v: describe(r, null, running[r.folder]) }));
  const level = views.reduce<Level>((l, x) => worse(l, x.v.level), "ok");
  const busy = views.find((x) => x.v.level === "busy");
  const sum = (f: (r: GitStatus) => number) => repos.reduce((n, r) => n + (r.problem ? 0 : f(r)), 0);
  const conflicts = sum((r) => r.conflicts?.length ?? 0);
  const changed = sum((r) => r.changes?.length ?? 0);
  const ahead = sum((r) => (r.operation ? 0 : (r.ahead ?? 0)));
  const behind = sum((r) => (r.operation ? 0 : (r.behind ?? 0)));
  const problems = repos.filter((r) => r.problem).length;
  let text: string;
  if (busy) text = `${busy.v.text.replace(/^Git: /, "")} (${busy.r.name})`;
  else {
    const parts = [`${repos.length} repos`];
    if (conflicts) parts.push(plural(conflicts, "conflict"));
    if (problems) parts.push(plural(problems, "problem"));
    if (changed) parts.push(`${changed} changed`);
    const arrows = [ahead ? `↑${ahead}` : "", behind ? `↓${behind}` : ""].filter(Boolean).join(" ");
    if (arrows) parts.push(arrows);
    if (parts.length === 1 && level === "ok") parts[0] += " ✓";
    text = parts.join(" · ");
  }
  const title = views.map(({ r, v }) => `${r.name}: ${v.text.replace(/^Git: /, "")}`);
  title.push(CLICK);
  return { text: `Git: ${text}`, title: title.join("\n"), level };
}

/** How long until asking again. */
export function pollDelay(o: GitOverview | null): number {
  if (!o) return 5000;
  if (o.repos.some((r) => r.running)) return 1500;
  if (!o.repos.length || o.repos.every((r) => r.problem?.code === "no_repo" || r.problem?.code === "no_folder")) return 30000;
  return 10000;
}

/** The repository a vault path is in: the one with the longest folder that holds it. */
export function repoFor<T extends { folder: string }>(path: string | null | undefined, repos: T[]): T | null {
  if (path == null) return null;
  let best: T | null = null;
  for (const r of repos) {
    const holds = r.folder === "" || path === r.folder || path.startsWith(`${r.folder}/`);
    if (holds && (!best || r.folder.length > best.folder.length)) best = r;
  }
  return best;
}

/** A change's kind as a letter, as `git status --short` shows it. */
export function changeLetter(kind: string): string {
  return ({ modified: "M", added: "A", untracked: "?", deleted: "D", renamed: "R", typechange: "T" } as Record<string, string>)[kind] ?? "M";
}

/** When something happened, from now: "just now", "5 min ago", "3 h ago", "yesterday", a date. */
export function ago(seconds: number, nowMs = Date.now()): string {
  const d = Math.max(0, nowMs / 1000 - seconds);
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  if (d < 2 * 86400) return "yesterday";
  if (d < 7 * 86400) return `${Math.floor(d / 86400)} days ago`;
  const t = new Date(seconds * 1000);
  return `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, "0")}-${String(t.getDate()).padStart(2, "0")}`;
}

/** What syncing every repository came to, in one line. */
export function syncAllSummary(results: { name: string; ok: boolean; summary: string }[]): { text: string; ok: boolean } {
  if (!results.length) return { text: "no repository to sync", ok: true };
  if (results.length === 1) return { text: results[0].summary, ok: results[0].ok };
  const quiet = (s: string) => /^(Up to date|Nothing to commit|Already up to date)$/.test(s);
  const loud = results.filter((r) => !r.ok || !quiet(r.summary));
  if (!loud.length) return { text: "Up to date", ok: true };
  return { text: loud.map((r) => `${r.name}: ${r.summary}`).join("; "), ok: results.every((r) => r.ok) };
}

/** A conflicted file's two versions: everything outside the conflict blocks, with each block's
 * first or second side (Git's base section, `|||||||`, left out). `count`: blocks found. */
export function splitConflicts(text: string): { first: string; second: string; count: number } {
  const first: string[] = [];
  const second: string[] = [];
  let state: "out" | "first" | "base" | "second" = "out";
  let count = 0;
  for (const line of text.split("\n")) {
    const l = line.replace(/\r$/, "");
    if (state === "out" && /^<{7}(?: |$)/.test(l)) {
      state = "first";
      count++;
    } else if (state === "first" && /^\|{7}(?: |$)/.test(l)) {
      state = "base";
    } else if ((state === "first" || state === "base") && /^={7}$/.test(l)) {
      state = "second";
    } else if (state === "second" && /^>{7}(?: |$)/.test(l)) {
      state = "out";
    } else if (state === "out") {
      first.push(line);
      second.push(line);
    } else if (state === "first") {
      first.push(line);
    } else if (state === "second") {
      second.push(line);
    }
  }
  if (state !== "out") return { first: text, second: text, count: 0 };
  return { first: first.join("\n"), second: second.join("\n"), count };
}

/** Which side of a conflict is yours: in a rebase (what a pull does) the first side is the
 * remote's, its commits being the base yours are replayed on; in a merge it is yours. */
export function sides(text: string, operation: string | null | undefined): { mine: string; theirs: string; count: number } {
  const { first, second, count } = splitConflicts(text);
  return operation === "merge" ? { mine: first, theirs: second, count } : { mine: second, theirs: first, count };
}

const nameOf = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");
const folderOf = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

const KIND: Record<string, string> = {
  modified: "changed",
  added: "new",
  untracked: "new",
  deleted: "deleted",
  renamed: "renamed",
  typechange: "changed type",
};

/** A changed file as a row of the list. */
export function changeRow(c: FileChange): { label: string; detail: string; hint: string } {
  return {
    label: nameOf(c.path),
    detail: [folderOf(c.path), c.from ? `was ${c.from}` : ""].filter(Boolean).join(" · "),
    hint: KIND[c.kind] ?? c.kind,
  };
}
