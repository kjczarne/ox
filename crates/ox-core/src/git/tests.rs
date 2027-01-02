use super::*;
use std::io::{BufRead, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::Arc;

/// A remote (bare), the vault's clone `a` and another device's clone `b`, with `Note.md`,
/// `Old.md` and `Other.md` committed and pushed.
fn repos() -> (tempfile::TempDir, PathBufs) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let remote = root.join("remote.git");
    let a = root.join("a");
    let b = root.join("b");
    std::fs::create_dir_all(&remote).unwrap();
    git_cmd(&remote, &["init", "-q", "--bare", "-b", "main"]);
    std::fs::create_dir_all(&a).unwrap();
    git_cmd(&a, &["init", "-q", "-b", "main"]);
    test_repo_config(&a);
    std::fs::write(a.join("Note.md"), "# Note\n\nfirst line\n\nsecond line\n").unwrap();
    std::fs::write(a.join("Old.md"), "old\n").unwrap();
    std::fs::write(a.join("Other.md"), "other\n").unwrap();
    git_cmd(&a, &["add", "-A"]);
    git_cmd(&a, &["commit", "-q", "-m", "start"]);
    git_cmd(&a, &["remote", "add", "origin", remote.to_str().unwrap()]);
    git_cmd(&a, &["push", "-q", "-u", "origin", "main"]);
    git_cmd(&root, &["clone", "-q", remote.to_str().unwrap(), "b"]);
    test_repo_config(&b);
    (d, PathBufs { remote, a, b })
}

struct PathBufs {
    remote: std::path::PathBuf,
    a: std::path::PathBuf,
    b: std::path::PathBuf,
}

fn settings_for(backend: &str) -> Settings {
    Settings {
        enabled: true,
        backend: backend.into(),
        message: DEFAULT_MESSAGE.into(),
        ..Default::default()
    }
}

/// Another device changes a file and pushes.
fn other_device(b: &Path, file: &str, text: &str) {
    git_cmd(b, &["pull", "-q", "--rebase"]);
    std::fs::write(b.join(file), text).unwrap();
    git_cmd(b, &["add", "-A"]);
    git_cmd(b, &["commit", "-q", "-m", &format!("elsewhere: {file}")]);
    git_cmd(b, &["push", "-q"]);
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn backend_round_trip(kind: &str) {
    let (_d, r) = repos();
    let b = open(&r.a, &settings_for(kind)).unwrap();
    assert_eq!(b.name(), if kind == "library" { "library" } else { "git" });
    let st = b.status().unwrap();
    assert_eq!(st.branch.as_deref(), Some("main"));
    assert_eq!(st.upstream.as_deref(), Some("origin/main"));
    assert_eq!(
        (st.ahead, st.behind, st.changes.len(), st.has_remote),
        (0, 0, 0, true)
    );
    // Changes: modified, new, deleted.
    std::fs::write(
        r.a.join("Note.md"),
        "# Note\n\nfirst line\n\nsecond line, mine\n",
    )
    .unwrap();
    std::fs::write(r.a.join("New one.md"), "new\n").unwrap();
    std::fs::remove_file(r.a.join("Old.md")).unwrap();
    let st = b.status().unwrap();
    let mut kinds: Vec<(String, &str)> = st
        .changes
        .iter()
        .map(|c| (c.path.clone(), c.kind))
        .collect();
    kinds.sort();
    assert_eq!(
        kinds,
        [
            ("New one.md".into(), "untracked"),
            ("Note.md".into(), "modified"),
            ("Old.md".into(), "deleted")
        ],
        "{kind}"
    );
    b.commit(&committable(&st), "mine", &Author::default())
        .unwrap();
    let st = b.status().unwrap();
    assert_eq!(
        (st.changes.len(), st.ahead),
        (0, 1),
        "{kind}: {:?}",
        st.changes
    );
    b.push(&Creds::default()).unwrap();
    assert_eq!(b.status().unwrap().ahead, 0);
    assert!(git_cmd(&r.remote, &["log", "--format=%s", "-1"]).contains("mine"));
    assert_eq!(
        b.show_head("Note.md").unwrap().unwrap(),
        b"# Note\n\nfirst line\n\nsecond line, mine\n"
    );
    assert_eq!(b.show_head("Old.md").unwrap(), None);
    // Another device's change comes in by fast-forward.
    other_device(&r.b, "Other.md", "other, from b\n");
    b.fetch(&Creds::default()).unwrap();
    assert_eq!(b.status().unwrap().behind, 1);
    assert!(b.rebase(&Author::default()).unwrap().is_empty());
    assert_eq!(read(&r.a.join("Other.md")), "other, from b\n");
    assert_eq!(
        (b.status().unwrap().ahead, b.status().unwrap().behind),
        (0, 0)
    );
    // Both change the same line: the rebase stops with markers in the file.
    other_device(
        &r.b,
        "Note.md",
        "# Note\n\nfirst line, theirs\n\nsecond line, mine\n",
    );
    std::fs::write(
        r.a.join("Note.md"),
        "# Note\n\nfirst line, ours\n\nsecond line, mine\n",
    )
    .unwrap();
    std::fs::write(r.a.join("Other.md"), "other, from b, and a\n").unwrap();
    let st = b.status().unwrap();
    b.commit(&committable(&st), "ours", &Author::default())
        .unwrap();
    b.fetch(&Creds::default()).unwrap();
    let conflicts = b.rebase(&Author::default()).unwrap();
    assert_eq!(conflicts, ["Note.md"], "{kind}");
    let text = read(&r.a.join("Note.md"));
    assert!(
        text.contains("<<<<<<<")
            && text.contains("first line, theirs")
            && text.contains("first line, ours"),
        "{kind}: {text}"
    );
    let st = b.status().unwrap();
    assert_eq!(
        (st.operation, st.conflicts.clone()),
        (Some("rebase"), vec!["Note.md".to_string()]),
        "{kind}"
    );
    assert_eq!(
        st.branch.as_deref(),
        Some("main"),
        "{kind}: the branch being rebased"
    );
    // Resolved: the rebase carries on and finishes.
    std::fs::write(
        r.a.join("Note.md"),
        "# Note\n\nfirst line, both\n\nsecond line, mine\n",
    )
    .unwrap();
    b.mark_resolved("Note.md").unwrap();
    assert!(b.status().unwrap().conflicts.is_empty());
    assert!(
        b.continue_op(&Author::default()).unwrap().is_empty(),
        "{kind}"
    );
    let st = b.status().unwrap();
    assert_eq!(
        (st.operation, st.ahead, st.behind),
        (None, 1, 0),
        "{kind}: {:?}",
        st.changes
    );
    assert_eq!(read(&r.a.join("Other.md")), "other, from b, and a\n");
    b.push(&Creds::default()).unwrap();
    other_device(&r.b, "Old2.md", "x\n");
    assert_eq!(
        read(&r.b.join("Note.md")),
        "# Note\n\nfirst line, both\n\nsecond line, mine\n"
    );
    // A conflict given up: back to before the pull.
    b.fetch(&Creds::default()).unwrap();
    b.rebase(&Author::default()).unwrap();
    other_device(
        &r.b,
        "Note.md",
        "# Note\n\nfirst line, b again\n\nsecond line, mine\n",
    );
    std::fs::write(
        r.a.join("Note.md"),
        "# Note\n\nfirst line, a again\n\nsecond line, mine\n",
    )
    .unwrap();
    b.commit(&["Note.md".into()], "a again", &Author::default())
        .unwrap();
    b.fetch(&Creds::default()).unwrap();
    assert_eq!(b.rebase(&Author::default()).unwrap(), ["Note.md"]);
    b.abort().unwrap();
    let st = b.status().unwrap();
    assert_eq!((st.operation, st.ahead, st.behind), (None, 1, 1), "{kind}");
    assert_eq!(
        read(&r.a.join("Note.md")),
        "# Note\n\nfirst line, a again\n\nsecond line, mine\n"
    );
    // Resolved by taking the remote's version: our commit is left empty, and dropped.
    assert_eq!(b.rebase(&Author::default()).unwrap(), ["Note.md"]);
    std::fs::write(
        r.a.join("Note.md"),
        "# Note\n\nfirst line, b again\n\nsecond line, mine\n",
    )
    .unwrap();
    b.mark_resolved("Note.md").unwrap();
    assert!(
        b.continue_op(&Author::default()).unwrap().is_empty(),
        "{kind}"
    );
    let st = b.status().unwrap();
    assert_eq!((st.operation, st.ahead, st.behind), (None, 0, 0), "{kind}");
}

#[test]
fn the_git_program() {
    backend_round_trip("git");
}

#[test]
fn the_library() {
    backend_round_trip("library");
}

#[test]
fn the_library_fetches_into_a_repository_copied_without_its_empty_folders() {
    let (_d, r) = repos();
    // As a copy that drops empty folders leaves it: no objects/pack.
    let pack = r.a.join(".git/objects/pack");
    for e in std::fs::read_dir(&pack).unwrap().flatten() {
        std::fs::remove_file(e.path()).unwrap();
    }
    std::fs::remove_dir(&pack).unwrap();
    other_device(&r.b, "Other.md", "packed\n");
    let lib = open(&r.a, &settings_for("library")).unwrap();
    lib.fetch(&Creds::default()).unwrap();
    assert_eq!(lib.status().unwrap().behind, 1);
}

fn vault_at(path: &Path, backend: &str) -> Arc<Vault> {
    std::fs::create_dir_all(path.join(".ox")).unwrap();
    std::fs::write(
        path.join(".ox/config.toml"),
        format!("[plugins.git]\nenabled = true\nbackend = \"{backend}\"\n"),
    )
    .unwrap();
    let v = Vault::open(path).unwrap();
    let none = tempfile::tempdir().unwrap();
    v.set_computer_dir(Some(none.path().join("ox")));
    v
}

fn call(v: &Vault, m: &str, p: Value) -> Result<Value, crate::rpc::RpcError> {
    crate::rpc::dispatch(v, m, p)
}

fn sync_through_the_vault(backend: &str) {
    let (_d, r) = repos();
    let v = vault_at(&r.a, backend);
    // The machine's own files are never committed.
    std::fs::write(r.a.join(".ox/workspace.json"), "{}").unwrap();
    std::fs::write(r.a.join(".ox/index.sqlite"), "db").unwrap();
    v.write("Fresh.md", "# Fresh\n", None, false).unwrap();
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(
        st["backend"],
        if backend == "library" {
            "library"
        } else {
            "git"
        }
    );
    let changed: Vec<&str> = st["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert!(
        changed.contains(&"Fresh.md") && changed.contains(&".ox/config.toml"),
        "{changed:?}"
    );
    assert!(
        !changed
            .iter()
            .any(|p| p.contains("workspace") || p.contains("sqlite")),
        "{changed:?}"
    );
    let s = call(&v, "git.sync", json!({})).unwrap();
    assert_eq!(
        (s["committed"].as_u64(), s["pushed"].as_bool()),
        (Some(2), Some(true)),
        "{s}"
    );
    let msg = git_cmd(&r.remote, &["log", "--format=%s", "-1"]);
    assert!(
        msg.starts_with("vault backup: ") && msg.trim().len() > "vault backup: ".len() + 5,
        "{msg}"
    );
    let tracked = git_cmd(&r.remote, &["ls-tree", "-r", "--name-only", "main"]);
    assert!(
        tracked.contains("Fresh.md")
            && tracked.contains(".ox/config.toml")
            && !tracked.contains("workspace")
            && !tracked.contains("sqlite"),
        "{tracked}"
    );
    // Nothing to do: up to date.
    assert_eq!(
        call(&v, "git.sync", json!({})).unwrap()["summary"],
        "Up to date"
    );
    // Conflicts stop the sync; resolving them pushes.
    other_device(
        &r.b,
        "Note.md",
        "# Note\n\nfirst line, theirs\n\nsecond line\n",
    );
    v.write(
        "Note.md",
        "# Note\n\nfirst line, ours\n\nsecond line\n",
        None,
        true,
    )
    .unwrap();
    let s = call(&v, "git.sync", json!({})).unwrap();
    assert_eq!(s["conflicts"], json!(["Note.md"]), "{s}");
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(
        (st["operation"].as_str(), st["pending_push"].as_bool()),
        (Some("rebase"), Some(true))
    );
    assert!(
        v.read("Note.md").unwrap().content.contains("<<<<<<<"),
        "the editors see the markers"
    );
    let e = call(&v, "git.commit", json!({})).unwrap_err();
    assert_eq!(e.code, "conflicts", "no commits while in conflict");
    let r2 = call(
        &v,
        "git.resolve",
        json!({ "path": "Note.md", "content": "# Note\n\nfirst line, both\n\nsecond line\n" }),
    )
    .unwrap();
    assert_eq!(
        (r2["finished"].as_bool(), r2["pushed"].as_bool()),
        (Some(true), Some(true)),
        "{r2}"
    );
    git_cmd(&r.b, &["pull", "-q", "--rebase"]);
    assert_eq!(
        read(&r.b.join("Note.md")),
        "# Note\n\nfirst line, both\n\nsecond line\n"
    );
    assert_eq!(
        v.read("Note.md").unwrap().content,
        "# Note\n\nfirst line, both\n\nsecond line\n"
    );
    // A pull with uncommitted changes asks for a commit first; one with none brings changes in.
    v.write(
        "Note.md",
        "# Note\n\nfirst line, both, again\n\nsecond line\n",
        None,
        true,
    )
    .unwrap();
    assert_eq!(call(&v, "git.pull", json!({})).unwrap_err().code, "dirty");
    let c = call(&v, "git.commit", json!({ "message": "by hand" })).unwrap();
    assert_eq!(c["committed"], 1);
    other_device(&r.b, "Other.md", "pulled in\n");
    let p = call(&v, "git.pull", json!({})).unwrap();
    assert_eq!(p["pulled"], 1, "{p}");
    assert_eq!(
        v.read("Other.md").unwrap().content,
        "pulled in\n",
        "the vault read it again"
    );
    call(&v, "git.push", json!({})).unwrap();
    assert!(git_cmd(&r.remote, &["log", "--format=%s"]).contains("by hand"));
    // The committed version of a file, for comparing.
    let shown = call(&v, "git.show", json!({ "path": "Other.md" })).unwrap();
    assert_eq!(shown["text"], "pulled in\n");
    // Ox's last operation, for the status bar.
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(
        (st["last"]["action"].as_str(), st["last"]["ok"].as_bool()),
        (Some("push"), Some(true))
    );
}

#[test]
fn sync_with_the_git_program() {
    sync_through_the_vault("git");
}

#[test]
fn sync_with_the_library() {
    sync_through_the_vault("library");
}

#[test]
fn settings_in_a_hidden_folder_can_be_in_conflict_and_resolved() {
    let (_d, r) = repos();
    std::fs::create_dir_all(r.a.join(".obsidian")).unwrap();
    std::fs::write(
        r.a.join(".obsidian/app.json"),
        "{\n  \"vimMode\": false\n}\n",
    )
    .unwrap();
    git_cmd(&r.a, &["add", "-A"]);
    git_cmd(&r.a, &["commit", "-q", "-m", "settings"]);
    git_cmd(&r.a, &["push", "-q"]);
    other_device(&r.b, ".obsidian/app.json", "{\n  \"vimMode\": true\n}\n");
    let v = vault_at(&r.a, "git");
    std::fs::write(
        r.a.join(".obsidian/app.json"),
        "{\n  \"vimMode\": \"maybe\"\n}\n",
    )
    .unwrap();
    let s = call(&v, "git.sync", json!({})).unwrap();
    assert_eq!(s["conflicts"], json!([".obsidian/app.json"]), "{s}");
    let t = call(&v, "git.conflict", json!({ "path": ".obsidian/app.json" })).unwrap();
    assert!(t["text"].as_str().unwrap().contains("<<<<<<<"), "{t}");
    assert_eq!(
        call(&v, "git.conflict", json!({ "path": "Note.md" }))
            .unwrap_err()
            .code,
        "git",
        "not in conflict"
    );
    assert_eq!(
        call(&v, "git.resolve", json!({ "path": "../x", "content": "" }))
            .unwrap_err()
            .code,
        "git"
    );
    let done = call(
        &v,
        "git.resolve",
        json!({ "path": ".obsidian/app.json", "content": "{\n  \"vimMode\": true\n}\n" }),
    )
    .unwrap();
    assert_eq!(
        (done["finished"].as_bool(), done["pushed"].as_bool()),
        (Some(true), Some(true)),
        "{done}"
    );
}

#[test]
fn a_vault_in_a_folder_of_the_repository_commits_only_its_own_files() {
    let (_d, r) = repos();
    std::fs::create_dir_all(r.a.join("notes")).unwrap();
    std::fs::write(r.a.join("notes/In.md"), "in\n").unwrap();
    std::fs::write(r.a.join("Outside.md"), "outside\n").unwrap();
    for backend in ["git", "library"] {
        let v = vault_at(&r.a.join("notes"), backend);
        std::fs::write(r.a.join("notes/In.md"), format!("in, {backend}\n")).unwrap();
        let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
        assert_eq!(st["prefix"], "notes/", "{backend}");
        let paths: Vec<&str> = st["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["path"].as_str().unwrap())
            .collect();
        assert!(
            paths.contains(&"In.md") && !paths.iter().any(|p| p.contains("Outside")),
            "{backend}: {paths:?}"
        );
        assert_eq!(
            call(&v, "git.commit", json!({})).unwrap()["committed"],
            2,
            "{backend}"
        );
    }
    let committed = git_cmd(&r.a, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(
        committed.contains("notes/In.md") && !committed.contains("Outside.md"),
        "{committed}"
    );
    assert_eq!(read(&r.a.join("notes/In.md")), "in, library\n");
    assert!(git_cmd(&r.a, &["show", "HEAD:notes/In.md"]).contains("in, library"));
    assert_eq!(
        git_cmd(&r.a, &["status", "--porcelain"]).trim(),
        "?? Outside.md"
    );
}

#[test]
fn not_a_repository_and_the_message_template() {
    let d = tempfile::tempdir().unwrap();
    let v = vault_at(d.path(), "auto");
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(st["problem"]["code"], "no_repo", "{st}");
    let lib = vault_at(d.path(), "library");
    assert_eq!(
        call(&lib, "git.sync", json!({})).unwrap_err().code,
        "no_repo"
    );
    let cfg = v.config();
    let m = message(
        &cfg,
        "backup {{date}} {{time}} on {{hostname}}: {{numFiles}} files",
        3,
    );
    let today = crate::dates::format(
        chrono::Local::now().naive_local(),
        &cfg.templates.date_format,
    );
    assert!(
        m.starts_with(&format!("backup {today} ")) && m.ends_with(": 3 files") && !m.contains("{{"),
        "{m}"
    );
}

/// A Git server over HTTP for the library's transport: `git http-backend` behind Basic
/// authentication (user "me", token "secret"). Returns its base address.
fn http_server(project_root: std::path::PathBuf) -> String {
    http_server_with(project_root, &[("/", "me:secret")])
}

/// The same, with a login of its own for each repository: the first whose path prefix matches.
fn http_server_with(project_root: std::path::PathBuf, logins: &[(&str, &str)]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let logins: Vec<(String, String)> = logins
        .iter()
        .map(|(prefix, login)| {
            (
                prefix.to_string(),
                format!(
                    "Basic {}",
                    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, login)
                ),
            )
        })
        .collect();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut r = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let (mut len, mut auth, mut ctype) = (0usize, String::new(), String::new());
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let (k, val) = h.split_once(':').unwrap_or((h, ""));
                match k.to_ascii_lowercase().as_str() {
                    "content-length" => len = val.trim().parse().unwrap_or(0),
                    "authorization" => auth = val.trim().to_string(),
                    "content-type" => ctype = val.trim().to_string(),
                    _ => {}
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let mut w = stream;
            let target_path = line.split_whitespace().nth(1).unwrap_or("/");
            let expected = logins
                .iter()
                .find(|(prefix, _)| target_path.starts_with(prefix.as_str()))
                .map(|(_, e)| e.as_str())
                .unwrap_or("");
            if auth != expected {
                let _ = write!(
                    w,
                    "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                continue;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or("GET").to_string();
            let target = parts.next().unwrap_or("/");
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            let mut child = std::process::Command::new("git")
                .arg("http-backend")
                .env("GIT_PROJECT_ROOT", &project_root)
                .env("GIT_HTTP_EXPORT_ALL", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("REQUEST_METHOD", &method)
                .env("PATH_INFO", path)
                .env("QUERY_STRING", query)
                .env("CONTENT_TYPE", &ctype)
                .env("CONTENT_LENGTH", len.to_string())
                .env("REMOTE_USER", "me")
                .env("REMOTE_ADDR", "127.0.0.1")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(&body).unwrap();
            let out = child.wait_with_output().unwrap().stdout;
            let split = out
                .windows(4)
                .position(|x| x == b"\r\n\r\n")
                .map(|i| (i, 4))
                .or_else(|| out.windows(2).position(|x| x == b"\n\n").map(|i| (i, 2)))
                .unwrap_or((out.len(), 0));
            let head = String::from_utf8_lossy(&out[..split.0]).into_owned();
            let payload = &out[(split.0 + split.1).min(out.len())..];
            let mut status = "200 OK".to_string();
            let mut headers = String::new();
            for h in head.lines() {
                if let Some(s) = h.strip_prefix("Status:") {
                    status = s.trim().to_string();
                } else if !h.trim().is_empty() {
                    headers.push_str(h.trim());
                    headers.push_str("\r\n");
                }
            }
            let _ = write!(
                w,
                "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = w.write_all(payload);
        }
    });
    base
}

#[test]
fn the_library_over_http_with_a_token() {
    let (_d, r) = repos();
    let base = http_server(r.remote.parent().unwrap().to_path_buf());
    git_cmd(
        &r.a,
        &["remote", "set-url", "origin", &format!("{base}/remote.git")],
    );
    let v = vault_at(&r.a, "library");
    let computer = tempfile::tempdir().unwrap();
    v.set_computer_dir(Some(computer.path().to_path_buf()));
    v.write("Over http.md", "# Over HTTP\n", None, false)
        .unwrap();
    // No token: the server asks for one.
    let e = call(&v, "git.sync", json!({})).unwrap_err();
    assert_eq!(e.code, "auth", "{}", e.message);
    assert!(e.message.contains("token"), "{}", e.message);
    // The token is kept on this device, and works.
    call(
        &v,
        "config.set",
        json!({ "values": { "plugins.git.username": "me", "plugins.git.token": "wrong" } }),
    )
    .unwrap();
    assert_eq!(call(&v, "git.sync", json!({})).unwrap_err().code, "auth");
    call(
        &v,
        "config.set",
        json!({ "values": { "plugins.git.token": "secret" } }),
    )
    .unwrap();
    assert!(!read(&r.a.join(".ox/config.toml")).contains("secret"));
    let s = call(&v, "git.sync", json!({})).unwrap();
    assert_eq!(s["pushed"], true, "{s}");
    assert!(git_cmd(&r.remote, &["ls-tree", "-r", "--name-only", "main"]).contains("Over http.md"));
    // And fetches over it.
    other_device(&r.b, "Other.md", "over http, from b\n");
    let s = call(&v, "git.sync", json!({})).unwrap();
    assert_eq!(s["pulled"], 1, "{s}");
    assert_eq!(read(&r.a.join("Other.md")), "over http, from b\n");
}

/// A bare remote and a repository with these files, committed and pushed.
fn repo_with_remote(remote: &Path, dir: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(remote).unwrap();
    git_cmd(remote, &["init", "-q", "--bare", "-b", "main"]);
    std::fs::create_dir_all(dir).unwrap();
    git_cmd(dir, &["init", "-q", "-b", "main"]);
    test_repo_config(dir);
    for (f, text) in files {
        if let Some(parent) = dir.join(f).parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(dir.join(f), text).unwrap();
    }
    git_cmd(dir, &["add", "-A"]);
    git_cmd(dir, &["commit", "-q", "-m", "start"]);
    git_cmd(dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
    git_cmd(dir, &["push", "-q", "-u", "origin", "main"]);
}

fn vault_with(path: &Path, config: &str) -> Arc<Vault> {
    std::fs::create_dir_all(path.join(".ox")).unwrap();
    std::fs::write(path.join(".ox/config.toml"), config).unwrap();
    let v = Vault::open(path).unwrap();
    let none = tempfile::tempdir().unwrap();
    v.set_computer_dir(Some(none.path().join("ox")));
    v
}

fn changed(st: &Value) -> Vec<String> {
    let mut out: Vec<String> = st["changes"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| c["path"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The vault is a repository; `Team` is a repository of its own inside it, with its own remote;
/// `Daily` is a folder of the vault's repository, synced on its own.
fn several_repositories(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let vault = root.join("vault");
    repo_with_remote(
        &root.join("vault.git"),
        &vault,
        &[
            (".gitignore", ".ox/index.sqlite*\n.ox/workspace.json\n"),
            ("Home.md", "home\n"),
            ("Daily/2026-12-07.md", "today\n"),
        ],
    );
    let team = vault.join("Team");
    repo_with_remote(
        &root.join("team.git"),
        &team,
        &[("Note.md", "# Note\n\nfirst\n\nsecond\n")],
    );
    git_cmd(
        &root,
        &[
            "clone",
            "-q",
            root.join("team.git").to_str().unwrap(),
            "team-b",
        ],
    );
    let team_b = root.join("team-b");
    test_repo_config(&team_b);
    let v = vault_with(
        &vault,
        &format!(
            r#"[plugins.git]
enabled = true
backend = "{backend}"

[[plugins.git.repos]]
folder = ""

[[plugins.git.repos]]
folder = "Team"
name = "Team"
commit_message = "team notes from {{{{hostname}}}}"

[[plugins.git.repos]]
folder = "Daily"
"#
        ),
    );
    v.write("Home.md", "home, changed\n", None, true).unwrap();
    v.write(
        "Team/Note.md",
        "# Note\n\nfirst, mine\n\nsecond\n",
        None,
        true,
    )
    .unwrap();
    v.write("Team/New.md", "new\n", None, false).unwrap();
    v.write("Daily/2026-12-08.md", "tomorrow\n", None, false)
        .unwrap();
    // Someone opened the team's repository as a vault of its own: its index is that machine's.
    std::fs::create_dir_all(team.join(".ox")).unwrap();
    std::fs::write(team.join(".ox/index.sqlite"), "db").unwrap();
    std::fs::write(team.join(".ox/config.toml"), "[editor]\nvim = false\n").unwrap();

    let all = call(&v, "git.status", json!({})).unwrap();
    let repos = all["repos"].as_array().unwrap();
    let names: Vec<&str> = repos.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["vault", "Team", "Daily"], "{backend}");
    assert_eq!(
        changed(&repos[0]),
        [".ox/config.toml", "Home.md"],
        "{backend}: the vault's repository leaves Team (a repository) and Daily (listed) alone"
    );
    assert_eq!(
        changed(&repos[1]),
        ["Team/.ox/config.toml", "Team/New.md", "Team/Note.md"],
        "{backend}: vault paths, and not the machine's own files at any depth"
    );
    assert_eq!(changed(&repos[2]), ["Daily/2026-12-08.md"], "{backend}");
    assert_eq!(repos[2]["prefix"], "Daily/", "{backend}");

    // Which repository, when there are several.
    assert_eq!(
        call(&v, "git.sync", json!({})).unwrap_err().code,
        "which",
        "{backend}"
    );
    assert_eq!(
        call(&v, "git.sync", json!({ "repo": "Elsewhere" }))
            .unwrap_err()
            .code,
        "not_listed"
    );

    let s = call(&v, "git.sync", json!({ "repo": "" })).unwrap();
    assert_eq!(
        (
            s["committed"].as_u64(),
            s["pushed"].as_bool(),
            s["repo"].as_str()
        ),
        (Some(2), Some(true), Some("")),
        "{backend}: {s}"
    );
    let tracked = git_cmd(
        &root.join("vault.git"),
        &["ls-tree", "-r", "--name-only", "main"],
    );
    assert!(
        tracked.contains("Home.md") && !tracked.contains("Team") && !tracked.contains("2026-12-08"),
        "{backend}: {tracked}"
    );
    let s = call(&v, "git.sync", json!({ "repo": "Daily/" })).unwrap();
    assert_eq!(s["committed"], 1, "{backend}: {s}");
    let tracked = git_cmd(
        &root.join("vault.git"),
        &["ls-tree", "-r", "--name-only", "main"],
    );
    assert!(
        tracked.contains("Daily/2026-12-08.md"),
        "{backend}: {tracked}"
    );

    let s = call(&v, "git.sync", json!({ "repo": "Team" })).unwrap();
    assert_eq!(s["committed"], 3, "{backend}: {s}");
    let msg = git_cmd(&root.join("team.git"), &["log", "--format=%s", "-1"]);
    assert!(msg.starts_with("team notes from "), "{backend}: {msg}");
    let tracked = git_cmd(
        &root.join("team.git"),
        &["ls-tree", "-r", "--name-only", "main"],
    );
    assert!(
        tracked.contains("New.md")
            && tracked.contains(".ox/config.toml")
            && !tracked.contains("sqlite"),
        "{backend}: {tracked}"
    );

    // A conflict in the team's repository, settled by its vault path.
    other_device(&team_b, "Note.md", "# Note\n\nfirst, theirs\n\nsecond\n");
    v.write(
        "Team/Note.md",
        "# Note\n\nfirst, ours\n\nsecond\n",
        None,
        true,
    )
    .unwrap();
    let s = call(&v, "git.sync", json!({ "repo": "Team" })).unwrap();
    assert_eq!(s["conflicts"], json!(["Team/Note.md"]), "{backend}: {s}");
    let c = call(&v, "git.conflict", json!({ "path": "Team/Note.md" })).unwrap();
    assert!(c["text"].as_str().unwrap().contains("<<<<<<<"), "{backend}");
    let r2 = call(
        &v,
        "git.resolve",
        json!({ "path": "Team/Note.md", "content": "# Note\n\nfirst, both\n\nsecond\n" }),
    )
    .unwrap();
    assert_eq!(
        (r2["finished"].as_bool(), r2["pushed"].as_bool()),
        (Some(true), Some(true)),
        "{backend}: {r2}"
    );
    let shown = call(&v, "git.show", json!({ "path": "Team/Note.md" })).unwrap();
    assert_eq!(
        shown["text"], "# Note\n\nfirst, both\n\nsecond\n",
        "{backend}"
    );
    // The other repositories did not hear of it.
    let all = call(&v, "git.status", json!({})).unwrap();
    assert!(all["repos"][0]["last"]["action"] == "sync", "{backend}");
    assert!(all["repos"][1]["last"]["action"] == "resolve", "{backend}");

    // History: the repository's, and a file's.
    let log = call(&v, "git.log", json!({ "repo": "Team", "limit": 2 })).unwrap();
    let commits = log["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 2, "{backend}: {log}");
    assert!(commits[0]["time"].as_i64().unwrap() > 1_700_000_000);
    assert_eq!(commits[0]["author"], "Test", "{backend}");
    let log = call(&v, "git.log", json!({ "path": "Daily/2026-12-08.md" })).unwrap();
    assert_eq!(log["repo"], "Daily", "{backend}");
    let commits = log["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 1, "{backend}: {log}");
    let log = call(&v, "git.log", json!({ "repo": "Daily" })).unwrap();
    assert_eq!(
        log["commits"].as_array().unwrap().len(),
        2,
        "{backend}: the folder's own history, not the whole repository's"
    );
}

#[test]
fn several_repositories_with_the_git_program() {
    several_repositories("git");
}

#[test]
fn several_repositories_with_the_library() {
    several_repositories("library");
}

#[test]
fn the_list_of_repositories_through_the_rpc() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let vault = root.join("vault");
    std::fs::create_dir_all(vault.join("Group/Shared")).unwrap();
    std::fs::create_dir_all(vault.join("Literature")).unwrap();
    std::fs::create_dir_all(vault.join(".hidden/repo")).unwrap();
    git_cmd(&vault.join("Group/Shared"), &["init", "-q", "-b", "main"]);
    git_cmd(&vault.join(".hidden/repo"), &["init", "-q", "-b", "main"]);
    let v = vault_with(
        &vault,
        "# My vault\n[plugins.git]\nenabled = true\n\n[appearance]\ntext_size = 14\n",
    );
    let l = call(&v, "git.repos", json!({})).unwrap();
    assert_eq!(l["candidates"], json!(["Group/Shared"]), "{l}");
    assert_eq!(l["has_list"], false);
    assert_eq!(l["repos"][0]["folder"], "", "with no list, the root");

    let l = call(
        &v,
        "git.repos.set",
        json!({ "folder": "Group/Shared", "values": { "name": "Team", "auto_sync": 10 },
                "device": { "token": "secret", "username": "me" } }),
    )
    .unwrap();
    let folders: Vec<&str> = l["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["folder"].as_str().unwrap())
        .collect();
    assert_eq!(
        folders,
        ["Group/Shared"],
        "the root is no repository: not kept"
    );
    assert_eq!(l["repos"][0]["auto"]["every"], 10);
    assert_eq!(l["repos"][0]["own"]["device"]["token"], true);
    assert_eq!(l["candidates"], json!([]));
    let text = std::fs::read_to_string(vault.join(".ox/config.toml")).unwrap();
    assert!(
        text.starts_with("# My vault\n") && text.contains("text_size = 14"),
        "{text}"
    );
    assert!(
        !text.contains("secret"),
        "the token stays on the device: {text}"
    );
    let r = &pick(&v, Some("Group/Shared")).unwrap();
    assert_eq!(
        (r.settings.token.as_str(), r.settings.username.as_str()),
        ("secret", "me")
    );
    let device = std::fs::read_to_string(v.local().file().unwrap()).unwrap();
    assert!(
        device.contains("[plugins.git.device.\"Group/Shared\"]"),
        "{device}"
    );

    // A folder that is not one, and taking it off the list.
    assert_eq!(
        call(&v, "git.repos.set", json!({ "folder": "Nowhere" }))
            .unwrap_err()
            .code,
        "invalid"
    );
    let l = call(
        &v,
        "git.repos.set",
        json!({ "folder": "Group/Shared", "remove": true }),
    )
    .unwrap();
    assert_eq!(l["repos"], json!([]));
    assert_eq!(l["has_list"], true);
    assert_eq!(
        call(&v, "git.status", json!({})).unwrap()["repos"],
        json!([])
    );
    assert_eq!(
        call(&v, "git.sync", json!({})).unwrap_err().code,
        "no_repos"
    );
}

#[test]
fn machine_files_at_any_depth() {
    assert!(machine_file(".ox/index.sqlite-wal"));
    assert!(machine_file("Team/.ox/workspace.json"));
    assert!(machine_file("a/b/.ox/index.sqlite"));
    assert!(!machine_file("Team/.ox/config.toml"));
    assert!(!machine_file("x.ox/index.sqlite"));
    assert!(machine_file(".ox/chats/20261215-143005-a1b2.jsonl"));
    assert!(machine_file("Team/.ox/chats/x.jsonl"));
    assert!(!machine_file(".ox/chats.toml"));
    assert!(machine_file(".ox/github/pending.json"));
    assert!(machine_file(".ox/github/an-org-5.json"));
    assert!(machine_file(".ox/kernels/kernel-4242-1.json"));
    assert!(machine_file("Team/.ox/kernels/kernel-4242-1.pid"));
    assert!(!machine_file(".ox/kernels.md"));
}

#[test]
fn the_git_program_leaves_out_the_machine_files() {
    let d = tempfile::tempdir().unwrap();
    let ox = d.path().join(".ox");
    std::fs::create_dir_all(&ox).unwrap();
    // What `ox gitignore` writes into a file that had a line of the user's.
    std::fs::write(ox.join(".gitignore"), "/scratch.md\n").unwrap();
    assert!(ignore::apply(d.path(), false).unwrap().changed);
    // A file for every machine file, so one added to the list is checked here too.
    let mut files: Vec<String> = MACHINE_FILES
        .iter()
        .flat_map(|f| {
            let f = f.trim_start_matches(".ox/");
            match (f.strip_suffix("/*"), f.strip_suffix('*')) {
                (Some(dir), _) => vec![format!("{dir}/20261215-143005-a1b2.json")],
                (None, Some(prefix)) => vec![prefix.to_string(), format!("{prefix}-wal")],
                _ => vec![f.to_string()],
            }
        })
        .collect();
    assert!(files.len() > MACHINE_FILES.len());
    files.extend(["config.toml", "scratch.md", "chats.toml", "kernels.md"].map(String::from));
    for f in &files {
        if let Some(d) = ox.join(f).parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(ox.join(f), "x").unwrap();
    }
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git")
            .args(args)
            .current_dir(d.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    git(&["init", "-q"]);
    let status = git(&["status", "--porcelain", "--untracked-files=all"]);
    let mut listed: Vec<&str> = status.lines().map(|l| &l[3..]).collect();
    listed.sort();
    assert_eq!(
        listed,
        [
            ".ox/.gitignore",
            ".ox/chats.toml",
            ".ox/config.toml",
            ".ox/kernels.md"
        ]
    );
}

#[test]
fn each_repository_with_its_own_token_over_http() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let vault = root.join("vault");
    repo_with_remote(
        &root.join("vault.git"),
        &vault,
        &[(
            ".gitignore",
            ".ox/index.sqlite*\n.ox/workspace.json\nTeam/\n",
        )],
    );
    repo_with_remote(
        &root.join("team.git"),
        &vault.join("Team"),
        &[("Plan.md", "plan\n")],
    );
    let base = http_server_with(
        root.clone(),
        &[
            ("/vault.git", "me:secret"),
            ("/team.git", "colleague:team-token"),
        ],
    );
    git_cmd(
        &vault,
        &["remote", "set-url", "origin", &format!("{base}/vault.git")],
    );
    git_cmd(
        &vault.join("Team"),
        &["remote", "set-url", "origin", &format!("{base}/team.git")],
    );
    let v = vault_with(
        &vault,
        "[plugins.git]\nenabled = true\nbackend = \"library\"\n\n[[plugins.git.repos]]\nfolder = \"\"\n\n[[plugins.git.repos]]\nfolder = \"Team\"\n",
    );
    call(
        &v,
        "config.set",
        json!({ "values": { "plugins.git.username": "me", "plugins.git.token": "secret" } }),
    )
    .unwrap();
    v.write("Mine.md", "mine\n", None, false).unwrap();
    v.write("Team/Theirs.md", "theirs\n", None, false).unwrap();
    let s = call(&v, "git.sync", json!({ "repo": "" })).unwrap();
    assert_eq!(s["pushed"], true, "{s}");
    // The plugin's login is not the team's.
    let e = call(&v, "git.sync", json!({ "repo": "Team" })).unwrap_err();
    assert_eq!(e.code, "auth", "{}", e.message);
    call(
        &v,
        "git.repos.set",
        json!({ "folder": "Team", "device": { "username": "colleague", "token": "team-token" } }),
    )
    .unwrap();
    assert!(!read(&vault.join(".ox/config.toml")).contains("team-token"));
    let s = call(&v, "git.sync", json!({ "repo": "Team" })).unwrap();
    assert_eq!(s["pushed"], true, "{s}");
    assert!(
        git_cmd(
            &root.join("team.git"),
            &["ls-tree", "-r", "--name-only", "main"]
        )
        .contains("Theirs.md")
    );
    // The vault's repository still uses the plugin's.
    v.write("Mine.md", "mine, again\n", None, true).unwrap();
    assert_eq!(
        call(&v, "git.sync", json!({ "repo": "" })).unwrap()["pushed"],
        true
    );
}

/// A note's history, who wrote each line, `.mailmap`, who you are, and the agents a commit
/// names.
fn authorship(backend: &str) {
    let (_d, r) = repos();
    // Someone else changes the last line, under an old address that `.mailmap` joins to hers,
    // with a co-author.
    git_cmd(&r.b, &["pull", "-q", "--rebase"]);
    std::fs::write(
        r.b.join("Note.md"),
        "# Note\n\nfirst line\n\nsecond line, Jane's\n",
    )
    .unwrap();
    git_cmd(&r.b, &["add", "-A"]);
    git_cmd(
        &r.b,
        &[
            "commit",
            "-q",
            "--author",
            "jd <jd@old.example>",
            "-m",
            "Jane's change",
            "-m",
            "Co-authored-by: Bot <bot@old.example>",
        ],
    );
    git_cmd(&r.b, &["push", "-q"]);
    git_cmd(&r.a, &["pull", "-q", "--rebase"]);
    let v = vault_at(&r.a, backend);
    std::fs::write(
        r.a.join(".mailmap"),
        "Jane Doe <jane@example.com> <jd@old.example>\nThe Bot <bot@example.com> <bot@old.example>\n",
    )
    .unwrap();
    // The note's history, newest first, as `.mailmap` shows it.
    let h = call(&v, "git.log", json!({ "path": "Note.md", "limit": 50 })).unwrap();
    let commits = h["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 2, "{backend}: {h}");
    assert_eq!(
        (&commits[0]["author"], &commits[0]["email"]),
        (&json!("Jane Doe"), &json!("jane@example.com")),
        "{backend}"
    );
    assert_eq!(
        commits[0]["coauthors"],
        json!(["The Bot <bot@example.com>"]),
        "{backend}"
    );
    assert_eq!(commits[1]["summary"], "start");
    assert!(commits[1].get("coauthors").is_none(), "{backend}");
    // What a commit changed: the note after it and before it.
    let id = commits[0]["id"].as_str().unwrap();
    let ver = call(&v, "git.version", json!({ "path": "Note.md", "id": id })).unwrap();
    assert_eq!(
        ver["after"],
        "# Note\n\nfirst line\n\nsecond line, Jane's\n"
    );
    assert_eq!(ver["before"], "# Note\n\nfirst line\n\nsecond line\n");
    let first = commits[1]["id"].as_str().unwrap();
    let ver = call(&v, "git.version", json!({ "path": "Note.md", "id": first })).unwrap();
    assert!(ver["before"].is_null() && ver["after"].is_string(), "{ver}");
    assert!(
        call(
            &v,
            "git.version",
            json!({ "path": "Note.md", "id": "--output=x" })
        )
        .is_err()
    );
    // Who wrote each line.
    let bl = call(&v, "git.blame", json!({ "path": "Note.md" })).unwrap();
    let who: Vec<&str> = bl["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            bl["commits"][i.as_u64().unwrap() as usize]["author"]
                .as_str()
                .unwrap()
        })
        .collect();
    assert_eq!(
        who,
        ["Test", "Test", "Test", "Test", "Jane Doe"],
        "{backend}"
    );
    assert_eq!(bl["text"], "# Note\n\nfirst line\n\nsecond line, Jane's\n");
    let hers = bl["lines"][4].as_u64().unwrap() as usize;
    assert_eq!(
        bl["commits"][hers]["coauthors"],
        json!(["The Bot <bot@example.com>"]),
        "{backend}"
    );
    assert_eq!(
        (&bl["me"]["name"], &bl["me"]["from"]),
        (&json!("Test"), &json!("git"))
    );
    // A note not committed yet: none of its lines are anyone's yet.
    v.write("Fresh.md", "new\n", None, false).unwrap();
    let bl = call(&v, "git.blame", json!({ "path": "Fresh.md" })).unwrap();
    assert_eq!(bl["lines"], json!([]));
    assert!(bl["text"].is_null());
    // An agent's change: the status says so, and the next commit names the agent and lists
    // the note. The record is this machine's, never committed, and cleared by the commit.
    crate::agent_changes::record(&v, "claude-code", "Fresh.md");
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(st["agents"]["Fresh.md"], json!(["claude-code"]), "{st}");
    assert!(
        !changed(&st).iter().any(|p| p.contains("agents.json")),
        "{st}"
    );
    call(&v, "git.commit", json!({ "message": "Fresh" })).unwrap();
    let msg = git_cmd(&r.a, &["log", "-1", "--format=%B"]);
    assert!(
        msg.starts_with("Fresh\n\nclaude-code changed:\n- Fresh.md\n\nCo-authored-by: claude-code <claude-code@agents.invalid>"),
        "{backend}: {msg}"
    );
    assert!(crate::agent_changes::list(&v).is_empty());
    let h = call(&v, "git.log", json!({ "path": "Fresh.md" })).unwrap();
    assert_eq!(
        h["commits"][0]["coauthors"],
        json!(["claude-code <claude-code@agents.invalid>"])
    );
}

#[test]
fn authorship_with_the_git_program() {
    authorship("git");
}

#[test]
fn authorship_with_the_library() {
    authorship("library");
}

#[test]
fn who_you_are_without_git() {
    NO_MACHINE_IDENTITY.with(|c| c.set(true));
    let d = tempfile::tempdir().unwrap();
    let v = vault_with(d.path(), "");
    assert_eq!(
        crate::people::me(&v, None),
        crate::people::Person::default()
    );
    // The Git plugin's author settings, on this device; `.mailmap` applies to them too.
    call(
        &v,
        "config.set",
        json!({ "values": { "plugins.git.author_name": "jd", "plugins.git.author_email": "jd@old.example" } }),
    )
    .unwrap();
    std::fs::write(
        d.path().join(".mailmap"),
        "Jane Doe <jane@example.com> <jd@old.example>\n",
    )
    .unwrap();
    let me = call(&v, "people.me", json!({})).unwrap();
    assert_eq!(
        me,
        json!({ "name": "Jane Doe", "email": "jane@example.com", "from": "ox" })
    );
    NO_MACHINE_IDENTITY.with(|c| c.set(false));
}

// ---------------------------------------------------------------------------------------------
// The Logbook's gate (OX-163)

const SEALED: &str = "Lab/entries/expression.md";

/// A repository with a logbook in `Lab/` (the fixtures' records) and a remote, committed and
/// pushed; the vault is the repository's folder `inner` ("" for its top).
fn logbook_repo(root: &Path, inner: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let remote = root.join("remote.git");
    let dir = root.join("a");
    let at = |p: &str| {
        if inner.is_empty() {
            format!("Lab/{p}")
        } else {
            format!("{inner}/Lab/{p}")
        }
    };
    let mut files: Vec<(String, String)> = ox_logbook::packs::init_files(&["biologics"])
        .unwrap()
        .into_iter()
        .map(|(p, t)| (at(&p), t))
        .collect();
    let lb = ox_logbook::testing::lb();
    files.extend(
        ox_logbook::testing::world(&lb)
            .into_iter()
            .map(|(p, t)| (at(&p), t)),
    );
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    repo_with_remote(&remote, &dir, &refs);
    let vault = if inner.is_empty() {
        dir.clone()
    } else {
        dir.join(inner)
    };
    (remote, vault)
}

/// The gate's problems in an RPC error: (rule, path) each.
fn gate_problems(e: &crate::rpc::RpcError) -> Vec<(String, String)> {
    e.data.as_ref().unwrap()["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["rule"].as_str().unwrap().to_string(),
                p["path"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn head(dir: &Path) -> String {
    git_cmd(dir, &["rev-parse", "HEAD"]).trim().to_string()
}

fn the_gate_before_a_commit(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let (_, a) = logbook_repo(&d.path().canonicalize().unwrap(), "");
    let v = vault_at(&a, backend);
    git_cmd(&a, &["add", "-A"]);
    git_cmd(&a, &["commit", "-q", "-m", "settings"]);
    let start = head(&a);
    let sealed = read(&a.join(SEALED));
    // A sealed entry changed by another program: the commit is refused, and nothing is.
    std::fs::write(a.join(SEALED), sealed.replace("value: 12.5", "value: 12.6")).unwrap();
    let e = call(&v, "git.commit", json!({})).unwrap_err();
    assert_eq!(e.code, "gate", "{}", e.message);
    assert!(
        e.message.starts_with(&format!(
            "The Logbook's gate refuses the commit: LB402 {SEALED}: "
        )),
        "{}",
        e.message
    );
    assert_eq!(gate_problems(&e), [("LB402".into(), SEALED.into())]);
    assert_eq!(head(&a), start);
    // The panel keeps the refusal, with its problems, until the next operation.
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(st["last"]["ok"], false);
    assert_eq!(st["last"]["problems"][0]["rule"], "LB402");
    // Deleted, it is refused too; moved, it goes.
    std::fs::write(a.join(SEALED), &sealed).unwrap();
    std::fs::remove_file(a.join(SEALED)).unwrap();
    let e = call(&v, "git.commit", json!({})).unwrap_err();
    assert_eq!(gate_problems(&e), [("LB409".into(), SEALED.into())]);
    std::fs::create_dir_all(a.join("Lab/2026")).unwrap();
    std::fs::write(a.join("Lab/2026/expression.md"), &sealed).unwrap();
    let c = call(&v, "git.commit", json!({})).unwrap();
    assert_eq!(c["committed"], 2, "{c}");
    // A draft another program wrote out of canonical form is committed in it.
    let (vhh_path, vhh_text) = ox_logbook::testing::vhh1(&ox_logbook::testing::lb());
    let draft = format!("Lab/drafts/{}", vhh_path.rsplit('/').next().unwrap());
    let messy = vhh_text
        .replace("kind: vhh@1\n", "")
        .replacen("---\n", "---\nkind: 'vhh@1'\n", 1)
        .replace(ox_logbook::testing::VHH1, "VHH-01JDA0000000000000000000A9")
        .replace("QVQLVESGGGLVQAGG", "EVQLVESGGGLVQPGG");
    std::fs::create_dir_all(a.join("Lab/drafts")).unwrap();
    std::fs::write(a.join(&draft), &messy).unwrap();
    let c = call(&v, "git.commit", json!({})).unwrap();
    assert_eq!(c["committed"], 1, "{c}");
    let committed = git_cmd(&a, &["show", &format!("HEAD:{draft}")]);
    assert_ne!(committed, messy);
    assert_eq!(
        committed,
        ox_logbook::gate::format(&ox_logbook::testing::lb(), "drafts/x.md", &messy).unwrap()
    );
    assert_eq!(read(&a.join(&draft)), committed);
}

#[test]
fn ox_163_the_gate_before_a_commit_with_the_git_program() {
    the_gate_before_a_commit("git");
}

#[test]
fn ox_163_the_gate_before_a_commit_with_the_library() {
    the_gate_before_a_commit("library");
}

fn the_gate_before_a_push(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let (remote, a) = logbook_repo(&d.path().canonicalize().unwrap(), "");
    let v = vault_at(&a, backend);
    git_cmd(&a, &["add", "-A"]);
    git_cmd(&a, &["commit", "-q", "-m", "settings"]);
    assert_eq!(call(&v, "git.push", json!({})).unwrap()["pushed"], 1);
    let pushed = git_cmd(&remote, &["rev-parse", "main"]);
    // A commit made outside Ox, changing a sealed entry: the push is refused, naming it.
    let sealed = read(&a.join(SEALED));
    std::fs::write(a.join(SEALED), sealed.replace("value: 12.5", "value: 12.6")).unwrap();
    git_cmd(&a, &["commit", "-q", "-am", "elsewhere"]);
    let bad = head(&a);
    for m in ["git.push", "git.sync"] {
        let e = call(&v, m, json!({})).unwrap_err();
        assert_eq!(e.code, "gate", "{m}: {}", e.message);
        assert!(
            e.message.starts_with(&format!(
                "The Logbook's gate refuses the push: LB402 {SEALED}: in commit {}",
                &bad[..10]
            )),
            "{m}: {}",
            e.message
        );
        // The change, and a warning: the commit made outside Ox is not signed (OX-164).
        assert_eq!(
            gate_problems(&e),
            [
                ("LB701".into(), "Lab/.logbook/config.toml".into()),
                ("LB402".into(), SEALED.into())
            ]
        );
        assert_eq!(git_cmd(&remote, &["rev-parse", "main"]), pushed);
    }
    // Undone by a commit that puts it back, the history still holds the change: still refused.
    std::fs::write(a.join(SEALED), &sealed).unwrap();
    git_cmd(&a, &["commit", "-q", "-am", "put back"]);
    assert_eq!(call(&v, "git.push", json!({})).unwrap_err().code, "gate");
    // Without the commit, the push goes.
    git_cmd(&a, &["reset", "-q", "--hard", "HEAD~2"]);
    std::fs::write(a.join("Plain.md"), "An ordinary note.\n").unwrap();
    git_cmd(&a, &["add", "-A"]);
    git_cmd(&a, &["commit", "-q", "-m", "a note"]);
    assert_eq!(call(&v, "git.push", json!({})).unwrap()["pushed"], 1);
}

#[test]
fn ox_163_the_gate_before_a_push_with_the_git_program() {
    the_gate_before_a_push("git");
}

#[test]
fn ox_163_the_gate_before_a_push_with_the_library() {
    the_gate_before_a_push("library");
}

/// A server whose gate refuses every push, as `ox-gate hook pre-receive` says it.
fn refusing_server(remote: &Path, path: &str) {
    let hook = remote.join("hooks/pre-receive");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\ncat >/dev/null\necho '{path}:9: error LB402 sealed-changed: in commit 0123456789: {} is sealed and never changes' >&2\necho \"the Logbook's gate: 1 error: the push is refused by the remote's gate\" >&2\nexit 1\n",
            ox_logbook::testing::EXPR
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn a_remote_gate_refusal(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    // The vault is a folder of the repository: the remote names paths from the top.
    let (remote, vault) = logbook_repo(&root, "notes");
    refusing_server(&remote, &format!("notes/{SEALED}"));
    let a = root.join("a");
    if backend == "library" {
        let base = http_server(root.clone());
        git_cmd(
            &a,
            &["remote", "set-url", "origin", &format!("{base}/remote.git")],
        );
    }
    let v = vault_at(&vault, backend);
    if backend == "library" {
        call(
            &v,
            "config.set",
            json!({ "values": { "plugins.git.username": "me", "plugins.git.token": "secret" } }),
        )
        .unwrap();
    }
    v.write("Plain.md", "An ordinary note.\n", None, false)
        .unwrap();
    let e = call(&v, "git.sync", json!({})).unwrap_err();
    assert_eq!(e.code, "gate", "{}", e.message);
    assert!(
        e.message.starts_with(&format!(
            "The remote's Logbook gate refuses the push: LB402 {SEALED}: in commit 0123456789"
        )),
        "{}",
        e.message
    );
    assert_eq!(gate_problems(&e), [("LB402".into(), SEALED.into())]);
    let st = call(&v, "git.status", json!({})).unwrap()["repos"][0].clone();
    assert_eq!(st["last"]["problems"][0]["path"], SEALED);
}

#[test]
fn ox_163_a_remote_gate_refusal_with_the_git_program() {
    a_remote_gate_refusal("git");
}

#[test]
fn ox_163_a_remote_gate_refusal_with_the_library() {
    a_remote_gate_refusal("library");
}

/// A logbook repository (as `logbook_repo`) whose settings name a throwaway SSH key to sign
/// with, rather than turning signing off: the vault, and its remote.
fn signing_repo(root: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let (remote, a) = logbook_repo(root, "");
    let key = ox_logbook::testing::ssh_key(root, "key");
    git_cmd(&a, &["config", "--unset", "commit.gpgsign"]);
    git_cmd(&a, &["config", "gpg.format", "ssh"]);
    git_cmd(
        &a,
        &[
            "config",
            "user.signingkey",
            &format!("{}.pub", key.display()),
        ],
    );
    (remote, a)
}

/// Git's word on a commit's signature: `U` good (whose key, the logbook's list will say), `N`
/// none, `B` bad.
fn signature(dir: &Path, rev: &str) -> String {
    git_cmd(
        dir,
        &[
            "-c",
            "gpg.ssh.allowedSignersFile=/dev/null",
            "log",
            "-1",
            "--format=%G?",
            rev,
        ],
    )
    .trim()
    .to_string()
}

fn signed_commits(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let (remote, a) = signing_repo(&d.path().canonicalize().unwrap());
    let v = vault_at(&a, backend);
    // A change in the logbook, committed in Ox: signed with the key the settings name.
    let draft = a.join("Lab/entries/bli.md");
    let text = read(&draft);
    std::fs::write(&draft, format!("{text}More notes.\n")).unwrap();
    let r = call(&v, "git.commit", json!({})).unwrap();
    assert!(
        !r["summary"].as_str().unwrap().contains("not signed"),
        "{r}"
    );
    assert_eq!(signature(&a, "HEAD"), "U");
    assert_eq!(call(&v, "git.push", json!({})).unwrap()["pushed"], 1);
    // Someone else pushes; a sync rebases this branch's new commit onto theirs, and it is
    // signed again.
    let b = d.path().join("b");
    git_cmd(
        d.path(),
        &["clone", "-q", remote.to_str().unwrap(), b.to_str().unwrap()],
    );
    test_repo_config(&b);
    std::fs::create_dir_all(b.join("Notes")).unwrap();
    std::fs::write(b.join("Notes/Theirs.md"), "# Theirs\n").unwrap();
    git_cmd(&b, &["add", "-A"]);
    git_cmd(&b, &["commit", "-q", "-m", "theirs"]);
    git_cmd(&b, &["push", "-q"]);
    std::fs::write(&draft, format!("{text}More notes.\nAnd more.\n")).unwrap();
    let r = call(&v, "git.sync", json!({})).unwrap();
    assert_eq!(r["pulled"], 1, "{r}");
    assert_eq!(
        git_cmd(&a, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
        "theirs"
    );
    assert_eq!(signature(&a, "HEAD"), "U", "the rebased commit is signed");
    assert_eq!(signature(&a, "HEAD~1"), "N", "theirs is as they made it");
    // Settings that say not to sign: committed unsigned, and the summary says why.
    git_cmd(&a, &["config", "commit.gpgsign", "false"]);
    std::fs::write(&draft, format!("{text}Unsigned.\n")).unwrap();
    let r = call(&v, "git.commit", json!({})).unwrap();
    assert!(
        r["summary"]
            .as_str()
            .unwrap()
            .ends_with("not signed: the repository's Git settings say commit.gpgsign = false"),
        "{r}"
    );
    assert_eq!(signature(&a, "HEAD"), "N");
}

#[test]
fn ox_164_commits_in_a_logbook_are_signed_with_the_git_program() {
    signed_commits("git");
}

#[test]
fn ox_164_commits_in_a_logbook_are_signed_with_the_library() {
    signed_commits("library");
}

fn tokens_go_with_a_commit(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let (_remote, a) = signing_repo(&root);
    let t = ox_logbook::testing::Tsa::new(&root.join("tsa"), "Invented Timestamps");
    let config = a.join("Lab/.logbook/config.toml");
    std::fs::write(
        &config,
        read(&config).replace(
            "authorities = []",
            &format!("authorities = [\"{}\"]", t.serve()),
        ),
    )
    .unwrap();
    std::fs::create_dir_all(a.join("Lab/.logbook/timestamps")).unwrap();
    std::fs::write(a.join("Lab/.logbook/timestamps/invented.pem"), t.ca_pem()).unwrap();
    let v = vault_at(&a, backend);
    // The sealed entry waits for its token: the commit asks for it, and takes it along.
    let r = call(&v, "git.commit", json!({})).unwrap();
    assert!(
        r["summary"]
            .as_str()
            .unwrap()
            .contains("timestamped 1 sealed entry"),
        "{r}"
    );
    let token = format!(
        "Lab/{}",
        ox_logbook::timestamps::token_path(ox_logbook::testing::EXPR)
    );
    let files = git_cmd(&a, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(files.lines().any(|l| l == token), "{files}");
    assert_eq!(signature(&a, "HEAD"), "U");
    // `verify` over the history: the token and the signature are good; the first commits,
    // made by git without a key, are not signed.
    let r = call(&v, "logbook.verify", json!({ "at": "Lab" })).unwrap();
    assert_eq!(r["history"], true);
    assert_eq!(r["errors"], 0, "{r}");
    let codes: Vec<&str> = r["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["rule"].as_str().unwrap())
        .collect();
    assert!(codes.iter().all(|c| *c == "LB701"), "{r}");
    assert!(!codes.is_empty());
}

#[test]
fn ox_164_a_commit_takes_waiting_tokens_with_it_with_the_git_program() {
    tokens_go_with_a_commit("git");
}

#[test]
fn ox_164_a_commit_takes_waiting_tokens_with_it_with_the_library() {
    tokens_go_with_a_commit("library");
}

fn lfs_blobs_need_lfs(backend: &str) {
    let d = tempfile::tempdir().unwrap();
    let (_remote, a) = logbook_repo(&d.path().canonicalize().unwrap(), "");
    // Whatever this machine has, this repository says Git LFS is not set up.
    git_cmd(&a, &["config", "filter.lfs.process", ""]);
    git_cmd(&a, &["config", "filter.lfs.clean", ""]);
    let v = vault_at(&a, backend);
    let r = call(&v, "logbook.lfs", json!({ "at": "Lab" })).unwrap();
    assert_eq!(
        r["files"],
        json!(["Lab/.logbook/.gitattributes", "Lab/.logbook/.gitignore"])
    );
    assert!(read(&a.join("Lab/.logbook/.gitattributes")).contains("blobs/** filter=lfs"));
    assert!(!read(&a.join("Lab/.logbook/.gitignore")).contains("\nblobs/"));
    // Again: nothing more to write.
    assert_eq!(
        call(&v, "logbook.lfs", json!({ "at": "Lab" })).unwrap()["files"],
        json!([])
    );
    let lb = ox_logbook::Logbook::open(&a.join("Lab")).unwrap();
    ox_logbook::blobs::Store::of(&lb)
        .put(b"well,value\nA1,4.2\n")
        .unwrap();
    // A blob would go into Git itself: refused, saying what to do.
    let e = call(&v, "git.commit", json!({})).unwrap_err();
    assert_eq!(e.code, "lfs", "{}", e.message);
    let want = if backend == "library" {
        "Ox's Git library cannot run"
    } else {
        "git lfs install"
    };
    assert!(e.message.contains(want), "{}", e.message);
    assert_eq!(
        git_cmd(&a, &["log", "-1", "--format=%s"]).trim(),
        "start",
        "nothing committed"
    );
}

#[test]
fn ox_164_blobs_kept_by_git_lfs_are_never_committed_without_it_by_the_git_program() {
    lfs_blobs_need_lfs("git");
}

#[test]
fn ox_164_blobs_kept_by_git_lfs_are_never_committed_without_it_by_the_library() {
    lfs_blobs_need_lfs("library");
}

// ---------------------------------------------------------------------------------------------
// Cloning, and SSH (P27)

/// An OpenSSH server of the test's own, as this user, that lets in the keys in `authorized`.
struct Sshd {
    child: std::process::Child,
    port: u16,
    dir: std::path::PathBuf,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Sshd {
    /// None where there is no sshd to run.
    fn start(dir: &Path) -> Option<Sshd> {
        let program = ["/usr/sbin/sshd", "/usr/bin/sshd"]
            .into_iter()
            .find(|p| Path::new(p).exists())?;
        std::fs::create_dir_all(dir).unwrap();
        Self::host_key(dir);
        std::fs::write(dir.join("authorized"), "").unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut s = Sshd {
            child: Self::run(program, dir, port),
            port,
            dir: dir.to_path_buf(),
        };
        s.ready();
        Some(s)
    }

    fn host_key(dir: &Path) {
        let _ = std::fs::remove_file(dir.join("host"));
        let ok = std::process::Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(dir.join("host"))
            .status()
            .unwrap();
        assert!(ok.success());
    }

    fn run(program: &str, dir: &Path, port: u16) -> std::process::Child {
        let d = dir.display();
        std::fs::write(
            dir.join("config"),
            format!(
                "ListenAddress 127.0.0.1\nPort {port}\nHostKey {d}/host\nAuthorizedKeysFile {d}/authorized\n\
                 StrictModes no\nUsePAM no\nPasswordAuthentication no\nPidFile none\n"
            ),
        )
        .unwrap();
        std::process::Command::new(program)
            .args(["-D", "-e", "-f"])
            .arg(dir.join("config"))
            .stderr(std::fs::File::create(dir.join("log")).unwrap())
            .spawn()
            .unwrap()
    }

    fn ready(&mut self) {
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", self.port)).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("sshd: {}", read(&self.dir.join("log")));
    }

    /// The same server with another key, as a machine in between would have.
    fn new_key(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Self::host_key(&self.dir);
        self.child = Self::run("/usr/sbin/sshd", &self.dir, self.port);
        self.ready();
    }

    fn url(&self, path: &Path) -> String {
        let user = std::process::Command::new("id")
            .arg("-un")
            .output()
            .unwrap();
        let user = String::from_utf8(user.stdout).unwrap();
        format!(
            "ssh://{}@127.0.0.1:{}{}",
            user.trim(),
            self.port,
            path.display()
        )
    }
}

fn ssh_creds(dir: &Path) -> Creds {
    Creds {
        ssh_dir: Some(dir.to_path_buf()),
        ..Default::default()
    }
}

#[test]
fn ssh_addresses() {
    let p = |u: &str| ssh::parse_url(u).map(|r| (r.user, r.host, r.port, r.path));
    let is = |u: &str, h: &str, port: u16, path: &str| {
        Some((u.to_string(), h.to_string(), port, path.to_string()))
    };
    assert_eq!(
        p("git@Example.org:me/n.git"),
        is("git", "example.org", 22, "me/n.git")
    );
    assert_eq!(p("example.org:n"), is("git", "example.org", 22, "n"));
    assert_eq!(
        p("ssh://a@h.org:2222/me/n"),
        is("a", "h.org", 2222, "/me/n")
    );
    assert_eq!(p("ssh://h.org/~/n"), is("git", "h.org", 22, "~/n"));
    assert_eq!(
        p("ssh://a@[2001:db8::1]:23/n"),
        is("a", "2001:db8::1", 23, "/n")
    );
    assert_eq!(
        p("ssh://a@[2001:db8::1]/n"),
        is("a", "2001:db8::1", 22, "/n")
    );
    for no in [
        "https://example.org/n",
        "/srv/n",
        "./a:b",
        "ssh://h.org",
        "ssh://h:port/n",
        "ssh:///n",
        "git@:n",
        "git@h:",
    ] {
        assert_eq!(p(no), None, "{no}");
    }
}

#[test]
fn the_devices_ssh_key_is_made_once_and_private() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("ssh");
    let public = ssh::public_key(&dir).unwrap();
    assert!(
        public.starts_with("ssh-ed25519 AAAA") && public.ends_with(" Ox"),
        "{public}"
    );
    assert_eq!(ssh::public_key(&dir).unwrap(), public);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::metadata(dir.join("id_ed25519")).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o600);
    }
    // One that cannot be read is said to be so, not replaced.
    std::fs::write(dir.join("id_ed25519"), "broken").unwrap();
    assert_eq!(ssh::public_key(&dir).unwrap_err().code, "ssh_key");
    assert_eq!(read(&dir.join("id_ed25519")), "broken");
}

#[test]
fn the_library_over_ssh() {
    let (d, r) = repos();
    let root = d.path().canonicalize().unwrap();
    let Some(mut sshd) = Sshd::start(&root.join("sshd")) else {
        eprintln!("no sshd here: SSH is not tested");
        return;
    };
    let keys = root.join("keys");
    let creds = ssh_creds(&keys);
    let url = sshd.url(&r.remote);
    let job = clone::Job::default();
    let try_clone =
        |name: &str, url: &str| clone::clone(url, &root, name, creds.clone(), &job, false);

    // No key; then a server not accepted; then a key the server does not know.
    assert_eq!(try_clone("c", &url).unwrap_err().code, "ssh_key");
    let public = ssh::public_key(&keys).unwrap();
    let p = try_clone("c", &url).unwrap_err();
    assert_eq!(p.code, "ssh_host_new", "{}", p.message);
    let remote = ssh::parse_url(&url).unwrap();
    let (key, known) = ssh::server_key(&keys, &remote).unwrap();
    assert_eq!(known, ssh::Known::New);
    let seen = ssh::describe(&remote, &key, known)["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    let shown = std::process::Command::new("ssh-keygen")
        .arg("-lf")
        .arg(root.join("sshd/host.pub"))
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&shown.stdout).contains(&seen),
        "{seen}"
    );
    assert_eq!(
        ssh::trust(&keys, &remote, "SHA256:other").unwrap_err().code,
        "ssh_host"
    );
    ssh::trust(&keys, &remote, &seen).unwrap();
    assert_eq!(ssh::server_key(&keys, &remote).unwrap().1, ssh::Known::Yes);
    let p = try_clone("c", &url).unwrap_err();
    assert_eq!(p.code, "auth", "{}", p.message);
    std::fs::write(root.join("sshd/authorized"), format!("{public}\n")).unwrap();

    // A repository that is not there, with what the server says of it.
    let p = try_clone("c", &sshd.url(&root.join("gone.git"))).unwrap_err();
    assert_eq!(p.code, "repository", "{}", p.message);
    assert!(p.message.contains("gone.git"), "{}", p.message);
    assert!(!root.join("c").exists());

    // Cloned, whole; enough in it for more than one window of data.
    let big: String = (0..400_000u32)
        .map(|i| format!("{:08x}\n", i.wrapping_mul(2654435761)))
        .collect();
    other_device(&r.b, "Big.md", &big);
    let c = try_clone("c", &url).unwrap();
    assert_eq!(read(&c.join("Big.md")), big);
    assert!(job.progress().total > 0);
    test_repo_config(&c);

    // Fetched, rebased and pushed, a big file too.
    let b = open(&c, &settings_for("library")).unwrap();
    other_device(&r.b, "Other.md", "theirs\n");
    let mine: String = big.chars().rev().collect();
    std::fs::write(c.join("Mine.md"), &mine).unwrap();
    b.commit(&["Mine.md".into()], "mine", &Author::default())
        .unwrap();
    b.fetch(&creds).unwrap();
    assert!(b.rebase(&Author::default()).unwrap().is_empty());
    assert_eq!(read(&c.join("Other.md")), "theirs\n");
    b.push(&creds).unwrap();
    git_cmd(&r.b, &["pull", "-q", "--rebase"]);
    assert_eq!(read(&r.b.join("Mine.md")), mine);

    // A server whose key has changed is refused, and cannot just be accepted.
    sshd.new_key();
    let p = b.fetch(&creds).unwrap_err();
    assert_eq!(p.code, "ssh_host_changed", "{}", p.message);
    let (key, known) = ssh::server_key(&keys, &remote).unwrap();
    assert_eq!(known, ssh::Known::Changed);
    let now = ssh::describe(&remote, &key, known)["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        ssh::trust(&keys, &remote, &now).unwrap_err().code,
        "ssh_host_changed"
    );
    ssh::forget(&keys, &remote).unwrap();
    ssh::trust(&keys, &remote, &now).unwrap();
    b.fetch(&creds).unwrap();
}

#[test]
fn clones_are_whole_or_not_there() {
    let (d, r) = repos();
    let root = d.path().canonicalize().unwrap();
    let url = r.remote.to_str().unwrap();
    let leftovers = || {
        std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".ox-clone"))
            .count()
    };
    for program in [true, false] {
        let job = clone::Job::default();
        let go = |url: &str, name: &str, job: &clone::Job| {
            clone::clone(url, &root, name, Creds::default(), job, program)
        };
        let name = format!("clone-{program}");
        // Into an empty folder; never into one with something in it.
        std::fs::create_dir(root.join(&name)).unwrap();
        let c = go(url, &name, &job).unwrap();
        assert_eq!(read(&c.join("Old.md")), "old\n");
        let st = open(&c, &settings_for("library"))
            .unwrap()
            .status()
            .unwrap();
        assert!(st.changes.is_empty() && st.upstream.as_deref() == Some("origin/main"));
        assert_eq!(go(url, &name, &job).unwrap_err().code, "exists");
        // Failed and cancelled ones leave nothing.
        assert!(go(root.join("gone").to_str().unwrap(), "x", &job).is_err());
        let stopped = clone::Job::default();
        stopped.cancel();
        assert_eq!(go(url, "x", &stopped).unwrap_err().code, "cancelled");
        assert!(!root.join("x").exists());
        assert_eq!(leftovers(), 0);

        // A new, empty repository: the first commit makes its branch.
        let empty = root.join(format!("empty-{program}.git"));
        std::fs::create_dir(&empty).unwrap();
        git_cmd(&empty, &["init", "-q", "--bare", "-b", "main"]);
        let e = go(empty.to_str().unwrap(), &format!("first-{program}"), &job).unwrap();
        test_repo_config(&e);
        std::fs::write(e.join("New.md"), "new\n").unwrap();
        let b = open(&e, &settings_for("library")).unwrap();
        b.commit(&["New.md".into()], "first", &Author::default())
            .unwrap();
        b.push(&Creds::default()).unwrap();
        assert_eq!(b.status().unwrap().upstream.as_deref(), Some("origin/main"));
    }
}

#[test]
fn cloning_over_http_with_a_token() {
    let (d, r) = repos();
    let root = d.path().canonicalize().unwrap();
    let base = http_server(r.remote.parent().unwrap().to_path_buf());
    let creds = |token: &str| Creds {
        username: "me".into(),
        token: token.into(),
        ..Default::default()
    };
    let job = clone::Job::default();
    let url = format!("{base}/remote.git");
    // The transport itself, as a test server has no https; `clone` refuses a token over http.
    let p = clone::clone(&url, &root, "t", creds("secret"), &job, false).unwrap_err();
    assert_eq!(p.code, "bad_address");
    let p = clone::clone(&url, &root, "t", Creds::default(), &job, false).unwrap_err();
    assert_eq!(p.code, "auth", "{}", p.message);
    let to = root.join("t");
    libgit::clone(&url, &to, &creds("secret"), &job).unwrap();
    assert_eq!(read(&to.join("Old.md")), "old\n");
    assert!(!read(&to.join(".git/config")).contains("secret"));
}
