// Choosing the vault, in the app (desktop and Android) when none is open: on Android, first All
// files access (Ox reads the vault where the sync app keeps it, in shared storage), then a folder.
// The app remembers the choice (desktop/src/lib.rs). Or the vault comes from a Git repository or
// Syncthing (SetupDialogs.tsx), and opens with that plugin set up.

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { plugins } from "virtual:ox-plugins";
import { api, type AppStatus } from "../api";
import { pluginSettings } from "../setup";
import { type Chosen, CloneDialog, SyncthingDialog } from "./SetupDialogs";

export function VaultChooser(props: { status: AppStatus; onOpen: () => void }) {
  const [status, setStatus] = createSignal(props.status);
  const [path, setPath] = createSignal(props.status.remembered ?? props.status.start);
  const [dirs, setDirs] = createSignal<string[]>([]);
  const [parent, setParent] = createSignal<string | null>(null);
  const [vaultLike, setVaultLike] = createSignal(false);
  const [error, setError] = createSignal<string | null>(props.status.error ?? null);
  const [busy, setBusy] = createSignal(false);
  const [dialog, setDialog] = createSignal<"git" | "syncthing" | null>(null);
  const has = (id: string) => plugins.some((p) => p.id === id);

  const list = async (p: string) => {
    try {
      const r = await api.appDirs(p);
      setPath(r.path);
      setDirs(r.dirs);
      setParent(r.parent);
      setVaultLike(r.vault_like);
      setError(null);
    } catch (e) {
      setError((e as Error).message);
      if (p !== status().start) void list(status().start);
    }
  };

  const refresh = async () => {
    const s = await api.appStatus();
    setStatus(s);
    if (s.storage && !dirs().length) void list(path());
  };

  // Coming back from Android's settings page.
  const onVisible = () => document.visibilityState === "visible" && void refresh();
  onMount(() => {
    document.addEventListener("visibilitychange", onVisible);
    if (status().storage) void list(path());
  });
  onCleanup(() => document.removeEventListener("visibilitychange", onVisible));

  const open = async (p = path(), setup?: Chosen) => {
    setBusy(true);
    try {
      await api.appOpen(p);
      if (setup) {
        const on = (await api.info()).config.plugins?.[setup.id]?.enabled === true;
        const values = pluginSettings(setup.id, setup.given, on);
        if (Object.keys(values).length) await api.configSet(values);
      }
      props.onOpen();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const chosen = (c: Chosen) => {
    setDialog(null);
    void open(c.path, c);
  };

  const join = (dir: string) => (path().endsWith("/") ? path() : `${path()}/`) + dir;

  return (
    <div class="vault-chooser">
      <h1>Open a vault</h1>
      <Show
        when={status().storage}
        fallback={
          <>
            <p>Ox reads your vault where your sync app (Syncthing, Git) keeps it, in this device's storage. Android lets Ox read it once you allow All files access.</p>
            <button type="button" class="btn primary big" onClick={() => void api.appRequestStorage()}>
              Allow All files access
            </button>
            <p class="muted">In the page that opens, turn on “Allow access to manage all files” for Ox, then come back.</p>
          </>
        }
      >
        <p>Choose the folder that holds your notes (an Obsidian vault works as it is).</p>
        <div class="vc-path">
          <button type="button" class="btn" disabled={!parent()} onClick={() => parent() && void list(parent()!)} aria-label="Up one folder">
            ↑
          </button>
          <input
            class="vc-input"
            value={path()}
            spellcheck={false}
            autocapitalize="off"
            onKeyDown={(e) => e.key === "Enter" && void list(e.currentTarget.value)}
            onChange={(e) => void list(e.currentTarget.value)}
          />
        </div>
        <Show when={vaultLike()}>
          <p class="vc-hint">This folder looks like a vault.</p>
        </Show>
        <div class="vc-dirs">
          <For each={dirs()} fallback={<p class="muted">No folders here.</p>}>
            {(d) => (
              <button type="button" class="vc-dir" onClick={() => void list(join(d))}>
                <span class="vc-icon">▸</span> {d}
              </button>
            )}
          </For>
        </div>
        <button type="button" class="btn primary big" disabled={busy()} onClick={() => void open()}>
          {busy() ? "Opening…" : vaultLike() ? `Open ${path().split("/").filter(Boolean).pop() ?? path()}` : "Open this folder"}
        </button>
        <Show when={has("git") || has("syncthing")}>
          <div class="vc-setup">
            <p>Your notes are not on this device yet, or Syncthing keeps them here?</p>
            <Show when={has("git")}>
              <button type="button" class="btn big" disabled={busy()} onClick={() => setDialog("git")}>
                Clone with Git…
              </button>
            </Show>
            <Show when={has("syncthing")}>
              <button type="button" class="btn big" disabled={busy()} onClick={() => setDialog("syncthing")}>
                Set up Syncthing…
              </button>
            </Show>
          </div>
        </Show>
      </Show>
      <Show when={error()}>
        <p class="vc-error">{error()}</p>
      </Show>
      <Show when={dialog() === "git"}>
        <CloneDialog status={status()} folder={path()} onDone={chosen} onClose={() => setDialog(null)} />
      </Show>
      <Show when={dialog() === "syncthing"}>
        <SyncthingDialog status={status()} folder={path()} onDone={chosen} onClose={() => setDialog(null)} />
      </Show>
    </div>
  );
}
