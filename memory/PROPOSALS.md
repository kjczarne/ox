---
aliases:
  - Ox proposals after M4
tags:
  - ox
  - proposals
created: 2026-11-27
updated: 2026-12-28
---

# Ox proposals

Features proposed after M4 and the first round of UI changes. Each proposal is a note of its own in [proposals/](proposals/), named by its number, `P<n>-<name>.md`. It says what exists today, what to build, the decisions, the effort and the risks. A proposal gets requirement IDs in [the design document](DESIGN_DOC.md) when it is built. Until 2026-12-22 the smaller proposals were sections of this note, and the larger ones notes beside it.

| # | Proposal | Effort | Open decisions |
| --- | --- | --- | --- |
| [P0](proposals/P0-notebooks.md) | Runnable notebooks: `.ipynb` files as notes, Jupyter kernels, and Markdown notes paired with an `.ipynb` of outputs. Its step 4, ipywidgets, became P4; its step 5 was built with P13 | built 2026-11-28 (steps 1–3) and 2026-12-08 (step 5) | — (now OX-115–121 in the design doc) |
| [P1](proposals/P1-templates.md) | A stronger template engine (MiniJinja) | built 2026-11-28; agents' tool built 2026-12-17 | — (now OX-52–55 and OX-175 in the design doc) |
| [P2](proposals/P2-citations.md) | Citations and Zotero | built 2026-11-28 | — (now OX-56–60 in the design doc) |
| [P3](proposals/P3-3dmd.md) | 3DMD (depth-tagged Markdown) | built 2026-11-28 | — (now OX-47–51 in the design doc) |
| [P4](proposals/P4-ipywidgets.md) | ipywidgets in notebooks | built 2026-12-01 | — (now OX-61–63 in the design doc) |
| [P5](proposals/P5-android.md) | Ox on Android | built 2026-12-01 | — (now OX-64–68 in the design doc) |
| [P6](proposals/P6-syncthing.md) | A Syncthing plugin | built 2026-12-02 | — (now OX-69–73 in the design doc) |
| [P7](proposals/P7-git.md) | A Git plugin | built 2026-12-02 | — (now OX-74–78 in the design doc) |
| [P8](proposals/P8-capture-and-review.md) | Quick capture and a review cycle | built 2026-12-07 | — (now OX-100–103 in the design doc) |
| [P9](proposals/P9-authorship.md) | Authorship and collaboration | built 2026-12-07 | — (now OX-96–99 in the design doc) |
| [P10](proposals/P10-comments.md) | Comments | built 2026-12-07; comments on code (step 7) built 2026-12-17 | — (now OX-104–108 and OX-173–174 in the design doc) |
| [P11](proposals/P11-git-repositories.md) | Git: chosen folders, several repositories, and a panel | built 2026-12-07 | — (now OX-92–95 in the design doc) |
| [P12](proposals/P12-send-to.md) | Send a note to a program (Pandoc options in the frontmatter) | built 2026-12-08 | — (now OX-110–114 in the design doc) |
| [P13](proposals/P13-quarto.md) | Quarto: `.qmd` notes, Quarto syntax in Markdown, rendering and running | 7–11 days; built 2026-12-08 | OX-122–127 (and P0's step 5, OX-119–121) |
| [P14](proposals/P14-team-tasks.md) | Team tasks: GitHub Projects and issue searches as task sources, edited both ways; assignees, estimates and people; capacity, a forecast and a Team tab | about 17 days; deferred 2026-12-17 (low priority); agreed 2026-12-18 and built the same day, as OX-176–186 | — (all taken: the recommendations, accepted on 2026-12-18) |
| [P15](proposals/P15-logbook.md) | The Logbook: Hydrox's ledger built into Ox. Folders of entities and sealed entries with strict schemas, kept with the editor or `ox` alone; the rules in Rust in a crate of their own (`ox-logbook`, with `ox-gate` for hooks and CI); one shared index; general features any vault can use (links by ID, links in the frontmatter, checks on save, sealed notes and locked keys) and a light plugin (commands, an entity's log, the results matrix); strictness from the folder; then a logbook shared through Git; accounts and signatures on Git alone documented for later | about 23 days (phase A), about 7 more (phase B); phase C a proposal of its own, deferred 2026-12-17; agreed 2026-12-14; built 2026-12-15 (phases A and B), as OX-139–165 | — (all taken on 2026-12-11 and 2026-12-14; the ingest log: signed commits and trusted timestamps, no central service) |
| [P16](proposals/P16-panels-in-tabs.md) | Panels in tabs: any sidebar panel (the Agent chat, the outline, the calendar…) moved into a pane as a tab that does not close, and back | about 1.5 days; built 2026-12-11 | — (now OX-128–131 in the design doc) |
| [P17](proposals/P17-markdown-lint.md) | A Markdown linter: a command-line linter (markdownlint-cli2, rumdl) run through Send to, its problems marked on the note, or a folder's in a terminal | about 2.75 days | Implemented 2026-12-11: OX-134 to OX-138; step 1, the linters on real notes, done 2026-12-17 |
| [P18](proposals/P18-agent-harnesses.md) | The Agent panel: turns that end with a reason instead of stalling, conversations kept in `.ox/chats/`, a small model menu below the box, and harnesses (Hermes, Claude Code, OpenCode, any ACP agent) behind the same panel over the Agent Client Protocol | about 10.75 days | Implemented 2026-12-15: OX-166 to OX-172 |
| [P19](proposals/P19-planner.md) | Microsoft Planner as a second source of tasks beside GitHub, in one Team tab, timeline and query language: basic plans over Microsoft Graph, signed in with an app registration of the user's own, progress as status, estimates kept on Ox's side, and the source queue made common to both | about 9.5 days; **shelved on 2026-12-22: not to be built until further notice** | Four taken on 2026-12-21 (basic plans, the user's own app registration, estimates on Ox's side, status from progress); the rest have recommendations |
| [P20](proposals/P20-task-dependencies.md) | Task dependencies: help writing them (suggestions, commands, the task editor's Waits for and Blocks), checks for unknown and shared IDs and loops, the Tasks plugin's `is blocked` and `is blocking`, waiting tasks pushed along when a task moves later, the forecast across people, a critical path, and a task graph in the task editor (with Back and Forward) and in the Deadlines tab | about 16 days; agreed and built 2026-12-22 | — (all taken on 2026-12-22; now OX-189–196 in the design doc) |
| [P21](proposals/P21-agent-note-access.md) | Notes-only conversations: an agent that sees only the notes you give it. Their text goes with the question, Ox's tools reach only them, and a harness runs in a folder of its own, in a bubblewrap sandbox that hides the vault, with an MCP token of the conversation's own | about 5.25 days; agreed and built 2026-12-23 | — (all taken on 2026-12-23; now OX-198–201 in the design doc) |
| [P22](proposals/P22-plugin-standard.md) | An open standard for plugins (a manifest, a small versioned API), a loader that runs outside plugins from `.ox/extensions/` with full access once allowed on the device, `ox plugin` commands for authors, and an Agent Skill for writing plugins | a little over 2 hours of an agent's time; agreed and built 2026-12-26 | — (all taken on 2026-12-26; now OX-207–211 in the design doc) |
| [P23](proposals/P23-build-selection.md) | Choosing the plugins a build holds: `make desktop WITHOUT="…"` or `ONLY="…"`, down to the core's libraries, and two savings for every build | agreed and built 2026-12-26 | — (all taken on 2026-12-26; now OX-202–206 in the design doc) |
| [P24](proposals/P24-flashcards.md) | Flashcards: cards written in Quarto's syntax (divs, cloze spans, definition lists), reviewed with FSRS in a tab and on Android, with progress in `.ox/flashcards/` only; and Refinery rewritten in Rust to convert Anki packages to these cards and back | about 2.75 hours of an agent's time, one of them for Refinery; built 2026-12-28 | — (now OX-228–237 in the design doc) |
| [P25](proposals/P25-calendar.md) | A full calendar: events as list items, notes or sections of a note (Full Calendar's and Day Planner's formats), times on tasks, day, 3-day, 5-day and week views beside the month in the Deadlines tab, and moving, resizing and making items by dragging or by keys; from Org mode, late work carried to today, a list by day, typed times and a calendar block; the day's meetings as headings in a new daily note, from its template; then read-only calendars from Outlook or Google (phase B) | about two hours and 25 minutes of an agent's time, and 25 minutes for phase B; phase A built 2026-12-27, phase B 2026-12-29 | — (now OX-216–227 and OX-238–243 in the design doc) |
| [P26](proposals/P26-section-metadata.md) | Metadata on sections: a `meta` block of YAML under a heading is that section's frontmatter, with completion, checks and schemas; first used for meeting notes in daily notes as calendar events (P25) | about 35 minutes of an agent's time; built 2026-12-27 | — (now OX-213–215 in the design doc) |

## History

- **P1 to P7:** P1 to P5 were proposed on 2026-11-27 and 2026-11-28, and P6 and P7 on 2026-12-01. P4 was shelved from the notebooks plan (P0) on 2026-11-28. P1 to P3 were built on 2026-11-28, P4 and P5 on 2026-12-01, and P6 and P7 on 2026-12-02.
- **P8 to P11:** P8 to P10 were added on 2026-12-06, with their main decisions taken the same day; P9 was to be built before P10. P11 was added, agreed and built on 2026-12-07, and P9, P8 and P10 were built the same day. P10's comments on notebook code cells followed on 2026-12-17.
- **P12 and P13** were added, agreed and built on 2026-12-08.
- **P14,** team tasks, was proposed on 2026-12-08 with four of its decisions taken that day. It was built on 2026-12-28 with the recommendations for the rest (OX-228 to OX-237), and Refinery with it. On 2026-12-17 it was deferred as low priority. On 2026-12-18 the rest of its decisions were taken (the recommendations), and it was built (OX-176 to OX-186).
- **P15** was proposed on 2026-12-09 as building Hydrox with Ox as its editor, and revised on 2026-12-11 and 2026-12-14. On 2026-12-14 the border between the two was dropped: Hydrox's ideas were to be built into Ox as the Logbook (one command line, the rules in a crate of their own, strictness from the folder, an audit trail of signed commits and trusted timestamps on Git alone). With every decision taken it was agreed. Phases A and B were built on 2026-12-15, and phase C was deferred on 2026-12-17.
- **P16,** moving a sidebar panel into a tab, was proposed, agreed and built on 2026-12-11.
- **P17,** a Markdown linter run through Send to, was proposed, agreed and built on 2026-12-11 (OX-134 to OX-138). Its first step, trying the linters on real notes, followed on 2026-12-17.
- **P18,** the Agent panel's stalls, history and model menu, and harnesses such as Hermes and Claude Code over ACP, was proposed, agreed and built on 2026-12-15 (OX-166 to OX-172).
- **P19,** Microsoft Planner as a second source of tasks, was proposed on 2026-12-21 with four of its decisions taken that day. On 2026-12-22 it was shelved: it is not to be built until further notice.
- **P20,** task dependencies and a task graph, was proposed on 2026-12-22, agreed the same day with the user's answers to its decisions, and built (OX-189 to OX-196).
- **P21,** notes-only conversations for the Agent panel (file access control for harnesses), was proposed on 2026-12-23, agreed the same day with the recommendations for each of its decisions, and built (OX-198 to OX-201).
- **P22 and P23,** an open standard for plugins with a skill for agents, and choosing the plugins a build holds, were proposed and agreed on 2026-12-26, and P23 was built the same day (OX-202 to OX-206), then P22 (OX-207 to OX-211). They share a plugin manifest. Outside plugins get full access, at the user's own responsibility, instead of the sandbox first proposed.
- **P24,** flashcards in Ox and a converter for Anki's packages, was proposed on 2026-12-27, with four of its decisions taken that day.
- **P25,** events and a full calendar in the Deadlines tab, was proposed and agreed on 2026-12-27. The user changed how repeats are written: a line in a note, matched by title to the sections of the daily notes. Phase A was built the same day (OX-216 to OX-227), and phase B, calendars from elsewhere and `.ics` files, on 2026-12-29 (OX-238 to OX-243).
- **P26,** metadata on a note's sections, was proposed and agreed on 2026-12-27, so that meeting notes under a heading of a daily note can be events in P25's calendar. It was built the same day, first (OX-213 to OX-215).
