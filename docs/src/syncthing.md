# Syncing with Syncthing

[Syncthing](https://syncthing.net) keeps a folder the same on several devices, directly between them. Ox does not sync by itself: Syncthing does, on each device. The **Syncthing** plugin shows how it is doing in Ox's status bar, has it send your changes at once, and resolves its conflict copies in the compare view. It works in the desktop app, in the app window or browser, and on [Android](android.md).

## Setting it up

With no vault open yet, the app's welcome screen does this for you: **Set up Syncthing…** asks for Syncthing's API key and address, lists the folders Syncthing keeps on this device and the vaults in them, and opens the one you pick with the plugin on. Syncthing must be running, with the folder shared to this device. With a vault open:

1. Share the vault's folder in Syncthing between your devices. On a phone, put it in shared storage ([Ox on Android](android.md#syncthing)).
2. Switch the plugin on: Settings → Plugins → **Syncthing**.
3. Tell Ox how to reach Syncthing on this device:
   - **On a computer**, usually nothing to do: Ox reads Syncthing's address and API key from Syncthing's own settings (`~/.local/state/syncthing/config.xml`, or `~/.config/syncthing/config.xml` for Syncthing before 1.27).
   - **On Android**, or if Syncthing's settings are elsewhere: in the plugin's options, paste the **API key** from Syncthing's web page (Actions → Settings → General → API Key), and set **Syncthing's address** if it is not `http://127.0.0.1:8384`. Syncthing on Android usually serves `https://127.0.0.1:8384`.

The status bar then says *Syncthing: up to date*, or what is wrong.

Ox finds the vault's folder in Syncthing by its path: the folder that is the vault, or the nearest one that holds it (a vault in `~/Sync/Notes/vault` with `~/Sync` shared works too). If that is not the one you mean, set **Folder ID** in the options to the folder's ID in Syncthing.

**The address and API key stay on this device.** The API key gives control of Syncthing, and the vault is copied to every device, so these two are never written into `.ox/config.toml`: on a computer they go in `~/.config/ox/device.toml`, on Android in the app's own storage. Put into `.ox/config.toml` by hand, they are ignored, with a warning. The plugin's switch, the folder ID and *Scan after each save* are in the vault, shared by your devices.

**What to leave out.** Add `.ox/index.sqlite*` and, with the [GitHub plugin](github.md#the-cache), `.ox/github` to the folder's ignore patterns (`.stignore`): each device keeps its own, and edits waiting in one device's `.ox/github` would be pushed again by another.

Syncthing's web page and API can use HTTPS with a certificate of Syncthing's own (on Android it does). Ox accepts that certificate for an address on the same device (`127.0.0.1`, `localhost`); for Syncthing on another computer, the certificate must be one your system trusts.

## The status bar

| It says | Meaning |
| --- | --- |
| Syncthing: up to date | This device has everything, and at least one other device is online |
| Syncthing: syncing, 3 left (1.2 MB) | Changes are coming in; how many files and how much is left |
| Syncthing: scanning | Syncthing is looking for changes in the folder |
| Syncthing: no devices online | Nothing to sync with right now; your changes go when a device comes online |
| Syncthing: not shared with a device | The folder is shared with no other device |
| Syncthing: paused | The folder is paused in Syncthing |
| Syncthing: error | The folder has a problem; hover for Syncthing's message |
| Syncthing: not set up | Ox did not find Syncthing's API key (see above) |
| Syncthing: not running | Nothing answers at Syncthing's address |
| Syncthing: wrong API key | Syncthing refused the key |
| Syncthing: vault not shared | No Syncthing folder holds the vault |
| … · 2 conflicts | Conflict copies to resolve (below) |
| … · 3 not synced | Files Syncthing could not sync; see its web page |

Conflicts and problems show in the warning colour. Hover the item for more: the folder, how many devices are online, and when the last scan after a save ran (or why it failed). Clicking it opens the conflicts when there are some, the plugin's options when something is wrong, and otherwise Syncthing's web page (`syncthing:open`).

On a phone, which has a bar of buttons instead of the status bar, the item is at the foot of the **Files** drawer, and a dot on **Files** says when it needs attention.

## Changes leave at once

Syncthing notices a change by watching the folder, about ten seconds after it happens, or at its next full scan, hourly. On Android, its watcher may not see changes made by other apps at all. So Ox asks Syncthing to scan each note it writes, moves or deletes, a moment after it does: what you type, but also notes changed by the agent, by Claude Code through MCP, or by ticking a task in a query. Writes close together go in one scan. Switch this off with **Scan after each save** in the options.

`syncthing:scan` asks Syncthing to scan the whole vault now, for changes made outside Ox.

## Conflict copies

When two devices change a note before they sync, Syncthing keeps both: the note, with one device's version, and a copy with the other's, named like `Meeting.sync-conflict-20261202-102644-EHZ6OV2.md`: the date and time it found the conflict, and a device's short ID.

While the plugin is on, conflict copies stay out of the file tree, search, the switcher, backlinks and queries (their tasks would otherwise show twice). The status bar counts them.

`syncthing:conflicts`, or a click on the status bar item, lists them; the one you pick opens beside its note in the compare view:

- **Left:** the note, which you can edit; with unsaved changes if it is open. **Right:** the copy.
- The arrows between them take a change from the copy into the note.
- **Keep the left side** (Ctrl+Enter) saves the note as it is on the left, and moves the copy to the vault's `.trash`.
- **Use the copy** makes the copy's version the note, and moves the copy to `.trash`.
- **Decide later** leaves both as they are.

On a phone, the compare view is one column: the note, with the copy's lines in red, and buttons on each change to keep the note's or use the copy's. A copy whose note was deleted offers to make the note again from it.

The resolved note and the removed copy go to Syncthing's scan like any other change, so your other devices get both.

## Options

| Option | Default | Kept | Meaning |
| --- | --- | --- | --- |
| Syncthing's address | `""` | On this device | Its web page and API. Empty: from Syncthing's settings on this computer, else `http://127.0.0.1:8384` |
| API key | `""` | On this device | From Syncthing's settings (Actions → Settings → General → API Key). Empty: read from Syncthing's settings on this computer |
| Folder ID | `""` | In the vault | The vault's folder in Syncthing. Empty: the folder whose path holds the vault |
| Scan after each save | on | In the vault | Ask Syncthing to scan each note a moment after Ox writes it |

## Commands

| Command | Does |
| --- | --- |
| `syncthing:scan` | Asks Syncthing to scan the vault now |
| `syncthing:conflicts` | Lists the conflict copies, to compare each with its note |
| `syncthing:open` | Opens Syncthing's web page; on Android, open the Syncthing app instead |
