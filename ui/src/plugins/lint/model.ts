// The Lint plugin (proposal 17), kept free of the DOM so it is tested in node: reading what a
// command-line Markdown linter prints, which problems are the note's, and what to say.

export type Preset = "markdownlint-cli2" | "rumdl" | "other";

/** One problem a linter reported. Lines and columns count from 1, as linters print them. */
export interface Problem {
  path: string;
  line: number;
  column: number | null;
  /** `MD022/blanks-around-headings` (markdownlint-cli2), `MD022` (rumdl). */
  rule: string | null;
  message: string;
}

/** What each preset runs, for the options' placeholders (the core runs it: sendto.rs). */
export const PRESETS: Record<Preset, { label: string; command: string; args: string; fix: string }> = {
  "markdownlint-cli2": { label: "markdownlint-cli2", command: "markdownlint-cli2", args: "", fix: "--fix" },
  rumdl: { label: "rumdl", command: "rumdl", args: "check --color never --flavor quarto", fix: "check --fix --color never --flavor quarto" },
  other: { label: "Other", command: "", args: "", fix: "" },
};

export function presetOf(v: unknown): Preset {
  return v === "rumdl" || v === "other" ? v : "markdownlint-cli2";
}

const ANSI = /\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07/g;

export function stripAnsi(s: string): string {
  return s.replace(ANSI, "");
}

// markdownlint-cli2's default formatter (to stderr):
// `dir/about.md:1:3 error MD021/no-multiple-space-closed-atx Multiple spaces … [Context: "…"]`;
// the column only where the rule gives one, the severity only in newer versions.
const MARKDOWNLINT = /^(.+?):(\d+)(?::(\d+))? (?:(?:error|warning) )?(\S+) (.+)$/;
// rumdl's text output: `README.md:5:10: [MD037] Spaces inside emphasis markers [*]`.
const RUMDL = /^(.+?):(\d+):(\d+): \[([^\]]+)\] (.+?)(?: \[(?:\*|fixed)\])?$/;
// Another linter's `path:line[:column][:] [severity] [RULE] message`.
const ANY = /^(.+?):(\d+)(?::(\d+))?:?\s+(?:(?:error|warning|info|note)\b:?\s*)?(?:\[([^\]]+)\]\s*)?(.+)$/i;

function problem(path: string, line: string, column: string | undefined, rule: string | undefined, message: string): Problem {
  return { path: path.trim(), line: Number(line), column: column ? Number(column) : null, rule: rule || null, message: message.trim() };
}

/** A pattern typed in the options (named groups `path`, `line`, `message`, and maybe `column`
 * and `rule`), or why it cannot be used. */
export function customPattern(source: string): RegExp | string {
  let re: RegExp;
  try {
    re = new RegExp(source);
  } catch (e) {
    return `The output pattern is not a regular expression: ${(e as Error).message}`;
  }
  for (const g of ["path", "line", "message"]) {
    if (!source.includes(`(?<${g}>`)) return `The output pattern needs a group named ${g}, as (?<${g}>…)`;
  }
  return re;
}

/** One line of output as a problem, or null. */
export function parseLine(raw: string, preset: Preset, pattern?: RegExp | null): Problem | null {
  const line = stripAnsi(raw).replace(/\r$/, "");
  if (pattern) {
    const g = pattern.exec(line)?.groups;
    if (!g?.path || !g.line || !/^\d+$/.test(g.line)) return null;
    return problem(g.path, g.line, g.column && /^\d+$/.test(g.column) ? g.column : undefined, g.rule, g.message ?? "");
  }
  let m: RegExpExecArray | null;
  if (preset !== "markdownlint-cli2" && (m = RUMDL.exec(line))) return problem(m[1], m[2], m[3], m[4], m[5]);
  if (preset === "markdownlint-cli2" && (m = MARKDOWNLINT.exec(line))) return problem(m[1], m[2], m[3], m[4], m[5]);
  if (preset === "other" && (m = ANY.exec(line))) return problem(m[1], m[2], m[3], m[4], m[5]);
  return null;
}

/** Every problem in what the linter printed (both streams), in order. */
export function parseOutput(text: string, preset: Preset, pattern?: RegExp | null): Problem[] {
  const out: Problem[] = [];
  for (const l of text.split("\n")) {
    const p = parseLine(l, preset, pattern);
    if (p && p.line > 0) out.push(p);
  }
  return out;
}

/** A path as a linter prints it, as a vault path: `./` and markdownlint-cli2's `:` taken off. */
export function vaultPath(p: string): string {
  let s = p.replace(/\\/g, "/");
  if (s.startsWith(":")) s = s.slice(1);
  while (s.startsWith("./")) s = s.slice(2);
  return s;
}

/** The problems in the note at `path`, by line and column. */
export function problemsIn(problems: Problem[], path: string): Problem[] {
  return problems.filter((p) => vaultPath(p.path) === path).sort((a, b) => a.line - b.line || (a.column ?? 0) - (b.column ?? 0));
}

/** Where a rule is explained, for markdownlint's rules (`MD022`) by the linter that runs it. */
export function ruleUrl(rule: string | null, preset: Preset): string | null {
  const id = /^(MD\d{3})\b/i.exec(rule ?? "")?.[1]?.toLowerCase();
  if (!id) return null;
  if (preset === "rumdl") return `https://rumdl.dev/${id}/`;
  return `https://github.com/DavidAnson/markdownlint/blob/main/doc/${id}.md`;
}

/** A linter exits 0 with no problems and 1 with some; anything else is its own failure. */
export function linterFailed(code: number | null): boolean {
  return code !== 0 && code !== 1;
}

export interface Notice {
  text: string;
  kind: "info" | "warn" | "error";
}

/** What a run on a note says. `found` is the note's problems; `all` everything the output held;
 * `afterFix`, a run after the linter fixed what it could. */
export function lintNotice(o: { code: number | null; output: string }, path: string, found: number, all: number, afterFix = false): Notice {
  if (linterFailed(o.code)) {
    const last = lastLine(o.output);
    return { text: `The linter failed${o.code == null ? "" : ` (status ${o.code})`}${last ? `: ${last}` : ""}`, kind: "error" };
  }
  if (found === 0 && o.code === 1 && all === 0) return { text: `The linter reported problems in ${path} that Ox could not read: see Output, and the Lint plugin's output format`, kind: "warn" };
  const problems = `${found} lint problem${found === 1 ? "" : "s"}`;
  if (afterFix) return found ? { text: `Fixed what the linter could in ${path}: ${problems} left`, kind: "warn" } : { text: `Fixed: no lint problems left in ${path}`, kind: "info" };
  if (found === 0) return { text: `No lint problems in ${path}`, kind: "info" };
  return { text: `${problems} in ${path}`, kind: "warn" };
}

function lastLine(text: string): string {
  const lines = stripAnsi(text)
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  return lines.length ? lines[lines.length - 1] : "";
}

/** The problem to go to from `at` (positions of problems, in order): the next one after it, or
 * the one before it, wrapping round. -1 when there are none. */
export function stepTo(positions: number[], at: number, dir: 1 | -1): number {
  if (!positions.length) return -1;
  if (dir === 1) {
    const i = positions.findIndex((p) => p > at);
    return i < 0 ? 0 : i;
  }
  for (let i = positions.length - 1; i >= 0; i--) if (positions[i] < at) return i;
  return positions.length - 1;
}
