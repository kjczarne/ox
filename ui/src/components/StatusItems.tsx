// Plugins' status items: in the status bar on a wide screen, and at the foot of the file drawer
// on a phone, which has a bar of buttons instead of the status bar.

import { For, Show } from "solid-js";
import { statusItems } from "../plugins";

export function StatusItems() {
  return (
    <For each={statusItems()}>
      {(item) => (
        <Show when={item.render()}>
          {(r) => (
            <button
              type="button"
              class="status-item"
              classList={{ warn: r().level === "warn", error: r().level === "error" }}
              data-status={item.id}
              title={r().title}
              onClick={() => item.onClick?.()}
            >
              {r().text}
            </button>
          )}
        </Show>
      )}
    </For>
  );
}

/** Whether an item asks for attention (a phone marks its Files button). */
export function statusAttention(): boolean {
  return statusItems().some((i) => {
    const l = i.render()?.level;
    return l === "warn" || l === "error";
  });
}

/** Whether any item shows. */
export function anyStatusItem(): boolean {
  return statusItems().some((i) => !!i.render());
}
