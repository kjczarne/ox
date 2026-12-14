//! Starter packs (OX-147, Hydrox's FR-3): kind files that `ox logbook init --pack <name>` and
//! `logbook:init` copy into a new logbook's `.logbook/schemas/`. Once copied they are the
//! logbook's own, to change as any kind file is: by adding a version. Their content is invented,
//! as every example and test in Ox is.

use crate::config;

/// A starter pack: its kind files, by path under `.logbook/schemas/`.
pub struct Pack {
    pub name: &'static str,
    pub description: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

macro_rules! kind {
    ($pack:literal, $path:literal) => {
        ($path, include_str!(concat!("../packs/", $pack, "/", $path)))
    };
}

/// Every starter pack.
pub const PACKS: &[Pack] = &[
    Pack {
        name: "biologics",
        description: "Antibodies and VHHs, antigens, lots, cell lines and protocols; expression, purification, size-exclusion QC, binding by BLI and stability by DSF.",
        files: &[
            kind!("biologics", "entity/vhh/1.yaml"),
            kind!("biologics", "entity/antibody/1.yaml"),
            kind!("biologics", "entity/antigen/1.yaml"),
            kind!("biologics", "entity/lot/1.yaml"),
            kind!("biologics", "entity/cell_line/1.yaml"),
            kind!("biologics", "entity/protocol/1.yaml"),
            kind!("biologics", "entry/expression/1.yaml"),
            kind!("biologics", "entry/purification/1.yaml"),
            kind!("biologics", "entry/qc_sec/1.yaml"),
            kind!("biologics", "entry/binding_bli/1.yaml"),
            kind!("biologics", "entry/stability_dsf/1.yaml"),
            kind!("biologics", "entry/note/1.yaml"),
        ],
    },
    Pack {
        name: "ml",
        description: "Models and datasets; training runs and evaluations.",
        files: &[
            kind!("ml", "entity/ml_model/1.yaml"),
            kind!("ml", "entity/dataset/1.yaml"),
            kind!("ml", "entry/training_run/1.yaml"),
            kind!("ml", "entry/evaluation/1.yaml"),
            kind!("ml", "entry/note/1.yaml"),
        ],
    },
];

/// The pack called `name`.
pub fn get(name: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.name == name)
}

/// What ignoring the blob store looks like, in `.logbook/.gitignore`.
pub const GITIGNORE: &str =
    "# The blob store holds files by hash, outside Git (see the Logbook's guide).\nblobs/\n";

/// The files that make a folder a logbook, by path under the folder: the config, the
/// `.gitignore` for the blob store, and the packs' kind files. Unknown packs are an error.
pub fn init_files(packs: &[&str]) -> Result<Vec<(String, String)>, String> {
    let mut out = vec![
        (config::FILE.to_string(), config::TEMPLATE.to_string()),
        (format!("{}/.gitignore", config::DIR), GITIGNORE.to_string()),
    ];
    for name in packs {
        let pack = get(name).ok_or_else(|| {
            let names: Vec<&str> = PACKS.iter().map(|p| p.name).collect();
            format!(
                "there is no starter pack `{name}`; there is {}",
                names.join(", ")
            )
        })?;
        for (path, text) in pack.files {
            let p = format!("{}/{path}", crate::kinds::SCHEMAS);
            if !out.iter().any(|(q, _)| *q == p) {
                out.push((p, text.to_string()));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::kinds::{Kinds, RecordType};

    fn load(packs: &[&str]) -> Kinds {
        let files = init_files(packs).unwrap();
        let (k, p) = Kinds::from_files(
            files.iter().map(|(a, b)| (a.as_str(), b.as_str())),
            &Config::default(),
        );
        assert!(p.is_empty(), "{packs:?}: {p:#?}");
        k
    }

    #[test]
    fn ox_147_biologics_has_the_kinds_hydrox_named() {
        let k = load(&["biologics"]);
        for n in ["vhh", "antibody", "antigen", "lot", "cell_line", "protocol"] {
            assert_eq!(k.record_type(n), Some(RecordType::Entity), "{n}");
        }
        for n in [
            "expression",
            "purification",
            "qc_sec",
            "binding_bli",
            "stability_dsf",
            "note",
        ] {
            assert_eq!(k.record_type(n), Some(RecordType::Entry), "{n}");
        }
        assert_eq!(
            k.get("binding_bli@1")
                .unwrap()
                .row_columns()
                .unwrap()
                .0
                .len(),
            7
        );
        assert_eq!(k.get("note@1").unwrap().subjects.min, 0);
    }

    #[test]
    fn ox_147_ml_and_both_packs_load_cleanly() {
        let k = load(&["ml"]);
        assert_eq!(k.iter().count(), 5);
        assert_eq!(k.get("training_run@1").unwrap().produces, ["ml_model"]);
        let both = load(&["biologics", "ml"]);
        assert_eq!(both.iter().count(), 16, "`note` is shared");
        assert!(
            init_files(&["chemistry"])
                .unwrap_err()
                .contains("biologics, ml")
        );
    }

    #[test]
    fn ox_147_a_bare_logbook_has_its_config_and_ignores_blobs() {
        let files = init_files(&[]).unwrap();
        let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, [".logbook/config.toml", ".logbook/.gitignore"]);
        assert!(Config::parse(&files[0].1).is_ok());
    }

    #[test]
    fn ox_148_pack_files_load_strictly() {
        for p in PACKS {
            for (path, text) in p.files {
                crate::yaml::load(text).unwrap_or_else(|e| panic!("{}/{path}: {e}", p.name));
            }
        }
    }
}
