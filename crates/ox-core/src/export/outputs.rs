//! A code cell's saved outputs in an export (notebooks, paired notes, embeds by label).
//!
//! In HTML they are drawn as Ox draws them: printed text and errors as preformatted text,
//! images as data URIs, tables and other HTML without their scripts, Markdown and LaTeX
//! rendered. A Plotly chart is left for the editor to draw (`data-draw`), with its picture or a
//! line in its place for exports made without the editor. In Markdown, text goes in code
//! blocks and images are data URIs, which `save` writes to files beside the export.

use base64::Engine;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub(super) const PLOTLY: &str = "application/vnd.plotly.v1+json";
const WIDGET: &str = "application/vnd.jupyter.widget-view+json";
/// The order Ox's editor picks an output's form in (`ui/src/render/outputdata.ts`).
const MIME_ORDER: &[&str] = &[
    PLOTLY,
    "text/html",
    "image/svg+xml",
    "image/png",
    "image/jpeg",
    "image/gif",
    "text/markdown",
    "text/latex",
    "application/json",
    "text/plain",
];

static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<script\b.*?</script\s*>").unwrap());
static PRE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<pre\b.*?</pre\s*>").unwrap());

/// A string, or a list of strings joined (as nbformat stores text).
fn joined(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Consecutive outputs printed to the same stream, as one.
fn merged(outputs: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for o in outputs {
        if o["output_type"] == "stream"
            && let Some(last) = out.last_mut()
            && last["output_type"] == "stream"
            && last["name"] == o["name"]
        {
            let text = joined(&last["text"]) + &joined(&o["text"]);
            last["text"] = Value::String(text);
            continue;
        }
        out.push(o.clone());
    }
    out
}

/// The form an output is shown in: the first of `MIME_ORDER` it has (a widget by its text).
fn pick(data: &serde_json::Map<String, Value>) -> Option<&'static str> {
    if data.contains_key(WIDGET) {
        return data.contains_key("text/plain").then_some("text/plain");
    }
    MIME_ORDER.iter().copied().find(|m| data.contains_key(*m))
}

/// What an output says as text: printed text, an error with its traceback, a result's plain
/// text. Colours and overwritten progress lines are taken out.
fn plain(o: &Value) -> Option<String> {
    let t = match o["output_type"].as_str()? {
        "stream" => crate::notebook::after_returns(&joined(&o["text"])),
        "error" => {
            let tb: Vec<String> = o["traceback"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            if tb.is_empty() {
                format!(
                    "{}: {}",
                    o["ename"].as_str().unwrap_or("Error"),
                    o["evalue"].as_str().unwrap_or("")
                )
            } else {
                tb.join("\n")
            }
        }
        _ => return None,
    };
    Some(crate::notebook::strip_ansi(&t))
}

/// Raw HTML that stays one HTML block in Markdown: no blank lines (newlines in preformatted
/// text become character references).
fn one_block(html: &str) -> String {
    let html = PRE.replace_all(html, |c: &regex::Captures| c[0].replace('\n', "&#10;"));
    html.lines()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn pre(class: &str, text: &str) -> String {
    format!(
        "<pre class=\"{class}\">{}</pre>",
        escape(text.trim_end_matches('\n')).replace('\n', "&#10;")
    )
}

fn image_html(mime: &str, data: &str, o: &Value) -> String {
    let src = if mime == "image/svg+xml" {
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(data)
        )
    } else {
        format!(
            "data:{mime};base64,{}",
            data.split_whitespace().collect::<String>()
        )
    };
    let md = &o["metadata"][mime];
    let mut size = String::new();
    for k in ["width", "height"] {
        if let Some(n) = md[k].as_u64() {
            size.push_str(&format!(" {k}=\"{n}\""));
        }
    }
    let alt = joined(&o["data"]["text/plain"]);
    let alt = if alt.is_empty() { "Output" } else { &alt };
    format!(
        "<img class=\"nb-image\" src=\"{src}\" alt=\"{}\"{size}>",
        escape(alt)
    )
}

/// Maths as Markdown: `$$…$$` unless already delimited.
fn latex(t: &str) -> String {
    let t = t.trim();
    if t.starts_with('$') || t.starts_with("\\[") || t.starts_with("\\(") {
        t.to_string()
    } else {
        format!("$$\n{t}\n$$")
    }
}

/// One output as HTML; `asis`: text as Markdown (`#| output: asis`).
fn html_one(o: &Value, asis: bool) -> String {
    if let Some(t) = plain(o) {
        if asis && o["output_type"] == "stream" {
            return super::markdown_to_html(&t);
        }
        let class = match (o["output_type"].as_str(), o["name"].as_str()) {
            (Some("error"), _) => "nb-output nb-error",
            (_, Some("stderr")) => "nb-output nb-stderr",
            _ => "nb-output",
        };
        return pre(class, &t);
    }
    let Some(data) = o["data"].as_object() else {
        return String::new();
    };
    let Some(mime) = pick(data) else {
        return String::new();
    };
    let value = &data[mime];
    match mime {
        PLOTLY => match ["image/png", "image/svg+xml"]
            .into_iter()
            .find(|m| data.contains_key(*m))
        {
            Some(m) => image_html(m, &joined(&data[m]), o),
            None => "<p class=\"nb-output nb-chart\">A Plotly chart: Ox draws it when the note is exported from the app.</p>".into(),
        },
        "text/html" => format!(
            "<div class=\"nb-output nb-html\">{}</div>",
            SCRIPT.replace_all(&joined(value), "")
        ),
        "image/svg+xml" | "image/png" | "image/jpeg" | "image/gif" => {
            image_html(mime, &joined(value), o)
        }
        "text/markdown" => format!(
            "<div class=\"nb-output nb-markdown\">{}</div>",
            super::markdown_to_html(&joined(value))
        ),
        "text/latex" => format!(
            "<div class=\"nb-output nb-latex\">{}</div>",
            super::markdown_to_html(&latex(&joined(value)))
        ),
        "application/json" => pre(
            "nb-output",
            &serde_json::to_string_pretty(value).unwrap_or_default(),
        ),
        _ if asis => super::markdown_to_html(&joined(value)),
        _ => pre("nb-output", &crate::notebook::strip_ansi(&joined(value))),
    }
}

/// A code block of `text`, fenced longer than any run of backticks in it.
fn code_block(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{}\n{fence}", text.trim_end_matches('\n'))
}

/// One output as Markdown.
fn markdown_one(o: &Value, asis: bool) -> String {
    if let Some(t) = plain(o) {
        if asis && o["output_type"] == "stream" {
            return t.trim_end().to_string();
        }
        return code_block(&t);
    }
    let Some(data) = o["data"].as_object() else {
        return String::new();
    };
    let Some(mut mime) = pick(data) else {
        return String::new();
    };
    if mime == PLOTLY {
        // A picture of the chart if the notebook saved one, else its text.
        match ["image/png", "image/svg+xml", "text/plain"]
            .into_iter()
            .find(|m| data.contains_key(*m))
        {
            Some(m) => mime = m,
            None => return String::new(),
        }
    }
    let value = &data[mime];
    match mime {
        "text/html" => one_block(&SCRIPT.replace_all(&joined(value), "")),
        "image/svg+xml" => format!(
            "![](data:image/svg+xml;base64,{})",
            base64::engine::general_purpose::STANDARD.encode(joined(value))
        ),
        "image/png" | "image/jpeg" | "image/gif" => format!(
            "![](data:{mime};base64,{})",
            joined(value).split_whitespace().collect::<String>()
        ),
        "text/markdown" => joined(value).trim_end().to_string(),
        "text/latex" => latex(&joined(value)),
        "application/json" => code_block(&serde_json::to_string_pretty(value).unwrap_or_default()),
        _ if asis => joined(value).trim_end().to_string(),
        _ => code_block(&crate::notebook::strip_ansi(&joined(value))),
    }
}

/// A cell's outputs (`outputs`, nbformat's list) for an export: one raw HTML block, or
/// Markdown. Empty when there is nothing to show.
pub(super) fn render(outputs: &Value, html: bool, asis: bool) -> String {
    let list = merged(outputs.as_array().map(Vec::as_slice).unwrap_or(&[]));
    if html {
        let parts: Vec<String> = list
            .iter()
            .map(|o| html_one(o, asis))
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return String::new();
        }
        // The editor draws Plotly charts itself, from the outputs, when it saves the export.
        let charts = list.iter().any(|o| {
            o["data"]
                .as_object()
                .is_some_and(|d| pick(d) == Some(PLOTLY))
        });
        let draw = if charts {
            format!(
                " data-draw=\"{}\"",
                base64::engine::general_purpose::STANDARD.encode(outputs.to_string())
            )
        } else {
            String::new()
        };
        return format!(
            "<div class=\"ox-outputs\"{draw}>\n{}\n</div>",
            one_block(&parts.join("\n"))
        );
    }
    list.iter()
        .map(|o| markdown_one(o, asis))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

static DATA_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\]\(data:image/(png|jpeg|gif|svg\+xml);base64,([A-Za-z0-9+/=]+)\)").unwrap()
});

/// A Markdown export's images held as data URIs (outputs), written to files in a folder beside
/// it (`Report_files/output-1.png`) and linked from there. Returns the text to save.
pub(super) fn save_images(out: &std::path::Path, text: &str) -> Result<String, String> {
    if !DATA_IMAGE.is_match(text) {
        return Ok(text.to_string());
    }
    let stem = out
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export".into());
    let folder = format!("{stem}_files");
    let dir = out.with_file_name(&folder);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut n = 0;
    let mut failed = None;
    let replaced = DATA_IMAGE.replace_all(text, |c: &regex::Captures| {
        n += 1;
        let ext = match &c[1] {
            "jpeg" => "jpg",
            "svg+xml" => "svg",
            e => e,
        };
        let name = format!("output-{n}.{ext}");
        match base64::engine::general_purpose::STANDARD.decode(&c[2]) {
            Ok(bytes) => {
                if let Err(e) = std::fs::write(dir.join(&name), bytes) {
                    failed = Some(e.to_string());
                }
            }
            Err(e) => failed = Some(e.to_string()),
        }
        let url = format!("{folder}/{name}");
        if url.contains([' ', '(', ')', '<', '>']) {
            format!("](<{url}>)")
        } else {
            format!("]({url})")
        }
    });
    match failed {
        Some(e) => Err(e),
        None => Ok(replaced.into_owned()),
    }
}
