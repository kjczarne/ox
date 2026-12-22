---
aliases:
  - Citations and Zotero
tags:
  - ox
  - proposals
  - citations
created: 2026-11-27
updated: 2026-12-22
status: implemented
---

# P2. Citations and Zotero

**Status: implemented** on 2026-11-28, and added to [the design document](../DESIGN_DOC.md) as OX-56–60.

- **Decisions** (2026-11-28):
  - **Library:** Zotero's own database, read from a copy (never the live file), with keys from Better BibTeX's database, then Zotero's Citation Key field. A `.bib` or CSL JSON file is read instead when one is set and exists. Reason: the Citations plugin's export file need not exist, and Better BibTeX did not answer in Zotero 10.0.8, so an export-only design could show nothing. Better BibTeX's database has keys for nearly every item.
  - **Default style:** APA.
  - **Zotero-running features** (local API, the Better BibTeX picker): not now: they need Zotero's local API switched on and Better BibTeX loaded.
  - **Bare `@key`:** not a citation; only bracketed citations count, as recommended.
  - **`[[@key]]` links are citations too.** Notes often cite by linking to the literature note, `[[@key]]` or `[[@key|alias]]`, rather than with Pandoc's `[@key]`. A link whose key is in the library shows as a citation, completes from the library, creates its literature note from the template when followed, and exports as a citation; it stays a link for backlinks and renames. `[@key]` works as proposed.
- **Different from the plan:**
  - The core reads Zotero's database (see the decision above) instead of a Better BibTeX export; the export file is still read when it exists. A library of about a thousand references is read in about 50 ms.
  - Keys: Better BibTeX's database first, then Zotero's Citation Key field, then a key made by Better BibTeX's default formula for items with neither. A work in both the personal and a group library is cited from the personal one.
  - hayagriva renders both kinds of library (CSL JSON items, and BibLaTeX entries). It has no per-item prefix or suffix, so Ox renders such citations item by item and joins them with the style's delimiter. Its HTML output does not escape text, so Ox writes the HTML itself. One fix for hayagriva 0.10: it writes "(2023,)" for a date with only a year.
  - There is no separate "Cited in" list: a citation is a link to the literature note, so citing notes are among its linked mentions, with the citation highlighted.
  - Ctrl+click on a citation opens a new tab, as everywhere in Ox; Zotero is a button on the hover card and `citations:open-in-zotero`, not Ctrl+click.
  - Markdown exports write CSL JSON (which Pandoc and Quarto read) beside the export rather than a `.bib` file, since a Zotero library has no `.bib` to copy.
  - The plugin API gained `registerCompletionSource` (CodeMirror allows one completion list per editor) and `registerLinkHandler` (to make a literature note when a link to one is followed).

## 2.1 Today

The usual Obsidian set-up for citations, which Ox must work with:

- Zotero with Better BibTeX exports a BibLaTeX file (`.bib`) that Obsidian's Citations plugin reads.
- Literature notes, one per reference and named `@citekey`, are made from a template with `{{authorString}}`, `{{year}}`, `{{DOI}}`, `{{zoteroSelectURI}}` and similar.
- Citations are written in Pandoc's syntax, `[@citekey]`; the Citations plugin's alternative form is `@citekey`.
- The Zotero Integration plugin adds formatted citation and bibliography styles and annotation import.

Ox shows `[@key]` as plain text. Nothing links a citation to its literature note or to Zotero, and exports keep `[@key]` as written.

## 2.2 Proposal

Keep Zotero and Better BibTeX; keep Pandoc's citation syntax. Ox reads the library and makes citations first-class. No migration needed. A plain `.bib` file with PDFs in a folder would also work with the same design, should Zotero ever go.

**Library.** The core reads the Better BibTeX export, set in `.ox/config.toml` and taken from the Citations plugin's settings the first time:

```toml
[citations]
library = "~/Zotero/My Library.bib"   # BibLaTeX, BibTeX or CSL JSON
notes_folder = "References"
note_name = "@{{citekey}}"
note_template = "Templates/Literature Note"
style = "apa"                         # a CSL style name or a .csl file
```

Better BibTeX rewrites the file when the library changes; Ox watches it and re-reads it. Zotero need not be running. Parsing: [hayagriva](https://github.com/typst/hayagriva) (Typst's bibliography crate) reads BibLaTeX and renders CSL styles. Check that its BibLaTeX import covers a real Better BibTeX export before committing to it; the `biblatex` crate is the fallback for parsing.

**In the editor:**

- Typing `[@` suggests references, matching author, title, year and key, and inserts `[@key]`. Multiple keys and locators follow Pandoc: `[@smith2020, p. 12; @doe2021]`.
- Live preview shows a citation as "(Smith 2020)" (in the chosen style's short form), with the full reference, the abstract and links (DOI, Zotero, the literature note) on hover.
- Clicking a citation opens its literature note, `@key` in the notes folder; Ctrl+click opens the item in Zotero (`zotero://select/items/@key`).
- A citation whose key is not in the library is underlined as a problem, like a schema problem.

**Literature notes.** "Open literature note" (`citations:open-note`) opens the literature note, creating it from the literature-note template with the same variables the Citations plugin fills (`{{citekey}}`, `{{title}}`, `{{authorString}}`, `{{year}}`, `{{DOI}}`, `{{abstract}}`, `{{zoteroSelectURI}}`, `{{URL}}`…), so existing notes and the template keep working.

**Connections.** The index records which notes cite which keys:

- a "Cited in" list in the Backlinks panel of a literature note;
- citations as edges in the local graph;
- `query` support, e.g. `LIST FROM [[@smith2020]]` for notes citing it.

**Export.** HTML and PDF exports turn citations into formatted in-text citations and add a bibliography at the end (or at a `[bibliography]` marker), in the configured CSL style. Markdown exports keep `[@key]` and can write a matching `.bib` file next to the export, so Pandoc or Quarto can take over.

**Agents.** Two MCP tools, also available to the agent chat: `find_reference` (search the library) and `get_reference` (one item's metadata, abstract and literature note), so an agent can cite by key instead of inventing references.

**Later, with Zotero running** (optional; needs verifying against current Zotero and Better BibTeX):

- Zotero 7's local API (`http://localhost:23119/api/`, read-only, switched on in Zotero's settings) for collections, notes and PDF annotations, to import highlights into a literature note.
- Better BibTeX's picker (`http://localhost:23119/better-bibtex/cayw?format=pandoc`) to choose citations in Zotero's own search window.

## 2.3 Steps

1. Core: read the library with hayagriva, watch the file, index citations in notes (a `[@` scanner in `parse.rs`, skipping code as other scanners do).
2. Editor: completion, the live-preview widget and hover card, click to open, the unknown-key problem.
3. Literature notes from the template; the "Cited in" list; citation edges in the graph.
4. Export: formatted citations and the bibliography in `export.rs`; `.bib` beside Markdown exports.
5. MCP tools; the guide page.

Steps 1–3 take about 3–4 days, steps 4–5 about 2 days, and the Zotero local API features about 2 days more.

## 2.4 Decisions

- The default citation style (APA, Nature, IEEE, Chicago author-date, or a `.csl` file).
- Whether to build the Zotero-running features at all, or stay with the exported file.
- Whether `@key` without brackets (the Citations plugin's alternative form) should also count as a citation. It is Pandoc syntax too, but it can clash with e-mail addresses and mentions; recommended only inside brackets.

## 2.5 Risks

- BibLaTeX from Better BibTeX can use fields and LaTeX markup that a parser renders imperfectly; test on the real export.
- A large library (thousands of items) must not slow startup: parse in the background and index keys for completion.
