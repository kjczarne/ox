// Asking before a command line this device has not run (Send to): from the plugin's command,
// and when an agent asks to run one (the core's `sendto.approve` request, in bridge.ts).

import { closeModal, openModal } from "../../state";

export function approveRun(o: {
  program: string;
  path: string;
  line: string;
  cwd: string;
  agent?: string;
  /** In place of "Send … to …?" and the sentence under it (the linter's own wording). */
  heading?: string;
  explain?: string;
}): Promise<boolean> {
  return new Promise((resolve) => {
    let answered = false;
    const answer = (yes: boolean) => {
      if (answered) return;
      answered = true;
      resolve(yes);
      closeModal();
    };
    openModal(
      () => (
        <div
          class="agent-approve sendto-approve"
          role="dialog"
          aria-label="Run this program?"
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Escape") answer(false);
          }}
        >
          <h2>{o.heading ?? (o.agent ? `${o.agent} wants to send ${o.path} to ${o.program}` : `Send ${o.path} to ${o.program}?`)}</h2>
          <p>
            {o.explain ?? `This command line is new on this device, or the note's options for ${o.program} changed.`} It runs in <code>{o.cwd}</code>:
          </p>
          <pre class="agent-approve-text">{o.line}</pre>
          <div class="dialog-buttons">
            <button type="button" class="btn" onClick={() => answer(false)}>
              Don't run
            </button>
            <button type="button" class="btn primary" ref={(el) => setTimeout(() => el.focus(), 0)} onClick={() => answer(true)}>
              Run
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
