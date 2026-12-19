//! Calls to GitHub: REST and GraphQL, with this device's token (the plugin's, else the `gh`
//! program's on a computer that has it).

use super::Settings;
use crate::vault::Vault;
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;

/// What went wrong with a call: `kind` is offline, token, scope, not_found, conflict or http.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Problem {
    pub kind: &'static str,
    pub message: String,
}

impl Problem {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Problem {
        Problem {
            kind,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

const SCOPES: &str = "A classic token (or the gh program's) needs the project scope, and repo \
                      to change issues (gh auth refresh -s project); a fine-grained token needs \
                      the organization's Projects permission, and cannot reach a user's own \
                      projects.";

/// A client for one pull or push.
pub struct Client {
    agent: ureq::Agent,
    api: String,
    token: String,
    /// Where the token came from: "settings" or "gh".
    pub token_from: &'static str,
}

/// The `gh` program's token for github.com, on a computer that has it signed in.
fn gh_token() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let out = std::process::Command::new("gh")
        .args(["auth", "token", "--hostname", "github.com"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let t = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !t.is_empty()).then_some(t)
}

impl Client {
    /// A client with this device's token. The `gh` program is asked only for github.com.
    pub fn new(v: &Vault, s: &Settings) -> Result<Client, Problem> {
        let api = s.api();
        let (token, from) = if !s.token.trim().is_empty() {
            (s.token.trim().to_string(), "settings")
        } else if api == super::DEFAULT_API {
            let cached = v.github.inner.lock().gh_token.clone();
            match cached.or_else(gh_token) {
                Some(t) => {
                    v.github.inner.lock().gh_token = Some(t.clone());
                    (t, "gh")
                }
                None => {
                    return Err(Problem::new(
                        "token",
                        "No GitHub token: set one in the GitHub plugin's options, or sign in \
                         with the gh program (gh auth login -s project).",
                    ));
                }
            }
        } else {
            return Err(Problem::new(
                "token",
                "No GitHub token for this server: set one in the GitHub plugin's options.",
            ));
        };
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();
        Ok(Client {
            agent,
            api,
            token,
            token_from: from,
        })
    }

    /// GraphQL's address: `https://api.github.com/graphql`, or GitHub Enterprise's
    /// `https://host/api/graphql` for `https://host/api/v3`.
    fn graphql_url(&self) -> String {
        match self.api.strip_suffix("/api/v3") {
            Some(host) => format!("{host}/api/graphql"),
            None => format!("{}/graphql", self.api),
        }
    }

    fn check(status: u16, text: &str) -> Result<(), Problem> {
        match status {
            200..=299 | 304 => Ok(()),
            401 => Err(Problem::new(
                "token",
                format!("GitHub refused the token (401). {SCOPES}"),
            )),
            403 if text.contains("rate limit") => Err(Problem::new(
                "http",
                "GitHub's rate limit is spent for now; Ox will try again later.",
            )),
            403 => Err(Problem::new(
                "scope",
                format!("GitHub refused this (403). {SCOPES}"),
            )),
            404 => Err(Problem::new("not_found", "GitHub has no such thing (404).")),
            _ => Err(Problem::new(
                "http",
                format!(
                    "GitHub answered {status}: {}",
                    serde_json::from_str::<Value>(text)
                        .ok()
                        .and_then(|v| v["message"].as_str().map(str::to_string))
                        .unwrap_or_else(|| text.chars().take(200).collect())
                ),
            )),
        }
    }

    fn offline(&self, e: ureq::Error) -> Problem {
        Problem::new(
            "offline",
            format!("GitHub could not be reached at {} ({e})", self.api),
        )
    }

    /// A REST call: the status, the ETag, and the JSON. `etag` asks conditionally: an answer of
    /// 304 (not modified) comes back as `(304, …, Null)`.
    pub fn rest(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        etag: Option<&str>,
    ) -> Result<(u16, Option<String>, Value), Problem> {
        let url = format!("{}{path}", self.api);
        let auth = format!("Bearer {}", self.token);
        let resp = match method {
            "GET" => {
                let mut r = self
                    .agent
                    .get(&url)
                    .header("Authorization", &auth)
                    .header("Accept", "application/vnd.github+json")
                    .header("X-GitHub-Api-Version", "2022-11-28")
                    .header("User-Agent", "Ox");
                if let Some(e) = etag {
                    r = r.header("If-None-Match", e);
                }
                r.call()
            }
            m => {
                let text = body.map(|b| b.to_string()).unwrap_or_else(|| "{}".into());
                let r = match m {
                    "POST" => self.agent.post(&url),
                    "PATCH" => self.agent.patch(&url),
                    "PUT" => self.agent.put(&url),
                    _ => return Err(Problem::new("http", format!("no method {m}"))),
                };
                r.header("Authorization", &auth)
                    .header("Accept", "application/vnd.github+json")
                    .header("X-GitHub-Api-Version", "2022-11-28")
                    .header("User-Agent", "Ox")
                    .header("Content-Type", "application/json")
                    .send(&text)
            }
        };
        let mut resp = resp.map_err(|e| self.offline(e))?;
        let status = resp.status().as_u16();
        let tag = resp
            .headers()
            .get("etag")
            .and_then(|h| h.to_str().ok())
            .map(str::to_string);
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        Self::check(status, &text)?;
        if status == 304 {
            return Ok((304, tag, Value::Null));
        }
        Ok((
            status,
            tag,
            serde_json::from_str(&text).unwrap_or(Value::Null),
        ))
    }

    /// A GraphQL query or mutation. Errors in the answer are problems: `not_found` when one
    /// says a thing could not be resolved.
    pub fn graphql(&self, query: &str, variables: Value) -> Result<Value, Problem> {
        let body = json!({ "query": query, "variables": variables }).to_string();
        let mut resp = self
            .agent
            .post(self.graphql_url())
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("User-Agent", "Ox")
            .header("Content-Type", "application/json")
            .send(&body)
            .map_err(|e| self.offline(e))?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        Self::check(status, &text)?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| Problem::new("http", format!("GitHub's answer did not read: {e}")))?;
        if let Some(errors) = v["errors"].as_array().filter(|e| !e.is_empty()) {
            let msg = errors
                .iter()
                .filter_map(|e| e["message"].as_str())
                .collect::<Vec<_>>()
                .join("; ");
            let kind = if errors.iter().any(|e| e["type"] == "NOT_FOUND") {
                "not_found"
            } else if errors
                .iter()
                .any(|e| e["type"] == "INSUFFICIENT_SCOPES" || e["type"] == "FORBIDDEN")
            {
                return Err(Problem::new("scope", format!("{msg}. {SCOPES}")));
            } else {
                "http"
            };
            return Err(Problem::new(kind, format!("GitHub: {msg}")));
        }
        Ok(v["data"].clone())
    }
}
