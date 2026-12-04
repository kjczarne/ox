# Changes from outside Ox

Notes can change on disk while Ox has them open: Obsidian, Git, Syncthing, a script, or an agent writing through [MCP](mcp.md). Ox notices at once and keeps your work.

**A note without unsaved edits** reloads, keeping your cursor where it can. Anything you type while the new version is being read in is kept, and merged with it as below.

**A note with unsaved edits** is merged: Ox reads the new version and, if it changed different lines from the ones you are editing (with at least one line between), applies that change on top of your edits and tells you so. Your edits stay unsaved until the next autosave, which writes both. An agent can append to the daily note you are typing in without interrupting you.

**When both changed the same lines,** Ox cannot know which you want. The tab shows a banner:

- **Compare** opens both versions side by side: yours on the left, which you can edit, and the file on disk on the right. Differences are highlighted; the arrows between them copy a change from disk into your version. **Keep the left side** (or Ctrl+Enter) saves the result; **Use the disk version** discards your edits.
- **Keep my version** saves yours over the file on disk.
- **Reload from disk** discards your edits.

Until you choose, Ox does not save the note, so nothing is lost. `file:compare` opens the comparison for the active note at any time.

A note deleted on disk while open shows a banner too; saving it recreates the file.
