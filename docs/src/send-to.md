# Sending a note to a program

A note can keep the options for a program, such as Pandoc, in its frontmatter, under the program's name. **Send note to a program…** (`sendto:run`) runs that program on the note with those options, so the command lives with the note instead of in a code block you copy into a terminal.

```yaml
---
title: Quarterly review
pandoc:
  to: revealjs
  standalone: true
  slide-level: 2
  V:
    theme: white
    progress: true
  output: "${this.stem}.html"
  css: presentation-theme.css
  template: presentation-template.html
---
```

Sending this note, `Quarterly review.md`, to Pandoc runs this command in the note's folder:

```sh
pandoc --to revealjs --standalone --slide-level 2 -V theme=white -V progress=true \
  --output 'Quarterly review.html' --css presentation-theme.css \
  --template presentation-template.html 'Quarterly review.md'
```

The program reads the note as it is, frontmatter included, so Pandoc takes the title from it and keeps its own syntax (fenced divs, `{.class}` attributes). Obsidian's `[[links]]` and `![[embeds]]` reach it as written; for those, [export](export.md) the note first. The plugin saves the note before the program runs.

## Options

Each key under the program's name is one of its command-line options, in the order you write them:

| In the frontmatter | On the command line |
| --- | --- |
| `to: revealjs` | `--to revealjs` (a key longer than one letter gets `--`) |
| `V: …`, `o: out.html` | `-V …`, `-o out.html` (a one-letter key gets `-`) |
| `standalone: true` | `--standalone` |
| `toc: false`, `toc:` (empty) | Nothing |
| `css: [a.css, b.css]` | `--css a.css --css b.css` |
| `V: {theme: white, progress: true}` | `-V theme=white -V progress=true` |
| `M: {draft:}` | `-M draft` |
| `"--pdf-engine=xelatex": true` | `--pdf-engine=xelatex` (a key that starts with `-` is used as written) |

After the options comes the note's file name. Lists and mappings go one level deep; deeper nesting is an error. `pandoc: true` (or `pandoc: {}`) runs the program with no options.

## Variables

Values can use these variables:

| Variable | Gives, for `Talks/Quarterly review.md` |
| --- | --- |
| `${this.stem}` | `Quarterly review` |
| `${this.name}` | `Quarterly review.md` |
| `${this.ext}` | `md` |
| `${this.path}` | `Talks/Quarterly review.md` |
| `${this.folder}` | `Talks` |
| `${vault}` | The vault's folder, such as `/home/you/notes` |
| `${today}` | Today's date, such as `2026-12-08` |
| `${this.title}`, `${this.author}`… | That key's value in the note's frontmatter |

Write `$${` for a literal `${`. A value that starts with `~/` starts in your home folder: `output: "~/exports/${this.stem}.html"` keeps the output out of the vault. Paths that do not start with `/` or `~/` are taken from the note's folder.

## Which programs may run

Only the programs listed in the **Send to** plugin's options run. Pandoc is listed to start with. Add others in Settings → Plugin options → Send to, one per line, or in `.ox/config.toml`:

```toml
[plugins.sendto]
allowed = "pandoc\nmarp"
allow_all = false
```

**Allow all programs** lets any frontmatter key that holds options name a program on your `PATH`.

A program that needs more than its name gets a table of its own, which also allows it:

```toml
[plugins.sendto.programs.quarto]
command = "/opt/quarto/bin/quarto"   # what to run; default: the name
args = ["render"]                    # before the options
timeout = 600                        # seconds, from the app and agents; default 300
```

With this table, `quarto: {to: revealjs}` runs `/opt/quarto/bin/quarto render --to revealjs Note.md`. While the [Quarto plugin](quarto.md#rendering-and-previewing) is on, Quarto needs no table: it is allowed, runs as `quarto render`, and needs no `quarto:` key, since Quarto reads the frontmatter itself. If the app says a program is not installed but your terminal finds it, the app has a different `PATH`: set `command` to the program's full path.

## Asking first

An option can run code: Pandoc's `filter` and `lua-filter` options run programs, and a shared folder may hold notes someone else wrote. So the first time this device sends a note to a program, Ox shows the whole command line and the folder it runs in. **Run** (Enter) runs it; **Don't run** (Escape) does not. After that, the same command line runs straight away. If the note's options for that program change, or the note is renamed, Ox asks again. Changing the note's text does not.

Ox does not look inside the files an option names. If a Lua filter changes, the command line stays the same, so Ox does not ask again.

This device's answers are kept in `.ox/sendto.json`, which Git never commits.

## After it runs

A notice says how it went:

- **pandoc wrote Talks/Quarterly review.html**, with **Open**, which opens the file in your browser or other app. Ox knows the file from the `output` (or `o`) option.
- **pandoc failed (status 64): …**, with the last line of the program's errors.

**Output** shows everything the program printed. A program from the app or an agent has 5 minutes to finish (its `timeout`); after that, it and the programs it started are stopped.

With options for more than one program in a note, the command asks which one to run.

## From the command line

```sh
ox send-to pandoc "Quarterly review" -v ~/notes
ox send-to pandoc "Quarterly review" --dry-run          # print the command line only
ox send-to pandoc "Quarterly review" -- --slide-level=3 # more arguments, before the note
```

The same programs are allowed, but nothing is asked first: you typed the command. The program prints to your terminal, and `ox` exits with its status. See [Command line](cli.md#sending-a-note-to-a-program).

## Agents

Agents get the MCP tool `send_to`, which takes the note and the program. A command line this device has already approved runs straight away. A new or changed one is shown to you in Ox, naming the agent, and runs only if you choose **Run**. If Ox is not open, the agent is told to ask you to run it once yourself. See [Claude Code and MCP](mcp.md).

## Where it works

The desktop app, and Ox in a browser or app window (`ox serve`), where the program runs on the computer serving Ox. Not on Android, which runs no other programs. See [Where Ox runs](platforms.md).
