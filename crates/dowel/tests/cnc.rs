//! CNC programs against ready ones for the same Bazis model (local `reference/cnc`; skipped without it): the same files, byte
//! for byte; in DXF — the same geometry on the same layers, the files themselves are of different versions.

use std::collections::BTreeMap;
use std::path::Path;

use dowel::cnc::{FORMATS, save};
use dowel::job::Job;

/// Entities of a DXF: kind, layer, coordinates to a thousandth.
fn drawing(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let pairs: Vec<(&str, &str)> = lines.chunks(2).filter(|p| p.len() == 2).map(|p| (p[0], p[1])).collect();
    let start = pairs.iter().position(|p| *p == ("2", "ENTITIES")).unwrap();
    let mut entities: Vec<Vec<(&str, &str)>> = Vec::new();
    for &(code, value) in pairs[start + 1..].iter().take_while(|p| **p != ("0", "ENDSEC")) {
        match (code, value) {
            // Points of an old polyline follow it as entities; the new one holds them itself.
            ("0", "VERTEX" | "SEQEND") => {}
            ("0", _) => entities.push(vec![(code, value)]),
            _ => entities.last_mut().unwrap().push((code, value)),
        }
    }
    let mut out: Vec<String> = entities
        .iter()
        .map(|e| {
            let get = |c: &str| e.iter().find(|(k, _)| *k == c).map_or("", |p| p.1);
            let num = |v: &str| (v.parse::<f64>().unwrap() * 1e3).round() / 1e3 + 0.0;
            let all = |c: &str| e.iter().filter(|(k, _)| *k == c).map(|p| num(p.1)).collect::<Vec<_>>();
            let kind = e[0].1.trim_start_matches("LW").trim_start_matches('M');
            let (xs, ys) = (all("10"), all("20"));
            let mut points: Vec<(f64, f64)> = xs.into_iter().zip(ys).collect();
            match kind {
                "POLYLINE" => {
                    // An old polyline starts with a point of zeros that is not on it, the new one repeats its points.
                    if e[0].1 == "POLYLINE" {
                        points.remove(0);
                    }
                }
                "LINE" => points.push((num(get("11")), num(get("21")))),
                "CIRCLE" => points.push((num(get("40")), 0.0)),
                "TEXT" => return format!("TEXT {} {} {points:?}", get("8"), get("1")),
                k => panic!("{k}"),
            }
            if kind != "CIRCLE" {
                points.sort_by(|a, b| a.partial_cmp(b).unwrap());
                points.dedup();
            }
            format!("{kind} {} {points:?}", get("8"))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn programs_match_the_reference() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/cnc");
    let reference = root.join("al-11-2");
    if !reference.exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("dowel-cnc-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let job = Job::open(&root.join("al-11/model.b3d")).unwrap();
    save(&job, &FORMATS, false, &dir).unwrap();
    let mut compared = 0;
    let mut differ: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in FORMATS {
        let folder = f.ext.to_uppercase();
        // A format added later has no reference yet.
        if !reference.join(&folder).exists() {
            continue;
        }
        let list = |root: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(root.join(&folder)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        assert_eq!(list(&dir), list(&reference), "{folder}");
        for name in list(&reference) {
            let read = |root: &Path| String::from_utf8(std::fs::read(root.join(&folder).join(&name)).unwrap()).unwrap();
            let (ours, theirs) = (read(&dir), read(&reference));
            let same = if f.ext == "dxf" { drawing(&ours) == drawing(&theirs) } else { ours == theirs };
            if !same {
                differ.entry(folder.clone()).or_default().push(name);
            }
            compared += 1;
        }
    }
    // The list of parts; its last column is ours only.
    let rows = |root: &Path| -> Vec<Vec<String>> {
        let text = std::fs::read_to_string(root.join("parts.csv")).unwrap();
        text.lines().skip(1).map(|l| l.split(';').take(14).map(str::to_string).collect()).filter(|r: &Vec<String>| !r[0].is_empty()).collect()
    };
    let (ours, theirs) = (rows(&dir), rows(&reference));
    assert_eq!(ours.len(), theirs.len());
    for r in theirs {
        // The test runs in English.
        let r: Vec<String> = r.into_iter().map(|c| if c == "\u{434}\u{430}" { "yes".into() } else { c }).collect();
        assert!(ours.contains(&r), "{r:?} is not in ours: {:?}", ours.iter().find(|o| o[0] == r[0]));
    }
    assert!(differ.is_empty(), "{differ:#?}, ours are in {}", dir.display());
    assert_eq!(compared, 7 * 67);
    std::fs::remove_dir_all(&dir).unwrap();
}
