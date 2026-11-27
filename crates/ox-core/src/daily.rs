//! Daily notes: one note per day in a configured folder, named by a date format.

use crate::config::DailyConfig;
use crate::dates;
use crate::index::Index;
use chrono::NaiveDate;
use std::collections::BTreeMap;

pub fn path_for(cfg: &DailyConfig, date: NaiveDate) -> String {
    let name = dates::format_date(date, &cfg.format);
    let folder = cfg.folder.trim_matches('/');
    if folder.is_empty() {
        format!("{name}.md")
    } else {
        format!("{folder}/{name}.md")
    }
}

/// The date of a daily note, if `path` is one. Like Obsidian, a note anywhere under the daily
/// folder counts when its file name matches the format (older notes are often filed into
/// year or month subfolders); formats containing `/` match the path under the folder.
pub fn date_of(cfg: &DailyConfig, path: &str) -> Option<NaiveDate> {
    let folder = cfg.folder.trim_matches('/');
    let rel = if folder.is_empty() {
        path
    } else {
        path.strip_prefix(folder)?.strip_prefix('/')?
    };
    let stem = rel.strip_suffix(".md")?;
    if cfg.format.contains('/') {
        dates::parse_date(stem, &cfg.format)
    } else {
        dates::parse_date(stem.rsplit('/').next().unwrap_or(stem), &cfg.format)
    }
}

pub fn all(index: &Index, cfg: &DailyConfig) -> BTreeMap<NaiveDate, String> {
    let folder = cfg.folder.trim_matches('/');
    let mut out = BTreeMap::new();
    let mut add = |p: &str| {
        if let Some(d) = date_of(cfg, p) {
            out.insert(d, p.to_string());
        }
    };
    if folder.is_empty() {
        index.files.keys().for_each(|p| add(p));
    } else {
        index.files_under(folder).for_each(|e| add(&e.path));
    }
    out
}

/// The nearest existing daily note before (`dir < 0`) or after (`dir > 0`) the note at `from`,
/// or `today` when `from` is not a daily note.
pub fn adjacent(
    index: &Index,
    cfg: &DailyConfig,
    from: Option<&str>,
    dir: i32,
    today: NaiveDate,
) -> Option<String> {
    let base = from.and_then(|p| date_of(cfg, p)).unwrap_or(today);
    let notes = all(index, cfg);
    if dir < 0 {
        notes.range(..base).next_back().map(|(_, p)| p.clone())
    } else {
        notes
            .range(base.succ_opt()?..)
            .next()
            .map(|(_, p)| p.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::test_index;

    #[test]
    fn navigation() {
        let cfg = DailyConfig {
            folder: "Daily".into(),
            ..Default::default()
        };
        let idx = test_index(&[
            "Daily/2026-11-20.md",
            "Daily/2026-11-24.md",
            "Daily/Pasted image 2025.png",
            "Daily/notes.md",
            "2026-11-25.md",
            "Daily/Archive/2023-11-24.md",
        ]);
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(path_for(&cfg, d("2026-11-26")), "Daily/2026-11-26.md");
        assert_eq!(date_of(&cfg, "Daily/2026-11-20.md"), Some(d("2026-11-20")));
        assert_eq!(date_of(&cfg, "2026-11-25.md"), None);
        assert_eq!(
            adjacent(&idx, &cfg, Some("Daily/2026-11-24.md"), -1, d("2026-11-26")).as_deref(),
            Some("Daily/2026-11-20.md")
        );
        assert_eq!(
            adjacent(&idx, &cfg, None, -1, d("2026-11-26")).as_deref(),
            Some("Daily/2026-11-24.md")
        );
        assert_eq!(
            adjacent(&idx, &cfg, Some("Daily/2026-11-20.md"), 1, d("2026-11-26")).as_deref(),
            Some("Daily/2026-11-24.md")
        );
        assert_eq!(
            adjacent(&idx, &cfg, Some("Daily/2026-11-24.md"), 1, d("2026-11-26")),
            None
        );
        assert_eq!(all(&idx, &cfg).len(), 3);
        assert_eq!(
            adjacent(&idx, &cfg, Some("Daily/2026-11-20.md"), -1, d("2026-11-26")).as_deref(),
            Some("Daily/Archive/2023-11-24.md")
        );
    }
}
