//! Reminders: the open tasks with a `[remind:: …]` field, for the Reminders plugin, which shows
//! each one when its time comes. The field is read with the task's other fields (`tasks.rs`),
//! where a reminder relative to the task's date (`due-2d`) is worked out; this lists them.

use crate::config::TasksConfig;
use crate::index::Index;
use crate::tasks::status_of;
use chrono::NaiveDate;
use serde::Serialize;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Reminder {
    pub path: String,
    pub line: u32,
    /// The task line as it is in the file, which edits check before they write.
    pub raw: String,
    pub description: String,
    pub status: String,
    /// When it comes: `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`.
    pub remind: String,
    /// The field as written when it is relative to the task's date (`due-2d`), so that a snooze
    /// can keep it relative.
    pub rule: Option<String>,
    pub due: Option<NaiveDate>,
    pub scheduled: Option<NaiveDate>,
    pub start: Option<NaiveDate>,
    pub priority: &'static str,
    pub recurrence: Option<String>,
    /// For an event (P25), when it is. Its line has nothing to complete.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<EventTime>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct EventTime {
    pub date: NaiveDate,
    pub start: Option<String>,
    pub end: Option<String>,
}

/// Every open task with a reminder (not done, cancelled or a non-task), soonest first, then by
/// file and line. One relative to a date the task does not have is left out. The Tasks global
/// filter applies, as it does to queries.
pub fn list(index: &Index, cfg: &TasksConfig) -> Vec<Reminder> {
    let gf = cfg.global_filter.trim();
    let mut out = Vec::new();
    for (path, entry) in &index.files {
        let Some(note) = entry.note.as_deref() else {
            continue;
        };
        for item in &note.items {
            let Some(task) = &item.task else { continue };
            let (Some(written), Some(remind)) = (&task.remind, &task.remind_at) else {
                continue;
            };
            if (!gf.is_empty() && !item.raw.contains(gf)) || status_of(cfg, task.status).0.is_done()
            {
                continue;
            }
            out.push(Reminder {
                path: path.clone(),
                line: item.line,
                raw: item.raw.clone(),
                description: task.description.clone(),
                status: task.status.to_string(),
                remind: remind.clone(),
                rule: (written != remind).then(|| written.clone()),
                due: task.due,
                scheduled: task.scheduled,
                start: task.start,
                priority: task.priority.name(),
                recurrence: task.recurrence.clone(),
                event: None,
            });
        }
    }
    out.sort_by(|a, b| (&a.remind, &a.path, a.line).cmp(&(&b.remind, &b.path, b.line)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, parse_file};

    fn index(files: &[(&str, &str)]) -> Index {
        let mut idx = Index::default();
        for (p, t) in files {
            idx.insert(FileEntry::new(p.to_string(), 0, 0, None, parse_file(p, t)));
        }
        idx
    }

    #[test]
    fn lists_open_tasks_with_reminders_soonest_first() {
        let idx = index(&[
            (
                "Home.md",
                "# Home\n\
                 - [ ] Pay rent 📅 2026-12-10 [remind:: 2026-12-09 09:00]\n\
                 - [x] Paid gas [remind:: 2026-12-01] ✅ 2026-12-02\n\
                 - [-] Dropped [remind:: 2026-12-03]\n\
                 - [ ] No reminder 📅 2026-12-04\n\
                 - [ ] Placeholder [remind:: {{date}}]\n\
                 - Not a task [remind:: 2026-12-05]\n",
            ),
            (
                "Work.md",
                "- [/] Draft the report [remind:: 2026-12-08]  [due:: 2026-12-11]  [priority:: high]\n\
                 - [ ] Call the bank #ox [remind:: 2026-12-09 08:30]\n",
            ),
        ]);
        let cfg = TasksConfig::default();
        let all = list(&idx, &cfg);
        let short: Vec<(&str, u32, &str, &str)> = all
            .iter()
            .map(|r| {
                (
                    r.path.as_str(),
                    r.line,
                    r.remind.as_str(),
                    r.description.as_str(),
                )
            })
            .collect();
        assert_eq!(
            short,
            vec![
                ("Work.md", 0, "2026-12-08", "Draft the report"),
                ("Work.md", 1, "2026-12-09 08:30", "Call the bank #ox"),
                ("Home.md", 1, "2026-12-09 09:00", "Pay rent"),
            ]
        );
        assert_eq!(all[0].priority, "high");
        assert_eq!(all[0].status, "/");
        assert_eq!(all[0].due, NaiveDate::from_ymd_opt(2026, 12, 11));
        assert_eq!(
            all[2].raw,
            "- [ ] Pay rent 📅 2026-12-10 [remind:: 2026-12-09 09:00]"
        );
        // The global filter.
        let cfg = TasksConfig {
            global_filter: "#ox".into(),
            ..Default::default()
        };
        assert_eq!(list(&idx, &cfg).len(), 1);
    }

    #[test]
    fn reminders_relative_to_the_tasks_date_come_at_their_time() {
        let idx = index(&[(
            "Home.md",
            "- [ ] Renew passport 📅 2026-12-20 [remind:: due-2d]\n\
             - [ ] Pack [scheduled:: 2026-12-10]  [remind:: scheduled-1d 18:00]\n\
             - [ ] No due date [remind:: due-1d]\n\
             - [ ] Pay 📅 2026-12-20 [remind:: 2026-12-19 09:00]\n",
        )]);
        let all = list(&idx, &TasksConfig::default());
        let short: Vec<(&str, Option<&str>, &str)> = all
            .iter()
            .map(|r| (r.remind.as_str(), r.rule.as_deref(), r.description.as_str()))
            .collect();
        assert_eq!(
            short,
            vec![
                ("2026-12-09 18:00", Some("scheduled-1d 18:00"), "Pack"),
                ("2026-12-18", Some("due-2d"), "Renew passport"),
                ("2026-12-19 09:00", None, "Pay"),
            ]
        );
    }
}
