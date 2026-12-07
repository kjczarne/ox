// A note's history (`git:history`): its commits, newest first, who made each (as `.mailmap`
// shows them) and with whom, and what each changed, in the compare view. Through either
// backend: the core reads the commits and the note before and after each.

import { api } from "../../api";
import { Picker } from "../../components/modals";
import { noteForCompare, openCompareDialog, saveCompared } from "../../components/MergeDialog";
import { rank } from "../../fuzzy";
import { nameOnly } from "../../people";
import { closeModal, notify, openModal } from "../../state";
import { historyRow } from "./blame";
import { ago, type Commit, type FileChange } from "./model";
import { message, nameOf, openChange, refresh, statusOf } from "./ops";

type Item = { kind: "now"; change: FileChange; agents: string[] } | { kind: "commit"; c: Commit };

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Pick one of the note's commits (or its changes not committed yet) to see what it changed. */
export async function showHistory(path: string, initial = "") {
  let commits: Commit[];
  let repo: string;
  try {
    const r = await api.gitLog({ path, limit: 200 });
    commits = r.commits;
    repo = r.repo;
  } catch (e) {
    return notify(`Git: ${message(e)}`, "error");
  }
  const st = statusOf(repo) ?? (await refresh())?.repos.find((r) => r.folder === repo) ?? null;
  const change = st?.changes?.find((c) => c.path === path);
  const items: Item[] = [
    ...(change ? [{ kind: "now", change, agents: st?.agents?.[path] ?? [] } as Item] : []),
    ...commits.map((c) => ({ kind: "commit", c }) as Item),
  ];
  if (!items.length) return notify(`${nameOf(path)}: no commits yet`);
  const text = (i: Item) => (i.kind === "now" ? "not committed yet" : `${i.c.summary} ${i.c.author} ${(i.c.coauthors ?? []).map(nameOnly).join(" ")} ${i.c.id.slice(0, 7)}`);
  openModal(() => (
    <Picker<{ item: Item; idx: number[] }>
      placeholder={`${nameOf(path)}: ${plural(commits.length, "commit")}, newest first. Pick one to see what it changed`}
      initial={initial}
      source={(q) => rank(items, q, text).map((x) => ({ item: x.item, idx: [] as number[] }))}
      row={({ item }) =>
        item.kind === "now"
          ? { label: "Not committed yet", detail: item.agents.length ? `changed by you and ${item.agents.join(", ")}` : "changed since the last commit", hint: "now", icon: "±" }
          : { ...historyRow(item.c), icon: "•" }
      }
      onPick={(x, _how, q) => {
        closeModal(false);
        if (!x) return;
        if (x.item.kind === "now") void openChange(x.item.change);
        else void showVersion(path, x.item.c, () => void showHistory(path, q));
      }}
    />
  ));
}

/** What one commit changed in the note, side by side (one column on a phone); `back` returns
 * to the history. */
export async function showVersion(path: string, c: Commit, back?: () => void) {
  let v: { before: string | null; after: string | null; binary: boolean };
  try {
    v = await api.gitVersion(path, c.id);
  } catch (e) {
    return notify(`Git: ${message(e)}`, "error");
  }
  if (v.binary) return notify(`${nameOf(path)} is not text: see its history outside Ox`, "warn");
  const after = v.after;
  const with_ = c.coauthors?.length ? ` with ${c.coauthors.map(nameOnly).join(", ")}` : "";
  openCompareDialog({
    path,
    readOnly: true,
    title: `${nameOf(path)}: ${c.summary || "(no message)"}`,
    sub: `${c.author}${with_}, ${ago(c.time)}, commit ${c.id.slice(0, 7)}. Left: the note before it; right: after it.`,
    left: { label: v.before === null ? "Before (the note was not there)" : "Before", short: "before", text: v.before ?? "" },
    right: { label: after === null ? "After (the note was deleted)" : "After", short: "after", text: after ?? "" },
    take: after === null ? undefined : { label: "Go back to this version", run: () => restore(path, after, c) },
    later: back ? "Back to the history" : "Close",
    onLater: back,
  });
}

/** The note as a commit left it (as a change not committed yet). */
async function restore(path: string, text: string, c: Commit) {
  try {
    const { base } = await noteForCompare(path);
    await saveCompared(path, text, base, true);
    notify(`${nameOf(path)}: back to the version of ${ago(c.time)} (${c.id.slice(0, 7)}); commit to keep it`);
  } catch (e) {
    notify(message(e), "error");
  }
}
