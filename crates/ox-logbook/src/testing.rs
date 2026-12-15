//! Fixtures for tests: an invented `biologics` logbook. No sequence, name or value here comes
//! from a real lab.

use crate::gate::format;
use crate::kinds;
use crate::{Logbook, config, packs};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VHH1: &str = "VHH-01JDA000000000000000000001";
pub const PROT1: &str = "PROT-01JDA000000000000000000002";
pub const EXPR: &str = "EXP-01JDA000000000000000000003";
pub const LOT1: &str = "LOT-01JDA000000000000000000004";
pub const BLI: &str = "EXP-01JDA000000000000000000005";
pub const VHH2: &str = "VHH-01JDA000000000000000000006";
pub const BLI2: &str = "EXP-01JDA000000000000000000007";
pub const BLI3: &str = "EXP-01JDA000000000000000000008";

pub fn lb() -> Logbook {
    let files = packs::init_files(&["biologics"]).unwrap();
    Logbook::from_files(
        PathBuf::from("/logbook"),
        config::TEMPLATE,
        files
            .iter()
            .filter(|(p, _)| p.starts_with(kinds::SCHEMAS))
            .map(|(p, t)| (p.as_str(), t.as_str())),
    )
}

/// A record, written as the Logbook writes it.
pub fn rec(lb: &Logbook, path: &str, yaml: &str) -> String {
    format(lb, path, &format!("---\n{yaml}---\n# Notes\n")).unwrap()
}

pub const ANA: &str = "recorded_by: {type: human, user: ana}\n";

pub fn vhh1(lb: &Logbook) -> (String, String) {
    let y = format!(
        "id: {VHH1}\nkind: vhh@1\nlabel: clone A1\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: QVQLVESGGGLVQAGG}}\n"
    );
    ("vhh/a1.md".into(), rec(lb, "vhh/a1.md", &y))
}

pub fn world(lb: &Logbook) -> Vec<(String, String)> {
    vec![
        vhh1(lb),
        (
            "protocols/plate.md".into(),
            rec(
                lb,
                "protocols/plate.md",
                &format!(
                    "id: {PROT1}\nkind: protocol@1\n{ANA}identity: {{title: Plate reader protocol, version: \"1\"}}\n"
                ),
            ),
        ),
        (
            "entries/expression.md".into(),
            rec(
                lb,
                "entries/expression.md",
                &format!(
                    "id: {EXPR}\nkind: expression@1\nstatus: sealed\ndate: \"2026-11-18T09:00:00+01:00\"\n{ANA}protocol: {PROT1}\nsubjects:\n  - {{ref: {VHH1}, role: construct}}\nresults:\n  - {{subject: {VHH1}, measure: titer, value: 12.5, unit: mg/L}}\nproduces: [{LOT1}]\n"
                ),
            ),
        ),
        (
            "lots/b1.md".into(),
            rec(
                lb,
                "lots/b1.md",
                &format!(
                    "id: {LOT1}\nkind: lot@1\n{ANA}identity: {{batch: B1}}\nderived_from:\n  - {{id: {VHH1}, relation: expressed_from}}\nproduced_by: {EXPR}\n"
                ),
            ),
        ),
        (
            "entries/bli.md".into(),
            rec(
                lb,
                "entries/bli.md",
                &format!(
                    "id: {BLI}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-20T14:30:00-05:00\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults:\n  - {{subject: {LOT1}, measure: KD, value: 4.2, unit: nM, qualifier: \"=\"}}\n"
                ),
            ),
        ),
        (
            "protocols/Plate reader protocol.md".into(),
            "# Method\n".into(),
        ),
    ]
}

/// A Git repository for tests, in a folder the caller owns: a logbook's files, written and
/// committed with a fixed author and no signing.
pub struct Repo {
    pub root: PathBuf,
}

impl Repo {
    /// A new repository at `root`, on `main`.
    pub fn init(root: &std::path::Path) -> Repo {
        let r = Repo {
            root: root.to_path_buf(),
        };
        std::fs::create_dir_all(root).unwrap();
        r.git(&["init", "-q", "-b", "main"]);
        r
    }

    /// The biologics pack and the fixtures' records, in the folder `prefix` (`""` or ending `/`).
    pub fn logbook(&self, prefix: &str) {
        for (p, t) in packs::init_files(&["biologics"]).unwrap() {
            self.write(&format!("{prefix}{p}"), &t);
        }
        for (p, t) in world(&lb()) {
            self.write(&format!("{prefix}{p}"), &t);
        }
    }

    pub fn write(&self, path: &str, text: &str) {
        let p = self.root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    pub fn mv(&self, from: &str, to: &str) {
        std::fs::create_dir_all(self.root.join(to).parent().unwrap()).unwrap();
        std::fs::rename(self.root.join(from), self.root.join(to)).unwrap();
    }

    /// Run `git` here, with a fixed author, no signing and no hooks of the user's; its output.
    pub fn git(&self, args: &[&str]) -> String {
        let out = self.git_out(args);
        assert!(
            out.status.success(),
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// `git` here, however it went.
    pub fn git_out(&self, args: &[&str]) -> std::process::Output {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            // Never the user's SSH agent, nor a passphrase prompt.
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("SSH_ASKPASS")
            .output()
            .unwrap()
    }

    /// Stage everything and commit it, signed with the repository's test key (made on first
    /// use, in its `.git`); the new commit's ID.
    pub fn commit(&self, msg: &str) -> String {
        let key = self.root.join(".git/ox-test-key");
        if !key.exists() {
            ssh_key(&self.root.join(".git"), "ox-test-key");
        }
        self.commit_signed(msg, &key)
    }

    /// Stage everything and commit it, unsigned; the new commit's ID.
    pub fn commit_unsigned(&self, msg: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", msg]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// Stage everything and commit it, signed with the SSH key `key` (its private half's
    /// path, from [`ssh_key`]); the new commit's ID.
    pub fn commit_signed(&self, msg: &str, key: &Path) -> String {
        self.git(&["add", "-A"]);
        let pubkey = format!("user.signingkey={}.pub", key.display());
        self.git(&[
            "-c",
            "gpg.format=ssh",
            "-c",
            &pubkey,
            "commit",
            "-q",
            "-S",
            "--allow-empty",
            "-m",
            msg,
        ]);
        self.git(&["rev-parse", "HEAD"])
    }
}

/// A throwaway SSH key without a passphrase, at `dir/name` (and `dir/name.pub`): its path.
pub fn ssh_key(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let key = dir.join(name);
    let out = Command::new("ssh-keygen")
        .args([
            "-q",
            "-t",
            "ed25519",
            "-N",
            "",
            "-C",
            "test@example.org",
            "-f",
        ])
        .arg(&key)
        .env_remove("SSH_AUTH_SOCK")
        .output()
        .expect("ssh-keygen");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    key
}

/// An invented RFC 3161 timestamp authority, made with the `openssl` program: a root CA, and
/// a certificate for timestamping signed by it, in `dir`.
pub struct Tsa {
    pub dir: PathBuf,
}

fn openssl(dir: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("openssl")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the openssl program");
    assert!(
        out.status.success(),
        "openssl {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

impl Tsa {
    /// A new authority, `name` its common name, in `dir`.
    pub fn new(dir: &Path, name: &str) -> Tsa {
        std::fs::create_dir_all(dir).unwrap();
        let ec = [
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
        ];
        let mut ca = vec!["req", "-x509"];
        ca.extend(ec);
        let ca_subj = format!("/CN={name} Root");
        ca.extend([
            "-keyout",
            "ca.key",
            "-out",
            "ca.pem",
            "-days",
            "3650",
            "-subj",
            &ca_subj,
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
        ]);
        openssl(dir, &ca);
        let mut csr = vec!["req"];
        csr.extend(ec);
        let subj = format!("/CN={name}");
        csr.extend(["-keyout", "tsa.key", "-out", "tsa.csr", "-subj", &subj]);
        openssl(dir, &csr);
        std::fs::write(
            dir.join("ext.cnf"),
            "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,timeStamping\n",
        )
        .unwrap();
        openssl(
            dir,
            &[
                "x509",
                "-req",
                "-in",
                "tsa.csr",
                "-CA",
                "ca.pem",
                "-CAkey",
                "ca.key",
                "-CAcreateserial",
                "-out",
                "tsa.pem",
                "-days",
                "3650",
                "-extfile",
                "ext.cnf",
            ],
        );
        std::fs::write(dir.join("serial"), "01\n").unwrap();
        std::fs::write(
            dir.join("tsa.cnf"),
            format!(
                "[ tsa ]\ndefault_tsa = tsa1\n[ tsa1 ]\ndir = {}\nserial = $dir/serial\ncrypto_device = builtin\nsigner_cert = $dir/tsa.pem\nsigner_key = $dir/tsa.key\nsigner_digest = sha256\ndefault_policy = 1.2.3.4.1\nother_policies = 1.2.3.4.5\ndigests = sha256, sha384, sha512\naccuracy = secs:1\nordering = yes\ntsa_name = yes\ness_cert_id_chain = no\ness_cert_id_alg = sha256\n",
                dir.display()
            ),
        )
        .unwrap();
        Tsa {
            dir: dir.to_path_buf(),
        }
    }

    /// The root CA's certificate, in PEM: what a logbook keeps to trust this authority.
    pub fn ca_pem(&self) -> String {
        std::fs::read_to_string(self.dir.join("ca.pem")).unwrap()
    }

    /// The authority's answer to a `TimeStampReq`.
    pub fn reply(&self, query: &[u8]) -> Vec<u8> {
        let q = self.dir.join(format!("q-{}.tsq", crate::id::mint("Q")));
        std::fs::write(&q, query).unwrap();
        let r = q.with_extension("tsr");
        openssl(
            &self.dir,
            &[
                "ts",
                "-reply",
                "-config",
                "tsa.cnf",
                "-queryfile",
                q.to_str().unwrap(),
                "-out",
                r.to_str().unwrap(),
            ],
        );
        let bytes = std::fs::read(&r).unwrap();
        let _ = std::fs::remove_file(&q);
        let _ = std::fs::remove_file(&r);
        bytes
    }

    /// A token over a SHA-256 (`sha256:<hex>`), as a logbook keeps it.
    pub fn token(&self, hash: &str) -> Vec<u8> {
        self.reply(&crate::timestamps::request(hash, &crate::timestamps::nonce()).unwrap())
    }

    /// Serve it over HTTP on this machine, as `POST /tsr` (each answer in turn, for as long
    /// as the tests run): its address.
    pub fn serve(&self) -> String {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let tsa = Tsa {
            dir: self.dir.clone(),
        };
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut len = 0usize;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    let l = line.trim_end().to_ascii_lowercase();
                    if l.is_empty() {
                        break;
                    }
                    if let Some(v) = l.strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut body = vec![0u8; len];
                if reader.read_exact(&mut body).is_err() {
                    continue;
                }
                let answer = tsa.reply(&body);
                let mut s = stream;
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/timestamp-reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    answer.len()
                );
                let _ = s.write_all(&answer);
            }
        });
        format!("http://{addr}/tsr")
    }
}

/// An address where nothing answers: an authority while offline.
pub fn unreachable_url() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    format!("http://127.0.0.1:{port}/tsr")
}
