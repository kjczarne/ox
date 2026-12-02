// The Git plugin: the vault's repository from the Ox window, as Obsidian Git does in Obsidian.
// Sync commits every change, pulls (rebasing yours on the remote's) and pushes; conflicts from
// the pull open in the compare view, one file at a time, and the sync finishes when they are
// resolved. The core does the work (crates/ox-core/src/git/): the `git` program on a computer,
// with your own credentials; libgit2 inside Ox on Android, with a token kept on the device.

import { createSignal } from "solid-js";
import { api, type GitResult } from "../../api";
import { openPath } from "../../actions";
import { onIndexChange } from "../../bus";
import { runCommand } from "../../commands";
import { confirmModal, Picker, promptModal } from "../../components/modals";
import { noteForCompare, openCompareDialog, saveCompared } from "../../components/MergeDialog";
import { flushAll } from "../../docs";
import { rank } from "../../fuzzy";
import type { PluginSpec } from "../../plugins";
import { closeModal, notify, openModal } from "../../state";
import { changeRow, describe, pollDelay, sides, type FileChange, type GitStatus } from "./model";

const [status, setStatus] = createSignal<GitStatus | null>(null);
const [failed, setFailed] = createSignal<string | null>(null);
const [running, setRunning] = createSignal<string | null>(null);

const message = (e: unknown) => String((e as Error)?.message ?? e);
const nameOf = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");

async function refresh(): Promise<GitStatus | null> {
  try {
    const s = await api.gitStatus();
    setStatus(s);
    setFailed(null);
    return s;
  } catch (e) {
    setFailed(message(e));
    return null;
  }
}

let lastQuietError = "";

/** Run an operation: unsaved notes are saved first, the status bar shows it, and the result is
 * told (`quiet`: only when it did something, or failed in a new way). */
async function op<T extends GitResult>(name: string, f: () => Promise<T>, quiet = false): Promise<T | null> {
  if (running()) {
    if (!quiet) notify(`Git is busy (${running()})`, "warn");
    return null;
  }
  setRunning(name);
  try {
    await flushAll();
    const r = await f();
    if (!quiet || !/^(Up to date|Nothing to commit|Already up to date)$/.test(r.summary)) notify(`Git: ${r.summary}`);
    lastQuietError = "";
    return r;
  } catch (e) {
    const m = message(e);
    if (!quiet || m !== lastQuietError) notify(`Git: ${m}`, "error", 10000);
    if (quiet) lastQuietError = m;
    return null;
  } finally {
    setRunning(null);
    void refresh();
  }
}

/** Commit, pull, push; at conflicts, offer to resolve them. */
async function sync(quiet = false) {
  const r = await op("sync", api.gitSync, quiet);
  if (r?.conflicts.length) offerConflicts(r.conflicts.length);
}

function offerConflicts(n: number) {
  notify(`Git: ${n} file${n === 1 ? "" : "s"} changed here and on the remote. Resolve them to finish the sync.`, "warn", 0, {
    label: "Resolve",
    run: () => void showConflicts(),
  });
}

async function commit() {
  let suggested = "";
  try {
    suggested = (await api.gitMessage()).message;
  } catch {}
  const msg = await promptModal({ title: "Commit every change, with the message", value: suggested });
  if (msg === null) return;
  await op("commit", () => api.gitCommit(msg));
}

async function pull() {
  const r = await op("pull", api.gitPull);
  if (r?.conflicts.length) offerConflicts(r.conflicts.length);
}

/** A changed file: compared with the last commit, opened (new), or restored (deleted). */
async function openChange(c: FileChange) {
  if (c.kind === "untracked" || c.kind === "added") return void openPath(c.path);
  const head = await api.gitShow(c.kind === "renamed" && c.from ? c.from : c.path);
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

async function showChanges() {
  const s = await refresh();
  if (!s) return;
  if (s.problem) return notify(`Git: ${s.problem.message}`, "warn", 8000);
  const list = s.changes ?? [];
  if (!list.length) return notify("Git: nothing changed since the last commit");
  openModal(() => (
    <Picker<{ c: FileChange; idx: number[] }>
      placeholder={`${list.length} changed since the last commit: pick one to compare with it`}
      source={(q) => rank(list, q, (c) => c.path).map((r) => ({ c: r.item, idx: [] as number[] }))}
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
async function settle(path: string, content: string | null) {
  const r = await op("resolve", () => api.gitResolve(path, content));
  if (r?.remaining.length) void showConflicts();
}

async function resolveOne(path: string, s: GitStatus) {
  const file = await api.gitConflict(path).catch((e) => {
    notify(`Git: ${message(e)}`, "error");
    return null;
  });
  if (!file) return;
  if (file.binary) return notify(`${path} is not text: resolve it outside Ox (git checkout --theirs or --ours)`, "warn", 10000);
  const content = file.text;
  if (content === null) {
    if (await confirmModal(`${path} was deleted on one side and changed on the other, and is deleted here. Keep it deleted?`, "Keep it deleted")) await settle(path, null);
    return;
  }
  const sd = sides(content, s.operation);
  if (!sd.count) {
    if (await confirmModal(`${path} was deleted on one side and changed on the other. Keep the file as it is?`, "Keep it")) await settle(path, content);
    else if (await confirmModal(`Delete ${path}, then?`, "Delete it")) await settle(path, null);
    return;
  }
  const eol = (t: string) => (crlfOf(content!) ? t.replace(/\r?\n/g, "\r\n") : t);
  openCompareDialog({
    path,
    title: `${nameOf(path)}: changed here and on the remote`,
    sub: "Left: your version, which you can edit; the arrows take a change from the remote's into it. Right: the remote's. What did not clash is in both already.",
    left: { label: "Yours", short: "yours", text: sd.mine },
    right: { label: "The remote's", short: "the remote's", text: sd.theirs },
    keep: { label: "Keep the left side", run: (t) => settle(path, eol(t)) },
    take: { label: "Use the remote's", run: () => settle(path, sd.theirs) },
  });
}

async function showConflicts() {
  const s = await refresh();
  if (!s) return;
  const list = s.conflicts ?? [];
  if (!list.length) return notify("Git: nothing in conflict");
  if (list.length === 1) return resolveOne(list[0], s);
  openModal(() => (
    <Picker<{ p: string; idx: number[] }>
      placeholder={`${list.length} files changed here and on the remote: pick one to resolve`}
      source={(q) => rank(list, q, (p) => p).map((r) => ({ p: r.item, idx: r.indices }))}
      row={({ p }) => ({ label: nameOf(p), detail: p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "", icon: "⇄" })}
      onPick={(item) => {
        closeModal(false);
        if (item) void resolveOne(item.p, s);
      }}
    />
  ));
}

async function abort() {
  const s = await refresh();
  if (!s?.operation) return notify("Git: no pull is under way");
  if (await confirmModal("Give up the pull? Your commits stay as they were before it; the remote's are not taken in.", "Give it up")) await op("abort", api.gitAbort);
}

// Syncing when Ox starts happens once per page load, not each time the plugin is switched on.
let startedOnce = false;

export const gitPlugin: PluginSpec = {
  id: "git",
  name: "Git",
  description:
    "Commit, pull and push the vault's Git repository from Ox: a status in the status bar, sync in one command (or on a timer), changed files and conflicts in the compare view. The repository and its remote are set up outside Ox.",
  defaultEnabled: false,
  settings: [
    {
      key: "commit_message",
      name: "Commit message",
      desc: "For sync and the suggested one: {{date}}, {{time}}, {{hostname}} and {{numFiles}} are filled in.",
      type: "text",
      default: "vault backup: {{date}} {{time}}",
    },
    { key: "auto_sync", name: "Sync every", desc: "Commit, pull and push on a timer while Ox is open; 0: never.", type: "number", default: 0, min: 0, max: 1440, unit: "minutes" },
    { key: "sync_on_start", name: "Sync when Ox opens", type: "toggle", default: false },
    { key: "sync_when_hidden", name: "Sync when Ox goes to the background", desc: "When its window is hidden or closed, or the app leaves the screen on a phone.", type: "toggle", default: false },
    {
      key: "backend",
      name: "Git to use",
      desc: "The git program uses your own settings and credentials; Ox's own Git (libgit2) reaches remotes over HTTPS with the token below. Automatic: the program where there is one.",
      type: "select",
      default: "auto",
      options: [
        { value: "auto", label: "Automatic" },
        { value: "git", label: "The git program" },
        { value: "library", label: "Ox's own Git" },
      ],
    },
    { key: "username", name: "HTTPS user name", desc: "For Ox's own Git (on Android): your user name at the Git host.", type: "text", default: "", device: true },
    { key: "token", name: "Access token", desc: "For Ox's own Git: a personal access token that may read and write the repository.", type: "text", default: "", secret: true, device: true },
    { key: "author_name", name: "Author name", desc: "For commits, where the repository's settings name none.", type: "text", default: "", device: true },
    { key: "author_email", name: "Author email", type: "text", default: "", device: true },
  ],
  activate(ctx) {
    let timer: number | undefined;
    let gen = 0;
    let stopped = false;
    const tick = async () => {
      const my = ++gen;
      clearTimeout(timer);
      await refresh();
      if (my !== gen || stopped || document.hidden) return;
      timer = window.setTimeout(() => void tick(), pollDelay(status()));
    };
    // Notes saved or changed on disk: the changes count follows soon after.
    let soon: number | undefined;
    const offIndex = onIndexChange(() => {
      clearTimeout(soon);
      soon = window.setTimeout(() => void tick(), 1000);
    });
    let lastAuto = 0;
    const auto = async () => {
      const s = status();
      if (running() || !s || s.problem || s.conflicts?.length || !s.has_remote || Date.now() - lastAuto < 30000) return;
      lastAuto = Date.now();
      await sync(true);
    };
    let every: number | undefined;
    const arm = () => {
      clearInterval(every);
      const m = Number(ctx.settings().auto_sync) || 0;
      if (m > 0) every = window.setInterval(() => void auto(), m * 60000);
    };
    const onVisibility = () => {
      if (!document.hidden) return void tick();
      if (ctx.settings().sync_when_hidden) void auto();
    };
    const onPageHide = () => {
      if (ctx.settings().sync_when_hidden) void auto();
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pagehide", onPageHide);
    ctx.onSettingsChange(() => {
      arm();
      void tick();
    });
    arm();
    void tick().then(() => {
      if (ctx.settings().sync_on_start && !startedOnce) {
        startedOnce = true;
        void auto();
      }
    });
    ctx.onDisable(() => {
      stopped = true;
      clearTimeout(timer);
      clearTimeout(soon);
      clearInterval(every);
      offIndex();
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pagehide", onPageHide);
      setStatus(null);
      setFailed(null);
    });
    ctx.registerCommand(
      { id: "git:sync", title: "Git: sync (commit, pull and push)", run: () => sync() },
      { id: "git:commit", title: "Git: commit every change…", run: () => commit() },
      { id: "git:pull", title: "Git: pull", run: () => pull() },
      { id: "git:push", title: "Git: push", run: () => op("push", api.gitPush) },
      { id: "git:changes", title: "Git: changed files", run: () => showChanges() },
      { id: "git:conflicts", title: "Git: resolve conflicts", run: () => showConflicts() },
      { id: "git:abort", title: "Git: give up the pull", run: () => abort() },
    );
    ctx.registerStatusItem({
      id: "git",
      render() {
        const v = describe(status(), failed(), running());
        return { text: v.text, title: v.title, level: v.level };
      },
      onClick() {
        const s = status();
        if (s?.conflicts?.length) void showConflicts();
        else if (s?.problem || failed()) void runCommand("settings:open", "plugin:git");
        else void showChanges();
      },
    });
  },
};
