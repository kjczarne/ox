// The Git plugin's state and operations, shared by its commands, status item and panel. The
// core does the work (crates/ox-core/src/git/): the `git` program on a computer, with your own
// credentials; libgit2 inside Ox on Android, with a token kept on the device. Each repository is
// a folder of the vault, named to the core by its folder; every path here is a vault path.

import { createSignal } from "solid-js";
import { api, type GitResult } from "../../api";
import { notePath, openPath } from "../../actions";
import { runCommand } from "../../commands";
import { confirmModal, Picker, pickFolder, promptModal } from "../../components/modals";
import { SshSetup } from "../../components/SshSetup";
import { noteForCompare, openCompareDialog, saveCompared } from "../../components/MergeDialog";
import { flushAll } from "../../docs";
import { rank } from "../../fuzzy";
import { closeModal, notify, openModal } from "../../state";
import { changeRow, repoFor, sides, syncAllSummary, type FileChange, type GitOverview, type GitStatus } from "./model";
import { repoOptions } from "./options";

export const [overview, setOverview] = createSignal<GitOverview | null>(null);
export const [failed, setFailed] = createSignal<string | null>(null);
/** Operations this window started and is waiting for, by repository folder. */
export const [running, setRunning] = createSignal<Record<string, string>>({});
/** The repository the panel's focus is in (commands act on it while the panel has the focus). */
export const [panelRepo, setPanelRepo] = createSignal<string | null>(null);

export const message = (e: unknown) => String((e as Error)?.message ?? e);
export const nameOf = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");

export const repos = (): GitStatus[] => overview()?.repos ?? [];
export const statusOf = (folder: string) => repos().find((r) => r.folder === folder) ?? null;
/** " (Team)" in notices when there are several repositories. */
export const label = (r: { name: string }) => (repos().length > 1 ? ` (${r.name})` : "");

let refreshing: Promise<GitOverview | null> | null = null;

export function refresh(): Promise<GitOverview | null> {
  refreshing ??= (async () => {
    try {
      const o = await api.gitStatus();
      setOverview(o);
      setFailed(null);
      return o;
    } catch (e) {
      setFailed(message(e));
      return null;
    } finally {
      refreshing = null;
    }
  })();
  return refreshing;
}

/** Told when an operation has finished (the blame gutter asks again: the last commit moved). */
const doneListeners = new Set<() => void>();
export function onOperationDone(f: () => void): () => void {
  doneListeners.add(f);
  return () => doneListeners.delete(f);
}

const QUIET = /^(Up to date|Nothing to commit|Already up to date)$/;
const lastQuietError = new Map<string, string>();

/** Run an operation on a repository: unsaved notes are saved first, the status bar and the panel
 * show it, and the caller hears how it went. */
async function attempt<T extends GitResult>(r: GitStatus, name: string, f: () => Promise<T>): Promise<{ ok: boolean; summary: string; result: T | null }> {
  const busy = running()[r.folder];
  if (busy) return { ok: false, summary: `Git is busy (${busy})`, result: null };
  setRunning((m) => ({ ...m, [r.folder]: name }));
  try {
    await flushAll();
    const result = await f();
    return { ok: true, summary: result.summary, result };
  } catch (e) {
    return { ok: false, summary: message(e), result: null };
  } finally {
    setRunning((m) => {
      const n = { ...m };
      delete n[r.folder];
      return n;
    });
    void refresh();
    for (const f of doneListeners) f();
  }
}

/** An operation, told (`quiet`: only when it did something, or failed in a new way). */
export async function op<T extends GitResult>(r: GitStatus, name: string, f: () => Promise<T>, quiet = false): Promise<T | null> {
  const a = await attempt(r, name, f);
  if (a.ok) {
    if (!quiet || !QUIET.test(a.summary)) notify(`Git${label(r)}: ${a.summary}`);
    lastQuietError.delete(r.folder);
  } else {
    if (!quiet || lastQuietError.get(r.folder) !== a.summary) notify(`Git${label(r)}: ${a.summary}`, a.summary.startsWith("Git is busy") ? "warn" : "error", 10000);
    if (quiet) lastQuietError.set(r.folder, a.summary);
  }
  return a.result;
}

/** The repository a command is for: the one the panel's focus is in, else the active note's;
 * with several and neither, ask. */
export async function currentRepo(title: string, among?: GitStatus[]): Promise<GitStatus | null> {
  if (!overview()) await refresh();
  const list = among ?? repos();
  if (!list.length) {
    notify(among ? "Git: no repository needs that" : "Git: no repository to sync in this vault: add one in the Git panel (git:add-repo)", "warn");
    return null;
  }
  if (list.length === 1) return list[0];
  const inPanel = panelRepo() !== null && document.activeElement?.closest(".git-panel") ? list.find((r) => r.folder === panelRepo()) : undefined;
  const here = inPanel ?? repoFor(notePath(), list);
  if (here) return here;
  return pickRepo(title, list);
}

export function pickRepo(title: string, list: GitStatus[]): Promise<GitStatus | null> {
  return new Promise((resolve) => {
    openModal(
      () => (
        <Picker<{ r: GitStatus; idx: number[] }>
          placeholder={title}
          source={(q) => rank(list, q, (r) => `${r.name} ${r.folder}`).map((x) => ({ r: x.item, idx: [] as number[] }))}
          row={({ r }) => ({ label: r.name, detail: r.folder || "the vault's root", icon: "⎇" })}
          onPick={(item) => {
            resolve(item ? item.r : null);
            closeModal(false);
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

/** Commit, pull, push one repository; at conflicts, offer to resolve them. */
export async function sync(r: GitStatus, quiet = false) {
  const res = await op(r, "sync", () => api.gitSync(r.folder), quiet);
  if (res?.conflicts.length) offerConflicts(r, res.conflicts.length);
}

/** Every repository in turn (`quiet`: an automatic sync, which skips those that cannot sync and
 * says nothing unless something happened). One notice sums them up. */
export async function syncAll(quiet = false, only?: (r: GitStatus) => boolean) {
  if (!overview()) await refresh();
  const list = repos().filter((r) => !only || only(r));
  if (!list.length) {
    if (!quiet) notify("Git: no repository to sync in this vault: add one in the Git panel (git:add-repo)", "warn");
    return;
  }
  if (list.length === 1 && repos().length === 1) return sync(list[0], quiet);
  const results: { name: string; ok: boolean; summary: string }[] = [];
  let conflicted: { r: GitStatus; n: number } | null = null;
  for (const r of list) {
    if (quiet && !canAutoSync(r)) continue;
    if (r.problem && ["no_repo", "no_folder", "not_installed"].includes(r.problem.code)) {
      results.push({ name: r.name, ok: false, summary: r.problem.message });
      continue;
    }
    const a = await attempt(r, "sync", () => api.gitSync(r.folder));
    results.push({ name: r.name, ok: a.ok, summary: a.summary });
    if (a.result?.conflicts.length && !conflicted) conflicted = { r, n: a.result.conflicts.length };
  }
  const s = syncAllSummary(results);
  const key = "*all*";
  if (s.ok) {
    if (!quiet || s.text !== "Up to date") notify(`Git: ${s.text}`);
    lastQuietError.delete(key);
  } else if (!quiet || lastQuietError.get(key) !== s.text) {
    notify(`Git: ${s.text}`, "error", 10000);
    if (quiet) lastQuietError.set(key, s.text);
  }
  if (conflicted) offerConflicts(conflicted.r, conflicted.n);
}

const lastAuto = new Map<string, number>();

/** Whether an automatic sync may run now: not busy, nothing wrong, a remote to sync with, and
 * not one just now. */
export function canAutoSync(r: GitStatus): boolean {
  return !running()[r.folder] && !r.running && !r.problem && !r.conflicts?.length && !!r.has_remote && Date.now() - (lastAuto.get(r.folder) ?? 0) >= 30000;
}

/** An automatic sync of the repositories `which` picks. */
export async function autoSync(which: (r: GitStatus) => boolean) {
  const list = repos().filter((r) => which(r) && canAutoSync(r));
  if (!list.length) return;
  for (const r of list) lastAuto.set(r.folder, Date.now());
  if (list.length === 1) return sync(list[0], true);
  await syncAll(true, (r) => list.includes(r));
}

function offerConflicts(r: GitStatus, n: number) {
  notify(`Git${label(r)}: ${n} file${n === 1 ? "" : "s"} changed here and on the remote. Resolve them to finish the sync.`, "warn", 0, {
    label: "Resolve",
    run: () => void showConflicts(r),
  });
}

/** Commit every change in a repository, asking for the message (the template's to start with). */
export async function commit(r: GitStatus) {
  let suggested = "";
  try {
    suggested = (await api.gitMessage(r.folder)).message;
  } catch {}
  const msg = await promptModal({ title: `Commit every change${label(r)}, with the message`, value: suggested });
  if (msg === null) return;
  await op(r, "commit", () => api.gitCommit(msg, r.folder));
}

/** Commit with this message (empty: the template's). */
export function commitWith(r: GitStatus, msg: string) {
  return op(r, "commit", () => api.gitCommit(msg.trim() || undefined, r.folder));
}

export async function pull(r: GitStatus) {
  const res = await op(r, "pull", () => api.gitPull(r.folder));
  if (res?.conflicts.length) offerConflicts(r, res.conflicts.length);
}

export const push = (r: GitStatus) => op(r, "push", () => api.gitPush(r.folder));

/** A changed file: compared with the last commit, opened (new), or restored (deleted). */
export async function openChange(c: FileChange) {
  if (c.kind === "untracked" || c.kind === "added") return void openPath(c.path);
  const head = await api.gitShow(c.kind === "renamed" && c.from ? c.from : c.path).catch((e) => {
    notify(`Git: ${message(e)}`, "error");
    return null;
  });
  if (!head) return;
  if (c.kind === "deleted") {
    if (head.text === null) return notify(`${c.path} was deleted; it is not text, so restore it outside Ox`, "warn");
    if (await confirmModal(`${c.path} was deleted since the last commit. Restore it as committed?`, "Restore")) {
      await api.create(c.path, head.text);
      notify(`${c.path}: restored`);
      void refresh();
    }
    return;
  }
  if (head.text === null) return void openPath(c.path);
  const committed = head.text;
  const { text, base } = await noteForCompare(c.path);
  openCompareDialog({
    path: c.path,
    title: `${nameOf(c.path)}: changed since the last commit`,
    sub: "Left: the note now, which you can edit; the arrows take back a part of the committed version. Right: the version last committed.",
    left: { label: "Now", short: "the change", text },
    right: { label: "Last commit", short: "the committed", text: committed },
    keep: { label: "Keep the left side", run: (t) => saveCompared(c.path, t, base).catch((e) => notify(message(e), "error")) },
    take: {
      label: "Use the committed version",
      run: () => saveCompared(c.path, committed, base, true).then(() => notify(`${c.path}: back to the last commit`), (e) => notify(message(e), "error")),
    },
    later: "Close",
  });
}

/** A changed file back as its last commit has it, after asking. */
export async function revertChange(c: FileChange) {
  if (c.kind === "untracked" || c.kind === "added") return notify(`${c.path} is new: there is no committed version to go back to`, "warn");
  if (c.kind === "deleted") return openChange(c);
  const head = await api.gitShow(c.kind === "renamed" && c.from ? c.from : c.path).catch(() => null);
  if (!head || head.text === null) return notify(`${c.path}: no committed text to go back to`, "warn");
  if (!(await confirmModal(`Throw away the changes to ${c.path} since the last commit?`, "Go back"))) return;
  try {
    const { base } = await noteForCompare(c.path);
    await saveCompared(c.path, head.text, base, true);
    notify(`${c.path}: back to the last commit`);
  } catch (e) {
    notify(message(e), "error");
  }
  void refresh();
}

export async function showChanges(r: GitStatus) {
  await refresh();
  const s = statusOf(r.folder) ?? r;
  if (s.problem) return notify(`Git${label(s)}: ${s.problem.message}`, "warn", 8000);
  const list = s.changes ?? [];
  if (!list.length) return notify(`Git${label(s)}: nothing changed since the last commit`);
  openModal(() => (
    <Picker<{ c: FileChange; idx: number[] }>
      placeholder={`${list.length} changed since the last commit${label(s)}: pick one to compare with it`}
      source={(q) => rank(list, q, (c) => c.path).map((x) => ({ c: x.item, idx: [] as number[] }))}
      row={({ c }) => ({ ...changeRow(c), icon: "±" })}
      onPick={(item) => {
        closeModal(false);
        if (item) void openChange(item.c);
      }}
    />
  ));
}

const crlfOf = (text: string) => /\r\n/.test(text) && !/(^|[^\r])\n/.test(text);

/** Settle one conflicted file; the next one opens, and the sync finishes after the last. */
async function settle(r: GitStatus, path: string, content: string | null) {
  const res = await op(r, "resolve", () => api.gitResolve(path, content));
  if (res?.remaining.length) void showConflicts(r);
}

export async function resolveOne(r: GitStatus, path: string) {
  const file = await api.gitConflict(path).catch((e) => {
    notify(`Git: ${message(e)}`, "error");
    return null;
  });
  if (!file) return;
  if (file.binary) return notify(`${path} is not text: resolve it outside Ox (git checkout --theirs or --ours)`, "warn", 10000);
  const content = file.text;
  if (content === null) {
    if (await confirmModal(`${path} was deleted on one side and changed on the other, and is deleted here. Keep it deleted?`, "Keep it deleted")) await settle(r, path, null);
    return;
  }
  const s = statusOf(r.folder) ?? r;
  const sd = sides(content, s.operation);
  if (!sd.count) {
    if (await confirmModal(`${path} was deleted on one side and changed on the other. Keep the file as it is?`, "Keep it")) await settle(r, path, content);
    else if (await confirmModal(`Delete ${path}, then?`, "Delete it")) await settle(r, path, null);
    return;
  }
  const eol = (t: string) => (crlfOf(content) ? t.replace(/\r?\n/g, "\r\n") : t);
  openCompareDialog({
    path,
    title: `${nameOf(path)}: changed here and on the remote`,
    sub: "Left: your version, which you can edit; the arrows take a change from the remote's into it. Right: the remote's. What did not clash is in both already.",
    left: { label: "Yours", short: "yours", text: sd.mine },
    right: { label: "The remote's", short: "the remote's", text: sd.theirs },
    keep: { label: "Keep the left side", run: (t) => settle(r, path, eol(t)) },
    take: { label: "Use the remote's", run: () => settle(r, path, sd.theirs) },
  });
}

export async function showConflicts(r: GitStatus) {
  await refresh();
  const s = statusOf(r.folder) ?? r;
  const list = s.conflicts ?? [];
  if (!list.length) return notify(`Git${label(s)}: nothing in conflict`);
  if (list.length === 1) return resolveOne(s, list[0]);
  openModal(() => (
    <Picker<{ p: string; idx: number[] }>
      placeholder={`${list.length} files changed here and on the remote: pick one to resolve`}
      source={(q) => rank(list, q, (p) => p).map((x) => ({ p: x.item, idx: x.indices }))}
      row={({ p }) => ({ label: nameOf(p), detail: p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "", icon: "⇄" })}
      onPick={(item) => {
        closeModal(false);
        if (item) void resolveOne(s, item.p);
      }}
    />
  ));
}

export async function abort(r: GitStatus) {
  await refresh();
  const s = statusOf(r.folder) ?? r;
  if (!s.operation) return notify(`Git${label(s)}: no pull is under way`);
  if (await confirmModal("Give up the pull? Your commits stay as they were before it; the remote's are not taken in.", "Give it up")) await op(s, "abort", () => api.gitAbort(s.folder));
}

/** Add a folder to the list: folders with a `.git` first, then any folder of the vault. */
export async function addRepo() {
  let list;
  try {
    list = await api.gitRepos();
  } catch (e) {
    return notify(`Git: ${message(e)}`, "error");
  }
  const listed = new Set(list.repos.filter((r) => r.listed).map((r) => r.folder));
  let folder: string | null;
  if (list.candidates.length) {
    const other = "Another folder…";
    const shown = list.candidates.map((c) => c || "/ (the vault's root)");
    const pick = await pickFromWith("Add a repository: a folder with a .git, or another folder in one", [...shown, other]);
    if (pick === null) return;
    folder = pick === other ? await pickFolder("Add a repository: the folder to sync") : list.candidates[shown.indexOf(pick)];
  } else folder = await pickFolder("Add a repository: the folder to sync (it, or a folder above it, must be in a Git repository)");
  if (folder === null) return;
  if (listed.has(folder)) return notify(`Git: ${folder || "the vault's root"} is on the list already`);
  try {
    const after = await api.gitReposSet(folder, {});
    const keptRoot = !list.has_list && folder !== "" && after.repos.some((r) => r.folder === "");
    notify(`Git: syncing ${folder || "the vault's root"} too${keptRoot ? " (and the vault's root, as before)" : ""}`);
  } catch (e) {
    notify(`Git: ${message(e)}`, "error");
  }
  await refresh();
}

function pickFromWith(title: string, items: string[]): Promise<string | null> {
  return new Promise((resolve) => {
    openModal(
      () => (
        <Picker<{ x: string; idx: number[] }>
          placeholder={title}
          source={(q) => rank(items, q, (x) => x).map((r) => ({ x: r.item, idx: r.indices }))}
          row={({ x, idx }) => ({ label: x, labelIdx: idx, icon: x.endsWith("…") ? "…" : "⎇" })}
          onPick={(item) => {
            resolve(item ? item.x : null);
            closeModal(false);
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

/** Take a repository off the list (its folder and repository stay as they are). */
export async function removeRepo(r?: GitStatus) {
  const target = r ?? (await currentRepo("Stop syncing which repository?"));
  if (!target) return;
  if (!target.listed) return notify("Git: with no list, the vault's root is the one repository; add a folder first, then take the root off", "warn", 8000);
  if (!(await confirmModal(`Stop syncing ${target.name} (${target.folder || "the vault's root"})? Its folder and repository stay as they are.`, "Stop syncing"))) return;
  try {
    await api.gitReposSet(target.folder, { remove: true });
    notify(`Git: no longer syncing ${target.name}`);
  } catch (e) {
    notify(`Git: ${message(e)}`, "error");
  }
  await refresh();
}

/** A repository's own options; with no list, the plugin's. */
export async function options(r?: GitStatus) {
  const target = r ?? (await currentRepo("Options of which repository?"));
  if (!target) return;
  if (!target.listed) return void runCommand("settings:open", "plugin:git");
  await repoOptions(target.folder);
  await refresh();
}

/** This device's SSH key, and the server of the repository's remote, for Ox's own Git. */
export async function showSsh(r?: GitStatus) {
  if (!r) await refresh();
  const all = r ? [r] : repos();
  if (all.length && all.every((x) => x.backend === "git")) return notify("The git program reaches your repositories here, with your own SSH keys (~/.ssh)");
  const url = all.find((x) => x.ssh)?.ssh ?? null;
  let first!: HTMLButtonElement;
  openModal(() => {
    queueMicrotask(() => first?.focus());
    return (
      <div
        class="prompt setup-dialog"
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") {
            e.preventDefault();
            closeModal();
          }
        }}
      >
        <h2>Git over SSH</h2>
        <SshSetup url={url} />
        <div class="dialog-buttons">
          <button ref={first} type="button" class="btn" onClick={() => closeModal()}>
            Close
          </button>
        </div>
      </div>
    );
  });
}
