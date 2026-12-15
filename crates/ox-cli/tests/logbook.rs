//! Hydrox's acceptance list, the items that need no remote, through `ox logbook` and
//! `ox validate` (OX-159), against throwaway vaults that are Git repositories holding invented
//! records. Each `ox` call opens the vault itself, except in the last test, where a running Ox
//! answers.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

struct Vault {
    _dir: tempfile::TempDir,
    root: PathBuf,
    /// The folder where a running Ox registers, so `ox` finds only the tests' own.
    run: PathBuf,
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // Never the user's SSH agent: commits are signed with the vault's own throwaway key.
        .env_remove("SSH_AUTH_SOCK")
        .env_remove("SSH_ASKPASS")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

impl Vault {
    /// An empty vault that is a Git repository, with a logbook of the packs given.
    fn new(packs: &[&str]) -> Vault {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        let run = dir.path().join("run");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        let v = Vault {
            _dir: dir,
            root,
            run,
        };
        v.git(&["init", "-q"]);
        v.git(&["config", "user.name", "Ana Tester"]);
        v.git(&["config", "user.email", "ana@example.com"]);
        v.sign_commits();
        let mut args = vec!["logbook", "init"];
        for p in packs {
            args.extend(["--pack", p]);
        }
        v.ok(&args);
        v
    }

    /// A clone of this vault, beside it.
    fn clone_to(&self, name: &str) -> Vault {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(name);
        let run = dir.path().join("run");
        std::fs::create_dir_all(&run).unwrap();
        let out = Command::new("git")
            .args(["clone", "-q"])
            .arg(&self.root)
            .arg(&root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(out.status.success());
        let v = Vault {
            _dir: dir,
            root,
            run,
        };
        v.git(&["config", "user.name", "Ben Tester"]);
        v.git(&["config", "user.email", "ben@example.com"]);
        v.sign_commits();
        v
    }

    /// Commits signed, as Ox signs them in a logbook (OX-164), with a throwaway SSH key of
    /// this vault's own.
    fn sign_commits(&self) {
        let key = self.run.join("signing-key");
        let out = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f"])
            .arg(&key)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "ssh-keygen: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        self.git(&["config", "gpg.format", "ssh"]);
        self.git(&["config", "user.signingkey", key.to_str().unwrap()]);
        self.git(&["config", "commit.gpgsign", "true"]);
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.root, args)
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_ox"));
        c.current_dir(&self.root)
            .env("XDG_RUNTIME_DIR", &self.run)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("SSH_ASKPASS");
        c
    }

    fn ox(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }

    /// Run `ox`, which must succeed, and give what it printed.
    fn ok(&self, args: &[&str]) -> String {
        let o = self.ox(args);
        assert!(o.status.success(), "ox {args:?}:\n{}{}", out(&o), err(&o));
        out(&o)
    }

    /// Run `ox … --json`, which must succeed.
    fn json(&self, args: &[&str]) -> Value {
        let mut a = args.to_vec();
        a.push("--json");
        serde_json::from_str(&self.ok(&a)).unwrap()
    }

    /// Make a record with `ox logbook new` or `derive`, and give its ID.
    fn make(&self, args: &[&str]) -> String {
        let mut a = vec!["logbook"];
        a.extend(args);
        let r = self.json(&a);
        assert_eq!(r["problems"], serde_json::json!([]), "{args:?}: {r}");
        r["id"].as_str().unwrap().to_string()
    }

    fn path_of(&self, id: &str) -> String {
        let found = walk(&self.root)
            .into_iter()
            .find(|p| p.ends_with(format!("{id}.md")))
            .unwrap_or_else(|| panic!("no file for {id}"));
        found
            .strip_prefix(&self.root)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !p.ends_with(".git") {
                out.extend(walk(&p));
            }
        } else {
            out.push(p);
        }
    }
    out
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const CLONE_A: &str = "identity.chains=[{role: VHH, aa: QVQLQESGGGLVQAGGSLRLSCAAS}]";
const CLONE_A_HUMANISED: &str = "identity.chains=[{role: VHH, aa: EVQLVESGGGLVQPGGSLRLSCAAS}]";

/// A VHH; an expression of it producing lot A; a purification of A producing lot B; a BLI
/// assay of B. Each entry sealed, on its own day.
struct Bench {
    vhh: String,
    lot_a: String,
    lot_b: String,
    expression: String,
    purification: String,
    bli: String,
}

fn bench(v: &Vault) -> Bench {
    let vhh = v.make(&["new", "vhh", "--label", "clone A", "--set", CLONE_A]);
    let subjects = |id: &str, role: &str| format!("subjects=[{{ref: {id}, role: {role}}}]");
    let expression = v.make(&[
        "new",
        "expression",
        "--date",
        "2026-11-02T09:00:00Z",
        "--set",
        &subjects(&vhh, "construct"),
        "--set",
        "params={host: HEK293, scale_mL: 30}",
    ]);
    let lot_a = v.make(&[
        "derive",
        &vhh,
        "--kind",
        "lot",
        "--relation",
        "expressed_from",
        "--produced-by",
        &expression,
        "--set",
        "identity.batch=A",
    ]);
    v.ok(&["logbook", "seal", &expression]);
    let purification = v.make(&[
        "new",
        "purification",
        "--date",
        "2026-11-03T09:00:00Z",
        "--set",
        &subjects(&lot_a, "input"),
    ]);
    let lot_b = v.make(&[
        "derive",
        &lot_a,
        "--relation",
        "purified_from",
        "--produced-by",
        &purification,
        "--set",
        "identity.batch=B",
    ]);
    v.ok(&["logbook", "seal", &purification]);
    let bli = v.make(&[
        "new",
        "binding_bli",
        "--date",
        "2026-11-04T09:00:00Z",
        "--set",
        &subjects(&lot_b, "sample"),
        "--set",
        &format!("results=[{{subject: {lot_b}, measure: KD, value: 4.2, unit: nM}}]"),
    ]);
    v.ok(&["logbook", "seal", &bli]);
    Bench {
        vhh,
        lot_a,
        lot_b,
        expression,
        purification,
        bli,
    }
}

/// The IDs of the entries in a log, as listed.
fn log_ids(v: &Vault, id: &str, depth: &str) -> Vec<String> {
    v.json(&["logbook", "log", id, "--depth", depth])
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["entry"]["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn ox_146_a_new_kind_is_one_yaml_file() {
    let v = Vault::new(&[]);
    std::fs::create_dir_all(v.root.join(".logbook/schemas/entity/plasmid")).unwrap();
    std::fs::write(
        v.root.join(".logbook/schemas/entity/plasmid/1.yaml"),
        "title: Plasmid\nprefix: PLM\nidentity:\n  type: object\n  required: [sequence]\n  \
         additionalProperties: false\n  properties:\n    sequence:\n      type: string\n      \
         pattern: \"^[ACGT]+$\"\n",
    )
    .unwrap();
    let id = v.make(&[
        "new",
        "plasmid",
        "--label",
        "pDemo-1",
        "--set",
        "identity.sequence=ATGCGTACGTTAGC",
    ]);
    assert!(id.starts_with("PLM-"), "{id}");
    let text = v.read(&v.path_of(&id));
    assert!(text.contains("kind: plasmid@1\n"), "{text}");
    assert!(text.contains("  user: Ana Tester\n"), "Git's name: {text}");
    let list = v.ok(&["logbook", "list"]);
    assert!(list.contains("plasmid@1  entity  Plasmid"), "{list}");
    let d = v.ok(&["logbook", "describe", "plasmid"]);
    assert!(d.starts_with("### `plasmid@1`: Plasmid"), "{d}");
    // The identity is checked against the kind, and since it never changes, one that is
    // wrong is refused rather than made with its problem.
    let before = walk(&v.root).len();
    let o = v.ox(&[
        "logbook",
        "new",
        "plasmid",
        "--set",
        "identity.sequence=XYZ",
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(1));
    let r: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(r["error"]["code"], "LB204", "{r}");
    assert_eq!(
        r["error"]["data"]["problems"][0]["pointer"], "/identity/sequence",
        "{r}"
    );
    assert_eq!(walk(&v.root).len(), before, "nothing written");
}

#[test]
fn ox_149_an_entity_is_made_once_and_derived_from() {
    let v = Vault::new(&["biologics"]);
    let a = v.make(&["new", "vhh", "--label", "clone A", "--set", CLONE_A]);
    let h = v.make(&[
        "derive",
        &a,
        "--relation",
        "humanized_from",
        "--set",
        CLONE_A_HUMANISED,
    ]);
    let text = v.read(&v.path_of(&h));
    assert!(
        text.contains(&format!(
            "derived_from:\n  - {{id: {a}, relation: humanized_from}}"
        )),
        "{text}"
    );
    let before = walk(&v.root).len();
    // The first VHH again: refused, naming it, and nothing written.
    let o = v.ox(&["logbook", "new", "vhh", "--set", CLONE_A]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains(&format!("{a} (clone A) has the same identity")),
        "{}",
        err(&o)
    );
    assert!(err(&o).contains("LB302"), "{}", err(&o));
    assert_eq!(walk(&v.root).len(), before);
    // One whose identity is wrong: refused too, since it could never be put right.
    let o = v.ox(&["logbook", "new", "lot", "--set", "identity.lot=K2"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("lot@1 can't be made")
            && err(&o).contains("must be right when it is made"),
        "{}",
        err(&o)
    );
    assert_eq!(walk(&v.root).len(), before);
    let o = v.ox(&[
        "logbook",
        "derive",
        &a,
        "--relation",
        "matured_from",
        "--set",
        CLONE_A_HUMANISED,
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(1));
    let e: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(e["error"]["code"], "LB302");
    assert!(e["error"]["message"].as_str().unwrap().contains(&h));
    // A relation the kind does not list.
    let o = v.ox(&[
        "logbook",
        "derive",
        &a,
        "--relation",
        "cloned_from",
        "--set",
        "identity.chains=[{role: VHH, aa: QVQLQESGG}]",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("cloned_from"), "{}", err(&o));
}

#[test]
fn ox_155_an_entitys_log_reaches_what_was_made_from_it() {
    let v = Vault::new(&["biologics"]);
    let b = bench(&v);
    // All three, newest first: the expression of the VHH, the purification of lot A (made
    // from it) and the assay of lot B (made from A).
    assert_eq!(
        log_ids(&v, &b.vhh, "all"),
        [
            b.bli.as_str(),
            b.purification.as_str(),
            b.expression.as_str()
        ]
    );
    assert_eq!(log_ids(&v, &b.vhh, "0"), [b.expression.as_str()]);
    assert_eq!(
        log_ids(&v, &b.vhh, "1"),
        [b.purification.as_str(), b.expression.as_str()]
    );
    // The logbook's [log] depth, "all", when none is given.
    let log = v.ok(&["logbook", "log", &b.vhh]);
    let lines: Vec<&str> = log.lines().collect();
    assert!(
        lines[0].starts_with(&format!("2026-11-04T09:00:00Z  {}  binding_bli@1", b.bli)),
        "{log}"
    );
    assert!(
        lines[0].ends_with(&format!("via {} (generation 2)", b.lot_b)),
        "{log}"
    );
    assert_eq!(lines[1], format!("    KD = 4.2 nM ({})", b.lot_b));
    // Only the assays.
    let only = v.json(&["logbook", "log", &b.vhh, "--kind", "binding_bli"]);
    assert_eq!(only.as_array().unwrap().len(), 1);
    // What lot B was made from, and what made it.
    let lineage = v.json(&["logbook", "lineage", &b.lot_b]);
    let ids: Vec<&str> = lineage["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["record"]["id"].as_str().unwrap())
        .collect();
    for id in [&b.lot_b, &b.lot_a, &b.vhh, &b.purification] {
        assert!(ids.contains(&id.as_str()), "{id} in {ids:?}");
    }
    let csv = v.ok(&["logbook", "matrix", "--kind", "lot"]);
    assert_eq!(
        csv,
        format!("id,label,kind,KD (nM)\n{},,lot@1,4.2\n", b.lot_b)
    );
}

#[test]
fn ox_152_a_correction_supersedes_and_the_matrix_follows() {
    let v = Vault::new(&["biologics"]);
    let b = bench(&v);
    let o = v.ox(&["logbook", "supersede", &b.bli, "--set", "label=x"]);
    assert_eq!(o.status.code(), Some(2), "--reason is required");
    let fix = v.make(&[
        "supersede",
        &b.bli,
        "--reason",
        "the first fit used the wrong reference",
        "--set",
        &format!(
            "results=[{{subject: {}, measure: KD, value: 3.8, unit: nM}}]",
            b.lot_b
        ),
    ]);
    // A draft until sealed: the matrix keeps the old value.
    assert!(
        v.ok(&["logbook", "matrix", "--kind", "lot"])
            .ends_with(",4.2\n")
    );
    v.ok(&["logbook", "seal", &fix]);
    assert!(
        v.ok(&["logbook", "matrix", "--kind", "lot", "--measure", "KD"])
            .ends_with(",3.8\n")
    );
    let log = v.json(&["logbook", "log", &b.vhh, "--kind", "binding_bli"]);
    let items = log.as_array().unwrap();
    assert_eq!(items.len(), 2, "both");
    let old = items
        .iter()
        .find(|i| i["entry"]["id"] == b.bli.as_str())
        .unwrap();
    assert_eq!(old["superseded_by"], fix.as_str(), "the old one flagged");
    let text = v.ok(&["logbook", "log", &b.vhh, "--kind", "binding_bli"]);
    assert!(text.contains(&format!("superseded by {fix}")), "{text}");
    // A sealed entry is corrected only so: sealing again, or superseding a draft, is refused.
    let o = v.ox(&["logbook", "seal", &fix]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("already sealed"), "{}", err(&o));
}

#[test]
fn ox_147_the_ml_pack() {
    let v = Vault::new(&["ml"]);
    let hash = |c: char| format!("sha256:{}", c.to_string().repeat(64));
    let ds = v.make(&[
        "new",
        "dataset",
        "--label",
        "reviews",
        "--set",
        &format!("identity.content={}", hash('d')),
    ]);
    let base = v.make(&[
        "new",
        "ml_model",
        "--label",
        "base",
        "--set",
        &format!("identity.weights={}", hash('a')),
    ]);
    let run = v.make(&[
        "new",
        "training_run",
        "--date",
        "2026-11-10T08:00:00Z",
        "--set",
        &format!("subjects=[{{ref: {base}, role: base_model}}, {{ref: {ds}, role: train}}]"),
        "--set",
        "params={epochs: 3, learning_rate: 0.0001}",
    ]);
    let tuned = v.make(&[
        "derive",
        &base,
        "--relation",
        "fine_tuned_from",
        "--produced-by",
        &run,
        "--label",
        "tuned",
        "--set",
        &format!("identity.weights={}", hash('b')),
        "--set",
        &format!("derived_from=[{{id: {ds}, relation: trained_on}}]"),
    ]);
    let text = v.read(&v.path_of(&tuned));
    assert!(
        text.contains(&format!("{{id: {base}, relation: fine_tuned_from}}")),
        "{text}"
    );
    assert!(
        text.contains(&format!("{{id: {ds}, relation: trained_on}}")),
        "{text}"
    );
    assert!(text.contains(&format!("produced_by: {run}")), "{text}");
    v.ok(&["logbook", "seal", &run]);
    let eval = v.make(&[
        "new",
        "evaluation",
        "--date",
        "2026-11-11T08:00:00Z",
        "--set",
        &format!("subjects=[{{ref: {tuned}, role: model}}]"),
        "--set",
        &format!("results=[{{subject: {tuned}, measure: accuracy, value: 0.91, unit: '1'}}]"),
    ]);
    v.ok(&["logbook", "seal", &eval]);
    let log = v.json(&["logbook", "log", &tuned, "--depth", "0"]);
    assert_eq!(log[0]["entry"]["id"], eval.as_str());
    assert_eq!(log[0]["results"][0]["measure"], "accuracy");
    assert_eq!(log[0]["results"][0]["value"], 0.91);
    // The dataset's log reaches the run that used it, and the evaluation of what it made.
    assert_eq!(log_ids(&v, &ds, "all"), [eval.as_str(), run.as_str()]);
}

#[test]
fn ox_160_two_clones_record_and_merge() {
    let v = Vault::new(&["biologics"]);
    let a = v.make(&["new", "vhh", "--label", "clone A", "--set", CLONE_A]);
    v.commit("a VHH");
    let ana = v.clone_to("ana");
    let ben = v.clone_to("ben");
    let subjects = format!("subjects=[{{ref: {a}, role: subject}}]");
    let n1 = ana.make(&[
        "new",
        "note",
        "--date",
        "2026-11-05T10:00:00Z",
        "--set",
        &subjects,
        "--body",
        "Ana's note",
    ]);
    ana.ok(&["logbook", "seal", &n1]);
    ana.commit("Ana's note");
    let n2 = ben.make(&[
        "new",
        "note",
        "--date",
        "2026-11-06T10:00:00Z",
        "--set",
        &subjects,
        "--body",
        "Ben's note",
    ]);
    ben.ok(&["logbook", "seal", &n2]);
    ben.commit("Ben's note");
    let text = ben.read(&ben.path_of(&n2));
    assert!(text.contains("  user: Ben Tester\n"), "{text}");
    // Ben merges Ana's work on the same branch: no conflict, and the gate accepts it.
    let branch = ben.git(&["branch", "--show-current"]).trim().to_string();
    ben.git(&[
        "pull",
        "-q",
        "--no-rebase",
        "--no-edit",
        ana.root.to_str().unwrap(),
        &branch,
    ]);
    ben.ok(&["validate", "--range", "HEAD~2..HEAD"]);
    assert_eq!(log_ids(&ben, &a, "0"), [n2.as_str(), n1.as_str()]);
}

/// A sealed entry, committed.
fn sealed_entry(v: &Vault) -> (Bench, String) {
    let b = bench(v);
    v.commit("the bench");
    let path = v.path_of(&b.expression);
    (b, path)
}

#[test]
fn ox_163_a_sealed_entry_moves_but_never_changes() {
    let v = Vault::new(&["biologics"]);
    let (b, path) = sealed_entry(&v);
    let id = b.expression.clone();
    let name = format!("{id}.md");
    std::fs::create_dir_all(v.root.join("archive/2026")).unwrap();
    let moved = format!("archive/2026/{name}");
    v.git(&["mv", &path, &moved]);
    v.commit("move");
    let o = v.ox(&["validate", "--range", "HEAD~1..HEAD"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(err(&o).contains("validate: no problems"));
    // The log is unaffected: records are found by their frontmatter.
    assert!(v.ok(&["logbook", "log", &b.vhh]).contains(&id));

    // Moved and one byte changed in one commit.
    std::fs::create_dir_all(v.root.join("old")).unwrap();
    let again = format!("old/{name}");
    v.git(&["mv", &moved, &again]);
    let text = v.read(&again).replace("HEK293", "HEK294");
    std::fs::write(v.root.join(&again), text).unwrap();
    v.commit("move and change");
    let o = v.ox(&["validate", "--range", "HEAD~1..HEAD"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).starts_with(&format!("{again}:1: error LB402 sealed-changed: ")),
        "{}",
        out(&o)
    );
    let j: Value = serde_json::from_str(&out(&v.ox(&[
        "validate",
        "--range",
        "HEAD~1..HEAD",
        "--json",
    ])))
    .unwrap();
    assert_eq!(j["errors"], 1);
    assert_eq!(j["problems"][0]["rule"], "LB402");
}

#[test]
fn ox_163_ox_logbook_hook_puts_the_gate_in_git() {
    let v = Vault::new(&["biologics"]);
    let (_, path) = sealed_entry(&v);
    let o = v.ox(&["logbook", "hook", "install"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("pre-commit") && out(&o).contains("pre-push"));
    let hook = v.read(".git/hooks/pre-commit");
    assert!(
        hook.contains("exec ox logbook hook pre-commit \"$@\""),
        "{hook}"
    );
    // Git runs it, with `ox` where it is installed.
    let bin = Path::new(env!("CARGO_BIN_EXE_ox")).parent().unwrap();
    let path_env = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let text = v.read(&path).replace("scale_mL: 30", "scale_mL: 31");
    std::fs::write(v.root.join(&path), text).unwrap();
    v.git(&["add", "-A"]);
    let o = Command::new("git")
        .args(["commit", "-q", "-m", "an edit"])
        .current_dir(&v.root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(!o.status.success());
    let e = err(&o);
    assert!(
        e.contains(&format!("{path}:")) && e.contains("error LB402 sealed-changed"),
        "{e}"
    );
    assert!(e.contains("the commit is refused"), "{e}");
    // Without a change to a sealed entry, the commit goes, and says nothing.
    v.git(&["checkout", "HEAD", "--", &path]);
    std::fs::write(v.root.join("plain.md"), "An ordinary note.\n").unwrap();
    v.git(&["add", "-A"]);
    let o = Command::new("git")
        .args(["commit", "-q", "-m", "a note"])
        .current_dir(&v.root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(err(&o), "");
}

#[test]
fn ox_142_one_byte_of_a_sealed_entry_is_refused() {
    let v = Vault::new(&["biologics"]);
    let (b, path) = sealed_entry(&v);
    let id = b.expression.clone();
    // Edited outside Ox, and committed.
    let text = v.read(&path).replace("scale_mL: 30", "scale_mL: 31");
    std::fs::write(v.root.join(&path), text).unwrap();
    v.commit("an edit");
    let o = v.ox(&["validate", "--range", "HEAD~1..HEAD"]);
    assert_eq!(o.status.code(), Some(1));
    let printed = out(&o);
    assert!(
        printed.contains(&path) && printed.contains("LB402") && printed.contains(&id),
        "{printed}"
    );
    // The commits up to it: the same.
    let o = v.ox(&["validate", "--range", "HEAD"]);
    assert_eq!(o.status.code(), Some(1));
    // And `ox logbook fmt` never rewrites a sealed entry.
    let before = v.read(&path);
    v.ok(&["logbook", "fmt"]);
    assert_eq!(v.read(&path), before);
}

#[test]
fn ox_141_validate_and_fmt_check_drafts() {
    let v = Vault::new(&["biologics"]);
    let a = v.make(&["new", "vhh", "--set", CLONE_A]);
    let path = v.path_of(&a);
    let canonical = v.read(&path);
    // Another editor's style.
    let messy =
        canonical
            .replace("kind: vhh@1\n", "")
            .replacen("---\n", "---\nkind: \"vhh@1\"\n", 1);
    std::fs::write(v.root.join(&path), &messy).unwrap();
    let o = v.ox(&["logbook", "fmt", "--check"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(out(&o), format!("{path}: not in canonical form\n"));
    assert_eq!(v.read(&path), messy);
    assert_eq!(v.ok(&["logbook", "fmt"]), format!("formatted {path}\n"));
    assert_eq!(v.read(&path), canonical);
    v.ok(&["logbook", "fmt", "--check"]);
    // `ox validate` reports a record's problems with their codes, and not Ox's schemas'.
    std::fs::write(
        v.root.join(&path),
        canonical.replace("role: VHH", "role: VL"),
    )
    .unwrap();
    let o = v.ox(&["validate"]);
    assert_eq!(o.status.code(), Some(1));
    let printed = out(&o);
    assert!(
        printed.contains(&format!("{path}:")) && printed.contains("error LB204"),
        "{printed}"
    );
    assert!(!printed.contains("No schema"), "{printed}");
    // A kind file with a mistake is reported too.
    std::fs::create_dir_all(v.root.join(".logbook/schemas/entity/broken")).unwrap();
    std::fs::write(
        v.root.join(".logbook/schemas/entity/broken/1.yaml"),
        "title: [\n",
    )
    .unwrap();
    let printed = out(&v.ox(&["validate"]));
    assert!(
        printed.contains(".logbook/schemas/entity/broken/1.yaml"),
        "{printed}"
    );
}

#[test]
fn ox_158_a_rebuilt_index_answers_the_same() {
    let v = Vault::new(&["biologics"]);
    let b = bench(&v);
    let ask = |v: &Vault| {
        (
            v.ok(&["logbook", "log", &b.vhh, "--json"]),
            v.ok(&["logbook", "lineage", &b.vhh, "--json"]),
            v.ok(&["logbook", "matrix", "--json"]),
        )
    };
    let before = ask(&v);
    std::fs::remove_file(v.root.join(".ox/index.sqlite")).unwrap();
    let report = v.ok(&["index", "--rebuild"]);
    assert!(report.contains("logbook"), "{report}");
    assert_eq!(ask(&v), before);
    assert!(v.root.join(".ox/index.sqlite").exists());
}

#[test]
fn ox_162_blobs_are_verified_and_travel_beside_a_clone() {
    let v = Vault::new(&["biologics"]);
    let b = bench(&v);
    let draft = v.make(&[
        "new",
        "binding_bli",
        "--date",
        "2026-11-07T09:00:00Z",
        "--set",
        &format!("subjects=[{{ref: {}, role: sample}}]", b.lot_b),
    ]);
    let csv = v.root.join("wells.csv");
    std::fs::write(
        &csv,
        format!(
            "subject,measure,value,unit,well\n{},KD,3.9,nM,A1\n",
            b.lot_b
        ),
    )
    .unwrap();
    let r = v.json(&["logbook", "attach", &draft, "wells.csv", "--table"]);
    let addr = r["blob"].as_str().unwrap().to_string();
    std::fs::write(v.root.join("trace.txt"), "raw trace\n").unwrap();
    v.ok(&["logbook", "attach", &draft, "trace.txt"]);
    v.ok(&["logbook", "seal", &draft]);
    std::fs::remove_file(&csv).unwrap();
    std::fs::remove_file(v.root.join("trace.txt")).unwrap();
    let o = v.ox(&["logbook", "verify"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    v.commit("records");
    let log_before = v.ok(&["logbook", "log", &b.vhh, "--json"]);
    assert!(
        log_before.contains("3.9"),
        "the table's values are in the log"
    );

    // A clone, with the blob store copied beside it: verifies, and answers the same.
    let c = v.clone_to("copy");
    let o = c.ox(&["logbook", "verify"]);
    assert_eq!(o.status.code(), Some(1), "no store yet");
    assert!(out(&o).contains("LB601"), "{}", out(&o));
    copy_dir(
        &v.root.join(".logbook/blobs"),
        &c.root.join(".logbook/blobs"),
    );
    let o = c.ox(&["logbook", "verify"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    c.ok(&["index", "--rebuild"]);
    assert_eq!(c.ok(&["logbook", "log", &b.vhh, "--json"]), log_before);

    // One blob altered on disk.
    let hex = addr.trim_start_matches("sha256:");
    let f = v.root.join(format!(
        ".logbook/blobs/sha256/{}/{}/{hex}",
        &hex[..2],
        &hex[2..4]
    ));
    let mut perms = std::fs::metadata(&f).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&f, perms).unwrap();
    let altered = std::fs::read_to_string(&f).unwrap().replace("3.9", "9.9");
    std::fs::write(&f, altered).unwrap();
    let o = v.ox(&["logbook", "verify"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).contains(&format!(
            "error LB602 blob-hash: the stored {addr} has been altered"
        )),
        "{}",
        out(&o)
    );
}

#[test]
fn ox_165_ox_logbook_import_makes_a_draft_from_a_plate_export() {
    let v = Vault::new(&["biologics"]);
    let b = bench(&v);
    // A title above the header, as instruments write it; the VHH by its label, a lot by its
    // ID, and a sample the logbook does not have.
    let plate = format!(
        "Run 7,,\n,,\nSample,KD (nM),Well\nclone A,4.2,A1\n{},3.9,A2\nclone Q,5.0,A3\n",
        b.lot_b
    );
    std::fs::write(v.root.join("run 7.csv"), plate).unwrap();
    let import = |more: &[&str]| {
        let mut a = vec!["logbook", "import", "run 7.csv", "--kind", "binding_bli"];
        a.extend(more);
        v.ox(&a)
    };
    // A dry run shows the mapping and the problem, makes nothing, and fails.
    let dry = import(&["--dry-run"]);
    assert!(!dry.status.success(), "{}", out(&dry));
    let shown = out(&dry);
    assert!(
        shown.contains("its header on row 3: 3 rows read"),
        "{shown}"
    );
    assert!(shown.contains("Sample   -> the subject"), "{shown}");
    assert!(shown.contains("KD (nM)  -> KD"), "{shown}");
    assert!(shown.contains("Well     -> well"), "{shown}");
    assert!(shown.contains("2 subjects: clone A (sample)"), "{shown}");
    assert!(
        shown.contains(
            "row 6, Sample: no lot, vhh, antibody, antigen of this logbook is called `clone Q`"
        ),
        "{shown}"
    );
    assert!(
        err(&dry).contains("import: 1 problem: nothing would be made"),
        "{}",
        err(&dry)
    );
    // Refused while a row has a problem; made without that row when asked.
    let refused = import(&[]);
    assert!(!refused.status.success());
    assert!(
        err(&refused).contains("Leave out the rows with problems"),
        "{}",
        err(&refused)
    );
    let made = import(&["--skip-errors", "--label", "Run 7", "--user", "Ana Tester"]);
    assert!(made.status.success(), "{}{}", out(&made), err(&made));
    let said = out(&made);
    assert!(
        said.contains("with a result table of 2 rows (sha256:"),
        "{said}"
    );
    assert!(
        said.contains("left out for its problems: row 6 of the file"),
        "{said}"
    );
    let id = said.split_whitespace().nth(1).unwrap().to_string();
    let text = v.read(&v.path_of(&id));
    for want in [
        format!("{{ref: {}, role: sample}}", b.vhh),
        format!("{{ref: {}, role: sample}}", b.lot_b),
        "label: Run 7".into(),
        "columns_schema: binding_bli@1#/results_row".into(),
        "name: run 7.csv".into(),
    ] {
        assert!(text.contains(&want), "{want} in:\n{text}");
    }
    // The table's rows are results like any other: in the logs, and checked by validate.
    let log = v.json(&["logbook", "log", &b.vhh, "--drafts"]);
    assert_eq!(log[0]["entry"]["id"], serde_json::json!(id), "{log}");
    let got: Vec<(String, f64, bool)> = log[0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let s = r["subject"].as_str().unwrap().to_string();
            (
                s,
                r["value"].as_f64().unwrap(),
                r["table"] == serde_json::json!(true),
            )
        })
        .collect();
    assert_eq!(
        got,
        [(b.vhh.clone(), 4.2, true), (b.lot_b.clone(), 3.9, true)]
    );
    v.ok(&["validate"]);
    v.ok(&["logbook", "verify"]);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

/// `ox serve` for the vault, killed when dropped.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn ox_159_ox_logbook_answers_the_same_with_ox_running() {
    let v = Vault::new(&["biologics"]);
    let b = bench(&v);
    let alone = (
        v.ok(&["logbook", "log", &b.vhh, "--json"]),
        v.ok(&["logbook", "matrix", "--json"]),
    );
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = v
        .cmd()
        .args([
            "serve",
            ".",
            "--port",
            &port.to_string(),
            "--token",
            "test-token",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let _running = Running(child);
    let start = std::time::Instant::now();
    while !v.ok(&["mcp", "status"]).starts_with("Ox is running") {
        assert!(start.elapsed().as_secs() < 60, "ox serve did not start");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let o = v.ox(&["logbook", "log", &b.vhh, "--json"]);
    assert!(!err(&o).contains("did not answer"), "{}", err(&o));
    assert_eq!((out(&o), v.ok(&["logbook", "matrix", "--json"])), alone);
    // Written through the running Ox, and refused by it as by the vault opened here.
    let n = v.make(&[
        "new",
        "note",
        "--set",
        &format!("subjects=[{{ref: {}, role: subject}}]", b.vhh),
    ]);
    assert!(v.read(&v.path_of(&n)).contains("status: draft"));
    let o = v.ox(&["logbook", "new", "vhh", "--set", CLONE_A]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("LB302"), "{}", err(&o));
    let path = v.path_of(&b.bli);
    let o = v.ox(&["logbook", "seal", &b.bli]);
    assert!(err(&o).contains("already sealed"), "{}", err(&o));
    assert!(v.read(&path).contains("status: sealed"));
}
