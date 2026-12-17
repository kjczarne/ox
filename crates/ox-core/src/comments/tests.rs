use super::*;
use serde_json::Value;

const CASES: &str = include_str!("../../testdata/comments/cases.json");

const ME: &str = "Chris Czarnecki";
const T1: &str = "2026-12-06 14:03";
const T2: &str = "2026-12-07 09:12";

fn add(kind: Kind, text: &str, quote: &str, words: &str) -> (String, String) {
    let (from, to) = find_quote(text, quote, 0).expect(quote);
    let e = edit(
        kind,
        text,
        &Op::Add {
            from,
            to,
            text: words.into(),
            defs_at: None,
        },
        ME,
        T1,
    )
    .unwrap();
    (apply(text, &e.changes), e.id)
}

fn run(kind: Kind, text: &str, op: Op, who: &str) -> String {
    let e = edit(kind, text, &op, who, T2).unwrap();
    apply(text, &e.changes)
}

fn resolve(kind: Kind, text: &str, id: &str) -> String {
    run(kind, text, Op::Resolve { id: id.into() }, "")
}

#[test]
fn the_golden_cases_read_as_the_editor_reads_them() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    for c in cases {
        let kind = if c["kind"] == "html" {
            Kind::Html
        } else {
            Kind::Markdown
        };
        let text = c["text"].as_str().unwrap();
        let got: Vec<Value> = threads(kind, text)
            .into_iter()
            .map(|t| {
                let mut v = serde_json::to_value(&t).unwrap();
                v.as_object_mut().unwrap().remove("at");
                v
            })
            .collect();
        assert_eq!(
            Value::Array(got),
            c["threads"],
            "{}",
            c["name"].as_str().unwrap()
        );
    }
}

#[test]
fn a_comment_highlights_its_text_and_resolving_takes_it_all_away() {
    let note = "# Results\n\nPeriods ranged from 1.0–5.7 d, with false-alarm probabilities below 0.005.[^1]\n\n[^1]: Ordinary.\n";
    let (one, id) = add(
        Kind::Markdown,
        note,
        "1.0–5.7 d",
        "The table says 5.4 d at most.",
    );
    assert_eq!(id, "c1");
    assert_eq!(
        one,
        "# Results\n\nPeriods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.[^1]\n\n[^1]: Ordinary.\n\n[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.\n"
    );
    // A reply goes under it, as a list item.
    let two = run(
        Kind::Markdown,
        &one,
        Op::Reply {
            id: "c1".into(),
            text: "Fixed in the table;\n5.7 is right.".into(),
        },
        "Ana Nowak",
    );
    assert!(two.ends_with("at most.\n    - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table;\n      5.7 is right.\n"), "{two}");
    let t = &threads(Kind::Markdown, &two)[0];
    assert_eq!(t.replies[0].text, "Fixed in the table;\n5.7 is right.");
    // A second comment joins the first at the end, with no blank line between.
    let (three, id) = add(Kind::Markdown, &two, "false-alarm", "Which test?");
    assert_eq!(id, "c2");
    assert!(
        three.ends_with(
            "5.7 is right.\n[^c2]: **Chris Czarnecki**, 2026-12-06 14:03: Which test?\n"
        ),
        "{three}"
    );
    // Resolving each, in either order, leaves the note as it was.
    assert_eq!(
        resolve(Kind::Markdown, &resolve(Kind::Markdown, &three, "c1"), "c2"),
        note
    );
    assert_eq!(
        resolve(Kind::Markdown, &resolve(Kind::Markdown, &three, "c2"), "c1"),
        note
    );
    // Ordinary footnotes are not comments.
    assert!(threads(Kind::Markdown, note).is_empty());
}

#[test]
fn editing_a_remark_changes_only_its_words() {
    let (one, _) = add(Kind::Markdown, "Some text.\n", "text", "First");
    let one = run(
        Kind::Markdown,
        &one,
        Op::Reply {
            id: "c1".into(),
            text: "A reply".into(),
        },
        "Ana Nowak",
    );
    let edited = run(
        Kind::Markdown,
        &one,
        Op::Edit {
            id: "c1".into(),
            reply: None,
            text: "First, put better\nover two lines".into(),
        },
        ME,
    );
    assert_eq!(
        edited,
        "Some ==text==[^c1].\n\n[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: First, put better\n    over two lines\n    - **Ana Nowak**, 2026-12-07 09:12: A reply\n"
    );
    let edited = run(
        Kind::Markdown,
        &edited,
        Op::Edit {
            id: "c1".into(),
            reply: Some(0),
            text: "Changed".into(),
        },
        ME,
    );
    assert!(
        edited.ends_with("over two lines\n    - **Ana Nowak**, 2026-12-07 09:12: Changed\n"),
        "{edited}"
    );
    assert!(
        edit(
            Kind::Markdown,
            &edited,
            &Op::Edit {
                id: "c1".into(),
                reply: Some(3),
                text: "x".into()
            },
            ME,
            T2
        )
        .is_err()
    );
    assert!(
        edit(
            Kind::Markdown,
            &edited,
            &Op::Edit {
                id: "c1".into(),
                reply: None,
                text: " ".into()
            },
            ME,
            T2
        )
        .is_err()
    );
}

#[test]
fn a_highlight_there_before_stays_when_resolved() {
    let note = "A ==kept== word and ==another one==.\n";
    // The text inside the marks, or the marks too: the reference goes inside.
    let (one, _) = add(Kind::Markdown, note, "kept", "On it");
    assert!(one.starts_with("A ==kept[^c1]== word"), "{one}");
    let t = &threads(Kind::Markdown, &one)[0];
    assert_eq!((t.anchor.as_deref(), t.kept), (Some("kept"), true));
    assert_eq!(resolve(Kind::Markdown, &one, "c1"), note);
    let (two, _) = add(Kind::Markdown, note, "==another one==", "On it");
    assert!(two.contains("==another one[^c1]==."), "{two}");
    assert_eq!(resolve(Kind::Markdown, &two, "c1"), note);
    // Part of a highlight: a reference alone, after the selection.
    let (three, _) = add(Kind::Markdown, note, "kept== word", "Across");
    assert!(three.starts_with("A ==kept== word[^c1] and"), "{three}");
    assert_eq!(threads(Kind::Markdown, &three)[0].anchor, None);
    assert_eq!(resolve(Kind::Markdown, &three, "c1"), note);
}

#[test]
fn a_reference_alone_at_the_cursor_or_after_several_lines() {
    let note = "line one\nline two\n";
    let e = edit(
        Kind::Markdown,
        note,
        &Op::Add {
            from: 4,
            to: 4,
            text: "here".into(),
            defs_at: None,
        },
        ME,
        T1,
    )
    .unwrap();
    let one = apply(note, &e.changes);
    assert!(one.starts_with("line[^c1] one\n"), "{one}");
    assert_eq!(resolve(Kind::Markdown, &one, "c1"), note);
    let (two, _) = add(Kind::Markdown, note, "one\nline", "two lines");
    assert!(two.starts_with("line one\nline[^c1] two\n"), "{two}");
    // White space at the ends of a selection is left out of the highlight.
    let (three, _) = add(Kind::Markdown, note, " one\n", "trimmed");
    assert!(three.starts_with("line ==one==[^c1]\n"), "{three}");
    assert_eq!(resolve(Kind::Markdown, &three, "c1"), note);
}

#[test]
fn line_endings_and_a_note_without_a_newline_at_the_end() {
    let crlf = "Para one.\r\nPara two.\r\n";
    let (one, _) = add(Kind::Markdown, crlf, "one", "x");
    assert_eq!(
        one,
        "Para ==one==[^c1].\r\nPara two.\r\n\r\n[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: x\r\n"
    );
    let one = run(
        Kind::Markdown,
        &one,
        Op::Reply {
            id: "c1".into(),
            text: "y\nz".into(),
        },
        "Ana",
    );
    assert!(
        one.ends_with(": x\r\n    - **Ana**, 2026-12-07 09:12: y\r\n      z\r\n"),
        "{one:?}"
    );
    assert_eq!(resolve(Kind::Markdown, &one, "c1"), crlf);
    // Without a newline at the end, resolving leaves one.
    let (two, _) = add(Kind::Markdown, "Text", "Text", "x");
    assert_eq!(
        two,
        "==Text==[^c1]\n\n[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: x\n"
    );
    assert_eq!(resolve(Kind::Markdown, &two, "c1"), "Text\n");
}

#[test]
fn in_a_notebooks_markdown_cell_the_comment_stays_in_the_cell() {
    // Two cells' text: the definition goes at the end of the first cell's last line.
    let doc = "A b.\nNext cell\n";
    let e = edit(
        Kind::Markdown,
        doc,
        &Op::Add {
            from: 2,
            to: 3,
            text: "y".into(),
            defs_at: Some(4),
        },
        ME,
        T1,
    )
    .unwrap();
    let one = apply(doc, &e.changes);
    assert_eq!(
        one,
        "A ==b==[^c1].\n\n[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: y\nNext cell\n"
    );
    // A second goes under the first.
    let at = one.find("\nNext").unwrap();
    let e = edit(
        Kind::Markdown,
        &one,
        &Op::Add {
            from: 0,
            to: 1,
            text: "z".into(),
            defs_at: Some(utf16_at(&one, at)),
        },
        ME,
        T1,
    )
    .unwrap();
    let two = apply(&one, &e.changes);
    assert_eq!(
        two,
        "==A==[^c2] ==b==[^c1].\n\n[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: y\n[^c2]: **Chris Czarnecki**, 2026-12-06 14:03: z\nNext cell\n"
    );
    assert_eq!(
        resolve(Kind::Markdown, &resolve(Kind::Markdown, &two, "c2"), "c1"),
        doc
    );
    assert_eq!(
        resolve(Kind::Markdown, &resolve(Kind::Markdown, &two, "c1"), "c2"),
        doc
    );
}

#[test]
fn comments_in_an_html_note() {
    let page = "<html><body>\n<p>Periods ranged from 1.0–5.7 d &amp; more.</p>\n</body></html>\n";
    let (one, _) = add(Kind::Html, page, "1.0–5.7 d", "Check <this> & that");
    assert_eq!(
        one,
        "<html><body>\n<p>Periods ranged from <mark>1.0–5.7 d</mark><a class=\"comment-ref\" href=\"#c1\" id=\"c1-ref\"><sup>c1</sup></a> &amp; more.</p>\n<section class=\"comments\">\n<div class=\"comment\" id=\"c1\">\n<p><strong>Chris Czarnecki</strong>, 2026-12-06 14:03: Check &lt;this&gt; &amp; that</p>\n</div>\n</section>\n</body></html>\n"
    );
    let t = &threads(Kind::Html, &one)[0];
    assert_eq!(
        (t.anchor.as_deref(), t.comment.text.as_str()),
        (Some("1.0–5.7 d"), "Check <this> & that")
    );
    let (two, id) = add(Kind::Html, &one, "more", "Second");
    assert_eq!(id, "c2");
    let two = run(
        Kind::Html,
        &two,
        Op::Reply {
            id: "c1".into(),
            text: "Done\nboth".into(),
        },
        "Ana",
    );
    let ts = threads(Kind::Html, &two);
    assert_eq!(ts.len(), 2);
    assert_eq!(ts[0].replies[0].text, "Done\nboth");
    assert!(two.contains("</p>\n<p class=\"reply\"><strong>Ana</strong>, 2026-12-07 09:12: Done<br>both</p>\n</div>\n<div class=\"comment\" id=\"c2\">"), "{two}");
    // Inside a tag: refused.
    let inside = page.find("body>").unwrap();
    let r = edit(
        Kind::Html,
        page,
        &Op::Add {
            from: inside,
            to: inside + 2,
            text: "x".into(),
            defs_at: None,
        },
        ME,
        T1,
    );
    assert!(r.is_err());
    assert_eq!(
        resolve(Kind::Html, &resolve(Kind::Html, &two, "c1"), "c2"),
        page
    );
    assert_eq!(
        resolve(Kind::Html, &resolve(Kind::Html, &two, "c2"), "c1"),
        page
    );
    // A page without a body: the section at the end.
    let (bare, _) = add(Kind::Html, "<p>Hi there</p>", "there", "x");
    assert!(bare.starts_with("<p>Hi <mark>there</mark><a ") && bare.ends_with("</p>\n<section class=\"comments\">\n<div class=\"comment\" id=\"c1\">\n<p><strong>Chris Czarnecki</strong>, 2026-12-06 14:03: x</p>\n</div>\n</section>\n"), "{bare}");
    assert_eq!(strip(Kind::Html, &two), page);
}

#[test]
fn exports_leave_comments_out() {
    let note = "# A\n\nOne ==kept== two three.[^1]\n\n[^1]: Ordinary.\n";
    let (x, _) = add(Kind::Markdown, note, "two", "a");
    let (x, _) = add(Kind::Markdown, &x, "kept", "b");
    let x = run(
        Kind::Markdown,
        &x,
        Op::Reply {
            id: "c1".into(),
            text: "r".into(),
        },
        "Ana",
    );
    let (x, _) = add(Kind::Markdown, &x, "three", "c");
    assert_eq!(threads(Kind::Markdown, &x).len(), 3);
    assert_eq!(strip(Kind::Markdown, &x), note);
    assert_eq!(strip(Kind::Markdown, note), note);
}

#[test]
fn what_cannot_be_commented() {
    let note = "---\ntitle: x\n---\nText here.\n\n```py\ncode()\n```\n";
    let q = |t: &str| find_quote(note, t, 0).unwrap();
    let op = |(from, to): (usize, usize), text: &str| Op::Add {
        from,
        to,
        text: text.into(),
        defs_at: None,
    };
    assert!(
        edit(Kind::Markdown, note, &op(q("title"), "x"), ME, T1)
            .unwrap_err()
            .contains("frontmatter or code")
    );
    assert!(
        edit(Kind::Markdown, note, &op(q("code"), "x"), ME, T1)
            .unwrap_err()
            .contains("frontmatter or code")
    );
    assert!(
        edit(Kind::Markdown, note, &op(q("Text"), " "), ME, T1).is_err(),
        "no words"
    );
    let code = "Run `make all` now.\n";
    let inside = find_quote(code, "make", 0).unwrap();
    assert!(
        edit(Kind::Markdown, code, &op(inside, "x"), ME, T1).is_err(),
        "in inline code"
    );
    let open = "Text.\n\n```sh\nnever closed\n";
    assert!(
        edit(Kind::Markdown, open, &op((0, 4), "x"), ME, T1)
            .unwrap_err()
            .contains("line 3 is never closed")
    );
    let whole = find_quote(code, "`make all`", 0).unwrap();
    assert!(
        edit(Kind::Markdown, code, &op(whole, "x"), ME, T1).is_ok(),
        "all of it"
    );
    assert!(
        edit(Kind::Markdown, note, &op(q("Text"), "x"), "  ", T1)
            .unwrap_err()
            .contains("git config user.name")
    );
    assert!(
        edit(
            Kind::Markdown,
            note,
            &Op::Reply {
                id: "c4".into(),
                text: "x".into()
            },
            ME,
            T1
        )
        .is_err()
    );
    assert!(
        edit(Kind::Markdown, note, &op((9999, 9999), "x"), ME, T1).is_err(),
        "past the end"
    );
    // A comment on a comment's definition is refused.
    let (one, _) = add(Kind::Markdown, "Text.\n", "Text", "words here");
    assert!(
        edit(
            Kind::Markdown,
            &one,
            &op(find_quote(&one, "words", 0).unwrap(), "x"),
            ME,
            T1
        )
        .is_err()
    );
    // Names cannot break the bold.
    let e = edit(
        Kind::Markdown,
        "Text.\n",
        &op((0, 4), "x"),
        "A **B**\nC",
        T1,
    )
    .unwrap();
    assert!(apply("Text.\n", &e.changes).contains("[^c1]: **A   B   C**, "));
}

#[test]
fn offsets_are_the_editors() {
    let t = "Zażółć 😀 gęślą jaźń";
    let (from, to) = find_quote(t, "gęślą", 0).unwrap();
    assert_eq!((from, to), (10, 15));
    assert_eq!(byte_at(t, from), Some(t.find("gęślą").unwrap()));
    assert_eq!(byte_at(t, 8), None, "inside the emoji");
    assert_eq!(byte_at(t, utf16_at(t, t.len())), Some(t.len()));
    let (one, _) = add(Kind::Markdown, t, "gęślą", "x");
    assert!(one.starts_with("Zażółć 😀 ==gęślą==[^c1] jaźń\n"));
    let th = &threads(Kind::Markdown, &one)[0];
    assert_eq!(th.at, Some(19));
    let ed = for_editor(
        t,
        &edit(
            Kind::Markdown,
            t,
            &Op::Add {
                from,
                to,
                text: "x".into(),
                defs_at: None,
            },
            ME,
            T1,
        )
        .unwrap()
        .changes,
    );
    assert_eq!((ed[0].from, ed[1].from), (10, 15));
}

#[test]
fn comments_in_the_vault() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("A.md"), "Alpha beta.\n").unwrap();
    std::fs::write(d.path().join("B.html"), "<p>Gamma</p>\n").unwrap();
    let v = Vault::open(d.path()).unwrap();
    let (from, to) = find_quote("Alpha beta.\n", "beta", 0).unwrap();
    let add = |from, to| Op::Add {
        from,
        to,
        text: "Older".into(),
        defs_at: None,
    };
    let (id, _) = edit_note(&v, "A.md", &add(from, to), "Ana").unwrap();
    assert_eq!(id, "c1");
    let (id, _) = edit_note(
        &v,
        "B.html",
        &Op::Add {
            from: 3,
            to: 8,
            text: "Newer".into(),
            defs_at: None,
        },
        "Ana",
    )
    .unwrap();
    assert_eq!(id, "c1");
    // A later remark makes A's thread the newest.
    let text = std::fs::read_to_string(d.path().join("A.md")).unwrap();
    let later = text.replace(&now(), "2999-01-01 00:00");
    std::fs::write(d.path().join("A.md"), &later).unwrap();
    v.rescan();
    let all = all(&v);
    assert_eq!(
        all.iter().map(|l| l.path.as_str()).collect::<Vec<_>>(),
        ["A.md", "B.html"]
    );
    assert_eq!(all[1].thread.comment.text, "Newer");
    assert!(edit_note(&v, "C.txt", &add(0, 1), "Ana").is_err());
}

/// Round trips on copies of real notes: `OX_COMMENTS_CORPUS=dir cargo test -p ox-core
/// comments::tests::corpus -- --ignored`. For every note: no comments are read where there are
/// none, and a comment added on each paragraph's first word and resolved leaves it byte for byte.
#[test]
#[ignore]
fn corpus() {
    let dir = std::env::var("OX_COMMENTS_CORPUS").expect("OX_COMMENTS_CORPUS");
    let mut notes = 0;
    let mut trips = 0;
    for e in walkdir(std::path::Path::new(&dir)) {
        let Ok(text) = std::fs::read_to_string(&e) else {
            continue;
        };
        notes += 1;
        let had = threads(Kind::Markdown, &text);
        // Real notes are private: a failure names the file and where, never what it says.
        let same = |a: &str, b: &str, what: &str| {
            if a != b {
                let at = a
                    .bytes()
                    .zip(b.bytes())
                    .position(|(x, y)| x != y)
                    .unwrap_or(a.len().min(b.len()));
                panic!(
                    "{}: {what} differs at byte {at} (lengths {} and {})",
                    e.display(),
                    a.len(),
                    b.len()
                );
            }
        };
        assert!(had.iter().all(|t| t.id.starts_with('c')), "{}", e.display());
        if had.is_empty() {
            same(&strip(Kind::Markdown, &text), &text, "the export");
        }
        let starts = text.split_inclusive('\n').scan(0, |at, l| {
            let s = *at;
            *at += l.len();
            Some((s, l))
        });
        for (n, (b, line)) in starts
            .filter(|(_, l)| l.chars().next().is_some_and(char::is_alphabetic))
            .take(5)
            .enumerate()
        {
            let word = line.split_whitespace().next().unwrap();
            let (from, to) = (utf16_at(&text, b), utf16_at(&text, b + word.len()));
            let Ok(e1) = edit(
                Kind::Markdown,
                &text,
                &Op::Add {
                    from,
                    to,
                    text: "x".into(),
                    defs_at: None,
                },
                ME,
                T1,
            ) else {
                continue;
            };
            let added = apply(&text, &e1.changes);
            assert_eq!(
                threads(Kind::Markdown, &added).len(),
                had.len() + 1,
                "{}: paragraph {n}",
                e.display()
            );
            let back = resolve(Kind::Markdown, &added, &e1.id);
            let want = if text.is_empty() || text.ends_with('\n') {
                text.clone()
            } else {
                format!("{text}\n")
            };
            same(
                &back,
                &want,
                &format!("paragraph {n} after a comment and resolving it"),
            );
            same(
                &strip(Kind::Markdown, &added),
                &want,
                &format!("paragraph {n}'s export"),
            );
            trips += 1;
        }
    }
    eprintln!("{notes} notes, {trips} round trips");
    assert!(notes > 0);
}

fn walkdir(d: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(d).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walkdir(&p));
        } else if p.extension().is_some_and(|x| x == "md") {
            out.push(p);
        }
    }
    out
}

#[test]
fn comments_work_in_every_markdown_note() {
    for p in ["a.md", "a.markdown", "Survey.3dmd", "Talk.qmd", "UP.QMD"] {
        assert_eq!(Kind::of(p), Some(Kind::Markdown), "{p}");
    }
    assert_eq!(Kind::of("page.html"), Some(Kind::Html));
    assert_eq!(Kind::of("pic.png"), None);
}

// ---------------------------------------------------------------------------------------------
// Comments on code (step 7): kept in a code cell's metadata.

/// A notebook as Jupyter writes it: one-space indent, sorted keys, a newline at the end.
const NB: &str = r##"{
 "cells": [
  {
   "cell_type": "markdown",
   "id": "m1",
   "metadata": {},
   "source": [
    "# Report\n",
    "\n",
    "Some text here."
   ]
  },
  {
   "cell_type": "code",
   "execution_count": null,
   "id": "k1",
   "metadata": {},
   "outputs": [],
   "source": [
    "import os\n",
    "x = 1\n",
    "print(x)"
   ]
  },
  {
   "cell_type": "markdown",
   "id": "m2",
   "metadata": {},
   "source": [
    "The end."
   ]
  }
 ],
 "metadata": {
  "kernelspec": {
   "display_name": "Python 3",
   "language": "python",
   "name": "python3"
  }
 },
 "nbformat": 4,
 "nbformat_minor": 5
}
"##;

fn cell_op_add(line: usize, anchor: &str, text: &str) -> cells::CellOp {
    cells::CellOp::Add {
        line,
        anchor: Some(anchor.into()),
        text: text.into(),
    }
}

#[test]
fn a_code_cells_threads_are_kept_in_its_metadata_and_leave_no_trace_when_resolved() {
    use crate::notebook::Notebook;
    let mut nb = Notebook::parse(NB).unwrap();
    assert_eq!(nb.to_json(), NB, "the fixture is in Jupyter's own layout");
    // A label the note's footnotes have is not taken.
    let id = cells::edit(
        &mut nb,
        Some("k1"),
        &cell_op_add(1, "x = 1", "Why one?\n\n  Not two?  "),
        ME,
        T1,
        &["c1".into()],
    )
    .unwrap();
    assert_eq!(id, "c2");
    let json = nb.to_json();
    assert!(
        json.contains(
            "   \"metadata\": {\n    \"ox\": {\n     \"comments\": [\n      {\n       \"anchor\": \"x = 1\",\n       \"comment\": {\n        \"author\": \"Chris Czarnecki\",\n        \"text\": \"Why one?\\nNot two?\",\n        \"time\": \"2026-12-06 14:03\"\n       },\n       \"id\": \"c2\",\n       \"line\": 1\n      }\n     ]\n    }\n   },"
        ),
        "{json}"
    );
    // Replies and edits find the thread by its label.
    cells::edit(
        &mut nb,
        None,
        &cells::CellOp::Reply {
            id: "c2".into(),
            text: "Because.".into(),
        },
        "Ana Nowak",
        T2,
        &[],
    )
    .unwrap();
    cells::edit(
        &mut nb,
        None,
        &cells::CellOp::Edit {
            id: "c2".into(),
            reply: Some(0),
            text: "Because of the data.".into(),
        },
        "Ana Nowak",
        T2,
        &[],
    )
    .unwrap();
    let t = &cells::by_key(&nb)[0];
    assert_eq!(t.0, "k1");
    assert_eq!(t.1[0].replies[0].author, "Ana Nowak");
    assert_eq!(t.1[0].replies[0].text, "Because of the data.");
    // Placed in the text view: the code begins the line after the cell's fence.
    let view = nb.view().text;
    let placed = cells::in_view(&nb);
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].line, Some(6));
    assert_eq!(placed[0].cell.as_deref(), Some("k1"));
    let at = byte_at(&view, placed[0].at.unwrap()).unwrap();
    assert!(view[at..].starts_with("x = 1"), "{view}");
    // What is refused.
    let err = |nb: &mut Notebook, key: Option<&str>, op: cells::CellOp| {
        cells::edit(nb, key, &op, ME, T1, &[]).unwrap_err()
    };
    assert!(err(&mut nb, Some("m1"), cell_op_add(0, "x", "y")).contains("not code"));
    assert!(err(&mut nb, Some("k1"), cell_op_add(0, "x", " ")).contains("words"));
    assert!(err(&mut nb, Some("nope"), cell_op_add(0, "x", "y")).contains("No cell"));
    assert!(
        err(&mut nb, None, cells::CellOp::Resolve { id: "c9".into() }).contains("No comment c9")
    );
    assert!(
        cells::edit(&mut nb, Some("k1"), &cell_op_add(0, "x", "y"), " ", T1, &[])
            .unwrap_err()
            .contains("your name")
    );
    // Resolved: the notebook as it was, byte for byte.
    cells::edit(
        &mut nb,
        None,
        &cells::CellOp::Resolve { id: "c2".into() },
        ME,
        T1,
        &[],
    )
    .unwrap();
    assert_eq!(nb.to_json(), NB);
}

#[test]
fn threads_on_code_follow_their_lines_when_the_code_changes() {
    use crate::notebook::Notebook;
    let mut nb = Notebook::parse(NB).unwrap();
    cells::edit(
        &mut nb,
        Some("k1"),
        &cell_op_add(1, "x = 1", "Hm"),
        ME,
        T1,
        &[],
    )
    .unwrap();
    let view = nb.view().text;
    // A line above it: the thread moves down with its line.
    let nb2 = nb.with_view(
        &view.replace("import os\n", "import os\nimport sys\n"),
        None,
    );
    assert_eq!(cells::by_key(&nb2)[0].1[0].line, 2);
    // Its own line taken away: it stays where the line was.
    let nb3 = nb.with_view(&view.replace("x = 1\n", ""), None);
    assert_eq!(cells::by_key(&nb3)[0].1[0].line, 1);
    // The cell unchanged: the file unchanged.
    assert_eq!(nb.with_view(&view, None).to_json(), nb.to_json());
    // What the editor gets after a save: the threads by cell, moved.
    let saved = crate::notebook::saved_payload(&nb2, "");
    assert_eq!(saved["comments"]["k1"][0]["line"], 2);
    assert_eq!(nb2.payload()["cells"][1]["comments"][0]["id"], "c1");
}

#[test]
fn comments_on_a_notebooks_code_and_text_in_the_vault() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("Report.ipynb"), NB).unwrap();
    let v = Vault::open(d.path()).unwrap();
    // On code: kept in the cell, on the quoted words' line.
    let id = add_quoted(&v, "Report.ipynb", "x = 1", 0, "Why one?", "Ana").unwrap();
    assert_eq!(id, "c1");
    let raw = std::fs::read_to_string(d.path().join("Report.ipynb")).unwrap();
    assert!(
        raw.contains("\"anchor\": \"x = 1\"") && raw.contains("\"line\": 1"),
        "{raw}"
    );
    // On a Markdown cell's text: a footnote at the end of that cell, under the next label.
    let id = add_quoted(&v, "Report.ipynb", "Some text", 0, "Which?", "Ana").unwrap();
    assert_eq!(id, "c2");
    let view = v.read("Report.ipynb").unwrap().content;
    assert!(
        view.starts_with("# Report\n\n==Some text==[^c2] here.\n\n[^c2]: **Ana**, ")
            && view.contains(": Which?\n\n```python\nimport os"),
        "{view}"
    );
    // The fences are not code.
    assert!(add_quoted(&v, "Report.ipynb", "```python", 0, "x", "Ana").is_err());
    // Listed in the note's order, the thread on code marked with its cell.
    let ts = note_threads(&v, "Report.ipynb").unwrap();
    assert_eq!(
        ts.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["c2", "c1"]
    );
    assert_eq!(ts[1].cell.as_deref(), Some("k1"));
    assert_eq!(ts[1].line, Some(8));
    // Replies and resolving go where the thread is.
    edit_any(
        &v,
        "Report.ipynb",
        &Op::Reply {
            id: "c1".into(),
            text: "It is.".into(),
        },
        "Ben",
    )
    .unwrap();
    let ts = note_threads(&v, "Report.ipynb").unwrap();
    assert_eq!(ts[1].replies[0].author, "Ben");
    v.rescan();
    let listed = all(&v);
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|l| l.path == "Report.ipynb"));
    // The editor's own edit, on a cell it names.
    let id = edit_cell(
        &v,
        "Report.ipynb",
        Some("k1"),
        None,
        &cell_op_add(2, "print", "Log it?"),
        "Ana",
    )
    .unwrap();
    assert_eq!(id, "c3");
    for id in ["c1", "c3"] {
        edit_any(&v, "Report.ipynb", &Op::Resolve { id: id.into() }, "Ana").unwrap();
    }
    edit_any(&v, "Report.ipynb", &Op::Resolve { id: "c2".into() }, "Ana").unwrap();
    assert_eq!(
        std::fs::read_to_string(d.path().join("Report.ipynb")).unwrap(),
        NB
    );
}

#[test]
fn comments_on_a_paired_notes_code_are_kept_in_its_outputs_notebook() {
    let d = tempfile::tempdir().unwrap();
    let note = "---\njupyter: python3\n---\n\n# Paired\n\n```python\nx = 1\ny = 2\n```\n\nText.\n";
    std::fs::write(d.path().join("Paired.md"), note).unwrap();
    let v = Vault::open(d.path()).unwrap();
    // The outputs notebook is made, the block's cell gets the thread.
    let id = edit_cell(
        &v,
        "Paired.md",
        None,
        Some(0),
        &cell_op_add(1, "y = 2", "Why two?"),
        "Ana",
    )
    .unwrap();
    assert_eq!(id, "c1");
    let side = crate::notebook::Notebook::parse(
        &std::fs::read_to_string(d.path().join("_Paired.ipynb")).unwrap(),
    )
    .unwrap();
    assert!(!side.tampered(), "Ox's own change");
    assert_eq!(cells::ids(&side), ["c1"]);
    // The note is not touched.
    assert_eq!(
        std::fs::read_to_string(d.path().join("Paired.md")).unwrap(),
        note
    );
    // An agent's quote in the code goes there too; on the text, a footnote, numbered after.
    assert_eq!(
        add_quoted(&v, "Paired.md", "x = 1", 0, "One?", "Bot").unwrap(),
        "c2"
    );
    assert_eq!(
        add_quoted(&v, "Paired.md", "Text", 0, "Words?", "Bot").unwrap(),
        "c3"
    );
    let ts = note_threads(&v, "Paired.md").unwrap();
    assert_eq!(
        ts.iter()
            .map(|t| (t.id.as_str(), t.line))
            .collect::<Vec<_>>(),
        [("c2", Some(7)), ("c1", Some(8)), ("c3", Some(11))]
    );
    // The editor is sent them with the block's outputs.
    let payload = v.read("Paired.md").unwrap().notebook.unwrap();
    assert_eq!(payload["cells"][0]["comments"].as_array().unwrap().len(), 2);
    // Listed with the note, not the outputs notebook.
    v.rescan();
    let listed = all(&v);
    assert_eq!(listed.len(), 3);
    assert!(listed.iter().all(|l| l.path == "Paired.md"), "{listed:?}");
    // A line added above them: the next sync moves them with their lines.
    let text = std::fs::read_to_string(d.path().join("Paired.md")).unwrap();
    let moved = text.replace("x = 1\n", "w = 0\nx = 1\n");
    std::fs::write(d.path().join("Paired.md"), &moved).unwrap();
    v.rescan();
    v.sync_sidecar("Paired.md", &moved, None, None, None)
        .unwrap();
    let ts = note_threads(&v, "Paired.md").unwrap();
    assert_eq!(
        ts.iter()
            .map(|t| (t.id.as_str(), t.line))
            .collect::<Vec<_>>(),
        [("c2", Some(8)), ("c1", Some(9)), ("c3", Some(12))]
    );
    // A note that does not run takes no comments on its code.
    std::fs::write(d.path().join("Plain.md"), "```python\nx\n```\n").unwrap();
    v.rescan();
    assert!(
        edit_cell(
            &v,
            "Plain.md",
            None,
            Some(0),
            &cell_op_add(0, "x", "y"),
            "Ana"
        )
        .unwrap_err()
        .to_string()
        .contains("does not run")
    );
}
