// A repository's own options, in a dialog: what it sets for itself in the vault (its name,
// commit message, automatic sync, which Git) and on this device (its HTTPS user name, token and
// author). An empty field takes the plugin's setting.

import { For, onMount, Show } from "solid-js";
import { api } from "../../api";
import { closeModal, notify, openModal } from "../../state";
import type { GitRepo } from "./model";

interface Field {
  key: string;
  name: string;
  desc?: string;
  kind: "text" | "secret" | "number" | "toggle" | "backend";
  where: "vault" | "device";
}

const FIELDS: Field[] = [
  { key: "name", name: "Name", desc: "In the panel and notices; empty: the folder's name.", kind: "text", where: "vault" },
  { key: "commit_message", name: "Commit message", desc: "{{date}}, {{time}}, {{hostname}} and {{numFiles}} are filled in; empty: the plugin's.", kind: "text", where: "vault" },
  { key: "auto_sync", name: "Sync every (minutes)", desc: "0: never; empty: the plugin's.", kind: "number", where: "vault" },
  { key: "sync_on_start", name: "Sync when Ox opens", kind: "toggle", where: "vault" },
  { key: "sync_when_hidden", name: "Sync when Ox goes to the background", kind: "toggle", where: "vault" },
  { key: "backend", name: "Git to use", kind: "backend", where: "vault" },
  { key: "username", name: "HTTPS user name", desc: "For Ox's own Git, on this device only; empty: the plugin's.", kind: "text", where: "device" },
  { key: "token", name: "Access token", desc: "For Ox's own Git, on this device only. A GitHub fine-grained token belongs to one owner: a team's repository needs its own.", kind: "secret", where: "device" },
  { key: "author_name", name: "Author name", desc: "On this device only, where the repository names no author.", kind: "text", where: "device" },
  { key: "author_email", name: "Author email", kind: "text", where: "device" },
];

/** Open the dialog for the listed repository in `folder`; resolves when it is closed. */
export async function repoOptions(folder: string): Promise<void> {
  let repo: GitRepo | undefined;
  try {
    repo = (await api.gitRepos()).repos.find((r) => r.folder === folder);
  } catch (e) {
    notify(`Git: ${String((e as Error)?.message ?? e)}`, "error");
    return;
  }
  if (!repo) return;
  const r = repo;
  return new Promise((resolve) => {
    openModal(
      () => {
        const els = new Map<string, HTMLInputElement | HTMLSelectElement>();
        let first!: HTMLInputElement;
        onMount(() => first?.focus());
        const initial = (f: Field) => (f.where === "vault" ? r.own.vault[f.key] : r.own.device[f.key]);
        const save = async () => {
          const values: Record<string, unknown> = {};
          const device: Record<string, string | null> = {};
          for (const f of FIELDS) {
            const el = els.get(f.key);
            if (!el) continue;
            if (f.where === "device") {
              const v = (el as HTMLInputElement).value.trim();
              // A token field left empty keeps the token set before; "-" clears it.
              if (f.kind === "secret") {
                if (v === "-") device[f.key] = null;
                else if (v) device[f.key] = v;
              } else if (v !== String(initial(f) ?? "")) device[f.key] = v || null;
              continue;
            }
            let v: unknown;
            if (f.kind === "toggle") {
              const s = (el as HTMLSelectElement).value;
              v = s === "" ? null : s === "on";
            } else if (f.kind === "number") {
              const s = (el as HTMLInputElement).value.trim();
              v = s === "" ? null : Math.max(0, Math.min(1440, Math.round(Number(s) || 0)));
            } else {
              const s = el.value.trim();
              v = s === "" ? null : s;
            }
            if (v !== (initial(f) ?? null)) values[f.key] = v;
          }
          try {
            await api.gitReposSet(r.folder, { values, device });
            notify(`Git: ${r.name}'s options saved`);
            closeModal();
            resolve();
          } catch (e) {
            notify(`Git: ${String((e as Error)?.message ?? e)}`, "error");
          }
        };
        return (
          <form
            class="prompt git-options"
            onSubmit={(e) => {
              e.preventDefault();
              void save();
            }}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") {
                e.preventDefault();
                closeModal();
                resolve();
              }
            }}
          >
            <div class="prompt-title">
              {r.name}: options <span class="git-options-folder">{r.folder || "the vault's root"}</span>
            </div>
            <For each={FIELDS}>
              {(f, i) => (
                <>
                  <Show when={i() === 6}>
                    <div class="settings-sub">On this device</div>
                  </Show>
                  <label class="setting-row">
                    <div class="setting-info">
                      <div class="setting-name">{f.name}</div>
                      <Show when={f.desc}>
                        <div class="setting-desc">{f.desc}</div>
                      </Show>
                    </div>
                    <div class="setting-control">
                      {f.kind === "toggle" ? (
                        <select ref={(el) => els.set(f.key, el)} value={initial(f) === undefined ? "" : initial(f) ? "on" : "off"} aria-label={f.name}>
                          <option value="">The plugin's</option>
                          <option value="on">Yes</option>
                          <option value="off">No</option>
                        </select>
                      ) : f.kind === "backend" ? (
                        <select ref={(el) => els.set(f.key, el)} value={String(initial(f) ?? "")} aria-label={f.name}>
                          <option value="">The plugin's</option>
                          <option value="auto">Automatic</option>
                          <option value="git">The git program</option>
                          <option value="library">Ox's own Git</option>
                        </select>
                      ) : (
                        <input
                          ref={(el) => {
                            els.set(f.key, el);
                            if (f.key === "name") first = el;
                          }}
                          type={f.kind === "secret" ? "password" : f.kind === "number" ? "number" : "text"}
                          autocomplete="off"
                          spellcheck={false}
                          aria-label={f.name}
                          min={f.kind === "number" ? 0 : undefined}
                          value={f.kind === "secret" ? "" : String(initial(f) ?? "")}
                          placeholder={f.kind === "secret" ? (initial(f) ? "set (type to replace, - to clear)" : "the plugin's") : f.where === "device" ? "the plugin's" : ""}
                        />
                      )}
                    </div>
                  </label>
                </>
              )}
            </For>
            <div class="prompt-buttons">
              <button type="submit" class="btn primary">
                Save
              </button>
              <button
                type="button"
                class="btn"
                onClick={() => {
                  closeModal();
                  resolve();
                }}
              >
                Cancel
              </button>
            </div>
          </form>
        );
      },
      () => resolve(),
    );
  });
}
