import { test } from "node:test";
import assert from "node:assert/strict";
import { EditorState } from "@codemirror/state";
import { clearMarks, lintMarks, rangeOf, runFinished, runStarted } from "../../src/plugins/lint/marks.ts";
import { customPattern, linterFailed, lintNotice, parseOutput, presetOf, problemsIn, ruleUrl, stepTo, type Problem } from "../../src/plugins/lint/model.ts";
import { fileLinks, vaultPath } from "../../src/plugins/terminal/links.ts";

// What markdownlint-cli2 prints, as its documentation shows it (banner and summary on stdout,
// problems on stderr; the column only where a rule gives one; the severity in newer versions).
const MARKDOWNLINT = [
  "markdownlint-cli2 v0.18.1 (markdownlint v0.38.0)",
  "Finding: :Notes/About (draft).md",
  "Linting: 1 file(s)",
  "Summary: 3 error(s)",
  'Notes/About (draft).md:1:3 error MD021/no-multiple-space-closed-atx Multiple spaces inside hashes on closed atx style heading [Context: "#  About  #"]',
  'Notes/About (draft).md:4 MD022/blanks-around-headings Headings should be surrounded by blank lines [Expected: 1; Actual: 0; Below] [Context: "## Information"]',
  "viewme.md:5 warning MD012/no-multiple-blanks Multiple consecutive blank lines [Expected: 1; Actual: 2]",
].join("\n");

// rumdl's text output, coloured as in a terminal.
const RUMDL = [
  '\x1b[1mNotes/Talk.md\x1b[0m:5:10: \x1b[33m[MD037]\x1b[0m Spaces inside emphasis markers: "* incorrect *" [*]',
  "Notes/Talk.md:2:1: [MD022] Headings should be surrounded by blank lines",
  "",
  "Issues: Found 2 issues in 1 file (54ms)",
  "Run `rumdl fmt` to automatically fix 1 of the 2 issues",
].join("\n");

test("lint: markdownlint-cli2's lines, with and without a column or severity", () => {
  const ps = parseOutput(MARKDOWNLINT, "markdownlint-cli2");
  assert.equal(ps.length, 3);
  assert.deepEqual(ps[0], {
    path: "Notes/About (draft).md",
    line: 1,
    column: 3,
    rule: "MD021/no-multiple-space-closed-atx",
    message: 'Multiple spaces inside hashes on closed atx style heading [Context: "#  About  #"]',
  });
  assert.deepEqual([ps[1].line, ps[1].column, ps[1].rule], [4, null, "MD022/blanks-around-headings"]);
  assert.equal(ps[2].rule, "MD012/no-multiple-blanks");
  // The note's own, in order.
  assert.deepEqual(
    problemsIn(ps, "Notes/About (draft).md").map((p) => p.line),
    [1, 4],
  );
});

test("lint: rumdl's lines, coloured or not, and its summary left out", () => {
  const ps = parseOutput(RUMDL, "rumdl");
  assert.deepEqual(
    ps.map((p) => [p.path, p.line, p.column, p.rule, p.message]),
    [
      ["Notes/Talk.md", 5, 10, "MD037", 'Spaces inside emphasis markers: "* incorrect *"'],
      ["Notes/Talk.md", 2, 1, "MD022", "Headings should be surrounded by blank lines"],
    ],
  );
  assert.deepEqual(
    problemsIn(ps, "Notes/Talk.md").map((p) => p.line),
    [2, 5],
  );
  // Another linter: rumdl's shape, or path:line[:column] and a message.
  const other = parseOutput("./a.md:3: error: [R1] too long\nb.md:7:2 Trailing space\nnothing here", "other");
  assert.deepEqual(
    other.map((p) => [vaultPath(p.path), p.line, p.column, p.rule, p.message]),
    [
      ["a.md", 3, null, "R1", "too long"],
      ["b.md", 7, 2, null, "Trailing space"],
    ],
  );
  assert.equal(presetOf("rumdl"), "rumdl");
  assert.equal(presetOf(undefined), "markdownlint-cli2");
});

// What markdownlint-cli2 0.24.2 and rumdl 0.4.2 printed for a note with Obsidian's, Ox's and
// Quarto's syntax (linter step 1, 2026-12-17), banners and summaries included.
const REAL_MARKDOWNLINT = [
  "markdownlint-cli2 v0.24.2 (markdownlint v0.42.2)",
  "Finding: :Notes/Syntax.md",
  "Linting: 1 file",
  "Summary: 4 issues in 1 file",
  "Notes/Syntax.md:18 error MD028/no-blanks-blockquote Blank line inside blockquote",
  'Notes/Syntax.md:45:13 error MD060/table-column-style Table column style [Table pipe is missing space to the right for style "compact"]',
  'Notes/Syntax.md:62 error MD024/no-duplicate-heading Multiple headings with the same content [Context: "Log"]',
].join("\n");
const REAL_RUMDL = [
  "Notes/Syntax.md:6:1: [MD071] Missing blank line after frontmatter [*]",
  "Notes/Syntax.md:17:28: [MD059] Link text should be descriptive",
  "Notes/Syntax.md:47:1: [MD040] Code block (```) missing language [fixed]",
  "",
  "Issues: Found 3 issues in 1 file (2ms)",
  "Run `rumdl fmt` to automatically fix 1 of the 3 issues",
].join("\n");

test("lint: the lines the real linters print", () => {
  assert.deepEqual(
    parseOutput(REAL_MARKDOWNLINT, "markdownlint-cli2").map((p) => [p.path, p.line, p.column, p.rule]),
    [
      ["Notes/Syntax.md", 18, null, "MD028/no-blanks-blockquote"],
      ["Notes/Syntax.md", 45, 13, "MD060/table-column-style"],
      ["Notes/Syntax.md", 62, null, "MD024/no-duplicate-heading"],
    ],
  );
  assert.deepEqual(
    parseOutput(REAL_RUMDL, "rumdl").map((p) => [p.line, p.column, p.rule, p.message]),
    [
      [6, 1, "MD071", "Missing blank line after frontmatter"],
      [17, 28, "MD059", "Link text should be descriptive"],
      [47, 1, "MD040", "Code block (```) missing language"],
    ],
  );
});

test("lint: a pattern of one's own, with named groups", () => {
  const re = customPattern("^(?<path>[^:]+):(?<line>\\d+):(?<column>\\d+) (?<rule>\\w+) (?<message>.*)$");
  assert.ok(re instanceof RegExp);
  assert.deepEqual(parseOutput("Notes/a.md:4:2 W001 Say it plainly", "other", re), [{ path: "Notes/a.md", line: 4, column: 2, rule: "W001", message: "Say it plainly" }]);
  assert.match(customPattern("(?<path>.*):(?<line>\\d+)") as string, /group named message/);
  assert.match(customPattern("(") as string, /not a regular expression/);
});

test("lint: what a run says, rule links, failures", () => {
  assert.deepEqual(lintNotice({ code: 0, output: "" }, "a.md", 0, 0), { text: "No lint problems in a.md", kind: "info" });
  assert.deepEqual(lintNotice({ code: 1, output: "x" }, "a.md", 2, 2), { text: "2 lint problems in a.md", kind: "warn" });
  assert.equal(lintNotice({ code: 1, output: "x" }, "a.md", 1, 1).text, "1 lint problem in a.md");
  // Problems it printed that could not be read.
  assert.match(lintNotice({ code: 1, output: "odd" }, "a.md", 0, 0).text, /could not read/);
  assert.deepEqual(lintNotice({ code: 2, output: "Error: Cannot find module\n  at x\n" }, "a.md", 0, 0), { text: "The linter failed (status 2): at x", kind: "error" });
  assert.equal(lintNotice({ code: 1, output: "x" }, "a.md", 1, 1, true).text, "Fixed what the linter could in a.md: 1 lint problem left");
  assert.equal(lintNotice({ code: 0, output: "" }, "a.md", 0, 0, true).text, "Fixed: no lint problems left in a.md");
  assert.ok(!linterFailed(0) && !linterFailed(1) && linterFailed(2) && linterFailed(null));
  assert.equal(ruleUrl("MD022/blanks-around-headings", "markdownlint-cli2"), "https://github.com/DavidAnson/markdownlint/blob/main/doc/md022.md");
  assert.equal(ruleUrl("MD037", "rumdl"), "https://rumdl.dev/md037/");
  assert.equal(ruleUrl("search-replace", "markdownlint-cli2"), null);
});

test("lint: next and previous wrap round", () => {
  const at = [10, 40, 90];
  assert.equal(stepTo(at, 0, 1), 0);
  assert.equal(stepTo(at, 10, 1), 1);
  assert.equal(stepTo(at, 95, 1), 0);
  assert.equal(stepTo(at, 40, -1), 0);
  assert.equal(stepTo(at, 5, -1), 2);
  assert.equal(stepTo([], 5, 1), -1);
});

const p = (line: number, column: number | null = null): Problem => ({ path: "a.md", line, column, rule: "MD022", message: "m" });

test("lint: marks go where the saved text had them, through edits made while it ran", () => {
  const doc = "---\ntitle: x\n---\n# A\ntext\n  ## B\n";
  let s = EditorState.create({ doc, extensions: [lintMarks] });
  assert.deepEqual(rangeOf(s.doc, p(4)), { from: 17, to: 20 });
  assert.deepEqual(rangeOf(s.doc, p(6)), { from: 28, to: 32 }, "from the first character that is not a space");
  assert.deepEqual(rangeOf(s.doc, p(5, 3)), { from: 23, to: 25 });
  assert.equal(rangeOf(s.doc, p(40)), null);
  s = s.update({ effects: runStarted.of(1) }).state;
  // Typed at the top while the linter ran: the marks move down with their lines.
  s = s.update({ changes: { from: 0, insert: "new line\n" } }).state;
  s = s.update({ effects: runFinished.of({ run: 1, problems: [p(4), p(6), p(99)] }) }).state;
  const marks = s.field(lintMarks).marks;
  assert.deepEqual(
    marks.map((m) => s.doc.sliceString(m.from, m.to)),
    ["# A", "## B"],
  );
  // Kept with their text as it is edited; a mark whose start is deleted goes.
  s = s.update({ changes: { from: s.doc.line(5).from, to: s.doc.line(6).from } }).state;
  assert.deepEqual(
    s.field(lintMarks).marks.map((m) => s.doc.sliceString(m.from, m.to)),
    ["## B"],
  );
  // A failed run leaves them; a run nobody started changes nothing; clearing takes them away.
  s = s.update({ effects: runStarted.of(2) }).state;
  s = s.update({ effects: runFinished.of({ run: 2, problems: null }) }).state;
  assert.equal(s.field(lintMarks).marks.length, 1);
  s = s.update({ effects: runFinished.of({ run: 7, problems: [] }) }).state;
  assert.equal(s.field(lintMarks).marks.length, 1);
  s = s.update({ effects: clearMarks.of(null) }).state;
  assert.equal(s.field(lintMarks).marks.length, 0);
  assert.equal(s.field(lintMarks).runs.size, 0);
});

test("terminal: path:line links to notes that exist", () => {
  const files = new Set(["Notes/About (draft).md", "Notes/Talk.md", "a.md"]);
  const has = (x: string) => files.has(x);
  // A path with spaces at the start of a line, as markdownlint-cli2 prints it.
  assert.deepEqual(fileLinks("Notes/About (draft).md:4 MD022/blanks-around-headings Headings…", has), [{ start: 0, end: 24, path: "Notes/About (draft).md", line: 4, column: null }]);
  assert.deepEqual(fileLinks("Notes/Talk.md:5:10: [MD037] Spaces", has), [{ start: 0, end: 18, path: "Notes/Talk.md", line: 5, column: 10 }]);
  // Inside a line, and `./`; files not in the vault are not links.
  assert.deepEqual(
    fileLinks("see ./a.md:3 and (Notes/Talk.md:2:1) and gone.md:1", has).map((l) => [l.path, l.line, l.start, l.end]),
    [
      ["a.md", 3, 4, 12],
      ["Notes/Talk.md", 2, 18, 35],
    ],
  );
  assert.deepEqual(fileLinks("Summary: 3 error(s)", has), []);
});
