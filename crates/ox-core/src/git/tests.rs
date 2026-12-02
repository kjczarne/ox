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
    let st = call(&v, "git.status", json!({})).unwrap();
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
    let st = call(&v, "git.status", json!({})).unwrap();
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
    let st = call(&v, "git.status", json!({})).unwrap();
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
        let st = call(&v, "git.status", json!({})).unwrap();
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
    let st = call(&v, "git.status", json!({})).unwrap();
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
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let expected = format!(
        "Basic {}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "me:secret")
    );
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
