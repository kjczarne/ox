//! Signed commits in a logbook (OX-164). The Git plugin signs every commit in a repository
//! that holds a logbook, rebased ones included, so the history says who made each change and
//! the gate does not warn (LB701). The key is the one Git's settings name (`user.signingkey`,
//! in `gpg.format`); else the user's SSH key, as OpenSSH finds it (`~/.ssh/id_ed25519.pub`
//! and the others), or the first key in the SSH agent. A repository whose settings say
//! `commit.gpgsign = false` is committed unsigned, and the gate warns.
//!
//! The `git` program signs as it always does (`-c commit.gpgsign=true`, and the key when the
//! settings name none). The library signs SSH keys only, through `ssh-keygen -Y sign` in Git's
//! namespace, as Git does.

use super::{Backend, Problem};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// How to sign.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Signer {
    /// `ssh`, `openpgp` or `x509`, as Git's `gpg.format`.
    pub format: String,
    /// A key file's path; or `key::` and a public key, whose private half is in the agent.
    pub key: String,
    /// Whether Git's settings name it: then the `git` program needs nothing more.
    pub configured: bool,
}

fn is_false(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "false" | "no" | "off" | "0"
    )
}

/// The signer for a commit, by the repository's Git settings; or why there is none.
pub(crate) fn signer(b: &dyn Backend) -> Result<Signer, String> {
    if b.setting("commit.gpgsign").is_some_and(|v| is_false(&v)) {
        return Err("the repository's Git settings say commit.gpgsign = false".into());
    }
    if let Some(key) = b
        .setting("user.signingkey")
        .filter(|k| !k.trim().is_empty())
    {
        return Ok(Signer {
            format: b.setting("gpg.format").unwrap_or_else(|| "openpgp".into()),
            key,
            configured: true,
        });
    }
    default_ssh_key()
        .map(|key| Signer {
            format: "ssh".into(),
            key,
            configured: false,
        })
        .ok_or_else(|| {
            "no SSH key was found: make one (ssh-keygen -t ed25519), or name one in Git's user.signingkey".into()
        })
}

/// The user's SSH key: a public key file in `~/.ssh` as OpenSSH looks for them, else the first
/// key in the SSH agent (as Git's `gpg.ssh.defaultKeyCommand = ssh-add -L` would find it).
fn default_ssh_key() -> Option<String> {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for name in [
            "id_ed25519.pub",
            "id_ed25519_sk.pub",
            "id_ecdsa.pub",
            "id_ecdsa_sk.pub",
            "id_rsa.pub",
        ] {
            let p = home.join(".ssh").join(name);
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    let out = Command::new("ssh-add")
        .arg("-L")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .find(|l| l.starts_with("ssh-") || l.starts_with("ecdsa-") || l.starts_with("sk-"))?;
    Some(format!("key::{}", line.trim()))
}

/// `-c` settings that have the `git` program sign every commit it makes with `s`.
pub(crate) fn git_args(s: &Signer) -> Vec<String> {
    let mut out = vec!["-c".into(), "commit.gpgsign=true".into()];
    if !s.configured {
        out.extend([
            "-c".into(),
            format!("gpg.format={}", s.format),
            "-c".into(),
            format!("user.signingkey={}", s.key),
        ]);
    }
    out
}

/// A path from Git's settings, with `~/` for the home folder.
#[cfg_attr(not(feature = "libgit"), allow(dead_code))]
fn expand(p: &str) -> PathBuf {
    match (p.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(p),
    }
}

/// An SSH signature over `data` in Git's namespace, as `git commit -S` makes one: armored,
/// for a commit's `gpgsig` header.
#[cfg_attr(not(feature = "libgit"), allow(dead_code))]
pub(crate) fn ssh_sign(s: &Signer, data: &[u8]) -> Result<String, Problem> {
    let failed = |why: &str| {
        Problem::new(
            "sign",
            format!(
                "Could not sign the commit with {}: {why}. Add the key to the SSH agent (ssh-add), or set commit.gpgsign = false in the repository to commit unsigned (the Logbook's gate then warns)",
                s.key
            ),
        )
    };
    let scratch;
    let (key, in_agent) = match s.key.strip_prefix("key::") {
        Some(k) => {
            scratch =
                ox_logbook::timestamps::Scratch::new(format!("{}\n", k.trim()).as_bytes(), "pub")
                    .map_err(|e| failed(&e.to_string()))?;
            (scratch.path().to_path_buf(), true)
        }
        None => (expand(&s.key), false),
    };
    let mut cmd = Command::new("ssh-keygen");
    cmd.args(["-Y", "sign", "-n", "git", "-f"]).arg(&key);
    if in_agent {
        cmd.arg("-U");
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe. Without a terminal, ssh-keygen cannot stop to
        // ask for a passphrase there (an askpass program may still ask).
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| failed(&format!("ssh-keygen could not run ({e})")))?;
    let mut stdin = child.stdin.take().expect("piped");
    let bytes = data.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&bytes));
    let mut sig = String::new();
    let _ = child.stdout.take().expect("piped").read_to_string(&mut sig);
    let mut err = String::new();
    let _ = child.stderr.take().expect("piped").read_to_string(&mut err);
    let status = child.wait().map_err(|e| failed(&e.to_string()))?;
    let _ = writer.join();
    if !status.success() || !sig.contains("BEGIN SSH SIGNATURE") {
        let why = err
            .lines()
            .filter(|l| !l.starts_with("Signing data"))
            .collect::<Vec<_>>()
            .join(" ");
        return Err(failed(why.trim()));
    }
    Ok(sig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_164_the_git_program_is_given_the_key_only_when_its_settings_name_none() {
        let mine = Signer {
            format: "ssh".into(),
            key: "/k.pub".into(),
            configured: false,
        };
        assert_eq!(
            git_args(&mine),
            [
                "-c",
                "commit.gpgsign=true",
                "-c",
                "gpg.format=ssh",
                "-c",
                "user.signingkey=/k.pub"
            ]
        );
        let theirs = Signer {
            configured: true,
            ..mine
        };
        assert_eq!(git_args(&theirs), ["-c", "commit.gpgsign=true"]);
        assert!(is_false("False") && is_false("off") && !is_false("true"));
    }

    #[test]
    fn ox_164_an_ssh_signature_is_made_in_gits_namespace() {
        let d = tempfile::tempdir().unwrap();
        let key = ox_logbook::testing::ssh_key(d.path(), "k");
        let s = Signer {
            format: "ssh".into(),
            key: format!("{}.pub", key.display()),
            configured: true,
        };
        let sig = ssh_sign(&s, b"tree 0\n\nmessage\n").unwrap();
        assert!(sig.starts_with("-----BEGIN SSH SIGNATURE-----"), "{sig}");
        // A key that is not there: refused, saying how to go on.
        let none = Signer {
            key: d.path().join("missing.pub").to_string_lossy().into(),
            ..s
        };
        let e = ssh_sign(&none, b"x").unwrap_err();
        assert!(
            e.message.contains("commit.gpgsign = false"),
            "{}",
            e.message
        );
    }
}
