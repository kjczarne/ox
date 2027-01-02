---
aliases:
  - Ox clone and setup
  - Git over SSH
tags:
  - ox
  - proposals
  - git
  - syncthing
  - android
created: 2027-01-02
updated: 2027-01-02
status: implemented
---

# P27. Cloning, Git over SSH, and Setup Before a Vault

[P27](P27-clone-and-setup.md). Proposed on 2027-01-02, from the user's request: clone Git repositories over SSH on Android, and set up Git or Syncthing from the welcome screen, before any folder is open. Agreed the same day, with both recommendations.

Built on 2027-01-02, on the branch `proposal-27-clone-and-setup`, as OX-247 to OX-251 in the [design doc](../DESIGN_DOC.md). One thing turned out differently: settings need not be held before a vault is open, as the dialog saves them once the vault has opened.

## 1. Today

- **Git on Android** is libgit2 inside Ox ([P7](P7-git.md)), with HTTPS as a transport of Ox's own (`git/http.rs`). An SSH remote is refused, with advice to use HTTPS.
- **Ox cannot clone.** The repository is put on the phone once with a Git app, or copied with its `.git` folder.
- **The welcome screen** (`VaultChooser.tsx`) only picks a folder. The Git and Syncthing plugins are set up afterwards, in Settings, so a new phone needs another app before Ox can open anything.
- **Obsidian** is no better: its Git plugin on a phone uses isomorphic-git, over HTTPS only, and needs a vault open to clone into.

## 2. Design

### 2.1 SSH for Ox's own Git

- **The transport** (`git/ssh.rs`) is a second custom one beside HTTPS, over `russh` with `ring`, which rustls already brings. libgit2 sends it `ssh://` addresses and the short form, `git@host:path`. No OpenSSL or libssh2.
- **It serves everything:** clone, fetch, pull and push.
- **The key** is this device's own, Ed25519, made by Ox and kept in the app's private storage (on a computer without the `git` program, in Ox's settings folder). Only its public half is ever shown.
- **The server** is checked against a list of Ox's own (`known_hosts`). An unknown server is refused until its fingerprint has been shown and accepted; a changed key is refused, and accepting is not offered.
- **RSA is left out,** for keys and servers: its crate has an open security advisory. Hosts with only RSA (Azure DevOps, AWS CodeCommit) need HTTPS.

### 2.2 Cloning

- Into a hidden folder beside the destination, renamed when it is complete, so a clone that fails, is cancelled or is killed never looks like a vault.
- With progress, and a way to cancel.
- Through the `git` program where there is one (your own keys and credentials), else Ox's own Git, over SSH or HTTPS with a token.

### 2.3 The welcome screen

**Clone with Git…** and **Set up Syncthing…** stand beside the folder list, each opening a dialog. When it is done, the vault opens with the plugin on and its settings saved where the plugin keeps them: what belongs to the device stays on it.

- **Git:** the address, then the key and the server (SSH) or the user name and token (HTTPS), the folder, and the author's name.
- **Syncthing:** its address and API key, then its folders, to pick one. Syncthing itself must be installed and running: Ox only talks to it.

### 2.4 Backups

Android's backup of the app's private storage is switched off: it would copy the key and the tokens to a cloud account.

## 3. Steps

1. `russh` built for Android, as it decides the rest. Done first: it builds.
2. The transport, with tests against a real `sshd`.
3. Cloning and the setup methods in the core, callable without a vault.
4. The dialogs, and a command for the key and the server in an open vault.
5. Backups off; the emulator; documentation.

About an hour of an agent's time.

## 4. Decisions

| Question | Recommendation | Taken |
| --- | --- | --- |
| Where does the key come from? | Made on the device; importing one could come later | 2027-01-02: as recommended |
| On the desktop too? | Yes, as it shares the screen; cloning there uses the `git` program and your own keys | 2027-01-02: as recommended |

## 5. Risks

- **A wrong server accepted** on the first connection: the fingerprint is shown, with where to compare it, but only the user can check it.
- **Uninstalling Ox removes the key.** A new one is made, and the old one should be taken off the Git host.
- **Large repositories:** the whole history is fetched, as a shallow clone would break history and blame.
- **Git LFS and submodules** are not fetched by Ox's own Git.
