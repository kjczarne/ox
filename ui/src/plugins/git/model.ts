// The Git plugin's model: what the core says about the vault's repository
// (crates/ox-core/src/git/), put as the status bar shows it, and conflicted files split into the
// two sides of their conflict markers. No DOM, so it is tested in node (test/unit/git.test.ts).

export interface FileChange {
  path: string;
  /** modified, added, deleted, renamed, untracked or typechange. */
  kind: string;
  from?: string;
}

/** `git.status`. Problems reaching the repository are in `problem`, not errors. */
export interface GitStatus {
  enabled: boolean;
  /** The operation running now (sync, commit, pull, push, resolve, abort). */
  running: string | null;
  last: { at: number; action: string; ok: boolean; message: string } | null;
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
    if (s.prefix) title.push(`The repository is ${s.top}; the vault is ${s.prefix.replace(/\/$/, "")} in it`);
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
  title.push(s.conflicts?.length ? "Click to resolve the conflicts" : s.problem ? "Click for the plugin's options" : "Click for the changed files");
  return { text: `Git: ${text}`, title: title.join("\n"), level };
}

/** How long until asking again. */
export function pollDelay(s: GitStatus | null): number {
  if (!s) return 5000;
  if (s.running) return 1500;
  if (s.problem?.code === "no_repo") return 30000;
  return 10000;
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
