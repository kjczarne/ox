//! `ox-gate`, the Logbook's checks for Git hooks and CI (OX-163), against throwaway Git
//! repositories holding an invented logbook. Records are made with `ox-logbook`'s own writer,
//! as `ox logbook` makes them.

use ox_logbook::Logbook;
use ox_logbook::blobs::Store;
use ox_logbook::make::{self, Fields, parse_value};
use ox_logbook::packs;
use ox_logbook::record::{self, Parsed, Record};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NOW: &str = "2026-11-25T10:00:00Z";

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    /// A Git repository whose root is a logbook with the biologics pack.
    fn new() -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("lab");
        std::fs::create_dir_all(&root).unwrap();
        let r = Repo { _dir: dir, root };
        r.git(&["init", "-q"]);
        r.git(&["config", "user.name", "Ana Tester"]);
        r.git(&["config", "user.email", "ana@example.com"]);
        for (path, text) in packs::init_files(&["biologics"]).unwrap() {
            r.write(&path, &text);
        }
        r
    }

    fn write(&self, rel: &str, text: &str) {
        let f = self.root.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn lb(&self) -> Logbook {
        Logbook::open(&self.root).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// Make a record, write it, and give its ID and path.
    fn make(&self, kind: &str, set: &[(&str, &str)]) -> (String, String) {
        let mut f = Fields {
            kind: kind.into(),
            ..Default::default()
        };
        for (k, v) in set {
            make::set(&mut f.set, k, parse_value(v));
        }
        let m = make::new_record(&self.lb(), &f, make::person("ana"), NOW).unwrap();
        self.write(&m.path, &m.text);
        (m.id, m.path)
    }

    fn record(&self, rel: &str) -> Record {
        match record::parse(rel, &self.read(rel)) {
            Parsed::Record(r) => *r,
            other => panic!("{other:?}"),
        }
    }

    fn seal(&self, rel: &str) {
        let text = make::seal(&self.lb(), &self.record(rel), &self.read(rel)).unwrap();
        self.write(rel, &text);
    }

    /// A VHH, and a sealed expression entry about it.
    fn world(&self) -> (String, String) {
        let (vhh, _) = self.make(
            "vhh",
            &[("identity.chains", "[{role: VHH, aa: QVQLQESGGGLVQAGG}]")],
        );
        let subjects = format!("[{{ref: {vhh}, role: construct}}]");
        let (_, expr) = self.make(
            "expression",
            &[
                ("subjects", subjects.as_str()),
                (
                    "results",
                    &format!("[{{subject: {vhh}, measure: titer, value: 120, unit: mg/L}}]"),
                ),
            ],
        );
        self.seal(&expr);
        (vhh, expr)
    }

    fn gate(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ox-gate"))
            .args(args)
            .current_dir(&self.root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    }
}

/// `PATH` with `ox-gate`'s folder first, as where it is installed.
fn path_with_gate() -> String {
    let bin = Path::new(env!("CARGO_BIN_EXE_ox-gate")).parent().unwrap();
    format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

/// `git` in `dir`, as a person runs it with `ox-gate` installed: its hooks run.
fn git_in(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", path_with_gate())
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

#[test]
fn ox_163_ox_gate_checks_a_logbook_and_a_range_of_commits() {
    let r = Repo::new();
    let (_, expr) = r.world();
    r.commit("an expression");
    let o = r.gate(&["validate"]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert_eq!(stdout(&o), "");
    assert!(
        stderr(&o).contains("validate: no problems"),
        "{}",
        stderr(&o)
    );

    // A sealed entry moved, its bytes unchanged: accepted.
    let moved = format!("archive/2026/{}", expr.rsplit('/').next().unwrap());
    std::fs::create_dir_all(r.root.join("archive/2026")).unwrap();
    r.git(&["mv", &expr, &moved]);
    r.commit("move");
    let o = r.gate(&["validate", "--range", "HEAD~1..HEAD"]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));

    // Moved again with one byte changed: refused, with the file and the rule named.
    let again = format!("old/{}", expr.rsplit('/').next().unwrap());
    std::fs::create_dir_all(r.root.join("old")).unwrap();
    r.git(&["mv", &moved, &again]);
    r.write(&again, &r.read(&again).replace("value: 120", "value: 121"));
    r.commit("move and change");
    let o = r.gate(&["validate", "--range", "HEAD~1..HEAD"]);
    assert_eq!(code(&o), 1);
    let out = stdout(&o);
    let error = out.lines().find(|l| l.contains(": error ")).unwrap_or("");
    assert!(error.starts_with(&format!("{again}:")), "{out}");
    assert!(error.contains("error LB402 sealed-changed"), "{out}");
    // Committed with git, unsigned: a warning (OX-164).
    assert!(out.contains("warning LB701 unsigned-commit"), "{out}");
    assert!(
        stderr(&o).contains("validate: 1 error, 1 warning"),
        "{}",
        stderr(&o)
    );
    // As JSON, for tools.
    let o = r.gate(&["validate", "--range=HEAD~1..HEAD", "--json"]);
    assert_eq!(code(&o), 1);
    let j: Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(
        (j["errors"].clone(), j["warnings"].clone()),
        (json!(1), json!(1))
    );
    let e = j["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["severity"] == "error")
        .unwrap();
    assert_eq!(e["rule"], "LB402");
    assert_eq!(e["path"], again.as_str());
    // The working tree alone: the changed file is a sealed entry like any other.
    assert_eq!(code(&r.gate(&["validate"])), 0);

    // Usage errors.
    let o = r.gate(&["frobnicate"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("unknown command frobnicate"));
    let o = r.gate(&["validate", "--nope"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("Usage:"));
    assert_eq!(code(&r.gate(&["--version"])), 0);
}

#[test]
fn ox_163_ox_gate_formats_drafts_and_never_a_sealed_entry() {
    let r = Repo::new();
    let (_, expr) = r.world();
    let (_, vhh2) = r.make(
        "vhh",
        &[("identity.chains", "[{role: VHH, aa: EVQLVESGGGLVQPGG}]")],
    );
    // Edited elsewhere, in another editor's style.
    let canonical = r.read(&vhh2);
    let messy = canonical
        .replace("kind: vhh@1\n", "")
        .replacen("---\n", "---\nkind: 'vhh@1'\n", 1);
    r.write(&vhh2, &messy);
    let sealed = r.read(&expr);
    let o = r.gate(&["fmt", "--check"]);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(
        stdout(&o).contains(&format!("{vhh2}: not in canonical form")),
        "{}",
        stdout(&o)
    );
    assert_eq!(r.read(&vhh2), messy, "--check changes nothing");
    let o = r.gate(&["fmt"]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert_eq!(r.read(&vhh2), canonical);
    assert_eq!(r.read(&expr), sealed);
    assert_eq!(code(&r.gate(&["fmt", "--check"])), 0);
    // One file, by its path.
    r.write(&vhh2, &messy);
    let o = r.gate(&["fmt", &vhh2]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert_eq!(r.read(&vhh2), canonical);
}

#[test]
fn ox_162_ox_gate_verify_finds_an_altered_blob() {
    let r = Repo::new();
    let (vhh, _) = r.world();
    let subjects = format!("[{{ref: {vhh}, role: construct}}]");
    let (_, draft) = r.make("expression", &[("subjects", subjects.as_str())]);
    let bytes = b"time_h,od600\n0,0.1\n24,1.9\n";
    let store = Store::of(&r.lb());
    let addr = store.put(bytes).unwrap();
    let text = make::attach(
        &r.lb(),
        &r.record(&draft),
        &r.read(&draft),
        &addr,
        "growth.csv",
        false,
    )
    .unwrap();
    r.write(&draft, &text);
    r.seal(&draft);
    let o = r.gate(&["verify"]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("verify: no problems"));

    // A clone without the store validates; with the store copied, it verifies.
    r.commit("records");
    let clone = r.root.parent().unwrap().join("clone");
    let o = Command::new("git")
        .args(["clone", "-q"])
        .arg(&r.root)
        .arg(&clone)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(o.status.success());
    let gate_in = |dir: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ox-gate"))
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap()
    };
    assert_eq!(code(&gate_in(&clone, &["validate"])), 0);
    let o = gate_in(&clone, &["verify"]);
    assert_eq!(code(&o), 1, "the store is not in Git");
    assert!(stdout(&o).contains("LB601"), "{}", stdout(&o));
    let from = store.path(&addr).unwrap();
    let rel = from.strip_prefix(&r.root).unwrap();
    std::fs::create_dir_all(clone.join(rel).parent().unwrap()).unwrap();
    std::fs::copy(&from, clone.join(rel)).unwrap();
    let o = gate_in(&clone, &["verify"]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));

    // One byte of the blob altered on disk.
    let mut perms = std::fs::metadata(&from).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&from, perms).unwrap();
    std::fs::write(&from, b"time_h,od600\n0,0.1\n24,2.9\n").unwrap();
    let o = r.gate(&["verify", "--json"]);
    assert_eq!(code(&o), 1);
    let j: Value = serde_json::from_str(&stdout(&o)).unwrap();
    // The errors: the commit, made with git unsigned, is only warned about (OX-164).
    let errors: Vec<&Value> = j["problems"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["severity"] == "error")
        .collect();
    let rules: Vec<&str> = errors.iter().map(|p| p["rule"].as_str().unwrap()).collect();
    assert_eq!(rules, ["LB602"], "{j}");
    assert!(errors[0]["message"].as_str().unwrap().contains(&addr));
}

#[test]
fn ox_163_git_runs_the_gate_as_hooks_and_a_server_refuses_with_rule_codes() {
    let r = Repo::new();
    let (_, expr) = r.world();
    r.commit("an expression");
    // A server: a bare repository that refuses force pushes and deletions, with the gate.
    let server = r.root.parent().unwrap().join("server.git");
    let o = git_in(
        r.root.parent().unwrap(),
        &["init", "-q", "--bare", "-b", "main", "server.git"],
    );
    assert!(o.status.success(), "{}", stderr(&o));
    for (k, v) in [
        ("receive.denyNonFastForwards", "true"),
        ("receive.denyDeletes", "true"),
    ] {
        assert!(git_in(&server, &["config", k, v]).status.success());
    }
    let hook = server.join("hooks/pre-receive");
    std::fs::write(&hook, "#!/bin/sh\nexec ox-gate hook pre-receive\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    r.git(&["remote", "add", "origin", server.to_str().unwrap()]);
    let o = git_in(&r.root, &["push", "-q", "origin", "HEAD:main"]);
    assert!(o.status.success(), "a good push goes: {}", stderr(&o));

    // The hooks, put in place.
    let o = r.gate(&["hook", "install"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("pre-commit"), "{}", stdout(&o));
    assert!(stdout(&o).contains("pre-push"), "{}", stdout(&o));

    // A sealed entry changed: the commit is refused, with the file and the rule named.
    r.write(&expr, &r.read(&expr).replace("value: 120", "value: 121"));
    r.git(&["add", "-A"]);
    let o = git_in(&r.root, &["commit", "-q", "-m", "change a sealed entry"]);
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(
        err.contains(&format!("{expr}:")) && err.contains("error LB402 sealed-changed"),
        "{err}"
    );
    assert!(err.contains("the commit is refused"), "{err}");

    // Committed without the hook, the push is refused before it leaves.
    let o = git_in(
        &r.root,
        &["commit", "-q", "--no-verify", "-m", "change a sealed entry"],
    );
    assert!(o.status.success(), "{}", stderr(&o));
    let o = git_in(&r.root, &["push", "-q", "origin", "HEAD:main"]);
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(
        err.contains("error LB402 sealed-changed: in commit"),
        "{err}"
    );
    assert!(err.contains("the push is refused"), "{err}");

    // Pushed without the hook, the server refuses it, and says why in lines Ox reads back.
    let o = git_in(
        &r.root,
        &["push", "-q", "--no-verify", "origin", "HEAD:main"],
    );
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(err.contains("pre-receive hook declined"), "{err}");
    let found: Vec<ox_logbook::Problem> = err
        .lines()
        .filter_map(ox_logbook::Problem::from_line)
        .filter(ox_logbook::Problem::is_error)
        .collect();
    assert_eq!(found.len(), 1, "{err}");
    assert!(err.contains("warning LB701 unsigned-commit"), "{err}");
    assert_eq!(
        (found[0].rule.code(), found[0].path.as_str()),
        ("LB402", expr.as_str())
    );
    assert!(
        err.contains("the push is refused by the remote's gate"),
        "{err}"
    );
    let theirs = git_in(&server, &["rev-parse", "main"]);
    let ours = r.git(&["rev-parse", "HEAD~1"]);
    assert_eq!(stdout(&theirs), ours, "the server kept its branch");
}
