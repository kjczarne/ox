// What the Send to plugin says, kept free of the DOM so it is tested in node.

/** A program the note has options for (`sendto.programs`). */
export interface Entry {
  program: string;
  /** The command line, quoted as a shell would need it. */
  line: string | null;
  /** The note's folder, where it runs. */
  cwd: string | null;
  /** The file `output` (or `o`) names. */
  output: string | null;
  /** This device has run this command line before. */
  approved: boolean;
  /** Why it cannot run as written. */
  error: string | null;
}

export interface Listing {
  programs: Entry[];
  /** Keys naming programs on PATH that notes may not be sent to. */
  refused: { program: string; reason: string }[];
}

/** How a run went (`sendto.run`). */
export interface Outcome {
  program: string;
  line: string;
  ok: boolean;
  code: number | null;
  stdout: string;
  stderr: string;
  output: string | null;
  wrote: boolean;
}

/** Why there is nothing to send the note to, or null. */
export function nothingToSend(l: Listing, note: string): string | null {
  if (l.programs.length) return null;
  if (l.refused.length) return l.refused[0].reason;
  return `${note} has no options for a program in its frontmatter: add them under the program's name, such as pandoc: with to: and output:`;
}

/** A path inside the vault as a vault path; others as they are. */
export function shortPath(path: string, root: string): string {
  const r = root.replace(/[\\/]+$/, "");
  if (r && (path.startsWith(`${r}/`) || path.startsWith(`${r}\\`))) return path.slice(r.length + 1);
  return path;
}

/** The last line of a program's messages that says something. */
export function lastLine(text: string): string {
  const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  return lines.length ? lines[lines.length - 1] : "";
}

/** The notice after a run. */
export function outcomeNotice(o: Outcome, root: string): { text: string; kind: "info" | "warn" | "error" } {
  if (!o.ok) {
    const why = lastLine(o.stderr) || lastLine(o.stdout) || "it printed nothing";
    const status = o.code === null ? "was stopped" : `failed (status ${o.code})`;
    return { text: `${o.program} ${status}: ${why}`, kind: "error" };
  }
  if (o.output && !o.wrote) return { text: `${o.program} finished, but ${shortPath(o.output, root)} is not there`, kind: "warn" };
  if (o.output) return { text: `${o.program} wrote ${shortPath(o.output, root)}`, kind: "info" };
  return { text: `${o.program} finished`, kind: "info" };
}

/** How a program is offered when a note has options for several. */
export function pickLabel(e: Entry): string {
  return `${e.program}: ${e.line ?? e.error ?? ""}`;
}

/** Everything a run printed, for the Output dialog. */
export function outputText(o: Outcome): string {
  const parts = [`$ ${o.line}`];
  if (o.stdout) parts.push(o.stdout);
  if (o.stderr) parts.push(o.stderr);
  parts.push(o.code === null ? "(stopped)" : `(exit status ${o.code})`);
  return parts.join("\n\n");
}
