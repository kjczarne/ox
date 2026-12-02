// The Syncthing plugin. Syncthing keeps the vault in step across devices by itself; this shows
// how it is doing in the status bar, has it scan each note as Ox saves it, and resolves its
// conflict copies in the compare view. The core does the talking to Syncthing
// (crates/ox-core/src/syncthing.rs), so it works the same on the desktop and on Android; it also
// leaves conflict copies out of the file tree, search and the switcher while the plugin is on.
// Syncthing's address and API key are kept on this device only, never in the vault.

import { createSignal } from "solid-js";
import { api, inApp } from "../../api";
import { runCommand } from "../../commands";
import { confirmModal, Picker } from "../../components/modals";
import { openCompareDialog } from "../../components/MergeDialog";
import { getDoc } from "../../docs";
import { rank } from "../../fuzzy";
import type { PluginSpec } from "../../plugins";
import { closeModal, features, notify, openModal } from "../../state";
import { compareTitle, conflictRow, describe, pollDelay, type Conflict, type SyncStatus } from "./model";

const [status, setStatus] = createSignal<SyncStatus | null>(null);
const [failed, setFailed] = createSignal<string | null>(null);

const message = (e: unknown) => String((e as Error)?.message ?? e);

async function refresh() {
  try {
    setStatus(await api.syncthingStatus());
    setFailed(null);
  } catch (e) {
    setFailed(message(e));
  }
}

async function scanNow() {
  try {
    const r = await api.syncthingScan();
    notify(`Syncthing scanned the vault (folder “${r.folder}”)`);
  } catch (e) {
    notify(`Syncthing: ${message(e)}`, "error", 8000);
  }
  void refresh();
}

/** Syncthing's web page: the app asks the system's browser; a browser opens a tab. */
async function openSyncthing() {
  if (inApp()) {
    if (!features().open_external) {
      notify("Open the Syncthing app to see more: Ox cannot open other apps here yet", "warn");
      return;
    }
    try {
      await api.syncthingOpen();
    } catch (e) {
      notify(`Syncthing: ${message(e)}`, "error", 8000);
    }
    return;
  }
  const s = status() ?? (await api.syncthingStatus().catch(() => null));
  if (!s?.address) {
    notify(`Syncthing: ${s?.problem?.message ?? "its address is not known"}`, "warn", 8000);
    return;
  }
  window.open(`${s.address}/`, "_blank", "noopener");
}

/** Line endings as the file has them. */
const crlfOf = (text: string) => /\r\n/.test(text) && !/(^|[^\r])\n/.test(text);

/** Save the note as `text` (`raw`: the copy as it is, else the edited left side), based on the
 * version the comparison started from, then trash the conflict copy. An open note goes through
 * its document, so its editors follow. */
async function finish(c: Conflict, text: string, raw: boolean, base: { content: string; hash: string }) {
  try {
    const doc = getDoc(c.original);
    if (doc) {
      await doc.resolveWith(text.replace(/\r\n/g, "\n"), base.content, base.hash);
      if (doc.conflict()) throw new Error(`${c.original} changed while you compared; compare again`);
    } else {
      const out = raw || !crlfOf(base.content) ? text : text.replace(/\n/g, "\r\n");
      if (out !== base.content) await api.write(c.original, out, base.hash);
    }
    await api.trash(c.path);
    notify(`${conflictRow(c).label}: resolved; the conflict copy is in .trash`);
  } catch (e) {
    notify(`Not resolved: ${message(e)}`, "error", 8000);
  }
  void refresh();
}

/** Compare a conflict copy with its note, keeping one, the other, or a merge of both. */
async function resolve(c: Conflict) {
  const copy = await api.read(c.path);
  if (!c.original_exists) {
    if (await confirmModal(`${c.original} no longer exists. Make it again from the conflict copy (${c.when})?`, "Restore")) {
      try {
        await api.rename(c.path, c.original);
        notify(`${c.original}: restored from the conflict copy`);
      } catch (e) {
        notify(`Not restored: ${message(e)}`, "error", 8000);
      }
      void refresh();
    }
    return;
  }
  // The note as its editors have it (with unsaved edits), else as on disk.
  const doc = getDoc(c.original);
  const base = doc ? { content: doc.saved, hash: doc.hash } : await api.read(c.original);
  openCompareDialog({
    path: c.original,
    title: compareTitle(c),
    sub: "Left: the note, which you can edit; the arrows take a change from the conflict copy into it. Right: the copy Syncthing kept.",
    left: { label: "The note", short: "the note's", text: doc ? doc.editorText() : base.content.replace(/\r\n/g, "\n") },
    right: { label: `Conflict copy (${c.when})`, short: "the copy's", text: copy.content },
    keep: { label: "Keep the left side", run: (text) => finish(c, text, false, base) },
    take: { label: "Use the copy", run: () => finish(c, copy.content, true, base) },
  });
}

/** List the conflict copies; the one picked opens beside its note. */
async function showConflicts() {
  let list: Conflict[];
  try {
    list = await api.syncthingConflicts();
  } catch (e) {
    notify(`Syncthing: ${message(e)}`, "error");
    return;
  }
  void refresh();
  if (!list.length) {
    notify("No conflict copies: Syncthing has nothing to resolve");
    return;
  }
  if (list.length === 1) {
    void resolve(list[0]);
    return;
  }
  openModal(() => (
    <Picker<{ c: Conflict; idx: number[] }>
      placeholder={`${list.length} conflict copies from Syncthing: pick one to compare with its note`}
      source={(q) => rank(list, q, (c) => conflictRow(c).label).map((r) => ({ c: r.item, idx: r.indices }))}
      row={({ c, idx }) => ({ ...conflictRow(c), labelIdx: idx, icon: "⇄" })}
      onPick={(item) => {
        closeModal(false);
        if (item) void resolve(item.c);
      }}
    />
  ));
}

export const syncthingPlugin: PluginSpec = {
  id: "syncthing",
  name: "Syncthing",
  description:
    "Shows how Syncthing is syncing the vault, has it scan each note as Ox saves it, and resolves its conflict copies (hidden from the file tree and search while this is on) in the compare view. Syncthing itself does the syncing.",
  defaultEnabled: false,
  settings: [
    {
      key: "address",
      name: "Syncthing's address",
      desc: "Its web page and API. Empty: from Syncthing's settings on this computer, else http://127.0.0.1:8384. On Android, Syncthing usually serves https://127.0.0.1:8384.",
      type: "text",
      default: "",
      placeholder: "http://127.0.0.1:8384",
      device: true,
    },
    {
      key: "api_key",
      name: "API key",
      desc: "From Syncthing: Actions → Settings → General → API Key. Empty: read from Syncthing's settings on this computer (Android keeps those private, so set it there).",
      type: "text",
      default: "",
      secret: true,
      device: true,
    },
    {
      key: "folder",
      name: "Folder ID",
      desc: "The vault's folder in Syncthing. Empty: the folder whose path holds the vault.",
      type: "text",
      default: "",
      placeholder: "found by its path",
    },
    {
      key: "scan_after_save",
      name: "Scan after each save",
      desc: "Ask Syncthing to scan each note a moment after Ox saves it, so the change leaves at once rather than at Syncthing's next scan (its watcher may not see Ox's changes on Android).",
      type: "toggle",
      default: true,
    },
  ],
  activate(ctx) {
    let timer: number | undefined;
    let gen = 0;
    let stopped = false;
    // Ask now, then again after a while (sooner while it syncs); not while the window is hidden.
    const tick = async () => {
      const my = ++gen;
      clearTimeout(timer);
      await refresh();
      if (my !== gen || stopped || document.hidden) return;
      timer = window.setTimeout(() => void tick(), pollDelay(status()));
    };
    const onVisible = () => {
      if (!document.hidden) void tick();
    };
    document.addEventListener("visibilitychange", onVisible);
    ctx.onSettingsChange(() => void tick());
    void tick();
    ctx.onDisable(() => {
      stopped = true;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisible);
      setStatus(null);
      setFailed(null);
    });
    ctx.registerCommand(
      { id: "syncthing:scan", title: "Syncthing: scan the vault now", run: () => scanNow() },
      { id: "syncthing:conflicts", title: "Syncthing: resolve conflict copies", run: () => showConflicts() },
      { id: "syncthing:open", title: "Syncthing: open its web page", run: () => openSyncthing() },
    );
    ctx.registerStatusItem({
      id: "syncthing",
      render() {
        const v = describe(status(), failed());
        return { text: v.text, title: v.title, level: v.level };
      },
      onClick() {
        const s = status();
        if (s?.conflicts) void showConflicts();
        else if (s?.problem || failed()) void runCommand("settings:open", "plugin:syncthing");
        else void openSyncthing();
      },
    });
  },
};
