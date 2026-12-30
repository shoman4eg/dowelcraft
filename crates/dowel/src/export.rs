//! Bazis-Mebelshchik model (`.b3d`) from our project: every top-level object (cabinet, corner
//! module, countertop, block, panel) becomes a Bazis block (Type 1005) with slabs (4002) and native drilling carriers (3001).
//! Slab placement is exact (axes → quaternion `Trans`). The header is as in Bazis 23.15 (older-version files
//! open in newer ones). Verified by reading back with our own parser (tests); in real Bazis —
//! by the user: we do not write Bazis's 64-byte tail (probably a signature).

use crate::b3d::{self, File, Node, Value};
use crate::contour::Seg;
use crate::design::{self, Part, Project};
use crate::geom::Frame;
use crate::panel::Texture;

fn leaf(name: &str, value: Value) -> Node {
    Node { name: name.into(), value, children: Vec::new() }
}

fn obj(name: &str, children: Vec<Node>) -> Node {
    Node { name: name.into(), value: Value::Obj, children }
}

fn s(name: &str, v: &str) -> Node {
    leaf(name, Value::Str(v.into()))
}

fn f(name: &str, v: f64) -> Node {
    leaf(name, Value::F64(v))
}

/// Rotation quaternion with axes `x`, `y`, `z` (matrix columns): Rx, Ry, Rz, Rw.
pub fn quaternion(fr: &Frame) -> [f64; 4] {
    let m = |i: usize, j: usize| [fr.x, fr.y, fr.z][j][i];
    let trace = m(0, 0) + m(1, 1) + m(2, 2);
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(m(2, 1) - m(1, 2)) / s, (m(0, 2) - m(2, 0)) / s, (m(1, 0) - m(0, 1)) / s, 0.25 * s]
    } else if m(0, 0) > m(1, 1) && m(0, 0) > m(2, 2) {
        let s = (1.0 + m(0, 0) - m(1, 1) - m(2, 2)).sqrt() * 2.0;
        [0.25 * s, (m(0, 1) + m(1, 0)) / s, (m(0, 2) + m(2, 0)) / s, (m(2, 1) - m(1, 2)) / s]
    } else if m(1, 1) > m(2, 2) {
        let s = (1.0 + m(1, 1) - m(0, 0) - m(2, 2)).sqrt() * 2.0;
        [(m(0, 1) + m(1, 0)) / s, 0.25 * s, (m(1, 2) + m(2, 1)) / s, (m(0, 2) - m(2, 0)) / s]
    } else {
        let s = (1.0 + m(2, 2) - m(0, 0) - m(1, 1)).sqrt() * 2.0;
        [(m(0, 2) + m(2, 0)) / s, (m(1, 2) + m(2, 1)) / s, 0.25 * s, (m(1, 0) - m(0, 1)) / s]
    };
    // The sign does not matter (q and −q are the same rotation); Bazis writes Rw ≥ 0.
    if q[3] < 0.0 { q.map(|v| -v) } else { q }
}

fn trans(fr: &Frame) -> Node {
    let q = quaternion(fr);
    obj("Trans", vec![f("X", fr.origin[0]), f("Y", fr.origin[1]), f("Z", fr.origin[2]), f("Rx", q[0]), f("Ry", q[1]), f("Rz", q[2]), f("Rw", q[3])])
}

/// Contour as a Bazis blob: u32 n, then segments.
pub fn contour_blob(segs: &[Seg]) -> Vec<u8> {
    let mut out = (segs.len() as u32).to_le_bytes().to_vec();
    let mut kinds = Vec::new();
    for sg in segs {
        match *sg {
            Seg::Line { a, b } => kinds.push((0x10u8, vec![a[0], a[1], b[0], b[1]], None)),
            Seg::Arc { a, b, c, ccw } => kinds.push((0x12, vec![c[0], c[1], a[0], a[1], b[0], b[1]], Some(ccw as u8))),
            Seg::Circle { c, r } => kinds.push((0x11, vec![c[0], c[1], r], None)),
        }
    }
    for (k, vals, tail) in kinds {
        out.push(k);
        vals.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
        out.extend(tail);
    }
    out
}

fn panel_node(p: &Part, id: i32) -> Node {
    let pl = &p.panel;
    let fr = pl.frame.unwrap_or(Frame::IDENTITY);
    let mut c = vec![
        leaf("Type", Value::I32(4002)),
        s("Name", &pl.name),
        s("ArtPos", &pl.pos),
        s("Des", &pl.designation),
        leaf("ID", Value::I32(id)),
        trans(&fr),
        obj("Params", vec![obj("ObjectNotes", Vec::new())]),
        s("Mat", &pl.material),
        f("Thick", pl.thickness),
    ];
    match pl.texture {
        Texture::Horizontal => c.push(leaf("TexDir", Value::U8(1))),
        Texture::Vertical => c.push(leaf("TexDir", Value::U8(2))),
        Texture::Default => {}
    }
    c.push(leaf("Contour", Value::Blob(contour_blob(&pl.segs))));
    let butts = pl
        .edges
        .iter()
        .map(|e| {
            let mut b = vec![s("Mat", &e.material), f("Thick", e.thickness)];
            if e.width > 0.0 {
                b.push(f("Width", e.width));
            }
            b.extend([
                leaf("Elem", if e.segment <= 255 { Value::U8(e.segment as u8) } else { Value::I32(e.segment as i32) }),
                s("Sign", crate::panel::material_name(&e.material)),
                f("Overhung", 0.0),
                f("Allowance", e.allowance),
                leaf("Clip", if e.clip { Value::True } else { Value::False }),
            ]);
            obj("Butt", b)
        })
        .collect();
    c.push(obj("Butts", butts));
    // Grooves as Bazis keeps them (`Cuts/Cut`): a straight trajectory and a rectangular profile, across × through the
    // thickness from the back face — the way `panel::parse` reads them back.
    if !pl.grooves.is_empty() || !pl.millings.is_empty() {
        let millings = pl.millings.iter().map(|m| {
            let mut cut = vec![s("Name", &m.name), s("Sign", ""), leaf("Elem", Value::I32(-1)), f("Thickness", m.depth), leaf("Contour", Value::Blob(contour_blob(&m.profile)))];
            if m.path.is_empty() {
                cut.insert(0, leaf("Type", Value::U8(2)));
                cut.push(leaf("Front", if m.depth < 0.0 { Value::True } else { Value::False }));
            } else {
                cut.push(leaf("Trajectory", Value::Blob(contour_blob(&m.path))));
                cut.push(leaf("Front", Value::True));
            }
            obj("Cut", cut)
        });
        let cuts = pl
            .grooves
            .iter()
            .map(|g| {
                let ([a0, a1], [z0, z1]) = (g.across, g.z);
                let corners = [[a0, z0], [a1, z0], [a1, z1], [a0, z1]];
                let profile: Vec<Seg> = (0..4).map(|i| Seg::Line { a: corners[i], b: corners[(i + 1) % 4] }).collect();
                obj("Cut", vec![
                    s("Name", &g.name),
                    s("Sign", &format!("{}×{}", a1 - a0, z1 - z0)),
                    leaf("Elem", Value::I32(-1)),
                    f("Thickness", 0.0),
                    leaf("Contour", Value::Blob(contour_blob(&profile))),
                    leaf("Trajectory", Value::Blob(contour_blob(&[Seg::Line { a: g.path[0], b: g.path[1] }]))),
                    leaf("Front", Value::True),
                ])
            })
            .chain(millings)
            .collect();
        c.push(obj("Cuts", cuts));
    }
    obj("Obj", c)
}

/// Drilling definitions (`FurnList`): identical holes share one, keyed by direction, diameter, depth and mode.
type Drillings = (Vec<Node>, std::collections::HashMap<[u64; 6], i32>);

/// Hole as Bazis drilling: a definition in `FurnList` and an instance (Type 3001) placed at the hole's start.
fn hole_node(p: &Part, h: &crate::panel::Hole, id: i32, defs: &mut Drillings) -> Node {
    let fr = p.panel.frame.unwrap_or(Frame::IDENTITY);
    // `+ 0.0` turns −0 into 0: equal holes get one key and the same bytes.
    let (o, d) = (fr.apply(h.pos), fr.dir(h.dir).map(|v| v + 0.0));
    // Through (mode 1) when drilled along an axis from a face to the opposite one; Bazis then drills only this panel.
    let span = [p.panel.size.0, p.panel.size.1, p.panel.thickness];
    let through = (0..3).any(|k| {
        let entry = if h.dir[k] > 0.0 { 0.0 } else { span[k] };
        (k == 2 || p.panel.is_rect())
            && (h.dir[k].abs() - 1.0).abs() < 1e-8
            && (0..3).filter(|&axis| axis != k).all(|axis| h.dir[axis].abs() < 1e-8)
            && (h.pos[k] - entry).abs() < 1e-8
            && h.depth >= span[k] - 1e-8
    });
    let mode: u8 = if through { 1 } else { 2 };
    let key = [d[0], d[1], d[2], h.diameter, h.depth, f64::from(mode)].map(f64::to_bits);
    let (list, ids) = defs;
    let fast_id = match ids.get(&key) {
        Some(&known) => known,
        None => {
            // FastID from a hash of the definition: the same drilling gets the same id in every export,
            // so models merged in Bazis do not swap their parameters. Bazis ids are positive 31-bit.
            let hash = key.iter().flat_map(|v| v.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
            let mut fast_id = ((hash ^ (hash >> 32)) & 0x7fff_ffff) as i32;
            while fast_id == 0 || ids.values().any(|&v| v == fast_id) {
                fast_id = fast_id % i32::MAX + 1;
            }
            let hole = obj("Hole", vec![
                f("X", 0.0), f("Y", 0.0), f("Z", 0.0),
                f("DirX", d[0]), f("DirY", d[1]), f("DirZ", d[2]),
                f("Radius", h.diameter / 2.0), f("Depth", h.depth),
                leaf("DrillMode", Value::U8(mode)),
            ]);
            list.push(obj(&format!("F{fast_id}"), vec![
                s("Name", &crate::i18n::t(format!("Drilling Ø{} × {}", h.diameter, h.depth))),
                leaf("FastID", Value::I32(fast_id)),
                leaf("DatumMode", Value::U8(2)),
                f("ParamOffset", 0.0),
                f("MinX", 0.0), f("MinY", 0.0), f("MinZ", 0.0),
                f("MaxX", 0.0), f("MaxY", 0.0), f("MaxZ", 0.0),
                obj("Holes", vec![hole]),
                leaf("RotHoleIndex", Value::I32(-1)),
                leaf("RotEdgeIndex", Value::I32(-1)),
            ]));
            ids.insert(key, fast_id);
            fast_id
        }
    };
    // As Bazis writes a drilling: no mesh, goes to CNC (`BazisFlags` 2), not to the estimate.
    obj("Obj", vec![
        leaf("Type", Value::I32(3001)),
        s("Name", &crate::i18n::t(format!("Hole {id}"))),
        leaf("ID", Value::I32(-1)),
        trans(&Frame { origin: o, ..Frame::IDENTITY }),
        leaf("BazisFlags", Value::U8(2)),
        leaf("FastID", Value::I32(fast_id)),
        leaf("SalonType", Value::U8(0)),
    ])
}

/// Top-level object name for the Bazis block.
fn owner_name(pr: &Project, owner: u32) -> String {
    pr.cabinets.iter().find(|c| c.id == owner).map(|c| c.name.clone())
        .or_else(|| pr.corners.iter().find(|c| c.id == owner).map(|c| c.name.clone()))
        .or_else(|| pr.countertops.iter().find(|c| c.id == owner).map(|c| c.name.clone()))
        .or_else(|| pr.objects.iter().find(|o| o.id() == owner).map(|o| match o {
            design::Object::Block(b) => b.name.clone(),
            design::Object::Panel(p) => p.name.clone(),
            design::Object::Furniture(f) => f.name.clone(),
        }))
        .unwrap_or_else(|| crate::i18n::t(format!("Block {owner}")))
}

/// White 256×256 PNG image — the preview in the file header.
/// shortcut: the preview has no model image; Bazis redraws it on save.
fn blank_png() -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    }
    use std::io::Write;
    let (w, h) = (256u32, 256u32);
    let mut raw = Vec::with_capacity((w * 3 + 1) as usize * h as usize);
    for _ in 0..h {
        raw.push(0);
        raw.extend(std::iter::repeat_n(255u8, (w * 3) as usize));
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw).expect("writing to memory");
    let idat = z.finish().expect("writing to memory");
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Bazis file tree for a project.
pub fn file(pr: &Project) -> Result<File, String> {
    let parts = design::build(pr)?;
    let mut owners: Vec<u32> = Vec::new();
    for p in &parts {
        if !owners.contains(&p.owner) {
            owners.push(p.owner);
        }
    }
    let mut id = 1;
    let mut next = || {
        id += 1;
        id
    };
    let mut drillings = Drillings::default();
    let model: Vec<Node> = owners
        .iter()
        .map(|&owner| {
            let block_id = next();
            let mut objs = Vec::new();
            for p in parts.iter().filter(|p| p.owner == owner) {
                objs.push(panel_node(p, next()));
                for h in &p.panel.holes {
                    objs.push(hole_node(p, h, next(), &mut drillings));
                }
            }
            obj("Obj", vec![
                leaf("Type", Value::I32(1005)),
                s("Name", &owner_name(pr, owner)),
                leaf("ID", Value::I32(block_id)),
                trans(&Frame::IDENTITY),
                obj("Params", vec![obj("ObjectNotes", Vec::new())]),
                f("JointLength", 0.0),
                obj("Objs", objs),
            ])
        })
        .collect();
    let header = obj("Header", vec![
        leaf("Version", Value::U8(15)),
        leaf("Thumbnail", Value::Blob(blank_png())),
        obj("Article", vec![
            s("Name", &pr.name),
            leaf("ID", Value::U8(5)),
            obj("Params", Vec::new()),
            f("LDistance", 0.0),
            f("LDistance.Min", 0.0),
            f("LDistance.Max", 0.0),
            leaf("Furniture", Value::False),
            leaf("FileType", Value::U8(1)),
            obj("ExtraInfo", Vec::new()),
            obj("RotationList", Vec::new()),
        ]),
    ]);
    let document = obj("Document", vec![
        leaf("VersionMajor", Value::U8(23)),
        leaf("VersionMinor", Value::U8(15)),
        obj("FurnList", drillings.0),
        obj("Model", model),
        obj("ModelParams", vec![obj("Params", vec![obj("ObjectNotes", Vec::new())])]),
        obj("Camera", vec![f("AngleX", 20.0), f("AngleY", -20.0)]),
        s("AppVersion", "2024.11.14.0"),
    ]);
    Ok(File { sections: vec![header, document] })
}

/// `.b3d` file for a project.
pub fn b3d(pr: &Project) -> Result<Vec<u8>, String> {
    Ok(b3d::write(&file(pr)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Session;
    use serde_json::json;

    #[test]
    fn quaternion_of_basis_horizontal_panel() {
        // Rotation −90° about X, like a horizontal slab in a Bazis cabinet: Rx = −0.7071, Rw = 0.7071.
        let fr = Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
        let q = quaternion(&fr);
        assert!((q[0] + 0.5f64.sqrt()).abs() < 1e-12 && q[1] == 0.0 && q[2] == 0.0 && (q[3] - 0.5f64.sqrt()).abs() < 1e-12, "{q:?}");
    }

    /// Pockets and shaped milling come back from `.b3d` as they were; mirrored twice a panel is the same.
    #[test]
    fn milling_survives_export_and_mirroring() {
        use crate::panel::Milling;
        let line = |a, b| Seg::Line { a, b };
        let mut s = Session::new(Project::new("Milling"));
        s.execute("material.add", &json!({"name": "Board", "thickness": 16})).unwrap();
        let id = s.execute("panel.add", &json!({"material": "Board", "plane": "front", "size": [500, 300]})).unwrap()["id"].clone();
        let list = vec![
            Milling { name: "K-TOP".into(), path: Vec::new(), profile: vec![line([400.0, 100.0], [460.0, 100.0]), line([460.0, 100.0], [430.0, 140.0]), line([430.0, 140.0], [400.0, 100.0])], depth: -7.0 },
            Milling { name: "R3".into(), path: vec![line([0.0, 0.0], [500.0, 0.0])], profile: vec![line([0.0, 13.0], [0.0, 16.0]), line([0.0, 16.0], [3.0, 16.0]), Seg::Arc { a: [3.0, 16.0], b: [0.0, 13.0], c: [3.0, 13.0], ccw: true }], depth: 0.0 },
        ];
        let millings = |s: &Session| design::build(&s.project).unwrap()[0].panel.millings.clone();
        let Some(crate::design::Object::Panel(p)) = s.project.objects.first_mut() else { panic!("a panel") };
        p.millings = list.clone();
        let back = crate::panel::panels(&b3d::parse(&b3d(&s.project).unwrap()).unwrap());
        assert_eq!((&back.panels[0].millings, back.unread.len()), (&list, 0));
        let mirror = |s: &mut Session| s.execute("object.mirror", &json!({"ids": [id], "axis": "x", "at": 250})).unwrap();
        mirror(&mut s);
        let once = millings(&s);
        assert_eq!(crate::contour::bounds(&once[0].profile), Some(([40.0, 100.0], [100.0, 140.0])));
        // The path runs back now, so what was on its left is on its right.
        assert_eq!((once[1].path[0], crate::contour::bounds(&once[1].profile)), (line([500.0, 0.0], [0.0, 0.0]), Some(([-3.0, 13.0], [0.0, 16.0]))));
        mirror(&mut s);
        assert_eq!(millings(&s), list);
    }

    #[test]
    fn clipped_and_unclipped_edges_survive_export() {
        let mut s = Session::new(Project::new("Edge clipping"));
        s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
        s.execute("edge.add", &json!({"name": "PVC thin", "article": "A", "thickness": 0.4, "width": 19})).unwrap();
        s.execute("edge.add", &json!({"name": "PVC thick", "article": "B", "thickness": 2, "width": 22})).unwrap();
        let id = s.execute("panel.add", &json!({"material": "Chipboard 16", "plane": "vertical", "size": [560, 720]})).unwrap()["id"].clone();
        for (segment, edge, clip, allowance) in [
            (0, "PVC thin", true, 0.0),
            (1, "PVC thick", false, 0.3),
            (2, "PVC thick", true, 0.2),
            (3, "PVC thin", false, 0.0),
        ] {
            s.execute("panel.edge", &json!({"id": id, "segments": [segment], "edge": edge, "clip": clip, "allowance": allowance})).unwrap();
        }
        let parts = design::build(&s.project).unwrap();
        let data = b3d(&s.project).unwrap();
        let parsed = crate::b3d::parse(&data).unwrap();
        let exported = crate::panel::panels(&parsed);
        assert!(exported.skipped.is_empty());
        assert_eq!(exported.panels.len(), 1);
        let source = &parts[0].panel;
        let result = &exported.panels[0];
        assert_eq!(source.edges.len(), 4);
        assert_eq!(result.edges, source.edges);
        assert_eq!(result.size, (560.0, 720.0));
        assert_eq!(result.blank(), source.blank());
        assert_eq!(result.cut_size(), source.cut_size());
        assert_eq!(result.edges.iter().filter(|e| e.clip).count(), 2);
    }

    fn drilling_project() -> Project {
        use crate::panel::Hole;
        let mut s = Session::new(Project::new("Native drilling"));
        s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
        for (plane, position) in [("front", [0, 0, 0]), ("horizontal", [1000, 300, 200])] {
            let id = s.execute("panel.add", &json!({"material": "Chipboard 16", "plane": plane, "size": [240, 180], "position": position})).unwrap()["id"].clone();
            let Some(design::Object::Panel(p)) = s.project.objects.last_mut() else { panic!("expected panel") };
            p.holes = vec![
                Hole { pos: [50.0, 70.0, 16.0], dir: [0.0, 0.0, -1.0], diameter: 8.0, depth: 13.0 },
                Hole { pos: [100.0, 110.0, 0.0], dir: [0.0, 0.0, 1.0], diameter: 5.0, depth: 16.0 },
                Hole { pos: [0.0, 60.0, 8.0], dir: [1.0, 0.0, 0.0], diameter: 4.0, depth: 20.0 },
            ];
            if plane == "horizontal" {
                s.execute("object.rotate", &json!({"ids": [id], "axis": "y", "angle": 30, "center": position})).unwrap();
            }
        }
        s.project
    }

    /// Check the native definition/instance relationship, not only our own round-trip.
    #[test]
    fn holes_export_as_native_fasteners() {
        let project = drilling_project();
        let data = b3d(&project).unwrap();
        let parsed = crate::b3d::parse(&data).unwrap();
        let doc = parsed.section("Document").unwrap();
        let defs = &doc.get("FurnList").unwrap().children;
        assert_eq!(defs.len(), 6);
        let mut ids = std::collections::HashSet::new();
        for def in defs {
            let id = def.int("FastID").unwrap();
            assert!(id > 0 && ids.insert(id));
            assert_eq!(def.name, format!("F{id}"));
            assert_eq!(def.int("DatumMode"), Some(2));
            assert_eq!(def.int("RotHoleIndex"), Some(-1));
            assert_eq!(def.int("RotEdgeIndex"), Some(-1));
            assert!(def.get("TriData").is_none());
            let hs = &def.get("Holes").unwrap().children;
            assert_eq!(hs.len(), 1);
            assert_eq!(hs[0].name, "Hole");
            assert_eq!(hs[0].int("DrillMode"), Some(if hs[0].f64("Depth") == Some(16.0) { 1 } else { 2 }));
        }
        let mut instances = std::collections::HashSet::new();
        for block in &doc.get("Model").unwrap().children {
            let objs = &block.get("Objs").unwrap().children;
            assert_eq!(objs.len(), 4);
            assert_eq!(objs[0].int("Type"), Some(4002));
            for obj in &objs[1..] {
                assert_eq!(obj.int("Type"), Some(3001));
                assert_eq!(obj.int("BazisFlags"), Some(2));
                assert_eq!(obj.int("SalonType"), Some(0));
                assert_eq!(obj.int("ID"), Some(-1));
                assert!(instances.insert(obj.int("FastID").unwrap()));
            }
        }
        assert_eq!(ids, instances);
        assert_eq!(crate::panel::world_holes(&parsed).len(), 6);
        assert!(crate::panel::hardware(&parsed).is_empty(), "drilling carriers are not purchased hardware");
        assert!(crate::panel::world_mesh(&parsed).is_empty(), "drilling carriers have no hardware mesh");
        let restored = crate::panel::panels(&parsed);
        assert_eq!(restored.holes_lost, 0);
        let parts = design::build(&project).unwrap();
        assert_eq!(restored.panels.len(), parts.len());
        let close = |a: f64, b: f64| (a - b).abs() < 1e-8;
        for (a, b) in parts.iter().zip(&restored.panels) {
            assert_eq!(a.panel.holes.len(), b.holes.len());
            for (x, y) in a.panel.holes.iter().zip(&b.holes) {
                assert!(x.pos.iter().zip(y.pos).all(|(&x, y)| close(x, y)));
                assert!(x.dir.iter().zip(y.dir).all(|(&x, y)| close(x, y)));
                assert!(close(x.depth, y.depth) && close(x.diameter, y.diameter));
            }
        }
        assert_eq!(data, b3d(&project).unwrap(), "deterministic export");
    }

    #[test]
    fn through_mode_includes_overlong_axial_holes_without_rounding_blind_depths() {
        use crate::panel::Hole;
        let mut project = drilling_project();
        project.objects.truncate(1);
        let design::Object::Panel(p) = &mut project.objects[0] else { panic!("expected panel") };
        p.holes = [15.8, 15.9, 16.0, 16.1, 20.0].into_iter().enumerate().map(|(i, depth)| Hole {
            pos: [20.0 + i as f64 * 30.0, 70.0, 16.0],
            dir: [0.0, 0.0, -1.0], diameter: 5.0, depth,
        }).collect();
        // Along the panel's length (240): through only from edge to edge.
        p.holes.extend([239.9, 240.0].map(|depth| Hole { pos: [0.0, 90.0, 8.0], dir: [1.0, 0.0, 0.0], diameter: 5.0, depth }));
        let data = b3d(&project).unwrap();
        let parsed = crate::b3d::parse(&data).unwrap();
        let defs = &parsed.section("Document").unwrap().get("FurnList").unwrap().children;
        assert_eq!(defs.len(), 7);
        let modes: Vec<_> = defs.iter().map(|def| {
            let hole = &def.get("Holes").unwrap().children[0];
            (hole.f64("Depth").unwrap(), hole.int("DrillMode").unwrap())
        }).collect();
        assert_eq!(modes, vec![(15.8, 2), (15.9, 2), (16.0, 1), (16.1, 1), (20.0, 1), (239.9, 2), (240.0, 1)]);
        assert_eq!(crate::panel::world_holes(&parsed).iter().map(|h| h.depth).collect::<Vec<_>>(),
            vec![15.8, 15.9, 16.0, 16.1, 20.0, 239.9, 240.0]);
    }

    #[test]
    fn identical_holes_share_definition_across_positions_and_exports() {
        let mut project = drilling_project();
        project.objects.truncate(1);
        let design::Object::Panel(p) = &mut project.objects[0] else { panic!("expected panel") };
        p.holes = (0..3).map(|i| crate::panel::Hole {
            pos: [10.0 + f64::from(i) * 20.0, 30.0, 16.0],
            dir: [0.0, 0.0, -1.0], diameter: 1.0, depth: 10.0,
        }).collect();
        let data = b3d(&project).unwrap();
        let parsed = crate::b3d::parse(&data).unwrap();
        let doc = parsed.section("Document").unwrap();
        let defs = &doc.get("FurnList").unwrap().children;
        assert_eq!(defs.len(), 1);
        let id = defs[0].int("FastID").unwrap();
        let objs = &doc.get("Model").unwrap().children[0].get("Objs").unwrap().children;
        assert_eq!(objs.len(), 4);
        assert!(objs[1..].iter().all(|n| n.int("FastID") == Some(id)));
        let original = crate::panel::world_holes(&parsed);
        assert_eq!(original.len(), 3);
        let source = design::build(&project).unwrap();
        for (h, native) in source[0].panel.holes.iter().zip(&original) {
            assert_eq!(source[0].panel.frame.unwrap().apply(h.pos), native.pos);
            assert_eq!(h.depth, native.depth);
        }
        let design::Object::Panel(p) = &mut project.objects[0] else { panic!("expected panel") };
        p.frame.origin[0] += 1000.0;
        project.name = "Other project".into();
        let moved = file(&project).unwrap();
        let other = &moved.section("Document").unwrap().get("FurnList").unwrap().children;
        assert_eq!(defs, other, "definition must not depend on position or project name");
        let holes = crate::panel::world_holes(&moved);
        for (a, b) in original.iter().zip(holes) {
            assert_eq!(b.pos, [a.pos[0] + 1000.0, a.pos[1], a.pos[2]]);
            assert_eq!((b.dir, b.diameter, b.depth), (a.dir, a.diameter, a.depth));
        }
    }

    #[test]
    fn legacy_standalone_holes_and_duplicate_definition_order() {
        let project = drilling_project();
        let mut parsed = file(&project).unwrap();
        let expected = crate::panel::world_holes(&parsed);
        let doc = parsed.sections.iter_mut().find(|n| n.name == "Document").unwrap();
        let defs = doc.children.iter_mut().find(|n| n.name == "FurnList").unwrap();
        let mut duplicate = defs.children[0].clone();
        let hole = duplicate.children.iter_mut().find(|n| n.name == "Holes").unwrap();
        hole.children[0].children.iter_mut().find(|n| n.name == "Depth").unwrap().value = Value::F64(123.0);
        defs.children.push(duplicate);
        assert_eq!(crate::panel::world_holes(&parsed), expected, "first definition wins");
        let doc = parsed.sections.iter_mut().find(|n| n.name == "Document").unwrap();
        let defs = doc.get("FurnList").unwrap().children.clone();
        let model = doc.children.iter_mut().find(|n| n.name == "Model").unwrap();
        for block in &mut model.children {
            let objs = block.children.iter_mut().find(|n| n.name == "Objs").unwrap();
            for node in &mut objs.children {
                if node.int("Type") != Some(3001) { continue; }
                let id = node.int("FastID").unwrap();
                let def = defs.iter().find(|n| n.int("FastID") == Some(id)).unwrap();
                let hole = &def.get("Holes").unwrap().children[0];
                let mut fields = vec![leaf("Type", Value::I32(3000))];
                fields.extend(hole.children.iter().filter(|n| n.name != "DrillMode").cloned());
                let tr = node.get("Trans").unwrap();
                for field in &mut fields {
                    if matches!(field.name.as_str(), "X" | "Y" | "Z") {
                        field.value = Value::F64(hole.f64(&field.name).unwrap() + tr.f64(&field.name).unwrap());
                    }
                }
                *node = obj("Obj", fields);
            }
        }
        doc.children.iter_mut().find(|n| n.name == "FurnList").unwrap().children.clear();
        assert_eq!(crate::panel::world_holes(&parsed), expected, "legacy Type 3000 remains readable");
    }

    /// Our project → .b3d → parse: same slabs, sizes, edge banding and placement.
    #[test]
    fn exported_model_reads_back() {
        let mut s = Session::new(Project::new("Export"));
        s.execute("material.add", &json!({"name": "Chipboard 16", "article": "W980", "thickness": 16})).unwrap();
        s.execute("edge.add", &json!({"name": "PVC 2", "thickness": 2, "width": 19})).unwrap();
        s.execute("material.add", &json!({"name": "HDF 3", "thickness": 3})).unwrap();
        s.execute("cabinet.add", &json!({"width": 800, "height": 2000, "depth": 600, "material": "Chipboard 16", "edge": "PVC 2", "plinth": 80, "doors": 2, "shelves": [{"section": 0, "height": 700}], "back": "HDF 3", "back_groove": {}})).unwrap();
        s.execute("corner.add", &json!({"width_x": 1000, "width_z": 900, "height": 820, "depth": 560, "material": "Chipboard 16", "position": [2000, 0, 0]})).unwrap();
        let id = s.execute("panel.add", &json!({"material": "Chipboard 16", "plane": "vertical", "size": [500, 700], "position": [4000, 0, 0]})).unwrap()["id"].clone();
        s.execute("panel.corner", &json!({"id": id, "at": [500, 700], "radius": 100})).unwrap();
        s.execute("object.rotate", &json!({"ids": [id], "axis": "y", "angle": 30, "center": [4000, 0, 0]})).unwrap();
        let parts = design::build(&s.project).unwrap();
        let data = b3d(&s.project).unwrap();
        let back = crate::b3d::parse(&data).unwrap();
        let ex = crate::panel::panels(&back);
        assert!(ex.skipped.is_empty());
        assert_eq!(ex.panels.len(), parts.len());
        for (a, b) in parts.iter().zip(&ex.panels) {
            assert_eq!((&a.panel.name, &a.panel.material, a.panel.thickness, &a.panel.edges, &a.panel.grooves), (&b.name, &b.material, b.thickness, &b.edges, &b.grooves));
            let (ca, cb) = (a.panel.cut_size(), b.cut_size());
            assert!((ca.0 - cb.0).abs() < 1e-9 && (ca.1 - cb.1).abs() < 1e-9, "{}: {ca:?} ≠ {cb:?}", a.panel.name);
            let (fa, fb) = (a.panel.frame.unwrap(), b.frame.unwrap());
            let close = |x: [f64; 3], y: [f64; 3]| (0..3).all(|k| (x[k] - y[k]).abs() < 1e-9);
            assert!(close(fa.origin, fb.origin) && close(fa.x, fb.x) && close(fa.y, fb.y) && close(fa.z, fb.z), "{}: {fa:?} ≠ {fb:?}", a.panel.name);
        }
        assert_eq!(ex.panels.iter().filter(|p| !p.grooves.is_empty()).count(), 4, "the back panel grooves survive");
        // Blocks: one per top-level object.
        assert_eq!(ex.blocks.len(), 3);
        assert_eq!(back.section("Header").and_then(|h| h.get("Article")).and_then(|a| a.str("Name")), Some("Export"));
    }
}
