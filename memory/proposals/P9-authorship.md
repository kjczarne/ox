---
aliases:
  - Authorship and collaboration
tags:
  - ox
  - proposals
  - authorship
created: 2026-12-06
updated: 2026-12-22
status: implemented
---

# P9. Authorship and collaboration

Proposed on 2026-12-06, from the user's note: "Accounts and collaboration – this does not have to be done with a full authentication system being solved. One can rely on authorship tags which should seamlessly integrate with Git." Knowing who wrote what is also what comments need (P10), and agents now write into notes too.

**Status: implemented** (2026-12-07), as OX-96–99 in the [design document](../DESIGN_DOC.md); the guide page is `docs/src/authorship.md`. Its main decisions were taken on 2026-12-06 (9.4): authorship comes from Git only, and this is built before P10. The three left open were taken as recommended on 2026-12-07, when the user asked for P11, P9, P8 and P10 to be built in that order; the user may overrule them.

**Built**, with what turned out differently from the plan:

- **Identity** (`people.me`): the note's repository's Git settings, else the machine's `~/.gitconfig` read without a repository (so the vault need not be in Git), else the Git plugin's author settings. `.mailmap` is read at the vault's root and at each repository's top. Colours: `[people."Name"] color`, else one of eight hues picked from the name, stepped for each theme and checked for colour blindness with the dataviz validator; four of the light ones are under 3:1 against white, so the gutter puts the author's initials beside the colour and the name on hover.
- **History:** a picker of the note's commits (changes not committed yet at the top), each opening in the compare view, which gained a read-only mode (older on the left; one column on a phone) and Escape. **Go back to this version** writes the old text as a change. Renames are not followed.
- **Blame:** the core blames the last commit's version and sends its text; the editor matches it to the note now with the Myers line diff from `merge3.ts`, so unsaved edits are yours at once. The `git` program's porcelain has no trailers, so the co-authors are read with one more `git log --no-walk`. Added `git:line-history`, the keyboard's way to what a click on the gutter does.
- **Agents:** the agent's name comes from MCP's `initialize` (`clientInfo`): `ox mcp` passes it on in an `X-Ox-Agent` header, and a client of its own gets an `Mcp-Session-Id`. The agent chat records under its model's name. The trailer's address is made up, `<slug>@agents.invalid`, which `.mailmap` can map. The record (`.ox/agents.json`, a machine file, never committed) keeps the newest 1000 changes for 90 days; `agents:changes` lists it, with or without Git, and the Git panel marks the changed notes with the agent.
- **Live editing:** not built (decided).

## 9.1 Today

- **In Ox:**
  - **Who is writing:** Ox does not know.
  - **History:** the Git plugin (P7) commits, pulls and pushes, but Ox shows no history of a note.
  - **The Git identity:** commits carry the repository's or the machine's identity. On Android it comes from the plugin's **Author name** and **Author email**, kept on the device.
  - **Agents:** an agent writing through MCP (`write_note`) is not told apart from the person using Ox.
- **`authors:` is often taken:** literature notes use it for a paper's authors, and web clippings use `author:`.
- **Git's conventions to follow:**
  - `user.name` and `user.email` for who you are;
  - `.mailmap` for one person under several names;
  - `git log` and `git blame` for who wrote what;
  - `Co-authored-by:` trailers for work done together.

## 9.2 Proposal

No accounts and no logins. Who you are is your Git identity, and Git keeps the record. Ox shows it and adds the little Git cannot see.

- **Identity:**
  - **Your name and email** are Git's: the repository's or the machine's `git config` on a computer, and the Git plugin's author settings on Android. Where the vault is not in Git, see Decisions.
  - **People:** the vault's `.mailmap` joins one person's names. Optional colours per person, in `.ox/config.toml`, are for their comments and their lines.
- **History of a note** (`git:history`), from Git, through both of the Git plugin's backends:
  - its commits, newest first: who, when, the message;
  - each commit's changes in the compare view.
- **Who wrote each line** (`git:blame`), a toggle:
  - a narrow gutter, coloured by person, with the commit on hover;
  - lines not committed yet show as yours, on this device.
- **Nothing is written into notes.** Authorship comes from Git only: no `contributors:` list in the frontmatter (decided on 2026-12-06), and Ox never touches `authors:`.
- **Agents as authors:**
  - **Recorded:** a change an agent makes through MCP is noted with the agent's name, the note and the time, in the vault's `.ox/` folder.
  - **The next commit:**
    - names the agent in a `Co-authored-by:` trailer;
    - can list the notes the agent changed in its message.
- **Working together** is asynchronous, through a shared Git remote (or Syncthing, without history):
  - **Access:** the Git host decides who may read and write.
  - **Conflicts:** resolved in the compare view, as now.

## 9.3 Steps

1. Identity: from Git, or set in Ox; `.mailmap`; colours. 0.5 day.
2. A note's history and its diffs, from both backends. 1 day.
3. The blame gutter, both backends. 1 day.
4. Agents: the record of their changes, the trailer, the commit message. 1 day.
5. A guide page and the parity table. 0.5 day.

About 4 days in all.

## 9.4 Decisions

Taken on 2026-12-06:

| Question | Answer |
| --- | --- |
| Contributors in the note | None. Authorship comes from Git only: a note's history and who wrote each line. A `contributors:` list in the frontmatter would be much harder to keep tidy. |
| Order | Before P10: who wrote what has to be settled before comments can be built. |

Taken as recommended on 2026-12-07 (the user may overrule them):

| Question | Answer |
| --- | --- |
| Identity where the vault is not in Git | Git's own settings still name you: the repository's or the machine's `git config` on a computer, then the Git plugin's author settings (on Android). So comments can be signed without the vault in Git. |
| Agents | Named in a `Co-authored-by:` trailer of the next commit, with the notes each changed listed in its message. |
| Live editing together | Not in this proposal: it needs a server and changes how saves work. |

## 9.5 Risks

- **A vault not in Git** has no history of who wrote each line. Until it is, Ox can show only what it records itself: agents' changes.
- **Commits by device, not by person.** If one person commits for a whole vault (the Git plugin's automatic sync), Git credits them with everyone's work on that device. Each person needs their own device and identity, or the attribution is only as good as that.
- **Email addresses are personal.** Ox writes names into notes, never emails; emails stay in Git.
