# Install and run

Ox is built from source. You need:

- Rust 1.95 or newer (1.97 for the desktop and Android apps)
- Node 22.12 or newer
- Chrome or Chromium, for the app window

## Build

From the repository:

```sh
make                         # builds the UI and a release `ox` with the UI built in
target/release/ox ~/notes    # opens the vault in an app window
```

`ox VAULT` serves Ox on `127.0.0.1` (port 7700, or a free one) and opens it with `google-chrome --app` (or another Chromium, or your default browser). Copy `target/release/ox` somewhere on your `PATH` to run it as `ox`.

To serve without opening a window, for example to open it in a browser yourself:

```sh
ox serve ~/notes --port 7700
```

The address it prints includes an access token after `#token=`. Anyone without the token cannot connect.

## The desktop app

The desktop app runs the same editor in a native window (Tauri), with no browser involved. On Linux it needs the WebKitGTK development packages:

```sh
# Fedora
sudo dnf install webkit2gtk4.1-devel libsoup3-devel javascriptcoregtk4.1-devel gtk3-devel
# Debian, Ubuntu
sudo apt install libwebkit2gtk-4.1-dev

make desktop
desktop/target/release/ox-desktop ~/notes
```

Without a vault on its command line, the desktop app opens the vault it opened last, or asks you to choose a folder.

`ox-desktop --capture [VAULT]` opens only a small window that captures into the vault's inbox and closes, for a keyboard shortcut of the desktop's own; see [Capture and review](inbox.md#capturing).

The app window and the desktop app behave the same, with one difference: in a browser app window the browser keeps Ctrl+W, Ctrl+T and Ctrl+N for itself, so close tabs with `:q` or the palette there.

## A lighter build

`make desktop`, `make ox` and `make android` build every plugin. To leave out those you will never use, name them, or name the only ones to keep:

```sh
make plugins                                   # lists the plugins, and what each needs and brings
make desktop WITHOUT="github team"             # all but these
make desktop ONLY="templates calendar export"  # these alone
```

To make the same choice each time, copy `ox-build.example.toml` to `ox-build.toml`, which Git ignores. `WITHOUT` or `ONLY` on the command line is used in its place. A name Ox does not know stops the build, and so does leaving out a plugin that another cannot work without (Lint needs Send to).

What it saves in the desktop app:

| Left out | The program, from 50.7 MB | What goes |
| --- | --- | --- |
| Citations | 7.6 MB less | The citation formatter and its styles |
| Notebooks | 3.2 MB less | Plotly, ipywidgets and the Jupyter client |
| Git | 1.6 MB less | Ox's own Git (libgit2) |
| Mermaid diagrams | 1.4 MB less | The Mermaid library |
| Logbook | 1.1 MB less | The spreadsheet reader |
| Terminal | 0.3 MB less | The terminal and its display |
| All but Templates, Calendar, Export and Deadline timeline | 15.0 MB less | |

Other plugins are small: leaving one out takes its interface away, and saves well under 1 MB. The core's own code for GitHub, Syncthing, the agent chat and team planning stays in the program, unused.

A vault can be used by a full build and a lighter one in turn:

- Settings of plugins that are not there stay in `.ox/config.toml`, and Settings → Plugins lists the plugins under **Not in this build**.
- A tab of such a plugin stays, and says which plugin it needs. Boards, databases, diagrams and citations show as text.
- A [logbook](logbook.md)'s rules always hold. Without the Logbook plugin only its views, commands and spreadsheet import are gone.
- Without Notebooks, notebooks open with their saved outputs, except Plotly charts and widgets, and cells do not run.
- Without Git, the core has no Git of its own; what still uses Git (`ox gitignore`, who you are) asks the `git` program.

`ox-desktop --version` and `ox --version` name what was left out. Release builds hold no function names, which makes them about a fifth smaller; `make desktop STRIP=none` keeps them, for the backtrace of a crash.

## On Android

See [Ox on Android](android.md), and [Where Ox runs](platforms.md) for what works on each.

## Build this guide

```sh
make docs         # writes target/docs/index.html
make docs-serve   # serves it at http://localhost:3000 and reloads on changes
```

Both use `mdbook` from your `PATH`, or install a pinned copy into `.tools/` in the repository the first time.
