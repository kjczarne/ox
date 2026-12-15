use super::*;
use crate::testing::*;
use crate::tree::Tree;

const LOT_B7: &str = "LOT-01JDA000000000000000000009";
const LOT_B8: &str = "LOT-01JDA00000000000000000000A";
const DUP1: &str = "VHH-01JDA00000000000000000000B";
const DUP2: &str = "VHH-01JDA00000000000000000000C";

/// The fixtures' logbook, with two lots named B7 and B8, and two clones that share a name.
fn bench() -> (Logbook, Tree) {
    let lb = lb();
    let mut files = world(&lb);
    for (id, batch, label) in [(LOT_B7, "B7", "B7"), (LOT_B8, "B8", "B8")] {
        let path = format!("lots/{batch}.md");
        let y =
            format!("id: {id}\nkind: lot@1\nlabel: {label}\n{ANA}identity: {{batch: {batch}}}\n");
        files.push((path.clone(), rec(&lb, &path, &y)));
    }
    for (id, aa) in [(DUP1, "QVQLQESGG"), (DUP2, "EVQLVESGG")] {
        let path = format!("vhh/{id}.md");
        let y = format!(
            "id: {id}\nkind: vhh@1\nlabel: twin\n{ANA}identity:\n  chains:\n    - {{role: VHH, aa: {aa}}}\n"
        );
        files.push((path.clone(), rec(&lb, &path, &y)));
    }
    let tree = Tree::build(files, std::iter::empty());
    (lb, tree)
}

fn bli(lb: &Logbook) -> &Kind {
    crate::make::find_kind(lb, "binding_bli").unwrap()
}

fn csv_preview(text: &str, m: &Mapping) -> Preview {
    let (lb, tree) = bench();
    let sheets = read("plate.csv", text.as_bytes()).unwrap();
    preview(&lb, &tree, bli(&lb), &sheets, m)
}

#[test]
fn ox_165_a_plate_export_is_mapped_by_its_names_and_normalised() {
    let export = "Plate reader export,,,,\nRun,2026-11-20,,,\n,,,,\nWell,Sample,KD (nM),kon (1/Ms),Notes\nA1,B7,4.2,1.1e5,\nA2,B8,<0.1,2.0e5,below range\nA3,clone A1,12,,\nA4,,,,\n";
    let p = csv_preview(export, &Mapping::default());
    assert_eq!(p.problems, [], "{p:#?}");
    assert_eq!(
        (p.sheet.as_str(), p.header),
        ("plate", 4),
        "the lines above the table skipped"
    );
    let m = &p.mapping;
    assert_eq!(m.subject.as_deref(), Some("Sample"));
    assert_eq!(m.measures.get("KD").map(String::as_str), Some("KD (nM)"));
    assert_eq!(
        m.measures.get("kon").map(String::as_str),
        Some("kon (1/Ms)")
    );
    assert_eq!(m.columns.get("well").map(String::as_str), Some("Well"));
    assert!(!m.uses("Notes"), "a column of no use is left alone");
    assert_eq!(
        p.samples[1],
        ["B7", "B8", "clone A1"],
        "each column's first values"
    );
    assert_eq!(p.samples[4], ["below range"]);
    assert_eq!(
        p.notes,
        Vec::<String>::new(),
        "1/Ms is 1/(M.s), written another way"
    );
    assert_eq!((p.read, p.empty, p.rows.len()), (4, 1, 5));

    let ids: Vec<(&str, Option<&str>, usize)> = p
        .subjects
        .iter()
        .map(|s| (s.id.as_str(), s.role.as_deref(), s.rows))
        .collect();
    assert_eq!(
        ids,
        [
            (LOT_B7, Some("sample"), 2),
            (LOT_B8, Some("sample"), 2),
            (VHH1, Some("sample"), 1)
        ]
    );

    let rows = p.kept(false);
    let table = p.table(&rows);
    let lines: Vec<&str> = table.lines().collect();
    assert_eq!(lines[0], "subject,measure,value,unit,qualifier,well");
    assert_eq!(lines[1], format!("{LOT_B7},KD,4.2,nM,,A1"));
    assert_eq!(
        lines[3],
        format!("{LOT_B8},KD,0.1,nM,<,A2"),
        "the qualifier taken off the value"
    );
    assert_eq!(lines.len(), 6);
    assert_eq!(
        p.subjects_of(&rows),
        serde_json::json!([
            {"ref": LOT_B7, "role": "sample"},
            {"ref": LOT_B8, "role": "sample"},
            {"ref": VHH1, "role": "sample"}
        ])
    );

    // The table it makes is valid for the kind, as a result table is checked once attached.
    let t = blobs::read_table(bli(&bench().0), table.as_bytes()).unwrap();
    assert_eq!(t.rows.len(), 5);
}

#[test]
fn ox_165_problems_are_named_by_row_and_column_and_can_be_left_out() {
    let export =
        "Well,Sample,KD (nM)\nA1,B7,4.2\nA2,Nobody,3.0\nA3,B8,n/a\nA4,B8,-1\nA5,twin,2\nA6,,7\n";
    let p = csv_preview(export, &Mapping::default());
    let found: Vec<(usize, Option<&str>, bool)> = p
        .problems
        .iter()
        .map(|x| (x.row, x.column.as_deref(), x.whole_row))
        .collect();
    assert_eq!(
        found,
        [
            (3, Some("Sample"), true),
            (4, Some("KD (nM)"), false),
            (5, Some("KD (nM)"), false),
            (6, Some("Sample"), true),
            (7, Some("Sample"), true),
        ],
        "{:#?}",
        p.problems
    );
    let says = |row: usize| {
        p.problems
            .iter()
            .find(|x| x.row == row)
            .unwrap()
            .message
            .as_str()
    };
    assert!(says(3).contains("is called `Nobody`"), "{}", says(3));
    assert_eq!(says(4), "`n/a` is not a number");
    assert!(says(5).contains("at least 0"), "{}", says(5));
    assert!(
        says(6).contains(DUP1) && says(6).contains(DUP2),
        "{}",
        says(6)
    );
    assert_eq!(says(7), "values without a subject");

    assert_eq!(p.blocking(false).len(), 5);
    assert_eq!(
        p.blocking(true).len(),
        0,
        "row problems stop nothing once their rows are left out"
    );
    let kept = p.kept(true);
    assert_eq!(kept.iter().map(|n| n.row).collect::<Vec<_>>(), [2]);
    assert_eq!(
        p.subjects_of(&kept),
        serde_json::json!([{"ref": LOT_B7, "role": "sample"}])
    );
}

#[test]
fn ox_165_the_mapping_is_checked_before_any_row() {
    let (lb, tree) = bench();
    let sheets = read("plate.csv", b"Sample,KD (nM)\nB7,4\n").unwrap();
    let note = crate::make::find_kind(&lb, "note").unwrap();
    let p = preview(&lb, &tree, note, &sheets, &Mapping::default());
    assert_eq!(p.problems.len(), 1);
    assert!(
        p.problems[0].message.contains("no result table"),
        "{:?}",
        p.problems
    );

    let m = Mapping {
        subject: Some("Clone".into()),
        role: Some("bystander".into()),
        measures: BTreeMap::from([("Tm".into(), "KD (nM)".into())]),
        columns: BTreeMap::from([("plate".into(), "Sample".into())]),
        ..Mapping::default()
    };
    let p = preview(&lb, &tree, bli(&lb), &sheets, &m);
    let said: Vec<&str> = p.problems.iter().map(|x| x.message.as_str()).collect();
    assert!(p.problems.iter().all(|x| x.row == 0), "{said:?}");
    for want in [
        "the subject: no column `Clone` in row 1 of plate",
        "`Tm` is not a measure of `binding_bli@1`",
        "`plate` is not a column of `binding_bli@1`'s result table",
        "`bystander` is not a role here: sample, reference, ligand, control",
    ] {
        assert!(said.contains(&want), "{want}: {said:?}");
    }
    assert!(p.rows.is_empty(), "no row is read under a broken mapping");
    assert_eq!(
        p.blocking(true).len(),
        4,
        "and leaving rows out does not help"
    );

    let p = preview(
        &lb,
        &tree,
        bli(&lb),
        &read("x.csv", b"Well,Reading\nA1,4\n").unwrap(),
        &Mapping::default(),
    );
    let said: Vec<&str> = p.problems.iter().map(|x| x.message.as_str()).collect();
    assert!(
        said.iter()
            .any(|s| s.starts_with("no column is the subject")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|s| s.starts_with("no column is a measure")),
        "{said:?}"
    );
}

#[test]
fn ox_165_a_mapping_given_wins_and_ignore_keeps_a_column_unused() {
    let export = "Sample ID,Result,Pos,Well\nB7,4.2,A1,X\n";
    let m = Mapping {
        subject: Some("Sample ID".into()),
        measures: BTreeMap::from([("KD".into(), "Result".into())]),
        columns: BTreeMap::from([("well".into(), "Pos".into())]),
        ignore: vec!["Well".into()],
        ..Mapping::default()
    };
    let p = csv_preview(export, &m);
    assert_eq!(p.problems, []);
    assert_eq!(
        p.rows[0].values.get("well"),
        Some(&Value::String("A1".into()))
    );
    // Without the mapping, the names say nothing of Result and Pos.
    let p = csv_preview(export, &Mapping::default());
    assert!(
        p.problems
            .iter()
            .any(|x| x.message.starts_with("no column is a measure"))
    );
    // A unit in a column's name unlike the measure's is pointed out.
    let p = csv_preview("Sample,KD (M)\nB7,4e-9\n", &Mapping::default());
    assert_eq!(p.notes.len(), 1);
    assert!(p.notes[0].contains("gives its unit as M"), "{:?}", p.notes);
}

#[test]
fn ox_165_roles_by_column_and_semicolons_with_decimal_commas() {
    let export = "Sample;Role;KD (nM)\nB7;sample;4,2\nB8;Reference;5,0\nB8;sample;6\n";
    let p = csv_preview(export, &Mapping::default());
    assert_eq!(p.problems, [], "{:#?}", p.problems);
    assert_eq!(p.mapping.role_column.as_deref(), Some("Role"));
    assert_eq!(p.rows[0].values.get("value"), Some(&serde_json::json!(4.2)));
    let rows = p.kept(false);
    assert_eq!(
        p.subjects_of(&rows),
        serde_json::json!([
            {"ref": LOT_B7, "role": "sample"},
            {"ref": LOT_B8, "role": "reference"},
            {"ref": LOT_B8, "role": "sample"}
        ]),
        "a subject once a role"
    );
    // By ID, and a record that is no subject of the kind.
    let p = csv_preview(
        &format!("Sample,KD (nM)\n{LOT_B7},1\n{PROT1},2\n"),
        &Mapping::default(),
    );
    assert_eq!(p.rows.len(), 1);
    assert!(
        p.problems[0].message.contains("is a protocol@1"),
        "{:?}",
        p.problems
    );
}

#[cfg(feature = "xlsx")]
/// A workbook as XLSX writes one, with its cells inline: each sheet a name and rows of cells
/// (a number, or text).
fn xlsx(sheets: &[(&str, &[&[&str]])]) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut put = |name: &str, text: String| {
        z.start_file(name, o).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    };
    let overrides: String = (1..=sheets.len())
        .map(|i| format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#))
        .collect();
    put(
        "[Content_Types].xml",
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>{overrides}</Types>"#
        ),
    );
    put("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into());
    let list: String = sheets
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            format!(
                r#"<sheet name="{name}" sheetId="{n}" r:id="rId{n}"/>"#,
                n = i + 1
            )
        })
        .collect();
    put(
        "xl/workbook.xml",
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{list}</sheets></workbook>"#
        ),
    );
    let rels: String = (1..=sheets.len())
        .map(|i| format!(r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#))
        .collect();
    put(
        "xl/_rels/workbook.xml.rels",
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
        ),
    );
    for (i, (_, rows)) in sheets.iter().enumerate() {
        let mut data = String::new();
        for (r, row) in rows.iter().enumerate() {
            data.push_str(&format!(r#"<row r="{}">"#, r + 1));
            for (c, v) in row.iter().enumerate() {
                if v.is_empty() {
                    continue;
                }
                let at = format!("{}{}", (b'A' + c as u8) as char, r + 1);
                if v.parse::<f64>().is_ok() {
                    data.push_str(&format!(r#"<c r="{at}"><v>{v}</v></c>"#));
                } else {
                    data.push_str(&format!(
                        r#"<c r="{at}" t="inlineStr"><is><t>{v}</t></is></c>"#
                    ));
                }
            }
            data.push_str("</row>");
        }
        put(
            &format!("xl/worksheets/sheet{}.xml", i + 1),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{data}</sheetData></worksheet>"#
            ),
        );
    }
    z.finish().unwrap().into_inner()
}

#[cfg(feature = "xlsx")]
#[test]
fn ox_165_a_spreadsheet_is_read_by_its_sheets() {
    let book = xlsx(&[
        ("Summary", &[&["Instrument", "BLI-8"]]),
        (
            "Results",
            &[
                &["Kinetics run"],
                &[],
                &["Well", "Sample", "KD (nM)"],
                &["B2", "B7", "3"],
                &["B3", "B8", "0.25"],
            ],
        ),
    ]);
    let sheets = read("run.xlsx", &book).unwrap();
    assert_eq!(
        sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["Summary", "Results"]
    );
    assert_eq!(sheets[1].rows[0], (1, vec!["Kinetics run".to_string()]));
    let (lb, tree) = bench();
    // The first sheet with a table is "Summary": the sheet is named, and its rows keep the
    // numbers the spreadsheet shows.
    let m = Mapping {
        sheet: Some("Results".into()),
        ..Mapping::default()
    };
    let p = preview(&lb, &tree, bli(&lb), &sheets, &m);
    assert_eq!(p.problems, [], "{:#?}", p.problems);
    assert_eq!(p.header, 3);
    assert_eq!(p.rows.iter().map(|n| n.row).collect::<Vec<_>>(), [4, 5]);
    let table = p.table(&p.kept(false));
    assert!(table.contains(&format!("{LOT_B7},KD,3,nM,B2")), "{table}");
    assert!(
        table.contains(&format!("{LOT_B8},KD,0.25,nM,B3")),
        "{table}"
    );
    let p = preview(
        &lb,
        &tree,
        bli(&lb),
        &sheets,
        &Mapping {
            sheet: Some("Plate 9".into()),
            ..Mapping::default()
        },
    );
    assert_eq!(p.problems[0].message, "the file has no sheet `Plate 9`");
}

#[test]
fn ox_165_a_file_that_is_no_text_or_spreadsheet_is_refused() {
    assert!(
        read("plate.csv", &[0xff, 0xfe, 0x00])
            .unwrap_err()
            .contains("not UTF-8")
    );
    #[cfg(feature = "xlsx")]
    assert!(
        read("plate.xlsx", b"not a zip")
            .unwrap_err()
            .contains("not a spreadsheet")
    );
    #[cfg(not(feature = "xlsx"))]
    assert!(
        read("plate.xlsx", b"PK")
            .unwrap_err()
            .contains("reads CSV only")
    );
    // Tabs, and a byte-order mark.
    let s = read("plate.txt", "\u{feff}Sample\tKD (nM)\nB7\t1\n".as_bytes()).unwrap();
    assert_eq!(s[0].rows[0].1, ["Sample", "KD (nM)"]);
}
