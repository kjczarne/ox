//! The ACP client against the stand-in agent (`testacp.rs`), run by this test binary.

use super::*;
use crate::agent::tests::{items, state, vault, wait_done, wait_for};
use crate::agent::{self, OllamaSettings};
use std::path::Path;

/// Not a test: the stand-in agent, when this binary is started as one.
#[test]
fn stand_in_process() {
    if std::env::var_os("OX_STAND_IN_ACP").is_some() {
        // End the test runner's own line, so the first message has a line to itself.
        use std::io::Write;
        let _ = std::io::stdout().write_all(b"\n");
        crate::testacp::run();
        std::process::exit(0);
    }
}

/// Offer the stand-in agent on this "computer" (a settings folder of the test's own).
fn with_stand_in(v: &Vault, home: &Path, extra_env: &str) {
    let exe = std::env::current_exe().unwrap();
    std::fs::write(
        home.join("device.toml"),
        format!(
            "[plugins.agent.agents.stand-in]\nname = \"Stand-in\"\ncommand = {:?}\nargs = [\"--exact\", \"agent::acp::tests::stand_in_process\", \"--nocapture\", \"--test-threads=1\"]\n[plugins.agent.agents.stand-in.env]\nOX_STAND_IN_ACP = \"1\"\n{extra_env}",
            exe.to_string_lossy()
        ),
    )
    .unwrap();
    v.set_computer_dir(Some(home.to_path_buf()));
}

fn setup() -> (tempfile::TempDir, tempfile::TempDir, Arc<Vault>) {
    let (d, v) = vault();
    let home = tempfile::tempdir().unwrap();
    with_stand_in(&v, home.path(), "");
    (d, home, v)
}

fn start(v: &Arc<Vault>) -> String {
    let id = agent::new(v, "stand-in", "", "", &[]).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_for("the session's options", 30, || {
        !state(v, &id)["state"]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    });
    id
}

fn send(v: &Arc<Vault>, id: &str, text: &str) {
    agent::prompt(
        v,
        id,
        text,
        "Open note: Alpha.md",
        "Alpha.md",
        OllamaSettings::default(),
    )
    .unwrap();
}

fn ask(v: &Arc<Vault>, id: &str, text: &str) -> Item {
    send(v, id, text);
    wait_done(v, id);
    items(v, id).pop().unwrap()
}

fn wait_permission(v: &Arc<Vault>, id: &str) -> Value {
    wait_for("a request for permission", 10, || {
        !state(v, id)["state"]["permission"].is_null()
    });
    state(v, id)["state"]["permission"].clone()
}

fn choose(v: &Arc<Vault>, id: &str, option: &str) {
    let p = wait_permission(v, id);
    assert!(agent::answer(v, id, p["id"].as_u64().unwrap(), Some(option.into())).unwrap());
}

#[test]
fn a_harness_answers_with_its_options_and_ox_tools() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    let st = state(&v, &id)["state"].clone();
    let model = st["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["category"] == "model")
        .unwrap()
        .clone();
    assert_eq!(model["current"], "fast");
    assert_eq!(
        model["options"][1],
        json!({ "value": "deep", "name": "Deep" })
    );
    assert!(
        st["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["category"] == "mode" && o["current"] == "ask")
    );
    assert_eq!(st["model"], "fast");
    let a = ask(&v, &id, "hello there");
    assert_eq!(a.kind, "assistant");
    assert_eq!(a.text, "You said: hello there");
    assert_eq!(a.thinking, "Thinking about: hello there");
    // Ox's MCP server, in the vault's folder.
    let a = ask(&v, &id, "mcp");
    let root = v.root().to_string_lossy().into_owned();
    assert!(
        a.text.contains("\"name\":\"ox\"") && a.text.contains("--vault") && a.text.contains(&root),
        "{}",
        a.text
    );
    let c = agent::check(&v, "stand-in").unwrap();
    assert_eq!(c["name"], "Stand-in agent");
    assert_eq!(c["load"], true);
    assert!(agent::check(&v, "no-such").is_err());
    // Kept on disk with the harness's session.
    let l = agent::store::load(&v, &id).unwrap();
    assert_eq!(l.header.agent, "stand-in");
    assert!(l.header.acp_session.starts_with("sess-"));
    assert_eq!(l.items.len(), 4);
}

#[test]
fn models_and_modes_are_set_through_the_harness() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    agent::set_option(&v, &id, "model", "deep").unwrap();
    assert_eq!(state(&v, &id)["state"]["model"], "deep");
    agent::set_option(&v, &id, "mode", "code").unwrap();
    assert_eq!(ask(&v, &id, "model").text, "Model: deep, mode: code");
    assert!(agent::set_option(&v, &id, "colour", "red").is_err());
    let st = state(&v, &id)["state"].clone();
    assert!(
        st["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["category"] == "mode" && o["current"] == "code")
    );
}

#[test]
fn a_write_asks_first_and_goes_through_the_vault() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    send(&v, &id, "write Alpha.md");
    let p = wait_permission(&v, &id);
    assert!(
        p["title"].as_str().unwrap().contains("Write Alpha.md"),
        "{p}"
    );
    assert_eq!(
        p["diffs"][0]["path"], "Alpha.md",
        "named as the vault names it"
    );
    assert_eq!(p["diffs"][0]["old"], "# Alpha\nThe launch is on Friday.\n");
    let ids: Vec<&str> = p["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["yes", "no"]);
    choose(&v, &id, "yes");
    wait_done(&v, &id);
    assert_eq!(
        std::fs::read_to_string(v.root().join("Alpha.md")).unwrap(),
        "# Alpha\nThe launch is on Friday.\nWritten by the stand-in agent.\n"
    );
    let it = items(&v, &id);
    let tool = it.iter().find(|i| i.kind == "tool").unwrap();
    assert_eq!(tool.status, "completed");
    assert_eq!(tool.diffs.len(), 1);
    assert_eq!(it.last().unwrap().text, "Written.");
    let changes = crate::agent_changes::list(&v);
    assert!(
        changes
            .iter()
            .any(|c| c.path == "Alpha.md" && c.agent == "Stand-in"),
        "{changes:?}"
    );
    // A new note, then one refused.
    send(&v, &id, "write Notes/New.md");
    choose(&v, &id, "yes");
    wait_done(&v, &id);
    assert_eq!(
        std::fs::read_to_string(v.root().join("Notes/New.md")).unwrap(),
        "Written by the stand-in agent.\n"
    );
    send(&v, &id, "write Other.md");
    choose(&v, &id, "no");
    wait_done(&v, &id);
    assert!(!v.root().join("Other.md").exists());
    assert_eq!(items(&v, &id).last().unwrap().text, "Not written.");
}

#[test]
fn an_edit_the_harness_makes_itself_is_recorded_once_allowed() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    send(&v, &id, "edit Alpha.md");
    choose(&v, &id, "no");
    wait_done(&v, &id);
    assert!(
        !std::fs::read_to_string(v.root().join("Alpha.md"))
            .unwrap()
            .contains("Written by")
    );
    assert!(crate::agent_changes::list(&v).is_empty());
    send(&v, &id, "edit Alpha.md");
    choose(&v, &id, "yes");
    wait_done(&v, &id);
    assert!(
        std::fs::read_to_string(v.root().join("Alpha.md"))
            .unwrap()
            .ends_with("Written by the stand-in agent.\n")
    );
    let changes = crate::agent_changes::list(&v);
    assert!(
        changes
            .iter()
            .any(|c| c.path == "Alpha.md" && c.agent == "Stand-in"),
        "{changes:?}"
    );
}

#[test]
fn a_write_over_a_change_it_did_not_see_is_refused() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    send(&v, &id, "write Alpha.md");
    wait_permission(&v, &id);
    std::fs::write(v.root().join("Alpha.md"), "# Alpha\nMoved to Monday.\n").unwrap();
    choose(&v, &id, "yes");
    wait_done(&v, &id);
    assert_eq!(
        std::fs::read_to_string(v.root().join("Alpha.md")).unwrap(),
        "# Alpha\nMoved to Monday.\n"
    );
    let last = items(&v, &id).pop().unwrap();
    assert!(
        last.text.contains("changed since you read it"),
        "{}",
        last.text
    );
}

#[test]
fn stop_ends_the_turn_and_refuses_what_waits() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    send(&v, &id, "slow");
    wait_for("it to start working", 10, || {
        items(&v, &id).last().is_some_and(|i| i.text == "Working…")
    });
    let t = Instant::now();
    assert!(agent::cancel(&v, &id).unwrap());
    wait_done(&v, &id);
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    let last = items(&v, &id).pop().unwrap();
    assert_eq!(
        (last.kind.as_str(), last.reason.as_str()),
        ("notice", "cancelled")
    );
    // Stopped while asking.
    send(&v, &id, "write Stopped.md");
    wait_permission(&v, &id);
    agent::cancel(&v, &id).unwrap();
    wait_done(&v, &id);
    assert!(!v.root().join("Stopped.md").exists());
    assert_eq!(items(&v, &id).pop().unwrap().reason, "cancelled");
    assert!(state(&v, &id)["state"]["permission"].is_null());
}

#[test]
fn a_harness_that_stops_says_why_and_the_conversation_goes_on() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    ask(&v, &id, "hello");
    let e = ask(&v, &id, "crash");
    assert_eq!(e.kind, "error");
    assert!(
        e.text.contains("Stand-in stopped") && e.text.contains("crashed on purpose"),
        "{}",
        e.text
    );
    // Started again, the session is loaded; its replay is not shown twice.
    let a = ask(&v, &id, "hello again");
    assert_eq!(a.text, "You said: hello again");
    assert!(
        !items(&v, &id)
            .iter()
            .any(|i| i.text.contains("an earlier answer"))
    );
}

#[test]
fn plans_titles_usage_and_stop_reasons() {
    let (_d, _h, v) = setup();
    let id = start(&v);
    ask(&v, &id, "plan");
    let plan = items(&v, &id)
        .into_iter()
        .find(|i| i.kind == "plan")
        .unwrap();
    assert_eq!(plan.entries.len(), 2);
    assert_eq!(plan.entries[0]["status"], "completed");
    ask(&v, &id, "title");
    assert_eq!(state(&v, &id)["state"]["title"], "A title from the agent");
    assert_eq!(
        agent::store::load(&v, &id).unwrap().header.title,
        "A title from the agent"
    );
    ask(&v, &id, "usage");
    assert_eq!(
        state(&v, &id)["state"]["usage"],
        json!({ "used": 5000, "size": 10000 })
    );
    assert_eq!(ask(&v, &id, "limit").reason, "max_turn_requests");
    let r = ask(&v, &id, "refuse");
    assert_eq!(r.reason, "refusal");
    assert!(r.text.contains("Stand-in refused"));
}

#[test]
fn a_conversation_goes_on_after_ox_starts_again() {
    goes_on_after_a_restart("");
}

#[test]
fn a_conversation_resumed_after_ox_starts_again_shows_no_replay() {
    goes_on_after_a_restart("OX_TEST_ACP_RESUME = \"1\"\n");
}

fn goes_on_after_a_restart(env: &str) {
    let (d, home, v) = setup();
    with_stand_in(&v, home.path(), env);
    let id = start(&v);
    ask(&v, &id, "hello");
    let before = items(&v, &id);
    v.agents.shutdown();
    drop(v);
    let v = Vault::open(d.path()).unwrap();
    with_stand_in(&v, home.path(), env);
    assert_eq!(items(&v, &id), before);
    // Opened, the session is reopened at once: its menus come back before any question.
    wait_for("the options again", 30, || {
        !state(&v, &id)["state"]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    });
    assert_eq!(items(&v, &id), before, "the replay is not shown");
    let a = ask(&v, &id, "history");
    assert_eq!(a.kind, "assistant", "{a:?}");
    assert!(a.text.starts_with("Earlier:"), "{}", a.text);
    assert_eq!(state(&v, &id)["state"]["readonly"], "");
    assert!(!items(&v, &id).iter().any(|i| i.text.contains("an earlier")));
}

#[test]
fn a_harness_that_needs_a_sign_in_says_so() {
    let (_d, v) = vault();
    let home = tempfile::tempdir().unwrap();
    with_stand_in(&v, home.path(), "OX_TEST_ACP_AUTH = \"1\"\n");
    let id = agent::new(&v, "stand-in", "", "", &[]).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_for("the error", 30, || {
        items(&v, &id).iter().any(|i| i.kind == "error")
    });
    let e = items(&v, &id).pop().unwrap();
    assert_eq!(e.reason, "auth");
    assert!(
        e.text.contains("needs you to sign in") && e.text.contains("stand-in login"),
        "{}",
        e.text
    );
}

#[test]
fn files_are_read_in_part_and_paths_placed() {
    let (_d, v) = vault();
    std::fs::write(v.root().join("Lines.md"), "one\ntwo\nthree\n").unwrap();
    let id = agent::new(&v, agent::BUILTIN, "", "", &[]).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let c = Conv {
        v: v.clone(),
        s: agent::session(&v, &id).unwrap(),
    };
    let abs = v.root().join("Lines.md");
    let r = read_file(&c, &json!({ "path": abs, "line": 2, "limit": 1 })).unwrap();
    assert_eq!(r["content"], "two\n");
    let r = read_file(&c, &json!({ "path": abs })).unwrap();
    assert_eq!(r["content"], "one\ntwo\nthree\n");
    assert!(read_file(&c, &json!({ "path": "Lines.md" })).is_err());
    assert_eq!(
        read_file(&c, &json!({ "path": v.root().join("Gone.md") }))
            .unwrap_err()
            .code,
        -32002
    );
    assert_eq!(in_vault(&v, &abs).as_deref(), Some("Lines.md"));
    assert_eq!(
        in_vault(&v, &v.root().join("a/b.md")).as_deref(),
        Some("a/b.md")
    );
    assert_eq!(in_vault(&v, Path::new("/etc/passwd")), None);
    assert_eq!(in_vault(&v, &v.root().join("../x.md")), None);
}

#[test]
fn options_in_every_form() {
    let o = options_from(&json!({
        "configOptions": [
            { "id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "b",
              "options": [{ "group": "g", "name": "G", "options": [{ "value": "a", "name": "A" }, { "value": "b", "name": "B" }] }] },
            { "id": "flag", "name": "Flag", "type": "boolean", "currentValue": true },
        ],
        "modes": { "currentModeId": "plan", "availableModes": [{ "id": "plan", "name": "Plan" }] },
    }));
    assert_eq!(o.len(), 2, "{o:?}");
    assert_eq!(o[0].options.len(), 2);
    assert_eq!(o[0].current, "b");
    assert_eq!((o[1].id.as_str(), o[1].via.as_str()), ("mode", "mode"));
    let o = options_from(&json!({
        "models": { "currentModelId": "m1", "availableModels": [{ "modelId": "m1", "name": "One" }] },
    }));
    assert_eq!(
        (
            o[0].category.as_str(),
            o[0].via.as_str(),
            o[0].current.as_str()
        ),
        ("model", "model", "m1")
    );
    assert_eq!(stop_of("X", "max_tokens").reason, "max_tokens");
    assert_eq!(stop_of("X", "end_turn"), Stop::end());
}

/// A vault with Alpha and a private Beta, the stand-in offered, notes-only conversations'
/// folders in a folder of the test's own, and Ox's MCP server running.
fn notes_setup() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
    Arc<Vault>,
) {
    let (d, home, v) = setup();
    std::fs::write(d.path().join("Beta.md"), "# Beta\nThe secret plan.\n").unwrap();
    let agents = tempfile::tempdir().unwrap();
    *v.agents.home.lock() = Some(agents.path().canonicalize().unwrap());
    let addr = crate::mcp::serve_http(v.clone(), "the-vaults-token".into()).unwrap();
    v.set_mcp_url(Some(format!("http://{addr}/mcp")));
    (d, home, agents, v)
}

/// A notes-only conversation with the stand-in, once its session is open; none where there is
/// no sandbox (then starting one must say so).
fn start_notes(v: &Arc<Vault>, notes: &[&str]) -> Option<String> {
    let notes: Vec<String> = notes.iter().map(|n| n.to_string()).collect();
    let id = match agent::new(v, "stand-in", "", "notes", &notes) {
        Ok(r) => r["state"]["id"].as_str().unwrap().to_string(),
        Err(e) => {
            assert!(
                e.contains("sandbox") && e.contains("Ollama"),
                "refused without saying why: {e}"
            );
            eprintln!("no sandbox here, so not checked: {e}");
            return None;
        }
    };
    wait_for("the session's options", 30, || {
        !state(v, &id)["state"]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    });
    Some(id)
}

#[test]
fn a_notes_only_harness_gets_its_notes_and_cannot_reach_the_vault() {
    let (d, home, agents, v) = notes_setup();
    let Some(id) = start_notes(&v, &["Alpha.md"]) else {
        return;
    };
    let root = v.root().to_string_lossy().into_owned();
    // The first question brings the notes: Alpha's text, and what the agent may reach.
    let a = ask(&v, &id, "context");
    assert!(
        a.text.contains("only those") && a.text.contains("The launch is on Friday."),
        "{}",
        a.text
    );
    assert!(!a.text.contains("secret"), "{}", a.text);
    assert!(
        a.text.contains("Open note: Alpha.md"),
        "Alpha is one of the notes: {}",
        a.text
    );
    // After that, only what is new.
    let a = ask(&v, &id, "context");
    assert!(
        !a.text.contains("Friday"),
        "sent again unchanged: {}",
        a.text
    );
    std::fs::write(
        d.path().join("Alpha.md"),
        "# Alpha\nThe launch moved to Monday.\n",
    )
    .unwrap();
    let a = ask(&v, &id, "context");
    assert!(
        a.text.contains("changed since you saw them") && a.text.contains("Monday"),
        "{}",
        a.text
    );
    agent::set_notes(&v, &id, &["Beta.md".into()]).unwrap();
    let a = ask(&v, &id, "context");
    assert!(
        a.text.contains("The secret plan.") && a.text.contains("no longer reach them: Alpha.md"),
        "{}",
        a.text
    );
    assert!(
        !a.text.contains("Open note: Alpha.md"),
        "Alpha is not one of them now: {}",
        a.text
    );
    // It works in a folder of its own, with an `ox mcp` that knows neither the vault nor its token.
    let folder = agents.path().canonicalize().unwrap().join(&id);
    assert!(folder.is_dir());
    let a = ask(&v, &id, "mcp");
    assert!(
        a.text.contains(&folder.to_string_lossy().into_owned()),
        "{}",
        a.text
    );
    assert!(
        !a.text.contains(&root) && !a.text.contains("--vault"),
        "{}",
        a.text
    );
    assert!(
        !a.text.contains("the-vaults-token") && a.text.contains(crate::mcp::SCOPE_TOKEN_ENV),
        "{}",
        a.text
    );
    // Its own tools find the vault and Ox's settings empty.
    let a = ask(&v, &id, &format!("ls {root}"));
    assert_eq!(a.text, format!("Listing {root}: []"));
    let a = ask(&v, &id, &format!("cat {root}/Beta.md"));
    assert!(a.text.starts_with("Could not read"), "{}", a.text);
    let a = ask(&v, &id, &format!("ls {}", home.path().display()));
    assert!(a.text.ends_with(": []"), "{}", a.text);
    let a = ask(
        &v,
        &id,
        &format!("ls {}", crate::instance::runtime_dir().display()),
    );
    assert!(
        a.text.ends_with(": []") || a.text.starts_with("Could not list"),
        "{}",
        a.text
    );
    assert_eq!(ask(&v, &id, "env OX_VAULT").text, "OX_VAULT is not set");
    // /tmp and the session's runtime folder are its own: what is there outside, such as the
    // session's D-Bus, is not there inside.
    let outside = tempfile::Builder::new()
        .prefix("ox-outside-")
        .tempdir_in("/tmp")
        .unwrap();
    std::fs::write(outside.path().join("x.txt"), "outside").unwrap();
    let a = ask(&v, &id, &format!("cat {}/x.txt", outside.path().display()));
    assert!(a.text.starts_with("Could not read"), "{}", a.text);
    let a = ask(&v, &id, "ls /tmp");
    let name = outside.path().file_name().unwrap().to_string_lossy();
    assert!(!a.text.contains(&*name), "{}", a.text);
    if let Some(r) = std::env::var_os("XDG_RUNTIME_DIR").filter(|r| !r.is_empty()) {
        let r = PathBuf::from(r);
        let a = ask(&v, &id, &format!("ls {}", r.display()));
        assert!(
            a.text.starts_with("Listing") && !a.text.contains("bus"),
            "{}",
            a.text
        );
        let inside = a.text.matches(", ").count() + 1;
        let real = std::fs::read_dir(&r).map(|d| d.count()).unwrap_or(0);
        assert!(inside <= 1 || inside < real, "{} (outside: {real})", a.text);
    }
    // Its own folder is there, in /tmp or not.
    std::fs::write(folder.join("mine.txt"), "its own").unwrap();
    let a = ask(
        &v,
        &id,
        &format!("cat {}", folder.join("mine.txt").display()),
    );
    assert_eq!(
        a.text,
        format!("Read {}: its own", folder.join("mine.txt").display())
    );
    // The system is there as it was, devices too: a child's output can go to /dev/null.
    assert_eq!(ask(&v, &id, "cat /dev/null").text, "Read /dev/null: ");
    // Ox serves it files in its own folder only.
    let a = ask(&v, &id, &format!("fsread {root}/Beta.md"));
    assert!(
        a.text.starts_with("Ox refused") && a.text.contains("read_note"),
        "{}",
        a.text
    );
    std::fs::write(folder.join("own.txt"), "mine").unwrap();
    let a = ask(
        &v,
        &id,
        &format!("fsread {}", folder.join("own.txt").display()),
    );
    assert_eq!(a.text, "Ox gave: mine");
    // A conversation on the whole vault, meanwhile, has the harness of its own, unsandboxed.
    let whole = start(&v);
    let a = ask(&v, &whole, &format!("ls {root}"));
    assert!(
        a.text.contains("Alpha.md") && a.text.contains("Beta.md"),
        "{}",
        a.text
    );
    // Deleted, the conversation takes its folder with it.
    agent::delete(&v, &id).unwrap();
    assert!(!folder.exists());
}

#[test]
fn a_notes_only_harness_goes_on_after_ox_starts_again_with_a_new_token() {
    let (d, home, agents, v) = notes_setup();
    let Some(id) = start_notes(&v, &["Alpha.md"]) else {
        return;
    };
    let before = ask(&v, &id, "mcp").text;
    v.agents.shutdown();
    drop(v);
    let v = Vault::open(d.path()).unwrap();
    with_stand_in(&v, home.path(), "");
    *v.agents.home.lock() = Some(agents.path().canonicalize().unwrap());
    let addr = crate::mcp::serve_http(v.clone(), "the-vaults-token".into()).unwrap();
    v.set_mcp_url(Some(format!("http://{addr}/mcp")));
    assert_eq!(state(&v, &id)["state"]["notes"], json!(["Alpha.md"]));
    wait_for("the options again", 30, || {
        !state(&v, &id)["state"]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    });
    // The notes go along again with the first question, the harness having been told in
    // another run.
    let a = ask(&v, &id, "context");
    assert!(a.text.contains("The launch is on Friday."), "{}", a.text);
    let after = ask(&v, &id, "mcp").text;
    assert!(after.contains(crate::mcp::SCOPE_TOKEN_ENV), "{after}");
    assert_ne!(before, after, "the token changes with each run of Ox");
}
