//! Comments on code (proposal 10, step 7). Code has no room for a footnote, so a thread on a
//! notebook's code cell is kept in the cell's metadata, where Jupyter leaves room for tools:
//!
//! ```json
//! "metadata": { "ox": { "comments": [ {
//!   "anchor": "df.dropna()",
//!   "comment": { "author": "Ana Nowak", "text": "Why drop the rows?", "time": "2026-12-07 09:12" },
//!   "id": "c3",
//!   "line": 2,
//!   "replies": [ { "author": "Chris Czarnecki", "text": "They have no date.", "time": "2026-12-07 10:01" } ]
//! } ] } }
//! ```
//!
//! - **`line`** is the line of the cell's code the thread is on (from 0), and `anchor` the words
//!   it is on, if any. When the code changes, a line diff moves `line` (`notebook::updated`).
//! - **Labels** share the note's numbering with its footnote comments, so `c3` names one
//!   thread in the note, wherever it is kept.
//! - **A paired note's code blocks** keep theirs in its outputs notebook (`_Note.ipynb`), in the
//!   cell each block matches, as their outputs are.
//!
//! The editor saves the note first, then asks for the edit (`comments.cell`), so the cell and
//! the line it names are the ones on disk.

use super::{Remark, Thread, clean_name, clean_text, utf16_at};
use crate::notebook::{CellKind, J, Notebook, key_of, kind_of, text_of};
use serde::{Deserialize, Serialize};

/// A thread on a code cell, as kept in its metadata.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CellThread {
    pub id: String,
    /// The line of the cell's code (from 0).
    pub line: usize,
    /// The words it is on; none for a comment on the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    pub comment: Remark,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Remark>,
}

/// What to do to a code cell's threads.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum CellOp {
    /// A new thread on a line of the cell's code, optionally on some words of it.
    Add {
        line: usize,
        #[serde(default)]
        anchor: Option<String>,
        text: String,
    },
    Reply {
        id: String,
        text: String,
    },
    /// New words for the comment (no `reply`) or the nth reply.
    Edit {
        id: String,
        #[serde(default)]
        reply: Option<usize>,
        text: String,
    },
    /// Take the thread away (Git keeps it).
    Resolve {
        id: String,
    },
}

fn raw(cell: &J) -> Option<&J> {
    cell.get("metadata")?.get("ox")?.get("comments")
}

/// A cell's threads, for showing them: those that can be read.
pub fn of_cell(cell: &J) -> Vec<CellThread> {
    raw(cell)
        .and_then(J::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(|t| serde_json::from_value(t.to_value()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// A cell's threads, for changing them: refused when any cannot be read (edited by hand, say),
/// so an edit never drops one.
fn read_cell(cell: &J) -> Result<Vec<CellThread>, String> {
    match raw(cell) {
        None => Ok(vec![]),
        Some(v) => serde_json::from_value(v.to_value()).map_err(|e| {
            format!(
                "The comments in this cell's metadata (metadata.ox.comments) cannot be read: {e}"
            )
        }),
    }
}

/// Keep `threads` in a cell's metadata (sorted keys, as Jupyter writes them), taking away
/// `comments`, and `ox` with it, when there are none left.
pub fn set_cell(cell: &mut J, threads: &[CellThread]) {
    let mut md = cell.get("metadata").cloned().unwrap_or(J::Obj(vec![]));
    let mut ox = md.get("ox").cloned().unwrap_or(J::Obj(vec![]));
    if threads.is_empty() {
        ox.remove("comments");
    } else {
        let v = serde_json::to_value(threads).expect("threads serialise");
        ox.set("comments", J::from_value(&v));
    }
    match &ox {
        J::Obj(m) if m.is_empty() => md.remove("ox"),
        _ => md.set("ox", ox),
    }
    cell.set("metadata", md);
}

/// The labels of every code cell's threads in a notebook.
pub fn ids(nb: &Notebook) -> Vec<String> {
    nb.cells().iter().flat_map(of_cell).map(|t| t.id).collect()
}

/// Each code cell's threads, by the cell's key (cells without any left out).
pub fn by_key(nb: &Notebook) -> Vec<(String, Vec<CellThread>)> {
    nb.cells()
        .iter()
        .enumerate()
        .filter(|(_, c)| kind_of(c) == CellKind::Code)
        .map(|(i, c)| (key_of(c, i), of_cell(c)))
        .filter(|(_, t)| !t.is_empty())
        .collect()
}

/// A remark's words as kept: trimmed lines, no blank ones (as in a footnote).
fn words(text: &str) -> String {
    clean_text(text).join("\n")
}

/// The next label: past those in the cells and those `reserved` (the note's footnotes).
fn next_id(nb: &Notebook, reserved: &[String]) -> String {
    let n = ids(nb)
        .iter()
        .chain(reserved)
        .filter(|id| id.starts_with('c'))
        .filter_map(|id| id[1..].parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("c{}", n + 1)
}

/// Make an edit to a notebook's code-cell threads. `key` names the cell a new thread goes on;
/// the other edits find the thread by its label. `reserved` are labels a new thread must not
/// take. Returns the thread's label.
pub fn edit(
    nb: &mut Notebook,
    key: Option<&str>,
    op: &CellOp,
    who: &str,
    now: &str,
    reserved: &[String],
) -> Result<String, String> {
    let need_who = || {
        if clean_name(who).is_empty() {
            Err("Ox does not know your name: set it in Git (git config user.name), or in the Git plugin's author settings".to_string())
        } else {
            Ok(())
        }
    };
    let remark = |text: &str| Remark {
        author: clean_name(who),
        time: now.to_string(),
        text: words(text),
    };
    if let CellOp::Add { line, anchor, text } = op {
        need_who()?;
        if text.trim().is_empty() {
            return Err("A comment needs some words".into());
        }
        let key = key.ok_or("Which cell? A new comment names its cell")?;
        let id = next_id(nb, reserved);
        let cell = nb
            .cell_mut(key)
            .ok_or_else(|| format!("No cell {key} in this notebook: save it first"))?;
        if kind_of(cell) != CellKind::Code {
            return Err("That cell is not code: comment on its text instead".into());
        }
        let lines = text_of(cell.get("source")).split('\n').count();
        let mut threads = read_cell(cell)?;
        threads.push(CellThread {
            id: id.clone(),
            line: (*line).min(lines.saturating_sub(1)),
            anchor: anchor
                .as_deref()
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_string),
            comment: remark(text),
            replies: vec![],
        });
        set_cell(cell, &threads);
        return Ok(id);
    }
    let id = match op {
        CellOp::Reply { id, .. } | CellOp::Edit { id, .. } | CellOp::Resolve { id } => id,
        CellOp::Add { .. } => unreachable!(),
    };
    let key = nb
        .cells()
        .iter()
        .enumerate()
        .find(|(_, c)| of_cell(c).iter().any(|t| &t.id == id))
        .map(|(i, c)| key_of(c, i))
        .ok_or_else(|| format!("No comment {id} in this note"))?;
    let cell = nb.cell_mut(&key).expect("the cell just found");
    let mut threads = read_cell(cell)?;
    let at = threads
        .iter()
        .position(|t| &t.id == id)
        .ok_or_else(|| format!("No comment {id} in this note"))?;
    match op {
        CellOp::Reply { text, .. } => {
            need_who()?;
            if text.trim().is_empty() {
                return Err("A reply needs some words".into());
            }
            threads[at].replies.push(remark(text));
        }
        CellOp::Edit { reply, text, .. } => {
            if text.trim().is_empty() {
                return Err("A remark needs some words: resolve the thread to take it away".into());
            }
            let t = &mut threads[at];
            let r = match reply {
                None => &mut t.comment,
                Some(n) => t
                    .replies
                    .get_mut(*n)
                    .ok_or_else(|| format!("{id} has no such reply"))?,
            };
            r.text = words(text);
        }
        CellOp::Resolve { .. } => {
            threads.remove(at);
        }
        CellOp::Add { .. } => unreachable!(),
    }
    set_cell(cell, &threads);
    Ok(id.clone())
}

/// Each thread moved to where its line went when a cell's code changed from `old` to `new`.
/// `map` is `notebook::line_map` of the two.
pub fn moved(threads: &mut [CellThread], map: &[usize], new_lines: usize) {
    for t in threads {
        let to = map.get(t.line).copied().unwrap_or(t.line);
        t.line = to.min(new_lines.saturating_sub(1));
    }
}

/// A code-cell thread as the note's other threads are listed: at line `first + 1 + line` of
/// `text` (the cell's code begins the line after its opening fence, `first`), on its anchor
/// when that is still on the line.
pub fn as_thread(text: &str, first: usize, code_lines: usize, key: &str, t: &CellThread) -> Thread {
    let line = first + 1 + t.line.min(code_lines.saturating_sub(1));
    let start: usize = text
        .split_inclusive('\n')
        .take(line)
        .map(str::len)
        .sum::<usize>()
        .min(text.len());
    let line_text = text[start..].split('\n').next().unwrap_or("");
    let at = t
        .anchor
        .as_deref()
        .and_then(|a| line_text.find(a.split('\n').next().unwrap_or(a)))
        .map(|i| start + i)
        .unwrap_or(start);
    Thread {
        id: t.id.clone(),
        anchor: t.anchor.clone(),
        kept: false,
        line: Some(line),
        at: Some(utf16_at(text, at)),
        def_line: line,
        comment: t.comment.clone(),
        replies: t.replies.clone(),
        cell: Some(key.to_string()),
    }
}

/// A notebook's code-cell threads, placed in its text view.
pub fn in_view(nb: &Notebook) -> Vec<Thread> {
    let view = nb.view();
    let mut out = vec![];
    for (sp, c) in view.cells.iter().zip(nb.cells()) {
        if sp.kind != CellKind::Code {
            continue;
        }
        let lines = text_of(c.get("source")).split('\n').count();
        let key = sp.key.clone().unwrap_or_default();
        for t in of_cell(c) {
            out.push(as_thread(&view.text, sp.start as usize, lines, &key, &t));
        }
    }
    out
}

/// A paired note's code-block threads, from its outputs notebook, placed in the note's text
/// `md` at the blocks they match.
pub fn in_paired(md: &str, sidecar: &Notebook, language: &str) -> Vec<Thread> {
    let mut out = vec![];
    for (b, cell) in Notebook::matched_code_cells(md, Some(sidecar), language) {
        let Some((i, c)) = cell else { continue };
        let key = key_of(c, i);
        let lines = b.source.split('\n').count();
        for t in of_cell(c) {
            out.push(as_thread(md, b.start as usize, lines, &key, &t));
        }
    }
    out
}

/// A note's threads in its order: the footnotes' and the code's, by where they are.
pub fn merged(mut footnotes: Vec<Thread>, code: Vec<Thread>) -> Vec<Thread> {
    if code.is_empty() {
        return footnotes;
    }
    footnotes.extend(code);
    footnotes.sort_by_key(|t| (t.line.is_none(), t.line.unwrap_or(usize::MAX), t.at));
    footnotes
}
