# Built-in plugins

A built-in plugin is part of Ox's repository and is compiled into it. It can import Ox's own modules and use the core, written in Rust. Choose one only when the user is working in that repository and the feature needs that: a new parser, an index, a program run with rules of its own.

1. **Read `AGENTS.md`** at the top of the repository. Its rules come before this page.
2. **A feature larger than a fix starts as a proposal,** a note in `memory/proposals/`. Write it, ask the user the open questions, and build nothing until they say to start.
3. **The plugin** is a folder in `ui/src/plugins/<id>/`:
   - `plugin.json`: its name, settings and views, and for the build what it `requires`, `uses`, and which `libraries` and core features (`cargo`) only it needs;
   - `index.ts` or `index.tsx`: `definePlugin(manifest, { activate })`;
   - `model.ts`: the logic without the page, tested in `ui/test/unit/`.
4. **Plugins never import each other's `index`.** Use `pluginApi(id)` and handle its absence, because any plugin can be left out of a build.
5. **Finish the work:** help text for each command in `ui/src/help.ts`, a check in `ui/test/e2e.mjs`, the guide in `docs/src/` with its table of platforms, and every suite that `AGENTS.md` lists, `make check-builds` among them.
6. **Names.** Outside plugins may not use a built-in plugin's names. Add new ones to the lists in `crates/ox-core/src/extensions.rs`; a test compares them.

The API is wider than an outside plugin's, and differs in places: a command carries its own title, a view and a panel are objects, and a status item may read signals. `ui/src/plugins.ts` has it.
