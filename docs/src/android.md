# Ox on Android

Ox runs on Android phones and tablets as an app you build and install yourself. It edits the same vault as on your computer: a folder on the phone that a sync app keeps up to date. What differs from the desktop is in [Where Ox runs](platforms.md).

## What you need

- A phone with Android 11 or newer.
- The vault in the phone's storage, kept in sync with your computer by [Syncthing](#syncthing) or [Git](#git).
- On the computer that builds the app: the Android SDK and NDK, a JDK 21, Rust's Android targets and the Tauri CLI. They all install into your home folder, without `sudo`:

```sh
# The SDK's command-line tools, unpacked into ~/.local/share/android-sdk/cmdline-tools/latest,
# from https://developer.android.com/studio#command-tools; a JDK 21 into ~/.local/share/jdk-21.
export ANDROID_HOME=~/.local/share/android-sdk JAVA_HOME=~/.local/share/jdk-21
$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager --licenses
$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358"
rustup target add aarch64-linux-android
cargo install tauri-cli --version "^2" --locked
```

## Build and install

```sh
make android-key     # once: a signing key of your own, in ~/ox-signing/
make android         # builds desktop/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk
```

Install the APK over USB with `adb install -r` and the path above (with USB debugging on), or copy it to the phone and open it there; Android asks you to allow installing apps from that source. Later builds signed with the same key install over the old one and keep its settings.

**Keep the key.** `~/ox-signing/` holds the key (`android-release.jks`) and its password (`keystore.properties`), and one is no use without the other. Back up the folder. It is outside the repository, so a new clone finds it, and `make android` links the password into `desktop/gen/android/`, where Git ignores it. Without it, a release build stops, since Android does not install an unsigned app.

An app signed with another key does not install over Ox. Should the key be lost, make a new one, let the phone finish syncing, and uninstall Ox before you install the new build. That removes Ox's settings on the phone, not the vault.

## The first start

1. **All files access.** Ox reads your vault as a folder, where your sync app keeps it, and Android allows that only to apps with All files access. Ox asks: tap **Allow All files access**, turn on *Allow access to manage all files* for Ox, and come back.
2. **The vault.** With your notes not on the phone yet, **Clone with Git…** gets them from a repository ([Git](#git)); with Syncthing running, **Set up Syncthing…** finds its folder ([Syncthing](#syncthing)). Or pick the folder that holds your notes (an Obsidian vault works as it is; a folder with `.obsidian` or `.ox` in it says so), and tap **Open**. Ox remembers it and opens it on later starts.

## On a phone

- **One pane.** Notes open in the one pane, with their tabs along the top. The file tree, calendar, outline, backlinks and other panels are drawers: **Files** on the left, **Panels** on the right. Opening a note closes them.
- **The bar along the bottom:** Files, **Open** (the switcher), **Today** (today's daily note), **Search**, **Commands** (the palette) and Panels. With a keyboard attached, the hotkeys work as on the desktop.
- **Settings for this phone.** The editor's and appearance settings (Vim, line numbers, font and text size, colours) and the layout belong to the phone, kept in the app and not in the vault, so the phone and your computer can differ. Vim starts off. Every other setting is the vault's, shared with your computer.
- **Capturing.** Share text, a link or a picture from another app to Ox, or long-press Ox's icon for its **Capture** shortcut, and it goes into the inbox; **Review** starts the review. When a review is due, a notification comes from the system, whether Ox is open or not. See [Capture and review](inbox.md).
- **Flashcards.** Reviewing works offline, with large buttons and a daily notification of how many cards are due. See [Flashcards](flashcards.md#on-the-phone).
- **Notebooks** open with their saved outputs and widgets; their cells run on a computer with Jupyter.
- **Not on the phone:** the terminal, running notebook cells, PDF export, Zotero's database (export a `.bib` file with Better BibTeX for citations), and the MCP server for Claude Code.

## Changes from other apps

Your sync app writes into the vault while Ox runs. Ox reads the folder again when it comes back to the front and every minute while it is open, and reloads notes you have not changed. A note you are editing that changed elsewhere is merged, as on the desktop ([Changes from outside Ox](external-edits.md)). Ox saves when it goes to the background, so the sync app gets your edits.

## Syncing the vault

### Syncthing

[Syncthing](https://syncthing.net) keeps a folder the same on several devices, directly between them.

1. Install Syncthing on your computer, and a Syncthing app on the phone (Syncthing-Fork, from F-Droid or Google Play).
2. Share the vault's folder from the computer to the phone, and on the phone put it in shared storage, such as `Documents/notes`.
3. Leave Ox's own files out of syncing that should differ per device: add `.ox/index.sqlite*` to the folder's ignore patterns. `.ox/config.toml` and the tag registry are shared; the phone's layout is not in the vault.
4. On Ox's welcome screen, tap **Set up Syncthing…**, paste Syncthing's API key, and pick the folder. With the vault open already, switch on the **Syncthing** plugin instead and paste Syncthing's API key into its options (Syncthing-Fork keeps its settings private, so Ox cannot read them on the phone), with the address `https://127.0.0.1:8384`. The status at the foot of the Files drawer then says how the vault syncs; Ox has Syncthing send each note as soon as you save it, and conflict copies open in the compare view. See [Syncing with Syncthing](syncthing.md).

### Git

With the vault in a Git repository, Ox clones, commits, pulls and pushes it itself, with its own Git: no Git app is needed.

1. On the welcome screen, tap **Clone with Git…** and give the repository's address ([Cloning a repository](git.md#cloning-a-repository)):
   - **SSH** (`git@host:me/notes.git`): copy the phone's public key and add it at your Git host, then check the server's fingerprint.
   - **HTTPS:** your user name and an access token that may read and write the repository.
2. Give your name and email, for the commits, and tap **Clone**. The vault goes into `Documents` unless you say otherwise, and opens with the Git plugin on.

A repository already in shared storage, from a Git app or copied with its `.git` folder, works too: open its folder, switch on the **Git** plugin, and set a token in its options, or add the phone's key (`git:ssh`) for an SSH remote.

The phone's key and tokens are in the app's private storage, and Android's backups leave all of it out.

`git:sync` then commits, pulls and pushes; its status is at the foot of the Files drawer, and conflicts open in the compare view, one column on a phone. Ox never commits its own files for each device, such as `.ox/index.sqlite*` and `.ox/workspace.json`. Run [`ox gitignore`](cli.md#setting-up-a-vault) in the vault once on a computer, so the `git` program leaves them out too. See [Syncing with Git](git.md).
