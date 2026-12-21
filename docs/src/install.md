# Install and run

Ox is built from source. You need:

- Rust 1.85 or newer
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

## On Android

See [Ox on Android](android.md), and [Where Ox runs](platforms.md) for what works on each.

## Build this guide

```sh
make docs         # writes target/docs/index.html
make docs-serve   # serves it at http://localhost:3000 and reloads on changes
```

Both use `mdbook` from your `PATH`, or install a pinned copy into `.tools/` in the repository the first time.
