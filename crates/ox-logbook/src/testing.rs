//! Fixtures for tests: an invented `biologics` logbook. No sequence, name or value here comes
//! from a real lab.

use crate::gate::format;
use crate::kinds;
use crate::{Logbook, config, packs};
use std::path::PathBuf;

pub const VHH1: &str = "VHH-01JDA000000000000000000001";
pub const PROT1: &str = "PROT-01JDA000000000000000000002";
pub const EXPR: &str = "EXP-01JDA000000000000000000003";
pub const LOT1: &str = "LOT-01JDA000000000000000000004";
pub const BLI: &str = "EXP-01JDA000000000000000000005";
pub const VHH2: &str = "VHH-01JDA000000000000000000006";
pub const BLI2: &str = "EXP-01JDA000000000000000000007";
pub const BLI3: &str = "EXP-01JDA000000000000000000008";

pub fn lb() -> Logbook {
    let files = packs::init_files(&["biologics"]).unwrap();
    Logbook::from_files(
        PathBuf::from("/logbook"),
        config::TEMPLATE,
        files
            .iter()
            .filter(|(p, _)| p.starts_with(kinds::SCHEMAS))
            .map(|(p, t)| (p.as_str(), t.as_str())),
    )
}

/// A record, written as the Logbook writes it.
pub fn rec(lb: &Logbook, path: &str, yaml: &str) -> String {
    format(lb, path, &format!("---\n{yaml}---\n# Notes\n")).unwrap()
}

pub const ANA: &str = "recorded_by: {type: human, user: ana}\n";

pub fn vhh1(lb: &Logbook) -> (String, String) {
    let y = format!(
        "id: {VHH1}\nkind: vhh@1\nlabel: clone A1\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: QVQLVESGGGLVQAGG}}\n"
    );
    ("vhh/a1.md".into(), rec(lb, "vhh/a1.md", &y))
}

pub fn world(lb: &Logbook) -> Vec<(String, String)> {
    vec![
        vhh1(lb),
        (
            "protocols/plate.md".into(),
            rec(
                lb,
                "protocols/plate.md",
                &format!(
                    "id: {PROT1}\nkind: protocol@1\n{ANA}identity: {{title: Plate reader protocol, version: \"1\"}}\n"
                ),
            ),
        ),
        (
            "entries/expression.md".into(),
            rec(
                lb,
                "entries/expression.md",
                &format!(
                    "id: {EXPR}\nkind: expression@1\nstatus: sealed\ndate: \"2026-11-18T09:00:00+01:00\"\n{ANA}protocol: {PROT1}\nsubjects:\n  - {{ref: {VHH1}, role: construct}}\nresults:\n  - {{subject: {VHH1}, measure: titer, value: 12.5, unit: mg/L}}\nproduces: [{LOT1}]\n"
                ),
            ),
        ),
        (
            "lots/b1.md".into(),
            rec(
                lb,
                "lots/b1.md",
                &format!(
                    "id: {LOT1}\nkind: lot@1\n{ANA}identity: {{batch: B1}}\nderived_from:\n  - {{id: {VHH1}, relation: expressed_from}}\nproduced_by: {EXPR}\n"
                ),
            ),
        ),
        (
            "entries/bli.md".into(),
            rec(
                lb,
                "entries/bli.md",
                &format!(
                    "id: {BLI}\nkind: binding_bli@1\nstatus: draft\ndate: \"2026-11-20T14:30:00-05:00\"\n{ANA}subjects:\n  - {{ref: {LOT1}, role: sample}}\nresults:\n  - {{subject: {LOT1}, measure: KD, value: 4.2, unit: nM, qualifier: \"=\"}}\n"
                ),
            ),
        ),
        (
            "protocols/Plate reader protocol.md".into(),
            "# Method\n".into(),
        ),
    ]
}
