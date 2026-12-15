//! Reading logbooks' files, from a folder or from a Git commit (through a [`History`]: the `git`
//! program, with no library, index or working tree, so hooks and CI need nothing else; or
//! libgit2 in Ox), and the gate over every logbook in them: a tree, a range of commits, what is
//! staged, a push and a server's receiving end (OX-163).

use crate::Logbook;
use crate::config;
use crate::gate;
use crate::kinds;
use crate::record::{self, Parsed, Record};
use crate::rules::{Problem, Rule};
use crate::timestamps::{self, Token};
use crate::tree::{Tree, in_parallel};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where a logbook's files come from.
pub trait Source {
    /// Every file's path, relative to the source's root, with `/`, sorted.
    fn paths(&self) -> Result<Vec<String>, String>;
    /// The texts of `paths`, in order (`None` for a file that isn't UTF-8 text).
    fn read(&self, paths: &[String]) -> Result<Vec<Option<String>>, String>;
    /// The bytes of `paths`, in order (`None` for a file that can't be read).
    fn bytes(&self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, String>;
    /// The source's root on disk.
    fn root(&self) -> PathBuf;
}

/// A folder on disk. `.git` and `.ox` are passed over.
pub struct Dir(pub PathBuf);

impl Source for Dir {
    fn paths(&self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut stack = vec![self.0.clone()];
        while let Some(d) = stack.pop() {
            let rd = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name();
                let name = name.to_string_lossy();
                let Ok(ft) = e.file_type() else {
                    continue;
                };
                if ft.is_dir() {
                    if name != ".git" && name != ".ox" {
                        stack.push(p);
                    }
                } else if ft.is_file()
                    && let Ok(rel) = p.strip_prefix(&self.0)
                {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    fn read(&self, paths: &[String]) -> Result<Vec<Option<String>>, String> {
        Ok(paths
            .iter()
            .map(|p| std::fs::read_to_string(self.0.join(p)).ok())
            .collect())
    }

    fn bytes(&self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, String> {
        Ok(paths
            .iter()
            .map(|p| std::fs::read(self.0.join(p)).ok())
            .collect())
    }

    fn root(&self) -> PathBuf {
        self.0.clone()
    }
}

/// Run `git` in `repo`, with `input` on its standard input.
pub fn git(repo: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git: {e}"))?;
    let writer = input.map(|bytes| {
        let mut stdin = child.stdin.take().expect("piped");
        let bytes = bytes.to_vec();
        std::thread::spawn(move || stdin.write_all(&bytes))
    });
    let mut out = Vec::new();
    child
        .stdout
        .take()
        .expect("piped")
        .read_to_end(&mut out)
        .map_err(|e| format!("git: {e}"))?;
    let mut err = String::new();
    let _ = child.stderr.take().expect("piped").read_to_string(&mut err);
    let status = child.wait().map_err(|e| format!("git: {e}"))?;
    if let Some(w) = writer {
        let _ = w.join();
    }
    if !status.success() {
        return Err(format!("git {}: {}", args.join(" "), err.trim()));
    }
    Ok(out)
}

/// Read Git objects by ID, through one `git cat-file --batch`.
pub fn read_objects(repo: &Path, oids: &[String]) -> Result<Vec<Vec<u8>>, String> {
    if oids.is_empty() {
        return Ok(Vec::new());
    }
    let input: String = oids.iter().map(|o| format!("{o}\n")).collect();
    let out = git(repo, &["cat-file", "--batch"], Some(input.as_bytes()))?;
    let mut res = Vec::with_capacity(oids.len());
    let mut i = 0;
    for _ in oids {
        let nl = out[i..]
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("git cat-file: a short answer")?;
        let header = String::from_utf8_lossy(&out[i..i + nl]).to_string();
        i += nl + 1;
        let size: usize = header
            .rsplit(' ')
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("git cat-file: {header}"))?;
        res.push(out[i..i + size].to_vec());
        i += size + 1;
    }
    Ok(res)
}

/// One file's change between two trees: its object before and after (`None`: not there).
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// A commit of a range, with its parents.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub id: String,
    pub parents: Vec<String>,
}

/// What the gate reads of a Git repository: through the `git` program ([`GitProgram`]), or
/// through a library where there is none (Ox implements it with libgit2).
pub trait History {
    /// The repository's folder.
    fn root(&self) -> PathBuf;
    /// Every file of a commit or a tree: its path, and its object's ID.
    fn files(&self, rev: &str) -> Result<BTreeMap<String, String>, String>;
    /// Objects' contents, by ID, in order.
    fn objects(&self, oids: &[String]) -> Result<Vec<Vec<u8>>, String>;
    /// The files that differ between two commits or trees (`old` `None`: an empty tree).
    fn diff(&self, old: Option<&str>, new: &str) -> Result<Vec<Change>, String>;
    /// The commits reachable from `tip` and from none of `hide`, oldest first, and the
    /// boundary: commits outside them that are parents of commits in them.
    fn commits(&self, tip: &str, hide: &[String]) -> Result<(Vec<Listed>, Vec<String>), String>;
    /// Whether each commit carries a signature (`gpgsig`), in order. Whether it verifies is
    /// [`verify_history`]'s question.
    fn signed(&self, ids: &[String]) -> Result<Vec<bool>, String> {
        Ok(self.objects(ids)?.iter().map(|c| is_signed(c)).collect())
    }
}

/// Whether a raw commit object carries a signature: a `gpgsig` header (SSH, OpenPGP or X.509).
pub fn is_signed(commit: &[u8]) -> bool {
    commit
        .split(|b| *b == b'\n')
        .take_while(|l| !l.is_empty())
        .any(|l| l.starts_with(b"gpgsig ") || l.starts_with(b"gpgsig-sha256 "))
}

/// A repository read through the `git` program: no library, index or working tree, so hooks
/// and CI need nothing else.
pub struct GitProgram(pub PathBuf);

impl GitProgram {
    fn git(&self, args: &[&str]) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&git(&self.0, args, None)?).to_string())
    }

    /// The empty tree's ID, in this repository's hash.
    fn empty_tree(&self) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&git(
            &self.0,
            &["hash-object", "-t", "tree", "--stdin"],
            Some(b""),
        )?)
        .trim()
        .to_string())
    }
}

impl History for GitProgram {
    fn root(&self) -> PathBuf {
        self.0.clone()
    }

    fn files(&self, rev: &str) -> Result<BTreeMap<String, String>, String> {
        let out = git(&self.0, &["ls-tree", "-r", "-z", "--full-tree", rev], None)?;
        let mut entries = BTreeMap::new();
        for item in out.split(|b| *b == 0).filter(|s| !s.is_empty()) {
            let s = String::from_utf8_lossy(item);
            let Some((meta, path)) = s.split_once('\t') else {
                continue;
            };
            let mut m = meta.split(' ');
            let (_, ty, oid) = (m.next(), m.next(), m.next());
            if ty == Some("blob")
                && let Some(oid) = oid
            {
                entries.insert(path.to_string(), oid.to_string());
            }
        }
        Ok(entries)
    }

    fn objects(&self, oids: &[String]) -> Result<Vec<Vec<u8>>, String> {
        read_objects(&self.0, oids)
    }

    fn diff(&self, old: Option<&str>, new: &str) -> Result<Vec<Change>, String> {
        let empty;
        let old = match old {
            Some(o) => o,
            None => {
                empty = self.empty_tree()?;
                &empty
            }
        };
        let out = git(
            &self.0,
            &["diff-tree", "-r", "-z", "--no-renames", "--raw", old, new],
            None,
        )?;
        let mut items = out.split(|b| *b == 0).filter(|s| !s.is_empty());
        let mut res = Vec::new();
        while let (Some(meta), Some(path)) = (items.next(), items.next()) {
            let meta = String::from_utf8_lossy(meta);
            let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            if f.len() < 5 {
                continue;
            }
            let zero = |o: &str| o.bytes().all(|b| b == b'0');
            res.push(Change {
                path: String::from_utf8_lossy(path).to_string(),
                old: (!zero(f[2])).then(|| f[2].to_string()),
                new: (!zero(f[3])).then(|| f[3].to_string()),
            });
        }
        Ok(res)
    }

    fn commits(&self, tip: &str, hide: &[String]) -> Result<(Vec<Listed>, Vec<String>), String> {
        let mut args = vec!["rev-list", "--reverse", "--parents", "--boundary", tip];
        if !hide.is_empty() {
            args.push("--not");
            args.extend(hide.iter().map(String::as_str));
        }
        let mut list = Vec::new();
        let mut boundary = Vec::new();
        for line in self.git(&args)?.lines() {
            if let Some(b) = line.strip_prefix('-') {
                boundary.extend(b.split_whitespace().next().map(str::to_string));
                continue;
            }
            let mut ids = line.split_whitespace().map(str::to_string);
            if let Some(id) = ids.next() {
                list.push(Listed {
                    id,
                    parents: ids.collect(),
                });
            }
        }
        Ok((list, boundary))
    }
}

/// A commit's (or a tree's) files, read through a [`History`].
pub struct Commit<'a> {
    history: &'a dyn History,
    entries: BTreeMap<String, String>,
}

impl<'a> Commit<'a> {
    /// The tree of `rev`.
    pub fn open(history: &'a dyn History, rev: &str) -> Result<Commit<'a>, String> {
        Ok(Commit {
            history,
            entries: history.files(rev)?,
        })
    }

    /// A file's object ID.
    pub fn oid(&self, path: &str) -> Option<&str> {
        self.entries.get(path).map(String::as_str)
    }
}

impl Source for Commit<'_> {
    fn paths(&self) -> Result<Vec<String>, String> {
        Ok(self.entries.keys().cloned().collect())
    }

    fn read(&self, paths: &[String]) -> Result<Vec<Option<String>>, String> {
        let oids: Vec<String> = paths
            .iter()
            .map(|p| {
                self.entries
                    .get(p)
                    .cloned()
                    .ok_or_else(|| format!("{p}: not in the commit"))
            })
            .collect::<Result<_, _>>()?;
        Ok(self
            .history
            .objects(&oids)?
            .into_iter()
            .map(|b| String::from_utf8(b).ok())
            .collect())
    }

    fn bytes(&self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, String> {
        let oids: Vec<String> = paths
            .iter()
            .map(|p| {
                self.entries
                    .get(p)
                    .cloned()
                    .ok_or_else(|| format!("{p}: not in the commit"))
            })
            .collect::<Result<_, _>>()?;
        Ok(self.history.objects(&oids)?.into_iter().map(Some).collect())
    }

    fn root(&self) -> PathBuf {
        self.history.root()
    }
}

/// The logbooks in a list of paths: each folder (`""` for the root, else ending `/`) with
/// `.logbook/config.toml`, deepest first.
pub fn roots(paths: &[String]) -> Vec<String> {
    let mut out: Vec<String> = paths
        .iter()
        .filter_map(|p| p.strip_suffix(config::FILE))
        .filter(|r| r.is_empty() || r.ends_with('/'))
        .map(str::to_string)
        .collect();
    out.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    out
}

/// The logbook `path` belongs to, among `roots` (deepest first).
pub fn owner<'a>(roots: &'a [String], path: &str) -> Option<&'a str> {
    roots
        .iter()
        .find(|r| path.starts_with(r.as_str()))
        .map(String::as_str)
}

/// `path` as seen from the folder `root` (which ends `/`, or is `""`).
fn relative_to(root: &str, path: &str) -> String {
    if let Some(r) = path.strip_prefix(root) {
        return r.to_string();
    }
    let depth = root.matches('/').count();
    let mut common = 0;
    let rp: Vec<&str> = root.trim_end_matches('/').split('/').collect();
    let pp: Vec<&str> = path.split('/').collect();
    while common < rp.len() && common + 1 < pp.len() && rp[common] == pp[common] {
        common += 1;
    }
    format!("{}{}", "../".repeat(depth - common), pp[common..].join("/"))
}

/// One logbook of a source, read: the logbook and its records.
pub struct Loaded {
    /// Its folder in the source: `""` or ending `/`.
    pub prefix: String,
    pub logbook: Logbook,
    pub tree: Tree,
    /// Its timestamp tokens' paths, from its root.
    pub tokens: Vec<String>,
    /// The CA certificates it trusts for its tokens: their paths, from its root.
    pub certificates: Vec<String>,
}

/// Read every logbook of a source.
pub fn load(src: &dyn Source) -> Result<Vec<Loaded>, String> {
    let paths = src.paths()?;
    let roots = roots(&paths);
    let mut out = Vec::new();
    for root in &roots {
        let own: Vec<&String> = paths
            .iter()
            .filter(|p| owner(&roots, p) == Some(root.as_str()))
            .collect();
        let rel = |p: &str| p[root.len()..].to_string();
        let kind_paths: Vec<String> = own
            .iter()
            .filter(|p| rel(p).starts_with(&format!("{}/", kinds::SCHEMAS)))
            .map(|p| p.to_string())
            .collect();
        let record_paths: Vec<String> = own
            .iter()
            .filter(|p| record::is_record_path(&rel(p)))
            .map(|p| p.to_string())
            .collect();
        let mut want = vec![format!("{root}{}", config::FILE)];
        want.extend(kind_paths.iter().cloned());
        want.extend(record_paths.iter().cloned());
        let texts = src.read(&want)?;
        let config = texts[0].clone().unwrap_or_default();
        let kinds: Vec<(String, String)> = kind_paths
            .iter()
            .zip(&texts[1..=kind_paths.len()])
            .filter_map(|(p, t)| t.as_ref().map(|t| (rel(p), t.clone())))
            .collect();
        let logbook = Logbook::from_files(
            src.root().join(root.trim_end_matches('/')),
            &config,
            kinds.iter().map(|(p, t)| (p.as_str(), t.as_str())),
        );
        let records = record_paths
            .iter()
            .zip(&texts[1 + kind_paths.len()..])
            .filter_map(|(p, t)| t.as_ref().map(|t| (rel(p), t.clone())));
        let others = paths
            .iter()
            .filter(|p| {
                !(owner(&roots, p) == Some(root.as_str()) && record::is_record_path(&rel(p)))
            })
            .map(|p| relative_to(root, p));
        let tree = Tree::build(records, others);
        let tokens = own
            .iter()
            .map(|p| rel(p))
            .filter(|r| timestamps::token_id(r).is_some())
            .collect();
        let certificates = own
            .iter()
            .map(|p| rel(p))
            .filter(|r| timestamps::is_certificate(r))
            .collect();
        out.push(Loaded {
            prefix: root.clone(),
            logbook,
            tree,
            tokens,
            certificates,
        });
    }
    Ok(out)
}

/// Problems with logbook-relative paths, given paths from the source's root.
fn rebase(mut problems: Vec<Problem>, prefix: &str) -> Vec<Problem> {
    for p in &mut problems {
        p.path = format!("{prefix}{}", p.path);
    }
    problems
}

/// Every problem in every logbook of a source, by path from the source's root: every rule,
/// and every timestamp token read against its entry. Where a logbook's blob store is on disk,
/// blobs it lacks are reported too.
pub fn check(src: &dyn Source) -> Result<Vec<Problem>, String> {
    let mut out = Vec::new();
    for l in load(src)? {
        let store = crate::blobs::Store::of(&l.logbook);
        let store = store.exists().then_some(&store);
        let mut found = gate::check_tree_with(&l.logbook, &l.tree, store);
        found.extend(missing_tokens(&l));
        found.extend(read_tokens(src, &l, &l.tokens)?.1);
        out.extend(rebase(found, &l.prefix));
    }
    gate::sort(&mut out);
    Ok(out)
}

/// `ox logbook verify` and `ox-gate verify` over a source's files: every rule; every blob a
/// record names in the store and hashing to its name, with every result table valid; and
/// every timestamp token covering its entry and signed by an authority the logbook trusts. A
/// missing or altered blob is an error here, where checking on save only warns. For the
/// history too, [`verify_dir`].
pub fn verify(src: &dyn Source) -> Result<Vec<Problem>, String> {
    let mut out = Vec::new();
    for l in load(src)? {
        let store = crate::blobs::Store::of(&l.logbook);
        let mut found = gate::check_tree(&l.logbook, &l.tree);
        found.extend(crate::blobs::verify(&l.logbook, &store, &l.tree));
        found.extend(missing_tokens(&l));
        found.extend(verify_tokens(src, &l)?);
        out.extend(rebase(found, &l.prefix));
    }
    gate::sort(&mut out);
    out.dedup();
    Ok(out)
}

/// [`verify`] over a folder, and [`verify_history`] over its repository's history when it is
/// in one: the problems, and whether the history was checked.
pub fn verify_dir(dir: &Path) -> Result<(Vec<Problem>, bool), String> {
    let mut out = verify(&Dir(dir.to_path_buf()))?;
    let history = verify_history(dir)?;
    let checked = history.is_some();
    out.extend(history.into_iter().flatten());
    gate::sort(&mut out);
    out.dedup();
    Ok((out, checked))
}

// ---------------------------------------------------------------------------------------------
// Timestamp tokens (OX-164)

/// LB702: every sealed entry without a token, in a logbook that names an authority. By path
/// from the logbook's root.
fn missing_tokens(l: &Loaded) -> Vec<Problem> {
    if l.logbook.config.timestamps.authorities.is_empty() {
        return Vec::new();
    }
    let have: std::collections::HashSet<&str> = l
        .tokens
        .iter()
        .filter_map(|p| timestamps::token_id(p))
        .collect();
    l.tree
        .records
        .iter()
        .filter(|r| r.is_sealed() && !have.contains(r.id.as_str()))
        .map(|r| {
            Problem::new(
                Rule::TimestampMissing,
                &r.path,
                "sealed, not yet timestamped: Ox asks the logbook's timestamp authority for its token when it commits, as `ox logbook timestamp` does",
            )
        })
        .collect()
}

/// A token, by its path from the logbook's root, against the logbook's records: what it says,
/// or what is wrong with it (LB703).
pub fn check_token(tree: &Tree, path: &str, bytes: Option<&[u8]>) -> Result<Token, Problem> {
    let bad = |m: String| Problem::new(Rule::TimestampInvalid, path, m);
    let id = timestamps::token_id(path).ok_or_else(|| bad("not a token's name".into()))?;
    let bytes = bytes.ok_or_else(|| bad("the token cannot be read".into()))?;
    let rec = tree
        .record(id)
        .ok_or_else(|| bad(format!("{id} is no entry of this logbook")))?;
    if !rec.is_sealed() {
        return Err(bad(format!(
            "{id} is not sealed: an entry is timestamped when it is sealed"
        )));
    }
    timestamps::check(bytes, &rec.hash).map_err(|e| bad(format!("{e} ({})", rec.path)))
}

/// Some of a logbook's tokens (paths from its root), read from `src` and checked against its
/// records: those that pass, with their bytes, and the problems of the others (by path from
/// the logbook's root).
#[allow(clippy::type_complexity)]
fn read_tokens(
    src: &dyn Source,
    l: &Loaded,
    which: &[String],
) -> Result<(Vec<(String, Token, Vec<u8>)>, Vec<Problem>), String> {
    let full: Vec<String> = which.iter().map(|p| format!("{}{p}", l.prefix)).collect();
    let bytes = if full.is_empty() {
        Vec::new()
    } else {
        src.bytes(&full)?
    };
    let mut good = Vec::new();
    let mut bad = Vec::new();
    for (p, b) in which.iter().zip(bytes) {
        match check_token(&l.tree, p, b.as_deref()) {
            Ok(t) => good.push((p.clone(), t, b.unwrap_or_default())),
            Err(e) => bad.push(e),
        }
    }
    Ok((good, bad))
}

/// Every token of a logbook, checked against its entry, and its signature against the CA
/// certificates the logbook keeps, through the `openssl` program.
fn verify_tokens(src: &dyn Source, l: &Loaded) -> Result<Vec<Problem>, String> {
    let (good, mut out) = read_tokens(src, l, &l.tokens)?;
    if good.is_empty() {
        return Ok(out);
    }
    let certs: Vec<String> = l
        .certificates
        .iter()
        .map(|p| format!("{}{p}", l.prefix))
        .collect();
    let pem: String = src.read(&certs)?.into_iter().flatten().collect();
    let place = gate::TIMESTAMPS;
    let n = good.len();
    let tokens = if n == 1 { "1 token" } else { "tokens" };
    if !pem.contains("-----BEGIN CERTIFICATE-----") {
        out.push(Problem::new(
            Rule::TimestampInvalid,
            place,
            format!("{tokens}' signatures cannot be checked: the logbook keeps no certificate of its timestamp authority. Add the authority's CA certificate as {place}/<name>.pem"),
        ));
        return Ok(out);
    }
    if !timestamps::openssl_available() {
        out.push(Problem::new(
            Rule::TimestampInvalid,
            place,
            format!("{tokens}' signatures cannot be checked here: the `openssl` program, which checks them, is not installed"),
        ));
        return Ok(out);
    }
    let ca = timestamps::Scratch::new(pem.as_bytes(), "pem")
        .map_err(|e| format!("a file for the certificates: {e}"))?;
    let root = src.root();
    let checked = in_parallel(&good, |(p, tok, bytes)| {
        let on_disk = root.join(format!("{}{p}", l.prefix));
        let scratch;
        let file = if std::fs::read(&on_disk).is_ok_and(|b| b == *bytes) {
            on_disk.as_path()
        } else {
            scratch = timestamps::Scratch::new(bytes, "tsr")
                .map_err(|e| Problem::new(Rule::TimestampInvalid, p, e.to_string()))?;
            scratch.path()
        };
        timestamps::verify_signature(file, tok, ca.path())
            .map_err(|e| Problem::new(Rule::TimestampInvalid, p, e))
    });
    out.extend(checked.into_iter().filter_map(Result::err));
    Ok(out)
}

fn short(c: &str) -> &str {
    &c[..c.len().min(10)]
}

/// The gate over a range of commits, `old..new` (or every commit up to `new`), read through the
/// `git` program.
pub fn check_range(repo: &Path, range: &str) -> Result<Vec<Problem>, String> {
    let (base, tip) = match range.split_once("..") {
        Some((a, b)) => (Some(a), b),
        None => (None, range),
    };
    let tip = if tip.is_empty() { "HEAD" } else { tip };
    let hide: Vec<String> = base.map(str::to_string).into_iter().collect();
    check_commits(&GitProgram(repo.to_path_buf()), tip, &hide)
}

/// What walking a range of commits found.
struct Walked<'a> {
    /// The rules about changes, broken by a commit against a parent.
    problems: Vec<Problem>,
    /// The range's last tree, read.
    last: Vec<Loaded>,
    /// The commits that change a logbook, each with the first logbook it changes.
    touched: Vec<(String, String)>,
    /// Tokens the range adds: their logbook, path in it, and object.
    added_tokens: Vec<(String, String, String)>,
    history: &'a dyn History,
}

/// Each commit reachable from `tip` and from none of `hide`, against each of its parents.
fn walk<'a>(h: &'a dyn History, tip: &str, hide: &[String]) -> Result<Walked<'a>, String> {
    let final_tree = Commit::open(h, tip)?;
    let final_loaded = load(&final_tree)?;
    let (list, boundary) = h.commits(tip, hide)?;
    let mut all_roots: Vec<String> = final_loaded.iter().map(|l| l.prefix.clone()).collect();
    // A logbook the range removed is still one in the commits before it.
    for b in &boundary {
        all_roots.extend(roots(&Commit::open(h, b)?.paths()?));
    }
    all_roots.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    all_roots.dedup();
    let lb_of: HashMap<&str, &Logbook> = final_loaded
        .iter()
        .map(|l| (l.prefix.as_str(), &l.logbook))
        .collect();
    let mut out = Vec::new();
    let mut touched = Vec::new();
    let mut added_tokens: Vec<(String, String, String)> = Vec::new();
    let mut used_cache: HashMap<(String, String), Vec<Loaded>> = HashMap::new();
    for c in &list {
        let pairs: Vec<Option<&str>> = if c.parents.is_empty() {
            vec![None]
        } else {
            c.parents.iter().map(|p| Some(p.as_str())).collect()
        };
        let mut first_root: Option<String> = None;
        for parent in pairs {
            let ch = h.diff(parent, &c.id)?;
            for x in &ch {
                let Some(root) = owner(&all_roots, &x.path) else {
                    continue;
                };
                first_root.get_or_insert_with(|| root.to_string());
                let rel = &x.path[root.len()..];
                if let (None, Some(new)) = (&x.old, &x.new)
                    && timestamps::token_id(rel).is_some()
                    && !added_tokens.iter().any(|(r, p, _)| r == root && p == rel)
                {
                    added_tokens.push((root.to_string(), rel.to_string(), new.clone()));
                }
            }
            let mut found = check_changes(h, &all_roots, &lb_of, &ch, parent, &mut used_cache)?;
            for p in &mut found {
                p.message = format!("in commit {}: {}", short(&c.id), p.message);
            }
            out.extend(found);
        }
        if let Some(r) = first_root {
            touched.push((c.id.clone(), r));
        }
    }
    Ok(Walked {
        problems: out,
        last: final_loaded,
        touched,
        added_tokens,
        history: h,
    })
}

impl Walked<'_> {
    /// LB701: each commit that changes a logbook and carries no signature, on the logbook's
    /// config.
    fn unsigned(&self) -> Result<Vec<Problem>, String> {
        let ids: Vec<String> = self.touched.iter().map(|(id, _)| id.clone()).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let signed = self.history.signed(&ids)?;
        Ok(self
            .touched
            .iter()
            .zip(signed)
            .filter(|(_, s)| !s)
            .map(|((id, root), _)| {
                Problem::new(
                    Rule::UnsignedCommit,
                    &format!("{root}{}", config::FILE),
                    format!(
                        "commit {} is not signed: a commit to a logbook is signed with its author's SSH key (Ox signs them; with git, commit -S)",
                        short(id)
                    ),
                )
            })
            .collect())
    }

    /// LB703: each token the range adds, against its entry in the last tree.
    fn added_tokens(&self) -> Result<Vec<Problem>, String> {
        let oids: Vec<String> = self
            .added_tokens
            .iter()
            .map(|(_, _, o)| o.clone())
            .collect();
        let bytes = self.history.objects(&oids)?;
        let mut out = Vec::new();
        for ((root, rel, _), b) in self.added_tokens.iter().zip(bytes) {
            let Some(l) = self.last.iter().find(|l| l.prefix == *root) else {
                continue;
            };
            if let Err(mut p) = check_token(&l.tree, rel, Some(&b)) {
                p.path = format!("{root}{}", p.path);
                out.push(p);
            }
        }
        Ok(out)
    }
}

/// The gate over the commits reachable from `tip` and from none of `hide`: each commit against
/// each of its parents for the rules about changes, whether each commit to a logbook is signed
/// (LB701, a warning), and each token the commits add; then `tip`'s tree for the rest.
pub fn check_commits(h: &dyn History, tip: &str, hide: &[String]) -> Result<Vec<Problem>, String> {
    let w = walk(h, tip, hide)?;
    let mut out = w.unsigned()?;
    out.extend(w.added_tokens()?);
    out.extend(check_loaded(&w.last));
    out.extend(w.problems);
    gate::sort(&mut out);
    out.dedup();
    Ok(out)
}

/// `verify` over the history of the repository `dir` is in, offline: every commit up to `HEAD`
/// against its parents, as a push of all of them would be checked; whether each commit to a
/// logbook is signed (LB701), and whether each signature verifies, as Git checks it (LB704);
/// and each token the history adds. `None` when `dir` is in no repository (or there is no
/// `git` program). Paths are from `dir`, and problems outside it are left out.
pub fn verify_history(dir: &Path) -> Result<Option<Vec<Problem>>, String> {
    let Ok(out) = git(
        dir,
        &["rev-parse", "--show-toplevel", "--show-prefix"],
        None,
    ) else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&out).to_string();
    let mut lines = text.lines();
    let top = PathBuf::from(lines.next().unwrap_or_default());
    let prefix = lines.next().unwrap_or("").to_string();
    let h = GitProgram(top.clone());
    if h.git(&["rev-parse", "--verify", "-q", "HEAD^{commit}"])
        .is_err()
    {
        return Ok(Some(Vec::new()));
    }
    let w = walk(&h, "HEAD", &[])?;
    let mut found = w.unsigned()?;
    found.extend(w.added_tokens()?);
    found.extend(signatures(&top, &w.touched)?);
    found.extend(w.problems);
    let mut out: Vec<Problem> = found
        .into_iter()
        .filter_map(|mut p| {
            p.path = p.path.strip_prefix(&prefix)?.to_string();
            Some(p)
        })
        .collect();
    gate::sort(&mut out);
    out.dedup();
    Ok(Some(out))
}

/// LB704: each signed commit (of `commits`, with its logbook) whose signature Git does not
/// verify. SSH signatures are checked against the key in them: whose key it is waits for the
/// logbook's own list of people (phase C), so Git is given an empty list of allowed signers.
fn signatures(repo: &Path, commits: &[(String, String)]) -> Result<Vec<Problem>, String> {
    if commits.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = commits.iter().map(|(id, _)| id.clone()).collect();
    let h = GitProgram(repo.to_path_buf());
    let signed = h.signed(&ids)?;
    let ids: Vec<&String> = ids
        .iter()
        .zip(signed)
        .filter_map(|(id, s)| s.then_some(id))
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let none = timestamps::Scratch::new(b"", "signers")
        .map_err(|e| format!("a file for Git's allowed signers: {e}"))?;
    let setting = format!("gpg.ssh.allowedSignersFile={}", none.path().display());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunks: Vec<Vec<&String>> = ids
        .chunks(ids.len().div_ceil(threads).max(16))
        .map(<[_]>::to_vec)
        .collect();
    let states = std::thread::scope(|s| {
        let parts: Vec<_> = chunks
            .iter()
            .map(|c| {
                let input: String = c.iter().map(|id| format!("{id}\n")).collect();
                let setting = &setting;
                s.spawn(move || {
                    git(
                        repo,
                        &[
                            "-c",
                            setting,
                            "log",
                            "--no-walk=unsorted",
                            "--stdin",
                            "--format=%H %G?",
                        ],
                        Some(input.as_bytes()),
                    )
                })
            })
            .collect();
        parts
            .into_iter()
            .map(|p| p.join().unwrap_or_else(|_| Err("git log panicked".into())))
            .collect::<Result<Vec<_>, String>>()
    })?;
    let mut state: HashMap<String, String> = HashMap::new();
    for out in states {
        for line in String::from_utf8_lossy(&out).lines() {
            if let Some((id, st)) = line.split_once(' ') {
                state.insert(id.to_string(), st.to_string());
            }
        }
    }
    let mut out = Vec::new();
    for (id, root) in commits {
        let Some(st) = state.get(id) else {
            continue;
        };
        let at = format!("{root}{}", config::FILE);
        let c = short(id);
        let p = match st.as_str() {
            "G" | "U" => continue,
            "B" => Problem::new(
                Rule::SignatureInvalid,
                &at,
                format!("commit {c}'s signature does not verify: the commit is not what was signed"),
            ),
            "X" | "Y" => Problem::new(
                Rule::SignatureInvalid,
                &at,
                format!("commit {c} is signed with an expired key or signature"),
            )
            .severity(crate::rules::Severity::Warning),
            "R" => Problem::new(
                Rule::SignatureInvalid,
                &at,
                format!("commit {c} is signed with a revoked key"),
            ),
            _ => Problem::new(
                Rule::SignatureInvalid,
                &at,
                format!("commit {c}'s signature cannot be checked here (an OpenPGP or X.509 signature needs its key in this machine's keyring)"),
            )
            .severity(crate::rules::Severity::Warning),
        };
        out.push(p);
    }
    Ok(out)
}

/// Every rule but those about changes, over every logbook read.
fn check_loaded(loaded: &[Loaded]) -> Vec<Problem> {
    let mut out = Vec::new();
    for l in loaded {
        let mut found = gate::check_tree(&l.logbook, &l.tree);
        found.extend(missing_tokens(l));
        out.extend(rebase(found, &l.prefix));
    }
    out
}

/// The gate over what is staged in a repository (the `pre-commit` hook): the staged files
/// against the last commit's, then the staged tree. Needs the `git` program.
pub fn check_staged(repo: &Path) -> Result<Vec<Problem>, String> {
    let h = GitProgram(repo.to_path_buf());
    let tree = h.git(&["write-tree"])?.trim().to_string();
    let head = h
        .git(&["rev-parse", "--verify", "-q", "HEAD^{commit}"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let staged = Commit::open(&h, &tree)?;
    let loaded = load(&staged)?;
    let mut all_roots: Vec<String> = loaded.iter().map(|l| l.prefix.clone()).collect();
    if let Some(head) = &head {
        all_roots.extend(roots(&Commit::open(&h, head)?.paths()?));
    }
    all_roots.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    all_roots.dedup();
    let lb_of: HashMap<&str, &Logbook> = loaded
        .iter()
        .map(|l| (l.prefix.as_str(), &l.logbook))
        .collect();
    let changes = h.diff(head.as_deref(), &tree)?;
    let mut out = check_changes(
        &h,
        &all_roots,
        &lb_of,
        &changes,
        head.as_deref(),
        &mut HashMap::new(),
    )?;
    out.extend(check_loaded(&loaded));
    for l in &loaded {
        let added: Vec<String> = changes
            .iter()
            .filter(|c| c.old.is_none() && c.new.is_some())
            .filter(|c| owner(&all_roots, &c.path) == Some(l.prefix.as_str()))
            .map(|c| c.path[l.prefix.len()..].to_string())
            .filter(|r| timestamps::token_id(r).is_some())
            .collect();
        out.extend(rebase(read_tokens(&staged, l, &added)?.1, &l.prefix));
    }
    gate::sort(&mut out);
    out.dedup();
    Ok(out)
}

/// Git's "no object" ID: all zeros.
fn is_zero(oid: &str) -> bool {
    !oid.is_empty() && oid.bytes().all(|b| b == b'0')
}

/// The gate over a push (the `pre-push` hook): Git gives one line per ref, `<local ref> <local
/// oid> <remote ref> <remote oid>`. Each pushed commit the remote lacks is checked, against
/// the remote's commit where this repository has it, else against every commit known to be on
/// the remote. A deleted ref is the remote's business (its protected branch).
pub fn check_push(repo: &Path, remote: &str, lines: &str) -> Result<Vec<Problem>, String> {
    let h = GitProgram(repo.to_path_buf());
    let mut out = Vec::new();
    for line in lines.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [_, local, _, theirs] = f[..] else {
            continue;
        };
        if is_zero(local) {
            continue;
        }
        let known = !is_zero(theirs)
            && h.git(&["cat-file", "-e", &format!("{theirs}^{{commit}}")])
                .is_ok();
        let hide: Vec<String> = if known {
            vec![theirs.to_string()]
        } else {
            h.git(&[
                "for-each-ref",
                "--format=%(objectname)",
                &format!("refs/remotes/{remote}/"),
            ])?
            .lines()
            .map(str::to_string)
            .collect()
        };
        out.extend(check_commits(&h, local, &hide)?);
    }
    gate::sort(&mut out);
    out.dedup();
    Ok(out)
}

/// The gate on a server (the `pre-receive` hook of a bare repository): Git gives one line per
/// ref, `<old oid> <new oid> <ref>`. Each new commit is checked, and each ref's new tree. A
/// repository refuses force pushes and deletions by its own settings (`receive.denyNonFastForwards`
/// and `receive.denyDeletes`), or the Git host's protected branch.
pub fn check_receive(repo: &Path, lines: &str) -> Result<Vec<Problem>, String> {
    let h = GitProgram(repo.to_path_buf());
    let mut out = Vec::new();
    for line in lines.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [_, new, _] = f[..] else {
            continue;
        };
        if is_zero(new) {
            continue;
        }
        // The refs are not updated yet: what they reach is on the server already.
        out.extend(check_commits(&h, new, &["--all".to_string()])?);
    }
    gate::sort(&mut out);
    out.dedup();
    Ok(out)
}

fn parse_blob(path: &str, text: &Option<String>) -> Option<Record> {
    match record::parse(path, text.as_deref()?) {
        Parsed::Record(r) => Some(*r),
        _ => None,
    }
}

fn check_changes(
    h: &dyn History,
    roots: &[String],
    lb_of: &HashMap<&str, &Logbook>,
    changes: &[Change],
    parent: Option<&str>,
    used_cache: &mut HashMap<(String, String), Vec<Loaded>>,
) -> Result<Vec<Problem>, String> {
    let mut out = Vec::new();
    let default_lb = Logbook::from_files(PathBuf::new(), "", []);
    let mine: Vec<(&str, &Change)> = changes
        .iter()
        .filter_map(|c| owner(roots, &c.path).map(|r| (r, c)))
        .collect();
    // Read both sides of every change to a logbook's file, at once.
    let mut oids: Vec<String> = Vec::new();
    for (_, c) in &mine {
        oids.extend(c.old.iter().cloned());
        oids.extend(c.new.iter().cloned());
    }
    let blobs = h.objects(&oids)?;
    // Files of a blob store in Git (kept by Git LFS) are read as bytes.
    let stored: std::collections::HashSet<&String> = mine
        .iter()
        .filter(|(root, c)| {
            let lb = lb_of.get(root).copied().unwrap_or(&default_lb);
            crate::blobs::named_by_path(lb, &c.path[root.len()..]).is_some()
        })
        .filter_map(|(_, c)| c.new.as_ref())
        .collect();
    let mut text: HashMap<String, Option<String>> = HashMap::new();
    let mut raw: HashMap<String, Vec<u8>> = HashMap::new();
    for (o, b) in oids.iter().zip(blobs) {
        if stored.contains(o) {
            raw.insert(o.clone(), b);
            continue;
        }
        text.insert(o.clone(), String::from_utf8(b).ok());
    }
    // Records on the new side, by logbook and ID, to follow a record that moved.
    let mut new_by_id: HashMap<(String, String), Record> = HashMap::new();
    for (root, c) in &mine {
        let rel = &c.path[root.len()..];
        if let Some(n) = &c.new
            && let Some(r) = parse_blob(rel, text.get(n).unwrap_or(&None))
        {
            new_by_id.insert((root.to_string(), r.id.clone()), r);
        }
    }
    for (root, c) in &mine {
        let rel = &c.path[root.len()..];
        // A logbook gone by the end of the range is judged by the default config.
        let lb = lb_of.get(root).copied().unwrap_or(&default_lb);
        let place = |mut p: Problem| {
            p.path = format!("{root}{}", p.path);
            p
        };
        if let Some(name) = crate::blobs::named_by_path(lb, rel) {
            // A blob in Git: its bytes, or its Git LFS pointer, must be the blob it is named.
            if let Some(n) = &c.new
                && c.old != c.new
            {
                let bytes = raw.get(n).map(Vec::as_slice).unwrap_or_default();
                let (is, how) = match crate::blobs::lfs_pointer(bytes) {
                    Some(p) => (p, "its Git LFS pointer names"),
                    None => (crate::hash::sha256(bytes), "its bytes hash to"),
                };
                if is != name {
                    out.push(Problem::new(
                        crate::rules::Rule::BlobHash,
                        &c.path,
                        format!(
                            "this file of the blob store is not the blob its name says: {how} {is}"
                        ),
                    ));
                }
            }
            continue;
        }
        if let Some(k) = gate::kind_of_file(rel)
            && c.old.is_some()
            && c.old != c.new
        {
            // A kind file changed or went: was it used in the parent?
            let key = (parent.unwrap_or("").to_string(), root.to_string());
            if !used_cache.contains_key(&key) {
                let loaded = match parent {
                    Some(p) => load(&Commit::open(h, p)?)?,
                    None => Vec::new(),
                };
                used_cache.insert(key.clone(), loaded);
            }
            if let Some(l) = used_cache[&key].iter().find(|l| l.prefix == *root)
                && let Some(row) = crate::tree::Records::using_kind(&l.tree, &k)
            {
                out.push(Problem::new(
                    crate::rules::Rule::SchemaChanged,
                    &c.path,
                    format!("`{k}` is used by {}: a kind never changes once used. Add its next version instead", row.id),
                ));
            }
            continue;
        }
        if rel.starts_with(&format!("{}/", gate::TIMESTAMPS)) && c.old.is_some() && c.old != c.new {
            out.push(Problem::new(
                crate::rules::Rule::TimestampChanged,
                &c.path,
                "a timestamp token is written once and never changes",
            ));
            continue;
        }
        let Some(o) = &c.old else {
            continue;
        };
        let Some(old) = parse_blob(rel, text.get(o).unwrap_or(&None)) else {
            continue;
        };
        let new = new_by_id.get(&(root.to_string(), old.id.clone()));
        out.extend(gate::check_change(lb, &old, new).into_iter().map(place));
    }
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests;
