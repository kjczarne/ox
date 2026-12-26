# Plugins of your own

Besides the plugins built into Ox, a vault can have plugins of its own: ones you write, have an agent write, or get from someone else. They follow an open format, [the plugin standard](plugin-standard.md).

**A plugin runs with full access.** It can read and change every note, send them anywhere, and run programs on the computer. Ox does not limit it, and nobody has reviewed it: you allow it at your own responsibility.

## Installing one

1. Copy the plugin's folder into the vault, as `.ox/extensions/<its id>/`.
2. In Ox, open **Settings → Plugins**. Under **From this vault**, read what the plugin says it does and uses.
3. Click **Allow with full access**.

It starts at once. Its switch and its options are where the built-in plugins' are, and its commands are in the palette.

- **Each device asks for itself.** The vault may go to other computers and to a phone, and the plugin with it, but it runs only where you have allowed it. What you allowed is recorded outside the vault, in `extensions.json` in Ox's settings folder.
- **A changed plugin stops.** Ox keeps a hash of the files that run. If one of them changes, by an update or by any program, the plugin is marked *Changed* and does not run until you allow it again.
- **Stop allowing** stops it on this device and leaves its folder. To remove a plugin altogether, delete the folder.

## When something goes wrong

- A plugin that fails to start shows its error in Settings, and Ox runs without it.
- If a plugin stops Ox itself from working, start Ox without any: `ox --no-extensions`, `ox serve --no-extensions` or `ox-desktop --no-extensions`.
- If Ox did not finish starting, it holds the vault's plugins back at the next start and says so. This is the way back on a phone. Turn off or stop allowing the one at fault, then click **Start them**.

## Writing one

```sh
ox plugin new word-goal          # makes a folder with a plugin that works
ox plugin dev word-goal --open   # runs Ox on a scratch vault with it, reloading at each change
ox plugin check word-goal        # finds mistakes, without running it
```

Then copy the folder to a vault. [The plugin standard](plugin-standard.md) describes the files and everything a plugin can do. Two examples are in the repository, in `examples/plugins/`.

`ox plugin dev` runs the plugin with full access for as long as the command runs, without asking in Settings. Add `--vault` to try it on a vault of yours.

## Having an agent write one

Ox comes with a skill, a folder of instructions in the Agent Skills format, that teaches a coding agent to write plugins:

```sh
ox plugin skill .claude/skills   # Claude Code; give the folder your agent reads skills from
```

This writes `ox-plugin/` there. Then ask the agent for the plugin you want. The skill tells it to check and try the plugin, to say what the plugin touches, and to leave allowing it to you.

Run the command again after updating Ox; `--force` writes over the older version.
