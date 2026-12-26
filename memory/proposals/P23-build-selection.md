---
aliases:
  - Ox build selection
  - Ox lighter builds
tags:
  - ox
  - proposals
  - plugins
  - build
created: 2026-12-26
updated: 2026-12-26
status: implemented
---

# P23. Choosing the Plugins a Build Holds

[P23](P23-build-selection.md). Proposed on 2026-12-26, from the user's request: choose which plugins `make desktop` compiles in and which it leaves out altogether, for a lighter Ox where some of them will never be used.

Agreed on 2026-12-26 with the answers in [Decisions](#4-decisions), and built the same day on the branch `proposals-22-23`, as OX-202 to OX-206 in the design doc. Section 6 says what turned out differently from the plan.

It shares the plugin manifest with [P22](P22-plugin-standard.md).

## 1. Today

- **Every build holds every plugin.** `ui/src/main.tsx` imports all 24. Switching one off in Settings takes away its features, but its code is still in the program and loaded.
- **The core has one switch,** the Cargo feature `desktop` (the terminal, Jupyter kernels, opening other apps), which Android builds leave off. `features()` tells the UI what is there, and `term_none.rs` stands in for the terminal. This is the pattern to extend.
- **Plugins depend on each other in code:**

| Plugin | Uses | Without it |
| --- | --- | --- |
| Lint | Send to; Terminal for reports on folders | Cannot work without Send to |
| Quarto | Send to to render; Terminal to preview | Its tabsets and shortcodes still work |
| 3DMD | Agent, to draft a question | The rest works |
| Export | 3DMD, for the depth exported | Exports the whole note |
| Kanban, GitHub, Team, Deadline timeline, Calendar, Reminders | Each other's date, people and board helpers | Mostly plain helper functions |

- **Ox itself uses some plugins' code:** the task editor draws the timeline plugin's task graph, `bridge.ts` uses Send to's approval, and `main.tsx` the inbox's capture window.

### Where the weight is

Measured on version 1.12.0, a Linux release build:

| Part | Size | Note |
| --- | --- | --- |
| `ox-desktop` | 70.7 MB | 55.6 MB once stripped of symbols |
| The built UI | 15.3 MB | 4.7 MB compressed with Brotli |
| All 24 plugins' own UI code | 0.7 MB before minifying | The largest, the timeline, is under 0.1 MB |
| Plotly, for notebook outputs | 4.6 MB (1.2 MB compressed) | Loaded when first needed |
| Mermaid and its layout libraries | 5.3 MB | Loaded when first needed; not a plugin |
| `jsonschema` | 4.1 MB of compiled code | The core uses it with its default features, which bring in an HTTP client (`reqwest`) that nothing else in Ox uses. `ox-logbook` turns them off |

So **leaving out a plugin's UI code alone saves almost nothing.** What makes a build lighter is leaving out the libraries behind it. The two largest savings found need no choice of plugins at all: stripping symbols, and `jsonschema` without its HTTP client.

## 2. Proposal

### 2.1 Lighter for everyone

- `strip = true` in both release profiles: 15 MB less. Backtraces of a crash lose function names, so `make desktop STRIP=none` keeps the symbols.
- `jsonschema` with `default-features = false` in `ox-core`, after a test that no schema Ox reads needs one fetched from the network.

### 2.2 Choosing

```sh
make desktop                                # everything, as now
make desktop WITHOUT="github team syncthing"
make desktop ONLY="templates calendar export"
make plugins                                # lists the plugins: what each needs and brings
```

- The same choice kept for every build goes in `ox-build.toml` at the root of the repository (`without = ["github", "team"]`). Git ignores it, and `ox-build.example.toml` shows the form. The command line wins over the file.
- `make ox` and `make android` take the same variables.
- An unknown name stops the build and lists the known ones. So does leaving out a plugin that another needs: "lint needs sendto: leave out both, or neither".
- The build ends by saying what it left out and the size of the program.

### 2.3 How it works

- **A manifest for each built-in plugin,** `ui/src/plugins/<id>/plugin.json`, in P22's form: ID, name, description, settings and views. Two fields are for built-in plugins only: `requires` (other plugins) and `cargo` (the core's features it needs). `make plugins`, the build and Settings read these.
- **The UI:** a small Vite plugin makes the module that imports and registers the chosen plugins, in place of the list in `main.tsx`. What nothing imports is not in the bundle.
- **Untying the plugins:** helpers that several use (dates, people, the task graph, the approval dialog) move to `ui/src/shared/`. Optional uses, such as 3DMD's of the Agent, go through a lookup by plugin ID that returns nothing when the plugin is absent.
- **The core:** a Cargo feature for each plugin with real weight behind it, all on by default, each with a stand-in as `term_none.rs` is:

| Feature | Leaves out |
| --- | --- |
| `terminal` | The pseudo-terminal |
| `kernels` | The Jupyter client; notebooks still open with their saved outputs |
| `git` | libgit2 and the Git code |
| `github`, `syncthing` | Their clients |
| `citations` | The citation formatter and its styles |
| `harnesses` | Outside agents over ACP |
| `sheets` | The spreadsheet reader for the Logbook's plate import |

- **`plotly`** is left out with the Notebooks plugin. A saved chart then shows its image when the notebook has one, else a line saying what is missing.

- **Mermaid becomes a plugin** (`mermaid`, on by default) with settings of its own, instead of a renderer built into Ox. It can then be switched off, configured and left out like any other. HTML exports with it off or absent keep the diagram's code.

### 2.4 What a lighter build must still do

- **Never harm a vault made with a full build.** Settings of absent plugins stay in `.ox/config.toml` untouched. A tab of an absent plugin stays in the workspace and says "The Team plugin is not in this build". Boards and databases open as text.
- **The Logbook's rules always stay.** Sealed entries are protected by the core with the plugin off (OX-139–165), and a build without that protection could break them. Only the Logbook's interface can be left out.
- **Say what is missing.** Settings → Plugins lists absent plugins under *Not in this build*. `features()` and `ox-desktop --version` name them, so a problem report shows the build.

## 3. Steps

Effort is an agent's working time, builds and test runs included, and is a rough estimate; it leaves out the user's reviews.

| # | Step | Effort |
| --- | --- | --- |
| 1 | Strip symbols, `jsonschema` without HTTP, and measure again | 10 min |
| 2 | Manifests for the 24 plugins, `make plugins`, the generated module | 15 min |
| 3 | Untying the plugins, and Ox from them | 20 min |
| 4 | `ONLY`, `WITHOUT`, `ox-build.toml`; absent plugins in Settings, tabs and workspaces | 15 min |
| 5 | The core's features and stand-ins | 25 min |
| 6 | `make check-builds`: each plugin left out alone, and none at all; end-to-end checks on the smallest build; the guide | 30 min |

About two hours. Step 1 stands alone. After step 4 the choice works; step 5 is where most of its saving comes from, and it is measured for each feature so that one that saves nothing is dropped.

## 4. Decisions

Taken by the user on 2026-12-26: 5 and 7 answered directly, the others the recommendations.

| # | Question | Decision |
| --- | --- | --- |
| 1 | Leave out only UI code, or the core's code and libraries too? | **Both.** The UI alone saves well under 1 MB, apart from Plotly |
| 2 | Do step 1 at once, for every build? | **Yes.** It is the largest saving known, and loses only names in backtraces |
| 3 | How is the choice made? | **`WITHOUT` and `ONLY`, and a file Git ignores** for a lasting choice. No menu |
| 4 | Ready-made sets, such as "writing only"? | **Not now.** `ONLY` does it, and a set would need a decision for each new plugin |
| 5 | Can Mermaid be left out, though it is not a plugin? | **Yes: it becomes a plugin of its own,** with its own settings. Without it, diagrams show as code |
| 6 | Which builds? | **`make desktop` first,** with `make ox` and `make android` by the same mechanism |
| 7 | P22 or P23 first? | **P23.** It is smaller and tries the manifest out |

## 5. Risks

- **Combinations.** 24 plugins make far too many builds to test. `make check-builds` covers each one left out alone and none at all; other mixes rely on the declared needs.
- **Hidden dependencies come back.** A new import between plugins would quietly pull one back into the bundle. A test reads the bundle's list of modules and fails when an absent plugin is in it.
- **Savings may disappoint.** Libraries are shared: the TLS code serves Git, GitHub, Syncthing and the agent alike, so it goes only when all of them do.
- **More conditions in the core.** Each feature adds a second path. They stay at module boundaries, as the terminal's does.

## 6. As built

- **Sizes, measured:** 50.7 MB with every plugin (from 70.7 MB): symbols, and the HTTP client `jsonschema` brought in. From there, Citations saves 7.6 MB, Notebooks 3.2, Git 1.6, Mermaid 1.4, the Logbook's interface 1.1 and the Terminal 0.3. With four plugins the program is 35.7 MB.
- **No features for GitHub, Syncthing or harnesses.** Their code in the core is about 0.2 MB, 0.05 MB and part of the agent's 0.3 MB, and the vault, the task sources and the agent use it in many places. As step 5 allowed, they were left alone: leaving those plugins out removes their interface, and their code in the core stays, unused.
- **Git:** only libgit2 can go. The code that runs the `git` program stays, as logbooks, authorship and people use it.
- **No `ui/src/shared/`.** Only a plugin's `index` matters: other modules (dates, models, the task graph) are bundled only where something imports them. Plugins reach each other through `pluginApi(id)`.
- **Mermaid's diagrams now follow Ox's theme** when it is switched. Before, a diagram kept the colours it was first drawn in.
- **Schemas** that refer to an address on the web no longer make Ox fetch it, and show as a problem instead.
- **A saved Plotly chart without the Notebooks plugin** says which plugin it needs; it does not fall back to a picture saved beside it.
- **The lightest build is tested** with six end-to-end checks of its own, not the whole suite.
