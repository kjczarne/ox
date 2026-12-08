// The Send to plugin: runs a program on the open note with the options kept under the
// program's name in its frontmatter (`pandoc:` with `to:`, `output:`…), in the note's folder
// with the note's file last. The core builds the command line, decides which programs may run
// and keeps this device's approvals (crates/ox-core/src/sendto.rs); this side asks before a
// command line this device has not run (also when an agent asks to run one), and shows how the
// run went. Registered only where programs can run (`features().send_to`: not on Android).

import { isMarkdownPath } from "../../notekind";
import { api, RpcError } from "../../api";
import { currentPath } from "../../actions";
import { pickFrom } from "../../components/modals";
import { flushAll } from "../../docs";
import type { PluginSpec } from "../../plugins";
import { closeModal, config, dismissNotice, notify, openModal, vault } from "../../state";
import { approveRun } from "./approve";
import { nothingToSend, outcomeNotice, outputText, pickLabel, type Entry, type Outcome } from "./model";

const message = (e: unknown) => String((e as Error)?.message ?? e);

export function showOutput(o: Outcome) {
  openModal(() => (
    <div class="agent-approve sendto-output" role="dialog" aria-label={`${o.program} output`}>
      <h2>{o.program}</h2>
      <pre class="agent-approve-text">{outputText(o)}</pre>
      <div class="dialog-buttons">
        <button type="button" class="btn primary" ref={(el) => setTimeout(() => el.focus(), 0)} onClick={() => closeModal()}>
          Close
        </button>
      </div>
    </div>
  ));
}

async function send() {
  const path = currentPath();
  if (!path || !isMarkdownPath(path)) return notify("Open a Markdown note to send it to a program", "warn");
  // The program reads the note from disk: pending edits first (unless saving is the person's
  // to do, with autosave off).
  if ((config()?.editor.autosave_ms ?? 1000) > 0) await flushAll();
  const listing = await api.sendtoPrograms(path);
  const none = nothingToSend(listing, path);
  if (none) return notify(none, "warn", 9000);
  let e: Entry = listing.programs[0];
  if (listing.programs.length > 1) {
    const labels = listing.programs.map(pickLabel);
    const pick = await pickFrom("Send to which program?", labels);
    if (!pick) return;
    e = listing.programs[labels.indexOf(pick)];
  }
  if (e.error || !e.line) return notify(`${e.program}: ${e.error ?? "cannot run"}`, "error", 10000);
  if (!e.approved && !(await approveRun({ program: e.program, path, line: e.line, cwd: e.cwd ?? "" }))) return;
  const running = notify(`Running ${e.program}…`, "info", 0);
  try {
    const o = await api.sendtoRun(path, e.program, !e.approved);
    dismissNotice(running);
    const n = outcomeNotice(o, vault()?.root ?? "");
    const actions = [];
    if (o.output && o.wrote) actions.push({ label: "Open", run: () => void api.exportOpen(o.output!).catch((err) => notify(message(err), "error")) });
    if (o.stdout || o.stderr || !o.ok) actions.push({ label: "Output", run: () => showOutput(o) });
    notify(n.text, n.kind, n.kind === "info" ? 9000 : 15000, actions);
  } catch (err) {
    dismissNotice(running);
    if (err instanceof RpcError && err.code === "not_approved") return notify(`The options for ${e.program} changed meanwhile: send the note again to see them`, "warn", 9000);
    notify(`${e.program}: ${message(err)}`, "error", 12000);
  }
}

export const sendtoPlugin: PluginSpec = {
  id: "sendto",
  name: "Send to",
  description:
    "Runs a program on the open note with the options under the program's name in its frontmatter (pandoc: with to:, output:…), in the note's folder. Command lines new to this device are shown first.",
  defaultEnabled: true,
  settings: [
    {
      key: "allowed",
      type: "text",
      multiline: true,
      name: "Programs",
      desc: "The programs notes may be sent to, one per line: the frontmatter key holding a program's options, which is also the program run (unless [plugins.sendto.programs.<name>] in .ox/config.toml gives its command).",
      default: "pandoc",
      placeholder: "pandoc",
    },
    {
      key: "allow_all",
      type: "toggle",
      name: "Allow all programs",
      desc: "Any frontmatter key holding options may name a program on PATH. Command lines new to this device are still shown first.",
      default: false,
    },
  ],
  activate(ctx) {
    ctx.registerCommand({ id: "sendto:run", title: "Send note to a program…", run: () => send() });
  },
};
