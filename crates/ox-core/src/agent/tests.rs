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
    let id = new(v, BUILTIN, "").unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    prompt(v, &id, text, "Open note: Alpha.md", s).unwrap();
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
    prompt(&v, &id, "And another", "", s).unwrap();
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
    assert!(prompt(&v, &id, "  ", "", settings(&url)).is_err());
    assert!(delete(&v, &id).unwrap());
    assert!(open(&v, &id).is_err());
    assert!(sessions(&v)["sessions"].as_array().unwrap().is_empty());
    assert!(open(&v, "../x").is_err());
    // A conversation nobody asked anything is not kept.
    let empty = new(&v, BUILTIN, "").unwrap()["state"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!store::exists(&v, &empty));
    assert!(new(&v, "no-such-agent", "").is_err());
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
