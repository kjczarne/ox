---
aliases:
  - A Syncthing plugin
tags:
  - ox
  - proposals
  - syncthing
created: 2026-12-01
updated: 2026-12-22
status: implemented
---

# P6. A Syncthing plugin

Proposed on 2026-12-01, from P5's decision on how the vault gets onto the phone ("Syncthing plugin + Git plugin should be supported. No official sync plugin yet"), and split from the Git plugin (P7) the same day. A simple plugin that makes Syncthing easier to use from the Ox window; Syncthing itself keeps doing the syncing.

**Status: implemented** on 2026-12-02, and added to [the design document](../DESIGN_DOC.md) as OX-69–73. Checked against Syncthing 2.1.7 (two instances syncing a scratch vault, over HTTP and over HTTPS with Syncthing's own certificate; with the sending side's watcher off, a note Ox saved reached the other side in about 2.5 seconds, and without the scan not within 10), in WebKitGTK, and on the Android 16 emulator (HTTPS to a stand-in on the phone's own address, the key kept in the app, a scan after a save, the status in the Files drawer, a conflict resolved by touch). Not yet with Syncthing-Fork on the user's phone. The guide page is `docs/src/syncthing.md`.

- **Decisions** (2026-12-02), taken from the recommendations below when the user asked for the plugin to be built:
  - **Scan after each save:** yes. Ox asks Syncthing to scan each note it writes, moves or deletes, a moment after the last write, rather than waiting for Syncthing's own watcher. A switch in the options turns it off.
  - **Conflict copies:** hidden from the file tree (and search, the switcher and queries), with a count in the status item.
- **Built:**
  - **The core** (`syncthing.rs`): the connection (the plugin's address and key, else Syncthing's `config.xml` on a computer), the REST calls, the vault's folder by path or ID, `syncthing.status`, `syncthing.scan`, `syncthing.conflicts` and `syncthing.open`, the scan queue fed by the vault's events, and conflict names. The vault knows its conflict copies whether indexed or not, and leaves them out of the index while the plugin is on.
  - **Settings per device everywhere** (`config::DEVICE_KEYS`): the address and API key go to the device folder on Android and to `~/.config/ox/device.toml` on a computer, never into `.ox/config.toml`.
  - **The UI**: the plugin (`ui/src/plugins/syncthing/`, its model tested in node), status items with a level, the status at the foot of the Files drawer on a phone, the compare dialog made general (`openCompareDialog`), with one column at phone width.
- **Different from the plan, or settled while building:**
  - **Nothing to set on a computer.** Syncthing's own `config.xml` gives its address and API key, so the plugin works as soon as it is switched on. Android keeps Syncthing-Fork's settings private, so the key is pasted there.
  - **A settings file for the computer.** The proposal put the key in P5's device folder, which only the Android app has. Where there is none, device keys go to `~/.config/ox/device.toml`; in `.ox/config.toml` they are ignored, with a warning.
  - **HTTPS.** Syncthing on Android serves its API over HTTPS with its own certificate, so the core's HTTP client gained TLS (rustls with ring, which now compiles for Android too). The certificate is accepted only on the device's own address. Syncthing answers plain HTTP on that port with a redirect, which a POST does not follow, so a scan retries over HTTPS.
  - **Conflict copies are hidden only while the plugin is on**; switched off, they are ordinary files again, as before. Rescans find them on Android.
  - **No device names on conflict copies.** With real Syncthing, the short ID in a copy's name is the device whose change won, not the one whose text the copy holds, so the list shows only when the conflict was found.
  - **The status item's click** opens the conflicts when there are some and the plugin's options when something is wrong; otherwise Syncthing's web page, as proposed.
  - **On a phone** there is no status bar: plugins' status items show at the foot of the Files drawer, and a mark on Files says when one asks for attention.
  - **Polling, not Syncthing's event stream:** the status is asked for every 8 seconds (2 while syncing), not while the window is hidden.
  - **Not done:** Syncthing on a Unix socket; opening the Syncthing app from Android (Ox has no opener for other apps there yet).

## 6.1 Today

- **Ox does not sync.** It reads a folder and notices changes other programs make to it: the watcher on the desktop, rescans on Android (P5). Whatever copies the folder between devices runs outside Ox.
- **Syncthing** runs as its own program on each device (Syncthing-Fork on Android) and serves a REST API on `127.0.0.1:8384`, guarded by an API key from its settings. Folder status (`/rest/db/status`), scans (`/rest/db/scan`), and events (`/rest/events`) are all there.
- **Pieces to build on:** the plugin API (commands, status bar items, settings), the compare view used for changes from disk, and the core's HTTP client (`ureq`, used for Ollama). Ox already hides dot folders such as `.stfolder` and `.stversions`.

## 6.2 Proposal

- **Settings:** Syncthing's address (default `http://127.0.0.1:8384`) and API key; the vault's Syncthing folder, found by matching its path.
- **A status bar item** for the vault's folder: up to date, syncing (with how much is left), paused, no devices connected, or the error. Clicking it opens Syncthing's own web page.
- **Changes leave at once:** after Ox saves a note, it asks Syncthing to scan that file, rather than waiting for Syncthing's next scan.
- **Conflicts:** Syncthing keeps both versions when two devices changed a file (`Note.sync-conflict-20261201-120000-ABCDEFG.md`). The plugin lists them (`syncthing:conflicts`), opens each beside its note in the compare view, and moves the copy to the trash once one version is kept or the two are merged. They stay out of search and the switcher.
- **Commands:** `syncthing:scan` (scan the vault now), `syncthing:conflicts`, `syncthing:open` (Syncthing's web page).
- The calls go through the core, so the same plugin works on the desktop and on Android.

## 6.3 Steps

1. Settings, the status item and scans after saves, with a stand-in for Syncthing's API in the tests. 1 day.
2. Conflict copies: listing, the compare view, cleaning up; a guide section and the parity table. 1 day.

## 6.4 Decisions

- **Scan after each save,** or leave it to Syncthing's own watcher (which on Android may not see Ox's changes). Recommended: scan after saves.
- **Conflict copies in the file tree:** hidden with a count in the status item (recommended), or shown, greyed, beside their notes.

## 6.5 Risks

- **The API key** is a secret: it belongs in the device's own settings (P5's device folder), not in the vault, which Syncthing copies everywhere.
- **Syncthing not running**, or a different port on Android: the status item must say so plainly rather than show errors.
