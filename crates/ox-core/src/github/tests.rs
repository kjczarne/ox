//! The GitHub source against a stand-in for GitHub: GraphQL for a project, REST for an issue
//! search and issues, answering as GitHub does from a state the tests can change.

use super::*;
use crate::rpc::dispatch;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

/// A field value of a project item, as GraphQL gives it.
fn select(field: &str, name: &str, id: &str) -> Value {
    json!({ "__typename": "ProjectV2ItemFieldSingleSelectValue", "name": name, "optionId": id, "field": { "name": field } })
}
fn date_v(field: &str, d: &str) -> Value {
    json!({ "__typename": "ProjectV2ItemFieldDateValue", "date": d, "field": { "name": field } })
}
fn number_v(field: &str, n: f64) -> Value {
    json!({ "__typename": "ProjectV2ItemFieldNumberValue", "number": n, "field": { "name": field } })
}
fn text_v(field: &str, t: &str) -> Value {
    json!({ "__typename": "ProjectV2ItemFieldTextValue", "text": t, "field": { "name": field } })
}

fn project_fields_json() -> Value {
    json!([
        { "__typename": "ProjectV2Field", "id": "F_title", "name": "Title", "dataType": "TITLE" },
        { "__typename": "ProjectV2Field", "id": "F_who", "name": "Assignees", "dataType": "ASSIGNEES" },
        { "__typename": "ProjectV2SingleSelectField", "id": "F_status", "name": "Status", "dataType": "SINGLE_SELECT",
          "options": [ { "id": "o_todo", "name": "Todo" }, { "id": "o_ip", "name": "In Progress" }, { "id": "o_done", "name": "Done" } ] },
        { "__typename": "ProjectV2SingleSelectField", "id": "F_prio", "name": "Priority", "dataType": "SINGLE_SELECT",
          "options": [ { "id": "p0", "name": "P0" }, { "id": "p1", "name": "P1" }, { "id": "p2", "name": "P2" } ] },
        { "__typename": "ProjectV2Field", "id": "F_hours", "name": "Hours", "dataType": "NUMBER" },
        { "__typename": "ProjectV2Field", "id": "F_start", "name": "Start", "dataType": "DATE" },
        { "__typename": "ProjectV2Field", "id": "F_due", "name": "Due", "dataType": "DATE" },
        { "__typename": "ProjectV2Field", "id": "F_area", "name": "Area", "dataType": "TEXT" },
        { "__typename": "ProjectV2IterationField", "id": "F_sprint", "name": "Sprint", "dataType": "ITERATION",
          "configuration": { "iterations": [ { "id": "it3", "title": "Sprint 3", "startDate": "2026-12-14", "duration": 14 } ],
                             "completedIterations": [ { "id": "it2", "title": "Sprint 2", "startDate": "2026-11-30", "duration": 14 } ] } }
    ])
}

fn items_json() -> Value {
    json!([
        { "id": "PVTI_1", "type": "ISSUE", "isArchived": false, "updatedAt": "2026-12-15T10:00:00Z",
          "fieldValues": { "nodes": [
            text_v("Title", "Fix the login"), select("Status", "In Progress", "o_ip"), select("Priority", "P1", "p1"),
            number_v("Hours", 4.0), date_v("Start", "2026-12-14"), date_v("Due", "2026-12-18"), text_v("Area", "auth"),
            { "__typename": "ProjectV2ItemFieldIterationValue", "title": "Sprint 3", "iterationId": "it3", "startDate": "2026-12-14", "duration": 14, "field": { "name": "Sprint" } }
          ] },
          "content": { "__typename": "Issue", "id": "I_12", "number": 12, "title": "Fix the  login", "url": "https://github.com/an-org/app/issues/12",
                       "state": "OPEN", "repository": { "nameWithOwner": "an-org/app" },
                       "assignees": { "nodes": [ { "login": "ann-gh" } ] }, "labels": { "nodes": [ { "name": "bug" } ] } } },
        { "id": "PVTI_2", "type": "DRAFT_ISSUE", "isArchived": false, "updatedAt": "2026-12-15T11:00:00Z",
          "fieldValues": { "nodes": [ select("Status", "Todo", "o_todo") ] },
          "content": { "__typename": "DraftIssue", "id": "DI_2", "title": "Write the plan", "assignees": { "nodes": [] } } },
        { "id": "PVTI_3", "type": "PULL_REQUEST", "isArchived": false, "updatedAt": "2026-12-16T09:00:00Z",
          "fieldValues": { "nodes": [] },
          "content": { "__typename": "PullRequest", "id": "PR_13", "number": 13, "title": "Speed up search", "url": "https://github.com/an-org/app/pull/13",
                       "state": "MERGED", "repository": { "nameWithOwner": "an-org/app" }, "assignees": { "nodes": [] }, "labels": { "nodes": [] } } },
        { "id": "PVTI_4", "type": "ISSUE", "isArchived": true, "updatedAt": "2026-12-01T09:00:00Z",
          "fieldValues": { "nodes": [] }, "content": { "__typename": "Issue", "id": "I_9", "number": 9, "title": "Old", "state": "CLOSED",
                       "repository": { "nameWithOwner": "an-org/app" }, "assignees": { "nodes": [] }, "labels": { "nodes": [] } } }
    ])
}

fn issue_json(base: &str, repo: &str, n: u64, title: &str, pr: bool) -> Value {
    let mut j = json!({
        "number": n, "title": title, "state": "open", "node_id": format!("I_{n}"),
        "html_url": format!("https://github.com/{repo}/issues/{n}"),
        "repository_url": format!("{base}/repos/{repo}"),
        "assignees": [], "labels": [ { "name": "docs" } ], "updated_at": "2026-12-16T08:00:00Z",
    });
    if pr {
        j["pull_request"] = json!({ "url": "x" });
    }
    j
}

/// A stand-in for GitHub, with the token "secret".
struct Fake {
    base: String,
    /// `{ items, issues: { "o/r#N": issue }, calls: [ { method, path, body, etag } ] }`.
    state: Arc<Mutex<Value>>,
}

impl Fake {
    fn calls(&self) -> Vec<Value> {
        self.state.lock()["calls"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
    /// The calls that changed something.
    fn writes(&self) -> Vec<Value> {
        self.calls()
            .into_iter()
            .filter(|c| {
                c["method"] == "PATCH"
                    || c["method"] == "POST" && c["path"] != "/graphql"
                    || c["body"]["query"]
                        .as_str()
                        .is_some_and(|q| q.trim_start().starts_with("mutation"))
            })
            .collect()
    }
    fn item(&self, id: &str) -> Value {
        self.state.lock()["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .cloned()
            .unwrap()
    }
    fn set_field(&self, id: &str, value: Value) {
        let mut st = self.state.lock();
        let item = st["items"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|i| i["id"] == id)
            .unwrap();
        let nodes = item["fieldValues"]["nodes"].as_array_mut().unwrap();
        nodes.retain(|n| n["field"]["name"] != value["field"]["name"]);
        nodes.push(value);
    }
}

/// A request: its method, target, headers (lower-case names) and body.
type Request = (String, String, Vec<(String, String)>, Vec<u8>);

fn read_request(stream: &std::net::TcpStream) -> Option<Request> {
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut headers = vec![];
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok()?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (k, v) = h.split_once(':').unwrap_or((h, ""));
        headers.push((k.to_lowercase(), v.trim().to_string()));
    }
    let header = |k: &str| headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let mut body = vec![];
    if let Some(n) = header("content-length").and_then(|l| l.parse::<usize>().ok()) {
        body = vec![0; n];
        r.read_exact(&mut body).ok()?;
    } else if header("transfer-encoding").is_some_and(|t| t.contains("chunked")) {
        loop {
            let mut size = String::new();
            r.read_line(&mut size).ok()?;
            let n = usize::from_str_radix(size.trim(), 16).ok()?;
            let mut chunk = vec![0; n + 2];
            r.read_exact(&mut chunk).ok()?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
        }
    }
    let mut parts = line.split_whitespace();
    Some((
        parts.next()?.to_string(),
        parts.next()?.to_string(),
        headers,
        body,
    ))
}

fn fake() -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = Arc::new(Mutex::new(json!({
        "items": items_json(),
        "issues": {
            "an-org/docs#7": issue_json(&base, "an-org/docs", 7, "Review the guide", false),
            "an-org/docs#8": issue_json(&base, "an-org/docs", 8, "Update the examples", true),
        },
        "etag": "\"e1\"",
        "calls": [],
    })));
    let (st, b) = (state.clone(), base.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Some((method, target, headers, body)) = read_request(&stream) else {
                continue;
            };
            let header = |k: &str| headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let path = target.split('?').next().unwrap_or("").to_string();
            st.lock()["calls"].as_array_mut().unwrap().push(json!({
                "method": method, "path": path, "target": target, "body": body,
                "etag": header("if-none-match"),
            }));
            let (status, etag, text) =
                if header("authorization").as_deref() != Some("Bearer secret") {
                    (
                        401,
                        None,
                        json!({ "message": "Bad credentials" }).to_string(),
                    )
                } else if path == "/graphql" {
                    (200, None, graphql(&st, &body).to_string())
                } else {
                    rest(&st, &b, &method, &path, header("if-none-match"), &body)
                };
            let mut w = stream;
            let tag = etag.map(|e| format!("ETag: {e}\r\n")).unwrap_or_default();
            let _ = write!(
                w,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{tag}Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    Fake { base, state }
}

fn graphql(st: &Arc<Mutex<Value>>, body: &Value) -> Value {
    let q = body["query"].as_str().unwrap_or("");
    let vars = &body["variables"];
    let mut s = st.lock();
    if q.contains("repositoryOwner") {
        return json!({ "data": { "repositoryOwner": { "__typename": "Organization" } } });
    }
    if q.contains("projectsV2(") {
        return json!({ "data": { "organization": { "projectsV2": { "nodes": [
            { "number": 5, "title": "Roadmap", "url": "https://github.com/orgs/an-org/projects/5", "closed": false },
            { "number": 2, "title": "Old", "url": "https://github.com/orgs/an-org/projects/2", "closed": true } ] } } } });
    }
    if q.contains("projectV2(number") {
        if vars["n"] != 5 {
            return json!({ "data": { "organization": { "projectV2": null } },
                "errors": [ { "type": "NOT_FOUND", "message": "Could not resolve to a ProjectV2 with the number 6." } ] });
        }
        let all = s["items"].as_array().cloned().unwrap_or_default();
        // Two pages: the first two items, then the rest.
        let second = vars["after"] == "c2";
        let (page, next) = if second {
            (all[2.min(all.len())..].to_vec(), false)
        } else {
            (all[..2.min(all.len())].to_vec(), all.len() > 2)
        };
        let mut proj = json!({ "id": "PVT_5", "title": "Roadmap", "url": "https://github.com/orgs/an-org/projects/5",
            "fields": { "nodes": project_fields_json() } });
        if q.contains("items(") {
            proj["items"] = json!({ "pageInfo": { "hasNextPage": next, "endCursor": if next { "c2" } else { "" } }, "nodes": page });
        }
        return json!({ "data": { "organization": { "projectV2": proj } } });
    }
    if q.contains("node(id") {
        let item = s["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == vars["id"])
            .cloned();
        return json!({ "data": { "node": item } });
    }
    if q.contains("user(login") {
        return json!({ "data": { "user": { "id": format!("U_{}", vars["l"].as_str().unwrap_or("")) } } });
    }
    let fields = project_fields_json();
    let field = |id: &Value| {
        fields
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == *id)
            .cloned()
    };
    let item_mut = |s: &mut Value, id: &Value| -> Option<usize> {
        s["items"]
            .as_array()
            .unwrap()
            .iter()
            .position(|i| i["id"] == *id)
    };
    if q.contains("updateProjectV2ItemFieldValue") {
        let f = field(&vars["f"]).unwrap();
        let name = f["name"].as_str().unwrap().to_string();
        let v = &vars["v"];
        let node = if let Some(it) = v["iterationId"].as_str() {
            let i = f["configuration"]["iterations"]
                .as_array()
                .unwrap()
                .iter()
                .chain(
                    f["configuration"]["completedIterations"]
                        .as_array()
                        .unwrap(),
                )
                .find(|x| x["id"] == it)
                .unwrap()
                .clone();
            json!({ "__typename": "ProjectV2ItemFieldIterationValue", "title": i["title"], "iterationId": it,
                    "startDate": i["startDate"], "duration": i["duration"], "field": { "name": name } })
        } else if let Some(o) = v["singleSelectOptionId"].as_str() {
            let opt = f["options"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == o)
                .unwrap();
            select(&name, opt["name"].as_str().unwrap(), o)
        } else if let Some(d) = v["date"].as_str() {
            date_v(&name, d)
        } else if let Some(n) = v["number"].as_f64() {
            number_v(&name, n)
        } else {
            text_v(&name, v["text"].as_str().unwrap_or(""))
        };
        let i = item_mut(&mut s, &vars["i"]).unwrap();
        let nodes = s["items"][i]["fieldValues"]["nodes"]
            .as_array_mut()
            .unwrap();
        nodes.retain(|n| n["field"]["name"] != name.as_str());
        nodes.push(node);
        return json!({ "data": { "updateProjectV2ItemFieldValue": { "projectV2Item": { "id": vars["i"] } } } });
    }
    if q.contains("clearProjectV2ItemFieldValue") {
        let f = field(&vars["f"]).unwrap();
        let i = item_mut(&mut s, &vars["i"]).unwrap();
        s["items"][i]["fieldValues"]["nodes"]
            .as_array_mut()
            .unwrap()
            .retain(|n| n["field"]["name"] != f["name"]);
        return json!({ "data": { "clearProjectV2ItemFieldValue": { "projectV2Item": { "id": vars["i"] } } } });
    }
    if q.contains("updateProjectV2DraftIssue") {
        let i = s["items"]
            .as_array()
            .unwrap()
            .iter()
            .position(|it| it["content"]["id"] == vars["d"])
            .unwrap();
        if let Some(t) = vars["t"].as_str() {
            s["items"][i]["content"]["title"] = json!(t);
        }
        if let Some(a) = vars["a"].as_array() {
            let nodes: Vec<Value> = a
                .iter()
                .map(|u| json!({ "login": u.as_str().unwrap().trim_start_matches("U_") }))
                .collect();
            s["items"][i]["content"]["assignees"] = json!({ "nodes": nodes });
        }
        return json!({ "data": { "updateProjectV2DraftIssue": { "draftIssue": { "id": vars["d"] } } } });
    }
    if q.contains("addProjectV2DraftIssue") {
        let n = s["items"].as_array().unwrap().len() + 1;
        let id = format!("PVTI_{n}");
        s["items"].as_array_mut().unwrap().push(json!({
            "id": id, "type": "DRAFT_ISSUE", "isArchived": false, "updatedAt": "2026-12-18T09:00:00Z",
            "fieldValues": { "nodes": [] },
            "content": { "__typename": "DraftIssue", "id": format!("DI_{n}"), "title": vars["t"], "assignees": { "nodes": [] } } }));
        return json!({ "data": { "addProjectV2DraftIssue": { "projectItem": { "id": id } } } });
    }
    if q.contains("addProjectV2ItemById") {
        let content = vars["c"].as_str().unwrap();
        let issue = s["issues"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, i)| i["node_id"] == content)
            .map(|(k, i)| (k.clone(), i.clone()))
            .unwrap();
        let (repo, _) = issue.0.split_once('#').unwrap();
        let id = format!("PVTI_{}", issue.1["number"]);
        s["items"].as_array_mut().unwrap().push(json!({
            "id": id, "type": "ISSUE", "isArchived": false, "updatedAt": "2026-12-18T09:00:00Z",
            "fieldValues": { "nodes": [] },
            "content": { "__typename": "Issue", "id": content, "number": issue.1["number"], "title": issue.1["title"],
                         "url": issue.1["html_url"], "state": "OPEN", "repository": { "nameWithOwner": repo },
                         "assignees": { "nodes": issue.1["assignees"] }, "labels": { "nodes": [] } } }));
        return json!({ "data": { "addProjectV2ItemById": { "item": { "id": id } } } });
    }
    json!({ "errors": [ { "message": format!("the fake has no answer to {q}") } ] })
}

fn rest(
    st: &Arc<Mutex<Value>>,
    base: &str,
    method: &str,
    path: &str,
    etag: Option<String>,
    body: &Value,
) -> (u16, Option<String>, String) {
    let mut s = st.lock();
    let tag = s["etag"].as_str().unwrap_or("").to_string();
    if method == "GET" && path == "/search/issues" {
        if etag.as_deref() == Some(tag.as_str()) {
            return (304, Some(tag), String::new());
        }
        let items: Vec<Value> = s["issues"].as_object().unwrap().values().cloned().collect();
        return (
            200,
            Some(tag),
            json!({ "total_count": items.len(), "items": items }).to_string(),
        );
    }
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.len() == 4 && parts[0] == "repos" && parts[3] == "issues" && method == "POST" {
        let repo = format!("{}/{}", parts[1], parts[2]);
        let n = 90 + s["issues"].as_object().unwrap().len() as u64;
        let mut i = issue_json(base, &repo, n, body["title"].as_str().unwrap_or(""), false);
        i["assignees"] = json!(
            body["assignees"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| json!({ "login": l }))
                .collect::<Vec<_>>()
        );
        s["issues"][format!("{repo}#{n}")] = i.clone();
        return (201, None, i.to_string());
    }
    if parts.len() == 5 && parts[0] == "repos" && parts[3] == "issues" {
        let key = format!("{}/{}#{}", parts[1], parts[2], parts[4]);
        if s["issues"].get(&key).is_none() {
            return (404, None, json!({ "message": "Not Found" }).to_string());
        }
        if method == "PATCH" {
            let i = &mut s["issues"][&key];
            if let Some(a) = body["assignees"].as_array() {
                i["assignees"] = json!(a.iter().map(|l| json!({ "login": l })).collect::<Vec<_>>());
            }
            if let Some(t) = body["state"].as_str() {
                i["state"] = json!(t);
            }
            if let Some(t) = body["title"].as_str() {
                i["title"] = json!(t);
            }
            s["etag"] = json!("\"e2\"");
        }
        return (200, None, s["issues"][&key].to_string());
    }
    (404, None, json!({ "message": "Not Found" }).to_string())
}

const PROJECT: &str = r#"
[plugins.github]
enabled = true
# Our roadmap.
[[plugins.github.projects]]
owner = "an-org"
number = 5
start = "Start"
due = "Due"
iteration = "Sprint"
priority = { field = "Priority", P0 = "highest", P1 = "high", P2 = "medium" }
estimate = { field = "Hours" }

[[plugins.github.searches]]
name = "Docs"
query = "is:open repo:an-org/docs"

[people."Ann Lee"]
github = "ann-gh"
"#;

fn vault(config: &str) -> (tempfile::TempDir, tempfile::TempDir, Arc<Vault>) {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join(".ox")).unwrap();
    std::fs::write(d.path().join(".ox/config.toml"), config).unwrap();
    std::fs::write(d.path().join("Plan.md"), "---\ngh_ticket: an-org/app#12\n---\n# Plan\n\n- [ ] Ask about it [gh_ticket:: https://github.com/an-org/app/issues/12]\n").unwrap();
    let v = Vault::open(d.path()).unwrap();
    // This device's settings in a folder of the test's own.
    let dev = tempfile::tempdir().unwrap();
    v.set_computer_dir(Some(dev.path().join("ox")));
    v.reload_config();
    (d, dev, v)
}

fn connect(v: &Vault, f: &Fake) {
    dispatch(
        v,
        "config.set",
        json!({ "values": { "plugins.github.api": f.base, "plugins.github.token": "secret" } }),
    )
    .unwrap();
}

fn tasks_of(v: &Vault, source: &str) -> Arc<SourceTasks> {
    v.index().sources.get(source).cloned().expect("pulled")
}

fn task<'a>(t: &'a SourceTasks, id: &str) -> &'a ExternalTask {
    t.tasks.iter().find(|e| e.id == id).expect(id)
}

#[test]
fn a_project_is_read_through_its_mapping() {
    let f = fake();
    let (d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    let st = dispatch(&v, "github.sync", json!({ "force": true })).unwrap();
    assert_eq!(st["error"], Value::Null, "{st}");
    let t = tasks_of(&v, "github:an-org/5");
    assert_eq!(t.title, "Roadmap");
    assert_eq!(t.statuses, ["Todo", "In Progress", "Done"]);
    assert_eq!(
        t.iterations
            .iter()
            .map(|i| i.title.as_str())
            .collect::<Vec<_>>(),
        ["Sprint 2", "Sprint 3"]
    );
    // Both pages; not the archived item.
    assert_eq!(t.tasks.len(), 3);
    let a = task(&t, "PVTI_1");
    assert_eq!(a.task.description, "Fix the login");
    assert_eq!(a.status_type, StatusType::InProgress);
    assert_eq!(a.status_name, "In Progress");
    assert_eq!(a.task.status, '/');
    assert_eq!(a.task.priority, Priority::High);
    assert_eq!(a.task.estimate.as_deref(), Some("4h"));
    assert_eq!(a.task.start.unwrap().to_string(), "2026-12-14");
    assert_eq!(a.task.due.unwrap().to_string(), "2026-12-18");
    assert_eq!(a.task.assignees, ["ann-gh"]);
    assert_eq!(a.task.tags, ["bug"]);
    assert_eq!(a.reference.as_deref(), Some("an-org/app#12"));
    assert_eq!(a.iteration.as_ref().unwrap().end.to_string(), "2026-12-27");
    // GitHub's own fields (Title) are not other fields; Area is.
    assert_eq!(
        a.task
            .fields
            .iter()
            .map(|x| (x.key.as_str(), x.value.as_str()))
            .collect::<Vec<_>>(),
        [("Area", "auth")]
    );
    let draft = task(&t, "PVTI_2");
    assert_eq!(
        (draft.status_type, draft.reference.as_deref()),
        (StatusType::Todo, None)
    );
    // No status: a merged pull request is done.
    assert_eq!(task(&t, "PVTI_3").status_type, StatusType::Done);
    // The search: open issues, a pull request marked as one.
    let s = tasks_of(&v, "github:search/Docs");
    assert_eq!(s.tasks.len(), 2);
    let pr = task(&s, "an-org/docs#8");
    assert_eq!(pr.task.fields[0].value, "pull request");
    assert_eq!(
        pr.url.as_deref(),
        Some("https://github.com/an-org/docs/issues/8")
    );

    // Queries see them only when they ask; assignees resolve through the roster.
    let q = |text: &str| {
        let r = dispatch(&v, "tasks.query", json!({ "query": text })).unwrap();
        assert_eq!(r["errors"], json!([]), "{text}");
        r["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["tasks"].as_array().unwrap().clone())
            .map(|t| t["description"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    // Other fields stay in the text (the UI shows them as chips).
    let own = q("not done");
    assert_eq!(own.len(), 1);
    assert!(own[0].starts_with("Ask about it [gh_ticket::"), "{own:?}");
    let mine = q("source is github:an-org/5\nassignee is Ann Lee");
    assert_eq!(mine, ["Fix the login"]);
    assert_eq!(q("source includes github\nhas estimate").len(), 1);

    // The cache: the next start reads it without GitHub.
    assert!(d.path().join(".ox/github/an-org-5.json").exists());
    assert!(d.path().join(".ox/github/search-Docs.json").exists());
    let again = Vault::open(d.path()).unwrap();
    assert_eq!(tasks_of(&again, "github:an-org/5").tasks.len(), 3);
    assert_eq!(tasks_of(&again, "github:search/Docs").tasks.len(), 2);

    // Switched off, its tasks leave.
    dispatch(
        &v,
        "config.set",
        json!({ "values": { "plugins.github.enabled": false } }),
    )
    .unwrap();
    assert!(v.index().sources.is_empty());
}

#[test]
fn searches_are_asked_for_again_only_when_they_change() {
    let f = fake();
    let (_d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    crate::github::pull(&v, true).unwrap();
    crate::github::pull(&v, true).unwrap();
    let searches: Vec<Value> = f
        .calls()
        .into_iter()
        .filter(|c| c["path"] == "/search/issues")
        .collect();
    assert_eq!(searches.len(), 2);
    assert_eq!(searches[0]["etag"], Value::Null);
    assert_eq!(searches[1]["etag"], "\"e1\"");
    assert!(
        searches[0]["target"]
            .as_str()
            .unwrap()
            .contains("q=is%3Aopen+repo%3Aan-org%2Fdocs")
    );
    assert_eq!(tasks_of(&v, "github:search/Docs").tasks.len(), 2);
    // Not within a minute, unless asked.
    let n = f.calls().len();
    crate::github::pull(&v, false).unwrap();
    assert_eq!(f.calls().len(), n);
}

#[test]
fn edits_wait_and_are_pushed_after_a_check() {
    let f = fake();
    let (d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    crate::github::pull(&v, true).unwrap();
    let edit = |id: &str, fields: Value| {
        dispatch(
            &v,
            "tasks.set_fields",
            json!({ "source": "github:an-org/5", "id": id, "fields": fields }),
        )
    };
    // Done, a new due date, an estimate and a priority: at once in the index, sent later.
    let r = edit(
        "PVTI_1",
        json!({ "status": "x", "due": "2026-12-19", "estimate": "1d", "priority": "highest" }),
    )
    .unwrap();
    assert_eq!(r["pending"], 4);
    assert_eq!(r["undo"]["status"], "/");
    let a = task(&tasks_of(&v, "github:an-org/5"), "PVTI_1").clone();
    assert_eq!(
        (a.status_type, a.status_name.as_str()),
        (StatusType::Done, "Done")
    );
    assert!(f.writes().is_empty());
    assert!(d.path().join(".ox/github/pending.json").exists());
    // A field the mapping leaves out cannot change.
    let e = edit("PVTI_1", json!({ "scheduled": "2026-12-20" })).unwrap_err();
    assert!(
        e.message.contains("scheduled cannot be changed"),
        "{}",
        e.message
    );
    assert_eq!(
        task(&tasks_of(&v, "github:an-org/5"), "PVTI_1")
            .task
            .scheduled,
        None
    );
    // Moved by name, between two statuses of a type (a board's columns); not to one it lacks.
    let r = edit("PVTI_2", json!({ "status_name": "In Progress" })).unwrap();
    assert_eq!(r["undo"], json!({ "status_name": "Todo" }));
    let d2 = task(&tasks_of(&v, "github:an-org/5"), "PVTI_2").clone();
    assert_eq!(
        (d2.status_type, d2.task.status),
        (StatusType::InProgress, '/')
    );
    assert!(edit("PVTI_2", json!({ "status_name": "Shipped" })).is_err());
    edit("PVTI_2", json!({ "status_name": "Todo" })).unwrap();
    // Another iteration, by its title.
    let r = edit("PVTI_2", json!({ "iteration": "Sprint 2" })).unwrap();
    assert_eq!(r["undo"], json!({ "iteration": null }));
    assert!(edit("PVTI_2", json!({ "iteration": "Sprint 9" })).is_err());
    // Taken back before it was pushed: nothing to push for it.
    edit("PVTI_1", json!({ "priority": "high" })).unwrap();

    let st = crate::github::push(&v).unwrap();
    assert_eq!(st["pending"], json!([]), "{st}");
    // Status, due date, estimate, and the draft's iteration.
    assert_eq!(f.writes().len(), 4);
    let values = f.item("PVTI_1")["fieldValues"]["nodes"].clone();
    let of = |name: &str| {
        values
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["field"]["name"] == name)
            .cloned()
            .unwrap()
    };
    assert_eq!(of("Status")["name"], "Done");
    assert_eq!(of("Due")["date"], "2026-12-19");
    assert_eq!(of("Hours")["number"], 8.0);
    assert_eq!(of("Priority")["name"], "P1");

    // A draft's title and assignees, its own way: a roster name becomes a login.
    edit(
        "PVTI_2",
        json!({ "description": "Write the whole plan", "assignees": ["[[Ann Lee]]"] }),
    )
    .unwrap();
    crate::github::push(&v).unwrap();
    let draft = f.item("PVTI_2");
    assert_eq!(draft["content"]["title"], "Write the whole plan");
    let sprint = draft["fieldValues"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["field"]["name"] == "Sprint")
        .cloned()
        .unwrap();
    assert_eq!(sprint["iterationId"], "it2");
    assert_eq!(draft["content"]["assignees"]["nodes"][0]["login"], "ann-gh");
}

#[test]
fn a_change_on_github_meanwhile_is_a_conflict() {
    let f = fake();
    let (_d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    crate::github::pull(&v, true).unwrap();
    dispatch(
        &v,
        "tasks.set_date",
        json!({ "source": "github:an-org/5", "id": "PVTI_1", "field": "due", "date": "2026-12-21" }),
    )
    .unwrap();
    // Someone moves it on GitHub first.
    f.set_field("PVTI_1", date_v("Due", "2026-12-24"));
    let st = crate::github::push(&v).unwrap();
    assert_eq!(st["pending"], json!([]));
    let c = &st["conflicts"][0];
    assert_eq!(
        (
            c["field"].as_str(),
            c["theirs"].as_str(),
            c["mine"].as_str()
        ),
        (Some("due"), Some("2026-12-24"), Some("2026-12-21"))
    );
    assert!(f.writes().is_empty());
    // GitHub's stays, in the index too.
    assert_eq!(
        task(&tasks_of(&v, "github:an-org/5"), "PVTI_1")
            .task
            .due
            .unwrap()
            .to_string(),
        "2026-12-24"
    );
    // "Push mine".
    let st = dispatch(&v, "github.push_mine", json!({ "id": c["id"] })).unwrap();
    assert_eq!(st["conflicts"], json!([]));
    assert_eq!(st["pending"], json!([]));
    let due = f.item("PVTI_1")["fieldValues"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["field"]["name"] == "Due")
        .cloned()
        .unwrap();
    assert_eq!(due["date"], "2026-12-21");
}

#[test]
fn issue_searches_take_assignees_and_closing() {
    let f = fake();
    let (_d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    crate::github::pull(&v, true).unwrap();
    let edit = |id: &str, fields: Value| {
        dispatch(
            &v,
            "tasks.set_fields",
            json!({ "source": "github:search/Docs", "id": id, "fields": fields }),
        )
    };
    edit(
        "an-org/docs#7",
        json!({ "assignees": ["Ann Lee", "bob-gh"] }),
    )
    .unwrap();
    dispatch(
        &v,
        "tasks.toggle",
        json!({ "source": "github:search/Docs", "id": "an-org/docs#7" }),
    )
    .unwrap();
    // Read-only here, and a pull request is not closed from Ox.
    assert!(edit("an-org/docs#7", json!({ "due": "2026-12-30" })).is_err());
    let e = edit("an-org/docs#8", json!({ "status": "x" })).unwrap_err();
    assert!(e.message.contains("pull request"), "{}", e.message);
    assert_eq!(
        task(&tasks_of(&v, "github:search/Docs"), "an-org/docs#8").status_type,
        StatusType::Todo
    );

    crate::github::push(&v).unwrap();
    let w = f.writes();
    assert_eq!(w.len(), 2);
    assert_eq!(w[0]["path"], "/repos/an-org/docs/issues/7");
    assert_eq!(w[0]["body"], json!({ "assignees": ["ann-gh", "bob-gh"] }));
    assert_eq!(w[1]["body"], json!({ "state": "closed" }));
}

#[test]
fn offline_edits_wait_and_a_bad_token_says_so() {
    let f = fake();
    let (_d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    crate::github::pull(&v, true).unwrap();
    dispatch(
        &v,
        "tasks.set_fields",
        json!({ "source": "github:an-org/5", "id": "PVTI_2", "fields": { "status": "/" } }),
    )
    .unwrap();
    // GitHub out of reach: a port nothing listens on.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = closed.local_addr().unwrap();
    drop(closed);
    dispatch(
        &v,
        "config.set",
        json!({ "values": { "plugins.github.api": format!("http://{addr}") } }),
    )
    .unwrap();
    let e = crate::github::push(&v).unwrap_err();
    assert_eq!(e.kind, "offline");
    let st = crate::github::status(&v);
    assert_eq!(st["offline"], true);
    assert_eq!(st["pending"].as_array().unwrap().len(), 1);
    // The index keeps the edit.
    assert_eq!(
        task(&tasks_of(&v, "github:an-org/5"), "PVTI_2").status_type,
        StatusType::InProgress
    );
    // Back, with the wrong token.
    dispatch(
        &v,
        "config.set",
        json!({ "values": { "plugins.github.api": f.base, "plugins.github.token": "wrong" } }),
    )
    .unwrap();
    let e = crate::github::pull(&v, true).unwrap_err();
    assert_eq!(e.kind, "token");
    assert!(e.message.contains("project scope"), "{}", e.message);
    // With the right one, the queue goes.
    dispatch(
        &v,
        "config.set",
        json!({ "values": { "plugins.github.token": "secret" } }),
    )
    .unwrap();
    let st = dispatch(&v, "github.sync", json!({ "force": true })).unwrap();
    assert_eq!(st["pending"], json!([]));
    assert_eq!(st["offline"], false);
    assert_eq!(
        task(&tasks_of(&v, "github:an-org/5"), "PVTI_2").status_name,
        "In Progress"
    );
}

#[test]
fn the_token_and_the_address_are_this_devices_own() {
    let f = fake();
    let (d, dev, v) = vault(PROJECT);
    connect(&v, &f);
    let shared = std::fs::read_to_string(d.path().join(".ox/config.toml")).unwrap();
    assert!(!shared.contains("secret") && !shared.contains(&f.base));
    let own =
        std::fs::read_to_string(crate::config::computer_file(&dev.path().join("ox"))).unwrap();
    assert!(own.contains("secret") && own.contains(&f.base));
    // A synced vault that names a server: ignored.
    std::fs::write(
        d.path().join(".ox/config.toml"),
        format!("{PROJECT}\n").replace(
            "enabled = true",
            "enabled = true\napi = \"http://elsewhere.invalid\"\ntoken = \"theirs\"",
        ),
    )
    .unwrap();
    v.reload_config();
    let s = settings(&v);
    assert_eq!((s.api(), s.token.as_str()), (f.base.clone(), "secret"));
}

#[test]
fn adding_a_project_and_new_items() {
    let f = fake();
    let (d, _dev, v) = vault("[plugins.github]\nenabled = true\n# Kept.\n");
    connect(&v, &f);
    let list = dispatch(&v, "github.projects", json!({ "owner": "an-org" })).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    let fields = dispatch(
        &v,
        "github.fields",
        json!({ "owner": "an-org", "number": 5 }),
    )
    .unwrap();
    let proposed: ProjectConfig = serde_json::from_value(fields["proposed"].clone()).unwrap();
    assert_eq!(
        (
            proposed.start.as_str(),
            proposed.due.as_str(),
            proposed.iteration.as_str()
        ),
        ("Start", "Due", "Sprint")
    );
    assert_eq!(proposed.done, ["Done"]);
    assert_eq!(proposed.in_progress, ["In Progress"]);
    assert_eq!(proposed.priority.as_ref().unwrap().values["P0"], "highest");
    assert_eq!(proposed.estimate.as_ref().unwrap().field, "Hours");
    assert!(
        dispatch(
            &v,
            "github.fields",
            json!({ "owner": "an-org", "number": 6 })
        )
        .is_err()
    );
    let mut p = proposed.clone();
    p.repository = "an-org/app".into();
    dispatch(
        &v,
        "github.set_project",
        json!({ "owner": "an-org", "number": 5, "project": p }),
    )
    .unwrap();
    let text = std::fs::read_to_string(d.path().join(".ox/config.toml")).unwrap();
    assert!(
        text.contains("# Kept.") && text.contains("[[plugins.github.projects]]"),
        "{text}"
    );
    assert_eq!(settings(&v).projects, [p.clone()]);
    crate::github::pull(&v, true).unwrap();

    // A draft, with its fields.
    let r = dispatch(
        &v,
        "github.new_item",
        json!({ "source": "github:an-org/5", "title": "Plan the launch", "repository": "",
                "fields": { "due": "2026-12-30", "priority": "high", "estimate": "2h", "scheduled": "2026-12-29" } }),
    )
    .unwrap();
    // The project's repository is used unless another is named; "" means none given.
    assert_eq!(r["reference"], "an-org/app#92");
    assert_eq!(r["skipped"], json!(["scheduled"]));
    let item = task(&tasks_of(&v, "github:an-org/5"), r["id"].as_str().unwrap()).clone();
    assert_eq!(item.task.description, "Plan the launch");
    assert_eq!(item.task.due.unwrap().to_string(), "2026-12-30");
    assert_eq!(item.task.priority, Priority::High);
    assert_eq!(item.task.estimate.as_deref(), Some("2h"));
    // github:new-item asks for a draft, whatever the project's repository.
    let before = f.writes().len();
    let asked = dispatch(
        &v,
        "github.new_item",
        json!({ "source": "github:an-org/5", "title": "Another draft", "draft": true }),
    )
    .unwrap();
    assert_eq!(asked["reference"], Value::Null);
    assert_eq!(
        f.item(asked["id"].as_str().unwrap())["content"]["__typename"],
        "DraftIssue"
    );
    assert!(
        f.writes()[before..].iter().all(|c| c["path"] == "/graphql"),
        "no issue made"
    );
    // Without a repository: a draft.
    p.repository.clear();
    dispatch(
        &v,
        "github.set_project",
        json!({ "owner": "an-org", "number": 5, "project": p }),
    )
    .unwrap();
    let r = dispatch(&v, "github.new_item", json!({ "source": "github:an-org/5", "title": "A draft", "fields": { "assignees": ["Bo"] } })).unwrap();
    assert_eq!(r["reference"], Value::Null);
    let draft = f.item(r["id"].as_str().unwrap());
    assert_eq!(draft["content"]["__typename"], "DraftIssue");
    assert_eq!(draft["content"]["assignees"]["nodes"][0]["login"], "Bo");

    // From a task line: its text without fields, and its fields.
    let r = dispatch(
        &v,
        "github.new_item",
        json!({ "source": "github:an-org/5", "line": "- [ ] Ship the docs [assignee:: [[Ann Lee]]] [estimate:: 3h] 🔼 📅 2026-12-31 [project:: web]" }),
    )
    .unwrap();
    let item = task(&tasks_of(&v, "github:an-org/5"), r["id"].as_str().unwrap()).clone();
    assert_eq!(item.task.description, "Ship the docs");
    assert_eq!(item.task.due.unwrap().to_string(), "2026-12-31");
    assert_eq!(item.task.estimate.as_deref(), Some("3h"));
    assert_eq!(item.task.priority, Priority::Medium);
    // A draft's assignee needs a GitHub login: the rest is set, and the notice says why not.
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("Ann Lee has no GitHub login"),
        "{r}"
    );
    assert!(
        dispatch(
            &v,
            "github.new_item",
            json!({ "source": "github:an-org/5", "line": "Not a task" })
        )
        .is_err()
    );

    // Taken out: its tasks and cache go.
    dispatch(
        &v,
        "github.set_project",
        json!({ "owner": "an-org", "number": 5, "remove": true }),
    )
    .unwrap();
    assert!(v.index().sources.is_empty());
    assert!(!d.path().join(".ox/github/an-org-5.json").exists());
    let text = std::fs::read_to_string(d.path().join(".ox/config.toml")).unwrap();
    assert!(!text.contains("projects"), "{text}");
}

#[test]
fn notes_are_tied_to_items_by_their_tickets() {
    let f = fake();
    let (_d, _dev, v) = vault(PROJECT);
    connect(&v, &f);
    crate::github::pull(&v, true).unwrap();
    for (t, key) in [
        ("an-org/app#12", Some("an-org/app#12")),
        (
            "https://github.com/An-Org/App/issues/12#issuecomment-1",
            Some("an-org/app#12"),
        ),
        (
            "https://github.com/an-org/app/pull/13",
            Some("an-org/app#13"),
        ),
        ("PVTI_2", Some("PVTI_2")),
        ("an-org#12", None),
        ("https://github.com/orgs/an-org/projects/5", None),
    ] {
        assert_eq!(ticket_key(t).as_deref(), key, "{t}");
    }
    let r = dispatch(&v, "github.item", json!({ "path": "Plan.md" })).unwrap();
    assert_eq!(r["item"]["id"], "PVTI_1");
    assert_eq!(r["source_title"], "Roadmap");
    let c = r["companions"].as_array().unwrap();
    assert_eq!(c.len(), 2);
    assert_eq!(c[1]["line"], 5);
    assert_eq!(
        dispatch(&v, "github.item", json!({ "ticket": "an-org/app#99" })).unwrap()["item"],
        Value::Null
    );
}

#[test]
fn the_settings_writer_touches_one_entry() {
    let text = "[plugins.github]\nenabled = true\n\n[[plugins.github.searches]]\nname = \"A\"\nquery = \"is:open\"\n# Mine.\nnote = \"kept\"\n";
    let s = SearchConfig {
        name: "A".into(),
        query: "is:closed".into(),
    };
    let out = writer::with_search(Some(text), "A", Some(&s)).unwrap();
    assert!(
        out.contains("query = \"is:closed\"") && out.contains("note = \"kept\""),
        "{out}"
    );
    let b = SearchConfig {
        name: "B".into(),
        query: "is:pr".into(),
    };
    let out = writer::with_search(Some(&out), "B", Some(&b)).unwrap();
    assert_eq!(out.matches("[[plugins.github.searches]]").count(), 2);
    let out = writer::with_search(Some(&out), "A", None).unwrap();
    assert!(!out.contains("is:closed") && out.contains("is:pr"));
    assert!(
        writer::with_search(
            Some(&out),
            "C",
            Some(&SearchConfig {
                name: "C/D".into(),
                query: "x".into()
            })
        )
        .is_err()
    );
    // Only what differs from the defaults is written.
    let p = ProjectConfig {
        owner: "o".into(),
        number: 3,
        due: "Due".into(),
        ..Default::default()
    };
    let out = writer::with_project(None, "o", 3, Some(&p)).unwrap();
    assert_eq!(
        out,
        "[[plugins.github.projects]]\nowner = \"o\"\nnumber = 3\ndue = \"Due\"\n"
    );
    let back: toml::Table = toml::from_str(&out).unwrap();
    let back: Settings =
        serde_json::from_value(serde_json::to_value(&back["plugins"]["github"]).unwrap()).unwrap();
    assert_eq!(back.projects, [p]);
}
