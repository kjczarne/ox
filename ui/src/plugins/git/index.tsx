// The Git plugin: the repositories in the vault from the Ox window, as Obsidian Git does in
// Obsidian. Each is a folder of the vault (its root, a folder at the top of its own repository,
// or a folder inside a bigger one), listed in the vault's `.ox/config.toml`. Sync commits every
// change, pulls (rebasing yours on the remote's) and pushes; conflicts from the pull open in the
// compare view, one file at a time, and the sync finishes when they are resolved. The Git panel
// shows every repository; the operations are in ops.tsx, the panel in panel.tsx.

import { definePlugin } from "../../plugins";
import manifest from "./plugin.json";
import { onIndexChange } from "../../bus";
import { showPanel } from "../../sidebars";
import { describeAll, pollDelay, type GitStatus } from "./model";
import {
  abort,
  addRepo,
  autoSync,
  commit,
  currentRepo,
  failed,
  options,
  overview,
  pull,
  push,
  refresh,
  removeRepo,
  repos,
  running,
  setFailed,
  onOperationDone,
  setOverview,
  showChanges,
  showConflicts,
  sync,
  syncAll,
  showSsh,
} from "./ops";
import { focusGitPanel, GitPanel } from "./panel";
import { blameExtension, clearBlame, lineHistory, refreshBlame, toggleBlame } from "./gutter";
import { showHistory } from "./history";
import { notePath } from "../../actions";
import { notify } from "../../state";

// Syncing when Ox starts happens once per page load, not each time the plugin is switched on.
let startedOnce = false;

/** For the commands that act on one repository. */
const on = (title: string, f: (r: GitStatus) => unknown, among?: () => GitStatus[]) => async () => {
  const r = await currentRepo(title, among?.());
  if (r) await f(r);
};

export const gitPlugin = definePlugin(manifest, {
  activate(ctx) {
    let timer: number | undefined;
    let gen = 0;
    let stopped = false;
    // Automatic sync: a timer for each repository that has one, set again when that changes.
    const timers = new Map<string, number>();
    let armedFor = "";
    const arm = () => {
      const key = repos()
        .map((r) => `${r.folder}:${r.auto.every}`)
        .join("|");
      if (key === armedFor) return;
      armedFor = key;
      for (const t of timers.values()) clearInterval(t);
      timers.clear();
      for (const r of repos()) {
        if (r.auto.every > 0) {
          const folder = r.folder;
          timers.set(folder, window.setInterval(() => void autoSync((x) => x.folder === folder), r.auto.every * 60000));
        }
      }
    };
    const tick = async () => {
      const my = ++gen;
      clearTimeout(timer);
      await refresh();
      if (stopped) return;
      arm();
      if (my !== gen || document.hidden) return;
      timer = window.setTimeout(() => void tick(), pollDelay(overview()));
    };
    // Notes saved or changed on disk: the changes count follows soon after.
    let soon: number | undefined;
    const offIndex = onIndexChange(() => {
      clearTimeout(soon);
      soon = window.setTimeout(() => void tick(), 1000);
    });
    const onVisibility = () => {
      if (!document.hidden) return void tick();
      void autoSync((r) => r.auto.when_hidden);
    };
    const onPageHide = () => void autoSync((r) => r.auto.when_hidden);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pagehide", onPageHide);
    // The plugin's settings are every repository's defaults: ask the core again.
    ctx.onSettingsChange(() => void tick());
    void tick().then(() => {
      if (!startedOnce) {
        startedOnce = true;
        void autoSync((r) => r.auto.on_start);
      }
    });
    // Who wrote each line: the gutter, empty until switched on in a tab; after a commit, a
    // pull or a sync, it asks again.
    ctx.registerEditorExtension(({ tabId, path }) => (tabId ? blameExtension(tabId, path) : []));
    const offDone = onOperationDone(refreshBlame);
    ctx.onDisable(() => {
      stopped = true;
      offDone();
      clearBlame();
      clearTimeout(timer);
      clearTimeout(soon);
      for (const t of timers.values()) clearInterval(t);
      offIndex();
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pagehide", onPageHide);
      setOverview(null);
      setFailed(null);
    });
    const withConflicts = () => {
      const c = repos().filter((r) => r.conflicts?.length);
      return c.length ? c : repos();
    };
    const pulling = () => {
      const c = repos().filter((r) => r.operation);
      return c.length ? c : repos();
    };
    ctx.registerCommand(
      { id: "git:sync", title: "Git: sync every repository (commit, pull and push)", run: () => syncAll() },
      { id: "git:sync-repo", title: "Git: sync this repository", run: on("Sync which repository?", (r) => sync(r)) },
      { id: "git:commit", title: "Git: commit every change…", run: on("Commit in which repository?", (r) => commit(r)) },
      { id: "git:pull", title: "Git: pull", run: on("Pull which repository?", (r) => pull(r)) },
      { id: "git:push", title: "Git: push", run: on("Push which repository?", (r) => push(r)) },
      { id: "git:changes", title: "Git: changed files", run: on("Changed files in which repository?", (r) => showChanges(r)) },
      { id: "git:conflicts", title: "Git: resolve conflicts", run: on("Resolve conflicts in which repository?", (r) => showConflicts(r), withConflicts) },
      { id: "git:abort", title: "Git: give up the pull", run: on("Give up the pull in which repository?", (r) => abort(r), pulling) },
      {
        id: "git:panel",
        title: "Git: show the Git panel",
        run: () => {
          showPanel("git");
          focusGitPanel();
        },
      },
      {
        id: "git:history",
        title: "Git: the note's history",
        run: () => {
          const p = notePath();
          if (!p) return notify("Open a note first", "warn");
          return showHistory(p);
        },
      },
      { id: "git:blame", title: "Git: who wrote each line (on or off)", run: () => toggleBlame() },
      { id: "git:line-history", title: "Git: what last changed this line", run: () => lineHistory() },
      { id: "git:add-repo", title: "Git: add a repository (a folder of the vault)…", run: () => addRepo() },
      { id: "git:remove-repo", title: "Git: stop syncing a repository…", run: () => removeRepo() },
      { id: "git:repo-options", title: "Git: a repository's options…", run: () => options() },
      { id: "git:ssh", title: "Git: this device's SSH key and the server…", run: () => showSsh() },
    );
    ctx.registerPanel({ id: "git", title: "Git", render: () => <GitPanel />, home: { side: "right", section: "top" } });
    ctx.registerStatusItem({
      id: "git",
      render() {
        const v = describeAll(overview(), failed(), running());
        return { text: v.text, title: v.title, level: v.level };
      },
      onClick() {
        showPanel("git");
        focusGitPanel();
      },
    });
  },
});
