//! Conversations, and Ox's own agent against a pretend Ollama.

use super::ollama::tests::{Answer, fake_ollama, send};
use super::*;
use crate::vault::{Event, Vault};
use std::time::{Duration, Instant};

pub(crate) fn vault() -> (tempfile::TempDir, Arc<Vault>) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("Alpha.md"),
        "# Alpha\nThe launch is on Friday.\n",
    )
    .unwrap();
    let v = Vault::open(d.path()).unwrap();
    (d, v)
}

/// The `agent` events sent, in order.
pub(crate) type Seen = Arc<Mutex<Vec<(String, u64, Value)>>>;

pub(crate) fn listen(v: &Vault) -> Seen {
    let seen: Seen = Default::default();
    let s2 = seen.clone();
    v.subscribe(move |e| {
        if let Event::Agent { session, seq, data } = e {
            s2.lock().push((session.clone(), *seq, data.clone()));
        }
    });
    seen
}

pub(crate) fn wait_for(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("waited {secs} s for {what}");
}

pub(crate) fn state(v: &Arc<Vault>, id: &str) -> Value {
    open(v, id).unwrap()
}

pub(crate) fn running(v: &Arc<Vault>, id: &str) -> bool {
    state(v, id)["state"]["running"].as_bool().unwrap()
}

pub(crate) fn items(v: &Arc<Vault>, id: &str) -> Vec<Item> {
    serde_json::from_value(state(v, id)["items"].clone()).unwrap()
}

pub(crate) fn wait_done(v: &Arc<Vault>, id: &str) {
    wait_for("the turn to end", 20, || !running(v, id));
}

fn line(content: &str, done: bool) -> String {
    format!(
        "{}\n",
        json!({ "message": { "role": "assistant", "content": content }, "done": done })
    )
}

fn settings(url: &str) -> OllamaSettings {
    OllamaSettings {
        url: url.into(),
        model: "test".into(),
        allow_writes: false,
        num_ctx: 0,
        idle_timeout: 0,
        temperature: None,
    }
}

fn start(v: &Arc<Vault>, url: &str, text: &str, s: OllamaSettings) -> String {
    let _ = url;
    let id = new(v, BUILTIN, "", "", &[]).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    prompt(v, &id, text, "Open note: Alpha.md", "", s).unwrap();
    id
}

fn tool_call(name: &str, args: Value) -> String {
    format!(
        "{}\n",
        json!({ "message": { "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": name, "arguments": args } }] }, "done": true })
    )
}

#[test]
fn answers_after_a_tool_and_keeps_the_conversation() {
    let (d, v) = vault();
    let seen = listen(&v);
    let (url, asked) = fake_ollama(vec![
        send(&tool_call("read_note", json!({ "path": "Alpha" }))),
        send(&(line("It is on ", false) + &line("Friday.", true))),
    ]);
    let id = start(&v, &url, "When is the launch?", settings(&url));
    wait_done(&v, &id);
    let it = items(&v, &id);
    let kinds: Vec<&str> = it.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(kinds, ["user", "tool", "assistant"], "{it:?}");
    assert_eq!(it[1].name, "read_note");
    assert_eq!(it[1].status, "completed");
    assert!(it[1].result.contains("The launch is on Friday."));
    assert_eq!(it[2].text, "It is on Friday.");
    // Ollama was sent the system prompt with what is open, and the tool's result next time.
    let asked = asked.lock();
    assert!(
        asked[0]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Open note: Alpha.md")
    );
    let names: Vec<&str> = asked[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"read_note") && !names.contains(&"write_note"));
    assert_eq!(
        asked[1]["messages"].as_array().unwrap().len(),
        4,
        "system, user, tool call, tool result"
    );
    // Events are numbered one by one.
    let nums: Vec<u64> = seen
        .lock()
        .iter()
        .filter(|(s, ..)| *s == id)
        .map(|(_, n, _)| *n)
        .collect();
    assert_eq!(nums, (1..=nums.len() as u64).collect::<Vec<_>>());
    assert_eq!(state(&v, &id)["seq"].as_u64().unwrap(), nums.len() as u64);
    // Kept on disk: listed, and read back by an Ox started again.
    let list = sessions(&v);
    assert_eq!(list["sessions"][0]["id"], id.as_str());
    assert_eq!(list["sessions"][0]["title"], "When is the launch?");
    assert_eq!(list["sessions"][0]["agent"], "ollama");
    drop(v);
    let v = Vault::open(d.path()).unwrap();
    let again = items(&v, &id);
    assert_eq!(again, it);
    let s = session(&v, &id).unwrap();
    assert_eq!(s.lock().llm.len(), 4, "user, call, result, answer");
}

#[test]
fn a_stream_cut_short_says_so() {
    let (_d, v) = vault();
    let think = |t: &str| {
        format!(
            "{}\n",
            json!({ "message": { "role": "assistant", "content": "", "thinking": t }, "done": false })
        )
    };
    let (url, _) = fake_ollama(vec![send(&(think("Let me ") + &think("look at")))]);
    let id = start(&v, &url, "Q", settings(&url));
    wait_done(&v, &id);
    let it = items(&v, &id);
    assert_eq!(it[1].thinking, "Let me look at");
    let last = it.last().unwrap();
    assert_eq!(last.kind, "error");
    assert!(last.text.contains("stopped in the middle"), "{}", last.text);
}

#[test]
fn the_end_of_the_context_window_says_so() {
    let (_d, v) = vault();
    let done = format!(
        "{}\n",
        json!({ "message": { "role": "assistant", "content": "" }, "done": true, "done_reason": "length", "prompt_eval_count": 950, "eval_count": 50 })
    );
    let (url, _) = fake_ollama(vec![send(&(line("Half an ans", false) + &done))]);
    let mut s = settings(&url);
    s.num_ctx = 1000;
    let id = start(&v, &url, "Q", s);
    wait_done(&v, &id);
    let it = items(&v, &id);
    let notices: Vec<&Item> = it.iter().filter(|i| i.kind == "notice").collect();
    assert_eq!(notices.len(), 2, "{it:?}");
    assert!(notices[0].text.contains("context window"));
    assert_eq!(notices[1].reason, "max_tokens");
    assert!(
        notices[1].text.contains("1000 tokens"),
        "{}",
        notices[1].text
    );
    assert_eq!(
        state(&v, &id)["state"]["usage"],
        json!({ "used": 1000, "size": 1000 })
    );
}

#[test]
fn too_many_rounds_of_tools_say_so() {
    let (_d, v) = vault();
    let answers = (0..ollama::MAX_ROUNDS)
        .map(|_| send(&tool_call("read_note", json!({ "path": "Alpha" }))))
        .collect();
    let (url, _) = fake_ollama(answers);
    let id = start(&v, &url, "Q", settings(&url));
    wait_done(&v, &id);
    let last = items(&v, &id).pop().unwrap();
    assert_eq!(last.reason, "max_turn_requests");
    assert!(last.text.contains("12 rounds"));
}

#[test]
fn silence_is_given_up_after_the_time_limit() {
    let (_d, v) = vault();
    let (url, _) = fake_ollama(vec![Answer::Silent(Duration::from_secs(6))]);
    let mut s = settings(&url);
    s.idle_timeout = 1;
    let t = Instant::now();
    let id = start(&v, &url, "Q", s);
    wait_done(&v, &id);
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    let last = items(&v, &id).pop().unwrap();
    assert_eq!(last.kind, "error");
    assert!(
        last.text.contains("No word from Ollama for 1 seconds"),
        "{}",
        last.text
    );
}

#[test]
fn stop_works_while_ollama_is_silent() {
    let (_d, v) = vault();
    let (url, _) = fake_ollama(vec![Answer::Silent(Duration::from_secs(10))]);
    let id = start(&v, &url, "Q", settings(&url));
    std::thread::sleep(Duration::from_millis(300));
    assert!(running(&v, &id));
    assert_eq!(state(&v, &id)["state"]["status"]["phase"], "waiting");
    let t = Instant::now();
    assert!(cancel(&v, &id).unwrap());
    wait_done(&v, &id);
    assert!(
        t.elapsed() < Duration::from_millis(1000),
        "{:?}",
        t.elapsed()
    );
    let last = items(&v, &id).pop().unwrap();
    assert_eq!(
        (last.kind.as_str(), last.reason.as_str()),
        ("notice", "cancelled")
    );
    assert!(!cancel(&v, &id).unwrap(), "nothing left to stop");
}

#[test]
fn thinking_without_an_answer_says_so() {
    let (_d, v) = vault();
    let done = format!(
        "{}\n",
        json!({ "message": { "role": "assistant", "content": "", "thinking": "Hmm." }, "done": true, "done_reason": "stop" })
    );
    let (url, _) = fake_ollama(vec![send(&done)]);
    let id = start(&v, &url, "Q", settings(&url));
    wait_done(&v, &id);
    let last = items(&v, &id).pop().unwrap();
    assert_eq!(last.kind, "notice");
    assert!(last.text.contains("without writing an answer"));
}

#[test]
fn a_window_opened_mid_answer_gets_it_so_far() {
    let (_d, v) = vault();
    let pieces = vec![
        line("One ", false),
        line("two ", false),
        line("three.", true),
    ];
    let (url, _) = fake_ollama(vec![Answer::Drip(pieces, Duration::from_millis(300))]);
    let id = start(&v, &url, "Q", settings(&url));
    wait_for("part of the answer", 5, || {
        items(&v, &id).last().is_some_and(|i| i.text == "One ")
    });
    let mid = state(&v, &id);
    assert_eq!(mid["state"]["running"], true);
    assert_eq!(mid["state"]["status"]["phase"], "writing");
    assert!(mid["seq"].as_u64().unwrap() > 0);
    wait_done(&v, &id);
    assert_eq!(items(&v, &id).last().unwrap().text, "One two three.");
}

#[test]
fn changes_wait_for_permission() {
    let (_d, v) = vault();
    let write = |p: &str| tool_call("write_note", json!({ "path": p, "content": "Hello\n" }));
    let (url, _) = fake_ollama(vec![
        send(&write("New.md")),
        send(&line("Done.", true)),
        send(&write("Other.md")),
        send(&line("Not done.", true)),
    ]);
    let mut s = settings(&url);
    s.allow_writes = true;
    let id = start(&v, &url, "Write it", s.clone());
    wait_for("the request", 5, || {
        !state(&v, &id)["state"]["permission"].is_null()
    });
    // A window that opens now sees the request.
    let st = state(&v, &id)["state"].clone();
    let p = &st["permission"];
    assert_eq!(st["status"]["phase"], "approval");
    assert_eq!(p["diffs"][0]["path"], "New.md");
    assert!(p["diffs"][0]["old"].is_null());
    assert_eq!(p["diffs"][0]["new"], "Hello\n");
    let kinds: Vec<&str> = p["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["allow_once", "allow_always", "reject_once"]);
    let req = p["id"].as_u64().unwrap();
    assert!(
        !answer(&v, &id, req + 1, Some("allow_once".into())).unwrap(),
        "not this request"
    );
    assert!(answer(&v, &id, req, Some("allow_once".into())).unwrap());
    wait_done(&v, &id);
    assert_eq!(
        std::fs::read_to_string(v.root().join("New.md")).unwrap(),
        "Hello\n"
    );
    assert!(state(&v, &id)["state"]["permission"].is_null());
    // Refused in another turn: nothing written, and the model is told.
    prompt(&v, &id, "And another", "", "", s).unwrap();
    wait_for("the second request", 5, || {
        !state(&v, &id)["state"]["permission"].is_null()
    });
    let req = state(&v, &id)["state"]["permission"]["id"]
        .as_u64()
        .unwrap();
    answer(&v, &id, req, Some("reject_once".into())).unwrap();
    wait_done(&v, &id);
    assert!(!v.root().join("Other.md").exists());
    let it = items(&v, &id);
    let tool = it.iter().rfind(|i| i.kind == "tool").unwrap();
    assert_eq!(tool.status, "failed");
    assert!(tool.result.contains("declined"));
}

#[test]
fn writes_are_refused_when_off() {
    let (_d, v) = vault();
    let (url, _) = fake_ollama(vec![
        send(&tool_call(
            "write_note",
            json!({ "path": "B.md", "content": "x" }),
        )),
        send(&line("OK.", true)),
    ]);
    let id = start(&v, &url, "Q", settings(&url));
    wait_done(&v, &id);
    let tool = items(&v, &id)
        .into_iter()
        .find(|i| i.kind == "tool")
        .unwrap();
    assert_eq!(tool.status, "failed");
    assert!(tool.result.contains("turned off"));
    assert!(!v.root().join("B.md").exists());
    assert!(ollama::base("https://x").is_err());
    assert_eq!(ollama::base("").unwrap(), "http://localhost:11434");
    assert_eq!(ollama::base("box:11434/").unwrap(), "http://box:11434");
}

#[test]
fn ollama_not_running_says_where() {
    let (_d, v) = vault();
    // Nothing listens on this port.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    let id = start(&v, &url, "Q", settings(&url));
    wait_done(&v, &id);
    let last = items(&v, &id).pop().unwrap();
    assert_eq!(last.kind, "error");
    assert!(
        last.text.contains("not reachable") && last.text.contains(&url),
        "{}",
        last.text
    );
}

#[test]
fn conversations_are_renamed_given_a_model_and_deleted() {
    let (_d, v) = vault();
    let (url, _) = fake_ollama(vec![send(&line("Hi.", true))]);
    let id = start(&v, &url, "Hello there", settings(&url));
    wait_done(&v, &id);
    assert_eq!(state(&v, &id)["state"]["model"], "test");
    rename(&v, &id, "Greetings").unwrap();
    set_option(&v, &id, "model", "other:1b").unwrap();
    assert!(set_option(&v, &id, "mode", "x").is_err());
    let l = store::load(&v, &id).unwrap();
    assert_eq!(l.header.title, "Greetings");
    assert_eq!(l.header.model, "other:1b");
    assert!(prompt(&v, &id, "  ", "", "", settings(&url)).is_err());
    assert!(delete(&v, &id).unwrap());
    assert!(open(&v, &id).is_err());
    assert!(sessions(&v)["sessions"].as_array().unwrap().is_empty());
    assert!(open(&v, "../x").is_err());
    // A conversation nobody asked anything is not kept.
    let empty = new(&v, BUILTIN, "", "", &[]).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!store::exists(&v, &empty));
    assert!(new(&v, "no-such-agent", "", "", &[]).is_err());
}

#[test]
fn agents_are_listed() {
    let (_d, v) = vault();
    let a = agents(&v);
    assert_eq!(a[0].id, BUILTIN);
    assert!(a[0].found);
    let ids: Vec<&str> = a.iter().map(|a| a.id.as_str()).collect();
    assert!(ids.contains(&"hermes") && ids.contains(&"claude-code") && ids.contains(&"opencode"));
}

/// Alpha, and a private Beta that a notes-only conversation on Alpha must never see.
fn two_notes() -> (tempfile::TempDir, Arc<Vault>) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("Alpha.md"),
        "# Alpha\nThe launch is on Friday.\n",
    )
    .unwrap();
    std::fs::write(d.path().join("Beta.md"), "# Beta\nThe secret plan.\n").unwrap();
    let v = Vault::open(d.path()).unwrap();
    (d, v)
}

/// The next request for permission, after the one numbered `after`.
fn next_permission(v: &Arc<Vault>, id: &str, after: u64) -> u64 {
    let mut got = 0;
    wait_for("a request for permission", 10, || {
        got = state(v, id)["state"]["permission"]["id"]
            .as_u64()
            .unwrap_or(0);
        got > after
    });
    got
}

fn notes_only(v: &Arc<Vault>, notes: &[&str]) -> String {
    let notes: Vec<String> = notes.iter().map(|n| n.to_string()).collect();
    new(v, BUILTIN, "", NOTES, &notes).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn tool_names(asked: &Value) -> Vec<String> {
    asked["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_notes_only_conversation_gets_its_notes_and_their_tools_alone() {
    let (_d, v) = two_notes();
    let (url, asked) = fake_ollama(vec![
        send(&tool_call("read_note", json!({ "path": "Beta" }))),
        send(&line("Nothing about Beta.", true)),
    ]);
    let id = notes_only(&v, &["Alpha.md"]);
    let st = state(&v, &id)["state"].clone();
    assert_eq!(st["access"], "notes");
    assert_eq!(st["notes"], json!(["Alpha.md"]));
    // The open note is Beta: it is not one of the notes, so it does not go along.
    prompt(
        &v,
        &id,
        "What is in Beta?",
        "Open note: Beta.md",
        "Beta.md",
        settings(&url),
    )
    .unwrap();
    wait_done(&v, &id);
    let it = items(&v, &id);
    assert_eq!(it[1].name, "read_note");
    assert_eq!(it[1].status, "failed", "{:?}", it[1]);
    assert!(
        it[1]
            .result
            .contains("not one of the notes in this conversation")
    );
    let asked = asked.lock();
    let system = asked[0]["messages"][0]["content"].as_str().unwrap();
    assert!(
        system.contains("The launch is on Friday."),
        "Alpha's text: {system}"
    );
    assert!(
        !system.contains("secret") && !system.contains("Beta"),
        "{system}"
    );
    assert!(
        !system.contains(&v.name()),
        "not the vault's name: {system}"
    );
    let names = tool_names(&asked[0]);
    assert!(names.contains(&"read_note".to_string()) && names.contains(&"search".to_string()));
    for n in [
        "backlinks",
        "query",
        "query_tasks",
        "capture",
        "list_templates",
        "write_note",
    ] {
        assert!(!names.contains(&n.to_string()), "{n} offered: {names:?}");
    }
    // Every round's system prompt has the notes; the tool's refusal went back to the model.
    let tool_result = asked[1]["messages"].as_array().unwrap().last().unwrap()["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        tool_result.contains("not one of the notes"),
        "{tool_result}"
    );
    drop(asked);
    // The open note goes along when it is one of them.
    let (url, asked) = fake_ollama(vec![send(&line("Fine.", true))]);
    prompt(
        &v,
        &id,
        "And Alpha?",
        "Open note: Alpha.md\nSelected text: launch",
        "Alpha.md",
        settings(&url),
    )
    .unwrap();
    wait_done(&v, &id);
    assert!(
        asked.lock()[0]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Selected text: launch")
    );
}

#[test]
fn notes_are_added_taken_off_and_kept_with_the_conversation() {
    let (_d, v) = two_notes();
    assert!(
        new(&v, BUILTIN, "", NOTES, &["Nope.md".into()]).is_err(),
        "a note that is not there"
    );
    assert!(new(&v, BUILTIN, "", NOTES, &["../x.md".into()]).is_err());
    assert!(new(&v, BUILTIN, "", "everything", &[]).is_err());
    let id = notes_only(&v, &["Alpha.md", "Alpha.md"]);
    assert_eq!(
        state(&v, &id)["state"]["notes"],
        json!(["Alpha.md"]),
        "each once"
    );
    let (url, asked) = fake_ollama(vec![send(&line("Both.", true))]);
    set_notes(&v, &id, &["Alpha.md".into(), "Beta.md".into()]).unwrap();
    prompt(&v, &id, "Compare", "", "", settings(&url)).unwrap();
    wait_done(&v, &id);
    assert!(
        asked.lock()[0]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("The secret plan.")
    );
    set_notes(&v, &id, &["Beta.md".into()]).unwrap();
    // Read back as a later run of Ox would.
    v.agents.sessions.lock().clear();
    let st = state(&v, &id)["state"].clone();
    assert_eq!(st["access"], "notes");
    assert_eq!(st["notes"], json!(["Beta.md"]));
    let listed = sessions(&v)["sessions"][0].clone();
    assert_eq!(listed["access"], "notes");
    // A conversation on the whole vault has no notes to set.
    let whole = new(&v, BUILTIN, "", "", &[]).unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(state(&v, &whole)["state"]["access"], "vault");
    assert!(set_notes(&v, &whole, &["Alpha.md".into()]).is_err());
}

#[test]
fn a_note_the_agent_creates_joins_the_conversation() {
    let (d, v) = two_notes();
    let (url, _asked) = fake_ollama(vec![
        send(&tool_call(
            "write_note",
            json!({ "path": "Summary.md", "content": "# Summary\n" }),
        )),
        send(&tool_call(
            "write_note",
            json!({ "path": "Beta.md", "mode": "append", "content": "more" }),
        )),
        send(&line("Done.", true)),
    ]);
    let id = notes_only(&v, &["Alpha.md"]);
    let mut s = settings(&url);
    s.allow_writes = true;
    prompt(&v, &id, "Summarise", "", "", s).unwrap();
    let mut last = 0;
    for _ in 0..2 {
        last = next_permission(&v, &id, last);
        answer(&v, &id, last, Some("allow_once".into())).unwrap();
    }
    wait_done(&v, &id);
    assert!(d.path().join("Summary.md").exists());
    assert_eq!(
        state(&v, &id)["state"]["notes"],
        json!(["Alpha.md", "Summary.md"])
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("Beta.md")).unwrap(),
        "# Beta\nThe secret plan.\n",
        "Beta untouched"
    );
    let it = items(&v, &id);
    let tools: Vec<&Item> = it.iter().filter(|i| i.kind == "tool").collect();
    assert_eq!(tools[1].status, "failed", "{:?}", tools[1]);
}
