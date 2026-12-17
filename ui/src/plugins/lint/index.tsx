// The Lint plugin (proposal 17): runs a command-line Markdown linter (markdownlint-cli2, rumdl
// or another) on the open note and marks what it finds on the note, as the core's checks are
// marked; fixes what the linter can fix; and runs it on a folder or the vault in a terminal.
// The linter runs through Send to (crates/ox-core/src/sendto.rs: the `lint` and `lint-fix`
// programs, at the vault's root, approved once on this device for every note), and is offered
// in Send to's list. Registered only where programs can run (`features().send_to`).

import { forceLinting, linter, type Diagnostic } from "@codemirror/lint";
import { RangeSetBuilder } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { createSignal } from "solid-js";
import { currentPath, currentView, openPath } from "../../actions";
import { api, RpcError } from "../../api";
import { onSaved } from "../../bus";
import { pickFrom } from "../../components/modals";
import { flushAll, getDoc } from "../../docs";
import { isMarkdownPath } from "../../notekind";
import { pluginEnabled, type PluginContext, type PluginSpec } from "../../plugins";
import { config, dismissNotice, features, notify } from "../../state";
import { setSendHandler, showOutput } from "../sendto";
import { approveRun } from "../sendto/approve";
import type { Outcome } from "../sendto/model";
import { queueLaunch } from "../terminal/terminal";
import { clearMarks, lintMarks, runFinished, runStarted } from "./marks";
import { customPattern, linterFailed, lintNotice, parseOutput, PRESETS, presetOf, problemsIn, ruleUrl, stepTo } from "./model";

const message = (e: unknown) => String((e as Error)?.message ?? e);
const folderOf = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

let plugin: PluginContext | null = null;
const settings = () => plugin?.settings() ?? {};

/** Problems marked per note, for the status bar. */
const [counts, setCounts] = createSignal<Record<string, number>>({});
const setCount = (path: string, n: number) => setCounts((c) => (c[path] === n ? c : { ...c, [path]: n }));

const viewsOf = (path: string): EditorView[] => [...(getDoc(path)?.views ?? [])];

// ---------------------------------------------------------------------------------------------
// Running the linter

/** Run `program` (`lint` or `lint-fix`) on the note, asking first if this device has not run
 * its command line. Null when not run (declined, or it could not start: said in a notice). */
async function runLinter(path: string, program: "lint" | "lint-fix", quiet: boolean): Promise<Outcome | null> {
  let approve = false;
  for (;;) {
    const running = quiet ? null : notify(program === "lint" ? `Linting ${path}…` : `Fixing ${path}…`, "info", 0);
    try {
      const o = await api.sendtoRun(path, program, approve);
      if (running != null) dismissNotice(running);
      return o;
    } catch (err) {
      if (running != null) dismissNotice(running);
      if (err instanceof RpcError && err.code === "not_approved" && !approve) {
        const d = err.data ?? {};
        const fix = program === "lint-fix";
        const ok = await approveRun({
          program,
          path,
          line: d.line ?? "",
          cwd: d.cwd ?? "",
          heading: fix ? `Fix ${path} with the linter?` : `Run the linter on ${path}?`,
          explain: `${fix ? "The linter changes the note's file; one undo takes its fixes back. " : ""}This command line is new on this device, or the Lint plugin's options changed. Ox asks ${d.once ? "once for every note" : "for this note"}, and again if the command or its arguments change.`,
        });
        if (!ok) return null;
        approve = true;
        continue;
      }
      const hint = err instanceof RpcError && err.code === "not_installed" ? " (Settings → Plugin options → Lint)" : "";
      notify(`Lint: ${message(err)}${hint}`, "error", 12000);
      return null;
    }
  }
}

/** The output pattern from the options, or null for the preset's; a notice if it is wrong. */
function patternFromSettings(): RegExp | null | false {
  const src = String(settings().pattern ?? "").trim();
  if (!src) return null;
  const re = customPattern(src);
  if (typeof re === "string") {
    notify(re, "error", 12000);
    return false;
  }
  return re;
}

/** Save the note for the linter, which reads it from disk. False when it cannot be. */
async function saved(path: string): Promise<boolean> {
  if ((config()?.editor.autosave_ms ?? 1000) > 0) return flushAll();
  if (getDoc(path)?.dirty()) {
    notify(`Save ${path} first: the linter reads it from disk`, "warn", 9000);
    return false;
  }
  return true;
}

let runs = 0;
/** The last notice about a run: the next one takes its place. */
let lastNotice: number | null = null;
function say(text: string, kind: "info" | "warn" | "error", ms: number, actions: { label: string; run: () => void }[] = []) {
  if (lastNotice != null) dismissNotice(lastNotice);
  lastNotice = notify(text, kind, ms, actions);
}
/** Notes being linted, and those to lint again when that run ends (saved meanwhile). */
const busy = new Map<string, boolean>();

/** Lint the note at `path` (the open one by default) and mark its problems. `quiet`: lint on
 * save, which says nothing unless the linter failed. */
async function lintNote(path = currentPath(), opts: { quiet?: boolean; afterFix?: boolean } = {}) {
  if (!path || !isMarkdownPath(path)) return notify("Open a Markdown note to lint it", "warn");
  const pattern = patternFromSettings();
  if (pattern === false) return;
  // Its own save does not lint it again (lint on save).
  const mine = !busy.has(path);
  if (mine) busy.set(path, false);
  try {
    if (await saved(path)) {
      // Saves up to now are in what the linter reads.
      if (mine) busy.set(path, false);
      await lintSaved(path, pattern, opts);
    }
  } finally {
    if (mine) {
      const again = busy.get(path);
      busy.delete(path);
      if (again) lintOnSave(path);
    }
  }
}

async function lintSaved(path: string, pattern: RegExp | null, opts: { quiet?: boolean; afterFix?: boolean }) {
  const run = ++runs;
  for (const v of viewsOf(path)) v.dispatch({ effects: runStarted.of(run) });
  const o = await runLinter(path, "lint", !!opts.quiet);
  const finish = (problems: ReturnType<typeof problemsIn> | null) => {
    for (const v of viewsOf(path)) {
      v.dispatch({ effects: runFinished.of({ run, problems }) });
      forceLinting(v);
    }
  };
  if (!o) return finish(null);
  const output = [o.stdout, o.stderr].filter(Boolean).join("\n");
  const preset = presetOf(settings().preset);
  const all = parseOutput(output, preset, pattern);
  const mine = problemsIn(all, path);
  const failed = linterFailed(o.code);
  finish(failed ? null : mine);
  if (!failed) setCount(path, mine.length);
  if (opts.quiet && !failed) return;
  const n = lintNotice({ code: o.code, output }, path, mine.length, all.length, opts.afterFix);
  const actions = [];
  if (mine.length) actions.push({ label: "Next", run: () => step(1) });
  if (mine.length && !opts.afterFix) actions.push({ label: "Fix", run: () => void fixNote(path) });
  if (output) actions.push({ label: "Output", run: () => showOutput(o) });
  if (mine.length && !failed && preset !== "other") {
    const cfg = await api.linterConfig().catch(() => ({ file: "?" }));
    if (!cfg.file) {
      n.text += ". The vault has no linter config, so every rule is on: a starting config turns off those that clash with notes";
      actions.push({ label: "Starting config", run: () => void writeConfig() });
    }
  }
  say(n.text, n.kind, n.kind === "info" ? 6000 : 12000, actions);
}

/** Let the linter fix what it can in the note, then lint it again. */
async function fixNote(path = currentPath()) {
  if (!path || !isMarkdownPath(path)) return notify("Open a Markdown note to fix it", "warn");
  if (!(await saved(path))) return;
  const o = await runLinter(path, "lint-fix", false);
  if (!o) return;
  if (linterFailed(o.code)) {
    const output = [o.stdout, o.stderr].filter(Boolean).join("\n");
    const n = lintNotice({ code: o.code, output }, path, 0, 0);
    return say(n.text, "error", 15000, [{ label: "Output", run: () => showOutput(o) }]);
  }
  // The file changed on disk: show it now (one undo takes it back), then lint what is left.
  await getDoc(path)
    ?.refresh()
    .catch(() => false);
  await lintNote(path, { afterFix: true });
}

/** Lint on save: one run at a time per note, and one more if it was saved meanwhile. */
function lintOnSave(path: string) {
  if (!settings().on_save || !isMarkdownPath(path) || !viewsOf(path).length) return;
  if (busy.has(path)) busy.set(path, true);
  else void lintNote(path, { quiet: true });
}

// ---------------------------------------------------------------------------------------------
// The marks

function step(dir: 1 | -1) {
  const v = currentView();
  const marks = v?.state.field(lintMarks, false)?.marks ?? [];
  if (!v || !marks.length) return notify("No lint problems are marked in this note: Lint the note (lint:note) first", "info", 5000);
  const at = v.state.selection.main.head;
  const i = stepTo(
    marks.map((m) => m.from),
    at,
    dir,
  );
  const m = marks[i];
  v.dispatch({ selection: { anchor: m.from }, effects: EditorView.scrollIntoView(m.from, { y: "center" }) });
  v.focus();
  const p = m.problem;
  notify(`${i + 1}/${marks.length} ${p.rule ? `${p.rule}: ` : ""}${p.message}`, "info", 5000);
}

function clear(path = currentPath()) {
  if (!path) return;
  for (const v of viewsOf(path)) {
    v.dispatch({ effects: clearMarks.of(null) });
    forceLinting(v);
  }
  setCount(path, 0);
}

function diagnostics(view: EditorView): Diagnostic[] {
  const preset = presetOf(settings().preset);
  return (view.state.field(lintMarks, false)?.marks ?? []).map((m) => {
    const url = ruleUrl(m.problem.rule, preset);
    return {
      from: m.from,
      to: m.to,
      severity: "warning",
      source: m.problem.rule ? `lint ${m.problem.rule}` : "lint",
      message: m.problem.message,
      markClass: "ox-lint-mark",
      actions: url ? [{ name: "Rule", apply: () => void window.open(url, "_blank", "noopener") }] : [],
    };
  });
}

const PROBLEM_LINE = Decoration.line({ class: "ox-lint-line" });

/** Each line with a problem, tinted: live preview draws some text as widgets (a tag, a link),
 * which an underline does not reach. */
const problemLines = EditorView.decorations.compute([lintMarks], (state) => {
  const b = new RangeSetBuilder<Decoration>();
  let last = -1;
  for (const m of state.field(lintMarks, false)?.marks ?? []) {
    const at = state.doc.lineAt(m.from).from;
    if (at > last) b.add(at, at, PROBLEM_LINE);
    last = at;
  }
  return b.finish();
});

/** The marks for one note's editor: kept with its text, drawn as diagnostics, counted. */
function extension(path: string) {
  if (!isMarkdownPath(path)) return [];
  return [
    lintMarks,
    problemLines,
    linter(diagnostics, {
      delay: 400,
      needsRefresh: (u: ViewUpdate) => u.transactions.some((tr) => tr.effects.some((e) => e.is(runFinished) || e.is(clearMarks))),
    }),
    ViewPlugin.define(() => ({
      update(u: ViewUpdate) {
        const a = u.startState.field(lintMarks, false)?.marks;
        const b = u.state.field(lintMarks, false)?.marks;
        if (a !== b && b) setCount(path, b.length);
      },
    })),
  ];
}

// ---------------------------------------------------------------------------------------------
// A folder or the vault, in a terminal

async function lintInTerminal() {
  if (!features().terminal || !pluginEnabled("terminal")) return notify("The linter's report runs in a terminal: turn on the Terminal plugin (Settings → Plugins)", "warn", 9000);
  const path = currentPath();
  const folder = path ? folderOf(path) : "";
  let target = "";
  if (folder) {
    const here = `The note's folder, ${folder}`;
    const pick = await pickFrom("Lint which notes?", [here, "The whole vault"]);
    if (!pick) return;
    target = pick === here ? folder : "";
  }
  if ((config()?.editor.autosave_ms ?? 1000) > 0) await flushAll();
  let approve = false;
  let line = "";
  for (;;) {
    try {
      line = (await api.sendtoPlanFolder("lint", target, approve)).line;
      break;
    } catch (err) {
      if (err instanceof RpcError && err.code === "not_approved" && !approve) {
        const d = err.data ?? {};
        const ok = await approveRun({
          program: "lint",
          path: target || "the vault",
          line: d.line ?? "",
          cwd: d.cwd ?? "",
          heading: `Run the linter on ${target ? `${target}/` : "the whole vault"} in a terminal?`,
          explain: "This command line is new on this device, or the Lint plugin's options changed. Ox asks once for every note, and again if the command or its arguments change.",
        });
        if (!ok) return;
        approve = true;
        continue;
      }
      return notify(`Lint: ${message(err)}`, "error", 12000);
    }
  }
  queueLaunch({ run: line, title: "Lint" });
  await openPath("ox:terminal", { mode: "split-right" });
}

async function writeConfig() {
  try {
    const r = await api.linterWriteConfig();
    notify(`Wrote ${r.file} at the vault's root, with the rules that clash with notes turned off: markdownlint-cli2 and rumdl read it`, "info", 9000);
  } catch (err) {
    notify(message(err), err instanceof RpcError && err.code === "exists" ? "warn" : "error", 9000);
  }
}

// ---------------------------------------------------------------------------------------------

export const lintPlugin: PluginSpec = {
  id: "lint",
  name: "Lint",
  description:
    "Runs a command-line Markdown linter (markdownlint-cli2, rumdl or another you install) on the open note and marks its problems on the note; fixes what it can; runs it on a folder or the vault in a terminal. Through Send to: the first run on this device shows the command line.",
  defaultEnabled: true,
  settings: [
    {
      key: "preset",
      type: "select",
      name: "Linter",
      desc: "What runs, and how its output is read. Another linter needs its command below.",
      default: "markdownlint-cli2",
      options: (Object.keys(PRESETS) as (keyof typeof PRESETS)[]).map((k) => ({ value: k, label: PRESETS[k].label })),
    },
    { key: "command", type: "text", name: "Command", desc: "The linter: a name on PATH or a full path. Empty: the linter's own name (markdownlint-cli2, rumdl).", default: "", placeholder: "markdownlint-cli2" },
    { key: "args", type: "text", name: "Arguments", desc: "Before the note's path, as you would type them. Empty: the linter's usual ones (rumdl: check --color never --flavor quarto).", default: "" },
    { key: "fix_args", type: "text", name: "Fix arguments", desc: "To fix what can be fixed. Empty: --fix (rumdl: check --fix --color never --flavor quarto).", default: "" },
    {
      key: "pattern",
      type: "text",
      name: "Output format",
      desc: "For another linter: a regular expression matching one problem's line, with groups named path, line and message, and maybe column and rule. Empty: the linter's own format, or path:line:column: [RULE] message.",
      default: "",
      placeholder: "^(?<path>[^:]+):(?<line>\\d+):(?<column>\\d+) (?<message>.*)$",
    },
    { key: "timeout", type: "number", name: "Time limit", desc: "How long a run may take.", default: 30, min: 5, max: 600, unit: "s" },
    { key: "on_save", type: "toggle", name: "Lint on save", desc: "Lint a note again each time it is saved, while it is open.", default: false },
  ],
  activate(ctx) {
    plugin = ctx;
    ctx.registerCommand(
      { id: "lint:note", title: "Lint the note", run: () => void lintNote() },
      { id: "lint:next", title: "Lint: next problem", run: () => step(1) },
      { id: "lint:previous", title: "Lint: previous problem", run: () => step(-1) },
      { id: "lint:clear", title: "Lint: clear the note's problems", run: () => clear() },
      { id: "lint:fix", title: "Lint: fix the note", run: () => void fixNote() },
      { id: "lint:write-config", title: "Lint: write a starting config", run: () => void writeConfig() },
    );
    if (features().terminal) ctx.registerCommand({ id: "lint:terminal", title: "Lint a folder or the vault in a terminal", run: () => void lintInTerminal() });
    ctx.registerEditorExtension(({ path }) => extension(path));
    ctx.registerStatusItem({
      id: "lint",
      render: () => {
        const p = currentPath();
        const n = p ? counts()[p] : 0;
        return n ? { text: `${n} lint`, title: `${n} lint problem${n === 1 ? "" : "s"} in this note: click for the next (lint:next)`, level: "warn" } : null;
      },
      onClick: () => step(1),
    });
    // Picked in Send to: linted, with its marks.
    setSendHandler("lint", (path) => lintNote(path));
    const off = onSaved(lintOnSave);
    ctx.onDisable(() => {
      setSendHandler("lint", null);
      off();
      setCounts({});
      plugin = null;
    });
  },
};
