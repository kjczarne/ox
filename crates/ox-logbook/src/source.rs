//! Reading logbooks' files, from a folder or from a Git commit (through a [`History`]: the `git`
//! program, with no library, index or working tree, so hooks and CI need nothing else; or
//! libgit2 in Ox), and the gate over every logbook in them: a tree, a range of commits, what is
//! staged, a push and a server's receiving end (OX-163).

use crate::Logbook;
use crate::config;
use crate::gate;
use crate::kinds;
use crate::record::{self, Parsed, Record};
use crate::rules::Problem;
use crate::tree::Tree;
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
        out.push(Loaded {
            prefix: root.clone(),
            logbook,
            tree,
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

/// Every problem in every logbook of a source, by path from the source's root. Where a
/// logbook's blob store is on disk, blobs it lacks are reported too.
pub fn check(src: &dyn Source) -> Result<Vec<Problem>, String> {
    let mut out = Vec::new();
    for l in load(src)? {
        let store = crate::blobs::Store::of(&l.logbook);
        let store = store.exists().then_some(&store);
        out.extend(rebase(
            gate::check_tree_with(&l.logbook, &l.tree, store),
            &l.prefix,
        ));
    }
    gate::sort(&mut out);
    Ok(out)
}

/// `ox logbook verify` and `ox-gate verify`: every rule, and every blob a record names in the
/// store and hashing to its name, with every result table valid. A missing or altered blob is
/// an error here, where checking on save only warns.
pub fn verify(src: &dyn Source) -> Result<Vec<Problem>, String> {
    let mut out = Vec::new();
    for l in load(src)? {
        let store = crate::blobs::Store::of(&l.logbook);
        let mut found = gate::check_tree(&l.logbook, &l.tree);
        found.extend(crate::blobs::verify(&l.logbook, &store, &l.tree));
        out.extend(rebase(found, &l.prefix));
    }
    gate::sort(&mut out);
    out.dedup();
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

/// The gate over the commits reachable from `tip` and from none of `hide`: each commit against
/// each of its parents for the rules about changes, then `tip`'s tree for the rest.
pub fn check_commits(h: &dyn History, tip: &str, hide: &[String]) -> Result<Vec<Problem>, String> {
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
    let mut used_cache: HashMap<(String, String), Vec<Loaded>> = HashMap::new();
    for c in &list {
        let pairs: Vec<Option<&str>> = if c.parents.is_empty() {
            vec![None]
        } else {
            c.parents.iter().map(|p| Some(p.as_str())).collect()
        };
        for parent in pairs {
            let ch = h.diff(parent, &c.id)?;
            let mut found = check_changes(h, &all_roots, &lb_of, &ch, parent, &mut used_cache)?;
            for p in &mut found {
                p.message = format!("in commit {}: {}", short(&c.id), p.message);
            }
            out.extend(found);
        }
    }
    out.extend(check_loaded(&final_loaded));
    gate::sort(&mut out);
    out.dedup();
    Ok(out)
}

/// Every rule but those about changes, over every logbook read.
fn check_loaded(loaded: &[Loaded]) -> Vec<Problem> {
    let mut out = Vec::new();
    for l in loaded {
        out.extend(rebase(gate::check_tree(&l.logbook, &l.tree), &l.prefix));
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
    let mut text: HashMap<String, Option<String>> = HashMap::new();
    for (o, b) in oids.iter().zip(blobs) {
        text.insert(o.clone(), String::from_utf8(b).ok());
    }
    // Records on the new side, by logbook and ID, to follow a record that moved.
    let mut new_by_id: HashMap<(String, String), Record> = HashMap::new();
    for (root, c) in &mine {
        let rel = &c.path[root.len()..];
        if let Some(n) = &c.new
            && let Some(r) = parse_blob(rel, &text[n])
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
        let Some(old) = parse_blob(rel, &text[o]) else {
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
