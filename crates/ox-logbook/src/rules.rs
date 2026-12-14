//! The gate's rules: each has a stable code, a short name and a severity. Every problem the
//! Logbook reports names its rule, so the editor, `ox validate`, `ox-gate` and the Git panel all
//! say the same thing. `docs/format-spec.md` has a line for each.

use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warning,
    Error,
}

/// A rule of the gate. The code is what tools match on; the name is for people.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    // YAML and the frontmatter (OX-148).
    YamlSyntax,
    YamlAnchor,
    YamlTag,
    YamlDocuments,
    YamlTimestamp,
    YamlDuplicateKey,
    YamlNumber,
    FrontmatterMapping,
    NotCanonical,
    // Records (OX-145, OX-146).
    IdFormat,
    IdDuplicate,
    KindUnknown,
    Schema,
    RecordedBy,
    IdPrefix,
    ReferenceUnresolved,
    ReferenceKind,
    LinkFolder,
    LinkDangling,
    // Entities (OX-149, OX-150).
    IdentityHash,
    IdentityDuplicate,
    LockedKey,
    RelationUnknown,
    // Entries (OX-151 to OX-153).
    Status,
    SealedChanged,
    Date,
    Subjects,
    Produces,
    Supersedes,
    Results,
    ResultsTable,
    SealedDeleted,
    // The logbook's own files (OX-145, OX-146).
    SchemaChanged,
    SchemaInvalid,
    ConfigInvalid,
    TimestampChanged,
    // Blobs (OX-162).
    BlobMissing,
    BlobHash,
    // Sharing through Git (OX-163, OX-164).
    UnsignedCommit,
    TimestampMissing,
    TimestampInvalid,
}

impl Rule {
    pub const ALL: &'static [Rule] = &[
        Rule::YamlSyntax,
        Rule::YamlAnchor,
        Rule::YamlTag,
        Rule::YamlDocuments,
        Rule::YamlTimestamp,
        Rule::YamlDuplicateKey,
        Rule::YamlNumber,
        Rule::FrontmatterMapping,
        Rule::NotCanonical,
        Rule::IdFormat,
        Rule::IdDuplicate,
        Rule::KindUnknown,
        Rule::Schema,
        Rule::RecordedBy,
        Rule::IdPrefix,
        Rule::ReferenceUnresolved,
        Rule::ReferenceKind,
        Rule::LinkFolder,
        Rule::LinkDangling,
        Rule::IdentityHash,
        Rule::IdentityDuplicate,
        Rule::LockedKey,
        Rule::RelationUnknown,
        Rule::Status,
        Rule::SealedChanged,
        Rule::Date,
        Rule::Subjects,
        Rule::Produces,
        Rule::Supersedes,
        Rule::Results,
        Rule::ResultsTable,
        Rule::SealedDeleted,
        Rule::SchemaChanged,
        Rule::SchemaInvalid,
        Rule::ConfigInvalid,
        Rule::TimestampChanged,
        Rule::BlobMissing,
        Rule::BlobHash,
        Rule::UnsignedCommit,
        Rule::TimestampMissing,
        Rule::TimestampInvalid,
    ];

    /// The stable code, `LB` and three digits: 1xx YAML, 2xx records, 3xx entities, 4xx
    /// entries, 5xx the logbook's own files, 6xx blobs, 7xx sharing.
    pub fn code(self) -> &'static str {
        match self {
            Rule::YamlSyntax => "LB101",
            Rule::YamlAnchor => "LB102",
            Rule::YamlTag => "LB103",
            Rule::YamlDocuments => "LB104",
            Rule::YamlTimestamp => "LB105",
            Rule::YamlDuplicateKey => "LB106",
            Rule::YamlNumber => "LB107",
            Rule::FrontmatterMapping => "LB108",
            Rule::NotCanonical => "LB109",
            Rule::IdFormat => "LB201",
            Rule::IdDuplicate => "LB202",
            Rule::KindUnknown => "LB203",
            Rule::Schema => "LB204",
            Rule::RecordedBy => "LB205",
            Rule::IdPrefix => "LB206",
            Rule::ReferenceUnresolved => "LB207",
            Rule::ReferenceKind => "LB208",
            Rule::LinkFolder => "LB209",
            Rule::LinkDangling => "LB210",
            Rule::IdentityHash => "LB301",
            Rule::IdentityDuplicate => "LB302",
            Rule::LockedKey => "LB303",
            Rule::RelationUnknown => "LB304",
            Rule::Status => "LB401",
            Rule::SealedChanged => "LB402",
            Rule::Date => "LB403",
            Rule::Subjects => "LB404",
            Rule::Produces => "LB405",
            Rule::Supersedes => "LB406",
            Rule::Results => "LB407",
            Rule::ResultsTable => "LB408",
            Rule::SealedDeleted => "LB409",
            Rule::SchemaChanged => "LB501",
            Rule::SchemaInvalid => "LB502",
            Rule::ConfigInvalid => "LB503",
            Rule::TimestampChanged => "LB504",
            Rule::BlobMissing => "LB601",
            Rule::BlobHash => "LB602",
            Rule::UnsignedCommit => "LB701",
            Rule::TimestampMissing => "LB702",
            Rule::TimestampInvalid => "LB703",
        }
    }

    /// A short name, for people and for `--json` output beside the code.
    pub fn name(self) -> &'static str {
        match self {
            Rule::YamlSyntax => "yaml-syntax",
            Rule::YamlAnchor => "yaml-anchor",
            Rule::YamlTag => "yaml-tag",
            Rule::YamlDocuments => "yaml-documents",
            Rule::YamlTimestamp => "yaml-timestamp",
            Rule::YamlDuplicateKey => "yaml-duplicate-key",
            Rule::YamlNumber => "yaml-number",
            Rule::FrontmatterMapping => "frontmatter-mapping",
            Rule::NotCanonical => "not-canonical",
            Rule::IdFormat => "id-format",
            Rule::IdDuplicate => "id-duplicate",
            Rule::KindUnknown => "kind-unknown",
            Rule::Schema => "schema",
            Rule::RecordedBy => "recorded-by",
            Rule::IdPrefix => "id-prefix",
            Rule::ReferenceUnresolved => "reference-unresolved",
            Rule::ReferenceKind => "reference-kind",
            Rule::LinkFolder => "link-folder",
            Rule::LinkDangling => "link-dangling",
            Rule::IdentityHash => "identity-hash",
            Rule::IdentityDuplicate => "identity-duplicate",
            Rule::LockedKey => "locked-key",
            Rule::RelationUnknown => "relation-unknown",
            Rule::Status => "status",
            Rule::SealedChanged => "sealed-changed",
            Rule::Date => "date",
            Rule::Subjects => "subjects",
            Rule::Produces => "produces",
            Rule::Supersedes => "supersedes",
            Rule::Results => "results",
            Rule::ResultsTable => "results-table",
            Rule::SealedDeleted => "sealed-deleted",
            Rule::SchemaChanged => "schema-changed",
            Rule::SchemaInvalid => "schema-invalid",
            Rule::ConfigInvalid => "config-invalid",
            Rule::TimestampChanged => "timestamp-changed",
            Rule::BlobMissing => "blob-missing",
            Rule::BlobHash => "blob-hash",
            Rule::UnsignedCommit => "unsigned-commit",
            Rule::TimestampMissing => "timestamp-missing",
            Rule::TimestampInvalid => "timestamp-invalid",
        }
    }

    /// How serious a breach is when nothing about the record makes it worse. A link with a
    /// folder is a warning in a draft and an error in a sealed entry (see `gate`).
    pub fn severity(self) -> Severity {
        match self {
            Rule::NotCanonical
            | Rule::LinkFolder
            | Rule::LinkDangling
            | Rule::UnsignedCommit
            | Rule::TimestampMissing => Severity::Warning,
            _ => Severity::Error,
        }
    }

    pub fn from_code(code: &str) -> Option<Rule> {
        Rule::ALL.iter().copied().find(|r| r.code() == code)
    }
}

impl Serialize for Rule {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

/// One problem with a file: the rule, a message, and where (0-based line and column in the
/// file, when known; `pointer` is a JSON pointer into the frontmatter).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub rule: Rule,
    pub name: &'static str,
    pub severity: Severity,
    pub path: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<String>,
}

impl Problem {
    pub fn new(rule: Rule, path: &str, message: impl Into<String>) -> Problem {
        Problem {
            rule,
            name: rule.name(),
            severity: rule.severity(),
            path: path.to_string(),
            message: message.into(),
            line: None,
            column: None,
            pointer: None,
        }
    }

    pub fn at(mut self, line: usize, column: usize) -> Problem {
        self.line = Some(line);
        self.column = Some(column);
        self
    }

    pub fn pointer(mut self, p: impl Into<String>) -> Problem {
        self.pointer = Some(p.into());
        self
    }

    pub fn severity(mut self, s: Severity) -> Problem {
        self.severity = s;
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.path)?;
        if let Some(l) = self.line {
            write!(f, ":{}", l + 1)?;
        }
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(
            f,
            ": {sev} {} {}: {}",
            self.rule.code(),
            self.name,
            self.message
        )
    }
}

/// How many errors and warnings, in a line: "2 errors, 1 warning", or "no problems".
pub fn summary(problems: &[Problem]) -> String {
    let errors = problems.iter().filter(|p| p.is_error()).count();
    let warnings = problems.len() - errors;
    let n = |k: usize, one: &str| match k {
        1 => format!("1 {one}"),
        k => format!("{k} {one}s"),
    };
    match (errors, warnings) {
        (0, 0) => "no problems".to_string(),
        (e, 0) => n(e, "error"),
        (0, w) => n(w, "warning"),
        (e, w) => format!("{}, {}", n(e, "error"), n(w, "warning")),
    }
}

/// Problems as `ox-gate` and `ox` give them with `--json`.
pub fn to_json(problems: &[Problem]) -> serde_json::Value {
    let errors = problems.iter().filter(|p| p.is_error()).count();
    serde_json::json!({
        "problems": problems,
        "errors": errors,
        "warnings": problems.len() - errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ox_148_every_rule_has_a_unique_code_and_name() {
        let codes: HashSet<_> = Rule::ALL.iter().map(|r| r.code()).collect();
        let names: HashSet<_> = Rule::ALL.iter().map(|r| r.name()).collect();
        assert_eq!(codes.len(), Rule::ALL.len());
        assert_eq!(names.len(), Rule::ALL.len());
        for r in Rule::ALL {
            assert_eq!(Rule::from_code(r.code()), Some(*r));
            assert!(r.code().starts_with("LB") && r.code().len() == 5);
        }
    }

    #[test]
    fn ox_148_a_problem_prints_its_place_code_and_message() {
        let p = Problem::new(Rule::YamlAnchor, "a.md", "anchors are not allowed").at(2, 4);
        assert_eq!(
            p.to_string(),
            "a.md:3: error LB102 yaml-anchor: anchors are not allowed"
        );
        let j = serde_json::to_value(&p).unwrap();
        assert_eq!(j["rule"], "LB102");
        assert_eq!(j["name"], "yaml-anchor");
        assert_eq!(j["severity"], "error");
    }
}
