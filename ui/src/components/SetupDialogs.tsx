// The welcome screen's dialogs (P27): clone a repository, or find the vault among Syncthing's
// folders, before any vault is open. Each ends with the vault's folder and the settings its
// plugin needs, which the chooser saves once the vault is open.

import { createSignal, For, type JSX, onCleanup, onMount, Show } from "solid-js";
import { api, type AppStatus } from "../api";
import { addressKind, type CloneProgress, joinPath, progressText, repoName, type SharedFolder, type SshServer, withoutCommands } from "../setup";
import { SshKey, SshServerCheck } from "./SshSetup";

/** Settings by plugin, e.g. `{ id: "git", given: { token: "…" } }`. */
export interface Chosen {
  path: string;
  id: string;
  given: Record<string, string>;
}

interface Props {
  status: AppStatus;
  /** The folder the chooser shows. */
  folder: string;
  onDone: (c: Chosen) => void;
  onClose: () => void;
}

const message = (e: unknown) => withoutCommands(String((e as Error)?.message ?? e));

/** A dialog over the welcome screen. Escape and Android's Back close it, unless it is `busy`. */
function Dialog(props: { title: string; busy?: boolean; onClose: () => void; onSubmit: () => void; children: JSX.Element }) {
  let form!: HTMLFormElement;
  let gone = false;
  const before = document.activeElement as HTMLElement | null;
  const onPop = () => {
    if (props.busy) return history.pushState({ setup: true }, "");
    gone = true;
    props.onClose();
  };
  onMount(() => {
    history.pushState({ setup: true }, "");
    window.addEventListener("popstate", onPop);
    form.querySelector<HTMLElement>("input")?.focus();
  });
  onCleanup(() => {
    window.removeEventListener("popstate", onPop);
    if (!gone) history.back();
    before?.focus?.();
  });
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" && !props.busy) {
      e.preventDefault();
      props.onClose();
    } else if (e.key === "Tab" || e.key === "Unidentified") {
      // The focus stays in the dialog (WebKitGTK names Shift+Tab "Unidentified").
      if (e.key === "Unidentified" && e.code !== "Tab") return;
      const all = [...form.querySelectorAll<HTMLElement>("input, textarea, button")].filter((x) => !(x as HTMLButtonElement).disabled);
      const at = all.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey ? at <= 0 : at === all.length - 1) {
        e.preventDefault();
        all[e.shiftKey ? all.length - 1 : 0]?.focus();
      }
    }
  };
  return (
    <div class="modal-backdrop setup-backdrop">
      <form
        ref={form}
        class="modal setup-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={props.title}
        onKeyDown={onKeyDown}
        onSubmit={(e) => {
          e.preventDefault();
          if (!props.busy) props.onSubmit();
        }}
      >
        <h2>{props.title}</h2>
        {props.children}
      </form>
    </div>
  );
}

function Field(props: { name: string; value: string; onInput: (v: string) => void; hint?: string; secret?: boolean; placeholder?: string; disabled?: boolean }) {
  return (
    <label class="setup-field">
      <span class="setup-name">{props.name}</span>
      <input
        class="vc-input"
        type={props.secret ? "password" : "text"}
        value={props.value}
        placeholder={props.placeholder}
        disabled={props.disabled}
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        onInput={(e) => props.onInput(e.currentTarget.value)}
      />
      <Show when={props.hint}>
        <small>{props.hint}</small>
      </Show>
    </label>
  );
}

export function CloneDialog(props: Props) {
  const [url, setUrl] = createSignal("");
  const [parent, setParent] = createSignal(props.status.platform === "android" && props.folder === props.status.start ? joinPath(props.folder, "Documents") : props.folder);
  const [named, setNamed] = createSignal<string | null>(null);
  const [username, setUsername] = createSignal("");
  const [token, setToken] = createSignal("");
  const [author, setAuthor] = createSignal("");
  const [email, setEmail] = createSignal("");
  // Ox's own Git, with the key or token given here; the git program has the user's own.
  const [own, setOwn] = createSignal(false);
  const [server, setServer] = createSignal<SshServer | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [progress, setProgress] = createSignal<CloneProgress | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const name = () => named() ?? repoName(url());
  const kind = () => addressKind(url());

  onMount(() => {
    api.setupGit().then(
      (g) => setOwn(!g.program),
      (e) => setError(message(e)),
    );
  });

  const clone = async () => {
    setError(null);
    setBusy(true);
    setProgress(null);
    const address = url().trim();
    let timer: ReturnType<typeof setInterval> | undefined;
    try {
      if (own() && kind() === "ssh") {
        const seen = server();
        if (seen?.state === "new") await api.sshTrust(address, seen.fingerprint);
        const now = await api.sshServer(address);
        setServer(now);
        // Shown first, and accepted by pressing the button again.
        if (now.state !== "known") return;
      }
      timer = setInterval(() => void api.cloneProgress().then((p) => p && setProgress(p), () => {}), 300);
      const https = own() && kind() === "https";
      const r = await api.clone({ url: address, parent: parent().trim(), name: name().trim(), ...(https ? { username: username(), token: token() } : {}) });
      props.onDone({
        path: r.path,
        id: "git",
        given: own() ? { ...(https ? { username: username(), token: token() } : {}), author_name: author(), author_email: email() } : {},
      });
    } catch (e) {
      if ((e as { code?: string }).code !== "cancelled") setError(message(e));
    } finally {
      clearInterval(timer);
      setBusy(false);
    }
  };

  return (
    <Dialog title="Clone with Git" busy={busy()} onClose={props.onClose} onSubmit={() => void clone()}>
      <Field
        name="The repository's address"
        value={url()}
        placeholder="git@host:me/notes.git"
        hint="An SSH address, or one that starts with https://."
        disabled={busy()}
        onInput={(v) => {
          setUrl(v);
          setServer(null);
        }}
      />
      <Show when={own() && kind() === "ssh"}>
        <SshKey />
        <Show when={server() && server()!.state !== "known" && server()}>
          {(s) => (
            <SshServerCheck
              server={s()}
              onForget={() =>
                void api
                  .sshForget(url().trim())
                  .then(() => api.sshServer(url().trim()))
                  .then(setServer, (e) => setError(message(e)))
              }
            />
          )}
        </Show>
      </Show>
      <Show when={own() && kind() === "https"}>
        <Field name="User name" value={username()} onInput={setUsername} disabled={busy()} hint="At the Git host. A public repository needs neither this nor a token to clone." />
        <Field name="Access token" value={token()} onInput={setToken} secret disabled={busy()} hint="One that may read and write the repository. It is kept on this device only." />
      </Show>
      <Field name="Clone into" value={parent()} onInput={setParent} disabled={busy()} />
      <Field name="The new folder's name" value={name()} onInput={setNamed} disabled={busy()} />
      <Show when={own()}>
        <Field name="Your name" value={author()} onInput={setAuthor} disabled={busy()} hint="For the commits made on this device. Both can be set later, in the plugin's options." />
        <Field name="Your email" value={email()} onInput={setEmail} disabled={busy()} />
      </Show>
      <Show when={error()}>
        <p class="vc-error" role="alert">
          {error()}
        </p>
      </Show>
      <Show when={busy()}>
        <div class="setup-progress" role="status">
          <Show when={progress()?.total} fallback={<progress />}>
            <progress max={progress()!.total} value={progress()!.done} />
          </Show>
          <span>{progressText(progress())}</span>
        </div>
      </Show>
      <div class="dialog-buttons">
        <button type="button" class="btn big" onClick={() => (busy() ? void api.cloneCancel() : props.onClose())}>
          Cancel
        </button>
        <button type="submit" class="btn primary big" disabled={busy() || !url().trim() || !name().trim() || server()?.state === "changed"}>
          {server()?.state === "new" ? "Accept and clone" : "Clone"}
        </button>
      </div>
    </Dialog>
  );
}

export function SyncthingDialog(props: Props) {
  const mobile = props.status.mobile;
  const [address, setAddress] = createSignal(mobile ? "https://127.0.0.1:8384" : "");
  const [key, setKey] = createSignal("");
  const [folders, setFolders] = createSignal<SharedFolder[] | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  const find = async (quiet = false) => {
    setBusy(true);
    setError(null);
    try {
      setFolders((await api.setupSyncthing(address(), key())).folders);
    } catch (e) {
      setFolders(null);
      if (!quiet) setError(message(e));
    } finally {
      setBusy(false);
    }
  };
  // On a computer, Syncthing's own settings usually say all it takes.
  onMount(() => !mobile && void find(true));

  const pick = (path: string) => props.onDone({ path, id: "syncthing", given: { address: address(), api_key: key() } });
  const row = (path: string, label: string, note: string, off = false) => (
    <button type="button" class="vc-dir setup-folder" disabled={off} onClick={() => pick(path)}>
      <strong>{label}</strong>
      <span>{path}</span>
      <Show when={note}>
        <small>{note}</small>
      </Show>
    </button>
  );
  const note = (f: SharedFolder) =>
    [!f.readable && "not there, or Ox may not read it", f.vault_like && "looks like a vault", f.paused && "paused"].filter(Boolean).join(" · ");

  return (
    <Dialog title="Set up Syncthing" onClose={props.onClose} onSubmit={() => void find()}>
      <p class="muted">Syncthing does the syncing, in its own app: have it running, with your vault's folder shared to this device. Ox then finds the folder.</p>
      <Field name="API key" value={key()} onInput={setKey} secret hint={`From Syncthing's web page: Actions → Settings → General → API Key.${mobile ? "" : " Empty: read from Syncthing's settings on this computer."}`} />
      <Field name="Syncthing's address" value={address()} onInput={setAddress} placeholder="http://127.0.0.1:8384" />
      <Show when={folders()}>
        {(list) => (
          <div class="setup-field">
            <span class="setup-name">Which folder is your vault?</span>
            <div class="vc-dirs">
              <For each={list()} fallback={<p class="muted setup-none">Syncthing shares no folder on this device yet.</p>}>
                {(f) => (
                  <>
                    {row(f.path, f.label, note(f), !f.readable)}
                    <For each={f.inside}>{(p) => row(p, `${f.label} / ${p.split("/").pop()}`, "looks like a vault")}</For>
                  </>
                )}
              </For>
            </div>
          </div>
        )}
      </Show>
      <Show when={error()}>
        <p class="vc-error" role="alert">
          {error()}
        </p>
      </Show>
      <div class="dialog-buttons">
        <button type="button" class="btn big" onClick={() => props.onClose()}>
          Cancel
        </button>
        <button type="submit" class="btn big" classList={{ primary: !folders() }} disabled={busy() || (mobile && !key().trim())}>
          {busy() ? "Asking Syncthing…" : folders() ? "Ask again" : "Find the folders"}
        </button>
      </div>
    </Dialog>
  );
}
