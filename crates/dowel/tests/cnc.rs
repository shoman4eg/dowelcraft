//! CNC programs against ready ones for the same Bazis model (local `reference/cnc/al-11`; skipped without it): the same files
//! with the same operations. Their order may differ: the reference follows the model's internal order.

use std::path::Path;

use dowel::cnc::{FORMATS, save};
use dowel::job::Job;

fn text(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    // HOP is in the Windows encoding.
    String::from_utf8(bytes).unwrap_or_else(|e| encoding_rs::WINDOWS_1251.decode(e.as_bytes()).0.into_owned()).replace("\r\n", "\n")
}

/// Operations of a program, sorted.
fn operations(f: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = match f {
        "mpr" | "fmc" => text.split("\n\n").map(|b| b.trim().to_string()).collect(),
        "cix" => text.split("BEGIN MACRO").flat_map(|b| b.split("END MACRO")).map(|b| b.trim().to_string()).collect(),
        // The operation's sequence number depends on the order.
        "tcn" => text.lines().map(|l| l.split(' ').filter(|w| !w.starts_with("WS=")).collect::<Vec<_>>().join(" ")).collect(),
        "bpp" | "hop" => text.lines().map(str::to_string).collect(),
        "dxf" => {
            // Pairs "code, value"; an entity starts with code 0.
            let lines: Vec<&str> = text.lines().collect();
            let mut entities: Vec<Vec<(&str, &str)>> = Vec::new();
            for pair in lines.chunks(2) {
                if pair[0] == "0" {
                    entities.push(Vec::new());
                }
                entities.last_mut().unwrap().push((pair[0], pair[1]));
            }
            for e in entities.iter_mut().filter(|e| e[0].1 == "LINE") {
                // A line may run either way.
                let at = |code: &str| e.iter().find(|(c, _)| *c == code).unwrap().1;
                if (at("10"), at("20")) > (at("11"), at("21")) {
                    for p in e.iter_mut() {
                        p.0 = match p.0 {
                            "10" => "11",
                            "11" => "10",
                            "20" => "21",
                            "21" => "20",
                            c => c,
                        };
                    }
                }
                e.sort_unstable();
            }
            entities.iter().map(|e| format!("{e:?}")).collect()
        }
        _ => panic!("compare {f}"),
    };
    out.sort();
    out
}

#[test]
fn programs_match_the_reference() {
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/cnc/al-11");
    if !reference.exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("dowel-cnc-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let job = Job::open(&reference.join("model.b3d")).unwrap();
    save(&job, &FORMATS, &dir).unwrap();
    let mut compared = 0;
    for f in FORMATS {
        let folder = f.ext.to_uppercase();
        // A format added later has no reference yet.
        if !reference.join(&folder).exists() {
            continue;
        }
        let list = |root: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(root.join(&folder)).unwrap().map(|e| e.unwrap().file_name()).collect();
            names.sort();
            names
        };
        assert_eq!(list(&dir), list(&reference), "{folder}");
        for name in list(&reference) {
            let read = |root: &Path| operations(f.ext, &text(&root.join(&folder).join(&name)));
            let (ours, theirs) = (read(&dir), read(&reference));
            let differ = ours.iter().zip(&theirs).find(|(a, b)| a != b);
            assert!(ours.len() == theirs.len() && differ.is_none(), "{folder} {name:?}: {} and {} operations, {differ:#?}", ours.len(), theirs.len());
            compared += 1;
        }
    }
    assert_eq!(compared, 7 * 67);
    std::fs::remove_dir_all(&dir).unwrap();
}
