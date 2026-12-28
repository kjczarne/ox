//! The written format of a flashcard (P24): what `standard/flashcards/README.md` specifies, read
//! from a note's text, and the two changes Ox makes to a card by itself, an ID and the numbers
//! of its clozes. The files in `standard/flashcards/tests/` test this reader, and Refinery's.

use crate::pandoc::{Attrs, div_fence, parse_attrs};
use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A question and an answer in a `.flashcard` div.
    Basic,
    Cloze,
    /// A term of a `.flashcards` div's definition list.
    Term,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Cloze {
    pub n: u32,
    pub text: String,
    pub hint: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Card {
    pub kind: Kind,
    /// Its first and last line, from 0.
    pub line: u32,
    pub end: u32,
    pub id: Option<String>,
    /// The deck its div names.
    pub deck: Option<String>,
    /// The tags its div names.
    pub tags: Vec<String>,
    /// The question, or a cloze card's text.
    pub front: String,
    /// The answer, or a cloze card's extra.
    pub back: String,
    pub both: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clozes: Vec<Cloze>,
    /// The first and last line of `front`.
    #[serde(skip)]
    text_lines: (u32, u32),
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: u32,
    pub code: &'static str,
}

impl Problem {
    pub fn message(&self) -> &'static str {
        match self.code {
            "no-answer" => {
                "This flashcard has no answer: write `. . .` on a line of its own, then the answer (or make a [cloze]{.cloze})"
            }
            "no-question" => "This flashcard has nothing before its `. . .`",
            "not-closed" => "This flashcard is not closed: end it with `:::`",
            "empty-list" => "No cards here: write a term, and `:   ` with its definition below it",
            _ => "A cloze's n is a whole number from 1",
        }
    }
}

impl Card {
    /// What it asks: the suffixes of its ID, each with progress of its own.
    pub fn asks(&self) -> Vec<String> {
        match self.kind {
            Kind::Cloze => {
                let mut n: Vec<u32> = self.clozes.iter().map(|c| c.n).collect();
                n.sort();
                n.dedup();
                n.iter().map(|n| format!("/{n}")).collect()
            }
            _ if self.both => vec![String::new(), "/r".into()],
            _ => vec![String::new()],
        }
    }

    /// The question and the answer of one of its asks, as Markdown. A cloze being asked is a span
    /// with the class `cloze-hidden`, and `cloze-shown` in the answer.
    pub fn sides(&self, ask: &str) -> (String, String) {
        if self.kind != Kind::Cloze {
            return if ask == "/r" {
                (self.back.clone(), self.front.clone())
            } else {
                (self.front.clone(), self.back.clone())
            };
        }
        let n = ask.trim_start_matches('/').parse().unwrap_or(0);
        let mut answer = shown(&self.front, &self.clozes, Some((n, true)));
        if !self.back.is_empty() {
            answer.push_str("\n\n");
            answer.push_str(&self.back);
        }
        (shown(&self.front, &self.clozes, Some((n, false))), answer)
    }

    /// Whether its lines need changing before its progress can be kept.
    pub fn unfinished(&self) -> bool {
        self.id.is_none() || (self.kind == Kind::Cloze && numbered(&self.front) != self.front)
    }

    /// Its lines (`lines` are the card's own, from `line` to `end`) with the ID `id` if it has
    /// none, and a number on every cloze.
    pub fn finished(&self, lines: &[String], id: &str) -> Vec<String> {
        let mut out = lines.to_vec();
        if self.kind == Kind::Cloze {
            let (a, b) = (
                (self.text_lines.0 - self.line) as usize,
                (self.text_lines.1 - self.line) as usize,
            );
            let new: Vec<String> = numbered(&out[a..=b].join("\n"))
                .split('\n')
                .map(str::to_string)
                .collect();
            out.splice(a..=b, new);
        }
        if self.id.is_none() {
            out[0] = match self.kind {
                Kind::Term => term_with_id(&out[0], id),
                _ => fence_with_id(&out[0], id),
            };
        }
        out
    }
}

/// `::: {.flashcard .both}` with an ID after its class.
fn fence_with_id(line: &str, id: &str) -> String {
    let class = ".flashcard";
    if let Some(p) = line
        .match_indices(class)
        .map(|(p, _)| p + class.len())
        .find(|&e| line[e..].starts_with([' ', '\t', '}']))
    {
        return format!("{} #{id}{}", &line[..p], &line[p..]);
    }
    // `::: flashcard`: one word is a class.
    line.replacen("flashcard", &format!("{{.flashcard #{id}}}"), 1)
}

/// A term with its ID on a span around it.
fn term_with_id(line: &str, id: &str) -> String {
    let t = line.trim();
    let pre = &line[..line.len() - line.trim_start().len()];
    match whole_span(t) {
        Some(s) => format!("{pre}{}#{id} {}", &t[..s.text.1 + 2], &t[s.text.1 + 2..]),
        None => format!("{pre}[{t}]{{#{id}}}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Spans

/// `[text]{attributes}`: byte ranges in the text it was found in.
#[derive(Debug, Clone)]
pub(crate) struct Span {
    pub start: usize,
    pub end: usize,
    /// The text between the brackets.
    pub text: (usize, usize),
    pub attrs: Attrs,
}

/// The spans in `text`, outer ones first: not in code, maths or wikilinks.
pub(crate) fn spans(text: &str) -> Vec<Span> {
    let b = text.as_bytes();
    let mut out: Vec<Span> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut code = Code::default();
    let mut i = 0;
    let mut bol = true;
    while i < b.len() {
        if bol {
            let line = text[i..].split('\n').next().unwrap_or("");
            if line.trim().is_empty() {
                open.clear();
            }
            if code.step(line) {
                i += line.len() + 1;
                continue;
            }
            bol = false;
        }
        match b[i] {
            b'\n' => bol = true,
            b'\\' => i += 1,
            b'`' => {
                let n = b[i..].iter().take_while(|&&c| c == b'`').count();
                let mut j = i + n;
                let mut to = i + n;
                while j < b.len() {
                    let run = b[j..].iter().take_while(|&&c| c == b'`').count();
                    if run == n {
                        to = j + n;
                        break;
                    }
                    j += run.max(1);
                }
                i = to;
                continue;
            }
            b'$' => {
                let n = if b.get(i + 1) == Some(&b'$') { 2 } else { 1 };
                if let Some(to) = math_end(text, i, n) {
                    i = to;
                    continue;
                }
                i += n;
                continue;
            }
            b'[' if b.get(i + 1) == Some(&b'[') => {
                let line_end = text[i..].find('\n').map_or(b.len(), |p| i + p);
                // No brackets in it: `[[a]{.cloze} b]{.cloze}` is spans.
                let inner = &text[i + 2..line_end];
                let p = inner.find(['[', ']']);
                if let Some(p) = p.filter(|p| inner[*p..].starts_with("]]")) {
                    i += p + 4;
                    continue;
                }
                open.push(i);
            }
            b'[' => open.push(i),
            b']' => {
                if let Some(at) = open.pop()
                    && b.get(i + 1) == Some(&b'{')
                    && let Some((len, attrs)) = attrs_at(&text[i + 1..])
                {
                    out.push(Span {
                        start: at,
                        end: i + 1 + len,
                        text: (at + 1, i),
                        attrs,
                    });
                    i += 1 + len;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out.sort_by_key(|s| s.start);
    out
}

/// Where maths opened at `i` with `n` dollars ends, by the rules of `parse.rs`.
fn math_end(text: &str, i: usize, n: usize) -> Option<usize> {
    let b = text.as_bytes();
    let start = i + n;
    if n == 1 && b.get(start).is_none_or(u8::is_ascii_whitespace) {
        return None;
    }
    let stop = text[start..].find("\n\n").map_or(b.len(), |p| start + p);
    let delim = &"$$"[..n];
    let mut j = start;
    while let Some(p) = text[j..stop].find(delim) {
        let at = j + p;
        if at > start && b[at - 1] != b'\\' && (n == 2 || !b[at - 1].is_ascii_whitespace()) {
            return Some(at + n);
        }
        j = at + 1;
    }
    None
}

/// The attribute block `s` starts with, and its length: a `}` in quotes does not end it.
fn attrs_at(s: &str) -> Option<(usize, Attrs)> {
    let line = s.split('\n').next()?;
    line.match_indices('}')
        .find_map(|(p, _)| Some((p + 1, parse_attrs(&line[1..p])?)))
}

/// The span that is all of `t`.
fn whole_span(t: &str) -> Option<Span> {
    spans(t)
        .into_iter()
        .next()
        .filter(|s| s.start == 0 && s.end == t.len())
}

fn cloze_n(a: &Attrs) -> Option<u32> {
    a.get("n")?.parse().ok().filter(|n| *n > 0)
}

/// The clozes of `text`, with their numbers, and whether each needs one written.
fn cloze_spans(text: &str) -> Vec<(Span, u32, bool)> {
    let found: Vec<Span> = spans(text)
        .into_iter()
        .filter(|s| s.attrs.has_class("cloze"))
        .collect();
    let mut next = found.iter().filter_map(|s| cloze_n(&s.attrs)).max();
    found
        .into_iter()
        .map(|s| match cloze_n(&s.attrs) {
            Some(n) => (s, n, false),
            None => {
                let n = next.unwrap_or(0).saturating_add(1);
                next = Some(n);
                (s, n, true)
            }
        })
        .collect()
}

/// `text` with an `n` on every cloze.
fn numbered(text: &str) -> String {
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (s, n, missing) in cloze_spans(text) {
        if !missing {
            continue;
        }
        let at = s.text.1 + 1;
        let block = &text[at..s.end];
        match s.attrs.get("n") {
            // `n=x`: a number in its place.
            Some(bad) => {
                let old = [
                    format!("n={bad}"),
                    format!("n=\"{bad}\""),
                    format!("n='{bad}'"),
                ]
                .into_iter()
                .find_map(|o| {
                    block
                        .match_indices(&o)
                        .map(|(p, _)| p)
                        .find(|&p| block[..p].ends_with([' ', '{', '\t']))
                        .map(|p| (p, o.len()))
                });
                if let Some((p, len)) = old {
                    edits.push((at + p, at + p + len, format!("n={n}")));
                }
            }
            None => {
                let p = block.find(".cloze").map_or(1, |p| p + 6);
                edits.push((at + p, at + p, format!(" n={n}")));
            }
        }
    }
    edits.sort();
    let mut out = text.to_string();
    for (a, b, new) in edits.into_iter().rev() {
        out.replace_range(a..b, &new);
    }
    out
}

/// A cloze card's text to show. `ask` is the number asked, and whether it is answered; none
/// leaves every cloze shown and marked.
pub fn shown(text: &str, clozes: &[Cloze], ask: Option<(u32, bool)>) -> String {
    let all: Vec<Span> = cloze_spans(text).into_iter().map(|(s, ..)| s).collect();
    fn write(
        text: &str,
        (from, to): (usize, usize),
        all: &[Span],
        clozes: &[Cloze],
        ask: Option<(u32, bool)>,
        out: &mut String,
    ) {
        let mut at = from;
        for (i, s) in all.iter().enumerate() {
            if s.start < at || s.end > to {
                continue;
            }
            out.push_str(&text[at..s.start]);
            at = s.end;
            let c = &clozes[i];
            match ask {
                Some((n, false)) if n == c.n => {
                    let hint = c.hint.as_deref().filter(|h| !h.trim().is_empty());
                    out.push_str(&format!("[{}]{{.cloze-hidden}}", hint.unwrap_or("…")));
                }
                Some((n, _)) if n != c.n => write(text, s.text, all, clozes, ask, out),
                _ => {
                    out.push('[');
                    write(text, s.text, all, clozes, ask, out);
                    out.push_str("]{.cloze-shown}");
                }
            }
        }
        out.push_str(&text[at..to]);
    }
    let mut out = String::new();
    if clozes.len() == all.len() {
        write(text, (0, text.len()), &all, clozes, ask, &mut out);
    } else {
        out.push_str(text);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Divs

/// Fenced code blocks, a line at a time.
#[derive(Default, Clone)]
struct Code(Option<(u8, usize)>);

impl Code {
    /// Whether `line` is code (a fence included).
    fn step(&mut self, line: &str) -> bool {
        let t = line.trim_start();
        let c = t.bytes().next().unwrap_or(0);
        let n = t.bytes().take_while(|&x| x == c).count();
        let fence = matches!(c, b'`' | b'~') && n >= 3;
        match self.0 {
            Some((oc, on)) => {
                if fence && c == oc && n >= on && t[n..].trim().is_empty() {
                    self.0 = None;
                }
                true
            }
            None if fence && !(c == b'`' && t[n..].contains('`')) => {
                self.0 = Some((c, n));
                true
            }
            None => false,
        }
    }
}

fn words(s: &str) -> Vec<String> {
    s.split([',', ' ', '\t'])
        .map(|t| t.trim_start_matches('#').trim_matches('/'))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// A deck's name with its levels tidied: `a / b/` is `a/b`.
pub fn deck_name(s: &str) -> Option<String> {
    let levels: Vec<&str> = s
        .split('/')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    (!levels.is_empty()).then(|| levels.join("/"))
}

/// Lines `[a, b)` without the blank ones at their ends, if any are left: the range and the text.
fn trimmed(lines: &[&str], a: usize, b: usize) -> Option<(usize, usize, String)> {
    let blank = |i: &usize| lines[*i].trim().is_empty();
    let from = (a..b).find(|i| !blank(i))?;
    let to = (a..b).rev().find(|i| !blank(i))?;
    Some((from, to, lines[from..=to].join("\n")))
}

/// The cards of a note's text (frontmatter and all), and what is wrong with those that are not.
pub fn read(text: &str) -> (Vec<Card>, Vec<Problem>) {
    let mut out = Reader {
        lines: text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect(),
        cards: vec![],
        problems: vec![],
    };
    if !text.contains("flashcard") {
        return (vec![], vec![]);
    }
    let skip = crate::parse::find_frontmatter(text).map_or(0, |f| f.3 as usize);
    let mut code = Code::default();
    // The open divs: the outermost card among them is what is read.
    let mut open: Vec<(usize, Option<Attrs>)> = Vec::new();
    for i in skip..out.lines.len() {
        if code.step(out.lines[i]) {
            continue;
        }
        let Some(d) = div_fence(out.lines[i]) else {
            continue;
        };
        match d.attrs {
            Some(a) => {
                let card = (a.has_class("flashcard") || a.has_class("flashcards"))
                    && open.iter().all(|(_, c)| c.is_none());
                open.push((i, card.then_some(a)));
            }
            None => {
                if let Some((at, Some(a))) = open.pop() {
                    out.div(at, i, &a);
                }
            }
        }
    }
    for (at, a) in open {
        if a.is_some() {
            out.problem(at, "not-closed");
        }
    }
    out.problems.sort_by_key(|p| p.line);
    (out.cards, out.problems)
}

struct Reader<'a> {
    lines: Vec<&'a str>,
    cards: Vec<Card>,
    problems: Vec<Problem>,
}

impl Reader<'_> {
    fn problem(&mut self, line: usize, code: &'static str) {
        self.problems.push(Problem {
            line: line as u32,
            code,
        });
    }

    fn div(&mut self, open: usize, close: usize, a: &Attrs) {
        let card = Card {
            kind: Kind::Basic,
            line: open as u32,
            end: close as u32,
            id: a.id.clone(),
            deck: a.get("deck").and_then(deck_name),
            tags: a.get("tags").map(words).unwrap_or_default(),
            front: String::new(),
            back: String::new(),
            both: a.has_class("both"),
            clozes: vec![],
            text_lines: (0, 0),
        };
        if a.has_class("flashcard") {
            self.card(open, close, card);
        } else {
            self.list(open, close, card);
        }
    }

    fn card(&mut self, open: usize, close: usize, mut card: Card) {
        // The pause and the fields: outside code and inner divs.
        let mut code = Code::default();
        let mut depth: Vec<Option<usize>> = Vec::new();
        let mut pause = None;
        let mut fields: Vec<(usize, usize)> = Vec::new();
        for (i, line) in self.lines.iter().enumerate().take(close).skip(open + 1) {
            if code.step(line) {
                continue;
            }
            if let Some(d) = div_fence(line) {
                match d.attrs {
                    Some(a) => {
                        let field = depth.is_empty() && a.has_class("field");
                        depth.push(field.then_some(i));
                    }
                    None => {
                        if let Some(Some(at)) = depth.pop() {
                            fields.push((at + 1, i));
                        }
                    }
                }
            } else if depth.is_empty() && line.trim() == ". . ." {
                pause = Some(i);
                break;
            }
        }
        // Each side, in order: (first line, last line, text).
        let mut sides: Vec<(usize, usize, String)> = Vec::new();
        let mut first = None;
        if let Some(p) = pause {
            first = trimmed(&self.lines, open + 1, p);
            if first.is_none() {
                return self.problem(open, "no-question");
            }
            sides.extend(trimmed(&self.lines, p + 1, close));
        } else if !fields.is_empty() {
            sides = fields
                .iter()
                .filter_map(|&(a, b)| trimmed(&self.lines, a, b))
                .collect();
            if !sides.is_empty() {
                let at = sides
                    .iter()
                    .position(|s| !cloze_spans(&s.2).is_empty())
                    .unwrap_or(0);
                first = Some(sides.remove(at));
            }
        } else {
            first = trimmed(&self.lines, open + 1, close);
        }
        let Some((a, b, front)) = first else {
            return self.problem(open, "no-answer");
        };
        let clozes = cloze_spans(&front);
        if clozes.is_empty() && sides.is_empty() {
            return self.problem(open, "no-answer");
        }
        if clozes
            .iter()
            .any(|(s, _, missing)| *missing && s.attrs.get("n").is_some())
        {
            self.problem(open, "bad-cloze-number");
        }
        if !clozes.is_empty() {
            card.kind = Kind::Cloze;
        }
        card.clozes = clozes
            .iter()
            .map(|(s, n, _)| Cloze {
                n: *n,
                text: front[s.text.0..s.text.1].to_string(),
                hint: s.attrs.get("hint").map(str::to_string),
            })
            .collect();
        card.back = sides
            .into_iter()
            .map(|s| s.2)
            .collect::<Vec<_>>()
            .join("\n\n");
        card.front = front;
        card.text_lines = (a as u32, b as u32);
        self.cards.push(card);
    }

    fn list(&mut self, open: usize, close: usize, div: Card) {
        // Which lines may be a term: not code, not in an inner div.
        let mut code = Code::default();
        let mut depth = 0usize;
        let plain: Vec<bool> = (open + 1..close)
            .map(|i| {
                if code.step(self.lines[i]) {
                    return false;
                }
                match div_fence(self.lines[i]) {
                    Some(d) if d.attrs.is_some() => depth += 1,
                    Some(_) => depth = depth.saturating_sub(1),
                    None => return depth == 0,
                }
                false
            })
            .collect();
        let at = |i: usize| (i < close).then(|| self.lines[i]);
        let before = self.cards.len();
        let mut found = Vec::new();
        let mut i = open + 1;
        while i < close {
            let line = self.lines[i];
            let term = plain[i - open - 1]
                && !line.trim().is_empty()
                && !line.starts_with("    ")
                && definition(line).is_none()
                && (i == open + 1 || self.lines[i - 1].trim().is_empty());
            let def = if !term {
                None
            } else if at(i + 1).is_some_and(|l| definition(l).is_some()) {
                Some(i + 1)
            } else if at(i + 1).is_some_and(|l| l.trim().is_empty())
                && at(i + 2).is_some_and(|l| definition(l).is_some())
            {
                Some(i + 2)
            } else {
                None
            };
            let Some(mut j) = def else {
                i += 1;
                continue;
            };
            let mut defs: Vec<Vec<String>> = Vec::new();
            let mut indent = 0;
            let mut last = j;
            while j < close {
                let l = self.lines[j];
                if let Some(col) = definition(l) {
                    indent = col;
                    defs.push(vec![l[col..].trim_end().to_string()]);
                } else if l.trim().is_empty() {
                    let more = (j..close)
                        .find(|&k| !self.lines[k].trim().is_empty())
                        .is_some_and(|k| {
                            definition(self.lines[k]).is_some() || self.lines[k].starts_with("  ")
                        });
                    if !more {
                        break;
                    }
                    if let Some(d) = defs.last_mut() {
                        d.push(String::new());
                    }
                    j += 1;
                    continue;
                } else {
                    let lead = l.len() - l.trim_start_matches(' ').len();
                    if let Some(d) = defs.last_mut() {
                        d.push(l[lead.min(indent)..].to_string());
                    }
                }
                last = j;
                j += 1;
            }
            let t = line.trim();
            let span = whole_span(t);
            found.push(Card {
                kind: Kind::Term,
                line: i as u32,
                end: last as u32,
                id: span.as_ref().and_then(|s| s.attrs.id.clone()),
                front: span.map_or(t, |s| &t[s.text.0..s.text.1]).to_string(),
                back: defs
                    .iter()
                    .map(|d| d.join("\n").trim_end().to_string())
                    .collect::<Vec<_>>()
                    .join("\n\n"),
                text_lines: (i as u32, i as u32),
                ..div.clone()
            });
            i = last + 1;
        }
        self.cards.extend(found);
        if self.cards.len() == before {
            self.problem(open, "empty-list");
        }
    }
}

/// Where a definition's text starts on its first line: after `:` or `~` and its spaces.
fn definition(line: &str) -> Option<usize> {
    let lead = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[lead..];
    if lead > 3 || !rest.starts_with([':', '~']) {
        return None;
    }
    let text = rest[1..].trim_start_matches([' ', '\t']);
    (text.len() < rest.len() - 1 && !text.trim().is_empty()).then(|| line.len() - text.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// What `tests/<name>.json` holds, from what was read.
    fn as_tested(name: &str, text: &str) -> Value {
        let (cards, problems) = read(text);
        let deck = crate::parse::parse_markdown(text)
            .frontmatter
            .and_then(|f| f.get("deck")?.as_str().map(str::to_string));
        let cards: Vec<Value> = cards
            .iter()
            .map(|c| {
                let mut v = json!(c);
                let o = v.as_object_mut().unwrap();
                o.remove("both");
                o.insert("asks".into(), json!(c.asks()));
                let d = c.deck.clone().or(deck.clone());
                o.insert("deck".into(), json!(d.unwrap_or(name.into())));
                v
            })
            .collect();
        json!({ "cards": cards, "problems": problems })
    }

    #[test]
    fn the_standards_tests() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../standard/flashcards/tests"
        );
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "md") {
                continue;
            }
            n += 1;
            let name = p.file_stem().unwrap().to_str().unwrap();
            let text = std::fs::read_to_string(&p).unwrap();
            let want: Value =
                serde_json::from_str(&std::fs::read_to_string(p.with_extension("json")).unwrap())
                    .unwrap();
            assert_eq!(as_tested(name, &text), want, "{name}");
            // Windows line endings change nothing.
            assert_eq!(as_tested(name, &text.replace('\n', "\r\n")), want, "{name}");
        }
        assert!(n >= 6, "{n} tests");
    }

    #[test]
    fn ids_and_numbers_are_written_where_they_belong() {
        let fix = |text: &str| {
            let (cards, _) = read(text);
            let c = &cards[0];
            assert!(c.unfinished(), "{text}");
            let lines: Vec<String> = text.split('\n').map(str::to_string).collect();
            let own = &lines[c.line as usize..=c.end as usize];
            let mut out = lines.clone();
            out.splice(c.line as usize..=c.end as usize, c.finished(own, "newid2"));
            let out = out.join("\n");
            let again = &read(&out).0[0];
            assert!(!again.unfinished(), "{out}");
            assert_eq!(again.asks(), c.asks());
            out
        };
        assert_eq!(
            fix("::: {.flashcard .both deck=\"a\"}\nq\n. . .\na\n:::"),
            "::: {.flashcard #newid2 .both deck=\"a\"}\nq\n. . .\na\n:::"
        );
        assert_eq!(
            fix("::: {.both .flashcard}\nq\n. . .\na\n:::"),
            "::: {.both .flashcard #newid2}\nq\n. . .\na\n:::"
        );
        assert_eq!(
            fix("::: flashcard\nq\n. . .\na\n:::"),
            "::: {.flashcard #newid2}\nq\n. . .\na\n:::"
        );
        assert_eq!(
            fix("::: {.flashcards}\n el **agua**\n:   water\n:::"),
            "::: {.flashcards}\n [el **agua**]{#newid2}\n:   water\n:::"
        );
        assert_eq!(
            fix("::: {.flashcards}\n[agua]{lang=es}\n: water\n:::"),
            "::: {.flashcards}\n[agua]{#newid2 lang=es}\n: water\n:::"
        );
        // Clozes are numbered, in a card with an ID too, and never after the pause.
        assert_eq!(
            fix(
                "::: {.flashcard #x}\n\n[a]{.cloze hint=\"n=1\"} [b]{.cloze n=3} [c\nd]{.cloze n=q}\n. . .\n[e]{.cloze}\n:::"
            ),
            "::: {.flashcard #x}\n\n[a]{.cloze n=4 hint=\"n=1\"} [b]{.cloze n=3} [c\nd]{.cloze n=5}\n. . .\n[e]{.cloze}\n:::"
        );
    }

    #[test]
    fn a_clozes_two_sides() {
        let (c, _) = read(
            "::: {.flashcard #x}\nThe [cell [wall]{.cloze n=2 hint=where}]{.cloze n=1} and [so]{.cloze n=1}\n. . .\nmore\n:::",
        );
        assert_eq!(
            c[0].sides("/1"),
            (
                "The […]{.cloze-hidden} and […]{.cloze-hidden}".into(),
                "The [cell wall]{.cloze-shown} and [so]{.cloze-shown}\n\nmore".into()
            )
        );
        assert_eq!(c[0].sides("/2").0, "The cell [where]{.cloze-hidden} and so");
        assert_eq!(
            shown(&c[0].front, &c[0].clozes, None),
            "The [cell [wall]{.cloze-shown}]{.cloze-shown} and [so]{.cloze-shown}"
        );
    }
}
