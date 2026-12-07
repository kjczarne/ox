# Who wrote what

Ox has no accounts and no logins. Who you are is your Git identity, and Git keeps the record of who wrote what. Ox shows that record, a note's history and who wrote each line, and adds what Git cannot see by itself: which changes an agent made.

Nothing about who wrote what is written into your notes. Ox never adds a `contributors:` list, and never touches `authors:` (which literature notes use for a paper's authors).

A note's history and who wrote each line need the note in a Git repository that the [Git plugin](git.md) syncs. The record of agents' changes works without Git.

## Who you are

Ox takes your name and email from Git's settings, as a commit would:

1. **The repository's own settings,** then **your machine's** (`git config user.name` and `user.email`, set with `git config --global` on a computer).
2. **The Git plugin's author settings** (*Author name* and *Author email*, kept on this device): on Android, or anywhere Git's settings name no one. A repository can have its own, in its options.

The vault need not be in Git for this: your machine's Git settings still name you.

## One person, several names

Commits made on different machines, or over the years, can name one person in several ways. A `.mailmap` file joins them, as Git's own `git log` does. Ox reads the one at the vault's root, and the one at the top of each repository:

```text
# Proper name and email, then the ones in commits
Jane Doe <jane@example.com> <jd@old-laptop.local>
Jane Doe <jane@example.com> jd <jdoe@work.example>
Claude <noreply@anthropic.com> <claude-code@agents.invalid>
```

The history, the line gutter and the Git panel show people as `.mailmap` names them.

## Colours

Each person has a colour for their lines (and later, their comments): one of eight, picked from their name, so it is the same in every note and on every device. The eight are stepped for the light and the dark theme, and checked for colour blindness; their initials and their name on hover say who it is too. To give someone a colour of their own, add it to `.ox/config.toml`, under the name `.mailmap` gives them:

```toml
[people."Jane Doe"]
color = "#2a9d8f"
```

## A note's history

`git:history` lists the active note's commits, newest first: the message, who made it, with whom (the commit's `Co-authored-by:` lines), and when. Changes not committed yet are at the top.

Pick a commit to see what it changed, in the compare view: the note before the commit on the left, after it on the right (on a phone, one column with the old lines in red). **Go back to this version** puts the note back as the commit left it, as a change you can commit or undo; **Back to the history** returns to the list. A changed note's history is also in its menu in the Git panel.

The history follows a note under its current name; a note renamed or moved to another repository starts a new history there.

## Who wrote each line

`git:blame` switches on a narrow gutter beside the note:

- a bar in the colour of the person who last changed each line, as the last commit has it;
- their initials where the author changes;
- the commit on hover: who, when, with whom, its message;
- lines changed since the last commit (saved or not) are **yours**, in your colour.

Click a line to see what its commit changed, or, for a line of yours, the note beside its last commit. `git:line-history` does the same for the line at the cursor, with the gutter on or off.

The gutter stays on in its tab, for each note you open there, until you run `git:blame` again. After a commit, a pull or a sync, Ox asks Git again.

## Agents

An agent that writes notes through [MCP](mcp.md), such as Claude Code, or the [agent chat](agent-chat.md), is not you. Ox records each note an agent changes, with the agent's name (as it gives it, such as `claude-code`, or the chat's model) and the time.

- **The next commit names it.** When the Git plugin commits a note an agent changed, the commit message lists the notes each agent changed, and a `Co-authored-by:` line names the agent:

  ```text
  vault backup: 2026-12-07 10:00

  claude-code changed:
  - Projects/Plan.md

  Co-authored-by: claude-code <claude-code@agents.invalid>
  ```

  The address is made up, in a domain that cannot exist, so that no one's mail is meant. Show it as something else with `.mailmap`. Git hosts show co-authors beside the commit, and the history and the gutter show them too. A message that names the agent already does not name it twice.
- **Until then**, the Git panel marks the changed notes with the agent's name, and `agents:changes` lists the notes agents changed, with when.

The record is this device's own, in `.ox/agents.json` (in the app's own folder on Android), and is never committed. A commit clears the record of the notes it took in. Without Git, changes are kept for 90 days.

## Working together

Working together is asynchronous, through a shared Git remote: each person commits as themselves on their own device, and pulls the others' commits. The Git host decides who may read and write. Conflicts are resolved in the compare view, as in [Syncing with Git](git.md#conflicts). Editing one note at the same moment as someone else is not supported.

If one device commits for several people (one shared login, say), Git credits that device's identity with everything it commits: each person needs their own device and identity for the record to be right.

## Commands

| Command | Does |
| --- | --- |
| `git:history` | The active note's commits; each one's change in the compare view |
| `git:blame` | Who wrote each line: the gutter on or off in this tab |
| `git:line-history` | What last changed the line at the cursor |
| `agents:changes` | The notes agents changed, not committed yet |
