// This device's SSH key and the server it talks to, for Ox's own Git (P27): in the welcome
// screen's clone dialog, and in the Git plugin's `git:ssh`.

import { createResource, createSignal, Show } from "solid-js";
import { api } from "../api";
import type { SshServer } from "../setup";

/** The public key, with a button to copy it. It is made the first time it is shown. */
export function SshKey() {
  const [key] = createResource(() => api.sshKey().then((r) => r.public));
  const [copied, setCopied] = createSignal(false);
  let text!: HTMLTextAreaElement;
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(key()!);
    } catch {
      text.select();
      document.execCommand("copy");
    }
    setCopied(true);
  };
  return (
    <div class="setup-field">
      <span class="setup-name">This device's public key</span>
      <Show when={!key.error} fallback={<p class="vc-error">{String(key.error?.message ?? key.error)}</p>}>
        <textarea ref={text} class="setup-key" readOnly rows={3} aria-label="This device's public key" value={key() ?? ""} onFocus={(e) => e.currentTarget.select()} />
        <div class="setup-row">
          <button type="button" class="btn" disabled={!key()} onClick={() => void copy()}>
            {copied() ? "Copied" : "Copy the key"}
          </button>
        </div>
      </Show>
      <small>Add it at your Git host: to your account's SSH keys, or to the repository as a deploy key that may write. The private half never leaves this device.</small>
    </div>
  );
}

/** What to compare before accepting a server, or why Ox will not connect to it. */
export function SshServerCheck(props: { server: SshServer; onForget?: () => void }) {
  return (
    <div class="setup-server" classList={{ changed: props.server.state === "changed" }} role="status">
      <Show
        when={props.server.state !== "changed"}
        fallback={
          <>
            <strong>{props.server.server} does not have the key it had before</strong>
            <code>{props.server.fingerprint}</code>
            <p>Something may be between you and the server, so Ox does not connect. Only if the server's key was really replaced, and its owner says this is the new one, have this device forget the old key.</p>
            <Show when={props.onForget}>
              <button type="button" class="btn danger" onClick={() => props.onForget!()}>
                Forget the old key
              </button>
            </Show>
          </>
        }
      >
        <strong>{props.server.state === "new" ? `First connection to ${props.server.server}` : `${props.server.server} is accepted`}</strong>
        <code>{props.server.fingerprint}</code>
        <Show when={props.server.state === "new"}>
          <p>This should be one of the fingerprints your Git host publishes (GitHub, GitLab and Codeberg have a page of them). Accept it only if it is.</p>
        </Show>
      </Show>
    </div>
  );
}

/** The key, and the server of the repository at `url` if it has an SSH address. */
export function SshSetup(props: { url: string | null }) {
  const [error, setError] = createSignal<string | null>(null);
  const [server, { refetch }] = createResource(
    () => props.url,
    (url) => api.sshServer(url),
  );
  const act = async (f: () => Promise<unknown>) => {
    setError(null);
    try {
      await f();
      await refetch();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <>
      <SshKey />
      <Show when={props.url}>
        <div class="setup-field">
          <span class="setup-name">The server</span>
          <Show when={!server.error} fallback={<p class="vc-error">{String(server.error?.message ?? server.error)}</p>}>
            <Show when={server()} fallback={<p class="muted">Asking it…</p>}>
              {(s) => (
                <>
                  <SshServerCheck server={s()} onForget={() => void act(() => api.sshForget(props.url!))} />
                  <Show when={s().state === "new"}>
                    <div class="setup-row">
                      <button type="button" class="btn primary" onClick={() => void act(() => api.sshTrust(props.url!, s().fingerprint))}>
                        Accept this server
                      </button>
                    </div>
                  </Show>
                </>
              )}
            </Show>
          </Show>
        </div>
      </Show>
      <Show when={error()}>
        <p class="vc-error">{error()}</p>
      </Show>
    </>
  );
}
