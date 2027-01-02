// The Git panel: every repository the plugin syncs, each with its branch, buttons to sync, pull
// and push, a box for the commit message, what the Logbook's gate refused, its conflicts and
// changed files, and its last commits.
// Keys: j/k (or the arrows) move through the rows, Enter opens, Ctrl+Enter opens in a new tab,
// h/l fold and unfold a repository; in the message box, Ctrl+Enter commits.

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show } from "solid-js";
import { api } from "../../api";
import { openPath } from "../../actions";
import { popupMenu } from "../../render/menu";
import { colorOf, nameOnly } from "../../people";
import { config } from "../../state";
import { showHistory } from "./history";
import { ago, changeLetter, describe, gateRows, type Commit, type FileChange, type GateRow, type GitStatus } from "./model";
import {
  abort,
  addRepo,
  commitWith,
  failed,
  openChange,
  options,
  overview,
  pull,
  push,
  refresh,
  removeRepo,
  repos,
  resolveOne,
  revertChange,
  running,
  setPanelRepo,
  statusOf,
  sync,
  syncAll,
  showSsh,
} from "./ops";

const nameOf = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");
const folderOf = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

const [folded, setFolded] = createSignal<Set<string>>(new Set());
const toggleFold = (folder: string, open?: boolean) =>
  setFolded((s) => {
    const n = new Set(s);
    const isOpen = !n.has(folder);
    if (open ?? !isOpen) n.delete(folder);
    else n.add(folder);
    return n;
  });

/** Open a file in a new tab: middle-click, Ctrl+click or Ctrl+Enter. */
const inNewTab = (e: MouseEvent | KeyboardEvent) => ("button" in e && e.button === 1) || e.ctrlKey || e.metaKey;

export function GitPanel() {
  let el!: HTMLDivElement;
  // By folder, so a section (and what is typed in its box) stays while the status is read again.
  const folders = createMemo(() => repos().map((r) => r.folder), undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });

  const rows = () => Array.from(el.querySelectorAll<HTMLElement>(".git-row"));
  const onKey = (e: KeyboardEvent) => {
    const t = e.target as HTMLElement;
    if (t.matches("textarea, input, select")) return;
    const list = rows();
    const i = list.indexOf(t);
    const go = (n: number) => list[Math.max(0, Math.min(list.length - 1, n))]?.focus();
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    const head = t.closest(".git-repo")?.getAttribute("data-folder");
    switch (e.key) {
      case "j":
      case "ArrowDown":
        handled();
        go(i < 0 ? 0 : i + 1);
        break;
      case "k":
      case "ArrowUp":
        handled();
        go(i < 0 ? 0 : i - 1);
        break;
      case "g":
        handled();
        go(0);
        break;
      case "G":
        handled();
        go(list.length - 1);
        break;
      case "h":
      case "ArrowLeft":
        if (head != null && t.classList.contains("git-head")) {
          handled();
          toggleFold(head, false);
        }
        break;
      case "l":
      case "ArrowRight":
        if (head != null && t.classList.contains("git-head")) {
          handled();
          toggleFold(head, true);
        }
        break;
      case "Enter":
        if (i >= 0) {
          handled();
          t.dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: e.ctrlKey, metaKey: e.metaKey }));
        }
        break;
    }
  };
  const onFocusIn = (e: FocusEvent) => {
    const f = (e.target as HTMLElement).closest(".git-repo")?.getAttribute("data-folder");
    if (f != null) setPanelRepo(f);
  };

  return (
    <div class="git-panel" tabindex="0" ref={el} onKeyDown={onKey} onFocusIn={onFocusIn}>
      <div class="git-top">
        <button type="button" class="btn small" disabled={!repos().length} title="Commit, pull and push every repository (git:sync)" onClick={() => void syncAll()}>
          Sync all
        </button>
        <button type="button" class="btn small" title="Sync another folder of the vault (git:add-repo)" onClick={() => void addRepo()}>
          Add repository…
        </button>
        <button type="button" class="btn small git-refresh" title="Ask Git again" aria-label="Refresh" onClick={() => void refresh()}>
          ↻
        </button>
      </div>
      <Show when={failed()}>
        <div class="git-problem">Ox could not ask the core about Git: {failed()}</div>
      </Show>
      <Show when={overview() && !repos().length}>
        <div class="git-empty">No repository is synced in this vault. Add a folder that is in a Git repository: the vault's root, or any folder in it.</div>
      </Show>
      <For each={folders()}>{(folder) => <RepoSection folder={folder} single={folders().length === 1} />}</For>
    </div>
  );
}

function RepoSection(props: { folder: string; single: boolean }) {
  const r = () => statusOf(props.folder);
  const open = () => props.single || !folded().has(props.folder);
  const busy = () => running()[props.folder] ?? r()?.running ?? null;
  const view = createMemo(() => describe(r(), null, busy()));
  const [msg, setMsg] = createSignal("");
  const [placeholder, setPlaceholder] = createSignal("Message (Ctrl+Enter commits)");
  const [commits, setCommits] = createSignal<Commit[] | null>(null);

  // The last commits, read again when the repository moves on.
  const headKey = () => {
    const s = r();
    if (!s || !open() || s.problem) return null;
    return `${s.last?.at ?? 0}|${s.branch}|${s.ahead}|${s.behind}|${s.operation}`;
  };
  let seq = 0;
  createEffect(
    on(headKey, (k) => {
      if (k === null) return setCommits(null);
      const my = ++seq;
      api
        .gitLog({ repo: props.folder, limit: 10 })
        .then((l) => my === seq && setCommits(l.commits))
        .catch(() => my === seq && setCommits([]));
    }),
  );
  // "3 min ago" stays right while the panel is open.
  const [now, setNow] = createSignal(Date.now());
  const tick = window.setInterval(() => setNow(Date.now()), 60_000);
  onCleanup(() => clearInterval(tick));

  const loadPlaceholder = () => {
    api
      .gitMessage(props.folder)
      .then((m) => setPlaceholder(`${m.message} (Ctrl+Enter commits)`))
      .catch(() => {});
  };
  const doCommit = async () => {
    const s = r();
    if (!s) return;
    const res = await commitWith(s, msg());
    if (res && res.committed > 0) setMsg("");
  };
  const branchText = () => {
    const s = r();
    if (!s) return "";
    if (s.problem) return view().text.replace(/^Git: /, "");
    const parts = [s.branch ?? "detached"];
    if (!s.operation) {
      if (s.ahead) parts.push(`↑${s.ahead}`);
      if (s.behind) parts.push(`↓${s.behind}`);
    }
    if (!s.has_remote) parts.push("no remote");
    return parts.join(" ");
  };
  const menu = (e: MouseEvent) => {
    const s = r();
    if (!s) return;
    const b = (e.currentTarget as HTMLElement).getBoundingClientRect();
    popupMenu(
      [
        { label: "Give up the pull", run: () => void abort(s), disabled: !s.operation },
        { label: "Options…", run: () => void options(s) },
        ...(s.ssh ? [{ label: "SSH key and server…", run: () => void showSsh(s) }] : []),
        { label: "Stop syncing this repository…", run: () => void removeRepo(s), disabled: !s.listed },
      ],
      { x: b.left, y: b.bottom + 2 },
    );
  };

  return (
    <section class="git-repo" data-folder={props.folder} classList={{ [`level-${view().level}`]: true }}>
      <div
        class="git-row git-head"
        tabindex="-1"
        title={view().title}
        onClick={() => !props.single && toggleFold(props.folder)}
      >
        <Show when={!props.single}>
          <span class="git-fold">{open() ? "▾" : "▸"}</span>
        </Show>
        <span class="git-name">{r()?.name ?? props.folder}</span>
        <span class="git-branch">{branchText()}</span>
        <Show when={busy()}>
          <span class="git-busy">{busy()}…</span>
        </Show>
      </div>
      <Show when={open() && r()}>
        <div class="git-actions">
          <button type="button" class="btn small" disabled={!!busy()} title="Commit, pull and push (git:sync-repo)" onClick={() => void sync(r()!)}>
            Sync
          </button>
          <button type="button" class="btn small" disabled={!!busy() || !!r()!.problem} title="Bring in the remote's commits (git:pull)" onClick={() => void pull(r()!)}>
            Pull
          </button>
          <button type="button" class="btn small" disabled={!!busy() || !!r()!.problem} title="Push the branch's commits (git:push)" onClick={() => void push(r()!)}>
            Push
          </button>
          <button type="button" class="btn small" title="More" aria-label="More" onClick={menu}>
            ⋯
          </button>
        </div>
        <Show when={r()!.problem}>
          <div class="git-problem">{r()!.problem!.message}</div>
        </Show>
        <Show when={!r()!.problem}>
          <div class="git-commit">
            <textarea
              class="git-message"
              rows={2}
              spellcheck={false}
              placeholder={placeholder()}
              value={msg()}
              aria-label={`Commit message for ${r()!.name}`}
              onFocus={loadPlaceholder}
              onInput={(e) => setMsg(e.currentTarget.value)}
              onKeyDown={(e) => {
                e.stopPropagation();
                if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
                  e.preventDefault();
                  void doCommit();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  (e.currentTarget.closest(".git-repo")?.querySelector(".git-head") as HTMLElement | null)?.focus();
                }
              }}
            />
            <button type="button" class="btn small" disabled={!!busy() || !(r()!.changes?.length ?? 0)} onClick={() => void doCommit()}>
              Commit
            </button>
          </div>
          <Show when={r()!.conflicts?.length}>
            <div class="git-sub">In conflict</div>
            <For each={r()!.conflicts}>
              {(p) => (
                <div class="git-row git-file conflict" tabindex="-1" title={`${p}: changed here and on the remote. Enter to resolve`} onClick={() => void resolveOne(r()!, p)}>
                  <span class="git-letter">!</span>
                  <span class="git-file-name">{nameOf(p)}</span>
                  <span class="git-file-dir">{folderOf(p)}</span>
                </div>
              )}
            </For>
          </Show>
          <Show when={!r()!.last?.ok && r()!.last?.problems?.length}>
            <div class="git-sub git-gate-head">Refused by the Logbook's gate ({r()!.last!.action})</div>
            <For each={gateRows(r()!.last!.problems)}>{(g) => <GateRowView g={g} />}</For>
          </Show>
          <div class="git-sub">{r()!.changes?.length ? `Changes (${r()!.changes!.length})` : "No changes"}</div>
          <For each={r()!.changes ?? []}>{(c) => <ChangeRow c={c} agents={r()!.agents?.[c.path] ?? []} />}</For>
          <Show when={commits()?.length}>
            <div class="git-sub">Last commits</div>
            <For each={commits()!}>
              {(c) => (
                <div
                  class="git-row git-log"
                  tabindex="-1"
                  title={`${c.id.slice(0, 10)} · ${c.author}${c.coauthors?.length ? ` with ${c.coauthors.map(nameOnly).join(", ")}` : ""} · ${new Date(c.time * 1000).toLocaleString()}\n${c.summary}`}
                >
                  <span class="git-log-summary">{c.summary}</span>
                  <span class="git-log-meta">
                    <span class="git-who" style={{ "--who": colorOf(c.author, config()?.people) }} />
                    {c.author}
                    {c.coauthors?.length ? ` with ${c.coauthors.map(nameOnly).join(", ")}` : ""} · {ago(c.time, now())}
                  </span>
                </div>
              )}
            </For>
          </Show>
        </Show>
        <div class="git-foot">
          <Show when={r()!.last}>
            <div classList={{ "git-last": true, bad: !r()!.last!.ok }}>
              Last {r()!.last!.action}: {new Date(r()!.last!.at).toLocaleTimeString()}
              {r()!.last!.message ? ` · ${r()!.last!.message}` : ""}
            </div>
          </Show>
          <Show when={r()!.syncthing}>
            <div class="git-warn">Syncthing syncs this repository's .git too: add .git to its ignore patterns (.stignore).</div>
          </Show>
        </div>
      </Show>
    </section>
  );
}

function ChangeRow(props: { c: FileChange; agents: string[] }) {
  const c = () => props.c;
  const open = (e: MouseEvent) => {
    if (inNewTab(e) && c().kind !== "deleted") return void openPath(c().path, { mode: "tab" });
    void openChange(c());
  };
  const menu = (e: MouseEvent) => {
    e.preventDefault();
    const x = c();
    popupMenu(
      [
        { label: "Compare with the last commit", run: () => void openChange(x), disabled: x.kind === "untracked" || x.kind === "added" },
        { label: "Open", run: () => void openPath(x.path), disabled: x.kind === "deleted" },
        { label: "Open in a new tab", run: () => void openPath(x.path, { mode: "tab" }), disabled: x.kind === "deleted" },
        { label: x.kind === "deleted" ? "Restore it as committed…" : "Go back to the last commit…", run: () => void revertChange(x), disabled: x.kind === "untracked" || x.kind === "added" },
        { label: "The note's history", run: () => void showHistory(x.kind === "renamed" && x.from ? x.from : x.path), disabled: x.kind === "untracked" || x.kind === "added" },
      ],
      { x: e.clientX, y: e.clientY },
    );
  };
  return (
    <div
      class="git-row git-file"
      classList={{ [c().kind]: true }}
      tabindex="-1"
      title={`${c().path}${c().from ? ` (was ${c().from})` : ""}${props.agents.length ? `\nChanged by ${props.agents.join(", ")}: the next commit names ${props.agents.length === 1 ? "it" : "them"}` : ""}`}
      onClick={open}
      onAuxClick={(e) => e.button === 1 && open(e)}
      onMouseDown={(e) => e.button === 1 && e.preventDefault()}
      onContextMenu={menu}
    >
      <span class="git-letter">{changeLetter(c().kind)}</span>
      <span class="git-file-name">{nameOf(c().path)}</span>
      <span class="git-file-dir">{folderOf(c().path)}</span>
      <Show when={props.agents.length}>
        <span class="git-file-agent">{props.agents.join(", ")}</span>
      </Show>
    </div>
  );
}

/** One of the gate's problems: its rule's code, its file and line, and why. Enter or a click
 * opens the file at the line (in a new tab with Ctrl or the middle button). */
function GateRowView(props: { g: GateRow }) {
  const open = (e: MouseEvent) => void openPath(props.g.path, { mode: inNewTab(e) ? "tab" : "current", target: props.g.line == null ? undefined : { line: props.g.line } });
  return (
    <div
      class="git-row git-gate"
      classList={{ error: props.g.error }}
      tabindex="-1"
      title={props.g.title}
      onClick={open}
      onAuxClick={(e) => e.button === 1 && open(e)}
      onMouseDown={(e) => e.button === 1 && e.preventDefault()}
    >
      <span class="git-gate-rule">{props.g.rule}</span>
      <span class="git-gate-text">
        <span class="git-gate-place">{props.g.place}</span>
        <span class="git-gate-message">{props.g.message}</span>
      </span>
    </div>
  );
}

/** Move the focus into the panel: its first row, else the panel. */
export function focusGitPanel() {
  const go = () => {
    const p = document.querySelector<HTMLElement>(".git-panel");
    if (!p) return false;
    (p.querySelector<HTMLElement>(".git-row") ?? p).focus();
    return true;
  };
  if (!go()) requestAnimationFrame(go);
}

export type { GitStatus };
