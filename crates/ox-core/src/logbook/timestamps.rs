//! Timestamp tokens for sealed entries (OX-164), asked of a logbook's authorities over HTTP.
//!
//! The queue of entries waiting for a token is not a file: it is every sealed entry without
//! one, in a logbook that names an authority (`[timestamps] authorities`). Sealing asks for the
//! entry's token at once; a commit in Ox's Git plugin, and `ox logbook timestamp`, ask for the
//! rest. Offline, an entry waits, and its record bar says "sealed, not yet timestamped". A
//! token is checked before it is kept, against the entry's bytes and, where the logbook keeps
//! its authority's certificate, its signature; and it is written once.

use super::Book;
use super::ops::book_at;
use crate::vault::{Error, Result, Vault};
use ox_logbook::hash::sha256;
use ox_logbook::record::{self, Parsed};
use ox_logbook::timestamps::{self, Scratch, Token};
use serde::Serialize;
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// A sealed entry's token, for its record bar.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Stamp {
    /// When the authority saw the entry: the token's time, RFC 3339 in UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// The authority's name in the token.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authority: Option<String>,
    /// Sealed, not yet timestamped: the token is asked for at the next connection.
    pub waiting: bool,
    /// Why asking for it just now failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// An entry given its token.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Stamped {
    pub id: String,
    /// The token's vault path.
    pub path: String,
    pub time: String,
}

/// What asking for tokens did: the entries stamped, those still waiting, and why the last
/// request failed.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Stamping {
    pub stamped: Vec<Stamped>,
    pub waiting: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Why an authority gave no token: it could not be reached (offline), or it answered with
/// something that is not one.
enum Failure {
    Unreachable(String),
    Refused(String),
}

/// A `TimeStampReq` posted to an authority: its answer's bytes.
fn post(url: &str, body: &[u8]) -> std::result::Result<Vec<u8>, Failure> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut resp = agent
        .post(url)
        .header("Content-Type", "application/timestamp-query")
        .header("Accept", "application/timestamp-reply")
        .send(body)
        .map_err(|e| Failure::Unreachable(format!("{url} cannot be reached: {e}")))?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(Failure::Refused(format!("{url} answered HTTP {status}")));
    }
    resp.body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_vec()
        .map_err(|e| Failure::Unreachable(format!("{url}: {e}")))
}

/// A token over `hash` from the first of `authorities` that gives one: checked against the
/// hash and the request's nonce, and against `certificates` (a PEM file) where the logbook
/// keeps any. Else whether every authority was unreachable, and the last failure.
fn ask(
    authorities: &[String],
    hash: &str,
    certificates: Option<&Path>,
) -> std::result::Result<(Vec<u8>, Token), (bool, String)> {
    let mut answered = false;
    let mut last = String::from("no timestamp authority");
    for url in authorities {
        let nonce = timestamps::nonce();
        let req = timestamps::request(hash, &nonce).map_err(|e| (false, e))?;
        let der = match post(url, &req) {
            Ok(d) => d,
            Err(Failure::Unreachable(e)) => {
                last = e;
                continue;
            }
            Err(Failure::Refused(e)) => {
                answered = true;
                last = e;
                continue;
            }
        };
        answered = true;
        let tok = match timestamps::check_answer(&der, hash, &nonce) {
            Ok(t) => t,
            Err(e) => {
                last = format!("{url}: {e}");
                continue;
            }
        };
        if let Some(ca) = certificates
            && timestamps::openssl_available()
        {
            let file = Scratch::new(&der, "tsr").map_err(|e| (false, e.to_string()))?;
            if let Err(e) = timestamps::verify_signature(file.path(), &tok, ca) {
                last = format!("{url}: {e}");
                continue;
            }
        }
        return Ok((der, tok));
    }
    Err((!answered, last))
}

/// The IDs with a token in a logbook's folder of tokens.
fn tokens_in(root: &Path, book: &Book) -> HashSet<String> {
    let dir = root.join(book.vault_path(ox_logbook::gate::TIMESTAMPS));
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".tsr").map(str::to_string)
        })
        .collect()
}

/// The CA certificates a logbook keeps for its tokens, in one PEM file (None: it keeps none).
fn certificates(root: &Path, book: &Book) -> Option<Scratch> {
    let dir = root.join(book.vault_path(ox_logbook::gate::TIMESTAMPS));
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".pem"))
        .map(|e| e.path())
        .collect();
    names.sort();
    let pem: String = names
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .collect();
    if !pem.contains("-----BEGIN CERTIFICATE-----") {
        return None;
    }
    Scratch::new(pem.as_bytes(), "pem").ok()
}

/// Keep a token, once: never over one already there.
fn write_token(root: &Path, book: &Book, id: &str, der: &[u8]) -> Result<String> {
    let path = book.vault_path(&timestamps::token_path(id));
    let dest = root.join(&path);
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)
        .map_err(|e| Error::Invalid(format!("{path}: {e}")))?;
    if let Err(e) = f.write_all(der).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(&dest);
        return Err(Error::Invalid(format!("{path}: {e}")));
    }
    Ok(path)
}

impl Vault {
    /// The sealed entries of a logbook waiting for a token, (ID, vault path), by path: none
    /// when it names no authority.
    pub fn logbook_waiting(&self, book: &Book) -> Result<Vec<(String, String)>> {
        if book.lb.config.timestamps.authorities.is_empty() {
            return Ok(Vec::new());
        }
        let have = tokens_in(self.root(), book);
        Ok(self
            .logbook_sealed(book)?
            .into_iter()
            .filter(|(id, _)| !have.contains(id))
            .collect())
    }

    /// Ask the authorities for the tokens of waiting entries: of `ids` only, or of every one;
    /// in the logbook holding the folder `at`, or in every logbook. Stops asking at the first
    /// sign of being offline.
    pub fn logbook_timestamp(&self, at: Option<&str>, ids: &[String]) -> Result<Stamping> {
        let books: Vec<Book> = match at {
            Some(_) => vec![book_at(&self.logbooks(), at)?],
            None => self.logbooks().to_vec(),
        };
        self.logbook_timestamp_in(books, ids)
    }

    /// [`Vault::logbook_timestamp`] in these logbooks.
    pub fn logbook_timestamp_in(&self, books: Vec<Book>, ids: &[String]) -> Result<Stamping> {
        let mut out = Stamping::default();
        let mut offline = false;
        for book in books {
            let waiting: Vec<(String, String)> = self
                .logbook_waiting(&book)?
                .into_iter()
                .filter(|(id, _)| ids.is_empty() || ids.contains(id))
                .collect();
            if waiting.is_empty() {
                continue;
            }
            let ca = certificates(self.root(), &book);
            for (id, path) in waiting {
                if offline {
                    out.waiting.push(id);
                    continue;
                }
                let Ok(bytes) = std::fs::read(self.root().join(&path)) else {
                    continue;
                };
                // The tables may lag the file: only an entry sealed on disk is stamped.
                let rel = book.rel(&path).unwrap_or(&path);
                match record::parse(rel, &String::from_utf8_lossy(&bytes)) {
                    Parsed::Record(r) if r.is_sealed() && r.id == id => {}
                    _ => continue,
                }
                let hash = sha256(&bytes);
                match ask(
                    &book.lb.config.timestamps.authorities,
                    &hash,
                    ca.as_ref().map(Scratch::path),
                ) {
                    Ok((der, tok)) => {
                        let path = write_token(self.root(), &book, &id, &der)?;
                        out.stamped.push(Stamped {
                            id,
                            path,
                            time: tok.time,
                        });
                    }
                    Err((unreachable, e)) => {
                        out.waiting.push(id);
                        out.error = Some(e);
                        offline |= unreachable;
                    }
                }
            }
        }
        Ok(out)
    }

    /// A sealed entry's token for its record bar: when it was stamped, or that it waits (None:
    /// not sealed, or no token is wanted).
    pub fn logbook_stamp(&self, book: &Book, id: &str) -> Option<Stamp> {
        let path = self
            .root()
            .join(book.vault_path(&timestamps::token_path(id)));
        match std::fs::read(path) {
            Ok(der) => {
                let tok = timestamps::read(&der).ok();
                Some(Stamp {
                    time: tok.as_ref().map(|t| t.time.clone()),
                    authority: tok.and_then(|t| t.authority),
                    waiting: false,
                    error: None,
                })
            }
            Err(_) if !book.lb.config.timestamps.authorities.is_empty() => Some(Stamp {
                time: None,
                authority: None,
                waiting: true,
                error: None,
            }),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
