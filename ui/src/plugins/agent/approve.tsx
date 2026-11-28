// Asking before the chat agent changes a note.

import { closeModal, openModal } from "../../state";

export function approveAgentChange(tool: string, args: Record<string, any>): Promise<boolean> {
  return new Promise((resolve) => {
    let answered = false;
    const answer = (yes: boolean) => {
      if (answered) return;
      answered = true;
      resolve(yes);
      closeModal();
    };
    const path = String(args.path ?? args.note ?? "");
    const mode = String(args.mode ?? "create");
    const content = typeof args.content === "string" ? args.content : JSON.stringify(args, null, 2);
    openModal(
      () => (
        <div
          class="agent-approve"
          role="dialog"
          aria-label="Allow this change?"
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Escape") answer(false);
          }}
        >
          <h2>The agent wants to change a note</h2>
          <p>
            <code>{tool}</code>
            {path ? (
              <>
                {" "}
                · <strong>{path}</strong> · {mode === "append" ? "add to the end" : mode === "overwrite" ? "replace its text" : "create it"}
              </>
            ) : null}
          </p>
          <pre class="agent-approve-text">{content.length > 6000 ? `${content.slice(0, 6000)}\n…` : content}</pre>
          <div class="dialog-buttons">
            <button type="button" class="btn" onClick={() => answer(false)}>
              Don't allow
            </button>
            <button type="button" class="btn primary" ref={(el) => setTimeout(() => el.focus(), 0)} onClick={() => answer(true)}>
              Allow
            </button>
          </div>
        </div>
      ),
      () => {
        if (!answered) {
          answered = true;
          resolve(false);
        }
      },
    );
  });
}
