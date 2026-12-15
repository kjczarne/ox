// Asking before an agent does something (a request for permission, kept in the core with its
// conversation): the change as a diff, or what it wants to run, and the agent's own choices.
// Enter allows once, Escape refuses.

import { For, Show } from "solid-js";
import { closeModal, modal, openModal } from "../../state";
import { diffView, permissionKeys, type Permission } from "./model";

export interface Asking {
  /** Close the window without an answer (the request was answered elsewhere, or stopped). */
  dismiss(): void;
}

/** Show a request; `answer` gets the chosen option's ID, or null for none. */
export function askPermission(p: Permission, answer: (option: string | null) => void): Asking {
  let answered = false;
  const done = (option: string | null) => {
    if (answered) return;
    answered = true;
    answer(option);
    if (modal() === mine) closeModal();
  };
  const { allow, reject } = permissionKeys(p.options);
  openModal(
    () => (
      <div
        class="agent-approve"
        role="dialog"
        aria-label={p.title}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") {
            e.preventDefault();
            done(reject?.id ?? null);
          } else if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement) && allow) {
            e.preventDefault();
            done(allow.id);
          }
        }}
      >
        <h2>{p.title}</h2>
        <Show when={p.tool}>
          <p class="agent-approve-tool">
            <code>{p.tool}</code>
          </p>
        </Show>
        <For each={p.diffs}>
          {(d) => (
            <div class="agent-diff">
              <div class="agent-diff-path">
                {d.path} {d.old == null ? "· new" : ""}
              </div>
              <pre class="agent-approve-text agent-diff-lines">
                <For each={diffView(d.old, d.new).slice(0, 400)}>
                  {(l) => <div class={`agent-diff-line op-${l.op === " " ? "same" : l.op === "-" ? "del" : l.op === "+" ? "add" : "gap"}`}>{l.op === "…" ? `… ${l.text}` : `${l.op} ${l.text}`}</div>}
                </For>
              </pre>
            </div>
          )}
        </For>
        <Show when={p.text}>
          <pre class="agent-approve-text">{p.text.length > 6000 ? `${p.text.slice(0, 6000)}\n…` : p.text}</pre>
        </Show>
        <div class="dialog-buttons">
          <For each={[...p.options].sort((a, b) => order(a.kind) - order(b.kind))}>
            {(o) => (
              <button
                type="button"
                class="btn"
                classList={{ primary: o === allow }}
                data-option={o.id}
                ref={(el) => {
                  if (o === allow) setTimeout(() => el.focus(), 0);
                }}
                onClick={() => done(o.id)}
              >
                {o.name}
              </button>
            )}
          </For>
        </div>
      </div>
    ),
    () => done(reject?.id ?? null),
  );
  const mine = modal();
  return {
    dismiss() {
      if (answered) return;
      answered = true;
      if (modal() === mine) closeModal();
    },
  };
}

/** Refusals first, then always, then once (the default, on the right). */
function order(kind: string): number {
  return kind.startsWith("reject") ? 0 : kind === "allow_always" ? 1 : 2;
}
